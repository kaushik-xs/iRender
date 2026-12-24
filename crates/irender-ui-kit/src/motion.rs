//! Motion a document asks for by name, without writing `@keyframes` or script:
//! `ui-reveal` (its children fade or slide in as they scroll into view, one after
//! another), `ui-parallax` (its content moves a little slower or faster than the page as
//! it scrolls), `ui-tilt` (it leans towards the pointer) and `ui-marquee` (its children
//! scroll by in a loop). `motion.js` moves them.
//!
//! Content is never hidden from a reader who can't see it move: without scripts, when
//! the reader prefers less motion, with the theme's `motion: none`, and in print,
//! everything shows where it is. A reveal hides its children only once the early script
//! has said a script will show them, and shows them anyway if none does.

use crate::{lit, widget};
use irender_core::{ComponentInfo, Node, PropDef, PropKind, StyleBlock};
use irender_html::{Component, RenderCx, RenderError};
use serde_json::json;
use std::sync::LazyLock;

pub(crate) const SCRIPT: &str = include_str!("motion.js");

/// Before the content shows: whether reveals may hide what they'll show. Not when the
/// reader prefers less motion or the theme's `motion` is `none`; the option is read
/// again by `motion.js`, which shows everything if it's picked later.
pub(crate) const EARLY: &str = r#"(()=>{try{const o=JSON.parse(localStorage.getItem("irender-theme-options")||"{}");if(!matchMedia("(prefers-reduced-motion: reduce)").matches&&o.motion!=="none")document.documentElement.setAttribute("data-ui-reveal","")}catch{}})();"#;

fn pairs(p: &[(&str, &str)]) -> StyleBlock {
    StyleBlock::from_pairs(p)
}

/// A reveal's items: its children, and the items of a list among them (a list's own
/// element doesn't draw a box, so it can't fade).
const ITEMS: &str = ":is(& > :not([data-i-list], template, [data-reveal-skip]), & > [data-i-list] > :not(template))";

fn items(rule: &str) -> String {
    ITEMS.replace('&', rule)
}

static REVEAL: LazyLock<StyleBlock> = LazyLock::new(|| {
    let from = [
        ("fade", "none"),
        ("up", "translate3d(0, var(--reveal-distance, 24px), 0)"),
        ("down", "translate3d(0, calc(-1 * var(--reveal-distance, 24px)), 0)"),
        ("left", "translate3d(var(--reveal-distance, 24px), 0, 0)"),
        ("right", "translate3d(calc(-1 * var(--reveal-distance, 24px)), 0, 0)"),
        ("scale", "scale(0.94)"),
        ("blur", "translate3d(0, 8px, 0)"),
    ];
    let mut block = pairs(&[("display", "block")]);
    // Hidden until shown, only once a script has promised to show them.
    block = block.nest(
        items(":root[data-ui-reveal] &:not([data-revealed])"),
        pairs(&[("opacity", "0"), ("transform", "var(--reveal-from)")]),
    );
    block = block.nest(items(":root[data-ui-reveal] &[data-effect=blur]:not([data-revealed])"), pairs(&[("filter", "blur(10px)")]));
    for (effect, t) in from {
        block = block.nest(format!("&[data-effect={effect}]"), pairs(&[("--reveal-from", t)]));
    }
    // Moving only while it shows, so the children's own transitions (a card's hover)
    // are theirs again after.
    block = block.nest(
        items("&[data-revealing]"),
        pairs(&[
            ("transition", "opacity var(--reveal-duration, 700ms) ease-out, transform var(--reveal-duration, 700ms) var(--motion-ease-soft), filter var(--reveal-duration, 700ms) ease-out"),
            ("transition-delay", "var(--reveal-delay, 0ms)"),
        ]),
    );
    // No script came to show them (it failed to load): shown after a moment anyway.
    block = block.nest(
        items(":root[data-ui-reveal]:not([data-ui-motion-live]) &:not([data-revealed])"),
        pairs(&[("animation", "ui-reveal-failsafe 0s 3s forwards")]),
    );
    block
        .nest("@media print", pairs(&[]).nest(items("&"), pairs(&[("opacity", "1"), ("transform", "none"), ("filter", "none")])))
});

// Keyframes go in the page's global CSS: a style block would scope their steps to the class.
pub(crate) const REVEAL_FAILSAFE: &str = "@keyframes ui-reveal-failsafe {\n  to { opacity: 1; transform: none; filter: none; }\n}";
pub(crate) const MARQUEE_KEYFRAMES: &str = "@keyframes ui-marquee {\n  to { transform: translateX(-100%); }\n}";

const REVEAL_PROPS: &[PropDef] = &[
    PropDef::new("effect", PropKind::Enum(&["up", "down", "left", "right", "fade", "scale", "blur"]), "How the children come in: rising `up` (default), from above, from the end or the start of the line, fading, growing, or out of a blur"),
    PropDef::new("stagger", PropKind::Number, "Milliseconds between one child and the next (default 0: all at once), e.g. 80 for a grid of cards"),
    PropDef::new("delay", PropKind::Number, "Milliseconds before the first one (default 0)"),
    PropDef::new("duration", PropKind::Number, "Milliseconds each takes (default 700)"),
    PropDef::new("distance", PropKind::Number, "How far they travel, in px (default 24)"),
    PropDef::new("offset", PropKind::Number, "How far into the view, as a percentage of its height from the bottom, before they come in (default 12)"),
    PropDef::new("once", PropKind::Bool, "Stay shown after scrolling past (default true); false hides them again once out of view, to come in again"),
];

pub struct Reveal;

impl Component for Reveal {
    fn name(&self) -> &'static str {
        "ui-reveal"
    }

    fn info(&self) -> ComponentInfo {
        ComponentInfo {
            doc: "Its children fade or slide in as they scroll into view, one after another with `stagger`; shown at once without scripts, in print, and for readers who prefer less motion.",
            props: REVEAL_PROPS,
            parts: &[],
            children: true,
            open_props: false,
        }
    }

    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        cx.early_js("ui-reveal", EARLY);
        cx.global_js("ui-motion", SCRIPT);
        cx.global_css("ui-reveal-failsafe", REVEAL_FAILSAFE);
        let mut vars = StyleBlock::new();
        for (prop, var) in [("duration", "--reveal-duration"), ("distance", "--reveal-distance")] {
            if let Some(n) = widget::number(cx, node, prop) {
                if !(n.is_finite() && n >= 0.0) {
                    return Err(RenderError::new(node, format!("`{prop}` is a number of {}, 0 or more", if prop == "duration" { "milliseconds" } else { "px" })));
                }
                vars = vars.set(var, format!("{n}{}", if prop == "duration" { "ms" } else { "px" }).as_str());
            }
        }
        let config = widget::config(cx, node, &[], &["stagger", "delay", "offset", "once"], &[])?;
        let effect = cx.prop_string(node, "effect").unwrap_or_else(|| "up".into());
        let mut el = cx.element("div", node);
        el.base_style_ref(&REVEAL).base_style(vars).attr("data-reveal", lit("")).attr("data-effect", lit(effect.as_str())).behavior("ui-reveal", json!(config));
        cx.open(&el, node)?;
        cx.children(node)?;
        cx.close("div");
        Ok(())
    }
}

pub(crate) static PARALLAX: LazyLock<StyleBlock> = LazyLock::new(|| {
    pairs(&[("display", "block")])
        .nest("& > [data-parallax-layer]", pairs(&[("will-change", "transform")]))
        .nest("&[data-clip]", pairs(&[("overflow", "hidden")]))
        // Room to move inside the clip, so its edges never show.
        .nest("&[data-clip] > [data-parallax-layer]", pairs(&[("height", "calc(100% + 2 * var(--parallax-room, 0px))"), ("margin-block", "calc(-1 * var(--parallax-room, 0px))")]))
        // A picture fills the taller layer, cropped.
        .nest("&[data-clip] > [data-parallax-layer] > :is(img, video, picture)", pairs(&[("display", "block"), ("width", "100%"), ("height", "100%"), ("object-fit", "cover")]))
});

const PARALLAX_PROPS: &[PropDef] = &[
    PropDef::new("speed", PropKind::Number, "How much it moves against the page as it scrolls, from -1 to 1 (default 0.15): above 0 it lags behind, like something far away, and below 0 it runs ahead"),
    PropDef::new("clip", PropKind::Bool, "Keep it inside its own box (default false): for a picture that moves within its frame. Give the box a height; its content is made taller by as much as it moves, and a picture in it fills it"),
];

pub struct Parallax;

impl Component for Parallax {
    fn name(&self) -> &'static str {
        "ui-parallax"
    }

    fn info(&self) -> ComponentInfo {
        ComponentInfo {
            doc: "Its content moves a little slower or faster than the page as it scrolls, for depth behind a hero or between sections; still for readers who prefer less motion.",
            props: PARALLAX_PROPS,
            parts: &["layer"],
            children: true,
            open_props: false,
        }
    }

    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        cx.global_js("ui-motion", SCRIPT);
        cx.global_css("ui-marquee", MARQUEE_KEYFRAMES);
        let speed = widget::number(cx, node, "speed").unwrap_or(0.15);
        if !(-1.0..=1.0).contains(&speed) {
            return Err(RenderError::new(node, "`speed` is from -1 to 1"));
        }
        let clip = widget::flag(cx, node, "clip", false);
        let mut el = cx.element("div", node);
        el.base_style_ref(&PARALLAX).behavior("ui-parallax", json!({ "speed": speed }));
        if clip {
            el.attr("data-clip", lit(""));
        }
        cx.open(&el, node)?;
        let mut layer = cx.part("div", node, "layer");
        layer.attr("data-parallax-layer", lit(""));
        cx.open(&layer, node)?;
        cx.children(node)?;
        cx.close("div");
        cx.close("div");
        Ok(())
    }
}

static TILT: LazyLock<StyleBlock> = LazyLock::new(|| {
    pairs(&[
        ("display", "block"),
        ("transform", "perspective(900px) rotateX(var(--tilt-x, 0deg)) rotateY(var(--tilt-y, 0deg)) scale(var(--tilt-scale, 1))"),
        ("transition", concat!("transform ", spring!(bounce))),
        ("transform-style", "preserve-3d"),
        ("position", "relative"),
    ])
    // Following the pointer closely while it's over it; easing back when it leaves.
    .nest("&[data-tilting]", pairs(&[("transition", "transform 120ms ease-out")]))
    .nest(
        "& > [data-tilt-glare]",
        pairs(&[
            ("position", "absolute"),
            ("inset", "0"),
            ("border-radius", "inherit"),
            ("pointer-events", "none"),
            ("opacity", "0"),
            ("transition", "opacity 300ms ease-out"),
            ("background", "radial-gradient(circle at var(--glare-x, 50%) var(--glare-y, 50%), rgb(255 255 255 / 0.35), transparent 60%)"),
            ("mix-blend-mode", "soft-light"),
        ]),
    )
    .nest("&[data-tilting] > [data-tilt-glare]", pairs(&[("opacity", "1")]))
    .nest("@media (prefers-reduced-motion: reduce)", pairs(&[("transform", "none")]))
});

const TILT_PROPS: &[PropDef] = &[
    PropDef::new("max", PropKind::Number, "The most it leans, in degrees (default 6)"),
    PropDef::new("scale", PropKind::Number, "How much it grows while the pointer is on it (default 1.02)"),
    PropDef::new("glare", PropKind::Bool, "A soft light that follows the pointer across it (default false)"),
];

pub struct Tilt;

impl Component for Tilt {
    fn name(&self) -> &'static str {
        "ui-tilt"
    }

    fn info(&self) -> ComponentInfo {
        ComponentInfo {
            doc: "It leans towards the pointer in 3D while the pointer is over it, with an optional glare; for a product shot or a feature card. Not on touch, nor for readers who prefer less motion.",
            props: TILT_PROPS,
            parts: &[],
            children: true,
            open_props: false,
        }
    }

    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        cx.global_js("ui-motion", SCRIPT);
        let max = widget::number(cx, node, "max").unwrap_or(6.0);
        let scale = widget::number(cx, node, "scale").unwrap_or(1.02);
        if !(0.0..=45.0).contains(&max) {
            return Err(RenderError::new(node, "`max` is from 0 to 45 degrees"));
        }
        if !(0.5..=2.0).contains(&scale) {
            return Err(RenderError::new(node, "`scale` is from 0.5 to 2"));
        }
        let glare = widget::flag(cx, node, "glare", false);
        let mut el = cx.element("div", node);
        el.base_style_ref(&TILT).behavior("ui-tilt", json!({ "max": max, "scale": scale }));
        cx.open(&el, node)?;
        cx.children(node)?;
        if glare {
            let mut g = cx.part("span", node, "glare");
            g.attr("data-tilt-glare", lit("")).attr("aria-hidden", "true");
            cx.open(&g, node)?;
            cx.close("span");
        }
        cx.close("div");
        Ok(())
    }
}

pub(crate) static MARQUEE: LazyLock<StyleBlock> = LazyLock::new(|| {
    pairs(&[("display", "flex"), ("overflow", "hidden"), ("--marquee-gap", "var(--ui-marquee-gap, 48px)")])
        .nest("&[data-fade]", pairs(&[("mask-image", "linear-gradient(to right, transparent, #000 8%, #000 92%, transparent)")]))
        .nest(
            "& > [data-marquee-track]",
            pairs(&[("display", "flex"), ("flex", "none"), ("align-items", "center"), ("gap", "var(--marquee-gap)"), ("padding-inline-end", "var(--marquee-gap)"), ("min-width", "max-content")]),
        )
        .nest("&[data-running] > [data-marquee-track]", pairs(&[("animation", "ui-marquee var(--marquee-duration, 30s) linear infinite")]))
        .nest("&[data-running][data-direction=right] > [data-marquee-track]", pairs(&[("animation-direction", "reverse")]))
        .nest("&[data-pause-on-hover]:is(:hover, :focus-within) > [data-marquee-track]", pairs(&[("animation-play-state", "paused")]))
        // Still: a row that scrolls by hand instead.
        .nest("&:not([data-running])", pairs(&[("overflow-x", "auto"), ("scrollbar-width", "thin")]))
});

const MARQUEE_PROPS: &[PropDef] = &[
    PropDef::new("speed", PropKind::Number, "How fast it moves, in px a second (default 40)"),
    PropDef::new("direction", PropKind::Enum(&["left", "right"]), "Which way it moves (default `left`)"),
    PropDef::new("gap", PropKind::Any, "Space between items (default 48)"),
    PropDef::new("pauseOnHover", PropKind::Bool, "Stop while the pointer or focus is on it (default true)"),
    PropDef::new("fade", PropKind::Bool, "Fade out at both ends (default true)"),
    PropDef::new("label", PropKind::Any, "What it shows, for screen readers, e.g. `Our customers`"),
];

pub struct Marquee;

impl Component for Marquee {
    fn name(&self) -> &'static str {
        "ui-marquee"
    }

    fn info(&self) -> ComponentInfo {
        ComponentInfo {
            doc: "Its children scroll by in a row, round and round: logos, quotes, tags. It stops under the pointer, and is a row that scrolls by hand for readers who prefer less motion.",
            props: MARQUEE_PROPS,
            parts: &["track"],
            children: true,
            open_props: false,
        }
    }

    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        cx.global_js("ui-motion", SCRIPT);
        let speed = widget::number(cx, node, "speed").unwrap_or(40.0);
        if !(speed > 0.0 && speed <= 1000.0) {
            return Err(RenderError::new(node, "`speed` is px a second, above 0 and up to 1000"));
        }
        let mut gap = StyleBlock::new();
        if let Some(v) = node.prop("gap")
            && let Some(v) = cx.style_value(node, "gap", v)?
        {
            gap.push("--ui-marquee-gap", v);
        }
        let direction = cx.prop_string(node, "direction").unwrap_or_else(|| "left".into());
        let mut el = cx.element("section", node);
        el.base_style_ref(&MARQUEE).base_style(gap).attr("data-direction", lit(direction.as_str())).behavior("ui-marquee", json!({ "speed": speed }));
        if let Some(label) = node.prop("label") {
            el.attr("aria-label", label.clone());
        }
        if widget::flag(cx, node, "pauseOnHover", true) {
            el.attr("data-pause-on-hover", lit(""));
        }
        if widget::flag(cx, node, "fade", true) {
            el.attr("data-fade", lit(""));
        }
        cx.open(&el, node)?;
        let mut track = cx.part("div", node, "track");
        track.attr("data-marquee-track", lit(""));
        cx.open(&track, node)?;
        cx.children(node)?;
        cx.close("div");
        cx.close("section");
        Ok(())
    }
}
