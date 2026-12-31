# iRender

[![CI](https://github.com/kaushik-xs/iRender/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/kaushik-xs/iRender/actions/workflows/ci.yml)

Build UI from configuration. Write a document in JSON or YAML, then validate it and render it to HTML with a ~13 KB (gzipped) runtime for state and actions.

```sh
cargo run -p irender-cli -- render examples/blocks/pricing.yaml --ui-kit --icon-kit -o pricing.html
cargo run -p irender-cli -- validate skills/irender/examples/counter.yaml
cargo run -p irender-cli -- components   # built-in components and their props
cargo run -p irender-cli -- schema       # JSON Schema for documents
```

See [`examples/`](examples/README.md) for complete pages: galleries for the kits, blocks (dashboards, data tables, sign-in, chat and more), and flows (ER diagrams, process canvases and workflows). To browse them all, run `examples/build.sh`, then `python3 examples/serve.py` (a static server plus the live endpoints the chart gallery uses).

## Writing documents with an LLM

- **[`llms.txt`](llms.txt)** is an index of the docs for models, and [`llms-full.txt`](llms-full.txt) puts all of them in one file to paste into a context window.
- **[`skills/irender`](skills/irender/SKILL.md)** is an [Agent Skill](https://docs.claude.com/en/docs/agents-and-tools/agent-skills/overview) that writes, validates and renders documents. It's linked into `.claude/skills` here. To use it in another project, copy the folder into that project's `.claude/skills/` or into `~/.claude/skills/`.
- **The validation loop:** both tell the model to check its output with `irender validate`, which reports every problem at its path, so it can fix them all before rendering. It also renders the document (with sample server data from `--data`), so a prop value a component can't use is found too; `Engine::check` does the same for a host app. For documents a model writes for end users, validate and render with `--untrusted`. `--design` also reviews how it looks, as warnings: text with too little contrast against what's behind it (and the theme's own colour pairs, where the document sets them), spacing off the 4px scale, more than six text sizes, and long runs of cards that are all alike (`irender_core::design::review` for a host app). The skill's `design.md` gives good and bad pairs.
- **Regenerating:** `tools/llm-docs.sh` regenerates the component and icon references, the copies of the READMEs and examples, and `llms-full.txt` from the CLI and the sources. `tools/llm-docs.sh --check` fails when they're stale. The hand-written sources are `llms.txt`, `skills/irender/SKILL.md`, `skills/irender/references/authoring.md` and the skill's `counter.yaml` and `wizard.yaml`.

## Crates

| crate | role |
|---|---|
| `irender-core` | Document model (serde), expressions, theme tokens, policy, validation → IR. No HTML. |
| `irender-style` | Compiles style blocks into hashed, deduplicated classes in cascade layers; CSS validation and minification via lightningcss. |
| `irender-html` | Server-side renderer, component registry, built-ins, browser runtime. No web-framework dependency. |
| `irender-cli` | `validate`, `render` (with `--timings`, `--repeat`, `--stats`, `--assets`, `--marks`, `--parallel`, `--minify`, `--ui-kit`, `--chart-kit`, `--flow-kit`, `--map-kit`, `--twin-kit`, `--icon-kit`, `--icons`), `app` (a manifest, icons and a service worker), `schema`, `components`, `icons`. |
| `irender-ui-kit` | Optional, shadcn-style components (`ui-button`, `ui-card`, `ui-alert`, form controls, table, pagination, a sidebar layout, …) and a matching theme. See its [README](crates/irender-ui-kit/README.md). |
| `irender-chart-kit` | Optional charts drawn by Apache ECharts: `ui-chart` (shorthand for 23 series types including a Gantt chart, or any ECharts option), `ui-sparkline` and `ui-live-data`: filters, grouping and drill-downs in the browser, clicks, zoom, legend and brush as state, live polling, SSE and WebSocket data, themed from the document's tokens. See its [README](crates/irender-chart-kit/README.md). |
| `irender-icon-kit` | Optional `ui-icon`: original SVG icons, outline and filled, in packs (core, arrows, status, logistics, warehouse, retail, manufacturing, accounting, agriculture, automotive, aviation, banking, construction, education, energy, finance, healthcare, hospitality, hr, insurance, it, legal, marketing, maritime, media, mining, oil-gas, public-sector, robotics, simulation, social, space, sports, telecom) drawn to one standard, a `brands` pack of social and sign-in logo marks, plus your own packs from SVG files, sanitized on load. See its [README](crates/irender-icon-kit/README.md). |
| `irender-flow-kit` | Optional `ui-flow`: node-and-edge diagrams from React Flow's JSON, with node and edge types written as ordinary iRender trees, ports from node data, layered layout, pan and zoom, selection, dragging, connecting with rules, deleting with confirmation, a palette, containers, copy and paste, undo, search and a minimap. See its [README](crates/irender-flow-kit/README.md). |
| `irender-map-kit` | Optional `ui-map`: maps on OpenStreetMap (no key) or Google Maps, with markers, popups of any components, clusters, shapes and GeoJSON, picking a place, dragging markers, and the selection, view and what's in it as state. See its [README](crates/irender-map-kit/README.md). |
| `irender-twin-kit` | Optional `ui-twin`: digital twins, 3D worlds drawn with three.js from glTF, OBJ, FBX, STL, USD and other models, every part of them configuration, with machine and sensor values on the objects, limits and alarms, colours by value, paths, live feeds and editing a layout. See its [README](crates/irender-twin-kit/README.md). |
| `irender-wasm` | The renderer for the browser: renders a chat message's UI JSON in the page, for replies that arrive without server-rendered markup. Not published. See its [README](crates/irender-wasm/README.md). |

## A node

```json
{
  "type": "button",
  "props": { "label": "{{ qty == 1 ? 'Buy now' : 'Buy ' + qty }}", "disabled": "{{ qty < 1 }}" },
  "attrs": { "id": "buy", "aria-label": "Buy", "data-sku": "{{ product.sku }}" },
  "class": ["cta"],
  "style": {
    "padding": "12px 20px",
    "background": "$color.primary",
    "width": "{{ qty * 10 }}%",
    ":hover": { "transform": "translateY(-1px)" },
    "@md": { "padding": 16 },
    "@dark": { "box-shadow": "none" }
  },
  "parts": { "label": { "style": { "font-weight": 600 } } },
  "on": { "click": { "action": "set_state", "key": "qty", "value": "{{ qty + 1 }}" } }
}
```

- **props** are typed per component and validated.
- **attrs** accept any HTML attribute and override the component's defaults.
- **style** accepts any CSS property, including nested `:pseudo`, `&selector`, `@breakpoint`, `@variant` and `@media …` blocks. Numbers get `px` where it makes sense, and `$tokens` compile to `var(--…)`.
- **parts** style a component's inner elements.
- **on** maps DOM events to declarative actions: `set_state`, `navigate`, `download`, `submit`, `call`, `wait`, `debounce`, `prevent`, `repeat` and `run`. A `call` dispatches an `irender:call` DOM event for the host app to handle; a kit's own calls (`flow.fit`, `map.center`) go to the kit as `irender:kit-call` instead, so the host never sees them. A `wait` (`{ "action": "wait", "ms": 3000 }`, at most 60 000) pauses before the next action, e.g. to hide a message again. An event is a DOM event (`click`, `input`) or `mount`, or one a component sends: lowercase, with `-` between words (`read-all`). A component's event says what happened, and its actions read that as `$event`: `on: { archive: { action: submit, endpoint: "/api/inbox/{{ $event.item.id }}/archive" } }`. Each component's README lists its events and what they carry. `$event` is in scope in `when`, `on_success` and `on_error` too. For the browser's keyboard events it's `{ key, code, shift, ctrl, alt, meta, repeat }`, for `input` and `change` `{ value, checked }` (the control's), and for its other events and `mount` it's null; the `$` keeps it apart from a state key called `event`.
  - **`debounce`** (`{ action: debounce, ms: 350 }`, at most 60 000) pauses like `wait`, but when the same event comes again meanwhile, the earlier run stops there: only the last of a burst goes on. A search box that asks the server once typing pauses: `on: { input: [ { action: debounce, ms: 300 }, { action: submit, method: GET, endpoint: /api/search, body: { q: "{{ $event.value }}" }, into: hits } ] }`.
  - **`prevent`** stops the browser doing what it would with the event (typing the key, following the link, sending the form), usually with a `when`. Enter or a comma adds a tag, and the comma isn't typed:

    ```yaml
    on:
      keydown:
        - { action: prevent, when: "{{ $event.key == ',' || $event.key == 'Enter' }}" }
        - { action: set_state, key: tags, value: "{{ toggle(tags, trim(draft)) }}", when: "{{ ($event.key == ',' || $event.key == 'Enter') && trim(draft) != '' }}" }
    ```
  - **`repeat`** runs its `actions`, then again every `every` ms (100 to 3 600 000) while `while` is true (checked before each round), at most `times` rounds, and stops when its element is gone; it waits while the tab is hidden. Polling a job until it's done: `on: { mount: { action: repeat, every: 600, while: "{{ job.status != 'ready' }}", actions: { action: submit, method: GET, endpoint: "/api/jobs/{{ job.id }}", into: job } } }`. The actions after it wait until it stops.
  - **`download`** (`{ action: download, url: "/files/{{ f.id }}", name: "{{ f.name }}" }`) saves a file; see [downloads](#downloads).
  - **`run`** (`{ action: run, name: redraft }`) runs one of the document's named lists of actions (below), as if written there.
  - **A `call` can be waited for:** a handler that works on hands its promise to `event.detail.wait(promise)`, and the actions after the call wait for it, e.g. a sign-out that tells the server before it navigates. Kits' calls that take time do this.
  - **`push.subscribe` and `push.unsubscribe`** are built in, so any element can run them (a menu item, a sign-out link, a settings switch). They fire `ui-push-opt-in`'s events on that element: `subscribe` (`{ subscription, endpoint, topics }`), `unsubscribe` (`{ endpoint, subscription }`, before the browser lets it go), `refused` and `failed` (`{ error }`), and the actions after the call wait for theirs. `push.subscribe` takes `{ publicKey, topics }`; a subscription under another key is swapped. Any `ui-push-opt-in` on the page shows the change.

    ```yaml
    - type: ui-menu-item
      props: { label: Sign out }
      on:
        click: [ { action: call, name: push.unsubscribe }, { action: navigate, url: /logout } ]
        unsubscribe: { action: submit, method: DELETE, endpoint: /api/push, body: { endpoint: "{{ $event.endpoint }}" } }
    ```
  - **`when`** on any action runs it only when the expression is true: `{ "action": "navigate", "url": "/login", "when": "{{ response.status == 401 }}" }`.
  - **`set_state` into a field:** `key` may be a path into a key's value, `draft.customer`, `rows[0].done`, `fields['first-name']` or `values[{{ f.key }}]`. The objects and lists on the way are copied with that field changed, and made when missing (a list for a number, else an object).
  - **`submit`** takes `headers` (`{ "x-requested-with": "app", "x-id": "{{ id }}" }`; not ones the browser controls, such as `cookie` or `origin`; with `Engine::untrusted()` none at all, unless the host names some with `Policy::with_submit_headers(["x-requested-with"])`, since a header is how a server tells its own pages' requests apart), and `on_success` and `on_error` actions. They run with `response` in scope, `{ ok, status, data, error }`: `on_success` for a 2xx answer, `on_error` for any other answer and for no answer at all (`status` 0, and `error` says why). The next action in the list waits for them.

    ```yaml
    on:
      click:
        action: submit
        endpoint: /api/orders
        headers: { x-requested-with: shop }
        body: { qty: "{{ qty }}" }
        on_success: { action: set_state, key: toast, value: "Order {{ response.data.id }} placed" }
        on_error:
          - { action: navigate, url: /login, when: "{{ response.status == 401 }}" }
          - { action: set_state, key: problem, value: "{{ response.data.error || response.error }}" }
    ```
  - **Named action lists and defaults.** A document's `actions` names lists of actions that `run` runs from anywhere, so a dozen inputs can share one; a list may run another, but not in a circle, and each list's problems are reported once, at `actions.<name>`. `defaults.submit` gives every `submit` in the document `headers` (a submit's own header of the same name wins) and an `on_error` that runs after the submit's own: one place to sign in again on a 401.

    ```yaml
    actions:
      redraft:
        - { action: debounce, ms: 200 }
        - { action: submit, endpoint: /api/draft, body: "{{ draft }}", into: preview }
    defaults:
      submit:
        headers: { x-requested-with: app }
        on_error:
          - { action: navigate, url: /login, when: "{{ response.status == 401 }}" }
          - { action: set_state, key: problem, value: "We couldn't reach the server.", when: "{{ response.status == 0 }}" }
    # on any input: { action: run, name: redraft }
    ```
- **Expressions** (`{{ … }}`) support paths, literals, arithmetic, comparisons, `&& || !`, `?:` and the built-in functions (below). An expression that references `state` updates live in the browser. Any other path is filled in from server `data` at render time.
  - Paths: `user.name`, `rows[0].id`, `obj['first-name']`, and computed keys, such as `names[dim]` (the field `dim` names) or `rows[i + 1]`. A key that's neither a string nor a whole number from 0 gives `null`.
  - Lists and objects: `['done', 'failed']`, `{ rows: [], kind: 'unmerge', 'two words': 1 }`. An object's keys are names or quoted text; a key given twice keeps its last value. Braces and quoted text inside the expression don't end it, so `{{ { a: { b: 1 }} }}` works.
  - `range(n)` is the list `[0, 1, …, n - 1]`, and `range(start, end)` runs from `start` to `end - 1`, for a `list` that repeats something a number of times: `"items": "{{ range(stars) }}"`.
  - Arguments are truncated to whole numbers, and anything that isn't a number counts as 0.
  - At most 1000 items.
  - `includes(list, value)` says whether the list has the value (compared as `==`), and `toggle(list, value)` is the list without it if it has it, or with it added at the end. Together they keep a set of choices in state: a button whose `aria-pressed` is `"{{ includes(tags, 'rust') }}"` and whose click sets `tags` to `"{{ toggle(tags, 'rust') }}"`. Anything not a list counts as empty.
  - `round(x)` rounds to a whole number and `round(x, digits)` to that many decimals (0 to 10), halves away from zero: `{{ round(oee, 1) }}`. Anything not a number counts as 0.
  - Text: `pad(x, width)` puts zeros before `x` until it's `width` characters long (at most 100), and `pad(x, width, fill)` uses `fill`: `pad(42, 5)` is `00042`. `upper(s)`, `lower(s)` and `trim(s)` change case and take off spaces at the ends. `slug(s)` makes a slug, `Acme Retail Pvt. Ltd.` → `acme-retail-pvt-ltd`: lower-case ASCII letters and digits, accents taken off Latin letters (`Café` → `cafe`), every run of anything else one `-`, none at the ends; `slug(s, 40)` keeps at most 40 characters. `slice(s, start, end)` is the characters from `start` up to `end` (left out: to the end), a negative one counting from the end: `slice(name, 0, 3)`, `slice(year, -2)`. `replace(s, find, with)` replaces every `find`, as written (not a pattern). Anything that isn't text is used in its text form (`upper(42)` is `"42"`), and lengths are in characters, so an emoji counts as one.
  - Lists, by field, so no code is needed: `map(list, 'field')` is each item's field (`'port.code'` for one inside it, `''` for the item itself), and `map(list, '• {label}: {description}')` makes each item text from a template, `{field}` filled in (a list field's items joined with `, `, `{}` the item itself): `{{ join(map(purposes, '• {label} (uses: {items})'), '\n') }}`. `filter(list, 'field')` keeps the items whose field is truthy, `filter(list, 'field', value)` those where it equals `value`, and `filter(list, 'field', value, op)` tests with `op`: `==`, `!=`, `<`, `<=`, `>`, `>=`, `in` (the field is one of the list `value`) or `contains` (a list field has `value`, or a text field has it, ignoring case). `find(list, …)` is the first item `filter` would keep (or `null`) and `count(list, …)` how many; `count(list)` counts them all. `sum`, `min` and `max` take a list and an optional field, and skip what isn't a number. `sort(list, 'field', 'desc')` orders by value (field and direction optional): numbers, then text, then lists and objects, with `null` last either way; ties keep their order. `unique(list)` drops repeats (`unique(list, 'field')`: the field's distinct values), `flat(list)` takes one level of lists apart, `keys(obj)` and `values(obj)` list an object's, and `join(list, sep)` makes text (`, ` by default). Anything not a list counts as empty. `{{ count(runs, 'status', 'running') }} running`, `{{ sum(lines, 'amount') }}`, `{{ map(filter(rows, 'status', ['done', 'failed'], 'in'), 'id') }}`.
  - `json(value)` writes a value as JSON text, and `parse(text)` reads it back (`null` if it isn't JSON, or over 1 000 000 characters).
  - A list is written `[a, b]`, and `.field` and `[i]` follow anything: `find(rows, 'id', 3).name`, `(a || b).length`, `['low', 'high'][i]`.
  - `date(d, format)` writes a date: `{{ date(due, 'DD/MM/YYYY') }}`. `d` is `YYYY-MM-DD` text, with an optional time (`2026-03-04T09:05` or `…:07`; fractions and a zone after it are ignored), or milliseconds since 1970 (read in UTC). Text is taken as written, never moved to the browser's time zone, so the server and the browser give the same answer. The tokens are `YYYY`, `YY`, `MMMM` (`January`), `MMM` (`Jan`), `MM`, `M`, `DD`, `D`, `dddd` (`Monday`), `ddd` (`Mon`), `HH`, `H`, `hh` and `h` (12-hour), `mm`, `ss`, `A` (`AM` / `PM`) and `a` (`am` / `pm`): `{{ date(at, 'D MMM, h:mm a', 'Asia/Kolkata') }}` is `3 Dec, 10:34 am`. Names are in English. `[text]` is kept as it is (`'[Week of] D/M'`), and anything else is copied, so put words in brackets: a letter such as `a` or `h` is a token. The default format is `YYYY-MM-DD`. Anything that isn't a valid date (`2026-02-30`, `soon`, `null`) gives `null`.
  - `date(d, format, zone)` moves the moment `d` to a time zone first: `UTC`, an offset (`+04:00`, `-0800`), a name (`Asia/Muscat`) or `local` (the viewer's). Here `d` is a moment: text with an offset (`2026-03-04T09:05Z`, `…+05:30`) is that moment, text without one is UTC, and a number is milliseconds since 1970. `local` is worked out in the browser, and so are named zones unless the server is built with the `time-zones` feature (a bundled zone database, about 200 KB): without it the server's HTML has `null` there until the page starts.
  - `diff(a, b, unit)` is the time from `a` to `b` in whole `seconds`, `minutes`, `hours`, `days` (the default) or `weeks`, towards zero: `{{ diff(today(), due) }} days left`. `relative(d)` says how far `d` is from now, `just now`, `5 minutes ago`, `in 2 days` (then hours, days, months and years), and `relative(d, from)` counts from `from`. They read moments as `date` with a zone does.
  - `now()` is the date and time with its offset, as `2026-03-04T09:05:07+05:30` (`Z` in UTC), and `today()` the date as `2026-03-04`, in the viewer's time zone, ready for `date`: `{{ date(today(), 'DD/MM/YYYY') }}`, or `set_state` with `"{{ now() }}"` to stamp when something was done. They're read in the browser: when the page starts, when an action using them runs, and when anything else in an expression changes. Text, attributes, classes and style values that use them (or `relative(d)`, or a date in a zone) are worked out again every second while the page is shown, so `{{ relative(started) }}` and `{{ diff(started, now(), 'seconds') }}` keep time; `if` and `list` follow the clock only when something else changes. The server doesn't know the viewer's zone, so the HTML it writes has the time in UTC, and the browser replaces it as the page starts; a page without the runtime keeps the UTC value.
  - These are the only functions, and none takes code: a document can't define one.
  - In `style`, a value from an expression is set on the element itself: `null` (or a value that's dropped as unsafe) leaves the property as if it weren't declared, never taking a parent's value, and `inherit`, `initial`, `unset`, `revert` and `revert-layer` work, under `:hover`, a media query or a nested selector too (a rule for each is compiled there, picked by the element's `data-i-kw`).
- **Built-in components:** `element`, `text`, `stack`, `button`, `input`, `select`, `textarea`, `list` and `if`. Run `irender components` for their props. `include`, `slot` and `else` are handled by the resolver; see below.
- **Cascade order:** theme variables → `i-base` layer (component defaults) → `i-instance` layer (the document's `style`). The document always wins.

### Theme

A document's `theme` sets design tokens (`$color.primary` in styles is `var(--color-primary)`), `modes` that override them under a variant (`dark`), `breakpoints` and `variants`. `options` are sets of overrides people choose between on the page: a palette, a corner radius, a density.

```yaml
theme:
  tokens: { color: { primary: "#4f46e5" } }
  options:
    palette:
      label: Colour
      default: indigo
      choices:
        indigo: { tokens: { color: { primary: "#4f46e5" } } }
        rose:
          label: Rose
          tokens: { color: { primary: "#e11d48" } }
          modes: { dark: { color: { primary: "#fb7185" } } }
```

- A choice applies through `data-theme-<option>` on `<html>` (`data-theme-palette="rose"`); its `modes` give its own values under a variant, so a palette has its own dark colours. A token a choice sets without a dark value keeps it in dark mode.
- The default choice (`default`, or the first) is part of the base tokens: a page with nothing chosen looks like it.
- A choice also applies to part of a page: `attrs: { data-theme-density: compact }` on a node makes everything inside it compact, and `data-theme-palette: zinc` there undoes a palette picked for the page. Each choice sets every token its option touches, and tokens computed from them again, so this works for the default choice too.
- The built-in `space.*` and `font.size.*` tokens follow `space.scale` and `font.scale` (`$space.md` is `calc(16px * var(--space-scale, 1))`), so a density or text-size option reaches styles that use them. Finer factors on top: `space.inset` (paddings), `space.gap` (gaps and margins), `size.control` (control heights), `size.icon` (icons) and `size.icon-stroke` (the icon kit's line width), all 1 by default; the built-in `button` and `input` paddings and a `stack`'s `gap` in px follow them. The built-in `button` and `input` also follow `border.width`, `radius.control` and `font.weight.medium` when a theme sets them (irender-ui-kit's options do).
- Springs for movement: `motion.ease.snappy`, `motion.ease.bounce` and `motion.ease.soft` are CSS `linear()` curves sampled from damped springs, and `motion.duration.*` the time each takes to settle (300ms, 500ms, 500ms); use them in pairs, `transition: "transform $motion.duration.bounce $motion.ease.bounce"`. `snappy` and `soft` don't overshoot (small things turning or sliding into place; large panels), `bounce` overshoots once by about 5% (things that land), except for readers who prefer less motion, for whom it's the no-overshoot curve (a `motion-reduce` mode). They're for movement, not fades or colours. A spring's shape is the same at any duration, so a longer one is a looser spring (`irender_core::theme::spring_easing` makes others). Browsers before 2023 (Chrome 113, Firefox 112, Safari 17.2) don't know `linear()` and drop the transition: the element moves at once.
- `radius.nested` (default `var(--radius-md)`) is the radius for a surface inside another; irender-ui-kit's `ui-card` sets it for what's inside (its radius less its padding), so `border-radius: $radius.nested` on a tile in a card follows the card's curve.
- Crossfading text: bound text on an element with `data-i-swap` (`attrs: { data-i-swap: "" }`) doesn't swap at once when its state changes. The old text stays where it was, hidden from screen readers, and fades out over the new one (180ms), and an element that takes its text's width moves to the new width on the `snappy` spring. It swaps at once on the first drawing, from or to empty text, under `prefers-reduced-motion` and with `--motion-scale: 0`. Meant for a few words that change on a click (Monthly → Lifetime, Claim → Claimed), not text that follows typing. The new text is wrapped in a `span` while the element shows it, and the old one is drawn by CSS, so `textContent` only ever holds the new text.
- Rolling numbers: bound text on an element with `data-i-roll` rolls like an odometer when it changes. Each digit that differs turns on its own wheel from the old digit to the new one, on the `soft` spring, a beat apart from the right; the rest changes at once. The texts are lined up from the right, so give numbers a fixed number of decimals. Screen readers and `textContent` get only the new text, and the element holds plain text again once the wheels stop. It changes at once to or from text without digits, and with less motion. Script can call `window.__irender.roll(el, text)`.
- Option and choice names use lowercase letters, digits and `-`. Mistakes are reported with their paths, like other theme errors.
- [irender-ui-kit](crates/irender-ui-kit/README.md#theme-options) ships options (palette, radius, density, text size, font) and `ui-theme-option`, which picks one, remembers it and applies it before the page shows. The [chart kit](crates/irender-chart-kit/README.md#theme) adds chart colour schemes. A document adds choices to these or options of its own.

### Language and interface text

`lang` is the document's language: the page's `<html lang>`, and the plural rules for its labels. `labels` gives the kits' fixed words (buttons, counts, empty and loading messages, what screen readers hear) in that language, keyed by the English. Keys a document doesn't give stay English.

```yaml
version: 1
lang: es
labels:
  "Rows per page": "Filas por página"
  "Page {page} of {pages}": "Página {page} de {pages}"
  "{n} results": { one: "{n} resultado", other: "{n} resultados" }
root: …
```

- `{name}` marks a value filled in; keep it in your text, anywhere in it.
- A count's key (one with `{n}`) takes plural forms, `{ one, other }`, plus `zero`, `two`, `few` or `many` where the language has them. The browser picks with `Intl.PluralRules` for `lang`, and the server follows the same rules for the common languages (English, French, Spanish, Portuguese, German, Italian, Dutch, Polish, Russian, Ukrainian, Czech, Arabic, Hebrew, Hindi, Japanese, Chinese, Korean and others; the rest as English). A single text is used for every count. The count is written in the language's way (`1.234` in German), on the server and in the browser alike.
- Every key, by kit and component, is in [the labels reference](skills/irender/references/labels.md), generated from the source by `tools/labels.py`.
- Dates and numbers aren't labels: they follow each component's `locale`, which defaults to `lang` (and without either, to the browser's).
- **Right to left.** A language written right to left (Arabic, Hebrew, Persian, Urdu, …) gives the page `dir="rtl"`: the kits' layouts mirror (sidebars, menus, tables, calendars, the order of things in a row), icons that point along the line turn round, and Left and Right swap in the keyboard and in dragging. Charts and flow diagrams keep their left-to-right geometry, and codes, shortcuts and counts such as `2 / 3` read left to right.
- A component reads a label with `cx.label("…")`, `cx.label_with("…", &[(name, value)])` or `cx.label_count(one, other, n)` on the server, and `window.__irender.label(text, vars)` in the browser (`[one, other]` for a count).

### Apps

`app` makes a document's pages an installable app:

```yaml
app:
  name: Field inspections
  shortName: Inspect
  themeColor: "#ffffff"
  themeColorDark: "#09090b"
  icon: { text: FI, background: "#1d4ed8" }     # or icons: [{ src, sizes, type, purpose }]
  shortcuts: [ { name: New, url: "./?new" } ]
  share: { url: "./new.html", accept: ["image/*"] }
  files: [ { url: "./", accept: { text/csv: [.csv] } } ]
  offline: { skip: [/api/], fallback: offline.html }
```

```sh
irender render app.yaml --ui-kit -o site/index.html
irender app app.yaml --dir site
```

- Each rendered page links the manifest, its colours and icons, and registers the service worker. `base` is where those are from the page (default `./`).
- `irender app` writes `manifest.webmanifest`, the icons (when they're made from letters) and `sw.js` into the folder of rendered pages. Run it last, each time they change: the service worker's version comes from what's in the folder.
- The service worker keeps the pages and files with the endings in `offline.files`, up to `offline.maxKb` each, and the libraries the pages load from jsDelivr (and `offline.also`). Pages come from the network when it answers in time, else from what's kept. Paths in `offline.skip` always go to the network.
- It's one app a folder, served over https (or localhost). An untrusted document can't be one.
- A server that renders pages as they're asked for has no folder to scan. It serves `irender_ui_kit::host_worker(&app, &also)` as `sw.js` and `app.manifest(lang, dir)` as `manifest.webmanifest`, at `base`: nothing is kept up front, pages come from the network (or from what's kept when it doesn't answer in time) and the rest is kept as it's used. `also` are other sites' files to keep, such as `irender_ui_kit::page_libraries(&html)` of a rendered page. Its version follows the app's settings and the crate's version.

  ```rust
  // GET /app/sw.js
  let js = irender_ui_kit::host_worker(ir.app.as_ref().unwrap(), &[]);
  // GET /app/manifest.webmanifest
  let manifest = ir.app.as_ref().unwrap().manifest(ir.labels.lang.as_deref(), ir.labels.dir());
  ```

## Form controls

`input`, `select` and `textarea` take `bind: <state key>` to keep a state value in sync both ways. The key may be a path into its value, so a form can edit an object kept in state, or fields that come from data: `bind: draft.customer`, `bind: "rows[{{ index }}].done"`, `bind: "values[{{ field.key }}]"` in a `list` over `fields`. Typing copies the objects on the way with that field changed (and makes them when missing), as `set_state` with a path does. The UI kit's `ui-input`, `ui-textarea`, `ui-select`, `ui-checkbox`, `ui-switch`, `ui-radio-group`, `ui-slider` and `ui-tags-input` take paths too; other components with scripts of their own (`ui-combobox`, `ui-date-picker`, …) take a key.

```json
{ "type": "select", "props": { "bind": "country", "placeholder": "Country",
  "options": [{ "value": "in", "label": "India" }, { "value": "de", "label": "Germany", "disabled": true }] } }
{ "type": "input", "props": { "type": "radio", "bind": "size", "value": "m" } }
{ "type": "input", "props": { "type": "checkbox", "bind": "gift" } }
{ "type": "textarea", "props": { "bind": "notes", "rows": 4 } }
```

- **`select`:** `options` is an array of plain values or `{ value, label, disabled }`. If it comes from server data, the options are fixed. If it reads `state`, the browser rebuilds them when the array changes and keeps the current choice. `placeholder` adds a first, empty option that shows while the key is empty. `multiple: true` makes it a list box where several can be picked (Ctrl or ⌘ and a click, Shift for a run); the key holds a list, of numbers when it held numbers, and has no placeholder.
- **Radios:** a bound radio needs a `value`. It is checked when the state equals that value, and choosing it writes the value. Radios bound to the same key share `name` automatically, so the browser keeps one checked.
- **Checkboxes:** a bound checkbox stores `true` / `false`.
- **While typing:** the browser doesn't set a field that has focus, so it doesn't fight the person typing. A field with `live: true` shows its key's value even then, keeping the caret as far from the end, so a value cleaned as it's typed shows at once: `watch: { handle: { action: set_state, key: handle, value: "{{ slug($event.value) }}" } }` with `{ type: input, props: { bind: handle, live: true } }`.
- **Without the built-in look:** `bare: true` on a `button`, `input`, `select` or `textarea` leaves out its border, padding, radius, colours and focus outline, for a page whose own classes style it; `engine.registry.bare_controls()` does that for every one.
- **Types:** the DOM holds option and radio values as text. If a key starts out as a number, choosing a radio or option keeps it a number, as a `number` input does. Otherwise it becomes a string.

### Generated values

A field whose value is made from others, such as a code like `INV-2026-0042` or a slug, is a `set_state` with an expression. Run it on `change` of the fields it's made from, or on `mount`:

```yaml
state: { region: north, seq: 42, day: "2026-03-04", code: "" }
# on the region's select, the sequence's input and the date's input:
on:
  change: { action: set_state, key: code, value: "{{ upper(slice(region, 0, 3)) + '-' + date(day, 'YYYY') + '-' + pad(seq, 4) }}" }
# NOR-2026-0042
```

To show it without storing it, put the expression in the text itself: `"{{ 'INV-' + pad(seq, 4) }}"` updates as `seq` changes.

To start a field at today's date, set it on `mount`: `on: { mount: { action: set_state, key: issued, value: "{{ today() }}" } }`.

When part of it comes from the server, such as the next number in a sequence, fetch it with `submit` and `into`, then build the value from the answer. `submit` finishes before the next action runs:

```yaml
on:
  change:
    - { action: submit, endpoint: /api/next-number, method: GET, body: { region: "{{ region }}" }, into: next }
    - { action: set_state, key: code, value: "{{ next.number ? upper(region) + '-' + pad(next.number, 5) : '' }}" }
```

An API that wants something other than an object, such as a bulk update that takes a bare list, gets `body` as one expression, sent as it is:

```yaml
on:
  click: { action: submit, endpoint: /api/items/bulk, method: PATCH, body: "{{ rows }}" }
```

`body: { rows: "{{ rows }}" }` would send `{ "rows": [...] }` instead. A list written out works too, its `{{ }}` filled in: `body: [{ id: "{{ item.id }}", quantity: 1 }]`.

A failed request still stores its answer in `next`, so test for the field you need, as above. A number that must be unique (an invoice number) is only a preview in the browser: two people can open the form at once. Have the server take or confirm the number when the form is saved, and show what it answers. Where the format itself is the server's business, have it answer the finished value (`{{ next.code }}`).

Rows imported from a spreadsheet get theirs with `value` on a `ui-import` field, worked out for each row from its other fields and `_index` (its place in the file), and `default` for an empty cell: `{ field: code, value: "{{ upper(region) + '-' + pad(_index + 1, 4) }}" }`. See the UI kit's Import.

## Dynamic content

Parts of a page can come from API calls or other runtime work in four ways. Pick by *when* the data is known.

| known when | use |
|---|---|
| the request comes in | server `data`: `engine.render(&ir, &data)`. `{{ path }}`, `list` and `if` read it, and so can `state`'s starting values (below). The document is loaded once and reused. |
| the document is loaded | `include` fragments built by your code (below), or build the whole `Document` in code and call `engine.resolve(&doc)`. |
| after the page loads, in the browser | `submit` with `into` stores a JSON response in `state`. Text, attributes, `if` and `list` that use that key update. |
| the page opens | `on: { mount: … }` runs actions as soon as an element appears. |

### `if`

```json
{ "type": "if", "props": { "when": "{{ user.admin }}" }, "children": [ … ] }
```

It renders its children only when `when` is truthy, and adds no element of its own. A condition that only reads server `data` is decided on the server and leaves nothing behind. A condition that reads `state` puts the content between two empty `<template>` markers, and the runtime moves it in and out of the page as the condition changes. The markers are valid anywhere, including inside `<table>` and `<ul>`. Hidden content keeps its DOM nodes, so input values and listeners survive being hidden. Note that the markers count as siblings for `:first-child` / `:nth-child`.

An `else` right after an `if` renders its children when the `if` doesn't. Give it a `when` to make it an else-if, and chain as many as you like; a plain `else` ends the chain:

```json
{ "type": "if", "props": { "when": "{{ n > 2 }}" }, "children": [ … ] },
{ "type": "else", "props": { "when": "{{ n > 0 }}" }, "children": [ … ] },
{ "type": "else", "children": [ … ] }
```

The resolver turns each `else` into an `if` whose condition is that no earlier branch matched, so it behaves exactly like one, including updating live when a condition reads `state`. An `else` takes only `when` and children, and must directly follow an `if` or an `else` with `when`.

### Lists that change in the browser

When `items` reads `state`, `list` also writes its children once into a `<template>` as its first child. When the array changes, the runtime rebuilds every item from that template. The server still renders the initial items, so the page is complete without JavaScript.

```json
{ "version": 1,
  "state": { "results": [], "loading": false },
  "root": { "type": "stack", "children": [
    { "type": "element",
      "on": { "mount": [
        { "action": "set_state", "key": "loading", "value": true },
        { "action": "submit", "method": "GET", "endpoint": "/api/search", "into": "results" },
        { "action": "set_state", "key": "loading", "value": false } ] } },
    { "type": "if", "props": { "when": "{{ loading }}" },
      "children": [{ "type": "text", "props": { "value": "Loading…" } }] },
    { "type": "list", "props": { "items": "{{ results }}", "as": "r", "tag": "ul" },
      "children": [{ "type": "text", "props": { "tag": "li", "value": "{{ r.title }}" },
                     "on": { "click": { "action": "call", "name": "open", "args": { "id": "{{ r.id }}" } } } }] } ] } }
```

Inside a rebuilt item, `item` and `index` (or your `as` / `index` names) are known only in the browser. They work in everything that updates live: text, attributes, classes, `{{ }}` style values, `if`, nested `list` and action arguments. Props that a component reads once on the server, such as `tag`, `variant` or `type`, cannot depend on them. Actions in a list run one after another, and `submit` waits for its response, so `loading` flags work as shown above.

Without a `key`, every item is rebuilt when the array changes, so focus and typed input inside an item are lost. Give `list` a `key` (e.g. `"key": "{{ r.id }}"`) and an item whose key is still in the new array keeps its DOM nodes: input values, focus and hidden `if` content survive, `mount` doesn't run again, and only text and attributes that read the item or `index` update. Items are moved only when they're out of order. Keys should be unique; a repeated key reuses one old item per occurrence. A keyed list's server-rendered items are replaced by template items when the page starts, because the server baked their values into plain HTML.

### State that starts from server data

A `state` value with `{{ }}` in it is filled in from the render data when the page renders, so a page can start from a record it edits, or a setting the server knows (a cookie): `state: { rail: "{{ collapsed }}", draft: { name: "{{ customer.name }}", tags: "{{ customer.tags }}" } }`. Those expressions read the data only, even a name a state key shares: `have: "{{ have || range(0) }}"` starts `have` from the data's `have`. State isn't there yet, so a plain state value can't be read, and `$event` is an error. After that the key is ordinary state.

### The page's own events, and watching state

A document's own `on` runs actions for the page as a whole: `mount` (once, after the first update), `visible` and `hidden` (the tab shown again, or hidden), `online` and `offline`, and `keydown` and `keyup`, the page's keys wherever the focus is (`$event.key`): `keydown: { action: set_state, key: rail, value: "{{ !rail }}", when: "{{ $event.key == '[' }}" }`. `watch` runs actions when a state key changes, whatever changed it (a control, an action, a component writing its key, the host), with `$event` as `{ key, value, previous }`. A watch that keeps changing what it watches stops after 16 rounds.

```yaml
state: { orders: [], count: 0 }
on:
  visible: { action: submit, method: GET, endpoint: /api/orders, into: orders }
  online: { action: submit, method: GET, endpoint: /api/orders, into: orders }
watch:
  orders:
    action: set_state
    key: toast
    value: { title: "{{ count($event.value) - count($event.previous) }} new orders" }
    when: "{{ count($event.value) > count($event.previous) }}"
```

### State kept between visits, and in the address

`remember` keeps state keys in the browser (`localStorage`) and puts them back when a page with them opens, before its first update (the server's first drawing still shows the defaults, for a moment). Pages of one site that remember a key share it. `url` keeps keys in the address's hash: a link with `#section=B` opens the page with it, each change is a step that Back goes back over (changes close together, such as typing, replace the last), and Back and Forward set the keys. A string key's value is its text there, any other is JSON; a key at its default is left out, and a link to a place on the page (`#faq`, with no `=`) leaves the keys as they are. Both take keys declared in `state`. A document rendered with `Engine::untrusted()` can use neither, nor `push.subscribe` / `push.unsubscribe`: the browser's storage, the address and the push subscription are the site's and the host page's, not a piece of it.

```yaml
state: { section: A, density: comfortable }
remember: [section, density]
url: [section]
```

### Downloads

A browser keeps a link's `download` name only for a file on the page's own site. For one on another (a signed storage address, a CDN) it ignores it and opens the file, which for a PDF or a picture means leaving the page. So the runtime saves such files itself:

- **The `download` action** fetches `url` and saves what comes back as `name` (default: the name the server gives in `Content-Disposition`, else the last part of the address). `headers` are sent with it; `defaults.submit.headers` aren't, since the file may be on another site. It fires `irender:downloaded` (`{ url, name }`). If the file can't be read from the page (the site doesn't allow yours, CORS, or there's no connection), it fires `irender:error` and opens `url` in a new tab instead, as a link would. An error answer (404, 403) fires `irender:error` and isn't opened, since the tab would only show the error.
- **`on_success` and `on_error`** run after it, with `response` in scope: `{ ok, status, name, error, opened }`. `name` is what it was saved as; `status` is 0 when the file couldn't be read, and then `opened` is true (it went to a new tab). `defaults.submit.on_error` isn't added: it's for `submit`.

  ```yaml
  - type: button
    props: { label: Download }
    on:
      click:
        action: download
        url: "{{ row.attachmentPath }}"
        name: "{{ row.attachmentName }}"
        on_success: { action: set_state, key: toast, value: { title: "Saved {{ response.name }}" } }
        on_error:
          action: set_state
          key: toast
          value: { title: "{{ response.opened ? 'Opened in a new tab' : 'Download failed (' + response.status + ')' }}" }
  ```
- **Links with `download`** to another site (`https:` or `http:`) are saved the same way when clicked, the kits' download links among them. One that can't be read is followed as before, so nothing that worked stops working. Links on the page's own site and `blob:` links are left to the browser, and so are clicks with a modifier key (a new tab) and links marked `data-i-plain`.
- **`contentUrl`** on `ui-file-upload`, `ui-file-browser`, `ui-pdf` and a `ui-lightbox` picture gives the address a file is read and saved from, when its own address can't be read from the page.
- **Reading needs the other site's say-so.** Fetching a file from another site needs that site to allow yours (CORS). Where it doesn't, there are two ways to keep the name: an address on your own site that sends the file on (a route on your server), or a signed address that names it (S3's and GCS's `response-content-disposition=attachment; filename="…"`), which saves under that name even when followed.

### `mount` actions

`on: { mount: … }` runs when the element first appears: at page start, or when an `if` shows it or a list rebuilds it. A server-rendered element mounts once. The name doesn't clash with `<img>`'s native `load` event, which still works through `on: { load: … }`.

### `include`

```json
{ "version": 1,
  "fragments": { "card": { "type": "stack", "children": [ { "type": "text", "props": { "value": "{{ item.name }}" } } ] } },
  "root": { "type": "list", "props": { "items": "{{ products }}" },
            "children": [{ "type": "include", "props": { "name": "card" } }] } }
```

An `include` node is replaced by its fragment when the document is loaded. The fragment is validated like the rest of the document, with paths such as `root.children[0]@card.props.value`, and it sees the scope it's included in. Fragments are looked up in the document's `fragments` first, then in `engine.fragments`:

```rust
use irender_core::{FragmentDir, NodeSpec};

engine.fragments = Some(Arc::new(FragmentDir("ui/fragments".into())));   // <name>.json / .yaml; CLI: --fragments DIR
// or build them from anything known at load time:
engine.fragments = Some(Arc::new(move |name: &str| -> Result<Option<NodeSpec>, String> {
    match name {
        "promo" => Ok(Some(serde_json::from_value(fetch_promo_config()?).map_err(|e| e.to_string())?)),
        _ => Ok(None),
    }
}));
```

`include` takes `props.name`, which must be a fixed name, optionally `props.with`, and children for the fragment's `slot` (below). An error from your source is reported at the include's path. Cycles are rejected, and nesting, including fragments, is limited to `MAX_DEPTH` (64) levels. Fragments are expanded at load time, so a fragment that changes per request means loading per request. Loading costs tens of µs for typical documents (see Performance). Cache the `Ir` per fragment version if that matters.

#### Parameters

`with` passes values into the fragment, so one fragment serves different data:

```yaml
fragments:
  stat:
    type: stack
    children:
      - { type: text, props: { value: "{{ label }}" } }
      - { type: text, props: { value: "{{ value }}" }, style: { color: "{{ tone }}" } }
root:
  type: stack
  children:
    - { type: include, props: { name: stat, with: { label: Revenue, value: "{{ totals.revenue }}", tone: $color.primary } } }
    - { type: include, props: { name: stat, with: { label: In cart, value: "{{ cart.length }}", tone: green } } }
```

A parameter is substituted into the fragment's expressions when the document loads. Inside the fragment above, `{{ value }}` becomes the caller's `{{ totals.revenue }}`, so it behaves exactly as if written in place:
- Server data is filled in on the server.
- An argument that reads state, like `{{ cart.length }}`, keeps updating in the browser.
- An `item` from a list, including one the browser rebuilds, still resolves.

Literal arguments stay literal, so the usual checks apply to them: prop types, `bind` keys, URL policy, and CSS tokens and values. A parameter that is a path or a literal object can be read further (`{{ user.name }}` with `with: { user: "{{ order.customer }}" }`); a computed one (`"{{ a + b }}"`) can't.

Names the fragment uses but no `with` passes are looked up at render time as usual, so fragments can still read the scope they're included in. Defaults are expressions: `{{ size || 'md' }}`. A parameter the fragment never uses gives a warning, which catches typos. A `list` inside the fragment whose `item` or `index` name matches a parameter is an error, since it would hide the parameter.

#### Wrapping content: `slot`

A fragment can wrap content the includer gives it, such as a layout, a card or a field around its control: a `{ type: slot }` among its children is where the include's children go.

```yaml
fragments:
  field:
    type: element
    props: { tag: label }
    class: [field]
    children:
      - { type: text, props: { value: "{{ label }}" }, class: [field-label] }
      - { type: slot }
      - { type: text, props: { value: "{{ hint }}" }, class: [field-hint] }
root:
  type: include
  props: { name: field, with: { label: Email, hint: "We'll write to it." } }
  children:
    - { type: input, props: { bind: email, type: email } }
```

The children are resolved where they were written: they see the includer's parameters, not the fragment's, and a `slot` among them is the includer's own (so layouts nest). A fragment has one `slot`; children given to a fragment without one, or a `slot` outside a fragment, are errors.

## Policies

`Engine::new()` trusts the document. `Engine::untrusted()` (or `--untrusted` in the CLI) is for user- or LLM-written configs. It blocks `on*` attributes, URLs other than relative, `http(s)`, `mailto` and `tel`, dangerous tags and CSS `expression()`. A trusted document may use other URLs (`data:`, `blob:`), but neither policy lets a `javascript:` or `vbscript:` URL (or CSS `expression()`) through, from the document or its data: one in render data, a user's own link, would run as the page. `Policy { allow_script_urls: true, ..Policy::trusted() }` allows them; the browser still never lets a bound one through. CSS values that could break out of their declaration are always rejected. So are `data-i-*` attributes, which the runtime reads its bindings and actions from. Frames are among the blocked tags; `Policy::untrusted().with_sandboxed_frames()` (`--untrusted --sandboxed-frames`) lets the UI kit's `ui-iframe` show an `https:` page in a sandbox the document can't widen, while a plain `iframe` stays refused; `with_frame_sites(["maps.example.com", "*.example.org"])` (`--frame-site`, repeatable) shows only those sites. An address from state is checked as it's drawn and again in the browser each time it changes.

lightningcss reports unknown CSS properties and invalid values as **warnings**, because it doesn't know every valid property. Standard properties it doesn't model, such as `border-collapse`, `float` or `pointer-events`, are on an allowlist in `irender-style/src/validate.rs`. Their names are accepted, but their values aren't checked. Use `strict_css` (`--strict-css` in the CLI) to make them errors.

## Performance

```sh
cargo bench -p irender-html                                  # criterion; filter with: -- render/table
cargo bench -p irender-html --features parallel              # adds render/html_parallel/*
cargo run --release -p irender-cli -- render doc.json --data data.json --repeat 200 -o out.html
```

`--timings` / `--repeat N` print parse, resolve, render and serialize times for your own document. Load (parse + resolve) is meant to happen once per document change. Render happens per request.

Results on an Apple M4 Pro, release build (measured 2026-11-24):

| fixture | load | render | per element | render, parallel |
|---|---|---|---|---|
| product example (17 elements) | 78 µs | 57 µs | ~3.4 µs | — |
| table, 100 rows (~500 elements) | 32 µs | 438 µs | ~0.88 µs | 206 µs |
| table, 1000 rows (~5000 elements) | 33 µs | 4.28 ms | ~0.86 µs | 1.13 ms |
| 1000 cards with unique styles (~2000 elements) | 5.4 ms | 3.02 ms | ~1.5 µs | — |
| 50 nested levels | 104 µs | 24 µs | ~0.48 µs | — |

**Load** is parse + resolve + CSS validation. **Render, parallel** uses `parallel_min_items = Some(64)`; "—" means the document has no list that large, so it renders on one thread with no overhead.

What keeps rendering fast:
- **Styles are cached by content.** A style block already compiled in this render costs one hash and one comparison (~0.3 µs instead of ~1.4 µs). Built-in components' default styles are built once per process.
- **Browser data is written straight to the output.** Bindings and actions are folded and serialized directly into the HTML, without building intermediate JSON values.
- **Elements borrow from the node.** An element borrows its node's attributes, classes, styles and actions instead of copying them.

`--minify` costs about as much as rendering a small page and saves ~17% of the CSS.

## Scripts and styles as files

By default a page carries everything it needs: the runtime, each component's script and the kits' page-level CSS are written into it. That's most of a page's size: across the example blocks, about 56% of the HTML is script and 29% CSS, sent again with every page. With `assets` set, a page links them as files under that URL instead, and a browser reads each once for every page:

```rust
let engine = Engine { assets: Some("/irender/".into()), ..Engine::new() };  // CLI: --assets assets/
let page = engine.render(&ir, &data)?;   // links /irender/ui-chart.3f9a0c21d4b7e865.js, …

// The route for /irender/{file}:
match engine.asset(&file) {
    Some(a) => (a.content_type(), "public, max-age=31536000, immutable", a.text().to_string()),
    None => /* 404 */,
}
```

- **Every server can serve every file.** The kits declare their scripts and styles on the `Registry` (`Registry::script`, `Registry::style`), so an instance that hasn't rendered a page with a chart still serves the chart's script. `Engine::all_assets` lists them all, e.g. to put on a CDN when the app starts.
- **File names change with their content** (`name.<hash>.js`), so they can be cached for good and a new release never serves an old file.
- **Same page, fewer bytes.** The stylesheet put back together with the linked files between is the same stylesheet (but for the theme's file, whose colour-scheme rules follow the toggle by themselves, below), scripts run in the same order (early scripts stay blocking, before the content), and a page renders the same DOM in the browser. A script or style a component adds without declaring it, such as your own component's, stays in the page.
- **The theme's variables are a file too, once declared.** A host merges the kits' presets into every document (`apply_theme`), so it knows the theme most pages end up with: declare it with `Registry::theme("theme", &theme)`, and a page whose theme is that one links `theme.<hash>.css` instead of carrying its variables (`--assets` declares the kits' own). A document with a theme of its own still carries its variables. In the file, the dark and light modes follow the theme toggle by themselves (on the root's `data-theme`), as the toggle's script can't rewrite a stylesheet from another origin, or one beside a page opened from disk.

  ```rust
  let mut doc = irender_core::parse(r#"{ "version": 1, "root": { "type": "element" } }"#, Format::Json)?;
  irender_ui_kit::apply_theme(&mut doc);     // and each other kit's, as for every document
  engine.registry.theme("theme", &Theme::resolve(&doc.theme, &mut Diagnostics::default()));
  ```
- **What's left in the page** is the markup, the state and the components' default styles, which are worked out as the page renders: across the example blocks they're about 32 KB a page, and pages share little of them.

Across the 76 example blocks, the average page goes from 269 KB to 130 KB (52% smaller), and from 57 KB to 14 KB gzipped (75% smaller). The theme as a file takes another 37 KB off: across the 79 blocks with the UI, chart, flow, map, markdown and icon kits, from 107 KB to 70 KB a page (35% smaller), 13.0 KB to 9.4 KB gzipped (27%); 78 of them link it, and so do the UI kit gallery and the examples index. `--assets` with a relative URL also writes the files a page links beside `--out`. Pages from `Engine::render_embedded` always carry everything, as their scripts must be in them.

With an installable app (`app`), put the files under the app's scope (`/app/irender/` for an app at `/app/`): the service worker keeps them as it keeps anything else it fetches there, so a page works offline once it has been opened. Files outside the scope aren't kept, and a page kept for offline use but never opened doesn't have its files yet.

Linking costs nothing measurable per render (dashboard-01: about 11.4 ms either way, 2026-11-30). A first visit waits for the early scripts' file before the page is shown, where it had them inline; every page after that has them cached.

## Observability

**Render stats.** With `stats` on, each render counts what it did, in `Page::stats`: the tree as rendered (lists and conditions expanded against the data), and for each component kind its count, the markup it wrote itself and with its children, and the time it took. It also gives the page's markup, CSS, script and state bytes, as `Page::fragment` writes them:

```rust
let engine = Engine { stats: true, ..Engine::new() };  // CLI: --stats
let page = engine.render(&ir, &data)?;
let stats = page.stats.as_ref().unwrap();
println!("{} nodes, {} B markup, {} B css, {} B script", stats.nodes_rendered, stats.markup_bytes, stats.css_bytes, stats.script_bytes);
for (kind, k) in stats.kinds_by_bytes().iter().take(5) {
    println!("{kind}: {} × {} B own, {:?}", k.count, k.bytes, k.time);
}
```

Each kind's own bytes add up to the page's markup. With `assets`, `linked_bytes` is the size of the files the page links. Off by default; on, a render takes about 3% longer. The times are zero on `wasm32-unknown-unknown`, which has no clock.

**Tracing spans.** The `tracing` feature on `irender-html` emits [`tracing`](https://docs.rs/tracing) spans, so a host with `tracing-opentelemetry` (or any subscriber) sees a render as a flame graph. iRender depends on no exporter.

| span | level | fields |
|---|---|---|
| `irender.parse` | debug | `bytes` |
| `irender.resolve` | debug | |
| `irender.resolve.theme` | debug | theme and labels |
| `irender.resolve.tree` | debug | fragments expanded and nodes checked, in one pass |
| `irender.resolve.css` | debug | CSS validation (`lightningcss`) |
| `irender.render` | debug | `embedded` |
| `irender.render.tree` | debug | the nodes |
| `irender.render.css` | debug | the stylesheet |
| `irender.render.minify` | debug | with `minify` |
| `irender.render.node` | trace | `kind`, `path` (`root.children[1]`), one per node rendered |

**Browser timings.** With `marks` on (`--marks`), the runtime records its start on the browser's Performance timeline, where DevTools shows it and a browser OpenTelemetry SDK's user-timing instrumentation sends it with no further code:

| measure | from, to |
|---|---|
| `irender:mount` | a root's start, until its first update is done |
| `irender:state`, `irender:wire`, `irender:update` | in it: reading the state, starting the components' scripts and bindings, the first update |
| `irender:behavior:<name>` | one component's script starting (`detail.id` is the element's `id`) |
| `irender:chart:init` | a chart's script starting, until the chart is drawn (ECharts loaded included) |
| `irender:twin:ready` | a 3D view's script starting, until its models are in |

A component's own script can add one with `api.measure("<what>")`, measured from its start, once per element. Off, the runtime measures nothing. On dashboard-01 in Chrome (2026-11-30): `irender:mount` 9 ms, each of its 41 scripts under 2 ms, the chart drawn after 149 ms.

A page has hundreds of nodes, so keep `irender.render.node` for looking into one page (`irender_html=trace`) and use `stats` for every request. With no subscriber interested, a span is one check of a static: dashboard-01 renders in the same time with the feature on as off (about 11.5 ms either way, 2026-11-29).

Documents can nest at most ~60 UI levels, and at most 64 counting included fragments. Deeper input is rejected with a located error, which stops hostile input from overflowing the stack.

## Concurrency

**Across requests.** `Engine` and `Ir` are `Send + Sync` (checked at compile time), and `Engine::render` takes `&self` and `&Ir`. Load a document once and render it from any number of threads or async tasks without locks:

```rust
let engine = Arc::new(Engine::new());
let ir = Arc::new(engine.load(src, Format::Json)?);
// in each request handler:
let page = engine.render(&ir, &request_data)?;
```

**Within one page.** With the `parallel` feature, lists with at least `parallel_min_items` items render in chunks on rayon's thread pool:

```rust
let engine = Engine { parallel_min_items: Some(64), ..Engine::new() };  // CLI: --parallel 64
```

The output is byte-identical to a single-thread render, and the first error in document order is reported. This lowers the latency of a large page but uses slightly more total CPU. On a server that is already busy, every core is serving some request, so parallel rendering is off by default. Turn it on when large pages are rare and their latency matters, such as reports, exports or admin tables.

## Features

| crate | feature | default | effect |
|---|---|---|---|
| `irender-core` | `yaml` | yes | Accept `.yaml` / `.yml` documents (read with `serde_norway`). |
| `irender-core` | `time-zones` | no | `date` in a named zone (`Asia/Kolkata`) on the server too, from a bundled zone database (`jiff`). |
| `irender-html` | `time-zones` | no | Forwards to `irender-core`'s. |
| `irender-style` | `lightningcss` | yes | Validate CSS declarations and allow `--minify`. |
| `irender-html` | `lightningcss`, `yaml` | yes | Forward to the crates above. |
| `irender-html` | `parallel` | no | Parallel list rendering (`rayon`). The CLI enables it. |
| `irender-html` | `tracing` | no | `tracing` spans around loading and rendering, and per node (see Observability). Turns on `irender-core`'s. |
| `irender-core` | `tracing` | no | `tracing` spans around resolving. |

## Tests

```sh
cargo test                                            # everything (the CLI enables `parallel`, so its tests run too)
cargo test -p irender-html                               # renderer without `parallel`
cargo test -p irender-html --features parallel           # renderer with `parallel`
cargo test -p irender-html --test browser -- --ignored   # drives the example in headless Chrome (CHROME=… to override)
```

The browser tests run in WebKit and Firefox too, through a stand-in for Chrome built on Playwright:

```sh
npm ci --prefix tools/playwright && npx --prefix tools/playwright playwright-core install webkit firefox
BROWSER=webkit CHROME=$PWD/tools/playwright/dump-dom.js cargo test --workspace --test browser -- --ignored   # or BROWSER=firefox
```

| suite | covers |
|---|---|
| `irender-core` unit tests + `tests/core.rs` | expressions and type conversions, error paths, JSON vs YAML, prop/style/action/theme validation, untrusted policy, warnings |
| `irender-style` unit tests + `tests/compile.rs` | nesting, selector variants, dynamic values, layer order, dark-mode variables, cache, pinned class names |
| `irender-html/tests/components.rs` | every built-in, `if` markers and `else` chains, list item templates, `include` (scope, sources, cycles, depth, `FragmentDir`), which values update live, actions, URL and `</script>` safety, deterministic output, custom components, rendering from many threads, parallel output identical to sequential |
| `irender-html/tests/runtime_parity.rs` | the browser runtime has its own copy of the expression evaluator; ~90 expressions run through both (Rust, and JS via `node`), and any disagreement fails. Skips with a message if `node` isn't installed. |
| `irender-html/tests/browser.rs` | opt-in, needs Chrome: clicks, types and checks the DOM of the product example; toggles `if` blocks, rebuilds lists from state, runs item-scoped and `mount` actions; binds radios, checkboxes, selects (with options from state) and textareas |

## Custom components

```rust
use irender_html::{Component, Engine, RenderCx, RenderError};
use irender_core::{ComponentInfo, Node, PropDef, PropKind};

struct Badge;
impl Component for Badge {
    fn name(&self) -> &'static str { "badge" }
    fn info(&self) -> ComponentInfo {
        const PROPS: &[PropDef] = &[PropDef::new("text", PropKind::Any, "").required()];
        ComponentInfo { doc: "A badge", props: PROPS, parts: &[], children: false, open_props: false }
    }
    fn render(&self, node: &Node, cx: &mut RenderCx<'_>) -> Result<(), RenderError> {
        let mut el = cx.element("span", node);
        if let Some(text) = node.prop("text") {
            el.text(text);
        }
        cx.open(&el, node)?;
        cx.close("span");
        Ok(())
    }
}

let mut engine = Engine::new();
engine.registry.register(Badge);
```

### Page-level CSS and client behaviours

A component that needs more than per-element styles and the built-in actions can add two kinds of page-level code. Both take `&'static str`, so they come from component code and never from a document:

- `cx.global_css(name, css)` adds a rule such as `@keyframes` once per page, however many instances ask for it.
- `cx.global_js(name, js)` adds a client behaviour's script once per page. `el.behavior(name, config)` marks an element for it. The runtime starts the behaviour on each marked element, including ones an `if` or a rebuilt list inserts later, and calls its `update` after every state change:

```js
(window.__irenderBehaviors ||= {})["counter"] = (el, api) => {
  // api.config (from `behavior`), api.state, api.set(key, value), api.emit(event, detail)
  el.addEventListener("click", () => api.set("n", api.state.n + api.config.step));
  return { update(state) { el.textContent = state.n; } };
};
```

- **A component that keeps a `bind`:** give its prop `PropKind::StatePath` and call `el.bind_behavior(&cx.bound(node, "bind")?)`; the script reads the value with `api.bound()` and writes it with `api.write(value)`, so the document can bind a key or a path into one (`draft.tags`, `"rows[{{ index }}].tags"`), in a list the browser rebuilds too.
- **Large configs:** a config travels in its element's `data-i-xc` attribute, escaped. With `engine.configs_aside = Some(4096)`, each config of at least that many bytes goes into one `<script type="application/json" data-i-configs>` beside the page's state instead (the same config twice is written once), and the element names it. `Page::fragment`, `Page::document` and `Page::embedded` write the script; a host writing a page from its parts writes `Page::configs_json()` inside the root.

#### A large interactive editor

Something like a form builder (drag and drop, undo, a draft that's a nested tree, a live preview) is past what state and actions should say; write it as one component whose script draws its own part of the page. What works well:

- Server work stays in Rust: the component's `render` writes the first drawing (so the page shows something before the script starts) and passes everything the script needs in its config: the record, the catalogue, the user's role.
- The script keeps its own model, draws from it into its element, and puts only what the rest of the page shows into state with `api.set` (a dirty flag, a title). `update(state)` hears changes the page makes.
- Saving goes to the host's endpoints with `fetch`, the same ones the page's `submit`s use; or `api.emit` an event and let the document's `on` actions submit it, so the policy's checks and `defaults.submit` still apply.
- Redrawing by replacing `innerHTML` loses focus, the caret and scroll positions. Keep the element's own nodes and patch them (match children by a key, update attributes and text in place), or draw each part once and change only what changed.

### The page from a host script

A host's own script can read and change a page's state: `root.__irender.state` is the state now, and `root.__irender.set(key, value)` changes a key as an action would (bindings, `watch` and `remember` follow), where `root` is the page's `[data-i-root]` element. `window.__irender.mount(element)` starts a root added later, such as an embedded page. A host that needs a page-wide shortcut or Escape handling can usually say it in the document instead, with the page's own `keydown`.

### Styling with your own stylesheet

A design system or utility-class stylesheet (Tailwind, say) can style a document through `class`. Things to know:

- iRender's CSS is in cascade layers, `i-base` (components' defaults) then `i-instance` (the document's `style`). Unlayered CSS beats every layer, and among layers the order they're first declared decides, so declare yours first, in a stylesheet before the page's own `<style>`, to put iRender's where you want them: `@layer reset, i-base, components, utilities, i-instance;` puts a reset under the built-in look and utilities over it.
- Built-in controls have a look of their own in `i-base` (a border, padding, a focus outline). `bare: true` on a control, or `engine.registry.bare_controls()` for all of them, leaves it out, so only your classes style it.
- A build that finds class names by reading files finds them in the documents if every class item is written out whole and quoted (`class: ["px-4", "md:flex"]`): one made by joining text in an expression (`"{{ 'text-' + tone }}"`) is never seen, so write each one out (`"{{ tone == 'red' ? 'text-red-600' : 'text-gray-600' }}"`).

- `cx.early_js(name, js)` adds a script once per page that runs right after the page's `<style>`, before any content is shown. Use it only for what must happen before the first paint. `ui-theme-toggle` uses it to apply a stored colour scheme without a flash.
- `registry.early_js(name, js)` adds such a script to every page rendered with that registry, whatever components it uses. A kit uses it for a setting that covers the whole page: `irender-ui-kit` applies the colour scheme chosen with `ui-theme-toggle` on every page, with a toggle on it or not.

Documents can't mark elements themselves: `data-i-*` attributes are reserved. `irender-ui-kit`'s `ui-combobox` is built this way.

### Passing values to nested components

- `cx.with_context(name, value, f)` makes a `Val` available to the components rendered inside `f`, and `cx.context(name)` reads the innermost one. Documents can't read or set it. A value that depends on an item only the browser knows stays a template, so a dialog can hand its id to the close buttons inside it, even in a list the browser rebuilds.
- `cx.scope_key()` tells the items of a server-rendered list apart, for element ids. Inside a list the browser rebuilds, `cx.client_key()` is a template of the surrounding list indexes (`{{ index }}`) to add as well.

## License

[Apache License, Version 2.0](LICENSE-APACHE).
