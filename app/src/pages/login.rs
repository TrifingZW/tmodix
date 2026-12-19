use leptos::prelude::*;
use leptos_router::{NavigateOptions, components::Redirect, hooks::use_navigate};
use ui::{
    Banner, BannerVariant, Button, ButtonVariant, Card, CardVariant, Icon, IconName, InputKind,
    ProgressIndicator, TextField,
};

use crate::state::{AuthState, AuthStore, error_message};

/// 管理员登录页
#[component]
pub fn LoginPage() -> impl IntoView {
    let auth = expect_context::<AuthStore>();
    let username = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let submitting = RwSignal::new(false);
    let error = RwSignal::new(Option::<String>::None);
    let navigate = use_navigate();

    let submit = Callback::new(move |_| {
        if submitting.get_untracked() {
            return;
        }
        let username_value = username.get_untracked();
        let password_value = password.get_untracked();
        if username_value.trim().is_empty() || password_value.is_empty() {
            error.set(Some("请输入用户名和密码".to_string()));
            return;
        }

        submitting.set(true);
        error.set(None);
        let auth = auth;
        let navigate = navigate.clone();
        leptos::task::spawn_local(async move {
            match api::auth::login(username_value, password_value).await {
                Ok(()) => match api::user::get_current_user().await {
                    Ok(Some(user)) => {
                        auth.state.set(AuthState::Authenticated(user));
                        navigate("/", NavigateOptions::default());
                    }
                    Ok(None) => error.set(Some("登录状态获取失败，请重试".to_string())),
                    Err(err) => error.set(Some(error_message(err))),
                },
                Err(err) => error.set(Some(error_message(err))),
            }
            submitting.set(false);
        });
    });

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
            AuthState::Authenticated(_) => view! { <Redirect path="/"/> }.into_any(),
            AuthState::Unauthenticated => {
                view! {
                    <div class="tm-auth-page">
                        <Card
                            variant=CardVariant::Elevated
                            class="tm-auth-card".to_string()
                            title="Tmodix 管理后台".to_string()
                            subtitle="登录以管理 tModLoader 服务器".to_string()
                        >
                            <form
                                class="tm-stack"
                                on:submit=move |event| {
                                    event.prevent_default();
                                    submit.run(());
                                }
                            >
                                <TextField
                                    label="用户名".to_string()
                                    value=username
                                    help="请输入管理员账户用户名".to_string()
                                />
                                <TextField
                                    label="密码".to_string()
                                    value=password
                                    kind=InputKind::Password
                                />
                                {move || {
                                    error
                                        .get()
                                        .map(|message| {
                                            view! {
                                                <Banner
                                                    variant=BannerVariant::Error
                                                    message=message
                                                />
                                            }
                                        })
                                }}
                                {move || {
                                    view! {
                                        <Button
                                            variant=ButtonVariant::Filled
                                            button_type="submit"
                                            loading=submitting.get()
                                            disabled=submitting.get()
                                        >
                                            <Icon name=IconName::Lock/>
                                            "登录"
                                        </Button>
                                    }
                                }}
                            </form>
                        </Card>
                    </div>
                }
                .into_any()
            }
        }}
    }
}
