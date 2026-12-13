// irender-ui-kit: motion a document asks for by name. `ui-reveal` shows its children as
// it scrolls into view, one after another; `ui-parallax` moves its content against the
// scroll; `ui-tilt` leans towards the pointer; `ui-marquee` scrolls its children by in a
// loop. None of them moves for a reader who prefers less motion, or with the theme's
// `motion: none` (read from `--motion-scale`, which also paces a marquee): reveals
// show everything at once, and a marquee is a row that scrolls by hand.
(() => {
  const B = (window.__irenderBehaviors ||= {});
  const less = matchMedia("(prefers-reduced-motion: reduce)");
  const html = document.documentElement;
  // A script is here to show what reveals hide: the early script's fallback stands down.
  html.setAttribute("data-ui-motion-live", "");
  // How fast the theme's `motion` option says things move: 0 is not at all.
  const pace = (el) => {
    const s = parseFloat(getComputedStyle(el).getPropertyValue("--motion-scale"));
    return s >= 0 ? s : 1;
  };
  const still = (el) => less.matches || pace(el) === 0;
  // Elements started here that follow a change of the motion option or preference.
  const followers = new Set();
  const refresh = () => followers.forEach((f) => f());
  less.addEventListener("change", refresh);
  addEventListener("irender:theme-option", (e) => e.detail?.name === "motion" && refresh());

  // The children a reveal shows: its own, and a list's items in place of the list.
  const items = (el) =>
    [...el.children].flatMap((c) =>
      c.tagName === "TEMPLATE" || c.hasAttribute("data-reveal-skip") ? [] : c.hasAttribute("data-i-list") ? [...c.children].filter((i) => i.tagName !== "TEMPLATE") : [c]
    );

  B["ui-reveal"] = (el, api) => {
    const cfg = api?.config ?? {};
    const stagger = Math.max(0, Number(cfg.stagger) || 0), delay = Math.max(0, Number(cfg.delay) || 0);
    const offset = Math.min(90, Math.max(0, cfg.offset ?? 12)), once = cfg.once !== false;
    let timer = 0;
    const show = () => {
      if (el.hasAttribute("data-revealed")) return;
      const list = items(el);
      list.forEach((c, i) => c.style.setProperty("--reveal-delay", `${(delay + i * stagger) * pace(el)}ms`));
      el.setAttribute("data-revealing", "");
      // The next frame, so the hidden state is drawn first and the change transitions.
      requestAnimationFrame(() => el.setAttribute("data-revealed", ""));
      const dur = parseFloat(getComputedStyle(el).getPropertyValue("--reveal-duration")) || 700;
      clearTimeout(timer);
      timer = setTimeout(() => el.removeAttribute("data-revealing"), (delay + Math.max(0, list.length - 1) * stagger + dur) * Math.max(pace(el), 0) + 100);
    };
    const hide = () => {
      clearTimeout(timer);
      el.removeAttribute("data-revealing");
      el.removeAttribute("data-revealed");
    };
    let io = null;
    const start = () => {
      io?.disconnect();
      io = null;
      // Nothing moves: everything shows where it is, now.
      if (still(el) || !html.hasAttribute("data-ui-reveal") || !("IntersectionObserver" in window)) {
        el.setAttribute("data-revealed", "");
        return;
      }
      io = new IntersectionObserver(
        (entries) => {
          for (const e of entries) {
            if (e.isIntersecting) {
              show();
              if (once) io.disconnect();
            } else if (!once && e.boundingClientRect.top > 0) hide();
          }
        },
        { rootMargin: `0px 0px -${offset}% 0px` }
      );
      io.observe(el);
    };
    start();
    followers.add(start);
  };

  // Scrolling, measured once a frame for every parallax on the page.
  const layers = new Set();
  let queued = false;
  const frame = () => {
    queued = false;
    const vh = innerHeight;
    for (const l of layers) l.move(vh);
  };
  const queue = () => {
    if (!queued && layers.size) {
      queued = true;
      requestAnimationFrame(frame);
    }
  };
  addEventListener("scroll", queue, { passive: true });
  addEventListener("resize", queue, { passive: true });

  B["ui-parallax"] = (el, api) => {
    const speed = Number(api?.config?.speed ?? 0.15);
    const layer = el.querySelector(":scope > [data-parallax-layer]");
    const self = {
      move(vh) {
        // How far its middle is from the view's, times the speed.
        const r = el.getBoundingClientRect();
        if (r.bottom < -vh || r.top > 2 * vh) return;
        const y = (r.top + r.height / 2 - vh / 2) * speed;
        layer.style.transform = `translate3d(0, ${y.toFixed(1)}px, 0)`;
      },
    };
    const start = () => {
      if (still(el)) {
        layers.delete(self);
        layer.style.transform = "";
        el.style.removeProperty("--parallax-room");
        return;
      }
      // Room inside a clip for the most it moves.
      // While it's in view its middle is at most half the view and half its height
      // from the view's.
      if (el.hasAttribute("data-clip")) el.style.setProperty("--parallax-room", `${Math.ceil((Math.abs(speed) * (innerHeight + el.offsetHeight)) / 2)}px`);
      layers.add(self);
      queue();
    };
    start();
    followers.add(start);
  };

  B["ui-tilt"] = (el, api) => {
    const max = Number(api?.config?.max ?? 6), scale = Number(api?.config?.scale ?? 1.02);
    const move = (e) => {
      if (e.pointerType === "touch" || still(el)) return;
      const r = el.getBoundingClientRect();
      const x = (e.clientX - r.left) / r.width, y = (e.clientY - r.top) / r.height;
      el.setAttribute("data-tilting", "");
      el.style.setProperty("--tilt-y", `${((x - 0.5) * 2 * max).toFixed(2)}deg`);
      el.style.setProperty("--tilt-x", `${((0.5 - y) * 2 * max).toFixed(2)}deg`);
      el.style.setProperty("--tilt-scale", String(scale));
      el.style.setProperty("--glare-x", `${(x * 100).toFixed(1)}%`);
      el.style.setProperty("--glare-y", `${(y * 100).toFixed(1)}%`);
    };
    const leave = () => {
      el.removeAttribute("data-tilting");
      for (const p of ["--tilt-x", "--tilt-y", "--tilt-scale"]) el.style.removeProperty(p);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerleave", leave);
  };

  B["ui-marquee"] = (el, api) => {
    const speed = Number(api?.config?.speed ?? 40);
    const track = el.querySelector(":scope > [data-marquee-track]");
    let copies = [];
    const stop = () => {
      el.removeAttribute("data-running");
      copies.forEach((c) => c.remove());
      copies = [];
    };
    const start = () => {
      stop();
      if (still(el) || !track.children.length) return;
      // Copies of the track, hidden from screen readers and the keyboard, so the row
      // never runs out: enough to fill the view twice over.
      const width = track.getBoundingClientRect().width;
      if (!width) return;
      const n = Math.max(1, Math.ceil(el.clientWidth / width));
      for (let i = 0; i < n; i++) {
        const c = track.cloneNode(true);
        c.setAttribute("aria-hidden", "true");
        c.inert = true;
        c.removeAttribute("id");
        c.querySelectorAll("[id]").forEach((x) => x.removeAttribute("id"));
        el.append(c);
        copies.push(c);
      }
      el.style.setProperty("--marquee-duration", `${((width / speed) * pace(el)).toFixed(2)}s`);
      el.setAttribute("data-running", "");
    };
    start();
    followers.add(start);
    // A new width (fonts arriving, a resize, items changing) needs new timing and copies.
    let last = track.getBoundingClientRect().width;
    const ro = new ResizeObserver(() => {
      const w = track.getBoundingClientRect().width;
      if (Math.abs(w - last) > 1) {
        last = w;
        start();
      }
    });
    ro.observe(track);
  };
})();
