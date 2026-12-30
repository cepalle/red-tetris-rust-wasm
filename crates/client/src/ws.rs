//! Pure-Rust WebSocket client with exponential-backoff reconnection.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use red_tetris_protocol::{ClientMessage, ServerMessage};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Event, MessageEvent, WebSocket, Window};

use crate::dom::Dispatch;
use crate::model::Msg;

type EventCallbacks = Rc<RefCell<Vec<Closure<dyn FnMut(Event)>>>>;

pub struct WsClient {
    socket: Rc<RefCell<Option<WebSocket>>>,
    retry_delay: Rc<Cell<i32>>,
    _callbacks: EventCallbacks,
}

impl WsClient {
    pub fn connect(window: &Window, dispatch: &Dispatch) -> Self {
        let client = Self {
            socket: Rc::new(RefCell::new(None)),
            retry_delay: Rc::new(Cell::new(500)),
            _callbacks: Rc::new(RefCell::new(Vec::new())),
        };
        open_socket(
            window.clone(),
            Rc::clone(&client.socket),
            Rc::clone(&client.retry_delay),
            Rc::clone(dispatch),
            Rc::clone(&client._callbacks),
        );
        client
    }

    pub fn send(&self, messages: &[ClientMessage]) {
        let guard = self.socket.borrow();
        let Some(ws) = guard.as_ref() else {
            return;
        };
        if ws.ready_state() != WebSocket::OPEN {
            return;
        }
        for message in messages {
            if let Ok(json) = serde_json::to_string(message) {
                let _ = ws.send_with_str(&json);
            }
        }
    }
}

fn open_socket(
    window: Window,
    slot: Rc<RefCell<Option<WebSocket>>>,
    retry_delay: Rc<Cell<i32>>,
    dispatch: Dispatch,
    callbacks: EventCallbacks,
) {
    let location = window.location();
    let protocol = location.protocol().unwrap_or_else(|_| "http:".into());
    let host = location.host().unwrap_or_default();
    let scheme = if protocol == "https:" { "wss" } else { "ws" };
    let url = format!("{scheme}://{host}/ws");

    let Ok(ws) = WebSocket::new(&url) else {
        schedule_reconnect(window, slot, retry_delay, dispatch, callbacks);
        return;
    };

    let delay_open = Rc::clone(&retry_delay);
    let onopen = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        delay_open.set(500);
    });
    ws.set_onopen(Some(onopen.as_ref().unchecked_ref()));

    let dispatch_msg = Rc::clone(&dispatch);
    let onmessage = Closure::<dyn FnMut(MessageEvent)>::new(move |ev: MessageEvent| {
        if let Some(raw) = ev.data().as_string() {
            match serde_json::from_str::<ServerMessage>(&raw) {
                Ok(msg) => dispatch_msg(Msg::Received(msg)),
                Err(_) => dispatch_msg(Msg::DecodeError),
            }
        }
    });
    ws.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));

    let win_close = window.clone();
    let slot_close = Rc::clone(&slot);
    let delay_close = Rc::clone(&retry_delay);
    let dispatch_close = Rc::clone(&dispatch);
    let cbs_close = Rc::clone(&callbacks);
    let onclose = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        dispatch_close(Msg::SocketClosed);
        schedule_reconnect(
            win_close.clone(),
            Rc::clone(&slot_close),
            Rc::clone(&delay_close),
            Rc::clone(&dispatch_close),
            Rc::clone(&cbs_close),
        );
    });
    ws.set_onclose(Some(onclose.as_ref().unchecked_ref()));

    // Keep closures alive across reconnects while clearing previous socket closures.
    onopen.forget();
    onmessage.forget();
    onclose.forget();
    callbacks.borrow_mut().clear();

    *slot.borrow_mut() = Some(ws);
}

fn schedule_reconnect(
    window: Window,
    slot: Rc<RefCell<Option<WebSocket>>>,
    retry_delay: Rc<Cell<i32>>,
    dispatch: Dispatch,
    callbacks: EventCallbacks,
) {
    let wait = retry_delay.get();
    retry_delay.set((wait * 2).min(8000));

    let win_cb = window.clone();
    let cb = Closure::once(move || {
        open_socket(win_cb, slot, retry_delay, dispatch, callbacks);
    });
    let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
        cb.as_ref().unchecked_ref(),
        wait,
    );
    cb.forget();
}
