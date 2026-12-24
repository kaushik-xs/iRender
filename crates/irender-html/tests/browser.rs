//! End-to-end: render the product example, drive it in headless Chrome, check the DOM.
//!
//! Ignored by default because it needs Chrome:
//!   cargo test -p irender-html --test browser -- --ignored
//! Set CHROME=/path/to/chrome if it isn't found automatically.

mod support;

use irender_core::Format;
use irender_html::Engine;
use std::{path::PathBuf, process::Command};

fn chrome() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("CHROME") {
        return Some(path.into());
    }
    let candidates = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
    ];
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|p| Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success()))
}

/// Clicks and types like a user, then records what the page shows after each step.
const DRIVER: &str = r##"<style>* { transition: none !important; }</style>
<script>
window.addEventListener("load", () => {
  const out = [];
  const [minus, plus] = document.querySelectorAll("button[aria-label]");
  const buy = document.querySelectorAll("button")[2];
  const price = document.querySelector("#product > span");
  const bar = document.querySelector("[role=progressbar] > div");
  const promo = document.querySelector("p");
  const input = document.querySelector("input");
  let call = null;
  document.addEventListener("irender:call", (e) => (call = e.detail));
  const snap = (step) => out.push([step, price.textContent, minus.disabled, input.value,
    Math.round((bar.offsetWidth / bar.parentElement.clientWidth) * 100) + "%", promo.hidden, buy.textContent,
    bar.parentElement.getAttribute("aria-valuenow")].join(" | "));
  snap("initial");
  plus.click(); plus.click();
  snap("+2");
  input.value = "6"; input.dispatchEvent(new Event("input"));
  snap("typed 6");
  minus.click();
  snap("-1");
  buy.click();
  out.push("call " + JSON.stringify({ name: call.name, args: call.args }));
  out.push("state " + JSON.stringify(document.querySelector("[data-i-root]").__irender.state));
  const pre = document.createElement("pre");
  pre.id = "result";
  pre.textContent = out.join("\n");
  document.body.append(pre);
});
</script>"##;

/// Opens `html` in headless Chrome and returns the text of `<pre id="result">`, which
/// the page's driver script writes. `None` if Chrome isn't installed.
fn drive(name: &str, html: &str) -> Option<String> {
    let Some(chrome) = chrome() else {
        eprintln!("skipping: Chrome not found (set CHROME=/path/to/chrome)");
        return None;
    };
    let dir = std::env::temp_dir().join(format!("irender-browser-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("page.html");
    std::fs::write(&file, html).unwrap();

    // `--no-sandbox`: CI runners (e.g. Ubuntu 24.04) block the sandbox's user
    // namespaces, and the page is one this test just generated.
    let load = || {
        let out = Command::new(&chrome)
            .args(["--headless=new", "--no-sandbox", "--disable-gpu", "--blink-settings=preferredColorScheme=1", "--window-size=600,800", "--virtual-time-budget=5000", "--dump-dom"])
            .arg(format!("file://{}", file.display()))
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    const RESULT: &str = "<pre id=\"result\">";
    // On a very busy machine Chrome now and then gives the page back before its driver is
    // done, so without a result it's loaded once more.
    let mut dom = load();
    if !dom.contains(RESULT) {
        dom = load();
    }
    let _ = std::fs::remove_dir_all(&dir);
    let start = dom.find(RESULT).unwrap_or_else(|| panic!("driver did not run:\n{dom}")) + RESULT.len();
    Some(
        dom[start..start + dom[start..].find("</pre>").unwrap()]
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&")
            .replace("&quot;", "\""),
    )
}

#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn product_example_is_interactive_in_chrome() {
    let (src, data) = support::product();
    let engine = Engine::new();
    let ir = engine.load(&src, Format::Json).unwrap();
    let html = engine.render(&ir, &data).unwrap().document("test").replace("</body>", &format!("{DRIVER}</body>"));
    let Some(result) = drive("product", &html) else { return };
    let lines: Vec<&str> = result.lines().collect();

    assert_eq!(lines[0], "initial | ₹1499 | true | 1 | 20% | true | Buy now | 1", "{result}");
    assert_eq!(lines[1], "+2 | ₹4497 | false | 3 | 60% | true | Buy 3 | 3", "{result}");
    assert_eq!(lines[2], "typed 6 | ₹8994 | false | 6 | 100% | false | Buy 6 | 6", "{result}");
    assert_eq!(lines[3], "-1 | ₹7495 | false | 5 | 100% | false | Buy 5 | 5", "{result}");
    assert_eq!(lines[4], r#"call {"name":"buy","args":{"sku":"POS-01","qty":5}}"#);
    assert_eq!(lines[5], r#"state {"qty":5}"#);
}

/// `if` blocks, lists rebuilt from state, item scopes in actions and `mount` actions.
const DYNAMIC: &str = r##"{ "version": 1,
  "state": { "open": false, "todos": [{ "title": "a", "done": true }], "last": "", "mounted": 0, "remote": null },
  "root": { "type": "element",
    "on": { "mount": [
      { "action": "set_state", "key": "mounted", "value": "{{ mounted + 1 }}" },
      { "action": "submit", "method": "GET", "endpoint": "data:application/json,[\"x\",\"y\"]", "into": "remote" } ] },
    "children": [
      { "type": "button", "attrs": { "id": "toggle" }, "props": { "label": "t" },
        "on": { "click": { "action": "set_state", "key": "open", "value": "{{ !open }}" } } },
      { "type": "if", "props": { "when": "{{ open }}" }, "children": [
        { "type": "text", "attrs": { "id": "panel" }, "props": { "value": "panel {{ todos.length }}" } },
        { "type": "input", "attrs": { "id": "field" } } ] },
      { "type": "list", "props": { "items": "{{ todos }}", "as": "todo", "tag": "ul" }, "children": [
        { "type": "element", "props": { "tag": "li" }, "class": ["{{ todo.done ? 'done' : '' }}"],
          "on": { "click": { "action": "set_state", "key": "last", "value": "{{ todo.title }}{{ index }}" },
                  "mount": { "action": "set_state", "key": "mounted", "value": "{{ mounted + 1 }}" } },
          "children": [
            { "type": "text", "props": { "value": "{{ todo.title }}" } },
            { "type": "if", "props": { "when": "{{ todo.done }}" }, "children": [{ "type": "text", "props": { "value": "✓" } }] } ] } ] },
      { "type": "list", "props": { "items": "{{ remote }}", "tag": "ol" },
        "children": [{ "type": "text", "props": { "tag": "li", "value": "{{ item }}" } }] } ] } }"##;

const DYNAMIC_DRIVER: &str = r##"<script>
window.addEventListener("load", () => {
  const out = [];
  const root = document.querySelector("[data-i-root]");
  document.addEventListener("irender:error", (e) => out.push("error " + e.detail.error));
  const texts = (sel) => [...document.querySelectorAll(sel)]
    .map((el) => el.textContent + (el.classList.contains("done") ? "*" : "")).join(",");
  const snap = (step) => out.push([step, document.getElementById("panel")?.textContent ?? "-", texts("ul > li"),
    root.__irender.state.last, root.__irender.state.mounted].join(" | "));
  const toggle = document.getElementById("toggle");
  snap("initial");
  toggle.click();
  snap("open");
  document.getElementById("field").value = "kept";
  toggle.click();
  snap("closed");
  toggle.click();
  out.push("field " + document.getElementById("field").value);
  root.__irender.set("todos", [{ title: "a", done: false }, { title: "b", done: true }]);
  snap("set todos");
  document.querySelectorAll("ul > li")[1].click();
  snap("clicked b");
  // The fetched list arrives when it does: the virtual clock can run past it on a busy machine.
  const until = performance.now() + 4000;
  const finish = () => {
    if (!texts("ol > li") && performance.now() < until) return setTimeout(finish, 50);
    out.push("remote " + texts("ol > li"));
    const pre = document.createElement("pre");
    pre.id = "result";
    pre.textContent = out.join("\n");
    document.body.append(pre);
  };
  finish();
});
</script>"##;

#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn conditionals_lists_and_mount_actions_in_chrome() {
    let engine = Engine::new();
    let ir = engine.load(DYNAMIC, Format::Json).unwrap();
    let page = engine.render(&ir, &serde_json::json!({})).unwrap();
    let html = page.document("test").replace("</body>", &format!("{DYNAMIC_DRIVER}</body>"));
    let Some(result) = drive("dynamic", &html) else { return };
    let lines: Vec<&str> = result.lines().collect();

    // The page's mount action ran once and the server-rendered item's once.
    assert_eq!(lines[0], "initial | - | a✓* |  | 2", "{result}");
    assert_eq!(lines[1], "open | panel 1 | a✓* |  | 2", "{result}");
    assert_eq!(lines[2], "closed | - | a✓* |  | 2", "{result}");
    assert_eq!(lines[3], "field kept", "hidden content keeps its nodes\n{result}");
    // Rebuilt items mount again (+2) and evaluate `todo` per item.
    assert_eq!(lines[4], "set todos | panel 2 | a,b✓* |  | 4", "{result}");
    assert_eq!(lines[5], "clicked b | panel 2 | a,b✓* | b1 | 4", "{result}");
    assert_eq!(lines[6], "remote x,y", "{result}");
}

/// `if`, an else-if and an `else` over state: exactly one branch shows as `n` changes.
const BRANCHES: &str = r##"{ "version": 1, "state": { "n": 0 },
  "root": { "type": "element", "attrs": { "id": "out" }, "children": [
    { "type": "if", "props": { "when": "{{ n > 2 }}" }, "children": [{ "type": "text", "props": { "value": "big" } }] },
    { "type": "else", "props": { "when": "{{ n > 0 }}" }, "children": [{ "type": "text", "props": { "value": "small" } }] },
    { "type": "else", "children": [{ "type": "text", "props": { "value": "zero" } }] } ] } }"##;

const BRANCHES_DRIVER: &str = r##"<script>
window.addEventListener("load", () => {
  const root = document.querySelector("[data-i-root]");
  const out = [document.getElementById("out").textContent];
  for (const n of [1, 5, 2, 0]) {
    root.__irender.set("n", n);
    out.push(document.getElementById("out").textContent);
  }
  const pre = document.createElement("pre");
  pre.id = "result";
  pre.textContent = out.join(" ");
  document.body.append(pre);
});
</script>"##;

#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn else_branches_in_chrome() {
    let engine = Engine::new();
    let ir = engine.load(BRANCHES, Format::Json).unwrap();
    let page = engine.render(&ir, &serde_json::json!({})).unwrap();
    let html = page.document("test").replace("</body>", &format!("{BRANCHES_DRIVER}</body>"));
    let Some(result) = drive("branches", &html) else { return };
    assert_eq!(result, "zero small big small zero");
}

/// A keyed list keeps the nodes of items whose key survives: their input values,
/// focus and `if` blocks stay, `mount` doesn't run again, and nested lists see the
/// new item.
const KEYED: &str = r##"{ "version": 1,
  "state": { "mounted": 0, "todos": [
    { "id": 1, "t": "a", "done": false, "tags": ["x"] },
    { "id": 2, "t": "b", "done": false, "tags": ["y"] },
    { "id": 3, "t": "c", "done": false, "tags": [] } ] },
  "root": { "type": "list", "props": { "items": "{{ todos }}", "as": "todo", "key": "{{ todo.id }}", "tag": "ul" },
    "children": [
      { "type": "element", "props": { "tag": "li" },
        "on": { "mount": { "action": "set_state", "key": "mounted", "value": "{{ mounted + 1 }}" } },
        "children": [
          { "type": "text", "props": { "value": "{{ index }}:{{ todo.t }}" } },
          { "type": "if", "props": { "when": "{{ todo.done }}" }, "children": [{ "type": "text", "props": { "value": "✓" } }] },
          { "type": "list", "props": { "items": "{{ todo.tags }}", "tag": "b" },
            "children": [{ "type": "text", "props": { "value": "{{ todo.t }}/{{ item }}" } }] },
          { "type": "input" } ] } ] } }"##;

const KEYED_DRIVER: &str = r##"<script>
window.addEventListener("load", () => {
  const out = [];
  const root = document.querySelector("[data-i-root]");
  const items = () => [...document.querySelectorAll("ul > li")];
  const snap = (step) => out.push([step, items().map((li) => li.textContent + "[" + li.querySelector("input").value + "]").join(","),
    document.activeElement.tagName === "INPUT" ? items().indexOf(document.activeElement.closest("li")) : "-",
    root.__irender.state.mounted].join(" | "));
  snap("initial");
  const b = items()[1].querySelector("input");
  b.value = "typed";
  b.focus();
  const [a, , c] = root.__irender.state.todos;
  const tags = root.__irender.state.todos[1].tags;
  root.__irender.set("todos", [c, { id: 2, t: "B", done: true, tags }, a]);
  snap("reordered");
  root.__irender.set("todos", [{ id: 4, t: "d", done: false, tags: [] }, ...root.__irender.state.todos.slice(0, 2)]);
  snap("swapped a for d");
  const pre = document.createElement("pre");
  pre.id = "result";
  pre.textContent = out.join("\n");
  document.body.append(pre);
});
</script>"##;

#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn keyed_lists_keep_items_in_chrome() {
    let engine = Engine::new();
    let ir = engine.load(KEYED, Format::Json).unwrap();
    let page = engine.render(&ir, &serde_json::json!({})).unwrap();
    let html = page.document("test").replace("</body>", &format!("{KEYED_DRIVER}</body>"));
    let Some(result) = drive("keyed", &html) else { return };
    let lines: Vec<&str> = result.lines().collect();

    // Server-rendered items are replaced by template items once, mounting once each.
    assert_eq!(lines[0], "initial | 0:aa/x[],1:bb/y[],2:c[] | - | 3", "{result}");
    assert_eq!(lines[1], "reordered | 0:c[],1:B✓B/y[typed],2:aa/x[] | 1 | 3", "{result}");
    assert_eq!(lines[2], "swapped a for d | 0:d[],1:c[],2:B✓B/y[typed] | 2 | 4", "{result}");
}

/// Radios (also from a rebuilt list), a numeric select and radios on one key, a
/// checkbox, selects with fixed and state-driven options, and a textarea.
const FORM: &str = r##"{ "version": 1,
  "state": { "sizes": ["s", "m", "l"], "size": "m", "qty": 2, "gift": false, "country": "",
             "cities": ["Pune", "Delhi"], "city": "Delhi", "notes": "hi" },
  "root": { "type": "element", "children": [
    { "type": "list", "props": { "items": "{{ sizes }}", "as": "s" }, "attrs": { "id": "sizes" },
      "children": [{ "type": "input", "props": { "type": "radio", "bind": "size", "value": "{{ s }}" } }] },
    { "type": "list", "props": { "items": [1, 2, 3], "as": "n" }, "attrs": { "id": "qty" },
      "children": [{ "type": "input", "props": { "type": "radio", "bind": "qty", "value": "{{ n }}" } }] },
    { "type": "select", "props": { "bind": "qty", "options": [1, 2, 3] }, "attrs": { "id": "qty-select" } },
    { "type": "input", "props": { "type": "checkbox", "bind": "gift" }, "attrs": { "id": "gift" } },
    { "type": "select", "props": { "bind": "country", "placeholder": "Country",
      "options": [{ "value": "in", "label": "India" }, { "value": "de", "label": "Germany" }] }, "attrs": { "id": "country" } },
    { "type": "select", "props": { "bind": "city", "options": "{{ cities }}" }, "attrs": { "id": "city" } },
    { "type": "textarea", "props": { "bind": "notes" }, "attrs": { "id": "notes" } } ] } }"##;

const FORM_DRIVER: &str = r##"<script>
window.addEventListener("load", () => {
  const out = [];
  const root = document.querySelector("[data-i-root]");
  const $ = (s) => document.querySelector(s);
  const checked = (sel) => [...document.querySelectorAll(sel + " input")].map((r) => r.value + (r.checked ? "*" : "")).join(",");
  const state = () => { const s = root.__irender.state; return [s.size, s.qty, typeof s.qty, s.gift, s.country, s.city, s.notes].join("|"); };
  const snap = (step) => out.push([step, checked("#sizes"), checked("#qty"), $("#qty-select").value, $("#gift").checked,
    $("#country").value, $("#city").value, [...$("#city").options].map((o) => o.value).join(","), $("#notes").value, state()].join(" ; ").replace(/\n/g, "⏎"));
  const pick = (el, value) => { el.value = value; el.dispatchEvent(new Event("change")); };
  snap("initial");
  document.querySelectorAll("#sizes input")[2].click();
  document.querySelectorAll("#qty input")[2].click();
  snap("clicked l, 3");
  pick($("#qty-select"), "1");
  $("#gift").click();
  pick($("#country"), "de");
  snap("select 1, gift, de");
  root.__irender.set("cities", ["Pune", "Mumbai", "Delhi"]);
  snap("more cities");
  root.__irender.set("sizes", ["xs", "s"]);
  root.__irender.set("size", "s");
  snap("new sizes");
  $("#notes").value = "two\nlines"; $("#notes").dispatchEvent(new Event("input"));
  root.__irender.set("country", "");
  snap("typed, cleared");
  const pre = document.createElement("pre");
  pre.id = "result";
  pre.textContent = out.join("\n");
  document.body.append(pre);
});
</script>"##;

#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn form_controls_in_chrome() {
    let engine = Engine::new();
    let ir = engine.load(FORM, Format::Json).unwrap();
    let html = engine.render(&ir, &serde_json::json!({})).unwrap().document("test").replace("</body>", &format!("{FORM_DRIVER}</body>"));
    let Some(result) = drive("form", &html) else { return };
    let lines: Vec<&str> = result.lines().collect();

    assert_eq!(lines[0], "initial ; s,m*,l ; 1,2*,3 ; 2 ; false ;  ; Delhi ; Pune,Delhi ; hi ; m|2|number|false||Delhi|hi", "{result}");
    // Radios write their own value; a number-typed key stays a number.
    assert_eq!(lines[1], "clicked l, 3 ; s,m,l* ; 1,2,3* ; 3 ; false ;  ; Delhi ; Pune,Delhi ; hi ; l|3|number|false||Delhi|hi", "{result}");
    // The select and the radios share `qty`.
    assert_eq!(lines[2], "select 1, gift, de ; s,m,l* ; 1*,2,3 ; 1 ; true ; de ; Delhi ; Pune,Delhi ; hi ; l|1|number|true|de|Delhi|hi", "{result}");
    // Options rebuilt from state keep the bound choice.
    assert_eq!(lines[3], "more cities ; s,m,l* ; 1*,2,3 ; 1 ; true ; de ; Delhi ; Pune,Mumbai,Delhi ; hi ; l|1|number|true|de|Delhi|hi", "{result}");
    // Radios rebuilt by a list pick up the current state.
    assert_eq!(lines[4], "new sizes ; xs,s* ; 1*,2,3 ; 1 ; true ; de ; Delhi ; Pune,Mumbai,Delhi ; hi ; s|1|number|true|de|Delhi|hi", "{result}");
    // Clearing the key brings back the placeholder.
    assert_eq!(lines[5], "typed, cleared ; xs,s* ; 1*,2,3 ; 1 ; true ;  ; Delhi ; Pune,Mumbai,Delhi ; two⏎lines ; s|1|number|true||Delhi|two⏎lines", "{result}");
}

/// `multiple` on a select: the server marks every value in the list, picking writes the
/// list (numbers kept numbers), and state picks them, also after options are rebuilt.
#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn multiple_select_in_chrome() {
    let doc = r##"{ "version": 1,
      "state": { "tags": ["b", "c"], "ids": [2], "opts": ["x", "y", "z"], "picked": ["z"] },
      "root": { "type": "element", "children": [
        { "type": "select", "props": { "bind": "tags", "multiple": true, "placeholder": "Never shown", "options": [{ "value": "a", "label": "A" }, "b", "c"] }, "attrs": { "id": "tags" } },
        { "type": "select", "props": { "bind": "ids", "multiple": true, "options": [1, 2, 3] }, "attrs": { "id": "ids" } },
        { "type": "select", "props": { "bind": "picked", "multiple": true, "options": "{{ opts }}" }, "attrs": { "id": "picked" } } ] } }"##;
    let driver = r##"<script>
    window.addEventListener("load", () => {
      const out = [], root = document.querySelector("[data-i-root]"), S = () => root.__irender.state, $ = (s) => document.querySelector(s);
      const on = (id) => [...$(id).options].map((o) => o.value + (o.selected ? "*" : "")).join(",");
      out.push([on("#tags"), on("#ids"), $("#tags").multiple].join(" | "));
      $("#tags").options[0].selected = true; $("#tags").options[2].selected = false; $("#tags").dispatchEvent(new Event("change"));
      $("#ids").options[2].selected = true; $("#ids").dispatchEvent(new Event("change"));
      out.push(JSON.stringify([S().tags, S().ids]));
      root.__irender.set("tags", ["c"]); out.push(on("#tags"));
      root.__irender.set("opts", ["w", "z"]); out.push(on("#picked"));
      const pre = document.createElement("pre"); pre.id = "result"; pre.textContent = out.join("\n"); document.body.append(pre);
    });
    </script>"##;
    let engine = Engine::new();
    let ir = engine.load(doc, Format::Json).unwrap();
    let page = engine.render(&ir, &serde_json::json!({})).unwrap();
    assert!(!page.body.contains("Never shown"), "{}", page.body);
    let html = page.document("test").replace("</body>", &format!("{driver}</body>"));
    let Some(result) = drive("multiple-select", &html) else { return };
    assert_eq!(result.lines().collect::<Vec<_>>(), ["a,b*,c* | 1,2*,3 | true", r#"[["a","b"],[2,3]]"#, "a,b,c*", "w,z*"], "\n{result}");
}

/// A behaviour registered by a component: started once per element, including
/// on content an `if` inserts later, and told about every state change.
#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn component_behaviours_in_chrome() {
    use irender_core::{ComponentInfo, Node, PropDef, PropKind};
    use irender_html::{Component, RenderCx, RenderError};
    use serde_json::json;

    struct Counter;
    impl Component for Counter {
        fn name(&self) -> &'static str {
            "counter"
        }
        fn info(&self) -> ComponentInfo {
            const PROPS: &[PropDef] = &[PropDef::new("step", PropKind::Number, "")];
            ComponentInfo { doc: "", props: PROPS, parts: &[], children: false, open_props: false }
        }
        fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
            cx.global_js(
                "counter",
                r#"(window.__irenderBehaviors ||= {}).counter = (el, api) => {
  el.dataset.starts = String(+(el.dataset.starts || 0) + 1);
  el.addEventListener("click", () => api.set("n", api.state.n + api.config.step));
  return { update(state) { el.textContent = "n=" + state.n; } };
};"#,
            );
            let mut el = cx.element("button", node);
            el.behavior("counter", json!({ "step": cx.prop(node, "step").unwrap_or(json!(1)) }));
            cx.open(&el, node)?;
            cx.close("button");
            Ok(())
        }
    }

    let mut engine = Engine::new();
    engine.registry.register(Counter);
    let doc = json!({ "version": 1, "state": { "n": 0, "show": false }, "root": { "type": "element", "children": [
        { "type": "counter", "props": { "step": 2 }, "attrs": { "id": "a" } },
        { "type": "if", "props": { "when": "{{ show }}" }, "children": [{ "type": "counter", "attrs": { "id": "c" } }] }
    ] } });
    let ir = engine.load(&doc.to_string(), Format::Json).unwrap();
    let driver = r#"<script>
window.addEventListener("load", () => {
  const root = document.querySelector("[data-i-root]"), out = [];
  const a = document.getElementById("a");
  out.push("start " + a.dataset.starts + " " + a.textContent);
  a.click(); a.click();
  out.push("clicks " + a.textContent + " " + root.__irender.state.n);
  root.__irender.set("show", true);
  const c = document.getElementById("c");
  out.push("inserted " + c.dataset.starts + " " + c.textContent);
  c.click();
  out.push("both " + a.textContent + " " + c.textContent + " starts " + a.dataset.starts + c.dataset.starts);
  const pre = document.createElement("pre"); pre.id = "result"; pre.textContent = out.join("\n"); document.body.append(pre);
});
</script>"#;
    // The configs in their attributes, then beside the state (`Engine::configs_aside`),
    // the inserted one's from its template too.
    for aside in [None, Some(1)] {
        engine.configs_aside = aside;
        let html = engine.render(&ir, &json!({})).unwrap().document("test").replace("</body>", &format!("{driver}</body>"));
        assert_eq!(html.contains("data-i-configs>{\"@"), aside.is_some(), "{html}");
        assert_eq!(html.matches("data-i-xc=\"@").count(), if aside.is_some() { 2 } else { 0 });
        let Some(result) = drive("behaviours", &html) else { return };
        assert_eq!(result.lines().collect::<Vec<_>>(), ["start 1 n=0", "clicks n=4 4", "inserted 1 n=4", "both n=5 n=5 starts 11"], "{aside:?}\n{result}");
    }
}

/// `Engine::marks` has the runtime measure its start, and behaviours their own, on the
/// Performance timeline; without it, nothing is measured.
#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn timing_marks_in_chrome() {
    use irender_core::{ComponentInfo, Node};
    use irender_html::{Component, RenderCx, RenderError};
    use serde_json::json;

    struct Ready;
    impl Component for Ready {
        fn name(&self) -> &'static str {
            "ready"
        }
        fn info(&self) -> ComponentInfo {
            ComponentInfo { doc: "", props: &[], parts: &[], children: false, open_props: false }
        }
        fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
            cx.global_js("ready", r#"(window.__irenderBehaviors ||= {}).ready = (el, api) => {
  setTimeout(() => { api.measure("ready:done"); api.measure("ready:done"); }, 20);
};"#);
            let mut el = cx.element("span", node);
            el.behavior("ready", json!({}));
            cx.open(&el, node)?;
            cx.close("span");
            Ok(())
        }
    }

    let doc = json!({ "version": 1, "state": { "n": 0 }, "root": { "type": "element", "children": [{ "type": "ready", "attrs": { "id": "r" } }] } });
    let driver = r#"<script>
window.addEventListener("load", () => setTimeout(() => {
  const m = performance.getEntriesByType("measure").filter((e) => e.name.startsWith("irender:"));
  const pre = document.createElement("pre"); pre.id = "result";
  pre.textContent = m.map((e) => e.name + (e.detail?.id ? " #" + e.detail.id : "") + (e.duration >= 0 ? "" : " negative")).sort().join("\n") || "none";
  document.body.append(pre);
}, 100));
</script>"#;
    let page = |marks: bool| {
        let mut engine = Engine { marks, ..Engine::new() };
        engine.registry.register(Ready);
        let ir = engine.load(&doc.to_string(), Format::Json).unwrap();
        engine.render(&ir, &json!({})).unwrap().document("test").replace("</body>", &format!("{driver}</body>"))
    };
    let Some(on) = drive("marks-on", &page(true)) else { return };
    assert_eq!(
        on.lines().collect::<Vec<_>>(),
        ["irender:behavior:ready #r", "irender:mount", "irender:ready:done #r", "irender:state", "irender:update", "irender:wire"],
        "\n{on}"
    );
    let Some(off) = drive("marks-off", &page(false)) else { return };
    assert_eq!(off, "none");
}

/// A CSS-wide keyword in a dynamic style under a condition (`:hover`, a media query, a
/// nested selector) reaches the property, from the server and as state changes.
#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn css_wide_keywords_reach_conditional_styles_in_chrome() {
    let doc = r##"{ "version": 1, "state": { "c": "inherit" },
      "root": { "type": "element", "style": { "color": "rgb(9, 9, 9)" },
        "children": [ { "type": "element", "attrs": { "id": "box" }, "style": { "color": "rgb(1, 1, 1)",
          "@media (min-width: 1px)": { "color": "{{ c }}" },
          "& span": { "color": "{{ c }}" } },
          "children": [ { "type": "element", "props": { "tag": "span" }, "attrs": { "id": "inner" }, "style": { } } ] } ] } }"##;
    let driver = r##"<script>
    window.addEventListener("load", () => {
      const out = [];
      const root = document.querySelector("[data-i-root]"), box = document.getElementById("box"), inner = document.getElementById("inner");
      const step = (label) => out.push(label + " " + getComputedStyle(box).color + " " + getComputedStyle(inner).color + " " + (box.getAttribute("data-i-kw") ?? "-"));
      step("inherit");
      for (const c of ["rgb(4, 5, 6)", "initial", "inherit", null]) { root.__irender.set("c", c); step(String(c)); }
      const pre = document.createElement("pre"); pre.id = "result"; pre.textContent = out.join("\n");
      document.body.append(pre);
    });
    </script>"##;
    let engine = Engine::new();
    let ir = engine.load(doc, Format::Json).unwrap();
    let page = engine.render(&ir, &serde_json::json!({})).unwrap();
    let html = page.document("test").replace("</body>", &format!("{driver}</body>"));
    let Some(result) = drive("css-keywords", &html) else { return };
    assert_eq!(
        result.lines().collect::<Vec<_>>(),
        [
            // `inherit` from the server: the box takes its parent's colour, and so does the span.
            "inherit rgb(9, 9, 9) rgb(9, 9, 9) d0=inherit d1=inherit",
            "rgb(4, 5, 6) rgb(4, 5, 6) rgb(4, 5, 6) -",
            "initial rgb(0, 0, 0) rgb(0, 0, 0) d0=initial d1=initial",
            "inherit rgb(9, 9, 9) rgb(9, 9, 9) d0=inherit d1=inherit",
            // No value: as if the condition's declaration weren't there (the var's `initial`
            // makes it invalid at computed time, so the colour is inherited).
            "null rgb(9, 9, 9) rgb(9, 9, 9) -",
        ],
        "\n{result}"
    );
}

/// A child's dynamic style with no value, or with a CSS-wide keyword, never picks up
/// its parent's dynamic style: both use `--i-d0`, and the child's is always set.
#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn dynamic_styles_never_inherit_a_parents_var_in_chrome() {
    let doc = r##"{ "version": 1, "state": { "c": null },
      "root": { "type": "element", "style": { "border": "1px solid", "border-color": "{{ 'rgb(1, 2, 3)' }}", "color": "rgb(9, 9, 9)" },
        "children": [ { "type": "element", "attrs": { "id": "child" }, "style": { "color": "{{ c }}" } } ] } }"##;
    let driver = r##"<script>
    window.addEventListener("load", () => {
      const out = [];
      const root = document.querySelector("[data-i-root]"), child = document.getElementById("child");
      const step = (label) => out.push(label + " " + getComputedStyle(child).color);
      step("null");
      for (const c of ["rgb(4, 5, 6)", "inherit", "initial", null]) { root.__irender.set("c", c); step(String(c)); }
      const pre = document.createElement("pre"); pre.id = "result"; pre.textContent = out.join("\n");
      document.body.append(pre);
    });
    </script>"##;
    let engine = Engine::new();
    let ir = engine.load(doc, Format::Json).unwrap();
    let page = engine.render(&ir, &serde_json::json!({})).unwrap();
    let html = page.document("test").replace("</body>", &format!("{driver}</body>"));
    let Some(result) = drive("dynamic-vars", &html) else { return };
    assert_eq!(
        result.lines().collect::<Vec<_>>(),
        [
            // No value: the colour it inherits as text, not the parent's border colour.
            "null rgb(9, 9, 9)",
            "rgb(4, 5, 6) rgb(4, 5, 6)",
            "inherit rgb(9, 9, 9)",
            "initial rgb(0, 0, 0)",
            "null rgb(9, 9, 9)",
        ],
        "\n{result}"
    );
}

/// A submit's `body` as one value: a list kept in state goes out as a bare JSON array,
/// a list written out has its templates filled, and a GET reads an object's fields.
#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn submit_sends_one_value_as_its_body_in_chrome() {
    let doc = r##"{ "version": 1,
      "state": { "rows": [{ "id": "a1", "quantity": 5, "critical": true }, { "id": "a2", "quantity": 8, "critical": false }], "q": { "region": "west" } },
      "root": { "type": "element", "children": [
        { "type": "button", "attrs": { "id": "bulk" }, "props": { "label": "bulk" }, "on": { "click": {
          "action": "submit", "endpoint": "/bulk", "method": "PATCH", "body": "{{ rows }}" } } },
        { "type": "button", "attrs": { "id": "list" }, "props": { "label": "list" }, "on": { "click": {
          "action": "submit", "endpoint": "/list", "body": [{ "id": "{{ rows[0].id }}", "quantity": 1 }] } } },
        { "type": "button", "attrs": { "id": "get" }, "props": { "label": "get" }, "on": { "click": {
          "action": "submit", "endpoint": "/get", "method": "GET", "body": "{{ q }}" } } },
        { "type": "button", "attrs": { "id": "fields" }, "props": { "label": "fields" }, "on": { "click": {
          "action": "submit", "endpoint": "/fields", "body": { "rows": "{{ rows }}" } } } } ] } }"##;
    let driver = r##"<script>
    window.addEventListener("load", async () => {
      const out = [], $ = (s) => document.querySelector(s);
      window.fetch = async (url, init) => {
        out.push(init.method + " " + url + " " + (init.body ?? "-"));
        return new Response("{}", { status: 200, headers: { "content-type": "application/json" } });
      };
      const tick = () => new Promise((r) => setTimeout(r, 20));
      for (const id of ["bulk", "list", "get", "fields"]) { $("#" + id).click(); await tick(); }
      const pre = document.createElement("pre"); pre.id = "result"; pre.textContent = out.join("\n"); document.body.append(pre);
    });
    </script>"##;
    let engine = Engine::new();
    let ir = engine.load(doc, Format::Json).unwrap();
    let html = engine.render(&ir, &serde_json::json!({})).unwrap().document("test").replace("</body>", &format!("{driver}</body>"));
    let Some(result) = drive("submit-body", &html) else { return };
    assert_eq!(
        result.lines().collect::<Vec<_>>(),
        [
            r#"PATCH /bulk [{"id":"a1","quantity":5,"critical":true},{"id":"a2","quantity":8,"critical":false}]"#,
            r#"POST /list [{"id":"a1","quantity":1}]"#,
            "GET /get?region=west -",
            r#"POST /fields {"rows":[{"id":"a1","quantity":5,"critical":true},{"id":"a2","quantity":8,"critical":false}]}"#,
        ],
        "\n{result}"
    );
}

/// `$event` in `on` actions: a component's event detail (as `api.emit` sends it), in the
/// action, its `when` and its `on_success`; null for a native click and for `mount`; a
/// state key named `event` is left alone.
#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn on_actions_read_the_event_in_chrome() {
    let doc = r##"{ "version": 1,
      "state": { "got": "", "clicked": "", "mounted": "", "event": "kept", "seen": "" },
      "root": { "type": "element", "attrs": { "id": "box" }, "on": {
        "mount": { "action": "set_state", "key": "mounted", "value": "{{ $event == null }}" },
        "click": [
          { "action": "set_state", "key": "clicked", "value": "{{ $event == null }}" },
          { "action": "set_state", "key": "seen", "value": "{{ event }}" } ],
        "read-all": {
          "action": "submit", "endpoint": "/inbox/{{ $event.item.id }}/read", "when": "{{ $event.item.id != null }}",
          "on_success": { "action": "set_state", "key": "got", "value": "{{ $event.item.title }} {{ response.data.unread_count }}" } } } } }"##;
    let driver = r##"<script>
    window.addEventListener("load", async () => {
      const out = [], root = document.querySelector("[data-i-root]"), S = () => root.__irender.state, box = document.querySelector("#box");
      const sent = [];
      window.fetch = async (url) => {
        sent.push(url);
        return new Response(JSON.stringify({ unread_count: 4 }), { status: 200, headers: { "content-type": "application/json" } });
      };
      const tick = () => new Promise((r) => setTimeout(r, 20));
      await tick();
      out.push("mounted " + S().mounted);
      box.dispatchEvent(new CustomEvent("read-all", { bubbles: true, detail: { item: { id: "n1", title: "Hi" } } }));
      await tick();
      box.dispatchEvent(new CustomEvent("read-all", { bubbles: true, detail: {} }));
      await tick();
      out.push(sent.join(",") + " " + S().got);
      box.click();
      out.push("clicked " + S().clicked + " " + S().seen);
      const pre = document.createElement("pre"); pre.id = "result"; pre.textContent = out.join("\n"); document.body.append(pre);
    });
    </script>"##;
    let engine = Engine::new();
    let ir = engine.load(doc, Format::Json).unwrap();
    let html = engine.render(&ir, &serde_json::json!({})).unwrap().document("test").replace("</body>", &format!("{driver}</body>"));
    let Some(result) = drive("on-event", &html) else { return };
    assert_eq!(result.lines().collect::<Vec<_>>(), ["mounted true", "/inbox/n1/read Hi 4", "clicked true kept"], "\n{result}");
}

/// `when` on actions, a submit's `headers`, `on_success` / `on_error` with `response`,
/// `set_state` into a field, and controls bound to fields, also inside a rebuilt list.
#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn conditional_actions_and_paths_in_chrome() {
    let doc = r##"{ "version": 1,
      "state": { "n": 0, "log": [], "msg": "", "draft": { "name": "Ann", "tags": { "a": true } }, "fields": [{ "key": "city" }, { "key": "zip" }], "values": { "city": "Pune" } },
      "root": { "type": "element", "children": [
        { "type": "button", "attrs": { "id": "inc" }, "props": { "label": "+" }, "on": { "click": [
          { "action": "set_state", "key": "n", "value": "{{ n + 1 }}" },
          { "action": "set_state", "key": "msg", "value": "big", "when": "{{ n > 1 }}" } ] } },
        { "type": "button", "attrs": { "id": "ok" }, "props": { "label": "ok" }, "on": { "click": {
          "action": "submit", "endpoint": "/ok", "headers": { "x-app": "demo-{{ n }}" }, "body": { "n": "{{ n }}" },
          "on_success": [{ "action": "set_state", "key": "msg", "value": "saved {{ response.data.id }} ({{ response.status }})" }],
          "on_error": { "action": "set_state", "key": "msg", "value": "never" } } } },
        { "type": "button", "attrs": { "id": "bad" }, "props": { "label": "bad" }, "on": { "click": {
          "action": "submit", "endpoint": "/bad",
          "on_error": [
            { "action": "set_state", "key": "msg", "value": "signed out", "when": "{{ response.status == 401 }}" },
            { "action": "set_state", "key": "log", "value": "{{ response.data }}" } ] } } },
        { "type": "button", "attrs": { "id": "down" }, "props": { "label": "down" }, "on": { "click": {
          "action": "submit", "endpoint": "/down", "on_error": { "action": "set_state", "key": "msg", "value": "{{ response.status }}: {{ response.error }}" } } } },
        { "type": "button", "attrs": { "id": "path" }, "props": { "label": "path" }, "on": { "click": [
          { "action": "set_state", "key": "draft.tags.b", "value": true },
          { "action": "set_state", "key": "draft.items[1]", "value": "x" } ] } },
        { "type": "input", "attrs": { "id": "name" }, "props": { "bind": "draft.name" } },
        { "type": "list", "props": { "items": "{{ fields }}", "as": "f" }, "children": [
          { "type": "input", "class": ["field"], "props": { "bind": "values[{{ f.key }}]" } } ] } ] } }"##;
    let driver = r##"<script>
    window.addEventListener("load", async () => {
      const out = [], root = document.querySelector("[data-i-root]"), S = () => root.__irender.state, $ = (s) => document.querySelector(s);
      const sent = [];
      window.fetch = async (url, init) => {
        sent.push(url + " " + JSON.stringify(init.headers));
        if (url.endsWith("/down")) throw new TypeError("offline");
        const json = (body, status) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
        return url.endsWith("/ok") ? json({ id: 7 }, 201) : json(["nope"], 401);
      };
      const tick = () => new Promise((r) => setTimeout(r, 20));
      $("#inc").click(); out.push(S().n + " " + JSON.stringify(S().msg));
      $("#inc").click(); out.push(S().n + " " + JSON.stringify(S().msg));
      $("#ok").click(); await tick(); out.push(S().msg); out.push(sent[0]);
      $("#bad").click(); await tick(); out.push(S().msg + " " + JSON.stringify(S().log));
      $("#down").click(); await tick(); out.push(S().msg);
      $("#path").click(); out.push(JSON.stringify(S().draft));
      out.push($("#name").value + " " + [...document.querySelectorAll(".field")].map((i) => i.value).join(","));
      $("#name").value = "Bo"; $("#name").dispatchEvent(new Event("input"));
      const zip = document.querySelectorAll(".field")[1]; zip.value = "411"; zip.dispatchEvent(new Event("input"));
      out.push(JSON.stringify([S().draft.name, S().values]));
      root.__irender.set("values", { city: "Goa", zip: "1" }); await tick();
      out.push([...document.querySelectorAll(".field")].map((i) => i.value).join(","));
      const pre = document.createElement("pre"); pre.id = "result"; pre.textContent = out.join("\n"); document.body.append(pre);
    });
    </script>"##;
    let engine = Engine::new();
    let ir = engine.load(doc, Format::Json).unwrap();
    let html = engine.render(&ir, &serde_json::json!({})).unwrap().document("test").replace("</body>", &format!("{driver}</body>"));
    let Some(result) = drive("actions-paths", &html) else { return };
    assert_eq!(
        result.lines().collect::<Vec<_>>(),
        [
            r#"1 """#,
            r#"2 "big""#,
            "saved 7 (201)",
            r#"/ok {"accept":"application/json","x-app":"demo-2","content-type":"application/json"}"#,
            r#"signed out ["nope"]"#,
            "0: TypeError: offline",
            r#"{"name":"Ann","tags":{"a":true,"b":true},"items":[null,"x"]}"#,
            "Ann Pune,",
            r#"["Bo",{"city":"Pune","zip":"411"}]"#,
            "Goa,1",
        ],
        "\n{result}"
    );
}

/// The page's own `on`, `watch`, `remember` and `url`, and a `call` its handler makes wait.
const PAGE_ACTIONS: &str = r##"{ "version": 1,
  "state": { "last": null, "section": "overview", "n": 0, "log": "", "seen": "", "net": "", "done": false },
  "remember": ["last"],
  "url": ["section", "n"],
  "on": {
    "mount": { "action": "set_state", "key": "log", "value": "{{ log + 'mount ' }}" },
    "visible": { "action": "set_state", "key": "seen", "value": "{{ seen + 'v' }}" },
    "hidden": { "action": "set_state", "key": "seen", "value": "{{ seen + 'h' }}" },
    "online": { "action": "set_state", "key": "net", "value": "{{ net + 'on ' }}" },
    "offline": { "action": "set_state", "key": "net", "value": "{{ net + 'off ' }}" } },
  "watch": {
    "section": [
      { "action": "set_state", "key": "last", "value": "{{ $event.value }}" },
      { "action": "set_state", "key": "log", "value": "{{ log + $event.previous + '>' + $event.value + ' ' }}" } ] },
  "root": { "type": "stack", "children": [
    { "type": "text", "attrs": { "id": "section" }, "props": { "value": "{{ section }}" } },
    { "type": "button", "attrs": { "id": "slow" }, "props": { "label": "Go" },
      "on": { "click": [ { "action": "call", "name": "slow" }, { "action": "set_state", "key": "done", "value": true } ] } } ] } }"##;

const PAGE_ACTIONS_HEAD: &str = r##"<script>
  localStorage.setItem("irender:state:last", JSON.stringify("sec-9"));
  history.replaceState(null, "", "#section=sec-2&n=3&other=x");
</script>"##;

const PAGE_ACTIONS_DRIVER: &str = r##"<script>
document.addEventListener("irender:call", (e) => e.detail.name === "slow" && e.detail.wait(new Promise((r) => setTimeout(r, 200))));
window.addEventListener("load", async () => {
  const out = [], log = (...a) => out.push(a.join(" "));
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const root = document.querySelector("[data-i-root]"), S = () => root.__irender.state, set = (k, v) => root.__irender.set(k, v);
  try {
    log("restored", S().last, S().section, typeof S().n, S().n, document.getElementById("section").textContent, JSON.stringify(S().log));
    set("section", "sec-3");
    log("watched", S().last, localStorage.getItem("irender:state:last"), S().log.trim(), location.hash);
    await wait(500);
    set("section", "sec-4");
    set("n", 0);
    log("pushed", location.hash);
    // Until the browser has gone back (its popstate or hashchange), not a set time: a slow
    // one takes longer.
    let went = false;
    const gone = () => (went = true);
    addEventListener("popstate", gone, { once: true });
    addEventListener("hashchange", gone, { once: true });
    history.back();
    for (let i = 0; i < 300 && !went; i++) await wait(10);
    await wait(50);
    log("back", S().section, S().n, S().last);
    location.hash = "#faq";
    await wait(100);
    log("anchor", S().section, S().n);
    dispatchEvent(new Event("offline"));
    dispatchEvent(new Event("online"));
    document.dispatchEvent(new Event("visibilitychange"));
    log("events", S().net.trim(), S().seen);
    document.getElementById("slow").click();
    log("calling", S().done);
    await wait(400);
    log("called", S().done);
  } catch (e) { log("threw", e.message); }
  const pre = document.createElement("pre");
  pre.id = "result";
  pre.textContent = out.join("\n");
  document.body.append(pre);
});
</script>"##;

#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn page_on_watch_remember_and_url_in_chrome() {
    let engine = Engine::new();
    let ir = engine.load(PAGE_ACTIONS, Format::Json).unwrap();
    let html = engine
        .render(&ir, &serde_json::json!({}))
        .unwrap()
        .document("test")
        .replace("<head>", &format!("<head>{PAGE_ACTIONS_HEAD}"))
        .replace("</body>", &format!("{PAGE_ACTIONS_DRIVER}</body>"));
    let Some(result) = drive("page-actions", &html) else { return };
    let lines: Vec<&str> = result.lines().collect();
    assert_eq!(
        lines,
        [
            "restored sec-9 sec-2 number 3 sec-2 \"mount \"",
            "watched sec-3 \"sec-3\" mount sec-2>sec-3 #section=sec-3&n=3&other=x",
            "pushed #section=sec-4&other=x",
            "back sec-3 3 sec-3",
            "anchor sec-3 3",
            "events off on v",
            "calling false",
            "called true",
        ],
        "{result}"
    );
}

/// `push.subscribe` / `push.unsubscribe` from any element, against a stand-in push
/// manager (headless Chrome refuses real registrations): the element's events fire, and
/// the actions after the call wait for theirs.
const PUSH: &str = r##"{ "version": 1, "state": { "log": "" },
  "root": { "type": "stack", "children": [
    { "type": "button", "attrs": { "id": "out" }, "props": { "label": "Sign out" },
      "on": {
        "click": [ { "action": "call", "name": "push.unsubscribe" }, { "action": "set_state", "key": "log", "value": "{{ log + 'left ' }}" } ],
        "unsubscribe": [ { "action": "wait", "ms": 100 }, { "action": "set_state", "key": "log", "value": "{{ log + 'told:' + $event.endpoint + ' ' }}" } ] } },
    { "type": "button", "attrs": { "id": "in" }, "props": { "label": "Notify me" },
      "on": {
        "click": { "action": "call", "name": "push.subscribe", "args": { "publicKey": "AQID", "topics": ["yard"] } },
        "subscribe": { "action": "set_state", "key": "log", "value": "{{ log + 'sub:' + $event.endpoint + ':' + $event.topics[0] + ' ' }}" } } },
    { "type": "button", "attrs": { "id": "bad" }, "props": { "label": "No key" },
      "on": {
        "click": { "action": "call", "name": "push.subscribe" },
        "failed": { "action": "set_state", "key": "log", "value": "{{ log + 'failed ' }}" } } } ] } }"##;

const PUSH_HEAD: &str = r##"<script>
  let current = { endpoint: "https://push/old", options: { applicationServerKey: new Uint8Array([9]).buffer },
    toJSON() { return { endpoint: this.endpoint }; }, unsubscribe: async () => { current = null; return true; } };
  const pushManager = {
    getSubscription: async () => current,
    subscribe: async (o) => (current = { endpoint: "https://push/new", options: o, toJSON() { return { endpoint: this.endpoint }; }, unsubscribe: async () => { current = null; return true; } }),
  };
  Object.defineProperty(navigator, "serviceWorker", { value: { getRegistration: async () => ({ pushManager }), register: async () => ({}) } });
  window.Notification = { permission: "granted", requestPermission: async () => "granted" };
  window.__sub = () => current;
</script>"##;

const PUSH_DRIVER: &str = r##"<script>
window.addEventListener("load", async () => {
  const out = [];
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const S = () => document.querySelector("[data-i-root]").__irender.state;
  document.getElementById("out").click();
  await wait(300);
  out.push(S().log.trim() + " | " + window.__sub());
  document.getElementById("in").click();
  await wait(200);
  out.push(S().log.trim() + " | " + window.__sub()?.endpoint);
  document.getElementById("bad").click();
  await wait(200);
  out.push(S().log.trim().split(" ").at(-1));
  const pre = document.createElement("pre");
  pre.id = "result";
  pre.textContent = out.join("\n");
  document.body.append(pre);
});
</script>"##;

#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn push_calls_from_any_element_in_chrome() {
    let engine = Engine::new();
    let ir = engine.load(PUSH, Format::Json).unwrap();
    let html = engine
        .render(&ir, &serde_json::json!({}))
        .unwrap()
        .document("test")
        .replace("<head>", &format!("<head>{PUSH_HEAD}"))
        .replace("</body>", &format!("{PUSH_DRIVER}</body>"));
    let Some(result) = drive("push", &html) else { return };
    assert_eq!(
        result.lines().collect::<Vec<_>>(),
        [
            // Told first (its actions finish), then the action after the call.
            "told:https://push/old left | null",
            "told:https://push/old left sub:https://push/new:yard | https://push/new",
            "failed",
        ],
        "{result}"
    );
}

/// Named action lists (`run`), `debounce`, `prevent`, `repeat`, the keys in `$event`, the
/// page's own `keydown`, and the document's `submit` defaults.
#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn named_lists_debounce_repeat_keys_and_submit_defaults_in_chrome() {
    let doc = r##"{ "version": 1,
      "state": { "q": "", "sent": [], "chips": [], "ticks": 0, "keys": "", "typed": "", "said": "" },
      "actions": { "add-chip": [
        { "action": "set_state", "key": "chips", "value": "{{ toggle(chips, trim(q)) }}", "when": "{{ trim(q) != '' }}" },
        { "action": "set_state", "key": "q", "value": "" } ] },
      "defaults": { "submit": {
        "headers": { "x-app": "1", "x-who": "default" },
        "on_error": { "action": "set_state", "key": "said", "value": "sign in again", "when": "{{ response.status == 401 }}" } } },
      "on": {
        "mount": { "action": "repeat", "every": 100, "while": "{{ ticks < 3 }}", "actions": { "action": "set_state", "key": "ticks", "value": "{{ ticks + 1 }}" } },
        "keydown": { "action": "set_state", "key": "keys", "value": "{{ keys + $event.key }}", "when": "{{ $event.key == '[' }}" } },
      "root": { "type": "element", "children": [
        { "type": "input", "attrs": { "id": "search" }, "props": { "bind": "typed" }, "on": { "input": [
          { "action": "debounce", "ms": 200 },
          { "action": "submit", "endpoint": "/search", "body": { "q": "{{ $event.value }}" }, "headers": { "x-who": "own" } } ] } },
        { "type": "input", "attrs": { "id": "chip" }, "props": { "bind": "q" }, "on": { "keydown": [
          { "action": "prevent", "when": "{{ $event.key == ',' || $event.key == 'Enter' }}" },
          { "action": "run", "name": "add-chip", "when": "{{ $event.key == ',' || $event.key == 'Enter' }}" } ] } },
        { "type": "button", "attrs": { "id": "fail" }, "props": { "label": "fail" }, "on": { "click": {
          "action": "submit", "endpoint": "/fail", "on_error": { "action": "set_state", "key": "sent", "value": "{{ toggle(sent, 'own error ' + response.status) }}" } } } } ] } }"##;
    let driver = r##"<script>
    window.addEventListener("load", async () => {
      const out = [], root = document.querySelector("[data-i-root]"), S = () => root.__irender.state, $ = (s) => document.querySelector(s);
      window.fetch = async (url, init) => {
        out.push(init.method + " " + url + " " + init.body + " " + init.headers["x-app"] + " " + init.headers["x-who"]);
        return new Response("{}", { status: url === "/fail" ? 401 : 200, headers: { "content-type": "application/json" } });
      };
      const wait = (ms) => new Promise((r) => setTimeout(r, ms));
      const search = $("#search");
      for (const v of ["a", "ab", "abc"]) { search.value = v; search.dispatchEvent(new Event("input", { bubbles: true })); await wait(50); }
      await wait(400);
      const chip = $("#chip");
      chip.focus();
      chip.value = " rust "; chip.dispatchEvent(new Event("input", { bubbles: true }));
      const comma = new KeyboardEvent("keydown", { key: ",", bubbles: true, cancelable: true });
      chip.dispatchEvent(comma);
      out.push("comma prevented " + comma.defaultPrevented);
      const x = new KeyboardEvent("keydown", { key: "x", bubbles: true, cancelable: true });
      chip.dispatchEvent(x);
      out.push("x prevented " + x.defaultPrevented);
      await wait(20);
      out.push("chips " + JSON.stringify(S().chips) + " q '" + S().q + "'");
      document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "[", bubbles: true }));
      document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "]", bubbles: true }));
      $("#fail").click();
      await wait(50);
      await wait(400);
      out.push("ticks " + S().ticks + " keys " + S().keys + " said " + S().said + " sent " + JSON.stringify(S().sent));
      const pre = document.createElement("pre"); pre.id = "result"; pre.textContent = out.join("\n"); document.body.append(pre);
    });
    </script>"##;
    let engine = Engine::new();
    let ir = engine.load(doc, Format::Json).unwrap_or_else(|d| panic!("{d}"));
    let html = engine.render(&ir, &serde_json::json!({})).unwrap().document("test").replace("</body>", &format!("{driver}</body>"));
    let Some(result) = drive("named-lists", &html) else { return };
    assert_eq!(
        result.lines().collect::<Vec<_>>(),
        [
            r#"POST /search {"q":"abc"} 1 own"#,
            "comma prevented true",
            "x prevented false",
            r#"chips ["rust"] q ''"#,
            r#"POST /fail {} 1 default"#,
            r#"ticks 3 keys [ said sign in again sent ["own error 401"]"#,
        ],
        "\n{result}"
    );
}

/// A `live` bound field shows its value while it has focus: a `watch` cleans what's typed
/// and the field shows it at once, the caret as far from the end. Without `live` the field
/// keeps what was typed until the next update after it loses focus.
#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn live_fields_show_cleaned_values_while_typing_in_chrome() {
    let doc = r##"{ "version": 1, "state": { "a": "", "b": "" },
      "watch": { "a": { "action": "set_state", "key": "a", "value": "{{ slug($event.value) }}" }, "b": { "action": "set_state", "key": "b", "value": "{{ slug($event.value) }}" } },
      "root": { "type": "element", "children": [
        { "type": "input", "attrs": { "id": "a" }, "props": { "bind": "a", "live": true } },
        { "type": "input", "attrs": { "id": "b" }, "props": { "bind": "b" } } ] } }"##;
    let driver = r##"<script>
    window.addEventListener("load", async () => {
      const out = [], $ = (s) => document.querySelector(s), tick = () => new Promise((r) => setTimeout(r, 20));
      for (const id of ["a", "b"]) {
        const el = $("#" + id);
        el.focus();
        el.value = "Acme Retail X"; el.setSelectionRange(11, 11);
        el.dispatchEvent(new Event("input", { bubbles: true }));
        await tick();
        out.push(id + " '" + el.value + "' caret " + el.selectionEnd);
        el.blur(); await tick();
      }
      out.push("blurred '" + $("#b").value + "'");
      const pre = document.createElement("pre"); pre.id = "result"; pre.textContent = out.join("\n"); document.body.append(pre);
    });
    </script>"##;
    let engine = Engine::new();
    let ir = engine.load(doc, Format::Json).unwrap_or_else(|d| panic!("{d}"));
    let html = engine.render(&ir, &serde_json::json!({})).unwrap().document("test").replace("</body>", &format!("{driver}</body>"));
    let Some(result) = drive("live-fields", &html) else { return };
    assert_eq!(result.lines().collect::<Vec<_>>(), ["a 'acme-retail-x' caret 11", "b 'Acme Retail X' caret 11", "blurred 'Acme Retail X'"], "\n{result}");
}
