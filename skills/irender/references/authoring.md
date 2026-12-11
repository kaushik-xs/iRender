# Writing iRender documents

iRender renders UI from a JSON or YAML document. This page is the compact set of rules for writing one that validates on the first try. Component props are in `components.md`; each kit's details are in its own file.

## Document

```yaml
version: 1
lang: es                                                # optional: the page's language
labels: { "Rows per page": "Filas por página" }         # optional: the kits' interface text, by its English
theme: { tokens: { color: { primary: "#4f46e5" } } }   # optional
state: { count: 0, tab: overview, results: [] }         # optional: browser state, every key you read or set
on: { visible: { action: submit, method: GET, endpoint: /api/r, into: results } }  # optional: the page's own events
watch: { tab: { action: set_state, key: count, value: 0 } }   # optional: actions when a state key changes
remember: [tab]                                         # optional: keys kept in the browser between visits
url: [tab]                                              # optional: keys kept in the address's hash (#tab=…)
fragments: { card: { type: stack, children: [] } }      # optional: reusable subtrees
root: { type: stack, children: [] }                     # required: one node
```

These, and `app` for an installable app, are the only top-level keys. The page's own `on` takes `mount`, `visible` and `hidden` (the tab shown or hidden), `online` and `offline`. `watch` runs when its key changes, whatever changed it, with `$event` = `{ key, value, previous }`. `remember`, `url` and `watch` name keys declared in `state`. Unknown keys are errors. For a page in another language, set `lang` and give `labels` for the kits' fixed words: [labels.md](labels.md) lists every key, and `{ one, other }` gives a count's plural forms.

## Node

```yaml
type: button                 # required: a component name
props: { label: Save }       # the component's props (see components.md); typed and validated
attrs: { id: save, aria-label: Save }   # any HTML attribute; wins over the component's own
class: [cta]                 # extra class names
style: { padding: 12px 20px, ":hover": { opacity: 0.9 }, "@md": { padding: 16 } }
parts: { label: { style: { font-weight: 600 } } }   # style a component's inner elements (names in components.md)
on: { click: { action: set_state, key: count, value: "{{ count + 1 }}" } }
children: []
```

Only these eight keys exist on a node. Components that say `children: no` take none.

## Built-in components (always available)

`element` (any tag via `props.tag`), `text`, `stack`, `button`, `input`, `select`, `textarea`, `list`, `if`, plus `else` and `include`, which the loader resolves.

| kit | flag | adds |
|---|---|---|
| ui-kit | `--ui-kit` | `ui-*` components in the style of shadcn/ui, and a theme with dark mode and theme options |
| chart-kit | `--chart-kit` | `ui-chart`, `ui-sparkline`, `ui-live-data` (Apache ECharts) |
| flow-kit | `--flow-kit` | `ui-flow` and its `ui-flow-*` templates: node-and-edge diagrams |
| icon-kit | `--icon-kit` | `ui-icon`, and icon names in `icon` props of ui-kit components |

Prefer ui-kit components over hand-styled `element`s whenever a kit is in use. They are accessible, themed and dark-mode aware.

## Expressions

Any string may contain `{{ … }}`.

- **Grammar:** paths (`user.name`, `items[0]`, `row['first-name']`, `cart.length`), string, number, boolean and `null` literals, arithmetic `+ - * / %`, comparisons `== != < <= > >=`, `&& || !`, `a ? b : c` and parentheses.
- **Functions:** only these.
  - Numbers and sets: `range(n)` / `range(start, end)`, `includes(list, value)`, `toggle(list, value)`, `round(x, digits)`.
  - Text: `pad(x, width, fill)` (`pad(42, 5)` is `00042`, `fill` defaults to `0`), `upper(s)`, `lower(s)`, `trim(s)`, `slice(s, start, end)` (negative counts from the end), `replace(s, find, with)` (literal, every one), `join(list, sep)` (default `, `).
  - Lists, by field name, never by code: `map(list, 'field')` (`'a.b'` nested, `''` the item), `filter(list, 'field')` (truthy), `filter(list, 'field', value)` (equal), `filter(list, 'field', value, op)` with `op` one of `== != < <= > >= in contains`, `find(list, …)` (first or `null`), `count(list)` / `count(list, …)`, `sum` / `min` / `max(list, 'field')`, `sort(list, 'field', 'desc')` (`null` last), `unique(list, 'field')`, `flat(list)`, `keys(obj)`, `values(obj)`.
  - JSON: `json(value)` (to text), `parse(text)` (`null` if it isn't JSON).
  - Dates: `date(d, format)` (`d` is `YYYY-MM-DD[THH:mm[:ss]]` text, taken as written, or epoch ms in UTC; tokens `YYYY YY MM M DD D HH H mm ss`, `[text]` kept; not a date gives `null`), `date(d, format, zone)` (the moment in `UTC`, `+04:00`, `Asia/Muscat` or `local`; text with an offset is that moment, without one UTC), `diff(a, b, unit)` (whole `seconds minutes hours days weeks` from `a` to `b`, default days), `relative(d)` (`5 minutes ago`, `in 2 days`; `relative(d, from)` from another moment), `now()` (`YYYY-MM-DDTHH:mm:ss+05:30`, with the viewer's offset) and `today()` (`YYYY-MM-DD`). `now()`, `relative(d)` and named zones are the browser's, and text that uses them refreshes every second.
  - There are no others: no `toUpperCase`, `Math.*`, `Date`, template literals or arrow functions (`filter(runs, r => …)` is invalid: use `filter(runs, 'status', 'running')`). A code like `INV-2026-0042` is `"{{ 'INV-' + date(day, 'YYYY') + '-' + pad(seq, 4) }}"`.
- **Lists but no objects inside `{{ }}`:** `['done', 'failed']` is fine. For an object, write the structure in YAML or JSON instead, with expressions in its leaves: `value: { title: Saved, description: "Hi {{ name }}", tags: ["{{ tag }}"] }`. An action's object or list is filled in when the action runs.
- **Lookups:** `.field` and `[i]` follow anything, call results included: `find(rows, 'id', 3).name`, `parse(text).a`, `['low', 'high'][i]`.
- **Live or server-side:** a path whose first name is a `state` key updates live in the browser. Any other path is filled from server `data` at render time. Inside a `list`, `item` and `index` (or the `as` / `index` names) are in scope.
- **Exact values:** a string that is only one expression keeps the value's type (`"{{ count }}"` is a number). Mixed text makes a string: `"Buy {{ qty }}"`.

## State and actions

- **Declare state:** every state key an action sets, a control `bind`s or an expression reads live must be declared in `state` with its starting value. Undeclared keys are errors.
- **Paths into a key:** `set_state`'s `key` and the `bind` of `input`, `select`, `textarea` (and `ui-input`, `ui-textarea`, `ui-select`, `ui-checkbox`, `ui-switch`, `ui-radio-group`, `ui-slider`) may be a path into a declared key: `draft.customer`, `rows[0].done`, `values[{{ f.key }}]` (a form whose fields come from data, inside a `list` over them). Only the first name must be in `state`. Other components' `bind` takes a plain key.
- **`when`:** any action takes `when: "{{ … }}"` and runs only when it's true.
- **Event names:** `on` maps a DOM event (`click`, `input`, `change`, `submit`, `keydown`, …) or `mount` (when the element first appears) to one action or a list. A list runs in order, and `submit` waits for its response. A component's own events (`ui-notifications`' `archive`, `ui-timeline`'s `more`) work the same way; their names are lowercase with `-` between words (`read-all`, never `readAll`). What the event says is `$event` in its actions, their `when`, `on_success` and `on_error` (`endpoint: "/api/inbox/{{ $event.item.id }}/read"`); it's null for DOM events and `mount`. Write `$event`, not `event`: `event` is an ordinary state key.

| action | fields |
|---|---|
| `set_state` | `key`, `value` (usually an expression) |
| `navigate` | `url` |
| `submit` | `endpoint`, `method` (default POST), `body` (an object sent field by field, or one value sent as it is: `body: "{{ rows }}"` sends a list kept in state as a bare JSON array; a GET's is its query string, an object), `headers` (object; not `cookie`, `host`, `origin` and the like; refused under `--untrusted`), `into` (state key for the JSON response), `on_success` / `on_error` (actions, with `response`: `{ ok, status, data, error }`), `invalidates` (records of `ui-data-source`s fetched again once it succeeds: `[people]`, or `{ people: "{{ person.id }}" }`) |
| `call` | `name`, `args`: dispatches an `irender:call` DOM event for the host app (a kit's own `flow.*` / `map.*` calls go to the kit only). Built in: `push.subscribe` (`args: { publicKey, topics }`) and `push.unsubscribe`, from any element, which then gets `subscribe` / `unsubscribe` / `refused` / `failed` events |
| `wait` | `ms` (at most 60000) |

There is no other action and no inline JavaScript. Anything custom goes through `call`.

- **What gets evaluated:** in actions, every `{{ }}` is, however deep: a `set_state` value, each field of `submit`'s `body` (`body: { customer: "{{ customer }}" }`), or the whole of it (`body: "{{ rows }}"`) and `call`'s `args`, objects and lists in them included. In component props, the component decides (a column's `{{ row.x }}` is filled per row).
- **`submit` outcomes:** `on_success` runs for a 2xx answer and `on_error` for anything else, including no answer (`response.status` 0, `response.error` says why); use `when` inside them to tell cases apart (`when: "{{ response.status == 401 }}"`). A non-2xx response is still stored in `into`. Failures don't stop the chain: the actions after the `submit` run either way, after its `on_success` / `on_error`. The DOM also gets `irender:submitted` (`{ ok, status, data }`) or, with no answer, `irender:error`.
- **Forms:** `on.submit` on an `element` with `tag: form` whose actions include `submit` prevents the browser's own navigation.

## Form controls

`input`, `select` and `textarea`, and their `ui-*` versions, take `bind: <state key>` (or a path into one, above) for two-way binding. A checkbox binds a boolean. A radio needs a `value`. `select` / `ui-select` `options` are values or `{ value, label, disabled }`.

## Conditionals and lists

```yaml
- { type: if, props: { when: "{{ step == 1 }}" }, children: [ … ] }
- { type: else, props: { when: "{{ step == 2 }}" }, children: [ … ] }   # else-if; must directly follow an if/else
- { type: else, children: [ … ] }

- type: list
  props: { items: "{{ results }}", as: r, key: "{{ r.id }}", tag: ul }   # key keeps DOM (inputs, focus) across updates
  children: [ { type: text, props: { tag: li, value: "{{ r.title }}" } } ]
```

- `if` adds no element of its own. `list` wraps its items in a `div` unless you give it a `tag` such as `ul` or `tbody`.
- **Mixed conditions:** an `if` inside a server-rendered list may mix the item and state, as in `"{{ filter == null || row.status == filter }}"`. The item part is filled in per row on the server, and the state part stays live.
- Repeat something n times: `items: "{{ range(n) }}"`.
- Keep a set of choices in state: `includes(tags, 'x')` and `toggle(tags, 'x')`.

## Fragments

```yaml
fragments:
  stat:
    type: stack
    children: [ { type: text, props: { value: "{{ label }}" } }, { type: text, props: { value: "{{ value }}" } } ]
root:
  type: stack
  children:
    - { type: include, props: { name: stat, with: { label: Revenue, value: "{{ totals.revenue }}" } } }
```

`name` must be a fixed string. Use fragments for anything repeated more than twice with different values.

## Styles and theme

- **Properties:** `style` accepts any CSS property, in kebab-case. Numbers get `px` where it makes sense.
- **Tokens:** `$group.name` compiles to `var(--group-name)`, and an unknown token is an error. Default tokens:
  - `color.primary`, `primary-hover`, `on-primary`, `surface`, `text`, `muted`, `border`
  - `radius.sm` / `md` / `lg`
  - `space.xs` / `sm` / `md` / `lg` / `xl`
  - `font.body`, `font.size.sm` / `md` / `lg`
- **ui-kit tokens:** the kit adds `color.secondary`, `accent`, `subtle`, `destructive`, `ring` and others. Add your own under `theme.tokens`.
- **Nested blocks:** `":hover"`, `"&.active"`, `"& > li"`, `"@sm"` / `"@md"` / `"@lg"` / `"@xl"` (min-width breakpoints), `"@dark"`, `"@print"`, `"@motion-safe"`, `"@media (…)"`.
- **Dynamic values:** `color: "{{ ok ? 'green' : 'crimson' }}"` updates live. `null` leaves the property unset.
- **Dark mode:** use tokens, not literal colours, so dark mode works. `theme.modes.dark` overrides tokens.

## YAML pitfalls

- **Expressions:** quote any value that starts with `{{` or `{`, or YAML reads it as a mapping. Write `value: "{{ count }}"`, never `value: {{ count }}`.
- **Hex colours:** quote them (`"#4f46e5"`), or `#` starts a comment.
- **Style keys:** quote any key starting with `:`, `@` or `&`, such as `":hover"`, `"@md"` and `"&.active"`.
- **Flow maps:** they are fine for short nodes (`{ type: text, props: { value: Hi } }`). Use block style once a node has children.

## Workflow

1. **Kits:** decide which ones the page needs, and pass the same flags to every command.
2. **Props:** look up each component's props in `components.md` (or run `irender components --ui-kit …`). Don't guess prop names.
3. **Write:** write the document. Put sample server data in a separate `*.data.json` if it reads any.
4. **Validate:** run `irender validate page.yaml --ui-kit …`. It lists every problem with its path, such as `root.children[1].on.click[0].key: 'n' is not declared in 'state'`. Fix them all and repeat until it passes. Treat warnings (unknown CSS) as worth fixing.
5. **Render:** run `irender render page.yaml --data page.data.json --ui-kit … -o page.html`, then open it in a browser to check it.
6. **Untrusted input:** for documents from users or other models, validate and render with `--untrusted`.

## Common mistakes

- **Undeclared state:** setting or binding a key missing from `state`.
- **Unsupported expressions:** JavaScript-only syntax such as `.map(`, `.toFixed(`, `${}`, `===`, `=>`, or `[…]` and `{…}` literals.
- **Missing kit flag:** a `ui-*` component without `--ui-kit` is "unknown component type".
- **Wrong place for a value:** a prop under `attrs`, or an attribute under `props`. Component props go in `props`, and raw HTML attributes such as `id`, `aria-*` and `href` on an `element` go in `attrs`.
- **Children where none are allowed:** giving children to `text`, `input`, `ui-input`, `ui-badge` or other components marked `children: no`. Use `element` or `stack` to group.
- **Bad `else`:** an `else` that doesn't directly follow an `if`, or one that follows a plain `else` (only `else` with `when` can be followed).
- **Layout by hand:** hand-writing flex layout with `element` instead of `stack` (`direction`, `gap`, `align`, `justify`, `wrap`).
- **Literal colours:** they break dark mode. Use `$color.*`.
- **Toggle groups reset to `null`:** pressing a selected `ui-toggle-group` option again sets its key to `null`, so a filter must treat `null` as "all".
- **Dialogs that stay open:** a submit button inside a `ui-dialog` doesn't close it. Use a `ui-dialog-close` whose `on.click` runs the `submit` (and any toast), so it sends and closes in one click.
- **Missing table components:** `ui-table` has no row or cell components. Its children are `element`s with `tag: thead`, `tbody`, `tr`, `th` and `td`, or a `list` with `tag: tbody`.
