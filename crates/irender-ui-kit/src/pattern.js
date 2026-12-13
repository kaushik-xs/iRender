// irender-ui-kit: `ui-pattern`. Draws on its canvas from its settings: an ordered (Bayer)
// dither of a gradient or a picture in its colours, halftone dots, a mesh of soft blobs
// of colour, or grain. A dither is drawn a cell to a canvas pixel and stretched, so
// it's cheap at any size; a mesh at a quarter of the size, which smooths it. Moving
// ones draw while in view and the tab is shown, at most 30 times a second, and stand
// still for a reader who prefers less motion or with the theme's `motion: none`.
(window.__irenderBehaviors ||= {})["ui-pattern"] = (el, api) => {
  const cfg = api?.config ?? {};
  const kind = cfg.kind || "dither", speed = Number(cfg.speed) || 1;
  const canvas = el.querySelector(":scope > canvas"), ctx = canvas.getContext("2d", { willReadFrequently: true });
  const less = matchMedia("(prefers-reduced-motion: reduce)");
  const still = () => less.matches || parseFloat(getComputedStyle(el).getPropertyValue("--motion-scale")) === 0;
  // A colour as [r, g, b], however it's written (a token's `var()`, `color-mix()`, a
  // name): the browser works it out on a probe, and a pixel drawn in it says what it is.
  const probe = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  const rgb = (c) => {
    const s = document.createElement("span");
    s.style.color = c;
    s.style.display = "none";
    el.append(s);
    const computed = getComputedStyle(s).color;
    s.remove();
    probe.clearRect(0, 0, 1, 1);
    probe.fillStyle = "#000";
    probe.fillStyle = computed;
    probe.fillRect(0, 0, 1, 1);
    const d = probe.getImageData(0, 0, 1, 1).data;
    return [d[0], d[1], d[2]];
  };
  const defaults = {
    dither: ["var(--color-text)", "var(--color-background, var(--color-surface))"],
    dots: ["var(--color-text)", "var(--color-background, var(--color-surface))"],
    mesh: [
      "var(--color-primary)",
      "color-mix(in oklab, var(--color-primary) 55%, #f472b6)",
      "color-mix(in oklab, var(--color-primary) 40%, #38bdf8)",
      "color-mix(in oklab, var(--color-primary) 18%, var(--color-background, var(--color-surface)))",
    ],
    grain: ["var(--color-subtle, color-mix(in srgb, var(--color-text) 6%, var(--color-surface)))"],
  };
  let colors = [];
  const readColors = () => {
    const list = cfg.colors?.length ? cfg.colors : defaults[kind] ?? defaults.dither;
    colors = list.map(rgb);
    if (colors.length < 2 && kind !== "grain") colors.push(rgb("var(--color-background, var(--color-surface))"));
  };

  // An 8×8 Bayer matrix: the threshold each pixel of a cell's block is held to.
  const BAYER = [0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21].map((v) => (v + 0.5) / 64);

  // A picture to draw from, as brightness per cell (0 dark, 1 light), cropped to cover.
  let picture = null;
  const shade = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  if (cfg.src && (kind === "dither" || kind === "dots")) {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      picture = img;
      draw(performance.now());
    };
    img.src = cfg.src;
  }
  const brightness = (gw, gh) => {
    shade.canvas.width = gw;
    shade.canvas.height = gh;
    const s = Math.max(gw / picture.naturalWidth, gh / picture.naturalHeight);
    const w = picture.naturalWidth * s, h = picture.naturalHeight * s;
    shade.drawImage(picture, (gw - w) / 2, (gh - h) / 2, w, h);
    try {
      const d = shade.getImageData(0, 0, gw, gh).data, out = new Float32Array(gw * gh);
      for (let i = 0; i < out.length; i++) out[i] = (0.2126 * d[i * 4] + 0.7152 * d[i * 4 + 1] + 0.0722 * d[i * 4 + 2]) / 255;
      return out;
    } catch {
      // A picture from a site that doesn't allow it: the gradient instead.
      picture = null;
      return null;
    }
  };
  // The gradient's brightness at a cell: along `angle`, with a soft light that drifts.
  const gradient = (gw, gh, t) => {
    const a = (((cfg.angle ?? 160) - 90) * Math.PI) / 180, dx = Math.cos(a), dy = Math.sin(a);
    const out = new Float32Array(gw * gh), span = Math.abs(dx) * gw + Math.abs(dy) * gh || 1;
    const lx = gw * (0.65 + 0.2 * Math.sin(t * 0.00023 * speed)), ly = gh * (0.35 + 0.15 * Math.cos(t * 0.00031 * speed)), r2 = Math.pow(Math.max(gw, gh) * 0.45, 2);
    for (let y = 0; y < gh; y++)
      for (let x = 0; x < gw; x++) {
        const along = ((x - gw / 2) * dx + (y - gh / 2) * dy) / span + 0.5;
        const glow = Math.exp(-((x - lx) ** 2 + (y - ly) ** 2) / r2);
        out[y * gw + x] = Math.min(1, Math.max(0, 1 - along + 0.45 * glow - 0.1));
      }
    return out;
  };

  function dither(t) {
    const cell = Math.max(1, Number(cfg.cell) || 4);
    const gw = Math.max(1, Math.ceil(el.clientWidth / cell)), gh = Math.max(1, Math.ceil(el.clientHeight / cell));
    const field = (picture && brightness(gw, gh)) || gradient(gw, gh, t);
    if (canvas.width !== gw || canvas.height !== gh) [canvas.width, canvas.height] = [gw, gh];
    const img = ctx.createImageData(gw, gh), d = img.data, levels = colors.length - 1;
    for (let y = 0; y < gh; y++)
      for (let x = 0; x < gw; x++) {
        const v = field[y * gw + x] * levels, base = Math.floor(v), c = colors[Math.min(levels, base + (v - base > BAYER[(y % 8) * 8 + (x % 8)] ? 1 : 0))];
        const i = (y * gw + x) * 4;
        d[i] = c[0];
        d[i + 1] = c[1];
        d[i + 2] = c[2];
        d[i + 3] = 255;
      }
    ctx.putImageData(img, 0, 0);
  }

  function dots(t) {
    const dpr = Math.min(2, devicePixelRatio || 1), cell = Math.max(2, Number(cfg.cell) || 10);
    const w = el.clientWidth, h = el.clientHeight;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) [canvas.width, canvas.height] = [Math.round(w * dpr), Math.round(h * dpr)];
    const gw = Math.ceil(w / cell), gh = Math.ceil(h / cell);
    const field = (picture && brightness(gw, gh)) || gradient(gw, gh, t);
    const [ink, paper] = [colors[0], colors[colors.length - 1]];
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = `rgb(${paper})`;
    ctx.fillRect(0, 0, w, h);
    ctx.fillStyle = `rgb(${ink})`;
    ctx.beginPath();
    for (let y = 0; y < gh; y++)
      for (let x = 0; x < gw; x++) {
        const r = (cell / 2) * Math.sqrt(1 - field[y * gw + x]) * 0.95;
        if (r < 0.3) continue;
        const cx = x * cell + cell / 2 + (y % 2 ? cell / 2 : 0), cy = y * cell + cell / 2;
        ctx.moveTo(cx + r, cy);
        ctx.arc(cx, cy, r, 0, Math.PI * 2);
      }
    ctx.fill();
  }

  function mesh(t) {
    const w = Math.max(1, Math.ceil(el.clientWidth / 4)), h = Math.max(1, Math.ceil(el.clientHeight / 4));
    if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h];
    const base = colors[colors.length - 1];
    ctx.globalCompositeOperation = "source-over";
    ctx.fillStyle = `rgb(${base})`;
    ctx.fillRect(0, 0, w, h);
    const k = t * 0.00012 * speed;
    colors.slice(0, -1).forEach((c, i) => {
      const x = w * (0.5 + 0.38 * Math.sin(k * (1 + i * 0.37) + i * 2.1)), y = h * (0.5 + 0.38 * Math.cos(k * (0.8 + i * 0.29) + i * 1.3));
      const r = Math.max(w, h) * (0.55 + 0.1 * Math.sin(k * 0.7 + i));
      const g = ctx.createRadialGradient(x, y, 0, x, y, r);
      g.addColorStop(0, `rgb(${c.join(" ")} / 0.95)`);
      g.addColorStop(1, `rgb(${c.join(" ")} / 0)`);
      ctx.fillStyle = g;
      ctx.fillRect(0, 0, w, h);
    });
  }

  function grain() {
    const w = Math.max(1, Math.ceil(el.clientWidth / 2)), h = Math.max(1, Math.ceil(el.clientHeight / 2));
    if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h];
    const img = ctx.createImageData(w, h), d = img.data, c = colors[0];
    for (let i = 0; i < d.length; i += 4) {
      const n = (Math.random() - 0.5) * 46;
      d[i] = c[0] + n;
      d[i + 1] = c[1] + n;
      d[i + 2] = c[2] + n;
      d[i + 3] = 255;
    }
    ctx.putImageData(img, 0, 0);
  }

  const painters = { dither, dots, mesh, grain };
  const draw = (t) => {
    if (!el.clientWidth || !el.clientHeight) return;
    (painters[kind] ?? dither)(t);
  };

  // Drawing: once, and again on a new size or colour scheme; a frame at a time while
  // it moves, is in view and the tab is shown.
  let seen = true, frame = 0, last = 0;
  const moving = () => cfg.animate && !still() && seen && !document.hidden;
  const loop = (t) => {
    frame = 0;
    if (!moving()) return;
    if (t - last >= 33) {
      last = t;
      draw(t);
    }
    frame = requestAnimationFrame(loop);
  };
  const go = () => {
    if (!frame && moving()) frame = requestAnimationFrame(loop);
  };
  const redraw = () => {
    readColors();
    draw(performance.now());
    go();
  };
  new ResizeObserver(() => draw(performance.now())).observe(el);
  new IntersectionObserver((e) => {
    seen = e.some((x) => x.isIntersecting);
    go();
  }).observe(el);
  document.addEventListener("visibilitychange", go);
  less.addEventListener("change", go);
  // A new colour scheme or palette changes the tokens it's drawn in.
  new MutationObserver(redraw).observe(document.documentElement, { attributes: true, attributeFilter: ["class", "data-theme", "style"] });
  addEventListener("irender:theme-option", redraw);
  redraw();
};
