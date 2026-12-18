use leptos::prelude::*;

use crate::icon::{Icon, IconName};

/// 顶部应用栏
#[component]
pub fn TopAppBar(title: String, children: Children) -> impl IntoView {
    view! {
        <header class="tm-top-app-bar">
            <h1 class="tm-top-app-bar__title">{title}</h1>
            <div class="tm-top-app-bar__actions">{children()}</div>
        </header>
    }
}

/// 自适应导航容器
#[component]
pub fn NavigationBar(children: Children) -> impl IntoView {
    view! {
        <nav class="tm-navigation" aria-label="主导航">
            {children()}
        </nav>
    }
}

/// 导航项
#[component]
pub fn NavItem(
    label: String,
    icon: IconName,
    active: bool,
    on_click: Callback<()>,
) -> impl IntoView {
    let class = if active {
        "tm-nav-item tm-nav-item--active"
    } else {
        "tm-nav-item"
    };
    let aria_current = if active {
        Some("page")
    } else {
        None
    };

    view! {
        <button
            type="button"
            class=class
            aria-current=aria_current
            on:click=move |_| on_click.run(())
        >
            <span class="tm-nav-item__icon">
                <Icon name=icon/>
            </span>
            <span>{label}</span>
        </button>
    }
}
