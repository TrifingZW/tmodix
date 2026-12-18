//! HTTP 中间件装配。

use axum::{
    Router,
    extract::{DefaultBodyLimit, Request},
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use tower_http::{limit::RequestBodyLimitLayer, set_header::SetResponseHeaderLayer};

/// 请求体大小上限（250 MiB），用于支撑大文件请求等场景
const MAX_BODY_BYTES: usize = 250 * 1024 * 1024;

/// 拦截缺少路径分量的请求目标
///
/// authority-form 目标（如开放代理探测发送的 `CONNECT host:port`）不含路径分量，
/// leptos_axum 的 SSR 处理链会在 `path_and_query().unwrap()` 处 panic；
/// 此类请求须在进入任何处理器之前拒绝。
async fn reject_pathless_target(req: Request, next: Next) -> Response {
    // 1) RFC 9110 规定 origin 服务器应拒绝无法解析的请求目标
    if req.uri().path_and_query().is_none() {
        return StatusCode::BAD_REQUEST.into_response();
    }

    // 2) 其余目标（origin-form、absolute-form、asterisk-form）均携带路径分量，放行
    next.run(req).await
}

/// 依据请求路径与响应类型选择 `Cache-Control` 策略
///
/// 构建产物文件名固定，必须重新验证以获取新版本；HTML 同样每次验证，
/// 避免旧页面与旧 wasm/js 组合导致水合失败。
fn cache_control(path: &str, is_html: bool) -> &'static str {
    // 1) 服务端函数可能返回按会话授权的内容，禁止任何缓存
    if path.starts_with("/api/") {
        return "no-store";
    }

    // 2) 构建产物与 snippets 文件名不带哈希，须通过 ETag/Last-Modified 重新验证
    if path.starts_with("/pkg/") {
        return "no-cache";
    }

    // 3) SSR 文档可能包含按会话渲染的用户信息，仅允许浏览器私有缓存并每次验证；
    //    其余静态资源（图片、视频等）允许短时缓存
    if is_html {
        "private, no-cache"
    } else {
        "public, max-age=3600"
    }
}

/// 按路径为响应写入缓存策略
///
/// 仅缓存成功响应与 304；错误响应（含不存在的 `/pkg` 资源）一律禁止缓存，
/// 避免把 404/500 当作长期资源或页面固定下来。
async fn apply_cache_control(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_owned();
    let mut response = next.run(req).await;
    let status = response.status();
    let is_html = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("text/html"));

    let policy = if status.is_success() || status == StatusCode::NOT_MODIFIED {
        cache_control(&path, is_html)
    } else {
        "no-store"
    };

    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(policy));
    response
}

/// 为路由挂载通用中间件
pub fn with_layers<S>(router: Router<S>) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    router
        .layer(DefaultBodyLimit::disable())
        .layer(RequestBodyLimitLayer::new(MAX_BODY_BYTES))
        .layer(middleware::from_fn(reject_pathless_target))
        .layer(middleware::from_fn(apply_cache_control))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::REFERRER_POLICY,
            HeaderValue::from_static("strict-origin-when-cross-origin"),
        ))
}

#[cfg(test)]
mod tests {
    use axum::{Router, body::Body, http::Request};
    use tower::ServiceExt;

    use super::*;

    /// 以指定请求目标探测完整中间件栈，返回最终状态码
    async fn probe(uri: &str) -> StatusCode {
        let app = with_layers(Router::new().fallback(|| async { StatusCode::OK }));

        app.oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap()
            .status()
    }

    #[tokio::test]
    async fn rejects_authority_form_target() {
        assert_eq!(probe("example.com:443").await, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn passes_origin_form_target() {
        assert_eq!(probe("/path?query=1").await, StatusCode::OK);
    }

    #[tokio::test]
    async fn passes_asterisk_and_absolute_form_target() {
        // 1) asterisk-form 与 absolute-form 均携带路径分量，无需拦截
        assert_eq!(probe("*").await, StatusCode::OK);
        assert_eq!(probe("http://example.com").await, StatusCode::OK);
    }

    #[test]
    fn paths_map_to_distinct_cache_policies() {
        assert_eq!(cache_control("/api/login", false), "no-store");
        assert_eq!(cache_control("/pkg/leptos-template.wasm", false), "no-cache");
        assert_eq!(cache_control("/pkg/snippets/x.js", false), "no-cache");
        assert_eq!(cache_control("/", true), "private, no-cache");
        assert_eq!(cache_control("/asset.png", false), "public, max-age=3600");
    }

    #[tokio::test]
    async fn writes_cache_control_header() {
        let app = with_layers(Router::new().fallback(|| async { StatusCode::OK }));

        let response = app
            .oneshot(Request::builder().uri("/asset.png").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.headers().get(header::CACHE_CONTROL).unwrap(), "public, max-age=3600");
    }

    #[tokio::test]
    async fn never_caches_error_responses() {
        let app = with_layers(Router::new().fallback(|| async { StatusCode::NOT_FOUND }));

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/pkg/leptos-template.missing.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.headers().get(header::CACHE_CONTROL).unwrap(), "no-store");
    }

    #[tokio::test]
    async fn revalidated_assets_keep_no_cache_policy() {
        let app = with_layers(Router::new().fallback(|| async { StatusCode::NOT_MODIFIED }));

        let response = app
            .oneshot(
                Request::builder().uri("/pkg/leptos-template.wasm").body(Body::empty()).unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.headers().get(header::CACHE_CONTROL).unwrap(), "no-cache");
    }

    #[tokio::test]
    async fn pathless_rejection_keeps_common_headers() {
        let app = with_layers(Router::new().fallback(|| async { StatusCode::OK }));

        let response = app
            .oneshot(Request::builder().uri("example.com:443").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(response.headers().get(header::CACHE_CONTROL).unwrap(), "no-store");
        assert_eq!(response.headers().get(header::X_CONTENT_TYPE_OPTIONS).unwrap(), "nosniff");
    }

    #[tokio::test]
    async fn sets_security_headers() {
        let app = with_layers(Router::new().fallback(|| async { StatusCode::OK }));

        let response =
            app.oneshot(Request::builder().uri("/").body(Body::empty()).unwrap()).await.unwrap();

        assert_eq!(response.headers().get(header::X_CONTENT_TYPE_OPTIONS).unwrap(), "nosniff");
        assert_eq!(response.headers().get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
        assert_eq!(
            response.headers().get(header::REFERRER_POLICY).unwrap(),
            "strict-origin-when-cross-origin"
        );
    }
}
