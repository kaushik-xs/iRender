//! `ui-stream`: server-sent events into state. Each named event has a rule for how it
//! changes its key: replaced, added to a list (at either end, kept to a length), put in
//! a list by key, taken out of one, or merged into an object. A client behaviour
//! (stream.js) listens. Draws nothing.

use crate::widget;
use irender_core::{ComponentInfo, Node, PropDef, PropKind};
use irender_html::{Component, RenderCx, RenderError};
use serde_json::Value as Json;

pub(crate) const SCRIPT: &str = include_str!("stream.js");

pub struct Stream;

const MODES: &[&str] = &["replace", "append", "prepend", "upsert", "remove", "merge"];

const PROPS: &[PropDef] = &[
    PropDef::new("url", PropKind::Any, "The server-sent events' address, a path or an http(s) URL; may use state (a new one reconnects)").required(),
    PropDef::new("params", PropKind::Any, "Query parameters added to `url`, e.g. `{ channel: \"{{ section }}\" }`; a change reconnects"),
    PropDef::new(
        "events",
        PropKind::Any,
        "Event name → where its data goes: a state key (replaced), or `{ into, mode, key, max, path }`. `mode`: `replace` (default), \
         `append` / `prepend` (to a list, kept to `max`), `upsert` (items replace those with the same `key`, default `id`, or are added), \
         `remove` (items, or their keys, taken out) or `merge` (fields into an object). `path` picks a field of the data first (`payload.items`). \
         `message` is the events without a name",
    )
    .required(),
    PropDef::new("paused", PropKind::Any, "While true it's closed; false again, it reconnects"),
    PropDef::new("withCredentials", PropKind::Bool, "Send cookies to another site's address too (default false)"),
    PropDef::new("bindStatus", PropKind::StateKey, "State key with `connecting`, `live`, `error` or `paused`"),
];

impl Component for Stream {
    fn name(&self) -> &'static str {
        "ui-stream"
    }
    fn info(&self) -> ComponentInfo {
        ComponentInfo {
            doc: "Listens to server-sent events and puts each named event's data into state by its rule. It fires `message` for each \
                  (`$event`: `{ event, data, id }`) and `status` as the connection changes. It reconnects by itself, waiting longer \
                  each time the server refuses. Draws nothing.",
            props: PROPS,
            parts: &[],
            children: false,
            open_props: false,
        }
    }
    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        let mut config = widget::config(cx, node, &["url", "params", "paused"], &["events"], &["bindStatus"])?;
        config.insert("withCredentials".into(), Json::Bool(widget::flag(cx, node, "withCredentials", false)));
        if let Some(u) = node.prop("url").filter(|u| !cx.is_reactive(u)) {
            match cx.eval(u) {
                Json::String(u) if irender_core::Template::is_template(&u) => {}
                Json::String(u) if crate::combobox::safe_search_url(&u) && cx.policy().url_allowed(&u) => {}
                other => return Err(RenderError::new(node, format!("`url` must be a path or an http(s) URL, got `{}`", irender_core::expr::stringify(&other)))),
            }
        }
        let Some(Json::Object(events)) = config.get("events") else {
            return Err(RenderError::new(node, "`events` is `{ name: stateKey }` or `{ name: { into, mode, key, max, path } }`"));
        };
        for (name, rule) in events {
            let at = format!("`events.{name}`");
            let into = match rule {
                Json::String(k) => Some(k.as_str()),
                Json::Object(r) => {
                    if let Some(m) = r.get("mode")
                        && !m.as_str().is_some_and(|m| MODES.contains(&m))
                    {
                        return Err(RenderError::new(node, format!("{at}: `mode` is one of {}", MODES.join(", "))));
                    }
                    for f in r.keys() {
                        if !["into", "mode", "key", "max", "path"].contains(&f.as_str()) {
                            return Err(RenderError::new(node, format!("{at}: unknown field `{f}` (`into`, `mode`, `key`, `max`, `path`)")));
                        }
                    }
                    match r.get("into") {
                        None => None,
                        Some(Json::String(k)) => Some(k.as_str()),
                        Some(_) => return Err(RenderError::new(node, format!("{at}: `into` is a state key"))),
                    }
                }
                _ => return Err(RenderError::new(node, format!("{at} is a state key or `{{ into, mode, key, max, path }}`"))),
            };
            if let Some(k) = into
                && !(k.starts_with(|c: char| c.is_alphabetic() || c == '_') && k.chars().all(|c| c.is_alphanumeric() || c == '_'))
            {
                return Err(RenderError::new(node, format!("{at}: `{k}` isn't a state key")));
            }
        }
        widget::kit(cx);
        cx.global_js("ui-stream", SCRIPT);
        let mut el = cx.element("div", node);
        el.attr("hidden", true).behavior("ui-stream", Json::Object(config));
        cx.open(&el, node)?;
        cx.close("div");
        Ok(())
    }
}
