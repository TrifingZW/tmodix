use serde::{Deserialize, Serialize};

use crate::{player::PlayerSnapshot, process::ProcessStatus};

/// 日志行来源
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogStream {
    /// 标准输出
    Stdout,
    /// 标准错误
    Stderr,
    /// Tmodix 系统提示
    System,
}

/// 控制台日志行
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLine {
    /// 全局递增事件序号
    pub seq: u64,
    /// 时间戳（Unix 秒）
    pub timestamp: i64,
    /// 输出流来源
    pub stream: LogStream,
    /// 展示文本
    pub text: String,
}

/// 控制台与状态快照
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ConsoleSnapshot {
    /// 最新事件序号
    pub seq: u64,
    /// 进程状态
    pub status: ProcessStatus,
    /// 最近日志行
    pub logs: Vec<LogLine>,
    /// 玩家列表快照
    pub players: PlayerSnapshot,
}

/// SSE 实时事件
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerEvent {
    /// 连接建立时的完整快照
    Snapshot {
        seq: u64,
        status: ProcessStatus,
        logs: Vec<LogLine>,
        players: PlayerSnapshot,
    },
    /// 新增日志行
    Log {
        seq: u64,
        timestamp: i64,
        stream: LogStream,
        text: String,
    },
    /// 进程状态变化
    Status {
        seq: u64,
        status: ProcessStatus,
    },
    /// 玩家快照变化
    Players {
        seq: u64,
        players: PlayerSnapshot,
    },
}
