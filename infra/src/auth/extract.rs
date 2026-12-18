use axum::{extract::FromRequestParts, http::request::Parts};
use axum_extra::{
    TypedHeader,
    extract::CookieJar,
    headers::{Authorization, authorization::Bearer},
};
use domain::DomainError;

use crate::{
    auth::{Claims, Keys, SESSION_COOKIE},
    context,
    error::AppError,
};

impl<S> FromRequestParts<S> for Claims
where
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let keys = context::state()?.keys;
        claims_from_parts(parts, &keys).await
    }
}

/// 从请求部件校验并解析令牌
///
/// 不依赖 Leptos 请求上下文，供普通 Axum 路由（如 SSE）与 Server Function 共用。
pub async fn claims_from_parts(parts: &mut Parts, keys: &Keys) -> Result<Claims, AppError> {
    let token = extract_token(parts).await.ok_or(DomainError::MissingToken)?;
    keys.decode(&token)
}

/// 校验请求令牌并要求管理员角色
pub async fn authorize_admin(parts: &mut Parts, keys: &Keys) -> Result<Claims, AppError> {
    let claims = claims_from_parts(parts, keys).await?;
    if claims.role != "admin" {
        return Err(DomainError::Forbidden.into());
    }

    Ok(claims)
}

/// 从 Cookie 或 `Authorization: Bearer` 头提取令牌
async fn extract_token(parts: &mut Parts) -> Option<String> {
    // 1) 浏览器会话优先读取 HttpOnly Cookie
    if let Ok(jar) = CookieJar::from_request_parts(parts, &()).await
        && let Some(cookie) = jar.get(SESSION_COOKIE)
    {
        return Some(cookie.value().to_string());
    }

    // 2) API 调用回退到 Authorization 头
    if let Ok(TypedHeader(Authorization(bearer))) =
        TypedHeader::<Authorization<Bearer>>::from_request_parts(parts, &()).await
    {
        return Some(bearer.token().to_string());
    }

    None
}
