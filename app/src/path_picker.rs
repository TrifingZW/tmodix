use api::server_config::PathListing;
use leptos::prelude::*;
use ui::{
    Banner, BannerVariant, Button, ButtonVariant, Dialog, DialogActions, EmptyState, IconName,
    ListItem, ProgressIndicator,
};

#[cfg(target_arch = "wasm32")]
use crate::state::report_async_error;
use crate::state::{AuthStore, Feedback, format_bytes, format_datetime};

/// 选择器用途
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PickerMode {
    Directory,
    File,
}

/// 路径选择请求
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PickerRequest {
    /// 目标表单字段键
    pub target_key: String,
    /// 对话框标题
    pub title: String,
    /// 选择目录或文件
    pub mode: PickerMode,
    /// 文件模式允许的扩展名（空表示所有文件）
    pub extensions: Vec<String>,
    /// 起始路径
    pub start_path: String,
}

type PickerListing = Option<Result<PathListing, (String, String)>>;

#[derive(Clone, Copy)]
struct PickerSignals {
    listing: RwSignal<PickerListing>,
    loading: RwSignal<bool>,
    token: RwSignal<u64>,
}

fn load_directory(
    path: String,
    include_files: bool,
    extensions: Vec<String>,
    signals: PickerSignals,
    auth: AuthStore,
    feedback: Feedback,
) {
    #[cfg(target_arch = "wasm32")]
    {
        let token = signals.token.get_untracked().wrapping_add(1);
        signals.token.set(token);
        signals.loading.set(true);
        signals.listing.set(None);
        leptos::task::spawn_local(async move {
            let requested_path = path.clone();
            let result = api::server_config::browse_paths(path, include_files, extensions).await;
            if signals.token.get_untracked() != token {
                return;
            }
            match result {
                Ok(result) => signals.listing.set(Some(Ok(result))),
                Err(error) => {
                    let message = report_async_error(error, &auth, &feedback);
                    signals.listing.set(Some(Err((requested_path, message))));
                }
            }
            signals.loading.set(false);
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = signals.token;
        let _ = (path, include_files, extensions, signals.listing, signals.loading, auth, feedback);
    }
}

/// 服务端目录/文件选择对话框
#[component]
pub(crate) fn PathPickerDialog(
    request: RwSignal<Option<PickerRequest>>,
    on_select: Callback<(String, String)>,
) -> impl IntoView {
    let auth = expect_context::<AuthStore>();
    let feedback = expect_context::<Feedback>();
    let signals = PickerSignals {
        listing: RwSignal::new(None),
        loading: RwSignal::new(false),
        token: RwSignal::new(0),
    };

    #[cfg(not(target_arch = "wasm32"))]
    let _ = (auth, feedback);

    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| {
        let Some(request) = request.get() else {
            return;
        };
        load_directory(
            request.start_path,
            request.mode == PickerMode::File,
            request.extensions,
            signals,
            auth,
            feedback,
        );
    });

    view! {
        {move || {
            let Some(current_request) = request.get() else {
                return ().into_any();
            };
            let title = current_request.title.clone();
            let target_key = current_request.target_key.clone();
            let include_files = current_request.mode == PickerMode::File;
            let extensions = current_request.extensions.clone();

            view! {
                <Dialog
                    title=title
                    on_close=Callback::new(move |_| request.set(None))
                >
                    <div class="tm-stack">
                        {move || {
                            if signals.loading.get() {
                                return view! {
                                    <ProgressIndicator label="正在读取目录…".to_string()/>
                                }
                                .into_any();
                            }
                            match signals.listing.get() {
                                None => view! {
                                    <ProgressIndicator label="正在读取目录…".to_string()/>
                                }
                                .into_any(),
                                Some(Err((failed_path, message))) => {
                                    let retry_path = failed_path;
                                    let retry_extensions = extensions.clone();
                                    let retry = Callback::new(move |_| {
                                        load_directory(
                                            retry_path.clone(),
                                            include_files,
                                            retry_extensions.clone(),
                                            signals,
                                            auth,
                                            feedback,
                                        );
                                    });
                                    view! {
                                        <Banner variant=BannerVariant::Error message=message/>
                                        <div class="tm-cluster">
                                            <Button
                                                variant=ButtonVariant::Tonal
                                                loading=signals.loading.get()
                                                on_click=retry
                                            >
                                                "重试"
                                            </Button>
                                        </div>
                                    }
                                    .into_any()
                                }
                                Some(Ok(data)) => {
                                    let path_text = data.path.clone();
                                    let parent_path = data.parent.clone();
                                    let entries_truncated = data.truncated;
                                    let current_for_select = data.path.clone();
                                    let no_entries =
                                        data.directories.is_empty() && data.files.is_empty();

                                    let select_key = target_key.clone();
                                    let select_current = Callback::new(move |_| {
                                        request.set(None);
                                        on_select
                                            .run((select_key.clone(), current_for_select.clone()));
                                    });

                                    let up_click = parent_path.clone().map(|parent| {
                                        let extensions = extensions.clone();
                                        Callback::new(move |_| {
                                            load_directory(
                                                parent.clone(),
                                                include_files,
                                                extensions.clone(),
                                                signals,
                                                auth,
                                                feedback,
                                            );
                                        })
                                    });

                                    let directories = data
                                        .directories
                                        .into_iter()
                                        .map(|entry| {
                                            let path = entry.path.clone();
                                            let extensions = extensions.clone();
                                            let on_click = Callback::new(move |_| {
                                                load_directory(
                                                    path.clone(),
                                                    include_files,
                                                    extensions.clone(),
                                                    signals,
                                                    auth,
                                                    feedback,
                                                );
                                            });
                                            view! {
                                                <ListItem
                                                    title=entry.name
                                                    description="目录".to_string()
                                                    on_click=on_click
                                                />
                                            }
                                        })
                                        .collect_view();

                                    let files = data
                                        .files
                                        .into_iter()
                                        .map(|entry| {
                                            let path = entry.path.clone();
                                            let key = target_key.clone();
                                            let on_click = Callback::new(move |_| {
                                                request.set(None);
                                                on_select.run((key.clone(), path.clone()));
                                            });
                                            let description = format!(
                                                "{} · {}",
                                                format_bytes(entry.size_bytes),
                                                format_datetime(entry.modified_at)
                                            );
                                            view! {
                                                <ListItem
                                                    title=entry.name
                                                    description=description
                                                    on_click=on_click
                                                />
                                            }
                                        })
                                        .collect_view();

                                    view! {
                                        <div class="tm-code-block">
                                            <span class="tm-code">{path_text}</span>
                                        </div>
                                        <div class="tm-cluster">
                                            {up_click
                                                .map(|on_click| {
                                                    view! {
                                                        <Button
                                                            variant=ButtonVariant::Tonal
                                                            on_click=on_click
                                                        >
                                                            "上一级"
                                                        </Button>
                                                    }
                                                })}
                                            {(!include_files)
                                                .then(|| {
                                                    view! {
                                                        <Button
                                                            variant=ButtonVariant::Filled
                                                            on_click=select_current
                                                        >
                                                            "选择当前目录"
                                                        </Button>
                                                    }
                                                })}
                                        </div>
                                        {entries_truncated
                                            .then(|| {
                                                view! {
                                                    <Banner
                                                        variant=BannerVariant::Warning
                                                        message="目录内容过多，仅显示前 2000 项。"
                                                            .to_string()
                                                    />
                                                }
                                            })}
                                        {no_entries
                                            .then(|| {
                                                view! {
                                                    <EmptyState
                                                        title="没有可选择的项目".to_string()
                                                        message="当前目录中没有可选的子目录或匹配的文件。"
                                                            .to_string()
                                                        icon=IconName::Console
                                                    />
                                                }
                                            })}
                                        <div class="tm-list">{directories}{files}</div>
                                        <DialogActions>
                                            <Button
                                                variant=ButtonVariant::Outlined
                                                on_click=Callback::new(move |_| request.set(None))
                                            >
                                                "取消"
                                            </Button>
                                        </DialogActions>
                                    }
                                    .into_any()
                                }
                            }
                        }}
                    </div>
                </Dialog>
            }
            .into_any()
        }}
    }
}
