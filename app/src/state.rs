use api::{
    tmodloader::{CommandSpec, LogLine, PlayerSnapshot, ProcessStatus, ServerEvent},
    user::CurrentUser,
};
use leptos::prelude::*;

/// 客户端日志显示上限
#[allow(dead_code)]
const MAX_CLIENT_LOGS: usize = 2000;

/// 认证状态
#[derive(Debug, Clone, PartialEq)]
pub enum AuthState {
    Loading,
    Authenticated(CurrentUser),
    Unauthenticated,
}

/// 认证状态存储
#[derive(Clone, Copy)]
pub struct AuthStore {
    pub state: RwSignal<AuthState>,
}

impl AuthStore {
    pub fn new() -> Self {
        Self {
            state: RwSignal::new(AuthState::Loading),
        }
    }

    pub fn logout_local(&self) {
        self.state.set(AuthState::Unauthenticated);
    }
}

impl Default for AuthStore {
    fn default() -> Self {
        Self::new()
    }
}

/// 顶部消息条状态
#[derive(Clone, Copy)]
pub struct Feedback {
    pub message: RwSignal<Option<String>>,
    pub is_error: RwSignal<bool>,
}

impl Feedback {
    pub fn new() -> Self {
        Self {
            message: RwSignal::new(None),
            is_error: RwSignal::new(false),
        }
    }

    pub fn show(&self, message: impl Into<String>) {
        self.is_error.set(false);
        self.message.set(Some(message.into()));
    }

    pub fn show_error(&self, message: impl Into<String>) {
        self.is_error.set(true);
        self.message.set(Some(message.into()));
    }

    pub fn clear(&self) {
        self.message.set(None);
    }
}

impl Default for Feedback {
    fn default() -> Self {
        Self::new()
    }
}

/// 实时连接状态
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectionState {
    #[default]
    Connecting,
    Connected,
    Reconnecting,
    Closed,
}

/// SSE 实时数据存储
#[derive(Clone, Copy)]
pub struct LiveStore {
    pub connection: RwSignal<ConnectionState>,
    pub loaded: RwSignal<bool>,
    pub status: RwSignal<ProcessStatus>,
    pub logs: RwSignal<Vec<LogLine>>,
    pub players: RwSignal<PlayerSnapshot>,
    pub seq: RwSignal<u64>,
}

impl LiveStore {
    pub fn new() -> Self {
        Self {
            connection: RwSignal::new(ConnectionState::Connecting),
            loaded: RwSignal::new(false),
            status: RwSignal::new(ProcessStatus::default()),
            logs: RwSignal::new(Vec::new()),
            players: RwSignal::new(PlayerSnapshot::default()),
            seq: RwSignal::new(0),
        }
    }

    /// 应用来自 SSE 的事件，按序号去重并限制日志缓冲
    #[allow(dead_code)]
    pub fn apply(&self, event: ServerEvent) {
        match event {
            ServerEvent::Snapshot {
                seq,
                status,
                logs,
                players,
            } => {
                let mut logs = logs;
                if logs.len() > MAX_CLIENT_LOGS {
                    let overflow = logs.len() - MAX_CLIENT_LOGS;
                    logs.drain(..overflow);
                }
                self.seq.set(seq);
                self.status.set(status);
                self.logs.set(logs);
                self.players.set(players);
                self.loaded.set(true);
            }
            ServerEvent::Log {
                seq,
                timestamp,
                stream,
                text,
            } => {
                if seq <= self.seq.get_untracked() {
                    return;
                }
                self.seq.set(seq);
                self.logs.update(|logs| {
                    logs.push(LogLine {
                        seq,
                        timestamp,
                        stream,
                        text,
                    });
                    if logs.len() > MAX_CLIENT_LOGS {
                        let overflow = logs.len() - MAX_CLIENT_LOGS;
                        logs.drain(..overflow);
                    }
                });
            }
            ServerEvent::Status {
                seq,
                status,
            } => {
                if seq <= self.seq.get_untracked() {
                    return;
                }
                self.seq.set(seq);
                self.status.set(status);
            }
            ServerEvent::Players {
                seq,
                players,
            } => {
                if seq <= self.seq.get_untracked() {
                    return;
                }
                self.seq.set(seq);
                self.players.set(players);
            }
        }
    }

    pub fn reset(&self) {
        self.loaded.set(false);
        self.status.set(ProcessStatus::default());
        self.logs.set(Vec::new());
        self.players.set(PlayerSnapshot::default());
        self.seq.set(0);
    }
}

impl Default for LiveStore {
    fn default() -> Self {
        Self::new()
    }
}

/// 命令能力目录缓存
#[derive(Clone, Copy)]
pub struct CatalogStore {
    pub items: RwSignal<Option<Vec<CommandSpec>>>,
    pub error: RwSignal<Option<String>>,
    pub loading: RwSignal<bool>,
}

impl CatalogStore {
    pub fn new() -> Self {
        Self {
            items: RwSignal::new(None),
            error: RwSignal::new(None),
            loading: RwSignal::new(false),
        }
    }

    /// 首次使用时加载能力目录
    #[allow(dead_code)]
    pub fn ensure_loaded(&self) {
        #[cfg(target_arch = "wasm32")]
        {
            if self.items.get_untracked().is_none()
                && self.error.get_untracked().is_none()
                && !self.loading.get_untracked()
            {
                self.fetch();
            }
        }
    }

    /// 重新请求能力目录
    pub fn fetch(&self) {
        #[cfg(target_arch = "wasm32")]
        {
            if self.loading.get_untracked() {
                return;
            }
            self.loading.set(true);
            self.error.set(None);
            let store = *self;
            leptos::task::spawn_local(async move {
                match api::tmodloader::get_command_catalog().await {
                    Ok(items) => store.items.set(Some(items)),
                    Err(error) => store.error.set(Some(error_message(error))),
                }
                store.loading.set(false);
            });
        }
    }
}

impl Default for CatalogStore {
    fn default() -> Self {
        Self::new()
    }
}

/// 从 Server Function 错误中提取面向用户的提示
pub fn error_message(error: ServerFnError) -> String {
    match error {
        ServerFnError::ServerError(message) => message,
        ServerFnError::Request(message) => format!("网络请求失败：{message}"),
        other => other.to_string(),
    }
}

/// 统一处理 Server Function 错误与登录态失效
pub fn handle_error(error: ServerFnError, feedback: &Feedback, auth: &AuthStore) {
    let message = error_message(error);
    if matches!(message.as_str(), "未提供授权令牌" | "无效的授权令牌" | "无权执行该操作")
    {
        auth.logout_local();
        feedback.show_error("会话已过期或无权操作，请重新登录");
    } else {
        feedback.show_error(message);
    }
}

/// 格式化时间（时:分:秒）
pub fn format_time(timestamp: i64) -> String {
    time::OffsetDateTime::from_unix_timestamp(timestamp)
        .ok()
        .and_then(|datetime| {
            use time::macros::format_description;
            datetime.format(&format_description!("[hour]:[minute]:[second]")).ok()
        })
        .unwrap_or_else(|| "--:--:--".to_string())
}

/// 格式化日期时间（本地时区）
pub fn format_datetime(timestamp: i64) -> String {
    time::OffsetDateTime::from_unix_timestamp(timestamp)
        .ok()
        .map(|datetime| {
            let offset = time::OffsetDateTime::now_local()
                .map(|now| now.offset())
                .unwrap_or(time::UtcOffset::UTC);
            datetime.to_offset(offset)
        })
        .and_then(|datetime| {
            use time::macros::format_description;
            datetime
                .format(&format_description!("[year]-[month]-[day] [hour]:[minute]:[second]"))
                .ok()
        })
        .unwrap_or_else(|| "未知".to_string())
}

/// 计算可读运行时长
pub fn format_uptime(started_at: i64) -> String {
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let seconds = now.saturating_sub(started_at).max(0) as u64;
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    let secs = seconds % 60;

    if days > 0 {
        format!("{days} 天 {hours} 小时 {minutes} 分")
    } else if hours > 0 {
        format!("{hours} 小时 {minutes} 分")
    } else if minutes > 0 {
        format!("{minutes} 分 {secs} 秒")
    } else {
        format!("{secs} 秒")
    }
}
