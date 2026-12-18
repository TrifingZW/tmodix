use api::tmodloader::LogLine;
use leptos::prelude::*;
use ui::{
    Banner, BannerVariant, Button, ButtonVariant, Card, CardVariant, Chip, ChipVariant,
    ConsoleLine, ConsoleSurface, ConsoleTone, EmptyState, Icon, IconName, ProgressIndicator,
    Switch, TextField,
};

use crate::state::{AuthStore, ConnectionState, Feedback, LiveStore, format_time, handle_error};

fn log_tone(line: &LogLine) -> ConsoleTone {
    match line.stream {
        api::tmodloader::LogStream::Stdout => ConsoleTone::Stdout,
        api::tmodloader::LogStream::Stderr => ConsoleTone::Stderr,
        api::tmodloader::LogStream::System => ConsoleTone::System,
    }
}

fn is_sensitive_raw(command: &str) -> bool {
    command.split_whitespace().next().is_some_and(|token| token.eq_ignore_ascii_case("password"))
}

/// 控制台页
#[component]
pub fn ConsolePage() -> impl IntoView {
    let live = expect_context::<LiveStore>();
    let feedback = expect_context::<Feedback>();
    let auth = expect_context::<AuthStore>();

    let command = RwSignal::new(String::new());
    let filter = RwSignal::new(String::new());
    let history = RwSignal::new(Vec::<String>::new());
    let paused_logs = RwSignal::new(Option::<Vec<LogLine>>::None);
    let auto_scroll = RwSignal::new(true);
    let pending_send = RwSignal::new(false);
    let scroll_ref = NodeRef::<leptos::html::Div>::new();

    let send = Callback::new(move |_| {
        if pending_send.get_untracked() {
            return;
        }
        let raw = command.get_untracked();
        if raw.trim().is_empty() {
            feedback.show_error("请输入要发送的命令");
            return;
        }
        if !live.status.get_untracked().accepts_console_input() {
            feedback.show_error("服务器未在运行，无法发送命令");
            return;
        }

        pending_send.set(true);
        let live = live;
        let feedback = feedback;
        let auth = auth;
        leptos::task::spawn_local(async move {
            match api::tmodloader::send_raw_command(raw.clone()).await {
                Ok(status) => {
                    live.status.set(status);
                    command.set(String::new());
                    if !is_sensitive_raw(&raw) {
                        history.update(|items| {
                            items.push(raw.clone());
                            if items.len() > 20 {
                                items.remove(0);
                            }
                        });
                    }
                    feedback.show("命令已发送");
                }
                Err(error) => handle_error(error, &feedback, &auth),
            }
            pending_send.set(false);
        });
    });

    let toggle_pause = Callback::new(move |_| {
        if paused_logs.get_untracked().is_some() {
            paused_logs.set(None);
        } else {
            paused_logs.set(Some(live.logs.get_untracked()));
        }
    });

    #[cfg(target_arch = "wasm32")]
    {
        Effect::new(move |_| {
            let _ = live.logs.get();
            if auto_scroll.get()
                && paused_logs.get().is_none()
                && let Some(element) = scroll_ref.get()
            {
                element.set_scroll_top(element.scroll_height());
            }
        });
    }

    view! {
        <div class="tm-page">
            <Card
                variant=CardVariant::Outlined
                title="实时控制台".to_string()
                subtitle="通过标准输入输出与服务端进程交互".to_string()
            >
                <div class="tm-cluster tm-cluster--between">
                    <div class="tm-cluster">
                        {move || {
                            let connection = live.connection.get();
                            let (label, variant, icon) = match connection {
                                ConnectionState::Connected => {
                                    ("实时连接", ChipVariant::Primary, IconName::Check)
                                }
                                ConnectionState::Connecting => {
                                    ("连接中", ChipVariant::Tertiary, IconName::Refresh)
                                }
                                ConnectionState::Reconnecting => {
                                    ("重连中", ChipVariant::Error, IconName::Warning)
                                }
                                ConnectionState::Closed => {
                                    ("已断开", ChipVariant::Neutral, IconName::Close)
                                }
                            };
                            view! {
                                <Chip label=label.to_string() variant=variant icon=icon/>
                            }
                        }}
                        {move || {
                            paused_logs
                                .get()
                                .is_some()
                                .then(|| {
                                    view! {
                                        <Chip
                                            label="已暂停".to_string()
                                            variant=ChipVariant::Tertiary
                                            icon=IconName::Pause
                                        />
                                    }
                                })
                        }}
                    </div>
                    <div class="tm-cluster">
                        <div class="tm-switch-row">
                            <span class="tm-label-large">"自动滚动"</span>
                            <Switch checked=auto_scroll label="自动滚动".to_string()/>
                        </div>
                        <Button variant=ButtonVariant::Outlined on_click=toggle_pause>
                            {move || {
                                let paused = paused_logs.get().is_some();
                                view! {
                                    <Icon
                                        name=if paused {
                                            IconName::Play
                                        } else {
                                            IconName::Pause
                                        }
                                    />
                                    {if paused { "继续" } else { "暂停" }}
                                }
                            }}
                        </Button>
                    </div>
                </div>

                <TextField
                    label="过滤日志".to_string()
                    value=filter
                    placeholder="按关键字过滤当前显示的日志".to_string()
                />

                <ConsoleSurface label="服务端控制台日志".to_string() node_ref=scroll_ref>
                    {move || {
                        let keyword = filter.get().trim().to_ascii_lowercase();
                        let source = paused_logs.get().unwrap_or_else(|| live.logs.get());
                        let filtered: Vec<LogLine> = source
                            .into_iter()
                            .filter(|line| {
                                keyword.is_empty()
                                    || line.text.to_ascii_lowercase().contains(&keyword)
                            })
                            .collect();

                        if filtered.is_empty() {
                            return view! {
                                <EmptyState
                                    title="暂无日志".to_string()
                                    message="等待服务端输出，或检查过滤条件是否过窄。".to_string()
                                    icon=IconName::Console
                                />
                            }
                            .into_any();
                        }

                        let start = filtered.len().saturating_sub(500);
                        let truncated = start > 0;
                        let lines = filtered[start..]
                            .iter()
                            .map(|line| {
                                view! {
                                    <ConsoleLine
                                        time=format_time(line.timestamp)
                                        text=line.text.clone()
                                        tone=log_tone(line)
                                    />
                                }
                            })
                            .collect_view();

                        view! {
                            <div class="tm-stack tm-stack--tight">
                                {truncated
                                    .then(|| {
                                        view! {
                                            <span class="tm-body-small tm-muted">
                                                "仅显示最近 500 条匹配日志"
                                            </span>
                                        }
                                    })}
                                {lines}
                            </div>
                        }
                        .into_any()
                    }}
                </ConsoleSurface>

                {move || {
                    (!live.loaded.get())
                        .then(|| {
                            view! {
                                <ProgressIndicator label="正在加载控制台历史…".to_string()/>
                            }
                        })
                }}
            </Card>

            <Card variant=CardVariant::Outlined title="发送命令".to_string()>
                <form
                    class="tm-stack"
                    on:submit=move |event| {
                        event.prevent_default();
                        send.run(());
                    }
                >
                    <TextField
                        label="原始控制台命令".to_string()
                        value=command
                        placeholder="输入 tModLoader 命令并按回车发送".to_string()
                        help="可直接输入任意控制台命令；启动中的服务端也可接收交互输入".to_string()
                    />
                    {move || {
                        let empty = command.get().trim().is_empty();
                        let unavailable = !live.status.get().accepts_console_input();
                        view! {
                            <div class="tm-stack tm-stack--tight">
                                {unavailable
                                    .then(|| {
                                        view! {
                                            <Banner
                                                variant=BannerVariant::Warning
                                                message="服务器未在运行，当前无法发送命令".to_string()
                                            />
                                        }
                                    })}
                                <div class="tm-cluster">
                                    <Button
                                        variant=ButtonVariant::Filled
                                        button_type="submit"
                                        loading=pending_send.get()
                                        disabled=empty || unavailable || pending_send.get()
                                    >
                                        <Icon name=IconName::Send/>
                                        "发送"
                                    </Button>
                                </div>
                            </div>
                        }
                    }}
                </form>

                {move || {
                    let items = history.get();
                    if items.is_empty() {
                        return ().into_any();
                    }
                    view! {
                        <div class="tm-stack tm-stack--tight">
                            <span class="tm-label-large tm-muted">"最近命令"</span>
                            <div class="tm-cluster">
                                {items
                                    .iter()
                                    .rev()
                                    .take(8)
                                    .map(|item| {
                                        let item = item.clone();
                                        let item_for_view = item.clone();
                                        let on_click = Callback::new(move |_| {
                                            command.set(item.clone());
                                        });
                                        view! {
                                            <Button variant=ButtonVariant::Text on_click=on_click>
                                                <span class="tm-code">{item_for_view}</span>
                                            </Button>
                                        }
                                    })
                                    .collect_view()}
                            </div>
                        </div>
                    }
                    .into_any()
                }}
            </Card>
        </div>
    }
}
