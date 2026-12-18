use std::collections::BTreeMap;

use api::tmodloader::{Availability, CommandSpec, DangerLevel};
use leptos::prelude::*;
use ui::{
    Banner, BannerVariant, Button, ButtonVariant, Card, CardVariant, Chip, ChipVariant, Dialog,
    DialogActions, EmptyState, IconName, ListItem, ProgressIndicator, TextField,
};

use crate::{
    command_form::CommandForm,
    state::{AuthStore, CatalogStore, Feedback, LiveStore, handle_error},
};

fn run_capability(
    spec: CommandSpec,
    args: BTreeMap<String, api::tmodloader::ArgValue>,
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

/// 指令能力页
#[component]
pub fn CommandsPage() -> impl IntoView {
    let catalog = expect_context::<CatalogStore>();
    let live = expect_context::<LiveStore>();
    let feedback = expect_context::<Feedback>();
    let auth = expect_context::<AuthStore>();

    let search = RwSignal::new(String::new());
    let category = RwSignal::new("全部".to_string());
    let selected_id = RwSignal::new(Option::<String>::None);
    let executing = RwSignal::new(false);
    let pending_confirm =
        RwSignal::new(Option::<(CommandSpec, BTreeMap<String, api::tmodloader::ArgValue>)>::None);

    let retry = Callback::new(move |_| catalog.fetch());

    view! {
        <div class="tm-page">
            {move || {
                if catalog.items.get().is_none() {
                    if let Some(error) = catalog.error.get() {
                        return view! {
                            <Card variant=CardVariant::Outlined title="指令能力".to_string()>
                                <Banner variant=BannerVariant::Error message=error/>
                                <div class="tm-cluster">
                                    <Button
                                        variant=ButtonVariant::Tonal
                                        loading=catalog.loading.get()
                                        on_click=retry
                                    >
                                        "重试加载"
                                    </Button>
                                </div>
                            </Card>
                        }
                        .into_any();
                    }
                    return view! {
                        <Card variant=CardVariant::Outlined title="指令能力".to_string()>
                            <ProgressIndicator label="正在加载指令能力…".to_string()/>
                        </Card>
                    }
                    .into_any();
                }

                view! {
                    <div class="tm-command-layout">
                        <Card variant=CardVariant::Outlined title="指令能力".to_string()>
                            <TextField
                                label="搜索指令".to_string()
                                value=search
                                placeholder="按名称、命令或说明搜索".to_string()
                            />
                            <div class="tm-cluster">
                                {move || {
                                    let items = catalog.items.get().unwrap_or_default();
                                    let mut categories = vec!["全部".to_string()];
                                    for item in &items {
                                        if !categories.contains(&item.category) {
                                            categories.push(item.category.clone());
                                        }
                                    }
                                    categories
                                        .into_iter()
                                        .map(|name| {
                                            let active = category.get() == name;
                                            let selected_name = name.clone();
                                            let on_click = Callback::new(move |_| {
                                                category.set(selected_name.clone());
                                            });
                                            view! {
                                                <Button
                                                    variant=if active {
                                                        ButtonVariant::Tonal
                                                    } else {
                                                        ButtonVariant::Text
                                                    }
                                                    on_click=on_click
                                                >
                                                    {name}
                                                </Button>
                                            }
                                        })
                                        .collect_view()
                                }}
                            </div>

                            <div class="tm-list">
                                {move || {
                                    let items = catalog.items.get().unwrap_or_default();
                                    let keyword = search.get().trim().to_ascii_lowercase();
                                    let current_category = category.get();
                                    let selected = selected_id.get();
                                    let filtered: Vec<CommandSpec> = items
                                        .into_iter()
                                        .filter(|item| {
                                            (current_category == "全部"
                                                || item.category == current_category)
                                                && (keyword.is_empty()
                                                    || item.title.to_ascii_lowercase().contains(&keyword)
                                                    || item.command.to_ascii_lowercase().contains(&keyword)
                                                    || item.description.to_ascii_lowercase().contains(&keyword))
                                        })
                                        .collect();

                                    if filtered.is_empty() {
                                        return view! {
                                            <EmptyState
                                                title="没有匹配的指令".to_string()
                                                message="尝试调整分类或搜索条件。".to_string()
                                                icon=IconName::Search
                                            />
                                        }
                                        .into_any();
                                    }

                                    filtered
                                        .into_iter()
                                        .map(|item| {
                                            let id = item.id.clone();
                                            let is_selected = selected.as_deref() == Some(&id);
                                            let on_click = Callback::new(move |_| {
                                                selected_id.set(Some(id.clone()));
                                            });
                                            view! {
                                                <ListItem
                                                    title=format!("{} · {}", item.category, item.title)
                                                    description=item.description.clone()
                                                    selected=is_selected
                                                    on_click=on_click
                                                />
                                            }
                                        })
                                        .collect_view()
                                        .into_any()
                                }}
                            </div>
                        </Card>

                        <div class="tm-stack">
                            {move || {
                                let items = catalog.items.get().unwrap_or_default();
                                let selected = selected_id
                                    .get()
                                    .and_then(|id| items.into_iter().find(|item| item.id == id));
                                let Some(spec) = selected else {
                                    return view! {
                                        <Card
                                            variant=CardVariant::Outlined
                                            title="选择指令".to_string()
                                        >
                                            <EmptyState
                                                title="尚未选择指令".to_string()
                                                message="从左侧列表选择一条指令，界面会按能力规格生成参数表单。".to_string()
                                                icon=IconName::Commands
                                            />
                                        </Card>
                                    }
                                    .into_any();
                                };

                                let is_executing = executing.get();
                                let player_options = live
                                    .players
                                    .get_untracked()
                                    .players
                                    .into_iter()
                                    .map(|player| player.name)
                                    .collect::<Vec<_>>();
                                let spec_for_submit = spec.clone();
                                let live_submit = live;
                                let feedback_submit = feedback;
                                let auth_submit = auth;
                                let on_submit = Callback::new(
                                    move |args: BTreeMap<String, api::tmodloader::ArgValue>| {
                                        if is_destructive(&spec_for_submit) {
                                            pending_confirm
                                                .set(Some((spec_for_submit.clone(), args)));
                                        } else {
                                            run_capability(
                                                spec_for_submit.clone(),
                                                args,
                                                executing,
                                                live_submit,
                                                feedback_submit,
                                                auth_submit,
                                            );
                                        }
                                    },
                                );

                                let danger = match spec.danger {
                                    DangerLevel::Safe => {
                                        ("安全", ChipVariant::Primary, IconName::Check)
                                    }
                                    DangerLevel::Mutating => {
                                        ("修改状态", ChipVariant::Tertiary, IconName::Info)
                                    }
                                    DangerLevel::Destructive => {
                                        ("破坏性操作", ChipVariant::Error, IconName::Warning)
                                    }
                                };
                                let availability = match spec.availability {
                                    Availability::Running => "仅服务器运行时可用",
                                    Availability::Always => "进程存活时可用",
                                };

                                view! {
                                    <Card
                                        variant=CardVariant::Outlined
                                        title=spec.title.clone()
                                        subtitle=spec.description.clone()
                                    >
                                        <div class="tm-cluster">
                                            <Chip
                                                label=spec.category.clone()
                                                variant=ChipVariant::Neutral
                                            />
                                            <Chip
                                                label=danger.0.to_string()
                                                variant=danger.1
                                                icon=danger.2
                                            />
                                            {spec
                                                .sensitive
                                                .then(|| {
                                                    view! {
                                                        <Chip
                                                            label="敏感参数".to_string()
                                                            variant=ChipVariant::Error
                                                            icon=IconName::Lock
                                                        />
                                                    }
                                                })}
                                            <Chip
                                                label=availability.to_string()
                                                variant=ChipVariant::Neutral
                                                icon=IconName::Info
                                            />
                                        </div>
                                        <div class="tm-body-small tm-muted">
                                            "发送命令： "
                                            <span class="tm-code">{spec.command.clone()}</span>
                                        </div>
                                        <CommandForm
                                            spec=spec
                                            player_options=player_options
                                            loading=is_executing
                                            disabled=is_executing
                                            on_submit=on_submit
                                        />
                                    </Card>
                                }
                                .into_any()
                            }}
                        </div>
                    </div>
                }
                .into_any()
            }}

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
                    run_capability(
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
                        title="确认执行".to_string()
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
