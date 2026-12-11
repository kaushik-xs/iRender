// irender-ui-kit: `ui-stream`. Server-sent events into state: each named event's data
// goes to its key by its rule (replace, append, prepend, upsert, remove, merge). An
// EventSource reconnects by itself after a dropped connection; after a refusal (an
// error status, which closes it) this tries again, waiting longer each time.
(window.__irenderBehaviors ||= {})["ui-stream"] = (el, api) => {
  const K = window.__irenderKit, cfg = api.config;
  const isObj = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
  const rules = new Map(Object.entries(isObj(cfg.events) ? cfg.events : {}).map(([n, r]) => [n, typeof r === "string" ? { into: r } : isObj(r) ? r : {}]));
  let source = null, key = null, status = null, timer = 0, wait = 1000;
  const say = (s) => {
    if (s === status) return;
    status = s;
    if (cfg.bindStatus) api.set(cfg.bindStatus, s);
    api.emit("status", { status: s });
  };
  const pick = (v, path) => (path ? String(path).split(".").reduce((o, k) => (o !== null && typeof o === "object" ? o[k] ?? null : null), v) : v);
  const id = (x, k) => JSON.stringify(x !== null && typeof x === "object" ? x[k] ?? null : x);
  function merge(cur, data, r) {
    const k = r.key || "id", max = Number(r.max) > 0 ? Number(r.max) : 0;
    const items = Array.isArray(data) ? data : [data], list = Array.isArray(cur) ? cur : [];
    const last = (l) => (max && l.length > max ? l.slice(l.length - max) : l);
    switch (r.mode) {
      case "append": return last([...list, ...items]);
      case "prepend": {
        const l = [...items.slice().reverse(), ...list];
        return max ? l.slice(0, max) : l;
      }
      case "upsert": {
        const out = list.slice(), at = new Map(out.map((x, i) => [id(x, k), i]));
        for (const it of items) {
          const i = at.get(id(it, k));
          if (i === undefined) { at.set(id(it, k), out.length); out.push(it); }
          else out[i] = it;
        }
        return last(out);
      }
      case "remove": {
        const gone = new Set(items.map((x) => id(x, k)));
        return list.filter((x) => !gone.has(id(x, k)));
      }
      case "merge": return { ...(isObj(cur) ? cur : {}), ...(isObj(data) ? data : {}) };
      default: return data;
    }
  }
  function receive(name, e) {
    if (!el.isConnected) return stop();
    let data;
    try { data = JSON.parse(e.data); } catch { data = e.data; }
    const r = rules.get(name);
    if (r?.into) api.set(r.into, merge(api.state[r.into] ?? null, pick(data, r.path), r));
    api.emit("message", { event: name, data, id: e.lastEventId || null });
  }
  function stop() {
    clearTimeout(timer);
    source?.close();
    source = null;
  }
  function address() {
    const raw = K.value(api, cfg.url);
    if (raw === null || raw === undefined || raw === "") return null;
    let u;
    try { u = new URL(String(raw), location.href); } catch { return null; }
    if (u.protocol !== "http:" && u.protocol !== "https:") return null;
    const params = K.value(api, cfg.params);
    if (isObj(params)) for (const [k, v] of Object.entries(params)) if (v !== null && v !== undefined && v !== "") u.searchParams.set(k, typeof v === "object" ? JSON.stringify(v) : String(v));
    return u.href;
  }
  function start(url) {
    stop();
    if (!url) return say(null);
    if (K.value(api, cfg.paused) === true) return say("paused");
    say("connecting");
    const s = (source = new EventSource(url, { withCredentials: !!cfg.withCredentials }));
    s.onopen = () => { if (s === source) { wait = 1000; say("live"); } };
    s.onerror = () => {
      if (s !== source) return;
      // Closed: the server refused (or sent something else). Dropped: it's trying again.
      if (s.readyState === EventSource.CLOSED) {
        say("error");
        timer = setTimeout(() => s === source && start(url), wait);
        wait = Math.min(wait * 2, 30000);
      } else say("connecting");
    };
    const names = new Set(["message", ...rules.keys()]);
    for (const n of names) s.addEventListener(n, (e) => s === source && receive(n, e));
  }
  // Back online after a refusal: try now rather than at the end of the wait.
  addEventListener("online", () => { if (el.isConnected && status === "error") start(address()); });
  const update = () => {
    if (!el.isConnected) return stop();
    const url = address(), next = JSON.stringify([url, K.value(api, cfg.paused) === true]);
    if (next === key) return;
    key = next;
    wait = 1000;
    start(url);
  };
  update();
  return { update };
};
