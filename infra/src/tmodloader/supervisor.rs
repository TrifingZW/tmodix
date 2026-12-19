use std::{
    collections::VecDeque,
    sync::{Arc, RwLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use domain::{
    ConsoleSnapshot, DomainError, LogLine, LogStream, ParseStatus, Player, PlayerSnapshot,
    PlayerSource, ProcessState, ProcessStatus, Readiness, ServerEvent, ServerSettings,
    build_launch_plan,
    command::{normalize_console_line, parse_player_line, parse_players_summary},
};
use tokio::{
    io::AsyncWriteExt,
    process::ChildStdin,
    sync::{broadcast, mpsc, oneshot},
    time::Instant,
};

use crate::{
    config::TmodloaderConfig,
    error::AppError,
    tmodloader::{
        log::ConsoleLog,
        process::{ProcessEvent, kill_process_tree, spawn_process, write_generated_config},
    },
};

/// 广播通道容量：需覆盖 tModLoader 启动阶段的大量日志输出
const BROADCAST_CAPACITY: usize = 16_384;
/// 稳定运行后重置重试计数的等待时间
const STABLE_RESET_SECONDS: u64 = 60;
/// 发送 save 与 exit 之间的间隔
const SAVE_EXIT_DELAY_MS: u64 = 500;
/// 自动重启退避上限（秒）
const MAX_BACKOFF_SECONDS: u64 = 300;
/// 玩家查询等待上限
const PLAYER_QUERY_TIMEOUT_MS: u64 = 3000;

/// 监管器操作句柄
#[derive(Clone)]
pub struct TmodloaderHandle {
    tx: mpsc::Sender<ActorCommand>,
    shared: Arc<RwLock<SharedState>>,
    events: broadcast::Sender<ServerEvent>,
}

struct SharedState {
    seq: u64,
    status: ProcessStatus,
    logs: VecDeque<LogLine>,
    players: PlayerSnapshot,
    applied_revision: u64,
}

struct ProcessHandle {
    stdin: ChildStdin,
    pid: u32,
}

enum ActorCommand {
    Start(oneshot::Sender<Result<ProcessStatus, AppError>>),
    Stop(oneshot::Sender<Result<ProcessStatus, AppError>>),
    Restart(oneshot::Sender<Result<ProcessStatus, AppError>>),
    Send {
        text: String,
        display: String,
        requires_running: bool,
        refresh_players: bool,
        reply: oneshot::Sender<Result<ProcessStatus, AppError>>,
    },
    RefreshPlayers {
        reply: oneshot::Sender<Result<PlayerSnapshot, AppError>>,
    },
    UpdateServerSettings {
        settings: Box<ServerSettings>,
        revision: u64,
        reply: oneshot::Sender<Result<(), AppError>>,
    },
    Close {
        reply: oneshot::Sender<()>,
    },
}

#[derive(Clone, Copy)]
enum StopPhase {
    Saving {
        exit_at: Instant,
    },
    Exiting {
        kill_at: Instant,
        killed: bool,
    },
}

struct PendingPlayers {
    collected: Vec<String>,
    deadline: Instant,
    source: PlayerSource,
    waiter: Option<oneshot::Sender<Result<PlayerSnapshot, AppError>>>,
}

struct Actor {
    config: TmodloaderConfig,
    shared: Arc<RwLock<SharedState>>,
    events: broadcast::Sender<ServerEvent>,
    proc_tx: mpsc::Sender<ProcessEvent>,
    log_writer: ConsoleLog,
    generation: u64,
    seq: u64,
    status: ProcessStatus,
    logs: VecDeque<LogLine>,
    players: PlayerSnapshot,
    process: Option<ProcessHandle>,
    pending_restart: bool,
    stop_phase: Option<StopPhase>,
    start_deadline: Option<Instant>,
    stable_reset_at: Option<Instant>,
    retry_at: Option<Instant>,
    next_players_poll: Option<Instant>,
    pending_players: Option<PendingPlayers>,
    settings: ServerSettings,
    settings_revision: u64,
    applied_revision: u64,
}

impl TmodloaderHandle {
    /// 创建监管器并启动后台 actor
    pub fn spawn(config: TmodloaderConfig) -> Self {
        let (tx, commands) = mpsc::channel(64);
        let (events, _) = broadcast::channel(BROADCAST_CAPACITY);
        let shared = Arc::new(RwLock::new(SharedState {
            seq: 0,
            status: ProcessStatus::default(),
            logs: VecDeque::new(),
            players: PlayerSnapshot::default(),
            applied_revision: 0,
        }));

        let settings = config.server.clone();
        let (proc_tx, proc_rx) = mpsc::channel(1024);
        let actor = Actor {
            config,
            shared: shared.clone(),
            events: events.clone(),
            proc_tx,
            log_writer: ConsoleLog::new(),
            generation: 0,
            seq: 0,
            status: ProcessStatus::default(),
            logs: VecDeque::new(),
            players: PlayerSnapshot::default(),
            process: None,
            pending_restart: false,
            stop_phase: None,
            start_deadline: None,
            stable_reset_at: None,
            retry_at: None,
            next_players_poll: None,
            pending_players: None,
            settings,
            settings_revision: 0,
            applied_revision: 0,
        };

        tokio::spawn(actor.run(commands, proc_rx));
        Self {
            tx,
            shared,
            events,
        }
    }

    /// 获取当前控制台与状态快照
    pub fn snapshot(&self) -> ConsoleSnapshot {
        let shared = self.shared.read().unwrap_or_else(|error| error.into_inner());
        ConsoleSnapshot {
            seq: shared.seq,
            status: shared.status.clone(),
            logs: shared.logs.iter().cloned().collect(),
            players: shared.players.clone(),
        }
    }

    /// 订阅事件并返回当前快照（先订阅再取快照，避免漏事件）
    pub fn subscribe_with_snapshot(&self) -> (broadcast::Receiver<ServerEvent>, ConsoleSnapshot) {
        let receiver = self.events.subscribe();
        let snapshot = self.snapshot();
        (receiver, snapshot)
    }

    /// 启动服务器
    pub async fn start(&self) -> Result<ProcessStatus, AppError> {
        self.request(ActorCommand::Start).await
    }

    /// 停止服务器
    pub async fn stop(&self) -> Result<ProcessStatus, AppError> {
        self.request(ActorCommand::Stop).await
    }

    /// 重启服务器
    pub async fn restart(&self) -> Result<ProcessStatus, AppError> {
        self.request(ActorCommand::Restart).await
    }

    /// 发送控制台命令
    pub async fn send_command(
        &self,
        text: String,
        display: String,
        requires_running: bool,
        refresh_players: bool,
    ) -> Result<ProcessStatus, AppError> {
        self.request(|reply| ActorCommand::Send {
            text,
            display,
            requires_running,
            refresh_players,
            reply,
        })
        .await
    }

    /// 查询在线玩家
    pub async fn refresh_players(&self) -> Result<PlayerSnapshot, AppError> {
        self.request(|reply| ActorCommand::RefreshPlayers {
            reply,
        })
        .await
    }

    /// 获取当前已应用到启动快照的配置修订号
    pub fn applied_revision(&self) -> u64 {
        let shared = self.shared.read().unwrap_or_else(|error| error.into_inner());
        shared.applied_revision
    }

    /// 更新后续启动使用的服务端配置（不影响正在运行的进程）
    pub async fn update_server_settings(
        &self,
        settings: ServerSettings,
        revision: u64,
    ) -> Result<(), AppError> {
        self.request(|reply| ActorCommand::UpdateServerSettings {
            settings: Box::new(settings),
            revision,
            reply,
        })
        .await
    }

    /// 优雅停止监管器并退出 actor
    pub async fn shutdown(&self, timeout: Duration) {
        let _ = self.stop().await;

        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            let status = self.snapshot().status;
            if matches!(status.state, ProcessState::Stopped | ProcessState::Failed) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        let (reply, receiver) = oneshot::channel();
        if self
            .tx
            .send(ActorCommand::Close {
                reply,
            })
            .await
            .is_ok()
        {
            let _ = tokio::time::timeout(Duration::from_secs(2), receiver).await;
        }
    }

    async fn request<T>(
        &self,
        make: impl FnOnce(oneshot::Sender<Result<T, AppError>>) -> ActorCommand,
    ) -> Result<T, AppError> {
        let (reply, receiver) = oneshot::channel();
        self.tx
            .send(make(reply))
            .await
            .map_err(|_| AppError::Internal("监管器不可用".to_string()))?;
        receiver.await.map_err(|_| AppError::Internal("监管器响应丢失".to_string()))?
    }
}

impl Actor {
    async fn run(
        mut self,
        mut commands: mpsc::Receiver<ActorCommand>,
        mut process_rx: mpsc::Receiver<ProcessEvent>,
    ) {
        loop {
            let deadline = self.next_deadline();
            let deadline_fut = async {
                match deadline {
                    Some(time) => tokio::time::sleep_until(time).await,
                    None => std::future::pending::<()>().await,
                }
            };

            tokio::select! {
                biased;

                command = commands.recv() => match command {
                    Some(command) => {
                        if self.handle_command(command).await {
                            break;
                        }
                    }
                    None => break,
                },

                event = process_rx.recv() => {
                    if let Some(event) = event {
                        self.handle_process_event(event).await;
                    }
                }

                _ = deadline_fut => self.handle_deadlines().await,
            }
        }
    }

    async fn handle_command(&mut self, command: ActorCommand) -> bool {
        match command {
            ActorCommand::Start(reply) => {
                let result = self.handle_start().await;
                let _ = reply.send(result);
            }
            ActorCommand::Stop(reply) => {
                let result = self.handle_stop().await;
                let _ = reply.send(result);
            }
            ActorCommand::Restart(reply) => {
                let result = self.handle_restart().await;
                let _ = reply.send(result);
            }
            ActorCommand::Send {
                text,
                display,
                requires_running,
                refresh_players,
                reply,
            } => {
                let result =
                    self.handle_send(text, display, requires_running, refresh_players).await;
                let _ = reply.send(result);
            }
            ActorCommand::RefreshPlayers {
                reply,
            } => {
                self.handle_refresh_players(reply).await;
            }
            ActorCommand::UpdateServerSettings {
                settings,
                revision,
                reply,
            } => {
                self.settings = *settings;
                self.settings_revision = revision;
                let _ = reply.send(Ok(()));
            }
            ActorCommand::Close {
                reply,
            } => {
                self.handle_close().await;
                let _ = reply.send(());
                return true;
            }
        }

        false
    }

    async fn handle_process_event(&mut self, event: ProcessEvent) {
        match event {
            ProcessEvent::Output {
                generation,
                stream,
                text,
            } if generation == self.generation => self.handle_output(stream, text),
            ProcessEvent::Exited {
                generation,
                code,
            } if generation == self.generation => {
                self.handle_exit(code).await;
            }
            _ => {}
        }
    }

    async fn handle_start(&mut self) -> Result<ProcessStatus, AppError> {
        if !self.config.is_configured() {
            return Err(DomainError::NotConfigured.into());
        }

        match self.status.state {
            ProcessState::Starting | ProcessState::Running => return Ok(self.status.clone()),
            ProcessState::Stopping | ProcessState::Restarting => {
                return Err(DomainError::Conflict("服务器正在停止或重启".to_string()).into());
            }
            ProcessState::Stopped | ProcessState::Crashed | ProcessState::Failed => {}
        }

        self.status.restart_attempts = 0;
        self.status.next_retry_at = None;
        self.retry_at = None;
        self.release_stale_process();
        self.launch().await?;
        Ok(self.status.clone())
    }

    async fn handle_stop(&mut self) -> Result<ProcessStatus, AppError> {
        match self.status.state {
            ProcessState::Stopped => Ok(self.status.clone()),
            ProcessState::Starting | ProcessState::Running => {
                self.begin_stop(false).await?;
                Ok(self.status.clone())
            }
            ProcessState::Stopping => Ok(self.status.clone()),
            ProcessState::Restarting => {
                self.pending_restart = false;
                self.status.state = ProcessState::Stopping;
                self.emit_status();
                Ok(self.status.clone())
            }
            ProcessState::Crashed | ProcessState::Failed => {
                self.reset_to_stopped();
                Ok(self.status.clone())
            }
        }
    }

    async fn handle_restart(&mut self) -> Result<ProcessStatus, AppError> {
        if !self.config.is_configured() {
            return Err(DomainError::NotConfigured.into());
        }

        match self.status.state {
            ProcessState::Stopped | ProcessState::Crashed | ProcessState::Failed => {
                self.status.restart_attempts = 0;
                self.status.next_retry_at = None;
                self.retry_at = None;
                self.release_stale_process();
                self.launch().await?;
                Ok(self.status.clone())
            }
            ProcessState::Starting | ProcessState::Running => {
                self.begin_stop(true).await?;
                Ok(self.status.clone())
            }
            ProcessState::Restarting => Ok(self.status.clone()),
            ProcessState::Stopping => {
                Err(DomainError::Conflict("服务器正在停止".to_string()).into())
            }
        }
    }

    async fn handle_send(
        &mut self,
        text: String,
        display: String,
        requires_running: bool,
        refresh_players: bool,
    ) -> Result<ProcessStatus, AppError> {
        if requires_running && self.status.state != ProcessState::Running {
            return Err(DomainError::ServerNotRunning.into());
        }
        if !self.status.accepts_console_input() || self.process.is_none() {
            return Err(DomainError::ServerNotRunning.into());
        }

        self.write_line(&text).await?;
        self.emit_log(LogStream::System, format!("> {display}"));

        if text.trim().eq_ignore_ascii_case("playing") {
            if self.status.state == ProcessState::Running && self.pending_players.is_none() {
                self.pending_players = Some(PendingPlayers {
                    collected: Vec::new(),
                    deadline: Instant::now() + Duration::from_millis(PLAYER_QUERY_TIMEOUT_MS),
                    source: PlayerSource::CommandResult,
                    waiter: None,
                });
            }
        } else if refresh_players && self.status.state == ProcessState::Running {
            self.schedule_player_refresh(Duration::from_millis(300));
        }

        Ok(self.status.clone())
    }

    async fn handle_refresh_players(
        &mut self,
        reply: oneshot::Sender<Result<PlayerSnapshot, AppError>>,
    ) {
        if self.status.state != ProcessState::Running {
            let _ = reply.send(Err(DomainError::ServerNotRunning.into()));
            return;
        }
        if self.pending_players.is_some() {
            let _ = reply.send(Ok(self.players.clone()));
            return;
        }

        if let Err(error) = self.write_line("playing").await {
            let _ = reply.send(Err(error));
            return;
        }
        self.emit_log(LogStream::System, "> playing".to_string());
        self.pending_players = Some(PendingPlayers {
            collected: Vec::new(),
            deadline: Instant::now() + Duration::from_millis(PLAYER_QUERY_TIMEOUT_MS),
            source: PlayerSource::ManualRefresh,
            waiter: Some(reply),
        });
    }

    async fn handle_close(&mut self) {
        if let Some(process) = self.process.as_ref() {
            kill_process_tree(process.pid).await;
        }
        self.process = None;
        self.stop_phase = None;
        if let Some(pending) = self.pending_players.take()
            && let Some(waiter) = pending.waiter
        {
            let _ = waiter.send(Err(DomainError::ServerNotRunning.into()));
        }
    }

    async fn launch(&mut self) -> Result<(), AppError> {
        self.status = ProcessStatus {
            state: ProcessState::Starting,
            pid: None,
            started_at: Some(unix_now()),
            exit_code: None,
            detail: None,
            readiness: None,
            restart_attempts: self.status.restart_attempts,
            next_retry_at: None,
        };
        self.process = None;
        self.stop_phase = None;
        self.pending_restart = false;
        self.retry_at = None;
        self.stable_reset_at = None;
        self.next_players_poll = None;
        self.start_deadline =
            Some(Instant::now() + Duration::from_secs(self.config.startup_timeout_seconds));

        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        let config_path = self.config.runtime_dir.join("serverconfig.generated.txt");
        let launch_result: Result<(u32, ChildStdin, std::path::PathBuf), AppError> = async {
            let plan = build_launch_plan(
                &self.settings,
                &self.config.launcher_args,
                &self.config.extra_args,
                &config_path,
            )
            .map_err(AppError::from)?;
            write_generated_config(&config_path, &plan.config_content).await?;
            let (pid, stdin) =
                spawn_process(&self.config, &plan.argv, generation, self.proc_tx.clone()).await?;
            Ok((pid, stdin, config_path))
        }
        .await;

        match launch_result {
            Ok((pid, stdin, config_path)) => {
                self.process = Some(ProcessHandle {
                    stdin,
                    pid,
                });
                self.status.pid = Some(pid);
                self.applied_revision = self.settings_revision;
                {
                    let mut shared = self.shared.write().unwrap_or_else(|error| error.into_inner());
                    shared.applied_revision = self.applied_revision;
                }
                self.emit_status();
                self.emit_log(
                    LogStream::System,
                    format!("已生成服务端配置：{}", config_path.display()),
                );
                self.emit_log(LogStream::System, format!("已启动 tModLoader 进程（PID {pid}）"));
                Ok(())
            }
            Err(error) => {
                tracing::error!(?error, "启动 tModLoader 失败");
                self.start_deadline = None;
                self.status.state = ProcessState::Failed;
                self.status.pid = None;
                self.status.detail = Some("启动失败，请检查 tModLoader 配置与日志".to_string());
                self.emit_status();
                self.emit_log(LogStream::System, format!("启动 tModLoader 失败：{error}"));
                Err(error)
            }
        }
    }

    async fn begin_stop(&mut self, restart_after: bool) -> Result<(), AppError> {
        self.pending_restart = restart_after;
        self.status.state = if restart_after {
            ProcessState::Restarting
        } else {
            ProcessState::Stopping
        };
        self.status.readiness = None;
        self.status.detail = None;
        self.status.next_retry_at = None;
        self.retry_at = None;
        self.start_deadline = None;
        self.stable_reset_at = None;
        self.next_players_poll = None;
        self.emit_status();

        if let Err(error) = self.write_line("save").await {
            tracing::warn!(?error, "发送 save 命令失败");
        }
        self.emit_log(LogStream::System, "> save".to_string());
        self.stop_phase = Some(StopPhase::Saving {
            exit_at: Instant::now() + Duration::from_millis(SAVE_EXIT_DELAY_MS),
        });

        Ok(())
    }

    async fn write_line(&mut self, line: &str) -> Result<(), AppError> {
        let Some(process) = self.process.as_mut() else {
            return Err(DomainError::ServerNotRunning.into());
        };

        process
            .stdin
            .write_all(&encode_console_line(line))
            .await
            .map_err(|error| AppError::Process(format!("写入控制台失败：{error}")))?;
        process
            .stdin
            .flush()
            .await
            .map_err(|error| AppError::Process(format!("刷新控制台失败：{error}")))?;

        Ok(())
    }

    fn handle_output(&mut self, stream: LogStream, text: String) {
        let ready = looks_ready(&text);
        self.emit_log(stream, text.clone());

        if self.status.state == ProcessState::Starting && ready && self.process.is_some() {
            self.status.state = ProcessState::Running;
            self.status.readiness = Some(Readiness::Confirmed);
            self.start_deadline = None;
            self.stable_reset_at = Some(Instant::now() + Duration::from_secs(STABLE_RESET_SECONDS));
            self.next_players_poll =
                Some(Instant::now() + Duration::from_secs(self.config.players_refresh_seconds));
            self.emit_status();
        }

        self.feed_player_line(&text);
    }

    async fn handle_exit(&mut self, code: Option<i32>) {
        if self.process.take().is_none() {
            return;
        }

        self.start_deadline = None;
        self.stable_reset_at = None;
        self.next_players_poll = None;
        self.fail_pending_players();
        self.mark_players_stale();

        let was_restarting = self.pending_restart && self.status.state == ProcessState::Restarting;

        if was_restarting {
            self.pending_restart = false;
            self.status.exit_code = code;
            self.status.pid = None;
            self.emit_log(LogStream::System, "tModLoader 已停止，正在重启".to_string());
            if let Err(error) = self.launch().await {
                tracing::error!(?error, "重启 tModLoader 失败");
            }
            return;
        }

        if self.status.state == ProcessState::Stopping {
            self.pending_restart = false;
            self.stop_phase = None;
            self.status.state = ProcessState::Stopped;
            self.status.pid = None;
            self.status.exit_code = code;
            self.status.readiness = None;
            self.status.detail = None;
            self.status.next_retry_at = None;
            self.status.restart_attempts = 0;
            self.emit_status();
            self.emit_log(LogStream::System, "服务器已停止".to_string());
            return;
        }

        self.handle_crash(code).await;
    }

    async fn handle_crash(&mut self, code: Option<i32>) {
        self.process = None;
        self.stop_phase = None;
        self.pending_restart = false;
        self.retry_at = None;
        self.start_deadline = None;
        self.stable_reset_at = None;
        self.next_players_poll = None;

        self.status.state = ProcessState::Crashed;
        self.status.pid = None;
        self.status.exit_code = code;
        self.status.readiness = None;
        self.status.next_retry_at = None;
        self.status.detail = Some("进程异常退出".to_string());
        self.emit_status();
        self.emit_log(
            LogStream::System,
            format!(
                "tModLoader 异常退出（退出码：{}）",
                code.map(|value| value.to_string()).unwrap_or_else(|| "未知".to_string())
            ),
        );

        if !self.config.restart_on_crash {
            return;
        }

        let limit = self.config.max_restart_attempts;
        if limit > 0 && self.status.restart_attempts >= limit {
            self.status.state = ProcessState::Failed;
            self.status.detail = Some("已达到自动重启上限".to_string());
            self.emit_status();
            self.emit_log(LogStream::System, "已达到自动重启上限，等待人工处理".to_string());
            return;
        }

        self.status.restart_attempts = self.status.restart_attempts.saturating_add(1);
        let attempt = self.status.restart_attempts;
        let multiplier = 1u64 << attempt.saturating_sub(1).min(8);
        let delay =
            self.config.restart_backoff_seconds.saturating_mul(multiplier).min(MAX_BACKOFF_SECONDS);
        self.status.next_retry_at = Some(unix_now() + i64::try_from(delay).unwrap_or(i64::MAX));
        self.retry_at = Some(Instant::now() + Duration::from_secs(delay));
        self.emit_status();
        self.emit_log(LogStream::System, format!("将在 {delay} 秒后进行第 {attempt} 次自动重启"));
    }

    async fn handle_retry(&mut self) {
        self.retry_at = None;
        if self.status.state != ProcessState::Crashed {
            return;
        }
        self.status.next_retry_at = None;
        if let Err(error) = self.launch().await {
            tracing::error!(?error, "自动重启 tModLoader 失败");
        }
    }

    async fn handle_deadlines(&mut self) {
        let now = Instant::now();

        if let Some(StopPhase::Saving {
            exit_at,
        }) = self.stop_phase
            && now >= exit_at
        {
            self.stop_phase = Some(StopPhase::Exiting {
                kill_at: now + Duration::from_secs(self.config.stop_timeout_seconds),
                killed: false,
            });
            if let Err(error) = self.write_line("exit").await {
                tracing::warn!(?error, "发送 exit 命令失败");
            }
            self.emit_log(LogStream::System, "> exit".to_string());
        }

        if let Some(StopPhase::Exiting {
            kill_at,
            killed,
        }) = self.stop_phase
            && now >= kill_at
        {
            if let Some(process) = self.process.as_ref() {
                kill_process_tree(process.pid).await;
            }
            if !killed {
                self.status.detail = Some("优雅停止超时，已强制结束进程".to_string());
                self.emit_status();
                self.emit_log(LogStream::System, "停止超时，已强制结束进程树".to_string());
            } else {
                tracing::warn!("等待 tModLoader 进程退出超时，再次尝试结束进程树");
            }
            self.stop_phase = Some(StopPhase::Exiting {
                kill_at: now + Duration::from_secs(5),
                killed: true,
            });
        }

        if let Some(deadline) = self.start_deadline
            && now >= deadline
            && self.status.state == ProcessState::Starting
            && self.process.is_some()
        {
            self.start_deadline = None;
            self.status.state = ProcessState::Running;
            self.status.readiness = Some(Readiness::TimedOut);
            self.stable_reset_at = Some(now + Duration::from_secs(STABLE_RESET_SECONDS));
            self.next_players_poll =
                Some(now + Duration::from_secs(self.config.players_refresh_seconds));
            self.emit_status();
            self.emit_log(
                LogStream::System,
                "未检测到就绪标记，按进程存活状态进入运行中".to_string(),
            );
        }

        if let Some(deadline) = self.stable_reset_at
            && now >= deadline
            && self.status.state == ProcessState::Running
        {
            self.stable_reset_at = None;
            if self.status.restart_attempts > 0 {
                self.status.restart_attempts = 0;
                self.emit_status();
            }
        }

        if let Some(deadline) = self.retry_at
            && now >= deadline
            && self.status.state == ProcessState::Crashed
        {
            self.handle_retry().await;
        }

        if let Some(deadline) = self.next_players_poll
            && now >= deadline
            && self.status.state == ProcessState::Running
            && self.pending_players.is_none()
        {
            self.next_players_poll = None;
            if let Err(error) = self.write_line("playing").await {
                tracing::warn!(?error, "发送玩家查询失败");
                self.next_players_poll =
                    Some(now + Duration::from_secs(self.config.players_refresh_seconds));
            } else {
                self.pending_players = Some(PendingPlayers {
                    collected: Vec::new(),
                    deadline: now + Duration::from_millis(PLAYER_QUERY_TIMEOUT_MS),
                    source: PlayerSource::Polled,
                    waiter: None,
                });
            }
        }

        if let Some(deadline) = self.pending_players.as_ref().map(|pending| pending.deadline)
            && now >= deadline
        {
            self.complete_players(Vec::new(), false);
        }
    }

    fn next_deadline(&self) -> Option<Instant> {
        let mut deadlines = Vec::new();
        if let Some(deadline) = self.retry_at {
            deadlines.push(deadline);
        }
        if let Some(deadline) = self.start_deadline {
            deadlines.push(deadline);
        }
        if let Some(deadline) = self.stable_reset_at {
            deadlines.push(deadline);
        }
        if self.status.state == ProcessState::Running
            && let Some(deadline) = self.next_players_poll
        {
            deadlines.push(deadline);
        }
        if let Some(pending) = self.pending_players.as_ref() {
            deadlines.push(pending.deadline);
        }
        if let Some(phase) = self.stop_phase {
            match phase {
                StopPhase::Saving {
                    exit_at,
                } => deadlines.push(exit_at),
                StopPhase::Exiting {
                    kill_at,
                    ..
                } => deadlines.push(kill_at),
            }
        }
        deadlines.into_iter().min()
    }

    fn feed_player_line(&mut self, line: &str) {
        if self.pending_players.is_none() {
            return;
        }

        let clean = normalize_console_line(line);
        let action = {
            let Some(pending) = self.pending_players.as_mut() else {
                return;
            };

            if let Some(count) = parse_players_summary(&clean) {
                let success = pending.collected.len() == count;
                Some((pending.collected.clone(), success))
            } else {
                if let Some(name) = parse_player_line(&clean) {
                    pending.collected.push(name);
                }
                None
            }
        };

        if let Some((names, success)) = action {
            self.complete_players(names, success);
        }
    }

    fn complete_players(&mut self, names: Vec<String>, success: bool) {
        let Some(pending) = self.pending_players.take() else {
            return;
        };

        let snapshot = if success {
            let players = names
                .into_iter()
                .map(|name| Player {
                    name,
                })
                .collect();
            PlayerSnapshot {
                players,
                updated_at: Some(unix_now()),
                source: Some(pending.source),
                parse_status: ParseStatus::Ok,
            }
        } else {
            let mut snapshot = self.players.clone();
            snapshot.parse_status = ParseStatus::Failed;
            snapshot.source = Some(pending.source);
            snapshot
        };

        self.players = snapshot.clone();
        self.emit_players();
        if let Some(waiter) = pending.waiter {
            let _ = waiter.send(Ok(snapshot));
        }

        if success {
            self.next_players_poll =
                Some(Instant::now() + Duration::from_secs(self.config.players_refresh_seconds));
        } else {
            self.next_players_poll =
                Some(Instant::now() + Duration::from_secs(self.config.players_refresh_seconds));
            self.emit_log(
                LogStream::System,
                "在线玩家列表解析失败，请在控制台查看原始输出".to_string(),
            );
        }
    }

    fn schedule_player_refresh(&mut self, delay: Duration) {
        if self.status.state != ProcessState::Running || self.pending_players.is_some() {
            return;
        }
        let due = Instant::now() + delay;
        self.next_players_poll = Some(match self.next_players_poll {
            Some(existing) if existing < due => existing,
            _ => due,
        });
    }

    fn reset_to_stopped(&mut self) {
        self.process = None;
        self.stop_phase = None;
        self.pending_restart = false;
        self.start_deadline = None;
        self.stable_reset_at = None;
        self.retry_at = None;
        self.next_players_poll = None;
        self.status = ProcessStatus::default();
        self.emit_status();
        self.mark_players_stale();
    }

    fn release_stale_process(&mut self) {
        self.process = None;
        self.stop_phase = None;
    }

    fn fail_pending_players(&mut self) {
        if let Some(pending) = self.pending_players.take()
            && let Some(waiter) = pending.waiter
        {
            let _ = waiter.send(Err(DomainError::ServerNotRunning.into()));
        }
    }

    fn mark_players_stale(&mut self) {
        let snapshot = PlayerSnapshot::default();
        if self.players != snapshot {
            self.players = snapshot;
            self.emit_players();
        }
    }

    fn emit_status(&mut self) {
        let seq = self.next_seq();
        {
            let mut shared = self.shared.write().unwrap_or_else(|error| error.into_inner());
            shared.seq = seq;
            shared.status = self.status.clone();
        }
        let _ = self.events.send(ServerEvent::Status {
            seq,
            status: self.status.clone(),
        });
    }

    fn emit_players(&mut self) {
        let seq = self.next_seq();
        {
            let mut shared = self.shared.write().unwrap_or_else(|error| error.into_inner());
            shared.seq = seq;
            shared.players = self.players.clone();
        }
        let _ = self.events.send(ServerEvent::Players {
            seq,
            players: self.players.clone(),
        });
    }

    fn emit_log(&mut self, stream: LogStream, text: String) {
        let seq = self.next_seq();
        let timestamp = unix_now();
        let line = LogLine {
            seq,
            timestamp,
            stream,
            text,
        };

        self.logs.push_back(line.clone());
        while self.logs.len() > self.config.console_buffer_lines {
            self.logs.pop_front();
        }

        {
            let mut shared = self.shared.write().unwrap_or_else(|error| error.into_inner());
            shared.seq = seq;
            shared.logs.push_back(line.clone());
            while shared.logs.len() > self.config.console_buffer_lines {
                shared.logs.pop_front();
            }
        }

        self.log_writer.write(format!("{} {}", stream_label(stream), line.text));
        let _ = self.events.send(ServerEvent::Log {
            seq,
            timestamp,
            stream,
            text: line.text,
        });
    }

    fn next_seq(&mut self) -> u64 {
        self.seq = self.seq.saturating_add(1);
        self.seq
    }
}

/// 按平台编码控制台输入行
///
/// Windows 上 tModLoader 将 `Console.InputEncoding` 设为 `Encoding.Unicode`（UTF-16LE），
/// 其余平台为 UTF-8。
fn encode_console_line(line: &str) -> Vec<u8> {
    #[cfg(windows)]
    {
        let mut bytes = Vec::with_capacity(line.len() * 2 + 4);
        for unit in line.encode_utf16().chain("\r\n".encode_utf16()) {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        bytes
    }

    #[cfg(not(windows))]
    {
        let mut bytes = line.as_bytes().to_vec();
        bytes.push(b'\n');
        bytes
    }
}

fn looks_ready(line: &str) -> bool {
    line.to_ascii_lowercase().contains("server started")
}

fn stream_label(stream: LogStream) -> &'static str {
    match stream {
        LogStream::Stdout => "[stdout]",
        LogStream::Stderr => "[stderr]",
        LogStream::System => "[system]",
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_actor() -> Actor {
        let (events, _) = broadcast::channel(16);
        let shared = Arc::new(RwLock::new(SharedState {
            seq: 0,
            status: ProcessStatus::default(),
            logs: VecDeque::new(),
            players: PlayerSnapshot::default(),
            applied_revision: 0,
        }));
        let (proc_tx, _) = mpsc::channel(4);

        Actor {
            config: TmodloaderConfig::default(),
            shared,
            events,
            proc_tx,
            log_writer: ConsoleLog::new(),
            generation: 0,
            seq: 0,
            status: ProcessStatus::default(),
            logs: VecDeque::new(),
            players: PlayerSnapshot::default(),
            process: None,
            pending_restart: false,
            stop_phase: None,
            start_deadline: None,
            stable_reset_at: None,
            retry_at: None,
            next_players_poll: None,
            pending_players: None,
            settings: ServerSettings::default(),
            settings_revision: 0,
            applied_revision: 0,
        }
    }

    #[tokio::test]
    async fn unconfigured_handle_errors_and_stop_is_idempotent() {
        let handle = TmodloaderHandle::spawn(TmodloaderConfig::default());
        assert_eq!(handle.snapshot().status.state, ProcessState::Stopped);

        assert!(matches!(handle.start().await, Err(AppError::Domain(DomainError::NotConfigured))));
        assert!(matches!(
            handle.restart().await,
            Err(AppError::Domain(DomainError::NotConfigured))
        ));

        let status = handle.stop().await.unwrap();
        assert_eq!(status.state, ProcessState::Stopped);
        handle.shutdown(Duration::from_millis(50)).await;
    }

    #[tokio::test]
    async fn incremental_player_parser_updates_and_preserves_snapshot() {
        let mut actor = test_actor();
        actor.players = PlayerSnapshot {
            players: vec![Player {
                name: "Old".to_string(),
            }],
            ..PlayerSnapshot::default()
        };
        actor.pending_players = Some(PendingPlayers {
            collected: Vec::new(),
            deadline: Instant::now() + Duration::from_secs(1),
            source: PlayerSource::Polled,
            waiter: None,
        });

        actor.feed_player_line("\u{1b}[32m: Alice (127.0.0.1:5000)\u{1b}[0m");
        actor.feed_player_line("Bob (127.0.0.1:5001)");
        actor.feed_player_line("2 players connected.");

        assert!(actor.pending_players.is_none());
        assert_eq!(
            actor.players.players,
            vec![
                Player {
                    name: "Alice".to_string()
                },
                Player {
                    name: "Bob".to_string()
                }
            ]
        );
        assert_eq!(actor.players.parse_status, ParseStatus::Ok);

        actor.pending_players = Some(PendingPlayers {
            collected: Vec::new(),
            deadline: Instant::now() + Duration::from_secs(1),
            source: PlayerSource::ManualRefresh,
            waiter: None,
        });
        actor.feed_player_line("Alice (127.0.0.1:5000)");
        actor.feed_player_line("2 players connected.");

        assert_eq!(actor.players.parse_status, ParseStatus::Failed);
        assert_eq!(actor.players.players.len(), 2);
    }

    #[test]
    fn recognizes_ready_and_player_header_lines() {
        assert!(looks_ready("Server started"));
        assert!(!looks_ready("Listening on port 7777"));
        assert!(!looks_ready("Loading mods..."));
        assert_eq!(parse_players_summary(": No players connected."), Some(0));
        assert_eq!(parse_players_summary("1 player connected."), Some(1));
        assert_eq!(parse_players_summary("3 players connected."), Some(3));
        assert_eq!(parse_players_summary("other line"), None);
    }

    #[test]
    fn encodes_console_input_for_platform() {
        let encoded = encode_console_line("help");
        #[cfg(windows)]
        assert_eq!(encoded, b"h\0e\0l\0p\0\r\0\n\0");
        #[cfg(not(windows))]
        assert_eq!(encoded, b"help\n");
    }
}
