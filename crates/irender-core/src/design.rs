//! A design review of a document (`irender validate --design`): warnings, not errors,
//! for what usually makes a page look unconsidered. Text that doesn't stand out from
//! what's behind it, spacing off the 4px scale, more text sizes than a page needs, and
//! long runs of cards that are all alike. It reads the document as written, with its
//! theme's tokens; colours it can't work out (a gradient, a picture, a `color-mix()`)
//! are left alone rather than guessed.

use crate::{Diagnostics, Document, NodeSpec, Theme, theme::ThemeSpec};
use indexmap::IndexMap;
use serde_json::Value as Json;

/// More distinct text sizes than this on one page reads as no system at all.
const MAX_TEXT_SIZES: usize = 6;
/// This many cards in a row, alike in kind and props, with nothing to tell them apart.
const MAX_ALIKE: usize = 7;

/// Kinds a run of alike siblings is worth a warning for.
fn card_like(kind: &str) -> bool {
    kind.contains("card") && kind != "ui-card-footer" && kind != "ui-hover-card"
        || matches!(kind, "ui-feature" | "ui-stat" | "ui-testimonial" | "ui-bento-item" | "ui-tile")
}

/// Every warning for `doc`, whose theme is `theme` (the document's merged over the kits').
/// `own` is the theme as the document wrote it: the theme's pairs are checked where it
/// sets one of their colours, not where a kit's palette does.
pub fn review(doc: &Document, theme: &Theme, own: &ThemeSpec) -> Diagnostics {
    let mut d = Diagnostics::default();
    let tokens = theme.tokens();
    let mut set = Vec::new();
    flatten(&Json::Object(own.tokens.clone().into_iter().collect()), "", &mut set);
    theme_pairs(tokens, None, "theme", &set, &mut d);
    if let Some(dark) = theme.modes().get("dark") {
        let mut merged = tokens.clone();
        merged.extend(dark.iter().map(|(k, v)| (k.clone(), v.clone())));
        if let Some(m) = own.modes.get("dark") {
            flatten(&Json::Object(m.clone().into_iter().collect()), "", &mut set);
        }
        theme_pairs(&merged, Some("dark"), "theme.modes.dark", &set, &mut d);
    }
    let mut r = Review { tokens, sizes: IndexMap::new(), d };
    let page = r.token("color.background").or_else(|| r.token("color.surface"));
    let text = r.token("color.text");
    r.node(&doc.root, "root", page, text);
    if r.sizes.len() > MAX_TEXT_SIZES {
        let list = r.sizes.keys().map(|s| format!("`{s}`")).collect::<Vec<_>>().join(", ");
        let first = r.sizes.values().next().cloned().unwrap_or_default();
        r.d.warn(
            first,
            format!("{} text sizes on one page ({list}): a few on a scale (say 13, 16, 20, 28, 40) read as a system", r.sizes.len()),
        );
    }
    r.d
}

/// The theme's own pairs: text on the page, quieter text on it, and the text on its
/// coloured fills.
fn theme_pairs(tokens: &IndexMap<String, String>, mode: Option<&str>, path: &str, own: &[String], d: &mut Diagnostics) {
    let get = |k: &str| tokens.get(k).and_then(|v| color(v));
    let page = get("color.background").or_else(|| get("color.surface"));
    let pairs = [
        ("color.text", page, "the page"),
        ("color.muted", page, "the page"),
        ("color.on-primary", get("color.primary"), "`color.primary`"),
        ("color.on-secondary", get("color.secondary"), "`color.secondary`"),
        ("color.on-destructive", get("color.destructive"), "`color.destructive`"),
    ];
    let bgs = ["color.background|color.surface", "color.background|color.surface", "color.primary", "color.secondary", "color.destructive"];
    for ((fg, bg, on), bg_name) in pairs.into_iter().zip(bgs) {
        let written = |t: &str| own.iter().any(|o| o == t);
        if !written(fg) && !bg_name.split('|').any(written) {
            continue;
        }
        let (Some(f), Some(b)) = (get(fg), bg) else { continue };
        let ratio = contrast(f.over(b), b);
        if ratio < 4.5 {
            let mode = mode.map(|m| format!(" in {m} mode")).unwrap_or_default();
            d.warn(format!("{path}.{fg}"), format!("`{fg}` on {on} has a contrast of {ratio:.1}:1{mode}; text needs 4.5:1"));
        }
    }
}

/// Nested tokens as `group.name` paths.
fn flatten(v: &Json, prefix: &str, out: &mut Vec<String>) {
    match v {
        Json::Object(m) => {
            for (k, v) in m {
                let p = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                flatten(v, &p, out);
            }
        }
        _ => out.push(prefix.to_string()),
    }
}

struct Review<'a> {
    tokens: &'a IndexMap<String, String>,
    /// Each text size used, and where first.
    sizes: IndexMap<String, String>,
    d: Diagnostics,
}

impl Review<'_> {
    fn token(&self, name: &str) -> Option<Rgba> {
        self.tokens.get(name).and_then(|v| color(v))
    }

    /// A colour as written in a style: a CSS colour or a `$color.*` token, if it's one
    /// that can be worked out here.
    fn value(&self, v: &Json) -> Option<Rgba> {
        let s = v.as_str()?.trim();
        match s.strip_prefix('$') {
            Some(t) => self.token(t),
            None => color(s),
        }
    }

    /// `bg` is what's behind the node (None: not known), `fg` its text colour.
    fn node(&mut self, n: &NodeSpec, path: &str, bg: Option<Rgba>, fg: Option<Rgba>) {
        let style = &n.style;
        // What's behind its children: its own background if it's a plain colour; not
        // known if it's anything else, or a component that draws a picture or a tone.
        let own_bg = style.get("background-color").or_else(|| style.get("background"));
        let draws_own = matches!(n.kind.as_str(), "ui-pattern" | "ui-video")
            || n.props.contains_key("tone")
            || ["image", "src"].iter().any(|p| n.props.contains_key(*p)) && !n.children.is_empty()
            || n.props.get("layout").and_then(Json::as_str) == Some("background");
        // Keywords that keep what's there.
        let keeps = |v: &Json| matches!(v.as_str().map(str::trim), Some("inherit" | "currentColor" | "currentcolor" | "transparent" | "none" | "unset"));
        let own_bg = own_bg.filter(|v| !keeps(v));
        let bg = match own_bg {
            Some(v) => self.value(v).map(|c| bg.map_or(c, |b| c.over(b))),
            None if draws_own => None,
            None => bg,
        };
        let own_fg = style.get("color").filter(|v| !keeps(v));
        let fg = match own_fg {
            Some(v) => self.value(v),
            None => fg,
        };
        // A background alone matters where there's text on it, not on a dot or a bar.
        let texty = !n.children.is_empty() || ["text", "value", "label", "title"].iter().any(|p| n.props.contains_key(*p));
        if (own_fg.is_some() || own_bg.is_some() && texty)
            && let (Some(f), Some(b)) = (fg, bg)
        {
            let ratio = contrast(f.over(b), b);
            // Large text, and icons (a graphic, not text), need 3:1.
            let large = px(style.get("font-size")).is_some_and(|s| s >= 24.0);
            let icon = n.kind.ends_with("icon");
            let need = if large || icon { 3.0 } else { 4.5 };
            if ratio < need {
                let which = if own_fg.is_some() { "style.color" } else { "style.background" };
                self.d.warn(
                    format!("{path}.{which}"),
                    format!("text in {} on {} has a contrast of {ratio:.1}:1; it needs {need}:1{}", f.over(b).hex(), b.hex(), if icon { " (an icon)" } else if large { " (large text)" } else { "" }),
                );
            }
        }
        self.spacing(style, path);
        if let Some(v) = style.get("font-size") {
            let key = match v {
                Json::Number(n) => format!("{n}px"),
                Json::String(s) => s.trim().to_string(),
                _ => String::new(),
            };
            if !key.is_empty() && !key.contains("{{") {
                self.sizes.entry(key).or_insert_with(|| format!("{path}.style.font-size"));
            }
        }
        self.alike(&n.children, path);
        for (i, c) in n.children.iter().enumerate() {
            self.node(c, &format!("{path}.children[{i}]"), bg, fg);
        }
    }

    /// Padding, margins and gaps in px that aren't on the 4px scale.
    fn spacing(&mut self, style: &IndexMap<String, Json>, path: &str) {
        for (k, v) in style {
            let spacing = k == "gap" || k == "row-gap" || k == "column-gap" || k.starts_with("padding") || k.starts_with("margin");
            if !spacing {
                continue;
            }
            let parts: Vec<String> = match v {
                Json::Number(n) => vec![n.to_string()],
                Json::String(s) if !s.contains('(') && !s.contains("{{") => s.split_whitespace().map(String::from).collect(),
                _ => continue,
            };
            let off: Vec<String> = parts
                .iter()
                .filter_map(|p| {
                    let n: f64 = p.strip_suffix("px").unwrap_or(p).parse().ok()?;
                    (!on_scale(n.abs())).then(|| p.clone())
                })
                .collect();
            if !off.is_empty() {
                self.d.warn(format!("{path}.style.{k}"), format!("{} off the 4px spacing scale (0, 2, 4, 6, 8, 10, 12, 14, 16, 20, 24 …)", off.join(", ")));
            }
        }
    }

    /// A long run of siblings that are the same kind of card with the same props set.
    fn alike(&mut self, children: &[NodeSpec], path: &str) {
        let shape = |n: &NodeSpec| {
            let mut keys: Vec<&String> = n.props.keys().collect();
            keys.sort();
            // Props that change how a card looks count by value, the rest by being set.
            let looks: Vec<String> = ["variant", "tone", "size", "colSpan", "rowSpan", "image"].iter().filter_map(|p| n.props.get(*p).map(|v| format!("{p}={v}"))).collect();
            (n.kind.clone(), keys.into_iter().cloned().collect::<Vec<_>>(), looks, n.style.len())
        };
        let mut start = 0;
        for i in 1..=children.len() {
            if i < children.len() && card_like(&children[i].kind) && shape(&children[i]) == shape(&children[start]) {
                continue;
            }
            let run = i - start;
            if run >= MAX_ALIKE && card_like(&children[start].kind) {
                self.d.warn(
                    format!("{path}.children[{start}]"),
                    format!("{run} `{}` in a row, all alike: vary them (a larger first one, a different tone, an image) or show fewer", children[start].kind),
                );
            }
            start = i;
        }
    }
}

/// On the scale: 0, the hairlines 1 and 2, the half steps 6, 10 and 14, and every 4.
fn on_scale(n: f64) -> bool {
    n.fract() == 0.0 && (n % 4.0 == 0.0 || matches!(n as i64, 1 | 2 | 6 | 10 | 14))
}

/// A size in px, from a number or `Npx`.
fn px(v: Option<&Json>) -> Option<f64> {
    match v? {
        Json::Number(n) => n.as_f64(),
        Json::String(s) => s.trim().strip_suffix("px")?.parse().ok(),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Rgba([f64; 4]);

impl Rgba {
    /// This colour laid over `b` (opaque), as the eye sees it.
    fn over(self, b: Rgba) -> Rgba {
        let [r, g, bl, a] = self.0;
        let mix = |x: f64, y: f64| x * a + y * (1.0 - a);
        Rgba([mix(r, b.0[0]), mix(g, b.0[1]), mix(bl, b.0[2]), 1.0])
    }

    fn hex(self) -> String {
        let [r, g, b, _] = self.0.map(|c| c.round().clamp(0.0, 255.0) as u8);
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    fn luminance(self) -> f64 {
        let lin = |c: f64| {
            let c = c / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(self.0[0]) + 0.7152 * lin(self.0[1]) + 0.0722 * lin(self.0[2])
    }
}

fn contrast(a: Rgba, b: Rgba) -> f64 {
    let (x, y) = (a.luminance(), b.luminance());
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// A CSS colour this can read: hex, `rgb()`/`rgba()` with numbers, white and black.
fn color(s: &str) -> Option<Rgba> {
    let s = s.trim().to_ascii_lowercase();
    match s.as_str() {
        "white" => return Some(Rgba([255.0, 255.0, 255.0, 1.0])),
        "black" => return Some(Rgba([0.0, 0.0, 0.0, 1.0])),
        _ => {}
    }
    if let Some(h) = s.strip_prefix('#') {
        let h: String = match h.len() {
            3 | 4 => h.chars().flat_map(|c| [c, c]).collect(),
            6 | 8 => h.to_string(),
            _ => return None,
        };
        let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok().map(f64::from);
        let a = if h.len() == 8 { byte(6)? / 255.0 } else { 1.0 };
        return Some(Rgba([byte(0)?, byte(2)?, byte(4)?, a]));
    }
    let inner = s.strip_prefix("rgba(").or_else(|| s.strip_prefix("rgb("))?.strip_suffix(')')?;
    let nums: Vec<f64> = inner
        .split(|c: char| c == ',' || c == '/' || c.is_whitespace())
        .filter(|p| !p.is_empty())
        .map(|p| match p.strip_suffix('%') {
            Some(p) => p.parse::<f64>().map(|v| v / 100.0),
            None => p.parse(),
        })
        .collect::<Result<_, _>>()
        .ok()?;
    match nums[..] {
        [r, g, b] => Some(Rgba([r, g, b, 1.0])),
        [r, g, b, a] => Some(Rgba([r, g, b, a.clamp(0.0, 1.0)])),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Format, parse};

    fn warnings(src: &str) -> Vec<String> {
        let doc = parse(src, Format::Json).unwrap();
        let theme = Theme::resolve(&doc.theme, &mut Diagnostics::default());
        review(&doc, &theme, &doc.theme).iter().map(|d| format!("{}: {}", d.path, d.message)).collect()
    }

    #[test]
    fn colours_read() {
        assert_eq!(color("#fff"), Some(Rgba([255.0, 255.0, 255.0, 1.0])));
        assert_eq!(color("rgb(255 255 255 / 0.5)"), Some(Rgba([255.0, 255.0, 255.0, 0.5])));
        assert_eq!(color("var(--x)"), None);
        assert!((contrast(color("#000").unwrap(), color("#fff").unwrap()) - 21.0).abs() < 0.01);
    }

    #[test]
    fn finds_what_looks_unconsidered() {
        let w = warnings(
            r##"{ "version": 1,
              "theme": { "tokens": { "color": { "surface": "#ffffff", "text": "#111111", "muted": "#bbbbbb" } } },
              "root": { "type": "element", "style": { "padding": "13px 16px", "gap": 24 }, "children": [
                { "type": "text", "style": { "color": "#cccccc", "font-size": 11 } },
                { "type": "text", "style": { "color": "$color.text", "background": "#222222" } },
                { "type": "text", "style": { "color": "#ffffff", "background": "#2563eb", "font-size": 12 } },
                { "type": "element", "props": { "tone": "dark" }, "children": [ { "type": "text", "style": { "color": "#ffffff" } } ] },
                { "type": "text", "style": { "font-size": 13 } }, { "type": "text", "style": { "font-size": 14 } },
                { "type": "text", "style": { "font-size": 15 } }, { "type": "text", "style": { "font-size": 17 } },
                { "type": "text", "style": { "font-size": "22px" } }
              ] } }"##,
        );
        let has = |p: &str| w.iter().any(|x| x.starts_with(p));
        assert!(has("theme.color.muted: `color.muted` on the page"), "{w:#?}");
        assert!(has("root.style.padding: 13px off"), "{w:#?}");
        assert!(!has("root.style.gap"), "{w:#?}");
        assert!(has("root.children[0].style.color"), "{w:#?}");
        assert!(has("root.children[1].style.color"), "{w:#?}");
        assert!(!has("root.children[2]"), "white on blue reads: {w:#?}");
        assert!(!has("root.children[3]"), "a tone isn't guessed: {w:#?}");
        assert!(w.iter().any(|x| x.contains("7 text sizes")), "{w:#?}");
    }

    #[test]
    fn runs_of_alike_cards() {
        let card = r#"{ "type": "ui-card", "props": { "title": "A" } }"#;
        let eight = vec![card; 8].join(",");
        let w = warnings(&format!(r#"{{ "version": 1, "root": {{ "type": "element", "children": [{eight}] }} }}"#));
        assert!(w.iter().any(|x| x.starts_with("root.children[0]: 8 `ui-card` in a row")), "{w:#?}");
        let varied = format!(r#"{{ "type": "ui-card", "props": {{ "title": "A", "variant": "outline" }} }},{}"#, vec![card; 6].join(","));
        let w = warnings(&format!(r#"{{ "version": 1, "root": {{ "type": "element", "children": [{varied}] }} }}"#));
        assert!(w.is_empty(), "{w:#?}");
    }
}
