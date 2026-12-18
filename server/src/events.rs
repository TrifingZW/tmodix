use std::{convert::Infallible, time::Duration};

use axum::{
    extract::{Request, State},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
};
use domain::ServerEvent;
use futures_util::{StreamExt, stream};
use infra::{AppError, AppState};
use tokio::sync::broadcast;

/// SSE 实时事件流
pub async fn events(State(state): State<AppState>, request: Request) -> Result<Response, AppError> {
    // 1) 从请求头校验管理员会话，不依赖 Leptos 上下文
    let (mut parts, _body) = request.into_parts();
    infra::auth::authorize_admin(&mut parts, &state.keys).await?;

    // 2) 先订阅再取快照，后续只发送序号晚于快照的事件
    let (receiver, snapshot) = state.tmodloader.subscribe_with_snapshot();
    let snapshot_seq = snapshot.seq;
    let initial = stream::once(async move {
        ServerEvent::Snapshot {
            seq: snapshot.seq,
            status: snapshot.status,
            logs: snapshot.logs,
            players: snapshot.players,
        }
    });

    // 3) 客户端落后时结束流，促使浏览器重连并重新获取完整快照
    let live = stream::unfold(receiver, move |mut receiver| async move {
        loop {
            match receiver.recv().await {
                Ok(event) if event_seq(&event) > snapshot_seq => {
                    return Some((event, receiver));
                }
                Ok(_) => continue,
                Err(broadcast::error::RecvError::Lagged(_))
                | Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    });

    let stream = initial.chain(live).map(|event| {
        let data = serde_json::to_string(&event).unwrap_or_default();
        Ok::<Event, Infallible>(Event::default().data(data))
    });

    Ok(Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)).text("keep-alive"))
        .into_response())
}

fn event_seq(event: &ServerEvent) -> u64 {
    match event {
        ServerEvent::Snapshot {
            seq,
            ..
        }
        | ServerEvent::Log {
            seq,
            ..
        }
        | ServerEvent::Status {
            seq,
            ..
        }
        | ServerEvent::Players {
            seq,
            ..
        } => *seq,
    }
}
