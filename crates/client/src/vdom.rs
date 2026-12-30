//! Lightweight pure-Rust virtual DOM with keyed lists, memo hints, and static subtrees.

use std::rc::Rc;

use crate::model::Msg;

pub enum VNode {
    Element(VElement),
    Text(String),
    Empty,
}

pub struct VElement {
    pub tag: &'static str,
    pub svg: bool,
    pub key: Option<String>,
    pub memo: Option<String>,
    pub static_subtree: bool,
    pub attrs: Vec<VAttr>,
    pub events: Vec<VEvent>,
    pub children: Vec<VNode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VAttr {
    Attr(&'static str, String),
    Class(String),
    Style(String),
    PropValue(String),
    PropChecked(bool),
    PropSelected(bool),
    Disabled(bool),
    Autofocus(bool),
}

pub enum VEvent {
    Click(Msg),
    /// Fires only when `event.target.className === "backdrop"`.
    ClickBackdrop(Msg),
    Input(Rc<dyn Fn(String) -> Msg>),
    ChangeCheck(Rc<dyn Fn(bool) -> Msg>),
    Submit(Msg),
}

pub fn el(tag: &'static str, attrs: Vec<VAttr>, children: Vec<VNode>) -> VNode {
    VNode::Element(VElement {
        tag,
        svg: false,
        key: None,
        memo: None,
        static_subtree: false,
        attrs,
        events: Vec::new(),
        children,
    })
}

pub fn el_ev(
    tag: &'static str,
    attrs: Vec<VAttr>,
    events: Vec<VEvent>,
    children: Vec<VNode>,
) -> VNode {
    VNode::Element(VElement {
        tag,
        svg: false,
        key: None,
        memo: None,
        static_subtree: false,
        attrs,
        events,
        children,
    })
}

pub fn svg_el(tag: &'static str, attrs: Vec<VAttr>, children: Vec<VNode>) -> VNode {
    VNode::Element(VElement {
        tag,
        svg: true,
        key: None,
        memo: None,
        static_subtree: false,
        attrs,
        events: Vec::new(),
        children,
    })
}

pub fn text(s: impl Into<String>) -> VNode {
    VNode::Text(s.into())
}

pub fn empty() -> VNode {
    VNode::Empty
}

pub fn class(name: impl Into<String>) -> VAttr {
    VAttr::Class(name.into())
}

pub fn classes(items: &[(&str, bool)]) -> VAttr {
    let mut out = String::new();
    for &(name, enabled) in items {
        if enabled {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(name);
        }
    }
    VAttr::Class(out)
}

pub fn attr(name: &'static str, value: impl Into<String>) -> VAttr {
    VAttr::Attr(name, value.into())
}

pub fn style(value: impl Into<String>) -> VAttr {
    VAttr::Style(value.into())
}

impl VNode {
    pub fn with_key(mut self, key: impl Into<String>) -> Self {
        if let VNode::Element(ref mut elem) = self {
            elem.key = Some(key.into());
        }
        self
    }

    pub fn with_memo(mut self, memo: impl Into<String>) -> Self {
        if let VNode::Element(ref mut elem) = self {
            elem.memo = Some(memo.into());
        }
        self
    }

    pub fn mark_static(mut self) -> Self {
        if let VNode::Element(ref mut elem) = self {
            elem.static_subtree = true;
        }
        self
    }
}
