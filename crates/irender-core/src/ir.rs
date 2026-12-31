//! The validated tree renderers consume.

use crate::{Diagnostics, Labels, StyleBlock, Theme, Val};
use indexmap::IndexMap;
use serde_json::Value as Json;

#[derive(Debug, Clone)]
pub struct Ir {
    pub version: u32,
    pub theme: Theme,
    /// The document's `lang` and `labels`.
    pub labels: Labels,
    /// The document's `app`.
    pub app: Option<crate::AppSpec>,
    pub state: IndexMap<String, Json>,
    /// The state keys whose values are filled in from the render data, and how: the
    /// renderer works them out and puts them in place of `state`'s.
    pub state_from_data: IndexMap<String, Val>,
    /// The document's own `on`, `watch`, `remember` and `url`.
    pub page: PageActions,
    pub root: Node,
    /// Non-fatal problems found while loading.
    pub warnings: Diagnostics,
}

/// What the page does as a whole, apart from its nodes.
#[derive(Debug, Clone, Default)]
pub struct PageActions {
    /// `mount`, `visible`, `hidden`, `online`, `offline`.
    pub on: IndexMap<String, Vec<Action>>,
    /// State key → actions run when it changes.
    pub watch: IndexMap<String, Vec<Action>>,
    pub remember: Vec<String>,
    pub url: Vec<String>,
}

impl PageActions {
    pub fn is_empty(&self) -> bool {
        self.on.is_empty() && self.watch.is_empty() && self.remember.is_empty() && self.url.is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct Node {
    pub kind: String,
    /// Where this node came from, for error messages (`root.children[1]`).
    pub path: String,
    pub props: IndexMap<String, Val>,
    pub attrs: IndexMap<String, Val>,
    pub class: Vec<Val>,
    pub style: StyleBlock,
    pub parts: IndexMap<String, PartStyle>,
    pub on: IndexMap<String, Vec<Action>>,
    pub children: Vec<Node>,
}

impl Node {
    pub fn prop(&self, name: &str) -> Option<&Val> {
        self.props.get(name)
    }
}

#[derive(Debug, Clone, Default)]
pub struct PartStyle {
    pub attrs: IndexMap<String, Val>,
    pub class: Vec<Val>,
    pub style: StyleBlock,
}

// `Submit` is the big one; actions are made once, when a document loads.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub enum Action {
    SetState { key: String, value: Val },
    /// `set_state` with a path into the key's value: each segment a field name or an
    /// index, from the document or an expression.
    SetPath { key: String, path: Vec<Val>, value: Val },
    Navigate { url: Val },
    /// Fetch `url` and save it as `name` (or the name the answer gives); open it if it
    /// can't be read. `on_success` / `on_error` run with `response` (`{ ok, status, name,
    /// error, opened }`) in scope.
    Download { url: Val, name: Option<Val>, headers: IndexMap<String, Val>, on_success: Vec<Action>, on_error: Vec<Action> },
    /// `invalidates`: source → ids (an id or a list), or `true` for all its records.
    /// `on_success` / `on_error` run with `response` (`{ ok, status, data, error }`) in scope.
    Submit {
        endpoint: Val,
        method: String,
        body: Body,
        into: Option<String>,
        invalidates: IndexMap<String, Val>,
        headers: IndexMap<String, Val>,
        on_success: Vec<Action>,
        on_error: Vec<Action>,
    },
    Call { name: String, args: IndexMap<String, Val> },
    Wait { ms: u64 },
    /// A `wait` that a newer run of the same event's actions cuts short.
    Debounce { ms: u64 },
    /// `preventDefault` on the event.
    Prevent,
    /// `actions`, every `every` ms while `while_` holds, at most `times` rounds.
    Repeat { every: u64, actions: Vec<Action>, while_: Option<Val>, times: Option<u64> },
    /// A named list of `actions`, run in its place.
    Seq(Vec<Action>),
    /// `action`, run only when `when` is true.
    When { when: Val, action: Box<Action> },
}

/// What a `submit` sends.
#[derive(Debug, Clone)]
pub enum Body {
    /// An object written out field by field, each field filled in when it runs.
    Fields(IndexMap<String, Val>),
    /// One value sent as it is: an expression (`"{{ rows }}"`) or a list.
    Whole(Val),
}

/// The name `on_success` and `on_error` actions read the answer under.
pub const RESPONSE: &str = "response";

/// The name `on` actions read their event's detail under: what a component's event
/// says (`{{ $event.item.id }}` in `on: { archive: … }`); for the browser's keyboard
/// events `{ key, code, shift, ctrl, alt, meta, repeat }`, and for `input` and `change`
/// `{ value, checked }`; null for others and `mount`. The `$` keeps it apart from state keys.
pub const EVENT: &str = "$event";
