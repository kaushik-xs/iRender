//! `ui-pattern`: a picture drawn in the browser from a few settings, for a hero's
//! background, a cover, a card's top: an ordered dither of a gradient or of a picture
//! (a pixel look, in two colours or more), halftone dots, a moving mesh of soft colour,
//! or grain. Children sit on it. `pattern.js` draws it on a canvas, a frame at a time
//! while it moves and is in view; still for readers who prefer less motion and with the
//! theme's `motion: none`.

use crate::{lit, widget};
use irender_core::{ComponentInfo, Node, PropDef, PropKind, StyleBlock};
use irender_html::{Component, RenderCx, RenderError};
use serde_json::{Value as Json, json};
use std::sync::LazyLock;

pub(crate) const SCRIPT: &str = include_str!("pattern.js");

fn pairs(p: &[(&str, &str)]) -> StyleBlock {
    StyleBlock::from_pairs(p)
}

static PATTERN: LazyLock<StyleBlock> = LazyLock::new(|| {
    pairs(&[("position", "relative"), ("display", "block"), ("isolation", "isolate"), ("overflow", "hidden"), ("min-height", "var(--pattern-height, 160px)"), ("background", "var(--pattern-fallback)")])
        .nest("& > canvas", pairs(&[("position", "absolute"), ("inset", "0"), ("z-index", "-1"), ("width", "100%"), ("height", "100%"), ("image-rendering", "pixelated")]))
        .nest("&[data-kind=mesh] > canvas, &[data-kind=grain] > canvas", pairs(&[("image-rendering", "auto")]))
        .nest("& > [data-pattern-content]", pairs(&[("position", "relative"), ("height", "100%")]))
});

const KINDS: &[&str] = &["dither", "dots", "mesh", "grain"];

const PROPS: &[PropDef] = &[
    PropDef::new("kind", PropKind::Enum(KINDS), "What it draws: `dither` (default: a gradient, or `src`, in pixels of `colors`), `dots` (halftone dots), `mesh` (soft blobs of colour drifting) or `grain` (noise over `colors[0]`)"),
    PropDef::new("colors", PropKind::Any, "The colours, darkest first: theme tokens (`$color.primary`, `$color.surface`) or CSS colours (`#1e1b4b`, `rgb(…)`). Default: the text colour and the page's background for `dither` and `dots`, the primary and its neighbours for `mesh`"),
    PropDef::new("src", PropKind::Any, "With `dither` or `dots`: a picture to draw in them instead of a gradient (from the same site, or one that allows it)"),
    PropDef::new("angle", PropKind::Number, "The gradient's direction in degrees (default 160: light at the top, dark at the foot)"),
    PropDef::new("cell", PropKind::Number, "The size of a pixel or dot, in px (default 4 for `dither`, 10 for `dots`)"),
    PropDef::new("animate", PropKind::Bool, "Move: a dither's light drifts, the mesh's blobs wander, grain flickers (default true for `mesh`, false otherwise)"),
    PropDef::new("speed", PropKind::Number, "How fast it moves, 0.1 to 4 (default 1)"),
    PropDef::new("height", PropKind::Any, "Its height when its content doesn't set one (default 160)"),
    PropDef::new("label", PropKind::Any, "What it shows, for screen readers; without one it's decorative"),
];

pub struct Pattern;

impl Component for Pattern {
    fn name(&self) -> &'static str {
        "ui-pattern"
    }

    fn info(&self) -> ComponentInfo {
        ComponentInfo {
            doc: "A picture drawn from settings, for backgrounds and covers: a dither of a gradient or a picture, halftone dots, a drifting mesh of colour, or grain; children sit on it. Still for readers who prefer less motion.",
            props: PROPS,
            parts: &["content"],
            children: true,
            open_props: false,
        }
    }

    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        let kind = cx.prop_string(node, "kind").unwrap_or_else(|| "dither".into());
        let mut config = widget::config(cx, node, &[], &["angle", "cell", "speed"], &[])?;
        config.insert("kind".into(), json!(kind));
        config.insert("animate".into(), json!(widget::flag(cx, node, "animate", kind == "mesh")));
        if let Some(src) = cx.prop_string(node, "src") {
            if !matches!(kind.as_str(), "dither" | "dots") {
                return Err(RenderError::new(node, "`src` is for `kind: dither` or `dots`"));
            }
            if !cx.policy().url_allowed(&src) {
                return Err(RenderError::new(node, "`src` isn't an address this page may load"));
            }
            config.insert("src".into(), json!(src));
        }
        if let Some(s) = widget::number(cx, node, "speed")
            && !(0.1..=4.0).contains(&s)
        {
            return Err(RenderError::new(node, "`speed` is 0.1 to 4"));
        }
        if let Some(c) = widget::number(cx, node, "cell")
            && !(1.0..=64.0).contains(&c)
        {
            return Err(RenderError::new(node, "`cell` is 1 to 64 px"));
        }
        // Colours: tokens become `var(--…)`, which the script resolves on the page.
        let colors = match cx.prop(node, "colors") {
            None | Some(Json::Null) => vec![],
            Some(Json::Array(a)) => a
                .iter()
                .map(|v| match v {
                    Json::String(s) => Ok(color(s)),
                    _ => Err(RenderError::new(node, "`colors` is a list of colours")),
                })
                .collect::<Result<Vec<_>, _>>()?,
            Some(_) => return Err(RenderError::new(node, "`colors` is a list of colours")),
        };
        if colors.iter().any(|c| c.contains(['{', '}', ';', '<', '>'])) {
            return Err(RenderError::new(node, "`colors` are CSS colours or theme tokens"));
        }
        // The first colour behind it, until it's drawn and where it can't be.
        let mut vars = StyleBlock::new();
        vars = vars.set("--pattern-fallback", colors.first().map(String::as_str).unwrap_or("var(--color-subtle, color-mix(in srgb, var(--color-text) 6%, var(--color-surface)))"));
        if let Some(v) = node.prop("height")
            && let Some(v) = cx.style_value(node, "height", v)?
        {
            vars.push("--pattern-height", v);
        }
        config.insert("colors".into(), json!(colors));
        cx.global_js("ui-pattern", SCRIPT);
        let mut el = cx.element("div", node);
        el.base_style_ref(&PATTERN).base_style(vars).attr("data-kind", lit(kind.as_str())).behavior("ui-pattern", Json::Object(config));
        cx.open(&el, node)?;
        let mut canvas = irender_html::Element::new("canvas");
        match node.prop("label") {
            Some(l) => {
                canvas.attr("role", "img").attr("aria-label", l.clone());
            }
            None => {
                canvas.attr("aria-hidden", "true");
            }
        }
        cx.open(&canvas, node)?;
        cx.close("canvas");
        if !node.children.is_empty() {
            let mut c = cx.part("div", node, "content");
            c.attr("data-pattern-content", lit(""));
            cx.open(&c, node)?;
            cx.children(node)?;
            cx.close("div");
        }
        cx.close("div");
        Ok(())
    }
}

/// `$color.primary` → `var(--color-primary)`; anything else as written.
fn color(s: &str) -> String {
    match s.strip_prefix('$') {
        Some(t) => format!("var(--{})", t.replace('.', "-")),
        None => s.to_string(),
    }
}
