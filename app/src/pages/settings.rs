use api::tmodloader::SettingsSummary;
use leptos::prelude::*;
use ui::{
    Banner, BannerVariant, Button, ButtonVariant, Card, CardVariant, Chip, ChipVariant, IconName,
    ProgressIndicator, PropertyItem, PropertyList,
};

use crate::state::{AuthStore, Feedback};

fn fetch_summary(
    data: RwSignal<Option<Result<SettingsSummary, String>>>,
    auth: AuthStore,
    feedback: Feedback,
) {
    #[cfg(target_arch = "wasm32")]
    {
        leptos::task::spawn_local(async move {
            match api::tmodloader::get_settings_summary().await {
                Ok(summary) => data.set(Some(Ok(summary))),
                Err(error) => {
                    let message = crate::state::error_message(error);
                    if matches!(
                        message.as_str(),
                        "未提供授权令牌" | "无效的授权令牌" | "无权执行该操作"
                    ) {
                        auth.logout_local();
                        feedback.show_error("会话已过期或无权操作，请重新登录");
                    } else {
                        feedback.show_error(message.clone());
                    }
                    data.set(Some(Err(message)));
                }
            }
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (data, auth, feedback);
    }
}

/// 设置页（只读展示配置）
#[component]
pub fn SettingsPage() -> impl IntoView {
    let auth = expect_context::<AuthStore>();
    let feedback = expect_context::<Feedback>();
    let data = RwSignal::new(Option::<Result<SettingsSummary, String>>::None);

    fetch_summary(data, auth, feedback);

    let retry = Callback::new(move |_| {
        data.set(None);
        fetch_summary(data, auth, feedback);
    });

    view! {
        <div class="tm-page">
            {move || match data.get() {
                None => {
                    view! {
                        <Card variant=CardVariant::Outlined title="设置".to_string()>
                            <ProgressIndicator label="正在读取配置…".to_string()/>
                        </Card>
                    }
                    .into_any()
                }
                Some(Err(error)) => {
                    view! {
                        <Card variant=CardVariant::Outlined title="设置".to_string()>
                            <Banner variant=BannerVariant::Error message=error/>
                            <div class="tm-cluster">
                                <Button
                                    variant=ButtonVariant::Tonal
                                    on_click=retry
                                >
                                    "重试"
                                </Button>
                            </div>
                        </Card>
                    }
                    .into_any()
                }
                Some(Ok(summary)) => {
                    let launcher_args = if summary.launcher_args.is_empty() {
                        "（无）".to_string()
                    } else {
                        summary.launcher_args.join(" ")
                    };
                    let extra_args = if summary.extra_args.is_empty() {
                        "（无）".to_string()
                    } else {
                        summary.extra_args.join(" ")
                    };
                    let attempts = if summary.max_restart_attempts == 0 {
                        "不限制".to_string()
                    } else {
                        format!("{} 次", summary.max_restart_attempts)
                    };

                    let path_items = vec![
                        PropertyItem::mono("服务器目录", summary.server_dir.clone()),
                        PropertyItem::mono("启动程序", summary.executable.clone()),
                        PropertyItem::mono("启动器参数", launcher_args),
                        PropertyItem::mono("附加参数", extra_args),
                        PropertyItem::mono("生成的配置文件", summary.config_path.clone()),
                    ];
                    let policy_items = vec![
                        PropertyItem::new(
                            "启动 Tmodix 后自动启动",
                            if summary.auto_start { "是" } else { "否" },
                        ),
                        PropertyItem::new(
                            "异常退出自动拉起",
                            if summary.restart_on_crash { "是" } else { "否" },
                        ),
                        PropertyItem::new("连续重试上限", attempts),
                        PropertyItem::new(
                            "重试退避基数",
                            format!("{} 秒（指数递增，上限 300 秒）", summary.restart_backoff_seconds),
                        ),
                        PropertyItem::new(
                            "优雅停止超时",
                            format!("{} 秒", summary.stop_timeout_seconds),
                        ),
                        PropertyItem::new(
                            "启动就绪超时",
                            format!("{} 秒", summary.startup_timeout_seconds),
                        ),
                        PropertyItem::new(
                            "玩家列表轮询间隔",
                            format!("{} 秒", summary.players_refresh_seconds),
                        ),
                        PropertyItem::new(
                            "控制台历史行数",
                            format!("{} 行", summary.console_buffer_lines),
                        ),
                    ];

                    view! {
                        <div class="tm-stack">
                            {(!summary.configured)
                                .then(|| {
                                    view! {
                                        <Banner
                                            variant=BannerVariant::Warning
                                            title="尚未配置".to_string()
                                            message="请编辑 config.toml 的 [tmodloader] 配置 server_dir 与 executable，然后重启 Tmodix。".to_string()
                                        />
                                    }
                                })}

                            <Card
                                variant=CardVariant::Outlined
                                title="服务器路径".to_string()
                                subtitle="配置来源：config.toml（只读展示）".to_string()
                            >
                                <div class="tm-cluster">
                                    {if summary.configured {
                                        view! {
                                            <Chip
                                                label="已配置".to_string()
                                                variant=ChipVariant::Primary
                                                icon=IconName::Check
                                            />
                                        }
                                    } else {
                                        view! {
                                            <Chip
                                                label="未配置".to_string()
                                                variant=ChipVariant::Tertiary
                                                icon=IconName::Warning
                                            />
                                        }
                                    }}
                                </div>
                                <PropertyList items=path_items/>
                                <div class="tm-body-small tm-muted">
                                    "修改 config.toml 后需重启 Tmodix 生效"
                                </div>
                            </Card>

                            <Card
                                variant=CardVariant::Outlined
                                title="运行与重启策略".to_string()
                            >
                                <PropertyList items=policy_items/>
                            </Card>

                            <Banner
                                variant=BannerVariant::Info
                                message="Tmodix 不下载、不更新、不修改 tModLoader 应用文件；服务器目录仅用于路径校验与作为子进程工作目录。".to_string()
                            />
                        </div>
                    }
                    .into_any()
                }
            }}
        </div>
    }
}
