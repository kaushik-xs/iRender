//! Scripts and page-level CSS a host serves as files, so browsers cache them across
//! pages instead of reading them again in every page (see [`Engine::assets`](crate::Engine)).

use irender_style::Fnv;
use std::hash::Hasher;

/// A script or stylesheet a page can link instead of carrying it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// The name it's declared under, such as `ui-chart`.
    pub name: &'static str,
    /// Its file name: the name and a hash of the content (`ui-chart.3f9a0c21d4b7e865.js`),
    /// so a changed file is a new name and each can be cached for good.
    pub file: String,
    pub content: AssetContent,
}

/// What an asset holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetContent {
    Script(&'static str),
    /// Page-level CSS, as the stylesheet writes it.
    Style(String),
}

impl Asset {
    pub(crate) fn script(name: &'static str, js: &'static str) -> Self {
        Self { name, file: file_name(name, js, "js"), content: AssetContent::Script(js) }
    }

    pub(crate) fn style(name: &'static str, css: &'static str) -> Self {
        let css = irender_style::global_rule(css);
        Self { name, file: file_name(name, &css, "css"), content: AssetContent::Style(css) }
    }

    pub(crate) fn theme(name: &'static str, theme: &irender_core::Theme) -> Self {
        let css = irender_style::StyleCompiler::new(theme).linked_theme_css();
        Self { name, file: file_name(name, &css, "css"), content: AssetContent::Style(css) }
    }

    /// The file's text.
    pub fn text(&self) -> &str {
        match &self.content {
            AssetContent::Script(js) => js,
            AssetContent::Style(css) => css,
        }
    }

    /// Its `Content-Type`.
    pub fn content_type(&self) -> &'static str {
        match self.content {
            AssetContent::Script(_) => "text/javascript; charset=utf-8",
            AssetContent::Style(_) => "text/css; charset=utf-8",
        }
    }
}

/// `name.<hash>.ext`, with anything but letters, digits, `-` and `_` in the name made
/// a `-` so the file name is safe in a URL.
fn file_name(name: &str, content: &str, ext: &str) -> String {
    let mut fnv = Fnv::default();
    fnv.write(content.as_bytes());
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    format!("{safe}.{:016x}.{ext}", fnv.finish())
}

/// What a page links, when rendered with [`Engine::assets`](crate::Engine): its
/// [`Page::css`](crate::Page) and [`Page::scripts`](crate::Page) then hold only what
/// isn't linked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Linked {
    /// The stylesheet's start, before the linked styles: the layer order, and the
    /// theme's variables unless they're a declared theme (see
    /// [`Registry::theme`](crate::Registry::theme)).
    pub head_css: String,
    /// The linked stylesheets' URLs, in order: the theme's first, when it's linked.
    pub styles: Vec<String>,
    /// The linked early scripts' URLs, written where the page's own early scripts go:
    /// blocking scripts, so they still run before the content is shown.
    pub early: Vec<String>,
    /// The linked behaviour scripts' URLs, in order, written before the page's own.
    pub scripts: Vec<String>,
    /// The runtime's URL, written last, when the page needs it.
    pub runtime: Option<String>,
}
