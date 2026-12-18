use serde::{Deserialize, Serialize};

/// 服务端进程状态
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProcessState {
    /// 已停止
    #[default]
    Stopped,
    /// 正在启动
    Starting,
    /// 运行中
    Running,
    /// 正在停止
    Stopping,
    /// 正在重启
    Restarting,
    /// 异常退出，等待自动重启或人工处理
    Crashed,
    /// 启动或重试失败，等待人工处理
    Failed,
}

/// 启动就绪判定方式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Readiness {
    /// 通过输出标记确认就绪
    Confirmed,
    /// 达到启动等待上限后按存活状态兜底
    TimedOut,
}

/// 服务端进程状态快照
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProcessStatus {
    /// 当前状态
    pub state: ProcessState,
    /// 子进程 PID
    pub pid: Option<u32>,
    /// 最近一次启动时间（Unix 秒）
    pub started_at: Option<i64>,
    /// 最近一次退出码
    pub exit_code: Option<i32>,
    /// 最近一次错误或状态说明
    pub detail: Option<String>,
    /// 启动就绪判定结果
    pub readiness: Option<Readiness>,
    /// 连续自动重启次数
    pub restart_attempts: u32,
    /// 下次自动重试时间（Unix 秒）
    pub next_retry_at: Option<i64>,
}

impl ProcessStatus {
    /// 是否允许能力表单执行（要求进程处于运行状态）
    pub fn is_running(&self) -> bool {
        self.state == ProcessState::Running
    }

    /// 是否允许写入原始控制台输入（启动中或运行中）
    pub fn accepts_console_input(&self) -> bool {
        matches!(self.state, ProcessState::Starting | ProcessState::Running)
    }

    /// 是否处于活动状态（启动中、运行中、停止中或重启中）
    pub fn is_active(&self) -> bool {
        matches!(
            self.state,
            ProcessState::Starting
                | ProcessState::Running
                | ProcessState::Stopping
                | ProcessState::Restarting
        )
    }
}
