// irender-ui-kit: the `ui-data-table` behaviour. The server renders every row; this
// sorts, filters, searches and pages them by moving and hiding the rendered rows, so
// what's inside a cell keeps its DOM. It also keeps the selection, the expanded rows,
// hidden columns, formatted values, summaries, the toolbar and the footer up to date.
// It groups rows under header rows (`groupBy`), lays columns out as moved and resized
// (`bindColumns`), and exports what passes as CSV. Everything it writes is textContent,
// never HTML, apart from its own icons.
(window.__irenderBehaviors ||= {})["ui-data-table"] = (el, api) => {
  const cfg = api.config, B = cfg.bind;
  // Elements of this table, not of a table inside one of its rows.
  const $$ = (s) => [...el.querySelectorAll(s)].filter((n) => n.closest("[data-i-x=ui-data-table]") === el);
  const $ = (s) => $$(s)[0] ?? null;
  const body = $("[data-dt-body]");
  const cols = cfg.columns, byKey = new Map(cols.map((c) => [c.key, c]));
  // Interface text in the document's words (its `labels`), by the English.
  const L = (text, vars) => window.__irender.label(text, vars);
  // Right to left, Left and Right swap: the next one is on the left.
  const side = (k) => (getComputedStyle(el).direction === "rtl" ? { ArrowLeft: "ArrowRight", ArrowRight: "ArrowLeft" }[k] ?? k : k);
  // Along the line: 1, or -1 on a right-to-left page, where it runs leftward.
  const along = () => (getComputedStyle(el).direction === "rtl" ? -1 : 1);

  const lead = (cfg.selectable ? 1 : 0) + (cfg.detail ? 1 : 0);

  // ---- values
  const isNum = (v) => typeof v === "number" || (typeof v === "string" && v.trim() !== "" && !isNaN(v));
  const isObj = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
  const blank = (v) => v === null || v === undefined || v === "";
  const looksLikeDate = (v) => typeof v === "string" && /^\d{4}-\d{2}/.test(v) && !isNaN(Date.parse(v));
  const dateOnly = (v) => typeof v === "string" && /^\d{4}-\d{2}-\d{2}$/.test(v);
  const clockTime = (v) => typeof v === "string" && /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(:\d{2}(\.\d+)?)?$/.test(v);
  // `timeZone`: a day starts at midnight on that zone's clock (else the viewer's), and a
  // time with no offset is that clock's. (`resolve` is defined below, before any call.)
  const zone = () => (cfg.timeZone ? window.__irenderZones?.valid(resolve(cfg.timeZone)) : null);
  const instants = new Map();
  const instant = (v) => {
    const z = zone(), k = `${z}|${v}`;
    if (instants.has(k)) return instants.get(k);
    let at;
    if (!dateOnly(v) && !clockTime(v)) at = Date.parse(v);
    else if (!z) at = new Date(dateOnly(v) ? v + "T00:00" : v).getTime();
    // (The zone's clock is to the minute; the seconds are added after.)
    else at = Date.parse(window.__irenderZones.toMoment(dateOnly(v) ? v + "T00:00" : v.slice(0, 16), z)) + Date.parse(`1970-01-01T00:00${v.slice(16)}Z`);
    if (instants.size > 5000) instants.clear();
    instants.set(k, at);
    return at;
  };
  // The day a time falls on, there.
  const dayOf = (v) => {
    const z = zone(), ms = instant(v);
    if (z) return window.__irenderZones.clock(ms, z).slice(0, 10);
    const d = new Date(ms);
    return `${String(d.getFullYear()).padStart(4, "0")}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  };
  const nextDay = (b) => new Date(Date.parse(b) + 864e5).toISOString().slice(0, 10);
  const at = (r, f) => String(f).split(".").reduce((x, k) => (x !== null && typeof x === "object" ? x[k] : undefined), r);
  const fieldValue = at; // for where `at` is a position
  const fold = (s) => String(s ?? "").normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
  const keyOf = (v) => JSON.stringify(v ?? null);
  // A locale `Intl` takes, or undefined (the browser's) for none or one it can't read
  // (`en--US`), which would otherwise throw and stop the table. `en_US` is read as `en-US`,
  // as the server's formatting reads it.
  const validLocale = (l) => {
    if (!l || typeof l !== "string") return undefined;
    try {
      return Intl.getCanonicalLocales(l.replace(/_/g, "-"))[0];
    } catch {
      return undefined;
    }
  };
  const tableLocale = validLocale(cfg.locale);
  // A column formats, edits and filters in its own locale (`en-US` money in an `en-IN`
  // table), else the table's.
  const localeOf = (c) => validLocale(c?.locale) ?? tableLocale;
  const num = (n) => Number(n).toLocaleString(tableLocale);
  const text = (v) => (blank(v) ? "" : typeof v === "object" ? JSON.stringify(v) : String(v));

  // Filters use ui-chart's `filter` conditions (`matches` in chart.js), so the same
  // object filters a table and a chart. Two additions: a list-valued field (tags)
  // matches when any of its values does, and a date-only `to` takes in the whole day.
  const same = (a, b) =>
    a === b || (!blank(a) && !blank(b) && typeof a !== "object" && typeof b !== "object" && String(a) === String(b));
  const cmp = (a, b) => {
    if (isNum(a) && isNum(b)) return Number(a) - Number(b);
    // A day against a time is the day's midnight, there; alike, they compare as they are.
    if (looksLikeDate(a) && looksLikeDate(b)) return dateOnly(a) === dateOnly(b) && clockTime(a) === clockTime(b) ? Date.parse(a) - Date.parse(b) : instant(a) - instant(b);
    return String(a ?? "").localeCompare(String(b ?? ""), tableLocale, { numeric: true, sensitivity: "base" });
  };
  const OPS = {
    from: (v, b) => cmp(v, b) >= 0,
    to: (v, b) => (looksLikeDate(v) && !dateOnly(v) && dateOnly(b) ? instant(v) < instant(nextDay(b)) : cmp(v, b) <= 0),
    gt: (v, b) => cmp(v, b) > 0,
    gte: (v, b) => cmp(v, b) >= 0,
    lt: (v, b) => cmp(v, b) < 0,
    lte: (v, b) => cmp(v, b) <= 0,
    contains: (v, b) => fold(v).includes(fold(b)),
  };
  function matches(v, c, field) {
    if (blank(c)) return true;
    if (Array.isArray(v)) return !v.length ? matches(null, c, field) || (Array.isArray(c) && !c.length) : v.some((x) => matches(x, c, field));
    if (Array.isArray(c)) return !c.length || c.some((x) => same(v, isObj(x) ? x[field] : x));
    if (!isObj(c)) return same(v, c);
    if (Object.hasOwn(c, "not")) return blank(c.not) || !matches(v, c.not, field);
    // `{ empty: true }`: no value; `{ empty: false }`: any value.
    if (Object.hasOwn(c, "empty")) return blank(c.empty) || (c.empty ? blank(v) : !blank(v));
    const ops = Object.keys(c).filter((k) => Object.hasOwn(OPS, k));
    if (!ops.length) return same(v, c[field]);
    return ops.every((k) => blank(c[k]) || (!blank(v) && OPS[k](v, c[k])));
  }
  const active = (c) => !blank(c) && !(Array.isArray(c) && !c.length) && !(isObj(c) && Object.values(c).every(blank));

  // ---- props that use state, resolved against it (and the list item the table is in)
  const env = () => {
    const s = api.scope();
    return s ? { ...api.state, ...s } : api.state;
  };
  // Values with nothing to resolve come back as they are, so static rows keep their
  // identity and `bindView` settles.
  const live = (v) => (Array.isArray(v) ? v.some(live) : isObj(v) && (("$irender" in v && Object.keys(v).length === 1) || Object.values(v).some(live)));
  const resolve = (v) => {
    if (!live(v)) return v;
    if (Array.isArray(v)) return v.map(resolve);
    if ("$irender" in v && Object.keys(v).length === 1) return window.__irender.evaluate(v.$irender, env());
    return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, resolve(x)]));
  };
  const rows = () => {
    const r = resolve(cfg.rows);
    return Array.isArray(r) ? r : [];
  };
  // Group rows from the API (grouped rows from `url`), keyed by their group's value.
  const groupRowSet = new WeakSet();
  const isGroupRow = (r) => isObj(r) && groupRowSet.has(r);
  // After a group's rows loaded so far, a row that loads the next batch.
  const moreRows = new Map(); // group key → its "load more" row
  const isMoreRow = (r) => isObj(r) && r.__moreFor !== undefined && moreRows.get(r.__moreFor) === r;
  // Rows that are data: not a group's, nor a "load more".
  const isDataRow = (r) => !isGroupRow(r) && !isMoreRow(r);
  const rowKey = (r, i) => {
    if (isGroupRow(r)) return "\u0000group:" + keyOf(r.__value);
    if (isMoreRow(r)) return "\u0000more:" + r.__moreFor;
    const k = isObj(r) ? at(r, cfg.rowKey) : undefined;
    return blank(k) ? i : k;
  };

  // ---- view state: in state when bound, here otherwise
  const local = {
    sort: cfg.sort ?? null,
    filters: cfg.filters ?? {},
    search: cfg.searchText ?? "",
    page: 1,
    selection: [],
    groupBy: undefined,
    columns: null,
  };
  let size = cfg.pageSize;
  // `pages`, `more`, `scroll` or `none`; with `more` and `scroll`, how many rows are
  // revealed so far.
  const mode = cfg.paging;
  let loaded = size;
  const remote = cfg.url != null;
  // Rows joined to the records they name (`expand`, data.js): only the rows drawn are
  // joined, so only their ids are asked for; they're drawn again as records arrive.
  const D = cfg.expand ? window.__irenderData : null;
  let joins = 0;
  const joined = (r) => (D && isDataRow(r) ? D.join(r, cfg.expand) : r);
  // Joined with the records already fetched, asking for none: for an export of every row.
  const kept = (r) => (D && isDataRow(r) ? D.join(r, cfg.expand, false) : r);
  // Rows that can be picked: data rows, and with `selectable` as an expression over
  // `row`, the ones it allows. Worked out once a row each time the table is drawn.
  let okRows = new WeakMap(), okEnv = null;
  const allows = (r) => {
    let v;
    try {
      v = window.__irender.evaluate(cfg.selectWhen, { ...(okEnv ??= env()), row: joined(r) });
    } catch {
      return false;
    }
    return !(v == null || v === false || v === 0 || v === "" || Number.isNaN(v));
  };
  const canSelect = (r) => {
    if (!isDataRow(r)) return false;
    if (cfg.selectWhen == null) return true;
    if (!isObj(r)) return allows(r);
    if (!okRows.has(r)) okRows.set(r, allows(r));
    return okRows.get(r);
  };
  // A field of a joined record (`owner.name`), read through the join wherever rows are
  // searched, filtered, sorted or grouped by it: every row's records are asked for then,
  // not only the ones drawn, and the rows are sorted again as they arrive.
  const viaJoin = (f) => !!D && isObj(cfg.expand) && Object.hasOwn(cfg.expand, String(f ?? "").split(".")[0]);
  const val = (r, f) => (viaJoin(f) && isDataRow(r) ? at(joined(r), f) : at(r, f));
  if (D) {
    const used = D.reads(cfg.expand);
    D.on((names) => used.some((n) => names.has(n)) && el.isConnected && (joins++, apply()));
  }
  const hidden = new Set(cols.filter((c) => c.hidden).map((c) => c.key));
  const expanded = new Set();
  const get = (name) => {
    const v = B[name] ? api.state[B[name]] : undefined;
    return v ?? local[name];
  };
  function put(name, v) {
    local[name] = v;
    if (B[name]) api.set(B[name], v);
    else apply();
  }
  const selection = () => {
    const s = get("selection");
    return Array.isArray(s) ? s : [];
  };
  const filters = () => (isObj(get("filters")) ? get("filters") : {});

  // `field`, `-field`, `{ field, order }` or a list, as [{ field, desc }].
  const sortList = (s) =>
    (Array.isArray(s) ? s : blank(s) ? [] : [s]).map((k) =>
      isObj(k) ? { field: String(k.field), desc: k.order === "desc" }
      : String(k).startsWith("-") ? { field: String(k).slice(1), desc: true }
      : { field: String(k), desc: false });
  const sortValue = (list) => {
    const out = list.map((k) => (k.desc ? "-" : "") + k.field);
    return out.length === 0 ? null : out.length === 1 ? out[0] : out;
  };

  // ---- formatting
  const formats = new Map();
  function fmt(c, v) {
    if (c.edit?.type === "select" && Array.isArray(c.edit.options)) {
      // A choice shows its label.
      const o = c.edit.options.find((o) => isObj(o) && o.value === v);
      if (o) return text(o.label ?? o.value);
    }
    if (blank(v) || !c.format) return text(v);
    const loc = localeOf(c);
    if (c.format === "date" || c.format === "datetime") {
      // `timeZone`: moments shown on that zone's clock, with its name, and a time with no
      // offset (`2026-03-01T09:30`) taken as that clock's.
      const z = cfg.timeZone ? window.__irenderZones?.valid(resolve(cfg.timeZone)) : null;
      const clockTime = z && !dateOnly(v) && typeof v === "string" && /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(:\d{2})?$/.test(v);
      const d = new Date(clockTime ? window.__irenderZones.toMoment(v.slice(0, 16), z) : v);
      if (isNaN(d)) return text(v);
      const key = c.key + (dateOnly(v) ? ":utc" : z ? `:${z}` : "");
      if (!formats.has(key)) {
        const o = c.format === "date" ? { dateStyle: "medium" } : { dateStyle: "medium", timeStyle: "short" };
        // A plain date is midnight UTC; shown in UTC it stays the same day everywhere.
        if (dateOnly(v)) o.timeZone = "UTC";
        else if (z) Object.assign(o, { timeZone: z }, c.format === "datetime" ? { timeZoneName: "short" } : {});
        // `dateStyle` doesn't take a zone's name: the parts it stands for do.
        if (o.timeZoneName) Object.assign(o, { dateStyle: undefined, timeStyle: undefined, year: "numeric", month: "short", day: "numeric", hour: "numeric", minute: "2-digit" });
        formats.set(key, new Intl.DateTimeFormat(loc, o));
      }
      return formats.get(key).format(d);
    }
    if (!isNum(v)) return text(v);
    if (!formats.has(c.key)) {
      const o = c.format === "currency" ? { style: "currency", currency: c.currency || "USD" } : c.format === "percent" ? { style: "percent" } : {};
      if (c.decimals != null) o.minimumFractionDigits = o.maximumFractionDigits = Math.max(0, Math.min(20, c.decimals));
      formats.set(c.key, new Intl.NumberFormat(loc, o));
    }
    return formats.get(c.key).format(Number(v));
  }
  const SUM = {
    sum: (vs) => vs.reduce((a, b) => a + b, 0),
    avg: (vs) => (vs.length ? vs.reduce((a, b) => a + b, 0) / vs.length : null),
    min: (vs) => (vs.length ? Math.min(...vs) : null),
    max: (vs) => (vs.length ? Math.max(...vs) : null),
  };

  // ---- the rows that pass, in order
  const searchFields = Array.isArray(cfg.searchFields) ? cfg.searchFields : cols.map((c) => c.field).filter(Boolean);
  // Every condition but the one on `skip` (a select filter counts its options this way).
  let outside = null; // `filter`, resolved once per apply
  function passes(r, skip) {
    if (isObj(outside)) for (const [f, c] of Object.entries(outside)) if (!matches(val(r, f), c, f)) return false;
    for (const [k, c] of Object.entries(filters())) {
      if (k === skip) continue;
      const f = byKey.get(k)?.field ?? k;
      if (!matches(val(r, f), c, f)) return false;
    }
    const q = fold(get("search")).trim();
    if (q && !q.split(/\s+/).every((w) => searchFields.some((f) => fold(text(val(r, f))).includes(w)))) return false;
    return true;
  }
  // Two rows by the sort keys; blanks go last either way.
  function cmpRows(keys, r, s) {
    for (const { field, desc } of keys) {
      const x = val(r, field), y = val(s, field);
      if (blank(x) || blank(y)) {
        if (blank(x) !== blank(y)) return blank(x) ? 1 : -1;
        continue;
      }
      const c = cmp(x, y);
      if (c) return desc ? -c : c;
    }
    return 0;
  }
  function view(data) {
    const idx = [];
    data.forEach((r, i) => passes(r) && idx.push(i));
    const keys = sortList(get("sort"));
    if (keys.length) idx.sort((a, b) => cmpRows(keys, data[a], data[b]) || a - b);
    return idx;
  }

  // ---- nested rows: the open ones flattened into the order shown, with each row's
  // depth, whether it has children and is open, and its parent's index.
  const tree = cfg.tree;
  let meta = [], treeVersion = 0, treeCache = null, byParent = new Map();
  const kids = new Map(), kidsLoading = new Set(), kidsFailed = new Set();
  // Groups from the API: how many rows each has, and whether all have loaded.
  const kidsMore = new Map();
  // Rows opened (or, with `expanded`, closed) by hand.
  const toggled = new Set();
  const isOpen = (k) => (tree.all ? !toggled.has(k) : toggled.has(k));
  function childrenOf(r, i) {
    const k = keyOf(rowKey(r, i));
    if (kids.has(k)) return kids.get(k);
    if (tree.parent) return byParent.get(k) ?? null;
    const c = isObj(r) ? at(r, tree.field) : null;
    return Array.isArray(c) ? c : null;
  }
  // Children still to load: the row says it has some (`children: true`, or
  // `hasChildren: true`) and `childrenUrl` will give them.
  const lazy = (r, i) => isObj(r) && !kids.has(keyOf(rowKey(r, i))) && (isGroupRow(r) || (tree.url != null && (at(r, tree.field) === true || r.hasChildren === true)));
  function flatTree(base, q) {
    const sig = [base, q, treeVersion];
    if (treeCache && treeCache.sig.every((x, n) => x === sig[n])) return treeCache;
    let roots = base;
    if (tree.parent) {
      // Flat rows: a row whose parent is missing is a root.
      const known = new Set(base.map((r, i) => keyOf(rowKey(r, i))));
      byParent = new Map();
      roots = [];
      for (const r of base) {
        const p = isObj(r) ? at(r, tree.parent) : null;
        if (blank(p) || !known.has(keyOf(p))) roots.push(r);
        else byParent.has(keyOf(p)) ? byParent.get(keyOf(p)).push(r) : byParent.set(keyOf(p), [r]);
      }
    }
    // While filtering, a row shows when it or a row under it passes, and rows with
    // matches under them open.
    const filtering = !remote && (Object.values(filters()).some(active) || !!String(get("search") ?? "").trim() || (isObj(outside) && Object.values(outside).some(active)));
    const keep = new Map();
    const kept = (r) => {
      if (!filtering) return true;
      if (keep.has(r)) return keep.get(r);
      keep.set(r, false);
      const v = passes(r) || (childrenOf(r) ?? []).some(kept);
      keep.set(r, v);
      return v;
    };
    const keys = sortList(get("sort"));
    const out = [], info = [];
    const walk = (list, depth, parent) => {
      let rows = list.filter(kept);
      // Siblings sort among themselves; the server already sorted remote top rows.
      if (keys.length && !(remote && depth === 0)) rows = rows.map((r, n) => [r, n]).sort(([a, n], [b, m]) => cmpRows(keys, a, b) || n - m).map(([r]) => r);
      for (const r of rows) {
        const i = out.length;
        out.push(r);
        const k = keyOf(rowKey(r, i)), ch = childrenOf(r, i);
        const has = (ch?.length ?? 0) > 0 || lazy(r, i);
        // Open, and with its rows (or loading them): Expand all doesn't load rows.
        const open = has && (isOpen(k) || (filtering && (ch ?? []).some(kept))) && (!!ch || kidsLoading.has(k) || !lazy(r, i));
        info.push({ depth, has, open, parent, loading: kidsLoading.has(k), failed: kidsFailed.has(k) });
        if (open && ch) walk(ch, depth + 1, i);
        // A group from the API with more rows than it has loaded: a row to load them.
        if (open && ch && isGroupRow(r) && kidsMore.get(k)?.done === false) {
          if (!moreRows.has(k)) moreRows.set(k, { __moreFor: k });
          out.push(moreRows.get(k));
          info.push({ depth: depth + 1, has: false, open: false, parent: i, loading: kidsLoading.has(k), failed: kidsFailed.has(k) });
        }
      }
    };
    walk(roots, 0, -1);
    treeCache = { sig, rows: out, meta: info };
    return treeCache;
  }
  function toggleNode(i, want) {
    const r = data[i], m = meta[i];
    if (!m?.has) return;
    want ??= !m.open;
    if (want === m.open) return;
    const k = keyOf(rowKey(r, i));
    if (tree.all !== want) toggled.add(k);
    else toggled.delete(k);
    treeVersion++;
    if (want && lazy(r, i) && !kidsLoading.has(k)) loadChildren(r, i, k);
    apply();
  }
  // `more`: the next batch of a group's rows, after those loaded.
  // Every row open (those whose rows would have to load stay closed), or every one closed.
  function openAll(open) {
    tree.all = open;
    toggled.clear();
    treeVersion++;
    apply();
    announce(open ? L("All rows expanded") : L("All rows collapsed"));
  }
  async function loadChildren(r, i, k, more = false) {
    kidsLoading.add(k);
    kidsFailed.delete(k);
    const had = more ? kids.get(k) ?? [] : [];
    try {
      let u, p, batched = false;
      if (isGroupRow(r)) {
        // A group's rows: the table's query, for that group, a batch at a time.
        const q = remoteQuery();
        u = q.url;
        p = queryParams(q);
        p.set("group", typeof r.__value === "object" ? JSON.stringify(r.__value) : text(r.__value));
        if (mode !== "none" && size > 0) {
          batched = true;
          p.set("offset", String(had.length));
          p.set("limit", String(size));
        }
      } else {
        u = text(resolve(tree.url));
        p = new URLSearchParams({ parent: text(rowKey(r, i)) });
        const sort = sortValue(sortList(get("sort")));
        if (sort) p.set("sort", Array.isArray(sort) ? sort.join(",") : sort);
      }
      if (!okUrl(u)) throw new Error("url");
      const res = await fetch(u + (u.includes("?") ? "&" : "?") + p, { headers: { accept: "application/json" } });
      if (!res.ok) throw new Error(String(res.status));
      const answer = await res.json();
      const batch = Array.isArray(answer) ? answer : Array.isArray(answer?.rows) ? answer.rows : [];
      const rows = had.concat(batch);
      kids.set(k, rows);
      // Rows loaded under a picked row are picked too.
      if (cascading() && (groupsPicked.has(k) || selection().some((x) => keyOf(x) === k))) {
        treeVersion++;
        toggleRows([rowKey(r, i)], true);
      }
      if (isGroupRow(r)) {
        // The group's total: the answer's, else the group's count.
        const total = Number.isFinite(answer?.total) ? answer.total : Number.isFinite(Number(r.count)) ? Number(r.count) : null;
        const done = !batched || batch.length < size || (total !== null && rows.length >= total);
        kidsMore.set(k, { total, done });
        if (more) announce(L(["{n} more row loaded", "{n} more rows loaded"], { n: batch.length }));
      }
    } catch {
      // A batch after the first that failed: the rows loaded stay, and it can be tried again.
      if (more) {
        kidsFailed.add(k);
        kidsLoading.delete(k);
        treeVersion++;
        return apply();
      }
      // Closed again, so opening it retries.
      kidsFailed.add(k);
      if (tree.all) toggled.add(k);
      else toggled.delete(k);
    }
    kidsLoading.delete(k);
    treeVersion++;
    apply();
  }

  // ---- the DOM's rows: each row's nodes (its <tr> and detail row), by row index.
  // A listed table (virtual or remote) numbers its rows by their place in `shown`.
  const indexOf = (tr) => {
    const n = Number(tr.getAttribute("data-dt-row"));
    return cfg.listed ? shown[n] : n;
  };
  function groups() {
    const out = new Map();
    let cur = null;
    for (const n of [...body.childNodes]) {
      if (n.nodeType === 1 && n.hasAttribute("data-dt-row")) {
        cur = [n];
        out.set(indexOf(n), cur);
      } else if (n.nodeType === 1 && n.hasAttribute("data-dt-group")) cur = null;
      else if (cur) cur.push(n);
    }
    return out;
  }
  const rowEl = (g) => g[0];
  const detailEl = (g) => g.find((n) => n.nodeType === 1 && n.hasAttribute("data-dt-detail"));

  // ---- apply: the whole view, from the state
  let edit = null, problemsOnly = false, everyRow = null, viewAll = null;
  let shown = [], filtered = [], data = [], lastView = null, lastCount = null, lastClicked = null;
  const ARROW = '<svg width="12" height="12" style="width:calc(12px * var(--size-icon, 1));height:calc(12px * var(--size-icon, 1))" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 13V3M4 7l4-4 4 4"/></svg>';
  const BOTH = '<svg width="12" height="12" style="width:calc(12px * var(--size-icon, 1));height:calc(12px * var(--size-icon, 1))" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 6l3-3 3 3M5 10l3 3 3-3"/></svg>';

  let applies = 0, page = 1, pages = 1, query = null, viewOf = null, listSig = null, listData = null, listStart = 0;
  // Grouped rows: the groups in order (`{ key, value, rows }`), and the lines they make,
  // header and rows, that paging counts (`{ g }` or `{ i }`).
  let groupList = null, entries = null;
  function apply() {
    applies++;
    okRows = new WeakMap();
    okEnv = null;
    syncColumns();
    outside = resolve(cfg.filter);
    page = Math.max(1, Math.trunc(Number(get("page")) || 1));
    // New filters, search or sort start again from the first batch, at the top (and a
    // new zone, which moves where days start).
    const q = JSON.stringify([get("sort"), filters(), get("search"), outside, zone()]);
    if (q !== query) {
      if (query !== null && mode !== "pages") {
        loaded = size;
        scroller.scrollTop = 0;
      }
      query = q;
    }
    if (remote) sync();
    const base = remote ? R.rows : rows();
    if (tree) {
      // Nested rows come flattened, already filtered and sorted.
      const t = flatTree(base, q);
      data = t.rows;
      meta = t.meta;
      if (viewOf?.data !== data) {
        filtered = data.map((_, i) => i);
        viewOf = { data, q };
      }
    } else {
      data = base;
      // The server sorted and filtered remote rows; local ones are sorted and filtered
      // here, again only when the rows or the query change.
      // Joined records arriving can change the order and what passes.
      const vq = D ? q + "\u0000" + joins : q;
      if (viewOf?.data !== data || viewOf.q !== vq) {
        filtered = remote ? data.map((_, i) => i) : view(data);
        viewOf = { data, q: vq };
      }
      // Editable: only the rows with something wrong, while that's asked for (and the one
      // being put right).
      if (edit) {
        edit.check();
        everyRow ??= filtered;
        if (viewAll !== viewOf) (viewAll = viewOf), (everyRow = filtered);
        if (!edit.problems()) problemsOnly = false;
        filtered = problemsOnly ? everyRow.filter((i) => edit.wrong(keyOf(rowKey(data[i], i)))) : everyRow;
      }
    }
    // Grouped: the rows under a header row per group, the folded groups' rows left out.
    const gf = groupField();
    if (gf && (!cfg.listed || cfg.groupListed) && !tree) {
      const byGroup = new Map();
      // A `date` or `datetime` column groups by day (on the zone's clock, with `timeZone`).
      const gc = cols.find((k) => k.field === gf), byDay = gc?.format === "date" || gc?.format === "datetime";
      for (const i of filtered) {
        let v = val(data[i], gf);
        if (byDay && looksLikeDate(v) && !dateOnly(v)) v = dayOf(v);
        const k = keyOf(blank(v) ? null : v);
        if (!byGroup.has(k)) byGroup.set(k, { key: k, value: v, rows: [] });
        byGroup.get(k).rows.push(i);
      }
      // Groups in their value's order (descending when the table sorts by it so), blanks last.
      const first = sortList(get("sort"))[0];
      const dir = first?.field === gf && first.desc ? -1 : 1;
      groupList = [...byGroup.values()].sort((a, b) => (blank(a.value) ? 1 : 0) - (blank(b.value) ? 1 : 0) || dir * cmp(a.value, b.value));
      entries = groupList.flatMap((g) => [{ g }, ...(folded.has(g.key) ? [] : g.rows.map((i) => ({ i })))]);
    } else {
      groupList = entries = null;
    }
    pages = mode !== "pages" ? 1
      : entries ? Math.max(1, Math.ceil(entries.length / size))
      : !remote ? Math.max(1, Math.ceil(filtered.length / size))
      : R.total != null ? Math.max(1, Math.ceil(R.total / size))
      : R.done ? Math.max(1, R.page) : Math.max(page, R.page + 1);
    if (page > pages) {
      page = pages;
      local.page = page;
    }
    let pageLines = null;
    if (entries) {
      pageLines = mode === "none" ? entries : mode === "pages" ? entries.slice((page - 1) * size, page * size) : entries.slice(0, loaded);
      shown = pageLines.filter((e) => e.i !== undefined).map((e) => e.i);
    } else {
      shown = remote || mode === "none" ? filtered
        : mode === "pages" ? filtered.slice((page - 1) * size, page * size)
        : filtered.slice(0, loaded);
    }
    const showing = new Set(shown);

    const g = groups();
    if (cfg.listed) {
      // Only the rows in view (or every shown row, when not virtual), handed to the
      // runtime, which keeps the nodes of rows that stay.
      const [s, e] = windowOf(shown.length);
      pad("top", s * est);
      pad("bottom", (shown.length - e) * est);
      const sig = s + ":" + shown.slice(s, e).join(",") + ":" + joins;
      if (sig !== listSig || data !== listData) {
        listSig = sig;
        listData = data;
        listStart = s;
        const n = applies;
        const held = body.contains(document.activeElement) ? document.activeElement : null;
        // The group header rows aren't the runtime's: out of the way while it moves its rows.
        if (cfg.groupListed) for (const tr of groupRows.values()) tr.remove();
        api.list(body, shown.slice(s, e).map((i) => joined(data[i])), s);
        // The focused row scrolled out of the window: the scroll area holds focus, so
        // keys still reach the table, until the row is drawn again.
        if (held && !held.isConnected && (focusKey != null || edit)) {
          lost = focusKey;
          scroller.focus({ preventScroll: true });
        }
        if (applies !== n) return; // the redraw applied everything again
      }
      // Grouped editable rows: each header row before its group's first row on the page
      // (a folded group's before the next row there is), drawn as the others are.
      if (cfg.groupListed) {
        const byIndex = new Map($$("[data-dt-body] > [data-dt-row]").map((tr) => [indexOf(tr), tr]));
        const keep = new Set();
        if (groupList) {
          const lines = pageLines ?? [];
          lines.forEach((e, n) => {
            if (!e.g) return;
            const tr = groupRow(e.g), next = lines.slice(n + 1).find((x) => x.i !== undefined && byIndex.has(x.i));
            const before = next ? byIndex.get(next.i) : null;
            if (tr.nextSibling !== before || tr.parentNode !== body) before ? body.insertBefore(tr, before) : body.append(tr);
            tr.hidden = false;
            drawGroup(tr, e.g);
            keep.add(e.g.key);
          });
        }
        for (const [k, tr] of groupRows) if (!keep.has(k)) tr.remove(), groupRows.delete(k);
      }
    } else {
      // Rows: in order, the shown ones first, every other one hidden; grouped, each
      // group's header row before its rows.
      const seq = groupList ? groupList.flatMap((x) => x.rows) : filtered;
      const passing = new Set(seq);
      const order = [...seq, ...[...g.keys()].filter((i) => !passing.has(i))];
      const want = [];
      const heads = new Map();
      if (groupList) {
        const starts = new Map(groupList.map((x) => [x.rows[0], x]));
        for (const i of order) {
          const x = starts.get(i);
          if (x) want.push(heads.set(x.key, groupRow(x)).get(x.key));
          if (g.has(i)) want.push(...g.get(i));
        }
      } else for (const i of order) if (g.has(i)) want.push(...g.get(i));
      for (const [k, tr] of groupRows) if (!heads.has(k)) tr.remove(), groupRows.delete(k);
      const now = [...body.childNodes];
      if (want.some((n, at) => now[at] !== n)) {
        const focused = body.contains(document.activeElement) ? document.activeElement : null;
        body.append(...want);
        if (focused?.isConnected && document.activeElement !== focused) focused.focus({ preventScroll: true });
      }
      if (groupList) {
        const here = new Set(pageLines.filter((e) => e.g).map((e) => e.g.key));
        for (const x of groupList) {
          const tr = groupRows.get(x.key);
          tr.hidden = !here.has(x.key);
          if (!tr.hidden) drawGroup(tr, x);
        }
      }
    }
    const chosen = new Set(selection().map(keyOf));
    let n = 0;
    for (const [i, nodes] of g) {
      const tr = rowEl(nodes), on = showing.has(i);
      // A context menu around the table gets the row that was right-clicked.
      tr.__irenderContext = joined(data[i]);
      tr.hidden = !on;
      const d = detailEl(nodes);
      const key = keyOf(rowKey(data[i], i));
      const open = on && expanded.has(key);
      if (d) d.hidden = !open;
      tr.querySelector("[data-dt-expand]")?.setAttribute("aria-expanded", String(open));
      if (on) tr.toggleAttribute("data-odd", n++ % 2 === 1);
      if (cfg.selectable) {
        const sel = chosen.has(key);
        tr.setAttribute("aria-selected", String(sel));
        const box = tr.querySelector("[data-dt-select]");
        if (box) markBox(box, data[i], i, key, sel, chosen);
      }
      if (on) for (const x of tr.querySelectorAll(":scope > [data-dt-fmt], :scope > td > [data-dt-node] > [data-dt-fmt]")) {
        const c = byKey.get(x.closest("[data-dt-col]").getAttribute("data-dt-col"));
        x.textContent = fmt(c, at(joined(data[i]), c.field));
      }
      if (cfg.groupRemote) {
        drawGroupRow(tr, data[i]);
        drawMoreRow(tr, data[i], meta[i]);
      }
      if (tree && meta[i]) {
        const m = meta[i];
        tr.setAttribute("aria-level", String(m.depth + 1));
        if (m.has) tr.setAttribute("aria-expanded", String(m.open));
        else tr.removeAttribute("aria-expanded");
        const cell = tr.querySelector(":scope > [data-dt-tree]");
        cell?.style.setProperty("--dt-depth", String(m.depth));
        const twisty = cell?.querySelector("[data-dt-twisty]");
        if (twisty) {
          twisty.hidden = !m.has;
          twisty.toggleAttribute("data-loading", m.loading);
          twisty.title = m.failed ? L("Couldn't load the rows under this one") : "";
        }
      }
    }
    // Rows drawn since (a listed table's) take the columns' order too.
    if (table.__moved) placeColumns();
    roving();
    // A row that scrolled away and back gets its focus back.
    if (lost != null && document.activeElement === scroller) {
      const tr = $$("[data-dt-body] > [data-dt-row]").find((x) => x.__k === lost);
      if (tr) {
        lost = null;
        tr.focus({ preventScroll: true });
      }
    }
    if (cfg.virtual) measure(g);
    edit?.draw();
    const wrongRows = $("[data-dt-problems]");
    if (wrongRows) {
      const n = edit ? edit.problems() : 0;
      wrongRows.hidden = !n;
      wrongRows.textContent = L(["{n} problem", "{n} problems"], { n });
      wrongRows.setAttribute("aria-pressed", String(problemsOnly));
    }

    // Columns shown and the cells that span them.
    for (const cell of $$("[data-dt-col]")) cell.hidden = hidden.has(cell.getAttribute("data-dt-col"));
    drawBands();
    for (const r of $$("[data-dt-group-by]")) r.checked = r.value === (gf ?? "");
    const span = String(cols.length - hidden.size + lead);
    for (const td of $$("[data-dt-detail] > td, [data-dt-empty] > td")) td.colSpan = span;
    for (const box of $$("[data-dt-show]")) box.checked = !hidden.has(box.getAttribute("data-dt-show"));
    const empty = $("[data-dt-empty]");
    if (empty) {
      empty.hidden = filtered.length > 0;
      empty.firstElementChild.textContent = remote && R.loading ? L("Loading…") : remote && R.error ? L("Couldn't load rows.") : emptyText;
    }

    // Sorting.
    const keys = sortList(get("sort"));
    for (const b of $$("[data-dt-sort]")) {
      const c = byKey.get(b.getAttribute("data-dt-sort"));
      const k = keys.findIndex((s) => s.field === c.sortField);
      const th = b.closest("th");
      if (k < 0) th.removeAttribute("aria-sort");
      else th.setAttribute("aria-sort", keys[k].desc ? "descending" : "ascending");
      const arrow = b.querySelector("[data-dt-arrow]");
      const html = (k < 0 ? BOTH : ARROW) + (k >= 0 && keys.length > 1 ? `<span data-dt-rank>${k + 1}</span>` : "");
      if (arrow.innerHTML !== html) arrow.innerHTML = html;
    }

    // Filters: the triggers' chips, the controls' values, Reset.
    const fs = filters();
    for (const t of $$("[data-dt-trigger]")) {
      const key = t.getAttribute("data-dt-trigger"), c = fs[key];
      t.toggleAttribute("data-active", active(c));
      const chips = t.querySelector("[data-dt-chips]");
      const words = !active(c) ? []
        : Array.isArray(c) ? (c.length > 2 ? [L("{n} selected", { n: c.length })] : c.map(text))
        : isObj(c) ? [c.contains != null ? `“${c.contains}”` : range(byKey.get(key), c)]
        : [text(c)];
      const now = words.join("\u0000");
      if (chips.__w !== now) {
        chips.__w = now;
        chips.replaceChildren(...words.map((w) => Object.assign(document.createElement("span"), { textContent: w })));
        chips.querySelectorAll("span").forEach((s) => s.setAttribute("data-dt-chip", ""));
      }
    }
    for (const p of $$("[data-dt-filter]")) {
      const c = fs[p.getAttribute("data-dt-filter")];
      for (const i of p.querySelectorAll("[data-dt-op]")) {
        if (i === document.activeElement) continue;
        const v = isObj(c) ? c[i.getAttribute("data-dt-op")] : null;
        i.value = blank(v) ? "" : String(v);
      }
      if (p.matches(":popover-open")) options(p);
      // The date filter's calendar shows the filter (unless a range is half picked).
      const cal = p.querySelector("[data-dt-calendar]");
      const want = JSON.stringify(isObj(c) ? { from: c.from ?? null, to: c.to ?? null } : null);
      if (cal?.__x?.set && cal.__dt !== want) {
        cal.__dt = want;
        cal.__x.set(JSON.parse(want));
      }
    }
    const search = $("[data-dt-search]");
    if (search && search !== document.activeElement) search.value = get("search") ?? "";
    const reset = $("[data-dt-reset]");
    if (reset) reset.hidden = !Object.values(fs).some(active) && !String(get("search") ?? "").trim();

    // Selection: the header box, the bulk bar, the count.
    // Only rows that can be picked count: a page of them all picked is ticked.
    const canShown = cfg.selectable ? shown.filter((i) => canSelect(data[i])) : [];
    const canFiltered = cfg.selectable ? filtered.filter((i) => canSelect(data[i])) : [];
    const onPage = canShown.filter((i) => chosen.has(keyOf(rowKey(data[i], i)))).length;
    const all = $("[data-dt-select-page]");
    if (all) {
      all.checked = canShown.length > 0 && onPage === canShown.length;
      all.indeterminate = onPage > 0 && onPage < canShown.length;
      all.disabled = !canShown.length && shown.length > 0;
    }
    const count = selection().length;
    const bulk = $("[data-dt-bulk]");
    if (bulk) {
      bulk.hidden = count === 0;
      $("[data-dt-count]").textContent = L("{n} selected", { n: count });
      const allOf = $("[data-dt-select-all]");
      const inView = canFiltered.filter((i) => chosen.has(keyOf(rowKey(data[i], i)))).length;
      allOf.hidden = !(canShown.length && onPage === canShown.length && inView < canFiltered.length);
      allOf.textContent = L("Select all {n}", { n: canFiltered.length });
    }
    const status = $("[data-dt-status]");
    const picked = cfg.selectable ? ` · ${L("{n} selected", { n: count })}` : "";
    if (remote) {
      const total = R.total ?? (R.done ? data.length : null);
      const first = mode === "pages" ? (R.page - 1) * size : 0;
      status.textContent = R.loading && !data.length ? L("Loading…")
        : !data.length ? L(["{n} row", "{n} rows"], { n: 0 }) + picked
        : mode === "pages" ? (total != null ? L("Rows {from}–{to} of {total}", { from: num(first + 1), to: num(first + data.length), total: num(total) }) : L("Rows {from}–{to}", { from: num(first + 1), to: num(first + data.length) })) + picked
        : (total != null ? L("Showing {shown} of {total}", { shown: num(data.length), total: num(total) }) : L("Showing {shown}", { shown: num(data.length) })) + picked;
    } else if (mode === "more" || mode === "scroll") {
      status.textContent = L("Showing {shown} of {total}", { shown: num(shown.length), total: num(filtered.length) }) + (filtered.length < data.length ? " " + L("(of {all})", { all: num(data.length) }) : "") + picked;
    } else if (tree && !remote && !Object.values(fs).some(active) && !String(get("search") ?? "").trim()) {
      // Nested: every row loaded, open or not, so the count doesn't change as rows open.
      const of = num(familyOf().rowOf.size);
      status.textContent = cfg.selectable ? L("{count} of {total} row(s) selected.", { count, total: of }) : L("{total} row(s)", { total: of });
    } else {
      const of = filtered.length === data.length ? num(data.length) : `${num(filtered.length)} ${L("(of {all})", { all: num(data.length) })}`;
      status.textContent = cfg.selectable ? L("{count} of {total} row(s) selected.", { count, total: of }) : L("{total} row(s)", { total: of });
    }
    // The next batch: a button, or a note while it loads, or a retry.
    if (more) {
      const busy = remote && R.loading, failed = remote && R.error;
      more.hidden = !(hasMore() || busy || failed) || (busy && !data.length);
      more.querySelector("[data-dt-loading]").hidden = failed || !(busy || (mode === "scroll" && hasMore()));
      const load = more.querySelector("[data-dt-load]");
      if (load) load.hidden = busy || failed || !hasMore();
      more.querySelector("[data-dt-retry]").hidden = !failed;
    }
    el.toggleAttribute("data-loading", remote && R.loading);

    // Paging.
    const pageText = $("[data-dt-page]");
    if (pageText) pageText.textContent = L("Page {page} of {pages}", { page: num(page), pages: num(pages) });
    for (const b of $$("[data-dt-go]")) {
      const go = b.getAttribute("data-dt-go");
      // Without a total, the last page is known once a short page comes back.
      b.disabled = go === "first" || go === "prev" ? page <= 1 : go === "last" && remote && R.total == null ? true : page >= pages;
    }
    if (pageText && remote && R.total == null && !R.done) pageText.textContent = L("Page {page}", { page: num(page) });
    const sizes = $("[data-dt-size]");
    if (sizes) sizes.value = String(size);

    // Summaries, over every row that passes.
    for (const td of $$("[data-dt-sum]")) {
      const c = byKey.get(td.getAttribute("data-dt-sum"));
      if (c.summary === "count") {
        td.textContent = String(remote && R.total != null && !R.rows.some(isGroupRow) ? R.total : filtered.length);
        continue;
      }
      // A remote table's API may answer the summary over every matching row.
      const given = remote ? R.sums?.[`${c.field}:${c.summary}`] ?? R.sums?.[c.field] : undefined;
      if (isNum(given)) {
        td.textContent = fmt({ ...c, format: c.format || "number" }, Math.round(Number(given) * 1e9) / 1e9);
        continue;
      }
      // Nested rows count once: only the top ones are added up.
      const vs = filtered.filter((i) => !tree || meta[i]?.depth === 0).map((i) => at(data[i], c.field)).filter(isNum).map(Number);
      const v = SUM[c.summary](vs);
      td.textContent = v === null ? "" : fmt({ ...c, format: c.format || "number" }, Math.round(v * 1e9) / 1e9);
    }

    // The result count, for screen readers, when the filters change it.
    if (lastCount !== null && lastCount !== filtered.length) $("[data-dt-footer] [data-dt-live]").textContent = L(["{n} result", "{n} results"], { n: filtered.length });
    lastCount = filtered.length;
    if (mode === "scroll") setTimeout(nearEnd);
    pinLayout();

    // The rows that pass, for charts. Only written when they change, so this settles.
    if (B.view) {
      const sig = filtered.join(",") + (D ? ";" + joins : "");
      if (lastView?.data !== data || lastView.sig !== sig) {
        lastView = { data, sig };
        const out = filtered.map((i) => data[i]).filter(isDataRow).map(joined);
        queueMicrotask(() => api.set(B.view, out));
      }
    }
    drawViewsButton();
  }

  // ---- more rows: revealed here, or loaded from `url`
  const scroller = $("[data-dt-scroll]"), more = $("[data-dt-more]");
  const emptyText = $("[data-dt-empty]")?.textContent ?? "";
  const hasMore = () => (remote ? !R.done && mode !== "pages" : (mode === "more" || mode === "scroll") && loaded < (entries ? entries.length : filtered.length));
  function loadMore() {
    if (remote) {
      if (!R.loading && !R.done && !R.error) {
        fetchBatch();
        apply();
      }
      return;
    }
    if (!hasMore()) return;
    loaded += size;
    apply();
  }
  // With `scroll`, the next batch comes when the end of the rows is near the bottom of
  // the table's own scrolling area, or of the window.
  function nearEnd() {
    if (mode !== "scroll" || !more || more.hidden || !hasMore() || (remote && (R.loading || R.error))) return;
    const r = more.getBoundingClientRect();
    if (!r.width && !r.height) return;
    const own = scroller.scrollHeight > scroller.clientHeight + 1;
    const bottom = own ? Math.min(innerHeight, scroller.getBoundingClientRect().bottom) : innerHeight;
    if (r.top < bottom + 200) loadMore();
  }

  // Remote rows: one query (sort, search, filters, params) at a time; a new one starts
  // over, and answers to an old one are dropped.
  const R = { rows: [], total: null, done: false, loading: false, error: false, page: 0, key: null, seq: 0, facets: null, sums: null };
  // What the first batch of a query also asks for: the values of each select filter's
  // field (`facets=`) and each summary over every matching row (`summary=field:sum`).
  const facetFields = () => [...new Set($$("[data-dt-filter]").filter((p) => p.querySelector("[data-dt-options]")).map((p) => byKey.get(p.getAttribute("data-dt-filter"))?.field).filter(Boolean))];
  const sumAsks = () => [...new Set(cols.filter((c) => c.summary && c.summary !== "count" && c.field).map((c) => `${c.field}:${c.summary}`))];
  let timer = null;
  const okUrl = (u) => {
    const l = u.trim().toLowerCase();
    if (!l || l.includes("\\") || l.startsWith("//") || /[\u0000-\u001f]/.test(l)) return false;
    if (/^https?:\/\//.test(l)) return true;
    const end = l.search(/[/?#]/);
    return !(end < 0 ? l : l.slice(0, end)).includes(":");
  };
  function remoteQuery() {
    const fs = isObj(outside) ? { ...outside } : {};
    for (const [k, c] of Object.entries(filters())) if (active(c)) fs[byKey.get(k)?.field ?? k] = c;
    const sort = sortValue(sortList(get("sort")));
    return {
      url: text(resolve(cfg.url)),
      sort: Array.isArray(sort) ? sort.join(",") : sort,
      q: String(get("search") ?? "").trim(),
      filters: Object.keys(fs).length ? JSON.stringify(fs) : null,
      params: resolve(cfg.params),
      size,
      groupBy: cfg.groupRemote ? groupField() : null,
      // The zone the filters' plain days are in, for the API to read them by.
      tz: zone(),
    };
  }
  // A query's parameters, without the batch: sort, search, filters, grouping, the zone and `params`.
  function queryParams(q) {
    const p = new URLSearchParams();
    if (q.sort) p.set("sort", q.sort);
    if (q.q) p.set("q", q.q);
    if (q.filters) p.set("filters", q.filters);
    if (q.groupBy) p.set("groupBy", q.groupBy);
    if (q.tz) p.set("tz", q.tz);
    if (isObj(q.params)) for (const [k, v] of Object.entries(q.params)) if (!blank(v)) p.set(k, typeof v === "object" ? JSON.stringify(v) : String(v));
    return p;
  }
  function sync() {
    const key = JSON.stringify(remoteQuery());
    if (key !== R.key) {
      const first = R.key === null;
      Object.assign(R, { key, rows: [], total: null, done: false, error: false, page: 0, loading: true, facets: null, sums: null });
      R.seq++;
      // A group's rows depend on the query: they load again when it's opened.
      if (cfg.groupRemote) {
        kids.clear();
        kidsMore.clear();
        moreRows.clear();
        kidsFailed.clear();
        treeVersion++;
      }
      clearTimeout(timer);
      // Typing waits for a pause; the first load goes at once.
      timer = setTimeout(() => fetchBatch(), first ? 0 : 250);
    } else if (mode === "pages" && page !== R.page && !R.loading && !R.error) {
      fetchBatch();
    }
  }
  async function fetchBatch() {
    const q = JSON.parse(R.key), at = mode === "pages" ? page : R.page + 1;
    const offset = mode === "pages" ? (at - 1) * size : R.rows.length;
    const id = ++R.seq;
    Object.assign(R, { loading: true, error: false });
    const p = queryParams(q);
    if (mode !== "none") {
      p.set("offset", String(offset));
      p.set("limit", String(size));
    }
    // Facets and totals once per query, until an answer has them.
    const extras = R.facets === null && R.sums === null;
    if (extras && facetFields().length) p.set("facets", facetFields().join(","));
    if (extras && sumAsks().length) p.set("summary", sumAsks().join(","));
    try {
      if (!okUrl(q.url)) throw new Error("url");
      const res = await fetch(q.url + (q.url.includes("?") ? "&" : "?") + p, { headers: { accept: "application/json" } });
      if (!res.ok) throw new Error(String(res.status));
      const answer = await res.json();
      if (id !== R.seq) return;
      let batch = Array.isArray(answer) ? answer : Array.isArray(answer?.rows) ? answer.rows : [];
      // Grouped, the API answers a row per group: its value in the field, a `count`,
      // and any subtotals in their columns' fields.
      if (q.groupBy) batch = batch.filter(isObj).map((g) => {
        const r = { ...g, __value: fieldValue(g, q.groupBy) ?? g.value ?? null };
        groupRowSet.add(r);
        return r;
      });
      const total = Number.isFinite(answer?.total) ? answer.total : null;
      if (extras) {
        R.facets = isObj(answer?.facets) ? answer.facets : {};
        R.sums = isObj(answer?.summary) ? answer.summary : {};
      }
      Object.assign(R, {
        rows: mode === "pages" || mode === "none" ? batch : R.rows.concat(batch),
        page: at,
        total,
        done: mode === "none" || (total != null ? offset + batch.length >= total : batch.length < size),
        loading: false,
      });
      // Groups that were open before the query changed load their rows again.
      if (q.groupBy) R.rows.forEach((r, n) => {
        const k = keyOf(rowKey(r, n));
        if (isGroupRow(r) && isOpen(k) && !kids.has(k) && !kidsLoading.has(k)) loadChildren(r, n, k);
      });
    } catch {
      if (id !== R.seq) return;
      Object.assign(R, { loading: false, error: true });
    }
    apply();
  }

  // ---- virtual: only the rows in view, with space above and below for the rest
  const OVERSCAN = 6;
  let est = cfg.rowHeight;
  function windowOf(n) {
    if (!cfg.virtual || !n) return [0, n];
    const head = $("thead")?.offsetHeight ?? 0;
    const top = Math.max(0, scroller.scrollTop - head);
    const s = Math.min(Math.max(0, Math.floor(top / est) - OVERSCAN), n - 1);
    return [s, Math.min(n, s + Math.ceil((scroller.clientHeight || 480) / est) + 2 * OVERSCAN)];
  }
  function pad(at, h) {
    const td = $(`[data-dt-pad=${at}] td`);
    if (td) td.style.height = Math.max(0, Math.round(h)) + "px";
  }
  // Rows' real height, averaged over the ones drawn, open details included.
  function measure(g) {
    let h = 0, n = 0;
    for (const nodes of g.values()) {
      for (const x of nodes) if (x.nodeType === 1 && !x.hidden) h += x.getBoundingClientRect().height;
      n++;
    }
    if (n && h) est = Math.max(8, h / n);
  }
  // At most one redraw per 16 ms while scrolling, and one after the last event.
  let last = 0, trailing = null;
  const onScroll = () => {
    const run = () => {
      last = Date.now();
      trailing = null;
      if (cfg.virtual) apply();
      nearEnd();
    };
    clearTimeout(trailing);
    if (Date.now() - last >= 16) run();
    else trailing = setTimeout(run, 16);
  };
  scroller.addEventListener("scroll", onScroll, { passive: true });
  if (mode === "scroll") {
    addEventListener("scroll", onScroll, { passive: true });
    addEventListener("resize", onScroll, { passive: true });
  }

  // ---- pinned columns: each one's offset is the width of the pinned ones before it
  const table = $("table"), pinned = !!table.querySelector("thead [data-pin]");
  // The row of column headers (under the band row, when there is one).
  const headRow = () => [...table.tHead.rows].find((r) => !r.hasAttribute("data-dt-bands"));
  function pinLayout() {
    if (!pinned) return;
    const head = [...headRow().cells];
    const offsets = (side, cells) => {
      const out = new Map();
      let x = 0, edge = -1;
      for (const [n, c] of cells) {
        if (c.getAttribute("data-pin") !== side || c.hidden) continue;
        out.set(n, x);
        x += c.getBoundingClientRect().width;
        edge = n;
      }
      return { out, edge };
    };
    const L = offsets("left", head.map((c, n) => [n, c]));
    const R2 = offsets("right", head.map((c, n) => [n, c]).reverse());
    for (const tr of table.rows) {
      // Detail, empty and spacer rows span the table.
      if (tr.cells.length !== head.length) continue;
      for (const [{ out, edge }, prop, side] of [[L, "left", "left"], [R2, "right", "right"]]) {
        for (const [n, x] of out) {
          const c = tr.cells[n];
          // Pinned to the start (`left`) or the end (`right`): the right of a right-to-left table.
          c.style[prop === "left" ? "insetInlineStart" : "insetInlineEnd"] = x + "px";
          if (n === edge) c.setAttribute("data-pin-edge", side);
          else c.removeAttribute("data-pin-edge");
        }
      }
    }
  }
  if (pinned) new ResizeObserver(pinLayout).observe(table);

  // A range filter's chip: `a – b`, `≥ a` or `≤ b`.
  // A filter's bounds; plain days in a `datetime` column as days, and one day once.
  function range(c, { from, to }) {
    const f = (v) => fmtDay(c, v);
    if (!blank(from) && !blank(to)) return from === to && dateOnly(from) ? f(from) : `${f(from)} – ${f(to)}`;
    return blank(to) ? `≥ ${f(from)}` : `≤ ${f(to)}`;
  }

  // ---- a select filter's choices, with how many rows have each
  function options(pop) {
    const key = pop.getAttribute("data-dt-filter"), c = byKey.get(key);
    const list = pop.querySelector("[data-dt-options]");
    if (!list) return;
    const counts = new Map();
    // A remote table's API may answer the field's values: a list of values or of
    // `{ value, label, count }`, or `{ value: count }`.
    const facet = remote ? R.facets?.[c.field] ?? R.facets?.[key] : undefined;
    const faceted = Array.isArray(facet)
      ? facet.filter((o) => !blank(isObj(o) ? o.value : o)).map((o) => (isObj(o) ? { value: o.value, label: text(o.label ?? o.value), count: o.count } : { value: o, label: text(o) }))
      : isObj(facet) ? Object.entries(facet).map(([v, n]) => ({ value: v, label: v, count: n })) : null;
    for (const r of faceted ? [] : data) {
      if (!remote && !passes(r, key)) continue;
      const v = val(r, c.field);
      for (const x of Array.isArray(v) ? v : [v]) {
        if (blank(x)) continue;
        const k = text(x);
        counts.set(k, (counts.get(k) ?? 0) + 1);
      }
    }
    const given = Array.isArray(c.options) ? c.options.map((o) => (isObj(o) ? { value: o.value, label: text(o.label ?? o.value) } : { value: o, label: text(o) })) : null;
    for (const o of faceted ?? []) if (isNum(o.count)) counts.set(text(o.value), Number(o.count));
    const choices = given ?? faceted ?? [...new Set(data.flatMap((r) => [val(r, c.field)].flat()).filter((v) => !blank(v)).map(text))]
      .sort((a, b) => cmp(a, b))
      .map((v) => ({ value: v, label: v }));
    const picked = filters()[key];
    const on = (v) => Array.isArray(picked) && picked.some((p) => same(p, v));
    const sig = JSON.stringify([choices, [...counts], picked]);
    if (list.__sig === sig) return;
    list.__sig = sig;
    if (!choices.length) {
      list.replaceChildren(Object.assign(document.createElement("div"), { textContent: L("No values") }));
      list.firstChild.setAttribute("data-dt-none", "");
      return;
    }
    // Each choice is a copy of the server's `<label><input><span><span data-dt-n>`.
    const tpl = pop.querySelector("template[data-dt-choice]");
    list.replaceChildren(
      ...choices.map((o) => {
        const label = tpl.content.firstElementChild.cloneNode(true);
        const [box, name, n] = label.children;
        box.checked = on(o.value);
        box.__v = o.value;
        name.textContent = o.label;
        // Values the API gave without counts show none.
        n.textContent = faceted && !counts.size ? "" : String(counts.get(text(o.value)) ?? 0);
        return label;
      }),
    );
  }

  // ---- keyboard: one row in the tab order, arrows move between shown rows
  // With editable cells, the keys move between cells instead.
  const navigable = !cfg.edit && (cfg.selectable || cfg.detail || !!B.row || !!cfg.tree);
  let focusKey = null;
  // The key of a focused row a virtual table's window dropped, while the scroll area
  // holds focus for it.
  let lost = null;
  if (cfg.virtual && !scroller.hasAttribute("tabindex")) scroller.tabIndex = -1;
  // Tabbing (or clicking) onto a row makes it the one that keeps the tab stop.
  body.addEventListener("focusin", (e) => {
    const tr = e.target.closest?.("[data-dt-row]");
    if (tr?.parentElement === body && tr.__k !== undefined) focusKey = tr.__k;
    lost = null;
  });
  // A context menu opening on a row (a right-click, a long press, Shift+F10) makes it
  // the focused one and, when it isn't selected, the selection, as file lists do; on a
  // selected row the selection stays, for actions on all of it.
  body.addEventListener("irender:context", (e) => {
    const tr = e.target.closest?.("[data-dt-row]");
    if (tr?.parentElement !== body) return;
    focusKey = tr.__k;
    roving();
    const { row, key: k } = rowOf(tr);
    if (!cfg.selectable || !isDataRow(row) || selection().some((x) => keyOf(x) === keyOf(k))) return;
    put("selection", []);
    toggleRows([k], true);
  });
  function roving() {
    if (!navigable) return;
    const g = groups();
    // Keys first: rows a virtual table just drew have none yet.
    for (const [i, nodes] of g) nodes[0].__k = keyOf(rowKey(data[i], i));
    const trs = shown.map((i) => g.get(i)?.[0]).filter(Boolean);
    const target = trs.find((tr) => tr.__k === focusKey) ?? trs[0];
    for (const nodes of g.values()) nodes[0].tabIndex = nodes[0] === target ? 0 : -1;
  }
  const visibleRows = () => $$("[data-dt-body] > [data-dt-row]:not([hidden])");
  const rowOf = (tr) => {
    const i = indexOf(tr);
    return { i, row: data[i], key: rowKey(data[i], i) };
  };


  // A group row from the API: marked, with its value and count at the start of the
  // tree column, and nothing to select or open.
  function drawGroupRow(tr, r) {
    const g = isGroupRow(r);
    tr.toggleAttribute("data-dt-group-row", g);
    const node = tr.querySelector(":scope > [data-dt-tree] [data-dt-node]");
    let label = node?.querySelector(":scope > [data-dt-group-label]");
    if (!g) return label?.remove();
    if (!label && node) {
      label = document.createElement("span");
      label.setAttribute("data-dt-group-label", "");
      node.querySelector("[data-dt-twisty]").after(label);
    }
    if (label) {
      const gc = byKey.get(groupKeyOf()), named = groupLabelOf(gc, r);
      const value = named ?? (blank(r.__value) ? L("(none)") : fmt(gc ?? {}, r.__value));
      label.textContent = value;
      const n = Number(r.count);
      let count = label.nextElementSibling?.hasAttribute("data-dt-group-count") ? label.nextElementSibling : null;
      if (Number.isFinite(n)) {
        count ||= label.after(Object.assign(document.createElement("span"), { textContent: "" })) || label.nextElementSibling;
        count.setAttribute("data-dt-group-count", "");
        count.textContent = num(n);
        count.setAttribute("aria-label", L(["{n} row", "{n} rows"], { n }));
      } else count?.remove();
    }
  }
  // A "load more" row: a button in the tree column, saying how many are left.
  function drawMoreRow(tr, r, m) {
    const on = isMoreRow(r);
    tr.toggleAttribute("data-dt-more-row", on);
    const node = tr.querySelector(":scope > [data-dt-tree] [data-dt-node]");
    let b = node?.querySelector(":scope > [data-dt-load-group]");
    if (!on) return b?.remove();
    if (!b && node) {
      b = document.createElement("button");
      b.type = "button";
      b.tabIndex = -1;
      b.setAttribute("data-dt-load-group", "");
      node.querySelector("[data-dt-twisty]").after(b);
    }
    if (!b) return;
    const info = kidsMore.get(r.__moreFor) ?? {}, loaded = (kids.get(r.__moreFor) ?? []).length;
    const next = info.total !== null && info.total !== undefined ? Math.min(size, info.total - loaded) : size;
    b.disabled = !!m?.loading;
    b.textContent = m?.loading ? L("Loading…")
      : m?.failed ? L("Couldn't load rows. Try again")
      : info.total !== null && info.total !== undefined ? L("Load {n} more of {total}", { n: num(next), total: num(info.total) })
      : L("Load more");
  }
  // The next batch of the group a "load more" row is for.
  function loadGroupMore(r) {
    const k = r.__moreFor, i = data.findIndex((x) => isGroupRow(x) && keyOf(rowKey(x, 0)) === k);
    if (i < 0 || kidsLoading.has(k)) return;
    loadChildren(data[i], i, k, true);
    treeVersion++;
    apply();
  }
  const announce = (t) => {
    const live = $("[data-dt-footer] [data-dt-live]");
    if (!live) return;
    live.textContent = "";
    setTimeout(() => (live.textContent = t), 30);
  };

  // The key of the column the rows are grouped by, if one shows that field.
  const groupKeyOf = () => cols.find((c) => c.field === groupField())?.key;
  // What a group's header says by the grouping column's `groupLabel`, read off a row of
  // the group (its first, or the API's group row); null without one, or when it's blank.
  function groupLabelOf(c, row) {
    const g = c?.groupLabel;
    if (!g || !isObj(row)) return null;
    let v;
    try {
      v = g.field != null ? at(joined(row), g.field) : window.__irender.evaluate(g.expr, { ...env(), row: joined(row) });
    } catch {
      return null;
    }
    return blank(v) ? null : text(v);
  }
  // A `groupCell: shared` column's value for a group: the one all its rows have, else none.
  function sharedValue(c, rowsIn) {
    let v, k;
    for (const i of rowsIn) {
      const x = at(joined(data[i]), c.field), xk = keyOf(blank(x) ? null : x);
      if (k === undefined) (v = x), (k = xk);
      else if (xk !== k) return null;
    }
    return blank(v) ? null : v;
  }

  // ---- grouped rows: a header row per group, with its count and subtotals
  const folded = new Set();
  const groupRows = new Map(); // group key → its header row
  const CHEVRON = '<svg data-flip data-dt-chevron width="14" height="14" style="width:calc(14px * var(--size-icon, 1));height:calc(14px * var(--size-icon, 1))" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 4l4 4-4 4"/></svg>';
  // A plain day in a `datetime` column is shown as a day, not as its midnight.
  const fmtDay = (c, v) => fmt(c && dateOnly(v) && c.format === "datetime" ? { ...c, key: c.key + ":day", format: "date" } : c, v);
  const groupField = () => {
    const v = B.groupBy ? api.state[B.groupBy] : local.groupBy !== undefined ? local.groupBy : resolve(cfg.groupBy);
    return blank(v) ? null : String(v);
  };
  // A row's box: ticked, part-ticked (some of the rows under it), or disabled (a row
  // `selectable` rules out, unless it has rows under it that can be picked: then its box
  // picks those). A group row from the API picks its rows, and is ticked when they all are.
  function markBox(box, r, i, key, sel, chosen) {
    const group = isGroupRow(r);
    box.toggleAttribute("data-dt-group-box", group && cascading());
    if (!isDataRow(r) && !(group && cascading())) return;
    const ok = !group && canSelect(r);
    let on = sel, part = false, off = false;
    if (cascading() && (group || !ok)) {
      const f = familyOf(), below = under(key, f).filter((c) => !f.groups.has(c) && pickable(c, f));
      const n = below.filter((c) => chosen.has(c)).length;
      if (group && !kids.has(key)) on = groupsPicked.has(key);
      else {
        // A group whose rows were all let go elsewhere (`bindSelection`) is no longer picked.
        if (group && !n) groupsPicked.delete(key);
        on = below.length > 0 && n === below.length;
        part = n > 0 && !on;
        off = !below.length && !group;
      }
    } else if (ok) part = !sel && cascading() && under(key).some((c) => chosen.has(c));
    else off = true;
    box.checked = on;
    box.indeterminate = part;
    box.disabled = off;
    if (off && cfg.selectHint) box.title = cfg.selectHint;
    else box.removeAttribute("title");
  }
  // A browser group's header box: ticks every row of the group that can be picked (on
  // every page, folded or not), and shows whether they all, some or none are.
  function markGroup(tr, x) {
    const box = tr.querySelector("[data-dt-select-group]");
    if (!box) return;
    const chosen = new Set(selection().map(keyOf));
    const can = x.rows.filter((i) => canSelect(data[i]));
    const n = can.filter((i) => chosen.has(keyOf(rowKey(data[i], i)))).length;
    box.checked = can.length > 0 && n === can.length;
    box.indeterminate = n > 0 && n < can.length;
    box.disabled = !can.length;
    if (!can.length && cfg.selectHint) box.title = cfg.selectHint;
    else box.removeAttribute("title");
  }
  const groupBoxes = () => cfg.selectable && cfg.selectChildren !== false;
  function groupRow(x) {
    let tr = groupRows.get(x.key);
    if (!tr) {
      tr = document.createElement("tr");
      tr.setAttribute("data-dt-group", x.key);
      groupRows.set(x.key, tr);
    }
    return tr;
  }
  // Its cells: the fold button with the value and count over the columns up to the first
  // one with a summary, then a subtotal (or nothing) under each column after.
  function drawGroup(tr, x) {
    const gf = groupField(), c = byKey.get(gf) ?? cols.find((k) => k.field === gf);
    const shownCols = colOrder.map((k) => byKey.get(k)).filter((k) => k && !hidden.has(k.key));
    let firstSum = shownCols.findIndex((k) => k.summary || k.groupCell);
    if (firstSum < 0) firstSum = shownCols.length;
    const open = !folded.has(x.key);
    const named = groupLabelOf(c, data[x.rows[0]]);
    const value = blank(x.value) ? L("(none)") : c ? fmtDay(c, x.value) : text(x.value);
    const after = shownCols.slice(firstSum).map((k) => k.summary ? subtotal(k, x.rows) : k.groupCell ? sharedValue(k, x.rows) : null);
    const sig = JSON.stringify([open, named, value, x.rows.length, colOrder, [...hidden], firstSum, after]);
    if (tr.__sig === sig) return markGroup(tr, x);
    tr.__sig = sig;
    const cells = [];
    if (groupBoxes()) {
      const cell = document.createElement("td");
      cell.setAttribute("data-dt-box", "");
      const pin = $("thead [data-dt-box]")?.getAttribute("data-pin");
      if (pin) cell.setAttribute("data-pin", pin);
      const box = document.createElement("input");
      box.type = "checkbox";
      box.className = $("[data-dt-select-page]")?.className ?? "";
      box.setAttribute("data-dt-select-group", "");
      box.setAttribute("aria-label", L("Select the rows of {group}", { group: named ?? `${c?.label || gf}: ${value}` }));
      cell.append(box);
      cells.push(cell);
    }
    const td = document.createElement("td");
    td.colSpan = lead - cells.length + firstSum;
    const b = document.createElement("button");
    b.type = "button";
    b.setAttribute("data-dt-fold", "");
    b.setAttribute("aria-expanded", String(open));
    b.innerHTML = CHEVRON;
    const label = Object.assign(document.createElement("span"), { textContent: named ?? `${c?.label || gf}: ${value}` });
    const count = Object.assign(document.createElement("span"), { textContent: String(x.rows.length) });
    count.setAttribute("data-dt-group-count", "");
    count.setAttribute("aria-label", L(["{n} row", "{n} rows"], { n: x.rows.length }));
    b.append(label, count);
    td.append(b);
    cells.push(td);
    shownCols.slice(firstSum).forEach((k, n) => {
      const cell = document.createElement("td");
      if (k.align) cell.setAttribute("data-align", k.align);
      if (k.summary) cell.textContent = after[n];
      else if (after[n] != null) cell.append(sharedCell(k, after[n]));
      cells.push(cell);
    });
    tr.replaceChildren(...cells);
    markGroup(tr, x);
  }
  // A value in a group's header row, drawn as the column draws it: a badge, or text.
  function sharedCell(c, v) {
    const shown = fmt(c, v);
    if (c.cell !== "badge") return document.createTextNode(shown);
    const s = Object.assign(document.createElement("span"), { textContent: shown });
    s.setAttribute("data-dt-badge", c.tones?.[text(v)] ?? "secondary");
    return s;
  }
  function subtotal(c, rowsIn) {
    if (c.summary === "count") return String(rowsIn.length);
    const v = SUM[c.summary](rowsIn.map((i) => at(data[i], c.field)).filter(isNum).map(Number));
    return v === null ? "" : fmt({ ...c, format: c.format || "number" }, Math.round(v * 1e9) / 1e9);
  }

  // ---- the columns' layout: their order, widths and the hidden ones, kept in
  // `bindColumns` (or here), and the band row over them
  let colOrder = cols.map((c) => c.key), widths = {}, layoutSig = null;
  const columnsState = () => {
    const v = B.columns ? api.state[B.columns] : local.columns;
    return isObj(v) ? v : null;
  };
  function syncColumns() {
    const v = columnsState();
    const sig = JSON.stringify(v);
    if (sig === layoutSig) return;
    layoutSig = sig;
    if (v) {
      const known = new Set(cols.map((c) => c.key));
      if (Array.isArray(v.order)) {
        const order = v.order.map(String).filter((k) => known.has(k));
        colOrder = [...new Set([...order, ...cols.map((c) => c.key)])];
      }
      if (isObj(v.widths)) widths = Object.fromEntries(Object.entries(v.widths).filter(([k, w]) => known.has(k) && Number(w) > 0).map(([k, w]) => [k, Math.round(Number(w))]));
      if (Array.isArray(v.hidden)) {
        hidden.clear();
        for (const k of v.hidden) if (known.has(String(k))) hidden.add(String(k));
      }
    }
    placeColumns();
    drawWidths();
  }
  function saveColumns() {
    const v = { order: [...colOrder], widths: { ...widths }, hidden: [...hidden] };
    layoutSig = JSON.stringify(v);
    if (B.columns) api.set(B.columns, v);
    else local.columns = v;
    api.emit("columns", v);
  }
  const moved = () => colOrder.some((k, n) => cols[n].key !== k);
  // Puts every row's cells in `colOrder` (the checkbox and arrow cells stay first).
  function placeColumns() {
    if (!moved() && !table.__moved) return;
    table.__moved = true;
    for (const tr of table.rows) {
      if (tr.hasAttribute("data-dt-bands") || tr.hasAttribute("data-dt-group")) continue;
      const cells = [...tr.children].filter((c) => c.hasAttribute("data-dt-col"));
      if (cells.length < 2) continue;
      const map = new Map(cells.map((c) => [c.getAttribute("data-dt-col"), c]));
      const want = colOrder.filter((k) => map.has(k)).map((k) => map.get(k));
      if (want.some((c, n) => cells[n] !== c)) tr.append(...want);
    }
  }
  // Widths as one style rule a column, so rows drawn later have them too.
  const sheet = document.createElement("style");
  function drawWidths() {
    const scope = `#${CSS.escape(el.id)} > [data-dt-scroll] > table > * > tr > `;
    const css = Object.entries(widths).map(([k, w]) => `${scope}[data-dt-col="${CSS.escape(k)}"] { box-sizing: border-box; width: ${w}px; min-width: ${w}px; max-width: ${w}px; overflow: hidden; text-overflow: ellipsis }`).join("\n");
    if (sheet.textContent !== css) sheet.textContent = css;
    if (css && !sheet.isConnected) el.append(sheet);
    for (const r of $$("[data-dt-resizer]")) {
      const th = r.closest("th");
      r.setAttribute("aria-valuenow", String(Math.round(widths[r.getAttribute("data-dt-resizer")] ?? th.getBoundingClientRect().width)));
    }
  }
  // The band row: a header over each run of shown columns in the same `group`.
  function drawBands() {
    const row = table.tHead.querySelector("[data-dt-bands]");
    if (!row) return;
    const shownCols = colOrder.map((k) => byKey.get(k)).filter((c) => c && !hidden.has(c.key));
    const runs = [];
    for (const c of shownCols) {
      const g = c.group ?? "";
      if (runs.length && runs[runs.length - 1].g === g) runs[runs.length - 1].n++;
      else runs.push({ g, n: 1 });
    }
    const sig = JSON.stringify(runs);
    if (row.__sig !== sig) {
      row.__sig = sig;
      const leadCells = [...row.children].filter((c) => c.hasAttribute("data-dt-box"));
      row.replaceChildren(...leadCells, ...runs.map(({ g, n }) => {
        const th = document.createElement("th");
        th.setAttribute("data-dt-band", g);
        th.colSpan = n;
        if (g) (th.scope = "colgroup"), (th.textContent = g);
        else th.setAttribute("aria-hidden", "true");
        return th;
      }));
    }
    table.style.setProperty("--dt-band-h", `${row.offsetHeight}px`);
  }

  // Resizing: drag a header's edge, or focus it and use Left and Right (Shift for less);
  // a double click goes back to the column's own width.
  let sizing = null;
  el.addEventListener("pointerdown", (e) => {
    const r = e.target.closest?.("[data-dt-resizer]");
    if (!r || e.button !== 0 || !el.contains(r)) return;
    e.preventDefault();
    e.stopPropagation();
    sizing = { key: r.getAttribute("data-dt-resizer"), x: e.clientX, w: r.closest("th").getBoundingClientRect().width, id: e.pointerId, r };
    try {
      r.setPointerCapture(e.pointerId);
    } catch {}
    el.setAttribute("data-dt-resizing", "");
  }, true);
  el.addEventListener("pointermove", (e) => {
    if (!sizing || e.pointerId !== sizing.id) return;
    widths[sizing.key] = Math.max(48, Math.round(sizing.w + (e.clientX - sizing.x) * along()));
    drawWidths();
    pinLayout();
  });
  const endSizing = (e) => {
    if (!sizing || e.pointerId !== sizing.id) return;
    sizing = null;
    el.removeAttribute("data-dt-resizing");
    saveColumns();
    apply();
  };
  el.addEventListener("pointerup", endSizing);
  el.addEventListener("pointercancel", endSizing);
  el.addEventListener("dblclick", (e) => {
    const r = e.target.closest?.("[data-dt-resizer]");
    if (!r || !el.contains(r)) return;
    delete widths[r.getAttribute("data-dt-resizer")];
    drawWidths();
    saveColumns();
    apply();
  });

  // Moving columns: drag a header onto another (a press that doesn't move still sorts),
  // or Alt and Left or Right on it. Pinned columns stay where they are.
  let moving = null;
  const movable = () => colOrder.filter((k) => !hidden.has(k) && !byKey.get(k).pin);
  const sayCols = (t) => {
    const live = $("[data-dt-footer] [data-dt-live]");
    if (live) live.textContent = t;
  };
  function moveColumn(key, to) {
    const list = movable();
    const from = list.indexOf(key);
    if (from < 0 || to < 0 || to >= list.length || to === from) return false;
    const target = list[to];
    const order = colOrder.filter((k) => k !== key);
    order.splice(order.indexOf(target) + (to > from ? 1 : 0), 0, key);
    colOrder = order;
    placeColumns();
    saveColumns();
    apply();
    sayCols(L("{name} moved to column {n} of {count}", { name: byKey.get(key).label || key, n: to + 1, count: list.length }));
    return true;
  }
  el.addEventListener("pointerdown", (e) => {
    const th = e.target.closest?.("th[data-dt-movable]");
    if (!th || e.button !== 0 || !el.contains(th) || e.target.closest("[data-dt-resizer]")) return;
    moving = { th, key: th.getAttribute("data-dt-col"), x: e.clientX, id: e.pointerId, on: false, drop: null };
  });
  el.addEventListener("pointermove", (e) => {
    if (!moving || e.pointerId !== moving.id) return;
    if (!moving.on) {
      if (Math.abs(e.clientX - moving.x) < 6) return;
      moving.on = true;
      moving.th.setAttribute("data-dt-moving", "");
      try {
        moving.th.setPointerCapture(e.pointerId);
      } catch {}
    }
    const over = [...headRow().cells].find((c) => {
      const b = c.getBoundingClientRect();
      return c.hasAttribute("data-dt-movable") && !c.hidden && e.clientX >= b.left && e.clientX < b.right;
    });
    $$("[data-dt-drop]").forEach((c) => c.removeAttribute("data-dt-drop"));
    moving.drop = null;
    if (over && over !== moving.th) {
      // Before is the left half, or the right half of a right-to-left table.
      const b = over.getBoundingClientRect(), half = (e.clientX < b.left + b.width / 2) === (along() === 1) ? "before" : "after";
      over.setAttribute("data-dt-drop", half);
      moving.drop = { key: over.getAttribute("data-dt-col"), side: half };
    }
  });
  const endMoving = (e) => {
    if (!moving || e.pointerId !== moving.id) return;
    const m = moving;
    moving = null;
    $$("[data-dt-drop]").forEach((c) => c.removeAttribute("data-dt-drop"));
    m.th.removeAttribute("data-dt-moving");
    if (!m.on) return;
    // A drag isn't a click on the header's sort button.
    const stop = (c) => (c.stopPropagation(), c.preventDefault());
    window.addEventListener("click", stop, { capture: true, once: true });
    setTimeout(() => window.removeEventListener("click", stop, { capture: true }), 0);
    if (!m.drop) return;
    const list = movable(), from = list.indexOf(m.key);
    let to = list.indexOf(m.drop.key) + (m.drop.side === "after" ? 1 : 0);
    if (to > from) to--;
    moveColumn(m.key, to);
  };
  el.addEventListener("pointerup", endMoving);
  el.addEventListener("pointercancel", endMoving);

  // ---- CSV of the rows that pass the filters, in the order and columns shown. A table of
  // rows from `url` that hasn't every one of them asks the API for them all first, in the
  // query's sort, search and filters, a batch at a time (at most `exportMax`).
  function exportCsv() {
    const shownCols = colOrder.map((k) => byKey.get(k)).filter((c) => c && c.field && !hidden.has(c.key));
    if (remote && R.key && (mode === "pages" || cfg.groupRemote || !R.done)) return exportAll(shownCols);
    const seq = (groupList ? groupList.flatMap((x) => x.rows) : filtered).filter((i) => isDataRow(data[i]));
    save(shownCols, seq.map((i) => data[i]));
  }
  function save(shownCols, rows, said) {
    const done = said ?? L(["Exported {n} row", "Exported {n} rows"], { n: rows.length });
    if (/\.xlsx$/i.test(cfg.export)) {
      // Numbers as numbers, in their column's format, and dates as dates.
      const at0 = (c) => (c.decimals != null ? "0." + "0".repeat(c.decimals) : "0.00").replace(/\.$/, "");
      const formats = shownCols.map((c) => (c.format === "percent" ? "percent" : c.format === "currency" ? "#,##" + at0(c) : null));
      const value = (c, v) => {
        const label = c.edit?.type === "select" ? fmt(c, v) : v;
        return c.format && c.format !== "date" && c.format !== "datetime" && isNum(v) ? Number(v) : label;
      };
      const book = [shownCols.map((c) => c.label || c.field), ...rows.map((r) => shownCols.map((c) => value(c, at(kept(r), c.field))))];
      api.emit("export", { rows: rows.length, file: cfg.export });
      window.__irenderSheets.save(window.__irenderSheets.workbook(book, cfg.title || "Rows", formats), cfg.export);
      return sayCols(done);
    }
    const lines = [shownCols.map((c) => c.label || c.field), ...rows.map((r) => shownCols.map((c) => at(kept(r), c.field)))];
    const csv = "﻿" + window.__irenderSheets.toCsv(lines) + "\r\n";
    api.emit("export", { csv, rows: rows.length, file: cfg.export });
    window.__irenderSheets.save(new Blob([csv], { type: "text/csv;charset=utf-8" }), cfg.export);
    sayCols(done);
  }
  let exporting = false;
  async function exportAll(shownCols) {
    if (exporting) return;
    exporting = true;
    const button = $("[data-dt-export]"), q = JSON.parse(R.key), max = cfg.exportMax, rows = [];
    if (button) button.disabled = true;
    let total = null, failed = null;
    try {
      if (!okUrl(q.url)) throw new Error("url");
      // Rows, not a row per group; offsets by what came back, for an API with a smaller limit.
      const p = queryParams({ ...q, groupBy: null });
      while (rows.length < max) {
        p.set("offset", String(rows.length));
        p.set("limit", String(Math.min(500, max - rows.length)));
        const res = await fetch(q.url + (q.url.includes("?") ? "&" : "?") + p, { headers: { accept: "application/json" } });
        if (!res.ok) throw new Error(String(res.status));
        const answer = await res.json();
        const batch = (Array.isArray(answer) ? answer : Array.isArray(answer?.rows) ? answer.rows : []).filter(isObj);
        if (Number.isFinite(answer?.total)) total = answer.total;
        rows.push(...batch.slice(0, max - rows.length));
        if (!batch.length || (total != null && rows.length >= total) || mode === "none") break;
        sayCols(total != null ? L("Exporting {done} of {total} rows…", { done: num(rows.length), total: num(total) }) : L("Exporting {done} rows…", { done: num(rows.length) }));
      }
    } catch (e) {
      failed = e.message;
    }
    exporting = false;
    if (button) button.disabled = false;
    if (failed) return sayCols(L("Couldn't export: {error}", { error: failed }));
    const short = total != null && total > rows.length;
    save(shownCols, rows, short ? L("Exported the first {n} of {total} rows", { n: num(rows.length), total: num(total) }) : null);
  }

  // ---- saved views: a name for the table's sort, filters, search, columns, grouping
  // and page size. Ready-made ones come from `views`; people's own go to `bindViews`.
  const viewsPop = $("[data-dt-views]");
  const presets = (Array.isArray(cfg.views) ? cfg.views : []).filter(isObj).map((v) => ({ ...v, id: String(v.id), preset: true }));
  const ownViews = () => {
    const v = B.views ? api.state[B.views] : local.views;
    return (Array.isArray(v) ? v : []).filter((x) => isObj(x) && !blank(x.id)).map((x) => ({ ...x, id: String(x.id) }));
  };
  // A view from the page's address (`linkParam`) that isn't one of the ready-made ones:
  // someone's own, its settings written into the link.
  let linked = null;
  const allViews = () => [...presets, ...ownViews(), ...(linked ? [linked] : [])];
  const currentViewId = () => {
    const v = B.currentView ? api.state[B.currentView] : local.currentView;
    return blank(v) ? null : String(v);
  };
  // The view a person opens the table with (`bindDefaultView`): an id, "" for the table as
  // it starts, or null for the page's `defaultView`.
  const defaultId = () => {
    const v = B.defaultView ? api.state[B.defaultView] : null;
    return v === null || v === undefined ? null : String(v);
  };
  const opensWith = () => defaultId() ?? (blank(cfg.defaultView) ? "" : String(cfg.defaultView));
  const viewById = (id) => (id === null ? null : allViews().find((v) => v.id === id) ?? null);
  // The table as it starts, which a view's missing parts fall back to.
  const START = {
    sort: cfg.sort ?? null, filters: {}, search: "", groupBy: resolve(cfg.groupBy) ?? null, pageSize: cfg.pageSize,
    columns: { order: cols.map((c) => c.key), widths: {}, hidden: cols.filter((c) => c.hidden).map((c) => c.key) },
  };
  const sorted = (o) => Object.fromEntries(Object.entries(o).sort(([a], [b]) => (a < b ? -1 : 1)));
  // A view in one shape, so two can be compared: blank filters left out, keys in order.
  function full(v) {
    const c = { ...START.columns, ...(isObj(v.columns) ? v.columns : {}) };
    const known = new Set(cols.map((x) => x.key));
    return {
      sort: sortValue(sortList(v.sort === undefined ? START.sort : v.sort)),
      filters: sorted(Object.fromEntries(Object.entries(isObj(v.filters) ? v.filters : {}).filter(([, x]) => active(x)))),
      search: String(v.search ?? "").trim(),
      groupBy: blank(v.groupBy === undefined ? START.groupBy : v.groupBy) ? null : String(v.groupBy === undefined ? START.groupBy : v.groupBy),
      pageSize: Number(v.pageSize) > 0 ? Number(v.pageSize) : START.pageSize,
      columns: {
        order: [...new Set([...(Array.isArray(c.order) ? c.order.map(String) : []), ...cols.map((x) => x.key)])].filter((k) => known.has(k)),
        widths: sorted(Object.fromEntries(Object.entries(isObj(c.widths) ? c.widths : {}).filter(([k, w]) => known.has(k) && Number(w) > 0).map(([k, w]) => [k, Math.round(Number(w))]))),
        hidden: (Array.isArray(c.hidden) ? c.hidden.map(String) : []).filter((k) => known.has(k)).sort(),
      },
    };
  }
  const now = () => full({ sort: get("sort"), filters: filters(), search: get("search"), groupBy: groupField(), pageSize: size, columns: { order: colOrder, widths, hidden: [...hidden] } });
  const edited = (v) => !!v && JSON.stringify(full(v)) !== JSON.stringify(now());
  // The view last shown, to tell a view picked from outside.
  let shownView = null;
  // Shows `v` (null: the table as it starts) and makes it the current view.
  function showView(v) {
    shownView = v ? v.id : null;
    const f = full(v ?? {});
    const set = (name, value) => {
      local[name] = value;
      if (B[name]) api.set(B[name], value);
    };
    set("sort", f.sort);
    set("filters", f.filters);
    set("search", f.search);
    set("page", 1);
    set("groupBy", f.groupBy);
    folded.clear();
    size = f.pageSize;
    loaded = size;
    set("columns", f.columns);
    layoutSig = null;
    set("currentView", v ? v.id : null);
    apply();
    api.emit("view", { id: v ? v.id : null, view: v ?? null });
  }
  function writeViews(list) {
    local.views = list;
    if (B.views) api.set(B.views, list);
    api.emit("views", { views: list });
  }
  const snapshot = () => {
    const f = now();
    return { sort: f.sort, filters: f.filters, search: f.search, groupBy: f.groupBy, pageSize: f.pageSize, columns: f.columns };
  };
  function saveNewView(name) {
    const taken = new Set(allViews().map((v) => v.id));
    let n = 1;
    while (taken.has(`view-${n}`)) n++;
    const v = { id: `view-${n}`, name, ...snapshot() };
    writeViews([...ownViews(), v]);
    local.currentView = shownView = v.id;
    if (B.currentView) api.set(B.currentView, v.id);
    drawViews();
    say(L("Saved view {name}", { name }));
  }
  const say = (t) => {
    const live = $("[data-dt-footer] [data-dt-live]");
    if (live) live.textContent = t;
  };

  // The button names the view shown, marked when it has been changed since.
  function drawViewsButton() {
    const label = drawViewsButton.ready && $("[data-dt-views-label]");
    if (!label) return;
    // A view picked from outside, by its id in `bindCurrentView`, is shown.
    const id = currentViewId();
    if (id !== shownView) {
      shownView = id;
      if (viewById(id)) return queueMicrotask(() => showView(viewById(id)));
    }
    const v = viewById(id);
    const text = v ? String(v.name ?? v.id) : L("Views"), changed = !!v && edited(v);
    // An open menu follows too, unless a name is being typed in it.
    if (naming === null && viewsPop.matches(":popover-open") && viewsPop.__sig !== menuSig(changed)) drawViews();
    if (label.__sig === text + changed) return;
    label.__sig = text + changed;
    label.textContent = text;
    if (changed) label.append(" ", Object.assign(document.createElement("span"), { textContent: L("(edited)") }));
    label.lastElementChild?.setAttribute("data-dt-views-edited", "");
  }
  // The menu: the table as it starts, then each view, then what can be done with them.
  let naming = null; // null, "new", or the id being renamed
  let linkShown = null;

  // ---- links to a view (`linkParam`): a ready-made view by its id; anything else (someone's
  // own, or one changed since) by its settings that aren't the table's own, as `.` and
  // base64url JSON.
  const b64 = (t) => btoa(String.fromCharCode(...new TextEncoder().encode(t))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  const unb64 = (t) => new TextDecoder().decode(Uint8Array.from(atob(t.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0)));
  function linkTo() {
    const v = viewById(currentViewId()), url = new URL(location.href);
    const snap = snapshot(), plain = JSON.stringify(full(snap)) === JSON.stringify(full({}));
    if (v && v.preset && !v.linked && !edited(v)) url.searchParams.set(cfg.linkParam, v.id);
    else if (!v && plain) url.searchParams.delete(cfg.linkParam);
    else {
      const start = full({}), mine = full(snap);
      let o = Object.fromEntries(Object.entries(snap).filter(([k]) => JSON.stringify(mine[k]) !== JSON.stringify(start[k])));
      if (v) o = { name: String(v.name ?? v.id), ...o };
      // Widths left out when the link gets long.
      if (o.columns && JSON.stringify(o).length > 1500) o.columns = { ...o.columns, widths: {} };
      url.searchParams.set(cfg.linkParam, "." + b64(JSON.stringify(o)));
    }
    return url.href;
  }
  function fromLink(p) {
    const known = presets.find((v) => v.id === p);
    if (known) return known;
    if (!p.startsWith(".") || p.length > 8000) return null;
    try {
      const o = JSON.parse(unb64(p.slice(1)));
      if (!isObj(o)) return null;
      const pick = (k) => (Object.hasOwn(o, k) ? { [k]: o[k] } : {});
      return { ...pick("sort"), ...pick("filters"), ...pick("search"), ...pick("groupBy"), ...pick("pageSize"), ...pick("columns"), id: "~link", name: blank(o.name) ? L("Shared view") : String(o.name), preset: true, linked: true };
    } catch {
      return null;
    }
  }
  const menuSig = (changed) => JSON.stringify([currentViewId(), changed, allViews(), defaultId()]);
  function drawViews() {
    if (!viewsPop) return;
    const cur = currentViewId(), v = viewById(cur);
    viewsPop.__sig = menuSig(!!v && edited(v));
    const make = (tag, attrs, text) => {
      const n = document.createElement(tag);
      for (const [k, x] of Object.entries(attrs)) if (x !== null && x !== undefined && x !== false) n.setAttribute(k, x === true ? "" : x);
      if (text !== undefined) n.textContent = text;
      return n;
    };
    const TICK = '<svg width="14" height="14" style="width:calc(14px * var(--size-icon, 1));height:calc(14px * var(--size-icon, 1))" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m3.5 8.5 3 3 6-7"/></svg>';
    const PEN = '<svg width="14" height="14" style="width:calc(14px * var(--size-icon, 1));height:calc(14px * var(--size-icon, 1))" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10.5 2.5l3 3-8 8H2.5v-3z"/></svg>';
    const STAR = '<svg width="14" height="14" style="width:calc(14px * var(--size-icon, 1));height:calc(14px * var(--size-icon, 1))" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" aria-hidden="true"><path d="m8 2 1.8 3.8 4.2.5-3.1 2.9.8 4.1L8 11.3l-3.7 2 .8-4.1L2 6.3l4.2-.5z"/></svg>';
    const BIN = '<svg width="14" height="14" style="width:calc(14px * var(--size-icon, 1));height:calc(14px * var(--size-icon, 1))" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.5 9h6l.5-9"/></svg>';
    const nameBox = (value, label) => {
      const i = make("input", { type: "text", "data-dt-view-name": true, "aria-label": label, placeholder: L("View name") });
      i.value = value;
      return i;
    };
    const items = [make("div", { "data-dt-pop-title": true }, L("Views"))];
    for (const x of [null, ...allViews()]) {
      const id = x ? x.id : "";
      if (x && naming === x.id) {
        items.push(nameBox(String(x.name ?? x.id), L("Rename {name}", { name: String(x.name ?? x.id) })));
        continue;
      }
      const row = make("div", { "data-dt-view": id });
      const name = x ? String(x.name ?? x.id) : L("Default view");
      const pick = make("button", { type: "button", "data-dt-view-pick": id, "aria-current": (x ? x.id : null) === cur ? "true" : null });
      const tick = make("span", { "data-dt-tick": true });
      if ((x ? x.id : null) === cur) tick.innerHTML = TICK;
      pick.append(tick, make("span", {}, name));
      row.append(pick);
      // A star for the view the table opens with.
      if (B.defaultView && !x?.linked) {
        const on = id === opensWith();
        const star = make("button", { type: "button", "data-dt-view-default": id, "aria-pressed": String(on), "aria-label": L("Open with {name}", { name }), title: on ? L("Opens with this view") : L("Open with this view") });
        star.innerHTML = STAR;
        row.append(star);
      }
      if (x && !x.preset) {
        const r = make("button", { type: "button", "data-dt-view-rename": id, "aria-label": L("Rename {name}", { name }), title: L("Rename") });
        r.innerHTML = PEN;
        const d = make("button", { type: "button", "data-dt-view-delete": id, "aria-label": L("Delete {name}", { name }), title: L("Delete") });
        d.innerHTML = BIN;
        row.append(r, d);
      }
      items.push(row);
    }
    const actions = make("div", { "data-dt-view-actions": true });
    if (v && edited(v)) {
      if (!v.preset) actions.append(make("button", { type: "button", "data-dt-view-save": true }, L("Save changes to {name}", { name: String(v.name ?? v.id) })));
      actions.append(make("button", { type: "button", "data-dt-view-revert": true }, L("Undo changes")));
    }
    if (naming === "new") actions.append(nameBox("", L("New view name")));
    else actions.append(make("button", { type: "button", "data-dt-view-new": true }, L("Save as new view…")));
    if (cfg.linkParam) {
      actions.append(make("button", { type: "button", "data-dt-view-copy": true }, L("Copy link")));
      // Where the clipboard can't be written, the link to copy by hand.
      if (linkShown) {
        const box = make("input", { type: "text", readonly: true, "data-dt-view-link": true, "aria-label": L("Link to this view") });
        box.value = linkShown;
        actions.append(box);
      }
    }
    items.push(actions);
    viewsPop.replaceChildren(...items);
    viewsPop.querySelector("[data-dt-view-name]")?.focus();
  }
  viewsPop?.addEventListener("toggle", (e) => {
    if (e.newState === "open") drawViews();
    else naming = linkShown = null;
  });
  viewsPop?.addEventListener("click", (e) => {
    const t = e.target.closest("button");
    if (!t) return;
    e.stopPropagation();
    if (t.matches("[data-dt-view-pick]")) {
      const id = t.getAttribute("data-dt-view-pick");
      showView(id ? viewById(id) : null);
      viewsPop.hidePopover?.();
      return $("[data-dt-views-button]")?.focus();
    }
    if (t.matches("[data-dt-view-new]")) naming = "new";
    else if (t.matches("[data-dt-view-rename]")) naming = t.getAttribute("data-dt-view-rename");
    else if (t.matches("[data-dt-view-delete]")) {
      const id = t.getAttribute("data-dt-view-delete"), gone = viewById(id);
      writeViews(ownViews().filter((v) => v.id !== id));
      if (B.defaultView && defaultId() === id) api.set(B.defaultView, null);
      if (currentViewId() === id) {
        local.currentView = shownView = null;
        if (B.currentView) api.set(B.currentView, null);
      }
      say(L("Deleted view {name}", { name: String(gone?.name ?? id) }));
    } else if (t.matches("[data-dt-view-save]")) {
      const id = currentViewId();
      writeViews(ownViews().map((v) => (v.id === id ? { ...v, ...snapshot() } : v)));
      say(L("Saved view {name}", { name: String(viewById(id)?.name ?? id) }));
    } else if (t.matches("[data-dt-view-revert]")) showView(viewById(currentViewId()));
    else if (t.matches("[data-dt-view-default]")) {
      // Pressed again, a person's own pick goes back to the page's.
      const id = t.getAttribute("data-dt-view-default"), x = viewById(id), name = x ? String(x.name ?? x.id) : L("Default view");
      const off = t.getAttribute("aria-pressed") === "true" && defaultId() !== null;
      if (off || t.getAttribute("aria-pressed") !== "true") api.set(B.defaultView, off ? null : id);
      api.emit("defaultview", { id: off ? null : id });
      say(off ? L("Opens with the usual view") : L("Opens with {name}", { name }));
      drawViews();
      return viewsPop.querySelector(`[data-dt-view-default="${CSS.escape(id)}"]`)?.focus();
    } else if (t.matches("[data-dt-view-copy]")) {
      const href = linkTo();
      api.emit("share", { url: href, id: currentViewId() });
      const done = () => {
        linkShown = null;
        say(L("Link copied"));
      };
      const byHand = () => {
        linkShown = href;
        drawViews();
        const box = viewsPop.querySelector("[data-dt-view-link]");
        box?.focus();
        box?.select();
      };
      if (navigator.clipboard?.writeText) navigator.clipboard.writeText(href).then(done, byHand);
      else byHand();
      return;
    }
    drawViews();
    drawViewsButton();
  });
  viewsPop?.addEventListener("keydown", (e) => {
    const box = e.target.closest?.("[data-dt-view-name]");
    if (!box) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      naming = null;
      drawViews();
      return viewsPop.querySelector("[data-dt-view-new]")?.focus();
    }
    if (e.key !== "Enter") return;
    e.preventDefault();
    const name = box.value.trim();
    if (!name) return;
    if (naming === "new") saveNewView(name);
    else writeViews(ownViews().map((v) => (v.id === naming ? { ...v, name } : v)));
    naming = null;
    drawViews();
    drawViewsButton();
  });
  drawViewsButton.ready = true;
  // A view in the page's address first, taken out of it once shown (so a reload keeps what
  // the person picks next); then, without a current view in state that's still there (which
  // the first `apply` shows), the one the person opens with, or `defaultView`.
  const param = viewsPop && cfg.linkParam ? new URLSearchParams(location.search).get(cfg.linkParam) : null;
  const given = param === null ? null : fromLink(param);
  if (param !== null) {
    const url = new URL(location.href);
    url.searchParams.delete(cfg.linkParam);
    history.replaceState(history.state, "", url.href);
  }
  if (given) {
    if (given.linked) linked = given;
    queueMicrotask(() => showView(given));
  } else if (viewsPop && !viewById(currentViewId()) && opensWith() !== "") {
    const first = viewById(opensWith());
    if (first) queueMicrotask(() => showView(first));
  }

  // ---- changes people make
  const setFilter = (key, c) => {
    const next = { ...filters() };
    if (active(c)) next[key] = c;
    else delete next[key];
    local.page = 1;
    if (B.page) api.set(B.page, 1);
    put("filters", next);
  };
  const goTo = (p) => put("page", p);
  // Nested rows, every one loaded whether open or not: each's children and parent, by key.
  let family = null;
  function familyOf() {
    if (family && family.version === treeVersion && family.data === data) return family;
    const kidsOf = new Map(), parentOf = new Map(), rowOf_ = new Map(), groups = new Set();
    // Groups from the API are walked too (their key is never picked, only their rows).
    const walk = (list, parent) => {
      for (const r of list) {
        const group = isGroupRow(r);
        if (!isDataRow(r) && !group) continue;
        const k = keyOf(rowKey(r, -1));
        if (group) groups.add(k);
        else rowOf_.set(k, r);
        if (parent !== null) parentOf.set(k, parent);
        const ch = (childrenOf(r, -1) ?? []).filter((c) => isDataRow(c) || isGroupRow(c));
        kidsOf.set(k, ch.map((c) => keyOf(rowKey(c, -1))));
        walk(ch, k);
      }
    };
    walk(tree.parent ? data.filter((_, i) => meta[i]?.depth === 0) : remote ? R.rows : rows(), null);
    family = { version: treeVersion, data, kidsOf, parentOf, rowOf: rowOf_, groups };
    return family;
  }
  const cascading = () => !!tree && cfg.selectChildren !== false;
  // Every row under `k`, loaded.
  function under(k, f = familyOf()) {
    const out = [];
    for (const c of f.kidsOf.get(k) ?? []) out.push(c, ...under(c, f));
    return out;
  }
  // Groups from the API picked as a whole: rows that load under them later come picked.
  const groupsPicked = new Set();
  // Whether the row with key `k` can be picked (a row that isn't loaded can).
  const pickable = (k, f) => {
    if (cfg.selectWhen == null) return true;
    const r = f.rowOf.get(k);
    return r === undefined || canSelect(r);
  };
  function toggleRows(keys, on) {
    const picked = new Map(selection().map((k) => [keyOf(k), k]));
    if (cascading()) {
      // A row brings the rows under it that can be picked; then each row above is picked
      // when all its children are (a child that can't be picked counts by the rows under
      // it, or not at all).
      const f = familyOf(), raw = (k) => rowKey(f.rowOf.get(k) ?? {}, -1);
      const touched = new Set();
      for (const key of keys) {
        const top = keyOf(key);
        if (f.groups.has(top)) {
          on ? groupsPicked.add(top) : groupsPicked.delete(top);
          // Its rows not loaded yet: load them, and they come picked.
          const i = data.findIndex((r, n) => isGroupRow(r) && keyOf(rowKey(r, n)) === top);
          if (on && i >= 0 && !kids.has(top) && !kidsLoading.has(top)) loadChildren(data[i], i, top);
        }
        for (const k of [top, ...under(top, f)]) {
          if (f.groups.has(k) || !pickable(k, f)) continue;
          touched.add(k);
          if (on) picked.set(k, f.rowOf.has(k) ? raw(k) : key);
          else picked.delete(k);
        }
      }
      const done = (c) => {
        if (!f.groups.has(c) && pickable(c, f)) return picked.has(c);
        const below = (f.kidsOf.get(c) ?? []).map(done).filter((x) => x !== null);
        return below.length ? below.every(Boolean) : null;
      };
      const seen = new Set();
      for (const k of touched) {
        for (let p = f.parentOf.get(k); p !== undefined && !seen.has(p); p = f.parentOf.get(p)) {
          seen.add(p);
          const below = (f.kidsOf.get(p) ?? []).map(done).filter((x) => x !== null);
          const all = below.length > 0 && below.every(Boolean);
          if (f.groups.has(p)) all ? groupsPicked.add(p) : groupsPicked.delete(p);
          else if (!pickable(p, f)) continue;
          else if (all) picked.set(p, raw(p));
          else picked.delete(p);
        }
      }
    } else {
      let byKey = null;
      const ok = (k) => {
        if (cfg.selectWhen == null) return true;
        byKey ??= new Map(data.map((r, i) => [keyOf(rowKey(r, i)), r]));
        const r = byKey.get(k);
        return r === undefined || canSelect(r);
      };
      for (const key of keys) if (ok(keyOf(key))) on ? picked.set(keyOf(key), key) : picked.delete(keyOf(key));
    }
    put("selection", [...picked.values()]);
    api.emit("select", { selection: get("selection") });
  }
  function clickRow(tr) {
    const { row } = rowOf(tr);
    // A group row opens and closes its group.
    if (isGroupRow(row)) return toggleNode(indexOf(tr));
    if (isMoreRow(row)) return loadGroupMore(row);
    if (B.row) api.set(B.row, joined(row));
    api.emit("rowclick", { row });
  }
  function toggleDetail(tr) {
    const k = keyOf(rowOf(tr).key);
    expanded.has(k) ? expanded.delete(k) : expanded.add(k);
    apply();
  }

  el.addEventListener("click", (e) => {
    const t = e.target.closest("button, [data-dt-row]");
    if (!t || !el.contains(t)) return;
    if (t.matches("[data-dt-fold]")) {
      const k = t.closest("[data-dt-group]").getAttribute("data-dt-group");
      folded.has(k) ? folded.delete(k) : folded.add(k);
      apply();
      // Its header row was redrawn: focus its new button.
      return groupRows.get(k)?.querySelector("[data-dt-fold]")?.focus();
    }
    // A joined cell's retry names its column; the table's own (rows that failed to load)
    // names none and is handled below.
    if (t.matches("[data-dt-retry]") && t.getAttribute("data-dt-retry")) {
      const e = cfg.expand?.[t.getAttribute("data-dt-retry")];
      return e && D?.retry(e.source, null);
    }
    if (t.matches("[data-dt-export]")) return exportCsv();
    if (t.matches("[data-dt-problems]")) {
      problemsOnly = !problemsOnly;
      local.page = 1;
      if (B.page) api.set(B.page, 1);
      return apply();
    }
    if (t.matches("[data-dt-load-group]")) return loadGroupMore(rowOf(t.closest("[data-dt-row]")).row);
    if (t.matches("[data-dt-open-all]")) return openAll(t.getAttribute("data-dt-open-all") === "true");
    if (t.matches("[data-dt-sort]")) {
      const field = byKey.get(t.getAttribute("data-dt-sort")).sortField;
      let keys = sortList(get("sort"));
      const k = keys.find((s) => s.field === field);
      // Ascending, descending, then off. Shift adds the column to the sort.
      const next = !k ? { field, desc: false } : !k.desc ? { field, desc: true } : null;
      keys = e.shiftKey ? keys.filter((s) => s.field !== field) : [];
      if (next) keys.push(next);
      put("sort", sortValue(keys));
    } else if (t.matches("[data-dt-go]")) {
      const go = t.getAttribute("data-dt-go"), page = Math.trunc(Number(get("page")) || 1);
      goTo(go === "first" ? 1 : go === "last" ? pages : go === "prev" ? Math.max(1, page - 1) : Math.min(pages, page + 1));
    } else if (t.matches("[data-dt-twisty]")) {
      toggleNode(indexOf(t.closest("[data-dt-row]")));
    } else if (t.matches("[data-dt-load]")) {
      loadMore();
    } else if (t.matches("[data-dt-retry]")) {
      R.error = false;
      fetchBatch();
      apply();
    } else if (t.matches("[data-dt-reset]")) {
      local.page = 1;
      if (B.page) api.set(B.page, 1);
      if (B.search) api.set(B.search, "");
      local.search = "";
      put("filters", {});
    } else if (t.matches("[data-dt-clear]")) {
      setFilter(t.closest("[data-dt-filter]").getAttribute("data-dt-filter"), null);
    } else if (t.matches("[data-dt-select-all]")) {
      toggleRows(filtered.filter((i) => canSelect(data[i])).map((i) => rowKey(data[i], i)), true);
    } else if (t.matches("[data-dt-clear-selection]")) {
      groupsPicked.clear();
      put("selection", []);
      api.emit("select", { selection: [] });
    } else if (t.matches("[data-dt-expand]")) {
      toggleDetail(t.closest("[data-dt-row]"));
    } else if (t.matches("[data-dt-row]")) {
      // A click on the row itself, not on something inside it that acts (a control,
      // a link, a chart).
      const inner = e.target.closest("a, button, input, select, textarea, label, summary, [data-i-on], [data-i-x]");
      if (inner && inner !== t && t.contains(inner)) return;
      focusKey = t.__k;
      roving();
      clickRow(t);
    }
  });

  el.addEventListener("change", (e) => {
    const t = e.target;
    if (t.matches("[data-dt-select]")) {
      const tr = t.closest("[data-dt-row]"), { key } = rowOf(tr);
      // Shift selects every shown row between this one and the last one clicked.
      const rowsShown = visibleRows();
      const from = lastClicked ? rowsShown.indexOf(lastClicked) : -1, to = rowsShown.indexOf(tr);
      if (t.__shift && from >= 0 && to >= 0) {
        const span = rowsShown.slice(Math.min(from, to), Math.max(from, to) + 1).map(rowOf).filter((r) => canSelect(r.row)).map((r) => r.key);
        toggleRows(span, t.checked);
      } else toggleRows([key], t.checked);
      lastClicked = tr;
    } else if (t.matches("[data-dt-select-page]")) {
      toggleRows(shown.filter((i) => canSelect(data[i])).map((i) => rowKey(data[i], i)), t.checked);
    } else if (t.matches("[data-dt-select-group]")) {
      const x = groupList?.find((g) => g.key === t.closest("[data-dt-group]").getAttribute("data-dt-group"));
      if (x) toggleRows(x.rows.filter((i) => canSelect(data[i])).map((i) => rowKey(data[i], i)), t.checked);
    } else if (t.matches("[data-dt-show]")) {
      t.checked ? hidden.delete(t.getAttribute("data-dt-show")) : hidden.add(t.getAttribute("data-dt-show"));
      if (B.columns || local.columns || cfg.reorderable || cfg.resizable) saveColumns();
      apply();
    } else if (t.matches("[data-dt-group-by]")) {
      const v = t.value || null;
      local.page = 1;
      if (B.page) api.set(B.page, 1);
      folded.clear();
      if (B.groupBy) api.set(B.groupBy, v);
      else {
        local.groupBy = v;
        apply();
      }
      api.emit("group", { field: v });
    } else if (t.matches("[data-dt-size]")) {
      size = Math.max(1, Number(t.value) || cfg.pageSize);
      local.page = 1;
      if (B.page) api.set(B.page, 1);
      else apply();
    } else if (t.matches("[data-dt-calendar]") && el.contains(t)) {
      // A date filter's calendar: a finished range, or nothing, filters.
      const r = e.detail?.range;
      if (r?.from && !r.to) return;
      setFilter(t.closest("[data-dt-filter]").getAttribute("data-dt-filter"), r?.from ? { from: r.from, to: r.to } : null);
    } else if (t.matches("[data-dt-pick]")) {
      const pop = t.closest("[data-dt-filter]");
      const values = [...pop.querySelectorAll("[data-dt-pick]")].filter((b) => b.checked).map((b) => b.__v);
      setFilter(pop.getAttribute("data-dt-filter"), values);
    }
  });
  // Checkbox clicks carry Shift; `change` doesn't.
  el.addEventListener("click", (e) => {
    if (e.target.matches?.("[data-dt-select]")) e.target.__shift = e.shiftKey;
  }, true);

  el.addEventListener("input", (e) => {
    const t = e.target;
    if (t.matches("[data-dt-search]")) {
      local.page = 1;
      if (B.page) api.set(B.page, 1);
      put("search", t.value);
    } else if (t.matches("[data-dt-op]")) {
      const pop = t.closest("[data-dt-filter]"), key = pop.getAttribute("data-dt-filter");
      const c = {};
      for (const i of pop.querySelectorAll("[data-dt-op]")) {
        if (i.value === "") continue;
        c[i.getAttribute("data-dt-op")] = i.type === "number" ? Number(i.value) : i.value;
      }
      setFilter(key, Object.keys(c).length ? c : null);
    }
  });

  // A select filter lists its choices when it opens.
  for (const p of $$("[data-dt-filter]")) p.addEventListener("toggle", (e) => e.newState === "open" && options(p));

  el.addEventListener("keydown", (e) => {
    let t = e.target;
    // A key while the scroll area holds a row's focus: the row is drawn and focused, and
    // the key acts from it.
    if (t === scroller && lost != null && navigable && /^(Arrow|Home$|End$|Page|Enter$| $|\*$)/.test(e.key)) {
      const n = shown.findIndex((i) => keyOf(rowKey(data[i], i)) === lost);
      if (n < 0) return void (lost = null);
      const tr = () => $(`[data-dt-body] > [data-dt-row="${n}"]`);
      if (!tr()) {
        scroller.scrollTop = Math.max(0, ($("thead")?.offsetHeight ?? 0) + n * est - scroller.clientHeight / 2);
        apply();
      }
      if (!tr()) return;
      t = tr();
      lost = null;
      t.focus({ preventScroll: true });
    }
    if (t.matches("[data-dt-search]") && e.key === "Escape" && t.value) {
      e.preventDefault();
      t.value = "";
      t.dispatchEvent(new Event("input", { bubbles: true }));
      return;
    }
    if (t.matches("[data-dt-resizer]") && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
      e.preventDefault();
      const k = t.getAttribute("data-dt-resizer"), w = widths[k] ?? t.closest("th").getBoundingClientRect().width;
      widths[k] = Math.max(48, Math.round(w + (side(e.key) === "ArrowRight" ? 1 : -1) * (e.shiftKey ? 4 : 16)));
      drawWidths();
      saveColumns();
      return apply();
    }
    const th = t.closest?.("th[data-dt-movable]");
    if (cfg.reorderable && e.altKey && th && el.contains(th) && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
      e.preventDefault();
      const k = th.getAttribute("data-dt-col"), list = movable();
      moveColumn(k, list.indexOf(k) + (side(e.key) === "ArrowRight" ? 1 : -1));
      return t.isConnected && t.focus();
    }
    if (!navigable || !t.matches("[data-dt-row]")) return;
    // Positions count over every shown row: a virtual table draws the target first.
    const list = visibleRows();
    const n = cfg.listed ? Number(t.getAttribute("data-dt-row")) : list.indexOf(t);
    const last = (cfg.listed ? shown.length : list.length) - 1;
    const rowAt = (to) => (cfg.listed ? $(`[data-dt-body] > [data-dt-row="${to}"]`) : list[to]);
    const move = (to) => {
      e.preventDefault();
      to = Math.max(0, Math.min(last, to));
      let next = rowAt(to);
      if (!next && cfg.virtual) {
        scroller.scrollTop = Math.max(0, ($("thead")?.offsetHeight ?? 0) + to * est - scroller.clientHeight / 2);
        apply();
        next = rowAt(to);
      }
      if (!next) return;
      focusKey = next.__k;
      roving();
      next.focus();
    };
    switch (e.key) {
      case "ArrowDown": return move(n + 1);
      case "ArrowUp": return move(n - 1);
      case "Home": return move(0);
      case "End": return move(last);
      case "PageDown":
      case "PageUp": {
        if (mode !== "pages") return move(n + (e.key === "PageDown" ? 10 : -10));
        e.preventDefault();
        const p = e.key === "PageDown" ? Math.min(pages, page + 1) : Math.max(1, page - 1);
        if (p === page) return move(e.key === "PageDown" ? last : 0);
        focusKey = null;
        goTo(p);
        return visibleRows()[0]?.focus();
      }
      case " ":
        if (!cfg.selectable) return;
        e.preventDefault();
        {
          // The row's box decides: a group's (or a parent's that picks only the rows
          // under it) ticks what it ticks; a disabled one does nothing.
          const box = t.querySelector("[data-dt-select]");
          if (!box || box.disabled || !(isDataRow(rowOf(t).row) || box.hasAttribute("data-dt-group-box"))) return;
          return toggleRows([rowOf(t).key], !box.checked);
        }
      case "Enter":
        e.preventDefault();
        if (B.row || !isDataRow(rowOf(t).row)) return clickRow(t);
        if (cfg.detail) return toggleDetail(t);
        return;
      case "*":
        // Every row beside this one opens, as in a tree.
        if (!tree) return;
        e.preventDefault();
        {
          const m = meta[indexOf(t)];
          const sibs = data.map((_, j) => j).filter((j) => meta[j]?.parent === m?.parent && meta[j].has && !meta[j].open);
          // All at once: each opening moves the rows after it.
          for (const j of sibs) {
            const k = keyOf(rowKey(data[j], j));
            if (tree.all) toggled.delete(k);
            else toggled.add(k);
            if (lazy(data[j], j) && !kidsLoading.has(k)) loadChildren(data[j], j, k);
          }
          treeVersion++;
          apply();
        }
        return;
      case "ArrowRight":
      case "ArrowLeft":
        if (tree) {
          // Right opens a row, then steps into it; Left closes it, then steps out.
          e.preventDefault();
          const i = indexOf(t), m = meta[i];
          if (!m) return;
          if (side(e.key) === "ArrowRight") return m.has && !m.open ? toggleNode(i, true) : m.open ? move(n + 1) : undefined;
          if (m.open) return toggleNode(i, false);
          if (m.parent >= 0) return move(cfg.listed ? shown.indexOf(m.parent) : n);
          return;
        }
        if (!cfg.detail) return;
        e.preventDefault();
        if (expanded.has(t.__k) !== (side(e.key) === "ArrowRight")) toggleDetail(t);
    }
  });

  // Editable cells (table_edit.js).
  if (cfg.edit && window.__irenderTableEdit) {
    edit = window.__irenderTableEdit({
      el, api, cfg, $, $$, body, scroller, table, at, blank, rowKey, keyOf, indexOf, side, L, announce, resolve, isDataRow, remote, localeOf,
      data: () => data,
      shown: () => shown,
      selection,
      clearSelection: () => (groupsPicked.clear(), put("selection", [])),
      remoteRows: () => R.rows,
      setRemote: (rows) => {
        R.rows = rows;
        apply();
      },
      // Draws the row at `pos` of a virtual table.
      scrollTo: (pos) => {
        scroller.scrollTop = Math.max(0, ($("thead")?.offsetHeight ?? 0) + pos * est - scroller.clientHeight / 2);
        apply();
      },
      // Shows row `i` of the data: the page it's on, or the batch it's in.
      reveal: (i) => {
        const pos = filtered.indexOf(i);
        if (pos < 0 || remote) return;
        if (mode === "pages" && !entries) goTo(Math.floor(pos / size) + 1);
        else if (mode === "more" || mode === "scroll") {
          loaded = Math.max(loaded, pos + 1);
          apply();
        }
      },
      test: (e, row) => window.__irender.evaluate(e, { ...env(), row }),
    });
  }
  apply();
  return { update: apply };
};
