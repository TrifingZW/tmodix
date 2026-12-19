use std::{
    env, fs,
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
};

use domain::{
    ServerSettings, import_legacy_server_config, parse_legacy_cli_args, validate_server_settings,
};
use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, Item, Table, value};
use uuid::Uuid;

use crate::error::AppError;

/// 配置文件路径环境变量
pub const CONFIG_PATH_ENV: &str = "APP_CONFIG";
/// 默认配置文件路径
pub const DEFAULT_CONFIG_PATH: &str = "config.toml";
/// 程序生成配置文件时写入的头部注释
const CONFIG_HEADER: &str = "# 应用配置：修改后重启生效\n\n";

/// 应用配置根节点
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// 认证与 JWT 会话配置
    pub auth: AuthConfig,
    /// 数据库连接配置
    pub database: DatabaseConfig,
    /// 服务器监听与 TLS 配置
    pub server: ServerConfig,
    /// tModLoader 服务端路径与运行策略
    pub tmodloader: TmodloaderConfig,
    /// 配置文件来源路径（运行期使用，不参与序列化）
    #[serde(skip)]
    pub source_path: PathBuf,
}

/// 认证与 JWT 会话配置
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthConfig {
    /// 签名密钥
    ///
    /// 首次生成的配置会写入随机值；已有配置留空时开发构建使用进程内临时密钥，
    /// release 构建拒绝启动。
    pub jwt_secret: String,
    /// 令牌与 Cookie 的有效期（小时）
    pub jwt_ttl_hours: u64,
}

/// 数据库连接配置
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DatabaseConfig {
    /// 连接池最大连接数
    pub max_connections: u32,
    /// 数据库连接字符串
    pub url: String,
}

/// 服务器监听与 TLS 配置
///
/// 监听地址仅在 release 构建生效；开发构建使用 cargo-leptos 注入的
/// `LeptosOptions::site_addr`。静态资源布局由 Leptos 官方约定提供。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    /// 监听主机，须为 IP 字面量（如 `0.0.0.0`、`127.0.0.1`）
    pub host: String,
    /// HTTP 监听端口；启用 TLS 时仅用于 HTTPS 重定向
    pub http_port: u16,
    /// HTTPS 监听端口；仅在启用 TLS 时生效
    pub https_port: u16,
    /// TLS 证书与私钥配置
    pub tls: TlsConfig,
}

impl ServerConfig {
    /// 实际监听端口：启用 TLS 时为 HTTPS 端口，否则为 HTTP 端口
    pub fn listen_port(&self) -> u16 {
        if self.tls.enabled {
            self.https_port
        } else {
            self.http_port
        }
    }

    /// release 构建的服务监听地址
    ///
    /// `host` 不是合法 IP 字面量时返回配置错误。
    pub fn listen_addr(&self) -> Result<SocketAddr, AppError> {
        let host = self.host.trim();
        let ip = host
            .parse::<IpAddr>()
            .map_err(|_| AppError::Config(format!("[server].host 不是合法的 IP 地址：{host}")))?;

        Ok(SocketAddr::new(ip, self.listen_port()))
    }
}

/// tModLoader 服务端配置
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TmodloaderConfig {
    /// tModLoader 安装目录
    pub server_dir: String,
    /// 启动程序或脚本
    pub executable: String,
    /// 启动参数（旧版兼容字段，加载时迁移到 `launcher_args` / `extra_args` / `server`）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// 启动器参数（如 `["tModLoader.dll", "-server"]`），由 config.toml 维护
    pub launcher_args: Vec<String>,
    /// 高级附加命令行参数，由 config.toml 维护
    pub extra_args: Vec<String>,
    /// 受管的结构化服务端启动参数
    pub server: ServerSettings,
    /// 运行期生成物目录（不参与序列化）
    #[serde(skip)]
    pub runtime_dir: PathBuf,
    /// Tmodix 启动后是否自动启动服务端
    pub auto_start: bool,
    /// 异常退出后是否自动拉起
    pub restart_on_crash: bool,
    /// 连续失败重试上限，0 表示不限制
    pub max_restart_attempts: u32,
    /// 重试退避基数（秒）
    pub restart_backoff_seconds: u64,
    /// 优雅停止超时（秒）
    pub stop_timeout_seconds: u64,
    /// 启动就绪兜底超时（秒）
    pub startup_timeout_seconds: u64,
    /// 玩家列表轮询间隔（秒）
    pub players_refresh_seconds: u64,
    /// 服务端保留的控制台历史行数
    pub console_buffer_lines: usize,
}

impl TmodloaderConfig {
    /// 是否已配置服务器目录与启动程序
    pub fn is_configured(&self) -> bool {
        !self.server_dir.trim().is_empty() && !self.executable.trim().is_empty()
    }

    /// 解析相对路径：`server_dir` 相对配置目录，`executable` 相对 `server_dir`
    pub fn resolve_paths(&mut self, config_dir: &Path) {
        if !self.server_dir.trim().is_empty() {
            let dir = resolve_path(config_dir, Path::new(self.server_dir.trim()));
            self.server_dir = dir.to_string_lossy().into_owned();
        }

        if !self.executable.trim().is_empty() {
            let base = if self.server_dir.trim().is_empty() {
                config_dir.to_path_buf()
            } else {
                PathBuf::from(self.server_dir.trim())
            };
            let executable = resolve_path(&base, Path::new(self.executable.trim()));
            self.executable = executable.to_string_lossy().into_owned();
        }

        self.runtime_dir = config_dir.join("runtime");
    }

    fn validate(&self) -> Result<(), AppError> {
        // 1) 数值边界
        if self.restart_backoff_seconds == 0 {
            return Err(AppError::Config(
                "[tmodloader].restart_backoff_seconds 必须大于 0".to_string(),
            ));
        }
        if self.stop_timeout_seconds == 0 {
            return Err(AppError::Config(
                "[tmodloader].stop_timeout_seconds 必须大于 0".to_string(),
            ));
        }
        if self.startup_timeout_seconds == 0 {
            return Err(AppError::Config(
                "[tmodloader].startup_timeout_seconds 必须大于 0".to_string(),
            ));
        }
        if self.players_refresh_seconds == 0 {
            return Err(AppError::Config(
                "[tmodloader].players_refresh_seconds 必须大于 0".to_string(),
            ));
        }
        if self.console_buffer_lines == 0 {
            return Err(AppError::Config(
                "[tmodloader].console_buffer_lines 必须大于 0".to_string(),
            ));
        }

        for arg in self.args.iter().chain(self.launcher_args.iter()).chain(self.extra_args.iter()) {
            if arg.chars().any(char::is_control) {
                return Err(AppError::Config("[tmodloader] 启动参数不能包含控制字符".to_string()));
            }
        }
        if let Some(message) =
            domain::validate_extra_args_tokens(&self.extra_args).into_iter().next()
        {
            return Err(AppError::Config(format!("[tmodloader].extra_args {message}")));
        }
        if let Some(token) = self
            .launcher_args
            .iter()
            .find(|token| token.starts_with('-') && domain::is_managed_cli_flag(token))
        {
            return Err(AppError::Config(format!(
                "[tmodloader].launcher_args 不能包含受管标志：{}",
                token.split('=').next().unwrap_or(token)
            )));
        }
        let server_errors: Vec<String> = validate_server_settings(&self.server)
            .into_iter()
            .filter(|issue| issue.severity == domain::IssueSeverity::Error)
            .map(|issue| issue.message)
            .collect();
        if !server_errors.is_empty() {
            return Err(AppError::Config(format!(
                "[tmodloader.server] 配置无效：{}",
                server_errors.join("；")
            )));
        }

        // 2) 留空视为未配置
        if self.server_dir.trim().is_empty() && self.executable.trim().is_empty() {
            return Ok(());
        }

        // 3) 路径完整性
        if self.server_dir.trim().is_empty() {
            return Err(AppError::Config("[tmodloader].server_dir 不能为空".to_string()));
        }
        if self.executable.trim().is_empty() {
            return Err(AppError::Config("[tmodloader].executable 不能为空".to_string()));
        }

        let dir = Path::new(self.server_dir.trim());
        if !dir.is_dir() {
            return Err(AppError::Config(format!(
                "[tmodloader].server_dir 不存在或不是目录：{}",
                dir.display()
            )));
        }

        let executable = Path::new(self.executable.trim());
        if !executable.is_file() {
            return Err(AppError::Config(format!(
                "[tmodloader].executable 不存在或不是文件：{}",
                executable.display()
            )));
        }

        Ok(())
    }
}

impl Default for TmodloaderConfig {
    fn default() -> Self {
        Self {
            server_dir: String::new(),
            executable: String::new(),
            args: Vec::new(),
            launcher_args: Vec::new(),
            extra_args: Vec::new(),
            server: ServerSettings::default(),
            runtime_dir: PathBuf::new(),
            auto_start: false,
            restart_on_crash: true,
            max_restart_attempts: 3,
            restart_backoff_seconds: 5,
            stop_timeout_seconds: 15,
            startup_timeout_seconds: 30,
            players_refresh_seconds: 10,
            console_buffer_lines: 2000,
        }
    }
}

/// TLS 证书配置
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TlsConfig {
    /// 是否启用 TLS
    pub enabled: bool,
    /// 证书文件路径
    pub cert: String,
    /// 私钥文件路径
    pub key: String,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            jwt_secret: String::new(),
            jwt_ttl_hours: 24,
        }
    }
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            max_connections: 5,
            url: "sqlite:tmodix.db?mode=rwc".to_string(),
        }
    }
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            http_port: 80,
            https_port: 443,
            tls: TlsConfig::default(),
        }
    }
}

impl AppConfig {
    /// 配置文件路径：优先取 [`CONFIG_PATH_ENV`]，否则使用当前目录下的默认文件名
    pub fn path() -> PathBuf {
        env::var_os(CONFIG_PATH_ENV)
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_CONFIG_PATH))
    }

    /// 从默认路径加载配置
    pub fn load() -> Result<Self, AppError> {
        Self::load_from(Self::path())
    }

    /// 从指定路径加载配置
    ///
    /// 文件缺失时写入带随机密钥的默认配置；已有配置密钥为空时，
    /// 开发构建使用进程内临时密钥，release 构建拒绝启动。
    pub fn load_from(path: impl AsRef<Path>) -> Result<Self, AppError> {
        let path = path.as_ref();

        // 1) 首次运行：生成带随机密钥的默认配置并落盘
        if !path.exists() {
            let mut config = Self {
                auth: AuthConfig {
                    jwt_secret: generate_secret(),
                    ..AuthConfig::default()
                },
                ..Self::default()
            };
            config.source_path = path.to_path_buf();
            config.resolve_paths(path);
            config.validate()?;
            config.save_to(path)?;
            tracing::info!(path = %path.display(), "已生成默认配置文件");

            return Ok(config);
        }

        // 2) 解析已有配置并解析 tModLoader 相对路径
        let mut config: Self = Self::parse(&Self::read(path)?, path)?;
        config.source_path = path.to_path_buf();
        config.resolve_paths(path);
        migrate_legacy_tmodloader_args(&mut config.tmodloader);

        // 3) 缺少密钥时：开发环境使用临时密钥；release 环境拒绝启动
        let config = if config.auth.jwt_secret.trim().is_empty() {
            #[cfg(debug_assertions)]
            {
                let mut config = config;
                config.auth.jwt_secret = generate_secret();
                tracing::warn!(
                    path = %path.display(),
                    "未配置 [auth].jwt_secret，已使用临时密钥，重启将使现有会话失效"
                );
                config
            }

            #[cfg(not(debug_assertions))]
            {
                return Err(AppError::Config(format!(
                    "release 模式要求配置 {} 中的 [auth].jwt_secret；请填入随机字符串后重启",
                    path.display()
                )));
            }
        } else {
            config
        };

        // 4) 校验跨字段约束，尽早暴露配置错误
        config.validate()?;

        Ok(config)
    }

    /// 校验跨字段约束
    pub fn validate(&self) -> Result<(), AppError> {
        if self.auth.jwt_ttl_hours == 0 {
            return Err(AppError::Config("[auth].jwt_ttl_hours 必须大于 0".to_string()));
        }

        if self.database.url.trim().is_empty() {
            return Err(AppError::Config("[database].url 不能为空".to_string()));
        }

        if self.database.max_connections == 0 {
            return Err(AppError::Config("[database].max_connections 必须大于 0".to_string()));
        }

        self.tmodloader.validate()?;

        // 1) 监听地址与端口
        self.server.listen_addr()?;

        if self.server.http_port == 0 {
            return Err(AppError::Config("[server].http_port 必须大于 0".to_string()));
        }

        if self.server.tls.enabled && self.server.https_port == 0 {
            return Err(AppError::Config("[server].https_port 必须大于 0".to_string()));
        }

        if self.server.tls.enabled && self.server.http_port == self.server.https_port {
            return Err(AppError::Config(
                "[server].http_port 与 [server].https_port 不能相同".to_string(),
            ));
        }

        // 2) TLS 证书文件
        if !self.server.tls.enabled {
            return Ok(());
        }

        for (field, path) in [("cert", &self.server.tls.cert), ("key", &self.server.tls.key)] {
            if path.trim().is_empty() {
                return Err(AppError::Config(format!("启用 TLS 时 [server.tls].{field} 不能为空")));
            }
            if !Path::new(path).is_file() {
                return Err(AppError::Config(format!(
                    "启用 TLS 时 [server.tls].{field} 文件不存在：{path}"
                )));
            }
        }

        Ok(())
    }

    /// 序列化为 TOML 文本
    pub fn to_toml(&self) -> Result<String, AppError> {
        toml::to_string(self).map_err(|e| AppError::Config(format!("序列化配置失败：{e}")))
    }

    /// 写回配置文件
    pub fn save_to(&self, path: impl AsRef<Path>) -> Result<(), AppError> {
        let path = path.as_ref();
        let content = format!("{CONFIG_HEADER}{}", self.to_toml()?);

        // 1) 确保父目录存在，避免自定义路径首次写入失败
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(|e| {
                AppError::Config(format!("创建配置目录 {} 失败：{e}", parent.display()))
            })?;
        }

        // 2) 写入完整配置
        fs::write(path, content)
            .map_err(|e| AppError::Config(format!("写入配置文件 {} 失败：{e}", path.display())))
    }

    fn read(path: &Path) -> Result<String, AppError> {
        fs::read_to_string(path)
            .map_err(|e| AppError::Config(format!("读取配置文件 {} 失败：{e}", path.display())))
    }

    fn parse(raw: &str, path: &Path) -> Result<Self, AppError> {
        toml::from_str(raw)
            .map_err(|e| AppError::Config(format!("解析配置文件 {} 失败：{e}", path.display())))
    }
}

impl AppConfig {
    fn resolve_paths(&mut self, config_path: &Path) {
        let parent = config_path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let base = fs::canonicalize(parent)
            .or_else(|_| env::current_dir().map(|cwd| cwd.join(parent)))
            .unwrap_or_else(|_| parent.to_path_buf());
        self.tmodloader.resolve_paths(&base);
    }
}

/// 将旧版 `args` 与引用的 `serverconfig.txt` 迁移到结构化配置（仅在内存中执行）
fn migrate_legacy_tmodloader_args(config: &mut TmodloaderConfig) {
    if config.args.is_empty() {
        return;
    }

    let tokens = std::mem::take(&mut config.args);
    let (mut migration, touched) = parse_legacy_cli_args(&tokens, &config.server);

    if let Some(config_file) = migration.config_file.as_deref() {
        let server_dir = Path::new(config.server_dir.trim());
        let path = if server_dir.as_os_str().is_empty() {
            PathBuf::from(config_file)
        } else {
            resolve_path(server_dir, Path::new(config_file))
        };
        match fs::read_to_string(&path) {
            Ok(content) => import_legacy_server_config(&content, &mut migration, &touched),
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "旧版 serverconfig 配置文件不可读，已跳过导入");
            }
        }
    }

    if config.launcher_args.is_empty() {
        config.launcher_args = migration.launcher_args;
    } else {
        config.launcher_args.extend(migration.launcher_args);
    }
    if config.extra_args.is_empty() {
        config.extra_args = migration.extra_args;
    } else {
        config.extra_args.extend(migration.extra_args);
    }
    config.server = migration.settings;
    tracing::info!(
        "已将旧版 [tmodloader].args 迁移为结构化服务端配置，保存设置后将写回 config.toml"
    );
}

/// 仅更新 config.toml 中受管键与 `[tmodloader.server]`，保留其余注释与内容
pub fn persist_server_settings(
    path: &Path,
    launcher_args: &[String],
    extra_args: &[String],
    settings: &ServerSettings,
) -> Result<(), AppError> {
    let raw = fs::read_to_string(path).map_err(|error| {
        AppError::Config(format!("读取配置文件 {} 失败：{error}", path.display()))
    })?;
    let mut document = raw.parse::<DocumentMut>().map_err(|error| {
        AppError::Config(format!("解析配置文件 {} 失败：{error}", path.display()))
    })?;

    let root = document.as_table_mut();
    let tmodloader_item = root.entry("tmodloader").or_insert_with(|| Item::Table(Table::new()));
    let tmodloader = tmodloader_item
        .as_table_mut()
        .ok_or_else(|| AppError::Config("[tmodloader] 不是有效的配置表".to_string()))?;

    tmodloader.remove("args");
    tmodloader.insert("launcher_args", value(string_array(launcher_args)));
    tmodloader.insert("extra_args", value(string_array(extra_args)));

    let serialized = toml::to_string(settings)
        .map_err(|error| AppError::Config(format!("序列化服务端配置失败：{error}")))?;
    let server_document = serialized
        .parse::<DocumentMut>()
        .map_err(|error| AppError::Config(format!("序列化服务端配置失败：{error}")))?;
    let mut server_table = server_document.as_table().clone();
    reset_table_positions(&mut server_table);
    tmodloader.insert("server", Item::Table(server_table));

    write_atomic(path, &document.to_string(), true)
}

/// 清除从独立文档克隆的表位置，避免嵌套表被渲染到父表之前
fn reset_table_positions(table: &mut Table) {
    table.set_position(None);
    for (_, item) in table.iter_mut() {
        if let Item::Table(child) = item {
            reset_table_positions(child);
        }
    }
}

fn string_array(values: &[String]) -> toml_edit::Array {
    let mut array = toml_edit::Array::new();
    for value in values {
        array.push(value.clone());
    }
    array
}

fn write_atomic(path: &Path, content: &str, backup: bool) -> Result<(), AppError> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|error| {
        AppError::Config(format!("创建配置目录 {} 失败：{error}", parent.display()))
    })?;

    if backup && path.exists() {
        let backup_path = path.with_extension("toml.bak");
        if let Err(error) = fs::copy(path, &backup_path) {
            tracing::warn!(path = %backup_path.display(), %error, "备份配置文件失败");
        }
    }

    let temp_path = path.with_extension(format!("tmp-{}", Uuid::new_v4()));
    fs::write(&temp_path, content).map_err(|error| {
        AppError::Config(format!("写入配置文件 {} 失败：{error}", temp_path.display()))
    })?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&temp_path, fs::Permissions::from_mode(0o600));
    }

    if let Err(error) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(AppError::Config(format!("替换配置文件 {} 失败：{error}", path.display())));
    }

    Ok(())
}

impl AppConfig {
    /// 配置文件所在绝对目录
    pub fn config_dir(&self) -> PathBuf {
        let source = if self.source_path.as_os_str().is_empty() {
            Self::path()
        } else {
            self.source_path.clone()
        };
        let parent = source
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::canonicalize(parent)
            .or_else(|_| env::current_dir().map(|cwd| cwd.join(parent)))
            .unwrap_or_else(|_| parent.to_path_buf())
    }

    /// 配置文件绝对路径
    pub fn config_file_path(&self) -> PathBuf {
        let source = if self.source_path.as_os_str().is_empty() {
            Self::path()
        } else {
            self.source_path.clone()
        };
        if source.is_absolute() {
            source
        } else {
            env::current_dir().map(|cwd| cwd.join(&source)).unwrap_or(source)
        }
    }
}

/// 将相对路径解析为基于指定目录的路径
fn resolve_path(base: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

/// 生成 64 位十六进制随机密钥
fn generate_secret() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_round_trips_through_toml() {
        let config = AppConfig::default();
        let parsed: AppConfig = toml::from_str(&config.to_toml().unwrap()).unwrap();
        assert_eq!(config, parsed);
    }

    #[test]
    fn missing_sections_fall_back_to_defaults() {
        let parsed: AppConfig = toml::from_str("").unwrap();
        assert_eq!(parsed.database, DatabaseConfig::default());
        assert_eq!(parsed.server, ServerConfig::default());
        assert_eq!(parsed.auth, AuthConfig::default());
        assert_eq!(parsed.tmodloader, TmodloaderConfig::default());
    }

    #[test]
    fn generated_secret_is_hex_and_unique() {
        let secret = generate_secret();
        assert_eq!(secret.len(), 64);
        assert!(secret.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(secret, generate_secret());
    }

    #[test]
    fn writes_and_reloads_default_config() {
        let path = env::temp_dir().join(format!("tmodix-{}.toml", Uuid::new_v4()));
        let config = AppConfig::load_from(&path).unwrap();

        assert_eq!(config.database.url, "sqlite:tmodix.db?mode=rwc");
        assert!(!config.auth.jwt_secret.is_empty());
        assert_eq!(AppConfig::load_from(&path).unwrap(), config);

        fs::remove_file(path).unwrap();
    }

    #[test]
    fn rejects_invalid_database_and_ttl_settings() {
        let mut config = AppConfig::default();
        config.auth.jwt_ttl_hours = 0;
        assert!(matches!(config.validate(), Err(AppError::Config(_))));

        let mut config = AppConfig::default();
        config.database.max_connections = 0;
        assert!(matches!(config.validate(), Err(AppError::Config(_))));

        let mut config = AppConfig::default();
        config.database.url = "  ".to_string();
        assert!(matches!(config.validate(), Err(AppError::Config(_))));
    }

    #[test]
    fn rejects_invalid_listen_settings() {
        let mut config = AppConfig::default();
        config.server.host = "localhost".to_string();
        assert!(matches!(config.validate(), Err(AppError::Config(_))));

        let mut config = AppConfig::default();
        config.server.http_port = 0;
        assert!(matches!(config.validate(), Err(AppError::Config(_))));

        let mut config = AppConfig::default();
        config.server.tls.enabled = true;
        config.server.https_port = 0;
        assert!(matches!(config.validate(), Err(AppError::Config(_))));

        let mut config = AppConfig::default();
        config.server.tls.enabled = true;
        config.server.http_port = config.server.https_port;
        assert!(matches!(config.validate(), Err(AppError::Config(_))));
    }

    #[test]
    fn listen_addr_follows_tls_state() {
        let mut server = ServerConfig::default();
        assert_eq!(server.listen_addr().unwrap().to_string(), "127.0.0.1:80");

        server.host = " 0.0.0.0 ".to_string();
        assert_eq!(server.listen_addr().unwrap().to_string(), "0.0.0.0:80");

        server.host = "::1".to_string();
        assert_eq!(server.listen_addr().unwrap().to_string(), "[::1]:80");

        server.tls.enabled = true;
        assert_eq!(server.listen_addr().unwrap().to_string(), "[::1]:443");
    }

    #[test]
    fn rejects_incomplete_tls_settings() {
        let mut config = AppConfig::default();
        config.server.tls.enabled = true;
        assert!(matches!(config.validate(), Err(AppError::Config(_))));

        config.server.tls.cert = "missing.crt".to_string();
        config.server.tls.key = "missing.key".to_string();
        assert!(matches!(config.validate(), Err(AppError::Config(_))));
    }

    #[test]
    fn rejects_invalid_tmodloader_settings() {
        let mut config = AppConfig::default();
        config.tmodloader.stop_timeout_seconds = 0;
        assert!(matches!(config.validate(), Err(AppError::Config(_))));

        let mut config = AppConfig::default();
        config.tmodloader.console_buffer_lines = 0;
        assert!(matches!(config.validate(), Err(AppError::Config(_))));

        let mut config = AppConfig::default();
        config.tmodloader.server_dir = "missing-dir".to_string();
        assert!(matches!(config.validate(), Err(AppError::Config(_))));

        let mut config = AppConfig::default();
        config.tmodloader.args = vec!["bad\narg".to_string()];
        assert!(matches!(config.validate(), Err(AppError::Config(_))));
    }

    #[test]
    fn rejects_missing_tmodloader_files() {
        let mut config = AppConfig::default();
        let dir = env::temp_dir().join(format!("tmodix-dir-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        config.tmodloader.server_dir = dir.to_string_lossy().into_owned();
        assert!(matches!(config.validate(), Err(AppError::Config(_))));

        config.tmodloader.executable = dir.join("missing.exe").to_string_lossy().into_owned();
        assert!(matches!(config.validate(), Err(AppError::Config(_))));

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn resolves_relative_tmodloader_paths_from_config_dir() {
        let root = env::temp_dir().join(format!("tmodix-config-{}", Uuid::new_v4()));
        let server_dir = root.join("server");
        fs::create_dir_all(&server_dir).unwrap();
        fs::write(server_dir.join("run.sh"), "#!/bin/sh\n").unwrap();

        let path = root.join("config.toml");
        let mut config = AppConfig::default();
        config.auth.jwt_secret = generate_secret();
        config.tmodloader.server_dir = "server".to_string();
        config.tmodloader.executable = "run.sh".to_string();
        config.save_to(&path).unwrap();

        let loaded = AppConfig::load_from(&path).unwrap();
        assert!(Path::new(&loaded.tmodloader.server_dir).is_absolute());
        assert!(Path::new(&loaded.tmodloader.server_dir).is_dir());
        assert!(Path::new(&loaded.tmodloader.executable).is_file());
        assert_eq!(
            fs::canonicalize(Path::new(&loaded.tmodloader.executable)).unwrap(),
            fs::canonicalize(server_dir.join("run.sh")).unwrap()
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn migrates_legacy_args_and_serverconfig() {
        let root = env::temp_dir().join(format!("tmodix-migrate-{}", Uuid::new_v4()));
        let server_dir = root.join("server");
        fs::create_dir_all(&server_dir).unwrap();
        fs::write(server_dir.join("dotnet.exe"), "bin").unwrap();
        fs::write(
            server_dir.join("serverconfig.txt"),
            "priority=1\nport=9000\nmodpath=C:/Mods\ncustom=future\n# comment\n",
        )
        .unwrap();

        let path = root.join("config.toml");
        let raw = format!(
            "[auth]\njwt_secret = \"secret\"\n\n[tmodloader]\nserver_dir = \"{}\"\nexecutable = \"dotnet.exe\"\nargs = [\"tModLoader.dll\", \"-server\", \"-config\", \"serverconfig.txt\", \"-world\", \"Worlds/A.wld\", \"-port\", \"7000\", \"-secure\"]\n",
            server_dir.to_string_lossy().replace('\\', "/")
        );
        fs::write(&path, raw).unwrap();

        let loaded = AppConfig::load_from(&path).unwrap();
        assert!(loaded.tmodloader.args.is_empty());
        assert_eq!(
            loaded.tmodloader.launcher_args,
            vec!["tModLoader.dll".to_string(), "-server".to_string()]
        );
        assert_eq!(loaded.tmodloader.server.world, "Worlds/A.wld");
        assert_eq!(loaded.tmodloader.server.port, 7000);
        assert_eq!(loaded.tmodloader.server.priority, Some(1));
        assert!(loaded.tmodloader.server.secure);
        assert_eq!(
            loaded.tmodloader.server.extra_config,
            vec!["modpath=C:/Mods".to_string(), "custom=future".to_string()]
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn persists_server_settings_and_preserves_comments() {
        let root = env::temp_dir().join(format!("tmodix-save-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("config.toml");
        let raw = "# 顶部注释\n[auth]\njwt_secret = \"secret\"\n\n[tmodloader]\n# 保留此注释\nserver_dir = \"\"\nexecutable = \"\"\nargs = [\"tModLoader.dll\"]\n";
        fs::write(&path, raw).unwrap();

        let mut settings = ServerSettings {
            world: "C:/Worlds/Test.wld".to_string(),
            port: 7001,
            maxplayers: 16,
            steam: domain::TriState::Enabled,
            lobby: "friends".to_string(),
            ..ServerSettings::default()
        };
        settings.journey_permissions.godmode = Some(2);
        persist_server_settings(
            &path,
            &["tModLoader.dll".to_string(), "-server".to_string()],
            &[],
            &settings,
        )
        .unwrap();

        let written = fs::read_to_string(&path).unwrap();
        assert!(written.contains("# 顶部注释"));
        assert!(written.contains("# 保留此注释"));
        assert!(!written.contains("\nargs ="));
        assert!(written.contains("launcher_args ="));
        assert!(!written.contains("\n[journey_permissions]"));
        let server_pos = written.find("[tmodloader.server]").unwrap();
        let journey_pos = written.find("[tmodloader.server.journey_permissions]").unwrap();
        assert!(server_pos < journey_pos);

        let loaded = AppConfig::load_from(&path).unwrap();
        assert_eq!(loaded.tmodloader.server.port, 7001);
        assert_eq!(loaded.tmodloader.server.maxplayers, 16);
        assert_eq!(loaded.tmodloader.server.world, "C:/Worlds/Test.wld");
        assert_eq!(loaded.tmodloader.server.steam, domain::TriState::Enabled);
        assert_eq!(loaded.tmodloader.server.journey_permissions.godmode, Some(2));
        assert_eq!(
            loaded.tmodloader.launcher_args,
            vec!["tModLoader.dll".to_string(), "-server".to_string()]
        );

        fs::remove_dir_all(root).unwrap();
    }
}
