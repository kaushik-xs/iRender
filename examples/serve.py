#!/usr/bin/env python3
"""Serves the rendered examples, plus the live endpoints the chart gallery reads.

    examples/build.sh
    python3 examples/serve.py                 # http://localhost:8000, from target/site
    python3 examples/serve.py 8080 out/site

Live endpoints, under any folder (the gallery asks for charts/api/live/...):
  api/live/metrics  JSON: the current cpu, memory and requests, smooth over time
  api/live/stream   server-sent events: an order every second
  api/chat          POST: the chats in the UI kit gallery and the chat block. Streams a canned
                    reply as server-sent events. "chart …" also gets UI as JSON (`ui`), which the
                    page renders: in the browser with irender-wasm, or through api/render.
                    "photos …" gets UI rendered here (`html`, with `irender render --embed`).
  api/render        POST { ui }: a message's UI rendered to markup, under the untrusted policy
  api/picture       an SVG picture for a `ui-image` prompt (`?prompt=a harbour at dawn`), for
                    `irender render --picture-url "api/picture?prompt={prompt}"`. A stand-in that
                    draws a scene from the prompt's words (dawn, night, sea, garden, room, city …)
                    the same way each time; a real host calls an image generator or a stock
                    search here instead, keeps what it gets and answers that.
  api/budget        JSON: the projects under a team in the budget block (`?parent=<team id>`),
                    for ui-data-table's `childrenUrl`.
  api/shipments     JSON: 5,000 made-up shipments for the data table blocks, a batch at a time.
                    Takes ui-data-table's query: offset, limit, sort (`-eta,id`), q (search),
                    filters (JSON conditions; a plain day against a time is read in tz,
                    the table's timeZone) and delay (ms); answers { rows, total }.
                    With facets=<fields>, also { facets: { <field>: [{ value, count }] } },
                    each counted under every filter but the field's own; with
                    summary=<field>:sum,…, also { summary: { "<field>:sum": n } }.
                    With groupBy=<field>, answers a row per group ({ <field>, count, value });
                    with group=<value> too, that group's rows, a batch at a time.
  api/upload        POST multipart (field `file`): keeps the file in memory for this run and
                    answers { id, url } for ui-file-upload. Files over 10 MB get 413.
  api/available JSON: whether a name is free (`?value=<name>`), for ui-form's `remote` rule:
                { valid } or { valid: false, message }. admin, root, support, help, imran and
                ada are taken; with `&space=design` (or ops), so are that workspace's codes.
  api/twin/plant         JSON: the packing hall's machines, vehicles and sensors (block twin-01), by id:
                         { "cv-1": { status, speed, temp }, …, "plant": { output, oee, … } }. A motor
                         on line 1 overheats and line 2 stops for a while every few minutes.
  api/twin/plant/stream  the same, as server-sent events, once a second
  api/twin/coldstore     JSON: the cold store's sensors and doors (block twin-02); freezer B's door
                         is left open now and then and its sensors warm up.
  api/twin/bottling       JSON: the bottling line in block twin-04, by id: silos, the pasteuriser,
                         the mixer, filler, capper, checkweigher, conveyors, the bottles on the belt,
                         cold store and room sensors, and "line" (product, batch, speed, counts).
                         The pasteuriser dips under 72 °C and diverts now and then, which stops the
                         line; a cold store sensor warms up later in the same five minutes.
  api/twin/bottling/stream  the same, as server-sent events, once a second
  api/tickets   JSON: 400 made-up support tickets (block data-table-09), with ui-data-table's
                query as api/shipments (offset, limit, sort, q, filters, facets). Each names
                its requester and assignee (`requesterId`, `assigneeId`: api/people) and
                its account (`accountId`: api/accounts) by id only.
  api/directory JSON: 2,000 people for ui-transfer-list's `optionsUrl`, `?q=&offset=&limit=`,
                as { options: [{ value, label, description }], total }.
  api/staff     JSON: the same 2,000 people for ui-approval's `peopleUrl`, `?q=&limit=`, as
                { people: [{ id, name }] }: names (or teams) with what's typed in them.
  api/tree      JSON: a tree's children, `?parent=<id>`, for ui-tree's `childrenUrl`: folders
                of folders, and Archive with 1,500 files in it.
  api/people    JSON: people by id, many at a time (`?ids=u-01,u-02`, a list) after 600 ms,
                or one (`api/people/u-01`); an unknown id is left out, or 404.
  api/people/<id>/verify  POST: marks the person's email verified (block data-table-09).
  api/accounts/<id>  JSON: one account, after 250 ms: for a source that fetches one at a time.
                With an ETag: asked again with If-None-Match, it answers 304 when unchanged.
  api/appointments   JSON: a clinic's day (block clinic-01), `?day=YYYY-MM-DD&clinician=<id>`:
                { rows, total, cursor }, each naming its patient and clinician by id only.
                Every 20 seconds something changes (a status moves on, or a visit is
                cancelled); `since=<cursor>` answers only that: { rows, deleted, cursor }.
  api/clinicians     JSON: clinicians by id, `?ids=c-1,c-2`, after 400 ms.
  api/patients/batch POST { ids }: patients by id after 700 ms, as { data: { <id>: patient } }.
  api/patients/<id>  PATCH { phone, allergies, version }: saved when `version` is the
                patient's (it goes up by one), else 409 with the patient as it is now; an
                empty phone is 422.
  api/patients/<id>/touch  POST: someone else changes the patient's phone (block clinic-01).
  api/patients/changes  GET: the patients changed (touched or saved) since `since=<cursor>`,
                as { data: [patient], cursor }; without `since`, only the cursor.
  api/records   POST anything as JSON: answers { id, size }, the same for the same x-queued-id.
  api/uploads/<id>/<name>  GET: an uploaded file back.
  api/tus       A tus 1.0 server (POST, HEAD, PATCH, DELETE api/tus/<id>), up to 200 MB a file,
                for resumable uploads; a finished one is kept as an upload above.
  api/upload-sign  POST { name, size, type }: where to PUT the file, as storage would sign it:
                { url: api/storage/<id>?sig=…, id, fileUrl }. PUT there, with the signature.
  api/upload-done  POST { url, name, … }: a tus upload recorded, answered { id, url }.
  api/inbox     JSON: an in-app inbox (block inbox-01), shaped as message-flow's client API:
                `?cursor=&limit=20&unread_only=true` answers { items, next_cursor,
                unread_count }, newest first, items as { id, title, body, body_format
                (text, html or markdown), action_url, icon_url, category, data, seen, read,
                created_at }. POST api/inbox/<id>/read, /unread and /archive answer
                { message, unread_count }; POST api/inbox/read-all ({ category }) answers
                { updated, unread_count }, api/inbox/seen { updated }. Kept for this run;
                the count stops at 100. `?fail=archive` makes archiving fail (500).
                POST api/inbox/new adds a notification at the top (to try the bell's ring),
                answered { message, unread_count }.
  api/push/vapid-public-key  JSON { public_key }: a VAPID key to subscribe under (block
                keep-01), shaped as message-flow's. It's the public demo key from Google's
                web-push examples: subscribing works, but nothing here can push with it.
  api/push/subscriptions  POST the browser's subscription JSON ({ endpoint, keys }), kept
                for this run; DELETE { endpoint } forgets it. GET lists their endpoints.
  api/board     JSON: a support queue as a board (block kanban-03), from the tickets above.
                Without `status`, { columns, tickets }: each status with its `count`, and
                its first `limit` tickets (default 8). With `status=<s>&after=<id>`, that
                status's next `limit` after ticket <id>, as { tickets, columns }, after
                400 ms. POST api/board/move { id, status, prev, next } puts a ticket in
                status <s> between tickets `prev` and `next` (either may be null), and
                answers { ticket, columns }. Kept for this run.
  api/builder/chat   POST: the screen builder (builder/index.html). Claude writes an iRender screen
                from the conversation, checked with irender until it validates: its words
                stream as server-sent events, then the screen's card as `ui`. Needs
                the anthropic package (run serve.py from a venv
                that has it) and ANTHROPIC_API_KEY in examples/.env. See
                examples/screen_builder.py.
  api/builder/screen/<id>.html, .yaml   a screen the builder made, rendered, and its YAML.
UI is rendered by the CLI: set IRENDER to the binary (default target/debug/irender).
"""

import json
import math
import os
import random
import subprocess
import sys
import time
from datetime import datetime, timezone
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError

import screen_builder

REGIONS = ["Europe", "Asia", "Americas"]
HERE = os.path.dirname(os.path.abspath(__file__))
IRENDER = os.environ.get("IRENDER", os.path.join(HERE, "..", "target", "debug", "irender"))
# Prompts that get UI: the first word in the message picks the reply.
REPLIES = os.path.join(HERE, "blocks", "chat-replies")
# Prompts that get UI: a word in the message picks the reply. "chart" sends the UI as
# JSON for the page to render; "photos" renders it here and sends the markup.
UI_REPLIES = {
    "chart": ("Here are this year's sales by month. Switch the range above the chart.", "chart.json"),
    "photos": ("Here are a few of Lisbon's sights. Scroll or use the arrows for more.", "photos.yaml"),
}
# Asked for a "table": formatting of every kind, streamed a few characters at a time, so
# each piece stops partway through something.
TABLE_REPLY = (
    "Here are the **three plans** side by side, from the [pricing page](https://example.com/pricing):\n\n"
    "| Plan | Price | Best for |\n| --- | --- | --- |\n"
    "| **Starter** | $0 | Trying it _out_ |\n"
    "| **Team** | $12 | Groups of up to `20` |\n"
    "| **Business** | $30 | ~~Everyone~~ Larger companies |\n\n"
    "Most teams your size pick **Team**. To switch:\n\n"
    "1. Open *Settings*, then **Billing**\n"
    "2. Pick the plan, or run `acme plan set team`\n\n"
    "```bash\nacme plan set team --seats 12\n```\n"
)
_rendered = {}
# Uploaded files, in memory for this run: id -> (name, type, bytes).
UPLOADS = {}
# Records sent by the app blocks: queued id -> record id.
TAKEN = {"admin", "root", "support", "help", "imran", "ada"}
# A company directory, for a transfer list that loads its options as they're searched.
DIRECTORY = [
    {"value": f"e{i:04d}", "label": f"{f} {m}. {l}", "description": t}
    for i, (f, m, l, t) in enumerate(
        ((f, "ABCDE"[b // 20], l, ["Sales", "Support", "Finance", "Engineering", "Operations", "People"][(a * 7 + b) % 6]) for a, f in enumerate(["Aarav", "Ada", "Bea", "Chen", "Dara", "Elif", "Femi", "Gia", "Hugo", "Ines", "Jun", "Kofi", "Lena", "Mateo", "Nia", "Omar", "Priya", "Quinn", "Ravi", "Sara"]) for b, l in enumerate(["Shah", "Okafor", "Lind", "Wu", "Novak", "Kaya", "Adeyemi", "Rossi", "Martin", "Silva", "Park", "Mensah", "Vogel", "Ruiz", "Bello", "Haddad", "Iyer", "Doyle", "Rao", "Berg"] * 5)),
        start=1,
    )
]


# Project codes taken in each workspace (the gallery's form, `remote` with `with`).
TAKEN_IN = {"design": {"atlas", "orbit"}, "ops": {"atlas", "pager"}}
RECORDS = {}
MAX_UPLOAD = 10 * 1024 * 1024
# Resumable (tus) uploads under way: id -> { length, data, name, type, done (an UPLOADS id) }.
TUS = {}
MAX_TUS = 200 * 1024 * 1024
# Signed storage addresses: id -> (signature, name, type).
SIGNED = {}
# Push subscriptions sent by block keep-01: endpoint -> the browser's subscription JSON.
PUSH_SUBSCRIPTIONS = {}
PUSH_PUBLIC_KEY = "BEl62iUYgUivxIkv69yViEuiBIa-Ib9-SkvMeAtA3LFgDzkrxZJjSgSnfckjBJuBkr3qBUYIHBQFLXYp5Nksh8U"


def make_inbox(n=46):
    """The inbox of block inbox-01, newest first; dates spread over the last weeks."""
    rng = random.Random(7)
    now = time.time()
    kinds = [
        ("billing", "Invoice {n} was paid", "<p>Payment of <b>{amount}</b> received by card.</p>", "html", "#invoices/{n}"),
        ("mentions", "Asha mentioned you", "**Asha** mentioned you in [the Q{q} plan](#plans/{q}): _can you check the numbers?_", "markdown", "#plans/{q}"),
        ("system", "Export ready", "Your export of {count} records is ready to download.", "text", "https://example.com/exports/{n}"),
        ("security", "New sign-in", "A new sign-in from {place}. If this wasn't you, change your password.", "text", "#security"),
        ("tasks", "Task assigned to you", "Review the onboarding checklist by {day}.", "text", "#tasks/{n}"),
    ]
    places = ["Chrome on macOS", "Safari on iPhone", "Firefox on Windows"]
    days = ["Monday", "Tuesday", "Friday"]
    items = []
    t = now - 4 * 60
    for i in range(n):
        category, title, body, fmt, url = kinds[i % len(kinds)]
        v = {"n": 1040 - i, "q": 1 + i % 4, "amount": f"${rng.randint(120, 4800):,}", "count": rng.randint(200, 9000), "place": places[i % 3], "day": days[i % 3]}
        read = i >= 5 and rng.random() < 0.7
        items.append({
            "id": f"msg-{1000 - i}", "title": title.format(**v), "body": body.format(**v), "body_format": fmt,
            "action_url": url.format(**v), "icon_url": None, "category": category, "data": {},
            "seen": read, "read": read, "archived": False,
            "created_at": datetime.fromtimestamp(t, timezone.utc).isoformat().replace("+00:00", "Z"),
        })
        t -= rng.randint(20 * 60, 14 * 3600)
    return items


INBOX = make_inbox()


def inbox_unread():
    return min(100, sum(1 for m in INBOX if not m["read"] and not m["archived"]))


def inbox_view(m):
    return {k: v for k, v in m.items() if k != "archived"}


def inbox_feed(query):
    """A page of the inbox after `cursor` (the last id of the page before)."""
    limit = max(1, min(100, int(query.get("limit") or 20)))
    rows = [m for m in INBOX if not m["archived"] and (query.get("unread_only") != "true" or not m["read"])]
    if query.get("category"):
        rows = [m for m in rows if m["category"] == query["category"]]
    start = 0
    if query.get("cursor"):
        ids = [m["id"] for m in rows]
        start = ids.index(query["cursor"]) + 1 if query["cursor"] in ids else len(rows)
    page = rows[start:start + limit]
    more = start + limit < len(rows)
    return {"items": [inbox_view(m) for m in page], "next_cursor": page[-1]["id"] if more and page else None, "unread_count": inbox_unread()}


def make_shipments(n=5000):
    rng = random.Random(42)
    carriers = ["DHL", "FedEx", "UPS", "Maersk", "DB Schenker", "Kuehne+Nagel"]
    cities = ["Rotterdam", "Hamburg", "Shanghai", "Singapore", "Los Angeles", "Dubai", "Mumbai", "Santos", "Antwerp", "Busan"]
    # Departures from their own generator, so the rest stays as it was.
    when = random.Random(7)
    out = []
    for i in range(n):
        origin, dest = rng.sample(cities, 2)
        status = rng.choices(["In transit", "Delivered", "Delayed", "Customs", "Booked"], [5, 6, 1, 1, 2])[0]
        out.append({
            "id": f"SHP-{100000 + i}",
            "carrier": rng.choice(carriers),
            "origin": origin,
            "destination": dest,
            "mode": rng.choice(["Sea", "Air", "Road", "Rail"]),
            "status": status,
            "weight": round(rng.uniform(40, 24000), 1),
            "value": round(rng.uniform(800, 250000), 2),
            "eta": f"2026-{rng.randint(1, 12):02d}-{rng.randint(1, 28):02d}",
            "departed": f"2026-{when.randint(1, 12):02d}-{when.randint(1, 28):02d}T{when.randint(0, 23):02d}:{when.choice(['00', '15', '30', '45'])}:00Z",
            "progress": 100 if status == "Delivered" else 0 if status == "Booked" else rng.randint(5, 95),
        })
    return out


SHIPMENTS = make_shipments()


def make_people(n=60):
    rng = random.Random(7)
    first = ["Ada", "Grace", "Alan", "Katherine", "Linus", "Margaret", "Dennis", "Barbara", "Ken", "Frances", "Tim", "Radia", "Guido", "Hedy", "John", "Sophie"]
    last = ["Okafor", "Lindqvist", "Tanaka", "Moreau", "Silva", "Novak", "Haddad", "Iyer", "Kowalski", "Mensah", "Rossi", "Byrne", "Nakamura", "Duarte", "Fischer"]
    teams = ["Support", "Billing", "Onboarding", "Engineering", "Success"]
    out = {}
    for i in range(1, n + 1):
        name = f"{rng.choice(first)} {rng.choice(last)}"
        pid = f"u-{i:02d}"
        out[pid] = {
            "id": pid, "name": name, "email": name.lower().replace(" ", ".") + "@example.com",
            "title": rng.choice(["Agent", "Senior agent", "Lead", "Customer", "Admin", "Manager"]),
            "team": rng.choice(teams), "phone": f"+1 555 {rng.randint(100, 999)} {rng.randint(1000, 9999)}",
        }
    return out


PEOPLE = make_people()


def make_accounts(n=20):
    rng = random.Random(9)
    names = ["Northwind", "Contoso", "Fabrikam", "Globex", "Initech", "Umbrella", "Soylent", "Hooli", "Vandelay", "Wonka", "Stark", "Wayne", "Acme", "Tyrell", "Cyberdyne", "Aperture", "Massive", "Oscorp", "Gringotts", "Monarch"]
    return {f"acc-{i:02d}": {"id": f"acc-{i:02d}", "name": names[i - 1], "plan": rng.choice(["Free", "Team", "Business", "Enterprise"]), "region": rng.choice(REGIONS)} for i in range(1, n + 1)}


ACCOUNTS = make_accounts()


def make_tickets(n=400):
    rng = random.Random(11)
    subjects = ["Can't sign in", "Invoice shows the wrong amount", "Export times out", "Add a seat", "Webhook stopped firing", "Password reset email missing",
                "Change the billing contact", "Slow dashboard", "Import fails on row 12", "Two-factor codes rejected", "Cancel the trial", "API rate limit"]
    agents = [f"u-{i:02d}" for i in range(1, 11)]
    out = []
    for i in range(n):
        status = rng.choices(["Open", "Pending", "On hold", "Solved"], [5, 3, 1, 4])[0]
        out.append({
            "id": f"T-{4100 + i}", "subject": rng.choice(subjects), "status": status,
            "priority": rng.choices(["Low", "Normal", "High", "Urgent"], [3, 6, 3, 1])[0],
            "opened": f"2026-{rng.randint(9, 11):02d}-{rng.randint(1, 28):02d}",
            "requesterId": f"u-{rng.randint(11, 60):02d}", "assigneeId": None if status == "Open" and rng.random() < 0.2 else rng.choice(agents),
            "accountId": f"acc-{rng.randint(1, 20):02d}",
        })
    return out


TICKETS = make_tickets()
# The board's order of the tickets (block kanban-03): a rank each, lower first.
BOARD_RANK = {t["id"]: float(i) for i, t in enumerate(TICKETS)}
BOARD_STATUSES = [("Open", "info"), ("Pending", "warning"), ("On hold", "neutral"), ("Solved", "success")]


def board_columns():
    return [{"status": s, "name": s, "tone": tone, "count": sum(1 for t in TICKETS if t["status"] == s)} for s, tone in BOARD_STATUSES]


def board_card(t):
    return {k: t[k] for k in ("id", "subject", "status", "priority", "opened")}


def board_tickets(status, after=None, limit=8):
    """Tickets in `status` by rank, the `limit` after ticket `after` (or the first)."""
    rows = sorted((t for t in TICKETS if t["status"] == status), key=lambda t: BOARD_RANK[t["id"]])
    ids = [t["id"] for t in rows]
    start = ids.index(after) + 1 if after in ids else 0
    return [board_card(t) for t in rows[start:start + limit]]


def board(query):
    limit = max(1, min(50, int(query.get("limit") or 8)))
    if query.get("status"):
        time.sleep(0.4)
        return {"tickets": board_tickets(query["status"], query.get("after"), limit), "columns": board_columns()}
    return {"columns": board_columns(), "tickets": [c for s, _ in BOARD_STATUSES for c in board_tickets(s, None, limit)]}


def board_move(change):
    """Ticket `id` to `status`, ranked between `prev` and `next` (by their ranks)."""
    t = next((t for t in TICKETS if t["id"] == change.get("id")), None)
    if t is None or change.get("status") not in [s for s, _ in BOARD_STATUSES]:
        return None
    t["status"] = change["status"]
    lo, hi = BOARD_RANK.get(change.get("prev")), BOARD_RANK.get(change.get("next"))
    BOARD_RANK[t["id"]] = (lo + hi) / 2 if lo is not None and hi is not None else lo + 1 if lo is not None else hi - 1 if hi is not None else BOARD_RANK[t["id"]]
    return {"ticket": board_card(t), "columns": board_columns()}


def listing(rows, query, searched_fields):
    """ui-data-table's query over `rows`: search, filters, facets, sort and a batch."""
    q = (query.get("q") or "").strip().lower()
    if q:
        rows = [r for r in rows if all(any(w in str(r.get(f) or "").lower() for f in searched_fields) for w in q.split())]
    searched = rows
    filters = json.loads(query.get("filters") or "{}")
    for field, cond in filters.items():
        rows = [r for r in rows if matches(r.get(field), cond)]
    extras = {}
    if query.get("facets"):
        extras["facets"] = {}
        for f in query["facets"].split(","):
            counts = {}
            for r in searched:
                if all(matches(r.get(k), c) for k, c in filters.items() if k != f):
                    counts[r.get(f)] = counts.get(r.get(f), 0) + 1
            extras["facets"][f] = [{"value": v, "count": n} for v, n in sorted(counts.items(), key=lambda x: str(x[0]))]
    for key in reversed([k for k in (query.get("sort") or "").split(",") if k]):
        field = key.lstrip("-")
        rows = sorted(rows, key=lambda r: (r.get(field) is None, str(r.get(field))), reverse=key.startswith("-"))
    offset = max(0, int(query.get("offset") or 0))
    limit = min(500, max(1, int(query.get("limit") or 50)))
    time.sleep(0.25)
    return {"rows": rows[offset:offset + limit], "total": len(rows), **extras}


CLINICIANS = {
    "c-1": {"id": "c-1", "name": "Dr. Amara Osei", "specialty": "Family medicine", "room": "1"},
    "c-2": {"id": "c-2", "name": "Dr. Lukas Weber", "specialty": "Paediatrics", "room": "2"},
    "c-3": {"id": "c-3", "name": "Dr. Priya Raman", "specialty": "Dermatology", "room": "3"},
    "c-4": {"id": "c-4", "name": "Dr. Tomás Ortega", "specialty": "Cardiology", "room": "4"},
    "c-5": {"id": "c-5", "name": "Nurse Hana Sato", "specialty": "Vaccinations", "room": "5"},
}


def make_patients(n=90):
    rng = random.Random(13)
    first = ["Mia", "Noah", "Zara", "Omar", "Lena", "Kofi", "Ines", "Ravi", "Elsa", "Yusuf", "Chloe", "Mateo", "Aiko", "Sven", "Leila", "Dev"]
    last = ["Brennan", "Achebe", "Castillo", "Dubois", "Eriksen", "Farouk", "Gallo", "Horvat", "Ito", "Jansen", "Kaur", "Larsen", "Mbeki"]
    out = {}
    for i in range(1, n + 1):
        pid = f"pt-{i:03d}"
        out[pid] = {
            "id": pid, "name": f"{rng.choice(first)} {rng.choice(last)}", "mrn": f"MRN-{rng.randint(100000, 999999)}",
            "born": f"{rng.randint(1945, 2022)}-{rng.randint(1, 12):02d}-{rng.randint(1, 28):02d}",
            "phone": f"+44 7{rng.randint(100, 999)} {rng.randint(100000, 999999)}",
            "allergies": rng.choice([[], [], ["Penicillin"], ["Latex"], ["Peanuts", "Shellfish"]]),
            "version": 1,
        }
    return out


PATIENTS = make_patients()
# The ids of patients as they change, in order: a cursor is how many there were.
PATIENT_CHANGES = []


STARTED = time.time()
NEXT = {"Booked": "Checked in", "Checked in": "Seen"}


def appointments(query):
    """The day's appointments, with what's changed since the server started: every 20
    seconds a visit's status moves on, or now and then it's cancelled. The cursor is the
    number of changes; `since` answers the rows changed after it and the ids deleted."""
    full = day_appointments(query)
    rows = {r["id"]: dict(r) for r in full}
    order = [r["id"] for r in full]
    now = int((time.time() - STARTED) // 20)
    since = query.get("since")
    since = int(since) if since and since.isdigit() and int(since) <= now else None
    changed, deleted = set(), set()
    for k in range(1, now + 1):
        rng = random.Random(f"{query.get('day')}-{query.get('clinician')}-{k}")
        live = [i for i in order if i in rows]
        if not live:
            break
        pick = rng.choice(live)
        if rng.random() < 0.15:
            del rows[pick]
            if since is not None and k > since:
                deleted.add(pick)
                changed.discard(pick)
        elif rows[pick]["status"] in NEXT:
            rows[pick]["status"] = NEXT[rows[pick]["status"]]
            if since is not None and k > since:
                changed.add(pick)
    if since is not None:
        return {"rows": [rows[i] for i in order if i in changed], "deleted": sorted(deleted), "cursor": str(now)}
    live = [rows[i] for i in order if i in rows]
    return {"rows": live, "total": len(live), "cursor": str(now)}


def day_appointments(query):
    """The day's appointments as booked: the same ones every time for a day."""
    day = query.get("day") or "2026-11-27"
    rng = random.Random(day)
    reasons = ["Check-up", "Follow-up", "Rash", "Chest pain", "Flu shot", "Blood pressure", "Ear ache", "Results", "Mole check", "Travel vaccine"]
    rows = []
    for c in CLINICIANS:
        for slot in sorted(rng.sample(range(16), rng.randint(3, 7))):
            hour, minute = 8 + slot // 2, 30 * (slot % 2)
            rows.append({
                "id": f"{day}-{c}-{slot}", "time": f"{day}T{hour:02d}:{minute:02d}", "at": f"{hour:02d}:{minute:02d}", "clinicianId": c,
                "patientId": rng.choice(list(PATIENTS)), "reason": rng.choice(reasons),
                "status": rng.choices(["Booked", "Checked in", "Seen", "No-show"], [5, 2, 3, 1])[0],
            })
    rows.sort(key=lambda r: r["time"])
    if query.get("clinician"):
        rows = [r for r in rows if r["clinicianId"] == query["clinician"]]
    time.sleep(0.3)
    return rows


def budget_projects(parent):
    """A team's projects for the budget block: the same ones every time for a team."""
    rng = random.Random(parent)
    names = ["Platform", "Migration", "Launch", "Research", "Hiring", "Tooling", "Compliance", "Partnerships"]
    rows = []
    for i, name in enumerate(rng.sample(names, rng.randint(2, 4))):
        months = {f"m{m}": rng.randint(2, 30) * 500 for m in range(12)}
        rows.append({"id": f"{parent}-P{i + 1}", "name": f"{name} project", "owner": rng.choice(["Ada", "Grace", "Alan", "Katherine"]), **months, "total": sum(months.values())})
    time.sleep(0.4)
    return rows


def on_day(v, tz):
    """A moment (`2026-03-01T14:30:00Z`) as the day it falls on in zone `tz`."""
    at = datetime.fromisoformat(v.replace("Z", "+00:00"))
    try:
        zone = ZoneInfo(tz)
    except (ZoneInfoNotFoundError, ValueError):
        zone = timezone.utc
    return at.astimezone(zone).date().isoformat()


def matches(v, c, tz=None):
    """ui-data-table's (and ui-chart's) filter conditions, enough of them for the blocks.
    With `tz` (the table's `timeZone`), a plain day against a moment is that zone's day."""
    if c is None or c == "" or c == []:
        return True
    if isinstance(c, list):
        return any(str(v) == str(x) for x in c)
    if isinstance(c, dict):
        if "contains" in c:
            return str(c["contains"]).lower() in str(v).lower()
        num = isinstance(v, (int, float))
        conv = (lambda x: float(x)) if num else str
        lo, hi = c.get("from"), c.get("to")
        day = lambda b: isinstance(b, str) and len(b) == 10
        if isinstance(v, str) and "T" in v and (day(lo) or day(hi)):
            v = on_day(v, tz or "UTC")
        if lo not in (None, "") and conv(v) < conv(lo):
            return False
        if hi not in (None, "") and conv(v) > conv(hi):
            return False
        return True
    return str(v) == str(c)


SUMMARIES = {
    "sum": lambda vs: round(sum(vs), 2),
    "avg": lambda vs: round(sum(vs) / len(vs), 2) if vs else None,
    "min": lambda vs: min(vs, default=None),
    "max": lambda vs: max(vs, default=None),
}


def shipments(query):
    rows = SHIPMENTS
    q = (query.get("q") or "").strip().lower()
    if q:
        rows = [r for r in rows if all(any(w in str(r[f]).lower() for f in ("id", "carrier", "origin", "destination")) for w in q.split())]
    searched = rows
    filters = json.loads(query.get("filters") or "{}")
    tz = query.get("tz")
    for field, cond in filters.items():
        rows = [r for r in rows if matches(r.get(field), cond, tz)]
    extras = {}
    if query.get("facets"):
        extras["facets"] = {}
        for f in query["facets"].split(","):
            counts = {}
            for r in searched:
                if all(matches(r.get(k), c, tz) for k, c in filters.items() if k != f):
                    counts[r.get(f)] = counts.get(r.get(f), 0) + 1
            extras["facets"][f] = [{"value": v, "count": n} for v, n in sorted(counts.items(), key=lambda x: str(x[0]))]
    if query.get("summary"):
        extras["summary"] = {}
        for ask in query["summary"].split(","):
            f, _, how = ask.partition(":")
            if how in SUMMARIES:
                extras["summary"][ask] = SUMMARIES[how]([r[f] for r in rows if isinstance(r.get(f), (int, float))])
    for key in reversed([k for k in (query.get("sort") or "").split(",") if k]):
        field = key.lstrip("-")
        rows = sorted(rows, key=lambda r: (r.get(field) is None, r.get(field)), reverse=key.startswith("-"))
    offset = max(0, int(query.get("offset") or 0))
    limit = min(500, max(1, int(query.get("limit") or 50)))
    time.sleep(min(2000, int(query.get("delay") or 300)) / 1000)
    group_by = query.get("groupBy")
    if group_by and "group" in query:
        mine = [r for r in rows if str(r.get(group_by)) == query["group"]]
        return {"rows": mine[offset:offset + limit], "total": len(mine)}
    if group_by:
        groups = {}
        for r in rows:
            g = groups.setdefault(r.get(group_by), {group_by: r.get(group_by), "count": 0, "value": 0})
            g["count"] += 1
            g["value"] = round(g["value"] + r["value"], 2)
        ordered = sorted(groups.values(), key=lambda g: str(g[group_by]))
        return {"rows": ordered[offset:offset + limit], "total": len(ordered), **extras}
    return {"rows": rows[offset:offset + limit], "total": len(rows), **extras}


def render_ui(ui):
    """A message's UI (a document or a node) as markup, as irender_ui_kit::render_ui does it."""
    doc = dict(ui, version=ui.get("version", 1)) if "root" in ui else {"version": 1, "root": ui}
    args = [IRENDER, "render", "-", "--embed", "--untrusted", "--ui-kit", "--chart-kit"]
    done = subprocess.run(args, input=json.dumps(doc), capture_output=True, text=True)
    if done.returncode != 0:
        raise ValueError(done.stderr.strip() or done.stdout.strip())
    return done.stdout


def render_reply(name):
    """A reply's UI document as markup for the page, rendered once."""
    if name not in _rendered:
        args = [IRENDER, "render", os.path.join(REPLIES, name), "--ui-kit", "--chart-kit", "--embed"]
        _rendered[name] = subprocess.run(args, capture_output=True, text=True, check=True).stdout
    return _rendered[name]


def wave(t, period, lo, hi, phase=0.0):
    """Between lo and hi and back, once a period."""
    return lo + (hi - lo) * (0.5 + 0.5 * math.sin(2 * math.pi * (t / period + phase)))


def plant():
    """The packing hall in block twin-01, now. Every value follows the clock, so a page
    polling and one streaming agree."""
    t = time.time()
    out = {}
    cycle = t % 240
    line2_stopped = 150 <= cycle < 195
    for i in range(1, 9):
        line = 1 if i <= 4 else 2
        stopped = line == 2 and line2_stopped
        temp = wave(t, 90, 52, 62, i / 8)
        if i == 3:
            # Its bearing heats up for two minutes, then it's put right.
            heat = min(1, max(0, (cycle - 40) / 80)) if cycle < 160 else 0
            temp += 33 * heat
        if stopped:
            temp -= 8
        out[f"cv-{i}"] = {
            "status": "stopped" if stopped else "fault" if temp >= 85 else "running",
            "speed": 0 if stopped else round(wave(t, 30, 23, 25, i / 5), 1),
            "temp": round(temp, 1),
        }
    for i, phase in ((1, 0.0), (2, 0.4)):
        level = 100 - ((t / 1.5 + phase * 100) % 95)
        out[f"hp-{i}"] = {"status": "running", "level": round(level), "temp": round(wave(t, 60, 18, 21, phase), 1)}
    for i in range(1, 4):
        level = 100 - ((t / 6 + i * 23) % 92)
        out[f"tk-{i}"] = {"status": "running", "level": round(level), "temp": round(wave(t, 120, 6, 8, i / 3), 1)}
    for vid, period, phase in (("fl-1", 600, 0.1), ("amr-1", 420, 0.5), ("amr-2", 360, 0.8)):
        battery = wave(t, period, 12, 96, phase)
        charging = battery < 22
        out[vid] = {"status": "charging" if charging else "running", "battery": round(battery), "speed": 0 if charging else 1.2 if vid == "fl-1" else 0.8}
    for i in (1, 2):
        out[f"fan-{i}"] = {"status": "stopped" if line2_stopped and i == 2 else "running", "effect": "none" if line2_stopped and i == 2 else "spin", "rpm": 0 if line2_stopped and i == 2 else round(wave(t, 50, 58, 62, i / 2))}
    for i, base in ((1, 24), (2, 27), (3, 29)):
        out[f"env-{i}"] = {"air": round(base + wave(t, 300, -1.5, 1.5, i / 3), 1), "humidity": round(wave(t, 400, 42, 58, i / 3))}
    running = sum(1 for v in out.values() if v.get("status") == "running")
    out["plant"] = {
        "output": round(wave(t, 120, 1180, 1320) * (0.55 if line2_stopped else 1)),
        "oee": round(wave(t, 200, 78, 86) * (0.8 if line2_stopped else 1), 1),
        "running": running,
        "time": datetime.fromtimestamp(int(t), timezone.utc).isoformat().replace("+00:00", "Z"),
    }
    return out


def bottling():
    """The bottling line in block twin-04, now. A five-minute story: the pasteuriser's
    holding temperature dips under 72 °C and it diverts (the line stops for want of
    milk), then a cold store sensor warms up while its door is left open."""
    t = time.time()
    cycle = t % 300
    dip = 60 <= cycle < 100
    stopped = 70 <= cycle < 115
    warm = min(1, max(0, (cycle - 180) / 40)) if 180 <= cycle < 260 else 0
    hold = 75 + wave(t, 40, -0.6, 0.6) - (4.2 * math.sin(math.pi * (cycle - 60) / 40) if dip else 0)
    bpm = 0 if stopped else round(wave(t, 60, 118, 124))
    made = int(t / 60 * 120) % 40000
    out = {
        "pas-1": {"status": "diverting" if hold < 72 else "running", "temp": round(hold, 1), "flow": round(wave(t, 90, 7600, 8100))},
        "mix-1": {"status": "running", "brix": round(wave(t, 120, 11.6, 12.3), 1), "ph": round(wave(t, 150, 6.62, 6.74), 2), "level": round(100 - (t / 3 % 80))},
        "fil-1": {"status": "stopped" if stopped else "running", "bpm": bpm, "fill": round(500 + wave(t, 20, -1.2, 1.4), 1)},
        "cap-1": {"status": "stopped" if stopped else "running", "torque": round(wave(t, 25, 17, 20))},
        "chk-1": {"status": "stopped" if stopped else "running", "rejects": int(made / 2100) % 60, "weight": round(wave(t, 15, 528, 534), 1)},
        "cs-1": {"temp": round(wave(t, 200, 2.4, 3.4), 1), "humidity": round(wave(t, 300, 78, 86))},
        "cs-2": {"temp": round(wave(t, 220, 2.6, 3.6) + 5 * warm, 1), "humidity": round(wave(t, 260, 76, 84))},
        "env-1": {"air": round(wave(t, 400, 21, 24), 1), "humidity": round(wave(t, 350, 48, 60))},
    }
    for i, base in ((1, 3.1), (2, 3.6)):
        out[f"tk-{i}"] = {"status": "running", "level": round(100 - ((t / 5 + i * 31) % 85)), "temp": round(base + wave(t, 180, -0.3, 0.3, i / 2), 1)}
    out["tk-3"] = {"status": "running", "level": round(100 - (t / 7 % 85)), "temp": round(6.2 + wave(t, 200, -0.4, 0.4), 1), "brix": round(wave(t, 300, 10.8, 11.4), 1)}
    for i in range(1, 6):
        out[f"cv-{i}"] = {"status": "stopped" if stopped else "running"}
    for i in range(1, 11):
        out[f"b-{i}"] = {"speed": 0 if stopped else 0.5}
    ccp = sum(1 for v in (hold < 72, out["cs-2"]["temp"] >= 7, out["tk-1"]["temp"] >= 6, out["tk-2"]["temp"] >= 6) if v)
    out["line"] = {
        "product": "Whole milk 500 ml", "batch": f"B-{int(t // 3600) % 1000:03d}", "bpm": bpm, "made": made,
        "rejects": out["chk-1"]["rejects"], "ccp": ccp,
        "time": datetime.fromtimestamp(int(t), timezone.utc).isoformat().replace("+00:00", "Z"),
    }
    return out


COLD_ROOMS = {"freezer-a": (-21, 4), "freezer-b": (-20, 4), "chiller": (3, 4), "dock": (11, 2)}


def coldstore():
    """The cold store in block twin-02, now: sensors s-01 to s-14 and doors d-1 to d-3."""
    t = time.time()
    cycle = t % 300
    # Freezer B's door is left open for a minute and a half, and its air warms up.
    open_b = 60 <= cycle < 150
    warm = min(1, max(0, (cycle - 60) / 70)) if cycle < 210 else 0
    warm = warm if cycle < 150 else max(0, 1 - (cycle - 150) / 60)
    rooms = ["freezer-a"] * 4 + ["freezer-b"] * 4 + ["chiller"] * 4 + ["dock"] * 2
    out = {}
    for i, room in enumerate(rooms, 1):
        base, spread = COLD_ROOMS[room]
        temp = base + spread * (wave(t, 180, -0.5, 0.5, i / 7))
        if room == "freezer-b":
            temp += 13 * warm * (1 - 0.15 * (i - 5))
        out[f"s-{i:02d}"] = {"temp": round(temp, 1), "humidity": round(wave(t, 240, 70, 85, i / 5)), "battery": 100 - (i * 7) % 40}
    for i, room in ((1, "freezer-a"), (2, "freezer-b"), (3, "chiller")):
        out[f"d-{i}"] = {"door": "open" if (i == 2 and open_b) else "closed"}
    return out


def metrics():
    t = time.time()
    return {
        "time": datetime.fromtimestamp(int(t), timezone.utc).isoformat().replace("+00:00", "Z"),
        "cpu": round(55 + 25 * math.sin(t / 20) + random.uniform(-6, 6), 1),
        "memory": round(62 + 8 * math.sin(t / 45 + 1) + random.uniform(-2, 2), 1),
        "requests": int(400 + 150 * math.sin(t / 30) + random.uniform(-40, 40)),
    }


# ---------------------------------------------------------------- pictures from prompts

def picture_svg(prompt):
    """A scene drawn from a prompt's words, the same each time for the same prompt: a sky
    for the time of day, the sun or moon, hills, water or a room with a window. It stands
    in for a picture generator; see api/picture above."""
    import hashlib
    import html as _html
    words = set(prompt.lower().replace(",", " ").replace(".", " ").split())
    has = lambda *w: bool(words & set(w))
    seed = int(hashlib.sha1(prompt.encode()).hexdigest()[:8], 16)
    rnd = random.Random(seed)
    if has("night", "moon", "stars", "evening", "midnight"):
        sky, glow, light = ("#0f172a", "#1e3a8a"), "#e2e8f0", 0.2
    elif has("dawn", "sunrise", "morning"):
        sky, glow, light = ("#fbcfe8", "#fde68a"), "#fff7ed", 0.85
    elif has("sunset", "dusk", "golden", "autumn"):
        sky, glow, light = ("#7c2d12", "#fb923c"), "#fde68a", 0.6
    elif has("snow", "winter", "ice"):
        sky, glow, light = ("#cbd5e1", "#f8fafc"), "#ffffff", 0.95
    else:
        sky, glow, light = ("#7dd3fc", "#e0f2fe"), "#fef9c3", 0.9
    land = "#166534" if has("garden", "forest", "park", "tree", "trees", "field", "green", "meadow") else \
        "#d6a76c" if has("desert", "sand", "beach", "dune") else "#f1f5f9" if has("snow", "winter") else "#4d7c0f"
    dark = lambda hexc, k: "#" + "".join(f"{max(0, min(255, int(int(hexc[i:i + 2], 16) * k))):02x}" for i in (1, 3, 5))
    shade = 0.45 + 0.55 * light
    w, h = 1200, 800
    parts = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" preserveAspectRatio="xMidYMid slice">',
             f'<title>{_html.escape(prompt)}</title>',
             f'<defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{sky[0]}"/>'
             f'<stop offset="1" stop-color="{sky[1]}"/></linearGradient></defs>',
             f'<rect width="{w}" height="{h}" fill="url(#s)"/>']
    sx, sy = rnd.randint(200, 1000), rnd.randint(140, 320)
    parts.append(f'<circle cx="{sx}" cy="{sy}" r="{rnd.randint(50, 90)}" fill="{glow}" opacity="0.9"/>')
    if has("city", "office", "street", "town", "buildings"):
        x = 0
        while x < w:
            bw, bh = rnd.randint(60, 140), rnd.randint(180, 420)
            parts.append(f'<rect x="{x}" y="{h - 160 - bh}" width="{bw - 6}" height="{bh + 160}" fill="{dark("#475569", shade)}"/>')
            x += bw
    for i, k in enumerate((0.75, 0.9, 1.05)):
        base = h * (0.55 + 0.1 * i)
        pts = " ".join(f"{x},{base - rnd.randint(0, 90) * (1 - i * 0.25):.0f}" for x in range(0, w + 200, 200))
        parts.append(f'<polyline points="0,{h} {pts} {w},{h}" fill="{dark(land, shade * k * (1.15 - 0.15 * i))}"/>')
    if has("sea", "ocean", "harbour", "harbor", "lake", "water", "shore", "river", "coast", "beach", "boat"):
        parts.append(f'<rect y="{h * 0.68:.0f}" width="{w}" height="{h * 0.32:.0f}" fill="{dark("#1d4ed8", shade)}" opacity="0.85"/>')
        for _ in range(14):
            y = rnd.randint(int(h * 0.7), h - 10)
            x = rnd.randint(0, w - 120)
            parts.append(f'<rect x="{x}" y="{y}" width="{rnd.randint(40, 160)}" height="3" rx="1.5" fill="{glow}" opacity="0.35"/>')
    if has("room", "interior", "kitchen", "bedroom", "inside", "living", "cafe", "café", "desk"):
        # A wall with a window onto the scene behind it.
        wall = dark("#e7d8c4", 0.6 + 0.4 * light)
        parts.append(f'<path d="M0 0H{w}V{h}H0Z M400 120H800V560H400Z" fill="{wall}" fill-rule="evenodd"/>')
        parts.append(f'<rect x="400" y="120" width="400" height="440" fill="none" stroke="{dark(wall, 0.7)}" stroke-width="18"/>')
        parts.append(f'<rect y="{h - 150}" width="{w}" height="150" fill="{dark(wall, 0.55)}"/>')
    parts.append("</svg>")
    return "\n".join(parts)


class Handler(SimpleHTTPRequestHandler):
    def do_GET(self):
        path = self.path.split("?", 1)[0]
        if "/api/builder/screen/" in path:
            return self.builder_screen(path)
        if path.endswith("/api/picture"):
            from urllib.parse import parse_qs, urlsplit
            prompt = parse_qs(urlsplit(self.path).query).get("prompt", [""])[0][:300]
            body = picture_svg(prompt or "a landscape").encode()
            self.send_response(200)
            self.send_header("Content-Type", "image/svg+xml")
            self.send_header("Cache-Control", "public, max-age=86400")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            return self.wfile.write(body)
        if path.endswith("/api/live/metrics"):
            return self.send_json(metrics())
        if path.endswith("/api/patients/changes"):
            return self.patient_changes()
        if path.endswith("/api/live/stream"):
            return self.stream()
        if path.endswith("/api/live/feed"):
            return self.feed()
        if path.endswith("/api/live/log"):
            return self.log_lines()
        if path.endswith("/api/push/vapid-public-key"):
            return self.send_json({"public_key": PUSH_PUBLIC_KEY})
        if path.endswith("/api/push/subscriptions"):
            return self.send_json({"endpoints": list(PUSH_SUBSCRIPTIONS)})
        if path.endswith("/api/inbox"):
            from urllib.parse import parse_qsl
            return self.send_json(inbox_feed(dict(parse_qsl(self.path.split("?", 1)[1] if "?" in self.path else ""))))
        if path.endswith("/api/board"):
            from urllib.parse import parse_qsl
            return self.send_json(board(dict(parse_qsl(self.path.split("?", 1)[1] if "?" in self.path else ""))))
        if path.endswith("/api/budget"):
            from urllib.parse import parse_qsl
            query = dict(parse_qsl(self.path.split("?", 1)[1] if "?" in self.path else ""))
            return self.send_json(budget_projects(query.get("parent", "")))
        if "/api/uploads/" in path:
            return self.uploaded(path)
        if path.endswith("/api/twin/plant/stream"):
            return self.events(plant)
        if path.endswith("/api/twin/plant"):
            return self.send_json(plant())
        if path.endswith("/api/twin/bottling/stream"):
            return self.events(bottling)
        if path.endswith("/api/twin/bottling"):
            return self.send_json(bottling())
        if path.endswith("/api/twin/coldstore"):
            return self.send_json(coldstore())
        if path.endswith("/api/directory"):
            query = self.query()
            q = query.get("q", "").strip().lower()
            found = [p for p in DIRECTORY if q in p["label"].lower() or q in p["description"].lower()]
            offset, limit = int(query.get("offset") or 0), min(200, int(query.get("limit") or 50))
            return self.send_json({"options": found[offset:offset + limit], "total": len(found)})
        if path.endswith("/api/staff"):
            query = self.query()
            q = query.get("q", "").strip().lower()
            found = [{"id": p["value"], "name": p["label"], "team": p["description"]} for p in DIRECTORY if q in p["label"].lower() or q in p["description"].lower()]
            return self.send_json({"people": found[:min(50, int(query.get("limit") or 20))]})
        if path.endswith("/api/tree"):
            parent = self.query().get("parent", "")
            if parent == "archive":
                return self.send_json([{"id": f"archive/{i}", "label": f"scan-{i:04d}.pdf", "icon": "📄"} for i in range(1, 1501)])
            depth = parent.count("/") + 1
            kids = [{"id": f"{parent}/{n}", "label": n, "icon": "📁", "children": True} for n in ("2024", "2025", "2026")] if depth < 3 else []
            return self.send_json(kids + [{"id": f"{parent}/notes.txt", "label": "notes.txt", "icon": "📄"}])
        if path.endswith("/api/available"):
            from urllib.parse import parse_qsl
            query = dict(parse_qsl(self.path.split("?", 1)[1] if "?" in self.path else ""))
            name, space = query.get("value", "").strip().lower(), query.get("space")
            if space is not None:
                if name in TAKEN_IN.get(space, set()):
                    return self.send_json({"valid": False, "message": f"{name} is taken in {space}"})
                return self.send_json({"valid": True})
            if name in TAKEN:
                return self.send_json({"valid": False, "message": f"@{name} is taken"})
            return self.send_json({"valid": True})
        if path.endswith("/api/tickets"):
            return self.send_json(listing(TICKETS, self.query(), ("id", "subject", "status", "priority")))
        if path.endswith("/api/people"):
            ids = [i for i in self.query().get("ids", "").split(",") if i]
            time.sleep(0.6)
            return self.send_json([PEOPLE[i] for i in ids if i in PEOPLE])
        if "/api/people/" in path:
            person = PEOPLE.get(path.rsplit("/", 1)[1])
            return self.send_json(person) if person else self.send_error(404)
        if "/api/accounts/" in path:
            time.sleep(0.25)
            account = ACCOUNTS.get(path.rsplit("/", 1)[1])
            return self.send_tagged(account) if account else self.send_error(404)
        if path.endswith("/api/appointments"):
            return self.send_json(appointments(self.query()))
        if path.endswith("/api/clinicians"):
            time.sleep(0.4)
            return self.send_json([CLINICIANS[i] for i in self.query().get("ids", "").split(",") if i in CLINICIANS])
        if path.endswith("/api/shipments"):
            from urllib.parse import parse_qsl
            query = dict(parse_qsl(self.path.split("?", 1)[1] if "?" in self.path else ""))
            try:
                return self.send_json(shipments(query))
            except (ValueError, TypeError) as e:
                return self.send_error(400, str(e))
        return super().do_GET()

    def do_POST(self):
        path = self.path.split("?", 1)[0]
        if path.endswith("/api/builder/chat"):
            return self.builder()
        if path.endswith("/api/chat"):
            return self.chat()
        if "/api/inbox/" in path:
            return self.inbox(path)
        if path.endswith("/api/board/move"):
            moved = board_move(json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}"))
            return self.send_json(moved) if moved else self.send_json({"error": "no such ticket or status"}, 404)
        if path.endswith("/api/push/subscriptions"):
            sub = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}")
            if not isinstance(sub, dict) or not sub.get("endpoint") or not isinstance(sub.get("keys"), dict):
                return self.send_json({"error": "a subscription is { endpoint, keys: { p256dh, auth } }"}, 400)
            PUSH_SUBSCRIPTIONS[sub["endpoint"]] = sub
            return self.send_json({"id": len(PUSH_SUBSCRIPTIONS), "created_at": datetime.now(timezone.utc).isoformat()})
        if path.endswith("/api/render"):
            return self.render()
        if path.endswith("/api/upload"):
            return self.upload(path)
        if path.endswith("/api/tus"):
            return self.tus_create(path)
        if path.endswith("/api/upload-sign"):
            return self.upload_sign(path)
        if path.endswith("/api/upload-done"):
            return self.upload_done()
        if path.endswith("/api/records"):
            return self.record()
        if path.endswith("/api/shipments"):
            return self.shipment()
        if path.endswith("/api/patients/batch"):
            return self.patients()
        if "/api/people/" in path and path.endswith("/verify"):
            person = PEOPLE.get(path.split("/")[-2])
            if not person:
                return self.send_error(404)
            person["verified"] = True
            return self.send_json({"ok": True})
        if "/api/patients/" in path and path.endswith("/touch"):
            patient = PATIENTS.get(path.split("/")[-2])
            if not patient:
                return self.send_error(404)
            patient["phone"] = f"+44 7{random.randint(100, 999)} {random.randint(100000, 999999)}"
            patient["version"] += 1
            PATIENT_CHANGES.append(patient["id"])
            return self.send_json(patient)
        self.send_error(404)

    def do_HEAD(self):
        path = self.path.split("?", 1)[0]
        if "/api/tus/" in path:
            return self.tus_head(path)
        return super().do_HEAD()

    def do_PUT(self):
        path = self.path.split("?", 1)[0]
        if "/api/storage/" in path:
            return self.storage_put(path)
        self.send_error(404)

    def do_DELETE(self):
        path = self.path.split("?", 1)[0]
        if path.endswith("/api/push/subscriptions"):
            sent = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}")
            PUSH_SUBSCRIPTIONS.pop(sent.get("endpoint"), None)
            return self.send_json({"deleted": True})
        if "/api/tus/" in path:
            TUS.pop(path.rsplit("/", 1)[1], None)
            return self.tus_reply(204)
        self.send_error(404)

    def do_PATCH(self):
        path = self.path.split("?", 1)[0]
        if "/api/tus/" in path:
            return self.tus_patch(path)
        if "/api/patients/" not in path:
            return self.send_error(404)
        patient = PATIENTS.get(path.rsplit("/", 1)[1])
        if not patient:
            return self.send_error(404)
        try:
            change = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}")
        except ValueError:
            return self.send_error(400, "not JSON")
        if "version" in change and change["version"] != patient["version"]:
            return self.send_json(patient, 409)
        if "phone" in change and not str(change["phone"] or "").strip():
            return self.send_json({"error": "A phone number is needed"}, 422)
        for field in ("phone", "allergies"):
            if field in change:
                patient[field] = change[field]
        patient["version"] += 1
        PATIENT_CHANGES.append(patient["id"])
        self.send_json(patient)

    def query(self):
        from urllib.parse import parse_qsl
        return dict(parse_qsl(self.path.split("?", 1)[1] if "?" in self.path else ""))

    def patients(self):
        """Patients by id, from a POST of { ids }: as { data: { id: patient } }."""
        try:
            ids = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}").get("ids") or []
        except (ValueError, AttributeError):
            return self.send_error(400, "not JSON")
        time.sleep(0.7)
        self.send_json({"data": {i: PATIENTS[i] for i in ids if isinstance(i, str) and i in PATIENTS}})

    def patient_changes(self):
        """The patients changed since `since` (a cursor from before), each once."""
        since = self.query().get("since")
        now = len(PATIENT_CHANGES)
        if since is None or not since.isdigit():
            return self.send_json({"data": [], "cursor": str(now)})
        if int(since) > now:
            return self.send_json({"error": "That cursor isn't this server's"}, 410)
        ids = dict.fromkeys(PATIENT_CHANGES[int(since):])
        self.send_json({"data": [PATIENTS[i] for i in ids], "cursor": str(now)})

    def record(self):
        """Takes anything as JSON and answers with an id; one sent again (the same
        x-queued-id) gets the same answer."""
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        try:
            json.loads(body or b"{}")
        except ValueError:
            return self.send_error(400, "not JSON")
        queued = self.headers.get("x-queued-id")
        if queued not in RECORDS:
            RECORDS[queued or f"r{len(RECORDS)}"] = f"R-{1001 + len(RECORDS)}"
        self.send_json({"id": RECORDS.get(queued) or list(RECORDS.values())[-1], "size": len(body)})

    def shipment(self):
        """The fleet block's saves: only from its own pages (the x-requested-with header),
        a reference needed, and the saved shipment sent back with its new version."""
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        if self.headers.get("x-requested-with") != "fleet":
            return self.send_json({"error": "Sign in again to save"}, 401)
        try:
            shipment = json.loads(body or b"{}")
        except ValueError:
            return self.send_json({"error": "That wasn't JSON"}, 400)
        if not isinstance(shipment, dict) or not str(shipment.get("ref") or "").strip():
            return self.send_json({"error": "A shipment needs a reference"}, 422)
        shipment["version"] = int(shipment.get("version") or 0) + 1
        return self.send_json(shipment)

    def upload(self, path):
        from email.parser import BytesParser
        from email.policy import HTTP
        from urllib.parse import quote
        length = int(self.headers.get("Content-Length") or 0)
        if length > MAX_UPLOAD + 64 * 1024:
            self.rfile.read(length)
            body = json.dumps({"error": "Files can be up to 10 MB here"}).encode()
            self.send_response(413)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            return self.wfile.write(body)
        raw = self.rfile.read(length)
        message = BytesParser(policy=HTTP).parsebytes(b"Content-Type: " + self.headers["Content-Type"].encode() + b"\r\n\r\n" + raw)
        part = next((p for p in message.iter_parts() if p.get_param("name", header="content-disposition") == "file"), None)
        if part is None:
            return self.send_error(400, "no file field")
        name = os.path.basename(part.get_filename() or "file")
        file_id = f"u{len(UPLOADS) + 1}{random.randrange(16**4):04x}"
        UPLOADS[file_id] = (name, part.get_content_type(), part.get_payload(decode=True) or b"")
        self.send_json({"id": file_id, "url": path.replace("/api/upload", f"/api/uploads/{file_id}/{quote(name)}")})

    # ---- tus 1.0 (tus.io): the core protocol, with creation and termination
    def tus_reply(self, status, headers=None, body=b""):
        self.send_response(status)
        self.send_header("Tus-Resumable", "1.0.0")
        self.send_header("Cache-Control", "no-store")
        for k, v in (headers or {}).items():
            self.send_header(k, str(v))
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        if body:
            self.wfile.write(body)

    def tus_create(self, path):
        import base64
        try:
            length = int(self.headers.get("Upload-Length", ""))
        except ValueError:
            return self.tus_reply(400)
        if length > MAX_TUS:
            return self.tus_reply(413)
        meta = {}
        for pair in (self.headers.get("Upload-Metadata") or "").split(","):
            k, _, v = pair.strip().partition(" ")
            if k:
                meta[k] = base64.b64decode(v).decode("utf-8", "replace") if v else ""
        tid = f"t{len(TUS) + 1}{random.randrange(16**6):06x}"
        TUS[tid] = {"length": length, "data": bytearray(), "name": os.path.basename(meta.get("filename") or "file"), "type": meta.get("filetype") or "application/octet-stream", "done": None}
        self.tus_reply(201, {"Location": f"{path}/{tid}"})

    def tus_head(self, path):
        up = TUS.get(path.rsplit("/", 1)[1])
        if not up:
            return self.tus_reply(404)
        self.tus_reply(200, {"Upload-Offset": len(up["data"]), "Upload-Length": up["length"]})

    def tus_patch(self, path):
        up = TUS.get(path.rsplit("/", 1)[1])
        if not up:
            return self.tus_reply(404)
        size = int(self.headers.get("Content-Length") or 0)
        if self.headers.get("Content-Type") != "application/offset+octet-stream":
            self.rfile.read(size)
            return self.tus_reply(415)
        if int(self.headers.get("Upload-Offset", "-1")) != len(up["data"]):
            self.rfile.read(size)
            return self.tus_reply(409)
        up["data"] += self.rfile.read(min(size, up["length"] - len(up["data"])))
        if len(up["data"]) >= up["length"] and not up["done"]:
            up["done"] = f"u{len(UPLOADS) + 1}{random.randrange(16**4):04x}"
            UPLOADS[up["done"]] = (up["name"], up["type"], bytes(up["data"]))
        self.tus_reply(204, {"Upload-Offset": len(up["data"])})

    def upload_done(self):
        """A finished tus upload recorded: answered with the file's id and address."""
        from urllib.parse import quote, urlparse
        try:
            sent = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}")
        except ValueError:
            return self.send_error(400, "not JSON")
        path = urlparse(str(sent.get("url") or "")).path
        up = TUS.get(path.rsplit("/", 1)[-1]) if "/api/tus/" in path else None
        if up and up["done"]:
            return self.send_json({"id": up["done"], "url": path.split("/api/tus/")[0] + f"/api/uploads/{up['done']}/{quote(up['name'])}"})
        if sent.get("id") in UPLOADS:
            return self.send_json({"id": sent["id"]})
        self.send_json({"error": "That upload isn't finished"}, 409)

    # ---- straight to "storage": an address signed for one PUT, as S3 or GCS would
    def upload_sign(self, path):
        import secrets
        from urllib.parse import quote
        try:
            sent = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}")
        except ValueError:
            return self.send_error(400, "not JSON")
        if int(sent.get("size") or 0) > MAX_UPLOAD:
            return self.send_json({"error": "Files can be up to 10 MB here"}, 413)
        fid, sig = f"s{len(SIGNED) + 1}{random.randrange(16**4):04x}", secrets.token_hex(8)
        name = os.path.basename(str(sent.get("name") or "file"))
        SIGNED[fid] = (sig, name, str(sent.get("type") or "application/octet-stream"))
        base = path.rsplit("/api/upload-sign", 1)[0]
        self.send_json({"url": f"{base}/api/storage/{fid}?sig={sig}", "id": fid, "fileUrl": f"{base}/api/uploads/{fid}/{quote(name)}"})

    def storage_put(self, path):
        fid = path.rsplit("/", 1)[1]
        sig = self.query().get("sig")
        size = int(self.headers.get("Content-Length") or 0)
        if fid not in SIGNED or SIGNED[fid][0] != sig or size > MAX_UPLOAD:
            self.rfile.read(size)
            return self.send_error(403, "not signed for this")
        _, name, kind = SIGNED.pop(fid)
        UPLOADS[fid] = (name, kind, self.rfile.read(size))
        self.send_response(200)
        self.send_header("Content-Length", "0")
        self.end_headers()

    def uploaded(self, path):
        file_id = path.split("/api/uploads/", 1)[1].split("/", 1)[0]
        if file_id not in UPLOADS:
            return self.send_error(404)
        name, kind, data = UPLOADS[file_id]
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def render(self):
        try:
            ui = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}")["ui"]
            body, status = render_ui(ui).encode(), 200
        except (KeyError, TypeError, ValueError, OSError) as e:
            body, status = str(e).encode(), 422
        self.send_response(status)
        self.send_header("Content-Type", "text/html; charset=utf-8" if status == 200 else "text/plain; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def builder(self):
        """The screen builder's messages: Claude's reply, as server-sent events."""
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}")
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Cache-Control", "no-store")
        self.end_headers()

        def send(value):
            self.wfile.write(f"data: {json.dumps(value)}\n\n".encode())
            self.wfile.flush()

        try:
            try:
                screen_builder.reply(IRENDER, body, send)
            except (BrokenPipeError, ConnectionResetError):
                raise
            except Exception as e:  # the headers are out: say what broke in the reply
                send({"content": f"\n\nThe screen builder failed: {type(e).__name__}: {e}"})
            self.wfile.write(b"data: [DONE]\n\n")
        except (BrokenPipeError, ConnectionResetError):
            pass

    def builder_screen(self, path):
        """A screen the builder made: rendered, or its YAML."""
        file = screen_builder.screen_file(path.rsplit("/", 1)[1])
        if not file:
            return self.send_error(404)
        with open(file, "rb") as f:
            body = f.read()
        self.send_response(200)
        if file.endswith(".html"):
            self.send_header("Content-Type", "text/html; charset=utf-8")
        else:
            self.send_header("Content-Type", "text/yaml; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def chat(self):
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}")
        messages = body.get("messages") or []
        said = next((m.get("content", "") for m in reversed(messages) if m.get("role") == "user"), "")
        ui = next((v for k, v in UI_REPLIES.items() if k in said.lower()), None)
        extra = None
        pieces, pause = None, 0.04
        if ui:
            reply = ui[0]
            try:
                if ui[1].endswith(".json"):
                    with open(os.path.join(REPLIES, ui[1])) as f:
                        extra = {"ui": json.load(f)}
                else:
                    extra = {"html": render_reply(ui[1])}
            except (OSError, subprocess.CalledProcessError) as e:
                reply += f" (The UI didn't render: {e}. Build the CLI or set IRENDER.)"
        elif "table" in said.lower():
            pieces, pause = [TABLE_REPLY[i : i + 4] for i in range(0, len(TABLE_REPLY), 4)], 0.03
        else:
            # Markdown, which the chat shows formatted as it streams in.
            reply = (
                f"You said **“{said}”**. This is a canned reply from `examples/serve.py`, streamed a word "
                f"at a time as server-sent events, like a model's would be.\n\n"
                f"Things to try:\n\n"
                f"- Ask for a **chart** to get a reply with a chart in it\n"
                f"- Ask for a **table** to see a table, links and code format as they arrive\n"
                f"- Ask for **photos** to get a carousel\n\n"
                f"The conversation so far has {len(messages)} messages."
            )
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        try:
            time.sleep(0.6)
            for piece in pieces or [word + " " for word in reply.split(" ")]:
                self.wfile.write(f"data: {json.dumps({'content': piece})}\n\n".encode())
                self.wfile.flush()
                time.sleep(pause)
            if extra:
                self.wfile.write(f"data: {json.dumps(extra)}\n\n".encode())
            self.wfile.write(b"data: [DONE]\n\n")
        except (BrokenPipeError, ConnectionResetError):
            pass

    def inbox(self, path):
        """The inbox's changes, as message-flow answers them (block inbox-01)."""
        length = int(self.headers.get("Content-Length") or 0)
        sent = json.loads(self.rfile.read(length) or b"{}") if length else {}
        action = path.rsplit("/", 1)[-1]
        if action == "new":
            n = 1 + max(int(m["id"].split("-")[1]) for m in INBOX)
            m = {
                "id": f"msg-{n}", "title": "Your report is ready", "body": f"Report #{n} finished in **{random.randint(3, 40)} s**.", "body_format": "markdown",
                "action_url": f"#reports/{n}", "icon_url": None, "category": "system", "data": {}, "seen": False, "read": False, "archived": False,
                "created_at": datetime.now(timezone.utc).isoformat().replace("+00:00", "Z"),
            }
            INBOX.insert(0, m)
            return self.send_json({"message": inbox_view(m), "unread_count": inbox_unread()})
        if action == "seen":
            fresh = [m for m in INBOX if not m["seen"]]
            for m in fresh:
                m["seen"] = True
            return self.send_json({"updated": len(fresh)})
        if action == "read-all":
            fresh = [m for m in INBOX if not m["read"] and not m["archived"] and (not sent.get("category") or m["category"] == sent["category"])]
            for m in fresh:
                m["read"] = m["seen"] = True
            return self.send_json({"updated": len(fresh), "unread_count": inbox_unread()})
        m = next((x for x in INBOX if x["id"] == path.split("/")[-2]), None)
        if not m or action not in ("read", "unread", "archive"):
            return self.send_json({"error": "not found"}, 404)
        if action == "archive" and "fail=archive" in self.path:
            return self.send_json({"error": "archiving is switched off"}, 500)
        if action == "archive":
            m["archived"] = True
        else:
            m["read"] = action == "read"
            m["seen"] = m["seen"] or m["read"]
        return self.send_json({"message": inbox_view(m), "unread_count": inbox_unread()})

    def send_json(self, value, status=200):
        body = json.dumps(value).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def send_tagged(self, value):
        """JSON with an ETag, or 304 Not Modified when the page already has it."""
        import hashlib
        body = json.dumps(value).encode()
        tag = '"' + hashlib.sha1(body).hexdigest()[:16] + '"'
        if self.headers.get("If-None-Match") == tag:
            self.send_response(304)
            self.send_header("ETag", tag)
            self.end_headers()
            return
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Cache-Control", "no-store")
        self.send_header("ETag", tag)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def stream(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        n = int(time.time())
        try:
            while True:
                n += 1
                order = {
                    "id": n,
                    "time": datetime.now(timezone.utc).isoformat(timespec="seconds").replace("+00:00", "Z"),
                    "region": random.choice(REGIONS),
                    "amount": round(random.lognormvariate(5.5, 0.6)),
                }
                self.wfile.write(f"data: {json.dumps(order)}\n\n".encode())
                self.wfile.flush()
                time.sleep(1)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def feed(self):
        """Named server-sent events for `ui-stream`: `order` (new or changed orders),
        `cancel` (an order's id) and `stats` (fields of the totals), one a second."""
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        n, open_ids, total = int(time.time()) % 100000, [], 0
        try:
            while True:
                n += 1
                roll = random.random()
                if open_ids and roll < 0.2:
                    gone = open_ids.pop(random.randrange(len(open_ids)))
                    self.wfile.write(f"event: cancel\ndata: {json.dumps(gone)}\n\n".encode())
                elif open_ids and roll < 0.4:
                    order = {"id": random.choice(open_ids), "status": "packed", "amount": round(random.lognormvariate(5.5, 0.6))}
                    self.wfile.write(f"event: order\ndata: {json.dumps(order)}\n\n".encode())
                else:
                    order = {"id": n, "status": "new", "region": random.choice(REGIONS), "amount": round(random.lognormvariate(5.5, 0.6))}
                    open_ids = (open_ids + [n])[-8:]
                    total += order["amount"]
                    self.wfile.write(f"event: order\nid: {n}\ndata: {json.dumps(order)}\n\n".encode())
                    self.wfile.write(f"event: stats\ndata: {json.dumps({'orders': n, 'total': total})}\n\n".encode())
                self.wfile.flush()
                time.sleep(1)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def log_lines(self):
        """A job's log as it runs, for `ui-stream` (block ops-01): a `line` event a second."""
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        said = [
            ("debug", "source", "Polling meter_readings"),
            ("info", "source", "Read {n} rows"),
            ("info", "load", "Loaded {n} rows into billing.daily"),
            ("warn", "clean", "{n} readings below zero were set aside"),
            ("success", "load", "Batch committed"),
        ]
        try:
            while True:
                level, source, text = random.choice(said)
                line = {"time": datetime.now(timezone.utc).isoformat(timespec="seconds").replace("+00:00", "Z"), "level": level, "source": source, "text": text.format(n=random.randint(10, 9000))}
                self.wfile.write(f"event: line\ndata: {json.dumps(line)}\n\n".encode())
                self.wfile.flush()
                time.sleep(1)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def events(self, make):
        """What `make` gives, as a server-sent event once a second."""
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        try:
            while True:
                self.wfile.write(f"data: {json.dumps(make())}\n\n".encode())
                self.wfile.flush()
                time.sleep(1)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def log_message(self, *args):
        pass


def main():
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 8000
    root = sys.argv[2] if len(sys.argv) > 2 else "target/site"
    server = ThreadingHTTPServer(("127.0.0.1", port), partial(Handler, directory=root))
    server.daemon_threads = True
    print(f"Serving {root} on http://localhost:{port}")
    server.serve_forever()


if __name__ == "__main__":
    main()
