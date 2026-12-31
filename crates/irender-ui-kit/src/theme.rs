//! The kit's neutral palette, after shadcn/ui's "zinc".

use irender_core::{Document, theme::ThemeSpec};
use serde_json::{Value as Json, json};

fn preset() -> Json {
    json!({
        "tokens": {
            "color": {
                "primary": "#18181b", "primary-hover": "#27272a", "on-primary": "#fafafa",
                "surface": "#ffffff", "text": "#09090b", "muted": "#71717a", "border": "#e4e4e7",
                "secondary": "#f4f4f5", "on-secondary": "#18181b", "accent": "#f4f4f5", "subtle": "#f4f4f5",
                "destructive": "#dc2626", "on-destructive": "#fafafa", "ring": "#a1a1aa"
            },
            "radius": { "sm": "6px", "md": "8px", "lg": "10px" }
        },
        "options": options(),
        "modes": {
            "dark": {
                "color": {
                    "primary": "#fafafa", "primary-hover": "#e4e4e7", "on-primary": "#18181b",
                    "surface": "#09090b", "text": "#fafafa", "muted": "#a1a1aa", "border": "#27272a",
                    "secondary": "#27272a", "on-secondary": "#fafafa", "accent": "#27272a", "subtle": "#27272a",
                    "destructive": "#dc2626", "on-destructive": "#fafafa", "ring": "#52525b"
                }
            }
        }
    })
}

/// Primary colours for a coloured palette, light then dark, and the series colours charts
/// take with it (`palette-chart-1` … `8`, shades of the same colour, as the chart kit's
/// scheme of that name), unless a chart colour scheme is picked.
fn accent(light: [&str; 3], dark: [&str; 3], chart_light: [&str; 8], chart_dark: [&str; 8]) -> Json {
    let colors = |p: [&str; 3], c: [&str; 8]| {
        let mut m = json!({ "primary": p[0], "primary-hover": p[1], "on-primary": p[2], "ring": p[0] });
        for (i, v) in c.iter().enumerate() {
            m[format!("palette-chart-{}", i + 1)] = json!(v);
        }
        m
    };
    json!({ "tokens": { "color": colors(light, chart_light) }, "modes": { "dark": { "color": colors(dark, chart_dark) } } })
}

/// A neutral palette: every colour, light then dark.
fn neutral(light: [&str; 10], dark: [&str; 10]) -> Json {
    let colors = |c: [&str; 10]| {
        json!({
            "primary": c[0], "primary-hover": c[1], "on-primary": c[2], "surface": c[3], "text": c[4],
            "muted": c[5], "border": c[6], "secondary": c[7], "on-secondary": c[0], "accent": c[7],
            "subtle": c[7], "ring": c[8], "sidebar": c[9]
        })
    };
    json!({ "tokens": { "color": colors(light) }, "modes": { "dark": { "color": colors(dark) } } })
}

/// The theme options the kit offers: palettes after shadcn/ui's themes, corner radius,
/// density, padding, gaps, control and icon sizes, text size, font and the rest of
/// the typography, borders, shadows, and control and card radii. `ui-theme-option` picks them; a document can add
/// choices or options of its own under `theme.options`.
fn options() -> Json {
    let mut palette = json!({
        "zinc": { "label": "Zinc" },
        "slate": neutral(
            ["#0f172a", "#1e293b", "#f8fafc", "#ffffff", "#020617", "#64748b", "#e2e8f0", "#f1f5f9", "#94a3b8", "#f8fafc"],
            ["#f8fafc", "#e2e8f0", "#0f172a", "#020617", "#f8fafc", "#94a3b8", "#1e293b", "#1e293b", "#475569", "#0f172a"],
        ),
        "stone": neutral(
            ["#1c1917", "#292524", "#fafaf9", "#ffffff", "#0c0a09", "#78716c", "#e7e5e4", "#f5f5f4", "#a8a29e", "#fafaf9"],
            ["#fafaf9", "#e7e5e4", "#1c1917", "#0c0a09", "#fafaf9", "#a8a29e", "#292524", "#292524", "#57534e", "#1c1917"],
        ),
        "rose": accent(["#be123c", "#9f1239", "#fff1f2"], ["#be123c", "#e11d48", "#fff1f2"],
            ["#e11d48", "#fb7185", "#9f1239", "#fda4af", "#be123c", "#f43f5e", "#881337", "#fecdd3"],
            ["#f43f5e", "#fda4af", "#e11d48", "#fecdd3", "#be123c", "#fb7185", "#9f1239", "#ffe4e6"]),
        "blue": accent(["#2563eb", "#1d4ed8", "#eff6ff"], ["#3b82f6", "#60a5fa", "#0b1120"],
            ["#2563eb", "#60a5fa", "#1e40af", "#93c5fd", "#1d4ed8", "#3b82f6", "#1e3a8a", "#bfdbfe"],
            ["#3b82f6", "#93c5fd", "#2563eb", "#bfdbfe", "#1d4ed8", "#60a5fa", "#1e40af", "#dbeafe"]),
        "green": accent(["#15803d", "#166534", "#f0fdf4"], ["#22c55e", "#4ade80", "#052e16"],
            ["#16a34a", "#4ade80", "#166534", "#86efac", "#15803d", "#22c55e", "#14532d", "#bbf7d0"],
            ["#22c55e", "#86efac", "#16a34a", "#bbf7d0", "#15803d", "#4ade80", "#166534", "#dcfce7"]),
        "orange": accent(["#c2410c", "#9a3412", "#fff7ed"], ["#f97316", "#fb923c", "#431407"],
            ["#ea580c", "#fb923c", "#9a3412", "#fdba74", "#c2410c", "#f97316", "#7c2d12", "#fed7aa"],
            ["#f97316", "#fdba74", "#ea580c", "#fed7aa", "#c2410c", "#fb923c", "#9a3412", "#ffedd5"]),
        "violet": accent(["#7c3aed", "#6d28d9", "#f5f3ff"], ["#7c3aed", "#8b5cf6", "#f5f3ff"],
            ["#7c3aed", "#a78bfa", "#5b21b6", "#c4b5fd", "#6d28d9", "#8b5cf6", "#4c1d95", "#ddd6fe"],
            ["#8b5cf6", "#c4b5fd", "#7c3aed", "#ddd6fe", "#6d28d9", "#a78bfa", "#5b21b6", "#ede9fe"]),
    });
    // Colours someone types or picks with `ui-theme-colors`, kept in the browser.
    palette["custom"] = json!({});
    for (name, choice) in palette.as_object_mut().unwrap() {
        let mut label = name.clone();
        label[..1].make_ascii_uppercase();
        choice["label"] = json!(label);
    }
    let radius = |label: &str, sm: &str, md: &str, lg: &str| json!({ "label": label, "tokens": { "radius": { "sm": sm, "md": md, "lg": lg } } });
    let scale = |label: &str, token: &str, v: f64| {
        let (group, key) = token.split_once('.').unwrap();
        json!({ "label": label, "tokens": { group: { key: v } } })
    };
    let font = |label: &str, family: &str| json!({ "label": label, "tokens": { "font": { "body": family } } });
    let set = |label: &str, tokens: Json| json!({ "label": label, "tokens": tokens });
    use crate::fonts::{FONTS, MONO, SANS, SERIF};
    let weights = |label: &str, m: u32, s: u32, b: u32| set(label, json!({ "font": { "weight": { "medium": m, "semibold": s, "bold": b } } }));
    let elevation = |label: &str, control: &str, card: &str, raised: &str, popover: &str, dialog: &str| {
        set(label, json!({ "elevation": { "control": control, "card": card, "card-raised": raised, "popover": popover, "dialog": dialog } }))
    };
    // The text's font and the headings': the system's sans, serif or mono, or a web
    // font (`fonts.rs`), whose file loads only once it's picked.
    let mut text_fonts = json!({ "sans": font("Sans", SANS), "serif": font("Serif", SERIF), "mono": font("Mono", MONO) });
    let mut heading_fonts = json!({
        "text": set("Same as text", json!({})),
        "sans": set("Sans", json!({ "font": { "heading": SANS } })),
        "serif": set("Serif", json!({ "font": { "heading": SERIF } })),
        "mono": set("Mono", json!({ "font": { "heading": MONO } })),
    });
    for f in FONTS {
        text_fonts[f.id] = font(f.family, &f.stack());
        heading_fonts[f.id] = set(f.family, json!({ "font": { "heading": f.stack() } }));
    }
    // Styles (`STYLES`): each sets the shape and type options at once. Their own tokens
    // are none; picking one picks the options it names (`ui-theme-option`), and a
    // document's `style` default becomes those options' defaults (`apply_theme`).
    let mut styles = json!({ "default": set("Default", json!({})) });
    for s in STYLES {
        styles[s.id] = set(s.label, json!({}));
    }
    json!({
        "style": { "label": "Style", "default": "default", "choices": styles },
        "palette": { "label": "Colour", "default": "zinc", "choices": palette },
        "radius": { "label": "Radius", "default": "0-5", "choices": {
            "0": radius("0", "0px", "0px", "0px"),
            "0-3": radius("0.3", "3px", "4px", "6px"),
            "0-5": radius("0.5", "6px", "8px", "10px"),
            "0-75": radius("0.75", "10px", "12px", "14px"),
            "1": radius("1.0", "12px", "16px", "20px"),
        } },
        // Shape: border width, shadows, and corner radii for controls and cards apart
        // from the overall radius, which they follow until picked.
        "border": { "label": "Borders", "default": "thin", "choices": {
            "thin": set("Thin", json!({ "border": { "width": "1px" } })),
            "medium": set("Medium", json!({ "border": { "width": "1.5px" } })),
            "thick": set("Thick", json!({ "border": { "width": "2px" } })),
        } },
        "elevation": { "label": "Shadows", "default": "default", "choices": {
            "flat": elevation("Flat", "none", "none", "none", "0 2px 8px rgb(0 0 0 / 0.08)", "0 4px 16px rgb(0 0 0 / 0.12)"),
            "default": elevation("Default", "0 1px 2px rgb(0 0 0 / 0.05)",
                "0 1px 2px rgb(0 0 0 / 0.04), 0 2px 6px -2px rgb(0 0 0 / 0.06)",
                "0 1px 2px rgb(0 0 0 / 0.05), 0 8px 24px -6px rgb(0 0 0 / 0.14)",
                "0 6px 18px rgb(0 0 0 / 0.12)", "0 10px 30px rgb(0 0 0 / 0.2)"),
            "raised": elevation("Raised", "0 1px 3px rgb(0 0 0 / 0.1)",
                "0 2px 4px rgb(0 0 0 / 0.06), 0 8px 20px -4px rgb(0 0 0 / 0.12)",
                "0 2px 4px rgb(0 0 0 / 0.08), 0 16px 36px -8px rgb(0 0 0 / 0.2)",
                "0 10px 28px rgb(0 0 0 / 0.18)", "0 16px 48px rgb(0 0 0 / 0.28)"),
        } },
        // How a default card is drawn: its border, shadow and fill (flat: a step off the
        // card colour, worked out where the choice is made).
        "card-style": { "label": "Card style", "default": "default", "choices": {
            "default": set("Default", json!({})),
            "outlined": set("Outlined", json!({ "card": { "shadow": "none" } })),
            "flat": set("Flat", json!({ "card": { "border": "transparent", "shadow": "none", "fill": "color-mix(in srgb, var(--color-text) 4%, var(--color-card, var(--color-surface)))" } })),
            "elevated": set("Elevated", json!({ "card": { "border": "transparent",
                "shadow": "var(--elevation-card-raised, 0 1px 2px rgb(0 0 0 / 0.05), 0 8px 24px -6px rgb(0 0 0 / 0.14))" } })),
        } },
        // The sidebar's and the header's colours, with text that reads on them.
        "sidebar": { "label": "Sidebar", "default": "default", "choices": tints("sidebar", true) },
        "header": { "label": "Header", "default": "default", "choices": tints("header", false) },
        "control-radius": { "label": "Control radius", "default": "radius", "choices": {
            "radius": set("Same as radius", json!({ "radius": { "control": "var(--radius-md)" } })),
            "square": set("Square", json!({ "radius": { "control": "0px" } })),
            "small": set("Small", json!({ "radius": { "control": "4px" } })),
            "large": set("Large", json!({ "radius": { "control": "12px" } })),
            "round": set("Round", json!({ "radius": { "control": "18px" } })),
        } },
        "card-radius": { "label": "Card radius", "default": "radius", "choices": {
            "radius": set("Same as radius", json!({ "radius": { "card": "var(--radius-lg)" } })),
            "square": set("Square", json!({ "radius": { "card": "0px" } })),
            "small": set("Small", json!({ "radius": { "card": "6px" } })),
            "large": set("Large", json!({ "radius": { "card": "16px" } })),
            "x-large": set("Extra large", json!({ "radius": { "card": "24px" } })),
        } },
        "density": { "label": "Density", "default": "default", "choices": {
            "compact": scale("Compact", "space.scale", 0.8),
            "default": scale("Default", "space.scale", 1.0),
            "comfortable": scale("Comfortable", "space.scale", 1.2),
        } },
        // Finer than density, and on top of it: one kind of spacing or size each.
        "padding": { "label": "Padding", "default": "default", "choices": {
            "tight": scale("Tight", "space.inset", 0.75),
            "default": scale("Default", "space.inset", 1.0),
            "roomy": scale("Roomy", "space.inset", 1.25),
        } },
        "gap": { "label": "Gaps", "default": "default", "choices": {
            "tight": scale("Tight", "space.gap", 0.75),
            "default": scale("Default", "space.gap", 1.0),
            "roomy": scale("Roomy", "space.gap", 1.25),
        } },
        "control-size": { "label": "Control size", "default": "default", "choices": {
            "small": scale("Small", "size.control", 0.889),
            "default": scale("Default", "size.control", 1.0),
            "large": scale("Large", "size.control", 1.111),
        } },
        "icon-size": { "label": "Icon size", "default": "default", "choices": {
            "small": scale("Small", "size.icon", 0.875),
            "default": scale("Default", "size.icon", 1.0),
            "large": scale("Large", "size.icon", 1.25),
        } },
        // Thinner icon lines: the built-in icons' 2 px strokes at 1.5 or 1.
        "icon-stroke": { "label": "Icon stroke", "default": "default", "choices": {
            "thin": scale("Thin", "size.icon-stroke", 0.5),
            "light": scale("Light", "size.icon-stroke", 0.75),
            "default": scale("Default", "size.icon-stroke", 1.0),
        } },
        "text-size": { "label": "Text size", "default": "default", "choices": {
            "small": scale("Small", "font.scale", 0.9),
            "default": scale("Default", "font.scale", 1.0),
            "large": scale("Large", "font.scale", 1.125),
        } },
        "font": { "label": "Font", "default": "sans", "choices": text_fonts },
        // Typography beyond the font: headings, weights, line height and tracking.
        // Headings keep the text's font until one is picked.
        "heading-font": { "label": "Heading font", "default": "text", "choices": heading_fonts },
        "font-weight": { "label": "Weight", "default": "default", "choices": {
            "lighter": weights("Lighter", 400, 500, 600),
            "default": weights("Default", 500, 600, 700),
            "bolder": weights("Bolder", 600, 700, 800),
        } },
        "line-height": { "label": "Line height", "default": "default", "choices": {
            "tight": scale("Tight", "font.leading", 1.35),
            // Nothing: the page's own line height until one is picked.
            "default": set("Default", json!({})),
            "relaxed": scale("Relaxed", "font.leading", 1.7),
        } },
        "letter-spacing": { "label": "Letter spacing", "default": "default", "choices": {
            "tight": set("Tight", json!({ "font": { "tracking": "-0.01em" } })),
            "default": set("Default", json!({})),
            "wide": set("Wide", json!({ "font": { "tracking": "0.025em" } })),
        } },
        // How long the kit's transitions and animations take, as a multiple of their own
        // (the early script plays them faster or slower); none finishes them at once.
        "motion": { "label": "Motion", "default": "default", "choices": {
            "fast": scale("Fast", "motion.scale", 0.5),
            "default": scale("Default", "motion.scale", 1.0),
            "slow": scale("Slow", "motion.scale", 1.5),
            "none": scale("None", "motion.scale", 0.0),
        } },
    })
}

/// A named style: the choice it makes for some of `STYLE_OPTIONS`; the rest stay at the
/// kit's defaults.
pub(crate) struct Style {
    pub id: &'static str,
    pub label: &'static str,
    pub sets: &'static [(&'static str, &'static str)],
}

/// The options a style decides: shape, spacing and type. Not the colours, which are the
/// brand's, nor the sidebar, header, sizes of controls and icons, or motion.
pub(crate) const STYLE_OPTIONS: &[&str] = &[
    "radius", "border", "elevation", "card-style", "control-radius", "card-radius", "density", "padding", "gap",
    "text-size", "font", "heading-font", "font-weight", "line-height", "letter-spacing",
];

pub(crate) const STYLES: &[Style] = &[
    // A magazine's page: a serif to read, a display serif for headings, hairline cards
    // without shadows, small corners, room around everything, lighter weights.
    Style { id: "editorial", label: "Editorial", sets: &[
        ("font", "newsreader"), ("heading-font", "instrument-serif"), ("radius", "0-3"), ("card-radius", "small"),
        ("elevation", "flat"), ("card-style", "outlined"), ("text-size", "large"), ("line-height", "relaxed"),
        ("font-weight", "lighter"), ("gap", "roomy"),
    ] },
    // Quiet and soft: a rounded sans, a soft serif for headings, flat filled cards with
    // no lines, generous corners and padding.
    Style { id: "warm-minimal", label: "Warm minimal", sets: &[
        ("font", "dm-sans"), ("heading-font", "fraunces"), ("radius", "0-75"), ("elevation", "flat"),
        ("card-style", "flat"), ("padding", "roomy"), ("gap", "roomy"), ("line-height", "relaxed"),
    ] },
    // Depth without lines: raised cards and controls, large round corners, a friendly
    // geometric sans.
    Style { id: "soft-depth", label: "Soft depth", sets: &[
        ("font", "manrope"), ("radius", "1"), ("card-radius", "x-large"), ("control-radius", "round"),
        ("elevation", "raised"), ("card-style", "elevated"), ("padding", "roomy"), ("font-weight", "bolder"),
    ] },
    // A tool's: compact, hairlines and small corners, a neutral sans set tight.
    Style { id: "crisp", label: "Crisp", sets: &[
        ("font", "geist"), ("radius", "0-3"), ("elevation", "flat"), ("card-style", "outlined"),
        ("density", "compact"), ("letter-spacing", "tight"), ("line-height", "tight"),
    ] },
    // Loud: square corners, thick borders, a grotesque for headings, heavy weights.
    Style { id: "bold", label: "Bold", sets: &[
        ("font", "inter"), ("heading-font", "space-grotesk"), ("radius", "0"), ("border", "thick"),
        ("elevation", "flat"), ("card-style", "outlined"), ("font-weight", "bolder"), ("letter-spacing", "tight"),
    ] },
];

/// What picking each style picks: for every style, each of `STYLE_OPTIONS` and its
/// choice, `null` where that's the page's default (`defaults`), which clears the pick.
pub(crate) fn style_picks(defaults: &dyn Fn(&str) -> Option<String>) -> Json {
    let kit = options();
    let mut out = json!({});
    let mut pick = |id: &str, sets: &[(&str, &str)]| {
        let mut m = json!({});
        for &o in STYLE_OPTIONS {
            let choice = sets.iter().find(|(k, _)| *k == o).map(|(_, v)| v.to_string()).or_else(|| kit[o]["default"].as_str().map(String::from));
            m[o] = match choice {
                Some(c) if defaults(o).as_deref() != Some(c.as_str()) => json!(c),
                _ => Json::Null,
            };
        }
        out[id] = m;
    };
    pick("default", &[]);
    for s in STYLES {
        pick(s.id, s.sets);
    }
    out
}

/// The sidebar's or header's choices: the default, the page's own colour (sidebar only;
/// the header has it by default), a tint of the primary, a dark panel in light mode and
/// the primary itself. Each sets `color.<name>`, and `color.on-<name>` where the text changes.
fn tints(name: &str, plain: bool) -> Json {
    let color = |bg: &str, on: Option<&str>| {
        let mut c = json!({ name: bg });
        if let Some(on) = on {
            c[format!("on-{name}")] = json!(on);
        }
        c
    };
    let mut choices = json!({ "default": { "label": "Default", "tokens": {} } });
    if plain {
        choices["plain"] = json!({ "label": "Plain", "tokens": { "color": color("var(--color-background, var(--color-surface))", None) } });
    }
    choices["tinted"] = json!({ "label": "Tinted",
        "tokens": { "color": color("color-mix(in srgb, var(--color-primary) 8%, var(--color-surface))", None) } });
    choices["contrast"] = json!({ "label": "Contrast",
        "tokens": { "color": color("#18181b", Some("#fafafa")) },
        "modes": { "dark": { "color": color("#18181b", Some("#fafafa")) } } });
    choices["primary"] = json!({ "label": "Primary",
        "tokens": { "color": color("var(--color-primary)", Some("var(--color-on-primary)")) } });
    choices
}

/// The kit's palette as a document `theme`.
pub fn theme() -> ThemeSpec {
    serde_json::from_value(preset()).expect("the preset is a valid theme")
}

/// Merges the kit's palette under `doc`'s own theme: tokens the document sets
/// keep their values.
pub fn apply_theme(doc: &mut Document) {
    let mut merged = preset();
    let own = serde_json::to_value(&doc.theme).expect("a theme serializes");
    // A style as the default: the options it sets default to its choices, unless the
    // document picks their defaults itself.
    let style = own["options"]["style"]["default"].as_str().and_then(|id| STYLES.iter().find(|s| s.id == id));
    if let Some(style) = style {
        for (option, choice) in style.sets {
            merged["options"][option]["default"] = json!(choice);
        }
    }
    merge(&mut merged, own);
    doc.theme = serde_json::from_value(merged).expect("merging two themes gives a theme");
}

fn merge(base: &mut Json, over: Json) {
    match (base, over) {
        (Json::Object(base), Json::Object(over)) => {
            for (k, v) in over {
                merge(base.entry(k).or_insert(Json::Null), v);
            }
        }
        (base, over) => *base = over,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use irender_core::{Format, parse};

    #[test]
    fn document_tokens_win() {
        let mut doc = parse(
            r##"{ "version": 1, "theme": { "tokens": { "color": { "primary": "#e11d48" } },
                  "variants": { "brand": "[data-brand] &" } }, "root": { "type": "x" } }"##,
            Format::Json,
        )
        .unwrap();
        apply_theme(&mut doc);
        let color = &doc.theme.tokens["color"];
        assert_eq!(color["primary"], "#e11d48");
        assert_eq!(color["destructive"], "#dc2626");
        assert_eq!(doc.theme.modes["dark"]["color"]["surface"], "#09090b");
        assert_eq!(doc.theme.variants["brand"], "[data-brand] &");
    }

    #[test]
    fn a_style_sets_the_defaults_the_document_leaves() {
        let mut doc = parse(
            r##"{ "version": 1, "theme": { "options": { "style": { "default": "editorial" }, "radius": { "default": "1" } } },
                  "root": { "type": "x" } }"##,
            Format::Json,
        )
        .unwrap();
        apply_theme(&mut doc);
        let o = &doc.theme.options;
        assert_eq!(o["font"].default.as_deref(), Some("newsreader"));
        assert_eq!(o["heading-font"].default.as_deref(), Some("instrument-serif"));
        assert_eq!(o["radius"].default.as_deref(), Some("1"), "the document's own default wins");
        assert_eq!(o["density"].default.as_deref(), Some("default"));
    }

    #[test]
    fn every_style_names_real_choices() {
        let kit = options();
        for s in STYLES {
            for (o, c) in s.sets {
                assert!(STYLE_OPTIONS.contains(o), "{}: {o} isn't a style option", s.id);
                assert!(kit[o]["choices"].get(c).is_some(), "{}: {o} has no choice {c}", s.id);
            }
        }
        let picks = style_picks(&|o| kit[o]["default"].as_str().map(String::from));
        assert_eq!(picks["default"]["font"], Json::Null);
        assert_eq!(picks["editorial"]["font"], "newsreader");
    }
}
