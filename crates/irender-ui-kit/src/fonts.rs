//! Web fonts the theme can pick: open-licence families from Fontsource, served by
//! jsDelivr at a pinned version (as the kits' libraries are, so an installed app's
//! service worker keeps them). Every page gets an `@font-face` for each, and a browser
//! fetches a font's file only once something on the page is set in it, so the ones
//! no choice picks cost a few hundred bytes of CSS and nothing else.
//!
//! A document names a font by its choice (`font: fraunces`); it never gives an address,
//! so an untrusted one can only load these files. A host with fonts of its own adds
//! their `@font-face` with `Registry::global_css` and a theme choice that names them.

use std::sync::LazyLock;

/// What kind of letter a font is: what it falls back to while it loads, or if it can't.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Sans,
    Serif,
    Mono,
}

/// One web font.
pub(crate) struct Font {
    /// The theme choice that picks it, and its file's name in the package.
    pub id: &'static str,
    /// The family name pages use, and what a picker shows.
    pub family: &'static str,
    pub kind: Kind,
    /// The weights it has: a range in one file, or a file for each.
    pub weights: Weights,
    /// Whether it has italics.
    pub italic: bool,
}

/// A font's weights: a variable font's range, in one file (`@fontsource-variable`), or
/// a static font's, a file each (`@fontsource`), of which a browser fetches only the
/// weights the page sets text in.
#[derive(Clone, Copy)]
pub(crate) enum Weights {
    Variable(u16, u16),
    Static(&'static [u16]),
}
use Weights::{Static, Variable};

const fn font(id: &'static str, family: &'static str, kind: Kind, weights: Weights, italic: bool) -> Font {
    Font { id, family, kind, weights, italic }
}

/// The fonts, sans first, then serif and mono: a short list that pairs well, with
/// serifs for display headings (Instrument Serif, Playfair Display, Cormorant
/// Garamond) and for reading (Newsreader, Source Serif 4, Fraunces).
pub(crate) const FONTS: &[Font] = &[
    font("inter", "Inter", Kind::Sans, Variable(100, 900), true),
    font("geist", "Geist", Kind::Sans, Variable(100, 900), true),
    font("dm-sans", "DM Sans", Kind::Sans, Variable(100, 1000), true),
    font("manrope", "Manrope", Kind::Sans, Variable(200, 800), false),
    font("space-grotesk", "Space Grotesk", Kind::Sans, Variable(300, 700), false),
    font("poppins", "Poppins", Kind::Sans, Static(&[300, 400, 500, 600, 700, 800]), true),
    font("fraunces", "Fraunces", Kind::Serif, Variable(100, 900), true),
    font("newsreader", "Newsreader", Kind::Serif, Variable(200, 800), true),
    font("source-serif-4", "Source Serif 4", Kind::Serif, Variable(200, 900), true),
    font("playfair-display", "Playfair Display", Kind::Serif, Variable(400, 900), true),
    font("cormorant-garamond", "Cormorant Garamond", Kind::Serif, Variable(300, 700), true),
    font("instrument-serif", "Instrument Serif", Kind::Serif, Static(&[400]), true),
    font("jetbrains-mono", "JetBrains Mono", Kind::Mono, Variable(100, 800), true),
    font("geist-mono", "Geist Mono", Kind::Mono, Variable(100, 900), true),
];

/// Fontsource's packages on jsDelivr: `@fontsource-variable/<id>` for variable fonts,
/// `@fontsource/<id>` for static ones. Pinned, so a page always gets the same file.
const VARIABLE: &str = "https://cdn.jsdelivr.net/npm/@fontsource-variable/";
const VARIABLE_VERSION: &str = "5.3.1";
const STATIC: &str = "https://cdn.jsdelivr.net/npm/@fontsource/";
const STATIC_VERSION: &str = "5.3.1";

pub(crate) const SANS: &str = "system-ui, -apple-system, 'Segoe UI', sans-serif";
pub(crate) const SERIF: &str = "ui-serif, Georgia, Cambria, 'Times New Roman', serif";
pub(crate) const MONO: &str = "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace";

impl Font {
    /// The `font-family` value: the font, then the system's fonts of its kind.
    pub fn stack(&self) -> String {
        let fallback = match self.kind {
            Kind::Sans => SANS,
            Kind::Serif => SERIF,
            Kind::Mono => MONO,
        };
        format!("'{}', {fallback}", self.family)
    }

    /// Its files: the `font-weight` each covers, and its address.
    fn files(&self, style: &str) -> Vec<(String, String)> {
        match self.weights {
            Variable(lo, hi) => {
                vec![(format!("{lo} {hi}"), format!("{VARIABLE}{}@{VARIABLE_VERSION}/files/{}-latin-wght-{style}.woff2", self.id, self.id))]
            }
            Static(ws) => ws
                .iter()
                .map(|w| (w.to_string(), format!("{STATIC}{}@{STATIC_VERSION}/files/{}-latin-{w}-{style}.woff2", self.id, self.id)))
                .collect(),
        }
    }
}

/// Every font's `@font-face`, in roman and italic, about 8 KB. `swap`: the text shows
/// at once in the fallback, and changes to the font as it arrives. The files hold
/// Fontsource's `latin` letters; others fall back to the system's, a letter at a time.
pub(crate) static CSS: LazyLock<String> = LazyLock::new(|| {
    let mut css = String::new();
    for f in FONTS {
        for style in ["normal", "italic"] {
            if style == "italic" && !f.italic {
                continue;
            }
            for (weight, url) in f.files(style) {
                css.push_str(&format!(
                    "@font-face{{font-family:'{}';font-style:{style};font-display:swap;font-weight:{weight};src:url({url}) format('woff2')}}",
                    f.family
                ));
            }
        }
    }
    css
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_font_has_a_face_and_a_unique_id() {
        let mut ids: Vec<_> = FONTS.iter().map(|f| f.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), FONTS.len());
        for f in FONTS {
            assert!(CSS.contains(&format!("font-family:'{}';font-style:normal", f.family)), "{}", f.id);
            assert_eq!(CSS.contains(&format!("font-family:'{}';font-style:italic", f.family)), f.italic, "{}", f.id);
        }
        assert!(CSS.contains("@fontsource/instrument-serif@5.3.1/files/instrument-serif-latin-400-normal.woff2"));
        assert!(CSS.contains("@fontsource-variable/fraunces@5.3.1/files/fraunces-latin-wght-italic.woff2"));
        // A static font with several weights: a face for each, roman and italic.
        for w in [300, 400, 500, 600, 700, 800] {
            for style in ["normal", "italic"] {
                assert!(CSS.contains(&format!(
                    "font-family:'Poppins';font-style:{style};font-display:swap;font-weight:{w};src:url(https://cdn.jsdelivr.net/npm/@fontsource/poppins@5.3.1/files/poppins-latin-{w}-{style}.woff2)"
                )));
            }
        }
        assert!(!CSS.contains("poppins-latin-900"));
    }
}
