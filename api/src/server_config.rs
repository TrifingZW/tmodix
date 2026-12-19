//! 服务端启动参数配置的 Server Functions 与共享 DTO。

pub use domain::{
    IssueSeverity, JourneyPermissions, ParamCategory, ParamKind, ParamOption, PasswordAction,
    ServerConfigInput, ServerConfigView, ServerParamSpec, ServerSettings, TriState,
    ValidationIssue, field_map_to_settings, server_param_specs, settings_to_field_map,
    validate_server_settings,
};
use leptos::prelude::*;

#[cfg(feature = "ssr")]
use crate::error::IntoServerFn;

/// 获取服务端启动配置视图（密码脱敏）
#[server]
pub async fn get_server_config() -> Result<ServerConfigView, ServerFnError> {
    infra::context::require_admin().await.into_server_fn()?;
    let state = infra::context::state().into_server_fn()?;

    Ok(state.server_config.view().await)
}

/// 保存服务端启动配置并返回最新视图
#[server(input = server_fn::codec::Json)]
pub async fn save_server_config(
    input: ServerConfigInput,
    expected_revision: u64,
) -> Result<ServerConfigView, ServerFnError> {
    infra::context::require_admin().await.into_server_fn()?;
    let state = infra::context::state().into_server_fn()?;

    state.server_config.save(input, expected_revision).await.into_server_fn()
}
