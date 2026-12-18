use leptos::prelude::*;

use crate::{button::IconButton, icon::IconName};

/// Material3 对话框
#[component]
pub fn Dialog(title: String, on_close: Callback<()>, children: Children) -> impl IntoView {
    let aria_label = title.clone();

    view! {
        <div class="tm-dialog-scrim">
            <div class="tm-dialog" role="dialog" aria-modal="true" aria-label=aria_label>
                <header class="tm-dialog__header">
                    <h2 class="tm-dialog__title">{title}</h2>
                    <IconButton
                        label="关闭对话框".to_string()
                        icon=IconName::Close
                        on_click=on_close
                    />
                </header>
                <div class="tm-dialog__body">{children()}</div>
            </div>
        </div>
    }
}

/// 对话框底部操作区
#[component]
pub fn DialogActions(children: Children) -> impl IntoView {
    view! { <div class="tm-dialog__actions">{children()}</div> }
}

/// 底部消息条变体
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SnackbarVariant {
    #[default]
    Neutral,
    Error,
}

/// Material3 底部消息条
#[component]
pub fn Snackbar(
    message: String,
    #[prop(optional)] variant: SnackbarVariant,
    on_close: Callback<()>,
) -> impl IntoView {
    let class = match variant {
        SnackbarVariant::Neutral => "tm-snackbar",
        SnackbarVariant::Error => "tm-snackbar tm-snackbar--error",
    };

    view! {
        <div class=class role="status">
            <span class="tm-snackbar__message">{message}</span>
            <IconButton label="关闭提示".to_string() icon=IconName::Close on_click=on_close/>
        </div>
    }
}
