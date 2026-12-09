// irender-ui-kit: the `ui-kanban` behaviour. Draws the board from `columns` and `cards`
// whenever they change (the server drew the first one the same way), and moves cards:
// - dragging a card onto a column, between cards (a line shows where it lands);
// - Alt with the arrow keys on a focused card: Up and Down within its column, Left and
//   Right to the next column, keeping its place as near as it can;
// - the arrow keys alone move focus between cards, Enter opens one (`bindCard`, `open`).
// A move rewrites `bindCards` (the card's `column`, and the order), and fires `move`.
// "Add card" puts a name box at the bottom of a column: Enter adds the card.
// The columns' and cards' own field names may differ from the board's (`columnFields`,
// `cardFields`): reads go through them, and writes set those fields, keeping the rest.
//
// With `swimlanes` (a field), the board is a row of cells per lane, one per column: a
// card's cell is its column and its lane (the field's value), and moving it to another
// lane writes the field. Up and Down go on into the next lane at a cell's ends, and Alt
// with them moves a card there. With `reorderable`, a grip on each column's header moves
// the column (dragged, by touch after a hold, or Left and Right on it), writing the order to `bindColumns`;
// with lanes, a grip on each lane's header moves the lane (Up and Down on it), writing
// the lanes' order to `bindLanes`.
// With `filter` (`{ field: condition }`, as the data table's and `ui-chart`'s), only the
// cards that pass are drawn; moves place a card among the ones shown and keep the rest.
//
// Long columns: `showCards` draws a column's first so many cards (a number, or one per
// column by id), with "Show n more" under them for the next as many. A column whose
// `total` is more than the cards it has (or whose `hasMore` says so) gets Load more once
// all its cards show: a `more` event with the column, how many cards it has, and the id
// of its last (`last`), for the page to fetch the next ones and add them to `cards`.
// A card whose id is on the board twice is drawn once, where it comes first, so a page
// that overlaps what's already here doesn't double a card. Moves name the cards the card
// lands between (`prev` above it, `next` below), which stay right when the column isn't
// all here.
//
// With a height, each column scrolls its own cards (the CSS); a redraw keeps where each
// was scrolled to, and dragging a card near a column's top or bottom scrolls it.
(window.__irenderBehaviors ||= {})["ui-kanban"] = (el, api) => {
  const cfg = api.config;
  // Interface text in the document's words (its `labels`), by the English.
  const L = (text, vars) => window.__irender.label(text, vars);
  // Right to left, Left and Right swap: the next one is on the left.
  const side = (k) => (getComputedStyle(el).direction === "rtl" ? { ArrowLeft: "ArrowRight", ArrowRight: "ArrowLeft" }[k] ?? k : k);

  const $ = (s, from = el) => from.querySelector(s);
  const $$ = (s, from = el) => [...from.querySelectorAll(s)];
  const board = $("[data-kb-board]");
  // With children, the cards' content is the page's own: a hidden list holding their
  // template, copied into each cell and given that cell's cards.
  const proto = $("[data-kb-proto]");
  let supplies = [];
  const live = $("[data-kb-live]");
  const isObj = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
  const env = () => {
    const s = api.scope?.();
    return s ? { ...api.state, ...s } : api.state;
  };
  const resolve = (v) => (isObj(v) && "$irender" in v && Object.keys(v).length === 1 ? window.__irender.evaluate(v.$irender, env()) : v);
  const at = (r, f) => String(f).split(".").reduce((x, k) => (x !== null && typeof x === "object" ? x[k] : undefined), r);
  // `r` with dotted field `f` set to `v`, copying the objects on the way (the rest kept).
  const put = (r, f, v) => {
    const path = String(f).split(".");
    const set = (o, i) => (i === path.length - 1 ? { ...o, [path[i]]: v } : { ...o, [path[i]]: set(isObj(o[path[i]]) ? o[path[i]] : {}, i + 1) });
    return set(isObj(r) ? r : {}, 0);
  };
  // The columns' and cards' fields by the board's names: their own through `columnFields`
  // and `cardFields` (names or dotted paths, which may follow state), read again on each draw.
  const COL = ["id", "title", "tone", "limit", "total", "hasMore"];
  const CARD = ["id", "column", "title", "description", "tags", "assignee", "due", "priority"];
  const named = (names, given) => Object.fromEntries(names.map((n) => [n, isObj(given) && typeof given[n] === "string" && given[n] ? given[n] : n]));
  let CF, KF;
  const readFields = () => {
    CF = named(COL, deep(cfg.columnFields));
    KF = named(CARD, deep(cfg.cardFields));
  };
  // A card's field by the board's name.
  const K = (c, n) => at(c, KF[n]);
  // A column as the board uses it: `{ id, title, tone, limit }`, from its own fields (or a plain name).
  const view = (c) => {
    if (!isObj(c)) return { id: c, title: c };
    const id = at(c, CF.id);
    return { id, title: at(c, CF.title) ?? id, tone: at(c, CF.tone), limit: at(c, CF.limit), total: at(c, CF.total), hasMore: at(c, CF.hasMore) };
  };
  const columns = () => (Array.isArray(resolve(cfg.columns)) ? resolve(cfg.columns) : []).map(view);
  const key = (v) => (v == null ? "" : String(v));
  // The cards, each id once (where it first comes), for the same list the same answer.
  let seenList = null, seenOnce = [];
  const allCards = () => {
    const list = resolve(cfg.cards);
    if (!Array.isArray(list)) return [];
    if (list !== seenList) {
      const ids = new Set();
      seenList = list;
      seenOnce = list.filter((c) => {
        const id = key(K(c, "id"));
        if (id === "" || !ids.has(id)) return ids.add(id), true;
        return false;
      });
      if (seenOnce.length === list.length) seenOnce = list;
    }
    return seenOnce;
  };
  const say = (text) => {
    live.textContent = "";
    setTimeout(() => (live.textContent = text), 30);
  };
  const collapsed = new Set((cfg.collapsed ?? []).map(key));
  const PRIORITY = { urgent: "danger", critical: "danger", high: "warning", medium: "info", normal: "info", low: "neutral" };
  const initialsOf = (name) => String(name ?? "").split(/\s+/).filter(Boolean).slice(0, 2).map((w) => w[0].toUpperCase()).join("");

  // ---- `filter`: the data table's conditions (`matches` in data_table.js), so one
  // `ui-filters` panel can narrow a board, a table and a chart alike
  const blank = (v) => v === null || v === undefined || v === "";
  const isNum = (v) => typeof v === "number" || (typeof v === "string" && v.trim() !== "" && !isNaN(v));
  const looksLikeDate = (v) => typeof v === "string" && /^\d{4}-\d{2}/.test(v) && !isNaN(Date.parse(v));
  const fold = (s) => String(s ?? "").normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
  const same = (a, b) => a === b || (!blank(a) && !blank(b) && typeof a !== "object" && typeof b !== "object" && String(a) === String(b));
  const cmp = (a, b) => {
    if (isNum(a) && isNum(b)) return Number(a) - Number(b);
    if (looksLikeDate(a) && looksLikeDate(b)) return Date.parse(a) - Date.parse(b);
    return String(a ?? "").localeCompare(String(b ?? ""), cfg.locale || undefined, { numeric: true, sensitivity: "base" });
  };
  const endOfDay = (b) => (typeof b === "string" && /^\d{4}-\d{2}-\d{2}$/.test(b) ? b + "T23:59:59.999" : b);
  const OPS = {
    from: (v, b) => cmp(v, b) >= 0,
    to: (v, b) => cmp(v, looksLikeDate(v) ? endOfDay(b) : b) <= 0,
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
    if (Object.hasOwn(c, "empty")) return blank(c.empty) || (c.empty ? blank(v) : !blank(v));
    const ops = Object.keys(c).filter((k) => Object.hasOwn(OPS, k));
    if (!ops.length) return same(v, c[field]);
    return ops.every((k) => blank(c[k]) || (!blank(v) && OPS[k](v, c[k])));
  }
  // The filter, with any state it uses read (it may be `{ owner: "{{ who }}" }`).
  const deep = (v) => (Array.isArray(v) ? v.map(deep) : isObj(v) ? ("$irender" in v && Object.keys(v).length === 1 ? resolve(v) : Object.fromEntries(Object.entries(v).map(([k, x]) => [k, deep(x)]))) : v);
  const filter = () => {
    const f = deep(cfg.filter);
    return isObj(f) ? f : null;
  };
  readFields();
  const passes = (c, f = filter()) => !f || Object.entries(f).every(([field, cond]) => matches(at(c, field), cond, field));
  // The cards shown: every card, or those that pass the filter.
  const cards = () => {
    const all = allCards(), f = filter();
    return f ? all.filter((c) => passes(c, f)) : all;
  };

  // ---- lanes: one per value of the `swimlanes` field, in `lanes`' order or as they come.
  // The field may follow state, so it's read again on each draw.
  let laneField = resolve(cfg.swimlanes) || null;
  // A lane's key from a card's value: a name (or label, id) for an object, else the text.
  const laneKey = (v) => (v == null || v === "" ? "" : isObj(v) ? key(v.name ?? v.label ?? v.id) : key(v));
  const laneName = (v) => (v == null || v === "" ? L("No {field}", { field: String(laneField) }) : isObj(v) ? String(v.name ?? v.label ?? v.id) : String(v));
  function lanes() {
    if (!laneField) return [{ key: null }];
    const out = new Map();
    for (const l of Array.isArray(resolve(cfg.lanes)) ? resolve(cfg.lanes) : []) {
      const v = isObj(l) && "value" in l ? l.value : l;
      out.set(laneKey(v), { key: laneKey(v), value: v, name: isObj(l) && l.label != null ? String(l.label) : laneName(v) });
    }
    for (const c of cards()) {
      const v = at(c, laneField), k = laneKey(v);
      if (!out.has(k)) out.set(k, { key: k, value: v, name: laneName(v) });
    }
    // Cards without a value last.
    const list = [...out.values()];
    return [...list.filter((l) => l.key !== ""), ...list.filter((l) => l.key === "")];
  }
  const laneOf = (c) => (laneField ? laneKey(at(c, laneField)) : null);
  const foldedLanes = new Set();

  // ---- long columns: `showCards` per column, and how many more each cell has shown
  // (by "column|lane"); a cell opened by Load more shows all it gets.
  const more = new Map();
  const capOf = (col) => {
    const s = deep(cfg.showCards);
    const n = isObj(s) ? s[key(col)] : s;
    return n == null || n === "" || !(Number(n) > 0) ? null : Math.floor(Number(n));
  };
  const limitOf = (col, lane) => {
    const cap = capOf(col), extra = more.get(cellKey(col, lane));
    return cap == null || extra === Infinity ? Infinity : cap + (extra ?? 0);
  };
  // The server has more of column `col`: its `hasMore`, else a `total` above what's here.
  const serverMore = (col) => {
    if (col.hasMore != null) return !!col.hasMore;
    return col.total != null && col.total !== "" && allCards().filter((c) => key(K(c, "column")) === key(col.id)).length < Number(col.total);
  };
  // `loading`: true, a column's id, or a list of them.
  const loadingCol = (id) => {
    const l = resolve(cfg.loading);
    return l === true || (Array.isArray(l) ? l.map(key).includes(id) : l != null && l !== false && key(l) === id);
  };
  let loadAsked = null; // { col, n }: Load more pressed in column col, with n cards then

  // ---- drawing (the same markup as kanban.rs)
  const make = (tag, attrs = {}, text) => {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) if (v !== null && v !== undefined && v !== false) e.setAttribute(k, v === true ? "" : v);
    if (text !== undefined) e.textContent = text;
    return e;
  };
  const svg = {
    plus: '<svg width="14" height="14" style="width:calc(14px * var(--size-icon, 1));height:calc(14px * var(--size-icon, 1))" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" aria-hidden="true"><path d="M8 3v10M3 8h10"/></svg>',
    fold: '<svg data-flip width="14" height="14" style="width:calc(14px * var(--size-icon, 1));height:calc(14px * var(--size-icon, 1))" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10 3.5 5.5 8 10 12.5"/></svg>',
    lane: '<svg width="14" height="14" style="width:calc(14px * var(--size-icon, 1));height:calc(14px * var(--size-icon, 1))" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 6l4 4 4-4"/></svg>',
    grip: '<svg width="10" height="14" viewBox="0 0 10 14" fill="currentColor" aria-hidden="true"><circle cx="2.5" cy="2.5" r="1.2"/><circle cx="7.5" cy="2.5" r="1.2"/><circle cx="2.5" cy="7" r="1.2"/><circle cx="7.5" cy="7" r="1.2"/><circle cx="2.5" cy="11.5" r="1.2"/><circle cx="7.5" cy="11.5" r="1.2"/></svg>',
  };
  // `fields`: more of a card, each a line: text, a badge, a progress bar or a date.
  function fieldEl(f, c) {
    const v = at(c, f.field);
    if (v == null || v === "") return null;
    const row = make("div", { "data-kb-field": f.field });
    if (f.label) row.append(make("span", { "data-kb-field-label": "" }, String(f.label)));
    if (f.cell === "badge") row.append(make("span", { "data-kb-badge": "", "data-tone": (isObj(f.tones) ? f.tones[String(v)] : null) ?? "neutral" }, String(v)));
    else if (f.cell === "progress") {
      const n = Math.max(0, Math.min(100, Number(v) || 0));
      const bar = make("span", { "data-kb-progress": "", role: "progressbar", "aria-valuenow": n, "aria-valuemin": 0, "aria-valuemax": 100, "aria-label": f.label ? String(f.label) : String(f.field) });
      bar.append(make("span", { style: `width: ${n}%` }));
      row.append(bar, make("span", { "data-kb-field-value": "" }, `${n}%`));
    } else if (f.cell === "date") {
      const d = /^\d{4}-\d{2}-\d{2}$/.test(String(v)) ? new Date(`${v}T00:00`) : new Date(v);
      row.append(make("span", { "data-kb-field-value": "" }, Number.isNaN(+d) ? String(v) : d.toLocaleDateString(cfg.locale || undefined, { day: "numeric", month: "short" })));
    } else row.append(make("span", { "data-kb-field-value": "" }, String(v)));
    return row;
  }
  // What a card is called: its title, priority, due date and assignee.
  const labelOf = (c) =>
    [K(c, "title"), K(c, "priority") && L("{priority} priority", { priority: String(K(c, "priority")) }), K(c, "due") && L("due {date}", { date: String(K(c, "due")) }), assignee(c)?.name && L("assigned to {name}", { name: assignee(c).name })].filter(Boolean).join(", ");
  function card(c) {
    const a = make("article", { "data-kb-card": key(K(c, "id")), tabindex: -1, draggable: cfg.movable ? "true" : null, "aria-roledescription": L("card") });
    a.setAttribute("aria-label", labelOf(c));
    a.append(make("div", { "data-kb-title": "" }, String(K(c, "title") ?? "")));
    const desc = K(c, "description");
    if (desc) a.append(make("p", { "data-kb-desc": "" }, String(desc)));
    const list = resolve(cfg.fields);
    const fields = (Array.isArray(list) ? list : []).map((f) => fieldEl(isObj(f) ? f : { field: f }, c)).filter(Boolean);
    if (fields.length) {
      const box = make("div", { "data-kb-fields": "" });
      box.append(...fields);
      a.append(box);
    }
    const tags = Array.isArray(K(c, "tags")) ? K(c, "tags") : [];
    if (tags.length) {
      const t = make("div", { "data-kb-tags": "" });
      for (const tag of tags) t.append(make("span", { "data-tone": isObj(tag) ? tag.tone ?? "neutral" : "neutral" }, String(isObj(tag) ? tag.label ?? tag.text ?? "" : tag)));
      a.append(t);
    }
    const who = assignee(c);
    const priority = K(c, "priority"), due = K(c, "due");
    if (priority || due || who) {
      const f = make("div", { "data-kb-foot": "" });
      if (priority) f.append(make("span", { "data-kb-priority": "", "data-tone": PRIORITY[String(priority).toLowerCase()] ?? "neutral" }, String(priority)));
      if (due) f.append(make("span", { "data-kb-due": "" }, String(due)));
      if (who) {
        const av = make("span", { "data-kb-avatar": "", title: who.name ?? "" });
        if (who.avatar) av.append(make("img", { src: who.avatar, alt: "" }));
        else av.textContent = who.initials || initialsOf(who.name);
        f.append(av);
      }
      a.append(f);
    }
    return a;
  }
  const assignee = (c, a = K(c, "assignee")) => (a == null || a === "" ? null : isObj(a) ? a : { name: String(a) });
  let focusId = null;
  let adding = null; // the cell with a name box open, as "column|lane"
  const cellKey = (col, lane) => `${col}|${lane ?? ""}`;
  // A column's header: its dot, title, count (of every lane), fold button and grip.
  function header(col, mine) {
    // Filtered, "2 of 5"; a limit counts every card in the column, and `total` those
    // the server has too.
    const here = allCards().filter((c) => key(K(c, "column")) === key(col.id)).length;
    const total = col.total != null && col.total !== "" ? Math.max(Number(col.total) || 0, here) : here;
    const id = key(col.id), title = String(col.title ?? id);
    const head = make("header", { "data-kb-head": "" });
    if (cfg.reorderable) {
      const g = make("button", { type: "button", "data-kb-grip": id, draggable: "true", "aria-label": L("Move column {name}", { name: title }), title: L("Drag, or press Left or Right, to move the column") });
      g.innerHTML = svg.grip;
      head.append(g);
    }
    head.append(make("span", { "data-kb-dot": "", "aria-hidden": "true" }), make("h3", {}, title));
    head.append(make("span", { "data-kb-count": "", title: col.limit != null ? L("Limit {limit}", { limit: String(col.limit) }) : null }, col.limit != null ? `${total} / ${col.limit}` : mine.length < total ? L("{n} of {total}", { n: mine.length, total }) : String(mine.length)));
    if (cfg.collapsible) {
      const b = make("button", { type: "button", "data-kb-fold": "", "aria-expanded": collapsed.has(id) ? "false" : "true", "aria-label": L(collapsed.has(id) ? "Show {name}" : "Hide {name}", { name: title }) });
      b.innerHTML = svg.fold;
      head.append(b);
    }
    return head;
  }
  // A column's cards in one lane (or all of them): the list, the empty note and Add card.
  function cell(col, lane, mine, withHead) {
    const id = key(col.id), title = String(col.title ?? id);
    const all = allCards().filter((c) => key(K(c, "column")) === id);
    const count = col.total != null && col.total !== "" ? Math.max(Number(col.total) || 0, all.length) : all.length;
    const over = col.limit != null && count > Number(col.limit);
    // `showCards`: the first so many, the rest behind "Show n more".
    const limit = limitOf(id, lane?.key ?? null), rest = Math.max(0, mine.length - limit);
    const cards_ = rest ? mine.slice(0, limit) : mine;
    const name = lane?.key == null ? title : `${title}, ${lane.name}`;
    const section = make("section", { "data-kb-column": id, "data-kb-lane": lane?.key ?? null, "data-tone": col.tone ?? null, "data-over": over, "data-collapsed": collapsed.has(id), "aria-label": `${name}, ${L(["{n} card", "{n} cards"], { n: mine.length })}` });
    if (withHead) section.append(header(col, mine));
    let list;
    if (proto) {
      // The template's copy, filled by the runtime (its cards are finished by `own`).
      list = proto.cloneNode(true);
      list.removeAttribute("data-kb-proto");
      list.removeAttribute("hidden");
      list.setAttribute("data-kb-cards", "");
      list.setAttribute("role", "list");
      supplies.push([list, cards_]);
    } else {
      list = make("div", { "data-kb-cards": "", role: "list" });
      for (const c of cards_) {
        const item = card(c);
        item.setAttribute("role", "listitem");
        list.append(item);
      }
    }
    const here = cellKey(id, lane?.key);
    const empty = !mine.length && adding !== here ? make("p", { "data-kb-empty": "" }, cfg.emptyText ?? L("No cards")) : null;
    // The runtime owns a template list's children, so its note goes after it.
    if (empty && !proto) list.append(empty);
    section.append(list);
    if (empty && proto) section.append(empty);
    // Under the cards: Show n more, or (all shown, no lanes) Load more from the server.
    const load = !rest && !lane && serverMore(col);
    if (rest || load) {
      const busy = load && loadingCol(id);
      const b = make("button", { type: "button", "data-kb-more": rest ? "show" : "load", disabled: busy, "aria-busy": load ? String(busy) : null });
      b.textContent = rest ? L(["Show {n} more", "Show {n} more"], { n: Math.min(rest, capOf(id)) }) : busy ? L("Loading…") : L("Load more");
      section.append(b);
    }
    if (cfg.addable) {
      if (adding === here) {
        section.append(make("textarea", { "data-kb-name": "", rows: 2, placeholder: L("Card title, then Enter"), "aria-label": L("New card in {name}", { name }) }));
      } else {
        const b = make("button", { type: "button", "data-kb-add": "" });
        b.innerHTML = svg.plus;
        b.append(make("span", {}, cfg.addLabel ?? L("Add card")));
        section.append(b);
      }
    }
    return section;
  }
  // Where each cell's cards were scrolled to, kept through a redraw. Template cards may
  // come at the runtime's next update, so they're put back then too, once.
  let scrolls = null;
  const keepScrolls = () => {
    const m = new Map();
    for (const l of $$("[data-kb-cards]")) if (l.scrollTop) m.set(cellSel(l.closest("[data-kb-column]")), l.scrollTop);
    if (m.size) scrolls = m;
  };
  const putScrolls = () => {
    for (const [sel, top] of scrolls ?? []) {
      const l = $(`${sel} > [data-kb-cards]`);
      if (l) l.scrollTop = top;
    }
  };
  function draw() {
    keepScrolls();
    laneField = resolve(cfg.swimlanes) || null;
    readFields();
    const cols = columns(), all = cards();
    const hadFocus = el.contains(document.activeElement) && document.activeElement.matches("[data-kb-card]");
    const grip = el.contains(document.activeElement) ? document.activeElement.getAttribute("data-kb-grip") : null;
    const laneGrip = el.contains(document.activeElement) ? document.activeElement.getAttribute("data-kb-lane-grip") : null;
    const moreAt = el.contains(document.activeElement) && document.activeElement.matches("[data-kb-more]") ? cellSel(document.activeElement.closest("[data-kb-column]")) : null;
    board.toggleAttribute("data-kb-lanes", !!laneField);
    supplies = [];
    if (!laneField) {
      board.replaceChildren(...cols.map((col) => cell(col, null, all.filter((c) => key(K(c, "column")) === key(col.id)), true)));
    } else {
      // A row of the columns' headers, then a row of cells per lane under its header.
      const heads = make("div", { "data-kb-heads": "" });
      for (const col of cols) {
        const h = make("div", { "data-kb-colhead": key(col.id), "data-tone": col.tone ?? null, "data-collapsed": collapsed.has(key(col.id)) });
        h.append(header(col, all.filter((c) => key(K(c, "column")) === key(col.id))));
        heads.append(h);
      }
      const rows = lanes().map((lane) => {
        const mine = all.filter((c) => laneOf(c) === lane.key);
        const folded = foldedLanes.has(lane.key);
        const row = make("section", { "data-kb-lane-row": lane.key, "data-collapsed": folded, "aria-label": `${lane.name}, ${L(["{n} card", "{n} cards"], { n: mine.length })}` });
        const head = make("header", { "data-kb-lane-head": "" });
        const b = make("button", { type: "button", "data-kb-lane-fold": lane.key, "aria-expanded": folded ? "false" : "true" });
        b.innerHTML = svg.lane;
        b.append(make("span", {}, lane.name));
        // `reorderable`: a grip to move the lane; the lane of cards without a value stays last.
        if (cfg.reorderable && lane.key !== "") {
          const g = make("button", { type: "button", "data-kb-lane-grip": lane.key, draggable: "true", "aria-label": L("Move lane {name}", { name: lane.name }), title: L("Drag, or press Up or Down, to move the lane") });
          g.innerHTML = svg.grip;
          head.append(g);
        }
        head.append(b, make("span", { "data-kb-count": "" }, String(mine.length)));
        row.append(head);
        if (!folded) {
          const cells = make("div", { "data-kb-cells": "" });
          cells.append(...cols.map((col) => cell(col, lane, mine.filter((c) => key(K(c, "column")) === key(col.id)), false)));
          row.append(cells);
        }
        return row;
      });
      board.replaceChildren(heads, ...rows);
    }
    // Template cards: the runtime draws them now (or at its first update).
    if (proto) api.lists(supplies);
    own();
    putScrolls();
    if (!proto) scrolls = null;
    if (hadFocus && focusId) $(`[data-kb-card="${CSS.escape(focusId)}"]`)?.focus();
    if (grip) $(`[data-kb-grip="${CSS.escape(grip)}"]`)?.focus();
    if (laneGrip !== null) $(`[data-kb-lane-grip="${CSS.escape(laneGrip)}"]`)?.focus();
    // Load more answered: focus goes to the first new card, so reading carries on there.
    if (loadAsked) {
      const there = cardsIn(loadAsked.col);
      if (there.length > loadAsked.n) {
        const first = there[loadAsked.n];
        loadAsked = null;
        focusTo(first.getAttribute("data-kb-card"));
      } else if (moreAt) $(`${moreAt} [data-kb-more]`)?.focus();
    } else if (moreAt) ($(`${moreAt} [data-kb-more]`) ?? $(`${moreAt} [data-kb-card]`))?.focus();
    const box = $("[data-kb-name]");
    if (box && document.activeElement !== box) box.focus();
  }

  // A cell's selector, and the cards drawn in a column (in a board without lanes).
  const cellSel = (s) => (s ? `[data-kb-column="${CSS.escape(s.getAttribute("data-kb-column"))}"]${s.hasAttribute("data-kb-lane") ? `[data-kb-lane="${CSS.escape(s.getAttribute("data-kb-lane"))}"]` : ""}` : null);
  const cardsIn = (col) => $$(`[data-kb-column="${CSS.escape(col)}"]:not([data-kb-lane]) [data-kb-card]`);
  const focusTo = (id) => {
    focusId = id;
    for (const x of $$("[data-kb-card]")) x.tabIndex = x.getAttribute("data-kb-card") === id ? 0 : -1;
    cardEl(id)?.focus();
  };

  // Template cards, once drawn, as the board's own: movable, named, and one tab stop
  // for all the cards (the focused one, else the first).
  function own() {
    for (const a of $$("[data-kb-own]")) {
      const c = cardOf(a.getAttribute("data-kb-card"));
      a.setAttribute("aria-roledescription", L("card"));
      if (c) a.setAttribute("aria-label", labelOf(c));
      if (cfg.movable) a.setAttribute("draggable", "true");
      a.tabIndex = -1;
    }
    const stop = (focusId && $(`[data-kb-card="${CSS.escape(focusId)}"]`)) || $("[data-kb-card]");
    if (stop) stop.tabIndex = 0;
  }

  // ---- reading and writing the cards
  const cardEl = (id) => $(`[data-kb-card="${CSS.escape(id)}"]`);
  const cardOf = (id) => allCards().find((c) => key(K(c, "id")) === id);
  const columnOf = (id) => key(K(cardOf(id), "column"));
  // The cards in column `col` (and lane `lane`, with lanes).
  const inCell = (col, lane, all = cards()) => all.filter((c) => key(K(c, "column")) === col && (!laneField || laneOf(c) === lane));
  // Those drawn: `showCards` may keep the rest back.
  const shownIn = (col, lane) => inCell(col, lane).slice(0, limitOf(col, laneField ? lane : null));
  const titleOf = (col) => columns().find((c) => key(c.id) === col)?.title ?? col;
  const laneByKey = (k) => lanes().find((l) => l.key === k);
  // Moves card `id` to place `pos` (among the cards in column `to`, and lane `lane`,
  // without it).
  function move(id, to, pos, lane) {
    const all = allCards(), f = filter();
    const c = all.find((x) => key(K(x, "id")) === id);
    if (!c) return false;
    const from = key(K(c, "column")), fromLane = laneOf(c);
    lane = laneField ? (lane === undefined ? fromLane : lane) : null;
    const before = inCell(from, fromLane, all.filter((x) => passes(x, f))).findIndex((x) => key(K(x, "id")) === id);
    if (from === to && lane === fromLane && before === pos) return false;
    const rest = all.filter((x) => key(K(x, "id")) !== id);
    let moved = put(c, KF.column, columns().find((x) => key(x.id) === to)?.id ?? to);
    // Into another lane: the lane's value in the field.
    if (laneField && lane !== fromLane) {
      moved = put(moved, laneField, laneByKey(lane)?.value ?? null);
    }
    // `pos` is among the cards shown; filtered out ones keep their places.
    const target = inCell(to, lane, rest.filter((x) => passes(x, f))), whole = inCell(to, lane, rest);
    // Into the whole list just before the card that will follow it (or after the cell's last).
    const next = target[pos];
    let i = next ? rest.indexOf(next) : whole.length ? rest.indexOf(whole.at(-1)) + 1 : rest.length;
    rest.splice(i, 0, moved);
    // The cards it lands between, of all in the cell (shown or not, here or not yet).
    const cellNow = inCell(to, lane, rest), j = cellNow.indexOf(moved);
    const prevId = j > 0 ? K(cellNow[j - 1], "id") : null, nextId = j < cellNow.length - 1 ? K(cellNow[j + 1], "id") : null;
    // Moved past what a long column shows: it shows one more, so the card stays in view.
    const lim = limitOf(to, laneField ? lane : null), at_ = inCell(to, lane, rest.filter((x) => passes(x, f))).indexOf(moved);
    if (lim !== Infinity && at_ >= lim) more.set(cellKey(to, laneField ? lane : null), (more.get(cellKey(to, laneField ? lane : null)) ?? 0) + at_ - lim + 1);
    focusId = id;
    if (cfg.bindCards) api.set(cfg.bindCards, rest);
    api.emit("move", { id: K(c, "id"), from: K(c, "column"), to: K(moved, "column"), index: pos, prev: prevId, next: nextId, ...(laneField ? { fromLane: at(c, laneField) ?? null, toLane: at(moved, laneField) ?? null } : {}) });
    const where = laneField && lane !== fromLane ? `${titleOf(to)}, ${laneByKey(lane)?.name ?? ""}` : titleOf(to);
    say(from === to && lane === fromLane ? L("{title} moved to position {n} in {column}", { title: String(K(c, "title")), n: pos + 1, column: where }) : L("{title} moved to {column}, position {n}", { title: String(K(c, "title")), column: where, n: pos + 1 }));
    queueMicrotask(() => cardEl(id)?.focus());
    return true;
  }
  function open(id) {
    const c = cardOf(id);
    if (!c) return;
    if (cfg.bindCard) api.set(cfg.bindCard, c);
    api.emit("open", { card: c });
  }
  function addCard(here, title) {
    adding = null;
    const [col, lane] = here.split("|");
    const text = title.trim();
    if (!text || !cfg.bindCards) return draw();
    const id = globalThis.crypto?.randomUUID?.() ?? `k${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
    let c = put(put(put({}, KF.id, id), KF.column, columns().find((x) => key(x.id) === col)?.id ?? col), KF.title, text);
    if (laneField) {
      const v = laneByKey(lane)?.value;
      if (v != null && v !== "") c = put(c, laneField, v);
    }
    const all = allCards();
    const mine = inCell(col, laneField ? lane : null, all);
    // In a long column, after the last card shown (which then shows one more).
    const cell = laneField ? lane : null, shown = shownIn(col, cell);
    const held = shown.length < inCell(col, cell).length;
    if (held) more.set(cellKey(col, cell), (more.get(cellKey(col, cell)) ?? 0) + 1);
    const last = held ? shown.at(-1) : mine.at(-1);
    const i = last ? all.indexOf(last) + 1 : all.length;
    focusId = id;
    api.set(cfg.bindCards, [...all.slice(0, i), c, ...all.slice(i)]);
    api.emit("add", { card: c });
    say(L("Added {title} to {column}", { title: text, column: titleOf(col) }));
    queueMicrotask(() => cardEl(id)?.focus());
  }
  // Column `id` moved to place `to` among the columns, written to `bindColumns`.
  function moveColumn(id, to) {
    const cols = resolve(cfg.columns);
    if (!Array.isArray(cols)) return;
    const from = cols.findIndex((c) => key(view(c).id) === id);
    to = Math.max(0, Math.min(cols.length - 1, to));
    if (from < 0 || from === to) return;
    const next = cols.slice();
    const [c] = next.splice(from, 1);
    next.splice(to, 0, c);
    if (cfg.bindColumns) api.set(cfg.bindColumns, next);
    api.emit("columns", { id: view(c).id, from, to, columns: next });
    say(L("{name} moved to position {n} of {count}", { name: String(titleOf(id)), n: to + 1, count: next.length }));
  }

  // Lane `k` moved to place `to` among the lanes (not the one without a value, which
  // stays last), the order written to `bindLanes` as `lanes` has them: values, or the
  // `{ value, label }`s given.
  function moveLane(k, to) {
    const order = lanes().filter((l) => l.key !== "");
    const from = order.findIndex((l) => l.key === k);
    to = Math.max(0, Math.min(order.length - 1, to));
    if (from < 0 || from === to) return;
    const [l] = order.splice(from, 1);
    order.splice(to, 0, l);
    const given = Array.isArray(resolve(cfg.lanes)) ? resolve(cfg.lanes) : [];
    const entry = (x) => given.find((g) => laneKey(isObj(g) && "value" in g ? g.value : g) === x.key) ?? x.value;
    const next = order.map(entry);
    if (cfg.bindLanes) api.set(cfg.bindLanes, next);
    api.emit("lanes", { lane: l.value, from, to, lanes: next });
    say(L("{name} moved to position {n} of {count}", { name: l.name, n: to + 1, count: order.length }));
  }

  // ---- events
  const cellOf = (t) => t.closest("[data-kb-column]");
  el.addEventListener("click", (e) => {
    const t = e.target;
    const col = t.closest("[data-kb-column]")?.getAttribute("data-kb-column") ?? t.closest("[data-kb-colhead]")?.getAttribute("data-kb-colhead");
    if (t.closest("[data-kb-fold]")) {
      collapsed.has(col) ? collapsed.delete(col) : collapsed.add(col);
      return draw();
    }
    const lf = t.closest("[data-kb-lane-fold]");
    if (lf) {
      const k = lf.getAttribute("data-kb-lane-fold");
      foldedLanes.has(k) ? foldedLanes.delete(k) : foldedLanes.add(k);
      return draw();
    }
    const m = t.closest("[data-kb-more]");
    if (m) {
      const s = cellOf(m), lane = s.hasAttribute("data-kb-lane") ? s.getAttribute("data-kb-lane") : null;
      if (m.getAttribute("data-kb-more") === "show") {
        // The next as many, focus on the first of them.
        const k = cellKey(col, lane), n = s.querySelectorAll("[data-kb-card]").length;
        more.set(k, (more.get(k) ?? 0) + capOf(col));
        draw();
        const first = $$(`${cellSel(s)} [data-kb-card]`)[n];
        if (first) focusTo(first.getAttribute("data-kb-card"));
        return;
      }
      if (m.disabled) return;
      // The page fetches them; all the column gets shows, and focus goes to the first new one.
      const c = columns().find((x) => key(x.id) === col);
      const mine = allCards().filter((x) => key(K(x, "column")) === col);
      more.set(cellKey(col, null), Infinity);
      loadAsked = { col, n: cardsIn(col).length };
      return api.emit("more", { column: c?.id ?? col, count: mine.length, last: mine.length ? K(mine.at(-1), "id") : null, filter: filter() });
    }
    if (t.closest("[data-kb-add]")) {
      adding = cellKey(col, cellOf(t)?.getAttribute("data-kb-lane"));
      return draw();
    }
    const c = t.closest("[data-kb-card]");
    // A link or control in a card's own content does its own thing.
    if (c && t.closest("a[href], button, input, select, textarea, label, summary") && c.contains(t.closest("a[href], button, input, select, textarea, label, summary"))) return;
    if (c) {
      focusId = c.getAttribute("data-kb-card");
      for (const x of $$("[data-kb-card]")) x.tabIndex = x === c ? 0 : -1;
      c.focus();
      open(focusId);
    }
  });
  board.addEventListener("keydown", (e) => {
    if (e.target.matches("[data-kb-name]")) {
      const s = cellOf(e.target), here = cellKey(s.getAttribute("data-kb-column"), s.getAttribute("data-kb-lane"));
      if (e.key === "Enter" && !e.shiftKey) e.preventDefault(), addCard(here, e.target.value);
      if (e.key === "Escape") {
        e.preventDefault();
        adding = null;
        draw();
        $(`[data-kb-column="${CSS.escape(s.getAttribute("data-kb-column"))}"]${s.hasAttribute("data-kb-lane") ? `[data-kb-lane="${CSS.escape(s.getAttribute("data-kb-lane"))}"]` : ""} [data-kb-add]`)?.focus();
      }
      return;
    }
    // A lane's grip: Up and Down move the lane.
    const lg = e.target.closest?.("[data-kb-lane-grip]");
    if (lg) {
      const dir = { ArrowUp: -1, ArrowDown: 1 }[e.key];
      if (!dir) return;
      e.preventDefault();
      const k = lg.getAttribute("data-kb-lane-grip");
      moveLane(k, lanes().findIndex((l) => l.key === k) + dir);
      return;
    }
    // A column's grip: Left and Right move the column.
    const g = e.target.closest?.("[data-kb-grip]");
    if (g) {
      const dir = { ArrowLeft: -1, ArrowRight: 1 }[side(e.key)];
      if (!dir) return;
      e.preventDefault();
      const id = g.getAttribute("data-kb-grip");
      moveColumn(id, columns().findIndex((c) => key(c.id) === id) + dir);
      return;
    }
    const c = e.target.closest("[data-kb-card]");
    if (!c || e.target !== c) return;
    const id = c.getAttribute("data-kb-card"), col = columnOf(id), lane = laneOf(cardOf(id) ?? {});
    const cols = columns().map((x) => key(x.id)).filter((x) => !collapsed.has(x));
    const lanesOpen = lanes().map((l) => l.key).filter((k) => !foldedLanes.has(k));
    const ci = cols.indexOf(col), li = lanesOpen.indexOf(lane), mine = shownIn(col, lane).map((x) => key(K(x, "id"))), i = mine.indexOf(id);
    if (e.altKey && cfg.movable) {
      const step = { ArrowUp: [0, -1], ArrowDown: [0, 1], ArrowLeft: [-1, 0], ArrowRight: [1, 0] }[side(e.key)];
      if (!step) return;
      e.preventDefault();
      if (step[0]) {
        const to = cols[ci + step[0]];
        if (to) move(id, to, Math.min(i, shownIn(to, lane).length), lane);
      } else if (mine[i + step[1]] !== undefined) move(id, col, i + step[1], lane);
      else if (laneField && lanesOpen[li + step[1]] !== undefined) {
        // Past a cell's end, into the next lane: at its top going down, its end going up.
        const to = lanesOpen[li + step[1]];
        move(id, col, step[1] > 0 ? 0 : shownIn(col, to).length, to);
      }
      return;
    }
    const focus = (to) => {
      if (!to) return;
      e.preventDefault();
      focusId = to;
      for (const x of $$("[data-kb-card]")) x.tabIndex = x.getAttribute("data-kb-card") === to ? 0 : -1;
      cardEl(to)?.focus();
    };
    // Up and Down past a cell's ends: the nearest lane with cards in this column.
    const lane_ = (dir) => {
      for (let j = li + dir; j >= 0 && j < lanesOpen.length; j += dir) {
        const there = shownIn(col, lanesOpen[j]).map((x) => key(K(x, "id")));
        if (there.length) return dir > 0 ? there[0] : there.at(-1);
      }
    };
    if (e.key === "ArrowDown") focus(mine[i + 1] ?? (laneField ? lane_(1) : undefined));
    else if (e.key === "ArrowUp") focus(mine[i - 1] ?? (laneField ? lane_(-1) : undefined));
    else if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
      // The nearest column with cards that way, at the same height or its last card.
      const dir = side(e.key) === "ArrowLeft" ? -1 : 1;
      for (let j = ci + dir; j >= 0 && j < cols.length; j += dir) {
        const there = shownIn(cols[j], lane).map((x) => key(K(x, "id")));
        if (there.length) return focus(there[Math.min(i, there.length - 1)]);
      }
    } else if (e.key === "Home") focus(mine[0]);
    else if (e.key === "End") focus(mine.at(-1));
    else if (e.key === "Enter" || e.key === " ") e.preventDefault(), open(id);
  });
  board.addEventListener("focusout", (e) => {
    if (e.target.matches("[data-kb-name]") && adding) {
      const here = adding;
      // Leaving the box keeps what was typed.
      setTimeout(() => adding === here && addCard(here, e.target.value));
    }
  });

  // ---- dragging cards (and, with `reorderable`, columns by their grip)
  let dragId = null, dragCol = null, dragLane = null;
  const clear = () => {
    $$("[data-kb-drop]").forEach((x) => x.remove());
    $$("[data-kb-column][data-over-drop], [data-kb-colhead][data-over-drop], [data-kb-head][data-over-drop], [data-kb-lane-row][data-over-drop]").forEach((x) => x.removeAttribute("data-over-drop"));
  };
  // Where in `list` a pointer at `y` would drop: the index among its cards (not the dragged one).
  const slot = (list, y) => {
    const items = $$("[data-kb-card]", list).filter((x) => x.getAttribute("data-kb-card") !== dragId);
    const i = items.findIndex((x) => {
      const r = x.getBoundingClientRect();
      return y < r.top + r.height / 2;
    });
    return { items, at: i < 0 ? items.length : i };
  };
  // The column a dragged column would go before: the one whose header the pointer is over.
  const headAt = (target) => target?.closest?.("[data-kb-colhead], [data-kb-column]:not([data-kb-lane])");
  const headId = (h) => h.getAttribute("data-kb-colhead") ?? h.getAttribute("data-kb-column");
  // A dragged lane over the row `row`: marked above or below, as it would go.
  const rowAt = (target) => target?.closest?.("[data-kb-lane-row]");
  const laneSide = (row, y) => {
    const r = row.getBoundingClientRect();
    return y > r.top + r.height / 2 ? "after" : "before";
  };
  const showLaneDrop = (row, y) => {
    clear();
    row.setAttribute("data-over-drop", laneSide(row, y));
  };
  function dropLane(row, y) {
    const order = lanes().filter((l) => l.key !== "").map((l) => l.key);
    const k = row.getAttribute("data-kb-lane-row"), from = order.indexOf(dragLane);
    // Onto the lane without a value: last.
    let to = k === "" ? order.length : order.indexOf(k) + (laneSide(row, y) === "after" ? 1 : 0);
    if (from < to) to--;
    moveLane(dragLane, to);
  }
  board.addEventListener("dragstart", (e) => {
    const lg = e.target.closest?.("[data-kb-lane-grip]");
    if (lg && cfg.reorderable) {
      dragLane = lg.getAttribute("data-kb-lane-grip");
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("text/plain", lg.closest("[data-kb-lane-head]")?.textContent ?? dragLane);
      return;
    }
    const g = e.target.closest?.("[data-kb-grip]");
    if (g && cfg.reorderable) {
      dragCol = g.getAttribute("data-kb-grip");
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("text/plain", String(titleOf(dragCol)));
      return;
    }
    const c = e.target.closest?.("[data-kb-card]");
    if (!cfg.movable || !c) return;
    dragId = c.getAttribute("data-kb-card");
    e.dataTransfer.effectAllowed = "move";
    e.dataTransfer.setData("text/plain", String(K(cardOf(dragId), "title") ?? c.textContent.trim()));
    requestAnimationFrame(() => c.setAttribute("data-dragging", ""));
  });
  // The cell a card would drop into from over `target`, if it takes cards.
  const columnAt = (target) => {
    const col = target?.closest?.("[data-kb-column]");
    return col && board.contains(col) && !col.hasAttribute("data-collapsed") ? col : null;
  };
  // Shows where a card dropped at height `y` in `col` lands.
  // Near the top or bottom of a column that scrolls, it scrolls that way.
  const EDGE = 40;
  const nudge = (list, y) => {
    if (list.scrollHeight <= list.clientHeight) return false;
    const r = list.getBoundingClientRect(), before = list.scrollTop;
    list.scrollTop += y < r.top + EDGE ? -12 : y > r.bottom - EDGE ? 12 : 0;
    return list.scrollTop !== before;
  };
  function showDrop(col, y) {
    const list = $("[data-kb-cards]", col);
    const { items, at } = slot(list, y);
    clear();
    col.setAttribute("data-over-drop", "");
    const line = make("div", { "data-kb-drop": "", "aria-hidden": "true" });
    items[at] ? list.insertBefore(line, items[at]) : list.append(line);
  }
  const dropIn = (col, y) => move(dragId, col.getAttribute("data-kb-column"), slot($("[data-kb-cards]", col), y).at, laneField ? col.getAttribute("data-kb-lane") ?? "" : undefined);
  // A dragged column over the header `h`: marked as where it goes.
  const showColDrop = (h) => {
    clear();
    (h.querySelector("[data-kb-head]") ?? h).setAttribute("data-over-drop", "");
  };
  // A dragged column let go at `x` over the header `h`: before it, or after it past its middle.
  function dropCol(h, x) {
    const to = columns().findIndex((c) => key(c.id) === headId(h)), r = h.getBoundingClientRect();
    const past = (side("ArrowRight") === "ArrowRight") === x > r.left + r.width / 2;
    const from = columns().findIndex((c) => key(c.id) === dragCol);
    moveColumn(dragCol, to + (past ? 1 : 0) - (from < to + (past ? 1 : 0) ? 1 : 0));
  }
  board.addEventListener("dragover", (e) => {
    if (dragLane !== null) {
      const row = rowAt(e.target);
      if (!row) return;
      e.preventDefault();
      showLaneDrop(row, e.clientY);
      return;
    }
    if (dragCol !== null) {
      const h = headAt(e.target);
      if (!h) return;
      e.preventDefault();
      showColDrop(h);
      return;
    }
    if (dragId === null) return;
    const col = columnAt(e.target);
    if (!col) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
    nudge($("[data-kb-cards]", col), e.clientY);
    showDrop(col, e.clientY);
  });
  board.addEventListener("dragleave", (e) => !board.contains(e.relatedTarget) && clear());
  board.addEventListener("drop", (e) => {
    if (dragLane !== null) {
      const row = rowAt(e.target);
      clear();
      if (!row) return;
      e.preventDefault();
      dropLane(row, e.clientY);
      return;
    }
    if (dragCol !== null) {
      const h = headAt(e.target);
      clear();
      if (!h) return;
      e.preventDefault();
      dropCol(h, e.clientX);
      return;
    }
    if (dragId === null) return;
    const col = e.target.closest?.("[data-kb-column]");
    if (!col) return;
    e.preventDefault();
    clear();
    dropIn(col, e.clientY);
  });
  const endDrag = () => {
    clear();
    $$("[data-dragging]").forEach((x) => x.removeAttribute("data-dragging"));
    dragId = dragCol = dragLane = null;
  };
  board.addEventListener("dragend", endDrag);
  // By touch: hold a card, then drag it.
  window.__irenderTouchDrag(board, {
    scroller: board,
    pick: (t) => (cfg.movable && !t.closest("button, input, textarea, a[href]") ? t.closest("[data-kb-card]") : null),
    start(c) {
      dragId = c.getAttribute("data-kb-card");
      c.setAttribute("data-dragging", "");
    },
    over(x, y, under) {
      const col = columnAt(under);
      col ? showDrop(col, y) : clear();
    },
    // Held near a column's edge, it goes on scrolling.
    scrolls: (x, y, under) => {
      const list = columnAt(under)?.querySelector("[data-kb-cards]");
      return !!list && nudge(list, y);
    },
    drop(x, y, under) {
      const col = columnAt(under);
      if (col && dragId !== null) dropIn(col, y);
    },
    end: endDrag,
  });
  // And a column by its grip, with `reorderable`: the header follows the finger.
  window.__irenderTouchDrag(board, {
    scroller: board,
    pick: (t) => {
      const g = cfg.reorderable ? t.closest("[data-kb-grip]") : null;
      return g ? g.closest("[data-kb-head]") ?? g : null;
    },
    start(h) {
      dragCol = h.querySelector("[data-kb-grip]")?.getAttribute("data-kb-grip") ?? null;
    },
    over(x, y, under) {
      const h = headAt(under);
      h ? showColDrop(h) : clear();
    },
    drop(x, y, under) {
      const h = headAt(under);
      if (h && dragCol !== null) dropCol(h, x);
    },
    end: endDrag,
  });

  // And a lane by its grip: the lane's header follows the finger.
  window.__irenderTouchDrag(board, {
    scroller: board,
    pick: (t) => {
      const g = cfg.reorderable ? t.closest("[data-kb-lane-grip]") : null;
      return g ? g.closest("[data-kb-lane-head]") ?? g : null;
    },
    start(h) {
      dragLane = h.querySelector("[data-kb-lane-grip]")?.getAttribute("data-kb-lane-grip") ?? null;
    },
    over(x, y, under) {
      const row = rowAt(under);
      row ? showLaneDrop(row, y) : clear();
    },
    drop(x, y, under) {
      const row = rowAt(under);
      if (row && dragLane !== null) dropLane(row, y);
    },
    end: endDrag,
  });

  // `bindCard` follows its card as the cards change (moved, edited), or empties if it goes.
  function syncOpen() {
    const open = cfg.bindCard ? api.state[cfg.bindCard] : null;
    if (!isObj(open) || K(open, "id") == null) return;
    const now = allCards().find((c) => key(K(c, "id")) === key(K(open, "id"))) ?? null;
    if (now !== open) api.set(cfg.bindCard, now);
  }
  let last = null;
  draw();
  return {
    update() {
      const now = [resolve(cfg.columns), resolve(cfg.cards), resolve(cfg.lanes), resolve(cfg.swimlanes), resolve(cfg.fields), JSON.stringify(filter()), JSON.stringify([deep(cfg.showCards), resolve(cfg.loading)]), JSON.stringify([deep(cfg.columnFields), deep(cfg.cardFields)])];
      // Template cards the runtime has just drawn.
      if (proto) {
        own();
        putScrolls();
        scrolls = null;
      }
      if (last && now.every((x, n) => x === last[n])) return;
      last = now;
      draw();
      syncOpen();
    },
  };
};
