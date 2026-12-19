use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg(feature = "ssr")]
use crate::error::IntoServerFn;

/// 当前登录用户的视图模型
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrentUser {
    /// 用户角色
    pub role: String,
    /// 用户名
    pub username: String,
}

/// 读取当前登录用户；未登录时返回 `None`
#[server]
pub async fn get_current_user() -> Result<Option<CurrentUser>, ServerFnError> {
    match infra::context::claims().await {
        Ok(claims) => Ok(Some(CurrentUser {
            role: claims.role,
            username: claims.username,
        })),
        Err(infra::AppError::Domain(
            domain::DomainError::MissingToken | domain::DomainError::InvalidToken,
        )) => Ok(None),
        Err(error) => Err::<Option<CurrentUser>, _>(error).into_server_fn(),
    }
}
