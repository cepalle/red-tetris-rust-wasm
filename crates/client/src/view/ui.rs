//! Shared arcade UI building blocks.

use std::rc::Rc;

use crate::model::Msg;
use crate::vdom::{attr, class, el, el_ev, empty, text, VAttr, VEvent, VNode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Neutral,
    Red,
    Cyan,
    Green,
}

impl Look {
    const fn class_name(self) -> &'static str {
        match self {
            Look::Neutral => "button",
            Look::Red => "button red",
            Look::Cyan => "button cyan",
            Look::Green => "button green",
        }
    }

    const fn small_class_name(self) -> &'static str {
        match self {
            Look::Neutral => "button small",
            Look::Red => "button small red",
            Look::Cyan => "button small cyan",
            Look::Green => "button small green",
        }
    }
}

pub fn button(extra_class: Option<&str>, look: Look, msg: Msg, caption: &str) -> VNode {
    let cls = match extra_class {
        Some(extra) => format!("{} {extra}", look.class_name()),
        None => look.class_name().to_owned(),
    };
    el_ev(
        "button",
        vec![attr("type", "button"), class(cls)],
        vec![VEvent::Click(msg)],
        vec![text(caption)],
    )
}

pub fn small_button(look: Look, msg: Msg, caption: &str) -> VNode {
    el_ev(
        "button",
        vec![attr("type", "button"), class(look.small_class_name())],
        vec![VEvent::Click(msg)],
        vec![text(caption)],
    )
}

pub fn badge(kind: &str, caption: &str) -> VNode {
    el("span", vec![class(format!("badge {kind}"))], vec![text(caption)])
}

pub fn checkbox(
    on: bool,
    enabled: bool,
    toggle: impl Fn(bool) -> Msg + 'static,
    caption: &str,
) -> VNode {
    el(
        "label",
        vec![class("checkbox")],
        vec![
            el_ev(
                "input",
                vec![
                    attr("type", "checkbox"),
                    VAttr::PropChecked(on),
                    VAttr::Disabled(!enabled),
                ],
                vec![VEvent::ChangeCheck(Rc::new(toggle))],
                vec![],
            ),
            text(caption),
        ],
    )
}

pub fn choice<T: PartialEq + Copy + 'static>(
    value: T,
    options: &[(T, &str)],
    enabled: bool,
    pick: impl Fn(T) -> Msg + 'static,
) -> VNode {
    let pairs: Vec<(T, String)> = options
        .iter()
        .map(|&(v, label)| (v, label.to_owned()))
        .collect();
    let current = pairs
        .iter()
        .find(|(v, _)| *v == value)
        .map(|(_, label)| label.clone())
        .unwrap_or_default();

    let children: Vec<VNode> = pairs
        .iter()
        .map(|(candidate, label)| {
            el(
                "option",
                vec![
                    attr("value", label.as_str()),
                    VAttr::PropSelected(*candidate == value),
                ],
                vec![text(label.as_str())],
            )
        })
        .collect();

    el_ev(
        "select",
        vec![
            class("field"),
            VAttr::Disabled(!enabled),
            VAttr::PropValue(current),
        ],
        vec![VEvent::Input(Rc::new(move |selected: String| {
            let next = pairs
                .iter()
                .find(|(_, label)| *label == selected)
                .map(|(v, _)| *v)
                .unwrap_or(value);
            pick(next)
        }))],
        children,
    )
}

pub fn slider(
    value: f64,
    min: f64,
    max: f64,
    step: f64,
    enabled: bool,
    slide: impl Fn(f64) -> Msg + 'static,
) -> VNode {
    el_ev(
        "input",
        vec![
            attr("type", "range"),
            attr("min", format_num(min)),
            attr("max", format_num(max)),
            attr("step", format_num(step)),
            VAttr::PropValue(format_num(value)),
            VAttr::Disabled(!enabled),
        ],
        vec![VEvent::Input(Rc::new(move |raw: String| {
            let parsed = raw.parse::<f64>().unwrap_or(value);
            slide(parsed)
        }))],
        vec![],
    )
}

pub fn problem(message: Option<&str>) -> VNode {
    match message {
        Some(reason) => el(
            "div",
            vec![class("problem panel")],
            vec![
                el("span", vec![], vec![text(format!("⚠ {reason}"))]),
                small_button(Look::Neutral, Msg::ProblemDismissed, "OK"),
            ],
        ),
        None => empty(),
    }
}

/// Milliseconds formatted as `mm:ss.t`.
pub fn duration(milliseconds: i64) -> String {
    let tenths = milliseconds.max(0) / 100;
    let mins = tenths / 600;
    let secs = (tenths / 10) % 60;
    let tenth = tenths % 10;
    format!("{mins:02}:{secs:02}.{tenth}")
}

/// Integer formatted with comma thousands separators.
pub fn grouped(number: i64) -> String {
    if number < 0 {
        return format!("-{}", grouped(-number));
    }
    if number < 1000 {
        number.to_string()
    } else {
        format!("{},{:03}", grouped(number / 1000), number % 1000)
    }
}

fn format_num(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}
