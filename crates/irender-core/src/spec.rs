//! The serde model of a config file. Any serde format can produce it.

use crate::{Diagnostics, theme::ThemeSpec};
use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value as Json;
use std::path::Path;

pub const VERSION: u32 = 1;

/// A UI document: theme, initial client state and a tree of nodes.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Document {
    /// Document format version. Currently `1`.
    pub version: u32,
    #[serde(default)]
    pub theme: ThemeSpec,
    /// The document's language, e.g. `es` or `pt-BR`: the page's `lang`, and the plural
    /// rules for `labels`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    /// The kits' interface text in the document's words, keyed by the English: `"Rows per
    /// page": "Filas por página"`, with `{name}` for values, and `{ one, other }` for counts.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub labels: IndexMap<String, Json>,
    /// Makes the pages an installable app; see `irender app`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<crate::app::AppSpec>,
    /// Initial client-side state. Expressions that reference these keys are reactive.
    /// A value may be filled in from the server's render data (`rail: "{{ collapsed }}"`,
    /// `draft: { name: "{{ customer.name }}" }`): those expressions read only the data.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub state: IndexMap<String, Json>,
    /// Actions the page as a whole runs: on `mount`, when the tab is shown again
    /// (`visible`) or hidden (`hidden`), and when the browser goes `online` or `offline`.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub on: IndexMap<String, OneOrMany<ActionSpec>>,
    /// Actions run when a state key changes, whatever changed it (a control, an action,
    /// a component, the host): `$event` is `{ key, value, previous }`.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub watch: IndexMap<String, OneOrMany<ActionSpec>>,
    /// State keys kept in the browser (`localStorage`) and put back when a page with them
    /// opens, before its first update. Pages of one site that remember a key share it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remember: Vec<String>,
    /// State keys kept in the address's hash (`#section=2`): a link opens the page with
    /// them, each change is a step Back goes back over, and Back and Forward set them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub url: Vec<String>,
    /// Named lists of actions, run from anywhere with `{ action: run, name: … }`.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub actions: IndexMap<String, OneOrMany<ActionSpec>>,
    /// What every action of a kind has unless it says otherwise: `submit`'s `headers` and
    /// `on_error`.
    #[serde(default, skip_serializing_if = "Defaults::is_empty")]
    pub defaults: Defaults,
    /// Named subtrees that nodes pull in with `{ "type": "include", "props": { "name": … } }`.
    /// Looked up before the engine's [`Fragments`](crate::Fragments) source.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub fragments: IndexMap<String, NodeSpec>,
    pub root: NodeSpec,
}

/// One element of the UI tree.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NodeSpec {
    /// Component name, e.g. `stack`, `text`, `button`, or `element` for any HTML tag.
    #[serde(rename = "type")]
    pub kind: String,
    /// Component props. Strings may contain `{{ expressions }}`.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub props: IndexMap<String, Json>,
    /// Any HTML attribute (`id`, `aria-*`, `data-*`, …). Wins over attributes the component sets.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub attrs: IndexMap<String, Json>,
    /// Extra class names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub class: Vec<String>,
    /// Any CSS property. Nest `:hover`, `&.x`, `@md`, `@dark` or `@media …` blocks.
    /// Values may use `$theme.tokens` and `{{ expressions }}`.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    #[schemars(with = "IndexMap<String, Json>")]
    pub style: IndexMap<String, Json>,
    /// Attributes, classes and styles for the component's inner elements.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub parts: IndexMap<String, PartSpec>,
    /// DOM event name → action(s).
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub on: IndexMap<String, OneOrMany<ActionSpec>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<NodeSpec>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PartSpec {
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub attrs: IndexMap<String, Json>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub class: Vec<String>,
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub style: IndexMap<String, Json>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum OneOrMany<T> {
    One(T),
    Many(Vec<T>),
}

impl<T> OneOrMany<T> {
    pub fn as_slice(&self) -> &[T] {
        match self {
            OneOrMany::One(t) => std::slice::from_ref(t),
            OneOrMany::Many(v) => v,
        }
    }
}

/// A document's `defaults`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    #[serde(default, skip_serializing_if = "SubmitDefaults::is_empty")]
    pub submit: SubmitDefaults,
}

impl Defaults {
    pub fn is_empty(&self) -> bool {
        self.submit.is_empty()
    }
}

/// What every `submit` in the document has.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SubmitDefaults {
    /// Request headers sent with every `submit`; a submit's own header of the same name wins.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub headers: IndexMap<String, Json>,
    /// Actions run when any `submit` fails, after its own `on_error`, with `response` in
    /// scope: one place to sign in again on a 401 (`when: "{{ response.status == 401 }}"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_error: Option<OneOrMany<ActionSpec>>,
}

impl SubmitDefaults {
    pub fn is_empty(&self) -> bool {
        self.headers.is_empty() && self.on_error.is_none()
    }
}

/// `submit`'s `invalidates`: whole sources, or some of their ids.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Invalidates {
    Sources(Vec<String>),
    Ids(IndexMap<String, Json>),
}

/// A declarative action. Configs never contain code; `call` hands off to the host app.
///
/// Every action takes `when`: an expression, and the action runs only when it's true
/// (`when: "{{ response.status == 401 }}"`).
// `Submit` is the big one; actions are read once, when a document loads.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum ActionSpec {
    /// Set a `state` key to a value (usually an expression). The key may be a path into
    /// an object kept in state (`draft.customer`, `fields[{{ f.key }}]`): the objects on the
    /// way are copied with that field changed.
    SetState {
        key: String,
        value: Json,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<String>,
    },
    /// Go to a URL.
    Navigate {
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<String>,
    },
    /// Save the file at `url` under `name`: the browser fetches it and saves what comes
    /// back, so the name holds for a file on another site too (a link's `download`
    /// doesn't). If it can't read it (another site that doesn't allow this one, CORS, or
    /// no connection), it opens `url` in a new tab instead, as a link would; an error
    /// answer (404, 403) isn't opened.
    Download {
        url: String,
        /// The file's name. Default: the one the server gives (`Content-Disposition`),
        /// else the last part of the address.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        /// Request headers, e.g. `{ authorization: "Bearer {{ token }}" }`. Only these:
        /// `defaults.submit.headers` aren't sent, as the file may be on another site.
        #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
        headers: IndexMap<String, Json>,
        /// Actions run once it's saved, with `response` in scope: `{ ok, status, name,
        /// error, opened }`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on_success: Option<Box<OneOrMany<ActionSpec>>>,
        /// Actions run when it couldn't be saved, with `response` as for `on_success`:
        /// `status` 0 when it couldn't be read (then `opened` says it was opened in a
        /// new tab), else the error answer's. `defaults.submit.on_error` isn't added.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on_error: Option<Box<OneOrMany<ActionSpec>>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<String>,
    },
    /// Send `body` as JSON (or a query string for GET). Optionally store the JSON response in `into`.
    Submit {
        endpoint: String,
        #[serde(default = "default_method")]
        method: String,
        /// An object, sent field by field (`{ qty: "{{ qty }}" }`), or any other value
        /// sent as it is: one expression (`"{{ rows }}"`, a list kept in state goes out
        /// as a bare JSON array) or a list. GET takes an object only.
        #[serde(default = "default_body")]
        body: Json,
        /// Request headers, e.g. `{ x-requested-with: app }`. Values may use `{{ }}`.
        #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
        headers: IndexMap<String, Json>,
        #[serde(default)]
        into: Option<String>,
        /// Records of `ui-data-source`s fetched again once it succeeds: source names
        /// (`[people]`, every record), or ids by source (`{ people: "{{ person.id }}" }`,
        /// an id or a list).
        #[serde(default)]
        invalidates: Option<Invalidates>,
        /// Actions run when the answer is a success (2xx), with `response` in scope:
        /// `{ ok, status, data }`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on_success: Option<Box<OneOrMany<ActionSpec>>>,
        /// Actions run when it fails: an answer that isn't 2xx, or no answer (`status` 0,
        /// and `error` says why), with `response` in scope as for `on_success`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on_error: Option<Box<OneOrMany<ActionSpec>>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<String>,
    },
    /// Dispatch an `irender:call` DOM event with `{ name, args, state }` for the host app to handle.
    Call {
        name: String,
        #[serde(default)]
        args: IndexMap<String, Json>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<String>,
    },
    /// Pause before the next action, e.g. to hide a toast after a few seconds. At most 60 000 ms.
    Wait {
        ms: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<String>,
    },
    /// Pause like `wait`, but start again when the same event comes again meanwhile: the
    /// earlier run stops here, so only the last of a burst (typing) goes on. At most 60 000 ms.
    Debounce {
        ms: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<String>,
    },
    /// Stop the browser doing what it would do with the event: type the key, follow the
    /// link, send the form.
    Prevent {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<String>,
    },
    /// The document's named list of `actions`, as if written here.
    Run {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<String>,
    },
    /// Run `actions`, then again every `every` ms (100 to 3 600 000) while `while` is true
    /// (checked before each round), at most `times` rounds, until the element is gone.
    Repeat {
        every: u64,
        actions: Box<OneOrMany<ActionSpec>>,
        #[serde(default, rename = "while", skip_serializing_if = "Option::is_none")]
        while_: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        times: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<String>,
    },
}

impl ActionSpec {
    /// Its `when`, if it has one.
    pub fn when(&self) -> Option<&str> {
        match self {
            ActionSpec::SetState { when, .. }
            | ActionSpec::Navigate { when, .. }
            | ActionSpec::Download { when, .. }
            | ActionSpec::Submit { when, .. }
            | ActionSpec::Call { when, .. }
            | ActionSpec::Wait { when, .. }
            | ActionSpec::Debounce { when, .. }
            | ActionSpec::Prevent { when }
            | ActionSpec::Run { when, .. }
            | ActionSpec::Repeat { when, .. } => when.as_deref(),
        }
    }
}

fn default_method() -> String {
    "POST".into()
}

fn default_body() -> Json {
    Json::Object(Default::default())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Json,
    #[cfg(feature = "yaml")]
    Yaml,
}

impl Format {
    pub fn from_path(path: &Path) -> Option<Format> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "json" => Some(Format::Json),
            #[cfg(feature = "yaml")]
            "yaml" | "yml" => Some(Format::Yaml),
            _ => None,
        }
    }
}

/// Parses a document. Errors carry the path of the offending field.
pub fn parse(src: &str, format: Format) -> Result<Document, Diagnostics> {
    parse_as(src, format)
}

/// Parses any deserializable type (e.g. a data file) with path-aware errors.
pub fn parse_as<T: DeserializeOwned>(src: &str, format: Format) -> Result<T, Diagnostics> {
    fn diag<E: std::fmt::Display>(e: serde_path_to_error::Error<E>) -> Diagnostics {
        let path = e.path().to_string();
        let path = if path == "." { String::new() } else { path };
        Diagnostics::single(path, e.inner().to_string())
    }
    match format {
        Format::Json => {
            let de = &mut serde_json::Deserializer::from_str(src);
            serde_path_to_error::deserialize(de).map_err(diag)
        }
        #[cfg(feature = "yaml")]
        Format::Yaml => {
            let de = serde_norway::Deserializer::from_str(src);
            serde_path_to_error::deserialize(de).map_err(diag)
        }
    }
}
