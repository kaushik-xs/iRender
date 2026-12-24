//! How a form is laid out: `ui-form`'s `columns`, `ui-form-section` (a titled group of
//! fields with columns of its own, its title above them or beside them) and the `span` of
//! what's in them. They nest, so a form of two columns can hold a section of three. The
//! columns fall to two and then one as the space they're in narrows (container queries,
//! so a form in a drawer stacks too). A `collapsible` section folds under its heading
//! (a native `<details>`), saying while folded how many of its fields need fixing; the
//! form opens it to go to a field inside.

use crate::{DESTRUCTIVE, MUTED, TEXT, id_with, instance_id, lit};
use irender_core::{ComponentInfo, Node, PropDef, PropKind, StyleBlock, expr};
use irender_html::{Component, Element, RenderCx, RenderError};
use serde_json::Value as Json;
use std::sync::LazyLock;

/// `bindOpen`: a folded section's open state, kept in step with its state key both ways.
pub(crate) const SECTION_SCRIPT: &str = r#"(window.__irenderBehaviors ||= {})["ui-form-section"] = (el, api) => {
  const d = el.querySelector(":scope > details[data-section-in]"), key = api.config.bindOpen;
  d.addEventListener("toggle", () => !!api.state[key] !== d.open && api.set(key, d.open));
  const update = () => { if (d.open !== !!api.state[key]) d.open = !!api.state[key]; };
  update();
  return { update };
};"#;

/// The columns of the grid a field is in, so its `span` can't go past them.
const COLUMNS: &str = "ui-form-columns";

pub struct FormSection;

const PROPS: &[PropDef] = &[
    PropDef::new("title", PropKind::Any, "Its heading"),
    PropDef::new("description", PropKind::Any, "Text under the heading"),
    PropDef::new("columns", PropKind::Number, "Columns for what's in it, 1–6 (default 1); two and then one as it narrows"),
    PropDef::new("layout", PropKind::Enum(&["stacked", "aside"]), "The heading above the fields (default), or `aside`: beside them (up to 240px wide) while there's room"),
    PropDef::new("span", PropKind::Any, "Columns it takes in the form or section it's in: a number or `full`"),
    PropDef::new("level", PropKind::Any, "Its heading's level, 2–6 (default 3)"),
    PropDef::new("collapsible", PropKind::Bool, "Folds under its heading, which opens and closes it (needs a `title`); the form opens it to go to a field inside"),
    PropDef::new("open", PropKind::Any, "With `collapsible`: starts open (default true)"),
    PropDef::new("bindOpen", PropKind::StateKey, "With `collapsible`, a state key that's true while it's open, both ways (it starts as the key says)"),
];

pub(crate) const COLUMNS_PROP: PropDef =
    PropDef::new("columns", PropKind::Number, "Lays what's in it out in columns, 1–6; two and then one as it narrows. Children take more with `span` (`ui-field`, `ui-form-section`) or `style: { grid-column: 1 / -1 }`");
pub(crate) const SPAN_PROP: PropDef = PropDef::new("span", PropKind::Any, "Columns it takes in a `ui-form` or `ui-form-section` with `columns`: a number or `full`");

fn pairs(p: &[(&str, &str)]) -> StyleBlock {
    StyleBlock::from_pairs(p)
}

/// A container whose one child is the grid, which asks the container how wide it is.
static GRID: LazyLock<StyleBlock> = LazyLock::new(|| {
    let mut s = pairs(&[("container-type", "inline-size"), ("min-width", "0")]).nest(
        "& > [data-form-grid]",
        pairs(&[("display", "grid"), ("grid-template-columns", "repeat(var(--form-cols, 1), minmax(0, 1fr))"), ("gap", gap!(16, 20)), ("align-items", "start")]),
    );
    for n in 2..=6 {
        s = s.nest(format!("& > [data-form-grid] > [data-span=\"{n}\"]"), pairs(&[("grid-column", &format!("span {n}"))]));
    }
    s.nest("& > [data-form-grid] > :is([data-span=full], [role=alert], [data-form-bar])", pairs(&[("grid-column", "1 / -1")]))
        .nest(
            "@container (max-width: 639.98px)",
            pairs(&[])
                .nest("& > [data-form-grid]:not([data-cols=\"1\"], [data-cols=\"2\"])", pairs(&[("grid-template-columns", "repeat(2, minmax(0, 1fr))")]))
                .nest("& > [data-form-grid] > [data-span]:not([data-span=\"2\"])", pairs(&[("grid-column", "1 / -1")])),
        )
        .nest(
            "@container (max-width: 399.98px)",
            pairs(&[]).nest("& > [data-form-grid][data-cols]", pairs(&[("grid-template-columns", "minmax(0, 1fr)")])).nest("& > [data-form-grid] > [data-span]", pairs(&[("grid-column", "1 / -1")])),
        )
});

static SECTION: LazyLock<StyleBlock> = LazyLock::new(|| {
    pairs(&[("container-type", "inline-size"), ("min-width", "0"), ("color", TEXT)])
        .nest("& > [data-section-in]", pairs(&[("display", "grid"), ("grid-template-columns", "minmax(0, 1fr)"), ("gap", gap!(16)), ("align-items", "start")]))
        .nest("& > [data-section-in] > [data-section-head]", pairs(&[("display", "grid"), ("gap", gap!(4))]))
        .nest("& > [data-section-in] > [data-section-head] > :first-child", pairs(&[("margin", "0"), ("font-size", fs!(16)), ("font-weight", "var(--font-weight-semibold, 600)"), ("line-height", "1.4")]))
        .nest("& > [data-section-in] > [data-section-head] > p", pairs(&[("margin", "0"), ("color", MUTED), ("font-size", fs!(14))]))
        // Folding: the heading is the `<summary>`, with a chevron that turns as it opens.
        .nest(
            "& > details > summary",
            pairs(&[("grid-template-columns", "minmax(0, 1fr) auto auto"), ("column-gap", gap!(12)), ("align-items", "center"), ("list-style", "none"), ("cursor", "pointer"), ("border-radius", "var(--radius-control, var(--radius-md))")]),
        )
        .nest("& > details > summary > *", pairs(&[("grid-column", "1")]))
        .nest(
            "& > details > summary > [data-section-count]",
            pairs(&[("grid-column", "2"), ("grid-row", "1 / span 2"), ("padding", pad!(2, 8)), ("border-radius", "999px"), ("background", "color-mix(in srgb, var(--color-destructive) 12%, transparent)"), ("color", DESTRUCTIVE), ("font-size", fs!(12)), ("font-weight", "var(--font-weight-medium, 500)"), ("white-space", "nowrap")]),
        )
        .nest("& > details:is([open], :not([data-wrong])) > summary > [data-section-count]", pairs(&[("display", "none")]))
        .nest("& > details > summary::-webkit-details-marker", pairs(&[("display", "none")]))
        .nest(
            "& > details > summary::after",
            pairs(&[("content", "'⌄'"), ("grid-column", "3"), ("grid-row", "1 / span 2"), ("color", MUTED), ("line-height", "1"), ("transition", concat!("transform ", spring!(snappy)))]),
        )
        .nest("& > details[open] > summary::after", pairs(&[("transform", "rotate(180deg)")]))
        .nest("& > details > summary:focus-visible", pairs(&[("outline", "2px solid var(--color-ring, var(--color-muted))"), ("outline-offset", "2px")]))
        .nest("@media (prefers-reduced-motion: reduce)", pairs(&[]).nest("& > details > summary::after", pairs(&[("transition", "none")])))
        .nest("@container (min-width: 640px)", pairs(&[]).nest("&[data-layout=aside] > [data-section-in]", pairs(&[("grid-template-columns", "minmax(0, 240px) minmax(0, 1fr)"), ("gap", gap!(16, 32))])))
});

/// `columns` of `node`, 1–6, if it has them.
fn columns(cx: &RenderCx<'_>, node: &Node) -> Option<u64> {
    crate::widget::number(cx, node, "columns").map(|c| c.round().clamp(1.0, 6.0) as u64)
}

/// The grid of `columns` holding what `f` renders; what's in it can `span` them.
pub(crate) fn grid(cx: &mut RenderCx<'_>, node: &Node, columns: u64, f: impl FnOnce(&mut RenderCx<'_>) -> Result<(), RenderError>) -> Result<(), RenderError> {
    let mut wrap = Element::new("div");
    wrap.attr("data-form-columns", true).base_style_ref(&GRID);
    cx.open(&wrap, node)?;
    let mut g = Element::new("div");
    g.attr("data-form-grid", true).attr("data-cols", columns.to_string()).base_style(StyleBlock::new().set("--form-cols", columns.to_string()));
    cx.open(&g, node)?;
    cx.with_context(COLUMNS, Some(lit(columns)), f)?;
    cx.close("div");
    cx.close("div");
    Ok(())
}

/// Grid `columns` for a `ui-form`, or its children as they are.
pub(crate) fn children(cx: &mut RenderCx<'_>, node: &Node) -> Result<(), RenderError> {
    match columns(cx, node) {
        Some(c) => grid(cx, node, c, |cx| cx.children(node)),
        None => cx.children(node),
    }
}

/// `data-span` for the columns `node` takes, no more than the grid it's in has.
pub(crate) fn span(cx: &RenderCx<'_>, node: &Node, el: &mut Element<'_>) -> Result<(), RenderError> {
    let Some(v) = cx.prop(node, "span").filter(|v| !v.is_null()) else { return Ok(()) };
    let n = match &v {
        Json::String(s) if s == "full" => u64::MAX,
        v if expr::to_num(v) >= 1.0 => expr::to_num(v).round() as u64,
        _ => return Err(RenderError::new(node, "`span` must be a number of columns or `full`")),
    };
    let cols = crate::context(cx, COLUMNS).map(|c| expr::to_num(&cx.eval(&c)) as u64).unwrap_or(6);
    match n {
        1 => {}
        n if n >= cols => {
            el.attr("data-span", "full");
        }
        n => {
            el.attr("data-span", n.to_string());
        }
    }
    Ok(())
}

impl Component for FormSection {
    fn name(&self) -> &'static str {
        "ui-form-section"
    }

    fn info(&self) -> ComponentInfo {
        ComponentInfo {
            doc: "A titled group of fields, with columns of its own. Sections go in a `ui-form` (which may have `columns` too, to put sections side by side) or in each other; \
                  children take more columns with `span`.",
            props: PROPS,
            parts: &[],
            children: true,
            open_props: false,
        }
    }

    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        let id = instance_id(cx, node, "section");
        let (title, description) = (node.prop("title"), node.prop("description"));
        let fold = cx.prop(node, "collapsible").is_some_and(|c| expr::truthy(&c));
        if fold && title.is_none() {
            return Err(RenderError::new(node, "a `collapsible` section needs a `title` to open and close it by"));
        }
        let bind = cx.prop_string(node, "bindOpen");
        if bind.is_some() && !fold {
            return Err(RenderError::new(node, "`bindOpen` goes with `collapsible`"));
        }
        let mut el = cx.element("div", node);
        el.base_style_ref(&SECTION).attr("role", "group").attr("data-form-section", true).attr("data-layout", cx.prop_string(node, "layout").unwrap_or_else(|| "stacked".into()));
        if title.is_some() {
            el.attr("aria-labelledby", id_with(&id, "-title"));
        }
        if description.is_some() {
            el.attr("aria-describedby", id_with(&id, "-description"));
        }
        span(cx, node, &mut el)?;
        if let Some(key) = &bind {
            cx.global_js("ui-form-section", SECTION_SCRIPT);
            el.behavior("ui-form-section", serde_json::json!({ "bindOpen": key }));
        }
        cx.open(&el, node)?;
        let inner_tag = if fold { "details" } else { "div" };
        let mut inner = Element::new(inner_tag);
        inner.attr("data-section-in", true);
        if fold {
            // Bound, the key says; else `open`, else open.
            match (&bind, node.prop("open")) {
                (Some(k), _) => inner.attr("open", irender_core::expr::truthy(&cx.lookup(std::slice::from_ref(k)))),
                (None, Some(o)) => inner.attr("open", o.clone()),
                (None, None) => inner.attr("open", true),
            };
        }
        cx.open(&inner, node)?;
        if title.is_some() || description.is_some() {
            let head_tag = if fold { "summary" } else { "div" };
            let mut head = Element::new(head_tag);
            head.attr("data-section-head", true);
            cx.open(&head, node)?;
            if let Some(t) = title {
                let level = cx.prop(node, "level").map(|l| expr::to_num(&l)).filter(|l| (2.0..=6.0).contains(l)).unwrap_or(3.0) as u8;
                let tag = format!("h{level}");
                let mut h = Element::new(&tag);
                h.attr("id", id_with(&id, "-title")).text(t.clone());
                cx.open(&h, node)?;
                cx.close(&tag);
            }
            if let Some(d) = description {
                let mut p = Element::new("p");
                p.attr("id", id_with(&id, "-description")).text(d.clone());
                cx.open(&p, node)?;
                cx.close("p");
            }
            if fold {
                // Filled in by the form: how many fields in it need fixing.
                let mut n = Element::new("span");
                n.attr("data-section-count", true);
                cx.open(&n, node)?;
                cx.close("span");
            }
            cx.close(head_tag);
        }
        grid(cx, node, columns(cx, node).unwrap_or(1), |cx| cx.children(node))?;
        cx.close(inner_tag);
        cx.close("div");
        Ok(())
    }
}
