//! Browser runtime replacing V3's `runtime.js` completely in pure Rust.

use std::cell::{Cell, RefCell};
use std::collections::{HashSet, VecDeque};
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{AddEventListenerOptions, Document, Element, Event, KeyboardEvent, Node, Window};

use crate::audio::AudioEngine;
use crate::dom::{self, Dispatch, MountedNode};
use crate::model::{Cmd, Flags, KeyPress, Model, Msg, WindowSize};
use crate::view;
use crate::view::arena::{CHAT_INPUT_ID, CHAT_LOG_ID};
use crate::ws::WsClient;

const SETTINGS_KEY: &str = "red-tetris-v4-settings";

type RafCallback = Closure<dyn FnMut(f64)>;
type DrainCallback = Closure<dyn FnMut(JsValue)>;

struct AppRuntime {
    window: Window,
    doc: Document,
    root: Element,
    model: RefCell<Model>,
    mounted: RefCell<MountedNode>,
    ws: RefCell<Option<WsClient>>,
    audio: RefCell<AudioEngine>,
    queue: RefCell<VecDeque<Msg>>,
    drain_scheduled: Cell<bool>,
    drain_cb: RefCell<Option<DrainCallback>>,
    captured: RefCell<Vec<String>>,
    suppressed: RefCell<HashSet<String>>,
    raf_running: Cell<bool>,
    last_frame: Cell<Option<f64>>,
    raf_cb: RefCell<Option<RafCallback>>,
    invite_timer: RefCell<Option<i32>>,
}

pub fn boot() -> Result<(), JsValue> {
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("missing window"))?;
    let doc = window
        .document()
        .ok_or_else(|| JsValue::from_str("missing document"))?;
    let root = doc
        .get_element_by_id("app")
        .ok_or_else(|| JsValue::from_str("missing #app"))?;

    let settings_json = load_settings(&window);
    let hash = read_hash(&window);
    let origin = window.location().origin().unwrap_or_default();
    let width = window
        .inner_width()
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(1280.0) as i32;
    let height = window
        .inner_height()
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(800.0) as i32;
    let seed = (js_sys::Date::now() as u64 & 0x7fff_ffff) as u32;

    let model = Model::init(Flags {
        settings_json,
        hash,
        origin,
        width,
        height,
        seed,
    });

    // Clear initial placeholder inside #app.
    root.set_inner_html("");

    let noop: Dispatch = Rc::new(|_| {});
    let placeholder = dom::mount(&doc, crate::vdom::empty(), &noop);

    let rt = Rc::new(AppRuntime {
        window: window.clone(),
        doc: doc.clone(),
        root: root.clone(),
        model: RefCell::new(model),
        mounted: RefCell::new(placeholder),
        ws: RefCell::new(None),
        audio: RefCell::new(AudioEngine::new()),
        queue: RefCell::new(VecDeque::new()),
        drain_scheduled: Cell::new(false),
        drain_cb: RefCell::new(None),
        captured: RefCell::new(Vec::new()),
        suppressed: RefCell::new(HashSet::new()),
        raf_running: Cell::new(false),
        last_frame: Cell::new(None),
        raf_cb: RefCell::new(None),
        invite_timer: RefCell::new(None),
    });

    let dispatch = make_dispatch(&rt);
    // Drain dispatched messages in a microtask so DOM event closures finish
    // unwinding before `dom::patch` can unmount and drop them.
    {
        let rt_drain = Rc::clone(&rt);
        let dispatch_drain = Rc::clone(&dispatch);
        let cb = Closure::<dyn FnMut(JsValue)>::new(move |_val: JsValue| {
            drain_queue(&rt_drain, &dispatch_drain);
        });
        *rt.drain_cb.borrow_mut() = Some(cb);
    }

    let initial_vnode = view::view(&rt.model.borrow());
    let initial_mounted = dom::mount(&doc, initial_vnode, &dispatch);
    let _ = root.append_child(&initial_mounted.dom_node());
    *rt.mounted.borrow_mut() = initial_mounted;

    // Install rAF callback once so frames never allocate new closures.
    {
        let rt_raf = Rc::clone(&rt);
        let dispatch_raf = Rc::clone(&dispatch);
        let cb = Closure::<dyn FnMut(f64)>::new(move |timestamp: f64| {
            rt_raf.raf_running.set(false);
            let prev = rt_raf.last_frame.replace(Some(timestamp));
            let delta = prev.map_or(16.0, |p| (timestamp - p).max(0.0));
            dispatch_raf(Msg::Frame(delta));
        });
        *rt.raf_cb.borrow_mut() = Some(cb);
    }

    install_listeners(&rt, &dispatch);
    let ws = WsClient::connect(&window, &dispatch);
    *rt.ws.borrow_mut() = Some(ws);

    // Keep runtime alive for the page lifetime.
    std::mem::forget(rt);
    Ok(())
}

fn make_dispatch(rt: &Rc<AppRuntime>) -> Dispatch {
    let rt_weak = Rc::downgrade(rt);
    Rc::new(move |msg: Msg| {
        let Some(rt) = rt_weak.upgrade() else {
            return;
        };
        rt.queue.borrow_mut().push_back(msg);
        if !rt.drain_scheduled.get() {
            rt.drain_scheduled.set(true);
            if let Some(ref cb) = *rt.drain_cb.borrow() {
                let promise = js_sys::Promise::resolve(&JsValue::UNDEFINED);
                let _ = promise.then(cb);
            }
        }
    })
}

fn drain_queue(rt: &Rc<AppRuntime>, dispatch: &Dispatch) {
    let mut dirty = false;
    while let Some(next_msg) = rt.queue.borrow_mut().pop_front() {
        dirty = true;
        let cmds = rt.model.borrow_mut().update(next_msg);
        for cmd in cmds {
            execute_cmd(rt, cmd, dispatch);
        }
    }
    rt.drain_scheduled.set(false);
    if dirty {
        let vnode = view::view(&rt.model.borrow());
        let parent: Node = rt.root.clone().into();
        dom::patch(&rt.doc, &parent, &mut rt.mounted.borrow_mut(), vnode, dispatch);
    }
    maybe_schedule_raf(rt);
}

fn maybe_schedule_raf(rt: &Rc<AppRuntime>) {
    let needs = rt.model.borrow().needs_animation();
    if needs && !rt.raf_running.get() {
        if let Some(ref cb) = *rt.raf_cb.borrow() {
            if rt
                .window
                .request_animation_frame(cb.as_ref().unchecked_ref())
                .is_ok()
            {
                rt.raf_running.set(true);
            }
        }
    } else if !needs {
        rt.last_frame.set(None);
    }
}

fn execute_cmd(rt: &Rc<AppRuntime>, cmd: Cmd, dispatch: &Dispatch) {
    match cmd {
        Cmd::Send(messages) => {
            if let Some(ref ws) = *rt.ws.borrow() {
                ws.send(&messages);
            }
        }
        Cmd::UnlockAudio => {
            rt.audio.borrow_mut().unlock();
        }
        Cmd::PlayTones(tones) => {
            rt.audio.borrow_mut().play_tones(&tones);
        }
        Cmd::SetMusic(tempo) => {
            rt.audio.borrow_mut().set_music(&rt.window, tempo);
        }
        Cmd::CaptureKeys(codes) => {
            *rt.captured.borrow_mut() = codes;
        }
        Cmd::SaveSettings(json) => {
            if let Ok(Some(storage)) = rt.window.local_storage() {
                let _ = storage.set_item(SETTINGS_KEY, &json);
            }
        }
        Cmd::SetHash(hash) => {
            if let Ok(history) = rt.window.history() {
                let url = if hash.is_empty() {
                    rt.window.location().pathname().unwrap_or_else(|_| "/".into())
                } else {
                    format!("#{hash}")
                };
                let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&url));
            }
        }
        Cmd::CopyText(text) => copy_text(&rt.window, &text),
        Cmd::ScheduleInviteForget => {
            if let Some(old_id) = rt.invite_timer.borrow_mut().take() {
                rt.window.clear_timeout_with_handle(old_id);
            }
            let dispatch = Rc::clone(dispatch);
            let timer_slot = Rc::clone(rt);
            let cb = Closure::once(move || {
                *timer_slot.invite_timer.borrow_mut() = None;
                dispatch(Msg::InviteForgotten);
            });
            if let Ok(id) = rt.window.set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                1800,
            ) {
                *rt.invite_timer.borrow_mut() = Some(id);
            }
            cb.forget();
        }
        Cmd::ScrollChatBottom => {
            if let Some(log) = rt.doc.get_element_by_id(CHAT_LOG_ID) {
                log.set_scroll_top(log.scroll_height());
            }
        }
        Cmd::BlurChatInput => {
            if let Some(input) = rt.doc.get_element_by_id(CHAT_INPUT_ID) {
                if let Some(html_el) = input.dyn_ref::<web_sys::HtmlElement>() {
                    let _ = html_el.blur();
                }
            }
        }
    }
}

fn install_listeners(rt: &Rc<AppRuntime>, dispatch: &Dispatch) {
    let window = &rt.window;
    let capture_opts = AddEventListenerOptions::new();
    capture_opts.set_capture(true);

    // Capturing keydown: suppress browser default actions (scrolling, spacebar click).
    {
        let rt_cap = Rc::clone(rt);
        let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
            let Ok(kev) = ev.dyn_into::<KeyboardEvent>() else {
                return;
            };
            let code = kev.code();
            let elsewhere = kev.ctrl_key()
                || kev.alt_key()
                || kev.meta_key()
                || is_form_element(kev.target().as_ref());
            let captured = rt_cap.captured.borrow();
            let hit = captured.iter().any(|c| c == "*")
                || (!elsewhere && captured.iter().any(|c| c == &code));
            if hit {
                kev.prevent_default();
                rt_cap.suppressed.borrow_mut().insert(code);
            }
        });
        let _ = window.add_event_listener_with_callback_and_add_event_listener_options(
            "keydown",
            cb.as_ref().unchecked_ref(),
            &capture_opts,
        );
        cb.forget();
    }

    // Capturing keyup: also suppress release of previously suppressed keys.
    {
        let rt_cap = Rc::clone(rt);
        let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
            let Ok(kev) = ev.dyn_into::<KeyboardEvent>() else {
                return;
            };
            if rt_cap.suppressed.borrow_mut().remove(&kev.code()) {
                kev.prevent_default();
            }
        });
        let _ = window.add_event_listener_with_callback_and_add_event_listener_options(
            "keyup",
            cb.as_ref().unchecked_ref(),
            &capture_opts,
        );
        cb.forget();
    }

    // Bubble keydown -> Msg::KeyPressed.
    {
        let dispatch = Rc::clone(dispatch);
        let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
            let Ok(kev) = ev.dyn_into::<KeyboardEvent>() else {
                return;
            };
            let meant_elsewhere = is_form_element(kev.target().as_ref())
                || kev.ctrl_key()
                || kev.alt_key()
                || kev.meta_key();
            dispatch(Msg::KeyPressed(KeyPress {
                code: kev.code(),
                repeat: kev.repeat(),
                meant_elsewhere,
            }));
        });
        let _ = window.add_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // Bubble keyup -> Msg::KeyReleased.
    {
        let dispatch = Rc::clone(dispatch);
        let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
            let Ok(kev) = ev.dyn_into::<KeyboardEvent>() else {
                return;
            };
            dispatch(Msg::KeyReleased(kev.code()));
        });
        let _ = window.add_event_listener_with_callback("keyup", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // Blur -> release held keys.
    {
        let dispatch = Rc::clone(dispatch);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            dispatch(Msg::Blurred);
        });
        let _ = window.add_event_listener_with_callback("blur", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // Resize -> update responsive board square size.
    {
        let win = window.clone();
        let dispatch = Rc::clone(dispatch);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let width = win
                .inner_width()
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(1280.0) as i32;
            let height = win
                .inner_height()
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(800.0) as i32;
            dispatch(Msg::Resized(WindowSize { width, height }));
        });
        let _ = window.add_event_listener_with_callback("resize", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // Hash change edited by user reloads page to honour invitation link.
    {
        let win = window.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let _ = win.location().reload();
        });
        let _ = window.add_event_listener_with_callback("hashchange", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

fn is_form_element(target: Option<&web_sys::EventTarget>) -> bool {
    target
        .and_then(|t| t.dyn_ref::<Element>())
        .map(|el| {
            let tag = el.tag_name();
            matches!(tag.as_str(), "INPUT" | "TEXTAREA" | "SELECT")
        })
        .unwrap_or(false)
}

fn load_settings(window: &Window) -> Option<String> {
    window
        .local_storage()
        .ok()
        .flatten()
        .and_then(|s| s.get_item(SETTINGS_KEY).ok().flatten())
}

fn read_hash(window: &Window) -> String {
    let raw = window.location().hash().unwrap_or_default();
    js_sys::decode_uri_component(&raw)
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or(raw)
}

fn copy_text(window: &Window, text: &str) {
    let nav = window.navigator();
    let clipboard = js_sys::Reflect::get(&nav, &JsValue::from_str("clipboard")).ok();
    if let Some(cb) = clipboard.filter(|v| !v.is_undefined() && !v.is_null()) {
        if let Ok(write_fn) = js_sys::Reflect::get(&cb, &JsValue::from_str("writeText")) {
            if let Some(func) = write_fn.dyn_ref::<js_sys::Function>() {
                if let Ok(promise) = func.call1(&cb, &JsValue::from_str(text)) {
                    if let Ok(promise) = promise.dyn_into::<js_sys::Promise>() {
                        let win_fallback = window.clone();
                        let text_fallback = text.to_owned();
                        let on_reject = Closure::once(move |_err: JsValue| {
                            let _ = win_fallback
                                .prompt_with_message_and_default("Copy this link:", &text_fallback);
                        });
                        let _ = promise.catch(&on_reject);
                        on_reject.forget();
                        return;
                    }
                }
            }
        }
    }
    let _ = window.prompt_with_message_and_default("Copy this link:", text);
}
