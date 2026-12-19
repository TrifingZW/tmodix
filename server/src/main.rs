//! 服务端入口：装配配置、数据库、路由、监管器与 HTTP/HTTPS 监听。

mod events;
mod middleware;
mod transport;

use std::{fs, net::SocketAddr, path::PathBuf, time::Duration};

use axum::Router;
use infra::{
    AppConfig, AppError, AppState, ServerConfigService, auth::Keys, db, telemetry,
    tmodloader::TmodloaderHandle,
};
use leptos::{config::LeptosOptions, prelude::provide_context};
use leptos_axum::{LeptosRoutes, generate_route_list};
use tokio::sync::watch;
use tower_http::services::ServeDir;

use crate::{middleware::with_layers, transport::serve};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // 1) 初始化日志，守卫需存活至进程退出
    let _guard = telemetry::init();

    // 2) 加载应用配置与 Leptos 选项
    let config = AppConfig::load()?;
    let leptos_options = leptos::config::get_configuration(None)?.leptos_options;

    // 3) 确保站点根目录存在，缺失会导致静态资源与 404 处理失败
    fs::create_dir_all(leptos_options.site_root.as_ref())?;

    // 4) /pkg 独立挂载，以提供预压缩产物、条件请求与 304
    let pkg_dir =
        PathBuf::from(leptos_options.site_root.as_ref()).join(leptos_options.site_pkg_dir.as_ref());

    // 5) 连接数据库并执行迁移
    let pool = db::connect(&config.database).await?;

    // 6) 构建 JWT 密钥、进程监管器与全局状态
    let keys = Keys::new(&config.auth.jwt_secret)?;
    let tmodloader = TmodloaderHandle::spawn(config.tmodloader.clone());
    let server_config = ServerConfigService::new(&config, tmodloader.clone());
    let state = AppState {
        config,
        keys,
        leptos_options: leptos_options.clone(),
        pool,
        tmodloader,
        server_config,
    };

    // 7) 按配置自动启动服务端（失败不阻止管理界面启动）
    if state.config.tmodloader.auto_start
        && state.config.tmodloader.is_configured()
        && let Err(error) = state.tmodloader.start().await
    {
        tracing::error!(?error, "自动启动 tModLoader 失败");
    }

    // 8) 装配 Axum、Leptos 路由与服务端上下文
    let routes = generate_route_list(app::App);
    let router = Router::new()
        .nest_service("/pkg", ServeDir::new(&pkg_dir).precompressed_gzip().precompressed_br())
        .route("/api/events", axum::routing::get(events::events))
        .leptos_routes_with_context(
            &state,
            routes,
            {
                let state = state.clone();
                move || provide_context(state.clone())
            },
            {
                let leptos_options = leptos_options.clone();
                move || app::shell(leptos_options.clone())
            },
        )
        .fallback(leptos_axum::file_and_error_handler::<AppState, _>(app::shell))
        .with_state(state.clone());

    // 9) 挂载中间件、监听关闭信号并启动服务
    let addr = listen_addr(&state.config, &state.leptos_options)?;
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    tokio::spawn(async move {
        shutdown_signal().await;
        let _ = shutdown_tx.send(true);
    });

    let handle = state.tmodloader.clone();
    let result = serve(with_layers(router), addr, &state.config.server, shutdown_rx).await;
    let shutdown_timeout =
        Duration::from_secs(state.config.tmodloader.stop_timeout_seconds.saturating_add(15));
    handle.shutdown(shutdown_timeout).await;

    result
}

/// 解析监听地址
///
/// 开发构建沿用 cargo-leptos 注入的 [`LeptosOptions::site_addr`]；
/// release 构建使用应用配置 `[server]`。两条配置链相互独立。
fn listen_addr(config: &AppConfig, leptos_options: &LeptosOptions) -> Result<SocketAddr, AppError> {
    #[cfg(debug_assertions)]
    {
        let _ = config;
        Ok(leptos_options.site_addr)
    }

    #[cfg(not(debug_assertions))]
    {
        let _ = leptos_options;
        config.server.listen_addr()
    }
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .expect("注册 SIGTERM 处理失败");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
    }

    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
