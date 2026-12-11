# irender-flow-kit

Node-and-edge diagrams for [iRender](../../README.md) documents: flowcharts, workflows and ER diagrams. `ui-flow` reads nodes and edges in [React Flow](https://reactflow.dev/)'s JSON shape, so a graph React Flow saved renders as it is. Every node type is a template you write as an ordinary iRender tree, so a node can hold any component, including [irender-ui-kit](../irender-ui-kit/README.md)'s, icons and sparklines. The kit's script handles pan and zoom, automatic layout, edge routing, selection, dragging, connecting, deleting, a palette, containers, copy and paste, undo, search and the minimap. It is about 26 KB gzipped (unminified), needs no other library, and is added once per page that has a flow.

```rust
let mut engine = irender_html::Engine::new();
irender_ui_kit::register(&mut engine.registry);      // optional
irender_flow_kit::register(&mut engine.registry);
```

From the CLI, add `--flow-kit` to `validate`, `render` or `components`:

```sh
cargo run -p irender-cli -- render examples/flow/basic-01.yaml --data examples/flow/basic-01.data.json \
  --ui-kit --flow-kit -o flow.html
```

## React Flow JSON as it is

```yaml
- type: ui-flow
  props: { nodes: "{{ graph.nodes }}", edges: "{{ graph.edges }}", height: 400 }
```

Without templates, every node is drawn by the default node, which shows `data.label` with a target port and a source port. `input` nodes have no target port and `output` nodes no source port, as in React Flow.

The kit reads these fields:

- **Nodes:** `id`, `type`, `position`, `data`, `parentId` (the position is relative to the parent), `hidden`, `className`, `style`, and `width` / `height` (used as minimum sizes).
- **Edges:** `id`, `source`, `target`, `sourceHandle`, `targetHandle`, `type`, `label`, `animated`, `markerEnd` / `markerStart` (`arrow`, `arrowclosed`, or `{ type }`), `className`, `style` (stroke properties) and `hidden`.

Other fields are kept and ignored.

React Flow's own edge types pick the path: `default` and `simplebezier` draw a bezier, and `straight`, `step` and `smoothstep` draw those shapes.

## Node types are templates

```yaml
- type: ui-flow
  props: { nodes: "{{ wf.nodes }}", edges: "{{ wf.edges }}", layout: layered }
  children:
    - type: ui-flow-node
      props: { type: if }
      children:
        - { type: ui-badge, props: { text: If } }
        - { type: text, props: { value: "{{ node.data.label }}" } }
        - { type: ui-flow-port, props: { type: target } }
        - { type: ui-flow-port, props: { id: "true", side: right } }
        - { type: ui-flow-port, props: { id: "false", side: bottom } }
    - type: ui-flow-node            # one port per case, each on its own row
      props: { type: switch }
      children:
        - type: list
          props: { items: "{{ node.data.cases }}", as: c }
          children:
            - type: element
              style: { position: relative, padding: 4px 12px }
              children:
                - { type: text, props: { value: "{{ c.label }}" } }
                - { type: ui-flow-port, props: { id: "{{ c.handle }}", side: right } }
```

How templates work:

- **Which template a node gets:** a `ui-flow-node` draws every node whose `type` matches its own. One without a `type` (or with `type: default`) draws the rest.
- **What a template can read:** inside a template, `node` is the node and `nodeIndex` is its position in the array. Templates can also read state and server data, like any other part of the document.
- **Styling:** the template's `style`, `class`, `attrs` and `on` apply to the node's box. `variant: card` (the default) adds a border, background and padding; `variant: plain` leaves all of that to you.
- **State styling:** nodes carry attributes you can style with `"&[data-selected]": { … }`:

  | Attribute | When |
  |---|---|
  | `data-selected` | The node is selected |
  | `data-dimmed` | `highlight` or `search` dims it |
  | `data-match` | `search` matches it |
  | `data-active` | It is the current match |
  | `data-drop-target` | It is the container a dragged node would drop into |

`ui-flow-port` marks where edges attach:

| prop | |
|---|---|
| `id` | Matched against an edge's `sourceHandle` / `targetHandle`. It can use the node, e.g. `{{ c.handle }}`. An edge with no handle uses the first port of the right type. |
| `type` | `source` (default) or `target`. |
| `side` | `left`, `right`, `top` or `bottom`. Leave it out and it follows the flow's `direction`: for `LR`, targets go on the left and sources on the right. |
| `offset` | How far along the side, e.g. `30%` or `24` (px). Leave it out and ports sharing a side of the node are spread evenly. |

A port is placed on the side of its nearest positioned ancestor. Usually that's the node itself, even through wrappers like a `list`'s, and the port's edges start at the node's border. A port inside an element with `position: relative`, such as a table row, sits on that element instead. That's how one node can have a port per row.

For a number of ports, such as a merge's inputs, list over `range`:

```yaml
- type: list
  props: { items: "{{ range(node.data.inputCount) }}", as: i }
  children: [{ type: ui-flow-port, props: { id: "input-{{ i }}", type: target } }]
```

### Shapes

```yaml
- type: ui-flow-node
  props: { type: if, shape: diamond }          # or "{{ node.data.shape }}"
  style: { width: 170, height: 96 }
  parts: { shape: { style: { fill: "#fff1f2", stroke: "#f43f5e" } } }
  children:
    - { type: text, props: { value: "{{ node.data.label }}" } }
    - { type: ui-flow-port, props: { type: target } }        # the left tip
    - { type: ui-flow-port, props: { id: "true" } }           # the right tip
    - { type: ui-flow-port, props: { id: "false", side: bottom } }
```

`shape` draws the node's outline behind its content.

- **Available shapes:** `rect`, `rounded`, `pill`, `circle`, `ellipse`, `diamond`, `hexagon`, `parallelogram`, `triangle` and `cylinder`. `polygon` with `points` (corners in percent of the box, e.g. `0,20 50,0 100,20 85,100 15,100`) covers anything else.
- **Shape from data:** it can come from the node, e.g. `"{{ node.data.shape || 'rect' }}"`, and a node redraws when its shape changes.
- **Drawing:**
  - The outline is drawn at the node's size in pixels, so pill ends and cylinder rims don't stretch.
  - With `variant: card`, the box itself has no border or background, and the content is centred.
  - Style the outline through `parts.shape`, with `fill`, `stroke` and `stroke-width`.
- **Ports:** a port on the node sits on the outline: a diamond's left port is its left tip, and one `offset` 25% down its left side lies on the slanted edge.
- **Edges:** floating edges meet the outline too, not the box.
- **State:** selection and keyboard focus show on the outline rather than as a box around the node.
- **Minimap:** it draws the shapes.

### Containers

```yaml
- type: ui-flow-node
  props: { type: loop, variant: plain, container: true, resizable: true, minWidth: 260, minHeight: 140 }
  style: { border: 1.5px dashed $color.border, border-radius: 12 }
  children:
    - { type: text, props: { value: "{{ node.data.label }}" } }
    - { type: ui-flow-port, props: { type: target } }
    - { type: ui-flow-port, props: { id: done } }
    - type: element                     # inside, top left, facing in
      style: { position: absolute, left: 12, top: 44, width: 0, height: 0 }
      children: [{ type: ui-flow-port, props: { id: start, scope: children, side: right, offset: 0 } }]
```

- **Nesting:** a node whose `parentId` names a `container` sits inside it. Its `position` is relative to the container's corner, and it moves with the container. The container is drawn under the nodes inside it, and edges between those nodes are drawn above it.
- **Size:** a container, or any `resizable` node, is exactly its JSON `width` × `height`. Other nodes use those as minimum sizes and grow with their content.
- **Moving in and out:** while dragging (when `draggable`), the innermost container under the node's centre is marked `data-drop-target`. Dropping the node there moves it inside: it keeps its place on screen, and its `parentId` and relative `position` are written. Dragging it out of its container moves it back out. The nodes array is kept with parents before their children, as React Flow requires.
- **Edges across containers:** with `connect.sameParent`, an edge that would cross from one container to another isn't allowed. One that a move leaves crossing is removed.
- **`scope: children`:** a port with this connects only to nodes inside its own node, whatever `sameParent` says. This is the loop's start port.
- **Kept inside:** a node with `extent: parent` (or a template with `extent: parent`) stays inside its container, dragged or moved with the keys, and dropping it outside leaves it in.
- **Resizing:** `resizable` adds a handle in the bottom-right corner, shown on hover and selection. Dragging it writes `width` and `height`, no smaller than `minWidth` / `minHeight`.

## Edge types

```yaml
- type: ui-flow-edge
  props: { marker: arrowclosed }                 # every edge without a template of its own
- type: ui-flow-edge
  props: { type: retry, path: step, marker: arrowclosed }
  style: { stroke: "#dc2626", stroke-dasharray: "4 3" }
  parts: { label: { style: { color: "#dc2626" } } }
  children:                                       # the label: any tree, with `edge` in scope
    - { type: ui-button, props: { label: Retry, size: sm }, on: { click: { action: call, name: retry, args: { id: "{{ edge.id }}" } } } }
```

Edge templates have these props:

- **`path`:** `bezier`, `straight`, `step` or `smoothstep`.
- **`marker` / `markerStart`:** `none`, `arrow` or `arrowclosed`.
- **`animated`:** moving dashes.
- **`floating`:** the edge attaches to the two boxes' borders, facing each other, instead of to ports. This suits ER diagrams. A floating edge from a node to itself, such as a `parent_id`, is drawn as a loop off its top-right corner.

A template's `style` styles the path. Its children are the label, which sits at the middle of the path, or, when that would cover another label or a node, at the nearest free point along it. Without children, the label is `edge.label`.

## `ui-flow`

| prop | |
|---|---|
| `nodes`, `edges` | Arrays in React Flow's shape. From state, the browser rebuilds them whenever they change, keyed by id: a node that stays keeps its DOM, including input values and the state of the components inside it. The server places each node where it's saved (in its container, by `nodeOrigin`), and draws each edge as a straight line between its nodes' middles (by `width` and `height`, else 150 by 40), so a page without the script still shows the graph; the script routes them properly. With `layout: layered` the server leaves the edges to it. |
| `layout` | `layered` places the top-level nodes in ranks along `direction`, ignoring their positions; the layout also updates when the nodes or their sizes change. Groups of nodes that don't connect to each other are packed into rows, largest first. An edge that skips ranks gets a lane of its own: a narrow stand-in in each rank it passes, ordered and placed with the nodes there, and the edge drawn through them in its own way (curves, steps or straight), so it goes round the nodes in between; once either end is dragged it's routed on its own again. Default: use `position`. |
| `direction` | `LR` (default), `TB`, `RL` or `BT`. |
| `nodeGap`, `rankGap` | Layout spacing (40, 80). |
| `nodeOrigin` | Which point of the node `position` names: `[0, 0]` top left (default), `[0.5, 0]` top centre, … |
| `edgePath` | The path for edges whose type and template don't choose one (default `bezier`). |
| `fit`, `fitPadding` | Fit the view to the nodes when they first appear (default true, padding 0.1). Fitting never zooms in past 1. |
| `viewport` | `{ x, y, zoom }` to start at when `fit` is false. React Flow saves this with `toObject()`. |
| `center` | A node id; the view pans to that node whenever this changes. |
| `highlight` | `neighbors`: while a node is selected, everything not connected to it is dimmed. |
| `selectable`, `pan`, `zoom` | Defaults: all true. |
| `editable` | Turns on `draggable`, `connectable` and `deletable` together. Each can still be set on its own. See [Editing](#editing). |
| `draggable`, `connectable`, `deletable` | Default: `editable`. |
| `connect` | Connection rules; see [Editing](#editing). |
| `newEdge` | Fields every new edge starts with, e.g. `{ type: smoothstep, markerEnd: arrowclosed }`. |
| `newNode` | A node (`{ type, data }`) made where a connection is dropped on empty canvas, and joined to it. |
| `confirmDelete` | The element id of a dialog to open before deleting. |
| `wheel` | `zoom` (default) or `pan`, which leaves zooming to Ctrl/⌘ + wheel. |
| `minZoom`, `maxZoom` | 0.1 and 2. |
| `background` | `dots` (default), `lines` or `none`. |
| `controls`, `minimap` | The zoom/fit buttons (default on) and an overview that pans the view when clicked or dragged (default off). Style them through `parts`. |
| `height` | Default 480. The width is the container's. |
| `title` | Accessible name. |
| `bind` | State key with the selected node's id (the last one selected), or null. It works in both directions. |
| `bindNode` | State key with the selected node itself (`id`, `type`, `data`, …), or null, kept up to date: for a side panel that shows it, with `flow.update` to change it. |
| `bindSelection` | State key with every selected node and edge, `{ nodes: [ids], edges: [ids] }`, in both directions. |
| `bindNodes` | State key that gets the nodes array after a drag, an added node or a deletion. Point `nodes` at the same key to keep them in sync. |
| `bindEdges` | The same for edges, after a connection or a deletion. |
| `bindDelete` | With `confirmDelete`: what would be deleted, `{ nodes, edges }`, while the dialog is open. Null otherwise. |
| `bindViewport` | State key kept in sync with `{ x, y, zoom }`. |
| `nodeStyles` | Apply each node's saved `style` and `className` (default true). Turn it off when the template works the look out from `data`, as the process canvas does from `step_color`, so changing the data changes the look. |
| `filter` | Node ids to show. The nodes they connect to stay as context, marked `data-neighbor` (dashed); everything else is hidden. Empty or null shows all. The ER example drives it from a multi-select. |
| `filterNeighbors` | With `filter`, keep the neighbours (default true). |
| `search` | Text to find in the nodes' text and ids, ignoring case and accents. Matches get `data-match`; everything else is dimmed. The view pans to the first match. |
| `bindMatches` | State key with the ids `search` matches. |
| `bindHistory` | State key with how many edits can be undone and redone, `{ undo, redo }`, e.g. to disable buttons. |
| per node: `draggable`, `selectable` | As React Flow has them on a node: `draggable: false` keeps it where it is (dragging it pans, as the background does), `selectable: false` keeps it from being picked (a click on it clears the selection), e.g. a zone drawn under the nodes. |
| `snapGrid` | `[w, h]` (or one number): dragged nodes snap to this grid as they move, not only when let go, and the arrow keys move them a cell at a time (five with Shift). |
| `autoPan` | Pan the view while a node is dragged within 40px of the flow's edge, faster the nearer (default: `pan`). |
| `bindDrag` | State key holding the drag going on, or null: `{ id, ids, node, position, pointer, parent, target }`. `position` is where the node would be saved (as `bindNodes` gets it), `pointer` the pointer in flow coordinates, `parent` the container it would join, `target` the drop target outside the flow under the pointer (below). |
| `dropAllowed` | Whether a dragged node may land where it is, usually an expression of `bindDrag`. While it's false the dragged nodes have `data-drop-refused`; let go then, they go back where they were, with no undo step (default true). |

Every prop except `background`, `controls`, `minimap`, `height` and `title` can use state.

The flow fires these events, which you can handle in `on`. Each fires after its bound state is written, so actions can read it:

- **`nodeselect`:** the selection changed.
- **`nodeopen`:** on a double-click, or Enter on a node that is already selected.
- **`nodemove`:** a node was dragged.
- **`nodedragstart`**, **`nodedrag`** (once a frame at most, and once more as it's let go) and **`nodedragend`:** a node is being dragged. `$event` is what `bindDrag` holds; `nodedragend`'s also says whether it was `dropped` (landed in the flow) or `cancelled` (Escape, or the nodes went away).
- **`nodedropout`:** a node was let go on a drop target outside the flow; `$event.target` is the target's value. The node goes back where it was: what happens next is the page's.
- **`nodehold`:** the pointer stayed on a drop target with `data-flow-hold` that long, while the drag goes on.
- **`connect`:** an edge was added.
- **`nodeadd`:** a node was added.
- **`noderesize`:** a node was resized.
- **`nodeupdate`:** `flow.update` changed a node's data.
- **`deleterequest`:** a deletion is waiting for its dialog.
- **`delete`:** nodes or edges were deleted.

### Feedback while dragging

`bindDrag` holds the drag as it goes, so the page can show where it would land and whether it may, with plain expressions, and `dropAllowed` refuses the drop:

```yaml
- type: ui-flow
  props:
    nodes: "{{ units }}"
    bindNodes: units
    draggable: true
    snapGrid: [40, 40]
    bindDrag: drag
    # A cell's free when no other unit is there.
    dropAllowed: "{{ drag == null || count(units, 'position', drag.position) <= 1 }}"
- type: text
  props: { value: "{{ drag != null ? 'Drop at ' + drag.position.x / 40 + ' · ' + drag.position.y / 40 : '' }}" }
```

Every node moving has `data-dragging`, and the flow has `data-node-dragging`.

Any element on the page with `data-flow-drop` is a drop target: while a node is dragged over it, it has `data-drag-over` and `bindDrag`'s `target` is its value; let go there, the flow fires `nodedropout` and the node goes back. With `data-flow-hold` (milliseconds) it fires `nodehold` when the pointer stays that long, while the drag goes on: a page can show other nodes under it then, and the drag carries on with the nodes of the same id there.

```yaml
- type: list
  props: { items: "{{ sections }}", as: s }
  children:
    - type: ui-card
      attrs: { data-flow-drop: "{{ s.id }}", data-flow-hold: 700 }
      children: [{ type: text, props: { value: "{{ s.name }}" } }]
```

`ui-flow-panel` children (`position`: `top-left` … `bottom-right`) float above the flow without panning or zooming, so toolbars and legends go there.

## Editing

```yaml
- type: ui-flow
  attrs: { id: wf }
  props:
    nodes: "{{ wf.nodes }}"
    edges: "{{ wf.edges }}"
    bindNodes: wf.nodes          # edits are written here …
    bindEdges: wf.edges          # … and here
    editable: true
    connect: { sameParent: true, pairs: [{ source: trigger, target: step }, { source: step }] }
    newEdge: { type: smoothstep }
    newNode: { type: step, data: { label: New step } }
    confirmDelete: confirm-delete
    bindDelete: doomed
- type: ui-flow-item             # a palette entry: drag it onto the flow, or click it
  props: { flow: wf, node: { type: step, data: { label: New step } } }
  children: [{ type: ui-badge, props: { text: Step } }]
```

The kit makes every edit itself and writes the result to `bindNodes` / `bindEdges`; expressions can't build arrays. Point `nodes` and `edges` at the same keys and the flow follows.

- **Connecting:** drag from a port to a port of the other type, starting at either end. Dropping on a node's body joins the first of its ports that the rules allow. While dragging, the port under the pointer turns green or red. Dropping on empty canvas makes a `newNode` there and joins it.
- **Connection rules:** a connection is refused when any rule says no.

  | Rule | What it refuses |
  |---|---|
  | `connect.self` | A node joined to itself, unless set |
  | `connect.unique` | A second edge between the same two ports (set it to false to allow one) |
  | `connect.sameParent` | Two nodes with different parents |
  | `connect.pairs` | Any pair of node types not in this allow-list of `{ source, target }` (either may be left out) |
  | A port's `accepts` | Node types not in this list at the other end |
  | A port's `max` | More edges than this at the port |
  | A port's `connectable: false` | Any new connection at the port |
  | A port's `scope: children` | A node outside the port's own node (see [Containers](#containers)) |

  A port's rules can use state.
- **Selecting:**
  - Click a node or an edge to select it. Shift, ⌘ or Ctrl + click adds it to the selection.
  - Shift + drag on the background selects every node inside the box.
  - ⌘/Ctrl + A selects all nodes.
  - Dragging a selected node moves the whole selection.
- **Deleting:** Delete or Backspace removes the selection. A deleted node's edges and child nodes go with it. With `confirmDelete`, the flow writes what would go to `bindDelete` and opens that dialog instead. The dialog's buttons answer it with `flow.delete` or `flow.cancel`:

  ```yaml
  - type: ui-alert-dialog
    props: { id: confirm-delete, title: Delete?, description: "{{ doomed.nodes.length }} node(s) and {{ doomed.edges.length }} edge(s)" }
    children:
      - type: ui-dialog-footer
        children:
          - { type: ui-dialog-close, props: { label: Cancel, variant: outline }, on: { click: { action: call, name: flow.cancel, args: { flow: wf } } } }
          - { type: ui-dialog-close, props: { label: Delete, variant: destructive }, on: { click: { action: call, name: flow.delete, args: { flow: wf } } } }
  ```
- **Adding:** `ui-flow-item` takes a `node` (`{ type, data }`, and an `id` to keep). Dragging it onto the flow adds the node where it's dropped (on a touch screen, hold it still for a moment first, then drag); clicking it, or pressing Enter or Space, adds it in the middle of the view. Its `flow` is the flow's element id. It can be left out when the item is inside the flow, or the page has one flow. New ids are the type in snake_case plus a number, such as `step_3` or `service_call_1`; `idPattern` makes them another way, from `{type}`, `{n}` (the first number free) and `{uuid}` (a random UUID), e.g. `idPattern: "{type}-{uuid}"` for an app whose ids are UUIDs. It needs `{n}` or `{uuid}`, and covers nodes added, dropped from a connection and pasted (named by their type then, not their original's id).

### Commands

A `call` whose name starts with `flow.` is a command to the flow:

| Command | What it does |
|---|---|
| `flow.fit`, `flow.zoomin`, `flow.zoomout` | Fit or zoom the view |
| `flow.delete` | Answers a pending `confirmDelete`, or deletes the selection |
| `flow.cancel` | Drops a pending deletion |
| `flow.add` | Adds `args.node` in the middle of the view, or at `args.position` |
| `flow.select` | Selects `args.id`, or clears the selection when it's null |
| `flow.center` | Pans to `args.id` |
| `flow.relayout` | Clears dragged positions and lays the nodes out again |
| `flow.undo`, `flow.redo` | Steps back or forward through the flow's own edits |
| `flow.copy`, `flow.cut`, `flow.paste` | The clipboard, as with the keys |
| `flow.next`, `flow.prev` | Steps through `search`'s matches, panning to each |
| `flow.update` | Merges the call's other args into a node's `data`: the node `args.id` names, or the selected one. One undo step. With `bindNode`, this is a side form: fields bound to state, and an Apply button that sends them |
| `flow.fullscreen` | Shows the flow fullscreen, or leaves fullscreen, fitting the view to the new size |

These go to the kit as `irender:kit-call` events, not `irender:call`, so a host's own `irender:call` listener never sees them. A host that dispatches `irender:call` with a `flow.*` name itself still reaches the kit.

Commands from inside the flow, such as a panel button, a node, or a dialog in either, reach it directly. From elsewhere, add `args.flow` with the flow's element id; without it, a command reaches the page's only flow.

### Copy, paste and undo

- **Copy and cut:** ⌘/Ctrl + C copies the selection, with everything inside any selected container and the edges between the copied nodes. Cut copies, then deletes.
- **Paste:** ⌘/Ctrl + V adds a copy with new ids, each named after its original (`check_stock` becomes `check_stock_1`), and selects it. It lands at the pointer when the pointer is over the flow; otherwise it lands a step down and right of the original. Copies keep their container when it still exists. The clipboard is shared by the page's flows, so you can copy between them. Ids of the nodes pasted, wherever they're named in a copy's `data` (a step's `next`, say), become the copies' ids; `remapPasted: false` leaves `data` as it was, for a host app that remaps it itself (e.g. `on: { nodeadd: { action: call, … } }`).
- **Reconnecting:** with `connectable`, the one edge picked shows a handle at each end. Dragged to another port, that end moves there if the rules allow it (the edge itself doesn't count against `max` or `unique`); dropped anywhere else, it stays. Its id, label and the rest are kept, and `reconnect` fires with `{ id, which, source, target }`. `reconnectable: false` turns it off, and an edge with `reconnectable: false` keeps its ends.
- **Undo:** every edit the flow makes is one undo step: a drag, connection, deletion, resize, added node or paste. Undo (⌘/Ctrl + Z, or `flow.undo`) puts both arrays back as they were. Changes made to the state outside the flow aren't recorded. The flow keeps the last 100 steps.

## Mouse, touch and keyboard

| Input | What it does |
|---|---|
| Drag the background | Pans the view |
| Wheel or pinch | Zooms |
| Click a node or edge | Selects it (Shift adds to the selection) |
| Click the background | Clears the selection |
| Shift + drag the background | Box selection |
| Drag a node | Moves it, with the rest of the selection, when `draggable` is on |
| Drag from a port | Connects, when `connectable` is on |
| Drag a node onto a container | Moves it inside; dragging it out moves it out |
| Drag a node's corner handle | Resizes it, when it is `resizable` |
| Hold a palette entry, then drag (touch) | Adds its node where it's let go |

Controls inside nodes (buttons, inputs, links) work as usual and don't start a drag. Add `data-flow-nodrag` to any other element that should behave the same way.

The flow and its nodes are focusable:

| Key | What it does |
|---|---|
| Tab | Moves focus to the flow and its nodes |
| Enter / Space | Selects the focused node |
| Escape | Cancels a connection, or clears the selection |
| Delete / Backspace | Deletes the selection, when `deletable` is on |
| ⌘/Ctrl + Z, ⌘/Ctrl + Shift + Z (or Ctrl + Y) | Undo, redo |
| ⌘/Ctrl + C, X, V | Copy, cut, paste |
| ⌘/Ctrl + A | Selects all nodes |
| `+` / `-` | Zoom |
| Arrows | Pan, or move the selection when a node has focus and `draggable` is on (Shift for bigger steps) |

## Safety

The JSON's `style` objects are applied one property at a time, so a value can't escape its property. In documents rendered with `Engine::untrusted()`, values containing `url(` are dropped as well. `className` only adds classes. Labels are text, unless a template renders them.

## Examples

`examples/build.sh` previews them all on one page, [`examples/flow/index.yaml`](../../examples/flow/index.yaml):

- [`basic-01.yaml`](../../examples/flow/basic-01.yaml) draws plain React Flow JSON, and [`flowchart-01.yaml`](../../examples/flow/flowchart-01.yaml) shows the shapes.
- [`workflow-01.yaml`](../../examples/flow/workflow-01.yaml) is an editable workflow with a palette, and [`subflow-01.yaml`](../../examples/flow/subflow-01.yaml) has containers with undo and search.
- [`process-01.yaml`](../../examples/flow/process-01.yaml) loads a workflow canvas in the format client-ui-next's process canvas saves ([`process-canvas.json`](../../examples/flow/process-canvas.json), made up):
  - **Milestones:** coloured from their `step_color` (with `nodeStyles: false`), with status icons.
  - **Editing:** a palette, a side form for the selected milestone (`bindNode` and `flow.update`), cut, copy and paste, undo, and a confirmation before deleting.
  - **Edges:** the app's CSS variables, such as `--foreground` in its saved edge styles, are set on the flow from the theme.
  - **Other layouts:** [`process-02.yaml`](../../examples/flow/process-02.yaml) fills the screen with a toolbar and a docked form, and [`process-03.yaml`](../../examples/flow/process-03.yaml) is a read-only tracker beside a list.
- [`er-01.yaml`](../../examples/flow/er-01.yaml) draws a package (the JSON files the builder edits) as an ER diagram, after the builder's own:
  - **Tables:** key and constraint badges, `<details>` to collapse each one, and placeholders for tables in other packages.
  - **Toolbar:** a filter that keeps neighbours, keys only, LR/TB and fullscreen.
  - **Other layouts:** [`er-02.yaml`](../../examples/flow/er-02.yaml) fills the screen with a searched list and a detail panel, [`er-03.yaml`](../../examples/flow/er-03.yaml) is a data dictionary with the diagram as its map, and [`er-04.yaml`](../../examples/flow/er-04.yaml) is a small card.
  - **Data:** the [`package_er`](examples/package_er.rs) example turns the package into nodes and edges. That's host code, the same work the builder does in `buildGraph`:

    ```sh
    cargo run -p irender-flow-kit --example package_er -- path/to/package > er.data.json
    cargo run -p irender-cli -- render examples/flow/er-01.yaml --data er.data.json --ui-kit --flow-kit --icon-kit -o er-01.html
    ```

## Not built yet

See [PENDING.md](../../PENDING.md#flow-kit-next-phases).
