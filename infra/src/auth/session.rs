use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use axum::http::{HeaderValue, header::SET_COOKIE};
use axum_extra::extract::cookie::{Cookie, SameSite};
use domain::DomainError;
use leptos_axum::ResponseOptions;
use time::{Duration, OffsetDateTime};

use crate::{
    auth::{Claims, SESSION_COOKIE},
    context, db,
    error::AppError,
};

/// 登录失败窗口（秒）
const LOGIN_WINDOW_SECONDS: i64 = 60;
/// 窗口内允许的最大失败次数
const MAX_LOGIN_FAILURES: u32 = 5;
/// 触发节流后的锁定时间（秒）
const LOGIN_LOCK_SECONDS: i64 = 60;
/// 节流表最大条目数
const MAX_THROTTLE_ENTRIES: usize = 1024;

#[derive(Default)]
struct AttemptState {
    window_started_at: i64,
    failures: u32,
    blocked_until: i64,
}

static LOGIN_ATTEMPTS: LazyLock<Mutex<HashMap<String, AttemptState>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 校验凭据、签发令牌并写入会话 Cookie
pub async fn login(username: &str, password: &str) -> Result<(), AppError> {
    // 1) 拒绝空凭据
    let username = username.trim();
    if username.is_empty() || password.is_empty() {
        return Err(DomainError::MissingCredentials.into());
    }

    // 2) 基础失败节流，避免暴力尝试
    let key = username.to_ascii_lowercase();
    check_login_throttle(&key)?;

    // 3) 校验用户与密码
    let state = context::state()?;
    let Some(user) = db::user::find_by_username(&state.pool, username).await? else {
        record_login_failure(&key);
        return Err(DomainError::WrongCredentials.into());
    };

    // Argon2 校验为 CPU 密集型操作，移出异步运行时
    let candidate = password.to_string();
    let stored = user.password.clone();
    let valid = tokio::task::spawn_blocking(move || db::user::verify_password(&candidate, &stored))
        .await
        .map_err(|error| AppError::Internal(format!("密码校验任务失败：{error}")))?;
    if !valid {
        record_login_failure(&key);
        return Err(DomainError::WrongCredentials.into());
    }
    clear_login_failures(&key);

    // 4) 依据配置的有效期签发令牌
    let ttl = token_ttl(state.config.auth.jwt_ttl_hours);
    let claims = Claims::for_user(&user, ttl, OffsetDateTime::now_utc());
    let token = state.keys.encode(&claims)?;

    // 5) 写入会话 Cookie
    let cookie = Cookie::build((SESSION_COOKIE, token))
        .http_only(true)
        .max_age(ttl)
        .path("/")
        .same_site(SameSite::Lax)
        .secure(is_https())
        .build();

    set_cookie(&context::response_options()?, &cookie)
}

/// 清除会话 Cookie
pub fn logout() -> Result<(), AppError> {
    let cookie = Cookie::build((SESSION_COOKIE, ""))
        .http_only(true)
        .max_age(Duration::ZERO)
        .path("/")
        .same_site(SameSite::Lax)
        .secure(is_https())
        .build();

    set_cookie(&context::response_options()?, &cookie)
}

fn check_login_throttle(key: &str) -> Result<(), AppError> {
    let now = unix_now();
    let mut attempts = LOGIN_ATTEMPTS.lock().unwrap_or_else(|error| error.into_inner());

    if let Some(state) = attempts.get_mut(key) {
        if state.blocked_until > now {
            return Err(DomainError::RateLimited.into());
        }
        if now.saturating_sub(state.window_started_at) >= LOGIN_WINDOW_SECONDS {
            state.failures = 0;
            state.window_started_at = now;
        }
    }

    Ok(())
}

fn record_login_failure(key: &str) {
    let now = unix_now();
    let mut attempts = LOGIN_ATTEMPTS.lock().unwrap_or_else(|error| error.into_inner());

    if attempts.len() >= MAX_THROTTLE_ENTRIES && !attempts.contains_key(key) {
        attempts.retain(|_, state| state.blocked_until > now);
    }

    let state = attempts.entry(key.to_string()).or_insert_with(|| AttemptState {
        window_started_at: now,
        ..AttemptState::default()
    });
    if now.saturating_sub(state.window_started_at) >= LOGIN_WINDOW_SECONDS {
        state.failures = 0;
        state.window_started_at = now;
    }
    state.failures = state.failures.saturating_add(1);
    if state.failures >= MAX_LOGIN_FAILURES {
        state.blocked_until = now + LOGIN_LOCK_SECONDS;
        state.failures = 0;
        state.window_started_at = now;
    }
}

fn clear_login_failures(key: &str) {
    let mut attempts = LOGIN_ATTEMPTS.lock().unwrap_or_else(|error| error.into_inner());
    attempts.remove(key);
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// 将配置的小时数转换为令牌有效期
///
/// `Duration::hours` 在超大取值下会溢出 panic，改用秒并做饱和运算。
fn token_ttl(hours: u64) -> Duration {
    Duration::seconds(i64::try_from(hours).unwrap_or(i64::MAX).saturating_mul(3_600))
}

/// 请求是否经由 HTTPS 抵达
fn is_https() -> bool {
    // 1) 本机终止 TLS 时由配置判定
    if context::state().is_ok_and(|state| state.config.server.tls.enabled) {
        return true;
    }

    // 2) 反向代理转发时读取标准头
    context::request_parts()
        .ok()
        .and_then(|parts| {
            parts
                .headers
                .get("x-forwarded-proto")
                .and_then(|value| value.to_str().ok())
                .map(str::to_ascii_lowercase)
        })
        .is_some_and(|proto| proto == "https")
}

/// 将 Cookie 追加到响应头
fn set_cookie(response: &ResponseOptions, cookie: &Cookie<'_>) -> Result<(), AppError> {
    let value = HeaderValue::from_str(&cookie.to_string())
        .map_err(|e| AppError::Internal(format!("Cookie 头无效：{e}")))?;
    response.append_header(SET_COOKIE, value);

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_ttl_saturates_huge_values() {
        assert_eq!(token_ttl(u64::MAX).whole_seconds(), i64::MAX);
    }

    #[test]
    fn throttles_after_repeated_failures() {
        let key = format!("throttle-test-{}", uuid::Uuid::new_v4());
        for _ in 0..MAX_LOGIN_FAILURES - 1 {
            record_login_failure(&key);
            assert!(check_login_throttle(&key).is_ok());
        }
        record_login_failure(&key);
        assert!(matches!(
            check_login_throttle(&key),
            Err(AppError::Domain(DomainError::RateLimited))
        ));
        clear_login_failures(&key);
        assert!(check_login_throttle(&key).is_ok());
    }
}
