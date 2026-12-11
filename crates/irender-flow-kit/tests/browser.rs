//! Runs flows in headless Chrome and checks where nodes, ports and edges end up,
//! and what selecting, dragging and changing state do.
//!
//! Ignored by default because it needs Chrome:
//!   cargo test -p irender-flow-kit --test browser -- --ignored
//! Set CHROME=/path/to/chrome if it isn't found automatically.

use irender_core::Format;
use irender_html::Engine;
use serde_json::{Value as Json, json};
use std::{path::PathBuf, process::Command};

fn chrome() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("CHROME") {
        return Some(path.into());
    }
    ["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "google-chrome", "google-chrome-stable", "chromium"]
        .iter()
        .map(PathBuf::from)
        .find(|p| Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success()))
}

/// Renders `doc` with `driver` appended, runs it in Chrome and returns what the
/// driver wrote into `<pre id="result">`, one line per check.
fn run(name: &str, doc: Json, driver: &str) -> Option<Vec<String>> {
    let Some(chrome) = chrome() else {
        eprintln!("skipping: Chrome not found (set CHROME=/path/to/chrome)");
        return None;
    };
    let mut engine = Engine::new();
    irender_ui_kit::register(&mut engine.registry);
    irender_flow_kit::register(&mut engine.registry);
    let mut doc = irender_core::parse(&doc.to_string(), Format::Json).unwrap();
    irender_ui_kit::apply_theme(&mut doc);
    let ir = engine.resolve(&doc).unwrap_or_else(|d| panic!("{d}"));
    let script = format!(
        "<script>\nconst __errors = []; window.addEventListener('error', (e) => __errors.push(e.message));\n\
         window.addEventListener('load', async () => {{\n{PRELUDE}\n try {{\n{driver}\n }} catch (e) {{ log('threw', e.message, e.stack); }}\n{POSTLUDE}\n}});\n</script>"
    );
    let html = engine.render(&ir, &json!({})).unwrap().document("test").replace("</body>", &format!("{script}</body>"));
    let dir = std::env::temp_dir().join(format!("irender-flow-kit-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("page.html");
    std::fs::write(&file, html).unwrap();
    // `--no-sandbox`: CI runners block the sandbox's user namespaces; the page is ours.
    let load = || {
        let out = Command::new(&chrome)
            .args(["--headless=new", "--no-sandbox", "--disable-gpu", "--blink-settings=preferredColorScheme=1", "--window-size=1200,900", "--force-prefers-reduced-motion"])
            .args(["--virtual-time-budget=10000", "--dump-dom"])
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
    let result = dom[start..start + dom[start..].find("</pre>").unwrap()]
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    Some(result.lines().map(String::from).collect())
}

const PRELUDE: &str = r##"
  const out = [], log = (...a) => out.push(a.join(" "));
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const root = document.querySelector("[data-i-root]"), S = () => root.__irender.state, set = (k, v) => root.__irender.set(k, v);
  const flow = (id) => document.getElementById(id);
  const node = (f, id) => flow(f).querySelector(`[data-flow-nodes] > [data-flow-node="${id}"]`);
  const edge = (f, id) => flow(f).querySelector(`[data-flow-edges] > svg[data-flow-edge="${id}"]`);
  const label = (f, id) => flow(f).querySelector(`[data-flow-edges] > [data-flow-label="${id}"]`);
  // Firefox writes `translate(40px, 0px)` back as `translate(40px)`.
  const at = (n) => (n.style.transform.match(/translate\(([-\d.e]+)px(?:, ([-\d.e]+)px)?\)/) || []).slice(1).map((v) => Number(v ?? 0));
  const start = (p) => p.getAttribute("d").match(/^M([-\d.e]+),([-\d.e]+)/).slice(1).map(Number);
  const near = (a, b, d = 1) => Math.abs(a - b) <= d;
  const pointer = (target, type, x, y) =>
    target.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: 1, pointerType: "mouse", button: 0, clientX: x, clientY: y }));
  const click = (target) => { const r = target.getBoundingClientRect(); pointer(target, "pointerdown", r.left + 5, r.top + 5); pointer(target, "pointerup", r.left + 5, r.top + 5); };
  await wait(300);
"##;

const POSTLUDE: &str = r##"
  for (const e of __errors) log("error", e);
  const pre = document.createElement("pre"); pre.id = "result";
  pre.textContent = out.join("\n");
  document.body.append(pre);
"##;

fn check(lines: &[String], expected: &[&str]) {
    let errors: Vec<_> = lines.iter().filter(|l| l.starts_with("error") || l.starts_with("threw")).collect();
    assert!(errors.is_empty(), "page errors: {errors:#?}\nall: {lines:#?}");
    for e in expected {
        assert!(lines.iter().any(|l| l == e), "missing `{e}` in:\n{}", lines.join("\n"));
    }
}

#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn positions_ports_edges_and_selection() {
    let doc = json!({ "version": 1, "state": { "sel": null, "picks": 0 }, "root": { "type": "stack", "children": [
        { "type": "ui-flow", "attrs": { "id": "a" },
          "props": { "fit": false, "viewport": { "x": 0, "y": 0, "zoom": 1 }, "bind": "sel", "controls": false, "background": "none",
            "nodes": [
                { "id": "1", "type": "input", "position": { "x": 0, "y": 0 }, "data": { "label": "One" } },
                { "id": "2", "position": { "x": 300, "y": 100 }, "data": { "label": "Two" }, "className": "extra", "style": { "width": 160 } },
                { "id": "3", "type": "output", "position": { "x": 600, "y": 0 }, "data": { "label": "Three" } },
                { "id": "4", "position": { "x": 0, "y": 300 }, "hidden": true, "data": { "label": "Gone" } } ],
            "edges": [
                { "source": "1", "target": "2", "label": "L" },
                { "id": "x", "source": "2", "target": "3", "type": "step", "markerEnd": { "type": "arrowclosed" } },
                { "id": "y", "source": "2", "target": "4" } ] },
          "on": { "nodeselect": { "action": "set_state", "key": "picks", "value": "{{ picks + 1 }}" } } } ] } });
    let driver = r##"
        const f = "a";
        log("pos2", at(node(f, "2")).join(","));
        log("ports", ["1", "2", "3"].map((id) => node(f, id).querySelectorAll("[data-flow-port]").length).join(","));
        log("class", node(f, "2").classList.contains("extra"), node(f, "2").offsetWidth);
        log("hidden4", node(f, "4").style.display);
        const n1 = node(f, "1"), [sx, sy] = start(edge(f, "1-2").querySelector("path"));
        log("start1-2", near(sx, n1.offsetWidth), near(sy, n1.offsetHeight / 2));
        log("label", label(f, "1-2").textContent, label(f, "1-2").hidden);
        log("marker", /arrowclosed/.test(edge(f, "x").querySelector("path").getAttribute("marker-end")));
        log("step", /L/.test(edge(f, "x").querySelector("path").getAttribute("d")) && !/C/.test(edge(f, "x").querySelector("path").getAttribute("d")));
        log("edgeToHidden", edge(f, "y").hasAttribute("hidden"));
        click(node(f, "2"));
        log("selected", S().sel, node(f, "2").hasAttribute("data-selected"), S().picks);
        click(flow(f).querySelector("[data-flow-pane]"));
        log("cleared", String(S().sel), node(f, "2").hasAttribute("data-selected"), S().picks);
        set("sel", "3");
        log("fromState", node(f, "3").hasAttribute("data-selected"));
    "##;
    let Some(lines) = run("basic", doc, driver) else { return };
    check(
        &lines,
        &[
            "pos2 300,100",
            "ports 1,2,1",
            "class true 160",
            "hidden4 none",
            "start1-2 true true",
            "label L false",
            "marker true",
            "step true",
            "edgeToHidden true",
            "selected 2 true 1",
            "cleared null false 2",
            "fromState true",
        ],
    );
}

#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn templates_layout_state_and_dragging() {
    let task = json!({ "type": "ui-flow-node", "props": { "type": "task" }, "children": [
        { "type": "text", "attrs": { "class": "title" }, "props": { "value": "{{ node.data.label }}" } },
        { "type": "ui-flow-port", "props": { "type": "target" } },
        { "type": "ui-flow-port", "props": { "type": "source" } } ] });
    let branch = json!({ "type": "ui-flow-node", "props": { "type": "if" }, "children": [
        { "type": "text", "props": { "value": "{{ node.data.label }}" } },
        { "type": "ui-flow-port", "props": { "type": "target" } },
        { "type": "ui-flow-port", "props": { "id": "true", "side": "right" } },
        { "type": "ui-flow-port", "props": { "id": "false", "side": "bottom" } } ] });
    // Ports from a `list` (whose wrapper isn't positioned) still share the side.
    let merge = json!({ "type": "ui-flow-node", "props": { "type": "merge" }, "children": [
        { "type": "text", "props": { "value": "Merge" } },
        { "type": "list", "props": { "items": "{{ range(node.data.inputCount) }}", "as": "i" }, "children": [
            { "type": "ui-flow-port", "props": { "id": "input-{{ i }}", "type": "target" } } ] } ] });
    let doc = json!({ "version": 1,
        "state": {
            "dir": "LR", "sel": null, "moves": 0,
            "wf": [
                { "id": "a", "type": "task", "data": { "label": "A" } },
                { "id": "b", "type": "if", "data": { "label": "B?" } },
                { "id": "c", "type": "task", "data": { "label": "C" } },
                { "id": "d", "type": "task", "data": { "label": "D" } },
                { "id": "m", "type": "merge", "data": { "inputCount": 3 } } ],
            "wfe": [
                { "id": "ab", "source": "a", "target": "b" },
                { "id": "bc", "source": "b", "sourceHandle": "true", "target": "c" },
                { "id": "bd", "source": "b", "sourceHandle": "false", "target": "d" } ] },
        "root": { "type": "ui-flow", "attrs": { "id": "w" },
            "props": { "nodes": "{{ wf }}", "edges": "{{ wfe }}", "layout": "layered", "direction": "{{ dir }}",
                       "bind": "sel", "bindNodes": "wf", "draggable": true, "highlight": "neighbors", "height": 600 },
            "on": { "nodemove": { "action": "set_state", "key": "moves", "value": "{{ moves + 1 }}" } },
            "children": [task, branch, merge] } });
    let driver = r##"
        const f = "w";
        const ga = at(node(f, "a")), gb = at(node(f, "b")), gc = at(node(f, "c"));
        log("ranksLR", ga[0] < gb[0] && gb[0] < gc[0]);
        log("template", node(f, "a").querySelector(".title").textContent, node(f, "b").querySelectorAll("[data-flow-port]").length);
        const b = node(f, "b"), [bx, by] = start(edge(f, "bd").querySelector("path"));
        const [tx, ty] = start(edge(f, "bc").querySelector("path"));
        log("falseFromBottom", near(by, gb[1] + b.offsetHeight), near(bx, gb[0] + b.offsetWidth / 2));
        const tops = [...node(f, "m").querySelectorAll("[data-flow-port]")].map((p) => Math.round(p.getBoundingClientRect().top));
        log("rangePorts", tops.length, new Set(tops).size, tops[0] < tops[1] && tops[1] < tops[2]);
        log("trueFromRight", near(tx, gb[0] + b.offsetWidth), near(ty, gb[1] + b.offsetHeight / 2));

        // A node added in state is rebuilt in; the others keep their elements.
        const keep = node(f, "a");
        set("wfe", [...S().wfe, { id: "ce", source: "c", target: "e" }]);
        set("wf", [...S().wf, { id: "e", type: "task", data: { label: "E" } }]);
        await wait(100);
        log("kept", node(f, "a") === keep, !!node(f, "e"), edge(f, "ce").hasAttribute("hidden"), at(node(f, "e"))[0] > at(node(f, "c"))[0]);

        // Highlighting the selection's neighbours.
        click(node(f, "a"));
        log("highlight", S().sel, node(f, "c").hasAttribute("data-dimmed"), node(f, "b").hasAttribute("data-dimmed"),
            edge(f, "ab").querySelector("path").hasAttribute("data-highlighted"), edge(f, "bc").hasAttribute("data-dimmed"));

        // Dragging writes the new position to `bindNodes`.
        const n = node(f, "d"), before = at(n), r = n.getBoundingClientRect();
        pointer(n, "pointerdown", r.left + 5, r.top + 5);
        pointer(n, "pointermove", r.left + 45, r.top + 35);
        pointer(n, "pointermove", r.left + 85, r.top + 65);
        pointer(n, "pointerup", r.left + 85, r.top + 65);
        const p = S().wf.find((x) => x.id === "d").position;
        log("dragged", !!p, at(n)[0] > before[0], S().moves, S().sel);

        // Top to bottom.
        set("dir", "TB");
        await wait(100);
        const ta = at(node(f, "a")), tb = at(node(f, "b"));
        log("ranksTB", ta[1] < tb[1]);
        const [cx, cy] = start(edge(f, "ab").querySelector("path"));
        log("portsFollowDirection", near(cy, ta[1] + node(f, "a").offsetHeight));
    "##;
    let Some(lines) = run("templates", doc, driver) else { return };
    check(
        &lines,
        &[
            "ranksLR true",
            "template A 3",
            "falseFromBottom true true",
            "rangePorts 3 3 true",
            "trueFromRight true true",
            "kept true true false true",
            "highlight a true false true true",
            "dragged true true 1 d",
            "ranksTB true",
            "portsFollowDirection true",
        ],
    );
}

#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn editing() {
    let step = json!({ "type": "ui-flow-node", "props": { "type": "step" }, "children": [
        { "type": "text", "props": { "value": "{{ node.data.label }}" } },
        { "type": "ui-flow-port", "props": { "type": "target", "accepts": ["step", "start"] } },
        { "type": "ui-flow-port", "props": { "type": "source", "max": 2 } } ] });
    let start = json!({ "type": "ui-flow-node", "props": { "type": "start" }, "children": [
        { "type": "text", "props": { "value": "Start" } },
        { "type": "ui-flow-port", "props": { "type": "source" } } ] });
    let end = json!({ "type": "ui-flow-node", "props": { "type": "end" }, "children": [
        { "type": "text", "props": { "value": "End" } },
        { "type": "ui-flow-port", "props": { "type": "target", "connectable": "{{ open }}" } } ] });
    let doc = json!({ "version": 1,
        "state": {
            "open": false, "sel": null, "selection": null, "doomed": null, "connects": 0, "adds": 0,
            "nodes": [
                { "id": "s", "type": "start", "position": { "x": 0, "y": 0 } },
                { "id": "a", "type": "step", "position": { "x": 250, "y": 0 }, "data": { "label": "A" } },
                { "id": "b", "type": "step", "position": { "x": 250, "y": 150 }, "data": { "label": "B" } },
                { "id": "z", "type": "end", "position": { "x": 500, "y": 0 } } ],
            "edges": [] },
        "root": { "type": "stack", "children": [
            { "type": "ui-flow", "attrs": { "id": "f" },
              "props": { "nodes": "{{ nodes }}", "edges": "{{ edges }}", "editable": true, "fit": false,
                         "viewport": { "x": 20, "y": 20, "zoom": 1 }, "height": 500,
                         "bindNodes": "nodes", "bindEdges": "edges", "bind": "sel", "bindSelection": "selection",
                         "newEdge": { "type": "smoothstep" }, "newNode": { "type": "step", "data": { "label": "New" } },
                         "confirmDelete": "{{ open ? 'ask' : null }}", "bindDelete": "doomed" },
              "on": { "connect": { "action": "set_state", "key": "connects", "value": "{{ connects + 1 }}" },
                      "nodeadd": { "action": "set_state", "key": "adds", "value": "{{ adds + 1 }}" } },
              "children": [step, start, end,
                { "type": "ui-flow-panel", "children": [
                    { "type": "button", "attrs": { "id": "fit" }, "props": { "label": "Fit" }, "on": { "click": { "action": "call", "name": "flow.fit" } } } ] }] },
            { "type": "ui-flow-item", "attrs": { "id": "palette" }, "props": { "node": { "type": "step", "data": { "label": "From palette" } } },
              "children": [{ "type": "text", "props": { "value": "Step" } }] },
            { "type": "button", "attrs": { "id": "del" }, "props": { "label": "Delete" }, "on": { "click": { "action": "call", "name": "flow.delete" } } },
            { "type": "element", "props": { "tag": "dialog" }, "attrs": { "id": "ask" } } ] } });
    let driver = r##"
        const f = "f";
        const port = (id, type) => node(f, id).querySelector(`[data-flow-port][data-port-type="${type}"]`);
        const centre = (el) => { const r = el.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; };
        const drag = (from, [x, y], opts = {}) => {
          const [x0, y0] = centre(from);
          from.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, pointerId: 1, pointerType: "mouse", button: 0, clientX: x0, clientY: y0, ...opts }));
          const over = document.elementFromPoint(x, y) || flow(f);
          for (const k of [0.3, 0.7, 1]) over.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, pointerId: 1, pointerType: "mouse", clientX: x0 + (x - x0) * k, clientY: y0 + (y - y0) * k, ...opts }));
          over.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, pointerId: 1, pointerType: "mouse", button: 0, clientX: x, clientY: y, ...opts }));
        };
        log("connectable", flow(f).hasAttribute("data-connectable"));

        // start → A: allowed. The edge gets `newEdge`'s fields.
        drag(port("s", "source"), centre(port("a", "target")));
        log("edge1", JSON.stringify(S().edges.map((e) => [e.source, e.target, e.type])), S().connects);
        // The same again: `unique` refuses it.
        drag(port("s", "source"), centre(port("a", "target")));
        log("unique", S().edges.length);
        // Dropped on a node's body: joins its first port that fits.
        drag(port("a", "source"), centre(node(f, "b")));
        log("onBody", S().edges.some((e) => e.source === "a" && e.target === "b"));
        // A → A: no self-connections.
        drag(port("a", "source"), centre(port("a", "target")));
        log("self", S().edges.length);
        // From a target port backwards: B's target ← A's source would be a duplicate,
        // but start's source → B is fine.
        drag(port("b", "target"), centre(port("s", "source")));
        log("backwards", S().edges.some((e) => e.source === "s" && e.target === "b"));
        // `accepts`: end isn't a step or start, so B can't take it... and the end port
        // isn't connectable while `open` is false.
        drag(port("a", "source"), centre(port("z", "target")));
        log("closed", S().edges.some((e) => e.target === "z"));
        set("open", true);
        await wait(50);
        drag(port("a", "source"), centre(port("z", "target")));
        log("opened", S().edges.some((e) => e.target === "z"));
        // `max: 2` on A's source: it has b and z now.
        log("max", S().edges.filter((e) => e.source === "a").length);
        set("open", false);

        // Dropped on empty canvas: a `newNode` there, joined to the port.
        const r = flow(f).getBoundingClientRect();
        drag(port("b", "source"), [r.left + 400, r.top + 380]);
        const made = S().nodes.find((n) => n.data?.label === "New");
        log("newNode", !!made, S().edges.some((e) => e.source === "b" && e.target === made?.id), S().sel === made?.id, S().adds);

        // Selecting an edge, then deleting it with the keyboard. (Near its end: s-a and
        // s-b share their first stretch.)
        const hit = edge(f, "s-a").querySelector("[data-flow-hit]");
        const [hx, hy] = (() => { const p = hit.getPointAtLength(hit.getTotalLength() * 0.9); const m = hit.getScreenCTM(); return [p.x * m.a + m.e, p.y * m.d + m.f]; })();
        const target = document.elementFromPoint(hx, hy);
        pointer(target, "pointerdown", hx, hy); pointer(target, "pointerup", hx, hy);
        log("edgeSelected", JSON.stringify(S().selection.edges), edge(f, "s-a").querySelector("[data-flow-path]").hasAttribute("data-selected"));
        flow(f).dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
        log("edgeDeleted", S().edges.some((e) => e.id === "s-a"));

        // Box select with Shift, then drag the group.
        const pane = flow(f).querySelector("[data-flow-pane]");
        const [ax, ay] = centre(node(f, "a")), [bx, by] = centre(node(f, "b"));
        pointer(pane, "pointerdown", r.left + 230, r.top + 5);
        const box = { bubbles: true, pointerId: 1, pointerType: "mouse", shiftKey: true };
        pane.dispatchEvent(new PointerEvent("pointerdown", { ...box, button: 0, clientX: r.left + 240, clientY: r.top + 8 }));
        pane.dispatchEvent(new PointerEvent("pointermove", { ...box, clientX: r.left + 440, clientY: r.top + 260 }));
        pane.dispatchEvent(new PointerEvent("pointerup", { ...box, button: 0, clientX: r.left + 440, clientY: r.top + 260 }));
        log("boxed", JSON.stringify(S().selection.nodes.slice().sort()));
        const pa = S().nodes.find((n) => n.id === "a").position, pb = S().nodes.find((n) => n.id === "b").position;
        drag(node(f, "a"), [ax + 30, ay + 40]);
        const qa = S().nodes.find((n) => n.id === "a").position, qb = S().nodes.find((n) => n.id === "b").position;
        log("groupDrag", qa.x - pa.x, qa.y - pa.y, qb.x - pb.x, qb.y - pb.y);

        // Deleting a node takes its edges; with `confirmDelete`, only after the dialog.
        set("open", true);
        await wait(50);
        click(node(f, "b"));
        flow(f).dispatchEvent(new KeyboardEvent("keydown", { key: "Backspace", bubbles: true }));
        log("asked", JSON.stringify(S().doomed?.nodes), document.getElementById("ask").open, S().nodes.some((n) => n.id === "b"));
        document.getElementById("del").click(); // a `flow.delete` call from outside the flow
        await wait(50);
        log("confirmed", S().nodes.some((n) => n.id === "b"), S().edges.some((e) => e.source === "b" || e.target === "b"), String(S().doomed));

        // The palette: a click adds in the middle of the view, a drop where it lands.
        const before = S().nodes.length;
        document.getElementById("palette").click();
        log("paletteClick", S().nodes.length - before, S().nodes.at(-1).data.label, S().nodes.at(-1).id);
        const dt = new DataTransfer();
        document.getElementById("palette").dispatchEvent(new DragEvent("dragstart", { bubbles: true, dataTransfer: dt }));
        const over = new DragEvent("dragover", { bubbles: true, cancelable: true, dataTransfer: dt, clientX: r.left + 120, clientY: r.top + 300 });
        pane.dispatchEvent(over);
        pane.dispatchEvent(new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer: dt, clientX: r.left + 120, clientY: r.top + 300 }));
        const dropped = S().nodes.at(-1);
        log("paletteDrop", over.defaultPrevented, dropped.position.x, dropped.position.y);
        // By touch: held still, it's picked up and dropped where the finger lifts; the
        // tap's click adds nothing more. A quick swipe is a scroll.
        document.getElementById("ask").close();
        const pal = document.getElementById("palette"), [px, py] = centre(pal);
        const touch = (t, type, x, y) => t.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: 9, pointerType: "touch", isPrimary: true, clientX: x, clientY: y }));
        const n0 = S().nodes.length;
        touch(pal, "pointerdown", px, py); await wait(350);
        const ghosted = !!pal.nextElementSibling?.hasAttribute("aria-hidden") && pal.hasAttribute("data-touch-dragging");
        touch(pal, "pointermove", r.left + 200, r.top + 150); touch(pal, "pointermove", r.left + 300, r.top + 120);
        touch(pal, "pointerup", r.left + 300, r.top + 120); pal.click();
        const t = S().nodes.at(-1);
        log("paletteTouch", ghosted, S().nodes.length - n0, t.position.x, t.position.y, pal.hasAttribute("data-touch-dragging"));
        touch(pal, "pointerdown", px, py); touch(pal, "pointermove", px, py + 40); await wait(350); touch(pal, "pointerup", px, py + 40);
        log("paletteSwipe", S().nodes.length - n0);

        // A command from a panel button.
        const z0 = flow(f).querySelector("[data-flow-pane]").style.transform;
        document.getElementById("fit").click();
        await wait(400);
        log("command", flow(f).querySelector("[data-flow-pane]").style.transform !== z0);
    "##;
    let Some(lines) = run("editing", doc, driver) else { return };
    check(
        &lines,
        &[
            "connectable true",
            r#"edge1 [["s","a","smoothstep"]] 1"#,
            "unique 1",
            "onBody true",
            "self 2",
            "backwards true",
            "closed false",
            "opened true",
            "max 2",
            "newNode true true true 1",
            r#"edgeSelected ["s-a"] true"#,
            "edgeDeleted false",
            r#"boxed ["a","b"]"#,
            "groupDrag 30 40 30 40",
            r#"asked ["b"] true true"#,
            "confirmed false false null",
            "paletteClick 1 From palette step_2",
            "paletteDrop true 100 280",
            "paletteTouch true 1 280 100 false",
            "paletteSwipe 1",
            "command true",
        ],
    );
}

#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn containers_clipboard_history_and_search() {
    let step = json!({ "type": "ui-flow-node", "props": { "type": "step" }, "children": [
        { "type": "text", "props": { "value": "{{ node.data.label }}" } },
        { "type": "ui-flow-port", "props": { "type": "target" } },
        { "type": "ui-flow-port", "props": { "type": "source" } } ] });
    let lp = json!({ "type": "ui-flow-node", "props": { "type": "loop", "container": true, "resizable": true, "minWidth": 200 },
        "style": { "text-align": "left" },
        "children": [
            { "type": "text", "props": { "value": "Loop" } },
            { "type": "ui-flow-port", "props": { "type": "target" } },
            { "type": "ui-flow-port", "props": { "id": "start", "scope": "children", "side": "left", "offset": 40 }, "attrs": { "id": "start" } },
            { "type": "ui-flow-port", "props": { "id": "done" } } ] });
    let doc = json!({ "version": 1,
        "state": {
            "q": "", "matches": [], "hist": null, "sel": null,
            "nodes": [
                { "id": "a", "type": "step", "position": { "x": 0, "y": 40 }, "data": { "label": "Alpha" } },
                { "id": "b", "type": "step", "position": { "x": 0, "y": 300 }, "data": { "label": "Beta" } },
                { "id": "loop", "type": "loop", "position": { "x": 300, "y": 0 }, "width": 300, "height": 200 },
                { "id": "c1", "type": "step", "parentId": "loop", "position": { "x": 120, "y": 80 }, "data": { "label": "Inner" } } ],
            "edges": [{ "id": "a-b", "source": "a", "target": "b" }] },
        "root": { "type": "ui-flow", "attrs": { "id": "f" },
            "props": { "nodes": "{{ nodes }}", "edges": "{{ edges }}", "editable": true, "fit": false, "viewport": { "x": 20, "y": 20, "zoom": 1 },
                       "height": 600, "bindNodes": "nodes", "bindEdges": "edges", "bind": "sel", "bindHistory": "hist",
                       "connect": { "sameParent": true }, "search": "{{ q }}", "bindMatches": "matches" },
            "children": [step, lp] } });
    let driver = r##"
        const f = "f";
        const centre = (el) => { const r = el.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; };
        const drag = (from, [x, y], opts = {}) => {
          const [x0, y0] = opts.at || centre(from);
          from.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, pointerId: 1, pointerType: "mouse", button: 0, clientX: x0, clientY: y0 }));
          for (const k of [0.3, 0.7, 1]) from.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, pointerId: 1, pointerType: "mouse", clientX: x0 + (x - x0) * k, clientY: y0 + (y - y0) * k }));
          from.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, pointerId: 1, pointerType: "mouse", button: 0, clientX: x, clientY: y }));
        };
        const port = (id, type) => node(f, id).querySelector(`[data-flow-port][data-port-type="${type}"]`);
        const key = (k, mods = {}) => flow(f).dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, metaKey: true, ...mods }));
        const N = (id) => S().nodes.find((n) => n.id === id);

        log("z", +node(f, "loop").style.zIndex < +node(f, "c1").style.zIndex, +edge(f, "a-b").style.zIndex < +node(f, "a").style.zIndex);
        log("child", at(node(f, "c1")).join(","));

        // `scope: children`: the loop's start port joins only nodes inside it.
        drag(document.getElementById("start"), centre(port("c1", "target")));
        log("scopeIn", S().edges.some((e) => e.source === "loop" && e.sourceHandle === "start" && e.target === "c1"));
        drag(document.getElementById("start"), centre(port("b", "target")));
        log("scopeOut", S().edges.some((e) => e.sourceHandle === "start" && e.target === "b"));
        // `sameParent`: a top-level node can't reach inside.
        drag(port("b", "source"), centre(port("c1", "target")));
        log("sameParent", S().edges.some((e) => e.source === "b" && e.target === "c1"));
        log("hist1", S().hist.undo, S().hist.redo);

        // Into the loop: the node keeps its place on screen, and the edge to b,
        // which now crosses out of the loop, goes.
        const before = at(node(f, "a")), [lx, ly] = centre(node(f, "loop"));
        drag(node(f, "a"), [lx - 40, ly + 40]);
        const a = N("a");
        log("into", a.parentId, S().edges.some((e) => e.id === "a-b"), at(node(f, "a"))[0] - at(node(f, "loop"))[0] === a.position.x);
        // And out again.
        const r = flow(f).getBoundingClientRect();
        drag(node(f, "c1"), [r.left + 900, r.top + 450]);
        log("out", N("c1").parentId === undefined, S().edges.some((e) => e.target === "c1"));
        log("order", S().nodes.findIndex((n) => n.id === "loop") < S().nodes.findIndex((n) => n.id === "a"));

        // Resizing writes width and height.
        const h = node(f, "loop").querySelector("[data-flow-resize]"), [hx, hy] = centre(h);
        drag(h, [hx + 50, hy + 30]);
        log("resized", N("loop").width, N("loop").height);
        drag(h, [hx - 400, hy]);
        log("minWidth", N("loop").width);

        // Undo and redo, from the keyboard and as commands.
        const steps = S().hist.undo;
        key("z");
        log("undo", N("loop").width, S().hist.undo === steps - 1, S().hist.redo);
        key("z", { shiftKey: true });
        log("redo", N("loop").width, S().hist.redo);
        flow(f).dispatchEvent(new CustomEvent("irender:call", { detail: { name: "flow.undo", args: {} } }));
        log("undoCommand", N("loop").width);

        // Copy the loop (with what's inside), paste: new ids, parents and edges follow.
        drag(document.getElementById("start"), centre(port("a", "target")));
        click(node(f, "loop"));
        key("c");
        const count = S().nodes.length;
        key("v");
        const added = S().nodes.slice(count);
        const newLoop = added.find((n) => n.type === "loop");
        log("pasted", added.length, newLoop?.id, added.filter((n) => n.parentId === newLoop?.id).length, S().sel);
        const inner = S().edges.filter((e) => e.source === newLoop?.id);
        log("pastedEdges", inner.length, inner.every((e) => added.some((n) => n.id === e.target)));
        // Cut takes them out again.
        key("x");
        log("cut", S().nodes.length === count);

        // Search: matches go to state, the rest is dimmed.
        set("q", "alph");
        await wait(50);
        log("search", JSON.stringify(S().matches), node(f, "a").hasAttribute("data-match"), node(f, "b").hasAttribute("data-dimmed"), node(f, "a").hasAttribute("data-active"));
        set("q", "");
        await wait(50);
        log("cleared", JSON.stringify(S().matches), node(f, "b").hasAttribute("data-dimmed"));
    "##;
    let Some(lines) = run("containers", doc, driver) else { return };
    check(
        &lines,
        &[
            "z true true",
            "child 420,80",
            "scopeIn true",
            "scopeOut false",
            "sameParent false",
            "hist1 1 0",
            "into loop false true",
            "out true false",
            "order true",
            "resized 350 230",
            "minWidth 200",
            "undo 350 true 1",
            "redo 200 0",
            "undoCommand 350",
            "pasted 2 loop_1 1 a_1",
            "pastedEdges 1 true",
            "cut true",
            r#"search ["a"] true true true"#,
            "cleared [] false",
        ],
    );
}

#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn filter_self_loops_and_packing() {
    // a → b → c, a self-reference on c, and five unconnected nodes.
    let mut nodes: Vec<Json> = ["a", "b", "c"].iter().map(|id| json!({ "id": id, "data": { "label": id } })).collect();
    nodes.extend((1..=5).map(|i| json!({ "id": format!("lone{i}"), "data": { "label": format!("lone {i}") } })));
    let doc = json!({ "version": 1, "state": { "picked": [], "near": true },
        "root": { "type": "ui-flow", "attrs": { "id": "f" },
            "props": { "nodes": nodes, "edges": [
                    { "id": "ab", "source": "a", "target": "b" }, { "id": "bc", "source": "b", "target": "c" },
                    { "id": "cc", "source": "c", "target": "c", "type": "floating", "label": "parent" } ],
                "layout": "layered", "filter": "{{ picked }}", "filterNeighbors": "{{ near }}", "height": 600 } } });
    let driver = r##"
        const f = "f";
        const shown = () => [...flow(f).querySelectorAll("[data-flow-nodes] > [data-flow-node]")].filter((n) => n.style.display !== "none").map((n) => n.getAttribute("data-flow-node")).sort().join(",");
        // Unconnected nodes are packed into rows, not one long column.
        const lone = [1, 2, 3, 4, 5].map((i) => at(node(f, "lone" + i)));
        log("packed", new Set(lone.map(([x]) => x)).size > 1, new Set(lone.map(([, y]) => y)).size < 5);
        // A floating self-edge is a loop, with its label.
        const d = edge(f, "cc").querySelector("[data-flow-path]").getAttribute("d");
        log("selfLoop", /^M[-\d.]+,[-\d.]+ C/.test(d), !edge(f, "cc").hasAttribute("hidden"), label(f, "cc").textContent);
        // `filter`: the picked node, its neighbours as context, nothing else.
        set("picked", ["a"]);
        await wait(100);
        log("filter", shown(), node(f, "b").hasAttribute("data-neighbor"), node(f, "a").hasAttribute("data-neighbor"), edge(f, "bc").hasAttribute("hidden"));
        set("picked", []);
        await wait(100);
        log("all", shown().split(",").length);
        // Without neighbours, edges to the hidden nodes go too, though they were drawn before.
        set("near", false);
        set("picked", ["a", "c"]);
        await wait(100);
        log("alone", shown(), edge(f, "ab").hasAttribute("hidden"), edge(f, "bc").hasAttribute("hidden"), edge(f, "cc").hasAttribute("hidden"));
    "##;
    let Some(lines) = run("filter", doc, driver) else { return };
    check(&lines, &["packed true true", "selfLoop true true parent", "filter a,b true false true", "all 8", "alone a,c true true false"]);
}

#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn side_form_updates_and_saved_styles() {
    let node = json!({ "type": "ui-flow-node", "props": { "type": "step", "variant": "plain" },
        "attrs": { "data-colour": "{{ node.data.colour }}" },
        "style": { "background": "white", "&[data-colour=rose]": { "background": "rgb(250, 230, 239)" } },
        "children": [{ "type": "text", "props": { "value": "{{ node.data.label }}" } }] });
    let doc = json!({ "version": 1,
        "state": { "picked": null, "label": "", "updates": 0,
            "nodes": [
                { "id": "a", "type": "step", "position": { "x": 0, "y": 0 }, "data": { "label": "A", "keep": 1 },
                  "style": { "background": "rgb(0, 0, 255)" }, "className": "saved" },
                { "id": "b", "type": "step", "position": { "x": 300, "y": 0 }, "data": { "label": "B" } } ] },
        "root": { "type": "ui-flow", "attrs": { "id": "f" },
            "props": { "nodes": "{{ nodes }}", "bindNodes": "nodes", "bindNode": "picked", "nodeStyles": false, "fit": false },
            "on": { "nodeupdate": { "action": "set_state", "key": "updates", "value": "{{ updates + 1 }}" } },
            "children": [node] } });
    let driver = r##"
        const f = "f";
        // `nodeStyles: false`: the saved style and class are left out; the template's apply.
        log("saved", getComputedStyle(node(f, "a")).backgroundColor, node(f, "a").classList.contains("saved"));
        // `bindNode` holds the selected node itself, and follows it.
        click(node(f, "a"));
        log("bound", S().picked?.id, S().picked?.data.label);
        flow(f).dispatchEvent(new CustomEvent("irender:call", { detail: { name: "flow.update", args: { label: "Renamed", colour: "rose" } } }));
        await wait(50);
        const a = S().nodes.find((n) => n.id === "a");
        log("updated", a.data.label, a.data.colour, a.data.keep, S().picked.data.label, S().updates,
            getComputedStyle(node(f, "a")).backgroundColor, node(f, "a").textContent);
        // By id, without a selection.
        flow(f).dispatchEvent(new CustomEvent("irender:call", { detail: { name: "flow.update", args: { id: "b", label: "Bee" } } }));
        log("byId", S().nodes.find((n) => n.id === "b").data.label, S().picked.id);
        click(flow(f).querySelector("[data-flow-pane]"));
        log("cleared", String(S().picked));
    "##;
    let Some(lines) = run("form", doc, driver) else { return };
    check(&lines, &[
        "saved rgb(255, 255, 255) false",
        "bound a A",
        "updated Renamed rose 1 Renamed 1 rgb(250, 230, 239) Renamed",
        "byId Bee a",
        "cleared null",
    ]);
}

#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn shapes_outline_ports_and_floating_edges() {
    let tpl = json!({ "type": "ui-flow-node", "props": { "type": "s", "shape": "{{ node.data.shape }}" },
        "style": { "width": 200, "height": 100 },
        "parts": { "shape": { "style": { "fill": "rgb(1, 2, 3)" } } },
        "children": [
            { "type": "text", "props": { "value": "{{ node.id }}" } },
            { "type": "ui-flow-port", "props": { "id": "in", "type": "target" } },
            { "type": "ui-flow-port", "props": { "id": "up", "type": "target", "side": "left", "offset": "25%" } },
            { "type": "ui-flow-port", "props": { "id": "out", "type": "source" } } ] });
    let doc = json!({ "version": 1,
        "state": { "nodes": [
                { "id": "d", "type": "s", "position": { "x": 0, "y": 0 }, "data": { "shape": "diamond" } },
                { "id": "c", "type": "s", "position": { "x": 400, "y": 300 }, "data": { "shape": "circle" } } ],
            "edges": [{ "id": "dc", "source": "d", "target": "c", "type": "floating" }] },
        "root": { "type": "ui-flow", "attrs": { "id": "f" },
            "props": { "nodes": "{{ nodes }}", "edges": "{{ edges }}", "bindNodes": "nodes", "fit": false, "minimap": true,
                       "viewport": { "x": 0, "y": 0, "zoom": 1 } },
            "children": [tpl, { "type": "ui-flow-edge", "props": { "floating": true, "path": "straight" } }] } });
    let driver = r##"
        const f = "f";
        const box = (id) => node(f, id).getBoundingClientRect();
        const portAt = (id, pid) => { const p = node(f, id).querySelector(`[data-flow-port="${pid}"]`).getBoundingClientRect(), b = box(id);
          return [Math.round(p.left + p.width / 2 - b.left), Math.round(p.top + p.height / 2 - b.top)]; };
        const svg = node(f, "d").querySelector("[data-flow-shape]");
        log("outline", svg.getAttribute("viewBox"), /^M100,0 L200,50 L100,100 L0,50 Z$/.test(svg.firstElementChild.getAttribute("d")),
            getComputedStyle(svg.firstElementChild).fill);
        // Ports on a diamond: the tips, and a quarter of the way down the left edges.
        log("ports", portAt("d", "in").join(","), portAt("d", "out").join(","), portAt("d", "up").join(","));
        // A floating edge meets the circle's outline, not its box.
        const d = edge(f, "dc").querySelector("[data-flow-path]").getAttribute("d").match(/[-\d.]+/g).map(Number);
        const [ex, ey] = d.slice(-2), cx = 400 + 100, cy = 300 + 50;
        log("circle", Math.abs(Math.hypot(ex - cx, ey - cy) - 50) < 1.5);
        // From the diamond's outline too: |x−100|/100 + |y−50|/50 = 1.
        const [sx, sy] = d.slice(0, 2);
        log("diamond", Math.abs(Math.abs(sx - 100) / 100 + Math.abs(sy - 50) / 50 - 1) < 0.02);
        // The shape can change with the data.
        set("nodes", S().nodes.map((n) => (n.id === "d" ? { ...n, data: { shape: "ellipse" } } : n)));
        await wait(100);
        log("changed", node(f, "d").getAttribute("data-shape"), /a100,50/.test(node(f, "d").querySelector("[data-flow-shape] path").getAttribute("d")));
        // Selected: the outline shows it, not a box around the node.
        click(node(f, "c"));
        log("selected", getComputedStyle(node(f, "c")).outlineStyle, getComputedStyle(node(f, "c").querySelector("[data-flow-shape] path")).strokeWidth);
        log("minimap", flow(f).querySelectorAll("[data-flow-minimap] path[transform]").length);
    "##;
    let Some(lines) = run("shapes", doc, driver) else { return };
    check(&lines, &[
        "outline 0 0 200 100 true rgb(1, 2, 3)",
        "ports 0,50 200,50 50,25",
        "circle true",
        "diamond true",
        "changed ellipse true",
        "selected none 2px",
        "minimap 2",
    ]);
}

/// Two labels that would land on the same spot: the second moves along its own edge,
/// so they don't overlap, and it stays on its edge.
#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn edge_labels_keep_clear_of_each_other() {
    let doc = json!({ "version": 1, "root": { "type": "stack", "children": [
        { "type": "ui-flow", "attrs": { "id": "a" },
          "props": { "fit": false, "viewport": { "x": 0, "y": 0, "zoom": 1 }, "controls": false, "background": "none",
            "nodes": [
                { "id": "1", "position": { "x": 0, "y": 0 }, "data": { "label": "One" } },
                { "id": "2", "position": { "x": 600, "y": 0 }, "data": { "label": "Two" } } ],
            "edges": [
                { "id": "p", "source": "1", "target": "2", "label": "first label" },
                { "id": "q", "source": "1", "target": "2", "label": "second label" } ] } } ] } });
    let driver = r##"
        const f = "a";
        const [p, q] = [label(f, "p"), label(f, "q")].map((l) => l.getBoundingClientRect());
        log("apart", p.right <= q.left || q.right <= p.left || p.bottom <= q.top || q.bottom <= p.top);
        // The first keeps its edge's middle; the second's centre is on its edge.
        const path = edge(f, "q").querySelector("path"), box = edge(f, "q").getBoundingClientRect();
        const cx = (q.left + q.right) / 2 - box.left, cy = (q.top + q.bottom) / 2 - box.top;
        const len = path.getTotalLength();
        let d = Infinity;
        for (let i = 0; i <= 200; i++) { const pt = path.getPointAtLength((len * i) / 200); d = Math.min(d, Math.hypot(pt.x - cx, pt.y - cy)); }
        log("onEdge", d < 3);
        const mid = edge(f, "p").querySelector("path").getPointAtLength(edge(f, "p").querySelector("path").getTotalLength() / 2);
        log("firstMid", Math.abs((p.left + p.right) / 2 - box.left - mid.x) < 3);
    "##;
    let Some(lines) = run("labels", doc, driver) else { return };
    check(&lines, &["apart true", "onEdge true", "firstMid true"]);
}

/// `layout: layered` keeps a lane for an edge that skips ranks: it runs through a
/// stand-in in each rank it skips, clear of the nodes there, until an end is dragged;
/// and `idPattern` names new nodes.
#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn layered_lanes_for_long_edges_and_id_patterns() {
    let step = json!({ "type": "ui-flow-node", "props": { "type": "step" }, "children": [
        { "type": "text", "props": { "value": "{{ node.data.label }}" } },
        { "type": "ui-flow-port", "props": { "type": "target" } },
        { "type": "ui-flow-port", "props": { "type": "source" } } ] });
    let n = |id: &str| json!({ "id": id, "type": "step", "data": { "label": id.to_uppercase() } });
    let doc = json!({ "version": 1,
        "state": { "nodes": [n("a"), n("b"), n("c"), n("d")],
            "edges": [ { "id": "ab", "source": "a", "target": "b" }, { "id": "bc", "source": "b", "target": "c" }, { "id": "cd", "source": "c", "target": "d" }, { "id": "ad", "source": "a", "target": "d", "type": "smoothstep" } ] },
        "root": { "type": "ui-flow", "attrs": { "id": "f" },
            "props": { "nodes": "{{ nodes }}", "edges": "{{ edges }}", "layout": "layered", "direction": "TB", "editable": true, "draggable": true,
                       "bindNodes": "nodes", "bindEdges": "edges", "idPattern": "{type}-{uuid}", "height": 700 },
            "children": [step] } });
    let driver = r##"
        const f = "f", fl = flow(f);
        // A → D skips B's and C's ranks: its path goes round them, not through them.
        const path = edge(f, "ad").querySelector("path"), len = path.getTotalLength(), m = path.getScreenCTM();
        const pts = Array.from({ length: 40 }, (_, i) => { const p = path.getPointAtLength((len * (i + 1)) / 41); return { x: p.x * m.a + p.y * m.c + m.e, y: p.x * m.b + p.y * m.d + m.f }; });
        const inside = (id) => { const r = node(f, id).getBoundingClientRect(); return pts.some((p) => p.x > r.left && p.x < r.right && p.y > r.top && p.y < r.bottom); };
        log("lane", inside("b"), inside("c"), (path.getAttribute("d").match(/[LQ]/g) || []).length > 2);
        // The short edges are as before: one curve.
        log("short", (edge(f, "ab").querySelector("path").getAttribute("d").match(/C/g) || []).length);
        // D dragged: the lane is let go, A → D routed on its own again.
        const turns = () => (edge(f, "ad").querySelector("path").getAttribute("d").match(/[LQ]/g) || []).length, was = turns();
        const d = node(f, "d"), r = d.getBoundingClientRect();
        pointer(d, "pointerdown", r.left + 10, r.top + 10);
        for (const k of [5, 20, 40]) pointer(fl, "pointermove", r.left + 10 + k, r.top + 10);
        pointer(fl, "pointerup", r.left + 50, r.top + 10); await wait(50);
        log("dragged", turns() < was);
        // A copy of A, pasted: its id by the pattern.
        click(node(f, "a")); await wait(10); fl.focus();
        fl.dispatchEvent(new KeyboardEvent("keydown", { key: "c", metaKey: true, bubbles: true }));
        fl.dispatchEvent(new KeyboardEvent("keydown", { key: "v", metaKey: true, bubbles: true })); await wait(50);
        log("id", /^step-[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(S().nodes.at(-1).id), S().nodes.length);
    "##;
    let Some(lines) = run("lanes", doc, driver) else { return };
    check(&lines, &["lane false false true", "short 1", "dragged true", "id true 5"]);
}

/// An edge's end dragged to another port moves it there (not to one the rules refuse),
/// a node with `extent: parent` stays inside its container, pasted copies get new ids in
/// their `data` too, and without the script, edges are straight lines between the nodes.
#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn reconnecting_extent_and_pasted_ids() {
    let step = json!({ "type": "ui-flow-node", "props": { "type": "step" }, "children": [
        { "type": "text", "props": { "value": "{{ node.data.label }}" } },
        { "type": "ui-flow-port", "props": { "type": "target" } },
        { "type": "ui-flow-port", "props": { "type": "source" } } ] });
    let group = json!({ "type": "ui-flow-node", "props": { "type": "group", "container": true, "variant": "plain" }, "style": { "border": "1px dashed #999" } });
    let doc = json!({ "version": 1,
        "state": {
            "moves": 0,
            "nodes": [
                { "id": "a", "type": "step", "position": { "x": 0, "y": 0 }, "data": { "label": "A", "next": "b" } },
                { "id": "b", "type": "step", "position": { "x": 260, "y": 0 }, "data": { "label": "B" } },
                { "id": "c", "type": "step", "position": { "x": 260, "y": 160 }, "data": { "label": "C" } },
                { "id": "g", "type": "group", "position": { "x": 0, "y": 300 }, "width": 300, "height": 160 },
                { "id": "k", "type": "step", "parentId": "g", "extent": "parent", "position": { "x": 20, "y": 20 }, "data": { "label": "Kept" } } ],
            "edges": [ { "id": "ab", "source": "a", "target": "b", "label": "go" } ] },
        "root": { "type": "ui-flow", "attrs": { "id": "f" },
            "props": { "nodes": "{{ nodes }}", "edges": "{{ edges }}", "editable": true, "fit": false, "viewport": { "x": 20, "y": 20, "zoom": 1 }, "height": 600,
                       "bindNodes": "nodes", "bindEdges": "edges", "connect": { "unique": true } },
            "on": { "reconnect": { "action": "set_state", "key": "moves", "value": "{{ moves + 1 }}" } },
            "children": [step, group] } });
    let driver = r##"
        const f = "f", fl = flow(f);
        const port = (id, type) => node(f, id).querySelector(`[data-flow-port][data-port-type="${type}"]`);
        const centre = (el) => { const r = el.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; };
        const drag = (from, [x, y]) => {
          const [x0, y0] = centre(from);
          from.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, pointerId: 1, pointerType: "mouse", button: 0, clientX: x0, clientY: y0 }));
          for (const k of [0.3, 0.7, 1]) fl.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, pointerId: 1, pointerType: "mouse", clientX: x0 + (x - x0) * k, clientY: y0 + (y - y0) * k }));
          fl.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, pointerId: 1, pointerType: "mouse", button: 0, clientX: x, clientY: y }));
        };
        // No ends until the edge is picked; then one at each end.
        log("ends", edge(f, "ab").querySelectorAll("[data-flow-end]").length);
        click(edge(f, "ab").querySelector("[data-flow-hit]"));
        await wait(30);
        log("picked", edge(f, "ab").querySelectorAll("[data-flow-end]").length);
        // Its target end dragged to C: the edge goes A → C, keeping its id and label.
        drag(edge(f, "ab").querySelector('[data-flow-end="target"]'), centre(port("c", "target")));
        await wait(30);
        log("moved", JSON.stringify(S().edges), S().moves);
        // Its source end dragged onto C, its own target: no edges from a node to itself, so it stays.
        click(edge(f, "ab").querySelector("[data-flow-hit]")); await wait(30);
        drag(edge(f, "ab").querySelector('[data-flow-end="source"]'), centre(node(f, "c")));
        await wait(30);
        log("refused", S().edges[0].source, S().edges[0].target, S().moves);
        // …and dropped on the empty canvas: it stays too.
        drag(edge(f, "ab").querySelector('[data-flow-end="source"]'), [700, 560]);
        await wait(30);
        log("dropped", S().edges[0].source, S().edges.length);
        // Then from B's source: B → C.
        drag(edge(f, "ab").querySelector('[data-flow-end="source"]'), centre(port("b", "source")));
        await wait(30);
        log("source", S().edges[0].source, S().edges[0].target, S().moves);
        // Kept inside its container, dragged far out of it.
        const k = node(f, "k"), [kx, ky] = centre(k);
        k.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, pointerId: 2, pointerType: "mouse", button: 0, clientX: kx, clientY: ky }));
        for (const d of [20, 200, 900]) fl.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, pointerId: 2, pointerType: "mouse", clientX: kx + d, clientY: ky + d }));
        fl.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, pointerId: 2, pointerType: "mouse", button: 0, clientX: kx + 900, clientY: ky + 900 }));
        await wait(30);
        const kept = S().nodes.find((n) => n.id === "k"), kr = k.getBoundingClientRect(), gr = node(f, "g").getBoundingClientRect();
        log("kept", kept.parentId, kept.position.x === Math.round(300 - kr.width), kept.position.y === Math.round(160 - kr.height), kr.right <= gr.right + 1 && kr.bottom <= gr.bottom + 1);
        // With the keys too: left a long way, to its parent's left side.
        k.focus(); for (let i = 0; i < 40; i++) k.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", shiftKey: true, bubbles: true }));
        await wait(400);
        log("keys", S().nodes.find((n) => n.id === "k").position.x);
        // Copied and pasted, A and B: the copy of A names the copy of B in its data.
        click(node(f, "a")); await wait(10);
        node(f, "b").dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, pointerId: 3, pointerType: "mouse", button: 0, shiftKey: true, clientX: 0, clientY: 0 }));
        node(f, "b").dispatchEvent(new PointerEvent("pointerup", { bubbles: true, pointerId: 3, pointerType: "mouse", button: 0, shiftKey: true, clientX: 0, clientY: 0 }));
        await wait(10);
        fl.focus();
        fl.dispatchEvent(new KeyboardEvent("keydown", { key: "c", metaKey: true, bubbles: true }));
        fl.dispatchEvent(new KeyboardEvent("keydown", { key: "v", metaKey: true, bubbles: true }));
        await wait(50);
        const copies = S().nodes.slice(5);
        log("pasted", copies.map((n) => n.id + ":" + (n.data.next ?? "-")).join(" "));
    "##;
    let Some(lines) = run("reconnect", doc.clone(), driver) else { return };
    check(
        &lines,
        &[
            "ends 0",
            "picked 2",
            r#"moved [{"id":"ab","source":"a","target":"c","label":"go"}] 1"#,
            "refused a c 1",
            "dropped a 1",
            "source b c 2",
            "kept g true true true",
            "keys 0",
            "pasted a_1:b_1 b_1:-",
        ],
    );
}

/// A `call` with a kit's name (`flow.select`) goes to the flow as `irender:kit-call`; the
/// host's `irender:call` listener hears only its own calls.
#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn kit_calls_skip_the_host() {
    let doc = json!({ "version": 1, "state": { "sel": null }, "root": { "type": "stack", "children": [
        { "type": "ui-flow", "attrs": { "id": "a" },
          "props": { "fit": false, "bind": "sel", "controls": false, "background": "none",
            "nodes": [{ "id": "1", "position": { "x": 0, "y": 0 }, "data": { "label": "One" } },
                      { "id": "2", "position": { "x": 300, "y": 0 }, "data": { "label": "Two" } }], "edges": [] } },
        { "type": "button", "attrs": { "id": "pick" }, "props": { "label": "Pick" },
          "on": { "click": [{ "action": "call", "name": "flow.select", "args": { "id": "2" } }, { "action": "call", "name": "save", "args": {} }] } } ] } });
    let driver = r##"
        const heard = [];
        document.addEventListener("irender:call", (e) => heard.push(e.detail.name));
        document.getElementById("pick").click();
        await wait(50);
        log("selected", S().sel);
        log("host", heard.join(","));
    "##;
    let Some(lines) = run("kit-calls", doc, driver) else { return };
    check(&lines, &["selected 2", "host save"]);
}

#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn drag_feedback_refused_drops_and_targets_outside() {
    let doc = json!({ "version": 1,
        "state": {
            "units": [
                { "id": "u1", "position": { "x": 0, "y": 0 }, "data": { "label": "One" } },
                { "id": "u2", "position": { "x": 120, "y": 0 }, "data": { "label": "Two" } } ],
            "drag": null, "ok": true, "hist": null, "vp": null,
            "starts": 0, "frames": 0, "end": "", "outs": "", "holds": "", "moves": 0 },
        "root": { "type": "stack", "children": [
            { "type": "ui-flow", "attrs": { "id": "d", "style": "width: 600px" },
              "props": { "nodes": "{{ units }}", "bindNodes": "units", "draggable": true, "fit": false,
                         "viewport": { "x": 100, "y": 100, "zoom": 1 }, "controls": false, "background": "none", "height": 400,
                         "snapGrid": [40, 40], "bindDrag": "drag", "dropAllowed": "{{ ok }}", "bindHistory": "hist", "bindViewport": "vp" },
              "on": {
                  "nodedragstart": { "action": "set_state", "key": "starts", "value": "{{ starts + 1 }}" },
                  "nodedrag": [
                      { "action": "set_state", "key": "frames", "value": "{{ frames + 1 }}" },
                      { "action": "set_state", "key": "ok", "value": "{{ $event.position.x < 200 }}" } ],
                  "nodedragend": { "action": "set_state", "key": "end", "value": "{{ $event.id + ':' + $event.dropped + ':' + $event.cancelled }}" },
                  "nodedropout": { "action": "set_state", "key": "outs", "value": "{{ outs + $event.id + '>' + $event.target + ' ' }}" },
                  "nodehold": { "action": "set_state", "key": "holds", "value": "{{ holds + $event.target + ' ' }}" },
                  "nodemove": { "action": "set_state", "key": "moves", "value": "{{ moves + 1 }}" } } },
            { "type": "element", "attrs": { "id": "s2", "data-flow-drop": "s2", "data-flow-hold": "200", "style": "width: 300px; height: 80px" } } ] } });
    let driver = r##"
        const f = "d", fl = flow(f), target = document.getElementById("s2");
        const pos = (id) => S().units.find((u) => u.id === id)?.position;
        const frame = () => wait(80);
        const drag = async (id, moves, end = "pointerup") => {
          const n = node(f, id), r = n.getBoundingClientRect(), x0 = r.left + 5, y0 = r.top + 5;
          pointer(n, "pointerdown", x0, y0);
          for (const [dx, dy] of moves) { pointer(n, "pointermove", x0 + dx, y0 + dy); await frame(); }
          return { n, x0, y0, end: (dx, dy) => pointer(n, end, x0 + dx, y0 + dy) };
        };

        // Snapped while it moves, the drag in state, and let go it lands.
        let d = await drag("u1", [[10, 10], [45, 33]]);
        log("during", S().drag?.id, JSON.stringify(S().drag?.position), d.n.hasAttribute("data-dragging"), fl.hasAttribute("data-node-dragging"), at(d.n).join(","));
        d.end(45, 33);
        log("landed", JSON.stringify(pos("u1")), String(S().drag), d.n.hasAttribute("data-dragging"), fl.hasAttribute("data-node-dragging"), S().hist.undo, S().moves, S().starts, S().frames > 0);

        // Past x 200 the page says no: refused while there, and back when let go, with no undo step.
        d = await drag("u1", [[100, 0], [260, 0]]);
        log("refusing", S().ok, d.n.hasAttribute("data-drop-refused"));
        d.end(260, 0);
        log("refused", JSON.stringify(pos("u1")), at(d.n).join(","), S().hist.undo, S().moves, d.n.hasAttribute("data-drop-refused"));

        // Escape takes a drag back.
        set("ok", true);
        d = await drag("u1", [[80, 80]]);
        document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
        d.end(80, 80);
        log("escaped", JSON.stringify(pos("u1")), at(d.n).join(","), String(S().drag), S().end);

        // Onto a drop target outside the flow: marked, held, and let go there, the page is told.
        const t = target.getBoundingClientRect();
        let n = node(f, "u2"), r = n.getBoundingClientRect();
        d = await drag("u2", [[20, 20], [t.left + 50 - r.left - 5, t.top + 20 - r.top - 5]]);
        log("over", target.hasAttribute("data-drag-over"), S().drag?.target);
        await wait(300);
        log("held", S().holds.trim());
        // The page shows other nodes under the drag; the same node carries on.
        set("units", [{ id: "u2", position: { x: 0, y: 160 }, data: {} }, { id: "u3", position: { x: 200, y: 160 }, data: {} }]);
        await frame();
        log("swapped", !!node(f, "u1") && node(f, "u1").style.display !== "none", node(f, "u2").hasAttribute("data-dragging"), S().drag?.id);
        d.end(t.left + 50 - r.left - 5, t.top + 20 - r.top - 5);
        log("out", S().outs.trim(), target.hasAttribute("data-drag-over"), JSON.stringify(pos("u2")), S().end, S().hist.undo);

        // Near the edge the view pans while dragging.
        const fr = fl.getBoundingClientRect();
        n = node(f, "u3"); r = n.getBoundingClientRect();
        d = await drag("u3", [[10, 0], [fr.right - 8 - r.left - 5, 0]]);
        await wait(400);
        const far = S().drag.position.x;
        d.end(fr.right - 8 - r.left - 5, 0);
        await wait(200);
        log("panned", S().vp.x < 80, far > fr.right - fr.left - 100, far % 40 === 0);

        // The keys move a cell at a time.
        node(f, "u2").focus();
        node(f, "u2").dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
        await wait(400);
        log("keys", JSON.stringify(pos("u2")));
    "##;
    let Some(lines) = run("dragfeedback", doc, driver) else { return };
    check(
        &lines,
        &[
            "during u1 {\"x\":40,\"y\":40} true true 40,40",
            "landed {\"x\":40,\"y\":40} null false false 1 1 1 true",
            "refusing false true",
            "refused {\"x\":40,\"y\":40} 40,40 1 1 false",
            "escaped {\"x\":40,\"y\":40} 40,40 null u1:false:true",
            "over true s2",
            "held s2",
            "swapped false true u2",
            "out u2>s2 false {\"x\":0,\"y\":160} u2:false:false 1",
            "panned true true true",
            "keys {\"x\":40,\"y\":160}",
        ],
    );
}

#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn nodes_that_neither_drag_nor_select() {
    let doc = json!({ "version": 1,
        "state": { "ns": [
            { "id": "zone", "position": { "x": 0, "y": 0 }, "draggable": false, "selectable": false, "data": { "label": "Zone" }, "style": { "width": 300, "height": 200 } },
            { "id": "u", "position": { "x": 400, "y": 0 }, "draggable": false, "data": { "label": "Fixed" } } ],
            "sel": null, "vp": null },
        "root": { "type": "ui-flow", "attrs": { "id": "z" },
            "props": { "nodes": "{{ ns }}", "bindNodes": "ns", "bind": "sel", "draggable": true, "fit": false, "viewport": { "x": 0, "y": 0, "zoom": 1 },
                       "controls": false, "background": "none", "height": 300, "bindViewport": "vp" } } });
    let driver = r##"
        const f = "z", zone = node(f, "zone"), u = node(f, "u");
        log("flags", zone.hasAttribute("data-draggable"), zone.hasAttribute("data-selectable"), zone.tabIndex, u.hasAttribute("data-draggable"), u.hasAttribute("data-selectable"));
        click(zone);
        log("zoneClick", String(S().sel));
        click(u);
        log("fixedClick", S().sel);
        // Dragging either pans the view; neither moves.
        const r = zone.getBoundingClientRect();
        pointer(zone, "pointerdown", r.left + 20, r.top + 20);
        pointer(zone, "pointermove", r.left + 40, r.top + 20);
        pointer(zone, "pointermove", r.left + 80, r.top + 50);
        pointer(zone, "pointerup", r.left + 80, r.top + 50);
        await wait(250);
        log("panned", S().vp?.x > 0, JSON.stringify(S().ns[0].position), at(zone).join(","));
        node(f, "u").focus();
        node(f, "u").dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
        await wait(400);
        log("keys", JSON.stringify(S().ns[1].position));
    "##;
    let Some(lines) = run("fixednodes", doc, driver) else { return };
    check(&lines, &["flags false false -1 false true", "zoneClick null", "fixedClick u", "panned true {\"x\":0,\"y\":0} 0,0", "keys {\"x\":400,\"y\":0}"]);
}

/// Block yard-01 end to end: a move and its Undo, a refused drop, holding a unit over
/// another section to carry it there, and letting go on one to send it.
#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn yard_block_places_carries_and_sends_units() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/blocks/yard-01.yaml")).unwrap();
    let doc = serde_json::to_value(irender_core::parse(&src, Format::Yaml).unwrap()).unwrap();
    let driver = r##"
        const fl = flow("yard"), n = (id) => node("yard", id);
        const bar = () => fl.parentElement.querySelector("p")?.textContent;
        const zone = () => n("zone-" + S().section).getBoundingClientRect();
        const k = () => zone().width / (S().sections.find((s) => s.id === S().section).cols * 40);
        const cell = (cx, cy) => [zone().left + (cx * 40 + 20) * k(), zone().top + (cy * 40 + 20) * k()];
        const pos = (sec, id) => JSON.stringify(S().yard[sec].find((x) => x.id === id)?.position ?? null);
        const card = (id) => document.querySelector(`[data-flow-drop="${id}"]`);
        const drag = async (id, to) => {
          const r = n(id).getBoundingClientRect(), x0 = r.left + r.width / 2, y0 = r.top + r.height / 2;
          pointer(n(id), "pointerdown", x0, y0);
          pointer(n(id), "pointermove", x0 + 6, y0 + 6); await wait(80);
          pointer(n(id), "pointermove", to[0], to[1]); await wait(80);
          return { end: (p) => pointer(n(id), "pointerup", p[0], p[1]), move: async (p) => { pointer(n(id), "pointermove", p[0], p[1]); await wait(80); } };
        };
        // A run that stopped half way may have left another section remembered.
        if (S().section !== "A") { set("section", "A"); await wait(100); }
        log("start", S().section, S().nodes.length);
        let d = await drag("U-101", cell(2, 1));
        log("during", bar(), S().fits);
        d.end(cell(2, 1)); await wait(100);
        log("moved", pos("A", "U-101"), document.querySelectorAll("[role=status] [data-action]").length);
        document.querySelector("[role=status] [data-action]").click(); await wait(100);
        log("undone", pos("A", "U-101"));
        d = await drag("U-102", cell(3, 1));
        log("refusing", bar(), n("U-102").hasAttribute("data-drop-refused"));
        d.end(cell(3, 1)); await wait(100);
        log("refused", pos("A", "U-102"));
        let cr = card("B").getBoundingClientRect();
        d = await drag("U-104", [cr.left + 30, cr.top + 20]);
        log("over", card("B").hasAttribute("data-drag-over"), bar());
        await wait(900);
        log("held", S().section, location.hash, n("U-104").hasAttribute("data-dragging"));
        await d.move(cell(1, 4));
        log("inB", bar());
        d.end(cell(1, 4)); await wait(100);
        log("placed", pos("B", "U-104"), pos("A", "U-104"), localStorage.getItem("irender:state:section"));
        cr = card("C").getBoundingClientRect();
        d = await drag("U-201", [cr.left + 30, cr.top + 20]);
        d.end([cr.left + 30, cr.top + 20]); await wait(100);
        log("sent", pos("C", "U-201"), pos("B", "U-201"), S().section);
        card("A").click(); await wait(100);
        log("clicked", S().section, JSON.stringify(location.hash));
        localStorage.removeItem("irender:state:section");
    "##;
    let Some(lines) = run("yard", doc, driver) else { return };
    check(
        &lines,
        &[
            "start A 6",
            "during Drop at A · 3 · 2 true",
            "moved {\"x\":80,\"y\":40} 1",
            "undone {\"x\":0,\"y\":0}",
            "refusing Won’t fit here true",
            "refused {\"x\":40,\"y\":0}",
            "over true Let go to send it to Section B, or hold to open it",
            "held B #section=B true",
            "inB Drop at B · 2 · 5",
            "placed {\"x\":40,\"y\":160} null \"B\"",
            "sent {\"x\":40,\"y\":200} null B",
            "clicked A \"\"",
        ],
    );
}

/// A flow without `bindNodes` writes nothing when a node lands, but the node still stops
/// looking dragged.
#[test]
#[ignore = "needs Chrome; run with --ignored"]
fn a_drop_without_bind_nodes_clears_the_drag() {
    let doc = json!({ "version": 1,
        "root": { "type": "ui-flow", "attrs": { "id": "p" },
            "props": { "nodes": [ { "id": "a", "position": { "x": 100, "y": 100 }, "data": { "label": "A" } } ],
                       "draggable": true, "fit": false, "viewport": { "x": 0, "y": 0, "zoom": 1 }, "controls": false, "background": "none" } } });
    let driver = r##"
        const n = node("p", "a"), r = n.getBoundingClientRect();
        pointer(n, "pointerdown", r.left + 5, r.top + 5);
        pointer(n, "pointermove", r.left + 30, r.top + 25);
        pointer(n, "pointermove", r.left + 60, r.top + 45);
        log("dragging", n.hasAttribute("data-dragging"), Number(n.style.zIndex) >= 1000);
        pointer(n, "pointerup", r.left + 60, r.top + 45);
        log("dropped", n.hasAttribute("data-dragging"), Number(n.style.zIndex) < 1000, flow("p").hasAttribute("data-node-dragging"), at(n)[0] > 100);
    "##;
    let Some(lines) = run("nobind", doc, driver) else { return };
    check(&lines, &["dragging true true", "dropped false true false true"]);
}
