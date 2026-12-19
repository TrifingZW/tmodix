use leptos::prelude::*;

#[cfg(target_arch = "wasm32")]
use crate::state::{AuthState, AuthStore, CatalogStore, ConnectionState, LiveStore};

/// 初始化认证状态：客户端启动时读取当前登录用户
#[component]
pub fn AuthLoader() -> impl IntoView {
    #[cfg(target_arch = "wasm32")]
    {
        let auth = expect_context::<AuthStore>();
        leptos::task::spawn_local(async move {
            match api::user::get_current_user().await {
                Ok(Some(user)) => auth.state.set(AuthState::Authenticated(user)),
                Ok(None) | Err(_) => auth.state.set(AuthState::Unauthenticated),
            }
        });
    }

    view! { <span class="tm-visually-hidden" aria-hidden="true"></span> }
}

/// 登录后维护 SSE 连接，并在路由切换时保持连接
#[component]
pub fn LiveConnection() -> impl IntoView {
    #[cfg(target_arch = "wasm32")]
    {
        use std::{cell::RefCell, rc::Rc};

        use send_wrapper::SendWrapper;
        use wasm_bindgen::{JsCast, closure::Closure};
        use web_sys::{Event, EventSource, MessageEvent};

        use crate::live::scheduler::FrameScheduler;

        type Slot = SendWrapper<
            Rc<
                RefCell<
                    Option<(
                        EventSource,
                        Closure<dyn FnMut(MessageEvent)>,
                        Closure<dyn FnMut(Event)>,
                        Closure<dyn FnMut(Event)>,
                    )>,
                >,
            >,
        >;

        fn close_slot(slot: &Slot) {
            if let Some((source, _, _, _)) = slot.borrow_mut().take() {
                source.close();
            }
        }

        let auth = expect_context::<AuthStore>();
        let live = expect_context::<LiveStore>();
        let catalog = expect_context::<CatalogStore>();
        let slot: Slot = SendWrapper::new(Rc::new(RefCell::new(None)));

        let effect_slot = slot.clone();
        Effect::new(move |_| {
            let state = auth.state.get();
            match state {
                AuthState::Authenticated(_) => {
                    catalog.ensure_loaded();
                    if effect_slot.borrow().is_some() {
                        return;
                    }

                    let Ok(source) = EventSource::new("/api/events") else {
                        live.connection.set(ConnectionState::Reconnecting);
                        return;
                    };
                    let Some(window) = web_sys::window() else {
                        live.connection.set(ConnectionState::Reconnecting);
                        return;
                    };
                    let scheduler = FrameScheduler::new(window, live);
                    live.connection.set(ConnectionState::Connecting);

                    let live_open = live;
                    let on_open = Closure::<dyn FnMut(Event)>::new(move |_event: Event| {
                        live_open.connection.set(ConnectionState::Connected);
                    });

                    let message_scheduler = Rc::clone(&scheduler);
                    let on_message =
                        Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
                            let Some(data) = event.data().as_string() else {
                                return;
                            };
                            if let Ok(parsed) =
                                serde_json::from_str::<api::tmodloader::ServerEvent>(&data)
                            {
                                message_scheduler.ingest(parsed);
                            }
                        });

                    let live_error = live;
                    let on_error = Closure::<dyn FnMut(Event)>::new(move |_event: Event| {
                        live_error.connection.set(ConnectionState::Reconnecting);
                    });

                    source.set_onopen(Some(on_open.as_ref().unchecked_ref()));
                    source.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
                    source.set_onerror(Some(on_error.as_ref().unchecked_ref()));

                    *effect_slot.borrow_mut() = Some((source, on_message, on_open, on_error));
                }
                AuthState::Unauthenticated | AuthState::Loading => {
                    let had_connection = effect_slot.borrow().is_some();
                    close_slot(&effect_slot);
                    if had_connection {
                        live.reset();
                    }
                    live.connection.set(ConnectionState::Closed);
                }
            }
        });

        let cleanup_slot = slot.clone();
        on_cleanup(move || close_slot(&cleanup_slot));
    }

    view! { <span class="tm-visually-hidden" aria-hidden="true"></span> }
}

/// SSE 事件聚合与按帧提交
///
/// 网络回调只做轻量解析与有界缓冲，实际的响应式状态更新通过
/// `requestAnimationFrame` 合并到每个可视帧一次；标签页后台时浏览器暂停回调，
/// 因此不会在恢复前台时触发海量同步 DOM 更新。
#[cfg(target_arch = "wasm32")]
mod scheduler {
    use std::{
        cell::{Cell, RefCell},
        collections::VecDeque,
        rc::Rc,
    };

    use api::tmodloader::{LogLine, ServerEvent};
    use wasm_bindgen::{JsCast, closure::Closure};
    use web_sys::Window;

    use crate::state::{LiveStore, MAX_CLIENT_LOGS};

    struct IngestState {
        live: LiveStore,
        seen_seq: u64,
        pending_logs: VecDeque<LogLine>,
    }

    pub(super) struct FrameScheduler {
        window: Window,
        state: Rc<RefCell<IngestState>>,
        frame_id: Rc<Cell<Option<i32>>>,
        callback: Closure<dyn FnMut(f64)>,
    }

    impl FrameScheduler {
        pub(super) fn new(window: Window, live: LiveStore) -> Rc<Self> {
            let state = Rc::new(RefCell::new(IngestState {
                live,
                seen_seq: 0,
                pending_logs: VecDeque::new(),
            }));
            let frame_id = Rc::new(Cell::new(None));

            let callback_state = Rc::clone(&state);
            let callback_frame = Rc::clone(&frame_id);
            let callback = Closure::<dyn FnMut(f64)>::new(move |_| {
                callback_frame.set(None);
                flush_logs(&callback_state);
            });

            Rc::new(Self {
                window,
                state,
                frame_id,
                callback,
            })
        }

        pub(super) fn ingest(&self, event: ServerEvent) {
            let mut state = self.state.borrow_mut();
            match event {
                ServerEvent::Snapshot {
                    seq,
                    status,
                    logs,
                    players,
                } => {
                    state.seen_seq = seq;
                    state.pending_logs.clear();
                    let live = state.live;
                    drop(state);
                    live.replace_snapshot(seq, status, logs, players);
                }
                ServerEvent::Log {
                    seq,
                    timestamp,
                    stream,
                    text,
                } => {
                    if seq <= state.seen_seq {
                        return;
                    }
                    state.seen_seq = seq;
                    state.pending_logs.push_back(LogLine {
                        seq,
                        timestamp,
                        stream,
                        text,
                    });
                    while state.pending_logs.len() > MAX_CLIENT_LOGS {
                        state.pending_logs.pop_front();
                    }
                    drop(state);
                    self.schedule();
                }
                ServerEvent::Status {
                    seq,
                    status,
                } => {
                    if seq <= state.seen_seq {
                        return;
                    }
                    state.seen_seq = seq;
                    let live = state.live;
                    drop(state);
                    live.apply_status(seq, status);
                }
                ServerEvent::Players {
                    seq,
                    players,
                } => {
                    if seq <= state.seen_seq {
                        return;
                    }
                    state.seen_seq = seq;
                    let live = state.live;
                    drop(state);
                    live.apply_players(seq, players);
                }
            }
        }

        fn schedule(&self) {
            if self.frame_id.get().is_some() {
                return;
            }
            match self.window.request_animation_frame(self.callback.as_ref().unchecked_ref()) {
                Ok(id) => self.frame_id.set(Some(id)),
                Err(_) => flush_logs(&self.state),
            }
        }
    }

    impl Drop for FrameScheduler {
        fn drop(&mut self) {
            if let Some(id) = self.frame_id.take() {
                let _ = self.window.cancel_animation_frame(id);
            }
        }
    }

    fn flush_logs(state: &Rc<RefCell<IngestState>>) {
        let (logs, seq, live) = {
            let mut state = state.borrow_mut();
            let logs = std::mem::take(&mut state.pending_logs);
            (logs, state.seen_seq, state.live)
        };
        if !logs.is_empty() {
            live.append_logs(logs.into_iter().collect(), seq);
        }
    }
}
