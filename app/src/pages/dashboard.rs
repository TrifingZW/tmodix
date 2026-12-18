use api::tmodloader::{LogStream, ParseStatus, ProcessState, ProcessStatus, Readiness};
use leptos::prelude::*;
use ui::{
    Banner, BannerVariant, Button, ButtonVariant, Card, CardVariant, Chip, ChipVariant,
    ConsoleLine, ConsoleSurface, ConsoleTone, EmptyState, Icon, IconName, ProgressIndicator,
    PropertyItem, PropertyList,
};

use crate::state::{
    AuthStore, ConnectionState, Feedback, LiveStore, format_datetime, format_time, format_uptime,
    handle_error,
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
    live: LiveStore,
    feedback: Feedback,
    auth: AuthStore,
) -> Callback<()> {
    Callback::new(move |_| {
        if busy.get_untracked().is_some() {
            return;
        }
        busy.set(Some(action));
        let live = live;
        let feedback = feedback;
        let auth = auth;

        leptos::task::spawn_local(async move {
            let result = match action {
                "start" => api::tmodloader::start_server().await,
                "stop" => api::tmodloader::stop_server().await,
                _ => api::tmodloader::restart_server().await,
            };

            match result {
                Ok(status) => {
                    live.status.set(status);
                    feedback.show(match action {
                        "start" => "已发送启动请求",
                        "stop" => "已发送停止请求",
                        _ => "已发送重启请求",
                    });
                }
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
    let feedback = expect_context::<Feedback>();
    let auth = expect_context::<AuthStore>();
    let busy = RwSignal::new(Option::<&'static str>::None);

    let start_click = run_control("start", busy, live, feedback, auth);
    let stop_click = run_control("stop", busy, live, feedback, auth);
    let restart_click = run_control("restart", busy, live, feedback, auth);

    view! {
        <div class="tm-page">
            <Card variant=CardVariant::Elevated title="服务器状态".to_string()>
                <div class="tm-cluster">
                    {move || {
                        let state = live.status.get().state;
                        let (label, variant, icon) = state_chip(state);
                        view! {
                            <Chip
                                label=label.to_string()
                                variant=variant
                                icon=icon
                            />
                        }
                    }}
                    {move || {
                        let status = live.status.get();
                        (status.readiness == Some(Readiness::TimedOut))
                            .then(|| {
                                view! {
                                    <Chip
                                        label="就绪未确认".to_string()
                                        variant=ChipVariant::Tertiary
                                        icon=IconName::Warning
                                    />
                                }
                            })
                    }}
                </div>

                {move || {
                    if live.connection.get() != ConnectionState::Connected {
                        view! {
                            <Banner
                                variant=BannerVariant::Warning
                                message="实时连接未建立，状态与日志可能不是最新数据".to_string()
                            />
                        }
                        .into_any()
                    } else if !live.loaded.get() {
                        view! { <ProgressIndicator label="正在加载服务器状态…".to_string()/> }
                            .into_any()
                    } else {
                        match live.status.get().state {
                            ProcessState::Failed | ProcessState::Crashed => {
                                let detail = live
                                    .status
                                    .get()
                                    .detail
                                    .unwrap_or_else(|| "服务器出现异常".to_string());
                                view! {
                                    <Banner
                                        variant=BannerVariant::Error
                                        message=detail
                                    />
                                }
                                .into_any()
                            }
                            _ => ().into_any(),
                        }
                    }
                }}

                {move || {
                    let status = live.status.get();
                    let busy_now = busy.get();
                    let processing = busy_now.is_some()
                        || matches!(
                            status.state,
                            ProcessState::Starting
                                | ProcessState::Stopping
                                | ProcessState::Restarting
                        );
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
                                on_click=start_click
                            >
                                <Icon name=IconName::Play/>
                                "启动"
                            </Button>
                            <Button
                                variant=ButtonVariant::ErrorOutlined
                                disabled=stop_disabled
                                on_click=stop_click
                            >
                                <Icon name=IconName::Stop/>
                                "停止"
                            </Button>
                            <Button
                                variant=ButtonVariant::Tonal
                                disabled=restart_disabled
                                on_click=restart_click
                            >
                                <Icon name=IconName::Refresh/>
                                "重启"
                            </Button>
                        </div>
                        {processing
                            .then(|| {
                                view! {
                                    <ProgressIndicator label="正在处理进程操作…".to_string()/>
                                }
                            })}
                    }
                }}
            </Card>

            <div class="tm-grid">
                <Card variant=CardVariant::Outlined title="进程详情".to_string()>
                    {move || {
                        let status = live.status.get();
                        let items = status_items(&status);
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
                title="最近输出".to_string()
                subtitle="完整实时日志请前往控制台页面".to_string()
            >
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
                            .take(6)
                            .rev()
                            .cloned()
                            .collect();
                        view! {
                            <ConsoleSurface label="最近输出".to_string()>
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
            </Card>
        </div>
    }
}

fn status_items(status: &ProcessStatus) -> Vec<PropertyItem> {
    let (state_label, _, _) = state_chip(status.state);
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
        PropertyItem::new(
            "运行时长",
            status.started_at.map(format_uptime).unwrap_or_else(|| "—".to_string()),
        ),
        PropertyItem::new(
            "退出码",
            status.exit_code.map(|code| code.to_string()).unwrap_or_else(|| "—".to_string()),
        ),
        PropertyItem::new("连续自动重启", format!("{} 次", status.restart_attempts)),
    ];

    if let Some(next_retry_at) = status.next_retry_at {
        items.push(PropertyItem::new("下次重试", format_datetime(next_retry_at)));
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
