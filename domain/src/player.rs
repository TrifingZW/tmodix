use serde::{Deserialize, Serialize};

/// 在线玩家
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    /// 玩家名称（服务端控制台命令的操作标识）
    pub name: String,
}

/// 玩家快照来源
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerSource {
    /// 周期性查询
    Polled,
    /// 命令执行后刷新
    CommandResult,
    /// 管理员手动刷新
    ManualRefresh,
}

/// 玩家列表解析状态
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ParseStatus {
    /// 当前快照已失效或尚未解析
    #[default]
    Stale,
    /// 最近一次解析成功
    Ok,
    /// 最近一次解析失败，保留/显示旧状态
    Failed,
}

/// 在线玩家列表快照
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PlayerSnapshot {
    /// 在线玩家
    pub players: Vec<Player>,
    /// 最近一次成功解析时间（Unix 秒）
    pub updated_at: Option<i64>,
    /// 最近一次刷新来源
    pub source: Option<PlayerSource>,
    /// 解析状态
    pub parse_status: ParseStatus,
}
