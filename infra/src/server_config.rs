//! 服务端启动配置的持久化、运行时同步与视图组装。

use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::UNIX_EPOCH,
};

use domain::{
    DomainError, IssueSeverity, PasswordAction, PathEntry, PathListing, ServerConfigInput,
    ServerConfigView, ServerSettings, ValidationIssue, WorldEntry, WorldListing, WorldQuery,
    build_launch_plan, render_server_config_lines, validate_server_settings,
};
use tokio::sync::Mutex;

use crate::{
    AppError,
    config::{AppConfig, persist_server_settings},
    tmodloader::TmodloaderHandle,
};

const GENERATED_CONFIG_NAME: &str = "serverconfig.generated.txt";

/// 服务端配置服务：串行化保存、持久化并同步监管器
#[derive(Clone)]
pub struct ServerConfigService {
    inner: Arc<Mutex<Inner>>,
    config_file: PathBuf,
    runtime_config_path: PathBuf,
    server_dir: String,
    executable: String,
    launcher_args: Vec<String>,
    extra_args: Vec<String>,
    handle: TmodloaderHandle,
}

struct Inner {
    revision: u64,
    settings: ServerSettings,
}

impl ServerConfigService {
    /// 使用启动时加载的应用配置创建服务
    pub fn new(config: &AppConfig, handle: TmodloaderHandle) -> Self {
        let runtime_dir = if config.tmodloader.runtime_dir.as_os_str().is_empty() {
            config.config_dir().join("runtime")
        } else {
            config.tmodloader.runtime_dir.clone()
        };
        Self {
            inner: Arc::new(Mutex::new(Inner {
                revision: 0,
                settings: config.tmodloader.server.clone(),
            })),
            config_file: config.config_file_path(),
            runtime_config_path: runtime_dir.join(GENERATED_CONFIG_NAME),
            server_dir: config.tmodloader.server_dir.clone(),
            executable: config.tmodloader.executable.clone(),
            launcher_args: config.tmodloader.launcher_args.clone(),
            extra_args: config.tmodloader.extra_args.clone(),
            handle,
        }
    }

    /// 读取当前配置视图（不包含密码明文）
    pub async fn view(&self) -> ServerConfigView {
        let inner = self.inner.lock().await;
        self.build_view(&inner)
    }

    /// 校验、持久化设置并同步到监管器
    pub async fn save(
        &self,
        input: ServerConfigInput,
        expected_revision: u64,
    ) -> Result<ServerConfigView, AppError> {
        let mut inner = self.inner.lock().await;
        if inner.revision != expected_revision {
            return Err(
                DomainError::Conflict("配置已被其他会话修改，请重新加载".to_string()).into()
            );
        }

        // 1) 应用密码动作并忽略客户端透传配置；规范化后校验
        let mut settings = input.settings;
        settings.password = match input.password_action {
            PasswordAction::Keep => inner.settings.password.clone(),
            PasswordAction::Set(password) => password,
            PasswordAction::Clear => String::new(),
        };
        settings.extra_config = inner.settings.extra_config.clone();
        settings.normalize();

        let issues = collect_issues(&settings, &self.server_dir);
        let errors: Vec<String> = issues
            .iter()
            .filter(|issue| issue.severity == IssueSeverity::Error)
            .map(|issue| issue.message.clone())
            .collect();
        if !errors.is_empty() {
            return Err(
                DomainError::InvalidInput(format!("配置校验失败：{}", errors.join("；"))).into()
            );
        }

        // 2) 写回 config.toml，再同步监管器并更新内存修订号
        persist_server_settings(
            &self.config_file,
            &self.launcher_args,
            &self.extra_args,
            &settings,
        )?;
        let next_revision = inner.revision.saturating_add(1);
        let update_result =
            self.handle.update_server_settings(settings.clone(), next_revision).await;
        inner.revision = next_revision;
        inner.settings = settings;
        tracing::info!(revision = next_revision, "服务端配置已保存");
        update_result?;

        Ok(self.build_view(&inner))
    }

    /// 生成服务端配置文件路径
    pub fn runtime_config_path(&self) -> &Path {
        &self.runtime_config_path
    }

    /// 发现世界文件列表
    pub async fn list_worlds(&self, query: WorldQuery) -> Result<WorldListing, AppError> {
        let world_dir = self.resolve_world_dir(&query);
        let world_dir_exists = world_dir.is_dir();
        let mut worlds = Vec::new();

        if world_dir_exists && let Ok(entries) = fs::read_dir(&world_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() || !is_wld_file(&path) {
                    continue;
                }
                let Ok(metadata) = entry.metadata() else {
                    continue;
                };
                let name =
                    path.file_stem().and_then(|name| name.to_str()).unwrap_or("未命名").to_string();
                worlds.push(WorldEntry {
                    name,
                    path: path.to_string_lossy().into_owned(),
                    size_bytes: metadata.len(),
                    modified_at: modified_at(&metadata),
                    in_world_dir: true,
                });
            }
        }

        // 当前配置的世界可能位于世界目录之外
        if let Some(current) = resolve_config_path(&self.server_dir, &query.current_world)
            && current.is_file()
            && is_wld_file(&current)
            && let Ok(metadata) = fs::metadata(&current)
        {
            let path = current.to_string_lossy().into_owned();
            if !worlds.iter().any(|entry| same_path(&entry.path, &path)) {
                worlds.push(WorldEntry {
                    name: current
                        .file_stem()
                        .and_then(|name| name.to_str())
                        .unwrap_or("当前世界")
                        .to_string(),
                    path,
                    size_bytes: metadata.len(),
                    modified_at: modified_at(&metadata),
                    in_world_dir: false,
                });
            }
        }

        worlds.sort_by(|left, right| {
            left.name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then_with(|| left.path.cmp(&right.path))
        });

        Ok(WorldListing {
            world_dir: world_dir.to_string_lossy().into_owned(),
            world_dir_exists,
            worlds,
        })
    }

    /// 浏览目录（可选按扩展名过滤文件）
    pub async fn browse_paths(
        &self,
        path: &str,
        include_files: bool,
        extensions: &[String],
    ) -> Result<PathListing, AppError> {
        if path.chars().any(char::is_control) {
            return Err(DomainError::InvalidInput("路径不能包含控制字符".to_string()).into());
        }

        let start = if path.trim().is_empty() {
            let server_dir = PathBuf::from(self.server_dir.trim());
            if server_dir.is_dir() {
                server_dir
            } else {
                env::current_dir()
                    .map_err(|error| AppError::Internal(format!("无法获取当前目录：{error}")))?
            }
        } else {
            resolve_config_path(&self.server_dir, path)
                .ok_or_else(|| DomainError::InvalidInput("浏览路径不能为空".to_string()))?
        };

        let start = if start.is_file() {
            start.parent().map(Path::to_path_buf).unwrap_or(start)
        } else {
            start
        };
        if !start.is_dir() {
            return Err(DomainError::InvalidInput(format!(
                "目录不存在或不可访问：{}",
                start.display()
            ))
            .into());
        }
        let current = std::path::absolute(&start).unwrap_or(start);

        let mut directories = Vec::new();
        let mut files = Vec::new();
        let mut truncated = false;
        let entries = fs::read_dir(&current).map_err(|error| {
            DomainError::InvalidInput(format!("无法读取目录 {}：{error}", current.display()))
        })?;

        for entry in entries.flatten() {
            if directories.len() + files.len() >= 2000 {
                truncated = true;
                break;
            }
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            let entry_path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if metadata.is_dir() {
                directories.push(PathEntry {
                    name,
                    path: entry_path.to_string_lossy().into_owned(),
                    size_bytes: 0,
                    modified_at: modified_at(&metadata),
                });
            } else if include_files && metadata.is_file() {
                let extension = entry_path
                    .extension()
                    .and_then(|value| value.to_str())
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_default();
                let allowed = extensions.is_empty()
                    || extensions.iter().any(|allowed| {
                        allowed.trim_start_matches('.').eq_ignore_ascii_case(&extension)
                    });
                if allowed {
                    files.push(PathEntry {
                        name,
                        path: entry_path.to_string_lossy().into_owned(),
                        size_bytes: metadata.len(),
                        modified_at: modified_at(&metadata),
                    });
                }
            }
        }

        directories.sort_by(|left, right| {
            left.name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then_with(|| left.name.cmp(&right.name))
        });
        files.sort_by(|left, right| {
            left.name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then_with(|| left.name.cmp(&right.name))
        });

        Ok(PathListing {
            parent: current
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .map(|parent| parent.to_string_lossy().into_owned()),
            path: current.to_string_lossy().into_owned(),
            directories,
            files,
            truncated,
        })
    }

    fn resolve_world_dir(&self, query: &WorldQuery) -> PathBuf {
        if let Some(path) = resolve_config_path(&self.server_dir, &query.worldpath) {
            return path;
        }
        if let Some(path) = resolve_config_path(&self.server_dir, &query.tmlsavedirectory) {
            return path.join("Worlds");
        }
        let base = resolve_config_path(&self.server_dir, &query.savedirectory)
            .unwrap_or_else(default_save_root);
        base.join("tModLoader").join("Worlds")
    }

    fn build_view(&self, inner: &Inner) -> ServerConfigView {
        let actual = &inner.settings;
        let mut settings = actual.clone();
        let password_set = !actual.password.is_empty();
        settings.password.clear();

        let mut issues = collect_issues(actual, &self.server_dir);
        let (effective_argv, effective_config_lines) = match build_launch_plan(
            actual,
            &self.launcher_args,
            &self.extra_args,
            &self.runtime_config_path,
        ) {
            Ok(plan) => (plan.argv, render_server_config_lines(actual, true)),
            Err(error) => {
                issues.push(ValidationIssue::error("launch", error.to_string()));
                (Vec::new(), Vec::new())
            }
        };

        let status = self.handle.snapshot().status;
        let applied_revision = self.handle.applied_revision();
        let pending_restart = status.is_active() && applied_revision < inner.revision;

        ServerConfigView {
            revision: inner.revision,
            applied_revision,
            pending_restart,
            configured: !self.server_dir.trim().is_empty() && !self.executable.trim().is_empty(),
            server_dir: self.server_dir.clone(),
            executable: self.executable.clone(),
            launcher_args: self.launcher_args.clone(),
            extra_args: self.extra_args.clone(),
            config_path: self.runtime_config_path.to_string_lossy().into_owned(),
            settings,
            password_set,
            effective_argv,
            effective_config_lines,
            issues,
        }
    }
}

fn resolve_config_path(server_dir: &str, value: &str) -> Option<PathBuf> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let path = Path::new(value);
    if path.is_absolute() || server_dir.trim().is_empty() {
        Some(path.to_path_buf())
    } else {
        Some(Path::new(server_dir.trim()).join(path))
    }
}

#[cfg(target_os = "windows")]
fn default_save_root() -> PathBuf {
    env::var_os("USERPROFILE")
        .or_else(|| env::var_os("HOME"))
        .map(PathBuf::from)
        .map(|home| home.join("Documents").join("My Games").join("Terraria"))
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

#[cfg(target_os = "macos")]
fn default_save_root() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join("Library").join("Application Support").join("Terraria"))
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn default_save_root() -> PathBuf {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME").map(PathBuf::from).map(|home| home.join(".local").join("share"))
        })
        .map(|base| base.join("Terraria"))
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

fn is_wld_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.eq_ignore_ascii_case("wld"))
        .unwrap_or(false)
}

fn modified_at(metadata: &std::fs::Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| i64::try_from(duration.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn same_path(left: &str, right: &str) -> bool {
    match (fs::canonicalize(left), fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => Path::new(left) == Path::new(right),
    }
}

fn collect_issues(settings: &ServerSettings, server_dir: &str) -> Vec<ValidationIssue> {
    let mut issues = validate_server_settings(settings);
    issues.extend(validate_server_paths(settings, server_dir));
    issues
}

/// 校验配置中涉及文件系统的路径字段
pub fn validate_server_paths(settings: &ServerSettings, server_dir: &str) -> Vec<ValidationIssue> {
    let base = Path::new(server_dir.trim());
    let resolve = |value: &str| -> Option<PathBuf> {
        let path = Path::new(value.trim());
        if path.is_absolute() {
            Some(path.to_path_buf())
        } else if base.as_os_str().is_empty() {
            None
        } else {
            Some(base.join(path))
        }
    };

    let mut issues = Vec::new();

    if !settings.world.trim().is_empty()
        && let Some(path) = resolve(&settings.world)
        && !path.is_file()
    {
        if settings.autocreate.is_some() {
            issues.push(ValidationIssue::warning(
                "world",
                format!("世界文件不存在（{}），将按自动创建规则处理", path.display()),
            ));
        } else {
            issues.push(ValidationIssue::warning(
                "world",
                format!("世界文件不存在（{}），服务端启动后将请求选择世界", path.display()),
            ));
        }
    }

    if !settings.worldpath.trim().is_empty()
        && let Some(path) = resolve(&settings.worldpath)
    {
        if path.exists() && !path.is_dir() {
            issues.push(ValidationIssue::error("worldpath", "世界目录路径存在但不是目录"));
        } else if !path.exists() {
            issues.push(ValidationIssue::warning(
                "worldpath",
                format!("世界目录不存在（{}）", path.display()),
            ));
        }
    }

    if !settings.banlist.trim().is_empty()
        && let Some(path) = resolve(&settings.banlist)
        && path.exists()
        && !path.is_file()
    {
        issues.push(ValidationIssue::error("banlist", "封禁列表路径存在但不是文件"));
    }

    for (field, value) in [
        ("savedirectory", settings.savedirectory.as_str()),
        ("tmlsavedirectory", settings.tmlsavedirectory.as_str()),
    ] {
        if value.trim().is_empty() {
            continue;
        }
        if let Some(path) = resolve(value)
            && path.exists()
            && !path.is_dir()
        {
            issues.push(ValidationIssue::error(field, "存档目录路径存在但不是目录"));
        }
    }

    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs};

    use uuid::Uuid;

    #[test]
    fn path_validation_warns_and_checks_directories() {
        let root = env::temp_dir().join(format!("tmodix-paths-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let file = root.join("file.txt");
        fs::write(&file, "x").unwrap();

        let settings = ServerSettings {
            world: "missing.wld".to_string(),
            worldpath: "file.txt".to_string(),
            banlist: "file.txt".to_string(),
            tmlsavedirectory: "file.txt".to_string(),
            ..ServerSettings::default()
        };
        let issues = validate_server_paths(&settings, &root.to_string_lossy());
        assert!(
            issues
                .iter()
                .any(|issue| issue.field == "world" && issue.severity == IssueSeverity::Warning)
        );
        assert!(
            issues
                .iter()
                .any(|issue| issue.field == "worldpath" && issue.severity == IssueSeverity::Error)
        );
        assert!(issues.iter().any(
            |issue| issue.field == "tmlsavedirectory" && issue.severity == IssueSeverity::Error
        ));

        fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn saves_settings_masks_password_and_checks_revision() {
        let root = env::temp_dir().join(format!("tmodix-service-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("config.toml");
        let config = AppConfig {
            source_path: path.clone(),
            tmodloader: crate::config::TmodloaderConfig {
                runtime_dir: root.join("runtime"),
                ..Default::default()
            },
            ..Default::default()
        };
        config.save_to(&path).unwrap();

        let handle = TmodloaderHandle::spawn(config.tmodloader.clone());
        let service = ServerConfigService::new(&config, handle.clone());

        let initial = service.view().await;
        assert_eq!(initial.revision, 0);
        assert!(!initial.configured);
        assert!(!initial.password_set);

        let mut settings = initial.settings.clone();
        settings.world = "C:/Worlds/Test.wld".to_string();
        settings.motd = "hello".to_string();
        let view = service
            .save(
                ServerConfigInput {
                    settings: settings.clone(),
                    password_action: PasswordAction::Set("secret-pass".to_string()),
                },
                0,
            )
            .await
            .unwrap();
        assert_eq!(view.revision, 1);
        assert!(view.password_set);
        assert!(view.settings.password.is_empty());
        assert!(view.effective_config_lines.iter().any(|line| line == "password=***"));
        assert!(view.effective_config_lines.iter().any(|line| line == "motd=hello"));

        let persisted = fs::read_to_string(&path).unwrap();
        assert!(persisted.contains("password = \"secret-pass\""));
        assert!(persisted.contains("motd = \"hello\""));
        assert!(!persisted.contains("journey_permissions"));

        // 过期修订号应返回冲突
        let conflict = service
            .save(
                ServerConfigInput {
                    settings,
                    password_action: PasswordAction::Keep,
                },
                0,
            )
            .await;
        assert!(conflict.is_err());

        // 保持密码动作不会清除既有密码
        let mut updated = view.settings.clone();
        updated.port = 7002;
        let saved = service
            .save(
                ServerConfigInput {
                    settings: updated,
                    password_action: PasswordAction::Keep,
                },
                1,
            )
            .await
            .unwrap();
        assert_eq!(saved.revision, 2);
        assert!(saved.password_set);
        let reloaded = AppConfig::load_from(&path).unwrap();
        assert_eq!(reloaded.tmodloader.server.password, "secret-pass");
        assert_eq!(reloaded.tmodloader.server.port, 7002);

        handle.shutdown(std::time::Duration::from_millis(50)).await;
        fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn lists_worlds_and_browses_paths() {
        let root = env::temp_dir().join(format!("tmodix-worlds-{}", Uuid::new_v4()));
        let worlds_dir = root.join("saves").join("Worlds");
        let nested = worlds_dir.join("nested");
        fs::create_dir_all(&nested).unwrap();
        fs::write(worlds_dir.join("Alpha.wld"), b"world-a").unwrap();
        fs::write(worlds_dir.join("Beta.WLD"), b"world-b").unwrap();
        fs::write(worlds_dir.join("notes.txt"), b"not a world").unwrap();
        fs::write(nested.join("Nested.wld"), b"nested").unwrap();
        let external = root.join("External.wld");
        fs::write(&external, b"external").unwrap();

        let config = AppConfig {
            source_path: root.join("config.toml"),
            tmodloader: crate::config::TmodloaderConfig {
                server_dir: root.to_string_lossy().into_owned(),
                runtime_dir: root.join("runtime"),
                ..Default::default()
            },
            ..Default::default()
        };
        let handle = TmodloaderHandle::spawn(config.tmodloader.clone());
        let service = ServerConfigService::new(&config, handle.clone());

        let listing = service
            .list_worlds(WorldQuery {
                worldpath: worlds_dir.to_string_lossy().into_owned(),
                savedirectory: String::new(),
                tmlsavedirectory: String::new(),
                current_world: external.to_string_lossy().into_owned(),
            })
            .await
            .unwrap();
        assert!(listing.world_dir_exists);
        let names: Vec<_> = listing.worlds.iter().map(|world| world.name.as_str()).collect();
        assert_eq!(names, vec!["Alpha", "Beta", "External"]);
        assert!(listing.worlds[0].in_world_dir);
        assert!(!listing.worlds[2].in_world_dir);
        assert_eq!(listing.worlds[0].size_bytes, 7);

        let browsed = service
            .browse_paths(&worlds_dir.to_string_lossy(), true, &["wld".to_string()])
            .await
            .unwrap();
        assert_eq!(browsed.path, worlds_dir.to_string_lossy());
        let directory_names: Vec<_> =
            browsed.directories.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(directory_names, vec!["nested"]);
        let file_names: Vec<_> = browsed.files.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(file_names, vec!["Alpha.wld", "Beta.WLD"]);
        assert!(browsed.parent.is_some());

        let dirs_only =
            service.browse_paths(&worlds_dir.to_string_lossy(), false, &[]).await.unwrap();
        assert!(dirs_only.files.is_empty());

        let invalid = service.browse_paths("definitely-missing-dir", false, &[]).await;
        assert!(invalid.is_err());

        handle.shutdown(std::time::Duration::from_millis(50)).await;
        fs::remove_dir_all(root).unwrap();
    }
}
