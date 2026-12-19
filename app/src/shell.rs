use api::user::CurrentUser;
use leptos::prelude::*;
use leptos_router::{
    NavigateOptions,
    components::Redirect,
    hooks::{use_location, use_navigate},
};
use ui::{
    Chip, ChipVariant, IconButton, IconName, NavItem, NavigationBar, ProgressIndicator, TopAppBar,
};

use crate::state::{AuthState, AuthStore, ConnectionState, Feedback, LiveStore};

const DESTINATIONS: [(&str, &str, IconName); 6] = [
    ("/", "概览", IconName::Dashboard),
    ("/console", "控制台", IconName::Console),
    ("/players", "玩家", IconName::Players),
    ("/commands", "指令", IconName::Commands),
    ("/server-config", "服务器配置", IconName::ServerConfig),
    ("/settings", "设置", IconName::Settings),
];

/// 受保护页面：根据认证状态渲染应用外壳或跳转登录
#[component]
pub fn ProtectedPage(children: ChildrenFn) -> impl IntoView {
    let auth = expect_context::<AuthStore>();

    view! {
        {move || match auth.state.get() {
            AuthState::Loading => {
                view! {
                    <div class="tm-shell-loading">
                        <ProgressIndicator label="正在校验会话…".to_string()/>
                    </div>
                }
                .into_any()
            }
            AuthState::Unauthenticated => view! { <Redirect path="/login"/> }.into_any(),
            AuthState::Authenticated(user) => {
                let children = children.clone();
                view! { <AppShell user=user>{children()}</AppShell> }.into_any()
            }
        }}
    }
}

/// 应用外壳：顶部栏、自适应导航与内容区
#[component]
fn AppShell(user: CurrentUser, children: Children) -> impl IntoView {
    let auth = expect_context::<AuthStore>();
    let live = expect_context::<LiveStore>();
    let feedback = expect_context::<Feedback>();
    let location = use_location();
    let navigate = use_navigate();

    let logout_navigate = navigate.clone();
    let logout = Callback::new(move |_| {
        let auth = auth;
        let live = live;
        let feedback = feedback;
        let navigate = logout_navigate.clone();
        leptos::task::spawn_local(async move {
            match api::auth::logout().await {
                Ok(()) => {
                    auth.logout_local();
                    live.reset();
                    feedback.show("已注销");
                    navigate("/login", NavigateOptions::default());
                }
                Err(error) => crate::state::handle_error(error, &feedback, &auth),
            }
        });
    });

    let nav_location = location.clone();
    let nav_navigate = navigate.clone();
    let username = user.username.clone();

    view! {
        <div class="tm-app-shell">
            {move || {
                let path = location.pathname.get();
                let title = page_title(&path).to_string();
                let username = username.clone();
                view! {
                    <TopAppBar title=title>
                        {move || {
                            let (label, variant, icon) = match live.connection.get() {
                                ConnectionState::Connected => {
                                    ("实时连接", ChipVariant::Primary, IconName::Check)
                                }
                                ConnectionState::Connecting => {
                                    ("连接中", ChipVariant::Tertiary, IconName::Refresh)
                                }
                                ConnectionState::Reconnecting => {
                                    ("重连中", ChipVariant::Error, IconName::Warning)
                                }
                                ConnectionState::Closed => {
                                    ("已断开", ChipVariant::Neutral, IconName::Close)
                                }
                            };
                            view! {
                                <Chip label=label.to_string() variant=variant icon=icon/>
                            }
                        }}
                        <Chip
                            label=username
                            variant=ChipVariant::Neutral
                            icon=IconName::User
                        />
                        <IconButton
                            label="注销".to_string()
                            icon=IconName::Logout
                            danger=true
                            on_click=logout
                        />
                    </TopAppBar>
                }
            }}

            <NavigationBar>
                {move || {
                    let path = nav_location.pathname.get();
                    DESTINATIONS
                        .iter()
                        .map(|(target, label, icon)| {
                            let active = path == *target;
                            let navigate = nav_navigate.clone();
                            let target_owned = (*target).to_string();
                            let on_click = Callback::new(move |_| {
                                navigate(&target_owned, NavigateOptions::default());
                            });
                            view! {
                                <NavItem
                                    label=(*label).to_string()
                                    icon=*icon
                                    active=active
                                    on_click=on_click
                                />
                            }
                        })
                        .collect_view()
                }}
            </NavigationBar>

            <main class="tm-app-shell__content">{children()}</main>
        </div>
    }
}

fn page_title(path: &str) -> &'static str {
    DESTINATIONS
        .iter()
        .find(|(target, _, _)| *target == path)
        .map_or("Tmodix", |(_, label, _)| *label)
}
