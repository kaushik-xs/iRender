mod support;

use irender_core::Format;
use irender_html::Engine;
use serde_json::{Value as Json, json};

fn render(engine: &Engine, doc: Json, data: Json) -> irender_html::Page {
    let ir = engine.load(&doc.to_string(), Format::Json).unwrap_or_else(|d| panic!("{d}"));
    engine.render(&ir, &data).unwrap()
}

#[test]
fn static_document_has_no_runtime() {
    let page = render(
        &Engine::new(),
        json!({ "version": 1, "root": { "type": "text", "props": { "tag": "h1", "value": "Hi {{ name }} <3" } } }),
        json!({ "name": "Ada" }),
    );
    assert!(!page.interactive);
    assert!(page.body.starts_with("<h1>Hi Ada &lt;3</h1>"), "{}", page.body);
    assert!(!page.fragment().contains("__irender"));
}

#[test]
fn attrs_override_component_defaults_and_styles_layer() {
    let page = render(
        &Engine::new(),
        json!({ "version": 1, "root": { "type": "button",
            "props": { "label": "Go", "type": "submit" },
            "attrs": { "type": "reset", "data-x": 1 },
            "style": { "background": "hotpink" } } }),
        json!({}),
    );
    assert!(page.body.contains(r#"type="reset""#), "{}", page.body);
    assert!(!page.body.contains(r#"type="submit""#));
    assert!(page.body.contains(r#"data-x="1""#));
    let base = page.css.find("@layer i-base {").unwrap();
    let instance = page.css.find("@layer i-instance {").unwrap();
    let pink = page.css.find("background: hotpink").unwrap();
    assert!(base < instance && instance < pink, "{}", page.css);
}

#[test]
fn reactive_values_bind_and_server_data_is_folded() {
    let page = render(
        &Engine::new(),
        json!({ "version": 1, "state": { "qty": 2 }, "root": { "type": "text",
            "props": { "value": "{{ price * qty }}" },
            "style": { "width": "{{ qty * 10 }}" } } }),
        json!({ "price": 5 }),
    );
    assert!(page.interactive);
    assert!(page.body.contains(">10</span>"), "{}", page.body);
    assert!(page.body.contains("--i-d0: 20px"), "{}", page.body);
    // `price` is baked in; only `qty` stays a path for the browser.
    assert!(page.body.contains("{&quot;l&quot;:5}"), "{}", page.body);
    assert!(page.body.contains("{&quot;p&quot;:[&quot;qty&quot;]}"), "{}", page.body);
    assert!(page.fragment().contains("data-i-state>{\"qty\":2}</script>"));
}

#[test]
fn attrs_class_joins_the_one_class_attribute() {
    let page = render(
        &Engine::new(),
        json!({ "version": 1, "state": { "on": true, "c": "#123456" }, "root": { "type": "element",
            "children": [
                { "type": "element", "attrs": { "class": "box" }, "class": ["extra"],
                  "style": { "background": "{{ c }}" } },
                { "type": "element", "attrs": { "class": "{{ on ? 'pick on' : 'pick' }}" },
                  "style": { "color": "red" } }
            ] } }),
        json!({}),
    );
    let tags: Vec<&str> = page.body.split('<').filter(|t| t.contains("class=")).collect();
    assert!(!tags.is_empty(), "{}", page.body);
    for t in &tags {
        let head = t.split('>').next().unwrap();
        assert_eq!(head.matches(" class=").count(), 1, "one class attribute: <{head}");
    }
    assert!(page.body.contains(" extra box\""), "{}", page.body);
    assert!(page.body.contains(" pick on\""), "{}", page.body);
    // A reactive one is a class binding (swapped in the class list), not an attribute
    // the browser would set over the style's class.
    assert!(page.body.contains("&quot;k&quot;:&quot;class&quot;,&quot;i&quot;:&quot;pick on&quot;"), "{}", page.body);
    assert!(!page.body.contains("&quot;k&quot;:&quot;attr&quot;,&quot;n&quot;:&quot;class&quot;"), "{}", page.body);
}

#[test]
fn list_scopes_shadow_state() {
    let page = render(
        &Engine::new(),
        json!({ "version": 1, "state": { "item": "state" }, "root": { "type": "list",
            "props": { "items": "{{ rows }}", "tag": "ul" },
            "children": [{ "type": "text", "props": { "tag": "li", "value": "{{ index }}:{{ item }}" } }] } }),
        json!({ "rows": ["a", "b"] }),
    );
    assert_eq!(page.body, "<ul><li>0:a</li><li>1:b</li></ul>");
}

#[test]
fn untrusted_documents_are_rejected_with_paths() {
    let doc = json!({ "version": 1, "root": { "type": "element", "props": { "tag": "script" },
        "attrs": { "onload": "x()" }, "style": { "colour": "red" } } });
    let err = Engine::untrusted().load(&doc.to_string(), Format::Json).unwrap_err();
    let text = err.to_string();
    assert!(text.contains("root.props.tag: tag `script` is not allowed"), "{text}");
    assert!(text.contains("root.attrs.onload"), "{text}");

}

#[test]
fn css_findings_warn_unless_strict() {
    let doc = json!({ "version": 1, "root": { "type": "element",
        "style": { "colour": "red", "color": "12px", "font-variant-numeric": "tabular-nums" } } })
    .to_string();
    let ir = Engine::new().load(&doc, Format::Json).unwrap();
    let warnings: Vec<_> = ir.warnings.iter().map(|w| w.to_string()).collect();
    assert_eq!(
        warnings,
        [
            "warning: root.style.colour: unknown CSS property `colour` (check the spelling)",
            "warning: root.style.color: invalid value `12px` for `color`",
        ]
    );
    // `font-variant-numeric` is valid CSS that lightningcss doesn't model; the
    // allowlist keeps it from warning, even under `strict_css`.
    let strict = Engine { strict_css: true, ..Engine::new() };
    assert_eq!(strict.load(&doc, Format::Json).unwrap_err().len(), 2);
}

#[test]
fn samples_render() {
    let engine = Engine::new();
    let (src, data) = support::product();
    let ir = engine.load(&src, Format::Json).unwrap_or_else(|d| panic!("{d}"));
    let page = engine.render(&ir, &data).unwrap();
    assert!(page.body.contains("₹1499"));
    assert!(page.body.contains("<li>Asha: Lovely glaze, pours evenly.</li>"));

    // The skill's documents that need no kit.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../skills/irender/examples");
    for doc in ["counter.yaml", "wizard.yaml"] {
        let src = std::fs::read_to_string(format!("{dir}/{doc}")).unwrap_or_else(|e| panic!("{doc}: {e}"));
        let ir = engine.load(&src, Format::Yaml).unwrap_or_else(|d| panic!("{doc}:\n{d}"));
        assert!(engine.render(&ir, &json!({})).unwrap().interactive, "{doc}");
    }
}

#[test]
fn range_lists_on_the_server_and_in_the_browser() {
    let item = json!([{ "type": "text", "props": { "tag": "li", "value": "#{{ i }}" } }]);
    // From server data: the items are rendered and nothing is left for the browser.
    let page = render(
        &Engine::new(),
        json!({ "version": 1, "root": { "type": "list", "props": { "items": "{{ range(1, count + 1) }}", "as": "i", "tag": "ul" }, "children": item } }),
        json!({ "count": 3 }),
    );
    assert!(page.body.contains("<li>#1</li><li>#2</li><li>#3</li>"), "{}", page.body);
    assert!(!page.body.contains("data-i-list"));
    // From state: the browser gets the call, with the server data folded in.
    let page = render(
        &Engine::new(),
        json!({ "version": 1, "state": { "n": 2 }, "root": { "type": "list", "props": { "items": "{{ range(n + offset) }}", "as": "i", "tag": "ul" }, "children": item } }),
        json!({ "offset": 1 }),
    );
    assert!(page.body.contains("<li>#0</li><li>#1</li><li>#2</li>"), "{}", page.body);
    let attr = page.body.split("data-i-list=\"").nth(1).unwrap();
    let attr = attr[..attr.find('"').unwrap()].replace("&quot;", "\"");
    assert!(attr.contains(r#"{"f":"range","a":[{"b":"+","x":{"p":["n"]},"y":{"l":1}}]}"#), "{attr}");
}

#[test]
fn stats_count_the_tree_as_rendered() {
    let doc = json!({ "version": 1, "state": { "n": 0 }, "root": { "type": "stack", "children": [
        { "type": "text", "props": { "tag": "h1", "value": "Rows" } },
        { "type": "list", "props": { "items": "{{ rows }}", "tag": "ul" }, "children": [
            { "type": "text", "props": { "tag": "li", "value": "{{ item }}" } } ] },
        { "type": "button", "props": { "label": "+" }, "on": { "click": { "action": "set_state", "key": "n", "value": "{{ n + 1 }}" } } } ] } });
    let data = json!({ "rows": ["a", "b", "c"] });
    assert!(render(&Engine::new(), doc.clone(), data.clone()).stats.is_none(), "off by default");

    let page = render(&Engine { stats: true, ..Engine::new() }, doc, data);
    let stats = page.stats.as_ref().unwrap();
    // stack, h1, list, three items, button.
    assert_eq!(stats.nodes_rendered, 7, "{stats:#?}");
    assert_eq!(stats.max_depth, 3);
    assert_eq!(stats.by_kind["text"].count, 4);
    assert_eq!(stats.by_kind["list"].count, 1);
    // Each kind's own markup adds up to the page's.
    assert_eq!(stats.by_kind.values().map(|k| k.bytes).sum::<u64>(), stats.markup_bytes);
    assert_eq!(stats.markup_bytes, page.body.len() as u64);
    assert_eq!(stats.by_kind["stack"].total_bytes, stats.markup_bytes);
    assert!(stats.by_kind["list"].total_bytes > stats.by_kind["list"].bytes);
    assert_eq!(stats.css_bytes, page.css.len() as u64);
    // The page is interactive, so the runtime and the state go with it.
    assert!(page.interactive && stats.script_bytes >= irender_html::RUNTIME_JS.len() as u64);
    assert!(stats.state_bytes > 0);
    assert!(stats.by_kind["stack"].total_time <= stats.time);
    assert_eq!(stats.kinds_by_bytes()[0].1.bytes, stats.by_kind.values().map(|k| k.bytes).max().unwrap());
}


/// `$event` in `on` actions is the browser's (the event's detail): kept as a path in
/// the action, in `when` and in `on_success`, never folded on the server, even with a
/// state key named `event`, which it leaves alone.
#[test]
fn on_actions_read_the_event_in_the_browser() {
    let doc = json!({ "version": 1, "state": { "n": 0, "event": "kept" }, "root": { "type": "button", "props": { "label": "x" }, "on": { "read-all": {
        "action": "submit", "endpoint": "/inbox/{{ $event.item.id }}/read", "when": "{{ $event.item.id != null }}",
        "on_success": { "action": "set_state", "key": "n", "value": "{{ $event.count + response.data.n }}" } } } } });
    let page = render(&Engine::new(), doc, json!({}));
    let on = page.body.split("data-i-on=\"").nth(1).unwrap().split('"').next().unwrap().replace("&quot;", "\"");
    assert!(on.starts_with(r#"{"read-all":["#), "{on}");
    assert_eq!(on.matches(r#"{"p":["$event","#).count(), 3, "{on}");
    assert!(!on.contains("kept"), "{on}");
}

#[test]
fn state_starts_from_the_render_data() {
    let page = render(
        &Engine::new(),
        json!({ "version": 1, "state": { "rail": "{{ collapsed }}", "draft": { "name": "{{ customer.name }}", "tags": ["{{ customer.tier }}"] }, "n": 0 },
            "root": { "type": "text", "props": { "value": "{{ draft.name }} {{ rail }}" } } }),
        json!({ "collapsed": true, "customer": { "name": "Ada", "tier": "gold" } }),
    );
    assert!(page.fragment().contains(r#"data-i-state>{"rail":true,"draft":{"name":"Ada","tags":["gold"]},"n":0}</script>"#), "{}", page.fragment());
    assert!(page.body.contains(">Ada true</span>"), "{}", page.body);
}

#[test]
fn bare_controls_have_no_built_in_look() {
    let doc = json!({ "version": 1, "state": { "q": "" }, "root": { "type": "stack", "children": [
        { "type": "input", "props": { "bind": "q", "bare": true }, "class": ["field"] },
        { "type": "button", "props": { "label": "Go", "bare": true } } ] } });
    let page = render(&Engine::new(), doc.clone(), json!({}));
    assert!(!page.css.contains("solid var(--color-border)"), "{}", page.css);
    assert!(!page.css.contains("var(--color-on-primary)"), "{}", page.css);
    let styled = render(&Engine::new(), json!({ "version": 1, "root": { "type": "input" } }), json!({}));
    assert!(styled.css.contains("solid var(--color-border)"));
    let mut engine = Engine::new();
    engine.registry.bare_controls();
    let page = render(&engine, json!({ "version": 1, "root": { "type": "stack", "children": [{ "type": "input" }, { "type": "select", "props": { "options": ["a"] } }, { "type": "textarea" }, { "type": "button", "props": { "label": "x" } }] } }), json!({}));
    assert!(!page.css.contains("var(--color-border)") && !page.css.contains("var(--color-primary)"), "{}", page.css);
}
