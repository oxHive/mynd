# Integrating with Mynd

Mynd exposes two integration surfaces: **MCP tools** (for AI agents) and a **REST API** (for scripts, apps, and custom tooling). Both require the server to be running (`mynd up` or the background service).

Base URL: `http://127.0.0.1:3456` (configurable in `~/.config/mynd/config.toml`)

---

## For AI agents (MCP)

Connect your AI client to the MCP endpoint:

```
http://127.0.0.1:3456/mcp
```

Transport: streamable HTTP (MCP 1.x). No authentication required for local connections.

### Tools

#### `mynd_session_start`

Call once at the start of a session whose project's instruction file says its memory lives in Mynd. Loads the project's root index and the configured recalls and returns them as structured JSON within the configured token budget.

**Input:**
```json
{
  "project_path": "/absolute/path/to/project"
}
```

**Output:** JSON with recalled memories, token usage, and skipped entries (if any hit the budget cap).

All other tools operate on the memory store directly.

---

#### `memory_store`

Store a new memory, optionally filed under an index memory (its home).

**Input:**
```json
{
  "title": "sync notes",
  "content": "libsql embedded replica setup and sync triggers.",
  "tags": ["project:mynd", "topic:sync"],
  "parent_id": "mem_0123456789abcdef0123456789abcdef",
  "pointer": "Sync: libsql replica setup and triggers; open when touching sync.rs"
}
```

Tags are lowercased, and spaces around a tag or its first colon are removed: `Project: Demo` is stored as `project:demo`.

`parent_id` and `pointer` are optional but must be passed together. The parent must live in the same store (layer) as the new memory. `pointer` is one line, at most 300 characters, with no `]`. The server appends `- [pointer](child:<new id>)` to the parent in the same write, which creates the parent/child edge.

**Output:** `{ "id": "mem_…", "title": "sync notes", "parent_id": "mem_…", "parent_oversized": false }`. `parent_id` and `parent_oversized` appear only when a parent was given; `parent_oversized: true` means the parent is now over `max_content_tokens` and should be split.

---

#### `memory_recall`

Retrieve a memory by exact title or ID. Falls back to full-text search if the exact match fails.

**Input:**
```json
{
  "query": "golang preferences"
}
```

**Output:** Array of matching memory objects (usually one).

---

#### `memory_search`

Full-text search across all memories using SQLite FTS5.

**Input:**
```json
{
  "query": "postgres indexing",
  "limit": 5
}
```

`limit` defaults to 5, max 20.

**Output:** `{ "count": 2, "results": [...] }`

---

#### `memory_update`

Update the content and/or tags of an existing memory.

**Input:**
```json
{
  "id": "mem_abc123",
  "content": "Updated content goes here.",
  "tags": ["golang", "testing", "updated"]
}
```

**Output:** `{ "updated": true, "id": "mem_abc123" }`

---

#### `memory_delete`

Permanently delete a memory. Cascades to remove its tags and connected edges.

**Input:**
```json
{
  "id": "mem_abc123",
  "confirm": true
}
```

**Output:** `{ "deleted": true, "id": "mem_abc123", "dangling_in": [ { "id", "title", "link_text" } ], "orphaned_children": [ { "id", "title", "link_text" } ] }`. `dangling_in` lists memories whose content still links to the deleted one (`link_text` is always `null` in this list); `orphaned_children` lists memories that had it as their only home (their `link_text` is the old pointer). Nothing else is rewritten.

---

#### `memory_tree`

A project's index tree, with no memory content: cheap enough to call before deciding what to recall.

**Input:**
```json
{
  "project": "mynd",
  "layer": "workspace"
}
```

`layer` is optional: `workspace` (default, also holds personal memories) or `org`.

**Output:**
```json
{
  "project": "mynd",
  "layer": "workspace",
  "root_id": "mem_…",
  "nodes": [
    {
      "id": "mem_…",
      "title": "mynd root",
      "role": "root",
      "tokens": 180,
      "homes": [],
      "pointers": [ { "target_id": "mem_…", "text": "Sync: libsql replica setup; open when touching sync.rs" } ],
      "reachable": true,
      "updated_at": 1760000000,
      "tags": ["role:root", "project:mynd"],
      "broken_pointers": [],
      "parent_links": [],
      "cross_refs": [],
      "broken_cross_refs": []
    }
  ]
}
```

Nodes reachable from the root come first in breadth-first order, then every `project:<name>` memory the walk did not reach (`reachable: false`), sorted by title: one nothing points to, or one in a subtree cut off from the root. A node with more than one entry in `homes` is linked as a `child:` from several memories. `broken_pointers` lists `child:` links in a node's content whose target is not in this store (deleted, or in the other store); `parent_links` lists deprecated `parent:` links. `cross_refs` lists bare `[text](mem_x)` cross-references to memories in this store, which any memory may hold and which never make a home; `broken_cross_refs` lists bare links whose target is not in this store.

---

#### `memory_propose`

Propose one fix to a project's index tree for the user to review in the dashboard's Audit panel. It never writes memories itself.

**Input:**
```json
{
  "project": "mynd",
  "kind": "orphan",
  "summary": "File 'Old matrix notes' under the root",
  "reason": "Nothing points to it, and its subject fits no existing index.",
  "ops": [
    { "op": "update", "id": "mem_…root", "content": "# mynd\n…\n- [Matrix bot notes: homeserver login, room mapping; open when touching the Matrix bot](child:mem_…notes)" }
  ]
}
```

`kind` is one of `no-root`, `orphan`, `several-homes`, `broken-pointer`, `stale-pointer`, `oversized-index`, `bloated`, `legacy`, `cross-reference`, `duplicate` (report-only, no ops). Ops are `create` (`ref`, `title`, `content`, `tags`, optional `parent` and `pointer`) and `update` (`id`, optional whole `content`, optional whole `tags`); there is no delete. Content can link a memory created earlier in the same proposal as `(child:ref:<ref>)`. A create with `parent` appends its pointer line to that parent, so an `update` that rewrites the same memory's content must come before that create (the reverse order is rejected). `layer: "org"` targets the org store. `replaces` revises a pending proposal in place.

On approval all ops apply in one transaction, and only if none of the touched memories changed since the proposal was made; otherwise the dashboard reports it stale and nothing is written.

**Output:** `{ "id": "prop_…", "status": "pending", "replaced": false }`

---

#### `memory_store_edge`

Store a confirmed connection between two memories. Use this after you or the user has explicitly decided two memories are related — do not infer edges automatically.

**Input:**
```json
{
  "source_id": "mem_abc123",
  "target_id": "mem_def456",
  "relationship": "applies_to"
}
```

Valid relationships: `shares_tag` | `applies_to` | `pairs_with` | `used_in` | `related_to` | `custom`

Note: edges with `relationship = "shares_tag"` are created automatically by `memory_store` when two memories share a tag. You only need `memory_store_edge` for semantic relationships that go beyond shared tags.

**Output:** `"Edge created: mem_abc123 --[applies_to]--> mem_def456"`

---

### Wiring a new AI client

To give an AI agent access to Mynd:

1. Register the MCP server in the client's config (see `mynd mcp install <client>` or the manual configs in the main README).
2. Add instructions to the agent's system prompt or instruction file (`AGENTS.md` for most clients) so it knows when to call each tool. `mynd init` writes a line there saying the project's memory lives in Mynd; that line is the signal to start a session. A minimal block:

```markdown
## Mynd memory

At the start of a session, unless a `<mynd-context>` block is already in context, call `mynd_session_start` with the absolute path of the current project when the project's instruction file (CLAUDE.md or AGENTS.md) says its memory lives in Mynd; otherwise do not call it. If the Mynd tools fail to start, say so once and continue without memory.

Store memories when the user explicitly asks ("remember this", "store that"). Never auto-store.
Use `memory_recall` or `memory_search` any time the user asks about past context.
```

3. That's it. The agent discovers the available tools from the MCP server at connection time.

---

## REST API

The REST API is available when the server is running (`mynd up`). All endpoints are under `/api/v1/`. All request and response bodies are JSON.

### Status

```http
GET /api/v1/status
```

```json
{
  "version": "0.1.0",
  "memory_count": 42,
  "db_path": "/home/user/.mynd/memories.db",
  "sync": { "enabled": false }
}
```

---

### Memories

#### List memories

```http
GET /api/v1/memories?limit=50&offset=0
```

Returns up to 1000 memories, ordered by `updated_at` descending. Default limit: 200.

```json
{
  "count": 2,
  "memories": [
    {
      "id": "mem_abc123",
      "title": "golang preferences",
      "content": "Always use table-driven tests.",
      "tags": ["golang", "testing"],
      "created_at": 1719187200,
      "updated_at": 1719187200,
      "token_count": 12
    }
  ]
}
```

#### Create a memory

```http
POST /api/v1/memories
Content-Type: application/json

{
  "title": "golang preferences",
  "content": "Always use table-driven tests.",
  "tags": ["golang", "testing"]
}
```

Response `201 Created`:
```json
{ "id": "mem_abc123" }
```

`token_count` is optional — omit it and Mynd will compute it.

#### Get a memory

```http
GET /api/v1/memories/{id}
```

Returns the memory object or `404` if not found.

#### Update a memory

```http
PATCH /api/v1/memories/{id}
Content-Type: application/json

{
  "content": "Updated content.",
  "tags": ["golang"]
}
```

Both fields are optional — omit either to keep the current value.

Response: `{ "updated": true, "id": "mem_abc123" }`

#### Delete a memory

```http
DELETE /api/v1/memories/{id}
```

Response: `{ "deleted": true, "id": "mem_abc123" }`

---

### Search

```http
GET /api/v1/search?q=postgres+indexing&limit=10
```

Full-text search using SQLite FTS5. `limit` defaults to 20, max 50.

```json
{
  "count": 1,
  "results": [{ "id": "mem_xyz", "title": "...", "content": "...", ... }]
}
```

---

### Edges

#### List edges

```http
GET /api/v1/edges
GET /api/v1/edges?memory_id=mem_abc123
```

Pass `memory_id` to filter to edges connected to a specific memory (either direction).

```json
{
  "count": 1,
  "edges": [
    {
      "id": "edge_abc",
      "source_id": "mem_abc123",
      "target_id": "mem_def456",
      "relationship": "applies_to",
      "status": "active",
      "created_at": 1719187200
    }
  ]
}
```

#### Create an edge

```http
POST /api/v1/edges
Content-Type: application/json

{
  "source_id": "mem_abc123",
  "target_id": "mem_def456",
  "relationship": "applies_to"
}
```

Response `201 Created`: `{ "id": "edge_abc" }`

---

### Feedback

Feedback signals let you flag memories for review without modifying them.

#### List feedback

```http
GET /api/v1/feedback
GET /api/v1/feedback?memory_id=mem_abc123
```

#### Submit feedback

```http
POST /api/v1/feedback
Content-Type: application/json

{
  "memory_id": "mem_abc123",
  "signal": "outdated",
  "note": "This no longer applies after the v2 migration."
}
```

`signal` is a free-form string. Suggested values: `outdated`, `wrong`, `redundant`, `needs_detail`.

Response `201 Created`: `{ "id": "fb_xyz" }`

---

### Conflicts

Conflicts are created automatically when sync detects diverging edits to the same memory.

#### List conflicts

```http
GET /api/v1/conflicts
```

#### Resolve a conflict

```http
POST /api/v1/conflicts/{id}/resolve
Content-Type: application/json

{ "resolution": "keep_local" }
```

`resolution` is a free-form string. Suggested values: `keep_local`, `keep_remote`, `merged`.

---

### Sync settings (read-only)

```http
GET /api/v1/settings/sync
```

Returns the current sync settings from `config.toml`. Writing to `POST /api/v1/settings/sync` is a no-op — edit `config.toml` directly and restart.

---

## Memory object shape

All memory objects returned by the API and MCP tools share this shape:

```json
{
  "id": "mem_abc123",
  "title": "string — unique, used for recall by title",
  "content": "string — the full memory text",
  "tags": ["array", "of", "strings"],
  "created_at": 1719187200,
  "updated_at": 1719187200,
  "token_count": 42
}
```

Timestamps are Unix seconds (integer). `token_count` may be `null` if not computed.

---

## Bulk import and migration

There is no batch endpoint. Import memories one at a time using `POST /api/v1/memories` in a loop.

**Title uniqueness:** titles are not enforced unique. Posting the same title twice creates two separate memories with different IDs. If you run a migration script more than once, you will get duplicates. To avoid this, either:

- Run the script once against an empty database, or
- Search by title before inserting and skip if a match exists:

```sh
exists=$(curl -s "http://127.0.0.1:3456/api/v1/search?q=$(python3 -c "import urllib.parse; print(urllib.parse.quote('$TITLE'))")&limit=1" | jq '.count')
if [ "$exists" = "0" ]; then
  curl -s -X POST http://127.0.0.1:3456/api/v1/memories \
    -H "Content-Type: application/json" \
    -d "{\"title\": \"$TITLE\", \"content\": \"$CONTENT\", \"tags\": $TAGS}"
fi
```

**Field mapping:** Mynd memories have three writable fields. Map your existing schema to these:

| Mynd field | Type | Notes |
|----------------|------|-------|
| `title` | string | Unique label used for recall. Use a short, descriptive key. |
| `content` | string | Full memory text. Concatenate multiple fields if needed. |
| `tags` | string array | Use for grouping. Memories that share a tag get edges created automatically. |

**Migration script (Python):**

```python
import sqlite3, requests, json

OLD_DB = "/path/to/your/old.db"
MYND = "http://127.0.0.1:3456/api/v1"

conn = sqlite3.connect(OLD_DB)
rows = conn.execute("SELECT title, content, tags FROM your_table").fetchall()

skipped, imported = 0, 0
for title, content, tags_raw in rows:
    tags = json.loads(tags_raw) if tags_raw else []

    # Skip if already exists
    existing = requests.get(f"{MYND}/search", params={"q": title, "limit": 1}).json()
    if existing["count"] > 0:
        skipped += 1
        continue

    requests.post(f"{MYND}/memories", json={
        "title": title,
        "content": content,
        "tags": tags,
    }).raise_for_status()
    imported += 1

print(f"Done: {imported} imported, {skipped} skipped")
```

Adjust the `SELECT` query and field names to match your schema. The search-before-insert check uses FTS, so it can return false positives on partial matches — add an exact-title check if your titles need strict deduplication.

---

## Example: shell script integration

```sh
#!/bin/sh
# Store a memory from a script
curl -s -X POST http://127.0.0.1:3456/api/v1/memories \
  -H "Content-Type: application/json" \
  -d '{
    "title": "deploy checklist",
    "content": "1. Run migrations. 2. Smoke test /health. 3. Notify #ops.",
    "tags": ["ops", "deploy"]
  }' | jq .

# Search memories
curl -s "http://127.0.0.1:3456/api/v1/search?q=deploy" | jq .results[].title
```

## Example: Python integration

```python
import httplib2, json

BASE = "http://127.0.0.1:3456/api/v1"

def store_memory(title, content, tags=None):
    h = httplib2.Http()
    _, body = h.request(
        f"{BASE}/memories",
        "POST",
        body=json.dumps({"title": title, "content": content, "tags": tags or []}),
        headers={"Content-Type": "application/json"},
    )
    return json.loads(body)

def search(query, limit=5):
    h = httplib2.Http()
    _, body = h.request(f"{BASE}/search?q={query}&limit={limit}")
    return json.loads(body)["results"]
```

Or with `requests`:

```python
import requests

BASE = "http://127.0.0.1:3456/api/v1"

requests.post(f"{BASE}/memories", json={
    "title": "deploy checklist",
    "content": "1. Run migrations. 2. Smoke test. 3. Notify.",
    "tags": ["ops"],
})

results = requests.get(f"{BASE}/search", params={"q": "deploy", "limit": 5}).json()
```
