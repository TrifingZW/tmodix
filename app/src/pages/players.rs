use std::collections::BTreeMap;

use api::tmodloader::{ArgKind, ArgValue, CommandSpec, DangerLevel, ParseStatus, ProcessState};
use leptos::prelude::*;
use ui::{
    Banner, BannerVariant, Button, ButtonVariant, Card, CardVariant, Chip, ChipVariant, DataTable,
    Dialog, DialogActions, EmptyState, Icon, IconName, ListItem, ProgressIndicator,
};

use crate::{
    command_form::CommandForm,
    state::{AuthStore, CatalogStore, Feedback, LiveStore, format_datetime, handle_error},
};

fn run_spec(
    spec: CommandSpec,
    args: BTreeMap<String, ArgValue>,
    executing: RwSignal<bool>,
    live: LiveStore,
    feedback: Feedback,
    auth: AuthStore,
) {
    if executing.get_untracked() {
        return;
    }
    executing.set(true);
    let title = spec.title.clone();
    let command_id = spec.id.clone();
    leptos::task::spawn_local(async move {
        match api::tmodloader::execute_capability(command_id, args).await {
            Ok(status) => {
                live.status.set(status);
                feedback.show(format!("已发送：{title}"));
            }
            Err(error) => handle_error(error, &feedback, &auth),
        }
        executing.set(false);
    });
}

fn is_destructive(spec: &CommandSpec) -> bool {
    spec.confirm.is_some() || matches!(spec.danger, DangerLevel::Destructive)
}

/// 玩家页
#[component]
pub fn PlayersPage() -> impl IntoView {
    let live = expect_context::<LiveStore>();
    let feedback = expect_context::<Feedback>();
    let auth = expect_context::<AuthStore>();
    let catalog = expect_context::<CatalogStore>();

    let refreshing = RwSignal::new(false);
    let executing = RwSignal::new(false);
    let selected_player = RwSignal::new(Option::<String>::None);
    let selected_spec = RwSignal::new(Option::<CommandSpec>::None);
    let form_player = RwSignal::new(Option::<String>::None);
    let pending_confirm = RwSignal::new(Option::<(CommandSpec, BTreeMap<String, ArgValue>)>::None);

    let retry_catalog = Callback::new(move |_| catalog.fetch());

    let refresh = Callback::new(move |_| {
        if refreshing.get_untracked() {
            return;
        }
        refreshing.set(true);
        let live = live;
        let feedback = feedback;
        let auth = auth;
        leptos::task::spawn_local(async move {
            match api::tmodloader::refresh_players().await {
                Ok(snapshot) => {
                    live.players.set(snapshot);
                    feedback.show("已刷新在线玩家列表");
                }
                Err(error) => handle_error(error, &feedback, &auth),
            }
            refreshing.set(false);
        });
    });

    view! {
        <div class="tm-page">
            <Card
                variant=CardVariant::Outlined
                title="在线玩家".to_string()
                subtitle="玩家快照来自服务端 playing 输出解析".to_string()
            >
                <div class="tm-cluster tm-cluster--between">
                    <div class="tm-cluster">
                        {move || {
                            let snapshot = live.players.get();
                            let (label, variant, icon) = match snapshot.parse_status {
                                ParseStatus::Ok => {
                                    ("解析正常", ChipVariant::Primary, IconName::Check)
                                }
                                ParseStatus::Failed => {
                                    ("解析失败", ChipVariant::Error, IconName::Warning)
                                }
                                ParseStatus::Stale => {
                                    ("数据已过期", ChipVariant::Neutral, IconName::Info)
                                }
                            };
                            view! {
                                <Chip label=label.to_string() variant=variant icon=icon/>
                            }
                        }}
                        {move || {
                            live.players
                                .get()
                                .updated_at
                                .map(format_datetime)
                                .map(|time| {
                                    view! {
                                        <span class="tm-body-small tm-muted">
                                            {format!("最近更新：{time}")}
                                        </span>
                                    }
                                })
                        }}
                    </div>
                    {move || {
                        let running = live.status.get().state == ProcessState::Running;
                        view! {
                            <Button
                                variant=ButtonVariant::Tonal
                                loading=refreshing.get()
                                disabled=!running || refreshing.get()
                                on_click=refresh
                            >
                                <Icon name=IconName::Refresh/>
                                "刷新"
                            </Button>
                        }
                    }}
                </div>

                {move || {
                    let snapshot = live.players.get();
                    let running = live.status.get().state == ProcessState::Running;
                    if snapshot.parse_status == ParseStatus::Failed {
                        view! {
                            <Banner
                                variant=BannerVariant::Warning
                                message="最近一次玩家列表解析失败，请到控制台查看原始输出。"
                                    .to_string()
                            />
                        }
                        .into_any()
                    } else if !running {
                        view! {
                            <Banner
                                variant=BannerVariant::Info
                                message="服务器未在运行，当前没有可操作的在线玩家。".to_string()
                            />
                        }
                        .into_any()
                    } else {
                        ().into_any()
                    }
                }}

                {move || {
                    let snapshot = live.players.get();
                    if snapshot.players.is_empty() {
                        view! {
                            <EmptyState
                                title="暂无在线玩家".to_string()
                                message="服务器运行后会自动刷新在线玩家列表，也可以点击“刷新”。"
                                    .to_string()
                                icon=IconName::Players
                            />
                        }
                        .into_any()
                    } else {
                        let rows = snapshot
                            .players
                            .iter()
                            .map(|player| {
                                let name = player.name.clone();
                                let click_name = name.clone();
                                let on_click = Callback::new(move |_| {
                                    selected_player.set(Some(click_name.clone()));
                                });
                                view! {
                                    <tr>
                                        <td data-label="玩家">
                                            <span class="tm-body-large">{name}</span>
                                        </td>
                                        <td data-label="操作">
                                            <div class="tm-table-actions">
                                                <Button
                                                    variant=ButtonVariant::Tonal
                                                    disabled=live.status.get().state
                                                        != ProcessState::Running
                                                    on_click=on_click
                                                >
                                                    "操作"
                                                </Button>
                                            </div>
                                        </td>
                                    </tr>
                                }
                            })
                            .collect_view();

                        view! {
                            <DataTable>
                                <thead>
                                    <tr>
                                        <th>"玩家"</th>
                                        <th>"操作"</th>
                                    </tr>
                                </thead>
                                <tbody>{rows}</tbody>
                            </DataTable>
                        }
                        .into_any()
                    }
                }}
            </Card>

            // 玩家操作选择对话框
            {move || {
                let Some(player) = selected_player.get() else {
                    return ().into_any();
                };
                let specs = catalog.items.get().unwrap_or_default();
                let applicable: Vec<CommandSpec> = specs
                    .into_iter()
                    .filter(|spec| {
                        spec.args.iter().any(|arg| matches!(arg.kind, ArgKind::Player))
                    })
                    .collect();

                let content = if catalog.items.get().is_none() {
                    if let Some(error) = catalog.error.get() {
                        view! {
                            <div class="tm-stack">
                                <Banner variant=BannerVariant::Error message=error/>
                                <div class="tm-cluster">
                                    <Button
                                        variant=ButtonVariant::Tonal
                                        loading=catalog.loading.get()
                                        on_click=retry_catalog
                                    >
                                        "重试加载"
                                    </Button>
                                </div>
                            </div>
                        }
                        .into_any()
                    } else {
                        view! {
                            <ProgressIndicator label="正在加载指令能力…".to_string()/>
                        }
                        .into_any()
                    }
                } else if applicable.is_empty() {
                    view! {
                        <EmptyState
                            title="暂无可用操作".to_string()
                            message="当前指令能力目录中没有可绑定玩家的命令。".to_string()
                            icon=IconName::Commands
                        />
                    }
                    .into_any()
                } else {
                    let player_click = player.clone();
                    view! {
                        <div class="tm-list">
                            {applicable
                                .into_iter()
                                .map(|spec| {
                                    let title = spec.title.clone();
                                    let description = spec.description.clone();
                                    let spec_click = spec.clone();
                                    let player_click = player_click.clone();
                                    let on_click = Callback::new(move |_| {
                                        let player_name = player_click.clone();
                                        let simple = spec_click
                                            .args
                                            .iter()
                                            .all(|arg| matches!(arg.kind, ArgKind::Player));
                                        if simple {
                                            let args = spec_click
                                                .args
                                                .iter()
                                                .map(|arg| {
                                                    (
                                                        arg.key.clone(),
                                                        ArgValue::Player(player_name.clone()),
                                                    )
                                                })
                                                .collect::<BTreeMap<_, _>>();
                                            if is_destructive(&spec_click) {
                                                pending_confirm
                                                    .set(Some((spec_click.clone(), args)));
                                            } else {
                                                run_spec(
                                                    spec_click.clone(),
                                                    args,
                                                    executing,
                                                    live,
                                                    feedback,
                                                    auth,
                                                );
                                            }
                                        } else {
                                            form_player.set(Some(player_name));
                                            selected_spec.set(Some(spec_click.clone()));
                                        }
                                        selected_player.set(None);
                                    });
                                    view! {
                                        <ListItem
                                            title=title
                                            description=description
                                            selected=false
                                            on_click=on_click
                                        />
                                    }
                                })
                                .collect_view()}
                        </div>
                    }
                    .into_any()
                };

                view! {
                    <Dialog
                        title=format!("选择玩家操作：{player}")
                        on_close=Callback::new(move |_| selected_player.set(None))
                    >
                        {content}
                    </Dialog>
                }
                .into_any()
            }}

            // 复杂参数表单对话框
            {move || {
                let Some(spec) = selected_spec.get() else {
                    return ().into_any();
                };
                let preset = form_player.get().unwrap_or_default();
                let player_options = live
                    .players
                    .get_untracked()
                    .players
                    .into_iter()
                    .map(|player| player.name)
                    .collect::<Vec<_>>();
                let title = format!("执行：{}", spec.title);
                let spec_for_submit = spec.clone();
                let live_submit = live;
                let feedback_submit = feedback;
                let auth_submit = auth;
                let on_submit = Callback::new(move |args: BTreeMap<String, ArgValue>| {
                    if is_destructive(&spec_for_submit) {
                        pending_confirm.set(Some((spec_for_submit.clone(), args)));
                    } else {
                        run_spec(
                            spec_for_submit.clone(),
                            args,
                            executing,
                            live_submit,
                            feedback_submit,
                            auth_submit,
                        );
                    }
                    selected_spec.set(None);
                    form_player.set(None);
                });

                view! {
                    <Dialog
                        title=title
                        on_close=Callback::new(move |_| {
                            selected_spec.set(None);
                            form_player.set(None);
                        })
                    >
                        <CommandForm
                            spec=spec
                            player_options=player_options
                            preset_player=preset
                            loading=executing.get()
                            disabled=executing.get()
                            on_submit=on_submit
                        />
                    </Dialog>
                }
                .into_any()
            }}

            // 危险操作确认对话框
            {move || {
                let Some((spec, args)) = pending_confirm.get() else {
                    return ().into_any();
                };
                let message = spec
                    .confirm
                    .clone()
                    .unwrap_or_else(|| format!("确认执行“{}”？", spec.title));
                let destructive = is_destructive(&spec);
                let live_confirm = live;
                let feedback_confirm = feedback;
                let auth_confirm = auth;
                let spec_confirm = spec.clone();
                let args_confirm = args.clone();
                let confirm_click = Callback::new(move |_| {
                    run_spec(
                        spec_confirm.clone(),
                        args_confirm.clone(),
                        executing,
                        live_confirm,
                        feedback_confirm,
                        auth_confirm,
                    );
                    pending_confirm.set(None);
                });

                view! {
                    <Dialog
                        title="确认操作".to_string()
                        on_close=Callback::new(move |_| pending_confirm.set(None))
                    >
                        <p class="tm-body-medium">{message}</p>
                        <DialogActions>
                            <Button
                                variant=ButtonVariant::Outlined
                                on_click=Callback::new(move |_| pending_confirm.set(None))
                            >
                                "取消"
                            </Button>
                            {move || {
                                view! {
                                    <Button
                                        variant=if destructive {
                                            ButtonVariant::Error
                                        } else {
                                            ButtonVariant::Filled
                                        }
                                        loading=executing.get()
                                        disabled=executing.get()
                                        on_click=confirm_click
                                    >
                                        "确认执行"
                                    </Button>
                                }
                            }}
                        </DialogActions>
                    </Dialog>
                }
                .into_any()
            }}
        </div>
    }
}
