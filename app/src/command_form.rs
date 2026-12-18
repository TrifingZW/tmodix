use std::collections::BTreeMap;

use api::tmodloader::{ArgKind, ArgSpec, ArgValue, CommandSpec};
use leptos::prelude::*;
use ui::{Banner, BannerVariant, Button, ButtonVariant, InputKind, SelectField, Switch, TextField};

#[derive(Clone)]
struct Field {
    arg: ArgSpec,
    text: RwSignal<String>,
    flag: RwSignal<bool>,
}

/// 根据命令能力规格动态生成参数表单
#[component]
pub fn CommandForm(
    spec: CommandSpec,
    player_options: Vec<String>,
    #[prop(optional)] preset_player: String,
    #[prop(optional)] disabled: bool,
    #[prop(optional)] loading: bool,
    on_submit: Callback<BTreeMap<String, ArgValue>>,
) -> impl IntoView {
    let local_error = RwSignal::new(Option::<String>::None);
    let has_preset_player = !preset_player.is_empty();
    let sensitive = spec.sensitive;

    let fields: Vec<Field> = spec
        .args
        .into_iter()
        .map(|arg| {
            let default_text = match (&arg.kind, &arg.default) {
                (
                    ArgKind::Boolean {
                        ..
                    },
                    _,
                ) => String::new(),
                (_, Some(ArgValue::Text(value))) => value.clone(),
                (_, Some(ArgValue::Integer(number))) => number.to_string(),
                (_, Some(ArgValue::Enum(value))) => value.clone(),
                (_, Some(ArgValue::Player(value))) => value.clone(),
                (ArgKind::Player, _) => preset_player.clone(),
                _ => String::new(),
            };
            let default_flag = matches!(&arg.default, Some(ArgValue::Boolean(true)));
            Field {
                arg,
                text: RwSignal::new(default_text),
                flag: RwSignal::new(default_flag),
            }
        })
        .collect();

    let fields_for_submit = fields.clone();
    let player_options_for_view = player_options;

    view! {
        <form
            class="tm-stack"
            on:submit=move |event| {
                event.prevent_default();
                if disabled || loading {
                    return;
                }
                local_error.set(None);

                let mut values = BTreeMap::new();
                for field in &fields_for_submit {
                    match &field.arg.kind {
                        ArgKind::Boolean { .. } => {
                            values.insert(
                                field.arg.key.clone(),
                                ArgValue::Boolean(field.flag.get_untracked()),
                            );
                        }
                        ArgKind::Integer { .. } => {
                            let raw = field.text.get_untracked();
                            let raw = raw.trim();
                            if raw.is_empty() {
                                if field.arg.required {
                                    local_error.set(Some(format!("请填写{}", field.arg.label)));
                                    return;
                                }
                                continue;
                            }
                            match raw.parse::<i64>() {
                                Ok(number) => {
                                    values.insert(
                                        field.arg.key.clone(),
                                        ArgValue::Integer(number),
                                    );
                                }
                                Err(_) => {
                                    local_error
                                        .set(Some(format!("{} 必须是整数", field.arg.label)));
                                    return;
                                }
                            }
                        }
                        ArgKind::Enum { .. } => {
                            let value = field.text.get_untracked();
                            if value.trim().is_empty() {
                                if field.arg.required {
                                    local_error.set(Some(format!("请选择{}", field.arg.label)));
                                    return;
                                }
                                continue;
                            }
                            values.insert(field.arg.key.clone(), ArgValue::Enum(value));
                        }
                        ArgKind::Player => {
                            let value = field.text.get_untracked();
                            if value.trim().is_empty() {
                                if field.arg.required {
                                    local_error.set(Some(format!("请选择{}", field.arg.label)));
                                    return;
                                }
                                continue;
                            }
                            values.insert(field.arg.key.clone(), ArgValue::Player(value));
                        }
                        ArgKind::Text { .. } => {
                            let value = field.text.get_untracked();
                            if value.trim().is_empty() {
                                if field.arg.required {
                                    local_error.set(Some(format!("请填写{}", field.arg.label)));
                                    return;
                                }
                                continue;
                            }
                            values.insert(field.arg.key.clone(), ArgValue::Text(value));
                        }
                    }
                }

                on_submit.run(values);
            }
        >
            {fields
                .into_iter()
                .map(|field| {
                    let Field { arg, text, flag } = field;
                    let ArgSpec { label, help, kind, required, .. } = arg;
                    let label = if required { format!("{label} *") } else { label };
                    let help = help.unwrap_or_default();

                    match kind {
                        ArgKind::Boolean { .. } => {
                            view! {
                                <div class="tm-switch-row">
                                    <span class="tm-body-medium">{label.clone()}</span>
                                    <Switch checked=flag label=label disabled=disabled/>
                                </div>
                            }
                            .into_any()
                        }
                        ArgKind::Integer { min, max } => {
                            view! {
                                <TextField
                                    label=label
                                    value=text
                                    kind=InputKind::Number
                                    help=format!("范围 {min} 到 {max}")
                                    disabled=disabled
                                />
                            }
                            .into_any()
                        }
                        ArgKind::Text { .. } => {
                            view! {
                                <TextField
                                    label=label
                                    value=text
                                    kind=if sensitive {
                                        InputKind::Password
                                    } else {
                                        InputKind::Text
                                    }
                                    help=help
                                    disabled=disabled
                                />
                            }
                            .into_any()
                        }
                        ArgKind::Enum { options } => {
                            let options =
                                options.into_iter().map(|option| (option.clone(), option)).collect();
                            view! {
                                <SelectField
                                    label=label
                                    value=text
                                    options=options
                                    help=help
                                    disabled=disabled
                                />
                            }
                            .into_any()
                        }
                        ArgKind::Player => {
                            if has_preset_player {
                                view! {
                                    <TextField
                                        label=label
                                        value=text
                                        help="已绑定选中的玩家".to_string()
                                        disabled=true
                                    />
                                }
                                .into_any()
                            } else if player_options_for_view.is_empty() {
                                view! {
                                    <SelectField
                                        label=label
                                        value=text
                                        options=Vec::new()
                                        help="暂无在线玩家，请先在“玩家”页刷新列表".to_string()
                                        disabled=true
                                    />
                                }
                                .into_any()
                            } else {
                                let options = player_options_for_view
                                    .iter()
                                    .map(|player| (player.clone(), player.clone()))
                                    .collect();
                                view! {
                                    <SelectField
                                        label=label
                                        value=text
                                        options=options
                                        help=help
                                        disabled=disabled
                                    />
                                }
                                .into_any()
                            }
                        }
                    }
                })
                .collect_view()}

            {move || {
                local_error
                    .get()
                    .map(|message| view! { <Banner variant=BannerVariant::Error message=message/> })
            }}

            <div class="tm-dialog__actions">
                <Button
                    variant=ButtonVariant::Filled
                    button_type="submit"
                    loading=loading
                    disabled=disabled
                >
                    "执行命令"
                </Button>
            </div>
        </form>
    }
}
