use irender_core::{
    Catalog, ComponentInfo, Diagnostics, Format, Ir, Policy, PropDef, PropKind, Severity, StyleValue, Template, Val,
    expr::{self, Expr, stringify},
    parse, resolve,
};
use serde_json::{Value as Json, json};
use std::path::Path;

// ---------------------------------------------------------------- expressions

fn eval(src: &str, data: Json) -> Json {
    Expr::parse(src).unwrap_or_else(|e| panic!("{src}: {e}")).eval(&|p| expr::lookup(&data, p))
}

#[test]
fn string_literals_and_escapes() {
    assert_eq!(eval(r#""a\"b""#, Json::Null), json!("a\"b"));
    assert_eq!(eval(r"'it\'s'", Json::Null), json!("it's"));
    assert_eq!(eval(r"'line\nbreak'", Json::Null), json!("line\nbreak"));
    assert_eq!(eval("'₹ ünïcode'", Json::Null), json!("₹ ünïcode"));
}

#[test]
fn object_literals() {
    let d = json!({ "tu": { "id": 7, "merged": true, "name": null }, "src": [1, 2] });
    let e = |src: &str| eval(src, d.clone());
    assert_eq!(e("{}"), json!({}));
    assert_eq!(e("{ a: 1, 'two words': 'x', \"q\": [1, 2] }"), json!({ "a": 1, "two words": "x", "q": [1, 2] }));
    assert_eq!(
        e("tu.merged ? { rows: [{ kind: tu.merged ? 'unmerge' : 'unsplit', restore: src || range(0), remove: [{ id: tu.id, name: tu.name || 'This TU' }] }] } : null"),
        json!({ "rows": [{ "kind": "unmerge", "restore": [1, 2], "remove": [{ "id": 7, "name": "This TU" }] }] })
    );
    assert_eq!(e("{ a: 1, a: 2 }"), json!({ "a": 2 }), "a key given twice keeps the last value, in the first one's place");
    assert_eq!(e("{ a: { b: 3 } }.a.b"), json!(3));
    for bad in ["{ 1: 2 }", "{ a 1 }", "{ a: 1", "{ a: 1 b: 2 }", "{ a: 1, }"] {
        assert!(Expr::parse(bad).is_err(), "{bad} should not parse");
    }
    // In a template the expression ends at the `}}` outside its braces and strings.
    let t = |src: &str| Template::parse(src).unwrap_or_else(|e| panic!("{src}: {e}")).eval(&|p| expr::lookup(&d, p));
    assert_eq!(t("{{ { a: { b: tu.id }} }}"), json!({ "a": { "b": 7 } }));
    assert_eq!(t("{{{ n: 1 }}}"), json!({ "n": 1 }));
    assert_eq!(t("x{{ '}}' }}y"), json!("x}}y"));
    assert_eq!(t("{{ tu.id }} and {{ src[0] }}"), json!("7 and 1"));
}

#[test]
fn list_functions() {
    let d = json!({ "runs": [
        { "id": 1, "status": "running", "cost": 2.5, "port": { "code": "SOH" } },
        { "id": 2, "status": "done", "cost": "4", "port": { "code": "SLL" } },
        { "id": 3, "status": "running", "cost": null, "port": { "code": "SOH" } }
    ], "o": { "a": 1, "b": 2 } });
    let e = |src: &str| eval(src, d.clone());
    assert_eq!(e("map(runs, 'port.code')"), json!(["SOH", "SLL", "SOH"]));
    assert_eq!(e("count(runs, 'status', 'running')"), json!(2));
    assert_eq!(e("map(filter(runs, 'status', ['done'], 'in'), 'id')"), json!([2]));
    assert_eq!(e("map(filter(runs, 'cost', 3, '<'), 'id')"), json!([1, 3]), "as `<`: null counts as 0");
    assert_eq!(e("find(runs, 'id', 3).status"), json!("running"));
    assert_eq!(e("find(runs, 'id', 9)"), Json::Null);
    assert_eq!(e("sum(runs, 'cost')"), json!(6.5));
    assert_eq!(e("[min(runs, 'id'), max(runs, 'id'), min([])]"), json!([1, 3, null]));
    assert_eq!(e("map(sort(runs, 'cost', 'desc'), 'id')"), json!([2, 1, 3]), "text '4' ranks after numbers; null last either way");
    assert_eq!(e("unique(map(runs, 'port.code'))"), json!(["SOH", "SLL"]));
    assert_eq!(e("unique([1, 1.0, '1', null, null, [1], [1]])"), json!([1, "1", null, [1]]));
    assert_eq!(e("flat([[1, 2], 3, [[4]]])"), json!([1, 2, 3, [4]]));
    assert_eq!(e("[keys(o), values(o), keys(runs)]"), json!([["a", "b"], [1, 2], []]));
    assert_eq!(e("join(map(runs, 'id'), ' + ')"), json!("1 + 2 + 3"));
    assert_eq!(e("parse(json(o)).b"), json!(2));
    assert_eq!(e("parse('{oops')"), Json::Null);
    assert_eq!(e("(runs)[1].id + ['a', 'b'][1]"), json!("2b"));
    assert!(Expr::parse("filter(runs)").unwrap_err().message.contains("`filter` takes 2 or 4 argument(s)"));
}

#[test]
fn zones_differences_and_relative_times() {
    let e = |src: &str| eval(src, Json::Null);
    assert_eq!(e("date('2026-03-04T09:05:07.5+05:30', 'YYYY-MM-DD HH:mm:ss', 'UTC')"), json!("2026-03-04 03:35:07"));
    assert_eq!(e("date('2026-03-04T23:30Z', 'DD HH:mm', '+04:00')"), json!("05 03:30"));
    let muscat = e("date('2026-03-04T09:05Z', 'HH:mm', 'Asia/Muscat')");
    if cfg!(feature = "time-zones") {
        assert_eq!(muscat, json!("13:05"));
    } else {
        assert_eq!(muscat, Json::Null, "named zones are the browser's without `time-zones`");
    }
    assert_eq!(e("diff('2026-03-01', '2026-03-15', 'weeks')"), json!(2));
    assert_eq!(e("diff('2026-03-04T10:00+04:00', '2026-03-04T10:00Z', 'hours')"), json!(4));
    assert_eq!(e("diff('2026-03-04T10:00Z', '2026-03-04T09:00:01Z', 'hours')"), json!(0));
    assert_eq!(e("relative('2026-03-04T07:00Z', '2026-03-04T10:00Z')"), json!("3 hours ago"));
    assert_eq!(e("relative('2026-03-05T10:01Z', '2026-03-04T10:00Z')"), json!("in 1 day"));
    assert_eq!(e("relative('2026-03-04T10:00:30Z', '2026-03-04T10:00Z')"), json!("just now"));
    assert!(Expr::parse("relative(d)").unwrap().reads_clock() && !Expr::parse("relative(d, e)").unwrap().reads_clock());
}

#[test]
fn coercions_match_the_documented_semantics() {
    assert_eq!(eval("null + 1", Json::Null), json!(1));
    assert_eq!(eval("'n=' + 3", Json::Null), json!("n=3"));
    assert_eq!(eval("1.5 + 'x'", Json::Null), json!("1.5x"));
    assert_eq!(eval("'a' * 2", Json::Null), Json::Null, "NaN becomes null");
    assert_eq!(eval("' 4 ' * 2", Json::Null), json!(8));
    assert_eq!(eval("true + true", Json::Null), json!(2));
    assert_eq!(eval("-x", json!({ "x": "3" })), json!(-3));
    assert_eq!(eval("-0", Json::Null), json!(0));
}

#[test]
fn equality_is_strict_across_types() {
    assert_eq!(eval("1 == '1'", Json::Null), json!(false));
    assert_eq!(eval("1 == 1.0", Json::Null), json!(true));
    assert_eq!(eval("null == missing", Json::Null), json!(true));
    assert_eq!(eval("a == b", json!({ "a": [1, 2], "b": [1, 2] })), json!(true));
    assert_eq!(eval("'a' != 'b'", Json::Null), json!(true));
}

#[test]
fn comparisons() {
    assert_eq!(eval("'apple' < 'banana'", Json::Null), json!(true));
    assert_eq!(eval("10 > 9", Json::Null), json!(true));
    assert_eq!(eval("'10' > 9", Json::Null), json!(true), "mixed compares as numbers");
    assert_eq!(eval("'x' < 1", Json::Null), json!(false), "NaN never compares");
    assert_eq!(eval("'x' >= 1", Json::Null), json!(false));
    assert_eq!(eval("2 <= 2 && 2 >= 2", Json::Null), json!(true));
}

#[test]
fn precedence_and_associativity() {
    assert_eq!(eval("1 || 0 && 0", Json::Null), json!(1), "&& binds tighter than ||");
    assert_eq!(eval("10 - 4 - 3", Json::Null), json!(3), "left associative");
    assert_eq!(eval("a ? 'x' : b ? 'y' : 'z'", json!({ "a": false, "b": true })), json!("y"));
    assert_eq!(eval("!a == b", json!({ "a": false, "b": true })), json!(true));
    assert_eq!(eval("2 * (3 + 4) % 5", Json::Null), json!(4));
}

#[test]
fn short_circuit_returns_operands() {
    assert_eq!(eval("name || 'anon'", json!({ "name": "" })), json!("anon"));
    assert_eq!(eval("user && user.name", json!({ "user": { "name": "Ada" } })), json!("Ada"));
    assert_eq!(eval("user && user.name", json!({})), Json::Null);
}

#[test]
fn lookup_edge_cases() {
    let data = json!({ "s": "a😀", "list": [10, 20], "obj": { "0": "zero", "k": { "deep": [1, [2, 3]] } } });
    assert_eq!(eval("s.length", data.clone()), json!(3), "UTF-16 length, like JS");
    assert_eq!(eval("list[5]", data.clone()), Json::Null);
    assert_eq!(eval("list.length.x", data.clone()), Json::Null);
    assert_eq!(eval("obj.0", data.clone()), json!("zero"));
    assert_eq!(eval("obj['k'].deep[1][0]", data.clone()), json!(2));
    assert_eq!(eval("list.foo", data.clone()), Json::Null);
    assert_eq!(eval("s.foo", data), Json::Null);
}

#[test]
fn rejects_anything_beyond_the_language() {
    for bad in ["a = 1", "f()", "a.b()", "a ? b", "'open", "a..b", "1 +", "@x", "a[]", "a[b", "a[b c]", "[1, 2", "[1,, 2]", "x => x"] {
        assert!(Expr::parse(bad).is_err(), "`{bad}` should not parse");
    }
    // Lists are written as values, not code.
    assert_eq!(Expr::parse("[1, 'a', [n]]").unwrap(), Expr::List(vec![Expr::Lit(json!(1)), Expr::Lit(json!("a")), Expr::List(vec![Expr::Path(vec!["n".into()])])]));
}

#[test]
fn stringify_formats() {
    assert_eq!(stringify(&json!(3.0)), "3");
    assert_eq!(stringify(&json!(1.25)), "1.25");
    assert_eq!(stringify(&json!(-7)), "-7");
    assert_eq!(stringify(&Json::Null), "");
    assert_eq!(stringify(&json!({ "a": [1] })), r#"{"a":[1]}"#);
}

#[test]
fn templates() {
    let data = json!({ "a": 1, "b": "x" });
    let t = Template::parse("{{ a }}{{ b }} and {{ a + 1 }}").unwrap();
    assert_eq!(t.eval(&|p| expr::lookup(&data, p)), json!("1x and 2"));
    let plain = Template::parse("no holes } }} here").unwrap();
    assert_eq!(plain.eval(&|_| Json::Null), json!("no holes } }} here"));
    let err = Template::parse("ok {{ a + }}").unwrap_err();
    assert_eq!(err.offset, 10, "offsets point into the whole string, at the closing `}}`");
    assert!(Template::parse("{{ a").unwrap_err().message.contains("unclosed"));
    assert!(Template::parse("x").unwrap().as_single_expr().is_none());
}

#[test]
fn val_parsing() {
    assert_eq!(Val::parse(&json!("plain")).unwrap(), Val::from("plain"));
    assert_eq!(Val::parse(&json!(5)).unwrap(), Val::Lit(json!(5)));
    assert!(matches!(Val::parse(&json!("{{ x }}")).unwrap(), Val::Tpl(_)));
    let v = Val::parse(&json!("{{ a * b }}")).unwrap();
    let js = v.to_js(&|r| r == "b", &|_| json!(4));
    assert_eq!(js, json!({ "r": { "b": "*", "x": { "l": 4 }, "y": { "p": ["b"] } } }));
}

// ---------------------------------------------------------------- parsing

#[test]
fn parse_errors_carry_paths() {
    let err = parse(r#"{ "version": 1, "root": { "type": "x", "children": [ { "type": "y", "colour": 1 } ] } }"#, Format::Json)
        .unwrap_err();
    assert_eq!(err.0[0].path, "root.children[0].colour");
    assert!(err.0[0].message.contains("unknown field `colour`"), "{err}");

    let err = parse(r#"{ "version": 1, "root": { "type": "x" }, "extra": true }"#, Format::Json).unwrap_err();
    assert!(err.to_string().contains("unknown field `extra`"), "{err}");

    let err = parse(r#"{ "version": 1, "root": { "type": "x", "on": { "click": { "action": "teleport" } } } }"#, Format::Json)
        .unwrap_err();
    assert!(err.0[0].path.starts_with("root.on.click"), "{err}");

    let err = parse("{ not json", Format::Json).unwrap_err();
    assert_eq!(err.len(), 1);
}

#[test]
fn yaml_and_json_produce_the_same_document() {
    let json_doc = parse(r#"{ "version": 1, "state": { "n": 1 }, "root": { "type": "t", "props": { "v": "{{ n }}" } } }"#, Format::Json).unwrap();
    let yaml_doc = parse("version: 1\nstate: { n: 1 }\nroot:\n  type: t\n  props:\n    v: '{{ n }}'\n", Format::Yaml).unwrap();
    assert_eq!(serde_json::to_value(&json_doc).unwrap(), serde_json::to_value(&yaml_doc).unwrap());
}

#[test]
fn format_from_path() {
    assert_eq!(Format::from_path(Path::new("a/b.JSON")), Some(Format::Json));
    assert_eq!(Format::from_path(Path::new("x.yml")), Some(Format::Yaml));
    assert_eq!(Format::from_path(Path::new("x.toml")), None);
    assert_eq!(Format::from_path(Path::new("noext")), None);
}

// ---------------------------------------------------------------- resolve

struct Cat;

const BOX_PROPS: &[PropDef] = &[
    PropDef::new("title", PropKind::String, "").required(),
    PropDef::new("count", PropKind::Number, ""),
    PropDef::new("on", PropKind::Bool, ""),
    PropDef::new("tag", PropKind::Tag, ""),
];

impl Catalog for Cat {
    fn component(&self, name: &str) -> Option<ComponentInfo> {
        match name {
            "box" => Some(ComponentInfo { doc: "", props: BOX_PROPS, parts: &[], children: true, open_props: false }),
            "leaf" => Some(ComponentInfo { doc: "", props: &[], parts: &[], children: false, open_props: false }),
            "open" => Some(ComponentInfo { doc: "", props: &[], parts: &[], children: true, open_props: true }),
            _ => None,
        }
    }
}

fn check_with(doc: Json, policy: &Policy) -> Result<Ir, Diagnostics> {
    resolve(&parse(&doc.to_string(), Format::Json)?, &Cat, policy)
}

fn check(doc: Json) -> Result<Ir, Diagnostics> {
    check_with(doc, &Policy::trusted())
}

fn errors(doc: Json) -> Vec<String> {
    check(doc).unwrap_err().iter().map(|d| d.to_string()).collect()
}

fn doc(root: Json) -> Json {
    json!({ "version": 1, "state": { "n": 0 }, "root": root })
}

#[test]
fn valid_document_resolves_without_warnings() {
    let ir = check(doc(json!({ "type": "box", "props": { "title": "t", "count": 2, "on": true, "tag": "section" },
        "children": [{ "type": "leaf" }, { "type": "open", "props": { "anything": [1] } }] })))
    .unwrap();
    assert!(ir.warnings.is_empty());
    assert_eq!(ir.root.children[1].path, "root.children[1]");
}

#[test]
fn prop_types_are_checked_for_literals_only() {
    let errs = errors(doc(json!({ "type": "box", "props": { "title": 1, "count": "2", "on": "yes", "tag": "1h" } })));
    assert_eq!(
        errs,
        [
            "root.props.title: expected a string, got a number",
            "root.props.count: expected a number, got `2`",
            "root.props.on: expected a boolean, got `yes`",
            "root.props.tag: `1h` is not a valid tag name",
        ]
    );
    // Templates are not type-checked until render time.
    assert!(check(doc(json!({ "type": "box", "props": { "title": "{{ n }}", "count": "{{ n }}" } }))).is_ok());
}

#[test]
fn structure_errors() {
    assert_eq!(errors(doc(json!({ "type": "box" }))), ["root.props: missing required prop `title`"]);
    assert_eq!(
        errors(doc(json!({ "type": "leaf", "children": [{ "type": "leaf" }] }))),
        ["root.children: `leaf` does not accept children"]
    );
    assert_eq!(
        errors(doc(json!({ "type": "leaf", "parts": { "x": {} } }))),
        ["root.parts.x: `leaf` has no part `x` (it has no parts)"]
    );
    let errs = errors(json!({ "version": 2, "state": { "bad-key": 1 }, "root": { "type": "leaf" } }));
    assert_eq!(errs, ["version: unsupported version 2, expected 1", "state.bad-key: state keys must be identifiers (letters, digits, `_`)"]);
}

#[test]
fn attrs_and_classes() {
    let errs = errors(doc(json!({ "type": "leaf",
        "attrs": { "data-ok": 1, "a\"b": "x", "list": [1], "hidden": "{{ n > }}" }, "class": ["ok", "{{ }}"] })));
    assert_eq!(
        errs,
        [
            "root.attrs.a\"b: `a\"b` is not a valid attribute name",
            "root.attrs.list: attribute values must be strings, numbers, booleans or null",
            "root.attrs.hidden: invalid expression: unexpected end of expression (at offset 7)",
            "root.class[1]: invalid expression: unexpected end of expression (at offset 3)",
        ]
    );
}

#[test]
fn style_resolution() {
    let ir = check(doc(json!({ "type": "leaf", "style": {
        "fontSize": 14, "lineHeight": 1.4, "zIndex": 2, "margin": 0, "--gap": 4,
        "border": "1px solid $color.border", "price": null,
        "@media (min-width: 900px)": { "@supports (display: grid)": { "display": "grid" } },
        "&.active > span": { "color": "red" }, "[aria-busy=true]": { "cursor": "wait" }
    } })));
    let errs: Vec<_> = ir.unwrap_err().iter().map(|d| d.to_string()).collect();
    assert_eq!(errs, ["root.style.price: style values must be strings or numbers"]);

    let ir = check(doc(json!({ "type": "leaf", "style": {
        "fontSize": 14, "lineHeight": 1.4, "zIndex": 2, "margin": 0, "--gap": 4,
        "border": "1px solid $color.border", "width": "calc({{ n }}px + $space.md)"
    } })))
    .unwrap();
    let decls: Vec<_> = ir.root.style.decls.iter().map(|d| (d.property.as_str(), &d.value)).collect();
    let s = |v: &str| StyleValue::Static(v.into());
    assert_eq!(decls[0], ("font-size", &s("14px")));
    assert_eq!(decls[1], ("line-height", &s("1.4")));
    assert_eq!(decls[2], ("z-index", &s("2")));
    assert_eq!(decls[3], ("margin", &s("0")));
    assert_eq!(decls[4], ("--gap", &s("4")));
    assert_eq!(decls[5], ("border", &s("1px solid var(--color-border)")));
    let StyleValue::Dynamic { tpl, px } = decls[6].1 else { panic!() };
    assert!(px);
    assert_eq!(tpl.eval(&|_| json!(3)), json!("calc(3px + var(--space-md))"), "tokens in templates resolve too");
}

#[test]
fn style_errors() {
    let errs = errors(doc(json!({ "type": "leaf", "style": {
        ":hover": "red", "@print": { "color": "$nope" }, "@keyframes x": {}, "color": "red; top: 0",
        "width": "{{ n + }}", "height": "$"
    } })));
    assert_eq!(
        errs,
        [
            "root.style.:hover: a nested style block must be an object",
            "root.style.@print.color: unknown theme token `$nope`",
            "root.style.@keyframes x: unsupported at-rule `@keyframes` (use @media, @supports or @container)",
            "root.style.color: CSS value `red; top: 0` must not contain `{`, `}`, `;` or `</`",
            "root.style.width: invalid expression: unexpected end of expression (at offset 7)",
            "root.style.height: `$` must be followed by a token name (use `$$` for a literal `$`)",
        ]
    );
}

/// A component's own events may have `-` between words (`read-all`); a name with
/// capitals, or with `-` at an end or twice, is refused.
#[test]
fn event_names() {
    let on = |name: &str| doc(json!({ "type": "leaf", "on": { name: { "action": "set_state", "key": "n", "value": "{{ $event.item.id }}" } } }));
    for ok in ["click", "read-all", "more", "x-y-z"] {
        assert!(check(on(ok)).is_ok(), "{ok}");
    }
    for bad in ["readAll", "-read", "read-", "read--all", "read_all", "on1", ""] {
        assert_eq!(errors(on(bad)).len(), 1, "{bad}");
    }
}

#[test]
fn actions() {
    let errs = errors(doc(json!({ "type": "leaf", "on": {
        "Click": { "action": "set_state", "key": "n", "value": 1 },
        "submit": [
            { "action": "submit", "endpoint": "/x", "method": "fetch", "into": "missing" },
            { "action": "navigate", "url": "{{ n }}" },
            { "action": "call", "name": "go", "args": { "x": "{{ n * }}" } }
        ]
    } })));
    assert_eq!(
        errs,
        [
            "root.on.Click: event names are lowercase, with `-` between words: a DOM event (`click`) or a component's (`read-all`)",
            "root.on.submit[0].method: unsupported method `FETCH`",
            "root.on.submit[0].into: `missing` is not declared in `state`",
            "root.on.submit[2].args.x: invalid expression: unexpected end of expression (at offset 7)",
        ]
    );
    let ir = check(doc(json!({ "type": "leaf", "on": { "click": [
        { "action": "submit", "endpoint": "/api", "body": { "n": "{{ n }}" }, "into": "n" },
        { "action": "set_state", "key": "n", "value": "{{ n + 1 }}" }
    ] } })))
    .unwrap();
    let actions = &ir.root.on["click"];
    assert!(matches!(&actions[0], irender_core::Action::Submit { method, into: Some(k), .. } if method == "POST" && k == "n"));
    assert!(matches!(&actions[1], irender_core::Action::SetState { key, value: Val::Tpl(_) } if key == "n"));
}

/// `body` is an object sent field by field, or one value sent as it is.
#[test]
fn submit_body_is_fields_or_one_value() {
    let ir = check(doc(json!({ "type": "leaf", "on": { "click": [
        { "action": "submit", "endpoint": "/a", "body": { "n": "{{ n }}" } },
        { "action": "submit", "endpoint": "/a", "method": "PATCH", "body": "{{ n }}" },
        { "action": "submit", "endpoint": "/a", "body": [{ "id": 1, "n": "{{ n }}" }] },
        { "action": "submit", "endpoint": "/a" }
    ] } })))
    .unwrap();
    let body = |i: usize| match &ir.root.on["click"][i] {
        irender_core::Action::Submit { body, .. } => body.clone(),
        a => panic!("{a:?}"),
    };
    assert!(matches!(body(0), irender_core::Body::Fields(f) if f.keys().collect::<Vec<_>>() == ["n"]));
    assert!(matches!(body(1), irender_core::Body::Whole(Val::Tpl(_))));
    assert!(matches!(body(2), irender_core::Body::Whole(Val::Tpl(_))));
    assert!(matches!(body(3), irender_core::Body::Fields(f) if f.is_empty()));

    let errs = errors(doc(json!({ "type": "leaf", "on": { "click": [
        { "action": "submit", "endpoint": "/a", "method": "GET", "body": [1, 2] },
        { "action": "submit", "endpoint": "/a", "body": "{{ n + }}" }
    ] } })));
    assert_eq!(
        errs,
        [
            "root.on.click[0].body: a GET's `body` is its query string: an object, or an expression that gives one",
            "root.on.click[1].body: invalid expression: unexpected end of expression (at offset 7)",
        ]
    );
}

#[test]
fn actions_take_when_headers_callbacks_and_state_paths() {
    let ir = check(doc(json!({ "type": "leaf", "on": { "click": [
        { "action": "submit", "endpoint": "/a", "headers": { "x-requested-with": "app", "x-n": "{{ n }}" },
          "on_success": { "action": "set_state", "key": "n", "value": "{{ response.data.n }}" },
          "on_error": [{ "action": "navigate", "url": "/login", "when": "{{ response.status == 401 }}" }] },
        { "action": "set_state", "key": "n.a[2]['b-c'][{{ n }}]", "value": 1, "when": "{{ n > 0 }}" }
    ] } })))
    .unwrap();
    let actions = &ir.root.on["click"];
    let irender_core::Action::Submit { headers, on_success, on_error, .. } = &actions[0] else { panic!("{:?}", actions[0]) };
    assert_eq!(headers.keys().collect::<Vec<_>>(), ["x-requested-with", "x-n"]);
    assert!(matches!(&on_success[..], [irender_core::Action::SetState { .. }]));
    assert!(matches!(&on_error[..], [irender_core::Action::When { action, .. }] if matches!(**action, irender_core::Action::Navigate { .. })));
    let irender_core::Action::When { action, .. } = &actions[1] else { panic!("{:?}", actions[1]) };
    let irender_core::Action::SetPath { key, path, .. } = &**action else { panic!("{action:?}") };
    assert_eq!(key, "n");
    assert_eq!(path.len(), 4);
    assert!(matches!(&path[3], Val::Tpl(_)));

    let errs = errors(doc(json!({ "type": "leaf", "on": { "click": [
        { "action": "submit", "endpoint": "/a", "headers": { "cookie": "x", "bad header": "y" } },
        { "action": "set_state", "key": "missing.a", "value": 1 },
        { "action": "set_state", "key": "n[", "value": 1 },
        { "action": "wait", "ms": 1, "when": "{{ n + }}" },
        { "action": "submit", "endpoint": "/a", "on_error": { "action": "set_state", "key": "nope", "value": 1 } }
    ] } })));
    assert_eq!(
        errs,
        [
            "root.on.click[0].headers.cookie: `cookie` can't be a request header: use letters, digits and `-`, and not one the browser sets (`cookie`, `host`, `origin`, …)",
            "root.on.click[0].headers.bad header: `bad header` can't be a request header: use letters, digits and `-`, and not one the browser sets (`cookie`, `host`, `origin`, …)",
            "root.on.click[1].key: `missing` is not declared in `state`",
            "root.on.click[2].key: invalid state path `n[`: a `[` without its `]`",
            "root.on.click[3].when: invalid expression: unexpected end of expression (at offset 7)",
            "root.on.click[4].on_error[0].key: `nope` is not declared in `state`",
        ]
    );
}

#[test]
fn download_actions_check_their_url_and_headers() {
    let d = doc(json!({ "type": "leaf", "on": { "click": [
        { "action": "download", "url": "/files/{{ n }}", "name": "report.xlsx", "headers": { "x-id": "{{ n }}" } },
        { "action": "download", "url": "javascript:alert(1)" },
        { "action": "download", "url": "/a", "headers": { "cookie": "x" } },
        { "action": "download", "url": "/b", "when": "{{ n > 1 }}" }
    ] } }));
    let errs: Vec<String> = check_with(d.clone(), &Policy::trusted()).unwrap_err().iter().map(|e| e.to_string()).collect();
    assert_eq!(
        errs,
        [
            "root.on.click[1].url: URL `javascript:alert(1)` is not allowed by the policy",
            "root.on.click[2].headers.cookie: `cookie` can't be a request header: use letters, digits and `-`, and not one the browser sets (`cookie`, `host`, `origin`, …)",
        ]
    );
    // The document's `defaults.submit.headers` aren't sent (the file may be on another
    // site), nor its `on_error` added.
    let ok = check(json!({ "version": 1, "state": { "n": 0 },
        "defaults": { "submit": { "headers": { "authorization": "Bearer t" }, "on_error": { "action": "navigate", "url": "/login" } } },
        "root": { "type": "leaf", "on": { "click": [
            { "action": "download", "url": "/files/{{ n }}", "name": "report.xlsx", "headers": { "x-id": "{{ n }}" },
              "on_success": { "action": "set_state", "key": "n", "value": 1 },
              "on_error": [{ "action": "set_state", "key": "n", "value": "{{ response.status }}" }] },
            { "action": "download", "url": "/b", "when": "{{ n > 1 }}" } ] } } }))
    .unwrap();
    let click = &ok.root.on["click"];
    let irender_core::Action::Download { url, name, headers, on_success, on_error } = &click[0] else { panic!("{:?}", click[0]) };
    // Its own `on_error` only: `defaults.submit.on_error` is a submit's.
    assert!(matches!(&on_success[..], [irender_core::Action::SetState { .. }]));
    assert!(matches!(&on_error[..], [irender_core::Action::SetState { .. }]));
    assert!(matches!(url, Val::Tpl(_)));
    assert!(matches!(name, Some(Val::Lit(n)) if n == "report.xlsx"));
    assert_eq!(headers.keys().collect::<Vec<_>>(), ["x-id"]);
    assert!(matches!(&click[1], irender_core::Action::When { action, .. } if matches!(**action, irender_core::Action::Download { name: None, .. })));
}

#[test]
fn untrusted_documents_set_only_allowed_headers() {
    let d = doc(json!({ "type": "leaf", "on": { "click": { "action": "submit", "endpoint": "/a", "headers": { "X-Requested-With": "app", "accept-language": "en" } } } }));
    let errs: Vec<String> = check_with(d.clone(), &Policy::untrusted()).unwrap_err().iter().map(|e| e.to_string()).collect();
    assert_eq!(
        errs,
        [
            "root.on.click[0].headers.X-Requested-With: the policy doesn't let a document set the header `X-Requested-With` (the host can allow it with `Policy::with_submit_headers([\"X-Requested-With\"])`)",
            "root.on.click[0].headers.accept-language: the policy doesn't let a document set the header `accept-language` (the host can allow it with `Policy::with_submit_headers([\"accept-language\"])`)",
        ]
    );
    let errs: Vec<String> = check_with(d.clone(), &Policy::untrusted().with_submit_headers(["Accept-Language"])).unwrap_err().iter().map(|e| e.to_string()).collect();
    assert_eq!(errs, ["root.on.click[0].headers.X-Requested-With: the policy doesn't let a document set the header `X-Requested-With` (the host can allow it with `Policy::with_submit_headers([\"X-Requested-With\"])`)"]);
    assert!(check_with(d, &Policy::trusted()).is_ok());
}

#[test]
fn submit_invalidates_sources_or_their_ids() {
    let ir = check(doc(json!({ "type": "leaf", "on": { "click": [
        { "action": "submit", "endpoint": "/a", "invalidates": ["people", "teams"] },
        { "action": "submit", "endpoint": "/b", "invalidates": { "people": "{{ n }}", "teams": [1, 2] } },
        { "action": "submit", "endpoint": "/c" }
    ] } })))
    .unwrap();
    let inv = |i: usize| match &ir.root.on["click"][i] {
        irender_core::Action::Submit { invalidates, .. } => invalidates.iter().map(|(k, v)| format!("{k}={}", matches!(v, Val::Tpl(_)))).collect::<Vec<_>>(),
        _ => unreachable!(),
    };
    assert_eq!(inv(0), ["people=false", "teams=false"]);
    assert_eq!(inv(1), ["people=true", "teams=false"]);
    assert!(inv(2).is_empty());
    let errs = errors(doc(json!({ "type": "leaf", "on": { "click": { "action": "submit", "endpoint": "/a", "invalidates": [" "] } } })));
    assert_eq!(errs, ["root.on.click[0].invalidates: a source's `name` can't be blank"]);
}

#[test]
fn untrusted_policy_blocks_scripts_urls_and_css() {
    let mut policy = Policy::untrusted();
    policy.allowed_css_properties = Some(["color".to_string()].into());
    let errs: Vec<_> = check_with(
        doc(json!({ "type": "box", "props": { "title": "t", "tag": "iframe" },
            "attrs": { "onerror": "x", "srcdoc": "<b>", "href": "data:text/html,x", "src": "https://ok.dev/a.png" },
            "style": { "color": "red", "padding": 1, "--free": "1", "background": "url(javascript:x)" },
            "on": { "click": { "action": "navigate", "url": "vbscript:x" } } })),
        &policy,
    )
    .unwrap_err()
    .iter()
    .map(|d| d.path.clone())
    .collect();
    assert_eq!(
        errs,
        [
            "root.props.tag",
            "root.on.click[0].url",
            "root.attrs.onerror",
            "root.attrs.srcdoc",
            "root.attrs.href",
            "root.style.padding",
            "root.style.background",
        ]
    );
}

// ---------------------------------------------------------------- theme

#[test]
fn theme_overrides_and_extensions() {
    let ir = check(json!({ "version": 1,
        "theme": {
            "tokens": { "color": { "primary": "#000", "brand": "#f00" }, "size": 3 },
            "breakpoints": { "tablet": "600px" },
            "variants": { "contrast": "[data-contrast] &" },
            "modes": { "contrast": { "color": { "primary": "#fff" } } }
        },
        "root": { "type": "leaf", "style": { "color": "$color.brand", "@tablet": { "@contrast": { "width": "$size" } } } } }))
    .unwrap();
    assert_eq!(ir.theme.tokens()["color.primary"], "#000");
    assert_eq!(ir.theme.tokens()["size"], "3");
    assert_eq!(ir.theme.tokens()["radius.md"], "8px", "defaults stay");
    assert_eq!(ir.theme.modes()["contrast"]["color.primary"], "#fff");
    assert_eq!(ir.theme.modes()["dark"]["color.surface"], "#111827", "default modes stay");
}

#[test]
fn theme_errors() {
    let errs = errors(json!({ "version": 1,
        "theme": {
            "tokens": { "bad name": "1", "x": true, "y": "a;b" },
            "variants": { "weird": "no-amp" },
            "modes": { "nope": {} }
        },
        "root": { "type": "leaf" } }));
    assert_eq!(
        errs,
        [
            "theme.tokens.bad name: token names may only contain letters, digits, `-` and `_`",
            "theme.tokens.x: a token must be a string, a number or an object of tokens",
            "theme.tokens.y: CSS value `a;b` must not contain `{`, `}`, `;` or `</`",
            "theme.variants.weird: a variant is an at-rule (`@media …`) or a selector containing `&`",
            "theme.modes.nope: `nope` is not a variant; declare it in `theme.variants`",
        ]
    );
}

#[test]
fn diagnostics_severity() {
    let mut d = Diagnostics::default();
    d.warn("a", "careful");
    assert!(!d.has_errors());
    assert_eq!(d.to_string(), "warning: a: careful");
    assert!(d.clone().into_result(()).is_ok());
    let strict = d.strict();
    assert!(strict.has_errors());
    assert_eq!(strict.0[0].severity, Severity::Error);
}

#[test]
fn page_events_watches_and_kept_keys() {
    let ok = check(json!({ "version": 1, "state": { "n": 0, "tab": "a" },
        "on": { "mount": { "action": "set_state", "key": "n", "value": 1 }, "visible": [] },
        "watch": { "tab": { "action": "set_state", "key": "n", "value": "{{ $event.previous == 'a' ? 2 : 3 }}" } },
        "remember": ["tab", "tab"], "url": ["n"],
        "root": { "type": "leaf" } }))
    .unwrap();
    assert_eq!(ok.page.on.len(), 2);
    assert_eq!(ok.page.watch["tab"].len(), 1);
    assert_eq!(ok.page.remember, ["tab"], "each key once");
    assert_eq!(ok.page.url, ["n"]);
    let errs = errors(json!({ "version": 1, "state": { "n": 0 },
        "on": { "click": [] }, "watch": { "m": [] }, "remember": ["m"], "url": ["n", "x"],
        "root": { "type": "leaf" } }));
    assert_eq!(
        errs,
        [
            "on.click: a page's own events are `mount`, `visible`, `hidden`, `online`, `offline`, `keydown`, `keyup`",
            "watch.m: `m` isn't a state key: declare it in `state`",
            "remember[0]: `m` isn't a state key: declare it in `state`",
            "url[1]: `x` isn't a state key: declare it in `state`",
        ]
    );
}

#[test]
fn untrusted_documents_keep_nothing_and_leave_push_alone() {
    let doc = json!({ "version": 1, "state": { "n": 0 }, "remember": ["n"], "url": ["n"],
        "on": { "mount": { "action": "call", "name": "push.unsubscribe" } },
        "root": { "type": "leaf" } });
    let errs: Vec<String> = check_with(doc.clone(), &Policy::untrusted()).unwrap_err().iter().map(|d| d.to_string()).collect();
    assert_eq!(
        errs,
        [
            "on.mount[0].name: an untrusted document can't change the push subscription",
            "remember: an untrusted document can't use `remember`",
            "url: an untrusted document can't use `url`",
        ]
    );
    assert!(check(doc).is_ok(), "a trusted one can");
}

#[test]
fn named_action_lists_defaults_and_repeat() {
    let ok = check(json!({ "version": 1, "state": { "n": 0 },
        "actions": { "bump": { "action": "set_state", "key": "n", "value": "{{ n + 1 }}" }, "twice": [{ "action": "run", "name": "bump" }, { "action": "run", "name": "bump" }] },
        "defaults": { "submit": { "headers": { "x-app": "1" }, "on_error": { "action": "navigate", "url": "/login" } } },
        "root": { "type": "leaf", "on": { "click": [
            { "action": "run", "name": "twice", "when": "{{ n < 5 }}" },
            { "action": "submit", "endpoint": "/x", "headers": { "X-App": "2" } },
            { "action": "repeat", "every": 100, "while": "{{ n < 3 }}", "times": 4, "actions": { "action": "run", "name": "bump" } } ] } } }))
    .unwrap();
    let click = &ok.root.on["click"];
    let irender_core::Action::When { action, .. } = &click[0] else { panic!("{:?}", click[0]) };
    assert!(matches!(&**action, irender_core::Action::Seq(l) if l.len() == 2 && matches!(&l[0], irender_core::Action::Seq(b) if b.len() == 1)));
    let irender_core::Action::Submit { headers, on_error, .. } = &click[1] else { panic!() };
    assert_eq!(headers.keys().collect::<Vec<_>>(), ["X-App"], "its own header wins, whatever its case");
    assert!(matches!(&on_error[..], [irender_core::Action::Navigate { .. }]));
    assert!(matches!(&click[2], irender_core::Action::Repeat { every: 100, times: Some(4), while_: Some(_), .. }));

    let errs = errors(json!({ "version": 1, "state": { "n": 0 },
        "actions": { "a": { "action": "run", "name": "b" }, "b": { "action": "run", "name": "a" }, "bad": { "action": "set_state", "key": "m", "value": 1 } },
        "root": { "type": "leaf", "on": { "click": [
            { "action": "run", "name": "nope" }, { "action": "run", "name": "bad" }, { "action": "run", "name": "bad" },
            { "action": "repeat", "every": 5, "actions": [] } ] } } }));
    assert_eq!(
        errs,
        [
            "root.on.click[0].name: no action list `nope`: declare it in the document's `actions`",
            "actions.bad[0].key: `m` is not declared in `state`",
            "root.on.click[3].every: `every` is 100 to 3600000 ms",
            "actions.b[0].name: action lists run each other in a circle: a → b → a",
        ],
        "each list's problems once"
    );
}

#[test]
fn state_filled_in_from_data_reads_only_data() {
    let ok = check(json!({ "version": 1, "state": { "rail": "{{ collapsed }}", "draft": { "name": "{{ customer.name }}", "n": 1 }, "plain": "x" },
        "root": { "type": "leaf" } }))
    .unwrap();
    assert_eq!(ok.state_from_data.keys().collect::<Vec<_>>(), ["rail", "draft"]);
    // A name a state key shares reads the data of that name: state starts from it.
    let ok = check(json!({ "version": 1, "state": { "have": "{{ have || range(0) }}", "cal": { "shifts": [] }, "shifts": "{{ cal.shifts }}" },
        "root": { "type": "leaf" } }))
    .unwrap_or_else(|d| panic!("{d}"));
    assert_eq!(ok.state_from_data.keys().collect::<Vec<_>>(), ["have", "shifts"]);
    let errs = errors(json!({ "version": 1, "state": { "c": "{{ $event }}" }, "root": { "type": "leaf" } }));
    assert_eq!(errs, ["state.c: a state value is filled in from the render data when the page renders, so it can't read `$event`"]);
}

#[test]
fn fragments_wrap_the_children_of_their_include_in_a_slot() {
    let ok = check(json!({ "version": 1, "state": { "n": 1 },
        "fragments": {
            "card": { "type": "open", "children": [ { "type": "open", "props": { "label": "{{ title }}" } }, { "type": "slot" }, { "type": "leaf" } ] },
            "shell": { "type": "open", "children": [ { "type": "include", "props": { "name": "card", "with": { "title": "{{ heading }}" } }, "children": [ { "type": "slot" } ] } ] } },
        "root": { "type": "include", "props": { "name": "shell", "with": { "heading": "Hi" } }, "children": [
            { "type": "open", "props": { "label": "{{ n }}" } }, { "type": "leaf" } ] } }))
    .unwrap_or_else(|d| panic!("{d}"));
    // shell's box → card's box → [title, the page's two leaves, card's last leaf].
    let card = &ok.root.children[0];
    assert_eq!(card.children.len(), 4);
    assert_eq!(card.children[0].prop("label").map(|v| format!("{v:?}")), Some(format!("{:?}", irender_core::Val::Lit(json!("Hi")))));
    assert!(card.children[1].path.starts_with("root.children[0]"), "{}", card.children[1].path);

    let errs = errors(json!({ "version": 1,
        "fragments": { "plain": { "type": "leaf" }, "two": { "type": "open", "children": [ { "type": "slot" }, { "type": "slot" } ] } },
        "root": { "type": "open", "children": [
            { "type": "slot" },
            { "type": "include", "props": { "name": "plain" }, "children": [ { "type": "leaf" } ] },
            { "type": "include", "props": { "name": "two" }, "children": [ { "type": "leaf" } ] } ] } }));
    assert_eq!(
        errs,
        [
            "root.children[0].type: a `slot` goes in a fragment, where the include's children go",
            "root.children[1].children: fragment `plain` has no `slot` for these children",
            "root.children[2]@two.children[1].type: a fragment has one `slot`",
        ]
    );
}

#[test]
fn dates_have_month_and_weekday_names_and_a_twelve_hour_clock() {
    let t = |src: &str| irender_core::Template::parse(src).unwrap().eval(&|_| Json::Null);
    assert_eq!(t("{{ date('2026-03-04', 'ddd D MMM YYYY') }}"), json!("Wed 4 Mar 2026"));
    assert_eq!(t("{{ date('2026-12-03T10:34', 'dddd, D MMMM, h:mm a') }}"), json!("Thursday, 3 December, 10:34 am"));
    assert_eq!(t("{{ date('2026-12-03T00:05', 'hh:mm A') }}"), json!("12:05 AM"));
    assert_eq!(t("{{ date('2026-12-03T12:00', 'h A') }}"), json!("12 PM"));
    // Named zones: with `time-zones`, on the server too.
    let ist = t("{{ date('2026-12-03T05:04:00Z', 'D MMM, h:mm a', 'Asia/Kolkata') }}");
    let ny = t("{{ date('2026-07-04T09:05:00Z', 'HH:mm', 'America/New_York') }}");
    if cfg!(feature = "time-zones") {
        assert_eq!((ist, ny), (json!("3 Dec, 10:34 am"), json!("05:05")));
    } else {
        assert_eq!((ist, ny), (Json::Null, Json::Null));
    }
    assert_eq!(t("{{ date('2026-07-04T09:05:00Z', 'HH:mm', 'Mars/Olympus') }}"), Json::Null);
}

#[test]
fn slugs() {
    let t = |src: &str| irender_core::Template::parse(src).unwrap().eval(&|_| Json::Null);
    assert_eq!(t("{{ slug('Acme Retail Pvt. Ltd.') }}"), json!("acme-retail-pvt-ltd"));
    assert_eq!(t("{{ slug('  --Café Noir--  ') }}"), json!("cafe-noir"));
    assert_eq!(t("{{ slug('ಕನ್ನಡ Books') }}"), json!("books"));
    assert_eq!(t("{{ slug('abc-def-ghi', 4) }}"), json!("abc"), "no dash left at the end");
}

#[test]
fn map_formats_each_item_from_a_template() {
    let items = json!([{ "label": "Marketing", "description": "Offers", "uses": ["email", "phone"] }, { "label": "Billing", "uses": [] }]);
    let t = |src: &str| irender_core::Template::parse(src).unwrap().eval(&|p| if p[0] == "ps" { items.clone() } else { Json::Null });
    assert_eq!(t("{{ join(map(ps, '• {label}: {description} (uses: {uses})'), '\\n') }}"), json!("• Marketing: Offers (uses: email, phone)\n• Billing:  (uses: )"));
    assert_eq!(t("{{ map(ps, 'label') }}"), json!(["Marketing", "Billing"]), "a field name still picks the field");
}

#[test]
fn submit_defaults_are_checked_once() {
    let errs = check_with(
        json!({ "version": 1, "state": { "n": 0 },
            "defaults": { "submit": { "headers": { "x-app": "1", "cookie": "x" }, "on_error": { "action": "set_state", "key": "m", "value": 1 } } },
            "root": { "type": "leaf", "on": { "click": [ { "action": "submit", "endpoint": "/a" }, { "action": "submit", "endpoint": "/b" } ] } } }),
        &Policy::untrusted(),
    )
    .unwrap_err()
    .iter()
    .map(|d| d.to_string())
    .collect::<Vec<_>>();
    assert_eq!(
        errs,
        [
            "defaults.submit.headers.x-app: the policy doesn't let a document set the header `x-app` (the host can allow it with `Policy::with_submit_headers([\"x-app\"])`)",
            "defaults.submit.headers.cookie: `cookie` can't be a request header: use letters, digits and `-`, and not one the browser sets (`cookie`, `host`, `origin`, …)",
            "defaults.submit.on_error[0].key: `m` is not declared in `state`",
        ]
    );
}

#[test]
fn a_submit_in_the_default_on_error_gets_no_defaults_itself() {
    let ok = check(json!({ "version": 1,
        "defaults": { "submit": { "headers": { "x-app": "1" }, "on_error": [
            { "action": "submit", "endpoint": "/log" }, { "action": "run", "name": "report" } ] } },
        "actions": { "report": { "action": "submit", "endpoint": "/report" } },
        "root": { "type": "leaf", "on": { "click": { "action": "submit", "endpoint": "/a" } } } }))
    .unwrap_or_else(|d| panic!("{d}"));
    let irender_core::Action::Submit { on_error, headers, .. } = &ok.root.on["click"][0] else { panic!() };
    assert_eq!(headers.len(), 1);
    let irender_core::Action::Submit { on_error: inner, headers: inner_headers, .. } = &on_error[0] else { panic!("{:?}", on_error[0]) };
    assert!(inner.is_empty(), "the log's own failure doesn't log again");
    assert_eq!(inner_headers.len(), 1, "but it has the default headers");
    assert!(matches!(&on_error[1], irender_core::Action::Seq(l) if matches!(&l[0], irender_core::Action::Submit { on_error, .. } if on_error.is_empty())));
}
