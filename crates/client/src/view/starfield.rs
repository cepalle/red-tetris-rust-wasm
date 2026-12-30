//! Parallax night sky background with three drifting twinkling star layers.

use crate::vdom::{class, el, style, VNode};

const STAR_TINTS: [&str; 5] = ["#f8fafc", "#bae6fd", "#fde68a", "#fca5a5", "#c4b5fd"];

pub fn view() -> VNode {
    el(
        "div",
        vec![class("sky")],
        vec![
            layer("far", 1),
            layer("middle", 2),
            layer("near", 3),
            el("i", vec![class("shooting-star")], vec![]),
            el("i", vec![class("shooting-star late")], vec![]),
        ],
    )
    .mark_static()
}

fn layer(name: &str, seed: u32) -> VNode {
    let mut state = seed.wrapping_add(0x1357_9bdf);
    let mut next_unit = || {
        state = state.wrapping_add(0x6d2b_79f5);
        let t1 = (state ^ (state >> 15)).wrapping_mul(1 | state);
        let t2 = t1.wrapping_add((t1 ^ (t1 >> 7)).wrapping_mul(61 | t1)) ^ t1;
        ((t2 ^ (t2 >> 14)) as f64) / 4_294_967_296.0
    };

    let groups: Vec<VNode> = (0..3)
        .map(|_| {
            let mut stars = Vec::with_capacity(28);
            for _ in 0..14 {
                let x = next_unit() * 100.0;
                let y = next_unit() * 100.0;
                let tint = STAR_TINTS[(next_unit() * STAR_TINTS.len() as f64).floor() as usize];
                let alpha = 0.35 + 0.60 * next_unit();
                for top in [y / 2.0, 50.0 + y / 2.0] {
                    stars.push(el(
                        "i",
                        vec![style(format!(
                            "left: {x:.2}%; top: {top:.2}%; background: {tint}; opacity: {alpha:.2}"
                        ))],
                        vec![],
                    ));
                }
            }
            el("div", vec![class("twinkling")], stars)
        })
        .collect();

    el("div", vec![class(format!("stars {name}"))], groups)
}
