"""The screen builder (examples/builder/builder.yaml): Claude writes iRender screens from a
conversation, and serve.py answers the page with this.

    POST api/builder/chat   { messages, current, model }: Claude's reply as server-sent events.
                            `messages` are the conversation's words (role, content), `current`
                            the screen's YAML as it is now (null for a new one) and `model`
                            Fast, Balanced or Deep (the effort Claude puts in). Claude hands
                            its screen to a `set_screen` tool; each one is checked with
                            `irender validate --untrusted`, and the problems go back to Claude
                            until it's clean (a few rounds at most). The reply ends with
                            `{ ui }`: a card for the screen, whose state holds its YAML and the
                            address of its preview.
    GET  api/builder/screen/<id>.html   the screen, rendered (untrusted) with every kit
    GET  api/builder/screen/<id>.yaml   its YAML

The key is ANTHROPIC_API_KEY in examples/.env (read on each request, so it can be added while
the server runs) or in the environment. Needs the Anthropic SDK in the Python that runs serve.py, e.g. in a venv:

    python3 -m venv .venv && .venv/bin/pip install anthropic
    .venv/bin/python examples/serve.py

Screens are kept in
target/builder, by the hash of their YAML.
"""

import hashlib
import json
import os
import re
import subprocess
import tempfile
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
SCREENS = os.path.join(REPO, "target", "builder")
ENV_FILE = os.path.join(HERE, ".env")
SKILL = os.path.join(REPO, "skills", "irender")

MODEL = "claude-opus-5-5"
# The page's model menu, as how hard Claude thinks.
EFFORT = {"Fast": "low", "Balanced": "medium", "Deep": "high"}
# Calls to Claude for one message: the screen, then fixes, then its closing words.
MAX_ROUNDS = 5
KITS = ["--ui-kit", "--chart-kit", "--icon-kit", "--markdown-kit", "--twin-kit", "--flow-kit", "--map-kit"]
# The 3D models the site serves (examples/twin/models), for twins.
MODELS = os.path.join(HERE, "twin", "models")

TOOL = {
    "name": "set_screen",
    "description": (
        "Show the user the screen: a whole iRender document as YAML, which replaces the one "
        "they have. It's checked with `irender validate --untrusted`; if it has problems they "
        "come back as an error, each at its path, and you call this again with the whole "
        "document fixed. Warnings come back with a screen that's accepted."
    ),
    "eager_input_streaming": True,
    "input_schema": {
        "type": "object",
        "properties": {
            "title": {"type": "string", "description": "A short name for the screen, e.g. `Order dashboard`"},
            "yaml": {"type": "string", "description": "The whole document, as YAML: `version: 1`, then `state`, `fragments` and `root` as needed"},
        },
        "required": ["title", "yaml"],
        "additionalProperties": False,
    },
}

EDIT_TOOL = {
    "name": "edit_screen",
    "description": (
        "Change the screen the user has by replacing parts of its YAML, keeping the rest as it "
        "is. Each edit's `old` is copied exactly from the screen as it is now (indentation and "
        "all) and must occur in it exactly once, so include enough lines around the change to "
        "make it unique; `new` replaces it (empty to delete). The edits apply in order, each to "
        "the result of the ones before, all or none; then the screen is checked like "
        "`set_screen`'s, and if it has problems they come back as an error, with your edits "
        "kept: fix them with more edits."
    ),
    "eager_input_streaming": True,
    "input_schema": {
        "type": "object",
        "properties": {
            "edits": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "old": {"type": "string", "description": "Text copied exactly from the screen's YAML, occurring once"},
                        "new": {"type": "string", "description": "What replaces it"},
                    },
                    "required": ["old", "new"],
                    "additionalProperties": False,
                },
            },
            "title": {"type": "string", "description": "A new name for the screen, only if it should change"},
        },
        "required": ["edits"],
        "additionalProperties": False,
    },
}


def apply_edits(text, edits):
    """The screen with the edits made, in order, or None and what went wrong."""
    if not isinstance(edits, list) or not edits:
        return None, "Give `edits`: a list of `{ old, new }`."
    for i, e in enumerate(edits, 1):
        old, new = (e.get("old"), e.get("new")) if isinstance(e, dict) else (None, None)
        if not isinstance(old, str) or not old or not isinstance(new, str):
            return None, f"Edit {i}: `old` and `new` must be text, and `old` not empty."
        n = text.count(old)
        if n != 1:
            why = "isn't in the screen (copy it exactly, indentation included)" if n == 0 else f"occurs {n} times (include more lines around it)"
            return None, f"Edit {i}: its `old` {why}. No edits were made; the screen is as it was."
        text = text.replace(old, new, 1)
    return text, None


RULES = """You design screens for the iRender examples site's screen builder. The user describes \
a screen (a page, dashboard, form, settings page, list, landing page …) and you build it as an \
iRender document: UI described in YAML and rendered to HTML. They see it rendered beside this \
conversation, and they'll keep asking for changes.

How to answer:
- For a new screen, call `set_screen` with the whole document. Never put the document in your \
message instead.
- When the user's message comes with "The screen as it is now", they're asking for a change to \
it: call `edit_screen` with edits to that YAML, and leave the rest of it as it was. Edit even a \
big change (a new section, a different layout for one part); only call `set_screen` when they \
ask for a different screen or to start again.
- If either tool reports problems, fix every one: after `edit_screen`, with more edits to the \
screen as your edits left it; after `set_screen`, with the whole document again.
- Before the call, say in a sentence what you're building or changing. After it's accepted, say in one or \
two short sentences what's on the screen or what changed. No YAML in your messages.
- When the request is unclear, build your best reading of it, then say what you assumed.

Make it complete:
- Build the whole screen a real product would ship, not a sketch: a header with what it's \
for, the main view, the controls that change it, and the details around it (summaries, lists, \
status, history, empty and alarm states). Fill it with realistic sample data.
- Pick the kit that fits the subject, and combine them: a place with things in it (a \
warehouse, cold store, plant, factory floor, data centre, yard) is a 3D `ui-twin`; a process, \
pipeline, workflow, org chart or schema is a `ui-flow`; locations, fleets and routes are a \
`ui-map`; trends and breakdowns are `ui-chart`s; everything else is the UI kit. When the user \
names one ("a twin", "a map", "a flow"), use it.
- Make it work: controls are bound to `state` (`bind`, `set_state`, `toggle`), and what the \
screen shows is worked out from that state with expressions, so moving a slider, flipping a \
switch or picking an item visibly changes the view (a twin's objects, colours, alarms and \
readouts; a chart's series; a table's rows). Picking an object in a twin or map shows its \
details beside it (`bind` / `bindObject`).

What the documents can use:
- Every kit is loaded: the UI kit (`ui-*`), chart kit (`ui-chart`, `ui-sparkline`), icon kit \
(`ui-icon` and `icon` props), Markdown kit (`ui-markdown`), twin kit (`ui-twin`, three.js), flow \
kit (`ui-flow`) and map kit (`ui-map`, OpenStreetMap). Their guides follow.
- Twins can be built from shapes alone (`shape: box | cylinder | sphere | cone | sensor`, with \
`walls`, `zones`, `colorBy`, `readouts`, `alarmBy`), and can use these 3D models, served by the \
site: MODELS_LIST. Give them as `models: { rack: /twin/models/rack.glb }`.
- The screen is rendered on its own, with no server data and no fragment directory: put every \
value it shows in `state`, and anything it repeats in the document's own `fragments`. There's no \
live feed, so a twin's or map's values come from state that the controls change.
- It's rendered under the untrusted policy: no scripts, no `on*` attributes, no `script`, \
`style`, `template`, `iframe` or `object` elements, no `remember` or `url` state, no `submit` \
headers. Buttons that would reach a backend use `call` actions; name them clearly.
- Pictures: a `ui-image` with a `prompt` (and no `src`) gets a picture drawn for it.
- Use theme tokens (`$color.muted`, `$space.md`, `$radius.lg`) for colours and spacing, never \
literal colours, so light and dark themes both work.
- A `{{ }}` deep inside a component's prop (an option's `label` in a list of `options`) is \
shown as written unless that component says it fills it in (as a column's cell does): keep \
such labels plain, or make the whole prop one expression from state.
- Look props up in the component list below; never guess one. Icon names are listed below too.

The iRender reference follows: the authoring rules, design guidance, every component with its \
props, the twin, flow and map kits' guides, the icon names and example documents.
"""


def env_key():
    """ANTHROPIC_API_KEY from examples/.env, else the environment's."""
    try:
        with open(ENV_FILE) as f:
            for line in f:
                line = line.strip()
                if line.startswith("export "):
                    line = line[7:].lstrip()
                if line.startswith("ANTHROPIC_API_KEY="):
                    value = line.split("=", 1)[1].strip().strip("'\"")
                    if value:
                        return value
    except OSError:
        pass
    return os.environ.get("ANTHROPIC_API_KEY") or None


_system = None
_system_lock = threading.Lock()


def system_prompt(irender):
    """The instructions and the iRender reference, built once and the same each time, so the
    API keeps it cached."""
    global _system
    with _system_lock:
        if _system is None:
            def read(*parts):
                with open(os.path.join(SKILL, *parts)) as f:
                    return f.read()

            components = subprocess.run([irender, "components", *KITS], capture_output=True, text=True, check=True).stdout
            sections = [
                ("Authoring rules", read("references", "authoring.md")),
                ("Design", read("references", "design.md")),
                ("Components (every kit)", components),
                ("The twin kit", read("references", "twin-kit.md")),
                ("The flow kit", read("references", "flow-kit.md")),
                ("The map kit", read("references", "map-kit.md")),
                ("Icons", read("references", "icons.md")),
                ("Example: a login card", read("examples", "login.yaml")),
                ("Example: a multi-step form", read("examples", "wizard.yaml")),
            ]
            models = ", ".join(sorted(f for f in os.listdir(MODELS) if not f.endswith(".md"))) if os.path.isdir(MODELS) else "none"
            _system = RULES.replace("MODELS_LIST", models) + "".join(f"\n\n<reference title=\"{t}\">\n{body}\n</reference>" for t, body in sections)
        return _system


def check(irender, text):
    """Whether the YAML is a document the builder accepts, and what irender said about it."""
    os.makedirs(SCREENS, exist_ok=True)
    fd, path = tempfile.mkstemp(suffix=".yaml", dir=SCREENS, prefix="check-")
    try:
        with os.fdopen(fd, "w") as f:
            f.write(text)
        done = subprocess.run([irender, "validate", path, *KITS, "--untrusted"], capture_output=True, text=True)
        said = (done.stdout + done.stderr).replace(path, "screen.yaml").strip()
        if done.returncode != 0:
            return False, said
        # Rendering finds what validating can't (an expression that won't evaluate, say).
        out = path[:-5] + ".html"
        done = subprocess.run(preview_args(irender, path, out, "check"), capture_output=True, text=True)
        if os.path.exists(out):
            os.remove(out)
        if done.returncode != 0:
            return False, (done.stdout + done.stderr).replace(path, "screen.yaml").strip()
        return True, said
    finally:
        os.remove(path)


def sid_of(text):
    return hashlib.sha1(text.encode()).hexdigest()[:12]


def draft(irender, text, title):
    """Renders a screen Claude is still writing, as far as it goes: whole lines only, and if
    the last ones leave it unfinished (a `props:` with nothing under it yet), fewer. Answers
    the id it's kept under, or None while there's nothing to show yet."""
    rows = text.split("\n")[:-1]
    for cut in range(len(rows), max(len(rows) - 8, 0), -1):
        attempt = "\n".join(rows[:cut]) + "\n"
        if not re.search(r"^root:", attempt, re.M):
            return None
        sid = sid_of(attempt)
        if screen_file(sid + ".html"):
            return sid
        fd, path = tempfile.mkstemp(suffix=".yaml", dir=SCREENS, prefix="draft-")
        with os.fdopen(fd, "w") as f:
            f.write(attempt)
        out = path[:-5] + ".html"
        try:
            done = subprocess.run(preview_args(irender, path, out, title or "Screen"), capture_output=True, timeout=10)
            if done.returncode == 0 and os.path.exists(out):
                os.replace(out, os.path.join(SCREENS, sid + ".html"))
                return sid
        except subprocess.TimeoutExpired:
            return None
        finally:
            for leftover in (path, out):
                if os.path.exists(leftover):
                    os.remove(leftover)
    return None


def preview_args(irender, src, out, title):
    return [irender, "render", src, *KITS, "--untrusted", "--picture-url", "/api/picture?prompt={prompt}", "--title", title, "-o", out]


def save(irender, text, title):
    """Keeps a screen that passed, rendered, and answers its id."""
    sid = sid_of(text)
    src = os.path.join(SCREENS, sid + ".yaml")
    with open(src, "w") as f:
        f.write(text)
    subprocess.run(preview_args(irender, src, os.path.join(SCREENS, sid + ".html"), title or "Screen"), capture_output=True, check=True)
    return sid


def screen_file(name):
    """A kept screen's file (`<id>.html` or `<id>.yaml`), or None."""
    if not re.fullmatch(r"[0-9a-f]{12}\.(html|yaml)", name):
        return None
    path = os.path.join(SCREENS, name)
    return path if os.path.exists(path) else None


def card(state):
    """The reply's UI: the steps Claude has taken (thinking, writing the screen, checking it),
    what it's thinking now, and once it's done the screen's name and links. Its state carries
    the YAML and the preview's address, which the page reads from the latest card: while
    Claude writes, the YAML so far and a preview of as much of it as renders (`final` false)."""
    link = {"color": "$color.primary", "font-size": 13, "text-decoration": "none", ":hover": {"text-decoration": "underline"}}
    children = [
        {
            "type": "stack",
            "props": {"gap": 6},
            "children": [
                {
                    "type": "list",
                    "props": {"items": "{{ steps }}", "as": "s", "key": "{{ s.id }}"},
                    "style": {"display": "contents"},
                    "children": [{"type": "ui-tool-call", "props": {"title": "{{ s.title }}", "status": "{{ s.status }}", "output": "{{ s.output }}"}}],
                },
            ],
        },
    ]
    if not state["final"]:
        children.append({
            "type": "if",
            "props": {"when": "{{ live }}"},
            "children": [{"type": "text", "props": {"tag": "p", "value": "{{ live }}"}, "style": {
                "margin": 0, "font-size": 13, "font-style": "italic", "color": "$color.muted", "line-height": 1.5,
                "display": "-webkit-box", "-webkit-line-clamp": 3, "-webkit-box-orient": "vertical", "overflow": "hidden"}}],
        })
    elif state.get("built"):
        children.append({
            "type": "ui-card",
            "style": {"padding": 12, "gap": 6},
            "children": [
                {
                    "type": "stack",
                    "props": {"direction": "row", "gap": 8, "align": "center"},
                    "children": [
                        {"type": "text", "props": {"value": "{{ title }}"}, "style": {"font-weight": 600, "flex": 1, "min-width": 0}},
                        {"type": "ui-badge", "props": {"text": "{{ lines }} lines", "variant": "secondary"}},
                    ],
                },
                {"type": "text", "props": {"value": "Built in {{ seconds }} s"}, "style": {"font-size": 12, "color": "$color.muted"}},
                {
                    "type": "stack",
                    "props": {"direction": "row", "gap": 12},
                    "children": [
                        {"type": "element", "props": {"tag": "a"}, "attrs": {"href": "{{ src }}", "target": "_blank", "rel": "noopener"}, "style": link,
                         "children": [{"type": "text", "props": {"value": "Open in a new tab ↗"}}]},
                        {"type": "element", "props": {"tag": "a"}, "attrs": {"href": f"../api/builder/screen/{state['id']}.yaml", "download": f"{slug(state['title'])}.yaml"}, "style": link,
                         "children": [{"type": "text", "props": {"value": "Download YAML"}}]},
                    ],
                },
            ],
        })
    return {"version": 1, "state": state, "root": {"type": "stack", "props": {"gap": 10}, "children": children}}


class Progress:
    """What the page sees while Claude works: the reply's card, sent again as it changes.
    Claude's words, the card and the previews rendered on the side all go through `send`,
    one at a time."""

    def __init__(self, irender, send, current):
        self.irender, self.out = irender, send
        self.lock = threading.RLock()
        self.started = time.monotonic()
        self.steps, self.live = [], ""
        self.thought, self.thinking_since = "", 0.0
        self.input, self.parsed = "", 0.0  # the tool input so far, and when it was last read
        self.fixing = ""  # while Claude rewrites the screen to fix it, what it's fixing
        self.tool, self.base, self.changes = "set_screen", None, 0  # the tool being called; what edits apply to; how many are in
        self.title, self.yaml, self.src, self.partial = "", "", None, False
        self.drafts = []  # previews of unfinished screens, removed once there's a finished one
        self.round = 0  # which screen Claude is writing; a preview of an earlier one comes too late
        self.shown = 0.0
        self.tried = (0.0, 0)  # when a preview was last tried, at how many lines
        self.rendering = False
        # Until there's something new, the preview shows the screen being changed.
        self.current = None
        if isinstance(current, str) and current.strip() and screen_file(sid_of(current) + ".html"):
            self.current = (sid_of(current), current)
            self.src = f"../api/builder/screen/{sid_of(current)}.html"

    def send(self, event):
        with self.lock:
            self.out(event)

    def state(self, **extra):
        running = [s for s in self.steps if s["status"] == "running"]
        return {
            "final": False, "steps": [dict(s) for s in self.steps], "live": self.live,
            "phase": running[-1]["title"] if running else "Thinking…",
            "title": self.title, "yaml": self.yaml, "lines": self.yaml.count("\n") + (1 if self.yaml else 0),
            "src": self.src, "partial": self.partial, "seconds": round(time.monotonic() - self.started), **extra,
        }

    def show(self, force=False):
        """Sends the card, at most a few times a second unless something new started."""
        with self.lock:
            now = time.monotonic()
            if force or now - self.shown >= 0.35:
                self.shown = now
                self.out({"ui": card(self.state())})

    def step(self, title, output=None):
        with self.lock:
            self.steps.append({"id": str(len(self.steps)), "title": title, "status": "running", "output": output})
            self.show(force=True)

    def update(self, **change):
        """Changes the step in progress."""
        with self.lock:
            if self.steps and self.steps[-1]["status"] == "running":
                self.steps[-1].update(change)
            self.show(force="status" in change)

    def running(self, kind):
        return bool(self.steps) and self.steps[-1]["status"] == "running" and self.steps[-1].get("kind") == kind

    def writing(self, chunk, finished=False):
        """The screen as far as Claude has written it: the YAML tab shows it, and the preview
        shows as much of it as renders, tried a little at a time on the side. The SDK's own
        snapshot leaves out a string until it's finished, so the input is read here."""
        self.input += chunk
        now = time.monotonic()
        if now - self.parsed < 0.3 and not finished:
            return
        self.parsed = now
        try:
            import jiter
            args = jiter.from_json(self.input.encode(), partial_mode="trailing-strings")
        except (ImportError, ValueError):
            return
        if not isinstance(args, dict):
            return
        title = args.get("title")
        if isinstance(title, str) and title:
            self.title = title
        if self.tool == "edit_screen":
            return self.editing(args.get("edits"), finished)
        text = args.get("yaml")
        if not isinstance(text, str):
            return
        with self.lock:
            self.yaml = text
            lines = text.count("\n")
            self.update(title=f"{self.fixing or 'Writing ' + (self.title or 'the screen')} · {lines} lines")
            at, seen = self.tried
            # A fix is the whole screen again, from the top: the preview keeps the last one.
            if finished or self.fixing or self.rendering or lines - seen < 6 or time.monotonic() - at < 1.2 or "root:" not in text:
                return
            self.tried, self.rendering = (time.monotonic(), lines), True
        threading.Thread(target=self.preview, args=(text, self.round), daemon=True).start()

    def editing(self, edits, finished):
        """Edits as they come: each one finished (all but the one still arriving) is made to
        the screen, which the YAML tab and the preview show, so it changes edit by edit."""
        if not isinstance(edits, list) or not isinstance(self.base, str):
            return
        whole = edits if finished else edits[:-1]
        text, _ = apply_edits(self.base, whole) if whole else (self.base, None)
        with self.lock:
            n = len(edits)
            self.update(title=f"{self.fixing or 'Changing ' + (self.title or 'the screen')} · {n} edit{'s' if n != 1 else ''}")
            # One preview at a time; a newer edit is tried with the next chunk.
            if text is None or len(whole) <= self.changes or finished or self.rendering:
                return
            self.changes, self.yaml, self.rendering = len(whole), text, True
        threading.Thread(target=self.preview, args=(text, self.round), daemon=True).start()

    def preview(self, text, round):
        try:
            sid = draft(self.irender, text, self.title)
        except OSError:
            sid = None
        with self.lock:
            self.rendering = False
            if sid and round != self.round:
                # Too late: the screen it was of is finished.
                path = screen_file(sid + ".html")
                if path and not screen_file(sid + ".yaml"):
                    os.remove(path)
            elif sid:
                self.drafts.append(sid)
                self.src, self.partial = f"../api/builder/screen/{sid}.html", True
                self.show(force=True)

    def rejected(self, text):
        """irender found problems: the preview shows as much of the screen as renders while
        Claude fixes it."""
        try:
            sid = draft(self.irender, text if text.endswith("\n") else text + "\n", self.title)
        except OSError:
            sid = None
        with self.lock:
            if sid:
                self.drafts.append(sid)
                self.src, self.partial = f"../api/builder/screen/{sid}.html", True

    def written(self):
        """The screen is all there: no more previews of it."""
        with self.lock:
            self.round += 1

    def done(self, screen):
        """The last card: the screen as accepted, or the steps alone when there's none."""
        with self.lock:
            # A step still going when it ends went no further.
            for s in self.steps:
                if s["status"] == "running":
                    s["status"] = "done" if screen else "error"
            # The previews of unfinished screens aren't shown any more.
            for d in self.drafts:
                path = screen_file(d + ".html")
                if (not screen or d != screen[0]) and path and not screen_file(d + ".yaml"):
                    os.remove(path)
            if screen:
                sid, self.title, self.yaml = screen
                self.src, self.partial = f"../api/builder/screen/{sid}.html", False
                state = self.state(final=True, built=True, id=sid, live="", phase="")
            elif self.current:
                # No new screen: the one there was stays, as it was.
                self.yaml, self.partial = self.current[1], False
                self.src = f"../api/builder/screen/{self.current[0]}.html"
                state = self.state(final=True, id=self.current[0], live="", phase="")
            else:
                self.src, self.partial = None, False
                state = self.state(final=True, live="", phase="")
            self.out({"ui": card(state)})


def slug(title):
    return re.sub(r"[^a-z0-9]+", "-", (title or "screen").lower()).strip("-") or "screen"


def conversation(messages, current):
    """The page's messages as the API wants them: words only, roles alternating, starting with
    the user's, and the screen as it is now with the last message."""
    out = []
    for m in messages or []:
        role, text = m.get("role"), m.get("content")
        if role not in ("user", "assistant") or not isinstance(text, str) or not text.strip():
            continue
        if out and out[-1]["role"] == role:
            out[-1]["content"] += "\n\n" + text
        else:
            out.append({"role": role, "content": text})
    while out and out[0]["role"] != "user":
        out.pop(0)
    if not out or out[-1]["role"] != "user":
        return None
    if isinstance(current, str) and current.strip():
        out[-1]["content"] = f"The screen as it is now:\n\n```yaml\n{current}\n```\n\n{out[-1]['content']}"
    return out


def reply(irender, body, send):
    """Answers one message: Claude's words as they stream, a card of what it's doing (its
    thinking, the screen as it's written and checked) sent again as that changes, and last
    the card of the screen. `send` writes one server-sent event."""
    try:
        import anthropic
    except ImportError:
        return send({"content": "The screen builder's model client isn't installed in the Python that runs `serve.py`. From the repository, in a venv:\n\n```sh\npython3 -m venv .venv && .venv/bin/pip install anthropic\n.venv/bin/python examples/serve.py\n```"})
    key = env_key()
    convo = conversation(body.get("messages"), body.get("current"))
    if convo is None:
        return send({"content": "Write what you'd like on the screen."})
    effort = EFFORT.get(body.get("model"), "medium")
    try:
        client = anthropic.Anthropic(api_key=key) if key else anthropic.Anthropic()
        system = [{"type": "text", "text": system_prompt(irender), "cache_control": {"type": "ephemeral", "ttl": "1h"}}]
    except (OSError, subprocess.CalledProcessError) as e:
        return send({"content": f"The iRender reference couldn't be read ({e}). Build the CLI (`cargo build -p irender-cli`) or set IRENDER."})

    progress = Progress(irender, send, body.get("current"))
    # The screen as it is: what edits apply to, and changed by each one made.
    working = body.get("current") if isinstance(body.get("current"), str) and body.get("current").strip() else None
    if working and isinstance(body.get("title"), str):
        progress.title = body["title"]
    progress.step("Reading your request")
    progress.steps[-1]["kind"] = "read"
    screen = None  # (id, title, yaml) of the last one accepted
    failures, problems = 0, 0
    try:
        for _ in range(MAX_ROUNDS):
            try:
                with client.beta.messages.stream(
                    model=MODEL,
                    max_tokens=64000,
                    system=system,
                    tools=[TOOL, EDIT_TOOL],
                    # Summaries of Claude's thinking, shown as it thinks.
                    thinking={"type": "adaptive", "display": "summarized"},
                    output_config={"effort": effort},
                    # Should Claude decline, the request runs again on a model chosen for it.
                    betas=["server-side-fallback-2026-07-01"],
                    fallbacks="default",
                    messages=convo,
                ) as stream:
                    for event in stream:
                        if event.type == "content_block_start":
                            kind = event.content_block.type
                            if progress.running("read") or progress.running("think"):
                                progress.update(status="done", title=progress.steps[-1]["title"] if progress.running("think") else "Read your request")
                            if kind == "thinking":
                                progress.step("Thinking")
                                progress.steps[-1]["kind"] = "think"
                                progress.thought, progress.thinking_since = "", time.monotonic()
                            elif kind == "tool_use":
                                # What Claude says after the screen starts a paragraph of its own.
                                progress.send({"content": "\n\n"})
                                progress.fixing = f"Fixing {problems} problem{'s' if problems != 1 else ''}" if problems else ""
                                progress.tool, progress.base, progress.changes = event.content_block.name, working, 0
                                progress.step(progress.fixing or ("Changing the screen" if progress.tool == "edit_screen" else "Writing the screen"))
                                progress.steps[-1]["kind"] = "write"
                                progress.input, progress.parsed, progress.tried = "", 0.0, (0.0, 0)
                        elif event.type == "thinking":
                            progress.thought += event.thinking
                            progress.live = tail(progress.thought)
                            progress.update(output=progress.thought.strip())
                        elif event.type == "content_block_stop" and progress.running("think"):
                            progress.live = ""
                            progress.update(status="done", title=f"Thought for {max(1, round(time.monotonic() - progress.thinking_since))} s")
                        elif event.type == "text":
                            progress.send({"content": event.text})
                        elif event.type == "input_json":
                            progress.writing(event.partial_json)
                        elif event.type == "content_block_stop" and progress.running("write"):
                            progress.writing("", finished=True)
                            progress.written()
                            if progress.tool == "edit_screen":
                                n = progress.input.count('"old"')
                                progress.update(status="done", title=f"Made {n} edit{'s' if n != 1 else ''} to {progress.title or 'the screen'}")
                            else:
                                progress.update(status="done", title=f"{'Rewrote' if progress.fixing else 'Wrote'} {progress.title or 'the screen'} · {progress.yaml.count(chr(10)) + 1} lines")
                    message = stream.get_final_message()
            except ValueError:
                # Tool input that isn't JSON at all: ask again.
                failures += 1
                if failures > 2:
                    return progress.send({"content": "\n\nThe screen came back garbled twice. Try again."})
                progress.written()
                progress.update(status="error", title="The screen came back garbled; asking again")
                continue
            except anthropic.AuthenticationError:
                return progress.send({"content": "\n\nThe API key was refused. Check `ANTHROPIC_API_KEY` in `examples/.env`; it's read on each message."})
            except anthropic.RateLimitError:
                return progress.send({"content": "\n\nThe API is rate limiting this key; try again in a minute."})
            except anthropic.APIStatusError as e:
                return progress.send({"content": f"\n\nThe API answered {e.status_code}: {e.message}"})
            except anthropic.APIConnectionError:
                return progress.send({"content": "\n\nThe model couldn't be reached. Check the connection and try again."})
            except TypeError as e:
                # The SDK's way of saying it found no credentials.
                if "authentication" in str(e):
                    return progress.send({"content": no_key(e)})
                raise

            convo.append({"role": "assistant", "content": message.content})
            uses = [b for b in message.content if b.type == "tool_use"]
            if message.stop_reason == "refusal":
                progress.send({"content": "\n\nThat one was declined; try asking differently."})
                break
            if not uses:
                break
            if message.stop_reason == "max_tokens":
                progress.send({"content": "\n\nThe screen was too long to finish. Ask for a smaller one, or for it in parts."})
                break
            results = []
            for use in uses:
                args = use.input if isinstance(use.input, dict) else {}
                title = args.get("title")
                if use.name == "edit_screen":
                    if working is None:
                        results.append({"type": "tool_result", "tool_use_id": use.id, "is_error": True, "content": "There's no screen yet: call set_screen with the whole document."})
                        continue
                    text, wrong = apply_edits(working, args.get("edits"))
                    if wrong:
                        progress.step("An edit didn't match the screen")
                        progress.update(status="error", output=wrong)
                        results.append({"type": "tool_result", "tool_use_id": use.id, "is_error": True, "content": wrong})
                        continue
                    title = title if isinstance(title, str) and title.strip() else progress.title or "Screen"
                else:
                    text = args.get("yaml")
                    if use.name != "set_screen" or not isinstance(text, str) or not text.strip():
                        results.append({"type": "tool_result", "tool_use_id": use.id, "is_error": True, "content": "Call set_screen with `title` and the whole document as `yaml`."})
                        continue
                    title = title if isinstance(title, str) and title.strip() else "Screen"
                # Edits from here on apply to this, problems or not.
                working, progress.yaml = text, text
                progress.step("Checking it with irender")
                ok, said = check(irender, text)
                if not ok:
                    problems = len([l for l in said.splitlines()[1:] if l.strip()]) or 1
                    progress.rejected(text)
                    progress.update(status="error", title=f"irender found {problems} problem{'s' if problems != 1 else ''}", output=said)
                    kept = " Your edits were made; fix these with more edits to the screen as it is now." if use.name == "edit_screen" else ""
                    results.append({"type": "tool_result", "tool_use_id": use.id, "is_error": True, "content": (said or "The document didn't validate.") + kept})
                    continue
                try:
                    sid = save(irender, text, title)
                except (OSError, subprocess.CalledProcessError) as e:
                    progress.update(status="error", title="It didn't render", output=str(e))
                    results.append({"type": "tool_result", "tool_use_id": use.id, "is_error": True, "content": f"It validated but didn't render: {e}"})
                    continue
                screen = (sid, title, text)
                warnings = "\n".join(l for l in said.splitlines() if "warning" in l)
                progress.update(status="done", title="Checked with irender: no problems" if not warnings else "Checked with irender: warnings only", output=warnings or None)
                results.append({"type": "tool_result", "tool_use_id": use.id, "content": "Accepted: the user sees it now." + (f"\n\nWarnings to fix next time it changes:\n{warnings}" if warnings else "")})
            convo.append({"role": "user", "content": results})
        else:
            if screen is None:
                progress.send({"content": "\n\nThe screen still had problems after several tries. Ask again, perhaps for something smaller."})
    finally:
        progress.done(screen)


def tail(text, size=220):
    """The end of what Claude is thinking, from a sentence's start when there is one."""
    text = " ".join(text.split())
    if len(text) <= size:
        return text
    cut = text[-size:]
    start = max(cut.find(". ") + 2, 0) if ". " in cut[: size // 2] else 0
    return ("…" if start == 0 else "") + cut[start:]


def no_key(error):
    return (
        "No API key was found. Put it in `examples/.env`:\n\n```sh\nANTHROPIC_API_KEY=sk-ant-…\n```\n\n"
        f"It's read on each message, so there's no need to restart the server. ({error})"
    )
