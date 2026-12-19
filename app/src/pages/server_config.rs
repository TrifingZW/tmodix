use std::collections::BTreeMap;

use api::server_config::{
    IssueSeverity, ParamCategory, ParamKind, PasswordAction, ServerConfigInput, ServerConfigView,
    ServerParamSpec, ServerSettings, ValidationIssue, field_map_to_settings, server_param_specs,
    settings_to_field_map, validate_server_settings,
};
use api::tmodloader::ProcessState;
use leptos::prelude::*;
use ui::{
    Banner, BannerVariant, Button, ButtonVariant, Card, CardVariant, Dialog, DialogActions,
    InputKind, ProgressIndicator, PropertyItem, PropertyList, SelectField, Switch, TextField,
};

use crate::state::{AuthStore, Feedback, LiveStore, error_message, handle_error};

#[derive(Clone)]
struct FieldBinding {
    spec: ServerParamSpec,
    value: RwSignal<String>,
    error: RwSignal<String>,
}

#[derive(Clone, Copy)]
struct ConfigUi {
    view: RwSignal<Option<ServerConfigView>>,
    loading: RwSignal<bool>,
    load_error: RwSignal<Option<String>>,
    saving: RwSignal<Option<&'static str>>,
    issues: RwSignal<Vec<ValidationIssue>>,
    password_set: RwSignal<bool>,
    password_mode: RwSignal<String>,
    password_value: RwSignal<String>,
    confirm_restart: RwSignal<bool>,
}

fn apply_view(bindings: &[FieldBinding], ui: ConfigUi, view: ServerConfigView) {
    let map = settings_to_field_map(&view.settings);
    for binding in bindings {
        binding.error.set(String::new());
        if binding.spec.key == "password" {
            binding.value.set(String::new());
        } else {
            binding.value.set(map.get(&binding.spec.key).cloned().unwrap_or_default());
        }
    }
    ui.password_set.set(view.password_set);
    ui.password_mode.set("keep".to_string());
    ui.password_value.set(String::new());
    ui.issues.set(view.issues.clone());
    ui.confirm_restart.set(false);
    ui.view.set(Some(view));
    ui.loading.set(false);
    ui.saving.set(None);
}

fn load_config(bindings: Vec<FieldBinding>, ui: ConfigUi, auth: AuthStore, feedback: Feedback) {
    ui.loading.set(true);
    ui.load_error.set(None);

    #[cfg(target_arch = "wasm32")]
    {
        leptos::task::spawn_local(async move {
            match api::server_config::get_server_config().await {
                Ok(view) => apply_view(&bindings, ui, view),
                Err(error) => {
                    let message = error_message(error);
                    if matches!(
                        message.as_str(),
                        "未提供授权令牌" | "无效的授权令牌" | "无权执行该操作"
                    ) {
                        auth.logout_local();
                        feedback.show_error("会话已过期或无权操作，请重新登录");
                    } else {
                        feedback.show_error(message.clone());
                    }
                    ui.load_error.set(Some(message));
                    ui.loading.set(false);
                }
            }
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (bindings, ui, auth, feedback);
    }
}

fn validate_form(
    bindings: &[FieldBinding],
    current: &ServerSettings,
    ui: ConfigUi,
) -> Option<(ServerSettings, PasswordAction)> {
    let map: BTreeMap<String, String> = bindings
        .iter()
        .filter(|binding| binding.spec.key != "password")
        .map(|binding| (binding.spec.key.clone(), binding.value.get_untracked()))
        .collect();
    let (settings, mut issues) = field_map_to_settings(&map, current);
    issues.extend(validate_server_settings(&settings));

    let mode = ui.password_mode.get_untracked();
    let mut password_error = None;
    let password_action = if mode == "set" {
        let password = ui.password_value.get_untracked().trim().to_string();
        if password.is_empty() {
            password_error = Some("请输入新密码".to_string());
        } else if password.chars().any(char::is_control) {
            password_error = Some("密码不能包含控制字符或换行".to_string());
        } else if password.chars().count() > 64 {
            password_error = Some("密码长度不能超过 64 个字符".to_string());
        }
        PasswordAction::Set(password)
    } else if mode == "clear" {
        PasswordAction::Clear
    } else {
        PasswordAction::Keep
    };

    for binding in bindings {
        binding.error.set(String::new());
    }
    let mut has_error = password_error.is_some();
    for issue in &issues {
        if issue.severity == IssueSeverity::Error {
            has_error = true;
            if let Some(binding) = bindings.iter().find(|binding| binding.spec.key == issue.field) {
                binding.error.set(issue.message.clone());
            }
        }
    }
    if let Some(message) = password_error {
        if let Some(binding) = bindings.iter().find(|binding| binding.spec.key == "password") {
            binding.error.set(message.clone());
        }
        issues.push(ValidationIssue::error("password", message));
    }

    ui.issues.set(issues);
    if has_error {
        return None;
    }

    Some((settings, password_action))
}

fn save_config(
    bindings: Vec<FieldBinding>,
    ui: ConfigUi,
    auth: AuthStore,
    feedback: Feedback,
    restart_after: bool,
) {
    if ui.saving.get_untracked().is_some() {
        return;
    }
    let Some(current) = ui.view.get_untracked() else {
        return;
    };
    let Some((settings, password_action)) = validate_form(&bindings, &current.settings, ui) else {
        return;
    };
    let input = ServerConfigInput {
        settings,
        password_action,
    };
    let expected_revision = current.revision;
    ui.saving.set(Some(if restart_after {
        "restart"
    } else {
        "save"
    }));

    leptos::task::spawn_local(async move {
        match api::server_config::save_server_config(input, expected_revision).await {
            Ok(view) => {
                let mut error_text = None;
                let success_text = if restart_after {
                    match api::tmodloader::restart_server().await {
                        Ok(_) => "配置已保存并已发送重启请求".to_string(),
                        Err(error) => {
                            let message = error_message(error);
                            if matches!(
                                message.as_str(),
                                "未提供授权令牌" | "无效的授权令牌" | "无权执行该操作"
                            ) {
                                auth.logout_local();
                            }
                            error_text = Some(format!("配置已保存，但重启服务器失败：{message}"));
                            String::new()
                        }
                    }
                } else if view.pending_restart {
                    "配置已保存，重启服务器后生效".to_string()
                } else {
                    "配置已保存，下次启动服务器时生效".to_string()
                };
                apply_view(&bindings, ui, view);
                if let Some(message) = error_text {
                    feedback.show_error(message);
                } else {
                    feedback.show(success_text);
                }
            }
            Err(error) => {
                handle_error(error, &feedback, &auth);
                ui.saving.set(None);
            }
        }
    });
}

fn render_input_field(binding: FieldBinding, disabled: bool) -> AnyView {
    let FieldBinding {
        spec,
        value,
        error,
    } = binding;
    let label = spec.label;
    let help = spec.help;
    let placeholder = spec.placeholder;

    match spec.kind {
        ParamKind::Bool => {
            let checked = RwSignal::new(value.get_untracked().eq_ignore_ascii_case("true"));
            Effect::new(move |_| {
                let target = value.get().eq_ignore_ascii_case("true");
                if checked.get_untracked() != target {
                    checked.set(target);
                }
            });
            let on_change = Callback::new(move |next: bool| {
                value.set(
                    if next {
                        "true"
                    } else {
                        "false"
                    }
                    .to_string(),
                );
                error.set(String::new());
            });
            let label_for_switch = label.clone();
            view! {
                <div class="tm-stack tm-stack--tight">
                    <div class="tm-switch-row">
                        <span class="tm-body-medium">{label.clone()}</span>
                        <Switch
                            checked=checked
                            label=label_for_switch
                            disabled=disabled
                            on_change=on_change
                        />
                    </div>
                    {(!help.is_empty())
                        .then(|| view! { <span class="tm-body-small tm-muted">{help}</span> })}
                    {move || {
                        let message = error.get();
                        (!message.is_empty())
                            .then(|| view! { <span class="tm-text-field__error">{message}</span> })
                    }}
                </div>
            }
            .into_any()
        }
        ParamKind::Enum | ParamKind::TriState => {
            let options = spec
                .options
                .into_iter()
                .map(|option| (option.value, option.label))
                .collect::<Vec<_>>();
            view! {
                {move || {
                    let message = error.get();
                    view! {
                        <SelectField
                            label=label.clone()
                            value=value
                            options=options.clone()
                            placeholder=placeholder.clone()
                            error=message
                            help=help.clone()
                            disabled=disabled
                        />
                    }
                    .into_any()
                }}
            }
            .into_any()
        }
        ParamKind::Integer {
            min,
            max,
        } => {
            let help = format!("{help}（范围 {min} 到 {max}）");
            view! {
                {move || {
                    let message = error.get();
                    view! {
                        <TextField
                            label=label.clone()
                            value=value
                            kind=InputKind::Number
                            error=message
                            help=help.clone()
                            placeholder=placeholder.clone()
                            disabled=disabled
                        />
                    }
                    .into_any()
                }}
            }
            .into_any()
        }
        ParamKind::Text | ParamKind::Path | ParamKind::Ip | ParamKind::Password => view! {
            {move || {
                let message = error.get();
                view! {
                    <TextField
                        label=label.clone()
                        value=value
                        kind=InputKind::Text
                        error=message
                        help=help.clone()
                        placeholder=placeholder.clone()
                        disabled=disabled
                    />
                }
                .into_any()
            }}
        }
        .into_any(),
    }
}

fn render_password_control(ui: ConfigUi, error: RwSignal<String>, disabled: bool) -> AnyView {
    view! {
        <div class="tm-stack tm-stack--tight">
            {move || {
                let password_set = ui.password_set.get();
                let options = if password_set {
                    vec![
                        ("keep".to_string(), "保持不变".to_string()),
                        ("set".to_string(), "设置新密码".to_string()),
                        ("clear".to_string(), "清除密码".to_string()),
                    ]
                } else {
                    vec![
                        ("keep".to_string(), "不设置".to_string()),
                        ("set".to_string(), "设置密码".to_string()),
                    ]
                };
                let help = if password_set {
                    "密码已设置，不会回显；留空保持不变"
                } else {
                    "当前未设置密码"
                };
                view! {
                    <SelectField
                        label="服务器密码".to_string()
                        value=ui.password_mode
                        options=options
                        placeholder=String::new()
                        help=help.to_string()
                        disabled=disabled
                    />
                }
            }}
            {move || {
                (ui.password_mode.get() == "set")
                    .then(|| {
                        view! {
                            <TextField
                                label="新密码".to_string()
                                value=ui.password_value
                                kind=InputKind::Password
                                placeholder="输入新密码，最长 64 字符".to_string()
                                help="不会回显到接口、日志或预览".to_string()
                                disabled=disabled
                            />
                        }
                    })
            }}
            {move || {
                let message = error.get();
                (!message.is_empty())
                    .then(|| view! { <span class="tm-text-field__error">{message}</span> })
            }}
        </div>
    }
    .into_any()
}

/// 服务器配置页（独立主导航项）
#[component]
pub fn ServerConfigPage() -> impl IntoView {
    let auth = expect_context::<AuthStore>();
    let feedback = expect_context::<Feedback>();
    let live = expect_context::<LiveStore>();

    let bindings: Vec<FieldBinding> = server_param_specs()
        .into_iter()
        .map(|spec| FieldBinding {
            spec,
            value: RwSignal::new(String::new()),
            error: RwSignal::new(String::new()),
        })
        .collect();

    let ui = ConfigUi {
        view: RwSignal::new(None),
        loading: RwSignal::new(true),
        load_error: RwSignal::new(None),
        saving: RwSignal::new(None),
        issues: RwSignal::new(Vec::new()),
        password_set: RwSignal::new(false),
        password_mode: RwSignal::new("keep".to_string()),
        password_value: RwSignal::new(String::new()),
        confirm_restart: RwSignal::new(false),
    };

    load_config(bindings.clone(), ui, auth, feedback);

    let retry_bindings = bindings.clone();
    let retry = Callback::new(move |_| load_config(retry_bindings.clone(), ui, auth, feedback));

    let save_bindings = bindings.clone();
    let save_click = Callback::new(move |_| {
        save_config(save_bindings.clone(), ui, auth, feedback, false);
    });

    let restart_click = Callback::new(move |_| ui.confirm_restart.set(true));

    let confirm_bindings = bindings.clone();
    let confirm_click = Callback::new(move |_| {
        ui.confirm_restart.set(false);
        save_config(confirm_bindings.clone(), ui, auth, feedback, true);
    });

    let view_bindings = bindings;

    view! {
        <div class="tm-page">
            {move || {
                if let Some(error) = ui.load_error.get() {
                    return view! {
                        <Card variant=CardVariant::Outlined title="服务器配置".to_string()>
                            <Banner variant=BannerVariant::Error message=error/>
                            <div class="tm-cluster">
                                <Button
                                    variant=ButtonVariant::Tonal
                                    loading=ui.loading.get()
                                    on_click=retry
                                >
                                    "重试加载"
                                </Button>
                            </div>
                        </Card>
                    }
                    .into_any();
                }

                let Some(view_data) = ui.view.get() else {
                    return view! {
                        <Card variant=CardVariant::Outlined title="服务器配置".to_string()>
                            <ProgressIndicator label="正在读取服务端配置…".to_string()/>
                        </Card>
                    }
                    .into_any();
                };

                let launcher_args = if view_data.launcher_args.is_empty() {
                    "（无）".to_string()
                } else {
                    view_data.launcher_args.join(" ")
                };
                let extra_args = if view_data.extra_args.is_empty() {
                    "（无）".to_string()
                } else {
                    view_data.extra_args.join(" ")
                };
                let path_items = vec![
                    PropertyItem::mono("服务器目录", view_data.server_dir.clone()),
                    PropertyItem::mono("启动程序", view_data.executable.clone()),
                    PropertyItem::mono("启动器参数", launcher_args),
                    PropertyItem::mono("附加参数", extra_args),
                    PropertyItem::mono("生成的配置文件", view_data.config_path.clone()),
                ];
                let extra_config = view_data.settings.extra_config.clone();
                let pending_restart = view_data.pending_restart;
                let configured = view_data.configured;
                let effective_argv = view_data.effective_argv;
                let effective_config_lines = view_data.effective_config_lines;

                let category_views = ParamCategory::ALL
                    .into_iter()
                    .map(|category| {
                        let fields = view_bindings
                            .iter()
                            .filter(|binding| binding.spec.category == category)
                            .cloned()
                            .map(|binding| {
                                if binding.spec.key == "password" {
                                    let error = binding.error;
                                    render_password_control(ui, error, false)
                                } else {
                                    render_input_field(binding, false)
                                }
                            })
                            .collect_view();

                        view! {
                            <Card
                                variant=CardVariant::Outlined
                                title=category.label().to_string()
                                subtitle=category.description().to_string()
                            >
                                <div class="tm-stack">{fields}</div>
                            </Card>
                        }
                    })
                    .collect_view();

                view! {
                    <div class="tm-stack">
                        {(!configured)
                            .then(|| {
                                view! {
                                    <Banner
                                        variant=BannerVariant::Warning
                                        title="尚未配置".to_string()
                                        message="请先编辑 config.toml 的 [tmodloader] 配置 server_dir 与 executable 并重启 Tmodix；下方参数可提前填写。".to_string()
                                    />
                                }
                            })}
                        {pending_restart
                            .then(|| {
                                view! {
                                    <Banner
                                        variant=BannerVariant::Warning
                                        title="有未应用的修改".to_string()
                                        message="配置已保存，重启服务器后生效。".to_string()
                                    />
                                }
                            })}
                        {move || {
                            let items = ui.issues.get();
                            if items.is_empty() {
                                return ().into_any();
                            }
                            items
                                .into_iter()
                                .map(|issue| {
                                    let (variant, title) = match issue.severity {
                                        IssueSeverity::Error => {
                                            (BannerVariant::Error, "校验错误")
                                        }
                                        IssueSeverity::Warning => {
                                            (BannerVariant::Warning, "启动提示")
                                        }
                                    };
                                    view! {
                                        <Banner
                                            variant=variant
                                            title=title.to_string()
                                            message=format!("{}：{}", issue.field, issue.message)
                                        />
                                    }
                                })
                                .collect_view()
                                .into_any()
                        }}

                        <Card
                            variant=CardVariant::Outlined
                            title="启动器与运行策略".to_string()
                            subtitle="以下内容由 config.toml 维护，修改后需重启 Tmodix".to_string()
                        >
                            <PropertyList items=path_items/>
                            {(!extra_config.is_empty())
                                .then(|| {
                                    view! {
                                        <div class="tm-stack tm-stack--tight">
                                            <span class="tm-label-medium">"透传的 serverconfig 配置行"</span>
                                            <div class="tm-code-block">
                                                {extra_config
                                                    .into_iter()
                                                    .map(|line| view! { <span class="tm-code">{line}</span> })
                                                    .collect_view()}
                                            </div>
                                        </div>
                                    }
                                })}
                            <div class="tm-body-small tm-muted">
                                "运行策略与路径需在 config.toml 中修改；结构化参数保存后将在重启服务器时生效。"
                            </div>
                        </Card>

                        {category_views}

                        <Card
                            variant=CardVariant::Outlined
                            title="生效预览".to_string()
                            subtitle="按当前已保存配置生成；密码已脱敏".to_string()
                        >
                            <div class="tm-stack tm-stack--tight">
                                <span class="tm-label-medium">"命令行参数"</span>
                                <div class="tm-code-block">
                                    {if effective_argv.is_empty() {
                                        view! { <span class="tm-code">"（无）"</span> }.into_any()
                                    } else {
                                        effective_argv
                                            .into_iter()
                                            .map(|line| view! { <span class="tm-code">{line}</span> })
                                            .collect_view()
                                            .into_any()
                                    }}
                                </div>
                                <span class="tm-label-medium">"生成的 serverconfig"</span>
                                <div class="tm-code-block">
                                    {if effective_config_lines.is_empty() {
                                        view! { <span class="tm-code">"（无）"</span> }.into_any()
                                    } else {
                                        effective_config_lines
                                            .into_iter()
                                            .map(|line| view! { <span class="tm-code">{line}</span> })
                                            .collect_view()
                                            .into_any()
                                    }}
                                </div>
                            </div>
                        </Card>

                        <Card
                            variant=CardVariant::Outlined
                            title="保存设置".to_string()
                            subtitle="控制台命令不会反向修改已保存的启动配置；启动参数在下次启动或重启时生效。".to_string()
                        >
                            <div class="tm-cluster">
                                {move || {
                                    let saving = ui.saving.get();
                                    let loading = saving == Some("save");
                                    let disabled = saving.is_some();
                                    view! {
                                        <Button
                                            variant=ButtonVariant::Filled
                                            loading=loading
                                            disabled=disabled
                                            on_click=save_click
                                        >
                                            "保存配置"
                                        </Button>
                                    }
                                }}
                                {move || {
                                    let state = live.status.get().state;
                                    let active = matches!(
                                        state,
                                        ProcessState::Starting
                                            | ProcessState::Running
                                            | ProcessState::Stopping
                                            | ProcessState::Restarting
                                    );
                                    let saving = ui.saving.get();
                                    let loading = saving == Some("restart");
                                    let disabled = saving.is_some();
                                    active
                                        .then(|| {
                                            view! {
                                                <Button
                                                    variant=ButtonVariant::Tonal
                                                    loading=loading
                                                    disabled=disabled
                                                    on_click=restart_click
                                                >
                                                    "保存并重启服务器"
                                                </Button>
                                            }
                                        })
                                }}
                            </div>
                        </Card>
                    </div>
                }
                .into_any()
            }}

            {move || {
                if !ui.confirm_restart.get() {
                    return ().into_any();
                }
                view! {
                    <Dialog
                        title="确认保存并重启".to_string()
                        on_close=Callback::new(move |_| ui.confirm_restart.set(false))
                    >
                        <p class="tm-body-medium">
                            "保存配置后将立即重启 tModLoader 服务器，在线玩家会被断开。"
                        </p>
                        <DialogActions>
                            <Button
                                variant=ButtonVariant::Outlined
                                on_click=Callback::new(move |_| ui.confirm_restart.set(false))
                            >
                                "取消"
                            </Button>
                            <Button variant=ButtonVariant::Error on_click=confirm_click>
                                "保存并重启"
                            </Button>
                        </DialogActions>
                    </Dialog>
                }
                .into_any()
            }}
        </div>
    }
}
