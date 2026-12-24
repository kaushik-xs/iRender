// irender-ui-kit: time zones, for the components whose times are picked or shown on a
// zone's clock (`timeZone`). A moment is an ISO time with its offset (`2026-03-01T14:30:00Z`);
// a zone's clock reads `2026-03-01T14:30`.
window.__irenderZones ??= (() => {
  // A zone the browser knows, by the name it was given (not the one it's filed under).
  const valid = (z) => {
    if (!z) return null;
    try {
      new Intl.DateTimeFormat("en", { timeZone: String(z) });
      return String(z);
    } catch {
      return null;
    }
  };
  // How the zone's clock reads at a moment (milliseconds), with a formatter kept per zone.
  const clocks = new Map();
  const clock = (ms, z) => {
    if (!clocks.has(z)) clocks.set(z, new Intl.DateTimeFormat("en-CA", { timeZone: z, year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", hourCycle: "h23" }));
    const p = Object.fromEntries(clocks.get(z).formatToParts(new Date(ms)).map((x) => [x.type, x.value]));
    return `${p.year}-${p.month}-${p.day}T${p.hour}:${p.minute}`;
  };
  // Minutes the zone is ahead of UTC at a moment.
  const ahead = (ms, z) => Math.round((Date.parse(clock(ms, z) + ":00Z") - Math.floor(ms / 6e4) * 6e4) / 6e4);
  const isMoment = (v) => typeof v === "string" && /T\d{2}:\d{2}.*(Z|[+-]\d{2}:?\d{2})$/i.test(v) && !isNaN(Date.parse(v));
  // A moment as the zone's clock reads it; a value that isn't one is left as it is.
  const toClock = (v, z) => (isMoment(v) ? clock(Date.parse(v), z) : v);
  // The zone's clock as a moment, in UTC. A time the clocks skip (spring forward) is the
  // one an hour on, as if they hadn't; one that happens twice (fall back) is the first.
  function toMoment(w, z) {
    if (typeof w !== "string" || !/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}$/.test(w)) return w;
    const guess = Date.parse(w + ":00Z"), before = guess - ahead(guess - 432e5, z) * 6e4, after = guess - ahead(guess + 432e5, z) * 6e4;
    const fits = [before, after].filter((t) => clock(t, z) === w);
    return new Date(fits.length ? Math.min(...fits) : before).toISOString().replace(".000Z", "Z");
  }
  // The zone's short name on a day (`GMT`, `BST`, `GMT+5:30`).
  function name(z, day, locale) {
    if (!z || !day) return "";
    const at = Date.parse(toMoment(`${day}T12:00`, z));
    const short = new Intl.DateTimeFormat(locale || undefined, { timeZone: z, timeZoneName: "short" }).formatToParts(new Date(at)).find((p) => p.type === "timeZoneName")?.value;
    // Newer Chrome says `GMT+0` where Firefox and Safari say `GMT`: the same name everywhere.
    return short ? short.replace(/^GMT[+-]0(?::00)?$/, "GMT") : z;
  }
  return { valid, clock, isMoment, toClock, toMoment, name };
})();
