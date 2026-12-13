mod icon;

use clap::{Parser, Subcommand};
use irender_core::{Document, Format, FragmentDir, Fragments, PropKind};
use irender_html::Engine;
use irender_icon_kit::{IconKit, Pack};
use serde_json::Value as Json;
use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Parser)]
#[command(name = "irender", version, about = "Build UI from configuration")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check a document and report every problem with its path.
    Validate {
        /// The document (.json, .yaml or .yml), or `-` for JSON on stdin.
        file: PathBuf,
        /// Sample server data (JSON or YAML): the document is also rendered with it, which
        /// finds problems only a render can (a prop value a component can't use).
        #[arg(long)]
        data: Option<PathBuf>,
        /// Apply the untrusted policy (for user- or LLM-written documents).
        #[arg(long)]
        untrusted: bool,
        /// With --untrusted: let `ui-iframe` embed https pages, in a sandbox the
        /// document can't widen.
        #[arg(long)]
        sandboxed_frames: bool,
        /// With --untrusted: sandboxed frames show only this site (`maps.example.com`, or
        /// `*.example.com` for every host under it). Repeatable; turns on --sandboxed-frames.
        #[arg(long = "frame-site", value_name = "HOST")]
        frame_sites: Vec<String>,
        /// Treat CSS warnings as errors.
        #[arg(long)]
        strict_css: bool,
        /// Also review the design, as warnings: text with too little contrast against
        /// what's behind it (the theme's own pairs too), spacing off the 4px scale, more
        /// than six text sizes, and long runs of cards that are all alike.
        #[arg(long)]
        design: bool,
        /// Directory that `include` nodes read fragments from (`<name>.json` / `.yaml`).
        /// Repeatable: the first directory that has a fragment wins.
        #[arg(long, value_name = "DIR")]
        fragments: Vec<PathBuf>,
        /// Enable the `ui-*` components and the kit's theme (irender-ui-kit).
        #[arg(long)]
        ui_kit: bool,
        /// Enable `ui-chart` and `ui-sparkline` and the chart colours (irender-chart-kit).
        #[arg(long)]
        chart_kit: bool,
        /// Enable `ui-flow` and its node, edge, port and panel templates (irender-flow-kit).
        #[arg(long)]
        flow_kit: bool,
        /// Enable `ui-markdown` and `ui-markdown-editor` (irender-markdown-kit).
        #[arg(long)]
        markdown_kit: bool,
        /// Enable `ui-map`, its popups and panels (irender-map-kit).
        #[arg(long)]
        map_kit: bool,
        /// Enable `ui-twin`, 3D digital twins with three.js (irender-twin-kit).
        #[arg(long)]
        twin_kit: bool,
        #[command(flatten)]
        icons: IconArgs,
    },
    /// Render a document to HTML.
    Render {
        /// The document (.json, .yaml or .yml), or `-` for JSON on stdin.
        file: PathBuf,
        /// Server data (JSON or YAML) available to expressions.
        #[arg(long)]
        data: Option<PathBuf>,
        /// Write to this file instead of stdout.
        #[arg(short, long)]
        out: Option<PathBuf>,
        #[arg(long)]
        untrusted: bool,
        /// With --untrusted: let `ui-iframe` embed https pages, in a sandbox the
        /// document can't widen.
        #[arg(long)]
        sandboxed_frames: bool,
        /// With --untrusted: sandboxed frames show only this site (`maps.example.com`, or
        /// `*.example.com` for every host under it). Repeatable; turns on --sandboxed-frames.
        #[arg(long = "frame-site", value_name = "HOST")]
        frame_sites: Vec<String>,
        /// Treat CSS warnings as errors.
        #[arg(long)]
        strict_css: bool,
        /// Directory that `include` nodes read fragments from (`<name>.json` / `.yaml`).
        /// Repeatable: the first directory that has a fragment wins.
        #[arg(long, value_name = "DIR")]
        fragments: Vec<PathBuf>,
        /// Enable the `ui-*` components and the kit's theme (irender-ui-kit).
        #[arg(long)]
        ui_kit: bool,
        /// Enable `ui-chart` and `ui-sparkline` and the chart colours (irender-chart-kit).
        #[arg(long)]
        chart_kit: bool,
        /// Enable `ui-flow` and its node, edge, port and panel templates (irender-flow-kit).
        #[arg(long)]
        flow_kit: bool,
        /// Enable `ui-markdown` and `ui-markdown-editor` (irender-markdown-kit).
        #[arg(long)]
        markdown_kit: bool,
        /// Enable `ui-map`, its popups and panels (irender-map-kit).
        #[arg(long)]
        map_kit: bool,
        /// Enable `ui-twin`, 3D digital twins with three.js (irender-twin-kit).
        #[arg(long)]
        twin_kit: bool,
        /// The Google Maps API key for maps with `provider: google` (default: the
        /// GOOGLE_MAPS_API_KEY environment variable). Pages carry it, so restrict it to your sites.
        #[arg(long, value_name = "KEY")]
        google_maps_key: Option<String>,
        /// With --ui-kit: give each `ui-image` that has a `prompt` and no `src` this
        /// address, `{prompt}` replaced by its prompt (URL-encoded): a picture generator
        /// or stock search the host runs, e.g. `/api/picture?prompt={prompt}`.
        #[arg(long, value_name = "TEMPLATE")]
        picture_url: Option<String>,
        #[command(flatten)]
        icons: IconArgs,
        /// Emit an embeddable fragment instead of a full HTML document.
        #[arg(long)]
        fragment: bool,
        /// Emit a piece of another iRender page, such as a chat message's UI: no theme
        /// variables and no runtime, for `window.__irender.mount`.
        #[arg(long, conflicts_with = "fragment")]
        embed: bool,
        #[arg(long)]
        minify: bool,
        #[arg(long, default_value = "iRender")]
        title: String,
        /// Print how long each phase took (to stderr).
        #[arg(long)]
        timings: bool,
        /// Render lists with at least this many items on several threads.
        #[arg(long, value_name = "MIN_ITEMS")]
        parallel: Option<usize>,
        /// Render this many times and report min / median / mean (implies --timings).
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..))]
        repeat: u32,
        /// Print what the page is made of (to stderr): nodes as rendered, markup, CSS,
        /// script and state bytes, and each component kind's count, bytes and time.
        #[arg(long)]
        stats: bool,
        /// Link the kits' scripts and page-level CSS and the runtime as files under this
        /// URL instead of writing them into the page. A relative URL (`assets/`) also
        /// writes the files the page links there, beside --out.
        #[arg(long, value_name = "URL")]
        assets: Option<String>,
        /// Have the runtime record its start on the browser's Performance timeline
        /// (`irender:mount`, `irender:behavior:<name>`, `irender:chart:init`, …).
        #[arg(long)]
        marks: bool,
    },
    /// Make rendered pages an installable app: writes the manifest, the service worker and
    /// the icons of the document's `app` into a folder that's been rendered into.
    App {
        /// A document with `app` (.json, .yaml or .yml).
        file: PathBuf,
        /// The folder with the rendered pages.
        #[arg(long, value_name = "DIR")]
        dir: PathBuf,
    },
    /// Print the JSON Schema for documents.
    Schema,
    /// List the available components and their props.
    Components {
        /// Include the `ui-*` components from irender-ui-kit.
        #[arg(long)]
        ui_kit: bool,
        /// Include `ui-chart` and `ui-sparkline` from irender-chart-kit.
        #[arg(long)]
        chart_kit: bool,
        /// Enable `ui-flow` and its node, edge, port and panel templates (irender-flow-kit).
        #[arg(long)]
        flow_kit: bool,
        /// Enable `ui-markdown` and `ui-markdown-editor` (irender-markdown-kit).
        #[arg(long)]
        markdown_kit: bool,
        /// Enable `ui-map`, its popups and panels (irender-map-kit).
        #[arg(long)]
        map_kit: bool,
        /// Enable `ui-twin`, 3D digital twins with three.js (irender-twin-kit).
        #[arg(long)]
        twin_kit: bool,
        #[command(flatten)]
        icons: IconArgs,
        /// Print JSON: `{ "components": [{ "name", "doc", "props": [{ "name", "type", "values", "required", "doc" }], "parts", "children" }] }`.
        #[arg(long)]
        json: bool,
    },
    /// List the icon packs and their icons (irender-icon-kit).
    Icons {
        /// Only this pack.
        pack: Option<String>,
        /// Find icons by their names, tags and packs, best first (`--search "bin"`).
        #[arg(long, value_name = "WORDS")]
        search: Option<String>,
        /// Print JSON: `{ "packs": [{ "id", "title", "description", "icons": [...], "tags": { name: [...] } }], "icons": [{ "pack", "name", "tags" }] }`,
        /// or with `--search`, `{ "found": [{ "pack", "name", "tags" }] }`.
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        icons: IconArgs,
    },
}

#[derive(clap::Args, Clone, Default)]
struct IconArgs {
    /// Enable `ui-icon` with the built-in icon packs (irender-icon-kit).
    #[arg(long)]
    icon_kit: bool,
    /// Add an icon pack from a directory of SVG files, as `DIR` (the pack is named
    /// after the directory) or `NAME=DIR`. Repeatable; implies --icon-kit.
    #[arg(long = "icons", value_name = "[NAME=]DIR")]
    packs: Vec<String>,
}

impl IconArgs {
    fn enabled(&self) -> bool {
        self.icon_kit || !self.packs.is_empty()
    }

    /// The built-in packs, then the ones from `--icons`.
    fn kit(&self) -> Result<IconKit, String> {
        let mut kit = IconKit::new();
        for arg in &self.packs {
            let (name, dir) = match arg.split_once('=') {
                Some((name, dir)) => (name.to_string(), PathBuf::from(dir)),
                None => {
                    let dir = PathBuf::from(arg);
                    let name = dir.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                    (name, dir)
                }
            };
            kit = kit.with(Pack::from_dir(&name, &dir).map_err(|e| format!("--icons {arg}: {e}"))?);
        }
        Ok(kit)
    }
}

fn main() -> ExitCode {
    match run(Cli::parse().command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn read(path: &Path) -> Result<(String, Format), String> {
    // `-` is a JSON document on stdin, e.g. a chat reply's UI from a server.
    if path == Path::new("-") {
        let mut src = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut src).map_err(|e| format!("stdin: {e}"))?;
        return Ok((src, Format::Json));
    }
    let format = Format::from_path(path)
        .ok_or_else(|| format!("{}: unsupported file type (use .json, .yaml or .yml)", path.display()))?;
    let src = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((src, format))
}

/// The optional component kits a command enables.
#[derive(Clone)]
struct Kits {
    ui: bool,
    chart: bool,
    flow: bool,
    markdown: bool,
    map: bool,
    twin: bool,
    google_maps_key: Option<String>,
    picture_url: Option<String>,
    icons: IconArgs,
}

impl Kits {
    /// The kits' theme tokens, so their styles resolve.
    fn apply_themes(&self, doc: &mut Document) {
        if self.ui {
            irender_ui_kit::apply_theme(doc);
        }
        if self.chart {
            irender_chart_kit::apply_theme(doc);
        }
    }

    /// The theme a document without one of its own ends up with.
    fn theme(&self) -> irender_core::Theme {
        let mut doc = irender_core::parse(r#"{ "version": 1, "root": { "type": "element" } }"#, Format::Json).expect("an empty document parses");
        self.apply_themes(&mut doc);
        irender_core::Theme::resolve(&doc.theme, &mut irender_core::Diagnostics::default())
    }
}

/// Fragments from several directories, the first that has one winning.
struct Dirs(Vec<FragmentDir>);

impl Fragments for Dirs {
    fn fragment(&self, name: &str) -> Result<Option<irender_core::NodeSpec>, String> {
        for dir in &self.0 {
            if let Some(f) = dir.fragment(name)? {
                return Ok(Some(f));
            }
        }
        Ok(None)
    }
}

fn engine(untrusted: bool, sandboxed_frames: bool, frame_sites: Vec<String>, strict_css: bool, fragments: Vec<PathBuf>, kits: &Kits) -> Result<Engine, String> {
    let mut engine = if untrusted { Engine::untrusted() } else { Engine::new() };
    if untrusted && !frame_sites.is_empty() {
        engine.policy = engine.policy.with_frame_sites(frame_sites);
    } else if untrusted && sandboxed_frames {
        engine.policy = engine.policy.with_sandboxed_frames();
    }
    if kits.ui {
        irender_ui_kit::register(&mut engine.registry);
    }
    if kits.chart {
        irender_chart_kit::register(&mut engine.registry);
    }
    if kits.flow {
        irender_flow_kit::register(&mut engine.registry);
    }
    if kits.markdown {
        irender_markdown_kit::register(&mut engine.registry);
    }
    if kits.map {
        let google_key = kits.google_maps_key.clone().or_else(|| std::env::var("GOOGLE_MAPS_API_KEY").ok()).filter(|k| !k.is_empty());
        irender_map_kit::register_with(&mut engine.registry, irender_map_kit::MapKit { google_key, ..Default::default() });
    }
    if kits.twin {
        irender_twin_kit::register(&mut engine.registry);
    }
    if kits.icons.enabled() {
        irender_icon_kit::register_with(&mut engine.registry, kits.icons.kit()?);
    }
    engine.strict_css = strict_css;
    if !fragments.is_empty() {
        engine.fragments = Some(Arc::new(Dirs(fragments.into_iter().map(FragmentDir).collect())) as Arc<dyn Fragments>);
    }
    Ok(engine)
}

struct Loaded {
    ir: irender_core::Ir,
    /// The document, with the kits' themes merged in, and its theme as written.
    doc: Document,
    own_theme: irender_core::theme::ThemeSpec,
    parse: Duration,
    resolve: Duration,
}

fn load(engine: &Engine, file: &Path, kits: &Kits) -> Result<Loaded, String> {
    let (src, format) = read(file)?;
    let problems = |d: irender_core::Diagnostics| {
        let n = d.len();
        format!("{}: {n} problem{}\n{d}", file.display(), if n == 1 { "" } else { "s" })
    };
    let start = Instant::now();
    let mut doc = irender_core::parse(&src, format).map_err(problems)?;
    let own_theme = doc.theme.clone();
    kits.apply_themes(&mut doc);
    if let (true, Some(template)) = (kits.ui, &kits.picture_url) {
        irender_ui_kit::fill_pictures(&mut doc, |prompt| Some(irender_ui_kit::picture_url(template, prompt)));
    }
    if kits.ui {
        // Messages whose `ui` is a document or node show it, rendered now.
        irender_ui_kit::render_message_ui(&mut doc, |ui| embed(engine, kits, ui))
            .map_err(|e| format!("{}: {e}", file.display()))?;
    }
    let parse = start.elapsed();
    let start = Instant::now();
    let ir = engine.resolve(&doc).map_err(problems)?;
    let resolve = start.elapsed();
    for w in ir.warnings.iter() {
        eprintln!("{}: {w}", file.display());
    }
    Ok(Loaded { ir, doc, own_theme, parse, resolve })
}

/// Server data from `--data` (JSON or YAML), or an empty object.
fn read_data(path: Option<PathBuf>) -> Result<Json, String> {
    let Some(path) = path else { return Ok(Json::Object(Default::default())) };
    let (src, format) = read(&path)?;
    irender_core::parse_as::<Json>(&src, format).map_err(|d| format!("{}: {d}", path.display()))
}

/// A message's UI as a piece of the page, rendered with the same kits.
fn embed(engine: &Engine, kits: &Kits, ui: &Json) -> Result<String, String> {
    irender_ui_kit::render_ui(engine, ui, |doc| kits.apply_themes(doc))
}

fn ms(d: Duration) -> String {
    format!("{:.3} ms", d.as_secs_f64() * 1000.0)
}

fn kb(bytes: usize) -> String {
    format!("{:.1} KB", bytes as f64 / 1024.0)
}

/// Writes the files `linked` names beside `out`, when `base` is a relative URL.
fn write_assets(engine: &Engine, base: &str, out: &Path, linked: &irender_html::Linked) -> Result<(), String> {
    if base.starts_with('/') || base.contains("://") {
        return Ok(());
    }
    let dir = out.parent().unwrap_or(Path::new(".")).join(base);
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for url in linked.styles.iter().chain(&linked.early).chain(&linked.scripts).chain(&linked.runtime) {
        let file = url.strip_prefix(base).unwrap_or(url);
        let asset = engine.asset(file).ok_or_else(|| format!("no asset {file}"))?;
        let path = dir.join(&asset.file);
        // Named by their content, so one already there is the same.
        if !path.exists() {
            fs::write(&path, asset.text()).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}

/// The `--stats` report: the page's parts, then the kinds that wrote the most markup.
fn print_stats(stats: &irender_html::RenderStats, html: usize) {
    let share = |bytes: u64| format!("{:>10} {:>5.1}%", kb(bytes as usize), bytes as f64 * 100.0 / html.max(1) as f64);
    eprintln!("stats: {} nodes rendered, {} deep, {} html", stats.nodes_rendered, stats.max_depth, kb(html));
    eprintln!("  markup  {}", share(stats.markup_bytes));
    eprintln!("  css     {}", share(stats.css_bytes));
    eprintln!("  script  {}", share(stats.script_bytes));
    eprintln!("  state   {}", share(stats.state_bytes));
    if stats.linked_bytes > 0 {
        eprintln!("  linked  {:>10}  in files, read once", kb(stats.linked_bytes as usize));
    }
    eprintln!("  {:<24} {:>6} {:>10} {:>10} {:>10}", "kind", "count", "own", "with kids", "own time");
    for (kind, k) in stats.kinds_by_bytes() {
        eprintln!("  {kind:<24} {:>6} {:>10} {:>10} {:>10}", k.count, kb(k.bytes as usize), kb(k.total_bytes as usize), ms(k.time));
    }
}

fn summary(times: &mut [Duration]) -> String {
    times.sort();
    if times.len() == 1 {
        return ms(times[0]);
    }
    let mean = times.iter().sum::<Duration>() / times.len() as u32;
    format!("min {}  median {}  mean {}", ms(times[0]), ms(times[times.len() / 2]), ms(mean))
}

fn run(command: Command) -> Result<(), String> {
    match command {
        Command::Validate { file, data, untrusted, sandboxed_frames, frame_sites, strict_css, design, fragments, ui_kit, chart_kit, flow_kit, markdown_kit, map_kit, twin_kit, icons } => {
            let kits = Kits { ui: ui_kit, chart: chart_kit, flow: flow_kit, markdown: markdown_kit, map: map_kit, twin: twin_kit, google_maps_key: None, picture_url: None, icons };
            let engine = engine(untrusted, sandboxed_frames, frame_sites, strict_css, fragments, &kits)?;
            let Loaded { ir, doc, own_theme, .. } = load(&engine, &file, &kits)?;
            // Rendered too: some problems only show then.
            engine.check(&ir, &read_data(data)?).map_err(|d| format!("{}: 1 problem\n{d}", file.display()))?;
            if design {
                let theme = irender_core::Theme::resolve(&doc.theme, &mut irender_core::Diagnostics::default());
                for w in irender_core::design::review(&doc, &theme, &own_theme).iter() {
                    eprintln!("{}: design: {w}", file.display());
                }
            }
            println!("{}: ok", file.display());
        }
        Command::Render {
            file,
            data,
            out,
            untrusted,
            sandboxed_frames,
            frame_sites,
            strict_css,
            fragments,
            ui_kit,
            chart_kit,
            flow_kit,
            markdown_kit,
            map_kit,
            twin_kit,
            google_maps_key,
            picture_url,
            icons,
            fragment,
            embed,
            minify,
            title,
            timings,
            parallel,
            repeat,
            stats,
            assets,
            marks,
        } => {
            let kits = Kits { ui: ui_kit, chart: chart_kit, flow: flow_kit, markdown: markdown_kit, map: map_kit, twin: twin_kit, google_maps_key, picture_url, icons };
            let mut engine = engine(untrusted, sandboxed_frames, frame_sites, strict_css, fragments, &kits)?;
            engine.minify = minify;
            engine.parallel_min_items = parallel;
            engine.stats = stats;
            engine.marks = marks;
            // A base without its slash would run into the file names.
            engine.assets = assets.map(|a| if a.ends_with('/') { a } else { format!("{a}/") });
            if engine.assets.is_some() {
                engine.registry.theme("theme", &kits.theme());
            }
            let Loaded { ir, parse, resolve, .. } = load(&engine, &file, &kits)?;
            let data = read_data(data)?;
            let mut render_times = Vec::new();
            let mut serialize_times = Vec::new();
            let mut rendered = None;
            for _ in 0..repeat {
                let start = Instant::now();
                let page = if embed { engine.render_embedded(&ir, &data) } else { engine.render(&ir, &data) };
                let page = page.map_err(|e| e.to_string())?;
                render_times.push(start.elapsed());
                let start = Instant::now();
                let html = if embed {
                    page.embedded()
                } else if fragment {
                    page.fragment()
                } else {
                    page.document(&title)
                };
                serialize_times.push(start.elapsed());
                rendered = Some((page, html));
            }
            let (page, html) = rendered.expect("repeat is at least 1");
            if timings || repeat > 1 {
                let css_note = if cfg!(debug_assertions) { "  (debug build: use --release)" } else { "" };
                eprintln!("{}: render ×{repeat}{css_note}", file.display());
                eprintln!("  parse      {}", ms(parse));
                eprintln!("  resolve    {}  (incl. CSS validation)", ms(resolve));
                eprintln!("  render     {}", summary(&mut render_times));
                eprintln!("  serialize  {}", summary(&mut serialize_times));
                eprintln!(
                    "  output     {} html ({} css), {} elements{}",
                    kb(html.len()),
                    kb(page.css.len()),
                    page.body.match_indices('<').filter(|(i, _)| !page.body[i + 1..].starts_with('/')).count(),
                    if page.interactive { ", interactive" } else { "" },
                );
            }
            if let Some(stats) = &page.stats {
                print_stats(stats, html.len());
            }
            if let (Some(base), Some(out), Some(linked)) = (&engine.assets, &out, &page.linked) {
                write_assets(&engine, base, out, linked)?;
            }
            match out {
                Some(path) => fs::write(&path, html).map_err(|e| format!("{}: {e}", path.display()))?,
                None => print!("{html}"),
            }
        }
        Command::App { file, dir } => {
            let (src, format) = read(&file)?;
            let doc = irender_core::parse(&src, format).map_err(|d| format!("{}: {d}", file.display()))?;
            let app = doc.app.as_ref().ok_or_else(|| format!("{}: it has no `app`", file.display()))?;
            let mut diags = irender_core::Diagnostics::default();
            app.check(&mut diags);
            let labels = irender_core::Labels::resolve(doc.lang.as_deref(), &doc.labels, &mut diags);
            if diags.has_errors() {
                return Err(format!("{}: {diags}", file.display()));
            }
            write_app(app, &labels, &dir)?;
        }
        Command::Schema => {
            let schema = schemars::schema_for!(Document);
            println!("{}", serde_json::to_string_pretty(&schema).map_err(|e| e.to_string())?);
        }
        Command::Components { ui_kit, chart_kit, flow_kit, markdown_kit, map_kit, twin_kit, icons, json } => {
            let engine = engine(false, false, Vec::new(), false, Vec::new(), &Kits { ui: ui_kit, chart: chart_kit, flow: flow_kit, markdown: markdown_kit, map: map_kit, twin: twin_kit, google_maps_key: None, picture_url: None, icons })?;
            if json {
                let components: Vec<Json> = engine
                    .registry
                    .iter()
                    .map(|c| {
                        let info = c.info();
                        let props: Vec<Json> = info
                            .props
                            .iter()
                            .map(|p| {
                                let (kind, values) = match p.kind {
                                    PropKind::Enum(v) => ("enum".to_string(), Some(v)),
                                    k => (format!("{k:?}").to_lowercase(), None),
                                };
                                serde_json::json!({ "name": p.name, "type": kind, "values": values, "required": p.required, "doc": p.doc })
                            })
                            .collect();
                        serde_json::json!({ "name": c.name(), "doc": info.doc, "props": props, "parts": info.parts, "children": info.children })
                    })
                    .collect();
                println!("{}", serde_json::json!({ "components": components }));
                return Ok(());
            }
            for c in engine.registry.iter() {
                let info = c.info();
                println!("{}: {}", c.name(), info.doc);
                for p in info.props {
                    let kind = match p.kind {
                        PropKind::Enum(_) => p.kind.describe(),
                        k => format!("{k:?}").to_lowercase(),
                    };
                    let required = if p.required { " (required)" } else { "" };
                    println!("  {:<12} {kind}{required}  {}", p.name, p.doc);
                }
                if !info.parts.is_empty() {
                    println!("  parts: {}", info.parts.join(", "));
                }
                println!("  children: {}", if info.children { "yes" } else { "no" });
            }
        }
        Command::Icons { pack, search, json, icons } => {
            let kit = icons.kit()?;
            if let Some(q) = search {
                let found: Vec<_> = kit.search(&q).into_iter().filter(|f| pack.as_deref().is_none_or(|p| f.pack.id() == p)).collect();
                if json {
                    let found: Vec<Json> = found.iter().map(|f| serde_json::json!({ "pack": f.pack.id(), "name": f.name, "tags": f.tags })).collect();
                    println!("{}", serde_json::json!({ "found": found }));
                } else if found.is_empty() {
                    return Err(format!("no icons found for `{q}`"));
                } else {
                    for f in found {
                        let tags = if f.tags.is_empty() { String::new() } else { format!("  ({})", f.tags.join(", ")) };
                        println!("{}:{}{tags}", f.pack.id(), f.name);
                    }
                }
                return Ok(());
            }
            let packs: Vec<_> = match &pack {
                Some(id) => vec![kit.pack(id).ok_or_else(|| format!("no icon pack `{id}`"))?],
                None => kit.packs().collect(),
            };
            if json {
                // Every icon in one list too, for a search over them all.
                let all: Vec<Json> = packs.iter().flat_map(|p| p.names().map(move |n| serde_json::json!({ "id": format!("{}:{n}", p.id()), "pack": p.id(), "name": n, "tags": p.tags(n) }))).collect();
                let packs: Vec<Json> = packs
                    .iter()
                    .map(|p| {
                        let tags: serde_json::Map<String, Json> = p.names().filter(|n| !p.tags(n).is_empty()).map(|n| (n.to_string(), serde_json::json!(p.tags(n)))).collect();
                        serde_json::json!({
                            "id": p.id(), "title": p.title(), "description": p.description(),
                            "icons": p.names().collect::<Vec<_>>(),
                            "tags": tags,
                        })
                    })
                    .collect();
                println!("{}", serde_json::json!({ "packs": packs, "icons": all }));
            } else {
                for p in packs {
                    println!("{} ({}, {} icons): {}", p.id(), p.title(), p.len(), p.description());
                    println!("  {}", p.names().collect::<Vec<_>>().join(" "));
                }
            }
        }
    }
    Ok(())
}

/// The endings of the files an app keeps unless it says.
const KEPT: &[&str] = &["html", "css", "js", "mjs", "json", "svg", "png", "jpg", "webp", "woff2", "wasm", "csv"];

/// Writes an app's manifest, icons and service worker into `dir`, among its pages.
fn write_app(app: &irender_core::AppSpec, labels: &irender_core::Labels, dir: &Path) -> Result<(), String> {
    let write = |name: &str, bytes: &[u8]| -> Result<(), String> {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))
    };
    if !dir.is_dir() {
        return Err(format!("{}: not a folder", dir.display()));
    }
    if app.icons.is_empty() {
        let made = app.icon.clone().unwrap_or_default();
        let first: String = app.name.chars().filter(|c| c.is_ascii_alphanumeric()).take(1).collect();
        let text = if made.text.is_empty() { first } else { made.text };
        let (fg, bg) = (made.color.as_deref().unwrap_or("#ffffff"), made.background.as_deref().unwrap_or("#18181b"));
        // A maskable icon's edges are cut off, so its letters keep to the middle.
        for (name, size, part) in [("icon-180", 180, 0.62), ("icon-192", 192, 0.62), ("icon-512", 512, 0.62), ("icon-maskable-512", 512, 0.46)] {
            write(&format!("icons/{name}.png"), &icon::png(&text, fg, bg, size, part))?;
        }
    }
    let manifest = serde_json::to_string_pretty(&app.manifest(labels.lang.as_deref(), labels.dir())).map_err(|e| e.to_string())?;
    write("manifest.webmanifest", manifest.as_bytes())?;

    let offline = app.offline.clone().unwrap_or_default();
    let endings: Vec<String> = offline.files.clone().unwrap_or_else(|| KEPT.iter().map(|s| s.to_string()).collect());
    let most = offline.max_kb.unwrap_or(2048) * 1024;
    let (mut files, mut hash) = (Vec::new(), 0xcbf2_9ce4_8422_2325u64);
    let mut also = offline.also.clone();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let mut inside: Vec<_> = fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))?.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        inside.sort();
        for path in inside {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
            if name.starts_with('.') || name == "sw.js" {
                continue;
            }
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let ending = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
            if !endings.iter().any(|e| e.trim_start_matches('.') == ending) {
                continue;
            }
            let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            if ending == "html" {
                for url in libraries(&String::from_utf8_lossy(&bytes)) {
                    if !also.contains(&url) {
                        also.push(url);
                    }
                }
            }
            for b in &bytes {
                hash = (hash ^ *b as u64).wrapping_mul(0x0100_0000_01b3);
            }
            if bytes.len() as u64 <= most {
                let rel = path.strip_prefix(dir).expect("inside").to_string_lossy().replace('\\', "/");
                files.push(rel);
            }
        }
    }
    files.sort();
    if let Some(f) = offline.fallback.as_ref().filter(|f| !files.contains(&f.trim_start_matches("./").to_string())) {
        return Err(format!("`offline.fallback`: there's no {f} among the files kept"));
    }
    // The start page is kept under its folder's address too.
    let mut addresses: Vec<String> = files.iter().filter_map(|f| f.strip_suffix("index.html")).map(|f| format!("./{f}")).collect();
    addresses.push("./manifest.webmanifest".into());
    addresses.extend(files.iter().map(|f| format!("./{f}")));
    let version = format!("{hash:016x}");
    write("sw.js", irender_ui_kit::service_worker(&app.worker(&version, &addresses, &also)).as_bytes())?;
    println!("{}: manifest.webmanifest, sw.js ({} files kept, {} from other sites)", dir.display(), files.len(), also.len());
    Ok(())
}

/// What a page loads from jsDelivr: the kits' libraries, pinned to a version.
fn libraries(html: &str) -> Vec<String> {
    irender_ui_kit::page_libraries(html)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_libraries_are_found() {
        let html = r#"<script src="https://cdn.jsdelivr.net/npm/echarts@6.1.0/dist/echarts.min.js"></script> {&quot;library&quot;:&quot;https://cdn.jsdelivr.net/npm/pdfjs-dist@4.10.38/build/pdf.min.mjs&quot;} "https://cdn.jsdelivr.net/npm/" + x"#;
        assert_eq!(
            libraries(html),
            ["https://cdn.jsdelivr.net/npm/echarts@6.1.0/dist/echarts.min.js", "https://cdn.jsdelivr.net/npm/pdfjs-dist@4.10.38/build/pdf.min.mjs", "https://cdn.jsdelivr.net/npm/pdfjs-dist@4.10.38/build/pdf.worker.min.mjs"]
        );
    }

    #[test]
    fn made_icons_are_small_pngs() {
        let png = icon::png("FI", "#ffffff", "#2563eb", 512, 0.62);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert!(png.len() < 40_000, "{}", png.len());
    }
}
