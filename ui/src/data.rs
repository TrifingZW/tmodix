use leptos::prelude::*;

/// 响应式数据表容器
#[component]
pub fn DataTable(children: Children) -> impl IntoView {
    view! {
        <div class="tm-table-wrap">
            <table class="tm-data-table">{children()}</table>
        </div>
    }
}

/// 日志视口
#[component]
pub fn ConsoleSurface(
    label: String,
    children: Children,
    #[prop(optional)] node_ref: NodeRef<leptos::html::Div>,
) -> impl IntoView {
    view! {
        <div
            class="tm-log-surface"
            role="log"
            aria-label=label
            aria-live="polite"
            node_ref=node_ref
        >
            {children()}
        </div>
    }
}

/// 日志行语义类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConsoleTone {
    #[default]
    Stdout,
    Stderr,
    System,
}

/// 日志行
#[component]
pub fn ConsoleLine(
    time: String,
    text: String,
    #[prop(optional)] tone: ConsoleTone,
) -> impl IntoView {
    let class = match tone {
        ConsoleTone::Stdout => "tm-log-line",
        ConsoleTone::Stderr => "tm-log-line tm-log-line--stderr",
        ConsoleTone::System => "tm-log-line tm-log-line--system",
    };

    view! {
        <div class=class>
            <span class="tm-log-line__time">{time}</span>
            <span class="tm-log-line__text">{text}</span>
        </div>
    }
}
