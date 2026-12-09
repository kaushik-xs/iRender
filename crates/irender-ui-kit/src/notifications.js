// irender-ui-kit: the `ui-notifications` behaviour. Draws the notifications from `items`
// ({ id, title, body, who, when, read, archived, tone, href, format, category, icon }, or the API's own
// names through `fields`), in the Unread or All tab; a click opens one (`bindItem`, `open`),
// marks it read and follows its `href`; each has a read toggle and an archive button;
// "Mark all as read" does them all; "Load older" asks the page for more (`more`). Changes
// go to `bindItems` and fire events that `on` actions read as `$event`: `read`, `unread`,
// `read-all`, `archive`, `open`, `seen` (the panel opened), `tab` and `more`. The bell's
// count follows the items, or the server's `count`, and rings when it goes up (`ring`).
// `loading` with no items shows a spinner; `error` a message over the list.
(window.__irenderBehaviors ||= {})["ui-notifications"] = (el, api) => {
  const cfg = api.config, K = window.__irenderKit;
  const $ = (s, from = el) => from.querySelector(s);
  const $$ = (s, from = el) => [...from.querySelectorAll(s)];
  const list = $("[data-nt-list]");
  const live = $("[data-nt-live]");
  // Interface text in the document's words (its `labels`), by the English.
  const L = (text, vars) => window.__irender.label(text, vars);
  const isObj = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
  const lang = document.documentElement.lang || undefined;
  // The item's fields by the component's names: the API's own through `fields`, which may
  // be paths (`state.read`).
  const F = { id: "id", title: "title", body: "body", who: "who", when: "when", read: "read", archived: "archived", tone: "tone", href: "href", format: "format", category: "category", icon: "icon", ...(isObj(cfg.fields) ? cfg.fields : {}) };
  const path = (k) => String(F[k]).split(".");
  const get = (n, k) => path(k).reduce((v, s) => (isObj(v) ? v[s] : undefined), n);
  const put = (n, k, value) => {
    const p = path(k);
    const at = (v, i) => (i === p.length ? value : { ...(isObj(v) ? v : {}), [p[i]]: at(isObj(v) ? v[p[i]] : undefined, i + 1) });
    return at(n, 0);
  };
  const raw = () => (Array.isArray(K.value(api, cfg.items)) ? K.value(api, cfg.items) : []);
  const key = (n, i) => String(get(n, "id") ?? i);
  const read = (n) => !!get(n, "read"), archived = (n) => !!get(n, "archived");
  // Each id once (the first), so pages fetched with some overlap don't repeat.
  const items = () => {
    const seen = new Set();
    return raw().map((n, i) => [n, i]).filter(([n, i]) => isObj(n) && !seen.has(key(n, i)) && seen.add(key(n, i)));
  };
  const say = (text) => {
    live.textContent = "";
    setTimeout(() => (live.textContent = text), 30);
  };
  const cap = Number.isFinite(Number(cfg.countCap)) && Number(cfg.countCap) > 0 ? Math.floor(Number(cfg.countCap)) : 99;
  const shown = (n) => (n > cap ? `${cap}+` : String(n));
  // Without the tabs (`tabs: false`), one list of all of them.
  let tab = $("[data-nt-tabs]") ? (cfg.tab ?? "unread") : "all";
  if (Number(cfg.lines) > 0) el.style.setProperty("--nt-lines", String(Math.floor(Number(cfg.lines))));
  const who = (n) => {
    const w = get(n, "who");
    return w == null || w === "" ? null : isObj(w) ? w : { name: String(w) };
  };
  const make = (tag, attrs = {}, text) => {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) if (v !== null && v !== undefined && v !== false) e.setAttribute(k, v === true ? "" : v);
    if (text !== undefined) e.textContent = text;
    return e;
  };
  // The body as plain text: HTML read by an inert parser (nothing loads or runs) and
  // markdown with its marks taken out. Never put in the page as markup.
  function plain(body, format) {
    const s = String(body ?? "");
    if (format === "html") {
      const body = new DOMParser().parseFromString(s, "text/html").body;
      for (const x of body.querySelectorAll("script, style, template, noscript")) x.remove();
      return (body.textContent ?? "").replace(/\s+/g, " ").trim();
    }
    if (format === "markdown") {
      return s
        .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
        .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
        .replace(/^\s{0,3}(#{1,6}\s+|>\s?|[-*+]\s+|\d+[.)]\s+)/gm, "")
        .replace(/(\*\*|__|~~|`+)/g, "")
        .replace(/(^|[\s(])[*_](?=\S)/g, "$1")
        .replace(/(\S)[*_](?=$|[\s).,;:!?])/gm, "$1")
        .replace(/\s+/g, " ")
        .trim();
    }
    return s;
  }
  const time = (v) => {
    if (v == null || v === "") return null;
    const t = typeof v === "number" ? v : Date.parse(v);
    if (!cfg.relative || !Number.isFinite(t)) return make("time", {}, String(v));
    return make("time", { datetime: new Date(t).toISOString(), title: new Intl.DateTimeFormat(lang, { dateStyle: "full", timeStyle: "short" }).format(t) }, K.ago(t, lang));
  };
  const svg = {
    archive: '<svg width="14" height="14" style="width:calc(14px * var(--size-icon, 1));height:calc(14px * var(--size-icon, 1))" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2" y="3" width="12" height="3" rx="1"/><path d="M3 6v6.5A1.5 1.5 0 0 0 4.5 14h7a1.5 1.5 0 0 0 1.5-1.5V6M6.5 9h3"/></svg>',
  };

  // Unread: the server's `count` when there is one, else the items'.
  function unreadNow(all) {
    const count = K.value(api, cfg.count);
    const n = count === null || count === undefined || count === "" || !Number.isFinite(Number(count)) ? null : Math.max(0, Math.floor(Number(count)));
    return n ?? all.filter(([n]) => !read(n) && !archived(n)).length;
  }

  function draw() {
    const all = items(), rows = all.filter(([n]) => !archived(n) && (tab === "all" || !read(n)));
    const unread = unreadNow(all), loadedUnread = all.some(([n]) => !read(n) && !archived(n));
    // The bell and the header follow the count.
    const count = $("[data-nt-count]");
    if (count) {
      count.hidden = !unread;
      count.textContent = shown(unread);
    }
    const bell = $("[data-nt-bell]");
    if (bell) bell.setAttribute("aria-label", unread ? L("{label}, {n} unread", { label: cfg.label ?? L("Notifications"), n: shown(unread) }) : cfg.label ?? L("Notifications"));
    $("[data-nt-mark-all]").disabled = !unread && !loadedUnread;
    for (const b of $$("[data-nt-tab]")) {
      b.setAttribute("aria-pressed", b.getAttribute("data-nt-tab") === tab ? "true" : "false");
      if (b.getAttribute("data-nt-tab") === "unread") b.textContent = unread ? L("Unread ({n})", { n: shown(unread) }) : L("Unread");
    }
    const focused = document.activeElement?.closest?.("[data-nt-item]")?.getAttribute("data-nt-item");
    list.replaceChildren(
      ...rows.map(([n, i]) => {
        const id = key(n, i), w = who(n), title = String(get(n, "title") ?? ""), body = plain(get(n, "body"), get(n, "format")), when = time(get(n, "when"));
        const li = make("li", { "data-nt-item": id, "data-unread": !read(n), "data-tone": get(n, "tone") ?? null });
        const open = make("button", { type: "button", "data-nt-open": "", "data-href": get(n, "href") ? "" : null, "aria-label": [read(n) ? null : L("Unread"), title, body, when?.textContent, get(n, "category")].filter((x) => x != null && x !== "").join(". ") });
        const mark = make("span", { "data-nt-mark": "", "aria-hidden": "true" });
        // A picture: the item's `icon`, else its sender's; only addresses and paths.
        const pic = [get(n, "icon"), w?.avatar].find((u) => typeof u === "string" && /^(https?:|\/|\.{0,2}\/|[\w-]+\/)/i.test(u));
        if (pic) mark.append(make("img", { src: pic, alt: "" }));
        else if (w) mark.textContent = w.initials || K.initials(w.name);
        else mark.setAttribute("data-dot", "");
        const text = make("span", { "data-nt-text": "" });
        text.append(make("span", { "data-nt-title": "" }, title));
        if (body) text.append(make("span", { "data-nt-body": "" }, body));
        const category = get(n, "category");
        if (when || (category != null && category !== "")) {
          const meta = make("span", { "data-nt-meta": "" });
          if (when) meta.append(when);
          if (category != null && category !== "") meta.append(make("span", { "data-nt-category": "" }, String(category)));
          text.append(meta);
        }
        open.append(mark, text);
        li.append(open);
        const actions = make("span", { "data-nt-actions": "" });
        const toggle = make("button", { type: "button", "data-nt-toggle": "", "aria-label": read(n) ? L("Mark {name} as unread", { name: title }) : L("Mark {name} as read", { name: title }), title: read(n) ? L("Mark as unread") : L("Mark as read") });
        toggle.append(make("span", { "aria-hidden": "true" }));
        const arch = make("button", { type: "button", "data-nt-archive": "", "aria-label": L("Archive {name}", { name: title }), title: L("Archive") });
        arch.innerHTML = svg.archive;
        actions.append(toggle, arch);
        li.append(actions);
        return li;
      }),
    );
    // While the first ones load, a spinner; a failure's message over the list.
    const loading = !!K.value(api, cfg.loading) && !all.length, error = K.value(api, cfg.error);
    const failed = $("[data-nt-error]"), hasError = error != null && error !== "" && error !== false;
    failed.hidden = !hasError;
    failed.textContent = hasError ? String(error) : "";
    list.setAttribute("aria-busy", String(loading));
    const empty = $("[data-nt-empty]");
    empty.hidden = !!rows.length || (hasError && !all.length);
    empty.toggleAttribute("data-loading", loading);
    empty.textContent = loading ? L("Loading…") : tab === "unread" && all.some(([n]) => !archived(n)) ? (cfg.caughtUp ?? L("You're all caught up.")) : (cfg.emptyText ?? L("No notifications."));
    // More unread than before: the bell rings once.
    if (cfg.ring && bell && rang !== null && unread > rang) {
      bell.removeAttribute("data-nt-ring");
      void bell.offsetWidth;
      bell.setAttribute("data-nt-ring", "");
    }
    rang = unread;
    // Load older: while the server has more; Loading… while the page fetches them.
    const more = $("[data-nt-more]");
    if (more) {
      const has = !!K.value(api, cfg.hasMore), busy = has && !!K.value(api, cfg.loading), b = $("button", more);
      more.hidden = !has;
      b.textContent = busy ? L("Loading…") : L("Load older");
      b.disabled = busy;
      b.setAttribute("aria-busy", String(busy));
    }
    if (focused) ($(`[data-nt-item="${CSS.escape(focused)}"] [data-nt-open]`) ?? $("[data-nt-open]"))?.focus();
  }

  // Writes `bindItems` with `change` made to the items `ids`; what each event says:
  // the items as changed, the first one's place, and the items before (for an `on_error`
  // to put back).
  function update(ids, change) {
    const before = raw();
    const next = before.map((n, i) => (isObj(n) && ids.includes(key(n, i)) ? Object.entries(change).reduce((m, [k, v]) => put(m, k, v), n) : n));
    if (cfg.bindItems) api.set(cfg.bindItems, next);
    const index = before.findIndex((n, i) => isObj(n) && ids.includes(key(n, i)));
    // Each id once, though every copy in state changed.
    const once = new Set();
    return { items: next.filter((n, i) => isObj(n) && ids.includes(key(n, i)) && !once.has(key(n, i)) && once.add(key(n, i))), index, before };
  }
  const find = (id) => items().find(([n, i]) => key(n, i) === id);

  // A link: this site's in this tab, once what the click changed has been sent (at most
  // 3 s); another site's in a new tab. Only http(s) and paths (and files, from a page
  // opened as a file).
  function follow(href, sent, newTab) {
    let url;
    try {
      url = new URL(String(href), location.href);
    } catch {
      return;
    }
    const web = url.protocol === "http:" || url.protocol === "https:", file = url.protocol === "file:" && location.protocol === "file:";
    if (!web && !file) return;
    const here = file || url.origin === location.origin;
    if (newTab || !here) return void window.open(url.href, "_blank", "noopener,noreferrer");
    Promise.race([sent, new Promise((r) => setTimeout(r, 3000))]).then(() => location.assign(url.href));
  }

  let before = 0, rang = null;
  $("[data-nt-bell]")?.addEventListener("animationend", (e) => e.currentTarget.removeAttribute("data-nt-ring"));
  el.addEventListener("click", (e) => {
    const t = e.target;
    const tabBtn = t.closest("[data-nt-tab]");
    if (tabBtn) {
      const was = tab;
      tab = tabBtn.getAttribute("data-nt-tab");
      draw();
      if (tab !== was) api.emit("tab", { tab });
      return;
    }
    if (t.closest("[data-nt-mark-all]")) {
      // The unread ones; archived ones are left as they were.
      const ids = items().filter(([n]) => !read(n) && !archived(n)).map(([n, i]) => key(n, i));
      const { items: changed, before } = update(ids, { read: true });
      api.emit("read-all", { items: changed, before });
      say(L("All marked as read"));
      return;
    }
    const moreBtn = t.closest("[data-nt-more] button");
    if (moreBtn) {
      // The page adds them; focus goes to the first new one when they come.
      const all = items();
      before = $$("[data-nt-item]").length;
      api.emit("more", { count: all.length, last: all.at(-1)?.[0] ?? null });
      return;
    }
    const li = t.closest("[data-nt-item]");
    if (!li) return;
    const id = li.getAttribute("data-nt-item"), found = find(id);
    if (!found) return;
    const [n] = found;
    // Focus moves to the next item when this one leaves the list.
    const next = () => {
      const rows = $$("[data-nt-item]").map((x) => x.getAttribute("data-nt-item")), at = rows.indexOf(id);
      return rows[at + 1] ?? rows[at - 1] ?? null;
    };
    if (t.closest("[data-nt-toggle]")) {
      const after = next(), now = !read(n);
      const { items: changed, index, before } = update([id], { read: now });
      api.emit(now ? "read" : "unread", { item: changed[0], items: changed, index, read: now, before });
      say(now ? L("Marked as read") : L("Marked as unread"));
      queueMicrotask(() => ($(`[data-nt-item="${CSS.escape(id)}"] [data-nt-toggle]`) ?? (after && $(`[data-nt-item="${CSS.escape(after)}"] [data-nt-open]`)) ?? $("[data-nt-mark-all]"))?.focus());
    } else if (t.closest("[data-nt-archive]")) {
      const after = next();
      const { items: changed, index, before } = update([id], { archived: true });
      api.emit("archive", { item: changed[0], items: changed, index, before });
      say(L("{name} archived", { name: get(n, "title") }));
      queueMicrotask(() => ((after && $(`[data-nt-item="${CSS.escape(after)}"] [data-nt-open]`)) ?? $("[data-nt-mark-all]"))?.focus());
    } else if (t.closest("[data-nt-open]")) {
      // Opening one marks it read (`read`, sent like the toggle's), then `open`.
      let item = n, sent = [];
      if (!read(n)) {
        const { items: changed, index, before } = update([id], { read: true });
        item = changed[0];
        sent.push(api.emit("read", { item, items: changed, index, read: true, before }));
      }
      const href = get(n, "href") || null;
      if (cfg.bindItem) api.set(cfg.bindItem, item);
      sent.push(api.emit("open", { item, index: raw().findIndex((x, i) => isObj(x) && key(x, i) === id), href }));
      if (cfg.closeOnOpen !== false) $("[data-nt-panel][popover]")?.hidePopover?.();
      if (href) follow(href, Promise.all(sent), e.metaKey || e.ctrlKey);
    }
  });
  // Up and Down move between notifications; Home and End to the ends.
  list.addEventListener("keydown", (e) => {
    const rows = $$("[data-nt-open]"), i = rows.indexOf(document.activeElement);
    if (i < 0) return;
    const to = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: rows.length - 1 }[e.key];
    if (to === undefined || !rows[to]) return;
    e.preventDefault();
    rows[to].focus();
  });
  // Opening the panel: `seen`, and focus goes to the first notification, or Mark all as read.
  const panel = $("[data-nt-panel][popover]");
  panel?.addEventListener("toggle", (e) => {
    if (e.newState === "open") {
      draw();
      ($("[data-nt-open]") ?? $("[data-nt-tab][aria-pressed=true]"))?.focus();
      api.emit("seen", { unread: unreadNow(items()) });
    }
  });
  // Times ago keep up, a minute at a time: the times only, in place, so focus and what a
  // screen reader is on stay put.
  if (cfg.relative) {
    const timer = setInterval(() => {
      if (!el.isConnected) return clearInterval(timer);
      for (const t of $$("[data-nt-text] time[datetime]")) t.textContent = K.ago(Date.parse(t.getAttribute("datetime")), lang);
    }, 60000);
  }

  let last = null;
  draw();
  return {
    update() {
      // Drawn again only when what it shows changed.
      const now = [cfg.items, cfg.count, cfg.hasMore, cfg.loading, cfg.error].map((v) => K.value(api, v));
      if (last && now.every((v, i) => v === last[i])) return;
      last = now;
      draw();
      // After Load older: focus to the first new one.
      const rows = $$("[data-nt-item]");
      if (before && rows.length > before) {
        const first = rows[before];
        before = 0;
        first.querySelector("[data-nt-open]")?.focus();
      }
    },
  };
};
