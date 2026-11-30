//! Compiles [`StyleBlock`]s into CSS.
//!
//! Every block becomes one class named after a hash of its CSS, so identical styles
//! share a class. Values computed at render time compile to `var(--i-dN)` and are set
//! per element (inline on the server, via `style.setProperty` in the browser).
//!
//! Precedence uses cascade layers, so it doesn't depend on rule order:
//! theme variables, then `i-base` (component defaults), then `i-instance` (the
//! document's `style`), which always wins.

use irender_core::{StyleBlock, StyleValue, Template, Theme, theme::Condition};
use indexmap::IndexMap;
use std::{
    collections::HashMap,
    fmt::Write,
    hash::{Hash, Hasher},
    rc::Rc,
};

#[cfg(feature = "lightningcss")]
mod validate;
#[cfg(feature = "lightningcss")]
pub use validate::{minify, validate, validate_declaration};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Layer {
    /// Component defaults.
    Base,
    /// Styles from the document; always override `Base`.
    Instance,
}

/// A render-time value delivered through a CSS custom property.
#[derive(Debug, Clone, PartialEq)]
pub struct DynVar {
    pub name: String,
    pub tpl: Template,
    /// Append `px` when the value is a bare number.
    pub px: bool,
    /// The property it sets, when that declaration is on the element itself (no nested
    /// selector, condition or at-rule). A CSS-wide keyword (`inherit`, `unset`, …)
    /// can't pass through a custom property, so renderers set this property to it
    /// inline instead. Under a condition, the compiler adds a rule for each keyword,
    /// picked by a `d<n>=<keyword>` token in the element's `data-i-kw` (see
    /// [`CSS_WIDE_KEYWORDS`]), which renderers set.
    pub property: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Compiled {
    pub class: String,
    pub vars: Vec<DynVar>,
}

/// Compiled CSS rules by class, detached from a compiler so they can cross threads.
#[derive(Debug, Clone, Default)]
pub struct Rules {
    base: IndexMap<String, String>,
    instance: IndexMap<String, String>,
    globals: IndexMap<&'static str, &'static str>,
}

pub struct StyleCompiler<'t> {
    theme: &'t Theme,
    base: IndexMap<String, String>,
    instance: IndexMap<String, String>,
    /// Page-level rules components need once, such as `@keyframes`, by name.
    globals: IndexMap<&'static str, &'static str>,
    /// Blocks already compiled, by content. A list renders the same blocks once per
    /// item; this turns every repeat into a hash and a comparison.
    cache: HashMap<u64, Vec<(StyleBlock, Layer, Rc<Compiled>)>>,
}

const PLACEHOLDER: &str = ".__irender__";

/// The values that apply to a custom property itself, so can't pass through one.
pub const CSS_WIDE_KEYWORDS: [&str; 5] = ["inherit", "initial", "unset", "revert", "revert-layer"];

impl<'t> StyleCompiler<'t> {
    pub fn new(theme: &'t Theme) -> Self {
        Self { theme, base: IndexMap::new(), instance: IndexMap::new(), globals: IndexMap::new(), cache: HashMap::new() }
    }

    /// Adds a page-level rule, such as `@keyframes`, once per `name`. Later calls
    /// with the same name are ignored. The CSS is trusted: it comes from component
    /// code (it is `'static`), never from a document, and isn't validated.
    pub fn global(&mut self, name: &'static str, css: &'static str) {
        self.globals.entry(name).or_insert(css);
    }

    /// Returns the class for `block`, or `None` when the block is empty.
    pub fn compile(&mut self, block: &StyleBlock, layer: Layer) -> Option<Rc<Compiled>> {
        if block.is_empty() {
            return None;
        }
        let mut hasher = Fnv::default();
        block.hash(&mut hasher);
        layer.hash(&mut hasher);
        let key = hasher.finish();
        if let Some(hit) = self.cache.get(&key).and_then(|entries| {
            entries.iter().find(|(b, l, _)| *l == layer && b == block).map(|(.., c)| c.clone())
        }) {
            return Some(hit);
        }
        let compiled = Rc::new(self.compile_uncached(block, layer));
        self.cache.entry(key).or_default().push((block.clone(), layer, compiled.clone()));
        Some(compiled)
    }

    fn compile_uncached(&mut self, block: &StyleBlock, layer: Layer) -> Compiled {
        let mut css = String::new();
        let mut vars = Vec::new();
        self.emit(block, PLACEHOLDER, &[], &mut css, &mut vars);
        let class = format!("i-{}", hash(&css));
        let css = css.replace(PLACEHOLDER, &format!(".{class}"));
        let rules = match layer {
            Layer::Base => &mut self.base,
            Layer::Instance => &mut self.instance,
        };
        rules.entry(class.clone()).or_insert(css);
        Compiled { class, vars }
    }

    fn emit(&self, block: &StyleBlock, selector: &str, wrappers: &[String], css: &mut String, vars: &mut Vec<DynVar>) {
        if !block.decls.is_empty() {
            for w in wrappers {
                let _ = writeln!(css, "{w} {{");
            }
            let _ = writeln!(css, "{selector} {{");
            // Dynamic values under a condition: a CSS-wide keyword can't reach the property
            // through the var, so each gets a rule of its own, on the element's token.
            let mut keyed = Vec::new();
            for d in &block.decls {
                let value = match &d.value {
                    StyleValue::Static(v) => v.clone(),
                    StyleValue::Dynamic { tpl, px } => {
                        let n = vars.len();
                        let name = format!("--i-d{n}");
                        let value = format!("var({name})");
                        let own = selector == PLACEHOLDER && wrappers.is_empty();
                        if !own {
                            keyed.push((n, d.property.clone()));
                        }
                        vars.push(DynVar { name, tpl: tpl.clone(), px: *px, property: own.then(|| d.property.clone()) });
                        value
                    }
                };
                let _ = writeln!(css, "  {}: {};", d.property, value);
            }
            css.push_str("}\n");
            for (n, property) in keyed {
                for k in CSS_WIDE_KEYWORDS {
                    let on = selector.replace(PLACEHOLDER, &format!("{PLACEHOLDER}[data-i-kw~=\"d{n}={k}\"]"));
                    let _ = writeln!(css, "{on} {{\n  {property}: {k};\n}}");
                }
            }
            for _ in wrappers {
                css.push_str("}\n");
            }
        }
        for (key, child) in &block.nested {
            if let Some(name) = key.strip_prefix('@') {
                let condition = if key.contains(' ') {
                    Some(Condition::AtRule(key.clone()))
                } else {
                    self.theme.condition(name)
                };
                match condition {
                    Some(Condition::AtRule(rule)) => {
                        let mut w = wrappers.to_vec();
                        w.push(rule);
                        self.emit(child, selector, &w, css, vars);
                    }
                    Some(Condition::Selector(s)) => {
                        self.emit(child, &s.replace('&', selector), wrappers, css, vars)
                    }
                    // Unknown conditions are rejected by `resolve`.
                    None => {}
                }
            } else if key.contains('&') {
                self.emit(child, &key.replace('&', selector), wrappers, css, vars);
            } else {
                self.emit(child, &format!("{selector}{key}"), wrappers, css, vars);
            }
        }
    }

    /// Takes the rules compiled so far, e.g. from a compiler used on another thread.
    pub fn into_rules(self) -> Rules {
        Rules { base: self.base, instance: self.instance, globals: self.globals }
    }

    /// Adds rules from another compiler. Rules already present keep their position, so
    /// merging per-chunk compilers in chunk order gives the same stylesheet as compiling
    /// everything in one compiler.
    pub fn merge(&mut self, rules: Rules) {
        for (class, css) in rules.base {
            self.base.entry(class).or_insert(css);
        }
        for (class, css) in rules.instance {
            self.instance.entry(class).or_insert(css);
        }
        for (name, css) in rules.globals {
            self.globals.entry(name).or_insert(css);
        }
    }

    /// `:root` variables for every theme token, plus mode overrides.
    pub fn theme_css(&self) -> String {
        self.theme_vars(false)
    }

    /// [`StyleCompiler::theme_css`] for a file of its own: the same variables, with each
    /// mode that asks for a colour scheme following the theme toggle by itself (on
    /// `data-theme` on the root), as the early theme script can't rewrite the media
    /// rules of a stylesheet it can't read (another origin's, or a file's on a page
    /// opened from disk).
    pub fn linked_theme_css(&self) -> String {
        self.theme_vars(true)
    }

    fn theme_vars(&self, schemes: bool) -> String {
        let mut css = String::new();
        let vars = |tokens: &IndexMap<String, String>, css: &mut String| {
            for (k, v) in tokens {
                let _ = writeln!(css, "  {}: {};", Theme::var_name(k), v);
            }
        };
        let at_rule = |rule: &str, sel: &str, tokens: &IndexMap<String, String>, css: &mut String| {
            let mut body = String::new();
            vars(tokens, &mut body);
            push_at_rule(css, rule, sel, &body, schemes);
        };
        css.push_str(":root {\n");
        vars(self.theme.tokens(), &mut css);
        css.push_str("}\n");
        for (mode, tokens) in self.theme.modes() {
            match self.theme.condition(mode) {
                Some(Condition::AtRule(rule)) => at_rule(&rule, ":root", tokens, &mut css),
                Some(Condition::Selector(s)) => {
                    // `[data-theme=dark] &` sets the variables on the matching ancestor itself.
                    let trimmed = s.trim_end();
                    let sel = match trimmed.strip_suffix('&') {
                        Some(prefix) if !prefix.trim().is_empty() => prefix.trim().to_string(),
                        _ => s.replace('&', ":root"),
                    };
                    let _ = writeln!(css, "{sel} {{");
                    vars(tokens, &mut css);
                    css.push_str("}\n");
                }
                None => {}
            }
        }
        // Theme options: each choice on `[data-theme-<option>=…]`, on the root or on any
        // element below it (`attrs: {data-theme-density: compact}` makes one part of the
        // page denser), then its own overrides per variant, after the base modes so a
        // chosen palette's dark colours win over the base dark ones.
        for (name, option) in self.theme.options() {
            let attr = irender_core::theme::ThemeOption::attribute(name);
            // Every token a choice of the option sets: each choice sets them all, so
            // the default one on an element undoes a choice made further up.
            let keys: Vec<&String> = {
                let mut keys = Vec::new();
                for k in option.choices.values().flat_map(|c| c.tokens.keys()) {
                    if !keys.contains(&k) {
                        keys.push(k);
                    }
                }
                keys
            };
            for (choice, c) in &option.choices {
                let own = format!("[{attr}=\"{choice}\"]");
                let on = format!(":root{own}, {own}");
                let inherited = self.inherited_tokens(&keys, &c.tokens);
                let mut tokens = c.tokens.clone();
                for k in &inherited {
                    if let Some(v) = self.theme.tokens().get(k) {
                        tokens.insert(k.clone(), v.clone());
                    }
                }
                if !tokens.is_empty() {
                    let _ = writeln!(css, "{on} {{");
                    vars(&tokens, &mut css);
                    css.push_str("}\n");
                }
                let modes = self.theme.modes().keys().chain(c.modes.keys());
                let mut seen = Vec::new();
                for mode in modes {
                    if seen.contains(&mode) {
                        continue;
                    }
                    seen.push(mode);
                    let mut tokens = c.modes.get(mode).cloned().unwrap_or_default();
                    if let Some(base) = self.theme.modes().get(mode) {
                        for k in &inherited {
                            if let (Some(v), false) = (base.get(k), tokens.contains_key(k)) {
                                tokens.insert(k.clone(), v.clone());
                            }
                        }
                    }
                    if tokens.is_empty() {
                        continue;
                    }
                    match self.theme.condition(mode) {
                        Some(Condition::AtRule(rule)) => at_rule(&rule, &on, &tokens, &mut css),
                        Some(Condition::Selector(s)) => {
                            // `[data-theme=dark] &` applies to the root itself, or below it.
                            let sel = match s.trim_end().strip_suffix('&') {
                                Some(prefix) if !prefix.trim().is_empty() => {
                                    let p = prefix.trim();
                                    format!("{p}{own}, {p} {own}")
                                }
                                _ => format!("{}, {}", s.replace('&', &format!(":root{own}")), s.replace('&', &own)),
                            };
                            let _ = writeln!(css, "{sel} {{");
                            vars(&tokens, &mut css);
                            css.push_str("}\n");
                        }
                        None => {}
                    }
                }
            }
        }
        css
    }

    /// The base tokens a choice declares again: those other choices of its option set,
    /// and those computed from what it sets (`space.md` from `space.scale`), which an
    /// element has to work out again under its own value.
    fn inherited_tokens(&self, keys: &[&String], own: &IndexMap<String, String>) -> Vec<String> {
        let mut out: Vec<String> = keys.iter().filter(|k| !own.contains_key(**k)).map(|k| k.to_string()).collect();
        let uses = |v: &str, k: &str| {
            let var = format!("var({}", Theme::var_name(k));
            v.match_indices(&var).any(|(i, _)| matches!(v[i + var.len()..].chars().next(), Some(',' | ')' | ' ')))
        };
        loop {
            let more: Vec<String> = self
                .theme
                .tokens()
                .iter()
                .filter(|(k, _)| !own.contains_key(*k) && !out.contains(k))
                .filter(|(_, v)| own.keys().chain(out.iter()).any(|k| uses(v, k)))
                .map(|(k, _)| k.clone())
                .collect();
            if more.is_empty() {
                return out;
            }
            out.extend(more);
        }
    }

    /// The complete stylesheet.
    pub fn css(&self) -> String {
        self.stylesheet(true)
    }

    /// The stylesheet without the theme's `:root` variables, for content embedded in a
    /// page that already has them.
    pub fn rules_css(&self) -> String {
        self.stylesheet(false)
    }

    fn stylesheet(&self, theme: bool) -> String {
        let (head, _, rest) = self.split(theme, |_, _| false);
        head + &rest
    }

    /// The complete stylesheet in three parts, for a page that links some page-level
    /// rules as files: what goes before the links (the layer order and the theme's
    /// variables), the names of the rules `linked` says are files, in order, and the
    /// rest. Put together with the linked rules between, they're [`StyleCompiler::css`].
    pub fn split(&self, theme: bool, linked: impl Fn(&'static str, &'static str) -> bool) -> (String, Vec<&'static str>, String) {
        let layer = |rules: &IndexMap<String, String>| rules.values().map(String::as_str).collect::<String>();
        let head = format!("@layer i-base, i-instance;\n{}", if theme { self.theme_css() } else { String::new() });
        let mut names = Vec::new();
        let mut globals = String::new();
        for (name, css) in &self.globals {
            if linked(name, css) {
                names.push(*name);
            } else {
                globals.push_str(&global_rule(css));
            }
        }
        let rest = format!("{globals}@layer i-base {{\n{}}}\n@layer i-instance {{\n{}}}\n", layer(&self.base), layer(&self.instance));
        (head, names, rest)
    }
}

/// `rule { sel { body } }`. With `schemes`, a rule that asks for a colour scheme is
/// written once per state of the theme toggle instead, each for the root's
/// `data-theme`: as it is under System (neither `light` nor `dark`), and with the
/// scheme's queries made always or never true under Light and Dark, as the early theme
/// script rewrites them. They exclude each other, so the cascade is as before, and
/// `:where` keeps their specificity.
fn push_at_rule(css: &mut String, rule: &str, sel: &str, body: &str, schemes: bool) {
    const SCHEME: &str = "prefers-color-scheme";
    if !schemes || !rule.contains(SCHEME) {
        let _ = write!(css, "{rule} {{\n{sel} {{\n{body}}}\n}}\n");
        return;
    }
    let guard = |on: &str| split_selectors(sel).map(|s| format!("{s}:where(:root{on}), :where(:root{on}) {s}")).collect::<Vec<_>>().join(", ");
    let system = guard(r#":not([data-theme="light"]):not([data-theme="dark"])"#);
    let _ = write!(css, "{rule} {{\n{system} {{\n{body}}}\n}}\n");
    for forced in ["light", "dark"] {
        // `(prefers-color-scheme: dark)` always true under Dark, never under Light.
        let mut query = String::new();
        let mut rest = rule;
        while let Some(at) = rest.find(SCHEME) {
            let open = rest[..at].rfind('(').unwrap_or(at);
            let close = rest[at..].find(')').map_or(rest.len(), |e| at + e + 1);
            let value = rest[at + SCHEME.len()..close].trim_start().trim_start_matches(':').trim_end_matches(')').trim();
            query.push_str(&rest[..open]);
            query.push_str(if value.eq_ignore_ascii_case(forced) { "(min-width: 0px)" } else { "(max-width: -1px)" });
            rest = &rest[close..];
        }
        query.push_str(rest);
        let on = guard(&format!("[data-theme=\"{forced}\"]"));
        match query.trim() {
            "@media (max-width: -1px)" => {}
            "@media (min-width: 0px)" => {
                let _ = write!(css, "{on} {{\n{body}}}\n");
            }
            query => {
                let _ = write!(css, "{query} {{\n{on} {{\n{body}}}\n}}\n");
            }
        }
    }
}

/// A selector list's selectors, split on the commas outside brackets, parentheses and
/// quotes.
fn split_selectors(list: &str) -> impl Iterator<Item = &str> {
    let (mut depth, mut quote, mut start) = (0i32, None, 0);
    let mut parts = Vec::new();
    for (i, c) in list.char_indices() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth -= 1,
            (None, ',') if depth == 0 => {
                parts.push(list[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(list[start..].trim());
    parts.into_iter().filter(|s| !s.is_empty())
}

/// A page-level rule as the stylesheet writes it, and as its file has it when linked.
pub fn global_rule(css: &str) -> String {
    format!("{}\n", css.trim_end())
}

/// FNV-1a. Stable across Rust versions, unlike `DefaultHasher`, so anything derived
/// from it (class names, ids) stays the same after a toolchain upgrade.
pub struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
}

impl Hasher for Fnv {
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// Class-name hash of the CSS text, in base36.
fn hash(s: &str) -> String {
    let mut fnv = Fnv::default();
    fnv.write(s.as_bytes());
    let mut h = fnv.finish();
    let mut out = Vec::new();
    while h > 0 {
        out.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(h % 36) as usize]);
        h /= 36;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedupes_and_nests() {
        let theme = Theme::default();
        let mut c = StyleCompiler::new(&theme);
        let block = StyleBlock::from_pairs(&[("color", "red")])
            .nest(":hover", StyleBlock::from_pairs(&[("color", "blue")]))
            .nest("@md", StyleBlock::from_pairs(&[("padding", "8px")]))
            .nest("& > span", StyleBlock::from_pairs(&[("margin", "0")]));
        let a = c.compile(&block, Layer::Instance).unwrap();
        let b = c.compile(&block, Layer::Instance).unwrap();
        assert_eq!(a.class, b.class);
        let css = c.css();
        let cls = &a.class;
        assert!(css.contains(&format!(".{cls}:hover {{\n  color: blue;")), "{css}");
        assert!(css.contains(&format!("@media (min-width: 768px) {{\n.{cls} {{\n  padding: 8px;")), "{css}");
        assert!(css.contains(&format!(".{cls} > span {{")), "{css}");
        assert_eq!(css.matches(&format!(".{cls} {{\n  color: red;")).count(), 1);
    }

    #[test]
    fn cache_returns_the_same_compiled_block() {
        let theme = Theme::default();
        let mut c = StyleCompiler::new(&theme);
        let block = StyleBlock::from_pairs(&[("color", "red")]);
        let a = c.compile(&block, Layer::Instance).unwrap();
        let b = c.compile(&block.clone(), Layer::Instance).unwrap();
        assert!(Rc::ptr_eq(&a, &b), "equal content hits the cache");
        let base = c.compile(&block, Layer::Base).unwrap();
        assert_eq!(base.class, a.class, "same class name in either layer");
        assert!(c.css().contains("@layer i-base {\n.") && c.css().matches("color: red;").count() == 2);
        let other = c.compile(&StyleBlock::from_pairs(&[("color", "blue")]), Layer::Instance).unwrap();
        assert_ne!(other.class, a.class);
    }

    #[test]
    fn dynamic_values_become_vars() {
        let theme = Theme::default();
        let mut c = StyleCompiler::new(&theme);
        let mut block = StyleBlock::new();
        block.push("width", StyleValue::Dynamic { tpl: Template::parse("{{ w }}").unwrap(), px: true });
        let out = c.compile(&block, Layer::Instance).unwrap();
        assert_eq!(out.vars[0].name, "--i-d0");
        assert!(c.css().contains("width: var(--i-d0);"));
    }

    #[test]
    fn layers_and_theme() {
        let theme = Theme::default();
        let c = StyleCompiler::new(&theme);
        let css = c.css();
        assert!(css.starts_with("@layer i-base, i-instance;"));
        assert!(css.contains("--color-primary: #4f46e5;"));
        assert!(css.contains("@media (prefers-color-scheme: dark) {\n:root {\n  --color-surface: #111827;"));
    }

    #[test]
    fn a_linked_theme_follows_the_toggle_by_itself() {
        let theme = Theme::default();
        let c = StyleCompiler::new(&theme);
        let (inline, linked) = (c.theme_css(), c.linked_theme_css());
        assert!(linked.starts_with(":root {\n  --color-primary: #4f46e5;"));
        let system = r#":root:where(:root:not([data-theme="light"]):not([data-theme="dark"])), :where(:root:not([data-theme="light"]):not([data-theme="dark"])) :root"#;
        let dark = r#":root:where(:root[data-theme="dark"]), :where(:root[data-theme="dark"]) :root"#;
        assert!(linked.contains(&format!("@media (prefers-color-scheme: dark) {{\n{system} {{\n  --color-surface: #111827;")), "{linked}");
        // Dark always holds under Dark and never under Light, so no `@media` is left.
        assert!(linked.contains(&format!("}}\n{dark} {{\n  --color-surface: #111827;")), "{linked}");
        assert!(!linked.contains(r#"[data-theme="light"]) :root {"#) && !linked.contains("-1px"), "{linked}");
        assert!(!inline.contains("data-theme=\""), "a page's own theme is as it was");
    }

    #[test]
    fn scheme_queries_are_made_true_or_false() {
        let mut css = String::new();
        push_at_rule(&mut css, "@media not (prefers-color-scheme: dark) and (min-width: 40em)", r#"[data-x="a, b"], .y"#, "  --a: 1;\n", true);
        let on = |s: &str, t: &str| format!(r#"{s}:where(:root[data-theme="{t}"]), :where(:root[data-theme="{t}"]) {s}"#);
        let light = [on(r#"[data-x="a, b"]"#, "light"), on(".y", "light")].join(", ");
        let dark = [on(r#"[data-x="a, b"]"#, "dark"), on(".y", "dark")].join(", ");
        assert!(css.contains(&format!("@media not (max-width: -1px) and (min-width: 40em) {{\n{light} {{")), "{css}");
        assert!(css.contains(&format!("@media not (min-width: 0px) and (min-width: 40em) {{\n{dark} {{")), "{css}");
        assert_eq!(css.matches("@media").count(), 3, "{css}");
        let mut plain = String::new();
        push_at_rule(&mut plain, "@media print", ".y", "  --a: 1;\n", true);
        assert_eq!(plain, "@media print {\n.y {\n  --a: 1;\n}\n}\n");
    }

    #[test]
    fn global_rules_appear_once_in_first_use_order_and_survive_merges() {
        let theme = Theme::default();
        let mut a = StyleCompiler::new(&theme);
        a.global("spin", "@keyframes spin { to { rotate: 1turn; } }");
        a.global("pulse", "@keyframes pulse { 50% { opacity: .5; } }");
        a.global("spin", "@keyframes spin { ignored }");
        let mut b = StyleCompiler::new(&theme);
        b.global("pulse", "@keyframes pulse { 50% { opacity: .5; } }");
        b.global("fade", "@keyframes fade { from { opacity: 0; } }");
        a.merge(b.into_rules());
        let css = a.css();
        assert_eq!(css.matches("@keyframes").count(), 3, "{css}");
        let (spin, pulse, fade) = (css.find("spin").unwrap(), css.find("pulse").unwrap(), css.find("fade").unwrap());
        assert!(spin < pulse && pulse < fade, "{css}");
        // Outside the layers, after the theme, and the layer order statement stays first.
        assert!(css.starts_with("@layer i-base, i-instance;"));
        assert!(css.find(":root").unwrap() < spin && fade < css.find("@layer i-base {").unwrap(), "{css}");
    }

    #[test]
    fn theme_options_compile_to_root_attribute_rules() {
        let spec: irender_core::theme::ThemeSpec = serde_json::from_value(serde_json::json!({ "options": { "palette": { "choices": {
            "zinc": { "tokens": { "color": { "primary": "#18181b" } } },
            "rose": { "tokens": { "color": { "primary": "#e11d48" } }, "modes": { "dark": { "color": { "primary": "#fb7185" } } } }
        } } } }))
        .unwrap();
        let theme = Theme::resolve(&spec, &mut irender_core::Diagnostics::default());
        let css = StyleCompiler::new(&theme).theme_css();
        let rose = ":root[data-theme-palette=\"rose\"], [data-theme-palette=\"rose\"]";
        assert!(css.contains(&format!("{rose} {{\n  --color-primary: #e11d48;\n}}")), "{css}");
        // Its dark colours come after the base dark mode, so they win in dark mode.
        let dark = css.find(&format!("@media (prefers-color-scheme: dark) {{\n{rose} {{\n  --color-primary: #fb7185;")).unwrap();
        assert!(dark > css.find("@media (prefers-color-scheme: dark) {\n:root {").unwrap(), "{css}");
    }

    #[test]
    fn a_choice_on_an_element_sets_everything_its_option_touches() {
        let spec: irender_core::theme::ThemeSpec = serde_json::from_value(serde_json::json!({
            "modes": { "dark": { "color": { "primary": "#fafafa" } } },
            "options": {
                "palette": { "default": "zinc", "choices": {
                    "zinc": {},
                    "rose": { "tokens": { "color": { "primary": "#e11d48" } } } } },
                "density": { "choices": { "compact": { "tokens": { "space": { "scale": 0.8 } } } } }
            }
        }))
        .unwrap();
        let theme = Theme::resolve(&spec, &mut irender_core::Diagnostics::default());
        let css = StyleCompiler::new(&theme).theme_css();
        // The default sets what the others do, light and dark, so it undoes a choice
        // made on an element further up.
        let zinc = ":root[data-theme-palette=\"zinc\"], [data-theme-palette=\"zinc\"]";
        assert!(css.contains(&format!("{zinc} {{\n  --color-primary: #4f46e5;\n}}")), "{css}");
        assert!(css.contains(&format!("@media (prefers-color-scheme: dark) {{\n{zinc} {{\n  --color-primary: #fafafa;")), "{css}");
        // Tokens computed from the scale are worked out again under the element's own.
        let compact = css.split("[data-theme-density=\"compact\"] {\n").nth(1).unwrap();
        let compact = &compact[..compact.find('}').unwrap()];
        assert!(compact.contains("--space-scale: 0.8;") && compact.contains("--space-md: calc(16px * var(--space-scale, 1));"), "{compact}");
        assert!(!compact.contains("--font-size-md"), "{compact}");
    }
}
