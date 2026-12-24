//! Components for pages that present something: a product, a place, a service, an
//! event. `ui-image` (a picture with a ratio, a point to crop around, a gradient over it
//! and content on it), `ui-hero` (the page's opening: a big title, a line under it,
//! actions and a picture), `ui-feature-grid` with `ui-feature`, `ui-bento` with
//! `ui-bento-item` (a grid of tiles of different sizes), `ui-testimonial`,
//! `ui-logo-cloud`, and a site's own header and footer (`ui-site-header`,
//! `ui-site-footer`). `landing.js` gives the header its state as the page scrolls and
//! its menu on a small screen.
//!
//! Headings use the theme's heading font (`font.heading`), so a page picks a display
//! serif for them with one option.

use crate::{BG_CARD, BG_PAGE, BORDER, MUTED, PRIMARY, SUBTLE, TEXT, icon, id_with, instance_id, lit, motion, widget};
use irender_core::{ComponentInfo, Node, PropDef, PropKind, StyleBlock, Val, expr};
use irender_html::{Component, Element, RenderCx, RenderError};
use serde_json::{Value as Json, json};
use std::sync::LazyLock;

pub(crate) const SCRIPT: &str = include_str!("landing.js");

fn pairs(p: &[(&str, &str)]) -> StyleBlock {
    StyleBlock::from_pairs(p)
}

/// A display heading: the theme's heading font, tight, balanced over its lines.
const DISPLAY: &[(&str, &str)] = &[
    ("margin", "0"),
    ("font-family", "var(--font-heading, inherit)"),
    ("font-weight", "var(--font-weight-semibold, 600)"),
    ("letter-spacing", "-0.025em"),
    ("line-height", "1.05"),
    ("text-wrap", "balance"),
    ("color", "inherit"),
];

/// Opens `tag` as part `part` with `text`, and closes it.
fn text(cx: &mut RenderCx<'_>, node: &Node, tag: &str, part: &str, marker: &str, value: &Val) -> Result<(), RenderError> {
    let mut el = cx.part(tag, node, part);
    el.attr(marker, lit("")).text(value.clone());
    cx.open(&el, node)?;
    cx.close(tag);
    Ok(())
}

/// A list of objects from a prop, read now: links, columns, logos.
fn rows(cx: &RenderCx<'_>, node: &Node, name: &str) -> Result<Vec<serde_json::Map<String, Json>>, RenderError> {
    match cx.prop(node, name) {
        None | Some(Json::Null) => Ok(vec![]),
        Some(Json::Array(a)) => a
            .into_iter()
            .map(|v| match v {
                Json::Object(m) => Ok(m),
                _ => Err(RenderError::new(node, format!("`{name}` is a list of objects"))),
            })
            .collect(),
        Some(_) => Err(RenderError::new(node, format!("`{name}` is a list of objects"))),
    }
}

fn field(m: &serde_json::Map<String, Json>, k: &str) -> Option<String> {
    m.get(k).filter(|v| !v.is_null()).map(expr::stringify)
}

/// A link from `{ label, href }`.
fn link(cx: &mut RenderCx<'_>, node: &Node, m: &serde_json::Map<String, Json>, marker: &str) -> Result<(), RenderError> {
    let label = field(m, "label").ok_or_else(|| RenderError::new(node, "a link needs a `label`"))?;
    let mut a = Element::new("a");
    a.attr("href", lit(field(m, "href").unwrap_or_else(|| "#".into()))).attr(marker, lit("")).text(lit(label));
    if m.get("current").is_some_and(expr::truthy) {
        a.attr("aria-current", "page");
    }
    cx.open(&a, node)?;
    cx.close("a");
    Ok(())
}

// ------------------------------------------------------------------------ ui-image

const FOCUS: &[(&str, &str)] = &[("center", "50% 50%"), ("top", "50% 0%"), ("bottom", "50% 100%"), ("left", "0% 50%"), ("right", "100% 50%")];

static IMAGE: LazyLock<StyleBlock> = LazyLock::new(|| {
    pairs(&[("display", "flex"), ("flex-direction", "column"), ("gap", gap!(8)), ("margin", "0"), ("min-width", "0")])
        .nest(
            "& > [data-image-frame]",
            pairs(&[
                ("position", "relative"),
                ("overflow", "hidden"),
                ("isolation", "isolate"),
                ("aspect-ratio", "var(--image-ratio, auto)"),
                ("border-radius", "var(--image-radius, var(--radius-card, var(--radius-lg)))"),
                ("background", SUBTLE),
            ]),
        )
        // With a ratio the frame sets the size and the picture fills it; without, the
        // picture's own shape does.
        .nest(
            "& [data-image-frame] img",
            pairs(&[("display", "block"), ("width", "100%"), ("height", "auto"), ("object-fit", "var(--image-fit, cover)"), ("object-position", "var(--image-focus, 50% 50%)")]),
        )
        .nest("&[data-ratio] [data-image-frame] > img", pairs(&[("position", "absolute"), ("inset", "0"), ("height", "100%")]))
        // Moving with the scroll: taller than the frame by the room it moves in.
        .nest("& [data-image-frame][data-clip] > [data-parallax-layer]", pairs(&[("position", "absolute"), ("inset", "calc(-1 * var(--parallax-room, 0px)) 0"), ("height", "auto"), ("margin", "0")]))
        .nest("& [data-parallax-layer] > img", pairs(&[("height", "100%")]))
        // The gradient over it, so text on it reads.
        .nest(
            "&[data-overlay] [data-image-frame]::after",
            pairs(&[("content", "\"\""), ("position", "absolute"), ("inset", "0"), ("z-index", "1"), ("pointer-events", "none"), ("background", "var(--image-overlay)")]),
        )
        .nest("&[data-overlay=bottom]", pairs(&[("--image-overlay", "linear-gradient(to top, rgb(0 0 0 / var(--image-scrim, 0.6)), rgb(0 0 0 / 0) 70%)")]))
        .nest("&[data-overlay=top]", pairs(&[("--image-overlay", "linear-gradient(to bottom, rgb(0 0 0 / var(--image-scrim, 0.6)), rgb(0 0 0 / 0) 70%)")]))
        .nest("&[data-overlay=start]", pairs(&[("--image-overlay", "linear-gradient(to right, rgb(0 0 0 / var(--image-scrim, 0.6)), rgb(0 0 0 / 0) 75%)")]))
        .nest("&[data-overlay=start]:dir(rtl)", pairs(&[("--image-overlay", "linear-gradient(to left, rgb(0 0 0 / var(--image-scrim, 0.6)), rgb(0 0 0 / 0) 75%)")]))
        .nest("&[data-overlay=full]", pairs(&[("--image-overlay", "rgb(0 0 0 / calc(var(--image-scrim, 0.6) * 0.75))")]))
        // Content on the picture: at its foot unless `align` says otherwise.
        .nest(
            "& [data-image-content]",
            pairs(&[
                ("position", "absolute"),
                ("inset", "0"),
                ("z-index", "2"),
                ("display", "flex"),
                ("flex-direction", "column"),
                ("justify-content", "var(--image-align, flex-end)"),
                ("gap", gap!(8)),
                ("padding", pad!(24)),
                ("color", "#fff"),
                ("--color-text", "#fff"),
                ("--color-muted", "rgb(255 255 255 / 0.78)"),
            ]),
        )
        .nest(
            "& > figcaption",
            pairs(&[("color", MUTED), ("font-size", fs!(13)), ("line-height", "1.4")]),
        )
        // No picture yet: a soft field in the theme's colour, saying what goes there.
        .nest(
            "& [data-image-placeholder]",
            pairs(&[
                ("display", "grid"),
                ("place-items", "center"),
                ("min-height", sp!(160)),
                ("height", "100%"),
                ("padding", pad!(16)),
                ("box-sizing", "border-box"),
                ("color", MUTED),
                ("font-size", fs!(13)),
                ("text-align", "center"),
                (
                    "background",
                    "radial-gradient(120% 90% at 20% 10%, color-mix(in srgb, var(--color-primary) 18%, transparent), transparent 60%), radial-gradient(90% 80% at 90% 100%, color-mix(in srgb, var(--color-primary) 10%, transparent), transparent 70%), var(--color-subtle, color-mix(in srgb, var(--color-text) 6%, var(--color-surface)))",
                ),
            ]),
        )
        .nest("&[data-ratio] [data-image-placeholder]", pairs(&[("position", "absolute"), ("inset", "0"), ("min-height", "0")]))
});

const IMAGE_PROPS: &[PropDef] = &[
    PropDef::new("src", PropKind::Any, "The picture's address; without one, a placeholder in the theme's colour shows `alt` (or `prompt`) until there is"),
    PropDef::new("alt", PropKind::Any, "What the picture shows, for screen readers; empty (`\"\"`) for a decorative one"),
    PropDef::new("ratio", PropKind::Any, "Its shape, width over height: `16/9`, `4/3`, `1`, `3/4`, `21/9` or any `w/h`; it's cropped to fit"),
    PropDef::new("focus", PropKind::Any, "What to keep in view when it's cropped: `center` (default), `top`, `bottom`, `left`, `right`, or a point as `x% y%`, e.g. `50% 30%` for a face"),
    PropDef::new("fit", PropKind::Enum(&["cover", "contain"]), "Fill the shape, cropping (`cover`, default), or show it all (`contain`)"),
    PropDef::new("overlay", PropKind::Enum(&["none", "bottom", "top", "start", "full"]), "A dark gradient over it from that edge (or an even shade, `full`), so text on it reads; default `bottom` with children, else `none`"),
    PropDef::new("scrim", PropKind::Number, "How dark the overlay is at its darkest, 0 to 1 (default 0.6)"),
    PropDef::new("align", PropKind::Enum(&["start", "center", "end"]), "Where children sit on it, top to bottom (default `end`)"),
    PropDef::new("caption", PropKind::Any, "A line under it"),
    PropDef::new("radius", PropKind::Any, "Its corners (default the theme's card radius); 0 for square"),
    PropDef::new("parallax", PropKind::Number, "Move it within its frame as the page scrolls, -1 to 1, e.g. 0.2 (needs `ratio` or a height)"),
    PropDef::new("priority", PropKind::Bool, "Load it at once, first: for the picture at the top of the page (default false: loaded as it nears the view)"),
    PropDef::new("prompt", PropKind::Any, "What picture is wanted, for the host to fill in later (a generated or stock one): written to `data-image-prompt`, and shown in the placeholder while there's no `src`"),
];

pub struct Image;

impl Component for Image {
    fn name(&self) -> &'static str {
        "ui-image"
    }

    fn info(&self) -> ComponentInfo {
        ComponentInfo {
            doc: "A picture with art direction: a shape it's cropped to and a point to keep in view, a gradient over it, content on it (children), a caption, parallax; a placeholder, and a prompt for the host, until it has one.",
            props: IMAGE_PROPS,
            parts: &["frame", "img", "content", "caption"],
            children: true,
            open_props: false,
        }
    }

    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        let mut vars = StyleBlock::new();
        let ratio = cx.prop_string(node, "ratio");
        if let Some(r) = &ratio {
            let ok = r.split('/').map(str::trim).all(|p| p.parse::<f64>().is_ok_and(|n| n > 0.0)) && r.split('/').count() <= 2;
            if !ok {
                return Err(RenderError::new(node, "`ratio` is width over height, e.g. `16/9`, `4/3` or `1`"));
            }
            vars = vars.set("--image-ratio", r.replace(' ', "").as_str());
        }
        if let Some(f) = cx.prop_string(node, "focus") {
            let point = match FOCUS.iter().find(|(k, _)| *k == f) {
                Some((_, p)) => p.to_string(),
                None => {
                    let ok = f.split_whitespace().count() == 2 && f.split_whitespace().all(|p| p.strip_suffix('%').is_some_and(|n| n.parse::<f64>().is_ok_and(|n| (0.0..=100.0).contains(&n))));
                    if !ok {
                        return Err(RenderError::new(node, "`focus` is `center`, `top`, `bottom`, `left`, `right`, or a point as `x% y%`, e.g. `50% 30%`"));
                    }
                    f
                }
            };
            vars = vars.set("--image-focus", point.as_str());
        }
        if let Some(f) = cx.prop_string(node, "fit") {
            vars = vars.set("--image-fit", f.as_str());
        }
        if let Some(s) = widget::number(cx, node, "scrim") {
            if !(0.0..=1.0).contains(&s) {
                return Err(RenderError::new(node, "`scrim` is from 0 to 1"));
            }
            vars = vars.set("--image-scrim", s.to_string().as_str());
        }
        if let Some(v) = node.prop("radius")
            && let Some(v) = cx.style_value(node, "border-radius", v)?
        {
            vars.push("--image-radius", v);
        }
        if let Some(a) = cx.prop_string(node, "align") {
            vars = vars.set("--image-align", match a.as_str() { "start" => "flex-start", "center" => "center", _ => "flex-end" });
        }
        let content = !node.children.is_empty();
        let overlay = cx.prop_string(node, "overlay").unwrap_or_else(|| if content { "bottom".into() } else { "none".into() });
        let parallax = widget::number(cx, node, "parallax").filter(|n| *n != 0.0);
        if parallax.is_some_and(|n| !(-1.0..=1.0).contains(&n)) {
            return Err(RenderError::new(node, "`parallax` is from -1 to 1"));
        }

        let mut el = cx.element("figure", node);
        el.base_style_ref(&IMAGE).base_style(vars);
        if ratio.is_some() {
            el.attr("data-ratio", lit(""));
        }
        if overlay != "none" {
            el.attr("data-overlay", lit(overlay.as_str()));
        }
        cx.open(&el, node)?;
        let mut frame = cx.part("div", node, "frame");
        frame.attr("data-image-frame", lit(""));
        if let Some(p) = node.prop("prompt") {
            frame.attr("data-image-prompt", p.clone());
        }
        if let Some(speed) = parallax {
            cx.global_js("ui-motion", motion::SCRIPT);
            frame.base_style_ref(&motion::PARALLAX).attr("data-clip", lit("")).behavior("ui-parallax", json!({ "speed": speed }));
        }
        cx.open(&frame, node)?;
        if parallax.is_some() {
            let mut layer = Element::new("div");
            layer.attr("data-parallax-layer", lit(""));
            cx.open(&layer, node)?;
        }
        match node.prop("src").filter(|v| !matches!(v, Val::Lit(Json::Null))) {
            Some(src) => {
                let mut img = cx.part("img", node, "img");
                let priority = widget::flag(cx, node, "priority", false);
                img.attr("src", src.clone())
                    .attr("alt", node.prop("alt").cloned().unwrap_or_else(|| lit("")))
                    .attr("loading", if priority { "eager" } else { "lazy" })
                    .attr("decoding", "async");
                if priority {
                    img.attr("fetchpriority", "high");
                }
                cx.open(&img, node)?;
            }
            None => {
                let mut p = Element::new("div");
                p.attr("data-image-placeholder", lit(""));
                match node.prop("alt").or(node.prop("prompt")) {
                    Some(a) => {
                        p.attr("role", "img").attr("aria-label", a.clone()).text(a.clone());
                    }
                    None => {
                        p.attr("aria-hidden", "true");
                    }
                }
                cx.open(&p, node)?;
                cx.close("div");
            }
        }
        if parallax.is_some() {
            cx.close("div");
        }
        if content {
            let mut c = cx.part("div", node, "content");
            c.attr("data-image-content", lit(""));
            cx.open(&c, node)?;
            cx.children(node)?;
            cx.close("div");
        }
        cx.close("div");
        if let Some(c) = node.prop("caption") {
            let mut f = cx.part("figcaption", node, "caption");
            f.text(c.clone());
            cx.open(&f, node)?;
            cx.close("figcaption");
        }
        cx.close("figure");
        Ok(())
    }
}

// ------------------------------------------------------------------------ ui-hero

static HERO: LazyLock<StyleBlock> = LazyLock::new(|| {
    pairs(&[
        ("position", "relative"),
        ("display", "grid"),
        ("gap", gap!(40)),
        ("align-items", "center"),
        ("padding-block", "var(--hero-pad, clamp(48px, 9vw, 120px))"),
        ("color", TEXT),
    ])
    .nest("&[data-size=md]", pairs(&[("--hero-pad", "clamp(32px, 6vw, 72px)"), ("--hero-title", "clamp(32px, 5vw, 48px)")]))
    .nest("&[data-size=xl]", pairs(&[("--hero-pad", "clamp(64px, 12vw, 160px)"), ("--hero-title", "clamp(44px, 9vw, 104px)")]))
    .nest("& [data-hero-copy]", pairs(&[("display", "flex"), ("flex-direction", "column"), ("gap", gap!(20)), ("max-width", "var(--hero-measure, 760px)"), ("min-width", "0")]))
    .nest("&[data-align=center] [data-hero-copy]", pairs(&[("align-items", "center"), ("text-align", "center"), ("margin-inline", "auto")]))
    .nest(
        "& [data-hero-eyebrow]",
        pairs(&[("font-size", fs!(13)), ("font-weight", "var(--font-weight-medium, 500)"), ("letter-spacing", "0.08em"), ("text-transform", "uppercase"), ("color", "var(--hero-eyebrow, var(--color-primary))")]),
    )
    .nest("& [data-hero-title]", StyleBlock::from_pairs(DISPLAY).set("font-size", "var(--hero-title, clamp(40px, 7vw, 80px))"))
    .nest(
        "& [data-hero-description]",
        pairs(&[("margin", "0"), ("font-size", "clamp(16px, 1.6vw, 20px)"), ("line-height", "1.55"), ("color", MUTED), ("max-width", "60ch"), ("text-wrap", "pretty")]),
    )
    .nest("& [data-hero-actions]", pairs(&[("display", "flex"), ("flex-wrap", "wrap"), ("gap", gap!(12)), ("margin-top", sp!(8))]))
    .nest("&[data-align=center] [data-hero-actions]", pairs(&[("justify-content", "center")]))
    .nest("& [data-hero-actions]:empty", pairs(&[("display", "none")]))
    // A picture beside the words, on a wide screen.
    .nest("@media (min-width: 900px)", pairs(&[]).nest("&[data-layout=split]", pairs(&[("grid-template-columns", "minmax(0, 1.05fr) minmax(0, 1fr)")])))
    .nest("&[data-layout=split][data-size=lg]", pairs(&[("--hero-title", "clamp(36px, 5.4vw, 72px)")]))
    .nest("&[data-layout=split] [data-hero-media]", pairs(&[("min-width", "0")]))
    // A picture behind them, darkened, with light text.
    .nest(
        "&[data-layout=background]",
        pairs(&[
            ("padding-inline", pad!(24)),
            ("border-radius", "var(--hero-radius, 0)"),
            ("overflow", "hidden"),
            ("isolation", "isolate"),
            ("color", "#fff"),
            ("--color-text", "#fff"),
            ("--color-muted", "rgb(255 255 255 / 0.8)"),
            ("--hero-eyebrow", "rgb(255 255 255 / 0.85)"),
        ]),
    )
    .nest(
        "&[data-layout=background] > [data-hero-media]",
        pairs(&[("position", "absolute"), ("inset", "0"), ("z-index", "-1")]),
    )
    .nest("&[data-layout=background] > [data-hero-media] img", pairs(&[("width", "100%"), ("height", "100%"), ("object-fit", "cover"), ("object-position", "var(--hero-focus, 50% 50%)")]))
    .nest(
        "&[data-layout=background] > [data-hero-media]::after",
        pairs(&[("content", "\"\""), ("position", "absolute"), ("inset", "0"), ("background", "linear-gradient(to top, rgb(0 0 0 / 0.7), rgb(0 0 0 / 0.25))")]),
    )
    .nest(
        "& [data-hero-media] img",
        pairs(&[("display", "block"), ("width", "100%"), ("height", "auto"), ("border-radius", "var(--radius-card, var(--radius-lg))")]),
    )
    .nest("&[data-layout=background] [data-hero-media] img", pairs(&[("border-radius", "0"), ("height", "100%")]))
});

const HERO_PROPS: &[PropDef] = &[
    PropDef::new("title", PropKind::Any, "The big line").required(),
    PropDef::new("eyebrow", PropKind::Any, "A short line over it, small and in capitals: a category, a launch, a date"),
    PropDef::new("description", PropKind::Any, "A sentence or two under it"),
    PropDef::new("image", PropKind::Any, "A picture's address: beside the words (`layout: split`) or behind them (`layout: background`)"),
    PropDef::new("imageAlt", PropKind::Any, "What the picture shows, for screen readers"),
    PropDef::new("focus", PropKind::Any, "With `layout: background`, what to keep in view as it's cropped, as `x% y%` (default `50% 50%`)"),
    PropDef::new("layout", PropKind::Enum(&["stack", "split", "background"]), "Words alone (`stack`, default without `image`), beside the picture (`split`, default with one) or over it (`background`)"),
    PropDef::new("align", PropKind::Enum(&["start", "center"]), "The words' alignment (default `center` for `stack`, else `start`)"),
    PropDef::new("size", PropKind::Enum(&["md", "lg", "xl"]), "How tall it is and how big the title is (default `lg`)"),
    PropDef::new("level", PropKind::Number, "The title's heading level (default 1)"),
];

pub struct Hero;

impl Component for Hero {
    fn name(&self) -> &'static str {
        "ui-hero"
    }

    fn info(&self) -> ComponentInfo {
        ComponentInfo {
            doc: "A page's opening: an eyebrow, a big title in the heading font, a line under it and actions (children), alone, beside a picture or over one.",
            props: HERO_PROPS,
            parts: &["copy", "eyebrow", "title", "description", "actions", "media"],
            children: true,
            open_props: false,
        }
    }

    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        let image = node.prop("image");
        let layout = cx.prop_string(node, "layout").unwrap_or_else(|| if image.is_some() { "split".into() } else { "stack".into() });
        if layout != "stack" && image.is_none() {
            return Err(RenderError::new(node, format!("`layout: {layout}` needs an `image`")));
        }
        let align = cx.prop_string(node, "align").unwrap_or_else(|| if layout == "stack" { "center".into() } else { "start".into() });
        let level = widget::number(cx, node, "level").unwrap_or(1.0);
        if !(1.0..=6.0).contains(&level) || level.fract() != 0.0 {
            return Err(RenderError::new(node, "`level` is 1 to 6"));
        }
        let mut vars = StyleBlock::new();
        if let Some(f) = cx.prop_string(node, "focus") {
            vars = vars.set("--hero-focus", f.as_str());
        }
        let mut el = cx.element("section", node);
        el.base_style_ref(&HERO)
            .base_style(vars)
            .attr("data-layout", lit(layout.as_str()))
            .attr("data-align", lit(align.as_str()))
            .attr("data-size", lit(cx.prop_string(node, "size").unwrap_or_else(|| "lg".into()).as_str()));
        cx.open(&el, node)?;
        let media = |cx: &mut RenderCx<'_>| -> Result<(), RenderError> {
            let Some(src) = image else { return Ok(()) };
            let mut m = cx.part("div", node, "media");
            m.attr("data-hero-media", lit(""));
            cx.open(&m, node)?;
            let mut img = Element::new("img");
            img.attr("src", src.clone()).attr("alt", node.prop("imageAlt").cloned().unwrap_or_else(|| lit(""))).attr("fetchpriority", "high");
            cx.open(&img, node)?;
            cx.close("div");
            Ok(())
        };
        if layout == "background" {
            media(cx)?;
        }
        let mut copy = cx.part("div", node, "copy");
        copy.attr("data-hero-copy", lit(""));
        cx.open(&copy, node)?;
        if let Some(e) = node.prop("eyebrow") {
            text(cx, node, "p", "eyebrow", "data-hero-eyebrow", e)?;
        }
        let title = node.prop("title").cloned().unwrap_or_else(|| lit(""));
        text(cx, node, &format!("h{}", level as u8), "title", "data-hero-title", &title)?;
        if let Some(d) = node.prop("description") {
            text(cx, node, "p", "description", "data-hero-description", d)?;
        }
        let mut actions = cx.part("div", node, "actions");
        actions.attr("data-hero-actions", lit(""));
        cx.open(&actions, node)?;
        cx.children(node)?;
        cx.close("div");
        cx.close("div");
        if layout == "split" {
            media(cx)?;
        }
        cx.close("section");
        Ok(())
    }
}

// ------------------------------------------------------------------------ features

static FEATURE_GRID: LazyLock<StyleBlock> = LazyLock::new(|| {
    pairs(&[
        ("display", "grid"),
        ("grid-template-columns", "repeat(auto-fit, minmax(min(100%, var(--feature-min, 240px)), 1fr))"),
        ("gap", "var(--feature-gap, clamp(20px, 3vw, 40px))"),
    ])
    .nest("@media (min-width: 900px)", pairs(&[]).nest("&[data-columns]", pairs(&[("grid-template-columns", "repeat(var(--feature-columns), minmax(0, 1fr))")])))
    .nest("&[data-variant=cards] > *, &[data-variant=cards] > [data-i-list] > *", pairs(&[("padding", pad!(24)), ("border", "var(--border-width, 1px) solid var(--color-border)"), ("border-radius", "var(--radius-card, var(--radius-lg))"), ("background", BG_CARD)]))
    .nest("&[data-variant=divided]", pairs(&[("--feature-gap", "0")]))
    .nest("&[data-variant=divided] > *, &[data-variant=divided] > [data-i-list] > *", pairs(&[("padding", pad!(24)), ("border-inline-start", "var(--border-width, 1px) solid var(--color-border)")]))
});

const FEATURE_GRID_PROPS: &[PropDef] = &[
    PropDef::new("columns", PropKind::Number, "Across on a wide screen, 1 to 6 (default: as many as fit at 240px each)"),
    PropDef::new("variant", PropKind::Enum(&["plain", "cards", "divided"]), "Plain (default), each in a card, or lines between"),
    PropDef::new("min", PropKind::Any, "The narrowest a feature gets before the grid wraps (default 240)"),
];

pub struct FeatureGrid;

impl Component for FeatureGrid {
    fn name(&self) -> &'static str {
        "ui-feature-grid"
    }

    fn info(&self) -> ComponentInfo {
        ComponentInfo { doc: "A grid of `ui-feature`s (or anything) that wraps to fit: plain, in cards, or with lines between.", props: FEATURE_GRID_PROPS, parts: &[], children: true, open_props: false }
    }

    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        let mut vars = StyleBlock::new();
        let columns = widget::number(cx, node, "columns");
        if let Some(c) = columns {
            if !(1.0..=6.0).contains(&c) || c.fract() != 0.0 {
                return Err(RenderError::new(node, "`columns` is 1 to 6"));
            }
            vars = vars.set("--feature-columns", (c as u8).to_string().as_str());
        }
        if let Some(v) = node.prop("min")
            && let Some(v) = cx.style_value(node, "width", v)?
        {
            vars.push("--feature-min", v);
        }
        let mut el = cx.element("div", node);
        el.base_style_ref(&FEATURE_GRID).base_style(vars).attr("data-variant", lit(cx.prop_string(node, "variant").unwrap_or_else(|| "plain".into()).as_str()));
        if columns.is_some() {
            el.attr("data-columns", lit(""));
        }
        cx.open(&el, node)?;
        cx.children(node)?;
        cx.close("div");
        Ok(())
    }
}

static FEATURE: LazyLock<StyleBlock> = LazyLock::new(|| {
    pairs(&[("display", "flex"), ("flex-direction", "column"), ("gap", gap!(10)), ("min-width", "0"), ("color", TEXT), ("text-decoration", "none")])
        .nest(
            "& > [data-feature-icon]",
            pairs(&[
                ("display", "inline-grid"),
                ("place-items", "center"),
                ("width", sp!(40)),
                ("height", sp!(40)),
                ("margin-bottom", sp!(4)),
                ("border-radius", "var(--radius-md)"),
                ("color", PRIMARY),
                ("background", "color-mix(in srgb, var(--color-primary) 12%, transparent)"),
                ("font-size", fs!(20)),
            ]),
        )
        .nest("&[data-icon-style=plain] > [data-feature-icon]", pairs(&[("width", "auto"), ("height", "auto"), ("background", "none"), ("place-items", "start")]))
        .nest("& [data-feature-title]", pairs(&[("margin", "0"), ("font-family", "var(--font-heading, inherit)"), ("font-size", fs!(17)), ("font-weight", "var(--font-weight-semibold, 600)"), ("line-height", "1.3")]))
        .nest("& [data-feature-description]", pairs(&[("margin", "0"), ("color", MUTED), ("font-size", fs!(15)), ("line-height", "1.6"), ("text-wrap", "pretty")]))
        .nest("&:is(a):hover [data-feature-title]", pairs(&[("text-decoration", "underline"), ("text-underline-offset", "3px")]))
        .nest("& > [data-feature-more]:empty", pairs(&[("display", "none")]))
});

const FEATURE_PROPS: &[PropDef] = &[
    PropDef::new("title", PropKind::Any, "What it is").required(),
    PropDef::new("description", PropKind::Any, "A sentence or two on it"),
    PropDef::new("icon", PropKind::Any, "An icon name (with the icon kit) or a character, in a tinted square"),
    PropDef::new("iconStyle", PropKind::Enum(&["tinted", "plain"]), "The icon in a tinted square (default) or alone"),
    PropDef::new("href", PropKind::Any, "The whole feature is a link"),
    PropDef::new("level", PropKind::Number, "The title's heading level (default 3)"),
];

pub struct Feature;

impl Component for Feature {
    fn name(&self) -> &'static str {
        "ui-feature"
    }

    fn info(&self) -> ComponentInfo {
        ComponentInfo { doc: "One thing something does or has: an icon, a title and a line or two; children follow (a link, a picture).", props: FEATURE_PROPS, parts: &["icon", "title", "description"], children: true, open_props: false }
    }

    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        let mut el = cx.element(if node.prop("href").is_some() { "a" } else { "div" }, node);
        el.base_style_ref(&FEATURE).attr("data-icon-style", lit(cx.prop_string(node, "iconStyle").unwrap_or_else(|| "tinted".into()).as_str()));
        if let Some(h) = node.prop("href") {
            el.attr("href", h.clone());
        }
        let tag = el.tag().to_string();
        cx.open(&el, node)?;
        if let Some(i) = node.prop("icon") {
            let mut s = cx.part("span", node, "icon");
            s.attr("data-feature-icon", lit("")).attr("aria-hidden", "true");
            cx.open(&s, node)?;
            icon(cx, node, i, 20)?;
            cx.close("span");
        }
        let level = widget::number(cx, node, "level").unwrap_or(3.0).clamp(1.0, 6.0) as u8;
        let title = node.prop("title").cloned().unwrap_or_else(|| lit(""));
        text(cx, node, &format!("h{level}"), "title", "data-feature-title", &title)?;
        if let Some(d) = node.prop("description") {
            text(cx, node, "p", "description", "data-feature-description", d)?;
        }
        if !node.children.is_empty() {
            let mut more = Element::new("div");
            more.attr("data-feature-more", lit(""));
            cx.open(&more, node)?;
            cx.children(node)?;
            cx.close("div");
        }
        cx.close(&tag);
        Ok(())
    }
}

// ------------------------------------------------------------------------ bento

static BENTO: LazyLock<StyleBlock> = LazyLock::new(|| {
    pairs(&[
        ("display", "grid"),
        ("gap", gap!(16)),
        ("grid-template-columns", "repeat(var(--bento-columns, 3), minmax(0, 1fr))"),
        ("grid-auto-rows", "minmax(var(--bento-row, 200px), auto)"),
        ("grid-auto-flow", "dense"),
    ])
    // One column on a narrow screen, every tile its own height.
    .nest("@media (max-width: 720px)", pairs(&[("grid-template-columns", "minmax(0, 1fr)")]).nest("& > *, & > [data-i-list] > *", pairs(&[("grid-column", "auto !important"), ("grid-row", "auto !important")])))
});

const BENTO_PROPS: &[PropDef] = &[
    PropDef::new("columns", PropKind::Number, "Columns on a wide screen, 2 to 6 (default 3); one on a phone"),
    PropDef::new("rowHeight", PropKind::Any, "The shortest a row is (default 200)"),
];

pub struct Bento;

impl Component for Bento {
    fn name(&self) -> &'static str {
        "ui-bento"
    }

    fn info(&self) -> ComponentInfo {
        ComponentInfo { doc: "A grid of tiles of different sizes (`ui-bento-item` with `colSpan` and `rowSpan`), packed with no gaps; one column on a phone.", props: BENTO_PROPS, parts: &[], children: true, open_props: false }
    }

    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        let mut vars = StyleBlock::new();
        if let Some(c) = widget::number(cx, node, "columns") {
            if !(2.0..=6.0).contains(&c) || c.fract() != 0.0 {
                return Err(RenderError::new(node, "`columns` is 2 to 6"));
            }
            vars = vars.set("--bento-columns", (c as u8).to_string().as_str());
        }
        if let Some(v) = node.prop("rowHeight")
            && let Some(v) = cx.style_value(node, "height", v)?
        {
            vars.push("--bento-row", v);
        }
        let mut el = cx.element("div", node);
        el.base_style_ref(&BENTO).base_style(vars);
        cx.open(&el, node)?;
        cx.children(node)?;
        cx.close("div");
        Ok(())
    }
}

static BENTO_ITEM: LazyLock<StyleBlock> = LazyLock::new(|| {
    pairs(&[
        ("position", "relative"),
        ("display", "flex"),
        ("flex-direction", "column"),
        ("gap", gap!(8)),
        ("min-width", "0"),
        ("padding", pad!(24)),
        ("overflow", "hidden"),
        ("isolation", "isolate"),
        ("border", "var(--border-width, 1px) solid var(--color-border)"),
        ("border-radius", "var(--radius-card, var(--radius-lg))"),
        ("background", BG_CARD),
        ("color", TEXT),
        ("text-decoration", "none"),
        ("grid-column", "span var(--bento-col, 1)"),
        ("grid-row", "span var(--bento-row-span, 1)"),
    ])
    .nest("&[data-tone=primary]", pairs(&[("background", "var(--gradient-primary, var(--color-primary))"), ("border-color", "transparent"), ("color", "var(--color-on-primary)"), ("--color-text", "var(--color-on-primary)"), ("--color-muted", "color-mix(in srgb, var(--color-on-primary) 75%, transparent)")]))
    .nest("&[data-tone=muted]", pairs(&[("background", SUBTLE), ("border-color", "transparent")]))
    .nest("&[data-tone=dark]", pairs(&[("background", "#0b0b0f"), ("border-color", "transparent"), ("color", "#fafafa"), ("--color-text", "#fafafa"), ("--color-muted", "rgb(250 250 250 / 0.7)")]))
    // A picture fills the tile, under its words, darkened at the foot.
    .nest("& > [data-bento-image]", pairs(&[("position", "absolute"), ("inset", "0"), ("z-index", "-1"), ("width", "100%"), ("height", "100%"), ("object-fit", "cover")]))
    .nest(
        "&[data-has-image]",
        pairs(&[("justify-content", "flex-end"), ("color", "#fff"), ("--color-text", "#fff"), ("--color-muted", "rgb(255 255 255 / 0.8)"), ("border-color", "transparent")]),
    )
    .nest("&[data-has-image]::after", pairs(&[("content", "\"\""), ("position", "absolute"), ("inset", "0"), ("z-index", "-1"), ("background", "linear-gradient(to top, rgb(0 0 0 / 0.65), rgb(0 0 0 / 0) 60%)")]))
    .nest("& [data-bento-eyebrow]", pairs(&[("margin", "0"), ("font-size", fs!(12)), ("letter-spacing", "0.08em"), ("text-transform", "uppercase"), ("color", MUTED)]))
    .nest("& [data-bento-title]", pairs(&[("margin", "0"), ("font-family", "var(--font-heading, inherit)"), ("font-size", fs!(20)), ("font-weight", "var(--font-weight-semibold, 600)"), ("line-height", "1.2"), ("letter-spacing", "-0.01em")]))
    .nest("& [data-bento-description]", pairs(&[("margin", "0"), ("color", MUTED), ("font-size", fs!(14)), ("line-height", "1.55")]))
    .nest("& > [data-bento-body]", pairs(&[("flex", "1"), ("min-height", "0"), ("display", "flex"), ("flex-direction", "column"), ("gap", gap!(8))]))
    .nest("& > [data-bento-body]:empty", pairs(&[("display", "none")]))
    .nest("&:is(a)", pairs(&[("transition", concat!("transform ", spring!(snappy), ", box-shadow 200ms ease"))]))
    .nest("&:is(a):hover", pairs(&[("transform", "translateY(-2px)"), ("box-shadow", "var(--elevation-card-raised, 0 8px 24px -6px rgb(0 0 0 / 0.14))")]))
});

const BENTO_ITEM_PROPS: &[PropDef] = &[
    PropDef::new("colSpan", PropKind::Number, "Columns it takes (default 1)"),
    PropDef::new("rowSpan", PropKind::Number, "Rows it takes (default 1)"),
    PropDef::new("eyebrow", PropKind::Any, "A small line over the title"),
    PropDef::new("title", PropKind::Any, "Its title"),
    PropDef::new("description", PropKind::Any, "A line or two under it"),
    PropDef::new("image", PropKind::Any, "A picture's address, filling the tile behind its words"),
    PropDef::new("imageAlt", PropKind::Any, "What the picture shows (default: decorative)"),
    PropDef::new("tone", PropKind::Enum(&["default", "muted", "primary", "dark"]), "Its background (default the card's)"),
    PropDef::new("href", PropKind::Any, "The whole tile is a link"),
];

pub struct BentoItem;

impl Component for BentoItem {
    fn name(&self) -> &'static str {
        "ui-bento-item"
    }

    fn info(&self) -> ComponentInfo {
        ComponentInfo { doc: "A tile in a `ui-bento`: its size in columns and rows, words, a picture behind them or a tone; children go above the words (a chart, a stat, a picture).", props: BENTO_ITEM_PROPS, parts: &["body", "title", "description"], children: true, open_props: false }
    }

    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        let mut vars = StyleBlock::new();
        for (prop, var) in [("colSpan", "--bento-col"), ("rowSpan", "--bento-row-span")] {
            if let Some(n) = widget::number(cx, node, prop) {
                if !(1.0..=6.0).contains(&n) || n.fract() != 0.0 {
                    return Err(RenderError::new(node, format!("`{prop}` is 1 to 6")));
                }
                vars = vars.set(var, (n as u8).to_string().as_str());
            }
        }
        let mut el = cx.element(if node.prop("href").is_some() { "a" } else { "article" }, node);
        el.base_style_ref(&BENTO_ITEM).base_style(vars);
        if let Some(h) = node.prop("href") {
            el.attr("href", h.clone());
        }
        if let Some(t) = cx.prop_string(node, "tone") {
            el.attr("data-tone", lit(t.as_str()));
        }
        if node.prop("image").is_some() {
            el.attr("data-has-image", lit(""));
        }
        let tag = el.tag().to_string();
        cx.open(&el, node)?;
        if let Some(src) = node.prop("image") {
            let mut img = Element::new("img");
            img.attr("data-bento-image", lit("")).attr("src", src.clone()).attr("alt", node.prop("imageAlt").cloned().unwrap_or_else(|| lit(""))).attr("loading", "lazy");
            cx.open(&img, node)?;
        }
        let mut body = cx.part("div", node, "body");
        body.attr("data-bento-body", lit(""));
        cx.open(&body, node)?;
        cx.children(node)?;
        cx.close("div");
        if let Some(e) = node.prop("eyebrow") {
            text(cx, node, "p", "eyebrow", "data-bento-eyebrow", e)?;
        }
        if let Some(t) = node.prop("title") {
            text(cx, node, "h3", "title", "data-bento-title", t)?;
        }
        if let Some(d) = node.prop("description") {
            text(cx, node, "p", "description", "data-bento-description", d)?;
        }
        cx.close(&tag);
        Ok(())
    }
}

// ------------------------------------------------------------------------ testimonial

static TESTIMONIAL: LazyLock<StyleBlock> = LazyLock::new(|| {
    pairs(&[("display", "flex"), ("flex-direction", "column"), ("gap", gap!(20)), ("margin", "0"), ("min-width", "0"), ("color", TEXT)])
        .nest("&[data-variant=card]", pairs(&[("padding", pad!(24)), ("border", "var(--border-width, 1px) solid var(--color-border)"), ("border-radius", "var(--radius-card, var(--radius-lg))"), ("background", BG_CARD)]))
        .nest("& blockquote", pairs(&[("margin", "0"), ("font-size", fs!(16)), ("line-height", "1.6"), ("text-wrap", "pretty")]))
        .nest(
            "&[data-variant=large] blockquote",
            pairs(&[("font-family", "var(--font-heading, inherit)"), ("font-size", "clamp(22px, 3vw, 34px)"), ("line-height", "1.3"), ("letter-spacing", "-0.015em")]),
        )
        .nest("&[data-variant=large]", pairs(&[("gap", gap!(28))]))
        .nest("& [data-quote-stars]", pairs(&[("color", "var(--color-warning, #f59e0b)"), ("letter-spacing", "2px"), ("font-size", fs!(15))]))
        .nest("& figcaption", pairs(&[("display", "flex"), ("align-items", "center"), ("gap", gap!(12))]))
        .nest("& figcaption img, & figcaption [data-quote-initials]", pairs(&[("flex", "none"), ("width", sp!(40)), ("height", sp!(40)), ("border-radius", "50%"), ("object-fit", "cover")]))
        .nest(
            "& [data-quote-initials]",
            pairs(&[("display", "grid"), ("place-items", "center"), ("background", SUBTLE), ("color", MUTED), ("font-size", fs!(14)), ("font-weight", "var(--font-weight-medium, 500)")]),
        )
        .nest("& [data-quote-author]", pairs(&[("display", "block"), ("font-weight", "var(--font-weight-semibold, 600)"), ("font-size", fs!(14)), ("font-style", "normal")]))
        .nest("& [data-quote-role]", pairs(&[("display", "block"), ("color", MUTED), ("font-size", fs!(13))]))
});

const TESTIMONIAL_PROPS: &[PropDef] = &[
    PropDef::new("quote", PropKind::Any, "What they said").required(),
    PropDef::new("author", PropKind::Any, "Who said it").required(),
    PropDef::new("role", PropKind::Any, "Their role, company or place"),
    PropDef::new("avatar", PropKind::Any, "A picture of them; their initials otherwise"),
    PropDef::new("rating", PropKind::Number, "Stars out of 5"),
    PropDef::new("variant", PropKind::Enum(&["card", "plain", "large"]), "In a card (default), plain, or large in the heading font, for one quote on its own"),
];

pub struct Testimonial;

impl Component for Testimonial {
    fn name(&self) -> &'static str {
        "ui-testimonial"
    }

    fn info(&self) -> ComponentInfo {
        ComponentInfo { doc: "A quote from a customer or reviewer, with who said it, their picture or initials, and stars; in a card, plain, or large on its own.", props: TESTIMONIAL_PROPS, parts: &["quote", "author"], children: false, open_props: false }
    }

    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        let mut el = cx.element("figure", node);
        el.base_style_ref(&TESTIMONIAL).attr("data-variant", lit(cx.prop_string(node, "variant").unwrap_or_else(|| "card".into()).as_str()));
        cx.open(&el, node)?;
        if let Some(r) = widget::number(cx, node, "rating") {
            if !(0.0..=5.0).contains(&r) {
                return Err(RenderError::new(node, "`rating` is 0 to 5"));
            }
            let n = r.round() as usize;
            let mut s = Element::new("div");
            s.attr("data-quote-stars", lit("")).attr("role", "img").attr("aria-label", cx.label_with("{rating} out of 5", &[("rating", &r.to_string())])).text(lit(format!("{}{}", "★".repeat(n), "☆".repeat(5 - n))));
            cx.open(&s, node)?;
            cx.close("div");
        }
        let quote = node.prop("quote").cloned().unwrap_or_else(|| lit(""));
        let mut q = cx.part("blockquote", node, "quote");
        q.text(quote);
        cx.open(&q, node)?;
        cx.close("blockquote");
        let mut cap = cx.part("figcaption", node, "author");
        cap.attr("data-quote-by", lit(""));
        cx.open(&cap, node)?;
        match node.prop("avatar") {
            Some(src) => {
                let mut img = Element::new("img");
                img.attr("src", src.clone()).attr("alt", "").attr("loading", "lazy");
                cx.open(&img, node)?;
            }
            None => {
                let author = cx.prop_string(node, "author").unwrap_or_default();
                let initials: String = author.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect::<String>().to_uppercase();
                let mut i = Element::new("span");
                i.attr("data-quote-initials", lit("")).attr("aria-hidden", "true").text(lit(initials));
                cx.open(&i, node)?;
                cx.close("span");
            }
        }
        let wrap = Element::new("span");
        cx.open(&wrap, node)?;
        let mut a = Element::new("cite");
        a.attr("data-quote-author", lit("")).text(node.prop("author").cloned().unwrap_or_else(|| lit("")));
        cx.open(&a, node)?;
        cx.close("cite");
        if let Some(r) = node.prop("role") {
            let mut s = Element::new("span");
            s.attr("data-quote-role", lit("")).text(r.clone());
            cx.open(&s, node)?;
            cx.close("span");
        }
        cx.close("span");
        cx.close("figcaption");
        cx.close("figure");
        Ok(())
    }
}

// ------------------------------------------------------------------------ logo cloud

static LOGOS: LazyLock<StyleBlock> = LazyLock::new(|| {
    pairs(&[("display", "flex"), ("flex-direction", "column"), ("gap", gap!(20)), ("min-width", "0")])
        .nest("& > [data-logos-title]", pairs(&[("margin", "0"), ("text-align", "center"), ("color", MUTED), ("font-size", fs!(14))]))
        .nest("& [data-logos-row]", pairs(&[("display", "flex"), ("flex-wrap", "wrap"), ("justify-content", "center"), ("align-items", "center"), ("gap", "clamp(24px, 5vw, 56px)")]))
        .nest(
            "& [data-logo]",
            pairs(&[("display", "inline-flex"), ("align-items", "center"), ("color", MUTED), ("text-decoration", "none"), ("font-weight", "var(--font-weight-semibold, 600)"), ("font-size", fs!(18)), ("letter-spacing", "-0.01em"), ("white-space", "nowrap")]),
        )
        .nest("& [data-logo] img", pairs(&[("display", "block"), ("height", "var(--logo-height, 28px)"), ("width", "auto"), ("max-width", "160px"), ("object-fit", "contain")]))
        .nest("&[data-grayscale] [data-logo] img", pairs(&[("filter", "grayscale(1)"), ("opacity", "0.7"), ("transition", "filter 200ms ease, opacity 200ms ease")]))
        .nest("&[data-grayscale] a[data-logo]:hover img", pairs(&[("filter", "none"), ("opacity", "1")]))
        .nest("& a[data-logo]:hover", pairs(&[("color", TEXT)]))
});

const LOGOS_PROPS: &[PropDef] = &[
    PropDef::new("title", PropKind::Any, "A line over them, e.g. `Trusted by teams at`"),
    PropDef::new("items", PropKind::Any, "The logos, as `{ name, src, href }`: a picture of each (`src`) or its name in text; read when the page is rendered").required(),
    PropDef::new("grayscale", PropKind::Bool, "Grey until hovered (default true)"),
    PropDef::new("height", PropKind::Any, "Each logo's height (default 28)"),
    PropDef::new("marquee", PropKind::Bool, "Scroll by in a loop instead of wrapping (default false), as `ui-marquee`"),
];

pub struct LogoCloud;

impl Component for LogoCloud {
    fn name(&self) -> &'static str {
        "ui-logo-cloud"
    }

    fn info(&self) -> ComponentInfo {
        ComponentInfo { doc: "A row of customers', partners' or press logos, grey until hovered, wrapping or scrolling by in a loop.", props: LOGOS_PROPS, parts: &["title"], children: false, open_props: false }
    }

    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        let items = rows(cx, node, "items")?;
        let mut vars = StyleBlock::new();
        if let Some(v) = node.prop("height")
            && let Some(v) = cx.style_value(node, "height", v)?
        {
            vars.push("--logo-height", v);
        }
        let marquee = widget::flag(cx, node, "marquee", false);
        let mut el = cx.element("section", node);
        el.base_style_ref(&LOGOS).base_style(vars);
        if widget::flag(cx, node, "grayscale", true) {
            el.attr("data-grayscale", lit(""));
        }
        if let Some(t) = node.prop("title") {
            el.attr("aria-label", t.clone());
        }
        cx.open(&el, node)?;
        if let Some(t) = node.prop("title") {
            text(cx, node, "p", "title", "data-logos-title", t)?;
        }
        let mut row = Element::new("div");
        row.attr("data-logos-row", lit(""));
        if marquee {
            cx.global_js("ui-motion", motion::SCRIPT);
            row.base_style_ref(&motion::MARQUEE).attr("data-direction", "left").attr("data-pause-on-hover", lit("")).attr("data-fade", lit("")).behavior("ui-marquee", json!({ "speed": 40 }));
        }
        cx.open(&row, node)?;
        if marquee {
            let mut track = Element::new("div");
            track.attr("data-marquee-track", lit(""));
            cx.open(&track, node)?;
        }
        for m in &items {
            let name = field(m, "name").ok_or_else(|| RenderError::new(node, "each logo needs a `name`"))?;
            let href = field(m, "href");
            let mut a = Element::new(if href.is_some() { "a" } else { "span" });
            a.attr("data-logo", lit(""));
            if let Some(h) = href {
                a.attr("href", lit(h));
            }
            match field(m, "src") {
                Some(src) => {
                    cx.open(&a, node)?;
                    let mut img = Element::new("img");
                    img.attr("src", lit(src)).attr("alt", lit(name)).attr("loading", "lazy");
                    cx.open(&img, node)?;
                }
                None => {
                    a.text(lit(name));
                    cx.open(&a, node)?;
                }
            }
            cx.close(a.tag());
        }
        if marquee {
            cx.close("div");
        }
        cx.close("div");
        cx.close("section");
        Ok(())
    }
}

// ------------------------------------------------------------------------ site header

static HEADER: LazyLock<StyleBlock> = LazyLock::new(|| {
    pairs(&[
        ("position", "relative"),
        ("z-index", "30"),
        ("display", "flex"),
        ("align-items", "center"),
        ("gap", gap!(24)),
        ("min-height", sp!(64)),
        ("padding-inline", "var(--site-gutter, clamp(16px, 4vw, 40px))"),
        ("background", BG_PAGE),
        ("color", TEXT),
        ("border-bottom", "var(--border-width, 1px) solid transparent"),
        ("transition", "background-color 200ms ease, border-color 200ms ease, color 200ms ease, backdrop-filter 200ms ease"),
    ])
    .nest("&[data-sticky]", pairs(&[("position", "sticky"), ("top", "0")]))
    .nest("&[data-scrolled]", pairs(&[("border-bottom-color", BORDER), ("background", "color-mix(in srgb, var(--color-background, var(--color-surface)) 85%, transparent)"), ("backdrop-filter", "saturate(1.4) blur(12px)")]))
    // Over a hero: no background, light text, until the page scrolls.
    .nest("&[data-transparent]", pairs(&[("margin-bottom", "calc(-1 * max(var(--header-height, 64px), 64px))")]))
    .nest(
        "&[data-transparent]:not([data-scrolled])",
        // Outline and ghost buttons in it go clear too, with a light edge.
        pairs(&[
            ("background", "transparent"),
            ("color", "var(--header-on, #fff)"),
            ("--color-text", "var(--header-on, #fff)"),
            ("--color-muted", "color-mix(in srgb, var(--header-on, #fff) 78%, transparent)"),
            ("--color-border", "color-mix(in srgb, var(--header-on, #fff) 45%, transparent)"),
            ("--color-background", "transparent"),
            ("--color-surface", "transparent"),
            ("--ui-bg", "transparent"),
            ("--color-accent", "color-mix(in srgb, var(--header-on, #fff) 14%, transparent)"),
        ]),
    )
    .nest("& [data-brand]", pairs(&[("display", "inline-flex"), ("align-items", "center"), ("gap", gap!(10)), ("color", "inherit"), ("text-decoration", "none"), ("font-family", "var(--font-heading, inherit)"), ("font-weight", "var(--font-weight-semibold, 600)"), ("font-size", fs!(18)), ("letter-spacing", "-0.01em"), ("white-space", "nowrap")]))
    .nest("& [data-brand] img", pairs(&[("display", "block"), ("height", "var(--logo-height, 28px)"), ("width", "auto")]))
    .nest("& [data-site-links]", pairs(&[("display", "flex"), ("align-items", "center"), ("gap", gap!(4)), ("margin-inline-start", "var(--links-start, 8px)")]))
    .nest("&[data-links=center] [data-site-links]", pairs(&[("margin-inline", "auto")]))
    .nest(
        "& [data-site-link]",
        pairs(&[("padding", pad!(8, 12)), ("border-radius", "var(--radius-md)"), ("color", MUTED), ("text-decoration", "none"), ("font-size", fs!(14)), ("font-weight", "var(--font-weight-medium, 500)"), ("transition", "color 150ms ease, background-color 150ms ease")]),
    )
    .nest("& [data-site-link]:is(:hover, [aria-current])", pairs(&[("color", TEXT)]))
    .nest("& [data-site-link]:focus-visible", pairs(&[("outline", "2px solid var(--color-ring, currentColor)"), ("outline-offset", "2px")]))
    .nest("& [data-site-actions]", pairs(&[("display", "flex"), ("align-items", "center"), ("gap", gap!(8)), ("margin-inline-start", "auto")]))
    .nest("&[data-links=center] [data-site-actions]", pairs(&[("margin-inline-start", "0")]))
    .nest(
        "& [data-menu-button]",
        pairs(&[("display", "none"), ("align-items", "center"), ("justify-content", "center"), ("width", ctl!(40)), ("height", ctl!(40)), ("margin-inline-start", "auto"), ("border", "0"), ("border-radius", "var(--radius-md)"), ("background", "transparent"), ("color", "inherit"), ("cursor", "pointer"), ("font", "inherit")]),
    )
    .nest("& [data-menu-button] svg", pairs(&[("width", "20px"), ("height", "20px")]))
    .nest(
        "& [data-site-menu]",
        pairs(&[
            ("position", "fixed"),
            ("inset", "var(--header-height, 64px) 0 auto 0"),
            ("margin", "0"),
            ("width", "auto"),
            ("max-height", "calc(100dvh - var(--header-height, 64px))"),
            ("overflow", "auto"),
            ("padding", pad!(12, 16, 20)),
            ("border", "0"),
            ("border-bottom", "var(--border-width, 1px) solid var(--color-border)"),
            ("background", BG_PAGE),
            ("color", "var(--color-text)"),
            ("box-shadow", "var(--elevation-popover, 0 6px 18px rgb(0 0 0 / 0.12))"),
        ]),
    )
    .nest("& [data-site-menu]:popover-open", pairs(&[("display", "flex"), ("flex-direction", "column"), ("gap", gap!(4))]))
    .nest("& [data-site-menu] [data-site-link]", pairs(&[("padding", pad!(12, 8)), ("font-size", fs!(16)), ("color", "var(--color-text)")]))
    .nest("& [data-site-menu] [data-site-menu-actions]", pairs(&[("display", "flex"), ("flex-wrap", "wrap"), ("gap", gap!(8)), ("padding-top", sp!(12))]))
    // Narrow: the links and actions move into the menu.
    .nest(
        "@media (max-width: 767px)",
        pairs(&[]).nest("& > [data-site-links], & > [data-site-actions]", pairs(&[("display", "none")])).nest("& [data-menu-button]", pairs(&[("display", "inline-flex")])),
    )
});

const HEADER_PROPS: &[PropDef] = &[
    PropDef::new("brand", PropKind::Any, "The site's name"),
    PropDef::new("logo", PropKind::Any, "A picture of its logo, before the name (or in its place, with `brand` as its alt text)"),
    PropDef::new("logoOnly", PropKind::Bool, "Show the logo without the name (default false)"),
    PropDef::new("href", PropKind::Any, "Where the brand links (default `/`)"),
    PropDef::new("links", PropKind::Any, "The site's pages, as `{ label, href, current }`; read when the page is rendered"),
    PropDef::new("align", PropKind::Enum(&["start", "center"]), "The links after the brand (default) or in the middle"),
    PropDef::new("sticky", PropKind::Bool, "Stays at the top as the page scrolls (default true), turning translucent with a line under it once it has"),
    PropDef::new("transparent", PropKind::Bool, "Over the top of what follows (a hero with a picture), clear with light text until the page scrolls (default false)"),
    PropDef::new("label", PropKind::Any, "Names its navigation for screen readers (default `Main`)"),
];

pub struct SiteHeader;

impl Component for SiteHeader {
    fn name(&self) -> &'static str {
        "ui-site-header"
    }

    fn info(&self) -> ComponentInfo {
        ComponentInfo {
            doc: "A site's header: its brand, its pages and actions (children: buttons), sticky and translucent once the page scrolls, optionally clear over a hero; on a phone the links and actions open from a menu button.",
            props: HEADER_PROPS,
            parts: &["brand", "links", "actions", "menu"],
            children: true,
            open_props: false,
        }
    }

    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        let links = rows(cx, node, "links")?;
        cx.global_js("ui-landing", SCRIPT);
        let id = instance_id(cx, node, "site-header");
        let menu = id_with(&id, "-menu");
        let mut el = cx.element("header", node);
        el.base_style_ref(&HEADER).attr("data-links", lit(cx.prop_string(node, "align").unwrap_or_else(|| "start".into()).as_str())).behavior("ui-site-header", json!({}));
        if widget::flag(cx, node, "sticky", true) {
            el.attr("data-sticky", lit(""));
        }
        if widget::flag(cx, node, "transparent", false) {
            el.attr("data-transparent", lit(""));
        }
        cx.open(&el, node)?;
        let mut brand = cx.part("a", node, "brand");
        brand.attr("data-brand", lit("")).attr("href", node.prop("href").cloned().unwrap_or_else(|| lit("/")));
        // The name is the link's text; with the logo alone, the logo's alt text.
        let logo_only = widget::flag(cx, node, "logoOnly", false);
        cx.open(&brand, node)?;
        if let Some(src) = node.prop("logo") {
            let mut img = Element::new("img");
            img.attr("src", src.clone()).attr("alt", if logo_only { node.prop("brand").cloned().unwrap_or_else(|| lit("")) } else { lit("") });
            cx.open(&img, node)?;
        }
        if !logo_only && let Some(b) = node.prop("brand") {
            let mut s = Element::new("span");
            s.text(b.clone());
            cx.open(&s, node)?;
            cx.close("span");
        }
        cx.close("a");
        let label = node.prop("label").cloned().unwrap_or_else(|| lit(cx.label("Main")));
        let mut nav = cx.part("nav", node, "links");
        nav.attr("data-site-links", lit("")).attr("aria-label", label.clone());
        cx.open(&nav, node)?;
        for m in &links {
            link(cx, node, m, "data-site-link")?;
        }
        cx.close("nav");
        let mut actions = cx.part("div", node, "actions");
        actions.attr("data-site-actions", lit(""));
        cx.open(&actions, node)?;
        cx.children(node)?;
        cx.close("div");
        // A phone's menu: the links, and the actions again.
        let mut b = Element::new("button");
        b.attr("type", "button")
            .attr("data-menu-button", lit(""))
            .attr("popovertarget", menu.clone())
            .attr("aria-expanded", "false")
            .attr("aria-label", cx.label("Menu"));
        cx.open(&b, node)?;
        cx.markup(r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M4 7h16M4 12h16M4 17h16"/></svg>"#);
        cx.close("button");
        let mut pop = cx.part("nav", node, "menu");
        pop.attr("id", menu).attr("popover", "auto").attr("data-site-menu", lit("")).attr("aria-label", label);
        cx.open(&pop, node)?;
        for m in &links {
            link(cx, node, m, "data-site-link")?;
        }
        if !node.children.is_empty() {
            let mut a = Element::new("div");
            a.attr("data-site-menu-actions", lit(""));
            cx.open(&a, node)?;
            cx.children(node)?;
            cx.close("div");
        }
        cx.close("nav");
        cx.close("header");
        Ok(())
    }
}

// ------------------------------------------------------------------------ site footer

static FOOTER: LazyLock<StyleBlock> = LazyLock::new(|| {
    pairs(&[
        ("display", "flex"),
        ("flex-direction", "column"),
        ("gap", gap!(40)),
        ("padding", "clamp(40px, 6vw, 72px) var(--site-gutter, clamp(16px, 4vw, 40px)) 28px"),
        ("border-top", "var(--border-width, 1px) solid var(--color-border)"),
        ("color", TEXT),
        ("font-size", fs!(14)),
    ])
    .nest("&[data-tone=muted]", pairs(&[("background", SUBTLE), ("border-top-color", "transparent")]))
    .nest("& [data-footer-top]", pairs(&[("display", "grid"), ("gap", gap!(32)), ("grid-template-columns", "minmax(200px, 1.4fr) repeat(auto-fit, minmax(140px, 1fr))")]))
    .nest("& [data-footer-brand]", pairs(&[("display", "flex"), ("flex-direction", "column"), ("gap", gap!(10)), ("max-width", "36ch")]))
    .nest("& [data-footer-name]", pairs(&[("font-family", "var(--font-heading, inherit)"), ("font-weight", "var(--font-weight-semibold, 600)"), ("font-size", fs!(18)), ("letter-spacing", "-0.01em")]))
    .nest("& [data-footer-description]", pairs(&[("margin", "0"), ("color", MUTED), ("line-height", "1.6")]))
    .nest("& [data-footer-column]", pairs(&[("display", "flex"), ("flex-direction", "column"), ("gap", gap!(10))]))
    .nest("& [data-footer-column] h2", pairs(&[("margin", "0 0 4px"), ("font-size", fs!(13)), ("font-weight", "var(--font-weight-semibold, 600)")]))
    .nest("& [data-footer-link]", pairs(&[("color", MUTED), ("text-decoration", "none")]))
    .nest("& [data-footer-link]:hover", pairs(&[("color", TEXT), ("text-decoration", "underline"), ("text-underline-offset", "3px")]))
    .nest(
        "& [data-footer-bottom]",
        pairs(&[("display", "flex"), ("flex-wrap", "wrap"), ("align-items", "center"), ("justify-content", "space-between"), ("gap", gap!(16)), ("padding-top", sp!(20)), ("border-top", "var(--border-width, 1px) solid var(--color-border)"), ("color", MUTED), ("font-size", fs!(13))]),
    )
    .nest("& [data-footer-extra]", pairs(&[("display", "flex"), ("flex-wrap", "wrap"), ("align-items", "center"), ("gap", gap!(12))]))
    .nest("& [data-footer-extra]:empty", pairs(&[("display", "none")]))
});

const FOOTER_PROPS: &[PropDef] = &[
    PropDef::new("brand", PropKind::Any, "The site's name"),
    PropDef::new("description", PropKind::Any, "A line on what it is"),
    PropDef::new("columns", PropKind::Any, "Columns of links, as `{ title, links: [{ label, href }] }`; read when the page is rendered"),
    PropDef::new("note", PropKind::Any, "The small print at the foot, e.g. `© 2026 Northwind`"),
    PropDef::new("tone", PropKind::Enum(&["default", "muted"]), "Its background: the page's (default), or a step off it"),
];

pub struct SiteFooter;

impl Component for SiteFooter {
    fn name(&self) -> &'static str {
        "ui-site-footer"
    }

    fn info(&self) -> ComponentInfo {
        ComponentInfo {
            doc: "A site's footer: its name and a line on it, columns of links, and the small print, with children beside it (social links, a language picker, a theme toggle).",
            props: FOOTER_PROPS,
            parts: &["brand", "columns", "bottom"],
            children: true,
            open_props: false,
        }
    }

    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        let columns = rows(cx, node, "columns")?;
        let mut el = cx.element("footer", node);
        el.base_style_ref(&FOOTER);
        if let Some(t) = cx.prop_string(node, "tone") {
            el.attr("data-tone", lit(t.as_str()));
        }
        cx.open(&el, node)?;
        let mut top = Element::new("div");
        top.attr("data-footer-top", lit(""));
        cx.open(&top, node)?;
        let mut brand = cx.part("div", node, "brand");
        brand.attr("data-footer-brand", lit(""));
        cx.open(&brand, node)?;
        if let Some(b) = node.prop("brand") {
            let mut s = Element::new("span");
            s.attr("data-footer-name", lit("")).text(b.clone());
            cx.open(&s, node)?;
            cx.close("span");
        }
        if let Some(d) = node.prop("description") {
            let mut p = Element::new("p");
            p.attr("data-footer-description", lit("")).text(d.clone());
            cx.open(&p, node)?;
            cx.close("p");
        }
        cx.close("div");
        for col in &columns {
            let mut nav = cx.part("nav", node, "columns");
            nav.attr("data-footer-column", lit(""));
            let title = field(col, "title");
            if let Some(t) = &title {
                nav.attr("aria-label", lit(t.as_str()));
            }
            cx.open(&nav, node)?;
            if let Some(t) = title {
                let mut h = Element::new("h2");
                h.text(lit(t));
                cx.open(&h, node)?;
                cx.close("h2");
            }
            let links = match col.get("links") {
                Some(Json::Array(a)) => a.clone(),
                None | Some(Json::Null) => vec![],
                _ => return Err(RenderError::new(node, "a column's `links` is a list of `{ label, href }`")),
            };
            for l in links {
                let Json::Object(m) = l else { return Err(RenderError::new(node, "a column's `links` is a list of `{ label, href }`")) };
                link(cx, node, &m, "data-footer-link")?;
            }
            cx.close("nav");
        }
        cx.close("div");
        let mut bottom = cx.part("div", node, "bottom");
        bottom.attr("data-footer-bottom", lit(""));
        cx.open(&bottom, node)?;
        let mut note = Element::new("span");
        note.text(node.prop("note").cloned().unwrap_or_else(|| lit("")));
        cx.open(&note, node)?;
        cx.close("span");
        let mut extra = Element::new("div");
        extra.attr("data-footer-extra", lit(""));
        cx.open(&extra, node)?;
        cx.children(node)?;
        cx.close("div");
        cx.close("div");
        cx.close("footer");
        Ok(())
    }
}
