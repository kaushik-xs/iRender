//! Document → IR: validation, expression parsing and token resolution.

use crate::{
    Action, Body, Catalog, ComponentInfo, Diagnostics, Document, Fragments, Ir, Labels, NoFragments, Node, PartStyle,
    Policy, PropDef, PropKind, Severity, StyleBlock, StyleValue, Template, Theme, Val,
    expr::{BinOp, Expr, Part, UnOp},
    params::{self, Params},
    spec::{ActionSpec, Invalidates, NodeSpec, VERSION},
    style::{Decl, is_nested_key, is_unitless, number_to_css, to_kebab},
};
use indexmap::IndexMap;
use serde_json::Value as Json;
use std::borrow::Cow;

/// How deeply nodes may nest, counting the nodes that included fragments add. Deeper
/// trees are rejected so hostile input cannot overflow the stack while rendering.
pub const MAX_DEPTH: usize = 64;

/// The longest a `wait` action may pause.
pub const MAX_WAIT_MS: u64 = 60_000;

/// A `repeat`'s shortest and longest `every`, in ms.
pub const REPEAT_MS: (u64, u64) = (100, 3_600_000);

/// Validates `doc` and produces the IR. All problems are reported together.
pub fn resolve(doc: &Document, catalog: &dyn Catalog, policy: &Policy) -> Result<Ir, Diagnostics> {
    resolve_with(doc, catalog, policy, &NoFragments)
}

/// [`resolve`], with `include` nodes looked up in the document's `fragments` and then
/// in `fragments`.
pub fn resolve_with(
    doc: &Document,
    catalog: &dyn Catalog,
    policy: &Policy,
    fragments: &dyn Fragments,
) -> Result<Ir, Diagnostics> {
    let mut diags = Diagnostics::default();
    if doc.version != VERSION {
        diags.push("version", format!("unsupported version {}, expected {VERSION}", doc.version));
    }
    let (theme, labels) = {
        #[cfg(feature = "tracing")]
        let _span = tracing::debug_span!("irender.resolve.theme").entered();
        (Theme::resolve(&doc.theme, &mut diags), Labels::resolve(doc.lang.as_deref(), &doc.labels, &mut diags))
    };
    if let Some(app) = &doc.app {
        app.check(&mut diags);
        // A service worker answers for every page of its site.
        if policy.blocked_tags.contains("script") {
            diags.push("app", "an untrusted document can't be an app");
        }
    }
    for key in doc.state.keys() {
        if !is_ident(key) {
            diags.push(format!("state.{key}"), "state keys must be identifiers (letters, digits, `_`)");
        }
    }
    let mut r = Resolver {
        catalog,
        policy,
        theme: &theme,
        state: &doc.state,
        named: &doc.actions,
        defaults: &doc.defaults,
        running: Vec::new(),
        in_default_on_error: false,
        checked: std::collections::HashSet::new(),
        local: &doc.fragments,
        fragments,
        including: Vec::new(),
        params: Params::default(),
        slots: Vec::new(),
        depth: 0,
        diags,
    };
    // Fragments are expanded and nodes checked in the same pass.
    let root = {
        #[cfg(feature = "tracing")]
        let _span = tracing::debug_span!("irender.resolve.tree").entered();
        r.node(&doc.root, "root")
    };
    let page = r.page(doc);
    let state_from_data = r.state_from_data(doc);
    r.check_defaults();
    // A list nothing runs is still checked.
    for (name, list) in &doc.actions {
        if r.checked.insert(name.clone()) {
            r.running.push(name.clone());
            r.actions(list, &format!("actions.{name}"));
            r.running.pop();
        }
    }
    if !is_ident_dashed(&doc.actions) {
        r.diags.push("actions", "action list names must be identifiers (letters, digits, `_`, `-`)");
    }
    let diags = r.diags;
    let warnings = Diagnostics(diags.iter().filter(|d| d.severity == Severity::Warning).cloned().collect());
    diags.into_result(Ir {
        version: doc.version,
        theme,
        labels,
        app: doc.app.clone(),
        state: doc.state.clone(),
        state_from_data,
        page,
        root,
        warnings,
    })
}

fn is_ident_dashed(lists: &IndexMap<String, crate::spec::OneOrMany<ActionSpec>>) -> bool {
    lists.keys().all(|k| !k.is_empty() && k.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-'))
}

fn is_ident(s: &str) -> bool {
    s.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && s.chars().all(|c| c.is_alphanumeric() || c == '_')
}

fn json_type(v: &Json) -> &'static str {
    match v {
        Json::Null => "null",
        Json::Bool(_) => "a boolean",
        Json::Number(_) => "a number",
        Json::String(_) => "a string",
        Json::Array(_) => "an array",
        Json::Object(_) => "an object",
    }
}

/// An include's children, waiting for the fragment's `slot`, and the includer's
/// parameters they're resolved with.
struct Slot {
    children: Vec<NodeSpec>,
    path: String,
    params: Params,
    used: bool,
}

struct Resolver<'a> {
    catalog: &'a dyn Catalog,
    policy: &'a Policy,
    theme: &'a Theme,
    state: &'a IndexMap<String, Json>,
    /// The document's named action lists, and those being expanded (to catch cycles).
    named: &'a IndexMap<String, crate::spec::OneOrMany<ActionSpec>>,
    defaults: &'a crate::spec::Defaults,
    running: Vec<String>,
    /// Resolving `defaults.submit.on_error`: a submit in it doesn't get that list again.
    in_default_on_error: bool,
    /// Lists already checked: their problems are reported once, under `actions.<name>`.
    checked: std::collections::HashSet<String>,
    /// The document's own fragments.
    local: &'a IndexMap<String, NodeSpec>,
    fragments: &'a dyn Fragments,
    /// Fragments being expanded, outermost first, to catch include cycles.
    including: Vec<String>,
    /// Parameters of the fragment being resolved (empty outside fragments).
    params: Params,
    /// For each fragment being expanded, innermost last: the children its `include` gave,
    /// for its `slot`s, with where they came from.
    slots: Vec<Slot>,
    depth: usize,
    diags: Diagnostics,
}

/// The events a document's own `on` takes. `keydown` and `keyup` are the whole page's
/// keys, wherever the focus is (`$event.key`).
pub const PAGE_EVENTS: &[&str] = &["mount", "visible", "hidden", "online", "offline", "keydown", "keyup"];

impl Resolver<'_> {
    /// The document's `defaults`, checked once: what every `submit` gets.
    fn check_defaults(&mut self) {
        let defaults = &self.defaults.submit;
        for (name, v) in &defaults.headers {
            let p = format!("defaults.submit.headers.{name}");
            if !header_name_ok(name) {
                self.diags.push(&p, format!("`{name}` can't be a request header: use letters, digits and `-`, and not one the browser sets (`cookie`, `host`, `origin`, …)"));
            } else if !self.policy.submit_header_allowed(name) {
                self.diags.push(&p, format!("the policy doesn't let a document set the header `{name}` (the host can allow it with `Policy::with_submit_headers([\"{name}\"])`)"));
            }
            self.action_val(v, &p);
        }
        if let Some(list) = &defaults.on_error {
            self.in_default_on_error = true;
            self.actions(list, "defaults.submit.on_error");
            self.in_default_on_error = false;
        }
    }

    /// `state` values with `{{ }}` in them: filled in from the render data when the page
    /// renders. Their names read the data, even one a state key shares (`have: "{{ have }}"`
    /// starts state from the data of that name); state isn't there yet, and nor is `$event`.
    fn state_from_data(&mut self, doc: &Document) -> IndexMap<String, Val> {
        fn templated(v: &Json) -> bool {
            match v {
                Json::String(s) => Template::is_template(s),
                Json::Array(items) => items.iter().any(templated),
                Json::Object(map) => map.values().any(templated),
                _ => false,
            }
        }
        let mut out = IndexMap::new();
        for (key, raw) in &doc.state {
            if !templated(raw) {
                continue;
            }
            let p = format!("state.{key}");
            let Some(val) = self.action_val(raw, &p) else { continue };
            let reads_event = match &val {
                Val::Tpl(t) => t.references(&|r| r == crate::ir::EVENT),
                Val::Lit(_) => false,
            };
            if reads_event {
                self.diags.push(&p, "a state value is filled in from the render data when the page renders, so it can't read `$event`");
                continue;
            }
            out.insert(key.clone(), val);
        }
        out
    }

    /// The document's `on`, `watch`, `remember` and `url`.
    fn page(&mut self, doc: &Document) -> crate::ir::PageActions {
        let mut page = crate::ir::PageActions::default();
        for (event, list) in &doc.on {
            let p = format!("on.{event}");
            if !PAGE_EVENTS.contains(&event.as_str()) {
                self.diags.push(&p, format!("a page's own events are {}", PAGE_EVENTS.iter().map(|e| format!("`{e}`")).collect::<Vec<_>>().join(", ")));
                continue;
            }
            let actions = self.actions(list, &p);
            page.on.insert(event.clone(), actions);
        }
        let declared = |key: &str| doc.state.contains_key(key);
        for (key, list) in &doc.watch {
            let p = format!("watch.{key}");
            if !declared(key) {
                self.diags.push(&p, format!("`{key}` isn't a state key: declare it in `state`"));
                continue;
            }
            let actions = self.actions(list, &p);
            page.watch.insert(key.clone(), actions);
        }
        // What's kept in the browser and the address is the whole site's and page's: a
        // document the host doesn't trust (a chat reply, say) could plant values a trusted
        // page reads, or rewrite the host page's address.
        let untrusted = self.policy.blocked_tags.contains("script");
        for (field, keys, out) in [("remember", &doc.remember, &mut page.remember), ("url", &doc.url, &mut page.url)] {
            if untrusted && !keys.is_empty() {
                self.diags.push(field, format!("an untrusted document can't use `{field}`"));
                continue;
            }
            for (i, key) in keys.iter().enumerate() {
                if !declared(key) {
                    self.diags.push(format!("{field}[{i}]"), format!("`{key}` isn't a state key: declare it in `state`"));
                } else if !out.contains(key) {
                    out.push(key.clone());
                }
            }
        }
        page
    }

    fn node(&mut self, spec: &NodeSpec, path: &str) -> Node {
        if self.depth >= MAX_DEPTH {
            self.diags.push(path, format!("nodes nest more than {MAX_DEPTH} levels deep"));
            return placeholder(path);
        }
        self.depth += 1;
        let node = match spec.kind.as_str() {
            "include" => self.include(spec, path),
            "slot" => {
                self.diags.push(format!("{path}.type"), "a `slot` goes among a fragment's children, where the include's children go");
                placeholder(path)
            }
            // Siblings handle `else` (see `children`); anywhere else nothing comes before it.
            "else" => {
                self.diags.push(format!("{path}.type"), ELSE_PLACEMENT);
                placeholder(path)
            }
            _ => self.component(spec, path),
        };
        self.depth -= 1;
        node
    }

    /// Resolves a node's children. An `else` becomes an `if` whose condition is that
    /// none of the branches before it matched (and its own `when`, for an else-if).
    fn children(&mut self, specs: &[NodeSpec], path: &str) -> Vec<Node> {
        // While a chain is open: "no earlier branch matched", or `None` when a
        // branch's condition was invalid (already reported).
        let mut chain: Option<Option<Expr>> = None;
        let mut out = Vec::with_capacity(specs.len());
        for (i, spec) in specs.iter().enumerate() {
            let p = format!("{path}.children[{i}]");
            if spec.kind == "slot" {
                chain = None;
                out.extend(self.slot(spec, &p));
                continue;
            }
            if spec.kind != "else" {
                let node = self.node(spec, &p);
                chain = (node.kind == "if").then(|| node.prop("when").map(|w| not(to_expr(w))));
                out.push(node);
                continue;
            }
            let Some(earlier) = chain.take() else {
                self.diags.push(format!("{p}.type"), ELSE_PLACEMENT);
                out.push(placeholder(&p));
                continue;
            };
            if !spec.attrs.is_empty()
                || !spec.class.is_empty()
                || !spec.style.is_empty()
                || !spec.parts.is_empty()
                || !spec.on.is_empty()
                || spec.props.keys().any(|k| k != "when")
            {
                self.diags.push(&p, "`else` only takes `props.when` and children");
            }
            let as_if = NodeSpec { kind: "if".into(), props: [("when".to_string(), Json::Bool(true))].into(), ..spec.clone() };
            self.depth += 1;
            let mut node = self.component(&as_if, &p);
            self.depth -= 1;
            let own = spec.props.get("when").and_then(|raw| self.val(raw, &format!("{p}.props.when"))).map(|w| to_expr(&w));
            let when = earlier.as_ref().map(|e| match &own {
                Some(w) => Expr::Binary(BinOp::And, Box::new(e.clone()), Box::new(w.clone())),
                None => e.clone(),
            });
            // An else-if keeps the chain open for the branches after it.
            chain = own.map(|w| earlier.map(|e| Expr::Binary(BinOp::And, Box::new(e), Box::new(not(w)))));
            node.props.insert("when".into(), when.map_or(Val::Lit(Json::Bool(false)), |e| Val::Tpl(Template { parts: vec![Part::Expr(e)] })));
            out.push(node);
        }
        out
    }

    /// A fragment's `slot`: the children of the `include` that pulled it in, resolved
    /// where they were written (the includer's parameters, not the fragment's).
    fn slot(&mut self, spec: &NodeSpec, path: &str) -> Vec<Node> {
        if !spec.attrs.is_empty() || !spec.class.is_empty() || !spec.style.is_empty() || !spec.parts.is_empty() || !spec.on.is_empty() || !spec.props.is_empty() || !spec.children.is_empty() {
            self.diags.push(path, "a `slot` takes nothing: it's where the include's children go");
        }
        let Some(mut slot) = self.slots.pop() else {
            self.diags.push(format!("{path}.type"), "a `slot` goes in a fragment, where the include's children go");
            return vec![placeholder(path)];
        };
        if slot.used {
            self.diags.push(format!("{path}.type"), "a fragment has one `slot`");
            self.slots.push(slot);
            return Vec::new();
        }
        slot.used = true;
        // Back in the includer: its parameters, its include chain and its own slot.
        let fragment = self.including.pop();
        std::mem::swap(&mut self.params, &mut slot.params);
        let children = std::mem::take(&mut slot.children);
        let nodes = self.children(&children, &slot.path);
        std::mem::swap(&mut self.params, &mut slot.params);
        if let Some(f) = fragment {
            self.including.push(f);
        }
        self.slots.push(slot);
        nodes
    }

    /// Replaces an `include` node with its fragment.
    fn include(&mut self, spec: &NodeSpec, path: &str) -> Node {
        if !spec.attrs.is_empty()
            || !spec.class.is_empty()
            || !spec.style.is_empty()
            || !spec.parts.is_empty()
            || !spec.on.is_empty()
            || spec.props.keys().any(|k| k != "name" && k != "with")
        {
            self.diags.push(path, "`include` only takes `props.name`, `props.with` and children (for the fragment's `slot`); style the fragment's root instead");
        }
        let name = match spec.props.get("name") {
            Some(Json::String(n)) if !Template::is_template(n) => n.as_str(),
            Some(_) => {
                self.diags.push(format!("{path}.props.name"), "expected a fragment name (expressions are not allowed)");
                return placeholder(path);
            }
            None => {
                self.diags.push(format!("{path}.props"), "missing required prop `name`");
                return placeholder(path);
            }
        };
        if self.including.iter().any(|n| n == name) {
            let chain = self.including.iter().map(String::as_str).chain([name]).collect::<Vec<_>>().join(" → ");
            self.diags.push(format!("{path}.props.name"), format!("include cycle: {chain}"));
            return placeholder(path);
        }
        let fragment = match self.local.get(name) {
            Some(f) => Cow::Borrowed(f),
            None => match self.fragments.fragment(name) {
                Ok(Some(f)) => Cow::Owned(f),
                Ok(None) => {
                    self.diags.push(format!("{path}.props.name"), format!("unknown fragment `{name}`"));
                    return placeholder(path);
                }
                Err(e) => {
                    self.diags.push(format!("{path}.props.name"), format!("fragment `{name}`: {e}"));
                    return placeholder(path);
                }
            },
        };
        // Arguments are expressions in the caller's context, so they see the caller's
        // own parameters; the fragment then sees only its own.
        let args = self.args(spec.props.get("with"), &format!("{path}.props.with"));
        let outer = std::mem::replace(&mut self.params, Params::new(args));
        self.slots.push(Slot { children: spec.children.clone(), path: path.to_string(), params: outer, used: false });
        self.including.push(name.to_string());
        let node = self.node(&fragment, &format!("{path}@{name}"));
        self.including.pop();
        let slot = self.slots.pop().expect("its own slot");
        if !spec.children.is_empty() && !slot.used {
            self.diags.push(format!("{path}.children"), format!("fragment `{name}` has no `slot` for these children"));
        }
        let inner = std::mem::replace(&mut self.params, slot.params);
        for unused in inner.unused() {
            self.diags.warn(
                format!("{path}.props.with.{unused}"),
                format!("fragment `{name}` never uses parameter `{unused}`"),
            );
        }
        node
    }

    /// `with`: each value becomes an expression, a template or a literal.
    fn args(&mut self, with: Option<&Json>, path: &str) -> IndexMap<String, crate::Expr> {
        let mut out = IndexMap::new();
        let Some(with) = with else { return out };
        let Json::Object(map) = with else {
            self.diags.push(path, "`with` must be an object of parameter names to values");
            return out;
        };
        for (k, v) in map {
            let p = format!("{path}.{k}");
            if !is_ident(k) {
                self.diags.push(&p, "parameter names must be identifiers (letters, digits, `_`)");
                continue;
            }
            let expr = match v {
                Json::String(s) => match Template::parse(s) {
                    Ok(t) => match self.params.template(&t) {
                        Ok(t) => params::to_expr(t),
                        Err(e) => {
                            self.diags.push(&p, e);
                            continue;
                        }
                    },
                    Err(e) => {
                        self.diags.push(&p, format!("invalid expression: {e}"));
                        continue;
                    }
                },
                other => crate::Expr::Lit(other.clone()),
            };
            out.insert(k.clone(), expr);
        }
        out
    }

    fn component(&mut self, spec: &NodeSpec, path: &str) -> Node {
        // Inside a fragment, a list's item or index name would hide a parameter of
        // the same name from everything below it.
        if spec.kind == "list" && !self.params.is_empty() {
            for (prop, default) in [("as", "item"), ("index", "index")] {
                let name = spec.props.get(prop).and_then(Json::as_str).unwrap_or(default);
                if self.params.contains(name) {
                    self.diags.push(
                        format!("{path}.props"),
                        format!("this list's `{name}` hides the fragment parameter `{name}`; rename one of them"),
                    );
                }
            }
        }
        let info = self.catalog.component(&spec.kind);
        if info.is_none() {
            self.diags.push(format!("{path}.type"), format!("unknown component type `{}`", spec.kind));
        }

        let mut props = IndexMap::new();
        for (name, raw) in &spec.props {
            let p = format!("{path}.props.{name}");
            let def = info.and_then(|i| i.props.iter().find(|d| d.name == name));
            if let Some(i) = info
                && def.is_none()
                && !i.open_props
            {
                self.diags.push(&p, unknown_prop(&spec.kind, name, i));
            }
            let Some(val) = self.val(raw, &p) else { continue };
            if let (Some(def), Val::Lit(v)) = (def, &val) {
                self.check_prop(def, v, &p);
            }
            props.insert(name.clone(), val);
        }
        if let Some(i) = info {
            for d in i.props.iter().filter(|d| d.required && !spec.props.contains_key(d.name)) {
                self.diags.push(format!("{path}.props"), format!("missing required prop `{}`", d.name));
            }
        }

        let mut parts = IndexMap::new();
        for (name, part) in &spec.parts {
            let p = format!("{path}.parts.{name}");
            if let Some(i) = info
                && !i.parts.contains(&name.as_str())
            {
                let known = if i.parts.is_empty() {
                    "it has no parts".to_string()
                } else {
                    format!("parts: {}", i.parts.join(", "))
                };
                self.diags.push(&p, format!("`{}` has no part `{name}` ({known})", spec.kind));
            }
            let resolved = PartStyle {
                attrs: self.attrs(&part.attrs, &format!("{p}.attrs")),
                class: self.classes(&part.class, &format!("{p}.class")),
                style: self.style(part.style.iter(), &format!("{p}.style")),
            };
            parts.insert(name.clone(), resolved);
        }

        let mut on = IndexMap::new();
        for (event, actions) in &spec.on {
            let p = format!("{path}.on.{event}");
            // A DOM event name (`click`), or a component's own (`read-all`).
            let named = event.starts_with(|c: char| c.is_ascii_lowercase())
                && !event.ends_with('-')
                && !event.contains("--")
                && event.chars().all(|c| c.is_ascii_lowercase() || c == '-');
            if !named {
                self.diags.push(&p, "event names are lowercase, with `-` between words: a DOM event (`click`) or a component's (`read-all`)");
            }
            let list = actions
                .as_slice()
                .iter()
                .enumerate()
                .filter_map(|(i, a)| self.action(a, &format!("{p}[{i}]")))
                .collect();
            on.insert(event.clone(), list);
        }

        if let Some(i) = info
            && !i.children
            && !spec.children.is_empty()
        {
            self.diags.push(format!("{path}.children"), format!("`{}` does not accept children", spec.kind));
        }

        Node {
            kind: spec.kind.clone(),
            path: path.to_string(),
            props,
            attrs: self.attrs(&spec.attrs, &format!("{path}.attrs")),
            class: self.classes(&spec.class, &format!("{path}.class")),
            style: self.style(spec.style.iter(), &format!("{path}.style")),
            parts,
            on,
            children: self.children(&spec.children, path),
        }
    }

    fn val(&mut self, raw: &Json, path: &str) -> Option<Val> {
        let val = Val::parse(raw).map_err(|e| self.diags.push(path, format!("invalid expression: {e}"))).ok()?;
        match val {
            Val::Tpl(t) if !self.params.is_empty() => match self.params.template(&t) {
                Ok(t) => Some(params::simplify(t)),
                Err(e) => {
                    self.diags.push(path, e);
                    None
                }
            },
            v => Some(v),
        }
    }

    fn check_prop(&mut self, def: &PropDef, v: &Json, path: &str) {
        let ok = match def.kind {
            PropKind::Any => true,
            PropKind::String => v.is_string(),
            PropKind::Number => v.is_number(),
            PropKind::Bool => v.is_boolean(),
            PropKind::Enum(opts) => v.as_str().is_some_and(|s| opts.contains(&s)),
            PropKind::StateKey => v.as_str().is_some_and(|s| self.state.contains_key(s)),
            PropKind::StatePath => match v.as_str().map(crate::expr::parse_state_path) {
                Some(Ok((root, segments))) => {
                    for seg in &segments {
                        if let crate::expr::PathSegment::Tpl(t) = seg
                            && let Err(e) = Val::parse(&Json::String(t.clone()))
                        {
                            return self.diags.push(path, format!("invalid expression: {e}"));
                        }
                    }
                    self.state.contains_key(&root)
                }
                Some(Err(e)) => return self.diags.push(path, format!("invalid state path: {e}")),
                None => false,
            },
            PropKind::Tag => match v.as_str().map(|t| self.policy.check_tag(t)) {
                Some(Ok(())) => true,
                Some(Err(e)) => return self.diags.push(path, e),
                None => false,
            },
        };
        if !ok {
            let got = match v {
                Json::String(s) => format!("`{s}`"),
                _ => json_type(v).to_string(),
            };
            self.diags.push(path, format!("expected {}, got {got}", def.kind.describe()));
        }
    }

    fn attrs(&mut self, map: &IndexMap<String, Json>, path: &str) -> IndexMap<String, Val> {
        let mut out = IndexMap::new();
        for (name, raw) in map {
            let p = format!("{path}.{name}");
            if let Err(e) = self.policy.check_attr_name(name) {
                self.diags.push(&p, e);
                continue;
            }
            let Some(val) = self.val(raw, &p) else { continue };
            match &val {
                Val::Lit(Json::Array(_) | Json::Object(_)) => {
                    self.diags.push(&p, "attribute values must be strings, numbers, booleans or null");
                    continue;
                }
                Val::Lit(Json::String(s)) => {
                    if let Err(e) = self.policy.check_url_attr(name, s) {
                        self.diags.push(&p, e);
                        continue;
                    }
                }
                _ => {}
            }
            out.insert(name.clone(), val);
        }
        out
    }

    fn classes(&mut self, list: &[String], path: &str) -> Vec<Val> {
        list.iter()
            .enumerate()
            .filter_map(|(i, c)| self.val(&Json::String(c.clone()), &format!("{path}[{i}]")))
            .collect()
    }

    fn style<'m>(&mut self, entries: impl Iterator<Item = (&'m String, &'m Json)>, path: &str) -> StyleBlock {
        let mut block = StyleBlock::default();
        for (key, raw) in entries {
            let p = format!("{path}.{key}");
            if is_nested_key(key) {
                if let Err(e) = self.check_condition(key) {
                    self.diags.push(&p, e);
                    continue;
                }
                match raw {
                    Json::Object(obj) => {
                        let child = self.style(obj.iter(), &p);
                        block.nested.push((key.clone(), child));
                    }
                    _ => self.diags.push(&p, "a nested style block must be an object"),
                }
                continue;
            }
            let property = to_kebab(key);
            if let Err(e) = self.policy.check_css_property(&property) {
                self.diags.push(&p, e);
                continue;
            }
            // A template that parameters made fully literal is checked like any static value.
            let substituted;
            let raw = match raw {
                Json::String(s) if Template::is_template(s) && !self.params.is_empty() => {
                    match Template::parse(s).map_err(|e| format!("invalid expression: {e}")).and_then(|t| self.params.template(&t)) {
                        Ok(t) => match params::simplify(t) {
                            Val::Lit(v) => {
                                substituted = v;
                                &substituted
                            }
                            Val::Tpl(_) => raw,
                        },
                        Err(e) => {
                            self.diags.push(&p, e);
                            continue;
                        }
                    }
                }
                _ => raw,
            };
            let value = match raw {
                Json::Number(n) => StyleValue::Static(number_to_css(&property, n.as_f64().unwrap_or(0.0))),
                Json::String(s) if Template::is_template(s) => match self.dynamic_style(s) {
                    Ok(tpl) => StyleValue::Dynamic { tpl, px: !is_unitless(&property) },
                    Err(e) => {
                        self.diags.push(&p, e);
                        continue;
                    }
                },
                Json::String(s) => match self.theme.substitute(s) {
                    Ok(v) => StyleValue::Static(v),
                    Err(e) => {
                        self.diags.push(&p, e);
                        continue;
                    }
                },
                _ => {
                    self.diags.push(&p, "style values must be strings or numbers");
                    continue;
                }
            };
            if let StyleValue::Static(v) = &value
                && let Err(e) = self.policy.check_css_value(v)
            {
                self.diags.push(&p, e);
                continue;
            }
            block.decls.push(Decl { property, value });
        }
        block
    }

    /// A templated style value; tokens in its literal parts are resolved now.
    fn dynamic_style(&mut self, s: &str) -> Result<Template, String> {
        let mut tpl = Template::parse(s).map_err(|e| format!("invalid expression: {e}"))?;
        tpl = self.params.template(&tpl)?;
        for part in &mut tpl.parts {
            if let Part::Lit(l) = part {
                *l = self.theme.substitute(l)?;
            }
        }
        Ok(tpl)
    }

    fn check_condition(&self, key: &str) -> Result<(), String> {
        let Some(name) = key.strip_prefix('@') else { return Ok(()) };
        if key.contains(' ') {
            let at = key.split(' ').next().unwrap_or_default();
            return match at {
                "@media" | "@supports" | "@container" => Ok(()),
                _ => Err(format!("unsupported at-rule `{at}` (use @media, @supports or @container)")),
            };
        }
        if self.theme.condition(name).is_some() {
            return Ok(());
        }
        let known: Vec<_> = self.theme.condition_names().map(|n| format!("@{n}")).collect();
        Err(format!("unknown condition `{key}` (known: {})", known.join(", ")))
    }

    fn state_key(&mut self, key: &str, path: &str) -> bool {
        let ok = self.state.contains_key(key);
        if !ok {
            self.diags.push(path, format!("`{key}` is not declared in `state`"));
        }
        ok
    }

    fn val_map(&mut self, map: &IndexMap<String, Json>, path: &str) -> IndexMap<String, Val> {
        map.iter()
            .filter_map(|(k, v)| Some((k.clone(), self.action_val(v, &format!("{path}.{k}"))?)))
            .collect()
    }

    /// An action's value: as [`val`](Self::val), and an object or list with `{{ }}`
    /// somewhere inside is built when the action runs, its templates filled in then
    /// (`{ title: "Deleted {{ task.id }}" }`, `["{{ row.id }}"]`). Component props aren't
    /// read this way: components fill in their own, e.g. a column's `{{ row.x }}`.
    fn action_val(&mut self, raw: &Json, path: &str) -> Option<Val> {
        fn templated(v: &Json) -> bool {
            match v {
                Json::String(s) => Template::is_template(s),
                Json::Array(items) => items.iter().any(templated),
                Json::Object(map) => map.values().any(templated),
                _ => false,
            }
        }
        if !matches!(raw, Json::Array(_) | Json::Object(_)) || !templated(raw) {
            return self.val(raw, path);
        }
        let e = self.shape(raw, path)?;
        Some(Val::Tpl(Template { parts: vec![Part::Expr(e)] }))
    }

    /// `raw` as an expression that builds it, its templated strings parsed.
    fn shape(&mut self, raw: &Json, path: &str) -> Option<Expr> {
        Some(match raw {
            Json::Array(items) => {
                Expr::List(items.iter().enumerate().map(|(i, v)| self.shape(v, &format!("{path}[{i}]"))).collect::<Option<_>>()?)
            }
            Json::Object(map) => {
                Expr::Object(map.iter().map(|(k, v)| Some((k.clone(), self.shape(v, &format!("{path}.{k}"))?))).collect::<Option<_>>()?)
            }
            leaf => to_expr(&self.val(leaf, path)?),
        })
    }

    fn url(&mut self, url: &str, path: &str) -> Option<Val> {
        let val = self.val(&Json::String(url.to_string()), path)?;
        if let Val::Lit(_) = val
            && !self.policy.url_allowed(url)
        {
            self.diags.push(path, format!("URL `{url}` is not allowed by the policy"));
            return None;
        }
        Some(val)
    }

    /// A `submit`'s or `download`'s request headers: names a document may set.
    fn check_headers(&mut self, headers: &IndexMap<String, Json>, path: &str) {
        for name in headers.keys() {
            if !header_name_ok(name) {
                self.diags.push(
                    format!("{path}.headers.{name}"),
                    format!("`{name}` can't be a request header: use letters, digits and `-`, and not one the browser sets (`cookie`, `host`, `origin`, …)"),
                );
            } else if !self.policy.submit_header_allowed(name) {
                self.diags.push(
                    format!("{path}.headers.{name}"),
                    format!("the policy doesn't let a document set the header `{name}` (the host can allow it with `Policy::with_submit_headers([\"{name}\"])`)"),
                );
            }
        }
    }

    fn action(&mut self, spec: &ActionSpec, path: &str) -> Option<Action> {
        let action = self.action_only(spec, path);
        let Some(when) = spec.when() else { return action };
        let when = self.val(&Json::String(when.to_string()), &format!("{path}.when"))?;
        Some(Action::When { when, action: Box::new(action?) })
    }

    fn actions(&mut self, list: &crate::spec::OneOrMany<ActionSpec>, path: &str) -> Vec<Action> {
        list.as_slice().iter().enumerate().filter_map(|(i, a)| self.action(a, &format!("{path}[{i}]"))).collect()
    }

    fn repeat_ms(&mut self, every: u64, path: &str) -> bool {
        let (lo, hi) = REPEAT_MS;
        let ok = (lo..=hi).contains(&every);
        if !ok {
            self.diags.push(path, format!("`every` is {lo} to {hi} ms"));
        }
        ok
    }

    fn action_only(&mut self, spec: &ActionSpec, path: &str) -> Option<Action> {
        match spec {
            ActionSpec::SetState { key, value, .. } => {
                let target = self.state_path(key, &format!("{path}.key"));
                let value = self.action_val(value, &format!("{path}.value"))?;
                let (root, segments) = target?;
                Some(match segments {
                    None => Action::SetState { key: root, value },
                    Some(path) => Action::SetPath { key: root, path, value },
                })
            }
            ActionSpec::Navigate { url, .. } => {
                Some(Action::Navigate { url: self.url(url, &format!("{path}.url"))? })
            }
            ActionSpec::Download { url, name, headers, on_success, on_error, .. } => {
                self.check_headers(headers, path);
                let headers = self.val_map(headers, &format!("{path}.headers"));
                let name = name.as_ref().and_then(|n| self.val(&Json::String(n.clone()), &format!("{path}.name")));
                let on_success = on_success.as_ref().map(|a| self.actions(a, &format!("{path}.on_success"))).unwrap_or_default();
                let on_error = on_error.as_ref().map(|a| self.actions(a, &format!("{path}.on_error"))).unwrap_or_default();
                Some(Action::Download { url: self.url(url, &format!("{path}.url"))?, name, headers, on_success, on_error })
            }
            ActionSpec::Submit { endpoint, method, body, headers, into, invalidates, on_success, on_error, .. } => {
                let method = method.to_ascii_uppercase();
                if !matches!(method.as_str(), "GET" | "POST" | "PUT" | "PATCH" | "DELETE") {
                    self.diags.push(format!("{path}.method"), format!("unsupported method `{method}`"));
                }
                if let Some(k) = into {
                    self.state_key(k, &format!("{path}.into"));
                }
                let body = match body {
                    Json::Object(fields) => {
                        let fields: IndexMap<String, Json> = fields.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                        Body::Fields(self.val_map(&fields, &format!("{path}.body")))
                    }
                    Json::Null => Body::Fields(IndexMap::new()),
                    whole => {
                        if method == "GET" && !whole.is_string() {
                            self.diags.push(format!("{path}.body"), "a GET's `body` is its query string: an object, or an expression that gives one".to_string());
                        }
                        Body::Whole(self.action_val(whole, &format!("{path}.body")).unwrap_or(Val::Lit(Json::Null)))
                    }
                };
                self.check_headers(headers, path);
                let headers = self.val_map(headers, &format!("{path}.headers"));
                let invalidates = match invalidates {
                    None => IndexMap::new(),
                    Some(Invalidates::Sources(names)) => names.iter().map(|n| (n.clone(), Val::Lit(Json::Bool(true)))).collect(),
                    Some(Invalidates::Ids(ids)) => self.val_map(ids, &format!("{path}.invalidates")),
                };
                if invalidates.keys().any(|n| n.trim().is_empty()) {
                    self.diags.push(format!("{path}.invalidates"), "a source's `name` can't be blank".to_string());
                }
                let on_success = on_success.as_ref().map(|a| self.actions(a, &format!("{path}.on_success"))).unwrap_or_default();
                let mut on_error = on_error.as_ref().map(|a| self.actions(a, &format!("{path}.on_error"))).unwrap_or_default();
                // The document's defaults: headers it doesn't set itself, and the shared
                // `on_error` after its own.
                let defaults = &self.defaults.submit;
                let mut headers = headers;
                for (name, v) in &defaults.headers {
                    if !header_name_ok(name) || !self.policy.submit_header_allowed(name) || headers.keys().any(|h| h.eq_ignore_ascii_case(name)) {
                        continue;
                    }
                    let outer = std::mem::take(&mut self.diags);
                    let v = self.action_val(v, &format!("defaults.submit.headers.{name}"));
                    self.diags = outer;
                    if let Some(v) = v {
                        headers.insert(name.clone(), v);
                    }
                }
                // Checked once, in `defaults` (see `check_defaults`), so quietly here.
                if let Some(list) = defaults.on_error.as_ref().filter(|_| !self.in_default_on_error) {
                    let outer = std::mem::take(&mut self.diags);
                    self.in_default_on_error = true;
                    let shared = self.actions(list, "defaults.submit.on_error");
                    self.in_default_on_error = false;
                    self.diags = outer;
                    on_error.extend(shared);
                }
                let endpoint = self.url(endpoint, &format!("{path}.endpoint"))?;
                Some(Action::Submit { endpoint, method, body, into: into.clone(), invalidates, headers, on_success, on_error })
            }
            ActionSpec::Call { name, args, .. } => {
                // The browser's push subscription is the site's, not a piece of a page's.
                if name.starts_with("push.") && self.policy.blocked_tags.contains("script") {
                    self.diags.push(format!("{path}.name"), "an untrusted document can't change the push subscription");
                    return None;
                }
                let args = self.val_map(args, &format!("{path}.args"));
                Some(Action::Call { name: name.clone(), args })
            }
            ActionSpec::Wait { ms, .. } | ActionSpec::Debounce { ms, .. } => {
                if *ms > MAX_WAIT_MS {
                    self.diags.push(format!("{path}.ms"), format!("waits are at most {MAX_WAIT_MS} ms"));
                    return None;
                }
                Some(if matches!(spec, ActionSpec::Wait { .. }) { Action::Wait { ms: *ms } } else { Action::Debounce { ms: *ms } })
            }
            ActionSpec::Prevent { .. } => Some(Action::Prevent),
            ActionSpec::Run { name, .. } => {
                let p = format!("{path}.name");
                let Some(list) = self.named.get(name) else {
                    self.diags.push(&p, format!("no action list `{name}`: declare it in the document's `actions`"));
                    return None;
                };
                if self.running.iter().any(|n| n == name) {
                    let chain = self.running.iter().map(String::as_str).chain([name.as_str()]).collect::<Vec<_>>().join(" → ");
                    self.diags.push(&p, format!("action lists run each other in a circle: {chain}"));
                    return None;
                }
                self.running.push(name.clone());
                // Its problems are reported once, under `actions.<name>`, the first time.
                let first = self.checked.insert(name.clone());
                let outer = if first { None } else { Some(std::mem::take(&mut self.diags)) };
                let errors = |d: &Diagnostics| d.iter().filter(|d| d.severity == Severity::Error).count();
                let before = errors(&self.diags);
                let actions = self.actions(list, &format!("actions.{name}"));
                let failed = errors(&self.diags) > before;
                if let Some(outer) = outer {
                    self.diags = outer;
                }
                self.running.pop();
                (!failed).then_some(Action::Seq(actions))
            }
            ActionSpec::Repeat { every, actions, while_, times, .. } => {
                let ok = self.repeat_ms(*every, &format!("{path}.every"));
                let list = self.actions(actions, &format!("{path}.actions"));
                let while_ = match while_ {
                    Some(w) => Some(self.val(&Json::String(w.clone()), &format!("{path}.while"))?),
                    None => None,
                };
                ok.then_some(Action::Repeat { every: *every, actions: list, while_, times: *times })
            }
        }
    }

    /// A `set_state` key: a declared key, or a path into one (`draft.customer`,
    /// `rows[0].done`, `fields[{{ f.key }}]`). The root, and the segments after it if any.
    fn state_path(&mut self, key: &str, path: &str) -> Option<(String, Option<Vec<Val>>)> {
        match crate::expr::parse_state_path(key) {
            Ok((root, segments)) => {
                let root_ok = self.state_key(&root, path);
                if segments.is_empty() {
                    return root_ok.then_some((root, None));
                }
                let segments: Option<Vec<Val>> = segments
                    .iter()
                    .map(|s| match s {
                        crate::expr::PathSegment::Key(k) => Some(Val::Lit(Json::String(k.clone()))),
                        crate::expr::PathSegment::Index(i) => Some(Val::Lit(Json::from(*i))),
                        crate::expr::PathSegment::Tpl(t) => self.val(&Json::String(t.clone()), path),
                    })
                    .collect();
                (root_ok).then_some((root, Some(segments?)))
            }
            Err(e) => {
                self.diags.push(path, format!("invalid state path `{key}`: {e}"));
                None
            }
        }
    }
}

/// A header a document may set: a token, and not one the browser controls.
fn header_name_ok(name: &str) -> bool {
    const FORBIDDEN: &[&str] = &[
        "accept-charset", "accept-encoding", "access-control-request-headers", "access-control-request-method",
        "connection", "content-length", "cookie", "date", "dnt", "expect", "host", "keep-alive", "origin",
        "referer", "set-cookie", "te", "trailer", "transfer-encoding", "upgrade", "via",
    ];
    let lower = name.to_ascii_lowercase();
    !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && !FORBIDDEN.contains(&lower.as_str())
        && !lower.starts_with("proxy-")
        && !lower.starts_with("sec-")
}

/// Stands in for a node that failed to resolve; the IR is discarded anyway.
const ELSE_PLACEMENT: &str = "`else` must directly follow an `if`, or an `else` with `when`";

/// A value as one expression: `{{ a }}` → `a`, `x{{ a }}` → `"" + "x" + a`.
fn to_expr(v: &Val) -> Expr {
    let t = match v {
        Val::Lit(j) => return Expr::Lit(j.clone()),
        Val::Tpl(t) => t,
    };
    if let Some(e) = t.as_single_expr() {
        return e.clone();
    }
    t.parts.iter().fold(Expr::Lit(Json::String(String::new())), |acc, part| {
        let e = match part {
            Part::Lit(l) => Expr::Lit(Json::String(l.clone())),
            Part::Expr(e) => e.clone(),
        };
        Expr::Binary(BinOp::Add, Box::new(acc), Box::new(e))
    })
}

fn not(e: Expr) -> Expr {
    Expr::Unary(UnOp::Not, Box::new(e))
}

fn placeholder(path: &str) -> Node {
    Node {
        kind: "element".into(),
        path: path.to_string(),
        props: IndexMap::new(),
        attrs: IndexMap::new(),
        class: Vec::new(),
        style: StyleBlock::default(),
        parts: IndexMap::new(),
        on: IndexMap::new(),
        children: Vec::new(),
    }
}

fn unknown_prop(kind: &str, name: &str, info: ComponentInfo) -> String {
    let known: Vec<_> = info.props.iter().map(|d| d.name).collect();
    if known.is_empty() {
        format!("`{kind}` has no prop `{name}` (it takes no props; use `attrs` for HTML attributes)")
    } else {
        format!("`{kind}` has no prop `{name}` (props: {}; use `attrs` for HTML attributes)", known.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Format, parse};

    struct Cat;
    impl Catalog for Cat {
        fn component(&self, name: &str) -> Option<ComponentInfo> {
            const PROPS: &[PropDef] = &[
                PropDef::new("label", PropKind::String, ""),
                PropDef::new("size", PropKind::Enum(&["sm", "lg"]), ""),
                PropDef::new("bind", PropKind::StateKey, ""),
            ];
            (name == "box").then_some(ComponentInfo {
                doc: "",
                props: PROPS,
                parts: &["icon"],
                children: true,
                open_props: false,
            })
        }
    }

    fn check(json: &str, policy: &Policy) -> Result<Ir, Diagnostics> {
        resolve(&parse(json, Format::Json)?, &Cat, policy)
    }

    #[test]
    fn reports_every_problem_with_its_path() {
        let err = check(
            r#"{ "version": 1, "state": { "n": 0 }, "root": { "type": "box",
                "props": { "label": 3, "size": "xl", "bind": "nope", "extra": 1 },
                "style": { "padding": "$space.huge", "@tablet": { "color": "red" } },
                "parts": { "badge": {} },
                "on": { "click": { "action": "set_state", "key": "m", "value": "{{ n + }}" } },
                "children": [ { "type": "nope" } ] } }"#,
            &Policy::trusted(),
        )
        .unwrap_err();
        let paths: Vec<_> = err.iter().map(|d| d.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "root.props.label",
                "root.props.size",
                "root.props.bind",
                "root.props.extra",
                "root.parts.badge",
                "root.on.click[0].key",
                "root.on.click[0].value",
                "root.style.padding",
                "root.style.@tablet",
                "root.children[0].type",
            ],
            "{err}"
        );
    }

    #[test]
    fn resolves_tokens_numbers_and_templates() {
        let ir = check(
            r#"{ "version": 1, "state": { "w": 10 }, "root": { "type": "box",
                "style": { "padding": 12, "opacity": 0.5, "color": "$color.primary",
                           "width": "{{ w }}", ":hover": { "marginTop": 4 } } } }"#,
            &Policy::trusted(),
        )
        .unwrap();
        let s = &ir.root.style;
        assert_eq!(s.decls[0].value, StyleValue::Static("12px".into()));
        assert_eq!(s.decls[1].value, StyleValue::Static("0.5".into()));
        assert_eq!(s.decls[2].value, StyleValue::Static("var(--color-primary)".into()));
        assert!(matches!(s.decls[3].value, StyleValue::Dynamic { px: true, .. }));
        assert_eq!(s.nested[0].1.decls[0].property, "margin-top");
    }

    #[test]
    fn untrusted_policy() {
        let err = check(
            r#"{ "version": 1, "root": { "type": "box",
                "attrs": { "onclick": "x()", "href": "javascript:x()" },
                "on": { "click": { "action": "navigate", "url": "javascript:x()" } } } }"#,
            &Policy::untrusted(),
        )
        .unwrap_err();
        assert_eq!(err.len(), 3, "{err}");
    }
}
