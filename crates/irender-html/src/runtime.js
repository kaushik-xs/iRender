// iRender browser runtime: state, bindings and actions for server-rendered documents.
// Expression semantics mirror irender-core/src/expr.rs; keep the two in sync.
(() => {
  if (window.__irender) return;
  // `evaluate` is exposed so tests can check parity with the Rust evaluator.
  window.__irender = { evaluate: (template, state) => tv(template, state) };

  // Interface text in the document's words (the Rust side is irender-core's labels.rs).
  // `text` is the English, or `[one, other]` for a count in `vars.n`; the label is found
  // by the English (the `other` form), and may be plural forms picked by the document's
  // `lang`. `{name}`s are filled from `vars`, numbers written in the `lang`'s way (English
  // without one, as the server writes them).
  const labelSets = [];
  const rules = {}, numbers = {};
  window.__irender.roll = (el, text) => rollText(el, text);
  window.__irender.label = (text, vars = {}) => {
    const [one, other] = Array.isArray(text) ? text : [text, text];
    let set = labelSets.find((x) => x.labels && Object.hasOwn(x.labels, other));
    const lang = (set ?? labelSets.find((x) => x.lang))?.lang || "en";
    const l = set?.labels[other], n = vars.n;
    let s;
    if (typeof l === "string") s = l;
    else if (l && typeof l === "object") s = l[typeof n === "number" ? (rules[lang] ||= new Intl.PluralRules(lang)).select(n) : "other"] ?? l.other;
    else s = n === 1 ? one : other;
    return String(s).replace(/\{(\w+)\}/g, (m, k) => {
      if (!(k in vars)) return m;
      const v = vars[k];
      return typeof v === "number" ? (numbers[lang] ||= new Intl.NumberFormat(lang)).format(v) : String(v);
    });
  };

  // Saving a file under a name. A browser keeps a link's `download` name only for a file
  // on this site; for one on another (a signed storage address) it opens the file
  // instead. So the page fetches it and saves what comes back. `save` rejects when it
  // can't read it (that site doesn't allow this one, CORS, or answers an error), and
  // the caller opens the address instead. Kits call it as `window.__irender.save`.
  const fileName = (res, url) => {
    const cd = res.headers.get("content-disposition") || "";
    const star = /filename\*\s*=\s*(?:[\w-]+)?'[^']*'([^;]+)/i.exec(cd), plain = /filename\s*=\s*"?([^";]+)"?/i.exec(cd);
    try {
      if (star) return decodeURIComponent(star[1].trim());
    } catch {}
    if (plain) return plain[1].trim();
    try {
      return decodeURIComponent(new URL(url, location.href).pathname.split("/").pop()) || "download";
    } catch {
      return "download";
    }
  };
  // An error answer rejects with its `status`; one that can't be read at all, with none.
  async function saved(url, name, init) {
    const res = await fetch(url, init);
    if (!res.ok) throw Object.assign(new Error(`HTTP ${res.status}`), { status: res.status });
    const blob = await res.blob();
    const href = URL.createObjectURL(blob);
    const a = Object.assign(document.createElement("a"), { href, download: name || fileName(res, url), hidden: true });
    document.body.append(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(href), 60000);
    return { name: a.download, status: res.status };
  }
  const save = async (url, name, init) => (await saved(url, name, init)).name;
  window.__irender.save = save;
  // A link with `download` to another site (its name would be dropped) saves by `save`
  // too; one it can't read is followed as the browser would have, so nothing that
  // worked stops working. Links on this site, `blob:` ones, a click with a modifier
  // (a new tab) and `data-i-plain` links are the browser's.
  const following = new WeakSet();
  document.addEventListener?.("click", (e) => {
    const a = e.target instanceof Element ? e.target.closest("a[download][href]") : null;
    if (!a || e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || a.hasAttribute("data-i-plain")) return;
    if (following.has(a)) return following.delete(a);
    let u;
    try {
      u = new URL(a.href, location.href);
    } catch {
      return;
    }
    if (u.origin === location.origin || !/^https?:$/.test(u.protocol)) return;
    e.preventDefault();
    a.setAttribute("aria-busy", "true");
    save(u.href, a.getAttribute("download") || "")
      .catch(() => {
        following.add(a);
        a.click();
      })
      .finally(() => a.removeAttribute("aria-busy"));
  });

  const CSS_WIDE = /^\s*(inherit|initial|unset|revert|revert-layer)\s*$/i;
  const URL_ATTRS = new Set(["href", "src", "action", "formaction", "poster", "cite", "data", "xlink:href"]);
  const safeUrl = (u) => !/^\s*(javascript|vbscript|data):/i.test(u);
  // A frame under the policy's sandboxed frames (`data-i-frame`: its sites, or `*`) shows
  // only an `https:` address on one of them, as the server checks it (Policy::frame_src_allowed).
  const frameOk = (el, u) => {
    const m = /^https:\/\/([^/?#\\]*)/i.exec(String(u).trim());
    if (!m || m[1].includes("@")) return false;
    let host = m[1];
    const port = /^(.*):(\d*)$/.exec(host);
    if (port && (port[1].endsWith("]") || !port[1].includes(":"))) host = port[1];
    host = host.replace(/\.+$/, "").toLowerCase();
    if (!host || !/^[a-z0-9.\-\[\]:]+$/.test(host)) return false;
    const sites = el.getAttribute("data-i-frame").split(/\s+/).filter(Boolean);
    return sites.includes("*") || sites.some((s) => (s.startsWith("*.") ? host.length > s.length - 1 && host.endsWith(s.slice(1)) : s.replace(/\.+$/, "") === host));
  };

  const fin = (n) => (Number.isFinite(n) ? n : null);
  const toNum = (v) =>
    typeof v === "number" ? v
    : typeof v === "boolean" ? +v
    : v === null || v === undefined ? 0
    : typeof v === "string" ? (v.trim() === "" ? NaN : Number(v))
    : NaN;
  const truthy = (v) =>
    !(v === null || v === undefined || v === false || v === 0 || v === "" || Number.isNaN(v));
  const str = (v) =>
    v === null || v === undefined ? ""
    : typeof v === "string" ? v
    : typeof v === "object" ? JSON.stringify(v)
    : Object.is(v, -0) ? "0"
    : String(v);
  const eq = (a, b) =>
    typeof a === "object" && a !== null && typeof b === "object" && b !== null
      ? JSON.stringify(a) === JSON.stringify(b)
      : a === b;
  const lt = (a, b, orEq) => {
    if (typeof a === "string" && typeof b === "string") return orEq ? a <= b : a < b;
    const x = toNum(a), y = toNum(b);
    return orEq ? x <= y : x < y;
  };
  const get = (v, path) => {
    for (const s of path) {
      if (typeof v === "string" && s === "length") v = v.length;
      else if (v !== null && typeof v === "object" && Object.prototype.hasOwnProperty.call(v, s)) v = v[s];
      else return null;
    }
    return v === undefined ? null : v;
  };

  // The built-in functions (`Func` in expr.rs), each bounded like there.
  const MAX_RANGE = 1000;
  const fns = {
    range: (a) => {
      const int = (v) => { const n = toNum(v); return Number.isFinite(n) ? Math.trunc(n) : 0; };
      const [start, end] = a.length > 1 ? [int(a[0]), int(a[1])] : [0, int(a[0])];
      return Array.from({ length: Math.max(0, Math.min(MAX_RANGE, end - start)) }, (_, i) => fin(start + i));
    },
    includes: ([list, v]) => Array.isArray(list) && list.some((x) => eq(x, v)),
    toggle: ([list, v]) => {
      const items = Array.isArray(list) ? list : [];
      const rest = items.filter((x) => !eq(x, v));
      return rest.length === items.length ? [...items, v] : rest;
    },
    // Halves away from zero, as Rust's `f64::round`.
    round: ([x, d]) => {
      const n = Number.isFinite(toNum(x)) ? toNum(x) : 0, k = Math.min(10, Math.max(0, Math.trunc(Number.isFinite(toNum(d)) ? toNum(d) : 0))), p = 10 ** k;
      return fin((Math.round(Math.abs(n) * p) / p) * (Math.sign(n) || 1));
    },
    // Text is counted in characters (code points), as Rust's `chars`.
    pad: ([x, w, f]) => {
      const t = Array.from(str(x)), fill = f === undefined ? ["0"] : Array.from(str(f));
      const short = Math.min(MAX_PAD, Math.max(0, intArg(w))) - t.length;
      return (fill.length && short > 0 ? Array.from({ length: short }, (_, i) => fill[i % fill.length]).join("") : "") + t.join("");
    },
    upper: ([x]) => str(x).toUpperCase(),
    lower: ([x]) => str(x).toLowerCase(),
    // `slug` in expr.rs: lower-case ASCII letters and digits, accents dropped (`SLUG_FOLD`),
    // every run of anything else one "-", none at the ends; at most `max` characters.
    slug: ([x, max]) => {
      let out = "", dash = false;
      for (let c of str(x).toLowerCase()) {
        for (const [from, to] of SLUG_FOLD) if (from.includes(c)) { c = to; break; }
        if ((c >= "a" && c <= "z") || (c >= "0" && c <= "9")) {
          if (dash && out) out += "-";
          dash = false;
          out += c;
        } else dash = true;
      }
      if (max !== undefined && max !== null) out = out.slice(0, Math.max(0, intArg(max))).replace(/-+$/, "");
      return out;
    },
    trim: ([x]) => str(x).trim(),
    slice: ([x, a, b]) => {
      const c = Array.from(str(x)), len = c.length;
      const at = (v, or) => { const n = v === undefined ? or : intArg(v); return Math.min(len, Math.max(0, n < 0 ? len + n : n)); };
      return c.slice(at(a, 0), at(b, len)).join("");
    },
    replace: ([x, find, by]) => (str(find) === "" ? str(x) : str(x).split(str(find)).join(str(by))),
    date: ([v, f, zone]) => {
      const fmt = f === undefined || f === null ? "YYYY-MM-DD" : str(f);
      if (zone === undefined) {
        const d = dateOf(v);
        return d && fmtDate(d, fmt);
      }
      // In a zone: the moment, moved there (`Func::Date` in expr.rs; named zones only here).
      const ms = instantMs(v);
      if (ms === null) return null;
      const z = str(zone), off = fixedOffsetMin(z);
      if (off !== null) { const d = dateOf(ms + off * 60000); return d && fmtDate(d, fmt); }
      // An offset is only ever read as one (Intl would take some Rust doesn't).
      if (/^[+-]/.test(z)) return null;
      const d = zoned(ms, z);
      return d && fmtDate(d, fmt);
    },
    relative: ([v, from]) => {
      const d = instantMs(v), base = from === undefined ? Date.now() : instantMs(from);
      return d === null || base === null ? null : relativeText((d - base) / 1000);
    },
    diff: ([a, b, u]) => {
      const units = { days: 864e5, day: 864e5, seconds: 1e3, second: 1e3, minutes: 6e4, minute: 6e4, hours: 36e5, hour: 36e5, weeks: 6048e5, week: 6048e5 };
      const unit = u === undefined ? 864e5 : Object.hasOwn(units, str(u)) ? units[str(u)] : null;
      const x = instantMs(a), y = instantMs(b);
      return unit === null || x === null || y === null ? null : fin(Math.trunc((y - x) / unit));
    },
    // Lists, by field (`list_fns` below; `Func::Map` … in expr.rs).
    // A template (`fill_item` in expr.rs): each item as text, its `{field}`s filled in.
    map: ([l, f]) => (typeof f === "string" && f.includes("{") ? items(l).map((x) => fillItem(f, x)) : items(l).map((x) => get(x, fieldPath(f)))),
    filter: ([l, ...t]) => items(l).filter((x) => keeps(x, t)),
    find: ([l, ...t]) => items(l).find((x) => keeps(x, t)) ?? null,
    count: ([l, ...t]) => (t.length ? items(l).filter((x) => keeps(x, t)).length : items(l).length),
    sum: (a) => fin(numsOf(a).reduce((x, y) => x + y, 0)),
    min: (a) => { const n = numsOf(a); return n.length ? fin(n.reduce((x, y) => Math.min(x, y))) : null; },
    max: (a) => { const n = numsOf(a); return n.length ? fin(n.reduce((x, y) => Math.max(x, y))) : null; },
    sort: ([l, f, d]) => {
      const p = fieldPath(f), desc = d !== undefined && str(d).toLowerCase() === "desc";
      // `null` (a missing field) last either way.
      const by = (a, b) => (a === null) !== (b === null) ? (a === null ? 1 : -1) : (desc ? -1 : 1) * sortOrder(a, b);
      return items(l).map((x) => [x, get(x, p)]).sort((a, b) => by(a[1], b[1])).map((x) => x[0]);
    },
    unique: (a) => {
      const p = a.length > 1 ? fieldPath(a[1]) : null, seen = new Set(), complex = [], out = [];
      for (const x of items(a[0])) {
        const v = p ? get(x, p) : x;
        const k = uniqueKey(v);
        const fresh = k !== null ? !seen.has(k) && (seen.add(k), true) : !complex.some((c) => eq(c, v)) && (complex.push(v), true);
        if (fresh) out.push(v);
      }
      return out;
    },
    flat: ([l]) => items(l).flatMap((x) => (Array.isArray(x) ? x : [x])),
    keys: ([o]) => (isObj(o) ? Object.keys(o) : []),
    values: ([o]) => (isObj(o) ? Object.values(o) : []),
    join: ([l, sep]) => items(l).map(str).join(sep === undefined ? ", " : str(sep)),
    json: ([v]) => JSON.stringify(v === undefined ? null : v),
    parse: ([t]) => {
      if (typeof t !== "string" || Array.from(t).length > MAX_PARSE) return null;
      try { return JSON.parse(t); } catch { return null; }
    },
    // In the viewer's time zone, as written text, which `date` reads as it is.
    // With the offset, so `diff` and `relative` read the right moment (`Z` for UTC).
    now: () => {
      const off = -new Date().getTimezoneOffset(), a = Math.abs(off);
      const zone = off === 0 ? "Z" : (off < 0 ? "-" : "+") + String(Math.floor(a / 60)).padStart(2, "0") + ":" + String(a % 60).padStart(2, "0");
      return fmtDate(localNow(), "YYYY-MM-DD[T]HH:mm:ss") + zone;
    },
    today: () => fmtDate(localNow(), "YYYY-MM-DD"),
  };
  const localNow = () => {
    const t = new Date();
    return { Y: t.getFullYear(), M: t.getMonth() + 1, D: t.getDate(), H: t.getHours(), m: t.getMinutes(), s: t.getSeconds() };
  };
  const SLUG_FOLD = [["àáâãäåāăą", "a"], ["çćĉċč", "c"], ["ďđ", "d"], ["èéêëēĕėęě", "e"], ["ĝğġģ", "g"], ["ĥ", "h"], ["ìíîïĩīĭįı", "i"], ["ĵ", "j"], ["ķ", "k"], ["ĺļľŀł", "l"], ["ñńņňŉ", "n"], ["òóôõöøōŏő", "o"], ["ŕŗř", "r"], ["śŝşšș", "s"], ["ţťŧț", "t"], ["ùúûüũūŭůűų", "u"], ["ŵ", "w"], ["ýÿŷ", "y"], ["źżž", "z"]];
  const fillItem = (t, item) => {
    const text = (v) => (Array.isArray(v) ? v.map(str).join(", ") : str(v));
    let out = "", rest = t;
    for (let i; (i = rest.indexOf("{")) >= 0; ) {
      out += rest.slice(0, i);
      const after = rest.slice(i + 1), j = after.indexOf("}");
      if (j < 0) return out + rest.slice(i);
      const path = after.slice(0, j).trim();
      out += text(path === "" ? item : get(item, fieldPath(path)));
      rest = after.slice(j + 1);
    }
    return out + rest;
  };
  const MAX_PAD = 100;
  const MAX_PARSE = 1000000;
  const isObj = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
  const items = (v) => (Array.isArray(v) ? v : []);
  const fieldPath = (f) => { const s = f === undefined ? "" : str(f); return s === "" ? [] : s.split("."); };
  // `filter`'s test (`keeps` in expr.rs): `[field]`, `[field, value]` or `[field, value, op]`.
  const keeps = (item, t) => {
    const v = get(item, fieldPath(t[0]));
    if (t.length < 2) return truthy(v);
    const want = t[1], op = t.length > 2 ? str(t[2]) : "==";
    switch (op) {
      case "==": return eq(v, want);
      case "!=": return !eq(v, want);
      case "<": return lt(v, want, false);
      case "<=": return lt(v, want, true);
      case ">": return lt(want, v, false);
      case ">=": return lt(want, v, true);
      case "in": return Array.isArray(want) && want.some((x) => eq(x, v));
      case "contains":
        if (Array.isArray(v)) return v.some((x) => eq(x, want));
        return v !== null && str(v).toLowerCase().includes(str(want).toLowerCase());
    }
    return false;
  };
  const numsOf = ([l, f]) => {
    const p = fieldPath(f), out = [];
    for (const x of items(l)) {
      const v = get(x, p), n = toNum(v);
      if (v !== null && Number.isFinite(n)) out.push(n);
    }
    return out;
  };
  // Text by character (code point), as Rust compares strings.
  const cmpText = (a, b) => {
    for (let i = 0, j = 0; ; ) {
      if (i >= a.length || j >= b.length) return (a.length - i > 0) - (b.length - j > 0);
      const x = a.codePointAt(i), y = b.codePointAt(j);
      if (x !== y) return x < y ? -1 : 1;
      i += x > 0xffff ? 2 : 1;
      j += y > 0xffff ? 2 : 1;
    }
  };
  // `sort`'s order (`sort_order` in expr.rs).
  const rank = (v) => (typeof v === "number" || typeof v === "boolean" ? 0 : typeof v === "string" ? 1 : v === null ? 2 : 3);
  const sortOrder = (a, b) => {
    if (typeof a === "string" && typeof b === "string") return cmpText(a, b);
    const ra = rank(a), rb = rank(b);
    if (ra === 0 && rb === 0) { const x = toNum(a), y = toNum(b); return x < y ? -1 : x > y ? 1 : 0; }
    return ra - rb;
  };
  const uniqueKey = (v) =>
    v === null ? "z" : typeof v === "boolean" ? "b" + v : typeof v === "number" ? "n" + (v === 0 ? 0 : v) : typeof v === "string" ? "s" + v : null;
  const intArg = (v) => { const n = toNum(v); return Number.isFinite(n) ? Math.trunc(n) : 0; };
  // `date`'s input (`DateTime` in expr.rs): `YYYY-MM-DD` text with an optional time, as
  // written, or milliseconds since 1970 in UTC; years 0 to 9999.
  const dateOf = (v) => {
    if (typeof v === "number") {
      const t = new Date(Math.floor(v / 1000) * 1000);
      if (Number.isNaN(t.getTime()) || t.getUTCFullYear() < 0 || t.getUTCFullYear() > 9999) return null;
      return { Y: t.getUTCFullYear(), M: t.getUTCMonth() + 1, D: t.getUTCDate(), H: t.getUTCHours(), m: t.getUTCMinutes(), s: t.getUTCSeconds() };
    }
    if (typeof v !== "string") return null;
    const num = (from, n) => { const p = v.slice(from, from + n); return p.length === n && /^[0-9]+$/.test(p) ? +p : null; };
    if (v[4] !== "-" || v[7] !== "-") return null;
    const d = { Y: num(0, 4), M: num(5, 2), D: num(8, 2), H: 0, m: 0, s: 0 };
    if (d.Y === null || d.M === null || d.D === null) return null;
    if ((v[10] === "T" || v[10] === " ") && v[13] === ":" && num(11, 2) !== null && num(14, 2) !== null) {
      [d.H, d.m] = [num(11, 2), num(14, 2)];
      if (v[16] === ":") { d.s = num(17, 2); if (d.s === null) return null; }
    }
    const days = [31, d.Y % 4 === 0 && (d.Y % 100 !== 0 || d.Y % 400 === 0) ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][d.M - 1];
    return days && d.D >= 1 && d.D <= days && d.H < 24 && d.m < 60 && d.s < 60 ? d : null;
  };
  // A moment in ms since 1970 (`instant_ms` in expr.rs): a number, or `YYYY-MM-DD` text
  // with an optional time, fraction and offset; UTC without one.
  const instantMs = (v) => {
    if (typeof v === "number") return Number.isFinite(v) ? v : null;
    const d = dateOf(v);
    if (!d) return null;
    const timed = (v[10] === "T" || v[10] === " ") && v[13] === ":" && /^[0-9]{2}$/.test(v.slice(11, 13));
    let rest = v.slice(timed ? (v[16] === ":" ? 19 : 16) : 10), frac = 0;
    if (rest[0] === ".") {
      const n = /^[0-9]*/.exec(rest.slice(1))[0];
      frac = Number("0." + n) || 0;
      rest = rest.slice(1 + n.length);
    }
    const off = rest === "" ? 0 : fixedOffsetMin(rest);
    if (off === null) return null;
    // Not `Date.UTC`, which reads years 0 to 99 as 1900 to 1999.
    const t = new Date(0);
    t.setUTCFullYear(d.Y, d.M - 1, d.D);
    t.setUTCHours(d.H, d.m, d.s, 0);
    return t.getTime() + Math.floor(frac * 1000) - off * 60000;
  };
  const fixedOffsetMin = (z) => {
    if (z === "Z" || z.toLowerCase() === "utc") return 0;
    const m = /^([+-])([0-9]{2})(?::?([0-9]{2}))?$/.exec(z);
    if (!m) return null;
    const h = +m[2], mm = m[3] === undefined ? 0 : +m[3];
    return h <= 14 && mm < 60 ? (m[1] === "-" ? -1 : 1) * (h * 60 + mm) : null;
  };
  // The fields of `ms` in a named zone (`local`: the viewer's), or null for an unknown zone.
  const zoned = (ms, zone) => {
    try {
      const parts = new Intl.DateTimeFormat("en-US", { timeZone: zone === "local" ? undefined : zone, hourCycle: "h23", year: "numeric", month: "numeric", day: "numeric", hour: "numeric", minute: "numeric", second: "numeric" }).formatToParts(new Date(ms));
      const p = Object.fromEntries(parts.map((x) => [x.type, x.value]));
      const d = { Y: +p.year, M: +p.month, D: +p.day, H: +p.hour % 24, m: +p.minute, s: +p.second };
      return Object.values(d).every(Number.isFinite) ? d : null;
    } catch { return null; }
  };
  const relativeText = (secs) => {
    const a = Math.abs(secs);
    if (a < 45) return "just now";
    // Rust's `round`: halves away from zero.
    const r = (x) => Math.sign(x) * Math.round(Math.abs(x));
    const [n, unit] = a < 2700 ? [r(a / 60), "minute"] : a < 79200 ? [r(a / 3600), "hour"] : a < 2246400 ? [r(a / 86400), "day"]
      : a < 27648000 ? [Math.max(1, r(a / 86400 / 30)), "month"] : [Math.max(1, r(a / 86400 / 365)), "year"];
    const what = `${n} ${unit}${n === 1 ? "" : "s"}`;
    return secs < 0 ? `${what} ago` : `in ${what}`;
  };
  const DATE_TOKENS = ["YYYY", "YY", "MMMM", "MMM", "MM", "M", "DD", "D", "dddd", "ddd", "HH", "H", "hh", "h", "mm", "ss", "A", "a"];
  const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
  const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
  // 0 for Sunday (`DateTime::weekday` in expr.rs: days from civil; 1970-01-01 a Thursday).
  const weekday = (d) => {
    const y = d.Y - (d.M <= 2 ? 1 : 0), era = Math.floor(y / 400), yoe = y - era * 400;
    const doy = Math.floor((153 * (d.M > 2 ? d.M - 3 : d.M + 9) + 2) / 5) + d.D - 1;
    const days = era * 146097 + yoe * 365 + Math.floor(yoe / 4) - Math.floor(yoe / 100) + doy - 719468;
    return (((days + 4) % 7) + 7) % 7;
  };
  const fmtDate = (d, f) => {
    const two = (n) => String(n).padStart(2, "0");
    const month = MONTHS[(d.M - 1) % 12], day = DAYS[weekday(d)], h12 = d.H % 12 === 0 ? 12 : d.H % 12;
    const put = {
      YYYY: String(d.Y).padStart(4, "0"), YY: two(d.Y % 100), MMMM: month, MMM: month.slice(0, 3), MM: two(d.M), M: String(d.M), DD: two(d.D), D: String(d.D),
      dddd: day, ddd: day.slice(0, 3), HH: two(d.H), H: String(d.H), hh: two(h12), h: String(h12), mm: two(d.m), ss: two(d.s), A: d.H < 12 ? "AM" : "PM", a: d.H < 12 ? "am" : "pm",
    };
    let out = "", i = 0;
    while (i < f.length) {
      const end = f[i] === "[" ? f.indexOf("]", i) : -1;
      if (end > i) { out += f.slice(i + 1, end); i = end + 1; continue; }
      const token = DATE_TOKENS.find((t) => f.startsWith(t, i));
      if (token) { out += put[token]; i += token.length; } else out += f[i++];
    }
    return out;
  };

  // Evaluates the compact expression JSON produced by `Expr::to_js` against `state`.
  const ev = (e, s) => {
    if ("l" in e) return e.l;
    if ("p" in e) return get(s, e.p);
    if ("u" in e) {
      const a = ev(e.a, s);
      return e.u === "!" ? !truthy(a) : fin(-toNum(a));
    }
    if ("c" in e) return truthy(ev(e.c[0], s)) ? ev(e.c[1], s) : ev(e.c[2], s);
    if ("f" in e) return fns[e.f] ? fns[e.f](e.a.map((x) => ev(x, s))) : null;
    // `value[key]` with a computed key: a string names a field, a whole number an index.
    if ("i" in e) {
      const k = ev(e.i[1], s);
      return typeof k === "string" || (Number.isInteger(k) && k >= 0) ? get(ev(e.i[0], s), [String(k)]) : null;
    }
    // An object or list built from parts (a literal value with `{{ }}` inside it).
    if ("o" in e) return Object.fromEntries(e.o.map(([k, x]) => [k, ev(x, s)]));
    if ("s" in e) return e.s.map((x) => ev(x, s));
    if (e.b === "&&") { const l = ev(e.x, s); return truthy(l) ? ev(e.y, s) : l; }
    if (e.b === "||") { const l = ev(e.x, s); return truthy(l) ? l : ev(e.y, s); }
    const l = ev(e.x, s), r = ev(e.y, s);
    switch (e.b) {
      case "+": return typeof l === "string" || typeof r === "string" ? str(l) + str(r) : fin(toNum(l) + toNum(r));
      case "-": return fin(toNum(l) - toNum(r));
      case "*": return fin(toNum(l) * toNum(r));
      case "/": return fin(toNum(l) / toNum(r));
      case "%": return fin(toNum(l) % toNum(r));
      case "==": return eq(l, r);
      case "!=": return !eq(l, r);
      case "<": return lt(l, r, false);
      case "<=": return lt(l, r, true);
      case ">": return lt(r, l, false);
      case ">=": return lt(r, l, true);
    }
    return null;
  };
  // Evaluates a template: `{ r: expr }` (raw value) or `{ t: [string | expr, ...] }` (string).
  const tv = (t, s) => ("r" in t ? ev(t.r, s) : t.t.map((p) => (typeof p === "string" ? p : str(ev(p, s)))).join(""));

  // How fast motion plays: the theme's `--motion-scale` (2 is half as fast), or 0 for
  // none, as for readers who prefer less motion.
  const motionPace = (el) => {
    const scale = parseFloat(getComputedStyle(el).getPropertyValue("--motion-scale"));
    return scale === 0 || matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : scale > 0 ? scale : 1;
  };
  // A theme spring (`--motion-ease-<kind>`, `--motion-duration-<kind>`) for script
  // animations, or a plain ease-out where there's none or the browser can't draw it.
  const springOf = (el, kind) => {
    const cs = getComputedStyle(el), ease = cs.getPropertyValue(`--motion-ease-${kind}`).trim();
    return { easing: ease && CSS.supports("transition-timing-function", ease) ? ease : "ease-out", duration: parseFloat(cs.getPropertyValue(`--motion-duration-${kind}`)) || 400 };
  };

  // Text drawn by CSS (`content: attr(data-i-ch)`), for the parts of an animation that
  // only show: they're never in the element's `textContent`, which keeps its real text.
  let chSheet = false;
  const drawText = (s, text) => {
    if (!chSheet) {
      chSheet = true;
      const rule = "[data-i-ch]::before{content:attr(data-i-ch)}";
      try {
        const sheet = new CSSStyleSheet();
        sheet.replaceSync(rule);
        document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
      } catch {
        document.head.append(Object.assign(document.createElement("style"), { textContent: rule }));
      }
    }
    s.setAttribute("data-i-ch", text);
    return s;
  };

  // Text on an element with `data-i-roll` rolls like an odometer when it changes: each
  // digit that differs turns on its own wheel from the old digit to the new one (the two
  // texts lined up from the right), on the `soft` spring, a beat apart from the right.
  // The rest of the text changes at once, and screen readers get only the new text.
  // Then the element holds plain text again. Not from or to text without digits, nor
  // with less motion. Also `window.__irender.roll(el, text)`.
  function rollText(el, t) {
    const was = el.textContent;
    if (was === t) return;
    const pace = el.isConnected ? motionPace(el) : 0;
    if (!pace || !/\d/.test(was) || !/\d/.test(t)) {
      el.textContent = t;
      return;
    }
    const cs = getComputedStyle(el);
    const h = parseFloat(cs.lineHeight) || parseFloat(cs.fontSize) * 1.2;
    const cell = `display:inline-block;height:${h}px;line-height:${h}px;vertical-align:top`;
    const { easing, duration } = springOf(el, "soft");
    const make = (css, text) => {
      const s = document.createElement("span");
      s.style.cssText = css;
      return text === undefined ? s : drawText(s, text);
    };
    const row = make("display:inline-block;white-space:pre;vertical-align:top");
    row.setAttribute("data-i-rolling", "");
    row.setAttribute("aria-hidden", "true");
    const said = make("position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%);white-space:nowrap");
    said.textContent = t;
    const chars = [...t], old = [...was], wheels = [];
    chars.forEach((c, i) => {
      const o = old[old.length - chars.length + i];
      if (!/\d/.test(c) || o === c) return row.append(make(cell, c));
      const wheel = make(`${cell};overflow:hidden;mask-image:linear-gradient(transparent, #000 20%, #000 80%, transparent)`);
      const digits = make(`display:block;transform:translateY(${-c * h}px)`);
      for (let d = 0; d < 10; d++) digits.append(make(`display:block;height:${h}px`, String(d)));
      wheel.append(digits);
      row.append(wheel);
      wheels.push([digits, /\d/.test(o ?? "") ? +o : 0, +c]);
    });
    el.textContent = "";
    el.append(row, said);
    const runs = wheels.reverse().map(([digits, from, to], k) =>
      digits.animate([{ transform: `translateY(${-from * h}px)` }, { transform: `translateY(${-to * h}px)` }],
        { duration: duration * pace, delay: k * 40 * pace, easing, fill: "backwards" }).finished);
    Promise.all(runs).then(() => {
      if (el.querySelector(":scope > [data-i-rolling]") === row) el.textContent = t;
    }, () => {});
  }

  // Text on an element with `data-i-swap` crossfades when it changes: the old text
  // fades out over the new as it fades in, and the element's width follows on a spring.
  // Not on the first drawing, from or to nothing, or for readers who prefer less
  // motion (or the theme's `motion: none`).
  function swapText(el, t) {
    // The old text fades as CSS draws it, so it's never in `textContent`.
    const was = el.textContent;
    if (was === t) return;
    const cs = getComputedStyle(el);
    const pace = el.isConnected ? motionPace(el) : 0;
    if (!pace || !was.trim() || !t.trim()) {
      el.textContent = t;
      return;
    }
    const range = document.createRange();
    range.selectNodeContents(el);
    const old = range.getBoundingClientRect(), box = el.getBoundingClientRect();
    el.textContent = "";
    const now = document.createElement("span");
    now.textContent = t;
    const ghost = drawText(document.createElement("span"), was);
    ghost.setAttribute("aria-hidden", "true");
    ghost.setAttribute("data-i-ghost", "");
    el.append(now);
    // Placed against the element itself while it shows, then the element is as it was.
    if (cs.position === "static" && !el.style.position) {
      el.style.position = "relative";
      el.__placed = true;
    }
    // Where the old text was, from the element's padding box, held to the side the text
    // keeps to (its middle, for centred text) as the element's width changes.
    const left = old.left - box.left - el.clientLeft, right = box.left + el.clientLeft + el.clientWidth - old.right;
    const mid = Math.abs(old.left + old.width / 2 - (box.left + box.width / 2)) < 1;
    Object.assign(ghost.style, {
      position: "absolute", margin: "0", whiteSpace: "pre", pointerEvents: "none", top: `${old.top - box.top - el.clientTop}px`,
      ...(mid ? { left: "50%", translate: "-50% 0" } : right < left ? { right: `${right}px` } : { left: `${left}px` }),
    });
    el.append(ghost);
    const ms = 180 * pace;
    now.animate([{ opacity: 0 }, { opacity: 1 }], { duration: ms, easing: "ease-out" });
    ghost.animate([{ opacity: 1 }, { opacity: 0 }], { duration: ms, easing: "ease-out", fill: "forwards" }).finished.then(() => {
      ghost.remove();
      if (el.__placed && !el.querySelector(":scope > [data-i-ghost]")) {
        el.style.removeProperty("position");
        delete el.__placed;
      }
    }, () => {});
    // An element that takes its text's width moves to the new width, not jumps.
    const after = el.getBoundingClientRect().width;
    if (cs.display !== "inline" && Math.abs(after - box.width) > 0.5) {
      const { easing, duration } = springOf(el, "snappy");
      el.animate([{ width: `${box.width}px`, boxSizing: "border-box" }, { width: `${after}px`, boxSizing: "border-box" }], { duration: duration * pace, easing });
    }
  }

  function mount(root) {
    if (root.__irender) return;
    // Timings for the browser's Performance timeline (`Engine::marks`): measures from
    // `start` to now, as `irender:…`. Off, `now` is 0 and `measure` does nothing.
    const timed = root.hasAttribute("data-i-marks") && typeof performance !== "undefined" && !!performance.measure;
    const now = () => (timed ? performance.now() : 0);
    const measure = (name, start, detail) => {
      if (timed) try { performance.measure("irender:" + name, { start, detail }); } catch {}
    };
    const t0 = now();
    const stateEl = [...root.children].find((c) => c.matches("script[data-i-state]"));
    let state = stateEl ? JSON.parse(stateEl.textContent) : {};
    // The document's own `on`, `watch`, `remember` and `url`.
    const pageEl = [...root.children].find((c) => c.matches("script[data-i-page]"));
    const page = pageEl ? JSON.parse(pageEl.textContent) : { on: {}, watch: {}, remember: [], url: [] };
    const initial = { ...state };
    // `remember`: kept in the browser, shared by the site's pages that remember the key.
    const stored = (key) => "irender:state:" + key;
    for (const key of page.remember) {
      try {
        const v = localStorage.getItem(stored(key));
        if (v !== null) state[key] = JSON.parse(v);
      } catch {} // storage off, or not JSON
    }
    // `url`: in the hash, as `#key=value&…`. A string key's value is its text; any
    // other is JSON (a number, true, a list).
    const hashParams = () => {
      const h = location.hash.slice(1);
      return new URLSearchParams(h.includes("=") ? h : "");
    };
    const fromUrl = (key, raw) => {
      if (typeof initial[key] === "string") return raw;
      try { return JSON.parse(raw); } catch { return raw; }
    };
    const toUrl = (v) => (typeof v === "string" ? v : JSON.stringify(v));
    const readUrl = () => {
      const q = hashParams(), out = {};
      for (const key of page.url) out[key] = q.has(key) ? fromUrl(key, q.get(key)) : initial[key] ?? null;
      return out;
    };
    if (page.url.length) Object.assign(state, Object.fromEntries(Object.entries(readUrl()).filter(([k]) => hashParams().has(k))));
    const labelsEl = [...root.children].find((c) => c.matches("script[data-i-labels]"));
    // A component's config: in its `data-i-xc`, or (`@key`) in the root's configs script,
    // a copy for each element (`Engine::configs_aside`).
    const configsEl = [...root.children].find((c) => c.matches("script[data-i-configs]"));
    let configs = null;
    const configOf = (el) => {
      if (el.__xc) return el.__xc;
      const raw = el.getAttribute("data-i-xc");
      if (!raw?.startsWith("@")) return json(el, "data-i-xc", "__xc");
      configs ??= configsEl ? JSON.parse(configsEl.textContent) : {};
      return (el.__xc = structuredClone(configs[raw] ?? null));
    };
    if (labelsEl) labelSets.push(JSON.parse(labelsEl.textContent));

    // An attribute's JSON, parsed once per element.
    const json = (el, attr, key) => el[key] ?? (el[key] = JSON.parse(el.getAttribute(attr)));
    // The names a rebuilt list put in scope (`item`, `index`), kept on the nodes it inserted.
    const scopeOf = (n) => {
      for (; n && n !== root; n = n.parentNode) if (n.__s) return n.__s;
      return null;
    };
    const env = (el) => {
      const s = scopeOf(el);
      return s ? { ...state, ...s } : state;
    };
    // A control bound to a field inside a key (`data-i-bp`): the path's segments now.
    const boundPath = (el, attr = "data-i-bp") => (el.hasAttribute(attr) ? json(el, attr, "__" + attr).map((t) => tv(t, env(el))) : null);
    // The value a bound control shows: its key's, or the field its path names. A
    // behaviour's (`data-i-xb`) the same way.
    const boundValue = (el, key = "data-i-bind", path = "data-i-bp") => {
      let v = state[el.getAttribute(key)];
      for (const seg of boundPath(el, path) ?? []) {
        v = typeof seg === "string" || (Number.isInteger(seg) && seg >= 0) ? get(v, [String(seg)]) : null;
      }
      return v ?? null;
    };
    // Controls that choose a value rather than type one.
    const picks = (el) => el.type === "checkbox" || el.type === "radio" || el.tagName === "SELECT";
    // A root can hold other roots, e.g. a rendered fragment in a chat message: their
    // elements belong to them, not to this one.
    const own = (els) => (root.querySelector("[data-i-root]") ? els.filter((el) => el.closest("[data-i-root]") === root) : els);
    // `n` and its descendants that match `sel` (template contents excluded).
    const within = (n, sel) =>
      own(n.nodeType !== 1 ? [] : n.matches(sel) ? [n, ...n.querySelectorAll(sel)] : [...n.querySelectorAll(sel)]);
    const all = (sel) => own([...root.querySelectorAll(sel)]);
    // `mount` actions of inserted elements, run after the next update.
    let pending = [];

    function wire(n) {
      // Component behaviours (see `RenderCx::global_js`), started once per element.
      for (const el of within(n, "[data-i-x]")) {
        const name = el.getAttribute("data-i-x"), start = (window.__irenderBehaviors || {})[name];
        if (!start || el.__x) continue;
        const begun = now(), measured = new Set();
        el.__x = start(el, {
          config: configOf(el),
          // The state it keeps (`Element::bind_behavior`): a key, or a field inside one.
          bound: () => boundValue(el, "data-i-xb", "data-i-xbp"),
          write: (v) => {
            const key = el.getAttribute("data-i-xb"), path = boundPath(el, "data-i-xbp");
            if (path) setIn(key, path, v);
            else set(key, v);
          },
          get state() { return state; },
          set,
          scope: () => scopeOf(el),
          // Fires `name` (bubbling) with `detail`, which `on` actions read as `$event`.
          // Resolves once the actions it started have finished, e.g. so a kit can follow
          // a link after the page has sent what the click changed.
          emit: (name, detail) => {
            const e = new CustomEvent(name, { bubbles: true, detail });
            el.dispatchEvent(e);
            return Promise.allSettled(e.__irenderRuns ?? []);
          },
          // Measures from the behaviour's start to now as `irender:<what>`, once per
          // element, when the page asks for timings: `api.measure("chart:init")` once a
          // chart is drawn.
          measure: (what) => {
            if (measured.has(what)) return;
            measured.add(what);
            measure(what, begun, { id: el.id || undefined });
          },
          // Supplies the items of a list the browser rebuilds (an element inside this
          // one), in place of its own `items`, and redraws. Before the first update it
          // only records them.
          list: (listEl, items, offset = 0) => {
            listEl.__supply = { items, offset };
            if (root.__irender) update();
          },
          // Several at once, `[listEl, items, offset?]`s, with one redraw.
          lists: (entries) => {
            for (const [listEl, items, offset = 0] of entries) listEl.__supply = { items, offset };
            if (root.__irender && entries.length) update();
          },
        }) || {};
        measure("behavior:" + name, begun, { id: el.id || undefined });
      }
      for (const el of within(n, "[data-i-on]")) {
        for (const [name, actions] of Object.entries(json(el, "data-i-on", "__on"))) {
          if (name === "mount") pending.push([actions, el]);
          else el.addEventListener(name, (e) => (e.__irenderRuns ||= []).push(run(actions, e, el, { $event: eventDetail(e) })));
        }
      }
      for (const el of within(n, "[data-i-bind]")) {
        const key = el.getAttribute("data-i-bind");
        const evt = picks(el) ? "change" : "input";
        el.addEventListener(evt, () => {
          const was = boundValue(el);
          let v = el.type === "checkbox" ? el.checked : el.value;
          if (el.multiple) {
            // A list, of numbers when the key held numbers.
            const nums = Array.isArray(was) && was.length > 0 && was.every((x) => typeof x === "number");
            v = [...el.selectedOptions].map((o) => (nums && o.value.trim() !== "" && !Number.isNaN(Number(o.value)) ? Number(o.value) : o.value));
          } else if (el.type === "number" || el.type === "range") v = el.value === "" ? null : Number(el.value);
          // A radio or select over numbers keeps a number-typed key a number.
          else if (picks(el) && el.type !== "checkbox" && typeof was === "number" && v.trim() !== "" && !Number.isNaN(Number(v))) v = Number(v);
          const path = boundPath(el);
          if (path) setIn(key, path, v);
          else set(key, v);
        });
      }
    }

    // Wires freshly inserted nodes and brings their `if` blocks and lists up to date.
    const inserted = (nodes, fresh) => {
      if (fresh) nodes.forEach(wire);
      nodes.forEach(structure);
    };

    // The `data-i-fi` marker that closes an `if` block, skipping nested blocks.
    const closing = (t) => {
      let depth = 0;
      for (let n = t.nextSibling; n; n = n.nextSibling) {
        if (n.nodeName !== "TEMPLATE") continue;
        if (n.hasAttribute("data-i-if")) depth++;
        else if (n.hasAttribute("data-i-fi") && depth-- === 0) return n;
      }
      return null;
    };

    // Content shown by the server sits between the markers; hidden content starts out
    // inside the first one and is cloned the first time it's shown. Hiding moves the
    // nodes aside, so they keep their listeners and input values.
    function toggle(t) {
      const show = truthy(tv(json(t, "data-i-if", "__c"), env(t)));
      t.__shown ??= !t.content.firstChild;
      if (show === t.__shown) return;
      t.__shown = show;
      const end = closing(t);
      if (!show) {
        const kept = document.createDocumentFragment();
        while (t.nextSibling !== end) kept.append(t.nextSibling);
        t.__kept = kept;
        return;
      }
      const fresh = !t.__kept;
      const frag = t.__kept ?? t.content.cloneNode(true);
      t.__kept = null;
      const nodes = [...frag.childNodes];
      const s = scopeOf(t);
      if (s) nodes.forEach((n) => (n.__s = s));
      end.before(frag);
      inserted(nodes, fresh);
    }

    // Lists whose `items` use state carry an item `<template>` as their first child.
    // When the array changes, items are rebuilt from it. With a `key`, an item whose
    // key survives keeps its nodes (and their focus and input values) and only gets
    // its new `item` and `index`; without one, every item is rebuilt.
    //
    // A behaviour can supply the items itself (`api.list`), e.g. only the rows in
    // view; their indexes then count from its `offset`.
    function rebuild(el) {
      const cfg = json(el, "data-i-list", "__l");
      const base = scopeOf(el);
      const sup = el.__supply;
      const items = sup ? sup.items : tv(cfg.v, env(el));
      const old = el.__recs ?? [];
      if (el.__items === items) {
        // An outer item may have changed under a kept list: refresh what it copied.
        if (base) for (const r of old) Object.assign(r.s, base, { [cfg.as]: r.item, [cfg.ix]: r.i });
        return;
      }
      el.__items = items;
      const tpl = el.firstElementChild;
      // Each item's nodes run from its first node to the next item's: an `if` inside
      // may have added some since.
      old.forEach((r, k) => {
        r.nodes = [];
        for (let n = r.first; n && n !== old[k + 1]?.first; n = n.nextSibling) r.nodes.push(n);
      });
      if (!el.__recs) while (tpl.nextSibling) tpl.nextSibling.remove(); // server-rendered items
      // Old items by key; a duplicated key is reused once per occurrence.
      const free = new Map();
      if (cfg.k) for (const r of old) free.has(r.key) ? free.get(r.key).push(r) : free.set(r.key, [r]);
      const all = env(el);
      const recs = (Array.isArray(items) ? items : []).map((item, n) => {
        const i = n + (sup?.offset ?? 0);
        const vars = { [cfg.as]: item, [cfg.ix]: i };
        const key = cfg.k ? str(tv(cfg.k, { ...all, ...vars })) : null;
        const r = cfg.k ? free.get(key)?.shift() : undefined;
        if (r) {
          Object.assign(r.s, base, vars);
          r.item = item;
          r.i = i;
          r.kept = true;
          return r;
        }
        const frag = tpl.content.cloneNode(true);
        if (!frag.firstChild) frag.append(document.createTextNode(""));
        const s = { ...base, ...vars };
        const nodes = [...frag.childNodes];
        nodes.forEach((n) => (n.__s = s));
        return { key, item, i, s, nodes, first: nodes[0], frag };
      });
      const focused = el.contains(document.activeElement) ? document.activeElement : null;
      for (const r of old) if (!r.kept) r.nodes.forEach((n) => n.remove());
      // Put items in order, moving only those out of place.
      let at = tpl;
      for (const r of recs) {
        if (r.frag) at.after(r.frag);
        else if (at.nextSibling !== r.first) at.after(...r.nodes);
        at = r.nodes[r.nodes.length - 1];
      }
      // Moving a node blurs it.
      if (focused?.isConnected && document.activeElement !== focused) focused.focus({ preventScroll: true });
      for (const r of recs) {
        if (r.frag) inserted(r.nodes, true);
        delete r.frag;
        delete r.kept;
      }
      el.__recs = recs;
    }

    function structure(n) {
      for (const el of within(n, "template[data-i-if],[data-i-list]")) {
        if (!root.contains(el)) continue; // removed by an earlier step
        if (el.tagName === "TEMPLATE") toggle(el);
        else rebuild(el);
      }
    }

    function update() {
      structure(root);
      for (const el of all("[data-i-b]")) bindings(el);
      for (const el of all("[data-i-bind]")) {
        // Don't fight someone typing; controls that pick a value are safe to set. A `live`
        // field shows the value anyway (cleaned as it's typed), the caret as far from the end.
        if (el === document.activeElement && !picks(el)) {
          const t = str(boundValue(el));
          if (el.hasAttribute("data-i-live") && el.value !== t) {
            let back = null;
            try { if (el.selectionEnd != null) back = el.value.length - el.selectionEnd; } catch {}
            el.value = t;
            if (back !== null) try { const at = Math.max(0, t.length - back); el.setSelectionRange(at, at); } catch {}
          }
          continue;
        }
        const v = boundValue(el);
        if (el.type === "checkbox") el.checked = truthy(v);
        else if (el.type === "radio") el.checked = el.value === str(v);
        else if (el.multiple) {
          const on = new Set((Array.isArray(v) ? v : v == null ? [] : [v]).map(str));
          for (const o of el.options) o.selected = on.has(o.value);
        } else el.value = str(v);
      }
      for (const el of all("[data-i-x]")) el.__x?.update?.(state);
      const due = pending;
      pending = [];
      for (const [actions, el] of due) run(actions, null, el, { $event: null });
    }

    // Brings an element's bound text, attributes, styles and classes up to date.
    function bindings(el) {
      const scope = env(el);
      for (const b of json(el, "data-i-b", "__b")) {
        const v = tv(b.v, scope);
        if (b.k === "text") {
          const t = str(v);
          if (el.hasAttribute("data-i-roll")) rollText(el, t);
          else if (el.hasAttribute("data-i-swap")) swapText(el, t);
          else if (el.textContent !== t) el.textContent = t;
        } else if (b.k === "attr") {
          // ARIA states are "true" / "false"; other booleans follow HTML boolean attributes.
          const aria = /^aria-/i.test(b.n) && typeof v === "boolean";
          const s = aria ? String(v) : v === true ? "" : str(v);
          if (v === null || (v === false && !aria) || (URL_ATTRS.has(b.n) && !safeUrl(s)) || (b.n === "src" && el.hasAttribute("data-i-frame") && !frameOk(el, s))) el.removeAttribute(b.n);
          // Only when it changes: setting an iframe's `src` (or a media element's) again,
          // even to the same address, loads it again.
          else if (el.getAttribute(b.n) !== s) el.setAttribute(b.n, s);
          if (b.n === "value" || b.n === "checked") el[b.n] = b.n === "checked" ? truthy(v) : s;
        } else if (b.k === "var") {
          // As the server writes it: `initial` when there's no value, so an ancestor's
          // var of the same name never shows through, and a CSS-wide keyword on the
          // property itself, since it can't pass through a var.
          const css = v === null ? null : typeof v === "number" && b.px ? v + "px" : str(v);
          const keyword = css !== null && CSS_WIDE.test(css);
          if (b.p) el.style.removeProperty(b.p);
          el.style.setProperty(b.n, css === null || keyword ? "initial" : css);
          if (keyword && b.p) el.style.setProperty(b.p, css.trim());
          // Under a condition, the keyword picks the rule compiled for it: a token in data-i-kw.
          if (!b.p) {
            const id = b.n.replace(/^--i-/, ""), kw = (el.getAttribute("data-i-kw") ?? "").split(" ").filter((t) => t && !t.startsWith(id + "="));
            if (keyword) kw.push(`${id}=${css.trim().toLowerCase()}`);
            if (kw.length) el.setAttribute("data-i-kw", kw.join(" "));
            else el.removeAttribute("data-i-kw");
          }
        } else if (b.k === "opts") {
          // A select's options, from state: rebuilt when the array changes.
          if (v === b.prev) continue;
          b.prev = v;
          const keep = el.value;
          for (const o of [...el.options]) if (!o.hasAttribute("data-i-ph")) o.remove();
          for (const o of Array.isArray(v) ? v : []) {
            const obj = o !== null && typeof o === "object";
            const opt = document.createElement("option");
            opt.value = str(obj ? o.value : o);
            opt.textContent = str(obj ? (o.label ?? o.value) : o);
            opt.disabled = obj && truthy(o.disabled);
            el.append(opt);
          }
          el.value = keep;
        } else if (b.k === "class") {
          const prev = (b.prev ?? b.i).split(/\s+/).filter(Boolean);
          const next = str(v).split(/\s+/).filter(Boolean);
          el.classList.remove(...prev);
          el.classList.add(...next);
          b.prev = next.join(" ");
        }
      }
    }

    let watching = 0, pushed = 0, urlSetting = false;
    const set = (key, value) => {
      const previous = state[key];
      state = { ...state, [key]: value };
      update();
      root.dispatchEvent(new CustomEvent("irender:state", { bubbles: true, detail: { key, value, state } }));
      if (page.remember.includes(key)) {
        try {
          if (value === undefined) localStorage.removeItem(stored(key));
          else localStorage.setItem(stored(key), JSON.stringify(value));
        } catch {}
      }
      if (page.url.includes(key) && !urlSetting) writeUrl();
      const then = page.watch[key];
      if (then && !eq(previous ?? null, value ?? null)) {
        // A watch that keeps changing what it watches stops after a few rounds.
        if (watching >= 16) return console.warn(`irender: \`watch.${key}\` keeps changing state; stopped`);
        watching++;
        try { run(then, null, root, { $event: { key, value: value ?? null, previous: previous ?? null } }); }
        finally { watching--; }
      }
    };
    // The `url` keys into the hash, keeping its other fields: each change a step in the
    // history, except changes close together (typing), which replace the last.
    const writeUrl = () => {
      const q = hashParams();
      for (const key of page.url) {
        const v = state[key];
        if (eq(v ?? null, initial[key] ?? null)) q.delete(key);
        else q.set(key, toUrl(v));
      }
      const h = String(q), next = location.pathname + location.search + (h ? "#" + h : "");
      if (next === location.pathname + location.search + location.hash) return;
      const t = Date.now();
      try {
        if (t - pushed < 400) history.replaceState(history.state, "", next);
        else history.pushState(history.state, "", next);
      } catch {}
      pushed = t;
    };
    // Back, Forward, or the hash edited by hand: the keys follow it.
    if (page.url.length) {
      const follow = () => {
        // A link to a place on the page (`#faq`) isn't the keys': they stay as they are.
        if (!root.isConnected || (location.hash.length > 1 && !location.hash.includes("="))) return;
        urlSetting = true;
        try { for (const [k, v] of Object.entries(readUrl())) if (!eq(state[k] ?? null, v)) set(k, v); }
        finally { urlSetting = false; }
      };
      addEventListener("popstate", follow);
      addEventListener("hashchange", follow);
    }
    // Sets a field inside a key's value (`set_state` with a path, a `bind` to one): the
    // objects and lists on the way are copied with it changed, and made when missing (a
    // list for a number segment, otherwise an object).
    const setIn = (key, path, value) => {
      const put = (cur, i) => {
        if (i === path.length) return value;
        const seg = path[i];
        const idx = typeof seg === "number" && Number.isInteger(seg) && seg >= 0;
        if (!idx && typeof seg !== "string") return cur;
        if (seg === "__proto__" || seg === "constructor" || seg === "prototype") return cur;
        const base = Array.isArray(cur) ? [...cur] : cur !== null && typeof cur === "object" ? { ...cur } : idx ? [] : {};
        if (Array.isArray(base) && !idx) return cur;
        if (Array.isArray(base) && seg > base.length + 1000) return cur;
        base[seg] = put(base[seg] === undefined ? null : base[seg], i + 1);
        if (Array.isArray(base)) for (let j = 0; j < base.length; j++) if (base[j] === undefined) base[j] = null;
        return base;
      };
      set(key, put(state[key] ?? null, 0));
    };
    const emit = (el, name, detail) => el.dispatchEvent(new CustomEvent(name, { bubbles: true, detail }));

    // `push.subscribe` and `push.unsubscribe`, from any element: the events
    // `ui-push-opt-in` fires (`subscribe`, `unsubscribe`, `refused`, `failed`) fire on
    // it, and the call waits for their actions (telling the server) to finish.
    async function push(on, args, el) {
      const tell = (name, detail) => {
        const e = new CustomEvent(name, { bubbles: true, detail });
        el.dispatchEvent(e);
        return Promise.allSettled(e.__irenderRuns ?? []);
      };
      try {
        const r = "serviceWorker" in navigator ? await navigator.serviceWorker.getRegistration().catch(() => null) : null;
        const had = (await r?.pushManager?.getSubscription().catch(() => null)) ?? null;
        const drop = async (s) => {
          await tell("unsubscribe", { endpoint: s.endpoint, subscription: s.toJSON() });
          await s.unsubscribe().catch(() => {});
        };
        if (!on) {
          if (had) await drop(had);
        } else {
          const key = str(args.publicKey ?? "");
          if (!key) throw new Error("push.subscribe needs `publicKey`");
          if (!("Notification" in window) || !r?.pushManager) throw new Error("Pushes need the app's service worker");
          if ((await Notification.requestPermission()) !== "granted") return void (await tell("refused", {}));
          const bytes = Uint8Array.from(atob(key.replace(/-/g, "+").replace(/_/g, "/").padEnd(Math.ceil(key.length / 4) * 4, "=")), (c) => c.charCodeAt(0));
          const was = had?.options?.applicationServerKey ? new Uint8Array(had.options.applicationServerKey) : null;
          // Made under another key: the server's pushes can't reach it, so it's swapped.
          const same = !was || (was.length === bytes.length && was.every((x, i) => x === bytes[i]));
          if (had && !same) await drop(had);
          const sub = (had && same ? had : null) ?? (await r.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: bytes }));
          await tell("subscribe", { subscription: sub.toJSON(), endpoint: sub.endpoint, topics: Array.isArray(args.topics) ? args.topics : [] });
        }
      } catch (error) {
        await tell("failed", { error: String(error?.message ?? error) });
      }
      // `ui-push-opt-in`s on the page look again.
      document.dispatchEvent(new CustomEvent("irender:push"));
    }

    // `event` is null for `mount` actions. `extra`: names in scope for these actions only,
    // such as `response` in a submit's `on_success`. `burst`: which run of the event's
    // actions this is, for `debounce`; nested lists share their event's. False when a
    // `debounce` stopped it.
    async function run(actions, event, el, extra, burst) {
      if (!burst) {
        const n = (bursts.get(actions) || 0) + 1;
        bursts.set(actions, n);
        burst = { actions, n };
      }
      const val = (t) => tv(t, extra ? { ...env(el), ...extra } : env(el));
      const values = (m) => Object.fromEntries(Object.entries(m).map(([k, v]) => [k, val(v)]));
      for (const a of actions) {
        if (a.w && !truthy(val(a.w))) {
          // Skipped, but the browser still mustn't submit the form or follow the link itself.
          if (a.a === "submit" || a.a === "nav" || a.a === "download") event?.preventDefault();
          continue;
        }
        if (a.a === "set" && a.kp) {
          setIn(a.k, a.kp.map(val), val(a.v));
        } else if (a.a === "set") {
          set(a.k, val(a.v));
        } else if (a.a === "nav") {
          event?.preventDefault();
          const url = str(val(a.u));
          if (safeUrl(url)) location.assign(url);
        } else if (a.a === "download") {
          event?.preventDefault();
          const url = str(val(a.u));
          if (!url || !safeUrl(url)) continue;
          const headers = {};
          for (const [k, v] of Object.entries(a.h ? values(a.h) : {})) if (v !== null && v !== undefined) headers[k.toLowerCase()] = str(v);
          let response;
          try {
            const { name, status } = await saved(url, "n" in a ? str(val(a.n)) : "", { headers });
            response = { ok: true, status, name, error: null, opened: false };
            emit(el, "irender:downloaded", { url, name });
          } catch (error) {
            // Not readable from here (CORS, no connection): opened in a new tab, as a link
            // would be. An error answer isn't: that tab would only show the error.
            const status = error?.status ?? 0;
            if (!status) window.open(url, "_blank", "noopener");
            response = { ok: false, status, name: null, error: String(error?.message ?? error), opened: !status };
            emit(el, "irender:error", { error: String(error) });
          }
          const then = response.ok ? a.ok : a.err;
          if (then && (await run(then, null, el, { ...extra, response }, burst)) === false) return false;
        } else if (a.a === "submit") {
          event?.preventDefault();
          // `bw`: one value sent as it is (a bare list, say); `b`: an object field by field.
          const body = "bw" in a ? val(a.bw) : values(a.b);
          let url = str(val(a.e));
          const init = { method: a.m, headers: { accept: "application/json" } };
          for (const [k, v] of Object.entries(a.h ? values(a.h) : {})) if (v !== null && v !== undefined) init.headers[k.toLowerCase()] = str(v);
          if (a.m === "GET") {
            const q = String(new URLSearchParams(Object.entries(body && typeof body === "object" && !Array.isArray(body) ? body : {}).map(([k, v]) => [k, str(v)])));
            if (q) url += (url.includes("?") ? "&" : "?") + q;
          } else {
            init.headers["content-type"] = "application/json";
            init.body = JSON.stringify(body);
          }
          try {
            const res = await fetch(url, init);
            const type = res.headers.get("content-type") || "";
            const data = type.includes("json") ? await res.json() : await res.text();
            if (a.into) set(a.into, data);
            // Saved: the records it changed are fetched again (`ui-data-source`s, in the UI kit).
            if (a.inv && res.ok) {
              for (const [name, ids] of Object.entries(values(a.inv))) {
                window.__irenderData?.invalidate(name, ids === true || ids == null ? null : Array.isArray(ids) ? ids : [ids]);
              }
            }
            emit(el, "irender:submitted", { ok: res.ok, status: res.status, data });
            const then = res.ok ? a.ok : a.err;
            if (then && (await run(then, null, el, { ...extra, response: { ok: res.ok, status: res.status, data, error: null } }, burst)) === false) return false;
          } catch (error) {
            emit(el, "irender:error", { error: String(error) });
            if (a.err && (await run(a.err, null, el, { ...extra, response: { ok: false, status: 0, data: null, error: String(error) } }, burst)) === false) return false;
          }
        } else if (a.a === "call" && (a.n === "push.subscribe" || a.n === "push.unsubscribe")) {
          await push(a.n === "push.subscribe", values(a.args), el);
        } else if (a.a === "call") {
          // A kit's own calls (`flow.fit`, `map.center`: a namespace a kit registered) go to
          // the kit as `irender:kit-call`, so the host's `irender:call` sees only its own.
          const ns = a.n.includes(".") ? a.n.slice(0, a.n.indexOf(".")) : null;
          const kit = ns !== null && (window.__irenderKitCalls ||= new Set()).has(ns);
          // A handler that works on (a kit's `push.unsubscribe`, a host's save) hands its
          // promise to `wait`, and the actions after this one wait for it.
          const waits = [];
          emit(el, kit ? "irender:kit-call" : "irender:call", { name: a.n, args: values(a.args), state, wait: (p) => waits.push(p) });
          if (waits.length) await Promise.allSettled(waits);
        } else if (a.a === "wait") {
          await sleep(a.ms);
        } else if (a.a === "debounce") {
          // A newer run of the same event's actions has started: this one stops here.
          await sleep(a.ms);
          if (bursts.get(burst.actions) !== burst.n) return false;
        } else if (a.a === "prevent") {
          event?.preventDefault();
        } else if (a.a === "seq") {
          if ((await run(a.l, event, el, extra, burst)) === false) return false;
        } else if (a.a === "repeat") {
          for (let i = 0; a.t === undefined || i < a.t; i++) {
            // Not while the tab is hidden; it goes on when it's shown again.
            while (document.visibilityState === "hidden" && el.isConnected) await new Promise((r) => document.addEventListener("visibilitychange", r, { once: true }));
            if (!el.isConnected || !root.isConnected || (a.wh && !truthy(val(a.wh)))) break;
            if (i > 0) {
              await sleep(a.every);
              if (!el.isConnected || !root.isConnected || (a.wh && !truthy(val(a.wh)))) break;
            }
            if ((await run(a.l, null, el, extra, burst)) === false) return false;
          }
        }
      }
    }
    const bursts = new WeakMap();
    const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
    // `$event` for an event: what a component's event says (its detail); the key for the
    // browser's keyboard events, and the control's value for `input` and `change`; null
    // for the browser's others, whose `detail` (a click count) isn't the page's to read.
    const eventDetail = (e) => {
      if (e instanceof CustomEvent) return e.detail ?? null;
      if (e instanceof KeyboardEvent) return { key: e.key, code: e.code, shift: e.shiftKey, ctrl: e.ctrlKey, alt: e.altKey, meta: e.metaKey, repeat: e.repeat };
      const t = e.target;
      if ((e.type === "input" || e.type === "change") && t && "value" in t) return { value: t.value, checked: !!t.checked };
      return null;
    };

    // Server-rendered list items already match the initial state. A keyed list's are
    // replaced by template items on the first update instead, so that they can be kept
    // later: the server folded their `item` into plain text. Removed before wiring, so
    // their `mount` actions don't run twice.
    for (const el of all("[data-i-list]")) {
      const cfg = json(el, "data-i-list", "__l");
      if (!cfg.k) el.__items = tv(cfg.v, env(el));
      else while (el.firstElementChild.nextSibling) el.firstElementChild.nextSibling.remove();
    }
    const wiring = now();
    measure("state", t0);
    wire(root);
    measure("wire", wiring);

    // What reads the clock (`now()`, `relative(d)`, a date in a zone) follows it: once a
    // second, while the page is shown, those elements' bindings are worked out again.
    if (all("[data-i-clock]").length || root.querySelector("template")?.content) {
      const tick = setInterval(() => {
        if (!root.isConnected) return clearInterval(tick);
        if (document.visibilityState === "hidden") return;
        for (const el of all("[data-i-clock]")) bindings(el);
      }, 1000);
    }

    // Host apps can read and write state: root.__irender.set("qty", 3)
    root.__irender = { get state() { return state; }, set };
    const first = now();
    update();
    measure("update", first);
    // The page's own events.
    const pageRun = (name) => page.on[name] && root.isConnected && run(page.on[name], null, root, { $event: null });
    if (page.on.visible || page.on.hidden)
      document.addEventListener("visibilitychange", () => pageRun(document.visibilityState === "hidden" ? "hidden" : "visible"));
    if (page.on.online) addEventListener("online", () => pageRun("online"));
    if (page.on.offline) addEventListener("offline", () => pageRun("offline"));
    // The page's keys, wherever the focus is.
    for (const k of ["keydown", "keyup"])
      if (page.on[k]) document.addEventListener(k, (e) => root.isConnected && run(page.on[k], e, root, { $event: eventDetail(e) }));
    pageRun("mount");
    measure("mount", t0);
  }

  const init = () => document.querySelectorAll("[data-i-root]").forEach(mount);
  // Starts the roots in `el`, e.g. a fragment rendered on the server and inserted later.
  window.__irender.mount = (el) => [...(el.matches?.("[data-i-root]") ? [el] : []), ...el.querySelectorAll("[data-i-root]")].forEach(mount);
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
})();
