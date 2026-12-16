// irender-ui-kit: the `ui-chat-input` behaviour. Sending appends the user's message to
// the `messages` key, emits `send` (so the document's `on.send` actions run), and with
// an `endpoint` POSTs `{ messages }` and adds the reply: a JSON message, plain text, or
// server-sent events streamed into it chunk by chunk, any of which may carry the reply's
// UI, as `ui` JSON or server-rendered `html`. While a reply streams, the send button stops it,
// and the message has `streaming: true`, so its Markdown shows formatted as it arrives.
//
// `body` and `headers` go with each request; files under `bindFiles` go with the message. A
// reply that failed can be asked for again, as can any reply with a `retry` action.
//
// With `threads` and `thread`, the messages live in the threads (`{ id, title, messages }`)
// and `messages` shows the current one's. Sending with no current thread starts one,
// titled after the message; a reply keeps streaming into its own thread if you switch.
(window.__irenderBehaviors ||= {})["ui-chat-input"] = (el, api) => {
  const { messages, endpoint, bind, waiting, threads, thread } = api.config;
  const input = el.querySelector("[data-input]");
  const button = el.querySelector("[data-send-button]");
  const suggestions = el.querySelector("[data-suggestions]");
  // Interface text in the document's words (its `labels`), by the English.
  const L = (text, vars) => window.__irender.label(text, vars);
  const K = window.__irenderKit;
  let tryAgain = null;
  let req = null; // the reply in flight: { tid, controller, started }

  const id = () => Date.now().toString(36) + Math.random().toString(36).slice(2, 7);
  const array = (v) => (Array.isArray(v) ? v : []);
  const active = () => (threads ? api.state[thread] ?? null : null);
  const all = () => array(api.state[threads]);
  // A thread's messages, and replacing them; without threads, the `messages` key's.
  const read = (tid) => (threads ? array(all().find((t) => t.id === tid)?.messages) : array(api.state[messages]));
  const write = (tid, next) => {
    if (threads) api.set(threads, all().map((t) => (t.id === tid ? { ...t, messages: next } : t)));
    if (!threads || tid === active()) api.set(messages, next);
  };

  const sync = () => {
    const here = !!req && req.tid === active();
    button.toggleAttribute("data-streaming", here);
    button.setAttribute("aria-label", here ? L("Stop") : L("Send"));
    button.disabled = !here && (!!req || input.disabled || input.value.trim() === "");
    // After a reply that failed, a button to ask again.
    const failed = !req && read(active()).at(-1)?.error === true;
    if (failed && !tryAgain) {
      tryAgain = K.button({ "data-try-again": "", click: () => again() }, K.icon("rotate", 14), L("Try again"));
      el.prepend(tryAgain);
    } else if (!failed && tryAgain) {
      tryAgain.remove();
      tryAgain = null;
    }
    if (suggestions) suggestions.hidden = read(active()).length > 0;
    // Waiting for the current thread's reply to start. Set after this update, since a
    // set from inside one would nest another.
    const w = here && !req.started;
    if (waiting && api.state[waiting] !== w) queueMicrotask(() => api.state[waiting] !== w && api.set(waiting, w));
  };

  // The thread `messages` shows; switching threads shows the new one's.
  let shown = active();
  const update = () => {
    if (threads && active() !== shown) {
      shown = active();
      queueMicrotask(() => api.set(messages, read(shown)));
    }
    sync();
  };

  // The reply goes into the message with this id, added with its first change.
  // `change(message)` returns the fields to update.
  const replyInto = (tid, rid) => {
    let added = false;
    const reply = (change) => {
      req.started = true;
      if (added) return write(tid, read(tid).map((m) => (m.id === rid ? { ...m, ...change(m) } : m)));
      added = true;
      write(tid, [...read(tid), { id: rid, role: "assistant", content: "", ...change({ content: "" }) }]);
      sync();
    };
    // A streamed reply is `streaming` until it ends, so its Markdown shows finished.
    reply.done = () => {
      if (added && read(tid).some((m) => m.id === rid && m.streaming))
        write(tid, read(tid).map((m) => (m.id === rid ? (({ streaming, ...rest }) => rest)(m) : m)));
    };
    return reply;
  };
  // A chunk: text, or JSON with `content`, `delta`, `text` or OpenAI's
  // `choices[0].delta.content`, and maybe the reply's UI: `ui` (JSON, for the page to
  // render) or `html` (rendered on the server).
  const chunk = (data, append, reply) => {
    let v;
    try {
      v = JSON.parse(data);
    } catch {
      return append(data);
    }
    if (typeof v === "string") return append(v);
    append(v?.content ?? v?.delta ?? v?.text ?? v?.choices?.[0]?.delta?.content ?? "");
    // A reply's UI may come again as it changes (steps as they're done, say); the reply
    // streams until it ends, words or not.
    if (typeof v?.html === "string") reply(() => ({ html: v.html, streaming: true }));
    if (v?.ui && typeof v.ui === "object") reply(() => ({ ui: v.ui, streaming: true }));
  };

  const headers = () => Object.fromEntries(Object.entries(K.value(api, api.config.headers) ?? {}).filter(([, v]) => v !== null && v !== undefined && v !== "").map(([k, v]) => [k, String(v)]));
  // `history`: the last messages only, and only the fields named of each.
  function history(list) {
    const { last, fields } = api.config.history ?? {};
    const kept = last ? list.slice(-last) : list;
    return Array.isArray(fields) ? kept.map((m) => Object.fromEntries(fields.filter((f) => Object.hasOwn(m, f)).map((f) => [f, m[f]]))) : kept;
  }
  async function ask(tid) {
    req = { tid, controller: new AbortController(), started: false };
    sync();
    const reply = replyInto(tid, id());
    const append = (text) => text && reply((m) => ({ content: (m.content ?? "") + text, streaming: true }));
    try {
      const res = await fetch(endpoint, {
        method: "POST",
        headers: { "content-type": "application/json", accept: "text/event-stream, application/json, text/plain", ...headers() },
        // What the kit keeps for itself (a message that says a reply failed) isn't sent.
        body: JSON.stringify({ ...(K.value(api, api.config.body) ?? {}), messages: history(read(tid).filter((m) => !m.error)) }),
        signal: req.controller.signal,
      });
      if (!res.ok) throw new Error(`${res.status} ${res.statusText}`);
      const type = res.headers.get("content-type") || "";
      if (type.includes("json")) {
        const data = await res.json();
        const message = typeof data === "string" ? { content: data } : data?.message ?? data;
        reply(() => ({ ...message, role: message.role ?? "assistant" }));
      } else {
        const reader = res.body.pipeThrough(new TextDecoderStream()).getReader();
        const events = type.includes("event-stream");
        let buffer = "";
        for (;;) {
          const { value, done } = await reader.read();
          if (done) break;
          if (!events) {
            append(value);
            continue;
          }
          buffer += value;
          const lines = buffer.split(/\r?\n/);
          buffer = lines.pop();
          for (const line of lines) {
            if (!line.startsWith("data:")) continue;
            const data = line.slice(5).trimStart();
            if (data === "[DONE]") return;
            chunk(data, append, reply);
          }
        }
      }
    } catch (error) {
      if (error.name !== "AbortError") {
        write(tid, [...read(tid), { id: id(), role: "system", content: L("The reply failed: {error}", { error: error.message }), error: true }]);
        api.emit("irender:error", { error: String(error) });
      }
    } finally {
      reply.done();
      req = null;
      sync();
    }
  }

  const send = (text) => {
    text = text.trim();
    if (!text || req || input.disabled) return;
    const message = { id: id(), role: "user", content: text };
    const files = api.config.files ? array(api.state[api.config.files]).filter((f) => f && f.status !== "error") : [];
    // Files still on their way are waited for.
    if (files.some((f) => f.status === "uploading" || f.status === "processing")) return;
    if (files.length) message.attachments = files.map(({ progress, error, ...f }) => f);
    let tid = active();
    if (threads) {
      // A new thread for the first message, titled after it; otherwise the current one
      // moves to the top.
      const current = all().find((t) => t.id === tid);
      if (!current) {
        tid = id();
        const title = text.length > 40 ? `${text.slice(0, 40).trimEnd()}…` : text;
        api.set(threads, [{ id: tid, title, messages: [] }, ...all()]);
        shown = tid;
        api.set(thread, tid);
      } else {
        api.set(threads, [current, ...all().filter((t) => t !== current)]);
      }
    }
    write(tid, [...read(tid), message]);
    // Before the text is cleared, so `on.send` actions can still read the bound key.
    api.emit("send", { text, message, thread: tid });
    input.value = "";
    if (bind) api.set(bind, "");
    if (files.length) api.set(api.config.files, []);
    sync();
    if (endpoint) ask(tid);
  };

  // Asks again from a reply on (by default, the last failure): what came after it goes.
  function again(mid) {
    const tid = active(), list = read(tid);
    if (req || !endpoint) return;
    let i = mid ? list.findIndex((m) => m.id === mid) : list.length - 1;
    while (i > 0 && list[i]?.role !== "user") i--;
    if (list[i]?.role !== "user") return;
    write(tid, list.slice(0, i + 1));
    ask(tid);
  }
  // The buttons under messages on this page.
  const page = el.closest("[data-i-root]");
  page?.addEventListener("messageaction", (e) => {
    if (!e.detail || !el.isConnected) return;
    const { action, id: mid } = e.detail, tid = active(), list = read(tid), m = list.find((x) => x.id === mid);
    if (!m) return;
    if (action === "retry") again(mid);
    else if (action === "up" || action === "down") {
      const feedback = m.feedback === action ? null : action;
      write(tid, list.map((x) => (x.id === mid ? { ...x, feedback } : x)));
      api.emit("feedback", { message: m, feedback });
    } else if (action === "edit" && m.role === "user" && !req) {
      write(tid, list.slice(0, list.indexOf(m)));
      input.value = m.content ?? "";
      if (bind) api.set(bind, input.value);
      if (api.config.files && m.attachments) api.set(api.config.files, m.attachments);
      input.focus();
      input.setSelectionRange(input.value.length, input.value.length);
      sync();
    }
  });

  el.addEventListener("submit", (e) => {
    e.preventDefault();
    if (req && req.tid === active()) req.controller.abort();
    else send(input.value);
  });
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      send(input.value);
    }
  });
  input.addEventListener("input", sync);
  suggestions?.addEventListener("click", (e) => {
    const b = e.target.closest("[data-suggestion]");
    if (b) send(b.textContent);
  });
  // `chat.send`: a `call` sends `args.text` (or what's in the box) as if typed, e.g. what a
  // `ui-voice-input` heard when it stops. `args.target` is the input's id; without it the
  // call reaches the page's only `ui-chat-input`.
  (window.__irenderKitCalls ||= new Set()).add("chat");
  const mine = (d) => {
    const t = d.args?.target;
    if (t != null && t !== "") return String(t) === el.id;
    return document.querySelectorAll('[data-i-x="ui-chat-input"]').length === 1;
  };
  const onCall = (e) => {
    const d = e.detail;
    if (!el.isConnected) return document.removeEventListener("irender:kit-call", onCall);
    if (d?.name !== "chat.send" || !mine(d)) return;
    const text = typeof d.args?.text === "string" && d.args.text.trim() ? d.args.text : (bind ? api.state[bind] : null) ?? input.value;
    send(String(text ?? ""));
  };
  document.addEventListener("irender:kit-call", onCall);

  if (threads) queueMicrotask(() => api.set(messages, read(shown)));
  sync();
  return { update };
};
