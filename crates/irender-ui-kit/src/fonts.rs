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
    /// The weights it has: a range for a variable font, one for a static one.
    pub weights: (u16, u16),
    /// Whether it has italics.
    pub italic: bool,
}

const fn font(id: &'static str, family: &'static str, kind: Kind, weights: (u16, u16), italic: bool) -> Font {
    Font { id, family, kind, weights, italic }
}

/// The fonts, sans first, then serif and mono: a short list that pairs well, with
/// serifs for display headings (Instrument Serif, Playfair Display, Cormorant
/// Garamond) and for reading (Newsreader, Source Serif 4, Fraunces).
pub(crate) const FONTS: &[Font] = &[
    font("inter", "Inter", Kind::Sans, (100, 900), true),
    font("geist", "Geist", Kind::Sans, (100, 900), true),
    font("dm-sans", "DM Sans", Kind::Sans, (100, 1000), true),
    font("manrope", "Manrope", Kind::Sans, (200, 800), false),
    font("space-grotesk", "Space Grotesk", Kind::Sans, (300, 700), false),
    font("fraunces", "Fraunces", Kind::Serif, (100, 900), true),
    font("newsreader", "Newsreader", Kind::Serif, (200, 800), true),
    font("source-serif-4", "Source Serif 4", Kind::Serif, (200, 900), true),
    font("playfair-display", "Playfair Display", Kind::Serif, (400, 900), true),
    font("cormorant-garamond", "Cormorant Garamond", Kind::Serif, (300, 700), true),
    font("instrument-serif", "Instrument Serif", Kind::Serif, (400, 400), true),
    font("jetbrains-mono", "JetBrains Mono", Kind::Mono, (100, 800), true),
    font("geist-mono", "Geist Mono", Kind::Mono, (100, 900), true),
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

    fn url(&self, style: &str) -> String {
        if self.weights.0 == self.weights.1 {
            format!("{STATIC}{}@{STATIC_VERSION}/files/{}-latin-{}-{style}.woff2", self.id, self.id, self.weights.0)
        } else {
            format!("{VARIABLE}{}@{VARIABLE_VERSION}/files/{}-latin-wght-{style}.woff2", self.id, self.id)
        }
    }
}

/// Every font's `@font-face`, in roman and italic, about 5 KB. `swap`: the text shows
/// at once in the fallback, and changes to the font as it arrives. The files hold
/// Fontsource's `latin` letters; others fall back to the system's, a letter at a time.
pub(crate) static CSS: LazyLock<String> = LazyLock::new(|| {
    let mut css = String::new();
    for f in FONTS {
        let (lo, hi) = f.weights;
        let weight = if lo == hi { lo.to_string() } else { format!("{lo} {hi}") };
        for style in ["normal", "italic"] {
            if style == "italic" && !f.italic {
                continue;
            }
            css.push_str(&format!(
                "@font-face{{font-family:'{}';font-style:{style};font-display:swap;font-weight:{weight};src:url({}) format('woff2')}}",
                f.family,
                f.url(style)
            ));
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
    }
}
