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
                Ok(user) => auth.state.set(AuthState::Authenticated(user)),
                Err(_) => auth.state.set(AuthState::Unauthenticated),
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

                    live.connection.set(ConnectionState::Connecting);

                    let live_open = live;
                    let on_open = Closure::<dyn FnMut(Event)>::new(move |_event: Event| {
                        live_open.connection.set(ConnectionState::Connected);
                    });

                    let live_message = live;
                    let on_message =
                        Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
                            let Some(data) = event.data().as_string() else {
                                return;
                            };
                            if let Ok(parsed) =
                                serde_json::from_str::<api::tmodloader::ServerEvent>(&data)
                            {
                                live_message.apply(parsed);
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
