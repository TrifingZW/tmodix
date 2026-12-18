use leptos::prelude::*;
use leptos_router::{NavigateOptions, hooks::use_navigate};
use ui::{Button, ButtonVariant, Card, CardVariant, EmptyState, IconName};

/// 路由未命中页面
#[component]
pub fn NotFound() -> impl IntoView {
    let navigate = use_navigate();
    let home_click = Callback::new(move |_| navigate("/", NavigateOptions::default()));

    view! {
        <div class="tm-auth-page">
            <Card variant=CardVariant::Elevated title="页面不存在".to_string()>
                <EmptyState
                    title="找不到该页面".to_string()
                    message="请求的单页应用路由不存在。".to_string()
                    icon=IconName::Info
                />
                <div class="tm-cluster">
                    <Button variant=ButtonVariant::Tonal on_click=home_click>
                        "返回概览"
                    </Button>
                </div>
            </Card>
        </div>
    }
}
