use leptos::prelude::*;

use crate::icon::{Icon, IconName};

/// 按钮视觉变体
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonVariant {
    #[default]
    Filled,
    Tonal,
    Outlined,
    Text,
    Error,
    ErrorOutlined,
}

impl ButtonVariant {
    fn class(self) -> &'static str {
        match self {
            Self::Filled => "filled",
            Self::Tonal => "tonal",
            Self::Outlined => "outlined",
            Self::Text => "text",
            Self::Error => "error",
            Self::ErrorOutlined => "error-outlined",
        }
    }
}

/// Material3 按钮
#[component]
pub fn Button(
    #[prop(optional)] variant: ButtonVariant,
    #[prop(optional)] disabled: bool,
    #[prop(optional)] loading: bool,
    #[prop(default = "button")] button_type: &'static str,
    #[prop(optional)] on_click: Option<Callback<()>>,
    children: Children,
) -> impl IntoView {
    let class = format!("tm-button tm-button--{}", variant.class());
    let is_disabled = disabled || loading;

    view! {
        <button
            type=button_type
            class=class
            disabled=is_disabled
            on:click=move |_| {
                if let Some(on_click) = on_click
                    && !is_disabled
                {
                    on_click.run(());
                }
            }
        >
            {loading.then(|| view! { <span class="tm-progress__spinner" aria-hidden="true"></span> })}
            {children()}
        </button>
    }
}

/// Material3 图标按钮
#[component]
pub fn IconButton(
    label: String,
    icon: IconName,
    #[prop(optional)] disabled: bool,
    #[prop(optional)] danger: bool,
    #[prop(optional)] on_click: Option<Callback<()>>,
) -> impl IntoView {
    let class = if danger {
        "tm-icon-button tm-icon-button--danger"
    } else {
        "tm-icon-button"
    };
    let aria_label = label.clone();

    view! {
        <button
            type="button"
            class=class
            aria-label=aria_label
            title=label
            disabled=disabled
            on:click=move |_| {
                if let Some(on_click) = on_click
                    && !disabled
                {
                    on_click.run(());
                }
            }
        >
            <Icon name=icon/>
        </button>
    }
}
