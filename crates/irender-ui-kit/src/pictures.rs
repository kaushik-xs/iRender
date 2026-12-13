//! Pictures for a page from their prompts. A `ui-image` with a `prompt` and no `src`
//! asks for a picture that doesn't exist yet; a host fills them in before rendering
//! with [`fill_pictures`], from a picture generator, a stock library or its own files.

use irender_core::{Document, NodeSpec};
use serde_json::{Value as Json, json};

/// Gives every `ui-image` that has a `prompt` and no `src` the address `picture` returns
/// for its prompt (none: it keeps its placeholder), in the tree and in `fragments`.
/// Returns how many it filled. A prompt that is an expression is left alone: it's
/// only known as the page renders.
pub fn fill_pictures(doc: &mut Document, mut picture: impl FnMut(&str) -> Option<String>) -> usize {
    let mut filled = 0;
    walk(&mut doc.root, &mut picture, &mut filled);
    for node in doc.fragments.values_mut() {
        walk(node, &mut picture, &mut filled);
    }
    filled
}

fn walk(node: &mut NodeSpec, picture: &mut impl FnMut(&str) -> Option<String>, filled: &mut usize) {
    if node.kind == "ui-image" && node.props.get("src").is_none_or(Json::is_null)
        && let Some(Json::String(prompt)) = node.props.get("prompt")
        && !prompt.contains("{{")
        && let Some(src) = picture(prompt)
    {
        node.props.insert("src".into(), json!(src));
        *filled += 1;
    }
    for child in &mut node.children {
        walk(child, picture, filled);
    }
}

/// `template` with `{prompt}` replaced by the prompt, percent-encoded for a URL:
/// `/pictures?q={prompt}`.
pub fn picture_url(template: &str, prompt: &str) -> String {
    let mut encoded = String::new();
    for b in prompt.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => encoded.push(b as char),
            _ => encoded.push_str(&format!("%{b:02X}")),
        }
    }
    template.replace("{prompt}", &encoded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use irender_core::{Format, parse};

    #[test]
    fn fills_prompts_without_a_picture() {
        let mut doc = parse(
            r#"{ "version": 1, "root": { "type": "element", "children": [
                { "type": "ui-image", "props": { "prompt": "A harbour at dawn", "alt": "" } },
                { "type": "ui-image", "props": { "prompt": "Kept", "src": "a.jpg" } },
                { "type": "ui-image", "props": { "prompt": "{{ p }}" } },
                { "type": "ui-image", "props": { "alt": "No prompt" } } ] },
              "fragments": { "f": { "type": "ui-image", "props": { "prompt": "A room" } } } }"#,
            Format::Json,
        )
        .unwrap();
        let n = fill_pictures(&mut doc, |p| Some(picture_url("/pic?q={prompt}", p)));
        assert_eq!(n, 2);
        let kids = &doc.root.children;
        assert_eq!(kids[0].props["src"], "/pic?q=A%20harbour%20at%20dawn");
        assert_eq!(kids[1].props["src"], "a.jpg");
        assert!(kids[2].props.get("src").is_none() && kids[3].props.get("src").is_none());
        assert_eq!(doc.fragments["f"].props["src"], "/pic?q=A%20room");
    }
}
