use leptos::prelude::*;

/// 文本输入类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputKind {
    #[default]
    Text,
    Password,
    Email,
    Number,
}

impl InputKind {
    fn input_type(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Password => "password",
            Self::Email => "email",
            Self::Number => "number",
        }
    }
}

/// Material3 描边文本输入框
#[component]
pub fn TextField(
    label: String,
    value: RwSignal<String>,
    #[prop(optional)] kind: InputKind,
    #[prop(optional)] error: String,
    #[prop(optional)] help: String,
    #[prop(optional)] placeholder: String,
    #[prop(optional)] disabled: bool,
) -> impl IntoView {
    let has_error = !error.is_empty();
    let class = if has_error {
        "tm-text-field tm-text-field--error"
    } else {
        "tm-text-field"
    };

    view! {
        <label class=class>
            <span class="tm-text-field__label">{label}</span>
            <span class="tm-text-field__control">
                <input
                    class="tm-text-field__input"
                    type=kind.input_type()
                    prop:value=move || value.get()
                    placeholder=placeholder
                    disabled=disabled
                    on:input=move |event| value.set(event_target_value(&event))
                />
            </span>
            {(!error.is_empty())
                .then(|| view! { <span class="tm-text-field__error">{error}</span> })}
            {(!help.is_empty())
                .then(|| view! { <span class="tm-text-field__support">{help}</span> })}
        </label>
    }
}

/// 多行文本输入框
#[component]
pub fn TextArea(
    label: String,
    value: RwSignal<String>,
    #[prop(optional)] error: String,
    #[prop(optional)] help: String,
    #[prop(optional)] placeholder: String,
    #[prop(optional)] disabled: bool,
) -> impl IntoView {
    view! {
        <label class="tm-text-field">
            <span class="tm-text-field__label">{label}</span>
            <textarea
                class="tm-text-field__textarea"
                prop:value=move || value.get()
                placeholder=placeholder
                disabled=disabled
                on:input=move |event| value.set(event_target_value(&event))
            ></textarea>
            {(!error.is_empty())
                .then(|| view! { <span class="tm-text-field__error">{error}</span> })}
            {(!help.is_empty())
                .then(|| view! { <span class="tm-text-field__support">{help}</span> })}
        </label>
    }
}

/// Material3 下拉选择框
///
/// `placeholder` 传入空字符串时不渲染空值选项；缺省使用“请选择”。
#[component]
pub fn SelectField(
    label: String,
    value: RwSignal<String>,
    options: Vec<(String, String)>,
    #[prop(optional)] placeholder: Option<String>,
    #[prop(optional)] error: String,
    #[prop(optional)] help: String,
    #[prop(optional)] disabled: bool,
) -> impl IntoView {
    let placeholder = placeholder.unwrap_or_else(|| "请选择".to_string());
    let class = if error.is_empty() {
        "tm-text-field"
    } else {
        "tm-text-field tm-text-field--error"
    };

    view! {
        <label class=class>
            <span class="tm-text-field__label">{label}</span>
            <select
                class="tm-select__control"
                prop:value=move || value.get()
                disabled=disabled
                on:change=move |event| value.set(event_target_value(&event))
            >
                {(!placeholder.is_empty())
                    .then(|| view! { <option value="">{placeholder}</option> })}
                {options
                    .into_iter()
                    .map(|(option_value, option_label)| {
                        view! { <option value=option_value.clone()>{option_label}</option> }
                    })
                    .collect_view()}
            </select>
            {(!error.is_empty())
                .then(|| view! { <span class="tm-text-field__error">{error}</span> })}
            {(!help.is_empty())
                .then(|| view! { <span class="tm-text-field__support">{help}</span> })}
        </label>
    }
}

/// Material3 开关
#[component]
pub fn Switch(
    checked: RwSignal<bool>,
    label: String,
    #[prop(optional)] disabled: bool,
    #[prop(optional)] on_change: Option<Callback<bool>>,
) -> impl IntoView {
    view! {
        <button
            type="button"
            class="tm-switch"
            role="switch"
            aria-label=label
            aria-checked=move || checked.get()
            disabled=disabled
            on:click=move |_| {
                if !disabled {
                    let next = !checked.get_untracked();
                    checked.set(next);
                    if let Some(on_change) = on_change {
                        on_change.run(next);
                    }
                }
            }
        >
            <span class="tm-switch__thumb"></span>
        </button>
    }
}
