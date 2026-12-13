// irender-ui-kit: the `ui-theme-option` behaviour. theme_early.js has already applied
// the stored choices; this keeps every picker for the option in step and applies a
// click. Choosing the theme's default clears the attribute, so the base tokens show.
// A style (`picks`) picks the options it names too, each cleared where it's the default.
(window.__irenderBehaviors ||= {})["ui-theme-option"] = (el, api) => {
  const { option, fallback, bind, picks } = api.config;
  const theme = window.__irenderTheme;
  const choose = (choice) => {
    for (const [name, c] of Object.entries(picks?.[choice] ?? {})) theme.setOption(name, c);
    theme.setOption(option, choice === fallback ? null : choice);
  };
  const buttons = [...el.querySelectorAll("[data-choice]")];
  const show = () => {
    const current = theme.option(option) ?? fallback;
    buttons.forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.choice === current)));
    if (bind && api.state[bind] !== current) queueMicrotask(() => api.state[bind] !== current && api.set(bind, current));
    told = current;
  };
  // What the state was last told, to tell a choice made through it.
  let told;
  addEventListener("irender:theme-option", (e) => e.detail.name === option && show());
  el.addEventListener("click", (e) => {
    const b = e.target.closest("[data-choice]");
    if (b && el.contains(b)) choose(b.dataset.choice);
  });
  show();
  return {
    update() {
      const v = bind ? api.state[bind] : null;
      if (v === null || v === undefined || v === told || !buttons.some((b) => b.dataset.choice === v)) return;
      told = v;
      choose(v);
    },
  };
};
