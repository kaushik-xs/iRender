// irender-ui-kit: `ui-site-header`. It says when the page has scrolled (`data-scrolled`:
// translucent, with a line under it, and solid again over a hero), gives the page its
// height (`--header-height`, which the menu opens under), and on a phone keeps its menu
// button's `aria-expanded` with the menu and closes the menu when a link in it is taken.
(window.__irenderBehaviors ||= {})["ui-site-header"] = (el) => {
  const menu = el.querySelector("[data-site-menu]"), button = el.querySelector("[data-menu-button]");
  const scrolled = () => el.toggleAttribute("data-scrolled", scrollY > 8);
  addEventListener("scroll", scrolled, { passive: true });
  scrolled();
  const size = () => document.documentElement.style.setProperty("--header-height", `${Math.round(el.getBoundingClientRect().height)}px`);
  new ResizeObserver(size).observe(el);
  size();
  menu?.addEventListener("toggle", (e) => {
    button?.setAttribute("aria-expanded", String(e.newState === "open"));
    // Open over a hero: solid, so the menu reads.
    if (e.newState === "open") el.setAttribute("data-scrolled", "");
    else scrolled();
  });
  menu?.addEventListener("click", (e) => e.target.closest("a[href]") && menu.hidePopover());
};
