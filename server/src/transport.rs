//! HTTP/HTTPS 监听与优雅关闭。

use std::{net::SocketAddr, time::Duration};

use axum::{
    Router,
    extract::Request,
    http::{header::HOST, uri::Authority},
    response::Redirect,
};
use infra::config::{ServerConfig, TlsConfig};
use tokio::sync::watch;
use tracing::{info, warn};

/// 关闭时等待在途请求（含 SSE）退出的上限
const SHUTDOWN_GRACE_SECONDS: u64 = 10;

/// 依据配置启动监听
pub async fn serve(
    app: Router,
    addr: SocketAddr,
    config: &ServerConfig,
    shutdown: watch::Receiver<bool>,
) -> anyhow::Result<()> {
    // 1) 未启用 TLS 时直接提供 HTTP 服务
    if !config.tls.enabled {
        return http(app, addr, shutdown).await;
    }

    // 2) 同时启动 HTTP 重定向与 HTTPS 服务，任一失败即退出
    tokio::try_join!(
        redirect(addr, config.http_port, shutdown.clone()),
        https(app, addr, &config.tls, shutdown)
    )?;

    Ok(())
}

/// 等待关闭信号
async fn wait_shutdown(mut receiver: watch::Receiver<bool>) {
    if *receiver.borrow() {
        return;
    }
    while receiver.changed().await.is_ok() {
        if *receiver.borrow() {
            break;
        }
    }
}

/// 关闭信号后等待宽限期，用于强制结束未退出的长连接
async fn shutdown_grace_period(shutdown: watch::Receiver<bool>, duration: Duration) {
    wait_shutdown(shutdown).await;
    tokio::time::sleep(duration).await;
}

/// 启动 HTTP 服务
async fn http(
    app: Router,
    addr: SocketAddr,
    shutdown: watch::Receiver<bool>,
) -> anyhow::Result<()> {
    info!("HTTP 服务已启动：http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let server_shutdown = shutdown.clone();
    let server = async move {
        axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
            .with_graceful_shutdown(wait_shutdown(server_shutdown))
            .await
    };
    tokio::pin!(server);
    let force = shutdown_grace_period(shutdown, Duration::from_secs(SHUTDOWN_GRACE_SECONDS));

    tokio::select! {
        result = &mut server => result?,
        _ = force => warn!("HTTP 服务关闭超时，强制关闭剩余连接"),
    }

    Ok(())
}

/// 启动 HTTP → HTTPS 重定向服务
async fn redirect(
    https_addr: SocketAddr,
    http_port: u16,
    shutdown: watch::Receiver<bool>,
) -> anyhow::Result<()> {
    let app = Router::new().fallback(move |request: Request| {
        let https_port = https_addr.port();
        async move { redirect_to_https(request, https_port) }
    });
    let addr = SocketAddr::new(https_addr.ip(), http_port);
    info!("HTTP 重定向服务已启动：http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let server_shutdown = shutdown.clone();
    let server = async move {
        axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
            .with_graceful_shutdown(wait_shutdown(server_shutdown))
            .await
    };
    tokio::pin!(server);
    let force = shutdown_grace_period(shutdown, Duration::from_secs(SHUTDOWN_GRACE_SECONDS));

    tokio::select! {
        result = &mut server => result?,
        _ = force => warn!("HTTP 重定向服务关闭超时，强制关闭剩余连接"),
    }

    Ok(())
}

/// 将请求重定向到 HTTPS
///
/// Host 头只保留主机名，端口统一替换为 HTTPS 实际监听端口，避免代理或
/// 非标准端口场景下重定向到错误地址。
fn redirect_to_https(request: Request, https_port: u16) -> Redirect {
    // 1) 提取 Host，解析失败时回退到 localhost
    let host = request
        .headers()
        .get(HOST)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<Authority>().ok())
        .map_or_else(|| "localhost".to_string(), |authority| authority.host().to_string());

    // 2) IPv6 字面量需重新加方括号，避免拼接出非法 URL
    let host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host
    };

    // 3) 仅非 443 端口显式追加端口
    let authority = if https_port == 443 {
        host
    } else {
        format!("{host}:{https_port}")
    };
    let path = request.uri().path_and_query().map_or("/", |pq| pq.as_str());

    Redirect::permanent(&format!("https://{authority}{path}"))
}

/// 启动 HTTPS 服务
async fn https(
    app: Router,
    addr: SocketAddr,
    tls: &TlsConfig,
    shutdown: watch::Receiver<bool>,
) -> anyhow::Result<()> {
    let config = axum_server::tls_openssl::OpenSSLConfig::from_pem_file(&tls.cert, &tls.key)?;
    let handle = axum_server::Handle::new();
    let shutdown_handle = handle.clone();
    let handle_shutdown = shutdown.clone();
    tokio::spawn(async move {
        wait_shutdown(handle_shutdown).await;
        shutdown_handle.graceful_shutdown(Some(Duration::from_secs(SHUTDOWN_GRACE_SECONDS)));
    });

    info!("HTTPS 服务已启动：https://{addr}");
    let server = axum_server::bind_openssl(addr, config)
        .handle(handle)
        .serve(app.into_make_service_with_connect_info::<SocketAddr>());
    tokio::pin!(server);
    let force = shutdown_grace_period(shutdown, Duration::from_secs(SHUTDOWN_GRACE_SECONDS + 1));

    tokio::select! {
        result = &mut server => result?,
        _ = force => warn!("HTTPS 服务关闭超时，强制关闭剩余连接"),
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::Body,
        http::{StatusCode, header::LOCATION},
        response::IntoResponse,
    };

    /// 构造请求并提取重定向 Location
    fn location(host: Option<&str>, uri: &str, https_port: u16) -> String {
        let mut builder = axum::http::Request::builder().uri(uri);
        if let Some(host) = host {
            builder = builder.header(HOST, host);
        }

        let request = builder.body(Body::empty()).unwrap();
        let response = redirect_to_https(request, https_port).into_response();

        assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
        response.headers().get(LOCATION).unwrap().to_str().unwrap().to_string()
    }

    #[test]
    fn strips_source_port_and_preserves_path() {
        assert_eq!(
            location(Some("example.com:80"), "/path?a=1", 443),
            "https://example.com/path?a=1"
        );
    }

    #[test]
    fn appends_non_default_https_port() {
        assert_eq!(location(Some("example.com"), "/", 8443), "https://example.com:8443/");
    }

    #[test]
    fn wraps_ipv6_literal() {
        assert_eq!(location(Some("[::1]:80"), "/", 8443), "https://[::1]:8443/");
    }

    #[test]
    fn falls_back_to_localhost() {
        assert_eq!(location(None, "/", 443), "https://localhost/");
    }
}
