//! AI chat: a conversation that keeps to its latest message, message bubbles with
//! reply threads, a typing indicator and a prompt input that sends to an endpoint
//! and streams the reply in. Messages are `{ id, role, content, name, avatar,
//! initials, time, replies }`, the shape most chat APIs use, so an array of them can
//! sit in state and be appended to as the conversation goes on.

use crate::{
    PRIMARY_FILL, BG_CARD, MUTED, ON_PRIMARY, ON_SECONDARY, PRIMARY, RING, SECONDARY, SUBTLE, SURFACE, TEXT, bin, branch, cond, each_item,
    expr_val, field_or, items, lit, num, path, server_array, synthetic, val_expr,
};
use irender_core::{
    ComponentInfo, Node, Part, PropDef, PropKind, StyleBlock, Val,
    expr::{BinOp, Expr, UnOp},
};
use irender_html::{Component, Element, RenderCx, RenderError};
use serde_json::{Value as Json, json};
use std::sync::LazyLock;

pub(crate) const CONVERSATION_SCRIPT: &str = include_str!("conversation.js");
pub(crate) const INPUT_SCRIPT: &str = include_str!("chat_input.js");
pub(crate) const ACTIONS_SCRIPT: &str = include_str!("message_actions.js");
pub(crate) const HTML_SCRIPT: &str = include_str!("message_html.js");

/// The three dots' bounce, added to the page once by the first typing indicator.
pub(crate) const BOUNCE: &str = "@keyframes ui-typing {\n  0%, 60%, 100% { transform: none; opacity: 0.4; }\n  30% { transform: translateY(-3px); opacity: 1; }\n}";

/// The names of the current message and reply while rendering a list of them.
const MESSAGE: &str = "ui_message";
const MESSAGE_INDEX: &str = "ui_message_index";
const REPLY: &str = "ui_reply";
const REPLY_INDEX: &str = "ui_reply_index";

/// The message fields a list item passes on to its `ui-message`.
/// `role` comes first.
const FIELDS: &[&str] = &["role", "content", "name", "avatar", "initials", "time", "html", "ui", "streaming", "sources", "attachments", "feedback"];

const ROLES: &[&str] = &["assistant", "user", "system"];

/// The prop as a value, null when it's missing.
fn prop_or_null(node: &Node, name: &str) -> Val {
    node.prop(name).cloned().unwrap_or_else(|| lit(Json::Null))
}

fn or(a: &Val, b: &Val) -> Val {
    expr_val(bin(BinOp::Or, val_expr(a), val_expr(b)))
}

/// The length of the array prop `prop` as an expression, for an array from state
/// (which must then be a path to it, like `{{ messages }}`) or one known now.
fn length(node: &Node, prop: &str, now: usize, live: Option<&Val>) -> Result<Expr, RenderError> {
    match live {
        None => Ok(num(now)),
        Some(Val::Tpl(t)) => match t.parts.as_slice() {
            [Part::Expr(Expr::Path(p))] => Ok(Expr::Path(p.iter().cloned().chain(["length".to_string()]).collect())),
            _ => Err(RenderError::new(node, format!("`{prop}` that uses state must be a path to it, like `{{{{ {prop} }}}}`"))),
        },
        Some(Val::Lit(_)) => Ok(num(now)),
    }
}

/// A `ui-message` for the list item `var`, carrying `parts` from the list's node so
/// one `parts.bubble` styles every message.
fn item_message(node: &Node, var: &str, replies: bool) -> Node {
    let mut props: Vec<(&str, Val)> = FIELDS.iter().map(|f| (*f, expr_val(path(&[var, f])))).collect();
    props[0].1 = expr_val(field_or(var, "role", Expr::Lit(json!("assistant"))));
    for name in ["render", "markdown"] {
        if let Some(v) = node.prop(name) {
            props.push((name, v.clone()));
        }
    }
    props.push(("messageId", expr_val(path(&[var, "id"]))));
    if let Some(a) = node.prop("actions") {
        props.push(("actions", a.clone()));
    }
    if replies {
        props.push(("replies", expr_val(path(&[var, "replies"]))));
    }
    let mut m = synthetic(node, "ui-message", props, Vec::new(), Vec::new());
    m.parts = node.parts.clone();
    m
}

// ---------------------------------------------------------------- message

pub struct Message;

const MESSAGE_PROPS: &[PropDef] = &[
    PropDef::new("role", PropKind::Enum(ROLES), "Who it's from: `assistant` (default, on the left), `user` (on the right) or `system` (centred)"),
    PropDef::new("content", PropKind::Any, "The text, as Markdown with `markdown` (headings, lists, code, tables, links); otherwise plain, line breaks kept"),
    PropDef::new("markdown", PropKind::Bool, "Show `content` as Markdown (default: when irender-markdown-kit is registered)"),
    PropDef::new("streaming", PropKind::Any, "The content is still arriving: Markdown formatting left open at its end shows as it will once closed"),
    PropDef::new("name", PropKind::Any, "Sender's name, shown above the bubble"),
    PropDef::new("time", PropKind::Any, "When it was sent, as text, shown after the name"),
    PropDef::new("avatar", PropKind::Any, "Avatar image URL"),
    PropDef::new("initials", PropKind::Any, "Shown in the avatar when there's no image"),
    PropDef::new(
        "html",
        PropKind::Any,
        "UI after the text, rendered on a server: by `render_ui` (the CLI renders each message's `ui` into it), or \
         `irender render --embed`. Shown only in trusted documents",
    ),
    PropDef::new("ui", PropKind::Any, "UI after the text as an iRender document or node, for `render` to render when there's no `html`"),
    PropDef::new(
        "render",
        PropKind::Any,
        "How a `ui` without `html` is rendered: `{ browser, url }`. `browser` is irender-wasm's `.wasm` file, to render it \
         in the page; `url` is your server's render endpoint, which gets `{ ui }` and answers with the markup, used when \
         there's no `browser` or it can't render it",
    ),
    PropDef::new("messageId", PropKind::Any, "Its id, for `actions`"),
    PropDef::new(
        "actions",
        PropKind::Any,
        "Buttons under it: `[copy, retry, edit, up, down]`. A `ui-chat-input` on the page does the rest: `retry` asks again, `edit` puts a message of yours back in the box, `up` and `down` write the message's `feedback`. Each fires `messageaction`",
    ),
    PropDef::new("feedback", PropKind::Any, "`up` or `down`: which of the two is pressed"),
    PropDef::new("sources", PropKind::Any, "What it's based on, under it: as `ui-sources`' `items`"),
    PropDef::new("attachments", PropKind::Any, "Files sent with it, over it: as `ui-attachment`'s `files`"),
    PropDef::new("replies", PropKind::Any, "A thread: an array of messages shown under it, folded away behind `N replies`. May use state"),
    PropDef::new("open", PropKind::Bool, "Show the thread unfolded"),
];

static MESSAGE_ROW: LazyLock<StyleBlock> = LazyLock::new(|| {
    StyleBlock::from_pairs(&[("display", "flex"), ("align-items", "flex-start"), ("gap", gap!(12)), ("min-width", "0")])
        .nest("&[data-role=user]", StyleBlock::from_pairs(&[("flex-direction", "row-reverse")]))
        .nest("&[data-role=system]", StyleBlock::from_pairs(&[("justify-content", "center")]))
        // A user's bubble, in the primary colour.
        .nest("&[data-role=user] [data-bubble]", StyleBlock::from_pairs(&[("background", PRIMARY_FILL), ("color", ON_PRIMARY)]))
        .nest("&[data-role=user] > [data-body]", StyleBlock::from_pairs(&[("align-items", "flex-end")]))
        // A system note: small, muted and centred, without a bubble.
        .nest("&[data-role=system] > [data-body]", StyleBlock::from_pairs(&[("align-items", "center"), ("max-width", "100%")]))
        .nest(
            "&[data-role=system] [data-bubble]",
            StyleBlock::from_pairs(&[("padding", "0"), ("background", "transparent"), ("color", MUTED), ("font-size", fs!(12)), ("text-align", "center")]),
        )
});
static MESSAGE_AVATAR: LazyLock<StyleBlock> = LazyLock::new(|| {
    StyleBlock::from_pairs(&[
        ("position", "relative"),
        ("display", "inline-flex"),
        ("align-items", "center"),
        ("justify-content", "center"),
        ("flex-shrink", "0"),
        ("width", "32px"),
        ("height", "32px"),
        ("overflow", "hidden"),
        ("border-radius", "999px"),
        ("background", SUBTLE),
        ("color", MUTED),
        ("font-size", fs!(12)),
        ("font-weight", "var(--font-weight-medium, 500)"),
    ])
    .nest("& > img", StyleBlock::from_pairs(&[("position", "absolute"), ("inset", "0"), ("width", "100%"), ("height", "100%"), ("object-fit", "cover")]))
});
static MESSAGE_BODY: LazyLock<StyleBlock> = LazyLock::new(|| {
    StyleBlock::from_pairs(&[
        ("display", "flex"),
        ("flex-direction", "column"),
        ("align-items", "flex-start"),
        ("gap", gap!(4)),
        ("min-width", "0"),
        ("max-width", "min(80%, 640px)"),
    ])
    // UI in a message gets the width it needs.
    .nest("&:has(> [data-ui]:not(:empty))", StyleBlock::from_pairs(&[("width", "100%"), ("max-width", "min(100%, 720px)")]))
});
static MESSAGE_UI: LazyLock<StyleBlock> = LazyLock::new(|| {
    StyleBlock::from_pairs(&[("width", "100%"), ("min-width", "0"), ("font-size", fs!(14))])
        .nest("&:empty", StyleBlock::from_pairs(&[("display", "none")]))
        .nest("& > [data-ui-note]", StyleBlock::from_pairs(&[("margin", "0"), ("font-size", fs!(12)), ("color", MUTED)]))
});
static MESSAGE_META: LazyLock<StyleBlock> = LazyLock::new(|| {
    StyleBlock::from_pairs(&[("display", "flex"), ("align-items", "baseline"), ("gap", gap!(6)), ("font-size", fs!(12)), ("color", MUTED)])
        .nest("& > :first-child", StyleBlock::from_pairs(&[("font-weight", "var(--font-weight-medium, 500)"), ("color", TEXT)]))
        .nest("& > :empty", StyleBlock::from_pairs(&[("display", "none")]))
});
static BUBBLE: LazyLock<StyleBlock> = LazyLock::new(|| {
    StyleBlock::from_pairs(&[
        ("padding", pad!(8, 12)),
        ("border-radius", "var(--radius-card, var(--radius-lg))"),
        ("background", SECONDARY),
        ("color", ON_SECONDARY),
        ("font-size", fs!(14)),
        ("line-height", "var(--font-leading, 1.5)"),
        ("white-space", "pre-wrap"),
        ("overflow-wrap", "anywhere"),
    ])
    // A reply that hasn't started yet has no bubble.
    .nest("&:empty", StyleBlock::from_pairs(&[("display", "none")]))
    .nest("&:has(> [data-markdown]:only-child:empty)", StyleBlock::from_pairs(&[("display", "none")]))
    // Markdown takes the bubble's colours: links and code stay readable on the user's.
    .nest("& [data-markdown] a", StyleBlock::from_pairs(&[("color", "inherit")]))
    // Inline code and code blocks, not the code inside a block too (that would double it).
    .nest("& [data-markdown] :is(:not(pre) > code, pre)", StyleBlock::from_pairs(&[("background", "color-mix(in srgb, currentColor 10%, transparent)")]))
    .nest("& > *", StyleBlock::from_pairs(&[("white-space", "normal")]))
});
static THREAD: LazyLock<StyleBlock> = LazyLock::new(|| {
    StyleBlock::from_pairs(&[("width", "100%"), ("font-size", fs!(12))])
        .nest(
            "& > summary",
            StyleBlock::from_pairs(&[
                ("width", "fit-content"),
                ("padding", pad!(2, 4)),
                ("border-radius", "var(--radius-sm)"),
                ("color", PRIMARY),
                ("font-weight", "var(--font-weight-medium, 500)"),
                ("cursor", "pointer"),
                ("list-style", "none"),
            ]),
        )
        .nest("& > summary::-webkit-details-marker", StyleBlock::from_pairs(&[("display", "none")]))
        .nest("& > summary::before", StyleBlock::from_pairs(&[("content", "\"▸ \"")]))
        .nest("&[open] > summary::before", StyleBlock::from_pairs(&[("content", "\"▾ \"")]))
        .nest("& > summary:hover", StyleBlock::from_pairs(&[("text-decoration", "underline")]))
        .nest(
            "& > summary:focus-visible",
            StyleBlock::from_pairs(&[("outline", format!("2px solid {RING}").as_str()), ("outline-offset", "2px")]),
        )
});
static REPLIES: LazyLock<StyleBlock> = LazyLock::new(|| {
    StyleBlock::from_pairs(&[
        ("display", "flex"),
        ("flex-direction", "column"),
        ("gap", gap!(12)),
        ("margin-top", gap!(8)),
        ("padding-inline-start", pad!(12)),
        ("border-inline-start", "2px solid var(--color-border)"),
    ])
});

impl Component for Message {
    fn name(&self) -> &'static str {
        "ui-message"
    }
    fn info(&self) -> ComponentInfo {
        ComponentInfo {
            doc: "One chat message: a bubble with the sender's avatar, name and time, and an optional thread of replies. \
                  Children go in the bubble after the text.",
            props: MESSAGE_PROPS,
            parts: &["avatar", "body", "meta", "bubble", "ui", "thread", "replies"],
            children: true,
            open_props: false,
        }
    }
    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        let (avatar, initials) = (prop_or_null(node, "avatar"), prop_or_null(node, "initials"));
        let (name, time) = (prop_or_null(node, "name"), prop_or_null(node, "time"));
        let mut row = cx.element("div", node);
        row.base_style_ref(&MESSAGE_ROW).attr("data-role", node.prop("role").cloned().unwrap_or_else(|| lit("assistant")));
        cx.open(&row, node)?;

        branch(cx, &or(&avatar, &initials), |cx| {
            let mut a = cx.part("span", node, "avatar");
            a.base_style_ref(&MESSAGE_AVATAR).attr("aria-hidden", "true").text(initials.clone());
            cx.open(&a, node)?;
            branch(cx, &avatar, |cx| {
                let mut img = Element::new("img");
                img.attr("src", avatar.clone()).attr("alt", "");
                cx.open(&img, node)
            })?;
            cx.close("span");
            Ok(())
        })?;

        let mut body = cx.part("div", node, "body");
        body.base_style_ref(&MESSAGE_BODY).attr("data-body", lit(""));
        cx.open(&body, node)?;
        branch(cx, &or(&name, &time), |cx| {
            let mut meta = cx.part("div", node, "meta");
            meta.base_style_ref(&MESSAGE_META);
            cx.open(&meta, node)?;
            for v in [&name, &time] {
                cx.open(Element::new("span").text(v), node)?;
                cx.close("span");
            }
            cx.close("div");
            Ok(())
        })?;
        extra(cx, node, "attachments", "ui-attachment", "files")?;
        let mut bubble = cx.part("div", node, "bubble");
        bubble.base_style_ref(&BUBBLE).attr("data-bubble", lit(""));
        // Markdown when asked, or by default when the Markdown kit can draw it. It's
        // redrawn in the browser as the content changes, so a streamed reply formats as
        // it comes in.
        let markdown = match cx.prop(node, "markdown") {
            Some(Json::Null) | None => cx.has_component("ui-markdown"),
            Some(v) => irender_core::expr::truthy(&v),
        };
        if markdown && !cx.has_component("ui-markdown") {
            return Err(RenderError::new(node, "`markdown` needs irender-markdown-kit"));
        }
        let content = node.prop("content");
        if let (Some(c), false) = (content, markdown) {
            bubble.text(c);
        }
        cx.open(&bubble, node)?;
        if let (Some(c), true) = (content, markdown) {
            let mut props = vec![("text", c.clone())];
            if let Some(s) = node.prop("streaming") {
                props.push(("streaming", s.clone()));
            }
            let mut md = synthetic(node, "ui-markdown", props, Vec::new(), Vec::new());
            md.style = irender_core::StyleBlock::from_pairs(&[("color", "inherit"), ("font-size", "inherit"), ("line-height", "inherit")]);
            cx.render(&md)?;
        }
        cx.children(node)?;
        cx.close("div");
        // Markup can do anything a script can, so a document that may not add scripts
        // may not show it either.
        if (node.prop("html").is_some() || node.prop("ui").is_some()) && !cx.policy().blocked_tags.contains("script") {
            cx.global_js("ui-message-html", HTML_SCRIPT);
            let render = cx.prop(node, "render").unwrap_or(Json::Null);
            // The markup and the UI go to the behaviour, not into attributes: from state, as
            // the expression that reads them (`message.html`), so a long conversation keeps
            // them once, in state. A `ui` given here is sent as its JSON text (its `{{ }}`
            // are its own document's).
            let live = |v: &Val| if cx.is_reactive(v) { json!({ "$irender": cx.val_js(v) }) } else { cx.eval(v) };
            let ui_text = |v: Json| match v {
                Json::Null | Json::String(_) => v,
                other => json!(other.to_string()),
            };
            let mut config = json!({ "browser": render.get("browser"), "url": render.get("url") });
            if let Some(html) = node.prop("html").map(live).filter(|h| !h.is_null()) {
                config["html"] = html;
            }
            if let Some(u) = node.prop("ui").map(|v| if cx.is_reactive(v) { live(v) } else { ui_text(cx.eval(v)) }).filter(|u| !u.is_null()) {
                config["ui"] = u;
            }
            let mut ui = cx.part("div", node, "ui");
            ui.base_style_ref(&MESSAGE_UI).attr("data-ui", lit("")).behavior("ui-message-html", config);
            cx.open(&ui, node)?;
            cx.close("div");
        }
        extra(cx, node, "sources", "ui-sources", "items")?;
        actions(cx, node)?;
        if node.prop("replies").is_some() {
            thread(cx, node)?;
        }
        cx.close("div");
        cx.close("div");
        Ok(())
    }
}

const ACTIONS: &[(&str, &str)] = &[
    ("copy", r#"<path d="M5.5 5.5h8v8h-8zM10.5 2.5h-8v8"/>"#),
    ("retry", r#"<path d="M13 8a5 5 0 1 1-1.6-3.7M13 2.5v3h-3"/>"#),
    ("edit", r#"<path d="M11 2.8 13.2 5 5.5 12.7 2.5 13.5l.8-3zM9.5 4.3l2.2 2.2"/>"#),
    ("up", r#"<path d="M5 7.5 8 2.5c1 0 1.7.8 1.5 1.8L9 6.5h3.2c.8 0 1.4.8 1.2 1.6l-.9 4c-.1.6-.6 1-1.2 1H5zM5 7.5H2.8v5.6H5"/>"#),
    ("down", r#"<path d="M11 8.5 8 13.5c-1 0-1.7-.8-1.5-1.8L7 9.5H3.8c-.8 0-1.4-.8-1.2-1.6l.9-4c.1-.6.6-1 1.2-1H11zM11 8.5h2.2V2.9H11"/>"#),
];

static MESSAGE_ACTIONS: LazyLock<StyleBlock> = LazyLock::new(|| {
    StyleBlock::from_pairs(&[("display", "flex"), ("gap", gap!(2)), ("margin-top", gap!(2)), ("opacity", "0.75")])
        .nest("& button", crate::widget::tool())
        .nest("& button:hover", StyleBlock::from_pairs(&[("background", SUBTLE), ("color", TEXT)]))
        .nest("& button:focus-visible", crate::forms::focus_ring())
        .nest("& button[aria-pressed=true]", StyleBlock::from_pairs(&[("color", PRIMARY), ("background", SUBTLE)]))
        // Asking again and rating are for replies; editing, for your own.
        .nest("[data-role=user] > [data-body] > & :is([data-act=retry], [data-act=up], [data-act=down])", StyleBlock::from_pairs(&[("display", "none")]))
        .nest("[data-role=assistant] > [data-body] > & [data-act=edit]", StyleBlock::from_pairs(&[("display", "none")]))
        .nest("[data-role=system] > [data-body] > &", StyleBlock::from_pairs(&[("display", "none")]))
});

/// The buttons under a message.
fn actions(cx: &mut RenderCx<'_>, node: &Node) -> Result<(), RenderError> {
    let wanted = server_array(cx, node, "actions")?;
    if wanted.is_empty() {
        return Ok(());
    }
    cx.global_js("ui-message-actions", ACTIONS_SCRIPT);
    let mut bar = Element::new("div");
    bar.base_style_ref(&MESSAGE_ACTIONS).attr("data-actions", true).attr("role", "group").attr("aria-label", cx.label("Message actions")).behavior("ui-message-actions", json!({}));
    if let Some(id) = node.prop("messageId") {
        bar.attr("data-message", id.clone());
    }
    cx.open(&bar, node)?;
    for w in wanted {
        let w = irender_core::expr::stringify(&w);
        let Some((name, icon)) = ACTIONS.iter().find(|(n, _)| *n == w) else {
            return Err(RenderError::new(node, format!("`actions` are copy, retry, edit, up and down, not `{w}`")));
        };
        let label = match *name {
            "copy" => cx.label("Copy"),
            "retry" => cx.label("Try again"),
            "edit" => cx.label("Edit"),
            "up" => cx.label("Good reply"),
            _ => cx.label("Bad reply"),
        };
        let mut b = Element::new("button");
        b.attr("type", "button").attr("data-act", name.to_string()).attr("aria-label", label.clone()).attr("title", label);
        if matches!(*name, "up" | "down")
            && let Some(f) = node.prop("feedback")
        {
            b.attr("aria-pressed", expr_val(bin(BinOp::Eq, val_expr(f), Expr::Lit(json!(name)))));
        }
        cx.open(&b, node)?;
        cx.markup(&format!(r#"<svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{icon}</svg>"#));
        cx.close("button");
    }
    cx.close("div");
    Ok(())
}

/// What goes with a message (its files, its sources), drawn while it has any.
fn extra(cx: &mut RenderCx<'_>, node: &Node, prop: &str, kind: &str, items: &str) -> Result<(), RenderError> {
    let Some(v) = node.prop(prop) else { return Ok(()) };
    branch(cx, v, |cx| cx.render(&synthetic(node, kind, vec![(items, v.clone())], Vec::new(), Vec::new())))
}

/// The message's replies, folded away behind `N replies` while there are any.
fn thread(cx: &mut RenderCx<'_>, node: &Node) -> Result<(), RenderError> {
    let replies = items(cx, node, "replies")?;
    let count = length(node, "replies", replies.0.len(), replies.1)?;
    // The count follows state: its text, split around `{n}`, stays fixed. The server knows
    // only one and other, so a language's other forms show as `other`.
    let many = cx.label("{n} replies");
    let (before, after) = many.split_once("{n}").unwrap_or((&many, ""));
    let summary = expr_val(cond(
        bin(BinOp::Eq, count.clone(), num(1)),
        Expr::Lit(json!(cx.label_count("{n} reply", "{n} replies", 1.0))),
        bin(BinOp::Add, bin(BinOp::Add, Expr::Lit(json!(before)), count.clone()), Expr::Lit(json!(after))),
    ));
    let any = expr_val(bin(BinOp::Gt, count, num(0)));
    let open = cx.prop(node, "open").is_some_and(|o| irender_core::expr::truthy(&o));
    branch(cx, &any, |cx| {
        let mut details = cx.part("details", node, "thread");
        details.base_style_ref(&THREAD);
        if open {
            details.attr("open", lit(true));
        }
        cx.open(&details, node)?;
        cx.open(Element::new("summary").text(&summary), node)?;
        cx.close("summary");
        let mut list = cx.part("div", node, "replies");
        list.base_style_ref(&REPLIES);
        let key = expr_val(field_or(REPLY, "id", path(&[REPLY_INDEX])));
        let reply = item_message(node, REPLY, false);
        each_item(cx, node, list, replies, REPLY, REPLY_INDEX, &key, |cx| cx.render(&reply))?;
        cx.close("div");
        cx.close("details");
        Ok(())
    })
}

// ---------------------------------------------------------------- typing indicator

pub struct TypingIndicator;

const TYPING_PROPS: &[PropDef] =
    &[PropDef::new("label", PropKind::Any, "What's happening, for screen readers; default `Typing`")];

static TYPING: LazyLock<StyleBlock> = LazyLock::new(|| {
    let dot = |delay: &str| StyleBlock::from_pairs(&[("animation-delay", delay)]);
    StyleBlock::from_pairs(&[("display", "inline-flex"), ("align-items", "center"), ("gap", gap!(4)), ("height", "1.5em")])
        .nest(
            "& > span",
            StyleBlock::from_pairs(&[
                ("width", "6px"),
                ("height", "6px"),
                ("border-radius", "999px"),
                ("background", "currentColor"),
                ("opacity", "0.4"),
                ("animation", "ui-typing 1.2s ease-in-out infinite"),
            ]),
        )
        .nest("& > span:nth-child(2)", dot(".15s"))
        .nest("& > span:nth-child(3)", dot(".3s"))
        .nest("@media (prefers-reduced-motion: reduce)", StyleBlock::from_pairs(&[]).nest("& > span", StyleBlock::from_pairs(&[("animation-duration", "3s")])))
});

impl Component for TypingIndicator {
    fn name(&self) -> &'static str {
        "ui-typing-indicator"
    }
    fn info(&self) -> ComponentInfo {
        ComponentInfo {
            doc: "Three bouncing dots that say a reply is on its way. Takes the text colour.",
            props: TYPING_PROPS,
            parts: &[],
            children: false,
            open_props: false,
        }
    }
    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        cx.global_css("ui-typing", BOUNCE);
        let mut el = cx.element("span", node);
        el.base_style_ref(&TYPING).attr("role", "status");
        el.attr("aria-label", node.prop("label").cloned().unwrap_or_else(|| lit(cx.label("Typing"))));
        cx.open(&el, node)?;
        for _ in 0..3 {
            cx.open(&Element::new("span"), node)?;
            cx.close("span");
        }
        cx.close("span");
        Ok(())
    }
}

// ---------------------------------------------------------------- conversation

pub struct Conversation;

const CONVERSATION_PROPS: &[PropDef] = &[
    PropDef::new("messages", PropKind::Any, "Array of messages, after any children. From state, like `{{ messages }}`, it redraws as it changes"),
    PropDef::new("typing", PropKind::Any, "Show a typing indicator after the last message, e.g. `{{ waiting }}`"),
    PropDef::new("render", PropKind::Any, "How messages' `ui` without `html` is rendered: `{ browser, url }`, as on `ui-message`"),
    PropDef::new("markdown", PropKind::Bool, "Show messages as Markdown, as on `ui-message` (default: when irender-markdown-kit is registered)"),
    PropDef::new("assistant", PropKind::Any, "The typing indicator's sender: `{ name, avatar, initials }`"),
    PropDef::new("empty", PropKind::Any, "Text shown while `messages` is empty"),
    PropDef::new("label", PropKind::Any, "Names the conversation for screen readers (default `Conversation`)"),
    PropDef::new("height", PropKind::Any, "Number (px) or CSS length"),
    PropDef::new("maxHeight", PropKind::Any, "Number (px) or CSS length: grows with the messages up to this"),
    PropDef::new("actions", PropKind::Any, "Buttons under each message: `[copy, retry, edit, up, down]`; see `ui-message`"),
];

static CONVERSATION: LazyLock<StyleBlock> = LazyLock::new(|| {
    StyleBlock::from_pairs(&[("position", "relative"), ("display", "flex"), ("flex-direction", "column"), ("min-height", "0"), ("color", TEXT)])
});
static LOG: LazyLock<StyleBlock> = LazyLock::new(|| {
    StyleBlock::from_pairs(&[
        ("flex", "1 1 auto"),
        ("min-height", "0"),
        ("display", "flex"),
        ("flex-direction", "column"),
        ("gap", gap!(16)),
        ("padding", pad!(16)),
        ("overflow-y", "auto"),
        ("overscroll-behavior", "contain"),
        ("scrollbar-width", "thin"),
        ("scrollbar-color", "color-mix(in srgb, var(--color-text) 25%, transparent) transparent"),
    ])
    .nest(":focus-visible", StyleBlock::from_pairs(&[("outline", "none"), ("box-shadow", "inset 0 0 0 2px var(--color-ring, var(--color-muted))")]))
});
static MESSAGES: LazyLock<StyleBlock> = LazyLock::new(|| StyleBlock::from_pairs(&[("display", "contents")]));
static EMPTY: LazyLock<StyleBlock> = LazyLock::new(|| {
    StyleBlock::from_pairs(&[("margin", "auto"), ("padding", pad!(24)), ("color", MUTED), ("font-size", fs!(14)), ("text-align", "center")])
});
static LATEST: LazyLock<StyleBlock> = LazyLock::new(|| {
    StyleBlock::from_pairs(&[
        ("position", "absolute"),
        // Centred: the same either way.
        ("left", "50%"),
        ("bottom", pad!(12)),
        ("transform", "translateX(-50%)"),
        ("display", "inline-flex"),
        ("align-items", "center"),
        ("justify-content", "center"),
        ("width", "32px"),
        ("height", "32px"),
        ("padding", "0"),
        ("border", "var(--border-width, 1px) solid var(--color-border)"),
        ("border-radius", "999px"),
        ("background", SURFACE),
        ("color", TEXT),
        ("box-shadow", "0 4px 12px rgb(0 0 0 / 0.12)"),
        ("cursor", "pointer"),
    ])
    .nest("&[hidden]", StyleBlock::from_pairs(&[("display", "none")]))
    .nest(":focus-visible", StyleBlock::from_pairs(&[("outline", "2px solid var(--color-ring, var(--color-muted))"), ("outline-offset", "2px")]))
});

impl Component for Conversation {
    fn name(&self) -> &'static str {
        "ui-conversation"
    }
    fn info(&self) -> ComponentInfo {
        ComponentInfo {
            doc: "A scrolling chat log that keeps to its latest message as messages arrive, unless you've scrolled up to read; \
                  then a button jumps back down. Children are `ui-message`s, followed by `messages`. Its `parts.bubble`, \
                  `parts.avatar` and so on style the messages drawn from `messages`.",
            props: CONVERSATION_PROPS,
            parts: &["log", "empty", "latest", "avatar", "body", "meta", "bubble", "ui", "thread", "replies"],
            children: true,
            open_props: false,
        }
    }
    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        let mut sizing = StyleBlock::new();
        for (prop, property) in [("height", "height"), ("maxHeight", "max-height")] {
            if let Some(v) = node.prop(prop)
                && let Some(v) = cx.style_value(node, property, v)?
            {
                sizing.push(property, v);
            }
        }
        cx.global_js("ui-conversation", CONVERSATION_SCRIPT);
        let mut el = cx.element("div", node);
        el.base_style_ref(&CONVERSATION).base_style(sizing).behavior("ui-conversation", json!({}));
        cx.open(&el, node)?;

        let mut log = cx.part("div", node, "log");
        log.base_style_ref(&LOG)
            .attr("role", "log")
            .attr("aria-label", node.prop("label").cloned().unwrap_or_else(|| lit(cx.label("Conversation"))))
            .attr("tabindex", "0")
            .attr("data-log", lit(""));
        cx.open(&log, node)?;
        cx.children(node)?;
        if node.prop("messages").is_some() {
            let messages = items(cx, node, "messages")?;
            let count = length(node, "messages", messages.0.len(), messages.1)?;
            let key = expr_val(field_or(MESSAGE, "id", path(&[MESSAGE_INDEX])));
            let message = item_message(node, MESSAGE, true);
            let mut list = Element::new("div");
            list.base_style_ref(&MESSAGES);
            each_item(cx, node, list, messages, MESSAGE, MESSAGE_INDEX, &key, |cx| cx.render(&message))?;
            cx.close("div");
            if let Some(text) = node.prop("empty") {
                branch(cx, &expr_val(Expr::Unary(UnOp::Not, Box::new(count))), |cx| {
                    let mut empty = cx.part("div", node, "empty");
                    empty.base_style_ref(&EMPTY).text(text);
                    cx.open(&empty, node)?;
                    cx.close("div");
                    Ok(())
                })?;
            }
        }
        if let Some(typing) = node.prop("typing") {
            let who = |f: &str| match cx.prop(node, "assistant") {
                Some(a) => lit(a.get(f).cloned().unwrap_or(Json::Null)),
                None => lit(Json::Null),
            };
            let props: Vec<(&str, Val)> =
                ["name", "avatar", "initials"].into_iter().map(|f| (f, who(f))).chain([("role", lit("assistant"))]).collect();
            let mut shell = synthetic(node, "ui-message", props, Vec::new(), Vec::new());
            shell.parts = node.parts.clone();
            shell.children = vec![synthetic(node, "ui-typing-indicator", Vec::new(), Vec::new(), Vec::new())];
            branch(cx, typing, |cx| cx.render(&shell))?;
        }
        cx.close("div");

        let mut latest = cx.part("button", node, "latest");
        latest
            .base_style_ref(&LATEST)
            .attr("type", "button")
            .attr("aria-label", cx.label("Scroll to the latest message"))
            .attr("hidden", lit(true))
            .attr("data-latest", lit(""))
            .text(lit("↓"));
        cx.open(&latest, node)?;
        cx.close("button");
        cx.close("div");
        Ok(())
    }
}

// ---------------------------------------------------------------- chat input

pub struct ChatInput;

const CHAT_INPUT_PROPS: &[PropDef] = &[
    PropDef::new("messages", PropKind::StateKey, "State key of the messages array: sending appends the user's message, and the reply")
        .required(),
    PropDef::new(
        "endpoint",
        PropKind::Any,
        "URL to POST `{ messages }` to. The reply may be JSON (a message, or `{ content }`), plain text, or server-sent \
         events, which stream into the reply as they arrive",
    ),
    PropDef::new("body", PropKind::Any, "More to send with each request, beside `messages`, e.g. `{ model: \"{{ model }}\" }`; may use state"),
    PropDef::new(
        "history",
        PropKind::Any,
        "What of the conversation goes to `endpoint`: `{ last: 20, fields: [role, content] }`, the last messages only, and only those fields of each (default: all of it)",
    ),
    PropDef::new("headers", PropKind::Any, "Request headers, e.g. `{ authorization: \"Bearer {{ token }}\" }`; may use state"),
    PropDef::new("bindFiles", PropKind::StateKey, "State key of files to send with the next message (a `ui-file-upload`'s, or a `ui-attachment`'s): they become its `attachments`, and the key is emptied"),
    PropDef::new("bind", PropKind::StateKey, "State key holding the text being written"),
    PropDef::new("waiting", PropKind::StateKey, "State key set true from sending until the reply starts: give it to the conversation's `typing`"),
    PropDef::new(
        "threads",
        PropKind::StateKey,
        "State key of an array of threads, `{ id, title, messages }`: the messages live in them, and `messages` shows the current \
         one's. Needs `thread`",
    ),
    PropDef::new("thread", PropKind::StateKey, "State key of the current thread's id; null for a new one, started by the first message"),
    PropDef::new("placeholder", PropKind::Any, "Default `Send a message…`"),
    PropDef::new("label", PropKind::Any, "Names the text box for screen readers (default `Message`)"),
    PropDef::new("suggestions", PropKind::Any, "Prompts shown while the conversation is empty; clicking one sends it"),
    PropDef::new("disabled", PropKind::Any, "Boolean or expression"),
];

static CHAT_INPUT: LazyLock<StyleBlock> = LazyLock::new(|| {
    StyleBlock::from_pairs(&[("display", "grid"), ("gap", gap!(8)), ("margin", "0")])
        .nest(
            "& > [data-try-again]",
            StyleBlock::from_pairs(&[("justify-self", "center"), ("display", "inline-flex"), ("align-items", "center"), ("gap", gap!(6)), ("padding", pad!(6, 12)), ("border", "var(--border-width, 1px) solid var(--color-border)"), ("border-radius", "999px"), ("background", SURFACE), ("color", TEXT), ("font", "inherit"), ("font-size", fs!(13)), ("cursor", "pointer")]),
        )
        .nest("& > [data-try-again]:hover", StyleBlock::from_pairs(&[("background", SUBTLE)]))
        .nest("& > [data-try-again]:focus-visible", crate::forms::focus_ring())
});
static SUGGESTIONS: LazyLock<StyleBlock> = LazyLock::new(|| {
    StyleBlock::from_pairs(&[("display", "flex"), ("flex-wrap", "wrap"), ("gap", gap!(8))])
        .nest("&[hidden]", StyleBlock::from_pairs(&[("display", "none")]))
        .nest(
            "& > button",
            StyleBlock::from_pairs(&[
                ("padding", pad!(6, 12)),
                ("border", "var(--border-width, 1px) solid var(--color-border)"),
                ("border-radius", "999px"),
                ("background", SURFACE),
                ("color", TEXT),
                ("font", "inherit"),
                ("font-size", fs!(13)),
                ("cursor", "pointer"),
                ("transition", "background-color .15s"),
            ]),
        )
        .nest("& > button:hover", StyleBlock::from_pairs(&[("background", SUBTLE)]))
        .nest("& > button:focus-visible", StyleBlock::from_pairs(&[("outline", "2px solid var(--color-ring, var(--color-muted))"), ("outline-offset", "2px")]))
});
static BOX: LazyLock<StyleBlock> = LazyLock::new(|| {
    crate::on_background(StyleBlock::from_pairs(&[
        ("display", "grid"),
        ("gap", gap!(8)),
        ("padding", pad!(8)),
        ("border", "var(--border-width, 1px) solid var(--color-border)"),
        ("border-radius", "var(--radius-card, var(--radius-lg))"),
        ("--ui-bg", BG_CARD),
        ("background", BG_CARD),
        ("box-shadow", "var(--elevation-control, 0 1px 2px rgb(0 0 0 / 0.05))"),
        ("transition", "box-shadow .15s, border-color .15s"),
    ]), "card")
    .nest(
        ":focus-within",
        StyleBlock::from_pairs(&[
            ("border-color", RING),
            ("box-shadow", "0 0 0 3px color-mix(in srgb, var(--color-ring, var(--color-muted)) 50%, transparent)"),
        ]),
    )
});
static TEXTBOX: LazyLock<StyleBlock> = LazyLock::new(|| {
    StyleBlock::from_pairs(&[
        ("box-sizing", "border-box"),
        ("width", "100%"),
        ("min-height", ctl!(40)),
        ("max-height", "200px"),
        ("padding", pad!(4, 6)),
        ("border", "0"),
        ("outline", "none"),
        ("resize", "none"),
        ("field-sizing", "content"),
        ("background", "transparent"),
        ("color", TEXT),
        ("font", "inherit"),
        ("font-size", fs!(14)),
        ("line-height", "1.5"),
    ])
    .nest("::placeholder", StyleBlock::from_pairs(&[("color", MUTED)]))
    .nest(":disabled", StyleBlock::from_pairs(&[("cursor", "not-allowed"), ("opacity", "0.5")]))
});
static TOOLBAR: LazyLock<StyleBlock> =
    LazyLock::new(|| StyleBlock::from_pairs(&[("display", "flex"), ("align-items", "center"), ("gap", gap!(4))]));
static SEND: LazyLock<StyleBlock> = LazyLock::new(|| {
    StyleBlock::from_pairs(&[
        ("display", "inline-flex"),
        ("align-items", "center"),
        ("justify-content", "center"),
        ("flex-shrink", "0"),
        ("width", "32px"),
        ("height", "32px"),
        ("margin-inline-start", "auto"),
        ("padding", "0"),
        ("border", "0"),
        ("border-radius", "999px"),
        ("background", PRIMARY_FILL),
        ("color", ON_PRIMARY),
        ("font-size", fs!(16)),
        ("cursor", "pointer"),
    ])
    .nest(":disabled", StyleBlock::from_pairs(&[("opacity", "0.4"), ("cursor", "default")]))
    .nest(":focus-visible", StyleBlock::from_pairs(&[("outline", "2px solid var(--color-ring, var(--color-muted))"), ("outline-offset", "2px")]))
    .nest("& > span", StyleBlock::from_pairs(&[("display", "inline-flex")]))
    // One glyph shows at a time: send, or stop while a reply streams in.
    .nest("&:not([data-streaming]) > [data-stop], &[data-streaming] > [data-send]", StyleBlock::from_pairs(&[("display", "none")]))
});

impl Component for ChatInput {
    fn name(&self) -> &'static str {
        "ui-chat-input"
    }
    fn info(&self) -> ComponentInfo {
        ComponentInfo {
            doc: "The box a chat message is written in. Enter sends and Shift+Enter starts a new line. Sending appends \
                  `{ id, role: user, content }` to `messages`, runs the document's `on.send` actions, and with `endpoint` \
                  asks it for the reply, streaming it into a new assistant message; while it streams, the send button stops \
                  it. With `threads` and `thread` it keeps a list of conversations. A `call` of `chat.send` sends `args.text` (or \
                  what's in the box), e.g. what a `ui-voice-input` heard. Children go in the toolbar, left of the send button.",
            props: CHAT_INPUT_PROPS,
            parts: &["suggestions", "box", "input", "toolbar", "send"],
            children: true,
            open_props: false,
        }
    }
    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        let Some(messages) = cx.prop_string(node, "messages") else {
            return Err(RenderError::new(node, "`ui-chat-input` needs `messages`"));
        };
        let suggestions = server_array(cx, node, "suggestions")?;
        let (threads, thread) = (cx.prop_string(node, "threads"), cx.prop_string(node, "thread"));
        if threads.is_some() != thread.is_some() {
            return Err(RenderError::new(node, "`threads` and `thread` go together"));
        }
        // `history`: the last messages only, and only some of their fields.
        let history = match cx.prop(node, "history") {
            None | Some(Json::Null) => Json::Null,
            Some(Json::Object(h)) => {
                let last = match h.get("last") {
                    None | Some(Json::Null) => None,
                    Some(n) => Some(n.as_u64().filter(|n| *n > 0).ok_or_else(|| RenderError::new(node, "`history.last` is how many messages to send: a whole number, 1 or more"))?),
                };
                let fields = match h.get("fields") {
                    None | Some(Json::Null) => None,
                    Some(Json::Array(f)) if !f.is_empty() && f.iter().all(Json::is_string) => Some(f.clone()),
                    Some(_) => return Err(RenderError::new(node, "`history.fields` lists the fields sent of each message, e.g. `[role, content]`")),
                };
                if let Some(k) = h.keys().find(|k| *k != "last" && *k != "fields") {
                    return Err(RenderError::new(node, format!("`history` has `last` and `fields`, not `{k}`")));
                }
                json!({ "last": last, "fields": fields })
            }
            Some(_) => return Err(RenderError::new(node, "`history` is `{ last, fields }`")),
        };
        let mut config = json!({
            "messages": messages,
            "endpoint": cx.prop_string(node, "endpoint"),
            "body": node.prop("body").map(|b| crate::data_table::dynamic(cx, node, "body", b)).transpose()?,
            "headers": node.prop("headers").map(|b| crate::data_table::dynamic(cx, node, "headers", b)).transpose()?,
            "files": cx.prop_string(node, "bindFiles"),
            "bind": cx.prop_string(node, "bind"),
            "waiting": cx.prop_string(node, "waiting"),
            "threads": threads,
            "thread": thread,
        });
        if !history.is_null() {
            config["history"] = history;
        }
        crate::widget::kit(cx);
        cx.global_js("ui-chat-input", INPUT_SCRIPT);
        let mut form = cx.element("form", node);
        form.base_style_ref(&CHAT_INPUT).behavior("ui-chat-input", config);
        cx.open(&form, node)?;

        if !suggestions.is_empty() {
            let mut row = cx.part("div", node, "suggestions");
            row.base_style_ref(&SUGGESTIONS).attr("data-suggestions", lit(""));
            cx.open(&row, node)?;
            for s in &suggestions {
                let mut b = Element::new("button");
                b.attr("type", "button").attr("data-suggestion", lit("")).text(lit(irender_core::expr::stringify(s)));
                cx.open(&b, node)?;
                cx.close("button");
            }
            cx.close("div");
        }

        let mut bx = cx.part("div", node, "box");
        bx.base_style_ref(&BOX);
        cx.open(&bx, node)?;
        let mut input = cx.part("textarea", node, "input");
        input
            .base_style_ref(&TEXTBOX)
            .attr("rows", lit(1))
            .attr("placeholder", node.prop("placeholder").cloned().unwrap_or_else(|| lit(cx.label("Send a message…"))))
            .attr("aria-label", node.prop("label").cloned().unwrap_or_else(|| lit(cx.label("Message"))))
            .attr("data-input", lit(""));
        if let Some(d) = node.prop("disabled") {
            input.attr("disabled", d.clone());
        }
        if let Some(key) = cx.prop_string(node, "bind") {
            // Initial text only: the runtime keeps the value in sync from then on.
            input.text(lit(cx.lookup(std::slice::from_ref(&key))));
            input.bind(key);
        }
        cx.open(&input, node)?;
        cx.close("textarea");

        let mut toolbar = cx.part("div", node, "toolbar");
        toolbar.base_style_ref(&TOOLBAR);
        cx.open(&toolbar, node)?;
        cx.children(node)?;
        let mut send = cx.part("button", node, "send");
        send.base_style_ref(&SEND).attr("type", "submit").attr("aria-label", cx.label("Send")).attr("data-send-button", lit(""));
        if let Some(d) = node.prop("disabled") {
            send.attr("disabled", d.clone());
        }
        cx.open(&send, node)?;
        // The send arrow from the icon kit when it's registered.
        let arrow = crate::icon_name(cx, &lit("arrow-up"));
        let mut glyph = Element::new("span");
        glyph.attr("data-send", lit("")).attr("aria-hidden", "true");
        if arrow.is_none() {
            glyph.text(lit("↑"));
        }
        cx.open(&glyph, node)?;
        if let Some(n) = arrow {
            crate::icon_kit(cx, node, &n, 16)?;
        }
        cx.close("span");
        let mut stop = Element::new("span");
        stop.attr("data-stop", lit("")).attr("aria-hidden", "true").text(lit("■"));
        cx.open(&stop, node)?;
        cx.close("span");
        cx.close("button");
        cx.close("div");
        cx.close("div");
        cx.close("form");
        Ok(())
    }
}

// ---------------------------------------------------------------- message UI

/// A message's `ui` as a document: a node becomes a document's root, and a document
/// gets `version: 1` if it has none.
pub fn ui_document(ui: &Json) -> Json {
    match ui {
        Json::Object(o) if o.contains_key("root") => {
            let mut doc = o.clone();
            doc.entry("version").or_insert(json!(1));
            Json::Object(doc)
        }
        node => json!({ "version": 1, "root": node }),
    }
}

/// Renders a message's `ui` (a document or a node) as markup for its `html`: the one
/// function behind the CLI, a server's render endpoint and the browser renderer
/// (irender-wasm), so all three give the same result. `prepare` adds what the kits
/// need before resolving, e.g. their themes:
/// `|doc| { irender_ui_kit::apply_theme(doc); irender_chart_kit::apply_theme(doc); }`.
/// Use an engine with the untrusted policy for UI a model wrote.
pub fn render_ui(engine: &irender_html::Engine, ui: &Json, prepare: impl FnOnce(&mut irender_core::Document)) -> Result<String, String> {
    let mut doc = irender_core::parse(&ui_document(ui).to_string(), irender_core::Format::Json).map_err(|d| d.to_string())?;
    prepare(&mut doc);
    let ir = engine.resolve(&doc).map_err(|d| d.to_string())?;
    Ok(engine.render_embedded(&ir, &Json::Object(Default::default())).map_err(|e| e.to_string())?.embedded())
}

/// Renders the `ui` of every message in `doc`'s state into its `html`, which
/// `ui-message` shows. A message is an object with a `role` and a `ui`: an iRender
/// document or node, so a reply can be a form, a chart or a gallery rather than text.
/// Messages may sit anywhere in state, e.g. in threads. `render` turns a `ui` into
/// markup, usually with [`render_ui`]. Messages that already have `html`
/// are left alone. Errors name the message's place in state.
pub fn render_message_ui(
    doc: &mut irender_core::Document,
    mut render: impl FnMut(&Json) -> Result<String, String>,
) -> Result<(), String> {
    fn walk(v: &mut Json, at: &str, render: &mut dyn FnMut(&Json) -> Result<String, String>) -> Result<(), String> {
        match v {
            Json::Array(items) => {
                for (i, item) in items.iter_mut().enumerate() {
                    walk(item, &format!("{at}[{i}]"), render)?;
                }
            }
            Json::Object(o) => {
                if o.contains_key("role") && o.get("ui").is_some_and(Json::is_object) && !o.contains_key("html") {
                    let html = render(&o["ui"]).map_err(|e| format!("{at}.ui: {e}"))?;
                    o.insert("html".into(), json!(html));
                }
                for (k, v) in o.iter_mut() {
                    if k != "ui" {
                        walk(v, &format!("{at}.{k}"), render)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
    for (key, value) in doc.state.iter_mut() {
        walk(value, &format!("state.{key}"), &mut render)?;
    }
    Ok(())
}
