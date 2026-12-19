use leptos::prelude::*;

use crate::icon::{Icon, IconName};

/// 卡片视觉变体
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CardVariant {
    Elevated,
    Filled,
    #[default]
    Outlined,
}

impl CardVariant {
    fn class(self) -> &'static str {
        match self {
            Self::Elevated => "elevated",
            Self::Filled => "filled",
            Self::Outlined => "outlined",
        }
    }
}

/// Material3 卡片
#[component]
pub fn Card(
    #[prop(optional)] variant: CardVariant,
    #[prop(optional)] title: Option<String>,
    #[prop(optional)] subtitle: Option<String>,
    #[prop(optional)] class: String,
    #[prop(optional)] header_extra: Option<AnyView>,
    children: Children,
) -> impl IntoView {
    let mut card_class = format!("tm-card tm-card--{}", variant.class());
    if !class.is_empty() {
        card_class.push(' ');
        card_class.push_str(&class);
    }

    view! {
        <section class=card_class>
            {title.map(|title| {
                view! {
                    <header class="tm-card__header">
                        <div class="tm-stack tm-stack--tight">
                            <h2 class="tm-card__title">{title}</h2>
                            {subtitle.map(|subtitle| {
                                view! { <p class="tm-card__subtitle">{subtitle}</p> }
                            })}
                        </div>
                        {header_extra}
                    </header>
                }
            })}
            {children()}
        </section>
    }
}

/// 状态标签变体
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChipVariant {
    #[default]
    Neutral,
    Primary,
    Tertiary,
    Error,
}

impl ChipVariant {
    fn class(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Primary => "primary",
            Self::Tertiary => "tertiary",
            Self::Error => "error",
        }
    }
}

/// Material3 状态标签
#[component]
pub fn Chip(
    label: String,
    #[prop(optional)] variant: ChipVariant,
    #[prop(optional)] icon: Option<IconName>,
    #[prop(optional)] loading: bool,
) -> impl IntoView {
    let class = format!("tm-chip tm-chip--{}", variant.class());

    view! {
        <span class=class>
            {loading
                .then(|| view! { <span class="tm-chip__spinner" aria-hidden="true"></span> })}
            {(!loading)
                .then(|| icon.map(|icon| view! { <Icon name=icon/> }))}
            <span>{label}</span>
        </span>
    }
}

/// 提示横幅变体
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BannerVariant {
    #[default]
    Info,
    Warning,
    Error,
}

impl BannerVariant {
    fn class(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// Material3 提示横幅
#[component]
pub fn Banner(
    message: String,
    #[prop(optional)] variant: BannerVariant,
    #[prop(optional)] title: Option<String>,
    #[prop(optional)] icon: Option<IconName>,
) -> impl IntoView {
    let class = format!("tm-banner tm-banner--{}", variant.class());
    let default_icon = match variant {
        BannerVariant::Error => IconName::Error,
        BannerVariant::Warning => IconName::Warning,
        BannerVariant::Info => IconName::Info,
    };

    view! {
        <div class=class role="status">
            <Icon name=icon.unwrap_or(default_icon)/>
            <div class="tm-stack tm-stack--tight">
                {title.map(|title| view! { <span class="tm-banner__title">{title}</span> })}
                <span>{message}</span>
            </div>
        </div>
    }
}

/// 加载进度指示
#[component]
pub fn ProgressIndicator(#[prop(optional)] label: String) -> impl IntoView {
    view! {
        <div class="tm-progress" role="status">
            <span class="tm-progress__spinner" aria-hidden="true"></span>
            {(!label.is_empty()).then(|| view! { <span>{label}</span> })}
        </div>
    }
}

/// 空状态占位
#[component]
pub fn EmptyState(
    title: String,
    message: String,
    #[prop(optional)] icon: Option<IconName>,
) -> impl IntoView {
    view! {
        <div class="tm-empty-state">
            {icon.map(|icon| view! { <Icon name=icon/> })}
            <h3 class="tm-empty-state__title">{title}</h3>
            <p class="tm-empty-state__message">{message}</p>
        </div>
    }
}

/// 分割线
#[component]
pub fn Divider() -> impl IntoView {
    view! { <hr class="tm-divider"/> }
}

/// 可选列表项
#[component]
pub fn ListItem(
    title: String,
    #[prop(optional)] description: Option<String>,
    #[prop(optional)] selected: bool,
    on_click: Callback<()>,
) -> impl IntoView {
    let class = if selected {
        "tm-list-item tm-list-item--selected"
    } else {
        "tm-list-item"
    };

    view! {
        <button type="button" class=class on:click=move |_| on_click.run(())>
            <span class="tm-list-item__title">{title}</span>
            {description.map(|description| {
                view! { <span class="tm-list-item__description">{description}</span> }
            })}
        </button>
    }
}

/// 属性列表条目
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyItem {
    pub label: String,
    pub value: String,
    pub mono: bool,
}

impl PropertyItem {
    /// 创建普通属性条目
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            mono: false,
        }
    }

    /// 创建等宽展示条目
    pub fn mono(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            mono: true,
        }
    }
}

/// 只读属性列表
#[component]
pub fn PropertyList(items: Vec<PropertyItem>) -> impl IntoView {
    view! {
        <dl class="tm-property-list">
            {items
                .into_iter()
                .map(|item| {
                    let value_class = if item.mono {
                        "tm-property-list__value tm-property-list__value--mono"
                    } else {
                        "tm-property-list__value"
                    };
                    view! {
                        <div class="tm-property-list__row">
                            <dt class="tm-property-list__label">{item.label}</dt>
                            <dd class=value_class>{item.value}</dd>
                        </div>
                    }
                })
                .collect_view()}
        </dl>
    }
}
