use api::tmodloader::{LogStream, ParseStatus, ProcessState, ProcessStatus, Readiness};
use leptos::prelude::*;
use ui::{
    Button, ButtonVariant, Card, CardVariant, Chip, ChipVariant, ConsoleLine, ConsoleSurface,
    ConsoleTone, EmptyState, Icon, IconName, PropertyItem, PropertyList,
};

use crate::state::{
    AuthStore, ClockStore, ConnectionState, Feedback, LiveStore, format_datetime, format_time,
    format_uptime_at, handle_error,
};

fn state_chip(state: ProcessState) -> (&'static str, ChipVariant, IconName) {
    match state {
        ProcessState::Stopped => ("已停止", ChipVariant::Neutral, IconName::Stop),
        ProcessState::Starting => ("正在启动", ChipVariant::Tertiary, IconName::Refresh),
        ProcessState::Running => ("运行中", ChipVariant::Primary, IconName::Check),
        ProcessState::Stopping => ("正在停止", ChipVariant::Tertiary, IconName::Refresh),
        ProcessState::Restarting => ("正在重启", ChipVariant::Tertiary, IconName::Refresh),
        ProcessState::Crashed => ("已崩溃", ChipVariant::Error, IconName::Error),
        ProcessState::Failed => ("启动失败", ChipVariant::Error, IconName::Error),
    }
}

fn log_tone(stream: LogStream) -> ConsoleTone {
    match stream {
        LogStream::Stdout => ConsoleTone::Stdout,
        LogStream::Stderr => ConsoleTone::Stderr,
        LogStream::System => ConsoleTone::System,
    }
}

fn run_control(
    action: &'static str,
    busy: RwSignal<Option<&'static str>>,
    feedback: Feedback,
    auth: AuthStore,
) -> Callback<()> {
    Callback::new(move |_| {
        if busy.get_untracked().is_some() {
            return;
        }
        busy.set(Some(action));

        leptos::task::spawn_local(async move {
            let result = match action {
                "start" => api::tmodloader::start_server().await,
                "stop" => api::tmodloader::stop_server().await,
                _ => api::tmodloader::restart_server().await,
            };

            match result {
                Ok(_) => feedback.show(match action {
                    "start" => "已发送启动请求",
                    "stop" => "已发送停止请求",
                    _ => "已发送重启请求",
                }),
                Err(error) => handle_error(error, &feedback, &auth),
            }
            busy.set(None);
        });
    })
}

/// 概览页
#[component]
pub fn DashboardPage() -> impl IntoView {
    let live = expect_context::<LiveStore>();
    let clock = expect_context::<ClockStore>();
    let feedback = expect_context::<Feedback>();
    let auth = expect_context::<AuthStore>();
    let busy = RwSignal::new(Option::<&'static str>::None);
    let scroll_ref = NodeRef::<leptos::html::Div>::new();

    let start_click = run_control("start", busy, feedback, auth);
    let stop_click = run_control("stop", busy, feedback, auth);
    let restart_click = run_control("restart", busy, feedback, auth);

    #[cfg(target_arch = "wasm32")]
    {
        Effect::new(move |_| {
            let _ = live.logs.get();
            if let Some(element) = scroll_ref.get() {
                element.set_scroll_top(element.scroll_height());
            }
        });
    }

    let status_extra = view! {
        {move || {
            let (label, variant, icon, loading) = dashboard_status(live, busy.get());
            view! {
                <Chip
                    label=label.to_string()
                    variant=variant
                    icon=icon
                    loading=loading
                />
            }
        }}
    }
    .into_any();

    view! {
        <div class="tm-page tm-dashboard">
            <Card
                variant=CardVariant::Elevated
                title="服务器状态".to_string()
                header_extra=status_extra
            >
                {move || {
                    let status = live.status.get();
                    let busy_now = busy.get();
                    let start_disabled = busy_now.is_some()
                        || !matches!(
                            status.state,
                            ProcessState::Stopped | ProcessState::Crashed | ProcessState::Failed
                        );
                    let stop_disabled = busy_now.is_some()
                        || matches!(status.state, ProcessState::Stopped | ProcessState::Stopping);
                    let restart_disabled =
                        busy_now.is_some() || matches!(status.state, ProcessState::Stopping);

                    view! {
                        <div class="tm-cluster">
                            <Button
                                variant=ButtonVariant::Filled
                                disabled=start_disabled
                                loading=busy_now == Some("start")
                                on_click=start_click
                            >
                                <Icon name=IconName::Play/>
                                "启动"
                            </Button>
                            <Button
                                variant=ButtonVariant::ErrorOutlined
                                disabled=stop_disabled
                                loading=busy_now == Some("stop")
                                on_click=stop_click
                            >
                                <Icon name=IconName::Stop/>
                                "停止"
                            </Button>
                            <Button
                                variant=ButtonVariant::Tonal
                                disabled=restart_disabled
                                loading=busy_now == Some("restart")
                                on_click=restart_click
                            >
                                <Icon name=IconName::Refresh/>
                                "重启"
                            </Button>
                        </div>
                    }
                }}
            </Card>

            <div class="tm-grid">
                <Card variant=CardVariant::Outlined title="进程详情".to_string()>
                    {move || {
                        let status = live.status.get();
                        let now = clock.now.get();
                        let items = status_items(&status, now);
                        view! { <PropertyList items=items/> }
                    }}
                </Card>

                <Card variant=CardVariant::Outlined title="在线玩家".to_string()>
                    {move || {
                        let snapshot = live.players.get();
                        view! {
                            <div class="tm-stack tm-stack--tight">
                                <span class="tm-body-large">
                                    {format!("{} 名玩家在线", snapshot.players.len())}
                                </span>
                                <div class="tm-cluster">
                                    {match snapshot.parse_status {
                                        ParseStatus::Ok => {
                                            view! {
                                                <Chip
                                                    label="解析正常".to_string()
                                                    variant=ChipVariant::Primary
                                                    icon=IconName::Check
                                                />
                                            }
                                        }
                                        ParseStatus::Failed => {
                                            view! {
                                                <Chip
                                                    label="解析失败".to_string()
                                                    variant=ChipVariant::Error
                                                    icon=IconName::Warning
                                                />
                                            }
                                        }
                                        ParseStatus::Stale => {
                                            view! {
                                                <Chip
                                                    label="尚未刷新".to_string()
                                                    variant=ChipVariant::Neutral
                                                    icon=IconName::Info
                                                />
                                            }
                                        }
                                    }}
                                </div>
                                <span class="tm-body-small tm-muted">
                                    {snapshot
                                        .updated_at
                                        .map(format_datetime)
                                        .map(|time| format!("最近更新：{time}"))
                                        .unwrap_or_else(|| "尚无有效的玩家快照".to_string())}
                                </span>
                            </div>
                        }
                    }}
                </Card>
            </div>

            <Card
                variant=CardVariant::Outlined
                class="tm-dashboard__output".to_string()
                title="最近输出".to_string()
                subtitle="完整实时日志请前往控制台页面".to_string()
            >
                <div class="tm-dashboard__log">
                    {move || {
                        let logs = live.logs.get();
                        if logs.is_empty() {
                            view! {
                                <EmptyState
                                    title="暂无日志".to_string()
                                    message="启动 tModLoader 服务器后，控制台输出会显示在这里。".to_string()
                                    icon=IconName::Console
                                />
                            }
                            .into_any()
                        } else {
                            let recent: Vec<_> = logs
                                .iter()
                                .rev()
                                .take(200)
                                .rev()
                                .cloned()
                                .collect();
                            view! {
                                <ConsoleSurface
                                    label="最近输出".to_string()
                                    node_ref=scroll_ref
                                >
                                    {recent
                                        .into_iter()
                                        .map(|line| {
                                            view! {
                                                <ConsoleLine
                                                    time=format_time(line.timestamp)
                                                    text=line.text
                                                    tone=log_tone(line.stream)
                                                />
                                            }
                                        })
                                        .collect_view()}
                                </ConsoleSurface>
                            }
                            .into_any()
                        }
                    }}
                </div>
            </Card>
        </div>
    }
}

fn dashboard_status(
    live: LiveStore,
    busy: Option<&'static str>,
) -> (&'static str, ChipVariant, IconName, bool) {
    match live.connection.get() {
        ConnectionState::Connecting => {
            return ("正在连接", ChipVariant::Tertiary, IconName::Refresh, true);
        }
        ConnectionState::Reconnecting => {
            return ("连接断开，重连中", ChipVariant::Error, IconName::Warning, true);
        }
        ConnectionState::Closed => {
            return ("连接已关闭", ChipVariant::Neutral, IconName::Close, false);
        }
        ConnectionState::Connected => {}
    }

    if !live.loaded.get() {
        return ("正在加载", ChipVariant::Tertiary, IconName::Refresh, true);
    }

    let status = live.status.get();
    if busy == Some("start") || status.state == ProcessState::Starting {
        return ("正在启动", ChipVariant::Tertiary, IconName::Refresh, true);
    }
    if busy == Some("stop") || status.state == ProcessState::Stopping {
        return ("正在停止", ChipVariant::Tertiary, IconName::Refresh, true);
    }
    if busy == Some("restart") || status.state == ProcessState::Restarting {
        return ("正在重启", ChipVariant::Tertiary, IconName::Refresh, true);
    }

    match status.state {
        ProcessState::Running if status.readiness == Some(Readiness::TimedOut) => {
            ("运行中（就绪未确认）", ChipVariant::Tertiary, IconName::Warning, false)
        }
        ProcessState::Running => ("运行中", ChipVariant::Primary, IconName::Check, false),
        ProcessState::Crashed => ("已崩溃", ChipVariant::Error, IconName::Error, false),
        ProcessState::Failed => ("启动失败", ChipVariant::Error, IconName::Error, false),
        ProcessState::Stopped => ("已停止", ChipVariant::Neutral, IconName::Stop, false),
        ProcessState::Starting => ("正在启动", ChipVariant::Tertiary, IconName::Refresh, true),
        ProcessState::Stopping => ("正在停止", ChipVariant::Tertiary, IconName::Refresh, true),
        ProcessState::Restarting => ("正在重启", ChipVariant::Tertiary, IconName::Refresh, true),
    }
}

fn status_items(status: &ProcessStatus, now: i64) -> Vec<PropertyItem> {
    let (state_label, _, _) = state_chip(status.state);
    let active = matches!(
        status.state,
        ProcessState::Starting
            | ProcessState::Running
            | ProcessState::Stopping
            | ProcessState::Restarting
    );
    let uptime = if active {
        status
            .started_at
            .map(|started_at| format_uptime_at(started_at, now))
            .unwrap_or_else(|| "—".to_string())
    } else {
        "—".to_string()
    };
    let mut items = vec![
        PropertyItem::new("当前状态", state_label),
        PropertyItem::new(
            "PID",
            status.pid.map(|pid| pid.to_string()).unwrap_or_else(|| "—".to_string()),
        ),
        PropertyItem::new(
            "启动时间",
            status.started_at.map(format_datetime).unwrap_or_else(|| "—".to_string()),
        ),
        PropertyItem::new("运行时长", uptime),
        PropertyItem::new(
            "退出码",
            status.exit_code.map(|code| code.to_string()).unwrap_or_else(|| "—".to_string()),
        ),
        PropertyItem::new("连续自动重启", format!("{} 次", status.restart_attempts)),
    ];

    if let Some(next_retry_at) = status.next_retry_at {
        let remaining = next_retry_at.saturating_sub(now).max(0);
        let label = if remaining == 0 {
            format!("即将重试（{}）", format_datetime(next_retry_at))
        } else {
            format!("{remaining} 秒后（{}）", format_datetime(next_retry_at))
        };
        items.push(PropertyItem::new("下次重试", label));
    }
    if let Some(readiness) = status.readiness {
        let label = match readiness {
            Readiness::Confirmed => "已通过日志确认",
            Readiness::TimedOut => "未检测到就绪标记，按存活状态兜底",
        };
        items.push(PropertyItem::new("就绪判定", label));
    }
    if let Some(detail) = &status.detail {
        items.push(PropertyItem::new("状态说明", detail.clone()));
    }

    items
}
