// irender-ui-kit: the `ui-whiteboard` behaviour. The items are in state, in the board's own
// units; this draws them as SVG in a view (`{ x, y, zoom }`) and handles the tools:
// select (click, Shift-click, a box; drag to move; the corner to resize), hand (or Space,
// the middle button, two fingers), pen, sticky note, rectangle, ellipse, arrow (joined to the
// shapes it is drawn between, `from` and `to`) and text.
// Double-click a note or text to edit it. The keys: V H P N R O A T pick tools; ⌘/Ctrl+Z
// undoes, with Shift redoes; Delete deletes; ⌘/Ctrl+D duplicates; arrows nudge (Shift ten);
// Tab goes to the next item while one's selected; Escape lets go. The wheel scrolls, with
// ⌘/Ctrl (or a pinch) it zooms. Frames (F) hold what's inside them as they move; pictures
// come pasted or dropped in; ⌘/Ctrl+G groups (with Shift ungroups), ⌘/Ctrl+] and [ bring to
// the front and send to the back, ⌘/Ctrl+Shift+L locks; ⌘/Ctrl+C and V copy and paste,
// between boards too. Export is SVG or PNG. Everything it writes is text or SVG it builds,
// never HTML.
(window.__irenderBehaviors ||= {})["ui-whiteboard"] = (el, api) => {
  const cfg = api.config, L = (t, v) => window.__irender.label(t, v);
  const bar = el.querySelector("[data-wb-bar]"), stage = el.querySelector("[data-wb-stage]"), live = el.querySelector("[data-wb-live]");
  const say = (msg) => live && (live.textContent = msg);
  const NS = "http://www.w3.org/2000/svg";
  const isObj = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
  const s = (tag, attrs = {}, ...kids) => {
    const e = document.createElementNS(NS, tag);
    for (const [k, v] of Object.entries(attrs)) if (v !== null && v !== undefined && v !== false) e.setAttribute(k, v === true ? "" : String(v));
    e.append(...kids.filter(Boolean));
    return e;
  };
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
  const clamp = (n, a, b) => Math.min(b, Math.max(a, n));
  const NOTE_COLORS = ["#fef08a", "#fbcfe8", "#bfdbfe", "#bbf7d0", "#ddd6fe", "#fed7aa"];
  // Labels: "Select", "Hand", "Pen", "Sticky note", "Rectangle", "Ellipse", "Arrow", "Text", "Frame"
  const TOOLS = { select: ["Select", "V"], hand: ["Hand", "H"], pen: ["Pen", "P"], note: ["Sticky note", "N"], rect: ["Rectangle", "R"], ellipse: ["Ellipse", "O"], arrow: ["Arrow", "A"], text: ["Text", "T"], frame: ["Frame", "F"] };
  // Labels: "Drawing", "Picture"
  const KIND = { pen: "Drawing", note: "Sticky note", rect: "Rectangle", ellipse: "Ellipse", arrow: "Arrow", text: "Text", frame: "Frame", image: "Picture" };
  const ICONS = {
    select: "M5 3l13 7-6 1.5L9 18z", hand: "M8 13V5.5a1.5 1.5 0 0 1 3 0V11m0-1V4.5a1.5 1.5 0 0 1 3 0V11m0-4.5a1.5 1.5 0 0 1 3 0V14a6 6 0 0 1-6 6h-1a6 6 0 0 1-5-2.7L3 15a1.5 1.5 0 0 1 2.5-1.7L8 16",
    pen: "M4 20l4-1 11-11-3-3L5 16zM14 6l3 3", note: "M5 4h14v10l-6 6H5zM13 20v-6h6", rect: "M4 6h16v12H4z", ellipse: "M12 5c4.4 0 8 3.1 8 7s-3.6 7-8 7-8-3.1-8-7 3.6-7 8-7z",
    arrow: "M5 19L19 5M10 5h9v9", text: "M5 6V4h14v2M12 4v16M9 20h6", undo: "M9 14L4 9l5-5M4 9h10a6 6 0 0 1 0 12h-3", redo: "M15 14l5-5-5-5M20 9H10a6 6 0 0 0 0 12h3",
    trash: "M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3", frame: "M7 3v18M17 3v18M3 7h18M3 17h18",
    front: "M8 8h12v12H8zM4 16V4h12", back: "M4 4h12v12H4zM8 20h12V8", lock: "M6 11h12v9H6zM8 11V8a4 4 0 0 1 8 0v3", image: "M4 5h16v14H4zM4 15l5-5 5 5 2-2 4 4M15 9h.01", straight: "M5 19L19 5", elbow: "M5 19v-7h14V5", curve: "M5 19C5 9 19 15 19 5", minus: "M5 12h14", plus: "M12 5v14M5 12h14", fit: "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5", download: "M12 4v11M7 10l5 5 5-5M5 20h14",
  };
  const icon = (name) => s("svg", { viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", "stroke-width": "1.8", "stroke-linecap": "round", "stroke-linejoin": "round", "aria-hidden": "true" }, s("path", { d: ICONS[name] }));

  // ---- the items and the view
  const items = () => (Array.isArray(api.state[cfg.bind]) ? api.state[cfg.bind].filter((i) => isObj(i) && i.id != null) : []);
  // A little room round the board's corner to start with.
  let view = { x: -24, y: -24, zoom: 1 };
  if (cfg.bindView && isObj(api.state[cfg.bindView])) view = { x: 0, y: 0, zoom: 1, ...api.state[cfg.bindView] };
  let tool = cfg.readOnly ? "hand" : "select", color = cfg.colors[0], selected = new Set(), past = [], future = [];
  // How new arrows go: straight, or with `route` `elbow` or `curve`.
  let routeNow = "straight";
  const newId = () => `i${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
  function commit(next, msg) {
    past.push(items());
    if (past.length > 100) past.shift();
    future = [];
    api.set(cfg.bind, next);
    api.emit("change", { value: next });
    if (msg) say(msg);
    draw();
  }
  function setView(v, write = true) {
    view = { x: v.x, y: v.y, zoom: clamp(v.zoom, 0.1, 8) };
    if (write && cfg.bindView) api.set(cfg.bindView, { ...view });
    paint();
  }
  // From a point of the stage to the board, and back.
  const toBoard = (sx, sy) => ({ x: sx / view.zoom + view.x, y: sy / view.zoom + view.y });
  const local = (e) => {
    const r = stage.getBoundingClientRect();
    return { sx: e.clientX - r.left, sy: e.clientY - r.top };
  };
  // ---- connectors: an arrow drawn from one shape to another keeps `from` and `to`, their
  // ids, and its ends are worked out from them each time, so they follow the shapes.
  const JOINS = new Set(["rect", "ellipse", "note", "text"]);
  // The shape at a point of the board, topmost first.
  const shapeAt = (p, list = items()) => [...list].reverse().find((i) => JOINS.has(i.type) && p.x >= i.x && p.x <= i.x + i.w && p.y >= i.y && p.y <= i.y + i.h) ?? null;
  // Where the line from a shape's middle towards `to` leaves its edge (an ellipse's own).
  function edge(it, to) {
    const cx = it.x + it.w / 2, cy = it.y + it.h / 2, dx = to[0] - cx, dy = to[1] - cy;
    if (!dx && !dy) return [cx, cy];
    if (it.type === "ellipse") {
      const k = 1 / Math.sqrt((dx * dx) / ((it.w / 2) ** 2 || 1) + (dy * dy) / ((it.h / 2) ** 2 || 1));
      return [cx + dx * k, cy + dy * k];
    }
    const k = Math.min(Math.abs(it.w / 2 / (dx || 1e-9)), Math.abs(it.h / 2 / (dy || 1e-9)));
    return [cx + dx * k, cy + dy * k];
  }
  // A spot on a shape's edge an end is pinned to (`fromAt`, `toAt`: across and down it,
  // 0–1), when it's let go within 10 px of the edge; let go further in, it isn't pinned
  // and meets the edge on the way to the other end.
  function anchor(it, p) {
    if (!it || !it.w || !it.h) return null;
    const round = (v) => Math.round(v * 1000) / 1000;
    if (it.type === "ellipse") {
      // On its own outline, towards the pointer from its middle.
      if (Math.hypot(p.x - it.x - it.w / 2, p.y - it.y - it.h / 2) < 1) return null;
      const [ex, ey] = edge(it, [p.x, p.y]);
      return Math.hypot(p.x - ex, p.y - ey) * view.zoom > 10 ? null : [round((ex - it.x) / it.w), round((ey - it.y) / it.h)];
    }
    const d = [p.x - it.x, it.x + it.w - p.x, p.y - it.y, it.y + it.h - p.y], near = Math.min(...d);
    if (near * view.zoom > 10) return null;
    const f = [clamp((p.x - it.x) / it.w, 0, 1), clamp((p.y - it.y) / it.h, 0, 1)], side = d.indexOf(near);
    f[side < 2 ? 0 : 1] = side % 2 ? 1 : 0;
    return f.map(round);
  }
  // An arrow's two ends on the board: joined ones from their shapes (a pinned spot, or
  // where the line between them leaves each), else its own points.
  function ends(it, list = items()) {
    const own = it.points?.length >= 2 ? it.points : [[0, 0], [0, 0]];
    let a = [own[0][0] + (it.x ?? 0), own[0][1] + (it.y ?? 0)], b = [own[1][0] + (it.x ?? 0), own[1][1] + (it.y ?? 0)];
    const find = (id) => (id == null ? null : list.find((i) => String(i.id) === String(id) && JOINS.has(i.type)) ?? null);
    const from = find(it.from), to = find(it.to), mid = (s) => [s.x + s.w / 2, s.y + s.h / 2];
    const pin = (s, at) => (s && Array.isArray(at) && at.length === 2 ? [s.x + clamp(Number(at[0]) || 0, 0, 1) * s.w, s.y + clamp(Number(at[1]) || 0, 0, 1) * s.h] : null);
    const pa = pin(from, it.fromAt), pb = pin(to, it.toAt);
    // An elbow leaves from the middle of the side facing the other end.
    const meet = it.route === "elbow" ? sideMid : edge;
    if (from) a = pa ?? meet(from, pb ?? (to ? mid(to) : b));
    if (to) b = pb ?? meet(to, pa ?? (from ? mid(from) : a));
    return [a, b];
  }
  function sideMid(it, to) {
    const cx = it.x + it.w / 2, cy = it.y + it.h / 2, dx = to[0] - cx, dy = to[1] - cy;
    return Math.abs(dx) / (it.w || 1) >= Math.abs(dy) / (it.h || 1) ? [dx >= 0 ? it.x + it.w : it.x, cy] : [cx, dy >= 0 ? it.y + it.h : it.y];
  }
  // The way out of a shape at a point on its edge, or null for an end that's free.
  function outward(id, p, list) {
    const it = id == null ? null : list.find((i) => String(i.id) === String(id) && JOINS.has(i.type));
    if (!it) return null;
    const cx = it.x + it.w / 2, cy = it.y + it.h / 2;
    if (it.type !== "ellipse") {
      if (Math.abs(p[0] - it.x) < 0.5) return [-1, 0];
      if (Math.abs(p[0] - it.x - it.w) < 0.5) return [1, 0];
      if (Math.abs(p[1] - it.y) < 0.5) return [0, -1];
      if (Math.abs(p[1] - it.y - it.h) < 0.5) return [0, 1];
    }
    const d = Math.hypot(p[0] - cx, p[1] - cy) || 1;
    return [(p[0] - cx) / d, (p[1] - cy) / d];
  }
  // An arrow's line: straight, with right-angled turns (`elbow`), or a curve, leaving and
  // meeting joined shapes square to their edge. Its path, the points it passes near (for
  // its box) and the way it points at the end.
  function route(it, list = items()) {
    const [a, b] = ends(it, list), dx = b[0] - a[0], dy = b[1] - a[1], len = Math.hypot(dx, dy) || 1;
    const na = outward(it.from, a, list), nb = outward(it.to, b, list);
    if (it.route === "curve") {
      const k = Math.max(30, len * 0.4), u = [dx / len, dy / len];
      const c1 = [a[0] + (na ?? u)[0] * k, a[1] + (na ?? u)[1] * k], c2 = [b[0] - (nb ? -nb[0] : u[0]) * k, b[1] - (nb ? -nb[1] : u[1]) * k];
      return { d: `M${a[0]} ${a[1]}C${c1[0]} ${c1[1]} ${c2[0]} ${c2[1]} ${b[0]} ${b[1]}`, pts: [a, c1, c2, b], angle: Math.atan2(b[1] - c2[1], b[0] - c2[0]) };
    }
    if (it.route === "elbow") {
      // Out of each shape a little first, then across and along.
      const across = (n) => (n ? Math.abs(n[0]) >= Math.abs(n[1]) : Math.abs(dx) >= Math.abs(dy));
      const ha = across(na), hb = nb ? across(nb) : ha;
      const p1 = na ? [a[0] + na[0] * 16, a[1] + na[1] * 16] : a, p2 = nb ? [b[0] + nb[0] * 16, b[1] + nb[1] * 16] : b;
      const mid = ha === hb ? (ha ? [[(p1[0] + p2[0]) / 2, p1[1]], [(p1[0] + p2[0]) / 2, p2[1]]] : [[p1[0], (p1[1] + p2[1]) / 2], [p2[0], (p1[1] + p2[1]) / 2]]) : [ha ? [p2[0], p1[1]] : [p1[0], p2[1]]];
      const pts = [a, p1, ...mid, p2, b].filter((p, i, all) => !i || Math.hypot(p[0] - all[i - 1][0], p[1] - all[i - 1][1]) > 0.01);
      const last = pts.length > 1 ? pts[pts.length - 2] : a;
      return { d: `M${pts.map((p) => `${p[0]} ${p[1]}`).join("L")}`, pts, angle: Math.atan2(b[1] - last[1], b[0] - last[0]) };
    }
    return { d: `M${a[0]} ${a[1]}L${b[0]} ${b[1]}`, pts: [a, b], angle: Math.atan2(dy, dx) };
  }
  // An item's box, in board units.
  function box(it) {
    if (it.type === "arrow" && (it.from != null || it.to != null || it.route === "elbow" || it.route === "curve")) {
      const pts = route(it).pts, xs = pts.map((p) => p[0]), ys = pts.map((p) => p[1]);
      return { x: Math.min(...xs), y: Math.min(...ys), w: Math.max(...xs) - Math.min(...xs), h: Math.max(...ys) - Math.min(...ys) };
    }
    if (it.type === "pen" || it.type === "arrow") {
      const pts = it.points ?? [];
      if (!pts.length) return { x: it.x ?? 0, y: it.y ?? 0, w: 0, h: 0 };
      const xs = pts.map((p) => p[0] + (it.x ?? 0)), ys = pts.map((p) => p[1] + (it.y ?? 0));
      const x = Math.min(...xs), y = Math.min(...ys);
      return { x, y, w: Math.max(...xs) - x, h: Math.max(...ys) - y };
    }
    return { x: it.x ?? 0, y: it.y ?? 0, w: it.w ?? 0, h: it.h ?? 0 };
  }
  // A picture's address: http(s), a path, or an image's data.
  const safeSrc = (u) => {
    const v = typeof u === "string" ? u.trim() : "";
    return /^data:image\/(png|jpe?g|gif|webp|avif|svg\+xml);/i.test(v) || /^https?:\/\//i.test(v) || (/^[/.]/.test(v) && !v.startsWith("//")) ? v : null;
  };
  // Items moving with `ids`: their group's, and what's inside a frame among them.
  function withGroups(ids, list = items()) {
    const out = new Set(ids), groups = new Set(list.filter((i) => out.has(String(i.id)) && i.group != null).map((i) => String(i.group)));
    for (const i of list) if (i.group != null && groups.has(String(i.group))) out.add(String(i.id));
    return out;
  }
  function inside(frame, list = items()) {
    const f = box(frame);
    return list.filter((i) => i !== frame && i.type !== "frame" && (() => { const b = box(i); return b.x >= f.x && b.y >= f.y && b.x + b.w <= f.x + f.w && b.y + b.h <= f.y + f.h; })()).map((i) => String(i.id));
  }
  const lockedIn = (ids, list = items()) => list.some((i) => ids.has(String(i.id)) && i.locked);
  const named = (it) => {
    const words = it.text ? `: ${String(it.text).slice(0, 60)}` : "";
    return `${L(KIND[it.type] ?? "Item")}${words}`;
  };

  // ---- drawing the board
  const svg = s("svg", { "aria-hidden": "true" });
  const world = s("g");
  const overlay = s("g");
  svg.append(world, overlay);
  stage.append(svg);
  const empty = h("p", { "data-wb-empty": true }, cfg.readOnly ? L("Nothing on the board yet") : L("Pick a tool and draw, or press N for a sticky note"));
  stage.append(empty);
  function smooth(pts) {
    if (pts.length < 2) return pts.length ? `M${pts[0][0]} ${pts[0][1]}l0.01 0` : "";
    let d = `M${pts[0][0]} ${pts[0][1]}`;
    for (let i = 1; i < pts.length - 1; i++) {
      const [x, y] = pts[i], [nx, ny] = pts[i + 1];
      d += `Q${x} ${y} ${(x + nx) / 2} ${(y + ny) / 2}`;
    }
    const [lx, ly] = pts[pts.length - 1];
    return `${d}L${lx} ${ly}`;
  }
  function shape(it) {
    const c = it.color ?? cfg.colors[0];
    const g = s("g", { "data-wb-item": it.id, "data-type": it.type });
    if (it.type === "pen") {
      g.setAttribute("transform", `translate(${it.x ?? 0} ${it.y ?? 0})`);
      g.append(s("path", { d: smooth(it.points ?? []), fill: "none", stroke: c, "stroke-width": it.width ?? 3, "stroke-linecap": "round", "stroke-linejoin": "round" }));
      // A wider, clear stroke to click on.
      g.append(s("path", { d: smooth(it.points ?? []), fill: "none", stroke: "transparent", "stroke-width": 14 }));
    } else if (it.type === "arrow") {
      // On the board itself, so joined ends can come from their shapes.
      const [, [x2, y2]] = ends(it), r = route(it), a = r.angle, head = 14;
      const tip = (t) => `${x2 - head * Math.cos(a + t)} ${y2 - head * Math.sin(a + t)}`;
      if (it.from != null || it.to != null) g.setAttribute("data-joined", "");
      if (it.route === "elbow" || it.route === "curve") g.setAttribute("data-route", it.route);
      g.append(s("path", { d: `${r.d}M${tip(0.45)}L${x2} ${y2}L${tip(-0.45)}`, fill: "none", stroke: c, "stroke-width": 3, "stroke-linecap": "round", "stroke-linejoin": "round" }));
      g.append(s("path", { d: r.d, fill: "none", stroke: "transparent", "stroke-width": 14 }));
    } else if (it.type === "rect") {
      g.append(s("rect", { x: it.x, y: it.y, width: Math.max(1, it.w), height: Math.max(1, it.h), rx: 6, fill: it.fill ?? "transparent", stroke: c, "stroke-width": 3 }));
    } else if (it.type === "ellipse") {
      g.append(s("ellipse", { cx: it.x + it.w / 2, cy: it.y + it.h / 2, rx: Math.max(1, it.w / 2), ry: Math.max(1, it.h / 2), fill: it.fill ?? "transparent", stroke: c, "stroke-width": 3 }));
    } else if (it.type === "image") {
      const src = safeSrc(it.src);
      g.append(s("rect", { x: it.x, y: it.y, width: Math.max(1, it.w), height: Math.max(1, it.h), fill: "color-mix(in srgb, currentColor 6%, transparent)" }));
      if (src) g.append(s("image", { href: src, x: it.x, y: it.y, width: Math.max(1, it.w), height: Math.max(1, it.h), preserveAspectRatio: "xMidYMid meet" }));
    } else if (it.type === "frame") {
      // A frame: a named area behind everything, its name over its corner.
      g.append(s("rect", { x: it.x, y: it.y, width: Math.max(1, it.w), height: Math.max(1, it.h), rx: 8, fill: "color-mix(in srgb, currentColor 3%, transparent)", stroke: c, "stroke-width": 1.5, "stroke-dasharray": "8 6" }));
      const t = s("text", { x: it.x + 2, y: it.y - 8, "font-size": 14, "font-weight": 600, fill: c });
      t.textContent = it.text || L("Frame");
      g.append(t);
    } else if (it.type === "note" || it.type === "text") {
      if (it.type === "note") g.append(s("rect", { x: it.x, y: it.y, width: it.w, height: it.h, rx: 4, fill: it.color ?? NOTE_COLORS[0], filter: `url(#${cfg.id}-shadow)` }));
      const fo = s("foreignObject", { x: it.x, y: it.y, width: Math.max(1, it.w), height: Math.max(1, it.h), [it.type === "note" ? "data-wb-note" : "data-wb-text"]: true });
      const div = document.createElement("div");
      div.textContent = it.text ?? "";
      if (it.type === "text") div.style.setProperty("color", c);
      fo.append(div);
      g.append(fo);
    }
    // Locked: a small lock on its corner.
    if (it.locked) {
      const b = box(it);
      g.setAttribute("data-locked", "");
      g.append(s("path", { d: `M${b.x + b.w - 16} ${b.y + 9}h10v8h-10zM${b.x + b.w - 14} ${b.y + 9}v-2.5a3 3 0 0 1 6 0V${b.y + 9}`, fill: "none", stroke: "currentColor", "stroke-width": 1.4, opacity: 0.6 }));
    }
    return g;
  }
  function paint() {
    world.setAttribute("transform", `scale(${view.zoom}) translate(${-view.x} ${-view.y})`);
    overlay.setAttribute("transform", `scale(${view.zoom}) translate(${-view.x} ${-view.y})`);
    // The dots of the grid move with the board.
    const g = 24 * view.zoom;
    stage.style.setProperty("--wb-grid", `${g}px`);
    stage.style.setProperty("--wb-gx", `${-view.x * view.zoom}px`);
    stage.style.setProperty("--wb-gy", `${-view.y * view.zoom}px`);
    const z = bar.querySelector("[data-wb-zoom]");
    if (z) z.textContent = `${Math.round(view.zoom * 100)}%`;
    drawSelection();
    if (editing) placeEditor();
  }
  function draw() {
    const list = items();
    const ids = new Set(list.map((i) => String(i.id)));
    selected = new Set([...selected].filter((id) => ids.has(id)));
    const defs = s("defs", {}, s("filter", { id: `${cfg.id}-shadow`, x: "-10%", y: "-10%", width: "130%", height: "140%" }, s("feDropShadow", { dx: 0, dy: 2, stdDeviation: 2, "flood-opacity": 0.18 })));
    // Frames behind everything else, in their own order.
    world.replaceChildren(defs, ...list.filter((i) => i.type === "frame").map(shape), ...list.filter((i) => i.type !== "frame").map(shape));
    empty.hidden = list.length > 0;
    drawBar();
    paint();
  }
  // The shape an arrow's end is being dragged over.
  let overEnd = null;
  // The selection: a dashed box round each item, and a corner to resize one.
  function drawSelection() {
    overlay.replaceChildren();
    const k = 1 / view.zoom;
    for (const it of items().filter((i) => selected.has(String(i.id)))) {
      const b = box(it);
      overlay.append(s("rect", { x: b.x - 4 * k, y: b.y - 4 * k, width: b.w + 8 * k, height: b.h + 8 * k, fill: "none", stroke: "var(--color-primary)", "stroke-width": 1.5 * k, "stroke-dasharray": `${4 * k} ${3 * k}`, "pointer-events": "none" }));
      // An arrow's ends: dragged onto a shape to join it, or off to come loose.
      if (selected.size === 1 && !cfg.readOnly && !it.locked && it.type === "arrow") {
        ends(it).forEach(([x, y], i) => overlay.append(s("circle", { "data-wb-end": i ? "to" : "from", cx: x, cy: y, r: 6 * k, fill: "var(--ui-bg, #fff)", stroke: "var(--color-primary)", "stroke-width": 1.5 * k, style: "cursor: crosshair" })));
      }
      if (overEnd) overlay.append(s("rect", { "data-wb-target": true, x: overEnd.x - 6 * k, y: overEnd.y - 6 * k, width: overEnd.w + 12 * k, height: overEnd.h + 12 * k, rx: 6 * k, fill: "none", stroke: "var(--color-primary)", "stroke-width": 2 * k, "pointer-events": "none" }));
      if (selected.size === 1 && !cfg.readOnly && !it.locked && ["note", "rect", "ellipse", "text", "image", "frame", "pen"].includes(it.type)) {
        overlay.append(s("rect", { "data-wb-handle": it.id, x: b.x + b.w - 2 * k, y: b.y + b.h - 2 * k, width: 10 * k, height: 10 * k, rx: 2 * k, fill: "var(--ui-bg, #fff)", stroke: "var(--color-primary)", "stroke-width": 1.5 * k, style: "cursor: nwse-resize" }));
      }
    }
    if (marquee) overlay.append(s("rect", { x: Math.min(marquee.x0, marquee.x1), y: Math.min(marquee.y0, marquee.y1), width: Math.abs(marquee.x1 - marquee.x0), height: Math.abs(marquee.y1 - marquee.y0), fill: "color-mix(in srgb, var(--color-primary) 10%, transparent)", stroke: "var(--color-primary)", "stroke-width": k }));
    if (sketch) overlay.append(sketch);
  }

  // ---- the toolbar
  function drawBar() {
    const parts = [];
    for (const t of usable()) {
      const [name, key] = TOOLS[t];
      parts.push(h("button", { type: "button", "data-wb-tool": t, "aria-pressed": tool === t ? "true" : "false", "aria-label": `${L(name)} (${key})`, title: `${L(name)} (${key})`, onclick: () => pickTool(t) }, icon(t)));
    }
    if (!cfg.readOnly) {
      parts.push(h("span", { "data-wb-sep": true }));
      for (const c of cfg.colors) {
        const sw = h("span", { "data-wb-swatch": true });
        sw.style.setProperty("background", c);
        parts.push(h("button", { type: "button", "data-wb-color": c, "aria-pressed": color === c ? "true" : "false", "aria-label": L("Colour {c}", { c }), title: c, onclick: () => pickColor(c) }, sw));
      }
      // How arrows go: the selected ones', or new ones' with the Arrow tool.
      // Labels: "Straight", "Elbow", "Curve"
      const arrows = items().filter((i) => selected.has(String(i.id)) && i.type === "arrow");
      if (arrows.length || tool === "arrow") {
        parts.push(h("span", { "data-wb-sep": true }));
        const now = arrows.length ? arrows.every((i) => (i.route ?? "straight") === (arrows[0].route ?? "straight")) && (arrows[0].route ?? "straight") : routeNow;
        for (const [r, name] of [["straight", "Straight"], ["elbow", "Elbow"], ["curve", "Curve"]])
          parts.push(h("button", { type: "button", "data-wb-route": r, "aria-pressed": now === r ? "true" : "false", "aria-label": L(name), title: L(name), onclick: () => pickRoute(r) }, icon(r)));
      }
      parts.push(h("span", { "data-wb-sep": true }));
      parts.push(h("button", { type: "button", "aria-label": L("Undo"), title: L("Undo (⌘Z)"), disabled: past.length ? null : true, onclick: undo }, icon("undo")));
      parts.push(h("button", { type: "button", "aria-label": L("Redo"), title: L("Redo (⇧⌘Z)"), disabled: future.length ? null : true, onclick: redo }, icon("redo")));
      parts.push(h("button", { type: "button", "data-wb-delete": true, "aria-label": L("Delete"), title: L("Delete"), disabled: selected.size ? null : true, onclick: removeSelected }, icon("trash")));
      // Labels: "Bring to front", "Send to back", "Lock", "Unlock", "Group", "Ungroup", "Add a picture"
      const any = !!selected.size, locked = any && items().filter((i) => selected.has(String(i.id))).every((i) => i.locked);
      parts.push(h("button", { type: "button", "data-wb-front": true, "aria-label": L("Bring to front"), title: `${L("Bring to front")} (⌘])`, disabled: any ? null : true, onclick: () => layer(true) }, icon("front")));
      parts.push(h("button", { type: "button", "data-wb-back": true, "aria-label": L("Send to back"), title: `${L("Send to back")} (⌘[)`, disabled: any ? null : true, onclick: () => layer(false) }, icon("back")));
      parts.push(h("button", { type: "button", "data-wb-lock": true, "aria-pressed": locked ? "true" : "false", "aria-label": locked ? L("Unlock") : L("Lock"), title: `${locked ? L("Unlock") : L("Lock")} (⇧⌘L)`, disabled: any ? null : true, onclick: lock }, icon("lock")));
      parts.push(h("button", { type: "button", "data-wb-picture": true, "aria-label": L("Add a picture"), title: L("Add a picture"), onclick: () => picker.click() }, icon("image")));
    }
    parts.push(h("span", { "data-wb-sep": true }));
    parts.push(h("button", { type: "button", "aria-label": L("Zoom out"), title: L("Zoom out"), onclick: () => zoomBy(1 / 1.25) }, icon("minus")));
    parts.push(h("span", { "data-wb-zoom": true, "aria-live": "off" }, `${Math.round(view.zoom * 100)}%`));
    parts.push(h("button", { type: "button", "aria-label": L("Zoom in"), title: L("Zoom in"), onclick: () => zoomBy(1.25) }, icon("plus")));
    parts.push(h("button", { type: "button", "aria-label": L("Fit everything"), title: L("Fit everything"), onclick: fit }, icon("fit")));
    parts.push(h("button", { type: "button", "aria-label": L("Export as SVG"), title: L("Export as SVG"), onclick: () => exportSvg() }, icon("download")));
    // Labels: "Export as PNG"
    parts.push(h("button", { type: "button", "data-wb-png": true, "aria-label": L("Export as PNG"), title: L("Export as PNG"), onclick: () => exportSvg("png") }, "PNG"));
    const had = bar.contains(document.activeElement) ? document.activeElement.getAttribute("aria-label") : null;
    bar.replaceChildren(...parts);
    if (had) [...bar.querySelectorAll("button")].find((b) => b.getAttribute("aria-label") === had)?.focus();
  }
  // Read only, only looking: select and hand.
  const usable = () => (cfg.readOnly ? cfg.tools.filter((t) => t === "select" || t === "hand") : cfg.tools);
  function pickTool(t) {
    if (!usable().includes(t)) return;
    tool = t;
    el.setAttribute("data-tool", t);
    drawBar();
    say(L(TOOLS[t][0]));
  }
  // Labels: "Arrows {route}"
  function pickRoute(r) {
    routeNow = r;
    const ids = items().filter((i) => selected.has(String(i.id)) && i.type === "arrow" && !i.locked);
    if (ids.length) {
      const on = new Set(ids.map((i) => String(i.id)));
      commit(items().map((i) => (on.has(String(i.id)) ? (r === "straight" ? (({ route: _, ...rest }) => rest)(i) : { ...i, route: r }) : i)), L("Arrows {route}", { route: L(r === "elbow" ? "Elbow" : r === "curve" ? "Curve" : "Straight") }));
    } else drawBar();
  }
  function pickColor(c) {
    color = c;
    // A colour picked with items selected colours them.
    if (selected.size) commit(items().map((i) => (selected.has(String(i.id)) ? { ...i, color: i.type === "note" ? i.color : c } : i)));
    drawBar();
  }

  // ---- the view
  function zoomBy(f, sx, sy) {
    const r = stage.getBoundingClientRect();
    const cx = sx ?? r.width / 2, cy = sy ?? r.height / 2;
    const before = toBoard(cx, cy), zoom = clamp(view.zoom * f, 0.1, 8);
    setView({ zoom, x: before.x - cx / zoom, y: before.y - cy / zoom });
  }
  function fit() {
    const list = items();
    const r = stage.getBoundingClientRect();
    if (!list.length) return setView({ x: 0, y: 0, zoom: 1 });
    const bs = list.map(box);
    const x0 = Math.min(...bs.map((b) => b.x)), y0 = Math.min(...bs.map((b) => b.y));
    const x1 = Math.max(...bs.map((b) => b.x + b.w)), y1 = Math.max(...bs.map((b) => b.y + b.h));
    const pad = 40, zoom = clamp(Math.min((r.width - 2 * pad) / Math.max(1, x1 - x0), (r.height - 2 * pad) / Math.max(1, y1 - y0)), 0.1, 2);
    setView({ zoom, x: x0 - (r.width / zoom - (x1 - x0)) / 2, y: y0 - (r.height / zoom - (y1 - y0)) / 2 });
  }
  stage.addEventListener("wheel", (e) => {
    e.preventDefault();
    const { sx, sy } = local(e);
    if (e.ctrlKey || e.metaKey) zoomBy(Math.exp(-e.deltaY / 300), sx, sy);
    else setView({ ...view, x: view.x + e.deltaX / view.zoom, y: view.y + e.deltaY / view.zoom });
  }, { passive: false });

  // ---- the pointer: one at a time does the tool's work; two pan and zoom
  const pointers = new Map();
  let action = null, marquee = null, sketch = null, space = false, pinch = null;
  const hitItem = (target) => target.closest?.("[data-wb-item]")?.getAttribute("data-wb-item") ?? null;
  stage.addEventListener("pointerdown", (e) => {
    if (editing) finishEdit();
    if (joining) stopJoin();
    stage.focus({ preventScroll: true });
    pointers.set(e.pointerId, local(e));
    try {
      stage.setPointerCapture(e.pointerId);
    } catch {}
    if (pointers.size === 2) {
      // A second finger: whatever the first began gives way to moving the board.
      action = null;
      sketch = null;
      const [a, b] = [...pointers.values()];
      pinch = { d: Math.hypot(a.sx - b.sx, a.sy - b.sy), mid: { sx: (a.sx + b.sx) / 2, sy: (a.sy + b.sy) / 2 }, view: { ...view } };
      return paint();
    }
    const { sx, sy } = local(e), p = toBoard(sx, sy);
    if (e.button === 1 || tool === "hand" || space) {
      stage.setAttribute("data-panning", "on");
      action = { kind: "pan", sx, sy, view: { ...view } };
      return;
    }
    if (e.button !== 0) return;
    if (cfg.readOnly) return;
    const endOf = e.target.closest?.("[data-wb-end]")?.getAttribute("data-wb-end");
    if (endOf && selected.size === 1) {
      action = { kind: "end", id: [...selected][0], which: endOf, before: items(), moved: false };
      return;
    }
    const handle = e.target.closest?.("[data-wb-handle]")?.getAttribute("data-wb-handle");
    if (handle) {
      const it = items().find((i) => String(i.id) === handle);
      action = { kind: "resize", id: handle, start: p, box: box(it), before: items() };
      return;
    }
    if (tool === "select") {
      const id = hitItem(e.target);
      if (id) {
        // A grouped item comes with its group.
        const mates = withGroups([id]);
        if (e.shiftKey) selected.has(id) ? mates.forEach((m) => selected.delete(m)) : mates.forEach((m) => selected.add(m));
        else if (!selected.has(id)) selected = mates;
        // What moves: the selection, and what's inside any frame in it; nothing locked.
        const carry = new Set(selected);
        for (const i of items()) if (i.type === "frame" && selected.has(String(i.id))) inside(i).forEach((x) => carry.add(x));
        action = { kind: "move", start: p, moved: false, before: items(), carry, stuck: lockedIn(carry) };
        announceSelection();
        drawBar();
        drawSelection();
      } else {
        if (!e.shiftKey) selected = new Set();
        marquee = { x0: p.x, y0: p.y, x1: p.x, y1: p.y, add: e.shiftKey ? new Set(selected) : new Set() };
        action = { kind: "marquee" };
        drawBar();
        drawSelection();
      }
      return;
    }
    if (tool === "pen") {
      action = { kind: "pen", points: [[p.x, p.y]] };
      sketch = s("path", { fill: "none", stroke: color, "stroke-width": 3, "stroke-linecap": "round", "stroke-linejoin": "round" });
      return drawSelection();
    }
    action = { kind: "shape", type: tool, start: p, end: p };
    sketch = s("g");
    drawSelection();
  });
  stage.addEventListener("pointermove", (e) => {
    if (!pointers.has(e.pointerId)) return;
    pointers.set(e.pointerId, local(e));
    if (pinch && pointers.size >= 2) {
      const [a, b] = [...pointers.values()];
      const d = Math.hypot(a.sx - b.sx, a.sy - b.sy), mid = { sx: (a.sx + b.sx) / 2, sy: (a.sy + b.sy) / 2 };
      const zoom = clamp(pinch.view.zoom * (d / Math.max(1, pinch.d)), 0.1, 8);
      const at = { x: pinch.mid.sx / pinch.view.zoom + pinch.view.x, y: pinch.mid.sy / pinch.view.zoom + pinch.view.y };
      return setView({ zoom, x: at.x - mid.sx / zoom, y: at.y - mid.sy / zoom });
    }
    if (!action) return;
    const { sx, sy } = local(e), p = toBoard(sx, sy);
    if (action.kind === "pan") return setView({ ...action.view, x: action.view.x - (sx - action.sx) / view.zoom, y: action.view.y - (sy - action.sy) / view.zoom });
    if (action.kind === "move") {
      const dx = p.x - action.start.x, dy = p.y - action.start.y;
      if (action.stuck) return;
      if (!action.moved && Math.hypot(dx, dy) * view.zoom < 3) return;
      action.moved = true;
      const moving = action.carry;
      // A joined arrow moved on its own comes loose, where it was; with its shapes it follows them.
      api.set(cfg.bind, action.before.map((i) => {
        if (!moving.has(String(i.id))) return i;
        if (i.type === "arrow" && (i.from != null || i.to != null)) {
          const keep = (id) => id != null && moving.has(String(id));
          if (keep(i.from) || keep(i.to)) return i;
          const [[x1, y1], [x2, y2]] = ends(i, action.before), { from, to, fromAt, toAt, ...rest } = i;
          return { ...rest, x: 0, y: 0, points: [[x1 + dx, y1 + dy], [x2 + dx, y2 + dy]] };
        }
        return { ...i, x: (i.x ?? 0) + dx, y: (i.y ?? 0) + dy };
      }));
      return draw();
    }
    if (action.kind === "end") {
      // The end follows the pointer; over a shape (not the one the other end is on), it joins it.
      const it = action.before.find((i) => String(i.id) === action.id);
      if (!it) return;
      action.moved = true;
      const other = action.which === "from" ? it.to : it.from;
      const over = shapeAt(p, action.before);
      const target = over && String(over.id) !== String(other) ? over : null;
      const [a, b] = ends(it, action.before), { [action.which]: _, [`${action.which}At`]: __, ...rest } = it;
      const here = [p.x, p.y], pts = action.which === "from" ? [here, b] : [a, here];
      const next = { ...rest, x: 0, y: 0, points: pts.map(([x, y]) => [Math.round(x * 10) / 10, Math.round(y * 10) / 10]) };
      if (target) {
        next[action.which] = target.id;
        const at = anchor(target, p);
        if (at) next[`${action.which}At`] = at;
      }
      overEnd = target;
      api.set(cfg.bind, action.before.map((i) => (String(i.id) === action.id ? next : i)));
      return draw();
    }
    if (action.kind === "resize") {
      const w = Math.max(20, action.box.w + (p.x - action.start.x)), hh = Math.max(20, action.box.h + (p.y - action.start.y));
      api.set(cfg.bind, action.before.map((i) => {
        if (String(i.id) !== action.id) return i;
        // A drawing: its points stretched to the new size.
        if (i.type === "pen") {
          const b = action.box, kx = w / Math.max(1, b.w), ky = hh / Math.max(1, b.h), ox = b.x - (i.x ?? 0), oy = b.y - (i.y ?? 0);
          return { ...i, points: (i.points ?? []).map(([px, py]) => [Math.round((ox + (px - ox) * kx) * 10) / 10, Math.round((oy + (py - oy) * ky) * 10) / 10]) };
        }
        return { ...i, w, h: hh };
      }));
      return draw();
    }
    if (action.kind === "marquee") {
      marquee.x1 = p.x;
      marquee.y1 = p.y;
      const [x0, x1] = [Math.min(marquee.x0, p.x), Math.max(marquee.x0, p.x)], [y0, y1] = [Math.min(marquee.y0, p.y), Math.max(marquee.y0, p.y)];
      selected = withGroups([...marquee.add, ...items().filter((i) => {
        const b = box(i);
        return b.x >= x0 && b.y >= y0 && b.x + b.w <= x1 && b.y + b.h <= y1;
      }).map((i) => String(i.id))]);
      return drawSelection();
    }
    if (action.kind === "pen") {
      const last = action.points[action.points.length - 1];
      if (Math.hypot(p.x - last[0], p.y - last[1]) * view.zoom >= 2) action.points.push([p.x, p.y]);
      sketch.setAttribute("d", smooth(action.points));
      return drawSelection();
    }
    if (action.kind === "shape") {
      action.end = p;
      const it = build(action, true);
      sketch = it ? shape(it) : null;
      if (sketch) sketch.setAttribute("opacity", "0.7");
      drawSelection();
    }
  });
  // An item from a drag (or a click: the type's usual size), or null.
  function build(a, preview) {
    const { start: p0, end: p1, type } = a;
    const dragged = Math.hypot(p1.x - p0.x, p1.y - p0.y) * view.zoom > 6;
    const id = preview ? "sketch" : newId();
    if (type === "arrow") {
      const way = routeNow === "straight" ? {} : { route: routeNow };
      if (!dragged) return preview ? null : { id, type, x: 0, y: 0, points: [[p0.x, p0.y], [p0.x + 120, p0.y]], color, ...way };
      // Started or ended on a shape, that end is joined to it (not both to one).
      const from = shapeAt(p0), to = shapeAt(p1);
      const it = { id, type, x: 0, y: 0, points: [[p0.x, p0.y], [p1.x, p1.y]], color, ...way };
      if (from) it.from = from.id;
      if (to && String(to.id) !== String(from?.id)) it.to = to.id;
      // Let go near an edge, an end is pinned there.
      const fa = from && anchor(from, p0), ta = it.to != null && anchor(to, p1);
      if (fa) it.fromAt = fa;
      if (ta) it.toAt = ta;
      return it;
    }
    const size = { note: [180, 140], rect: [140, 90], ellipse: [120, 120], text: [220, 40], frame: [480, 320] }[type];
    const x = dragged ? Math.min(p0.x, p1.x) : p0.x, y = dragged ? Math.min(p0.y, p1.y) : p0.y;
    const w = dragged ? Math.max(20, Math.abs(p1.x - p0.x)) : size[0], hh = dragged ? Math.max(20, Math.abs(p1.y - p0.y)) : size[1];
    if (!dragged && preview) return null;
    const it = { id, type, x, y, w, h: hh };
    if (type === "note") it.color = NOTE_COLORS[items().filter((i) => i.type === "note").length % NOTE_COLORS.length];
    else it.color = color;
    if (type === "note" || type === "text") it.text = "";
    if (type === "frame") it.text = L("Frame {n}", { n: items().filter((i) => i.type === "frame").length + 1 });
    return it;
  }
  function end(e) {
    pointers.delete(e.pointerId);
    if (pinch) {
      if (pointers.size < 2) pinch = null;
      return;
    }
    stage.toggleAttribute("data-panning", space);
    const a = action;
    action = null;
    if (!a) return;
    if (a.kind === "move" && a.moved) {
      past.push(a.before);
      future = [];
      api.emit("change", { value: items() });
      say(L(["{n} item moved", "{n} items moved"], { n: selected.size }));
      drawBar();
    } else if (a.kind === "end") {
      overEnd = null;
      if (!a.moved) return drawSelection();
      past.push(a.before);
      future = [];
      api.emit("change", { value: items() });
      const it = items().find((i) => String(i.id) === a.id), to = it?.[a.which] != null ? items().find((i) => String(i.id) === String(it[a.which])) : null;
      // Labels: "Arrow joined to {name}", "Arrow end let go"
      say(to ? L("Arrow joined to {name}", { name: to.text || L(KIND[to.type]) }) : L("Arrow end let go"));
      drawSelection();
      drawBar();
    } else if (a.kind === "resize") {
      past.push(a.before);
      future = [];
      api.emit("change", { value: items() });
      drawBar();
    } else if (a.kind === "marquee") {
      marquee = null;
      drawSelection();
      drawBar();
      announceSelection();
    } else if (a.kind === "pen") {
      sketch = null;
      if (a.points.length) {
        const x = Math.min(...a.points.map((p) => p[0])), y = Math.min(...a.points.map((p) => p[1]));
        const it = { id: newId(), type: "pen", x, y, points: a.points.map(([px, py]) => [Math.round((px - x) * 10) / 10, Math.round((py - y) * 10) / 10]), color };
        commit([...items(), it], L("Drawing added"));
      } else drawSelection();
    } else if (a.kind === "shape") {
      sketch = null;
      const it = build(a, false);
      if (!it) return drawSelection();
      commit([...items(), it], L("{kind} added", { kind: L(KIND[it.type]) }));
      selected = new Set([String(it.id)]);
      // Notes and text are written in straight away; the tool goes back to Select.
      pickTool("select");
      drawSelection();
      drawBar();
      if (it.type === "note" || it.type === "text" || it.type === "frame") edit(String(it.id));
    }
  }
  stage.addEventListener("pointerup", end);
  stage.addEventListener("pointercancel", end);
  stage.addEventListener("dblclick", (e) => {
    const id = hitItem(e.target);
    const it = id && items().find((i) => String(i.id) === id);
    if (it && (it.type === "note" || it.type === "text" || it.type === "frame") && !cfg.readOnly && !it.locked) edit(id);
  });

  // ---- writing in a note or text: a textarea over it, the board's size
  let editing = null, editor = null;
  function placeEditor() {
    const it = items().find((i) => String(i.id) === editing);
    if (!it || !editor) return;
    const z = view.zoom, frame = it.type === "frame";
    Object.assign(editor.style, {
      left: `${(it.x - view.x) * z}px`, top: `${(it.y - view.y - (frame ? 28 : 0)) * z}px`, width: `${frame ? Math.min(it.w, 320) : it.w}px`, height: `${frame ? 24 : it.h}px`, transform: `scale(${z})`,
      padding: it.type === "note" ? "8px 10px" : "0", font: it.type === "note" ? "15px/1.35 var(--font-body, system-ui, sans-serif)" : "18px/1.3 var(--font-body, system-ui, sans-serif)",
      background: it.type === "note" ? (it.color ?? NOTE_COLORS[0]) : "transparent", color: it.type === "note" ? "#1f1f1f" : (it.color ?? "inherit"),
    });
  }
  function edit(id) {
    finishEdit();
    editing = id;
    const it = items().find((i) => String(i.id) === id);
    editor = h("textarea", { "data-wb-edit": true, "aria-label": L("{kind} text", { kind: L(KIND[it.type]) }), spellcheck: "true" });
    editor.value = it.text ?? "";
    stage.append(editor);
    placeEditor();
    editor.focus();
    editor.select();
    editor.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Escape" || (e.key === "Enter" && (e.metaKey || e.ctrlKey))) {
        e.preventDefault();
        finishEdit();
        stage.focus();
      }
    });
    editor.addEventListener("blur", () => finishEdit());
  }
  function finishEdit() {
    if (!editing || !editor) return;
    const id = editing, text = editor.value, it = items().find((i) => String(i.id) === id);
    editing = null;
    const ed = editor;
    editor = null;
    ed.remove();
    if (it && text !== (it.text ?? "")) commit(items().map((i) => (String(i.id) === id ? { ...i, text } : i)), L("Text changed"));
  }

  // ---- joining an arrow's end from the keys: Enter on an arrow (Shift: its tail), then
  // Tab or the arrows go through the shapes nearest first, Enter joins, Delete lets go,
  // Escape stops.
  let joining = null;
  // Labels: "Joining the arrow's {end}: Tab picks a shape, Enter joins it, Delete lets it go, Escape stops", "head", "tail", "Nothing to join", "Stopped"
  function startJoin(id, which) {
    const it = items().find((i) => String(i.id) === id);
    if (!it || it.type !== "arrow" || it.locked || cfg.readOnly) return;
    const [a, b] = ends(it), at = which === "from" ? a : b, other = which === "from" ? it.to : it.from;
    const near = (sh) => Math.hypot(sh.x + sh.w / 2 - at[0], sh.y + sh.h / 2 - at[1]);
    const shapes = items().filter((i) => JOINS.has(i.type) && String(i.id) !== String(other)).sort((x, y) => near(x) - near(y));
    joining = { id, which, shapes, n: Math.max(-1, shapes.findIndex((sh) => String(sh.id) === String(it[which]))) };
    overEnd = joining.shapes[joining.n] ?? null;
    drawSelection();
    say(L("Joining the arrow's {end}: Tab picks a shape, Enter joins it, Delete lets it go, Escape stops", { end: L(which === "from" ? "tail" : "head") }));
  }
  function stopJoin() {
    joining = null;
    overEnd = null;
    drawSelection();
  }
  // The end joined to `target` (where the line meets it), or let go where it is.
  function setEnd(id, which, target) {
    const it = items().find((i) => String(i.id) === id);
    if (!it) return;
    const [a, b] = ends(it), { [which]: _, [`${which}At`]: __, ...rest } = it;
    const next = { ...rest, x: 0, y: 0, points: [a, b].map(([x, y]) => [Math.round(x * 10) / 10, Math.round(y * 10) / 10]) };
    if (target) next[which] = target.id;
    commit(items().map((i) => (String(i.id) === id ? next : i)), target ? L("Arrow joined to {name}", { name: target.text || L(KIND[target.type]) }) : L("Arrow end let go"));
  }
  function joinKey(e) {
    const j = joining, step = { Tab: e.shiftKey ? -1 : 1, ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key];
    e.preventDefault();
    if (step) {
      if (!j.shapes.length) return say(L("Nothing to join"));
      j.n = j.n < 0 ? (step > 0 ? 0 : j.shapes.length - 1) : (j.n + step + j.shapes.length) % j.shapes.length;
      overEnd = j.shapes[j.n];
      drawSelection();
      return say(L("{name}, {n} of {total}", { name: named(overEnd), n: j.n + 1, total: j.shapes.length }));
    }
    if (e.key === "Enter") {
      const target = j.shapes[j.n];
      stopJoin();
      return target ? setEnd(j.id, j.which, target) : undefined;
    }
    if (e.key === "Delete" || e.key === "Backspace") return stopJoin(), setEnd(j.id, j.which, null);
    if (e.key === "Escape") return stopJoin(), say(L("Stopped"));
  }

  // ---- the keys
  function announceSelection() {
    const list = items(), picked = list.filter((i) => selected.has(String(i.id)));
    if (picked.length === 1) say(L("{name}, {n} of {total}", { name: named(picked[0]), n: list.indexOf(picked[0]) + 1, total: list.length }));
    else if (picked.length) say(L("{n} selected", { n: picked.length }));
  }
  function removeSelected() {
    if (!selected.size || cfg.readOnly) return;
    const gone = items().filter((i) => selected.has(String(i.id)) && !i.locked), n = gone.length;
    // Labels: "Locked: unlock it to delete it"
    if (!n) return say(L("Locked: unlock it to delete it"));
    const next = items().filter((i) => !gone.includes(i));
    selected = new Set();
    commit(next, L(["{n} item deleted", "{n} items deleted"], { n }));
  }
  // To the front (the end of the list, drawn last) or the back, keeping their own order.
  function layer(front) {
    if (!selected.size || cfg.readOnly) return;
    const list = items(), mine = list.filter((i) => selected.has(String(i.id))), rest = list.filter((i) => !selected.has(String(i.id)));
    // Labels: "Brought to the front", "Sent to the back"
    commit(front ? [...rest, ...mine] : [...mine, ...rest], front ? L("Brought to the front") : L("Sent to the back"));
  }
  function lock() {
    if (!selected.size || cfg.readOnly) return;
    const all = items().filter((i) => selected.has(String(i.id))).every((i) => i.locked);
    // Labels: "Locked", "Unlocked"
    commit(items().map((i) => (selected.has(String(i.id)) ? (all ? (({ locked, ...r }) => r)(i) : { ...i, locked: true }) : i)), all ? L("Unlocked") : L("Locked"));
  }
  function group(on) {
    if (cfg.readOnly || (on ? selected.size < 2 : !selected.size)) return;
    const g = newId();
    // Labels: "{n} items grouped", "Ungrouped"
    commit(items().map((i) => (!selected.has(String(i.id)) ? i : on ? { ...i, group: g } : (({ group, ...r }) => r)(i))), on ? L("{n} items grouped", { n: selected.size }) : L("Ungrouped"));
  }
  // Copied as JSON, marked as the board's own, so another board (or this one) takes them back.
  const CLIP = "irender-whiteboard";
  stage.addEventListener("copy", (e) => {
    if (!selected.size || editing) return;
    e.preventDefault();
    const list = items().filter((i) => selected.has(String(i.id)));
    e.clipboardData.setData("text/plain", JSON.stringify({ [CLIP]: list }));
    // Labels: "{n} copied"
    say(L("{n} copied", { n: list.length }));
  });
  stage.addEventListener("cut", (e) => {
    if (!selected.size || editing || cfg.readOnly) return;
    e.preventDefault();
    e.clipboardData.setData("text/plain", JSON.stringify({ [CLIP]: items().filter((i) => selected.has(String(i.id))) }));
    removeSelected();
  });
  stage.addEventListener("paste", (e) => {
    if (editing || cfg.readOnly) return;
    const files = [...(e.clipboardData?.files ?? [])].filter((f) => f.type.startsWith("image/"));
    if (files.length) return e.preventDefault(), addPictures(files);
    let got = null;
    try {
      got = JSON.parse(e.clipboardData?.getData("text/plain") ?? "")?.[CLIP];
    } catch { /* not ours */ }
    if (!Array.isArray(got) || !got.length) return;
    e.preventDefault();
    pasteItems(got);
  });
  // Items from a copy, new ids for all (joins and groups follow), a little down and right.
  function pasteItems(list) {
    const ids = new Map(list.filter(isObj).map((i) => [String(i.id), newId()])), groups = new Map();
    const fresh = list.filter(isObj).map((i) => {
      const n = { ...structuredClone(i), id: ids.get(String(i.id)), x: (i.x ?? 0) + 24, y: (i.y ?? 0) + 24 };
      if (n.from != null) ids.has(String(n.from)) ? (n.from = ids.get(String(n.from))) : (delete n.from, delete n.fromAt);
      if (n.to != null) ids.has(String(n.to)) ? (n.to = ids.get(String(n.to))) : (delete n.to, delete n.toAt);
      if (n.group != null) n.group = groups.get(n.group) ?? (groups.set(n.group, newId()), groups.get(n.group));
      if (n.type === "image" && !safeSrc(n.src)) return null;
      return n;
    }).filter(Boolean);
    selected = new Set(fresh.map((i) => String(i.id)));
    // Labels: "{n} pasted"
    commit([...items(), ...fresh], L("{n} pasted", { n: fresh.length }));
  }
  // Pictures from files (pasted, dropped, or picked), each at most 1600 px wide or tall, in
  // the middle of the view (or where they're dropped).
  const picker = h("input", { type: "file", accept: "image/*", multiple: true, hidden: true });
  el.append(picker);
  picker.addEventListener("change", () => {
    addPictures([...picker.files]);
    picker.value = "";
  });
  function addPictures(files, at) {
    const r = stage.getBoundingClientRect(), c = at ?? toBoard(r.width / 2, r.height / 2);
    Promise.all(files.map((f) => new Promise((ok) => {
      const fr = new FileReader();
      fr.onload = () => {
        const img = new Image();
        img.onload = () => ok({ src: String(fr.result), w: img.naturalWidth || 320, h: img.naturalHeight || 240 });
        img.onerror = () => ok(null);
        img.src = String(fr.result);
      };
      fr.onerror = () => ok(null);
      fr.readAsDataURL(f);
    }))).then((got) => {
      const list = got.filter(Boolean).map((g, n) => {
        const k = Math.min(1, 480 / Math.max(g.w, g.h));
        return { id: newId(), type: "image", src: g.src, x: c.x - (g.w * k) / 2 + n * 24, y: c.y - (g.h * k) / 2 + n * 24, w: Math.round(g.w * k), h: Math.round(g.h * k) };
      });
      if (!list.length) return;
      selected = new Set(list.map((i) => i.id));
      // Labels: "{n} pictures added"
      commit([...items(), ...list], L("{n} pictures added", { n: list.length }));
    });
  }
  stage.addEventListener("dragover", (e) => {
    if (!cfg.readOnly && [...(e.dataTransfer?.types ?? [])].includes("Files")) e.preventDefault();
  });
  stage.addEventListener("drop", (e) => {
    const files = [...(e.dataTransfer?.files ?? [])].filter((f) => f.type.startsWith("image/"));
    if (!files.length || cfg.readOnly) return;
    e.preventDefault();
    const { sx, sy } = local(e);
    addPictures(files, toBoard(sx, sy));
  });
  function undo() {
    if (!past.length) return;
    future.push(items());
    api.set(cfg.bind, past.pop());
    say(L("Undone"));
    draw();
  }
  function redo() {
    if (!future.length) return;
    past.push(items());
    api.set(cfg.bind, future.pop());
    say(L("Redone"));
    draw();
  }
  stage.addEventListener("keydown", (e) => {
    if (e.target !== stage) return;
    const mod = e.metaKey || e.ctrlKey, k = e.key.toLowerCase();
    if (joining && !mod) return joinKey(e);
    if (e.key === " ") {
      e.preventDefault();
      space = true;
      stage.setAttribute("data-panning", "");
      return;
    }
    if (mod && k === "z") {
      e.preventDefault();
      return e.shiftKey ? redo() : undo();
    }
    if (mod && k === "y") {
      e.preventDefault();
      return redo();
    }
    if (mod && k === "a") {
      e.preventDefault();
      selected = new Set(items().map((i) => String(i.id)));
      drawSelection();
      drawBar();
      return announceSelection();
    }
    if (mod && k === "d" && selected.size && !cfg.readOnly) {
      e.preventDefault();
      const copies = items().filter((i) => selected.has(String(i.id))).map((i) => ({ ...structuredClone(i), id: newId(), x: (i.x ?? 0) + 20, y: (i.y ?? 0) + 20 }));
      selected = new Set(copies.map((c) => c.id));
      return commit([...items(), ...copies], L(["{n} item duplicated", "{n} items duplicated"], { n: copies.length }));
    }
    if (mod && k === "g") return e.preventDefault(), group(!e.shiftKey);
    if (mod && (e.key === "]" || e.key === "[")) return e.preventDefault(), layer(e.key === "]");
    if (mod && e.shiftKey && k === "l") return e.preventDefault(), lock();
    if ((e.key === "Delete" || e.key === "Backspace") && selected.size) {
      e.preventDefault();
      return removeSelected();
    }
    if (e.key === "Escape") {
      if (selected.size) {
        e.preventDefault();
        selected = new Set();
        drawSelection();
        drawBar();
      }
      return;
    }
    if (e.key === "Enter" && selected.size === 1) {
      const id = [...selected][0], it = items().find((i) => String(i.id) === id);
      if (it && (it.type === "note" || it.type === "text") && !cfg.readOnly) {
        e.preventDefault();
        return edit(id);
      }
      if (it?.type === "arrow" && !cfg.readOnly) return e.preventDefault(), startJoin(id, e.shiftKey ? "from" : "to");
    }
    // Tab goes along the items while one's selected (Escape first lets Tab leave).
    if (e.key === "Tab" && selected.size) {
      const list = items();
      if (!list.length) return;
      e.preventDefault();
      const at = list.findIndex((i) => selected.has(String(i.id)));
      const next = list[(at + (e.shiftKey ? -1 : 1) + list.length) % list.length];
      selected = new Set([String(next.id)]);
      drawSelection();
      drawBar();
      return announceSelection();
    }
    const arrows = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (arrows) {
      e.preventDefault();
      const n = e.shiftKey ? 10 : 1;
      if (selected.size && !cfg.readOnly) {
        // Labels: "Locked: unlock it to move it"
        if (lockedIn(selected)) return say(L("Locked: unlock it to move it"));
        commit(items().map((i) => (selected.has(String(i.id)) ? { ...i, x: (i.x ?? 0) + arrows[0] * n, y: (i.y ?? 0) + arrows[1] * n } : i)));
      }
      else setView({ ...view, x: view.x + (arrows[0] * n * 20) / view.zoom, y: view.y + (arrows[1] * n * 20) / view.zoom });
      return;
    }
    if (mod || e.altKey) return;
    if (k === "+" || k === "=") return zoomBy(1.25);
    if (k === "-") return zoomBy(1 / 1.25);
    if (k === "0") return fit();
    const t = Object.entries(TOOLS).find(([, [, key]]) => key.toLowerCase() === k)?.[0];
    if (t && usable().includes(t)) {
      e.preventDefault();
      pickTool(t);
      // N and T at the keyboard add the item in the middle of the view, to write in.
      if ((t === "note" || t === "text") && !cfg.readOnly) {
        const r = stage.getBoundingClientRect(), c = toBoard(r.width / 2 - 90, r.height / 2 - 70);
        const it = build({ type: t, start: c, end: c }, false);
        commit([...items(), it], L("{kind} added", { kind: L(KIND[t]) }));
        selected = new Set([String(it.id)]);
        pickTool("select");
        drawSelection();
        edit(String(it.id));
      }
    }
  });
  stage.addEventListener("keyup", (e) => {
    if (e.key === " ") {
      space = false;
      stage.removeAttribute("data-panning");
    }
  });
  stage.addEventListener("focus", () => {
    if (!items().length) say(L("Empty whiteboard"));
  });

  // ---- export: the board as an SVG file
  // As SVG, or (`png`) that drawn at twice its size on a canvas, as a PNG.
  function exportSvg(as) {
    const list = items();
    if (!list.length) return say(L("Nothing to export"));
    const bs = list.map(box), pad = 20;
    const x0 = Math.min(...bs.map((b) => b.x)) - pad, y0 = Math.min(...bs.map((b) => b.y)) - pad;
    const w = Math.max(...bs.map((b) => b.x + b.w)) - x0 + pad, hh = Math.max(...bs.map((b) => b.y + b.h)) - y0 + pad;
    const out = s("svg", { xmlns: NS, viewBox: `${x0} ${y0} ${w} ${hh}`, width: Math.round(w), height: Math.round(hh) });
    out.append(s("rect", { x: x0, y: y0, width: w, height: hh, fill: "#ffffff" }));
    // Notes and text as SVG text (an image viewer may not draw HTML inside SVG).
    for (const it of list) {
      if (it.type === "note" || it.type === "text") {
        const g = s("g");
        if (it.type === "note") g.append(s("rect", { x: it.x, y: it.y, width: it.w, height: it.h, rx: 4, fill: it.color ?? NOTE_COLORS[0] }));
        const size = it.type === "note" ? 15 : 18;
        String(it.text ?? "").split("\n").forEach((line, i) => {
          const t = s("text", { x: it.x + (it.type === "note" ? 12 : 0), y: it.y + (it.type === "note" ? 10 : 0) + size * 1.3 * (i + 1) - 4, "font-size": size, "font-family": "system-ui, sans-serif", fill: it.type === "note" ? "#1f1f1f" : (it.color ?? "#1f2937") });
          t.textContent = line;
          g.append(t);
        });
        out.append(g);
      } else out.append(shape(it));
    }
    const text = new XMLSerializer().serializeToString(out);
    const save = (blob, name) => {
      const a = h("a", { href: URL.createObjectURL(blob), download: name });
      document.body.append(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(a.href), 1000);
      api.emit("export", { format: as === "png" ? "png" : "svg", size: blob.size });
      say(L("Exported"));
    };
    if (as !== "png") return save(new Blob([text], { type: "image/svg+xml" }), "whiteboard.svg");
    const img = new Image(), k = 2;
    img.onload = () => {
      const c = document.createElement("canvas");
      c.width = Math.round(w * k);
      c.height = Math.round(hh * k);
      c.getContext("2d").drawImage(img, 0, 0, c.width, c.height);
      // Labels: "Couldn't make a PNG: a picture from another site can't be drawn into one"
      try {
        c.toBlob((b) => (b ? save(b, "whiteboard.png") : say(L("Couldn't make a PNG: a picture from another site can't be drawn into one"))), "image/png");
      } catch {
        say(L("Couldn't make a PNG: a picture from another site can't be drawn into one"));
      }
    };
    img.onerror = () => say(L("Couldn't make a PNG: a picture from another site can't be drawn into one"));
    img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(text)}`;
  }

  el.setAttribute("data-tool", tool);
  draw();
  let seen = JSON.stringify(items());
  return {
    update() {
      // Items or the view changed elsewhere (another person's, from a server).
      const now = JSON.stringify(items());
      if (cfg.bindView && isObj(api.state[cfg.bindView])) {
        const v = api.state[cfg.bindView];
        if (v.x !== view.x || v.y !== view.y || v.zoom !== view.zoom) setView({ x: 0, y: 0, zoom: 1, ...v }, false);
      }
      if (now === seen || action || editing) return;
      seen = now;
      draw();
    },
  };
};
