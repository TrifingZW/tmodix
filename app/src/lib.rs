#![recursion_limit = "1024"]

//! 应用层：装配页面、元信息与路由。

mod command_form;
mod live;
mod pages;
mod path_picker;
mod shell;
mod state;

use leptos::prelude::*;
use leptos_meta::{MetaTags, Stylesheet, Title, provide_meta_context};
use leptos_router::{
    StaticSegment,
    components::{Route, Router, Routes},
};
use ui::{Snackbar, SnackbarVariant};

use crate::{
    live::{AuthLoader, LiveConnection},
    pages::{
        CommandsPage, ConsolePage, DashboardPage, LoginPage, NotFound, PlayersPage,
        ServerConfigPage, SettingsPage,
    },
    shell::ProtectedPage,
    state::{AuthStore, CatalogStore, ClockStore, Feedback, LiveStore},
};

/// HTML 文档骨架，由服务端在 SSR 时渲染
pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="zh-CN">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <AutoReload options=options.clone()/>
                <HydrationScripts options/>
                <MetaTags/>
            </head>
            <body>
                <App/>
            </body>
        </html>
    }
}

/// 应用根组件，装配元信息、全局状态与路由
#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();

    let auth = AuthStore::new();
    let live = LiveStore::new();
    let feedback = Feedback::new();
    let catalog = CatalogStore::new();
    let clock = ClockStore::new();
    provide_context(auth);
    provide_context(live);
    provide_context(feedback);
    provide_context(catalog);
    provide_context(clock);

    #[cfg(target_arch = "wasm32")]
    {
        let now = clock.now;
        if let Ok(handle) = set_interval_with_handle(
            move || now.set(crate::state::now_timestamp()),
            std::time::Duration::from_secs(1),
        ) {
            on_cleanup(move || handle.clear());
        }
    }

    view! {
        <Stylesheet id="leptos" href="/pkg/tmodix.css"/>
        <Title text="Tmodix"/>

        <Router>
            <AuthLoader/>
            <LiveConnection/>

            <Routes fallback=|| view! { <NotFound/> }>
                <Route path=StaticSegment("login") view=LoginPage/>
                <Route
                    path=StaticSegment("")
                    view=|| view! { <ProtectedPage><DashboardPage/></ProtectedPage> }
                />
                <Route
                    path=StaticSegment("console")
                    view=|| view! { <ProtectedPage><ConsolePage/></ProtectedPage> }
                />
                <Route
                    path=StaticSegment("players")
                    view=|| view! { <ProtectedPage><PlayersPage/></ProtectedPage> }
                />
                <Route
                    path=StaticSegment("commands")
                    view=|| view! { <ProtectedPage><CommandsPage/></ProtectedPage> }
                />
                <Route
                    path=StaticSegment("server-config")
                    view=|| view! { <ProtectedPage><ServerConfigPage/></ProtectedPage> }
                />
                <Route
                    path=StaticSegment("settings")
                    view=|| view! { <ProtectedPage><SettingsPage/></ProtectedPage> }
                />
            </Routes>

            {move || match feedback.message.get() {
                Some(message) => {
                    let variant = if feedback.is_error.get() {
                        SnackbarVariant::Error
                    } else {
                        SnackbarVariant::Neutral
                    };
                    view! {
                        <Snackbar
                            message=message
                            variant=variant
                            on_close=Callback::new(move |_| feedback.clear())
                        />
                    }
                    .into_any()
                }
                None => ().into_any(),
            }}
        </Router>
    }
}
