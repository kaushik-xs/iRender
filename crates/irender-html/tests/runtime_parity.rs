//! The browser runtime re-implements the expression evaluator. This test runs the
//! same expressions through both and requires identical results. Needs `node` on
//! PATH; skipped (with a message) otherwise.

use irender_core::{Template, expr};
use serde_json::{Value as Json, json};
use std::process::Command;

/// (template, state, server data). Paths into `data` are folded into literals before
/// the browser sees them, exactly as the renderer does.
fn cases() -> Vec<(&'static str, Json, Json)> {
    let state = json!({
        "n": 3, "neg": -2, "f": 0.1, "s": "abc", "empty": "", "t": true, "no": false, "nil": null,
        "list": [1, "two", { "three": 3 }], "obj": { "a": { "b": [10, 20] }, "k-ey": "dash" }, "emoji": "a😀",
        "num_str": " 42 ", "big": 9007199254740991_i64, "ws": "\u{feff}\u{85}x\u{3000}\n", "day": "2026-03-04",
        "when": "2026-03-04T09:05:07.123+05:30", "ms": 1_772_615_107_000_i64, "huge": 1e20, "key": "a", "i": 1, "names": { "region": "Region", "a": { "short": "A" } },
        "runs": [
            { "id": 1, "status": "running", "cost": 2.5, "port": { "code": "SOH" }, "tags": ["a", "b"], "name": "Zed" },
            { "id": 2, "status": "done", "cost": "4", "port": { "code": "SLL" }, "tags": [], "name": "alpha" },
            { "id": 3, "status": "running", "cost": null, "port": { "code": "SOH" }, "tags": ["b"], "name": "Émile" },
            { "id": 4, "status": "failed", "cost": "x", "port": null, "name": "beta" }
        ],
        "mixed": [3, "b", null, [1], true, "a", 1.5, { "x": 1 }, "😀", "\u{ffff}", -0.0, 0, "10", "9"],
        "dupes": [1, 1.0, "1", null, null, true, [1], [1], { "a": 1 }, { "a": 1 }, "x", "x"],
        "nested": [[1, 2], 3, [[4]], []],
        "json_text": "{\"a\": [1, 2.5, \"x\"], \"b\": null}"
    });
    let data = json!({ "price": 1499, "name": "Mug", "rows": [{ "id": 7 }], "dim": "region" });
    let exprs = [
        // literals & paths
        "{{ 1 }}", "{{ -1.5 }}", "{{ 'x' }}", "{{ \"y\" }}", "{{ true }}", "{{ null }}",
        "{{ n }}", "{{ missing }}", "{{ missing.deep.path }}", "{{ list[1] }}", "{{ list.2.three }}",
        "{{ list.length }}", "{{ s.length }}", "{{ emoji.length }}", "{{ obj.a.b[1] }}", "{{ obj['k-ey'] }}",
        "{{ list }}", "{{ obj }}", "{{ list.9 }}", "{{ n.length }}", "{{ s.foo }}",
        // arithmetic & coercion
        "{{ n + 1 }}", "{{ n - 10 }}", "{{ n * f }}", "{{ f + 0.2 }}", "{{ n / 0 }}", "{{ -n / 0 }}",
        "{{ 0 / 0 }}", "{{ n % 2 }}", "{{ -7 % 3 }}", "{{ 7.5 % 2 }}", "{{ s * 2 }}", "{{ num_str * 2 }}",
        "{{ empty * 2 }}", "{{ t + t }}", "{{ nil + 1 }}", "{{ list + 1 }}", "{{ -s }}", "{{ -nil }}", "{{ -neg }}",
        "{{ s + n }}", "{{ n + s }}", "{{ s + nil }}", "{{ s + t }}", "{{ s + list }}", "{{ s + obj }}",
        "{{ f * 3 }}", "{{ 1 / 3 }}", "{{ big + 1 }}", "{{ 2.50 }}", "{{ 0.1 * 3 }}",
        // comparison & equality
        "{{ n == 3 }}", "{{ n == '3' }}", "{{ n != 3.0 }}", "{{ nil == missing }}", "{{ list == list }}",
        "{{ obj == obj }}", "{{ s < 'abd' }}", "{{ s > 'ab' }}", "{{ '10' < '9' }}", "{{ '10' < 9 }}",
        "{{ s < 1 }}", "{{ s >= 1 }}", "{{ nil < 1 }}", "{{ t > no }}", "{{ n <= 3 && n >= 3 }}",
        // logic
        "{{ !n }}", "{{ !empty }}", "{{ !list }}", "{{ !!s }}", "{{ empty || 'fallback' }}", "{{ s && n }}",
        "{{ no && missing.x }}", "{{ 0 || nil }}", "{{ f || 0 }}",
        "{{ n > 2 ? 'big' : 'small' }}", "{{ no ? 1 : nil ? 2 : 3 }}", "{{ (n + 1) * 2 }}", "{{ n + 1 * 2 }}",
        // built-in functions
        "{{ range(n) }}", "{{ range(1, n + 1) }}", "{{ range(s) }}", "{{ range(num_str) }}", "{{ range(-2) }}",
        "{{ range(f) }}", "{{ range(neg, 1) }}", "{{ range(big) }}", "{{ range(nil) }}", "{{ range(n) == range(0, 3) }}",
        "{{ range(0) }}", "{{ range(2.9, 5.1) }}", "x{{ range(2) }}y",
        "{{ includes(list, 1) }}", "{{ includes(list, 'two') }}", "{{ includes(list, obj) }}", "{{ includes(list, 1.0) }}",
        "{{ includes(s, 'a') }}", "{{ includes(nil, 1) }}", "{{ includes(list, list.2) }}", "{{ toggle(list, list.2) }}",
        "{{ toggle(list, 1) }}", "{{ toggle(list, 'x') }}", "{{ toggle(nil, n) }}", "{{ toggle(s, 1) }}",
        "{{ toggle(toggle(list, 'two'), 'two') }}",
        "{{ round(f) }}", "{{ round(2.5) }}", "{{ round(-2.5) }}", "{{ round(f, 1) }}", "{{ round(1234.5678, 2) }}", "{{ round(n / 7, 3) }}",
        "{{ round(s) }}", "{{ round(nil, 2) }}", "{{ round(3.14159, 20) }}", "{{ round(3.7, -1) }}", "{{ round(num_str, 1) }}", "{{ round(0.1 + 0.2, 2) }}",
        "{{ pad(n, 5) }}", "{{ pad(f, 6) }}", "{{ pad(s, 2) }}", "{{ pad('7', 4, 'ab') }}", "{{ pad(emoji, 4, '*') }}", "{{ pad(n, 3, '😀') }}",
        "{{ pad(nil, 3) }}", "{{ pad(n, 1000) }}", "{{ pad(n, neg) }}", "{{ pad(n, 5, nil) }}", "{{ pad(list, 2) }}", "{{ pad(t, 6) }}",
        "{{ upper(s) }}", "{{ upper('straße') }}", "{{ lower('ÀB') }}", "{{ lower('ΟΔΟΣ') }}", "{{ upper(n) }}", "{{ upper(nil) }}",
        "{{ trim(num_str) }}", "{{ trim(ws) }}", "{{ trim(obj) }}",
        "{{ slice(s, 1) }}", "{{ slice(s, -2) }}", "{{ slice(s, 0, -1) }}", "{{ slice(emoji, 1, 2) }}", "{{ slice(s, 2, 1) }}",
        "{{ slice(s, -9, 99) }}", "{{ slice(n * 1000, 0, 2) }}", "{{ slice(s, nil, nil) }}", "{{ slice(s, f) }}",
        "{{ replace('a b c', ' ', '-') }}", "{{ replace('a.b', '.', '$&') }}", "{{ replace(s, '', 'x') }}", "{{ replace('aaa', 'aa', 'b') }}",
        "{{ replace(n * 11, 3, nil) }}",
        "{{ date(day) }}", "{{ date(day, 'DD/MM/YY') }}", "{{ date(day, 'D.M.YYYY') }}", "{{ date(when, 'YYYYMMDD-HHmmss') }}",
        "{{ date('2026-03-04 18:30', 'H:mm') }}", "{{ date(ms, 'YYYY-MM-DD HH:mm:ss') }}", "{{ date(0, 'YYYY') }}", "{{ date(-1, 'HH:mm:ss') }}",
        "{{ date(-1.5, 'ss') }}", "{{ date(day, '[Day] D [of] M [') }}", "{{ date('2024-02-29') }}", "{{ date('2026-02-30') }}",
        "{{ date('2025-13-01') }}", "{{ date(s) }}", "{{ date(nil) }}", "{{ date('2026-3-4') }}", "{{ date(huge) }}",
        "{{ date('2026-03-04T09:05:x') }}", "{{ date('2026-03-04T9:05') }}", "{{ date('0099-01-01', 'YYYY YY') }}", "{{ date(day, nil) }}",
        "{{ date(-62198755200000) }}", "{{ date(253402300800000) }}", "{{ date('2026-03-04T24:00') }}",
        "INV-{{ date(day, 'YYYY') }}-{{ pad(n, 4) }}",
        "{{ join(map(runs, '• {name}: {cost} ({tags})'), ' | ') }}", "{{ map(runs, '{port}') }}", "{{ map(runs, '{ name } {missing}{') }}",
        "{{ map(['a', 'b'], '<{}>') }}", "{{ map(runs, '{tags.0}{port.code}') }}",
        "{{ slug('Acme Retail Pvt. Ltd.') }}", "{{ slug('  --Café Noir--  ') }}", "{{ slug('ಕನ್ನಡ Books') }}", "{{ slug('ŁÓDŹ Straße 9') }}",
        "{{ slug('abc-def-ghi', 4) }}", "{{ slug('abc def', 0) }}", "{{ slug(nil) }}", "{{ slug(42.5) }}", "{{ slug('İstanbul ǅ') }}", "{{ slug('a  b', -1) }}",
        "{{ date(day, 'ddd D MMM YYYY') }}", "{{ date(day, 'dddd, MMMM D') }}", "{{ date('2026-03-04 00:05', 'h:mm a') }}",
        "{{ date('2026-03-04 12:30', 'hh:mm A') }}", "{{ date('2026-03-04 23:59', 'h A') }}", "{{ date('0001-01-01', 'dddd') }}",
        "{{ date('2000-02-29', 'ddd') }}", "{{ date('1969-12-31', 'ddd MMM') }}", "{{ date(when, 'D MMM, h:mm a', '+05:30') }}",
        // list functions
        "{{ map(runs, 'id') }}", "{{ map(runs, 'port.code') }}", "{{ map(runs, '') }}", "{{ map(nil, 'id') }}", "{{ map(list, 'three') }}",
        "{{ filter(runs, 'status', 'running') }}", "{{ map(filter(runs, 'tags.length'), 'id') }}", "{{ count(runs, 'status', 'running') }}",
        "{{ count(runs) }}", "{{ count(nil) }}", "{{ count(runs, 'port') }}", "{{ map(filter(runs, 'status', 'done', '!='), 'id') }}",
        "{{ map(filter(runs, 'cost', 3, '<'), 'id') }}", "{{ map(filter(runs, 'cost', 3, '>='), 'id') }}", "{{ map(filter(runs, 'id', 2, '<='), 'id') }}",
        "{{ map(filter(runs, 'id', 2, '>'), 'id') }}", "{{ map(filter(runs, 'status', ['done', 'failed'], 'in'), 'id') }}",
        "{{ map(filter(runs, 'tags', 'b', 'contains'), 'id') }}", "{{ map(filter(runs, 'name', 'E', 'contains'), 'id') }}",
        "{{ map(filter(runs, 'name', 'x', 'nope'), 'id') }}", "{{ map(filter(mixed, '', 'a', '<'), '') }}", "{{ filter(s, 'x') }}",
        "{{ find(runs, 'id', 3).name }}", "{{ find(runs, 'id', 9) }}", "{{ find(runs, 'port.code', 'SLL').id }}",
        "{{ sum(runs, 'cost') }}", "{{ sum(list) }}", "{{ sum(nil) }}", "{{ sum(range(5)) }}", "{{ min(runs, 'cost') }}", "{{ max(runs, 'id') }}",
        "{{ min(nil) }}", "{{ max(mixed) }}", "{{ min(mixed) }}",
        "{{ sort(mixed) }}", "{{ sort(mixed, '', 'desc') }}", "{{ map(sort(runs, 'name'), 'id') }}", "{{ map(sort(runs, 'cost'), 'id') }}",
        "{{ map(sort(runs, 'status', 'DESC'), 'id') }}", "{{ map(sort(runs, 'port.code'), 'id') }}", "{{ sort(nil) }}",
        "{{ unique(dupes) }}", "{{ unique(runs, 'status') }}", "{{ unique(map(runs, 'port.code')) }}", "{{ unique(mixed) }}",
        "{{ flat(nested) }}", "{{ flat(map(runs, 'tags')) }}", "{{ flat(s) }}",
        "{{ keys(obj) }}", "{{ values(obj.a) }}", "{{ keys(list) }}", "{{ values(nil) }}", "{{ count(keys(names)) }}",
        "{{ join(map(runs, 'name')) }}", "{{ join(range(3), '-') }}", "{{ join(list, ' / ') }}", "{{ join(nil) }}",
        "{{ json(obj) }}", "{{ json(s) }}", "{{ json(nil) }}", "{{ json(list) }}", "{{ json(f) }}",
        "{{ parse(json_text) }}", "{{ parse(json_text).a[1] }}", "{{ parse('nope') }}", "{{ parse(n) }}", "{{ parse('12') }}",
        "{{ parse(json(runs)) == runs }}", "{{ parse('\"x\"') }}",
        "{{ count(runs, 'status', 'running') > 0 ? count(runs, 'status', 'running') + ' running' : '' }}",
        // zones, relative times and differences (named zones are the browser's: see `zones_and_relative_times`)
        "{{ date(when, 'YYYY-MM-DD HH:mm:ss', 'UTC') }}", "{{ date(when, 'HH:mm', '+04:00') }}", "{{ date(when, 'HH:mm', '-0800') }}",
        "{{ date(when, 'HH:mm', '+04') }}", "{{ date(day, 'D HH:mm', '-03:30') }}", "{{ date(ms, 'YYYY-MM-DD HH:mm', 'Z') }}",
        "{{ date('2026-03-04T23:30Z', 'DD HH:mm', '+01:00') }}", "{{ date('2026-03-04T23:30:00.999-02:00', 'DD HH:mm:ss', 'utc') }}",
        "{{ date(when, nil, '+05:30') }}", "{{ date(when, 'HH', '+0:530') }}", "{{ date(when, 'HH', '+15:00') }}", "{{ date(when, 'HH', 'X') }}",
        "{{ date('2026-03-04T09:05+5', 'HH', 'UTC') }}", "{{ date(s, 'HH', 'UTC') }}", "{{ date('0050-06-01T12:00Z', 'YYYY-MM-DD HH', '+02:00') }}",
        "{{ diff(day, '2026-03-11') }}", "{{ diff(day, '2026-03-11', 'weeks') }}", "{{ diff('2026-03-11', day) }}",
        "{{ diff(when, '2026-03-04T09:05:07Z', 'hours') }}", "{{ diff(when, '2026-03-04T09:05:07Z', 'minutes') }}", "{{ diff(ms, ms + 90061000, 'seconds') }}",
        "{{ diff(day, '2026-03-05T12:00', 'days') }}", "{{ diff(day, s) }}", "{{ diff(day, day, 'fortnights') }}",
        "{{ relative(day, day) }}", "{{ relative('2026-03-04T00:00:44Z', day) }}", "{{ relative('2026-03-04T00:00:45Z', day) }}",
        "{{ relative('2026-03-03T23:59:00Z', day) }}", "{{ relative('2026-03-04T00:30:00Z', day) }}", "{{ relative('2026-03-04T05:30:00Z', day) }}",
        "{{ relative('2026-03-03T01:00:00Z', day) }}", "{{ relative('2026-03-02', day) }}", "{{ relative('2026-04-20', day) }}",
        "{{ relative('2025-01-04', day) }}", "{{ relative('2030-03-04', day) }}", "{{ relative(ms, ms - 7200000) }}", "{{ relative(nil, day) }}",
        // computed keys
        "{{ obj[key] }}", "{{ obj[key].b[i] }}", "{{ obj[key]['b'][0] }}", "{{ list[i] }}", "{{ list[i + 1].three }}",
        "{{ names[dim] }}", "{{ names[key].short }}", "{{ names[missing] }}", "{{ list[f] }}", "{{ list[neg] }}",
        "{{ list[nil] }}", "{{ obj[t] }}", "{{ list['len' + 'gth'] }}", "{{ s[key] }}", "{{ rows[n - 3].id }}",
        "{{ names[n > 2 ? 'region' : 'a'] }}", "{{ list[range(3)] }}", "{{ obj[obj] }}",
        // templates (string results)
        "₹{{ price * n }}", "{{ n }}{{ s }}", "{{ name }} × {{ n }} = {{ price * n }}", "{{ nil }}-{{ t }}-{{ list }}",
        "{{ rows[0].id + n }}", "{{ f }}", "{{ neg }}px", "{{ big }}", "plain",
    ];
    exprs.iter().map(|e| (*e, state.clone(), data.clone())).collect()
}

#[test]
fn rust_and_browser_evaluators_agree() {
    let node = std::env::var("NODE").unwrap_or_else(|_| "node".into());
    if Command::new(&node).arg("--version").output().is_err() {
        eprintln!("skipping runtime parity: `{node}` not found (set NODE=/path/to/node)");
        return;
    }

    let mut inputs = Vec::new();
    let mut expected = Vec::new();
    for (src, state, data) in cases() {
        let tpl = Template::parse(src).unwrap_or_else(|e| panic!("{src}: {e}"));
        let is_state = |root: &str| state.get(root).is_some() || data.get(root).is_none();
        let lookup = |p: &[String]| {
            let source = if state.get(&p[0]).is_some() { &state } else { &data };
            expr::lookup(source, p)
        };
        expected.push(tpl.eval(&lookup));
        let js = tpl.fold(&is_state, &lookup).to_js();
        inputs.push(json!({ "template": js, "state": state }));
    }

    let runtime = concat!(env!("CARGO_MANIFEST_DIR"), "/src/runtime.js");
    let script = r#"
        const fs = require("fs");
        globalThis.window = {};
        globalThis.document = { readyState: "complete", querySelectorAll: () => [] };
        eval(fs.readFileSync(process.argv[1], "utf8"));
        const cases = JSON.parse(fs.readFileSync(0, "utf8"));
        process.stdout.write(JSON.stringify(cases.map(c => window.__irender.evaluate(c.template, c.state))));
    "#;
    let mut child = Command::new(&node)
        .args(["-e", script, runtime])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write;
        child.stdin.take().unwrap().write_all(Json::Array(inputs).to_string().as_bytes()).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "node failed:\n{}", String::from_utf8_lossy(&out.stderr));
    let actual: Vec<Json> = serde_json::from_slice(&out.stdout).unwrap();

    let mismatches: Vec<String> = cases()
        .iter()
        .zip(expected.iter().zip(&actual))
        .filter(|(_, (rust, js))| !same(rust, js))
        .map(|((src, ..), (rust, js))| format!("  {src:<40} rust={rust}  js={js}"))
        .collect();
    assert!(mismatches.is_empty(), "evaluators disagree:\n{}", mismatches.join("\n"));
}

/// `now()` and `today()` give the viewer's own time in the browser: run in a zone
/// fourteen hours ahead of UTC, they read as the UTC clock moved on by fourteen hours.
#[test]
fn clock_is_the_viewers() {
    let node = std::env::var("NODE").unwrap_or_else(|_| "node".into());
    if Command::new(&node).arg("--version").output().is_err() {
        eprintln!("skipping clock test: `{node}` not found (set NODE=/path/to/node)");
        return;
    }
    // The UTC time fourteen hours on, through `date` reading milliseconds.
    let ahead = || {
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64 + 14 * 3_600_000;
        let t = Template::parse("{{ date(ms, 'YYYY-MM-DD[T]HH:mm') }}").unwrap();
        t.eval(&|_| json!(ms)).as_str().unwrap().to_string()
    };
    let template = |src: &str| Template::parse(src).unwrap().fold(&|_| true, &|_| Json::Null).to_js();
    let script = r#"
        const fs = require("fs");
        globalThis.window = {};
        globalThis.document = { readyState: "complete", querySelectorAll: () => [] };
        eval(fs.readFileSync(process.argv[1], "utf8"));
        const [now, today, since] = JSON.parse(process.argv[2]);
        const iso = new Date().toISOString().slice(0, 19) + "Z";
        process.stdout.write(JSON.stringify([window.__irender.evaluate(now, {}), window.__irender.evaluate(today, {}), window.__irender.evaluate(since, { iso })]));
    "#;
    let runtime = concat!(env!("CARGO_MANIFEST_DIR"), "/src/runtime.js");
    let before = ahead();
    let out = Command::new(&node)
        .env("TZ", "Etc/GMT-14")
        .args(["-e", script, runtime, &json!([template("{{ now() }}"), template("{{ today() }}"), template("{{ diff(iso, now(), 'minutes') }}")]).to_string()])
        .output()
        .unwrap();
    let after = ahead();
    assert!(out.status.success(), "node failed:\n{}", String::from_utf8_lossy(&out.stderr));
    let got: Vec<Json> = serde_json::from_slice(&out.stdout).unwrap();
    let (now, today) = (got[0].as_str().unwrap(), got[1].as_str().unwrap());
    assert!(now.len() == 25 && now.ends_with("+14:00"), "the viewer's time and its offset: {now}");
    // `now()` is that moment, whatever the zone: no time between it and the UTC time now.
    assert_eq!(got[2], json!(0), "diff(iso, now()) in minutes");
    assert!([&before, &after].iter().any(|t| now.starts_with(t.as_str())), "now {now}, expected {before} or {after}");
    assert!(now.starts_with(today), "today {today}, now {now}");
}

/// Named zones (and `local`) and `relative` from now are worked out by the browser: the
/// server has no zone database or the viewer's clock.
#[test]
fn zones_and_relative_times() {
    let node = std::env::var("NODE").unwrap_or_else(|_| "node".into());
    if Command::new(&node).arg("--version").output().is_err() {
        eprintln!("skipping zone test: `{node}` not found (set NODE=/path/to/node)");
        return;
    }
    let srcs = [
        "{{ date('2026-03-04T09:05:07Z', 'YYYY-MM-DD HH:mm', 'Asia/Muscat') }}",
        "{{ date('2026-07-04T09:05:07Z', 'HH:mm', 'America/New_York') }}",
        "{{ date('2026-01-04T09:05:07Z', 'HH:mm', 'America/New_York') }}",
        "{{ date(1772615107000, 'DD HH:mm', 'Asia/Kolkata') }}",
        "{{ date('2026-03-04T23:30:00Z', 'DD HH:mm', 'local') }}",
        "{{ date('2026-03-04T09:05Z', 'HH:mm', 'Mars/Olympus') }}",
        "{{ relative(now_ms - 3 * 3600000) }}",
        "{{ relative(now_ms + 2 * 86400000 + 60000) }}",
    ];
    for src in &srcs[..6] {
        assert!(Template::parse(src).unwrap().reads_clock(), "{src} is the browser's");
        // The server leaves named zones to the browser.
        assert_eq!(Template::parse(src).unwrap().eval(&|_| Json::Null), Json::Null, "{src}");
    }
    let templates: Vec<Json> = srcs.iter().map(|s| Template::parse(s).unwrap().fold(&|r| r == "now_ms", &|_| Json::Null).to_js()).collect();
    let script = r#"
        const fs = require("fs");
        globalThis.window = {};
        globalThis.document = { readyState: "complete", querySelectorAll: () => [] };
        eval(fs.readFileSync(process.argv[1], "utf8"));
        const ts = JSON.parse(process.argv[2]);
        process.stdout.write(JSON.stringify(ts.map((t) => window.__irender.evaluate(t, { now_ms: Date.now() }))));
    "#;
    let runtime = concat!(env!("CARGO_MANIFEST_DIR"), "/src/runtime.js");
    let out = Command::new(&node).env("TZ", "Etc/GMT-14").args(["-e", script, runtime, &Json::from(templates).to_string()]).output().unwrap();
    assert!(out.status.success(), "node failed:\n{}", String::from_utf8_lossy(&out.stderr));
    let got: Vec<Json> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        got,
        [
            json!("2026-03-04 13:05"),
            json!("05:05"),
            json!("04:05"),
            json!("04 14:35"),
            json!("05 13:30"),
            Json::Null,
            json!("3 hours ago"),
            json!("in 2 days"),
        ]
    );
}

/// A `set_state` value (and a `call`'s argument) written as an object or list with
/// `{{ }}` inside is built when the action runs, its templates filled in: the same in
/// Rust and in the browser.
#[test]
fn built_action_values_agree() {
    use irender_core::{Action, Format, Val};
    let node = std::env::var("NODE").unwrap_or_else(|_| "node".into());
    if Command::new(&node).arg("--version").output().is_err() {
        eprintln!("skipping runtime parity: `{node}` not found (set NODE=/path/to/node)");
        return;
    }
    let value = json!({
        "title": "Deleted {{ task.id }}", "count": "{{ picked.length }}", "plain": "text", "on": true, "none": null,
        "ids": ["{{ task.id }}", 7, "x{{ n + 1 }}"], "nested": { "deep": ["{{ picked }}", { "k": "{{ task.title }}!" }] },
        "label": "{{ picked.length > 1 ? picked.length + ' tasks' : task.id }}"
    });
    let doc = json!({ "version": 1, "state": { "toast": null, "task": { "id": "T-1", "title": "Write" }, "picked": ["a", "b"], "n": 2 },
        "root": { "type": "button", "props": { "label": "x" }, "on": { "click": [
            { "action": "set_state", "key": "toast", "value": value },
            { "action": "call", "name": "f", "args": { "ids": ["{{ task.id }}"], "keep": [1, 2] } } ] } } });
    let engine = irender_html::Engine::new();
    let ir = engine.resolve(&irender_core::parse(&doc.to_string(), Format::Json).unwrap()).unwrap_or_else(|d| panic!("{d}"));
    let state = doc["state"].clone();
    let lookup = |p: &[String]| expr::lookup(&state, p);
    let vals: Vec<&Val> = ir.root.on["click"]
        .iter()
        .flat_map(|a| match a {
            Action::SetState { value, .. } => vec![value],
            Action::Call { args, .. } => args.values().collect(),
            _ => vec![],
        })
        .collect();
    let expected: Vec<Json> = vals.iter().map(|v| v.eval(&lookup)).collect();
    // What it's meant to be, filled in.
    assert_eq!(expected[0], json!({
        "title": "Deleted T-1", "count": 2, "plain": "text", "on": true, "none": null,
        "ids": ["T-1", 7, "x3"], "nested": { "deep": [["a", "b"], { "k": "Write!" }] }, "label": "2 tasks"
    }));
    assert_eq!(expected[1..], [json!(["T-1"]), json!([1, 2])]);
    // A literal with no templates stays a literal.
    assert!(matches!(vals[2], Val::Lit(_)));

    let inputs: Vec<Json> = vals
        .iter()
        .map(|v| match v {
            Val::Tpl(t) => json!({ "template": t.fold(&|_| true, &lookup).to_js(), "state": state }),
            Val::Lit(l) => json!({ "literal": l }),
        })
        .collect();
    let runtime = concat!(env!("CARGO_MANIFEST_DIR"), "/src/runtime.js");
    let script = r#"
        const fs = require("fs");
        globalThis.window = {};
        globalThis.document = { readyState: "complete", querySelectorAll: () => [] };
        eval(fs.readFileSync(process.argv[1], "utf8"));
        const cases = JSON.parse(fs.readFileSync(0, "utf8"));
        process.stdout.write(JSON.stringify(cases.map(c => "literal" in c ? c.literal : window.__irender.evaluate(c.template, c.state))));
    "#;
    let mut child = Command::new(&node)
        .args(["-e", script, runtime])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write;
        child.stdin.take().unwrap().write_all(Json::Array(inputs).to_string().as_bytes()).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "node failed:\n{}", String::from_utf8_lossy(&out.stderr));
    let actual: Vec<Json> = serde_json::from_slice(&out.stdout).unwrap();
    for (rust, js) in expected.iter().zip(&actual) {
        assert!(same(rust, js), "rust={rust}\njs={js}");
    }
}

/// JSON equality where `3` and `3.0` are the same number.
fn same(a: &Json, b: &Json) -> bool {
    match (a, b) {
        (Json::Number(x), Json::Number(y)) => x.as_f64() == y.as_f64(),
        (Json::Array(x), Json::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(a, b)| same(a, b)),
        (Json::Object(x), Json::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}
