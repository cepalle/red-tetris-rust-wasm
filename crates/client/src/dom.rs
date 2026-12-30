//! Keyed and memoized virtual DOM reconciler backed directly by `web-sys`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    Document, Element, Event, HtmlButtonElement, HtmlElement, HtmlInputElement, HtmlOptionElement,
    HtmlSelectElement, Node, Text,
};

use crate::model::Msg;
use crate::vdom::{VAttr, VElement, VEvent, VNode};

const SVG_NS: &str = "http://www.w3.org/2000/svg";

pub type Dispatch = Rc<dyn Fn(Msg)>;
type DomListener = (&'static str, Closure<dyn FnMut(Event)>);

#[derive(Default)]
struct Handlers {
    click: Option<Msg>,
    click_backdrop: Option<Msg>,
    input: Option<Rc<dyn Fn(String) -> Msg>>,
    change_check: Option<Rc<dyn Fn(bool) -> Msg>>,
    submit: Option<Msg>,
}

pub enum MountedNode {
    Element(MountedElement),
    Text(Text, String),
    Empty(Node),
}

pub struct MountedElement {
    tag: &'static str,
    svg: bool,
    key: Option<String>,
    memo: Option<String>,
    static_subtree: bool,
    el: Element,
    attrs: Vec<VAttr>,
    handlers: Rc<RefCell<Handlers>>,
    has_click: bool,
    has_click_backdrop: bool,
    has_input: bool,
    has_change_check: bool,
    has_submit: bool,
    listeners: Vec<DomListener>,
    children: Vec<MountedNode>,
}

impl Drop for MountedElement {
    fn drop(&mut self) {
        for (event_name, cb) in &self.listeners {
            let _ = self
                .el
                .remove_event_listener_with_callback(event_name, cb.as_ref().unchecked_ref());
        }
    }
}

impl MountedNode {
    pub fn dom_node(&self) -> Node {
        match self {
            MountedNode::Element(m) => m.el.clone().into(),
            MountedNode::Text(t, _) => t.clone().into(),
            MountedNode::Empty(n) => n.clone(),
        }
    }

    fn key(&self) -> Option<&str> {
        match self {
            MountedNode::Element(m) => m.key.as_deref(),
            _ => None,
        }
    }
}

pub fn mount(doc: &Document, vnode: VNode, dispatch: &Dispatch) -> MountedNode {
    match vnode {
        VNode::Empty => MountedNode::Empty(doc.create_comment("").into()),
        VNode::Text(s) => MountedNode::Text(doc.create_text_node(&s), s),
        VNode::Element(ve) => MountedNode::Element(mount_element(doc, ve, dispatch)),
    }
}

fn mount_element(doc: &Document, ve: VElement, dispatch: &Dispatch) -> MountedElement {
    let el = if ve.svg {
        doc.create_element_ns(Some(SVG_NS), ve.tag)
            .expect("create svg element")
    } else {
        doc.create_element(ve.tag).expect("create element")
    };

    let handlers = Rc::new(RefCell::new(Handlers::default()));
    let mut mounted = MountedElement {
        tag: ve.tag,
        svg: ve.svg,
        key: ve.key,
        memo: ve.memo,
        static_subtree: ve.static_subtree,
        el,
        attrs: Vec::new(),
        handlers,
        has_click: false,
        has_click_backdrop: false,
        has_input: false,
        has_change_check: false,
        has_submit: false,
        listeners: Vec::new(),
        children: Vec::with_capacity(ve.children.len()),
    };

    let mut deferred_select_value = None;
    let mut autofocus = false;
    for attr in &ve.attrs {
        match attr {
            VAttr::PropValue(v) if ve.tag == "select" => deferred_select_value = Some(v.clone()),
            VAttr::Autofocus(true) => autofocus = true,
            _ => apply_attr(&mounted.el, attr),
        }
    }
    mounted.attrs = ve.attrs;
    sync_events(&mut mounted, ve.events, dispatch);

    for child in ve.children {
        let child_mounted = mount(doc, child, dispatch);
        mounted
            .el
            .append_child(&child_mounted.dom_node())
            .expect("append child");
        mounted.children.push(child_mounted);
    }

    if let Some(val) = deferred_select_value {
        if let Some(sel) = mounted.el.dyn_ref::<HtmlSelectElement>() {
            sel.set_value(&val);
        }
    }

    if autofocus {
        if let Some(html_el) = mounted.el.dyn_ref::<HtmlElement>() {
            let _ = html_el.focus();
        }
    }

    mounted
}

pub fn patch(
    doc: &Document,
    parent: &Node,
    old: &mut MountedNode,
    new: VNode,
    dispatch: &Dispatch,
) {
    match (&mut *old, new) {
        (MountedNode::Empty(_), VNode::Empty) => {}
        (MountedNode::Text(node, prev), VNode::Text(next)) => {
            if *prev != next {
                node.set_data(&next);
                *prev = next;
            }
        }
        (MountedNode::Element(m), VNode::Element(ve)) if m.tag == ve.tag && m.svg == ve.svg => {
            if m.static_subtree && ve.static_subtree {
                return;
            }
            if m.memo.is_some() && m.memo == ve.memo {
                return;
            }
            m.key = ve.key;
            m.memo = ve.memo;
            m.static_subtree = ve.static_subtree;

            let deferred_select_value = patch_attrs(m, ve.attrs);
            sync_events(m, ve.events, dispatch);
            patch_children(doc, m, ve.children, dispatch);

            if let Some(val) = deferred_select_value {
                if let Some(sel) = m.el.dyn_ref::<HtmlSelectElement>() {
                    if sel.value() != val {
                        sel.set_value(&val);
                    }
                }
            }
        }
        (_, replacement) => {
            let old_node = old.dom_node();
            let next_mounted = mount(doc, replacement, dispatch);
            let _ = parent.replace_child(&next_mounted.dom_node(), &old_node);
            *old = next_mounted;
        }
    }
}

fn patch_attrs(m: &mut MountedElement, new_attrs: Vec<VAttr>) -> Option<String> {
    let mut deferred_select_value = None;
    let mut old_named: HashSet<&'static str> = HashSet::new();
    let mut new_named: HashSet<&'static str> = HashSet::new();
    let mut had_class = false;
    let mut has_class = false;
    let mut had_style = false;
    let mut has_style = false;
    let mut had_disabled = false;
    let mut has_disabled = false;

    for a in &m.attrs {
        match a {
            VAttr::Attr(k, _) => {
                old_named.insert(k);
            }
            VAttr::Class(_) => had_class = true,
            VAttr::Style(_) => had_style = true,
            VAttr::Disabled(_) => had_disabled = true,
            _ => {}
        }
    }

    for a in &new_attrs {
        match a {
            VAttr::Attr(k, _) => {
                new_named.insert(k);
            }
            VAttr::Class(_) => has_class = true,
            VAttr::Style(_) => has_style = true,
            VAttr::Disabled(_) => has_disabled = true,
            _ => {}
        }
    }

    for name in old_named.difference(&new_named) {
        let _ = m.el.remove_attribute(name);
    }
    if had_class && !has_class {
        let _ = m.el.remove_attribute("class");
    }
    if had_style && !has_style {
        let _ = m.el.remove_attribute("style");
    }
    if had_disabled && !has_disabled {
        set_disabled(&m.el, false);
    }

    for attr in &new_attrs {
        match attr {
            VAttr::PropValue(v) if m.tag == "select" => deferred_select_value = Some(v.clone()),
            _ => {
                if !m.attrs.contains(attr) || matches!(attr, VAttr::PropValue(_) | VAttr::PropChecked(_))
                {
                    apply_attr(&m.el, attr);
                }
            }
        }
    }

    m.attrs = new_attrs;
    deferred_select_value
}

fn apply_attr(el: &Element, attr: &VAttr) {
    match attr {
        VAttr::Attr(name, value) => {
            let _ = el.set_attribute(name, value);
        }
        VAttr::Class(name) => {
            if name.is_empty() {
                let _ = el.remove_attribute("class");
            } else {
                let _ = el.set_attribute("class", name);
            }
        }
        VAttr::Style(css) => {
            let _ = el.set_attribute("style", css);
        }
        VAttr::PropValue(value) => {
            if let Some(input) = el.dyn_ref::<HtmlInputElement>() {
                if input.value() != *value {
                    input.set_value(value);
                }
            } else if let Some(select) = el.dyn_ref::<HtmlSelectElement>() {
                if select.value() != *value {
                    select.set_value(value);
                }
            } else {
                let _ = el.set_attribute("value", value);
            }
        }
        VAttr::PropChecked(checked) => {
            if let Some(input) = el.dyn_ref::<HtmlInputElement>() {
                if input.checked() != *checked {
                    input.set_checked(*checked);
                }
            }
        }
        VAttr::PropSelected(selected) => {
            if let Some(option) = el.dyn_ref::<HtmlOptionElement>() {
                option.set_selected(*selected);
            }
        }
        VAttr::Disabled(disabled) => set_disabled(el, *disabled),
        VAttr::Autofocus(_) => {}
    }
}

fn set_disabled(el: &Element, disabled: bool) {
    if let Some(btn) = el.dyn_ref::<HtmlButtonElement>() {
        btn.set_disabled(disabled);
    } else if let Some(input) = el.dyn_ref::<HtmlInputElement>() {
        input.set_disabled(disabled);
    } else if let Some(select) = el.dyn_ref::<HtmlSelectElement>() {
        select.set_disabled(disabled);
    } else if disabled {
        let _ = el.set_attribute("disabled", "");
    } else {
        let _ = el.remove_attribute("disabled");
    }
}

fn sync_events(m: &mut MountedElement, events: Vec<VEvent>, dispatch: &Dispatch) {
    let mut h = m.handlers.borrow_mut();
    h.click = None;
    h.click_backdrop = None;
    h.input = None;
    h.change_check = None;
    h.submit = None;

    for ev in events {
        match ev {
            VEvent::Click(msg) => h.click = Some(msg),
            VEvent::ClickBackdrop(msg) => h.click_backdrop = Some(msg),
            VEvent::Input(cb) => h.input = Some(cb),
            VEvent::ChangeCheck(cb) => h.change_check = Some(cb),
            VEvent::Submit(msg) => h.submit = Some(msg),
        }
    }

    let need_click = h.click.is_some();
    let need_backdrop = h.click_backdrop.is_some();
    let need_input = h.input.is_some();
    let need_check = h.change_check.is_some();
    let need_submit = h.submit.is_some();
    drop(h);

    if need_click && !m.has_click {
        let handlers = Rc::clone(&m.handlers);
        let dispatch = Rc::clone(dispatch);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let msg = handlers.borrow().click.clone();
            if let Some(msg) = msg {
                dispatch(msg);
            }
        });
        let _ = m
            .el
            .add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        m.listeners.push(("click", cb));
        m.has_click = true;
    }

    if need_backdrop && !m.has_click_backdrop {
        let handlers = Rc::clone(&m.handlers);
        let dispatch = Rc::clone(dispatch);
        let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
            let is_backdrop = ev
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .is_some_and(|el| el.class_name() == "backdrop");
            if is_backdrop {
                let msg = handlers.borrow().click_backdrop.clone();
                if let Some(msg) = msg {
                    dispatch(msg);
                }
            }
        });
        let _ = m
            .el
            .add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        m.listeners.push(("click", cb));
        m.has_click_backdrop = true;
    }

    if need_input && !m.has_input {
        let handlers = Rc::clone(&m.handlers);
        let dispatch = Rc::clone(dispatch);
        let event_name = if m.tag == "select" { "change" } else { "input" };
        let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
            let value = ev.target().and_then(|t| {
                if let Some(input) = t.dyn_ref::<HtmlInputElement>() {
                    Some(input.value())
                } else {
                    t.dyn_ref::<HtmlSelectElement>().map(HtmlSelectElement::value)
                }
            });
            let handler = handlers.borrow().input.clone();
            if let (Some(value), Some(handler)) = (value, handler) {
                dispatch(handler(value));
            }
        });
        let _ = m
            .el
            .add_event_listener_with_callback(event_name, cb.as_ref().unchecked_ref());
        m.listeners.push((event_name, cb));
        m.has_input = true;
    }

    if need_check && !m.has_change_check {
        let handlers = Rc::clone(&m.handlers);
        let dispatch = Rc::clone(dispatch);
        let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
            let checked = ev
                .target()
                .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
                .map(|input| input.checked());
            let handler = handlers.borrow().change_check.clone();
            if let (Some(checked), Some(handler)) = (checked, handler) {
                dispatch(handler(checked));
            }
        });
        let _ = m
            .el
            .add_event_listener_with_callback("change", cb.as_ref().unchecked_ref());
        m.listeners.push(("change", cb));
        m.has_change_check = true;
    }

    if need_submit && !m.has_submit {
        let handlers = Rc::clone(&m.handlers);
        let dispatch = Rc::clone(dispatch);
        let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
            ev.prevent_default();
            let msg = handlers.borrow().submit.clone();
            if let Some(msg) = msg {
                dispatch(msg);
            }
        });
        let _ = m
            .el
            .add_event_listener_with_callback("submit", cb.as_ref().unchecked_ref());
        m.listeners.push(("submit", cb));
        m.has_submit = true;
    }
}

fn patch_children(
    doc: &Document,
    m: &mut MountedElement,
    new_children: Vec<VNode>,
    dispatch: &Dispatch,
) {
    let keyed = m.children.iter().any(|c| c.key().is_some())
        || new_children
            .iter()
            .any(|c| matches!(c, VNode::Element(e) if e.key.is_some()));

    let parent: Node = m.el.clone().into();
    if keyed {
        patch_keyed(doc, &parent, &mut m.children, new_children, dispatch);
    } else {
        patch_unkeyed(doc, &parent, &mut m.children, new_children, dispatch);
    }
}

fn patch_unkeyed(
    doc: &Document,
    parent: &Node,
    old_children: &mut Vec<MountedNode>,
    new_children: Vec<VNode>,
    dispatch: &Dispatch,
) {
    let old_len = old_children.len();
    let new_len = new_children.len();
    let mut new_iter = new_children.into_iter();

    for old_child in old_children.iter_mut().take(old_len.min(new_len)) {
        let next_vnode = new_iter.next().unwrap();
        patch(doc, parent, old_child, next_vnode, dispatch);
    }

    if new_len > old_len {
        for next_vnode in new_iter {
            let mounted = mount(doc, next_vnode, dispatch);
            let _ = parent.append_child(&mounted.dom_node());
            old_children.push(mounted);
        }
    } else if old_len > new_len {
        for removed in old_children.drain(new_len..) {
            let _ = parent.remove_child(&removed.dom_node());
        }
    }
}

fn patch_keyed(
    doc: &Document,
    parent: &Node,
    old_children: &mut Vec<MountedNode>,
    new_children: Vec<VNode>,
    dispatch: &Dispatch,
) {
    let mut old_by_key: HashMap<String, MountedNode> = HashMap::new();
    let mut old_unkeyed: Vec<MountedNode> = Vec::new();

    for child in old_children.drain(..) {
        if let Some(key) = child.key().map(str::to_owned) {
            if let Some(duplicate) = old_by_key.insert(key, child) {
                let _ = parent.remove_child(&duplicate.dom_node());
            }
        } else {
            old_unkeyed.push(child);
        }
    }
    let mut unkeyed_iter = old_unkeyed.into_iter();

    let mut next_mounted = Vec::with_capacity(new_children.len());
    for vnode in new_children {
        let vkey = match &vnode {
            VNode::Element(e) => e.key.clone(),
            _ => None,
        };
        let mut mounted = match vkey.and_then(|k| old_by_key.remove(&k)) {
            Some(mut existing) => {
                patch(doc, parent, &mut existing, vnode, dispatch);
                existing
            }
            None if !matches!(&vnode, VNode::Element(e) if e.key.is_some()) => {
                if let Some(mut existing) = unkeyed_iter.next() {
                    patch(doc, parent, &mut existing, vnode, dispatch);
                    existing
                } else {
                    mount(doc, vnode, dispatch)
                }
            }
            None => mount(doc, vnode, dispatch),
        };
        // Ensure DOM node itself is valid when reusing.
        let _ = &mut mounted;
        next_mounted.push(mounted);
    }

    for (_, leftover) in old_by_key {
        let _ = parent.remove_child(&leftover.dom_node());
    }
    for leftover in unkeyed_iter {
        let _ = parent.remove_child(&leftover.dom_node());
    }

    // Reorder DOM nodes only when their position differs from expected.
    let child_nodes = parent.child_nodes();
    for (idx, item) in next_mounted.iter().enumerate() {
        let expected = item.dom_node();
        let current = child_nodes.get(idx as u32);
        if current.as_ref() != Some(&expected) {
            let _ = parent.insert_before(&expected, current.as_ref());
        }
    }

    *old_children = next_mounted;
}
