use std::collections::BTreeMap;

pub use domain::{
    ArgKind, ArgSpec, ArgValue, Availability, BoolStyle, CommandSpec, ConsoleSnapshot, DangerLevel,
    LogLine, LogStream, ParseStatus, Player, PlayerSnapshot, PlayerSource, ProcessState,
    ProcessStatus, Readiness, ServerEvent,
};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg(feature = "ssr")]
use crate::error::IntoServerFn;

/// 设置页只读配置摘要
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsSummary {
    /// 是否已配置服务器目录与启动程序
    pub configured: bool,
    /// tModLoader 安装目录
    pub server_dir: String,
    /// 启动程序或脚本
    pub executable: String,
    /// 启动器参数
    pub launcher_args: Vec<String>,
    /// 高级附加命令行参数
    pub extra_args: Vec<String>,
    /// 生成的运行期服务端配置文件路径
    pub config_path: String,
    /// 启动 Tmodix 后自动启动服务器
    pub auto_start: bool,
    /// 异常退出后自动拉起
    pub restart_on_crash: bool,
    /// 连续失败重试上限
    pub max_restart_attempts: u32,
    /// 重试退避基数（秒）
    pub restart_backoff_seconds: u64,
    /// 优雅停止超时（秒）
    pub stop_timeout_seconds: u64,
    /// 启动就绪超时（秒）
    pub startup_timeout_seconds: u64,
    /// 玩家列表轮询间隔（秒）
    pub players_refresh_seconds: u64,
    /// 控制台历史行数
    pub console_buffer_lines: usize,
}

/// 获取服务器进程状态
#[server]
pub async fn get_server_status() -> Result<ProcessStatus, ServerFnError> {
    infra::context::require_admin().await.into_server_fn()?;
    let state = infra::context::state().into_server_fn()?;

    Ok(state.tmodloader.snapshot().status)
}

/// 启动服务器
#[server]
pub async fn start_server() -> Result<ProcessStatus, ServerFnError> {
    infra::context::require_admin().await.into_server_fn()?;
    let state = infra::context::state().into_server_fn()?;

    state.tmodloader.start().await.into_server_fn()
}

/// 停止服务器
#[server]
pub async fn stop_server() -> Result<ProcessStatus, ServerFnError> {
    infra::context::require_admin().await.into_server_fn()?;
    let state = infra::context::state().into_server_fn()?;

    state.tmodloader.stop().await.into_server_fn()
}

/// 重启服务器
#[server]
pub async fn restart_server() -> Result<ProcessStatus, ServerFnError> {
    infra::context::require_admin().await.into_server_fn()?;
    let state = infra::context::state().into_server_fn()?;

    state.tmodloader.restart().await.into_server_fn()
}

/// 获取控制台、状态与玩家的当前快照
#[server]
pub async fn get_console_snapshot() -> Result<ConsoleSnapshot, ServerFnError> {
    infra::context::require_admin().await.into_server_fn()?;
    let state = infra::context::state().into_server_fn()?;

    Ok(state.tmodloader.snapshot())
}

/// 获取命令能力目录
#[server]
pub async fn get_command_catalog() -> Result<Vec<CommandSpec>, ServerFnError> {
    infra::context::require_admin().await.into_server_fn()?;

    Ok(domain::builtin_commands())
}

/// 获取玩家列表快照
#[server]
pub async fn get_player_snapshot() -> Result<PlayerSnapshot, ServerFnError> {
    infra::context::require_admin().await.into_server_fn()?;
    let state = infra::context::state().into_server_fn()?;

    Ok(state.tmodloader.snapshot().players)
}

/// 主动刷新玩家列表
#[server]
pub async fn refresh_players() -> Result<PlayerSnapshot, ServerFnError> {
    infra::context::require_admin().await.into_server_fn()?;
    let state = infra::context::state().into_server_fn()?;

    state.tmodloader.refresh_players().await.into_server_fn()
}

/// 发送原始控制台命令
#[server]
pub async fn send_raw_command(command: String) -> Result<ProcessStatus, ServerFnError> {
    infra::context::require_admin().await.into_server_fn()?;
    let state = infra::context::state().into_server_fn()?;

    let line =
        domain::sanitize_raw_command(&command).map_err(infra::AppError::from).into_server_fn()?;
    let specs = domain::builtin_commands();
    let display = domain::mask_raw_command(&line, &specs);

    state.tmodloader.send_command(line, display, false, false).await.into_server_fn()
}

/// 按能力目录校验参数并执行命令
#[server(input = server_fn::codec::Json)]
pub async fn execute_capability(
    command_id: String,
    args: BTreeMap<String, ArgValue>,
) -> Result<ProcessStatus, ServerFnError> {
    infra::context::require_admin().await.into_server_fn()?;
    let state = infra::context::state().into_server_fn()?;

    let specs = domain::builtin_commands();
    let spec = domain::find_command(&specs, &command_id)
        .ok_or_else(|| infra::AppError::from(domain::DomainError::NotFound("命令能力")))
        .into_server_fn()?;

    let snapshot = state.tmodloader.snapshot();
    let mut online_check: Result<(), infra::AppError> = Ok(());
    for value in args.values() {
        if let ArgValue::Player(name) = value {
            let name = name.trim();
            if !snapshot.players.players.iter().any(|player| player.name == name) {
                online_check =
                    Err(domain::DomainError::InvalidInput(format!("玩家不在线：{name}")).into());
                break;
            }
        }
    }
    online_check.into_server_fn()?;

    let line =
        domain::build_command(spec, &args).map_err(infra::AppError::from).into_server_fn()?;
    let display = domain::mask_raw_command(&line, &specs);
    let requires_running = matches!(spec.availability, Availability::Running);
    let refresh_players = matches!(spec.command.as_str(), "kick" | "ban");

    state
        .tmodloader
        .send_command(line, display, requires_running, refresh_players)
        .await
        .into_server_fn()
}

/// 获取只读设置摘要
#[server]
pub async fn get_settings_summary() -> Result<SettingsSummary, ServerFnError> {
    infra::context::require_admin().await.into_server_fn()?;
    let state = infra::context::state().into_server_fn()?;
    let config = state.config.tmodloader.clone();

    Ok(SettingsSummary {
        configured: config.is_configured(),
        server_dir: config.server_dir,
        executable: config.executable,
        launcher_args: config.launcher_args,
        extra_args: config.extra_args,
        config_path: state.server_config.runtime_config_path().to_string_lossy().into_owned(),
        auto_start: config.auto_start,
        restart_on_crash: config.restart_on_crash,
        max_restart_attempts: config.max_restart_attempts,
        restart_backoff_seconds: config.restart_backoff_seconds,
        stop_timeout_seconds: config.stop_timeout_seconds,
        startup_timeout_seconds: config.startup_timeout_seconds,
        players_refresh_seconds: config.players_refresh_seconds,
        console_buffer_lines: config.console_buffer_lines,
    })
}
