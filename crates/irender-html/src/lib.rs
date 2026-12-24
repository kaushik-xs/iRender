//! Renders iRender documents to HTML on the server, with a small browser runtime
//! (~13 KB gzipped) for state, bindings and actions.
//!
//! ```no_run
//! use irender_html::Engine;
//! use irender_core::Format;
//!
//! let engine = Engine::new();
//! let ir = engine.load(r#"{"version":1,"root":{"type":"text","props":{"value":"Hi"}}}"#, Format::Json)?;
//! let page = engine.render(&ir, &serde_json::json!({}))?;
//! println!("{}", page.document("Hello"));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! The renderer writes to a `String` and has no web-framework dependency; serve the
//! output from Axum, Actix, a static file or anything else.

mod assets;
mod components;
mod escape;
mod render;
mod stats;

pub use components::{BareControl, Button, ElementComponent, If, Input, List, Select, Stack, Text, Textarea};
pub use render::{Bound, ClientList, Element, RenderCx, RenderError};
pub use assets::{Asset, AssetContent, Linked};
pub use stats::{KindStats, RenderStats};

use irender_core::{Catalog, ComponentInfo, Diagnostics, Document, Format, Fragments, Ir, NoFragments, Node, Policy};
use indexmap::IndexMap;
use serde_json::Value as Json;
use std::sync::Arc;

// One loaded document can be rendered from many threads at once: `Engine::render`
// takes `&self` and `&Ir`, and both are thread-safe. This fails to compile if a
// change ever makes them not so.
const _: () = {
    const fn thread_safe<T: Send + Sync>() {}
    thread_safe::<Engine>();
    thread_safe::<Ir>();
    thread_safe::<Page>();
};

/// Code for kits that show it, as `window.__irenderCode`: a highlighter for json, yaml,
/// js, rust, python, bash, html, css and sql, copying to the clipboard, a JSON check that
/// says where and why, and `enhance(el)`, which highlights the code fences of rendered
/// Markdown and gives each a copy button. Include it with
/// `cx.global_js(CODE_JS_KEY, CODE_JS)`, so a page has it once whichever kit asks.
pub const CODE_JS: &str = include_str!("code.js");
/// The key [`CODE_JS`] goes in a page under.
pub const CODE_JS_KEY: &str = "irender-code";

/// The highlighter's token colours, nested in `block`: hues mixed toward the text colour,
/// so they hold up on a dark theme too. Each can be set with `--code-<kind>`
/// (`--code-string`, `--code-keyword`, …).
pub fn code_token_styles(block: irender_core::StyleBlock) -> irender_core::StyleBlock {
    let tone = |name: &str, hue: &str| format!("var(--code-{name}, color-mix(in srgb, {hue} 78%, var(--color-text, currentColor)))");
    [
        ("c", "var(--code-comment, var(--color-muted, #71717a))".to_string()),
        ("s", tone("string", "#16a34a")),
        ("n", tone("number", "#c2410c")),
        ("l", tone("literal", "#c2410c")),
        ("k", tone("keyword", "#9333ea")),
        ("p", tone("key", "#0369a1")),
        ("t", tone("tag", "#be123c")),
        ("a", tone("attribute", "#b45309")),
        ("f", tone("function", "#2563eb")),
        ("v", tone("variable", "#be123c")),
    ]
    .into_iter()
    .fold(block, |b, (t, c)| b.nest(format!("& [data-t={t}]"), irender_core::StyleBlock::new().set("color", c)))
    .nest("& [data-t=c]", irender_core::StyleBlock::from_pairs(&[("font-style", "italic")]))
}

/// The browser runtime. Included once per page when the document is interactive.
pub const RUNTIME_JS: &str = include_str!("runtime.js");

/// A component renders one node into HTML.
pub trait Component: Send + Sync {
    fn name(&self) -> &'static str;
    fn info(&self) -> ComponentInfo;
    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError>;
}

/// The set of components a document may use.
#[derive(Clone, Default)]
pub struct Registry {
    components: IndexMap<&'static str, Arc<dyn Component>>,
    /// Early scripts added to every page, whatever components it uses.
    early: IndexMap<&'static str, &'static str>,
    /// Page-level CSS added to every page, likewise.
    css: IndexMap<&'static str, &'static str>,
    /// Behaviour scripts and page-level CSS components may add, by name, declared so a
    /// page can link them (see [`Engine::assets`]).
    scripts: IndexMap<&'static str, Asset>,
    styles: IndexMap<&'static str, Asset>,
    /// Themes declared so pages with one of them link its variables: as a page writes
    /// them, and the file.
    themes: IndexMap<&'static str, (String, Asset)>,
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    /// `element`, `text`, `stack`, `button`, `input`, `select`, `textarea`, `list` and `if`.
    pub fn with_builtins() -> Self {
        let mut r = Self::new();
        r.register(ElementComponent)
            .register(Text)
            .register(Stack)
            .register(Button)
            .register(Input)
            .register(Select)
            .register(Textarea)
            .register(List)
            .register(If);
        r
    }

    /// Replaces `button`, `input`, `select` and `textarea` with ones that never draw the
    /// built-in look (border, padding, radius, colours, focus outline), as if each had
    /// `bare: true`: for an app whose own stylesheet styles every control.
    pub fn bare_controls(&mut self) -> &mut Self {
        for name in ["button", "input", "select", "textarea"] {
            self.register(components::BareControl(name));
        }
        self
    }

    /// Adds a component, replacing any existing one with the same name.
    pub fn register(&mut self, component: impl Component + 'static) -> &mut Self {
        self.components.insert(component.name(), Arc::new(component));
        self
    }

    /// Adds a script to every page rendered with this registry, run like
    /// [`RenderCx::early_js`]: right after the page's `<style>`, before its content is
    /// shown. For a kit whose setting applies to the whole page whatever is on it, such
    /// as a stored colour scheme. A component's `early_js` with the same name adds it
    /// only once.
    pub fn early_js(&mut self, name: &'static str, js: &'static str) -> &mut Self {
        debug_assert!(!js.to_ascii_lowercase().contains("</script"), "script `{name}` contains `</script`");
        self.early.insert(name, js);
        self.scripts.insert(name, Asset::script(name, js));
        self
    }

    pub(crate) fn early_scripts(&self) -> &IndexMap<&'static str, &'static str> {
        &self.early
    }

    /// Adds page-level CSS to every page rendered with this registry, like
    /// [`RenderCx::global_css`] but whatever components the page uses: for a kit's
    /// defaults on the page itself, such as the body's font.
    pub fn global_css(&mut self, name: &'static str, css: &'static str) -> &mut Self {
        self.css.insert(name, css);
        self.style(name, css)
    }

    /// Declares a behaviour script a component adds with [`RenderCx::global_js`], so
    /// that with [`Engine::assets`] pages link it as a file and every server of the
    /// app can serve it, whether or not it has rendered a page with it yet. A script
    /// added but not declared stays in the page.
    pub fn script(&mut self, name: &'static str, js: &'static str) -> &mut Self {
        self.scripts.insert(name, Asset::script(name, js));
        self
    }

    /// Declares page-level CSS a component adds with [`RenderCx::global_css`], as
    /// [`Registry::script`] does a script.
    pub fn style(&mut self, name: &'static str, css: &'static str) -> &mut Self {
        self.styles.insert(name, Asset::style(name, css));
        self
    }

    /// Declares a theme, so that with [`Engine::assets`] a page whose theme's variables
    /// are this theme's links them as a file (`name.<hash>.css`) instead of carrying
    /// them, as it does a declared style. Pass the theme pages end up with: the kits'
    /// presets merged as the host merges them into each document (`apply_theme`). A
    /// document with a theme of its own still carries its variables.
    pub fn theme(&mut self, name: &'static str, theme: &irender_core::Theme) -> &mut Self {
        let css = irender_style::StyleCompiler::new(theme).theme_css();
        self.themes.insert(name, (css, Asset::theme(name, theme)));
        self
    }

    /// The declared scripts, styles and themes.
    pub fn assets(&self) -> impl Iterator<Item = &Asset> {
        self.scripts.values().chain(self.styles.values()).chain(self.themes.values().map(|(_, a)| a))
    }

    pub(crate) fn global_styles(&self) -> &IndexMap<&'static str, &'static str> {
        &self.css
    }

    pub fn get(&self, name: &str) -> Option<&Arc<dyn Component>> {
        self.components.get(name)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Arc<dyn Component>> {
        self.components.values()
    }
}

impl Catalog for Registry {
    fn component(&self, name: &str) -> Option<ComponentInfo> {
        self.get(name).map(|c| c.info())
    }
}

/// Loads, validates and renders documents.
#[derive(Clone)]
pub struct Engine {
    pub registry: Registry,
    pub policy: Policy,
    /// Minify the generated CSS (needs the `lightningcss` feature).
    pub minify: bool,
    /// Treat CSS validation warnings (unknown property, invalid value) as errors.
    pub strict_css: bool,
    /// Render lists with at least this many items on several threads. `None` (the
    /// default) renders everything on the calling thread.
    ///
    /// This lowers the latency of large pages, but uses more total CPU. A busy server
    /// already uses every core across requests, so enable it when large pages are rare
    /// and their latency matters. Output is identical either way.
    #[cfg(feature = "parallel")]
    pub parallel_min_items: Option<usize>,
    /// Where `include` nodes find fragments the document doesn't define itself, e.g.
    /// [`FragmentDir`](irender_core::FragmentDir) or your own [`Fragments`] that builds
    /// them from an API. Includes are expanded when a document is loaded.
    pub fragments: Option<Arc<dyn Fragments>>,
    /// Link the declared scripts and page-level CSS (see [`Registry::script`]) and the
    /// runtime as files under this URL (`/irender/`, or `assets/` beside the page)
    /// instead of writing them into every page, so a browser reads them once for all
    /// pages. Serve them with [`Engine::asset`]. `None` (the default) writes
    /// everything into the page. Pages from [`Engine::render_embedded`] always carry
    /// everything.
    pub assets: Option<String>,
    /// Have the browser runtime record its start on the Performance timeline, for
    /// DevTools and real-user monitoring (a browser OpenTelemetry SDK's user-timing
    /// instrumentation): `irender:mount` with `irender:state`, `irender:wire` and
    /// `irender:update` in it, `irender:behavior:<name>` for each component's script,
    /// and kits' own, such as `irender:chart:init` once a chart is drawn and
    /// `irender:twin:ready` once a 3D view has its models. Off by default.
    pub marks: bool,
    /// Count what each render did, in [`Page::stats`]: nodes as rendered, bytes and
    /// time by component kind, and the page's markup, CSS, script and state bytes.
    /// Off by default; on, it adds a little to each node's render.
    pub stats: bool,
    /// Write each component config of at least this many bytes (a builder's whole draft,
    /// say) into one `<script type="application/json" data-i-configs>` beside the page's
    /// state, readable and without HTML escaping, rather than into its element's
    /// `data-i-xc` attribute; the element names it (`data-i-xc="@…"`), and the same
    /// config twice is written once. [`Page::fragment`], [`Page::document`] and
    /// [`Page::embedded`] write the script; a host writing a page from its parts writes
    /// [`Page::configs_json`] inside the root. `None` (the default) keeps every config
    /// in its attribute.
    pub configs_aside: Option<usize>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// Built-in components and a trusted policy.
    pub fn new() -> Self {
        Self {
            registry: Registry::with_builtins(),
            policy: Policy::trusted(),
            minify: false,
            strict_css: false,
            #[cfg(feature = "parallel")]
            parallel_min_items: None,
            fragments: None,
            assets: None,
            marks: false,
            stats: false,
            configs_aside: None,
        }
    }

    /// Built-in components and [`Policy::untrusted`], for user- or LLM-written documents.
    pub fn untrusted() -> Self {
        Self { policy: Policy::untrusted(), ..Self::new() }
    }

    pub fn load(&self, src: &str, format: Format) -> Result<Ir, Diagnostics> {
        let doc = {
            #[cfg(feature = "tracing")]
            let _span = tracing::debug_span!("irender.parse", bytes = src.len()).entered();
            irender_core::parse(src, format)?
        };
        self.resolve(&doc)
    }

    /// Validates a parsed document. Non-fatal findings end up in [`Ir::warnings`].
    pub fn resolve(&self, doc: &Document) -> Result<Ir, Diagnostics> {
        #[cfg(feature = "tracing")]
        let _span = tracing::debug_span!("irender.resolve").entered();
        let fragments = self.fragments.as_deref().unwrap_or(&NoFragments);
        #[allow(unused_mut)]
        let mut ir = irender_core::resolve_with(doc, &self.registry, &self.policy, fragments)?;
        #[cfg(feature = "lightningcss")]
        {
            #[cfg(feature = "tracing")]
            let _span = tracing::debug_span!("irender.resolve.css").entered();
            let css = irender_style::validate(&ir);
            let css = if self.strict_css { css.strict() } else { css };
            if css.has_errors() {
                return Err(css);
            }
            ir.warnings.extend(css);
        }
        Ok(ir)
    }

    /// The file `file` (an [`Asset::file`], the last part of a linked URL), for the
    /// route that serves [`Engine::assets`]. Its name changes with its content, so it
    /// can be served with `Cache-Control: public, max-age=31536000, immutable`.
    pub fn asset(&self, file: &str) -> Option<&Asset> {
        self.all_assets().find(|a| a.file == file)
    }

    /// [`Engine::assets`], ending in a `/` so the file names don't run into it.
    fn assets_base(&self) -> Option<std::borrow::Cow<'_, str>> {
        self.assets.as_deref().map(|a| if a.is_empty() || a.ends_with('/') { a.into() } else { format!("{a}/").into() })
    }

    /// Every file pages may link: the runtime, the code highlighter and the registry's
    /// declared scripts and styles, e.g. to upload to a CDN when the app starts.
    pub fn all_assets(&self) -> impl Iterator<Item = &Asset> {
        builtin_assets().iter().chain(self.registry.assets())
    }

    /// Renders the document. `data` is read-only server data available to expressions
    /// alongside `state`.
    pub fn render(&self, ir: &Ir, data: &Json) -> Result<Page, RenderError> {
        self.render_page(ir, data, true)
    }

    /// What [`render`](Self::render) would reject, as diagnostics: problems only a render
    /// finds, such as a prop whose value the component can't use. [`resolve`](Self::resolve)
    /// checks the document's shape; this checks it against `data`, sample server data
    /// shaped like the real thing. `irender validate` runs it after resolving.
    pub fn check(&self, ir: &Ir, data: &Json) -> Result<(), Diagnostics> {
        self.render_page(ir, data, true).map(|_| ()).map_err(|e| Diagnostics::single(e.path, e.message))
    }

    /// Renders `ir` as a piece of another iRender page, such as the UI in a chat
    /// message. Its styles leave out the theme's variables, so it takes the host page's
    /// theme. Insert its [`Page::embedded`] markup into the page and start it with
    /// `window.__irender.mount(element)`.
    pub fn render_embedded(&self, ir: &Ir, data: &Json) -> Result<Page, RenderError> {
        self.render_page(ir, data, false)
    }

    fn render_page(&self, ir: &Ir, data: &Json, theme: bool) -> Result<Page, RenderError> {
        #[cfg(feature = "tracing")]
        let _span = tracing::debug_span!("irender.render", embedded = !theme).entered();
        let start = self.stats.then(stats::now).flatten();
        #[cfg(feature = "parallel")]
        let parallel = self.parallel_min_items;
        #[cfg(not(feature = "parallel"))]
        let parallel = None;
        // State that starts from the render data, worked out from it.
        let filled;
        let state = if ir.state_from_data.is_empty() {
            &ir.state
        } else {
            let lookup = |p: &[String]| p.split_first().map_or(Json::Null, |(root, rest)| data.get(root).map_or(Json::Null, |v| irender_core::expr::lookup(v, rest)));
            filled = ir.state.iter().map(|(k, v)| (k.clone(), ir.state_from_data.get(k).map_or_else(|| v.clone(), |t| t.eval(&lookup)))).collect::<IndexMap<_, _>>();
            &filled
        };
        let mut cx = RenderCx::new(&self.registry, &self.policy, &ir.theme, &ir.labels, state, data, parallel);
        if self.stats {
            cx.collect_stats();
        }
        cx.configs_aside = self.configs_aside;
        {
            #[cfg(feature = "tracing")]
            let _span = tracing::debug_span!("irender.render.tree").entered();
            cx.render(&ir.root)?;
        }
        let page_actions = cx.page_js(&ir.page);
        let stats = cx.take_stats();
        let render::Finished { body, configs, styles, interactive, scripts: named, early } = cx.finish();
        // Only a whole page links files: an embedded piece's scripts must be in it.
        let base = self.assets_base().filter(|_| theme);
        let (css, scripts, early_scripts, linked) = {
            #[cfg(feature = "tracing")]
            let _span = tracing::debug_span!("irender.render.css").entered();
            match base {
                None => (if theme { styles.css() } else { styles.rules_css() }, named.into_values().collect(), early.into_values().collect(), None),
                Some(ref base) => {
                    let url = |a: &Asset| format!("{base}{}", a.file);
                    let (mut head_css, linked_styles, css) = styles.split(false, |name, css| declared(&self.registry.styles, name, css).is_some());
                    // The theme's variables are a file when they're a declared theme's.
                    let theme_css = styles.theme_css();
                    let theme_file = self.registry.themes.values().find(|(css, _)| *css == theme_css).map(|(_, a)| a);
                    if theme_file.is_none() {
                        head_css.push_str(&theme_css);
                    }
                    let mut linked = Linked { head_css, ..Linked::default() };
                    linked.styles = theme_file.into_iter().chain(linked_styles.iter().filter_map(|n| self.registry.styles.get(n))).map(url).collect();
                    let find = |name: &str, js: &str| declared(&self.registry.scripts, name, js).or_else(|| builtin_assets().iter().find(|a| a.name == name && a.text() == js));
                    let mut inline = Vec::new();
                    for (name, js) in named {
                        match find(name, js) {
                            Some(a) => linked.scripts.push(url(a)),
                            None => inline.push(js),
                        }
                    }
                    let mut inline_early = Vec::new();
                    for (name, js) in early {
                        match find(name, js) {
                            Some(a) => linked.early.push(url(a)),
                            None => inline_early.push(js),
                        }
                    }
                    linked.runtime = interactive.then(|| url(&builtin_assets()[0]));
                    (css, inline, inline_early, Some(linked))
                }
            }
        };
        #[cfg(feature = "lightningcss")]
        let (css, linked) = if self.minify {
            #[cfg(feature = "tracing")]
            let _span = tracing::debug_span!("irender.render.minify").entered();
            let minify = |css: &str| irender_style::minify(css).map_err(|e| RenderError { path: String::new(), message: e });
            let linked = match linked {
                Some(l) => Some(Linked { head_css: minify(&l.head_css)?, ..l }),
                None => None,
            };
            (minify(&css)?, linked)
        } else {
            (css, linked)
        };
        let state = Json::Object(state.iter().map(|(k, v)| (k.clone(), v.clone())).collect());
        let labels = (!ir.labels.is_empty() || ir.labels.lang.is_some()).then(|| ir.labels.to_json());
        let dir = ir.labels.dir();
        let mut page =
            Page { css, body, state, configs, page_actions, interactive, scripts, early_scripts, labels, lang: ir.labels.lang.clone(), dir, app: ir.app.clone(), linked, marks: self.marks, stats: None };
        if let Some(mut stats) = stats {
            stats.markup_bytes = page.body.len() as u64;
            stats.css_bytes = (page.css.len() + page.linked.as_ref().map_or(0, |l| l.head_css.len())) as u64;
            // The runtime and early scripts go with a page, not with an embedded piece,
            // and the runtime is a file when the page links them.
            let runtime = if theme && page.interactive && page.linked.is_none() { RUNTIME_JS.len() } else { 0 };
            let early = if theme { page.early_scripts.iter().map(|js| js.len()).sum() } else { 0 };
            stats.script_bytes = (page.scripts.iter().map(|js| js.len()).sum::<usize>() + early + runtime) as u64;
            if page.interactive {
                stats.state_bytes = (escape::script_json(&page.state).len() + page.labels_json().len() + page.configs_json().len()) as u64;
            }
            stats.linked_bytes = page_linked_bytes(self, page.linked.as_ref());
            stats.time = start.map(|s| s.elapsed()).unwrap_or_default();
            page.stats = Some(stats);
        }
        Ok(page)
    }
}

/// Rendered output. Use [`Page::document`] for a full page or [`Page::fragment`] to
/// embed it in your own layout.
#[derive(Debug, Clone)]
pub struct Page {
    pub css: String,
    pub body: String,
    pub state: Json,
    /// Component configs written beside the state (see [`Engine::configs_aside`]), by
    /// the key their element names.
    pub configs: IndexMap<String, Json>,
    /// The document's own `on`, `watch`, `remember` and `url`, as the runtime reads them
    /// (`<script data-i-page>`), when it has any.
    pub page_actions: Option<String>,
    /// Whether the page has bindings or actions and therefore needs the runtime.
    pub interactive: bool,
    /// Client behaviour scripts the page's components need (see
    /// [`RenderCx::global_js`]), included before the runtime.
    pub scripts: Vec<&'static str>,
    /// Scripts that run before the content is shown (see [`RenderCx::early_js`]),
    /// written right after the `<style>`.
    pub early_scripts: Vec<&'static str>,
    /// The document's `lang` and `labels` for the browser (`{ lang, labels }`), when it
    /// has either.
    pub labels: Option<Json>,
    /// The document's language: [`Page::document`]'s `<html lang>`.
    pub lang: Option<String>,
    /// `rtl` when `lang` is written right to left, else `ltr`: the root's (and
    /// [`Page::document`]'s `<html>`) `dir`.
    pub dir: &'static str,
    /// The document's `app`: [`Page::document`] links its manifest and service worker.
    pub app: Option<irender_core::AppSpec>,
    /// The files the page links, when rendered with [`Engine::assets`]. `css` and
    /// `scripts` then hold only what the page carries itself.
    pub linked: Option<Linked>,
    /// Whether the runtime records its start on the Performance timeline
    /// ([`Engine::marks`]).
    pub marks: bool,
    /// What the render did, when [`Engine::stats`] is on.
    pub stats: Option<RenderStats>,
}

/// The size of the files `linked` names.
fn page_linked_bytes(engine: &Engine, linked: Option<&Linked>) -> u64 {
    let Some(l) = linked else { return 0 };
    let base = engine.assets_base().unwrap_or_default();
    l.styles.iter().chain(&l.early).chain(&l.scripts).chain(&l.runtime)
        .filter_map(|url| engine.asset(url.strip_prefix(&*base).unwrap_or(url)))
        .map(|a| a.text().len() as u64)
        .sum()
}

/// The asset declared as `name`, if it holds `text`: one added under a declared name
/// with other content stays in the page.
fn declared<'r>(map: &'r IndexMap<&'static str, Asset>, name: &str, text: &str) -> Option<&'r Asset> {
    map.get(name).filter(|a| match &a.content {
        AssetContent::Script(js) => *js == text,
        AssetContent::Style(css) => *css == irender_style::global_rule(text),
    })
}

/// `s` escaped for an attribute value.
fn attr(s: &str) -> String {
    let mut out = String::new();
    escape::push_attr(&mut out, s);
    out
}

/// The runtime first, then the code highlighter.
fn builtin_assets() -> &'static [Asset] {
    static ASSETS: std::sync::OnceLock<[Asset; 2]> = std::sync::OnceLock::new();
    ASSETS.get_or_init(|| [Asset::script("irender-runtime", RUNTIME_JS), Asset::script(CODE_JS_KEY, CODE_JS)])
}

impl Page {
    /// `<style>`, early scripts, the root element, initial state and (if needed) the
    /// runtime.
    pub fn fragment(&self) -> String {
        let mut s = match &self.linked {
            None => format!("<style>\n{}</style>\n", self.css),
            Some(l) => {
                let mut s = format!("<style>\n{}</style>\n", l.head_css);
                for href in &l.styles {
                    s.push_str(&format!("<link rel=\"stylesheet\" href=\"{}\">\n", attr(href)));
                }
                s.push_str(&format!("<style>\n{}</style>\n", self.css));
                s
            }
        };
        for src in self.linked.iter().flat_map(|l| &l.early) {
            s.push_str(&format!("<script src=\"{}\"></script>\n", attr(src)));
        }
        for js in &self.early_scripts {
            s.push_str(&format!("<script>\n{js}</script>\n"));
        }
        s.push_str(&format!("<div data-i-root{} style=\"display:contents\">{}", self.root_attrs(), self.body));
        if self.interactive {
            s.push_str(&format!(
                "<script type=\"application/json\" data-i-state>{}</script>",
                escape::script_json(&self.state)
            ));
            s.push_str(&self.page_json());
            s.push_str(&self.labels_json());
            s.push_str(&self.configs_json());
        }
        s.push_str("</div>\n");
        self.push_scripts(&mut s);
        match self.linked.as_ref().and_then(|l| l.runtime.as_ref()) {
            Some(src) => s.push_str(&format!("<script src=\"{}\"></script>\n", attr(src))),
            None if self.interactive => s.push_str(&format!("<script>\n{RUNTIME_JS}</script>\n")),
            None => {}
        }
        s
    }

    /// The behaviour scripts: the linked ones, then those the page carries.
    fn push_scripts(&self, s: &mut String) {
        for src in self.linked.iter().flat_map(|l| &l.scripts) {
            s.push_str(&format!("<script src=\"{}\"></script>\n", attr(src)));
        }
        for js in &self.scripts {
            s.push_str(&format!("<script>\n{js}</script>\n"));
        }
    }

    /// Markup to insert into a page that already runs iRender: the styles, the
    /// behaviour scripts and a root with its own state, without the runtime or early
    /// scripts. Its `<script>`s only run when added as new script elements, which
    /// `window.__irender.mount` doesn't do; see `Engine::render_embedded`.
    pub fn embedded(&self) -> String {
        let mut s = String::new();
        if let Some(l) = &self.linked {
            s.push_str(&format!("<style>\n{}</style>\n", l.head_css));
            for href in &l.styles {
                s.push_str(&format!("<link rel=\"stylesheet\" href=\"{}\">\n", attr(href)));
            }
        }
        s.push_str(&format!("<style>\n{}</style>\n<div data-i-root{} style=\"display:contents\">{}", self.css, self.root_attrs(), self.body));
        if self.interactive {
            s.push_str(&format!("<script type=\"application/json\" data-i-state>{}</script>", escape::script_json(&self.state)));
            s.push_str(&self.page_json());
            s.push_str(&self.labels_json());
            s.push_str(&self.configs_json());
        }
        s.push_str("</div>\n");
        self.push_scripts(&mut s);
        s
    }

    /// The configs script (see [`Engine::configs_aside`]) for inside the root, when the
    /// page has any.
    pub fn configs_json(&self) -> String {
        if self.configs.is_empty() {
            return String::new();
        }
        let all = Json::Object(self.configs.iter().map(|(k, v)| (k.clone(), v.clone())).collect());
        format!("<script type=\"application/json\" data-i-configs>{}</script>", escape::script_json(&all))
    }

    /// The root's own attributes: ` dir="rtl"` on a right-to-left page, and
    /// `data-i-marks` when the runtime records its timings.
    fn root_attrs(&self) -> &'static str {
        match (self.dir == "rtl", self.marks) {
            (true, true) => " dir=\"rtl\" data-i-marks",
            (true, false) => " dir=\"rtl\"",
            (false, true) => " data-i-marks",
            (false, false) => "",
        }
    }

    /// The page's own actions for the runtime, beside the state.
    fn page_json(&self) -> String {
        self.page_actions.as_ref().map_or_else(String::new, |p| format!("<script type=\"application/json\" data-i-page>{p}</script>"))
    }

    /// The labels for the runtime, beside the state.
    fn labels_json(&self) -> String {
        self.labels.as_ref().map_or_else(String::new, |l| format!("<script type=\"application/json\" data-i-labels>{}</script>", escape::script_json(l)))
    }

    /// A full HTML page around [`Page::fragment`]. The `body` loses the browser's
    /// default margin and takes the theme's page colour (`color.background`, else
    /// `color.surface`), so dark mode reaches the edges of the window.
    pub fn document(&self, title: &str) -> String {
        format!(
            "<!doctype html>\n<html lang=\"{}\"{}>\n<head>\n<meta charset=\"utf-8\">\n\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1{}\">\n\
             <title>{}</title>\n{}<style>body{{margin:0;background:var(--color-background,var(--color-surface))}}</style>\n\
             </head>\n<body>\n{}</body>\n</html>\n",
            escape::text(self.lang.as_deref().unwrap_or("en")),
            self.root_attrs(),
            // Under a notch too: an app's bars pad themselves clear of it.
            if self.app.is_some() { ", viewport-fit=cover" } else { "" },
            escape::text(title),
            self.app.as_ref().map(|a| a.head()).unwrap_or_default(),
            self.fragment()
        )
    }
}
