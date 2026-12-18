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
#[component]
pub fn SelectField(
    label: String,
    value: RwSignal<String>,
    options: Vec<(String, String)>,
    #[prop(optional)] help: String,
    #[prop(optional)] disabled: bool,
) -> impl IntoView {
    view! {
        <label class="tm-text-field">
            <span class="tm-text-field__label">{label}</span>
            <select
                class="tm-select__control"
                prop:value=move || value.get()
                disabled=disabled
                on:change=move |event| value.set(event_target_value(&event))
            >
                <option value="">"请选择"</option>
                {options
                    .into_iter()
                    .map(|(option_value, option_label)| {
                        view! { <option value=option_value.clone()>{option_label}</option> }
                    })
                    .collect_view()}
            </select>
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
                    checked.update(|value| *value = !*value);
                }
            }
        >
            <span class="tm-switch__thumb"></span>
        </button>
    }
}
