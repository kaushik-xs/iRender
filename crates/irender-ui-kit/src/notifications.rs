//! `ui-notifications`: a bell with an unread count that opens a panel of notifications
//! (or the panel on its own, `inline`), with Unread and All, mark read or unread,
//! archive, Mark all as read and Load older. The server draws the bell and the frame;
//! `notifications.js` draws the list from `items` as they change and fires the events a
//! page sends to its API (`read`, `unread`, `read-all`, `archive`, `open`, `seen`, `tab`,
//! `more`; `on` actions read them as `$event`).

use crate::data_table::dynamic;
use crate::overlay::popover_base;
use crate::status::tone_rules;
use crate::{ACCENT, MUTED, PRIMARY, PRIMARY_FILL, TEXT, forms, id_with, instance_id, lit};
use irender_core::{ComponentInfo, Node, PropDef, PropKind, StyleBlock, expr};
use irender_html::{Component, Element, RenderCx, RenderError};
use serde_json::{Value as Json, json};
use std::sync::LazyLock;

pub(crate) const SCRIPT: &str = include_str!("notifications.js");

pub struct Notifications;

const PROPS: &[PropDef] = &[
    PropDef::new(
        "items",
        PropKind::Any,
        "The notifications, newest first: `{ id, title, body, who, when, read, archived, tone, href, format, category, icon }`, with `who` a name or `{ name, initials, avatar }`, `href` where a click goes, `format` the body's (`text`, `html` or `markdown`, shown as plain text), `category` a chip by the time, `icon` a picture's address. Each `id` is shown once",
    )
    .required(),
    PropDef::new("fields", PropKind::Any, "The items' own field names (or paths) for those above, e.g. `{ href: action_url, when: created_at, format: body_format }`"),
    PropDef::new("count", PropKind::Any, "How many are unread, from the server (the items loaded may be only some); default: the unread items"),
    PropDef::new("countCap", PropKind::Any, "Above this the count shows as e.g. `99+` (default 99)"),
    PropDef::new("hasMore", PropKind::Any, "The server has older ones: a Load older button fires `more` (`{ count, last }`) for the page to add them"),
    PropDef::new("loading", PropKind::Any, "The page is fetching: with no items yet, a spinner in the list; with some, Load older shows Loading…"),
    PropDef::new("error", PropKind::Any, "Text saying the notifications couldn't be loaded, e.g. `Couldn't load notifications.`; shown over the list while set"),
    PropDef::new("tabs", PropKind::Bool, "The Unread and All tabs (default true); false shows one list of all of them"),
    PropDef::new("subtitle", PropKind::Any, "A line under the heading, e.g. `{{ unread }} unread`"),
    PropDef::new("footer", PropKind::Any, "A link under the list: `{ href, text, icon }`, `icon` an icon name (with the icon kit) or a character; `allHref` is the short form"),
    PropDef::new("rowActions", PropKind::Any, "When a notification's buttons show: `always` (default) or `hover` (on hover and focus, and always on touch screens; an unread one's dot stays)"),
    PropDef::new("ring", PropKind::Bool, "The bell rings once when the unread count goes up (not with reduced motion)"),
    PropDef::new("relative", PropKind::Bool, "`when` is a date, shown as how long ago (`5 minutes ago`) and kept up"),
    PropDef::new("lines", PropKind::Any, "Lines of the body shown (default 2)"),
    PropDef::new("bindItems", PropKind::StateKey, "State key the items are in: read and archived are written back to it"),
    PropDef::new("bindItem", PropKind::StateKey, "State key that gets the notification clicked"),
    PropDef::new("inline", PropKind::Bool, "The panel in the page, with no bell (for a notifications page)"),
    PropDef::new("tab", PropKind::Any, "The tab to start in: `unread` (default) or `all`"),
    PropDef::new("title", PropKind::Any, "The panel's heading (default `Notifications`)"),
    PropDef::new("label", PropKind::Any, "Names the bell for screen readers (default `Notifications`)"),
    PropDef::new("emptyText", PropKind::Any, "With nothing at all (default `No notifications.`)"),
    PropDef::new("caughtUp", PropKind::Any, "In Unread with nothing unread (default `You're all caught up.`)"),
    PropDef::new("allHref", PropKind::Any, "A link under the list to every notification, e.g. `/notifications`"),
    PropDef::new("closeOnOpen", PropKind::Bool, "Close the panel when a notification is clicked (default true)"),
];

fn pairs(p: &[(&str, &str)]) -> StyleBlock {
    StyleBlock::from_pairs(p)
}

static ROOT: LazyLock<StyleBlock> = LazyLock::new(|| {
    let b = pairs(&[("position", "relative"), ("display", "inline-flex"), ("color", TEXT), ("font-size", fs!(14))])
        .nest(
            "& [data-nt-bell]",
            pairs(&[
                ("position", "relative"),
                ("display", "inline-grid"),
                ("place-items", "center"),
                ("width", "36px"),
                ("height", "36px"),
                ("padding", "0"),
                ("border", "var(--border-width, 1px) solid var(--color-border)"),
                ("border-radius", "var(--radius-control, var(--radius-md))"),
                ("background", "transparent"),
                ("color", TEXT),
                ("cursor", "pointer"),
            ]),
        )
        .nest("& [data-nt-bell]:hover", pairs(&[("background", ACCENT)]))
        .nest("& [data-nt-bell]:focus-visible", forms::focus_ring())
        .nest(
            "& [data-nt-count]",
            pairs(&[
                ("position", "absolute"),
                ("top", "-6px"),
                ("inset-inline-end", "-6px"),
                ("min-width", "18px"),
                ("height", "18px"),
                ("padding", pad!(0, 5)),
                ("box-sizing", "border-box"),
                ("border", "2px solid var(--color-surface, #fff)"),
                ("border-radius", "999px"),
                ("background", "var(--color-destructive, #dc2626)"),
                ("color", "#fff"),
                ("font-size", fs!(10)),
                ("font-weight", "var(--font-weight-bold, 700)"),
                ("line-height", "14px"),
                ("text-align", "center"),
            ]),
        )
        .nest("& [data-nt-count][hidden]", pairs(&[("display", "none")]))
        .nest("& [data-nt-panel][popover]", popover_base().set("width", "min(380px, calc(100vw - 24px))").set("padding", "0").set("margin", concat!(gap!(8), " 0")).set("position-area", "bottom span-left").set("position-try-fallbacks", "flip-block, flip-inline").nest("&:dir(rtl)", StyleBlock::new().set("position-area", "bottom span-right")))
        .nest("& [data-nt-panel][popover]:popover-open, & [data-nt-panel]:not([popover])", pairs(&[("display", "flex"), ("flex-direction", "column")]))
        .nest("& [data-nt-panel]:not([popover])", pairs(&[("width", "100%"), ("border", "var(--border-width, 1px) solid var(--color-border)"), ("border-radius", "var(--radius-card, var(--radius-lg))")]))
        .nest("& [data-nt-head]", pairs(&[("display", "flex"), ("align-items", "center"), ("gap", gap!(8)), ("padding", pad!(12, 14, 8))]))
        .nest("& [data-nt-subtitle]", pairs(&[("margin", "-4px 0 0"), ("padding", pad!(0, 14, 8)), ("color", MUTED), ("font-size", fs!(13))]))
        .nest("& [data-nt-subtitle]:empty", pairs(&[("display", "none")]))
        .nest("& [data-nt-meta]", pairs(&[("display", "flex"), ("flex-wrap", "wrap"), ("align-items", "center"), ("gap", gap!(6))]))
        .nest(
            "& [data-nt-category]",
            pairs(&[("padding", pad!(0, 6)), ("border", "var(--border-width, 1px) solid var(--color-border)"), ("border-radius", "999px"), ("color", MUTED), ("font-size", fs!(11)), ("line-height", "16px")]),
        )
        .nest("& [data-nt-error]", pairs(&[("margin", pad!(8, 8, 0)), ("padding", pad!(8, 10)), ("border-radius", "var(--radius-control, var(--radius-md))"), ("background", "color-mix(in srgb, var(--color-destructive, #dc2626) 10%, transparent)"), ("color", "var(--color-destructive, #dc2626)"), ("font-size", fs!(13))]))
        .nest("& [data-nt-error][hidden]", pairs(&[("display", "none")]))
        .nest("& [data-nt-empty][data-loading]", pairs(&[("display", "flex"), ("align-items", "center"), ("justify-content", "center"), ("gap", gap!(8))]))
        .nest(
            "& [data-nt-empty][data-loading]::before",
            pairs(&[("content", "''"), ("width", "14px"), ("height", "14px"), ("border", "2px solid currentColor"), ("border-inline-end-color", "transparent"), ("border-radius", "50%"), ("animation", "ui-spin 0.8s linear infinite")]),
        )
        .nest("& [data-nt-foot] a", pairs(&[("display", "inline-flex"), ("align-items", "center"), ("gap", gap!(6))]))
        // `rowActions: hover`: the buttons on hover and focus (always on touch screens),
        // but an unread one's dot, which says it's unread, stays.
        .nest("&[data-nt-row-actions=hover] [data-nt-item]:not([data-unread]) [data-nt-toggle]", pairs(&[("opacity", "0")]))
        .nest("&[data-nt-row-actions=hover] [data-nt-item]:is(:hover, :focus-within) [data-nt-toggle]", pairs(&[("opacity", "1")]))
        .nest("@media (hover: none)", pairs(&[]).nest("&[data-nt-row-actions=hover] [data-nt-toggle]", pairs(&[("opacity", "1")])))
        .nest(
            "@media (prefers-reduced-motion: no-preference)",
            pairs(&[]).nest("& [data-nt-bell][data-nt-ring] svg", pairs(&[("animation", "ui-nt-ring 0.9s ease-in-out"), ("transform-origin", "50% 8%")])),
        )
        .nest("& [data-nt-head] h3", pairs(&[("margin-block", "0 0"), ("margin-inline", "0 auto"), ("font-size", fs!(15)), ("font-weight", "var(--font-weight-semibold, 600)")]))
        .nest(
            "& [data-nt-mark-all]",
            pairs(&[("padding", pad!(4, 6)), ("border", "0"), ("border-radius", "var(--radius-sm)"), ("background", "transparent"), ("color", PRIMARY), ("font", "inherit"), ("font-size", fs!(13)), ("font-weight", "var(--font-weight-medium, 500)"), ("cursor", "pointer")]),
        )
        .nest("& [data-nt-mark-all]:hover", pairs(&[("background", ACCENT)]))
        .nest("& [data-nt-mark-all]:disabled", pairs(&[("color", MUTED), ("cursor", "default"), ("background", "transparent")]))
        .nest("& [data-nt-mark-all]:focus-visible, & [data-nt-tab]:focus-visible", forms::focus_ring())
        .nest("& [data-nt-tabs]", pairs(&[("display", "flex"), ("gap", gap!(4)), ("padding", pad!(0, 14, 8)), ("border-bottom", "var(--border-width, 1px) solid var(--color-border)")]))
        .nest(
            "& [data-nt-tab]",
            pairs(&[("padding", pad!(4, 10)), ("border", "0"), ("border-radius", "999px"), ("background", "transparent"), ("color", MUTED), ("font", "inherit"), ("font-size", fs!(13)), ("cursor", "pointer")]),
        )
        .nest("& [data-nt-tab][aria-pressed=true]", pairs(&[("background", "color-mix(in srgb, var(--color-text) 8%, transparent)"), ("color", TEXT), ("font-weight", "var(--font-weight-medium, 500)")]))
        .nest("& [data-nt-list]", pairs(&[("margin", "0"), ("padding", pad!(4)), ("list-style", "none"), ("max-height", "min(420px, 60vh)"), ("overflow-y", "auto")]))
        .nest("& [data-nt-panel]:not([popover]) [data-nt-list]", pairs(&[("max-height", "none")]))
        .nest("& [data-nt-item]", pairs(&[("--tone", PRIMARY), ("position", "relative"), ("display", "flex"), ("align-items", "flex-start"), ("border-radius", "var(--radius-control, var(--radius-md))")]))
        .nest("& [data-nt-item]:hover", pairs(&[("background", ACCENT)]))
        .nest(
            "& [data-nt-open]",
            pairs(&[
                ("flex", "1 1 auto"),
                ("min-width", "0"),
                ("display", "flex"),
                ("align-items", "flex-start"),
                ("gap", gap!(10)),
                ("padding", pad!(10)),
                ("border", "0"),
                ("border-radius", "var(--radius-control, var(--radius-md))"),
                ("background", "transparent"),
                ("color", TEXT),
                ("font", "inherit"),
                ("text-align", "start"),
                ("cursor", "pointer"),
            ]),
        )
        .nest("& [data-nt-open]:focus-visible", forms::focus_ring().set("outline-offset", "-2px"))
        .nest(
            "& [data-nt-mark]",
            pairs(&[
                ("flex", "none"),
                ("display", "grid"),
                ("place-items", "center"),
                ("width", "32px"),
                ("height", "32px"),
                ("border-radius", "50%"),
                ("overflow", "hidden"),
                ("background", "color-mix(in srgb, var(--tone) 14%, var(--color-surface, #fff))"),
                ("color", "color-mix(in srgb, var(--tone) 80%, var(--color-text))"),
                ("font-size", fs!(12)),
                ("font-weight", "var(--font-weight-semibold, 600)"),
            ]),
        )
        .nest("& [data-nt-mark] img", pairs(&[("width", "100%"), ("height", "100%"), ("object-fit", "cover")]))
        .nest("& [data-nt-mark][data-dot]::after", pairs(&[("content", "''"), ("width", "10px"), ("height", "10px"), ("border-radius", "50%"), ("background", "var(--tone)")]))
        .nest("& [data-nt-text]", pairs(&[("display", "flex"), ("flex-direction", "column"), ("gap", "2px"), ("min-width", "0"), ("padding-inline-end", pad!(48))]))
        .nest("& [data-nt-title]", pairs(&[("line-height", "1.35"), ("overflow-wrap", "anywhere")]))
        .nest("& [data-unread] [data-nt-title]", pairs(&[("font-weight", "var(--font-weight-semibold, 600)")]))
        .nest(
            "& [data-nt-body]",
            pairs(&[("color", MUTED), ("font-size", fs!(13)), ("line-height", "1.4"), ("display", "-webkit-box"), ("-webkit-line-clamp", "var(--nt-lines, 2)"), ("-webkit-box-orient", "vertical"), ("overflow", "hidden")]),
        )
        .nest("& [data-nt-more]", pairs(&[("padding", pad!(4, 8, 8)), ("text-align", "center")]))
        .nest("& [data-nt-more][hidden]", pairs(&[("display", "none")]))
        .nest(
            "& [data-nt-more] button",
            pairs(&[("padding", pad!(6, 12)), ("border", "var(--border-width, 1px) solid var(--color-border)"), ("border-radius", "var(--radius-control, var(--radius-md))"), ("background", "transparent"), ("color", TEXT), ("font", "inherit"), ("font-size", fs!(13)), ("cursor", "pointer")]),
        )
        .nest("& [data-nt-more] button:hover:not(:disabled)", pairs(&[("background", ACCENT)]))
        .nest("& [data-nt-more] button:disabled", pairs(&[("color", MUTED), ("cursor", "default")]))
        .nest("& [data-nt-more] button:focus-visible", forms::focus_ring())
        .nest("& [data-nt-text] time", pairs(&[("color", MUTED), ("font-size", fs!(12))]))
        .nest("& [data-nt-actions]", pairs(&[("position", "absolute"), ("top", pad!(8)), ("inset-inline-end", pad!(6)), ("display", "flex"), ("gap", "2px")]))
        .nest(
            "& [data-nt-actions] button",
            pairs(&[("display", "grid"), ("place-items", "center"), ("width", "24px"), ("height", "24px"), ("padding", "0"), ("border", "0"), ("border-radius", "var(--radius-sm)"), ("background", "transparent"), ("color", MUTED), ("cursor", "pointer")]),
        )
        .nest("& [data-nt-actions] button:hover", pairs(&[("background", "color-mix(in srgb, var(--color-text) 8%, transparent)"), ("color", TEXT)]))
        .nest("& [data-nt-actions] button:focus-visible", forms::focus_ring())
        // The read toggle is the unread dot: filled while unread, a ring while read.
        .nest("& [data-nt-toggle] span", pairs(&[("width", "8px"), ("height", "8px"), ("border-radius", "50%"), ("box-sizing", "border-box"), ("border", "1.5px solid currentColor")]))
        .nest("& [data-unread] [data-nt-toggle] span", pairs(&[("border-color", PRIMARY_FILL), ("background", PRIMARY_FILL)]))
        // The archive button shows on hover and focus, and always on touch screens.
        .nest("& [data-nt-archive]", pairs(&[("opacity", "0")]))
        .nest("& [data-nt-item]:is(:hover, :focus-within) [data-nt-archive]", pairs(&[("opacity", "1")]))
        .nest("@media (hover: none)", pairs(&[]).nest("& [data-nt-archive]", pairs(&[("opacity", "1")])))
        .nest("& [data-nt-empty]", pairs(&[("margin", "0"), ("padding", pad!(28, 16)), ("color", MUTED), ("text-align", "center")]))
        .nest("& [data-nt-empty][hidden]", pairs(&[("display", "none")]))
        .nest("& [data-nt-foot]", pairs(&[("padding", pad!(8, 14)), ("border-top", "var(--border-width, 1px) solid var(--color-border)"), ("text-align", "center")]))
        .nest("& [data-nt-foot] a", pairs(&[("color", PRIMARY), ("font-size", fs!(13)), ("font-weight", "var(--font-weight-medium, 500)"), ("text-decoration", "none")]))
        .nest("& [data-nt-foot] a:hover", pairs(&[("text-decoration", "underline")]))
        .nest(
            "& [data-nt-live]",
            pairs(&[("position", "absolute"), ("width", "1px"), ("height", "1px"), ("overflow", "hidden"), ("clip-path", "inset(50%)"), ("white-space", "nowrap")]),
        );
    tone_rules(b, "& [data-nt-item]")
});
static INLINE: LazyLock<StyleBlock> = LazyLock::new(|| pairs(&[("display", "flex")]));

/// The bell's swing when more are unread (`ring`).
pub(crate) const RING: &str = "@keyframes ui-nt-ring {\n  0%, 100% { transform: rotate(0); }\n  15% { transform: rotate(14deg); }\n  30% { transform: rotate(-12deg); }\n  45% { transform: rotate(9deg); }\n  60% { transform: rotate(-6deg); }\n  75% { transform: rotate(3deg); }\n}";

const BELL: &str = r#"<svg width="18" height="18" style="width:calc(18px * var(--size-icon, 1));height:calc(18px * var(--size-icon, 1))" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/></svg>"#;

impl Component for Notifications {
    fn name(&self) -> &'static str {
        "ui-notifications"
    }

    fn info(&self) -> ComponentInfo {
        ComponentInfo {
            doc: "A bell with an unread count that opens a panel of notifications, with Unread and All, mark read or unread, archive \
                  Mark all as read and Load older. Changes go to `bindItems` and fire events for `on` actions (`$event`): \
                  `read`, `unread`, `read-all`, `archive`, `open`, `seen`, `tab`, `more`. A click opens one into `bindItem` and follows its `href`.",
            props: PROPS,
            parts: &["bell", "panel"],
            children: false,
            open_props: false,
        }
    }

    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        crate::anchors(cx);
        let inline = cx.prop(node, "inline").is_some_and(|v| expr::truthy(&v));
        let tabs = cx.prop(node, "tabs").is_none_or(|v| expr::truthy(&v));
        let tab = cx.prop_string(node, "tab").unwrap_or_else(|| "unread".into());
        if tab != "unread" && tab != "all" {
            return Err(RenderError::new(node, "`tab` must be `unread` or `all`"));
        }
        // One list of all of them without the tabs.
        let tab = if tabs { tab } else { "all".to_string() };
        let row_actions = cx.prop_string(node, "rowActions").unwrap_or_else(|| "always".into());
        if row_actions != "always" && row_actions != "hover" {
            return Err(RenderError::new(node, "`rowActions` must be `always` or `hover`"));
        }
        let ring = cx.prop(node, "ring").is_some_and(|v| expr::truthy(&v));
        let footer = footer(cx, node)?;
        let items = match cx.prop(node, "items") {
            Some(Json::Array(a)) => a,
            None | Some(Json::Null) => Vec::new(),
            Some(_) => return Err(RenderError::new(node, "`items` must be a list of notifications")),
        };
        let fields = fields(cx, node)?;
        let field = |n: &Json, name: &str| -> bool {
            let path = fields.get(name).and_then(Json::as_str).unwrap_or(name);
            path.split('.').try_fold(n, |v, seg| v.get(seg)).is_some_and(expr::truthy)
        };
        let loaded = items.iter().filter(|n| !field(n, "read") && !field(n, "archived")).count();
        let unread = match cx.prop(node, "count").filter(|v| !v.is_null()) {
            Some(v) => v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).filter(|n| n.is_finite()).map_or(0, |n| n.max(0.0) as usize),
            None => loaded,
        };
        let cap = match cx.prop(node, "countCap").filter(|v| !v.is_null()) {
            Some(v) => match v.as_u64().filter(|n| *n > 0) {
                Some(n) => n as usize,
                None => return Err(RenderError::new(node, "`countCap` must be a whole number above 0")),
            },
            None => 99,
        };
        let shown = if unread > cap { format!("{cap}+") } else { unread.to_string() };
        let text = |cx: &RenderCx<'_>, name: &str| node.prop(name).map(|v| expr::stringify(&cx.eval(v)));
        let label = text(cx, "label").unwrap_or_else(|| cx.label("Notifications"));
        crate::widget::kit(cx);
        cx.global_js("ui-notifications", SCRIPT);
        cx.global_css("ui-spin", crate::SPIN);
        if ring {
            cx.global_css("ui-nt-ring", RING);
        }
        let live = |cx: &RenderCx<'_>, name: &str| node.prop(name).map(|v| dynamic(cx, node, name, v)).transpose();
        let config = json!({
            "items": dynamic(cx, node, "items", node.prop("items").expect("required"))?,
            "fields": fields,
            "count": live(cx, "count")?,
            "countCap": cap,
            "hasMore": live(cx, "hasMore")?,
            "loading": live(cx, "loading")?,
            "error": live(cx, "error")?,
            "ring": ring,
            "relative": cx.prop(node, "relative").is_some_and(|v| expr::truthy(&v)),
            "lines": cx.prop(node, "lines").filter(|v| !v.is_null()),
            "bindItems": cx.prop_string(node, "bindItems"),
            "bindItem": cx.prop_string(node, "bindItem"),
            "tab": tab,
            "label": label,
            "emptyText": text(cx, "emptyText"),
            "caughtUp": text(cx, "caughtUp"),
            "closeOnOpen": cx.prop(node, "closeOnOpen").is_none_or(|v| expr::truthy(&v)),
        });
        let id = instance_id(cx, node, "notifications");
        let mut root = cx.element("div", node);
        root.base_style_ref(&ROOT).behavior("ui-notifications", config);
        if row_actions == "hover" {
            root.attr("data-nt-row-actions", "hover");
        }
        if inline {
            root.base_style_ref(&INLINE);
        }
        cx.open(&root, node)?;
        let anchor = format!("--{}", expr::stringify(&cx.eval(&id)));
        if !inline {
            let mut bell = cx.part("button", node, "bell");
            bell.attr("type", "button")
                .attr("data-nt-bell", true)
                .attr("popovertarget", id.clone())
                .attr("aria-haspopup", "dialog")
                .attr("aria-label", if unread > 0 { cx.label_with("{label}, {n} unread", &[("label", &label), ("n", &shown)]) } else { label.clone() })
                .base_style(StyleBlock::new().set("anchor-name", anchor.clone()));
            cx.open(&bell, node)?;
            cx.markup(BELL);
            let mut count = Element::new("span");
            count.attr("data-nt-count", true).attr("aria-hidden", "true").text(lit(shown.clone()));
            if unread == 0 {
                count.attr("hidden", true);
            }
            cx.open(&count, node)?;
            cx.close("span");
            cx.close("button");
        }
        let mut panel = cx.part("div", node, "panel");
        panel.attr("data-nt-panel", true).attr("id", id.clone()).attr("role", if inline { "region" } else { "dialog" }).attr("aria-labelledby", id_with(&id, "-title"));
        if !inline {
            panel.attr("popover", "auto").base_style(StyleBlock::new().set("position-anchor", anchor));
        }
        cx.open(&panel, node)?;
        let mut head = Element::new("div");
        head.attr("data-nt-head", true);
        cx.open(&head, node)?;
        let mut h = Element::new("h3");
        h.attr("id", id_with(&id, "-title")).text(node.prop("title").cloned().unwrap_or_else(|| lit(cx.label("Notifications"))));
        cx.open(&h, node)?;
        cx.close("h3");
        let mut all = Element::new("button");
        all.attr("type", "button").attr("data-nt-mark-all", true).text(lit(cx.label("Mark all as read")));
        if unread == 0 && loaded == 0 {
            all.attr("disabled", true);
        }
        cx.open(&all, node)?;
        cx.close("button");
        cx.close("div");
        if let Some(subtitle) = node.prop("subtitle") {
            let mut p = Element::new("p");
            p.attr("data-nt-subtitle", true).text(subtitle.clone());
            cx.open(&p, node)?;
            cx.close("p");
        }
        if tabs {
            let mut group = Element::new("div");
            group.attr("data-nt-tabs", true).attr("role", "group").attr("aria-label", cx.label("Show"));
            cx.open(&group, node)?;
            let unread_text = if unread > 0 { cx.label_with("Unread ({n})", &[("n", &shown)]) } else { cx.label("Unread") };
            for (value, text) in [("unread", unread_text), ("all", cx.label("All"))] {
                let mut b = Element::new("button");
                b.attr("type", "button").attr("data-nt-tab", value).attr("aria-pressed", if tab == value { "true" } else { "false" }).text(lit(text));
                cx.open(&b, node)?;
                cx.close("button");
            }
            cx.close("div");
        }
        let mut error = Element::new("p");
        error.attr("data-nt-error", true).attr("role", "alert").attr("hidden", true);
        cx.open(&error, node)?;
        cx.close("p");
        let mut list = Element::new("ul");
        list.attr("data-nt-list", true).attr("aria-label", label);
        cx.open(&list, node)?;
        cx.close("ul");
        let mut more = Element::new("div");
        more.attr("data-nt-more", true).attr("hidden", true);
        cx.open(&more, node)?;
        let mut b = Element::new("button");
        b.attr("type", "button").text(lit(cx.label("Load older")));
        cx.open(&b, node)?;
        cx.close("button");
        cx.close("div");
        let mut empty = Element::new("p");
        empty.attr("data-nt-empty", true).attr("hidden", true);
        cx.open(&empty, node)?;
        cx.close("p");
        let link = match (footer, node.prop("allHref")) {
            (Some(f), _) => Some(f),
            (None, Some(href)) => Some(Footer { href: href.clone(), text: cx.label("See all notifications"), icon: None }),
            (None, None) => None,
        };
        if let Some(f) = link {
            let mut foot = Element::new("div");
            foot.attr("data-nt-foot", true);
            cx.open(&foot, node)?;
            let mut a = Element::new("a");
            a.attr("href", f.href);
            cx.open(&a, node)?;
            if let Some(icon) = f.icon {
                crate::icon(cx, node, &lit(icon), 14)?;
            }
            let mut text = Element::new("span");
            text.text(lit(f.text));
            cx.open(&text, node)?;
            cx.close("span");
            cx.close("a");
            cx.close("div");
        }
        cx.close("div");
        let mut live = Element::new("div");
        live.attr("data-nt-live", true).attr("role", "status").attr("aria-live", "polite");
        cx.open(&live, node)?;
        cx.close("div");
        cx.close("div");
        Ok(())
    }
}

/// The names in `fields`: the component's own (`href`) to the items' (`action_url`).
const FIELDS: &[&str] = &["id", "title", "body", "who", "when", "read", "archived", "tone", "href", "format", "category", "icon"];

/// The link under the list.
struct Footer {
    href: irender_core::Val,
    text: String,
    icon: Option<String>,
}

/// `footer`: `{ href, text, icon }`, read as the page is drawn; not with `allHref` too.
fn footer(cx: &RenderCx<'_>, node: &Node) -> Result<Option<Footer>, RenderError> {
    let Some(v) = cx.prop(node, "footer").filter(|v| !v.is_null()) else { return Ok(None) };
    if node.prop("allHref").is_some() {
        return Err(RenderError::new(node, "use `footer` or `allHref`, not both"));
    }
    let text = |k: &str| v.get(k).filter(|x| !x.is_null()).map(expr::stringify).filter(|s| !s.is_empty());
    let (Some(href), Some(label)) = (text("href"), text("text")) else {
        return Err(RenderError::new(node, "`footer` needs `href` and `text`, e.g. `{ href: /settings, text: Notification settings }`"));
    };
    Ok(Some(Footer { href: lit(href), text: label, icon: text("icon") }))
}

fn fields(cx: &RenderCx<'_>, node: &Node) -> Result<serde_json::Map<String, Json>, RenderError> {
    let Some(v) = cx.prop(node, "fields").filter(|v| !v.is_null()) else { return Ok(Default::default()) };
    let Json::Object(map) = v else { return Err(RenderError::new(node, "`fields` must map names to the items' fields, e.g. `{ href: action_url }`")) };
    for (k, v) in &map {
        if !FIELDS.contains(&k.as_str()) {
            return Err(RenderError::new(node, format!("`fields` has no `{k}` (it maps {})", FIELDS.join(", "))));
        }
        if !v.as_str().is_some_and(|s| !s.is_empty() && s.split('.').all(|seg| !seg.is_empty())) {
            return Err(RenderError::new(node, format!("`fields.{k}` must be a field name or a path, e.g. `action_url`")));
        }
    }
    Ok(map)
}
