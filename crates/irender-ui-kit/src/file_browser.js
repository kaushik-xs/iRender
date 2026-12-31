// irender-ui-kit: the `ui-file-browser` behaviour. The files are a flat list in state, each
// with its folder as `parent`; this draws the open folder (a grid or a list, searched and
// sorted), the breadcrumb back up and the counts, and writes every change back: the
// folder opened, the selection, renaming, new folders, deleting (with undo) and moving
// (dragged with a mouse onto a folder or the breadcrumb, held and dragged by touch, or
// from the Move to menu). The keys: arrows move (by rows in the grid), Shift and ⌘/Ctrl
// select several, ⌘/Ctrl+A all, Enter opens, Backspace or Alt+↑ goes up, F2 renames,
// Delete deletes; ⌘/Ctrl+C or X and V copy or move what's selected into the folder
// open. With `preview`, a file opened shows in a dialog. With `url`, a folder's contents are fetched the first time it's opened,
// again with Refresh (or `refresh` changing), a page at a time when the answer has a
// `next`; with `uploadUrl`, files dropped from the desktop are sent up into the folder
// they land on, with how far each has got, and one that failed can be sent again.
// Everything it writes is text, never HTML.
(window.__irenderBehaviors ||= {})["ui-file-browser"] = (el, api) => {
  const cfg = api.config, L = (t, v) => window.__irender.label(t, v);
  const $ = (s) => el.querySelector(s);
  const bar = $("[data-fm-bar]"), area = $("[data-fm-area]"), foot = $("[data-fm-foot]"), live = $("[data-fm-live]");
  const say = (msg) => live && (live.textContent = msg);
  const isObj = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
  const h = (tag, attrs = {}, ...kids) => {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
      if (v === null || v === undefined || v === false) continue;
      if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
      else e.setAttribute(k, v === true ? "" : v);
    }
    e.append(...kids.filter((k) => k !== null && k !== undefined && k !== false));
    return e;
  };
  const SVG = "http://www.w3.org/2000/svg";
  // A file's kind, from its name: what its icon shows and how it sorts.
  const KINDS = [
    ["image", /\.(png|jpe?g|gif|webp|svg|avif|heic)$/i], ["pdf", /\.pdf$/i], ["sheet", /\.(xlsx?|csv|ods|numbers)$/i],
    ["doc", /\.(docx?|odt|rtf|txt|md|pages)$/i], ["slides", /\.(pptx?|odp|key)$/i], ["archive", /\.(zip|rar|7z|tar|gz)$/i],
    ["video", /\.(mp4|mov|webm|mkv|avi)$/i], ["audio", /\.(mp3|wav|m4a|ogg|flac)$/i], ["code", /\.(js|ts|rs|py|json|ya?ml|html|css|sh)$/i],
  ];
  const kindOf = (f) => (f.folder ? "folder" : KINDS.find(([, re]) => re.test(f.name))?.[0] ?? "file");
  const COLORS = { folder: "#e0a526", image: "#16a34a", pdf: "#dc2626", sheet: "#15803d", doc: "#2563eb", slides: "#ea580c", archive: "#7c3aed", video: "#db2777", audio: "#0891b2", code: "#475569", file: "#71717a" };
  function icon(kind) {
    const s = document.createElementNS(SVG, "svg");
    s.setAttribute("viewBox", "0 0 48 48");
    s.setAttribute("data-fm-icon", "");
    s.setAttribute("aria-hidden", "true");
    const p = (d, fill, extra = {}) => {
      const e = document.createElementNS(SVG, "path");
      e.setAttribute("d", d);
      e.setAttribute("fill", fill);
      for (const [k, v] of Object.entries(extra)) e.setAttribute(k, v);
      s.append(e);
    };
    const c = COLORS[kind];
    if (kind === "folder") {
      p("M4 12a4 4 0 0 1 4-4h11l4 5h17a4 4 0 0 1 4 4v19a4 4 0 0 1-4 4H8a4 4 0 0 1-4-4z", c);
      p("M4 18h40v18a4 4 0 0 1-4 4H8a4 4 0 0 1-4-4z", c, { opacity: "0.75" });
    } else {
      p("M11 4h18l10 10v28a2 2 0 0 1-2 2H11a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z", `color-mix(in srgb, ${c} 14%, white)`, { stroke: c, "stroke-width": "2" });
      p("M29 4v8a2 2 0 0 0 2 2h8", "none", { stroke: c, "stroke-width": "2" });
      const tag = { image: "IMG", pdf: "PDF", sheet: "XLS", doc: "DOC", slides: "PPT", archive: "ZIP", video: "VID", audio: "AUD", code: "</>", file: "" }[kind];
      if (tag) {
        const t = document.createElementNS(SVG, "text");
        Object.entries({ x: "24", y: "34", "text-anchor": "middle", "font-size": "9", "font-weight": "700", "font-family": "system-ui, sans-serif", fill: c }).forEach(([k, v]) => t.setAttribute(k, v));
        t.textContent = tag;
        s.append(t);
      }
    }
    return s;
  }

  // ---- state
  const files = () => (Array.isArray(api.state[cfg.bind]) ? api.state[cfg.bind].filter((f) => isObj(f) && f.id != null) : []);
  const key = (v) => (v === null || v === undefined || v === "" ? null : String(v));
  const byId = () => new Map(files().map((f) => [String(f.id), f]));
  let localFolder = null;
  const folder = () => {
    const v = key(cfg.bindFolder ? api.state[cfg.bindFolder] : localFolder);
    return v !== null && byId().get(v)?.folder ? v : null;
  };
  let selected = new Set(), focus = null, anchor = null, view = cfg.view ?? "grid", sortBy = "name", query = "", renaming = null, undo = null;
  // ---- folders from a server: each fetched the first time it's opened, and again when
  // refreshed. An answer `{ items, next }` is a page: `next` is sent back as `after` for
  // the next one, with More.
  const loaded = new Set(), loading = new Set(), failed = new Map(), more = new Map();
  function fetchFolder(id, { again = false, after = null } = {}) {
    const k = id ?? "";
    if (!cfg.url || loading.has(k) || (loaded.has(k) && !again && after === null)) return;
    loading.add(k);
    failed.delete(k);
    const u = new URL(cfg.url, location.href);
    if (id !== null) u.searchParams.set("folder", id);
    if (after !== null) u.searchParams.set("after", after);
    // Refreshed: what's this folder's from before goes, unless it's still going up.
    const fresh = again && after === null;
    const seenNow = fresh ? new Set() : null;
    fetch(u, { headers: { accept: "application/json" }, cache: fresh ? "no-store" : "default" })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(`HTTP ${r.status}`))))
      .then((got) => {
        const list = (Array.isArray(got) ? got : Array.isArray(got?.items) ? got.items : []).filter((f) => isObj(f) && f.id != null);
        // What came is this folder's: its own copies of anything already there replace them.
        const ids = new Set(list.map((f) => String(f.id)));
        const stale = (f) => fresh && key(f.parent) === id && !f.uploading && !f.uploadError && !ids.has(String(f.id));
        const next = [...files().filter((f) => !ids.has(String(f.id)) && !stale(f)), ...list.map((f) => ({ ...f, parent: f.parent ?? id }))];
        loaded.add(k);
        loading.delete(k);
        const cursor = isObj(got) && got.next !== null && got.next !== undefined && got.next !== "" ? String(got.next) : null;
        if (cursor) more.set(k, cursor);
        else more.delete(k);
        api.set(cfg.bind, next);
        say(L(["{n} item loaded", "{n} items loaded"], { n: list.length }));
        if (seenNow) api.emit("refresh", { folder: id, items: list.length });
      })
      .catch((e) => {
        loading.delete(k);
        failed.set(k, String(e.message ?? e));
        draw();
      });
    draw();
  }
  function setFolder(id) {
    const v = key(id);
    fetchFolder(v);
    if (cfg.bindFolder) api.set(cfg.bindFolder, v);
    else localFolder = v;
    selected = new Set();
    focus = null;
    anchor = null;
    query = "";
    publishSelection();
    draw();
    say(L(["{name}, {n} item", "{name}, {n} items"], { name: v === null ? cfg.rootLabel : byId().get(v)?.name ?? "", n: shown().length }));
    el.querySelector("[data-fm-files]")?.focus();
  }
  function write(next, msg) {
    api.set(cfg.bind, next);
    api.emit("change", { value: next });
    if (msg) say(msg);
  }
  const publishSelection = () => cfg.bindSelection && api.set(cfg.bindSelection, [...selected]);
  const children = (id) => files().filter((f) => key(f.parent) === id);
  // Every folder from the top to `id`.
  function trail(id) {
    const map = byId(), out = [];
    for (let at = id, guard = 0; at !== null && guard < 200; guard++) {
      const f = map.get(at);
      if (!f) break;
      out.unshift(f);
      at = key(f.parent);
    }
    return out;
  }
  // `id` and everything inside it.
  function within(id) {
    const out = new Set([id]);
    let grew = true;
    while (grew) {
      grew = false;
      for (const f of files()) if (!out.has(String(f.id)) && out.has(key(f.parent))) out.add(String(f.id)), (grew = true);
    }
    return out;
  }
  // A name no other item in `parent` has: "New folder", "New folder (2)", …
  function free(name, parent, except, also = []) {
    const taken = new Set([...children(parent).filter((f) => String(f.id) !== except).map((f) => f.name.toLowerCase()), ...also]);
    if (!taken.has(name.toLowerCase())) return name;
    const dot = name.lastIndexOf("."), [stem, ext] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ""];
    for (let n = 2; ; n++) if (!taken.has(`${stem} (${n})${ext}`.toLowerCase())) return `${stem} (${n})${ext}`;
  }

  // ---- what the open folder shows
  const loc = cfg.locale || document.documentElement.lang || undefined;
  const dateFmt = new Intl.DateTimeFormat(loc, { dateStyle: "medium", timeStyle: "short" });
  const date = (v) => {
    const t = v ? Date.parse(v) : NaN;
    return Number.isFinite(t) ? dateFmt.format(t) : "";
  };
  function size(n) {
    if (n === null || n === undefined || n === "" || !Number.isFinite(Number(n))) return "";
    const units = ["B", "KB", "MB", "GB", "TB"];
    let v = Number(n), i = 0;
    while (v >= 1000 && i < units.length - 1) (v /= 1000), i++;
    return `${new Intl.NumberFormat(loc, { maximumFractionDigits: v < 10 && i ? 1 : 0 }).format(v)} ${units[i]}`;
  }
  const collator = new Intl.Collator(loc, { numeric: true, sensitivity: "base" });
  function shown() {
    const q = query.trim().toLowerCase();
    const list = children(folder()).filter((f) => !q || f.name.toLowerCase().includes(q));
    const cmp = {
      name: (a, b) => collator.compare(a.name, b.name),
      modified: (a, b) => (Date.parse(b.modified) || 0) - (Date.parse(a.modified) || 0) || collator.compare(a.name, b.name),
      size: (a, b) => (Number(b.size) || 0) - (Number(a.size) || 0) || collator.compare(a.name, b.name),
      kind: (a, b) => collator.compare(kindOf(a), kindOf(b)) || collator.compare(a.name, b.name),
    }[sortBy];
    // Folders first, as most file browsers have them.
    return list.sort((a, b) => (b.folder ? 1 : 0) - (a.folder ? 1 : 0) || cmp(a, b));
  }

  // ---- drawing
  function draw() {
    const here = folder(), items = shown();
    const ids = new Set(items.map((f) => String(f.id)));
    selected = new Set([...selected].filter((id) => ids.has(id)));
    if (focus !== null && !ids.has(focus)) focus = null;
    drawBar(here);
    const box = h("div", {
      "data-fm-files": true, "data-view": view, role: "listbox", tabindex: "0", "aria-multiselectable": "true",
      "aria-label": here === null ? cfg.rootLabel : byId().get(here)?.name, "aria-activedescendant": focus !== null ? itemId(focus) : null,
    });
    // Labels: "Loading…", "Couldn't load this folder", "Try again"
    const k = here ?? "";
    if (loading.has(k) && !items.length) box.append(h("p", { "data-fm-empty": true, role: "status" }, L("Loading…")));
    else if (failed.has(k)) box.append(h("p", { "data-fm-empty": true, role: "alert" }, L("Couldn't load this folder"), " ", h("button", { type: "button", "data-fm-retry": true, onclick: () => fetchFolder(here) }, L("Try again"))));
    else if (!items.length) box.append(h("p", { "data-fm-empty": true }, query ? L("Nothing here matches “{q}”", { q: query }) : L("This folder is empty")));
    for (const f of items) box.append(drawItem(f));
    // Labels: "Load more"
    if (more.has(k)) box.append(h("p", { "data-fm-more": true }, h("button", { type: "button", "data-fm-load-more": true, disabled: loading.has(k) || null, onclick: () => fetchFolder(here, { after: more.get(k) }) }, loading.has(k) ? L("Loading…") : L("Load more"))));
    const head = view === "list" && items.length
      ? h("div", { "data-fm-head": true, "aria-hidden": "true" }, h("span"), h("span", {}, L("Name")), h("span", { "data-fm-date": true }, L("Modified")), h("span", {}, L("Size")))
      : null;
    const hadFocus = area.contains(document.activeElement) && !document.activeElement.matches("[data-fm-rename]");
    area.replaceChildren(...[head, box].filter(Boolean));
    if (hadFocus) box.focus({ preventScroll: true });
    if (renaming !== null) startRename(renaming);
    nearMore?.disconnect();
    const loadMore = box.querySelector("[data-fm-load-more]");
    if (loadMore && nearMore) nearMore.observe(loadMore);
    drawFoot(items);
    seen = JSON.stringify([files(), folder()]);
  }
  const itemId = (id) => `${cfg.id}-item-${String(id).replace(/[^\w-]/g, "_")}`;
  function drawItem(f) {
    const id = String(f.id), kind = kindOf(f);
    const pic = f.thumb && !f.folder ? h("img", { src: f.thumb, alt: "", "data-fm-thumb": true, loading: "lazy", draggable: "false" }) : icon(kind);
    // Labels: "Uploading…", "Uploading… {n}%", "Upload failed", "Send {name} again"
    const pct = Number.isFinite(f.progress) ? Math.round(f.progress * 100) : null;
    const up = f.uploading ? (pct === null ? L("Uploading…") : L("Uploading… {n}%", { n: pct })) : f.uploadError ? L("Upload failed") : null;
    return h("div", {
      id: itemId(id), role: "option", "data-fm-item": id, "data-folder": f.folder || null, "data-fm-up": f.uploading ? "going" : f.uploadError ? "failed" : null,
      "aria-selected": selected.has(id) ? "true" : "false", "data-focus": focus === id || null, "data-cut": (clip?.cut && clip.ids.includes(id)) || null,
      draggable: cfg.editable ? "true" : null,
      "aria-description": f.folder ? L("Folder") : [size(f.size), date(f.modified)].filter(Boolean).join(", ") || null,
    }, pic, h("span", { "data-fm-name": true }, f.name), h("span", { "data-fm-meta": true, "data-fm-date": true }, date(f.modified)), h("span", { "data-fm-meta": true, "data-fm-size": true }, f.folder ? L(["{n} item", "{n} items"], { n: children(id).length }) : up ?? size(f.size)),
      f.uploading ? h("progress", { "data-fm-progress": true, max: "100", value: pct ?? null, "aria-hidden": "true" }) : null,
      f.uploadError && pending.has(id) ? h("button", { type: "button", "data-fm-retry-upload": true, "aria-label": L("Send {name} again", { name: f.name }), onclick: (e) => (e.stopPropagation(), retryUpload(id)) }, L("Try again")) : null);
  }
  function drawBar(here) {
    const crumbs = h("ol", { "data-fm-crumbs": true, "aria-label": L("Folders") });
    const path = [{ id: null, name: cfg.rootLabel }, ...trail(here).map((f) => ({ id: String(f.id), name: f.name }))];
    path.forEach((c, i) => crumbs.append(h("li", { "data-fm-crumb": c.id ?? "" }, h("button", { type: "button", "aria-current": i === path.length - 1 ? "location" : null, onclick: () => setFolder(c.id) }, c.name))));
    const search = h("input", { type: "search", placeholder: L("Search this folder"), "aria-label": L("Search this folder"), value: query });
    search.addEventListener("input", () => {
      query = search.value;
      draw();
      bar.querySelector("input[type=search]").focus();
      const field = bar.querySelector("input[type=search]");
      field.setSelectionRange(field.value.length, field.value.length);
    });
    const sort = h("select", { "aria-label": L("Sort by") },
      ...[["name", L("Name")], ["modified", L("Newest")], ["size", L("Largest")], ["kind", L("Kind")]].map(([v, t]) => h("option", { value: v, selected: sortBy === v }, t)));
    sort.addEventListener("change", () => {
      sortBy = sort.value;
      draw();
      bar.querySelector("select").focus();
    });
    const views = [["grid", L("Grid")], ["list", L("List")]].map(([v, t]) => h("button", { type: "button", "aria-pressed": view === v ? "true" : "false", onclick: () => { view = v; draw(); bar.querySelector(`[data-fm-view=${v}]`)?.focus(); }, "data-fm-view": v }, t));
    // Labels: "Refresh"
    const refresh = cfg.url ? [h("button", { type: "button", "data-fm-refresh": true, disabled: loading.has(here ?? "") || null, onclick: () => fetchFolder(here, { again: true }) }, L("Refresh"))] : [];
    const tools = cfg.editable ? [
      h("button", { type: "button", "data-fm-new": true, onclick: newFolder }, L("New folder")),
      h("button", { type: "button", "data-fm-move": true, disabled: selected.size ? null : true, "aria-haspopup": "menu", onclick: (e) => openMenu(e.currentTarget) }, L("Move to…")),
      h("button", { type: "button", "data-fm-delete": true, disabled: selected.size ? null : true, onclick: () => remove([...selected]) }, L("Delete")),
      // Labels: "Copy", "Paste"
      h("button", { type: "button", "data-fm-copy": true, disabled: selected.size ? null : true, onclick: () => toClipboard(false) }, L("Copy")),
      clip ? h("button", { type: "button", "data-fm-paste": true, onclick: paste }, L("Paste")) : null,
    ].filter(Boolean) : [];
    bar.replaceChildren(crumbs, search, sort, ...views, ...refresh, ...tools);
  }
  function drawFoot(items) {
    const count = h("span", {}, selected.size ? L("{n} of {total} selected", { n: selected.size, total: items.length }) : L(["{n} item", "{n} items"], { n: items.length }));
    const undoBar = h("span", { "data-fm-undo": true, hidden: undo ? null : true }, undo ? undo.text : "", undo ? h("button", { type: "button", onclick: doUndo }, L("Undo")) : null);
    foot.replaceChildren(count, undoBar);
  }

  // ---- selecting and opening
  function pick(id, { add = false, range = false } = {}) {
    const items = shown().map((f) => String(f.id));
    if (range && anchor !== null && items.includes(anchor)) {
      const [a, b] = [items.indexOf(anchor), items.indexOf(id)].sort((x, y) => x - y);
      if (!add) selected = new Set();
      for (const x of items.slice(a, b + 1)) selected.add(x);
    } else if (add) {
      selected.has(id) ? selected.delete(id) : selected.add(id);
      anchor = id;
    } else {
      selected = new Set([id]);
      anchor = id;
    }
    focus = id;
    publishSelection();
    draw();
  }
  function open(id) {
    const f = byId().get(id);
    if (!f) return;
    if (f.folder) return setFolder(id);
    if (cfg.bindOpen) api.set(cfg.bindOpen, f);
    api.emit("open", { file: f });
    if (cfg.preview) return showPreview(id);
    say(L("Opened {name}", { name: f.name }));
  }

  // ---- copy, cut and paste (⌘/Ctrl+C, X and V, or Copy and Paste in the bar). A cut is
  // a move when it's pasted; a copy adds copies (a folder's with what's in it, as loaded)
  // under new ids, and `copies` says which is a copy of which, for the server to copy too.
  let clip = null, copies = 0;
  // Labels: "{name} copied", "{n} items copied", "{name} cut", "{n} items cut", "Nothing to paste", "{n} items pasted", "{name} pasted", "A folder can't go inside itself"
  function toClipboard(cut) {
    if (!selected.size || (cut && !cfg.editable)) return;
    clip = { ids: [...selected], cut };
    const n = clip.ids.length, name = byId().get(clip.ids[0])?.name ?? "";
    say(cut ? (n === 1 ? L("{name} cut", { name }) : L("{n} items cut", { n })) : n === 1 ? L("{name} copied", { name }) : L("{n} items copied", { n }));
    draw();
  }
  function paste() {
    if (!cfg.editable) return;
    if (!clip) return say(L("Nothing to paste"));
    const target = folder(), map = byId();
    const ids = clip.ids.filter((id) => map.has(id));
    if (target !== null && ids.some((id) => within(id).has(target))) return say(L("A folder can't go inside itself"));
    if (clip.cut) {
      clip = null;
      return move(ids, target);
    }
    const add = [], pairs = [], tops = [];
    const copyOf = (f, parent, name) => {
      const id = `${f.id}-copy-${Date.now().toString(36)}${++copies}`;
      add.push({ ...f, id, parent, name });
      pairs.push({ from: String(f.id), to: id });
      if (f.folder) for (const k of children(String(f.id))) copyOf(k, id, k.name);
      return id;
    };
    const taken = [];
    for (const id of ids) {
      const f = map.get(id);
      // Beside the original, a copy's name is free: `Report (2).pdf`.
      const name = free(f.name, target, null, taken);
      taken.push(name.toLowerCase());
      tops.push(copyOf(f, target, name));
    }
    write([...files(), ...add], tops.length === 1 ? L("{name} pasted", { name: add[0].name }) : L("{n} items pasted", { n: tops.length }));
    api.emit("copies", { items: pairs, folder: target });
    selected = new Set(tops);
    focus = tops[0];
    publishSelection();
    draw();
  }

  // ---- the preview (`preview`): a file opened shows in a dialog, from its `url`, with
  // the folder's other files before and after it. Addresses are http(s) or blob only.
  let previewing = null, dialog = null;
  const TEXT = /\.(txt|md|csv|tsv|log|json|ya?ml|xml|html?|css|js|ts|rs|py|sh|sql|ini|toml)$/i;
  const safeUrl = (u) => {
    if (u === null || u === undefined || u === "") return null;
    try {
      const x = new URL(String(u), location.href);
      return ["http:", "https:", "blob:"].includes(x.protocol) ? x.href : null;
    } catch {
      return null;
    }
  };
  const viewable = () => shown().filter((f) => !f.folder);
  // Where a file is read from (its text, Download): its own `contentUrl`, the
  // `contentUrl` prop worked out with it as `file`, or its `url`.
  const contentUrl = (f) => {
    if (typeof f.contentUrl === "string" && f.contentUrl) return safeUrl(f.contentUrl);
    let u = cfg.contentUrl;
    if (isObj(u) && "$irender" in u) u = window.__irender.evaluate(u.$irender, { ...api.state, file: f });
    return typeof u === "string" && u ? safeUrl(u) : null;
  };
  // Labels: "Preview", "Previous file", "Next file", "Close", "Download", "{n} of {count}", "No preview for this kind of file.", "Couldn't show this file ({error}).", "Loading…"
  async function previewBody(f) {
    const box = h("div", { "data-fm-preview-body": true });
    const src = safeUrl(f.url) ?? (kindOf(f) === "image" ? safeUrl(f.thumb) : null), kind = kindOf(f);
    const none = (why) => box.append(h("p", { "data-fm-preview-none": true }, why));
    if (!src) return none(L("No preview for this kind of file.")), box;
    try {
      if (kind === "image") box.append(h("img", { src, alt: f.name }));
      else if (kind === "pdf" && cfg.frames) box.append(h("iframe", { src, title: f.name }));
      else if (kind === "video") box.append(h("video", { src, controls: true, preload: "metadata" }));
      else if (kind === "audio") box.append(h("audio", { src, controls: true, preload: "metadata" }));
      else if (TEXT.test(f.name)) {
        const res = await fetch(contentUrl(f) ?? src);
        if (!res.ok) throw new Error(String(res.status));
        box.append(h("pre", {}, (await res.text()).slice(0, 200000)));
      } else none(L("No preview for this kind of file."));
    } catch (e) {
      // Often another site that doesn't let this page read it (CORS): it can still be opened.
      const p = h("p", { "data-fm-preview-none": true }, L("Couldn't show this file ({error}).", { error: e.message }));
      const away = safeUrl(f.url);
      if (away) p.append(" ", h("a", { href: away, target: "_blank", rel: "noopener", "data-fm-preview-away": true }, L("Open in a new tab")));
      box.replaceChildren(p);
    }
    return box;
  }
  function makeDialog() {
    const tid = `${cfg.id}-preview-title`;
    dialog = h("dialog", { "data-fm-preview": true, "aria-labelledby": tid, closedby: "any" },
      h("div", { "data-fm-preview-head": true },
        h("h2", { id: tid, "data-fm-preview-title": true }),
        h("span", { "data-fm-preview-count": true }),
        h("a", { "data-fm-preview-save": true }, L("Download")),
        h("button", { type: "button", "data-fm-preview-prev": true, "aria-label": L("Previous file"), onclick: () => step(-1) }, "‹"),
        h("button", { type: "button", "data-fm-preview-next": true, "aria-label": L("Next file"), onclick: () => step(1) }, "›"),
        h("button", { type: "button", "data-fm-preview-close": true, onclick: () => (dialog.close(), afterClose()) }, L("Close"))),
      h("div", { "data-fm-preview-body": true }));
    dialog.addEventListener("keydown", (e) => {
      if (e.target.closest?.("video, audio")) return;
      const dir = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
      if (dir) {
        e.preventDefault();
        step(getComputedStyle(el).direction === "rtl" ? -dir : dir);
      }
    });
    // Escape and a click outside cancel it; however it closes, back to the folder.
    dialog.addEventListener("cancel", () => setTimeout(afterClose));
    dialog.addEventListener("close", afterClose);
    el.append(dialog);
  }
  // Back on the file shown last, in the folder (once, however the dialog closed).
  function afterClose() {
    if (previewing === null || dialog.open) return;
    if (shown().some((f) => String(f.id) === previewing)) focus = previewing;
    previewing = null;
    draw();
    el.querySelector("[data-fm-files]")?.focus();
  }
  function step(n) {
    const all = viewable(), i = all.findIndex((f) => String(f.id) === previewing);
    if (all.length > 1) showPreview(String(all[(i + n + all.length) % all.length].id));
  }
  async function showPreview(id) {
    const f = byId().get(id);
    if (!f) return;
    if (!dialog) makeDialog();
    previewing = id;
    const all = viewable(), i = all.findIndex((x) => String(x.id) === id);
    dialog.querySelector("[data-fm-preview-title]").textContent = f.name;
    dialog.querySelector("[data-fm-preview-count]").textContent = L("{n} of {count}", { n: i + 1, count: all.length });
    for (const b of dialog.querySelectorAll("[data-fm-preview-prev], [data-fm-preview-next]")) b.hidden = all.length < 2;
    const save = dialog.querySelector("[data-fm-preview-save]"), src = contentUrl(f) ?? safeUrl(f.url);
    save.hidden = !src;
    if (src) Object.assign(save, { href: src, download: f.name });
    const old = dialog.querySelector("[data-fm-preview-body]");
    old.replaceChildren(h("p", { "data-fm-preview-none": true }, L("Loading…")));
    if (!dialog.open) {
      dialog.showModal();
      (dialog.querySelector("[data-fm-preview-next]:not([hidden])") ?? dialog.querySelector("[data-fm-preview-close]")).focus();
    }
    say(L("Preview of {name}, {n} of {count}", { name: f.name, n: i + 1, count: all.length }));
    const body = await previewBody(f);
    if (previewing === id) dialog.querySelector("[data-fm-preview-body]").replaceWith(body);
  }
  function up() {
    const here = folder();
    if (here === null) return;
    const parent = key(byId().get(here)?.parent);
    const from = here;
    setFolder(parent);
    // Back where it came from: the folder just left is focused.
    focus = from;
    selected = new Set([from]);
    anchor = from;
    publishSelection();
    draw();
  }

  // ---- editing
  function newFolder() {
    const here = folder();
    const id = `folder-${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
    const f = { id, name: free(L("New folder"), here), folder: true, parent: here, modified: new Date().toISOString() };
    write([...files(), f], L("{name} added", { name: f.name }));
    selected = new Set([id]);
    focus = anchor = id;
    renaming = id;
    publishSelection();
    draw();
  }
  function startRename(id) {
    const node = area.querySelector(`[data-fm-item="${CSS.escape(id)}"] [data-fm-name]`), f = byId().get(id);
    if (!node || !f) return (renaming = null);
    const input = h("input", { type: "text", "data-fm-rename": true, value: f.name, "aria-label": L("Rename {name}", { name: f.name }), spellcheck: "false" });
    node.replaceWith(input);
    input.focus();
    // The name without its extension, ready to type over.
    const dot = f.folder ? -1 : f.name.lastIndexOf(".");
    input.setSelectionRange(0, dot > 0 ? dot : f.name.length);
    let done = false;
    const finish = (keep) => {
      if (done) return;
      done = true;
      renaming = null;
      const name = input.value.trim().replace(/[\\/]/g, "-");
      if (keep && name && name !== f.name) {
        const clash = children(key(f.parent)).some((x) => String(x.id) !== id && x.name.toLowerCase() === name.toLowerCase());
        if (clash) {
          say(L("There's already a {name} here", { name }));
          renaming = id;
          done = false;
          input.setAttribute("aria-invalid", "true");
          input.focus();
          return;
        }
        write(files().map((x) => (String(x.id) === id ? { ...x, name } : x)), L("Renamed to {name}", { name }));
      }
      draw();
      area.querySelector("[data-fm-files]")?.focus();
    };
    input.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Enter") finish(true);
      else if (e.key === "Escape") finish(false);
    });
    input.addEventListener("blur", () => finish(true));
  }
  function remove(ids) {
    if (!cfg.editable || !ids.length) return;
    const gone = new Set(ids.flatMap((id) => [...within(id)]));
    const before = files();
    const names = ids.map((id) => byId().get(id)?.name).filter(Boolean);
    clearTimeout(undo?.timer);
    undo = { before, text: names.length === 1 ? L("{name} deleted", { name: names[0] }) : L("{n} items deleted", { n: names.length }), timer: setTimeout(() => ((undo = null), draw()), 10000) };
    selected = new Set();
    write(before.filter((f) => !gone.has(String(f.id))), `${undo.text}. ${L("Undo is at the foot.")}`);
    publishSelection();
    draw();
  }
  function doUndo() {
    if (!undo) return;
    clearTimeout(undo.timer);
    const before = undo.before;
    undo = null;
    write(before, L("Undone"));
    draw();
  }
  // Moves `ids` into `target` (null: the top). A folder can't go into itself.
  function move(ids, target) {
    if (!cfg.editable) return;
    const map = byId(), ok = ids.filter((id) => map.has(id) && key(map.get(id).parent) !== target && !(target !== null && within(id).has(target)));
    if (!ok.length) return;
    let list = files();
    for (const id of ok) list = list.map((x) => (String(x.id) === id ? { ...x, parent: target, name: free(x.name, target, id) } : x));
    const where = target === null ? cfg.rootLabel : map.get(target)?.name;
    selected = new Set();
    write(list, ok.length === 1 ? L("{name} moved to {folder}", { name: map.get(ok[0]).name, folder: where }) : L("{n} items moved to {folder}", { n: ok.length, folder: where }));
    publishSelection();
    draw();
  }

  // ---- the Move to menu: every folder the selection can go into
  let menu = null;
  function openMenu(button) {
    menu?.remove();
    const ids = [...selected], blocked = new Set(ids.flatMap((id) => [...within(id)]));
    const folders = files().filter((f) => f.folder && !blocked.has(String(f.id)));
    const depth = (f) => trail(String(f.id)).length - 1;
    const order = (parent) => folders.filter((f) => key(f.parent) === parent).sort((a, b) => collator.compare(a.name, b.name)).flatMap((f) => [f, ...order(String(f.id))]);
    menu = h("div", { popover: "auto", role: "menu", "data-fm-menu": true, "aria-label": L("Move to") },
      h("button", { type: "button", role: "menuitem", onclick: () => { menu.hidePopover(); move(ids, null); } }, cfg.rootLabel),
      ...order(null).map((f) => h("button", { type: "button", role: "menuitem", style: null, "data-depth": depth(f), onclick: () => { menu.hidePopover(); move(ids, String(f.id)); } }, f.name)));
    for (const b of menu.querySelectorAll("button")) b.style.paddingInlineStart = `${10 + 14 * Number(b.dataset.depth ?? -1) + 14}px`;
    el.append(menu);
    const r = button.getBoundingClientRect();
    menu.showPopover();
    Object.assign(menu.style, { position: "fixed", left: `${Math.min(r.left, innerWidth - menu.offsetWidth - 8)}px`, top: `${r.bottom + 4}px` });
    menu.querySelector("button")?.focus();
    menu.addEventListener("keydown", (e) => {
      const items = [...menu.querySelectorAll("button")], i = items.indexOf(document.activeElement);
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        items[(i + (e.key === "ArrowDown" ? 1 : -1) + items.length) % items.length].focus();
      }
    });
    menu.addEventListener("toggle", (e) => {
      if (e.newState === "closed") {
        menu.remove();
        menu = null;
        bar.querySelector("[data-fm-move]")?.focus();
      }
    });
  }

  // ---- the mouse and the keys
  area.addEventListener("click", (e) => {
    const item = e.target.closest?.("[data-fm-item]");
    if (e.target.matches?.("[data-fm-rename]")) return;
    // The click that ends a box drawn round items isn't one on the space.
    if (boxed) return void (boxed = false);
    if (!item) {
      if (e.target.closest("[data-fm-files]") && !e.shiftKey && !e.metaKey && !e.ctrlKey) {
        selected = new Set();
        publishSelection();
        draw();
      }
      return;
    }
    // A double click opens it: by the click's count, since the first click draws the item
    // again and WebKit sends no `dblclick` to a new element.
    if (e.detail === 2 && !e.metaKey && !e.ctrlKey && !e.shiftKey) {
      clicked = { id: item.getAttribute("data-fm-item"), at: Date.now() };
      return open(clicked.id);
    }
    pick(item.getAttribute("data-fm-item"), { add: e.metaKey || e.ctrlKey, range: e.shiftKey });
  });
  // A `dblclick` too (sent by a script, say), unless that click has just opened it.
  let clicked = null;
  area.addEventListener("dblclick", (e) => {
    const item = e.target.closest?.("[data-fm-item]"), id = item?.getAttribute("data-fm-item");
    if (!item || (clicked?.id === id && Date.now() - clicked.at < 600)) return;
    open(id);
  });
  // ---- a box dragged from the space round items selects them (⌘/Ctrl or Shift: as well)
  let lasso = null, boxed = false;
  area.addEventListener("pointerdown", (e) => {
    // From the space round and between the items (the area's edge too), with a mouse.
    if (e.button !== 0 || e.pointerType !== "mouse" || e.target.closest?.("[data-fm-item], [data-fm-head], button, input, select, a")) return;
    // Not on the area's own scroll bars.
    const edge = area.getBoundingClientRect();
    if (e.clientX - edge.left >= area.clientLeft + area.clientWidth || e.clientY - edge.top >= area.clientTop + area.clientHeight) return;
    const r = area.getBoundingClientRect();
    const at = (ev) => ({ x: ev.clientX - r.left + area.scrollLeft, y: ev.clientY - r.top + area.scrollTop });
    lasso = { id: e.pointerId, a: at(e), b: at(e), at, el: null, base: e.metaKey || e.ctrlKey || e.shiftKey ? new Set(selected) : new Set() };
    try { area.setPointerCapture(e.pointerId); } catch { /* not a pointer it tracks */ }
  });
  area.addEventListener("pointermove", (e) => lasso && e.pointerId === lasso.id && sweep(e));
  function sweep(e) {
    lasso.b = lasso.at(e);
    const x0 = Math.min(lasso.a.x, lasso.b.x), y0 = Math.min(lasso.a.y, lasso.b.y), x1 = Math.max(lasso.a.x, lasso.b.x), y1 = Math.max(lasso.a.y, lasso.b.y);
    if (!lasso.el && x1 - x0 < 4 && y1 - y0 < 4) return;
    if (!lasso.el) area.append((lasso.el = h("div", { "data-fm-lasso": true, "aria-hidden": "true" })));
    Object.assign(lasso.el.style, { left: `${x0}px`, top: `${y0}px`, width: `${x1 - x0}px`, height: `${y1 - y0}px` });
    // What it touches, marked as it goes (drawn once let go).
    const r = area.getBoundingClientRect(), now = new Set(lasso.base);
    for (const it of area.querySelectorAll("[data-fm-item]")) {
      const b = it.getBoundingClientRect(), bx = b.left - r.left + area.scrollLeft, by = b.top - r.top + area.scrollTop;
      if (bx < x1 && bx + b.width > x0 && by < y1 && by + b.height > y0) now.add(it.getAttribute("data-fm-item"));
    }
    for (const it of area.querySelectorAll("[data-fm-item]")) it.setAttribute("aria-selected", now.has(it.getAttribute("data-fm-item")) ? "true" : "false");
    lasso.now = now;
  }
  const unlasso = (e) => {
    if (!lasso || e.pointerId !== lasso.id) return;
    if (lasso.el && e.type === "pointerup") sweep(e);
    const l = lasso;
    lasso = null;
    if (!l.el) return;
    l.el.remove();
    boxed = true;
    setTimeout(() => (boxed = false));
    if (e.type === "pointercancel") return draw();
    selected = l.now ?? l.base;
    const items = shown().map((f) => String(f.id));
    focus = items.find((id) => selected.has(id)) ?? focus;
    anchor = focus;
    publishSelection();
    draw();
    say(L("{n} selected", { n: selected.size }));
  };
  area.addEventListener("pointerup", unlasso);
  area.addEventListener("pointercancel", unlasso);

  // ---- with `loadOnScroll`, the next page is fetched as Load more nears the view
  const nearMore = "IntersectionObserver" in window && cfg.loadOnScroll
    ? new IntersectionObserver((seen) => {
      if (!seen.some((x) => x.isIntersecting)) return;
      const here = folder(), k = here ?? "";
      if (more.has(k) && !loading.has(k)) fetchFolder(here, { after: more.get(k) });
    }, { root: cfg.scrolls ? area : null, rootMargin: "160px" })
    : null;

  // How many items a row of the grid holds.
  function perRow() {
    const items = [...area.querySelectorAll("[data-fm-item]")];
    if (view !== "grid" || items.length < 2) return 1;
    const top = items[0].offsetTop;
    const n = items.findIndex((x) => x.offsetTop !== top);
    return n < 0 ? items.length : n;
  }
  area.addEventListener("keydown", (e) => {
    if (!e.target.matches?.("[data-fm-files]")) return;
    const items = shown().map((f) => String(f.id)), i = focus === null ? -1 : items.indexOf(focus), row = perRow();
    const step = { ArrowRight: view === "grid" ? 1 : 0, ArrowLeft: view === "grid" ? -1 : 0, ArrowDown: row, ArrowUp: -row, Home: -Infinity, End: Infinity }[e.key];
    const mod = e.metaKey || e.ctrlKey;
    if (e.key === "ArrowUp" && e.altKey) {
      e.preventDefault();
      return up();
    }
    if (step !== undefined && step !== 0 && items.length) {
      e.preventDefault();
      const next = items[Math.max(0, Math.min(items.length - 1, i < 0 ? 0 : i + (Number.isFinite(step) ? step : step > 0 ? items.length : -items.length)))];
      if (e.shiftKey) pick(next, { range: true, add: mod });
      else if (mod) {
        focus = next;
        draw();
      } else pick(next);
      area.querySelector(`[data-fm-item="${CSS.escape(next)}"]`)?.scrollIntoView({ block: "nearest" });
      return;
    }
    if (e.key === " " && focus !== null) {
      e.preventDefault();
      return pick(focus, { add: true });
    }
    if (mod && !e.altKey && ["c", "x", "v"].includes(e.key.toLowerCase())) {
      e.preventDefault();
      return e.key.toLowerCase() === "v" ? paste() : toClipboard(e.key.toLowerCase() === "x");
    }
    if (e.key === "a" && mod) {
      e.preventDefault();
      selected = new Set(items);
      publishSelection();
      say(L("{n} selected", { n: items.length }));
      return draw();
    }
    if (e.key === "Enter" && focus !== null) {
      e.preventDefault();
      return open(focus);
    }
    if (e.key === "Backspace") {
      e.preventDefault();
      return up();
    }
    if (e.key === "F2" && focus !== null && cfg.editable) {
      e.preventDefault();
      renaming = focus;
      return startRename(focus);
    }
    if ((e.key === "Delete" || (e.key === "Backspace" && mod)) && selected.size) {
      e.preventDefault();
      return remove([...selected]);
    }
    if (e.key === "Escape" && selected.size) {
      selected = new Set();
      publishSelection();
      draw();
    }
  });
  area.addEventListener("focusin", (e) => {
    if (e.target.matches?.("[data-fm-files]") && focus === null) {
      const first = shown()[0];
      if (first) {
        focus = String(first.id);
        e.target.setAttribute("aria-activedescendant", itemId(focus));
        area.querySelector(`[data-fm-item="${CSS.escape(focus)}"]`)?.setAttribute("data-focus", "");
      }
    }
  });

  // ---- dragging onto a folder or the breadcrumb, with a mouse
  let dragging = null;
  const targetOf = (node) => {
    const crumb = node?.closest?.("[data-fm-crumb]");
    if (crumb) return { el: crumb, id: key(crumb.getAttribute("data-fm-crumb")) };
    const item = node?.closest?.("[data-fm-item][data-folder]");
    return item ? { el: item, id: item.getAttribute("data-fm-item") } : null;
  };
  const unmark = () => el.querySelectorAll("[data-drop]").forEach((x) => x.removeAttribute("data-drop"));
  const allowed = (t) => t && dragging && !dragging.some((id) => within(id).has(t.id ?? "")) && !(t.id === null && dragging.every((id) => key(byId().get(id)?.parent) === null));
  el.addEventListener("dragstart", (e) => {
    const item = e.target.closest?.("[data-fm-item]");
    if (!item || !cfg.editable) return;
    const id = item.getAttribute("data-fm-item");
    if (!selected.has(id)) pick(id);
    dragging = [...selected];
    e.dataTransfer.effectAllowed = "move";
    e.dataTransfer.setData("text/plain", dragging.map((x) => byId().get(x)?.name).join("\n"));
    requestAnimationFrame(() => dragging?.forEach((x) => area.querySelector(`[data-fm-item="${CSS.escape(x)}"]`)?.setAttribute("data-cut", "")));
  });
  // ---- files dropped from the desktop, with `uploadUrl`
  const fromDesktop = (e) => !dragging && !!cfg.uploadUrl && [...(e.dataTransfer?.types ?? [])].includes("Files");
  let ups = 0;
  // Files on their way, by their item's id, kept until they're up: a failed one can go again.
  const pending = new Map();
  const change = (id, f) => api.set(cfg.bind, files().map((x) => (String(x.id) === id ? f(x) : x)));
  function upload(list, parent) {
    const items = files();
    const added = [...list].map((file) => ({ file, item: { id: `upload-${Date.now()}-${++ups}`, name: free(file.name, parent), parent, size: file.size, modified: new Date().toISOString(), uploading: true, progress: 0 } }));
    write([...items, ...added.map((a) => a.item)], L(["Uploading {n} file", "Uploading {n} files"], { n: added.length }));
    for (const { file, item } of added) send(file, item.id, item.name, parent);
  }
  // One file up, with how far it's got (an XMLHttpRequest: fetch doesn't say).
  function send(file, id, name, parent) {
    pending.set(id, { file, name, parent });
    const body = new FormData();
    body.append("file", file, name);
    if (parent !== null) body.append("folder", parent);
    const x = new XMLHttpRequest();
    x.open("POST", new URL(cfg.uploadUrl, location.href));
    x.setRequestHeader("accept", "application/json");
    let shown = 0;
    x.upload.onprogress = (e) => {
      if (!e.lengthComputable) return;
      const p = e.loaded / e.total;
      // A step of 5% at a time: each one redraws.
      if (p - shown < 0.05 && p < 1) return;
      shown = p;
      change(id, (f) => ({ ...f, progress: p }));
    };
    const fail = () => {
      change(id, (f) => ({ ...(({ uploading, progress, ...rest }) => rest)(f), uploadError: true }));
      say(L("{name} didn't upload", { name }));
    };
    x.onerror = fail;
    x.onload = () => {
      if (x.status < 200 || x.status >= 300) return fail();
      let got = null;
      try {
        got = JSON.parse(x.responseText);
      } catch { /* nothing back */ }
      pending.delete(id);
      // An item back takes the file's place; otherwise it's kept as it is, uploaded.
      const item = files().find((f) => String(f.id) === id) ?? { id, name, parent };
      const done = isObj(got) && got.id != null ? { ...got, parent: got.parent ?? parent } : (({ uploading, progress, uploadError, ...rest }) => rest)(item);
      write(files().map((f) => (String(f.id) === id ? done : f)), L("{name} uploaded", { name: done.name ?? name }));
      api.emit("upload", { file: done });
    };
    x.send(body);
  }
  function retryUpload(id) {
    const p = pending.get(id);
    if (!p) return;
    change(id, (f) => ({ ...(({ uploadError, ...rest }) => rest)(f), uploading: true, progress: 0 }));
    send(p.file, id, p.name, p.parent);
  }
  el.addEventListener("dragover", (e) => {
    if (fromDesktop(e)) {
      e.preventDefault();
      e.dataTransfer.dropEffect = "copy";
      unmark();
      // Onto a folder, or the open one.
      const t = targetOf(e.target);
      (t?.el && t.id !== null && byId().get(t.id)?.folder ? t.el : area).setAttribute("data-drop", "");
      return;
    }
    const t = targetOf(e.target);
    if (!allowed(t)) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
    unmark();
    t.el.setAttribute("data-drop", "");
  });
  el.addEventListener("dragleave", (e) => {
    if (!el.contains(e.relatedTarget)) unmark();
  });
  el.addEventListener("drop", (e) => {
    if (fromDesktop(e)) {
      e.preventDefault();
      unmark();
      const t = targetOf(e.target), into = t && t.id !== null && byId().get(t.id)?.folder ? t.id : folder();
      if (e.dataTransfer.files?.length) upload(e.dataTransfer.files, into);
      return;
    }
    const t = targetOf(e.target);
    if (!allowed(t)) return;
    e.preventDefault();
    const ids = dragging;
    dragging = null;
    unmark();
    move(ids, t.id);
  });
  el.addEventListener("dragend", () => {
    dragging = null;
    unmark();
    el.querySelectorAll("[data-cut]").forEach((x) => x.removeAttribute("data-cut"));
  });
  // …and by touch: a press held still picks the item up.
  if (cfg.editable && window.__irenderTouchDrag) {
    window.__irenderTouchDrag(area, {
      pick: (node) => node.closest?.("[data-fm-item]"),
      start: (item) => {
        const id = item.getAttribute("data-fm-item");
        if (!selected.has(id)) pick(id);
        dragging = [...selected];
      },
      over: (x, y, under) => {
        unmark();
        const t = targetOf(under);
        if (allowed(t)) t.el.setAttribute("data-drop", "");
      },
      drop: (x, y, under) => {
        const t = targetOf(under);
        if (allowed(t)) move(dragging, t.id);
      },
      end: () => {
        dragging = null;
        unmark();
      },
      scroller: area,
    });
  }

  const K = window.__irenderKit;
  let seen = null, refreshed = "refresh" in cfg ? JSON.stringify(K.value(api, cfg.refresh) ?? null) : undefined;
  fetchFolder(folder());
  draw();
  return {
    update() {
      // `refresh` changing loads the open folder again.
      if ("refresh" in cfg) {
        const r = JSON.stringify(K.value(api, cfg.refresh) ?? null);
        if (r !== refreshed) fetchFolder(folder(), { again: true });
        refreshed = r;
      }
      // Only when the files or the open folder changed since the last draw (a page's own
      // upload, say), not for what this wrote itself, nor while a name is being typed.
      if (renaming !== null || JSON.stringify([files(), folder()]) === seen) return;
      // A folder opened from state is fetched too.
      fetchFolder(folder());
      draw();
    },
  };
};
