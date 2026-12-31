use anyhow::{Result, anyhow};
use libsql::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::hive::roster::{JoinRecord, RevocationRecord, RosterEntry, RosterStatus};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub id: String,
    pub title: String,
    pub content: String,
    pub tags: Vec<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub token_count: Option<i64>,
    pub layer: String,
    pub memory_type: String,
}

/// SQL for the space of the memory `m`: its `space:` tag, else the default space.
const SPACE_OF_M: &str = "COALESCE((SELECT substr(s.tag, 7) FROM memory_tags s
    WHERE s.memory_id = m.id AND s.tag LIKE 'space:%' ORDER BY s.tag LIMIT 1), 'default')";

/// The ids of the memories with the tag ?1 that are in another space than ?2.
fn outside_space_sql() -> String {
    format!(
        "SELECT m.id FROM memories m JOIN memory_tags t ON t.memory_id = m.id AND t.tag = ?1
         WHERE m.layer = 'workspace' AND {SPACE_OF_M} != ?2 ORDER BY m.id"
    )
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpaceSummary {
    pub name: String,
    pub projects: Vec<String>,
    pub memory_count: i64,
}

/// Returned by [`SqliteStore::rename_space`] when the new name is in use.
#[derive(Debug)]
pub struct SpaceExists;

impl std::fmt::Display for SpaceExists {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a space with that name already exists")
    }
}

impl std::error::Error for SpaceExists {}

pub struct NewMemoryRow<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub content: &'a str,
    pub tags: &'a [String],
    pub token_count: Option<i64>,
    pub layer: &'a str,
    pub memory_type: &'a str,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EdgeEntry {
    pub id: String,
    pub source_id: String,
    pub target_id: String,
    pub relationship: String,
    pub status: String,
    pub created_at: i64,
    pub link_text: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelatedMemory {
    pub id: String,
    pub title: String,
    pub link_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupedEdges {
    pub parents: Vec<RelatedMemory>,
    pub children: Vec<RelatedMemory>,
    pub siblings: Vec<RelatedMemory>,
}

/// What deleting a memory would break, reported by `memory_delete` so the
/// agent can offer fixes. Nothing is rewritten automatically.
#[derive(Debug, Default, Clone, Serialize)]
pub struct DeleteImpact {
    /// Memories whose content still links to the deleted id.
    pub dangling_in: Vec<RelatedMemory>,
    /// Memories whose only home (inbound content `child:` link) is the
    /// deleted memory. `link_text` is the pointer text they had.
    pub orphaned_children: Vec<RelatedMemory>,
}

/// One outgoing `[text](child:target_id)` pointer or `[text](target_id)`
/// cross-reference, in content order.
#[derive(Debug, Clone, Serialize)]
pub struct TreePointer {
    pub target_id: String,
    pub text: String,
}

/// One memory in a project's index tree. Carries no content.
#[derive(Debug, Clone, Serialize)]
pub struct TreeNode {
    pub id: String,
    pub title: String,
    /// `root` or `index` from the `role:*` tag; `None` for a leaf.
    pub role: Option<String>,
    pub tokens: i64,
    /// Memories whose content holds a `child:` link to this one, sorted.
    /// More than one means the memory has several homes.
    pub homes: Vec<String>,
    pub pointers: Vec<TreePointer>,
    /// Reached by walking `child:` links from the root.
    pub reachable: bool,
    pub updated_at: i64,
    pub tags: Vec<String>,
    /// Ids this memory's content links as `child:` that are not in this
    /// store (deleted, or living in the other store).
    pub broken_pointers: Vec<String>,
    /// Ids this memory's content links as `parent:` (deprecated form).
    pub parent_links: Vec<String>,
    /// Bare `[text](mem_x)` links to memories in this store. Any memory may
    /// hold them; they are never a home.
    pub cross_refs: Vec<TreePointer>,
    /// Ids this memory's content links bare that are not in this store
    /// (deleted, or living in the other store).
    pub broken_cross_refs: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemoryTree {
    pub root_id: Option<String>,
    /// Reachable nodes in breadth-first order from the root, then every
    /// unreached `project:<name>` memory sorted by title.
    pub nodes: Vec<TreeNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedbackEntry {
    pub id: String,
    pub memory_id: String,
    pub signal: String,
    pub note: Option<String>,
    pub status: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConflictEntry {
    pub id: String,
    pub memory_id: String,
    pub remote_content: String,
    pub local_content: String,
    pub remote_updated_at: i64,
    pub local_updated_at: i64,
    pub status: String,
    pub created_at: i64,
    pub source_device_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionStartLogRow {
    pub id: String,
    pub project_name: String,
    pub project_path: String,
    pub created_at: i64,
    pub max_tokens: i64,
    pub used_tokens: i64,
    pub memories_recalled: i64,
    pub truncated: bool,
    pub loaded: Value,
    pub skipped: Value,
}

pub struct JournalRow {
    pub memory_id: String,
    pub content: String,
    pub updated_at: i64,
}

pub struct HiveManifest {
    pub memories: std::collections::HashMap<String, (String, i64)>,
    pub tombstones: std::collections::HashMap<String, i64>,
    pub settings: (String, i64),
    pub tag_namespaces: (String, i64),
}

pub struct PeerStatusRow {
    pub online: bool,
    pub last_synced_at: Option<i64>,
    pub pending_conflict_count: i64,
}

pub struct SqliteStore {
    pub(crate) conn: Connection,
    /// Serialises writers. Every handler, MCP session and background loop
    /// shares this one connection, and a libsql transaction is nothing more
    /// than `BEGIN` executed on it: two tasks reaching `BEGIN` concurrently
    /// get "cannot start a transaction within a transaction", and a
    /// standalone statement issued while another task's transaction is
    /// open gets committed or rolled back with it. Held for the full
    /// duration of every write (including its `.await`s). Reads are not
    /// locked: SQLite serialises them at the handle, and seeing another
    /// task's uncommitted rows is acceptable for this tool.
    write_lock: tokio::sync::Mutex<()>,
}

pub const VALID_RELATIONSHIPS: &[&str] = &["parent", "child", "sibling"];

/// Default cap on a single memory's title+content token count (see
/// `count_entry_tokens`), leaving headroom under the default 2000-token
/// session-start budget so no single memory can dominate a recall alone.
/// Configurable per-instance via the `max_content_tokens` `_meta` key
/// (dashboard-editable, same pattern as `tag_namespaces`).
pub const DEFAULT_MAX_CONTENT_TOKENS: i64 = 1500;

static RELATIONSHIP_LINK_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"\[([^\]]+)\]\((?:(parent|child|sibling):)?(mem_[0-9a-f]{32})\)").unwrap()
});

/// A whole line as `append_pointer` writes it, text capped at
/// `MAX_POINTER_CHARS` so the size guard can't be bypassed through it.
static POINTER_LINE_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(&format!(
        r"^- \[[^\]]{{1,{MAX_POINTER_CHARS}}}\]\(child:mem_[0-9a-f]{{32}}\)\s*$"
    ))
    .unwrap()
});

/// Extract `[phrase](kind:mem_xxx)` relationship links from memory content
/// (bare `[phrase](mem_xxx)` defaults to "sibling"). Deduped by (kind, target)
/// pair — the same target under two different kinds both survive, first
/// phrase wins for an exact repeat. Links to `source_id` are dropped.
pub(crate) fn parse_relationship_links(
    source_id: &str,
    content: &str,
) -> Vec<(String, String, String)> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for cap in RELATIONSHIP_LINK_RE.captures_iter(content) {
        let target = cap[3].to_string();
        if target == source_id {
            continue;
        }
        let kind = cap
            .get(2)
            .map(|m| m.as_str().to_string())
            .unwrap_or_else(|| "sibling".to_string());
        if !seen.insert((kind.clone(), target.clone())) {
            continue;
        }
        out.push((cap[1].to_string(), kind, target));
    }
    out
}

/// Maintain parent/child/sibling edges for `source_id` from its content's
/// `[phrase](kind:mem_xxx)` links (bare `[phrase](mem_xxx)` defaults to
/// "sibling"): upserts an active edge per surviving (kind, target) pair
/// (refreshing `link_text` and resetting `status` to 'active' on rephrase;
/// an unchanged link keeps its status, so rewriting the memory, e.g. to
/// append a pointer, never revives a rejected edge), and deletes any
/// (kind, target) pair no longer present in the content.
///
/// Deletion is scoped to `link_text IS NOT NULL` — i.e. edges this same
/// function previously created from content. Edges created out-of-band
/// (e.g. via the `memory_store_edge` MCP tool) are stored with
/// `link_text: None` and have no content link to begin with; without this
/// scope, saving a memory for any reason (even a title-only edit) would
/// wipe every such edge since none of them match a currently-parsed link.
/// Pending edges are kept too: a suggestion's link only enters the content
/// once it is accepted.
async fn sync_relationship_edges(
    tx: &libsql::Transaction,
    source_id: &str,
    content: &str,
    now: i64,
) -> Result<()> {
    let links = parse_relationship_links(source_id, content);

    for (phrase, kind, target) in &links {
        tx.execute(
            "INSERT INTO edges (id, source_id, target_id, relationship, status, created_at, link_text)
             SELECT 'edge_' || lower(hex(randomblob(16))), ?1, ?2, ?3, 'active', ?4, ?5
             WHERE EXISTS (SELECT 1 FROM memories WHERE id = ?2)
             ON CONFLICT(source_id, target_id, relationship)
             DO UPDATE SET link_text = excluded.link_text,
               status = CASE WHEN edges.link_text IS excluded.link_text THEN edges.status ELSE 'active' END",
            params![source_id, target.as_str(), kind.as_str(), now, phrase.as_str()],
        )
        .await?;
    }

    if links.is_empty() {
        tx.execute(
            "DELETE FROM edges WHERE source_id = ?1 AND relationship IN ('parent', 'child', 'sibling') \
             AND link_text IS NOT NULL AND status != 'pending'",
            params![source_id],
        )
        .await?;
    } else {
        let conditions: Vec<String> = (0..links.len())
            .map(|i| {
                format!(
                    "(relationship = ?{} AND target_id = ?{})",
                    i * 2 + 2,
                    i * 2 + 3
                )
            })
            .collect();
        let sql = format!(
            "DELETE FROM edges WHERE source_id = ?1 AND relationship IN ('parent', 'child', 'sibling') \
             AND link_text IS NOT NULL AND status != 'pending' AND NOT ({})",
            conditions.join(" OR ")
        );
        let mut p: Vec<libsql::Value> = vec![libsql::Value::Text(source_id.to_string())];
        for (_, kind, target) in &links {
            p.push(libsql::Value::Text(kind.clone()));
            p.push(libsql::Value::Text(target.clone()));
        }
        tx.execute(&sql, p).await?;
    }
    Ok(())
}

/// Inserts or overwrites one memory row with its tags on `tx`, clears its
/// tombstone, syncs its content links to edges and journals it. Shared by
/// `store_with_timestamp` and `store_with_parent`.
pub(crate) async fn insert_memory_tx(
    tx: &libsql::Transaction,
    m: &NewMemoryRow<'_>,
    created_at: i64,
    now: i64,
    token_count: i64,
    hive_hash: &str,
) -> Result<()> {
    let is_new = tx
        .query("SELECT 1 FROM memories WHERE id = ?1", params![m.id])
        .await?
        .next()
        .await?
        .is_none();
    tx.execute(
        "INSERT INTO memories (id, title, content, created_at, updated_at, token_count, layer, memory_type, hive_content_hash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(id) DO UPDATE SET
           title = excluded.title,
           content = excluded.content,
           updated_at = excluded.updated_at,
           token_count = excluded.token_count,
           layer = excluded.layer,
           memory_type = excluded.memory_type,
           hive_content_hash = excluded.hive_content_hash",
        params![m.id, m.title, m.content, created_at, now, token_count, m.layer, m.memory_type, hive_hash],
    )
    .await?;

    set_tags_tx(tx, m.id, m.tags).await?;

    // A (re)written memory is alive again: drop any tombstone for its id
    // so the manifest doesn't advertise both a live row and a deletion,
    // and so `apply_incoming_memory`'s no-resurrect check doesn't keep
    // blocking newer versions of it from peers.
    tx.execute(
        "DELETE FROM hive_tombstones WHERE memory_id = ?1",
        params![m.id],
    )
    .await?;

    sync_relationship_edges(tx, m.id, m.content, now).await?;

    // Links to this id made while it did not exist got no edge (a hive pull
    // can apply an index before its child): re-sync the memories holding one.
    // An overwrite already had its edges, so only a new row needs the lookup,
    // and only a link-shaped id can be a link target (an empty one would also
    // be an FTS syntax error). The FTS index keeps a bulk import or a first
    // hive pull from scanning every memory's content per row.
    if is_new && m.id.starts_with("mem_") {
        let mut rows = tx
            .query(
                "SELECT m.id, m.content FROM memories m
                 JOIN memories_fts f ON m.rowid = f.rowid
                 WHERE memories_fts MATCH ?1 AND m.id != ?2",
                params![fts_quote(m.id), m.id],
            )
            .await?;
        let mut linkers: Vec<(String, String)> = Vec::new();
        while let Some(row) = rows.next().await? {
            linkers.push((row.get(0)?, row.get(1)?));
        }
        for (id, content) in &linkers {
            sync_relationship_edges(tx, id, content, now).await?;
        }
    }

    journal_tx(tx, m.id, m.content, now).await
}

/// Rewrites an existing memory's title, content and tags on `tx`, syncs its
/// content links to edges and journals it. Returns `false` (having written
/// nothing) when no row has `id`. Shared by `update` and `store_with_parent`.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn rewrite_memory_tx(
    tx: &libsql::Transaction,
    id: &str,
    title: &str,
    content: &str,
    tags: &[String],
    now: i64,
    token_count: i64,
    hive_hash: &str,
) -> Result<bool> {
    let changed = tx
        .execute(
            "UPDATE memories SET title = ?1, content = ?2, updated_at = ?3, token_count = ?4, hive_content_hash = ?5 WHERE id = ?6",
            params![title, content, now, token_count, hive_hash, id],
        )
        .await?;
    if changed == 0 {
        return Ok(false);
    }
    set_tags_tx(tx, id, tags).await?;
    sync_relationship_edges(tx, id, content, now).await?;
    journal_tx(tx, id, content, now).await?;
    Ok(true)
}

/// Replaces `id`'s tags with `tags`, lowercased, on `tx`.
async fn set_tags_tx(tx: &libsql::Transaction, id: &str, tags: &[String]) -> Result<()> {
    tx.execute("DELETE FROM memory_tags WHERE memory_id = ?1", params![id])
        .await?;
    for tag in tags {
        tx.execute(
            "INSERT OR IGNORE INTO memory_tags (memory_id, tag) VALUES (?1, ?2)",
            params![id, tag.to_lowercase()],
        )
        .await?;
    }
    Ok(())
}

/// A memory's new tags, with its new `updated_at` and hive content hash.
struct TagWrite {
    id: String,
    tags: Vec<String>,
    now: i64,
    hive_hash: String,
}

/// Tags-only writes on `tx`, stamped and journaled for sync. Four statements
/// however many writes: on a synced store each one is a network round trip.
async fn write_tags_tx(tx: &libsql::Transaction, writes: &[TagWrite]) -> Result<()> {
    let ids = json!(writes.iter().map(|w| &w.id).collect::<Vec<_>>()).to_string();
    let tags: Vec<Value> = writes
        .iter()
        .flat_map(|w| w.tags.iter().map(|t| json!([w.id, t.to_lowercase()])))
        .collect();
    let stamps: Vec<Value> = writes
        .iter()
        .map(|w| json!([w.id, w.now, w.hive_hash]))
        .collect();
    tx.execute(
        "DELETE FROM memory_tags WHERE memory_id IN (SELECT value FROM json_each(?1))",
        params![ids.as_str()],
    )
    .await?;
    tx.execute(
        "INSERT OR IGNORE INTO memory_tags (memory_id, tag)
         SELECT json_extract(value, '$[0]'), json_extract(value, '$[1]') FROM json_each(?1)",
        params![json!(tags).to_string()],
    )
    .await?;
    tx.execute(
        "UPDATE memories SET updated_at = json_extract(w.value, '$[1]'),
                             hive_content_hash = json_extract(w.value, '$[2]')
         FROM json_each(?1) w WHERE memories.id = json_extract(w.value, '$[0]')",
        params![json!(stamps).to_string()],
    )
    .await?;
    tx.execute(
        "INSERT INTO sync_journal (memory_id, content, updated_at, recorded_at)
         SELECT id, content, updated_at, updated_at FROM memories
         WHERE id IN (SELECT value FROM json_each(?1))
         ON CONFLICT(memory_id) DO UPDATE SET
           content = excluded.content, updated_at = excluded.updated_at, recorded_at = excluded.recorded_at",
        params![ids],
    )
    .await?;
    Ok(())
}

/// Commits `tx` when `out` is `Ok`. The rollback is explicit because a
/// remote-replica transaction does not roll back on drop.
async fn finish_tx<T>(tx: libsql::Transaction, out: Result<T>) -> Result<T> {
    match out {
        Ok(_) => tx.commit().await?,
        Err(_) => tx.rollback().await?,
    }
    out
}

/// Records a write of `id` in the sync journal on `tx`.
async fn journal_tx(tx: &libsql::Transaction, id: &str, content: &str, now: i64) -> Result<()> {
    tx.execute(
        "INSERT INTO sync_journal (memory_id, content, updated_at, recorded_at)
         VALUES (?1, ?2, ?3, ?3)
         ON CONFLICT(memory_id) DO UPDATE SET
           content = excluded.content, updated_at = excluded.updated_at, recorded_at = excluded.recorded_at",
        params![id, content, now],
    )
    .await?;
    Ok(())
}

/// Quote a raw user query for FTS5 MATCH: every whitespace-separated term is
/// wrapped in double quotes (FTS5 string syntax) with embedded quotes doubled,
/// so characters like / + ' - can never be parsed as FTS5 operators.
pub(crate) fn fts_quote(query: &str) -> String {
    query
        .split_whitespace()
        .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The stored form of a tag: lowercase, without spaces around it or around
/// its first colon, so `Project: Demo` and `project:demo` are one tag.
pub(crate) fn normalize_tag(tag: &str) -> String {
    let tag = tag.to_lowercase();
    match tag.split_once(':') {
        Some((ns, value)) => format!("{}:{}", ns.trim(), value.trim()),
        None => tag.trim().to_string(),
    }
}

/// Each tag normalized, sorted and without duplicates.
pub(crate) fn normalize_tags(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = tags.iter().map(|t| normalize_tag(t)).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The value the database keeps for a layer name: "space" is stored as "workspace".
fn stored_layer(layer: &str) -> Result<String> {
    Ok(layer.parse::<crate::model::Layer>()?.to_string())
}

/// Rejects tags that are empty/whitespace-only or unreasonably long.
pub(crate) const MAX_TAG_LEN: usize = 128;

pub(crate) fn validate_tag_format(tags: &[String]) -> Result<()> {
    for t in tags {
        if t.trim().is_empty() {
            return Err(anyhow!("tag must not be empty or whitespace-only"));
        }
        if t.len() > MAX_TAG_LEN {
            return Err(anyhow!(
                "tag exceeds max length of {MAX_TAG_LEN} chars: {t:?}"
            ));
        }
    }
    Ok(())
}

/// Longest pointer text `store_with_parent` accepts.
pub(crate) const MAX_POINTER_CHARS: usize = 300;

/// Validates pointer text for a `[pointer](child:mem_x)` line and returns it
/// trimmed. `]` would end the link label early and a newline would break the
/// one-pointer-per-line layout of an index.
pub(crate) fn validate_pointer(pointer: &str) -> Result<&str> {
    let p = pointer.trim();
    if p.is_empty() {
        return Err(anyhow!("pointer must not be empty"));
    }
    let len = p.chars().count();
    if len > MAX_POINTER_CHARS {
        return Err(anyhow!(
            "pointer is {len} characters, max {MAX_POINTER_CHARS}"
        ));
    }
    if p.contains(']') {
        return Err(anyhow!("pointer must not contain \"]\""));
    }
    if p.contains('\n') || p.contains('\r') {
        return Err(anyhow!("pointer must be one line, without a newline"));
    }
    Ok(p)
}

/// `content` with `- [pointer](child:child_id)` appended as its last line,
/// trailing whitespace trimmed first so repeated appends never leave blank
/// lines between pointers.
pub(crate) fn append_pointer(content: &str, pointer: &str, child_id: &str) -> String {
    let line = format!("- [{pointer}](child:{child_id})");
    let base = content.trim_end();
    if base.is_empty() {
        line
    } else {
        format!("{base}\n{line}")
    }
}

/// Outcome of `SqliteStore::store_with_parent`.
#[derive(Debug, PartialEq, Eq)]
pub struct ParentAppend {
    /// The parent's content is now over `max_content_tokens`. The write
    /// still happened; the caller should suggest splitting the parent.
    pub parent_oversized: bool,
}

pub(crate) fn compute_hive_content_hash(
    title: &str,
    content: &str,
    tags: &[String],
    layer: &str,
    memory_type: &str,
) -> String {
    use sha2::{Digest, Sha256};
    let mut sorted_tags: Vec<&str> = tags.iter().map(String::as_str).collect();
    sorted_tags.sort_unstable();
    let mut hasher = Sha256::new();
    hasher.update(title.as_bytes());
    hasher.update(b"\0");
    hasher.update(content.as_bytes());
    hasher.update(b"\0");
    hasher.update(sorted_tags.join(",").as_bytes());
    hasher.update(b"\0");
    hasher.update(layer.as_bytes());
    hasher.update(b"\0");
    hasher.update(memory_type.as_bytes());
    hex::encode(hasher.finalize())
}

/// Seeded `tag_namespaces` registry, used both as the dashboard's initial
/// suggestion set and as the fallback when the stored registry is missing
/// or fails to parse. `description` is shown to human users in the
/// dashboard and to agents via the `tag_namespaces_list` MCP tool — it's
/// the answer to "what does this namespace mean, when do I use it".
pub(crate) fn default_tag_namespaces() -> Value {
    json!({
        "project": {
            "color": "#4a9eff", "values": [], "single_value": true,
            "description": "Which product/repo this memory is scoped to. At most one per memory."
        },
        "topic": {
            "color": "#5fb8b0", "values": [],
            "description": "What part of the system this concerns, or the subject discussed (e.g. sync, graph-canvas, obsidian, billing)."
        },
        "status": {
            "color": "#a875d1", "values": ["idea", "planned", "done", "deferred"],
            "description": "Lifecycle of this memory: idea (proposed, not built), planned, done (shipped), or deferred (paused)."
        },
        "lang": {
            "color": "#e0607e", "values": [],
            "description": "Programming language, for cross-project reference/pattern memories not tied to one project."
        },
        "kind": {
            "color": "#1d9e75", "values": ["pattern", "doc-mirror", "snippet", "decision"], "values_mode": "fixed",
            "description": "Nature of cross-project knowledge content: pattern (reusable architecture/code pattern), doc-mirror (external docs saved for local/LLM consumption), snippet (reusable code), decision (an architectural decision record)."
        },
        "scope": {
            "color": "#ba7517", "values": ["team", "individual"], "values_mode": "fixed",
            "description": "Who this memory is meant for: team (shared knowledge, relevant if sync is configured to a shared remote) or individual (personal only)."
        },
        "part": {
            "color": "#f0883e", "values": ["index", "fragment"], "values_mode": "fixed", "single_value": true,
            "description": "Deprecated, use role instead. Marked a memory's role when oversized content was split: index (the entry point linking to each fragment) or fragment (one piece). The memory audit migrates part:index to role:index and drops part:fragment."
        },
        "role": {
            "color": "#d4a72c", "values": ["root", "index"], "values_mode": "fixed", "single_value": true,
            "description": "A memory's place in the project's index tree: root (the project's top-level index, loaded at session start, at most one per project per store) or index (a memory whose content is mainly [pointer text](child:mem_xxx) links to the memories under it). Absent on leaf memories."
        },
        "space": {
            "color": "#6b8f71", "values": [], "single_value": true,
            "description": "Which space this memory belongs to. Set by Mynd from the project; do not set it by hand."
        },
    })
}

/// Shallow object merge, keyed by top-level namespace name: every key from
/// `stored` wins outright (customized or merely re-saved as-is); any key
/// present only in `defaults` (added to code after `stored` was last saved)
/// gets filled in from `defaults`. Not a deep/field-level merge — a
/// namespace present in `stored` is used wholesale, not merged field by
/// field with its code-default counterpart, since a partial per-field merge
/// would make it unclear which value "wins" for a namespace the user has
/// deliberately customized.
fn merge_tag_namespaces(defaults: Value, stored: Value) -> Value {
    let mut merged = match stored {
        Value::Object(map) => map,
        _ => return defaults,
    };
    if let Value::Object(default_map) = defaults {
        for (name, entry) in default_map {
            merged.entry(name).or_insert(entry);
        }
    }
    Value::Object(merged)
}

/// Validates `tags` against the `tag_namespaces` registry: at most one tag
/// per namespace marked `single_value` (falls back to `["project"]` alone
/// when the registry has no singleton namespaces at all), and — for any
/// namespace marked `values_mode: "fixed"` with a non-empty `values` list —
/// every tag in that namespace must use one of the registered values.
/// A namespace with `values_mode: "fixed"` but an empty `values` list is
/// not yet restrictive (nothing has been registered to check against).
pub(crate) async fn validate_tags_against_registry(
    store: &SqliteStore,
    tags: &[String],
) -> Result<()> {
    let registry = store.tag_namespace_registry().await;
    let Some(obj) = registry.as_object() else {
        return validate_project_singleton_fallback(tags);
    };

    let singletons: Vec<&String> = obj
        .iter()
        .filter(|(_, v)| v.get("single_value").and_then(|b| b.as_bool()) == Some(true))
        .map(|(k, _)| k)
        .collect();
    if singletons.is_empty() {
        validate_project_singleton_fallback(tags)?;
    } else {
        for ns in singletons {
            let prefix = format!("{}:", ns.to_lowercase());
            let count = tags
                .iter()
                .filter(|t| t.to_lowercase().starts_with(&prefix))
                .count();
            if count > 1 {
                return Err(anyhow!("a memory can have at most one {ns}:* tag"));
            }
        }
    }

    for tag in tags {
        let Some(idx) = tag.find(':') else { continue };
        let (ns, value) = (&tag[..idx], &tag[idx + 1..]);
        // Tags are stored lowercased, so a mixed-case namespace must not skip
        // the check here and then fail it on every later edit and hive apply.
        let Some((_, entry)) = obj.iter().find(|(k, _)| k.eq_ignore_ascii_case(ns)) else {
            continue;
        };
        if entry.get("values_mode").and_then(|v| v.as_str()) != Some("fixed") {
            continue;
        }
        let Some(values) = entry.get("values").and_then(|v| v.as_array()) else {
            continue;
        };
        if values.is_empty() {
            continue;
        }
        let allowed = values
            .iter()
            .filter_map(|v| v.as_str())
            .any(|v| v.eq_ignore_ascii_case(value));
        if !allowed {
            let list: Vec<&str> = values.iter().filter_map(|v| v.as_str()).collect();
            return Err(anyhow!(
                "{ns}:{value} is not a registered value — {ns} only allows: {}",
                list.join(", ")
            ));
        }
    }
    Ok(())
}

fn validate_project_singleton_fallback(tags: &[String]) -> Result<()> {
    let count = tags
        .iter()
        .filter(|t| t.to_lowercase().starts_with("project:"))
        .count();
    if count > 1 {
        return Err(anyhow!("a memory can have at most one project:* tag"));
    }
    Ok(())
}

/// The scope a `role:root` tag claims: `Some(Some(project))` for a project
/// root (lowercased), `Some(None)` for an org-wide root (no `project:*`
/// tag), `None` when `tags` has no `role:root` at all.
pub(crate) fn root_scope(tags: &[String]) -> Option<Option<String>> {
    if !tags.iter().any(|t| t.eq_ignore_ascii_case("role:root")) {
        return None;
    }
    Some(tags.iter().find_map(|t| {
        t.to_lowercase()
            .strip_prefix("project:")
            .map(str::to_string)
    }))
}

impl SqliteStore {
    pub fn new(conn: Connection) -> Self {
        Self {
            conn,
            write_lock: tokio::sync::Mutex::new(()),
        }
    }

    /// Takes the write lock; see `write_lock`. Never call another public
    /// write method while holding it (the lock is not re-entrant).
    pub(crate) async fn write(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.write_lock.lock().await
    }

    /// Opens a transaction that takes SQLite's write lock up front
    /// (`BEGIN IMMEDIATE`), so a transaction that reads first can never be
    /// starved or fail with SQLITE_BUSY when it later tries to write.
    pub(crate) async fn begin(&self) -> Result<libsql::Transaction> {
        Ok(self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?)
    }

    /// Rejects a title+content pair whose token count exceeds the
    /// `max_content_tokens` guardrail. Called by `store`/`update` so no
    /// entry point (MCP, REST, CLI, import) can bypass it; callers that
    /// want a nicer status code can call it first themselves.
    ///
    /// `- [pointer](child:mem_x)` lines don't count: `store_with_parent`
    /// grows an index by them past the limit, and that index must stay
    /// editable and survive export/import. Its own text is still limited.
    pub async fn check_content_size(&self, title: &str, content: &str) -> Result<()> {
        let own_text: Vec<&str> = content
            .lines()
            .filter(|l| !POINTER_LINE_RE.is_match(l))
            .collect();
        let tokens = crate::budget::count_entry_tokens(title, &own_text.join("\n")) as i64;
        let limit = self.max_content_tokens().await;
        if tokens > limit {
            return Err(anyhow!(
                "content is {tokens} tokens, exceeds max_content_tokens ({limit}). \
                 Split it: store a short index memory (tag role:index) first, then store \
                 each piece with parent_id set to the index's id and a pointer describing \
                 that piece; the server links each one as [pointer](child:mem_xxx)."
            ));
        }
        Ok(())
    }

    pub async fn store(&self, m: &NewMemoryRow<'_>) -> Result<()> {
        // Local writes only. The hive apply path calls store_with_timestamp
        // directly and must never be refused, or sync would wedge on a
        // peer's root or on a parent `store_with_parent` let grow past
        // max_content_tokens.
        self.check_content_size(m.title, m.content).await?;
        let _w = self.write().await;
        // Placed inside the transaction, so that a project can't move to
        // another space between choosing the space and writing the row.
        let tx = self.begin().await?;
        let out = async {
            let tags = &self
                .place_in_space(m.id, m.layer, None, normalize_tags(m.tags))
                .await?;
            self.check_root_unique(m.id, tags).await?;
            let now = chrono_now();
            self.insert_on(&tx, &NewMemoryRow { tags, ..*m }, now, now)
                .await
        }
        .await;
        finish_tx(tx, out).await
    }

    /// Import's write: like `store`, but keeps tags as sent (call
    /// `trim_stored_tags` after the last one) and never refuses a second root for a
    /// scope, the way hive apply doesn't. An export of a store that sync gave
    /// two roots must import again; `/memory-audit` reports the duplicate.
    ///
    /// A new row keeps `created_at` from the import. `updated_at` is always
    /// now: hive settles deletions by it, so an old one could let a peer's
    /// tombstone delete the restored memory again.
    pub async fn restore(&self, m: &NewMemoryRow<'_>, created_at: Option<i64>) -> Result<()> {
        self.check_content_size(m.title, m.content).await?;
        let now = chrono_now();
        let created_at = created_at.unwrap_or(now).clamp(0, now);
        self.store_at(m, created_at, now).await
    }

    /// Like `store`, but stamps `updated_at` (and `created_at` for a brand-new
    /// row) with `updated_at` instead of the wall clock. Used by the hive
    /// apply path so a memory pulled from a peer keeps the *peer's* timestamp:
    /// last-write-wins only converges across the hive if every device compares
    /// the same timestamp for the same version of a memory. Stamping `now`
    /// instead made the pulled copy look newer than the original, so an edit
    /// the origin made in between was permanently judged "older" and lost.
    pub(crate) async fn store_with_timestamp(
        &self,
        m: &NewMemoryRow<'_>,
        updated_at: i64,
    ) -> Result<()> {
        self.store_at(m, updated_at, updated_at).await
    }

    async fn store_at(&self, m: &NewMemoryRow<'_>, created_at: i64, updated_at: i64) -> Result<()> {
        let _w = self.write().await;
        let tx = self.begin().await?;
        let out = self.insert_on(&tx, m, created_at, updated_at).await;
        finish_tx(tx, out).await
    }

    /// Validates `m` and inserts it on `tx`.
    async fn insert_on(
        &self,
        tx: &libsql::Transaction,
        m: &NewMemoryRow<'_>,
        created_at: i64,
        updated_at: i64,
    ) -> Result<()> {
        let layer = &stored_layer(m.layer)?;
        let m = &NewMemoryRow { layer, ..*m };
        let (token_count, hive_hash) = self.prepare_row(m).await?;
        insert_memory_tx(tx, m, created_at, updated_at, token_count, &hive_hash).await?;
        Ok(())
    }

    /// Rejects tags that are malformed or break the namespace registry.
    pub async fn check_tags(&self, tags: &[String]) -> Result<()> {
        validate_tag_format(tags)?;
        validate_tags_against_registry(self, tags).await
    }

    /// Validates `m`'s layer, type and tags and returns its token count and
    /// hive content hash, ready for `insert_memory_tx`.
    async fn prepare_row(&self, m: &NewMemoryRow<'_>) -> Result<(i64, String)> {
        m.layer.parse::<crate::model::Layer>()?;
        m.memory_type.parse::<crate::model::MemoryType>()?;
        self.check_tags(m.tags).await?;
        let token_count = m
            .token_count
            .unwrap_or_else(|| crate::budget::count_entry_tokens(m.title, m.content) as i64);
        let hive_hash =
            compute_hive_content_hash(m.title, m.content, m.tags, m.layer, m.memory_type);
        Ok((token_count, hive_hash))
    }

    /// Stores `m` and, in the same transaction, appends
    /// `- [pointer](child:<m.id>)` to `parent_id`'s content, making the parent
    /// the new memory's home. The parent must live in this store. The write
    /// succeeds even when the parent ends up over `max_content_tokens`;
    /// `ParentAppend::parent_oversized` reports that.
    pub async fn store_with_parent(
        &self,
        m: &NewMemoryRow<'_>,
        parent_id: &str,
        pointer: &str,
    ) -> Result<ParentAppend> {
        let layer = &stored_layer(m.layer)?;
        let pointer = validate_pointer(pointer)?;
        if parent_id == m.id {
            return Err(anyhow!("a memory cannot be its own parent"));
        }
        self.check_content_size(m.title, m.content).await?;
        let limit = self.max_content_tokens().await;
        let now = chrono_now();

        let _w = self.write().await;
        // Read the project's space and the parent inside the IMMEDIATE
        // transaction so no other writer, in this process or another, can
        // change them before the write commits.
        let tx = self.begin().await?;
        let out = async {
            let tags = &self
                .place_in_space(m.id, layer, None, normalize_tags(m.tags))
                .await?;
            let m = &NewMemoryRow { tags, layer, ..*m };
            let (token_count, hive_hash) = self.prepare_row(m).await?;
            self.check_root_unique(m.id, m.tags).await?;
            let Some(parent) = self.recall_by_id(parent_id).await? else {
                return Err(anyhow!(
                    "parent {parent_id} not found in this store: a memory's home must live in the same store as the memory"
                ));
            };
            let parent_content = append_pointer(&parent.content, pointer, m.id);
            let parent_tokens =
                crate::budget::count_entry_tokens(&parent.title, &parent_content) as i64;
            let parent_hash = compute_hive_content_hash(
                &parent.title,
                &parent_content,
                &parent.tags,
                &parent.layer,
                &parent.memory_type,
            );
            insert_memory_tx(&tx, m, now, now, token_count, &hive_hash).await?;
            // Strictly newer than the version it replaces: hive last-write-wins
            // treats equal timestamps with different content as a conflict, and
            // several appends can land on one parent within a second.
            let parent_now = now.max(parent.updated_at + 1);
            if !rewrite_memory_tx(
                &tx,
                parent_id,
                &parent.title,
                &parent_content,
                &parent.tags,
                parent_now,
                parent_tokens,
                &parent_hash,
            )
            .await?
            {
                return Err(anyhow!("parent {parent_id} was deleted during the write"));
            }
            Ok(ParentAppend {
                parent_oversized: parent_tokens > limit,
            })
        }
        .await;
        finish_tx(tx, out).await
    }

    pub async fn recall_by_id(&self, id: &str) -> Result<Option<MemoryEntry>> {
        let mut rows = self
            .conn
            .query(
                "SELECT id, title, content, created_at, updated_at, token_count, layer, memory_type FROM memories WHERE id = ?1",
                params![id],
            )
            .await?;
        if let Some(row) = rows.next().await? {
            let entry = self.row_to_entry(&row)?;
            let tags = self.fetch_tags(&entry.id).await?;
            Ok(Some(MemoryEntry { tags, ..entry }))
        } else {
            Ok(None)
        }
    }

    pub async fn recall_by_title(&self, title: &str) -> Result<Option<MemoryEntry>> {
        let mut rows = self
            .conn
            .query(
                "SELECT id, title, content, created_at, updated_at, token_count, layer, memory_type FROM memories WHERE title = ?1",
                params![title],
            )
            .await?;
        if let Some(row) = rows.next().await? {
            let entry = self.row_to_entry(&row)?;
            let tags = self.fetch_tags(&entry.id).await?;
            Ok(Some(MemoryEntry { tags, ..entry }))
        } else {
            Ok(None)
        }
    }

    /// Number of memories carrying `tag` (normalized, as tags are stored).
    pub async fn count_tagged(&self, tag: &str) -> Result<i64> {
        let mut rows = self
            .conn
            .query(
                "SELECT COUNT(DISTINCT memory_id) FROM memory_tags WHERE tag = ?1",
                params![normalize_tag(tag)],
            )
            .await?;
        match rows.next().await? {
            Some(row) => Ok(row.get(0)?),
            None => Ok(0),
        }
    }

    /// The root index for `project` (`role:root` + `project:<name>`), or the
    /// org-wide root (`role:root` with no `project:*` tag) when `project` is
    /// `None`. If sync ever delivers two, the oldest wins so callers stay
    /// deterministic.
    pub async fn find_root(&self, project: Option<&str>) -> Result<Option<MemoryEntry>> {
        const COLS: &str = "SELECT m.id, m.title, m.content, m.created_at, m.updated_at, \
             m.token_count, m.layer, m.memory_type FROM memories m \
             WHERE EXISTS (SELECT 1 FROM memory_tags t WHERE t.memory_id = m.id AND t.tag = 'role:root')";
        let mut rows = match project {
            Some(p) => {
                let sql = format!(
                    "{COLS} AND EXISTS (SELECT 1 FROM memory_tags t WHERE t.memory_id = m.id AND t.tag = ?1) \
                     ORDER BY m.created_at, m.id LIMIT 1"
                );
                self.conn
                    .query(&sql, params![normalize_tag(&format!("project:{p}"))])
                    .await?
            }
            None => {
                let sql = format!(
                    "{COLS} AND NOT EXISTS (SELECT 1 FROM memory_tags t WHERE t.memory_id = m.id \
                     AND t.tag LIKE 'project:%') ORDER BY m.created_at, m.id LIMIT 1"
                );
                self.conn.query(&sql, ()).await?
            }
        };
        match rows.next().await? {
            Some(row) => {
                let entry = self.row_to_entry(&row)?;
                let tags = self.fetch_tags(&entry.id).await?;
                Ok(Some(MemoryEntry { tags, ..entry }))
            }
            None => Ok(None),
        }
    }

    /// Rejects `tags` when they would newly claim `role:root` for a scope
    /// that already has a different root in this store. Keeping a claim the
    /// memory already holds always passes, so either copy of a
    /// sync-duplicated root stays editable. Called from local writes only:
    /// the hive apply path must never be refused.
    pub async fn check_root_unique(&self, id: &str, tags: &[String]) -> Result<()> {
        let Some(scope) = root_scope(&normalize_tags(tags)) else {
            return Ok(());
        };
        // A claim stored with a space, like `project: x`, does not hold the
        // root of `x`: it may stay as it is, but not become the real one.
        let held = root_scope(&self.fetch_tags(id).await?);
        if held.as_ref() == Some(&scope) || (held.is_some() && held == root_scope(tags)) {
            return Ok(());
        }
        if let Some(existing) = self.find_root(scope.as_deref()).await?
            && existing.id != id
        {
            let what = match &scope {
                Some(p) => format!("project {p}"),
                None => "the org-wide scope".to_string(),
            };
            return Err(anyhow!(
                "{what} already has a root ({}: {}); a store holds at most one root per project. \
                 Remove role:root from one of them first.",
                existing.id,
                existing.title
            ));
        }
        Ok(())
    }

    /// Loads tags for many entries in one query per `TAG_BATCH` ids rather
    /// than one query per entry: `list_memories` with the default limit
    /// used to issue 201 statements, and `find_by_tag_expr`/export one per
    /// row in the table.
    async fn attach_tags(&self, mut entries: Vec<MemoryEntry>) -> Result<Vec<MemoryEntry>> {
        const TAG_BATCH: usize = 500;
        if entries.is_empty() {
            return Ok(entries);
        }
        let mut by_id: std::collections::HashMap<String, Vec<String>> =
            std::collections::HashMap::new();
        for chunk in entries.chunks(TAG_BATCH) {
            let placeholders = (1..=chunk.len())
                .map(|i| format!("?{i}"))
                .collect::<Vec<_>>()
                .join(", ");
            let sql = format!(
                "SELECT memory_id, tag FROM memory_tags WHERE memory_id IN ({placeholders}) \
                 ORDER BY memory_id, tag"
            );
            let params: Vec<libsql::Value> = chunk
                .iter()
                .map(|e| libsql::Value::Text(e.id.clone()))
                .collect();
            let mut rows = self.conn.query(&sql, params).await?;
            while let Some(row) = rows.next().await? {
                let id: String = row.get(0)?;
                let tag: String = row.get(1)?;
                by_id.entry(id).or_default().push(tag);
            }
        }
        for e in &mut entries {
            if let Some(tags) = by_id.remove(&e.id) {
                e.tags = tags;
            }
        }
        Ok(entries)
    }

    pub async fn search(&self, query: &str, limit: i64) -> Result<Vec<MemoryEntry>> {
        let quoted = fts_quote(query);
        if quoted.is_empty() {
            return Ok(Vec::new());
        }
        let mut rows = self
            .conn
            .query(
                "SELECT m.id, m.title, m.content, m.created_at, m.updated_at, m.token_count, m.layer, m.memory_type
                 FROM memories m
                 JOIN memories_fts f ON m.rowid = f.rowid
                 WHERE memories_fts MATCH ?1
                 ORDER BY rank
                 LIMIT ?2",
                params![quoted, limit],
            )
            .await?;
        let mut results = Vec::new();
        while let Some(row) = rows.next().await? {
            results.push(self.row_to_entry(&row)?);
        }
        self.attach_tags(results).await
    }

    pub async fn update(
        &self,
        id: &str,
        title: &str,
        content: &str,
        tags: &[String],
    ) -> Result<bool> {
        let _w = self.write().await;
        // Placed inside the transaction: see `store`.
        let tx = self.begin().await?;
        let out = async {
            let Some(current) = self.recall_by_id(id).await? else {
                return Ok(false);
            };
            validate_tag_format(tags)?;
            let tags = self.tags_to_store(id, &current.tags, tags).await;
            let tags = &self
                .place_in_space(id, &current.layer, Some(&current.tags), tags)
                .await?;
            validate_tags_against_registry(self, tags).await?;
            self.check_root_unique(id, tags).await?;
            self.check_content_size(title, content).await?;
            let now = chrono_now();
            let token_count = crate::budget::count_entry_tokens(title, content) as i64;
            let hive_hash = compute_hive_content_hash(
                title,
                content,
                tags,
                &current.layer,
                &current.memory_type,
            );
            rewrite_memory_tx(&tx, id, title, content, tags, now, token_count, &hive_hash).await
        }
        .await;
        finish_tx(tx, out).await
    }

    /// Merges `tags` into the memory's existing tag set. Returns `false` if
    /// the memory doesn't exist. Runs the same format/cardinality validation
    /// as `store`/`update`, checked against the *merged* set.
    pub async fn add_tags(&self, id: &str, tags: &[String]) -> Result<bool> {
        self.edit_tags(id, |stored| {
            let wanted = [stored, tags].concat();
            validate_tag_format(&wanted)?;
            Ok(wanted)
        })
        .await
    }

    /// Drops `tags` from the memory's existing tag set, leaving the rest
    /// untouched. Returns `false` if the memory doesn't exist.
    pub async fn remove_tags(&self, id: &str, tags: &[String]) -> Result<bool> {
        let removed = normalize_tags(tags);
        self.edit_tags(id, |stored| {
            let mut wanted = stored.to_vec();
            wanted.retain(|t| !removed.contains(&normalize_tag(t)));
            Ok(wanted)
        })
        .await
    }

    /// Replaces `id`'s tags with what `edit` makes of the stored ones. Reads
    /// and writes in one transaction, so that parallel edits keep each other.
    async fn edit_tags(
        &self,
        id: &str,
        edit: impl FnOnce(&[String]) -> Result<Vec<String>>,
    ) -> Result<bool> {
        let _w = self.write().await;
        let tx = self.begin().await?;
        let Some(current) = self.recall_by_id(id).await? else {
            return Ok(false);
        };
        let wanted = self
            .tags_to_store(id, &current.tags, &edit(&current.tags)?)
            .await;
        // Before the space tag Mynd itself may add, which is no edit.
        let adds = wanted.iter().any(|t| !current.tags.contains(t));
        let wanted = self
            .place_in_space(id, &current.layer, Some(&current.tags), wanted)
            .await?;
        // A removal must work on a memory whose other tags break a newer rule.
        if adds {
            validate_tags_against_registry(self, &wanted).await?;
        }
        // Dropping project:* moves a root's claim to the org-wide scope.
        self.check_root_unique(id, &wanted).await?;
        let hive_hash = compute_hive_content_hash(
            &current.title,
            &current.content,
            &wanted,
            &current.layer,
            &current.memory_type,
        );
        let write = TagWrite {
            id: id.to_string(),
            tags: wanted,
            now: chrono_now(),
            hive_hash,
        };
        write_tags_tx(&tx, &[write]).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// The space of `project`, from its space-layer memories other than
    /// `except_id`; those without a space tag are in the default space. `None`
    /// when it has none. If sync left the project in two spaces, the one with
    /// the most memories wins.
    pub async fn project_space(
        &self,
        project: &str,
        except_id: Option<&str>,
    ) -> Result<Option<String>> {
        let mut rows = self
            .conn
            .query(
                &format!(
                    "SELECT {SPACE_OF_M} AS space
                     FROM memories m JOIN memory_tags t ON t.memory_id = m.id AND t.tag = ?1
                     WHERE m.layer = 'workspace' AND m.id != ?2
                     GROUP BY space ORDER BY COUNT(*) DESC, space LIMIT 1"
                ),
                params![
                    normalize_tag(&format!("project:{project}")),
                    except_id.unwrap_or_default()
                ],
            )
            .await?;
        match rows.next().await? {
            Some(row) => Ok(Some(row.get(0)?)),
            None => Ok(None),
        }
    }

    /// Whether a memory of `project` is in another space than `space`.
    pub async fn is_outside_space(&self, project: &str, space: &str) -> Result<bool> {
        let tag = normalize_tag(&format!("project:{project}"));
        let mut rows = self
            .conn
            .query(&outside_space_sql(), params![tag, space])
            .await?;
        Ok(rows.next().await?.is_some())
    }

    /// Moves every memory of `project` to `space`, all or none. Returns the ids
    /// that were somewhere else.
    pub async fn retag_project_space(&self, project: &str, space: &str) -> Result<Vec<String>> {
        let _w = self.write().await;
        let tag = normalize_tag(&format!("project:{project}"));
        let tx = self.begin().await?;
        let moved = self
            .move_to_space_tx(&tx, &outside_space_sql(), params![tag, space], space)
            .await;
        finish_tx(tx, moved).await
    }

    /// Moves every memory in the space `from` to `to`, all or none. Fails with
    /// [`SpaceExists`] when `to` already has memories: two spaces never merge.
    pub async fn rename_space(&self, from: &str, to: &str) -> Result<Vec<String>> {
        let _w = self.write().await;
        let sql = format!(
            "SELECT m.id FROM memories m
             WHERE m.layer = 'workspace' AND {SPACE_OF_M} = ?1 ORDER BY m.id"
        );
        let tx = self.begin().await?;
        let moved = async {
            let mut taken = tx.query(&sql, params![to]).await?;
            if taken.next().await?.is_some() {
                return Err(SpaceExists.into());
            }
            drop(taken);
            self.move_to_space_tx(&tx, &sql, params![from], to).await
        }
        .await;
        finish_tx(tx, moved).await
    }

    /// Puts the memories whose ids `sql` selects in `space`, on `tx`.
    async fn move_to_space_tx(
        &self,
        tx: &libsql::Transaction,
        sql: &str,
        params: impl libsql::params::IntoParams,
        space: &str,
    ) -> Result<Vec<String>> {
        let mut rows = tx.query(sql, params).await?;
        let mut ids: Vec<String> = Vec::new();
        while let Some(row) = rows.next().await? {
            ids.push(row.get(0)?);
        }
        for batch in ids.chunks(100) {
            let mut rows = tx
                .query(
                    "SELECT id, title, content, created_at, updated_at, token_count, layer, memory_type
                     FROM memories WHERE id IN (SELECT value FROM json_each(?1))",
                    params![json!(batch).to_string()],
                )
                .await?;
            let mut entries = Vec::new();
            while let Some(row) = rows.next().await? {
                entries.push(self.row_to_entry(&row)?);
            }
            let mut writes = Vec::new();
            for m in self.attach_tags(entries).await? {
                let mut tags = m.tags;
                crate::space::set_space_tag(&mut tags, Some(space));
                tags.sort_unstable();
                let hive_hash = compute_hive_content_hash(
                    &m.title,
                    &m.content,
                    &tags,
                    &m.layer,
                    &m.memory_type,
                );
                writes.push(TagWrite {
                    id: m.id,
                    tags,
                    // Always newer than the copy peers have, or hive would skip it.
                    now: chrono_now().max(m.updated_at + 1),
                    hive_hash,
                });
            }
            write_tags_tx(tx, &writes).await?;
        }
        Ok(ids)
    }

    /// Every space that has memories, by name, with its projects.
    pub async fn list_spaces(&self) -> Result<Vec<SpaceSummary>> {
        let mut rows = self
            .conn
            .query(
                &format!(
                    "SELECT {SPACE_OF_M} AS space, substr(t.tag, 9) AS project, COUNT(*)
                     FROM memories m
                     LEFT JOIN memory_tags t ON t.memory_id = m.id AND t.tag LIKE 'project:%'
                     WHERE m.layer = 'workspace'
                     GROUP BY space, project ORDER BY space, project"
                ),
                (),
            )
            .await?;
        let mut out: Vec<SpaceSummary> = Vec::new();
        while let Some(row) = rows.next().await? {
            let name: String = row.get(0)?;
            if out.last().is_none_or(|s| s.name != name) {
                out.push(SpaceSummary {
                    name,
                    projects: Vec::new(),
                    memory_count: 0,
                });
            }
            let space = out.last_mut().expect("just pushed");
            space.projects.extend(row.get::<Option<String>>(1)?);
            space.memory_count += row.get::<i64>(2)?;
        }
        Ok(out)
    }

    /// `tags` with the `space:` tag the memory must have, so that a project is
    /// never split: the space its project's other memories are in, else the
    /// one `tags` names, else the one it has now (`stored`). Only space-layer
    /// memories have a space. Local writes only: sync and import keep tags as sent.
    pub(crate) async fn place_in_space(
        &self,
        id: &str,
        layer: &str,
        stored: Option<&[String]>,
        mut tags: Vec<String>,
    ) -> Result<Vec<String>> {
        use crate::space::{count_space_tags, normalize, set_space_tag, space_tag};
        if layer.parse::<crate::model::Layer>()? != crate::model::Layer::Space {
            set_space_tag(&mut tags, None);
            return Ok(tags);
        }
        let project = tags
            .iter()
            .find_map(|t| t.strip_prefix("project:").map(str::to_string));
        let home = match project {
            Some(p) => self.project_space(&p, Some(id)).await?,
            None => None,
        };
        let now_in = stored.and_then(space_tag);
        let space = match (home, space_tag(&tags)) {
            (Some(home), _) => Some(home),
            // Two at once: the tag rules reject them.
            _ if count_space_tags(&tags) > 1 => return Ok(tags),
            (None, Some(named)) if Some(named) != now_in => Some(normalize(named)?),
            (None, _) => now_in.map(str::to_string),
        };
        set_space_tag(&mut tags, space.as_deref());
        tags.sort_unstable();
        Ok(tags)
    }

    /// `wanted` as an edit of a memory with the `stored` tags saves it: new
    /// tags normalized, and stored ones too unless that breaks a rule. An edit
    /// of something else must not fail on, or change, what such a memory claims.
    pub(crate) async fn tags_to_store(
        &self,
        id: &str,
        stored: &[String],
        wanted: &[String],
    ) -> Vec<String> {
        let mut kept: Vec<String> = wanted
            .iter()
            .map(|t| match t.to_lowercase() {
                t if stored.contains(&t) => t,
                t => normalize_tag(&t),
            })
            .collect();
        kept.sort_unstable();
        kept.dedup();
        let clean = normalize_tags(&kept);
        // A rule the tags break anyway, say on a since restricted namespace, is no reason.
        let breaks_rule =
            self.check_tags(&clean).await.is_err() && self.check_tags(&kept).await.is_ok();
        if !breaks_rule && self.check_root_unique(id, &clean).await.is_ok() {
            clean
        } else {
            kept
        }
    }

    /// Normalizes tags that an older version, a peer or an import stored with
    /// spaces. Memories where that would break a tag rule or add a second root
    /// stay as they are and are logged.
    pub async fn trim_stored_tags(&self) -> Result<()> {
        // Oldest first: of two spaced roots of one project, `find_root` picks that one too.
        let mut rows = self
            .conn
            .query(
                "SELECT m.id, t.tag FROM memory_tags t JOIN memories m ON m.id = t.memory_id \
                 ORDER BY m.created_at, m.id",
                (),
            )
            .await?;
        let mut ids: Vec<String> = Vec::new();
        while let Some(row) = rows.next().await? {
            let (id, tag): (String, String) = (row.get(0)?, row.get(1)?);
            if normalize_tag(&tag) != tag && ids.last() != Some(&id) {
                ids.push(id);
            }
        }
        let mut left = Vec::new();
        for id in ids {
            let _w = self.write().await;
            let tx = self.begin().await?;
            let stored = self.fetch_tags(&id).await?;
            let tags = self.tags_to_store(&id, &stored, &stored).await;
            if tags == stored {
                left.push(id);
                continue;
            }
            set_tags_tx(&tx, &id, &tags).await?;
            // One second newer, so peers take this copy. The next manifest fills in the hash.
            tx.execute(
                "UPDATE memories SET updated_at = updated_at + 1, hive_content_hash = NULL WHERE id = ?1",
                params![id.as_str()],
            )
            .await?;
            tx.commit().await?;
        }
        if !left.is_empty() {
            tracing::warn!(
                "tags with spaces kept, because trimming them would break a tag rule or add a second root: {}",
                left.join(", ")
            );
        }
        Ok(())
    }

    /// Computes `DeleteImpact` for `id` without deleting anything. Links,
    /// including children, are read from content with the same parser as
    /// `memory_tree`, not from edges: edges are only created for targets
    /// that already exist, so a hive pull that applies the parent first
    /// leaves them missing.
    pub async fn delete_impact(&self, id: &str) -> Result<DeleteImpact> {
        let mut impact = DeleteImpact::default();
        let Some(me) = self.recall_by_id(id).await? else {
            return Ok(impact);
        };
        // One scan with the real link parser, the same source of truth as
        // `memory_tree`; children some other memory also points to keep a home.
        let mut homed = std::collections::HashSet::new();
        let mut rows = self
            .conn
            .query(
                "SELECT id, title, content FROM memories WHERE id != ?1 AND instr(content, 'mem_') > 0 \
                 ORDER BY title, id",
                params![id],
            )
            .await?;
        while let Some(row) = rows.next().await? {
            let other: String = row.get(0)?;
            let content: String = row.get(2)?;
            let links = parse_relationship_links(&other, &content);
            if links.iter().any(|(_, _, target)| target == id) {
                impact.dangling_in.push(RelatedMemory {
                    id: other,
                    title: row.get(1)?,
                    link_text: None,
                });
            }
            homed.extend(
                links
                    .into_iter()
                    .filter(|(_, kind, _)| kind == "child")
                    .map(|(_, _, target)| target),
            );
        }
        for (link_text, kind, child) in parse_relationship_links(id, &me.content) {
            if kind != "child" || homed.contains(&child) {
                continue;
            }
            if let Some(c) = self.recall_by_id(&child).await? {
                impact.orphaned_children.push(RelatedMemory {
                    id: child,
                    title: c.title,
                    link_text: Some(link_text),
                });
            }
        }
        impact
            .orphaned_children
            .sort_by(|a, b| (&a.title, &a.id).cmp(&(&b.title, &b.id)));
        Ok(impact)
    }

    /// The index tree for `project` in this store: a cycle-safe walk of
    /// content `child:` links from the project root, plus every
    /// `project:<name>` memory the walk did not reach. Homes and pointers
    /// are parsed from content (the source of truth for links), counting
    /// only targets that exist in this store.
    // ponytail: loads every memory once; fine for a personal store, move the
    // walk into a recursive CTE if stores grow past a few thousand memories.
    pub async fn memory_tree(&self, project: &str) -> Result<MemoryTree> {
        use std::collections::{HashMap, HashSet, VecDeque};

        let project_tag = normalize_tag(&format!("project:{project}"));
        let root_id = self.find_root(Some(project)).await?.map(|r| r.id);
        let all = self.list_memories(100_000, 0).await?;
        let by_id: HashMap<&str, &MemoryEntry> = all.iter().map(|m| (m.id.as_str(), m)).collect();

        let mut pointers: HashMap<&str, Vec<TreePointer>> = HashMap::new();
        let mut homes: HashMap<String, Vec<String>> = HashMap::new();
        let mut broken: HashMap<&str, Vec<String>> = HashMap::new();
        let mut parent_links: HashMap<&str, Vec<String>> = HashMap::new();
        let mut cross_refs: HashMap<&str, Vec<TreePointer>> = HashMap::new();
        let mut broken_cross: HashMap<&str, Vec<String>> = HashMap::new();
        for m in &all {
            for (text, kind, target) in parse_relationship_links(&m.id, &m.content) {
                match kind.as_str() {
                    "child" if by_id.contains_key(target.as_str()) => {
                        homes.entry(target.clone()).or_default().push(m.id.clone());
                        pointers
                            .entry(m.id.as_str())
                            .or_default()
                            .push(TreePointer {
                                target_id: target,
                                text,
                            });
                    }
                    "child" => broken.entry(m.id.as_str()).or_default().push(target),
                    "parent" => parent_links.entry(m.id.as_str()).or_default().push(target),
                    _ if by_id.contains_key(target.as_str()) => cross_refs
                        .entry(m.id.as_str())
                        .or_default()
                        .push(TreePointer {
                            target_id: target,
                            text,
                        }),
                    _ => broken_cross.entry(m.id.as_str()).or_default().push(target),
                }
            }
        }
        for h in homes.values_mut() {
            h.sort();
        }

        let mut order: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        if let Some(root) = &root_id {
            let mut queue = VecDeque::from([root.clone()]);
            seen.insert(root.clone());
            while let Some(id) = queue.pop_front() {
                for p in pointers.get(id.as_str()).into_iter().flatten() {
                    if seen.insert(p.target_id.clone()) {
                        queue.push_back(p.target_id.clone());
                    }
                }
                order.push(id);
            }
        }
        let reachable_count = order.len();
        let mut unreached: Vec<&MemoryEntry> = all
            .iter()
            .filter(|m| !seen.contains(&m.id) && m.tags.contains(&project_tag))
            .collect();
        unreached.sort_by(|a, b| a.title.cmp(&b.title).then_with(|| a.id.cmp(&b.id)));
        order.extend(unreached.into_iter().map(|m| m.id.clone()));

        let nodes = order
            .iter()
            .enumerate()
            .filter_map(|(i, id)| {
                let m = by_id.get(id.as_str())?;
                Some(TreeNode {
                    id: m.id.clone(),
                    title: m.title.clone(),
                    role: m
                        .tags
                        .iter()
                        .find_map(|t| t.strip_prefix("role:").map(str::to_string)),
                    tokens: m.token_count.unwrap_or_else(|| {
                        crate::budget::count_entry_tokens(&m.title, &m.content) as i64
                    }),
                    homes: homes.get(id).cloned().unwrap_or_default(),
                    pointers: pointers.get(id.as_str()).cloned().unwrap_or_default(),
                    reachable: i < reachable_count,
                    updated_at: m.updated_at,
                    tags: m.tags.clone(),
                    broken_pointers: broken.get(id.as_str()).cloned().unwrap_or_default(),
                    parent_links: parent_links.get(id.as_str()).cloned().unwrap_or_default(),
                    cross_refs: cross_refs.get(id.as_str()).cloned().unwrap_or_default(),
                    broken_cross_refs: broken_cross.get(id.as_str()).cloned().unwrap_or_default(),
                })
            })
            .collect();
        Ok(MemoryTree { root_id, nodes })
    }

    pub async fn delete(&self, id: &str) -> Result<bool> {
        let now = chrono_now();
        let _w = self.write().await;
        let tx = self.begin().await?;
        let changed = tx
            .execute("DELETE FROM memories WHERE id = ?1", params![id])
            .await?;
        if changed > 0 {
            tx.execute(
                "INSERT INTO hive_tombstones (memory_id, deleted_at) VALUES (?1, ?2)
                 ON CONFLICT(memory_id) DO UPDATE SET deleted_at = excluded.deleted_at",
                params![id, now],
            )
            .await?;
        }
        tx.commit().await?;
        Ok(changed > 0)
    }

    pub async fn resolve_recall(&self, query: &str) -> Result<Vec<MemoryEntry>> {
        // Try exact title match first
        if let Some(entry) = self.recall_by_title(query).await? {
            return Ok(vec![entry]);
        }
        // Fall back to FTS search
        let results = self.search(query, 5).await?;
        Ok(results)
    }

    /// Deletes every memory (FK cascade takes edges/feedback/conflicts with
    /// it) plus the two tables the cascade doesn't reach: `sync_journal`
    /// (stale entries here would surface as phantom conflicts against a
    /// remote that still has the "deleted" content) and
    /// `session_start_log` (would otherwise keep every wiped memory's
    /// title/content in analytics forever).
    pub async fn delete_all(&self) -> Result<i64> {
        let now = chrono_now();
        let _w = self.write().await;
        let tx = self.begin().await?;
        tx.execute(
            "INSERT OR REPLACE INTO hive_tombstones (memory_id, deleted_at) SELECT id, ? FROM memories",
            params![now],
        )
        .await?;
        let changed = tx.execute("DELETE FROM memories", ()).await?;
        tx.execute("DELETE FROM sync_journal", ()).await?;
        tx.execute("DELETE FROM session_start_log", ()).await?;
        // Proposals hold copies of memory content.
        tx.execute("DELETE FROM audit_proposals", ()).await?;
        tx.commit().await?;
        Ok(changed as i64)
    }

    pub async fn count(&self) -> Result<i64> {
        let mut rows = self.conn.query("SELECT COUNT(*) FROM memories", ()).await?;
        let row = rows.next().await?.ok_or_else(|| anyhow!("no count row"))?;
        Ok(row.get(0)?)
    }

    pub async fn log_session_start(
        &self,
        project_path: &str,
        result: &crate::session::SessionStartResult,
    ) -> Result<()> {
        let id = format!("ssl_{}", uuid::Uuid::new_v4().simple());
        let now = chrono_now();
        let loaded_json = json!(
            result
                .loaded
                .iter()
                .map(|l| json!({
                    "id": l.entry.id,
                    "title": l.entry.title,
                    "tags": l.entry.tags,
                    "layer": l.entry.layer,
                    "tokens": l.tokens,
                }))
                .collect::<Vec<_>>()
        )
        .to_string();
        let skipped_json = json!(
            result
                .skipped
                .iter()
                .map(|s| json!({ "query": s.query, "reason": s.reason.as_str() }))
                .collect::<Vec<_>>()
        )
        .to_string();
        // Match `SessionStartResult::truncated()` semantics so the analytics
        // page reports the same truncation status the MCP tool already
        // returned for this identical session-start run.
        let truncated = result.truncated();

        let _w = self.write().await;
        self.conn
            .execute(
                "INSERT INTO session_start_log
                    (id, project_name, project_path, created_at, max_tokens, used_tokens,
                     memories_recalled, truncated, loaded_json, skipped_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    id,
                    result.project.clone(),
                    project_path,
                    now,
                    result.max_tokens as i64,
                    result.used_tokens as i64,
                    result.memories_recalled as i64,
                    truncated as i64,
                    loaded_json,
                    skipped_json,
                ],
            )
            .await?;
        Ok(())
    }

    pub async fn list_session_logs(&self, limit: i64) -> Result<Vec<SessionStartLogRow>> {
        let mut rows = self
            .conn
            .query(
                "SELECT id, project_name, project_path, created_at, max_tokens, used_tokens,
                        memories_recalled, truncated, loaded_json, skipped_json
                 FROM session_start_log ORDER BY created_at DESC LIMIT ?1",
                params![limit],
            )
            .await?;
        let mut results = Vec::new();
        while let Some(row) = rows.next().await? {
            let loaded_json: String = row.get(8)?;
            let skipped_json: String = row.get(9)?;
            results.push(SessionStartLogRow {
                id: row.get(0)?,
                project_name: row.get(1)?,
                project_path: row.get(2)?,
                created_at: row.get(3)?,
                max_tokens: row.get(4)?,
                used_tokens: row.get(5)?,
                memories_recalled: row.get(6)?,
                truncated: row.get::<i64>(7)? != 0,
                loaded: serde_json::from_str(&loaded_json)?,
                skipped: serde_json::from_str(&skipped_json)?,
            });
        }
        Ok(results)
    }

    pub async fn list_memories(&self, limit: i64, offset: i64) -> Result<Vec<MemoryEntry>> {
        let mut rows = self
            .conn
            .query(
                "SELECT id, title, content, created_at, updated_at, token_count, layer, memory_type
                 FROM memories ORDER BY updated_at DESC LIMIT ?1 OFFSET ?2",
                params![limit, offset],
            )
            .await?;
        let mut results = Vec::new();
        while let Some(row) = rows.next().await? {
            results.push(self.row_to_entry(&row)?);
        }
        self.attach_tags(results).await
    }

    /// Evaluates a tag boolean expression against every stored memory. Loads
    /// the whole table (tags batched via `attach_tags`) and filters in Rust;
    /// pushing the expression into SQL is the next step if tables grow past
    /// what a single scan handles comfortably.
    pub async fn find_by_tag_expr(
        &self,
        expr: &crate::tag_query::TagExpr,
    ) -> Result<Vec<MemoryEntry>> {
        let all = self.list_memories(100_000, 0).await?;
        Ok(all.into_iter().filter(|e| expr.eval(&e.tags)).collect())
    }

    pub async fn list_edges(&self, memory_id: Option<&str>) -> Result<Vec<EdgeEntry>> {
        let mut rows = if let Some(mid) = memory_id {
            self.conn
                .query(
                    "SELECT id, source_id, target_id, relationship, status, created_at, link_text, reason
                     FROM edges WHERE source_id = ?1 OR target_id = ?1 ORDER BY created_at DESC",
                    params![mid],
                )
                .await?
        } else {
            self.conn
                .query(
                    "SELECT id, source_id, target_id, relationship, status, created_at, link_text, reason
                     FROM edges ORDER BY created_at DESC",
                    (),
                )
                .await?
        };
        let mut results = Vec::new();
        while let Some(row) = rows.next().await? {
            results.push(EdgeEntry {
                id: row.get(0)?,
                source_id: row.get(1)?,
                target_id: row.get(2)?,
                relationship: row.get(3)?,
                status: row.get(4)?,
                created_at: row.get(5)?,
                link_text: row.get(6)?,
                reason: row.get(7)?,
            });
        }
        Ok(results)
    }

    pub async fn get_edges_grouped(&self, memory_id: &str) -> Result<GroupedEdges> {
        async fn fetch(
            conn: &Connection,
            sql: &str,
            memory_id: &str,
        ) -> Result<Vec<RelatedMemory>> {
            let mut rows = conn.query(sql, params![memory_id]).await?;
            let mut out = Vec::new();
            while let Some(row) = rows.next().await? {
                out.push(RelatedMemory {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    link_text: row.get(2)?,
                });
            }
            Ok(out)
        }

        let parents = fetch(
            &self.conn,
            "SELECT id, title, MIN(link_text) AS link_text FROM ( \
                SELECT m.id, m.title, e.link_text FROM edges e JOIN memories m ON m.id = e.target_id \
                 WHERE e.source_id = ?1 AND e.relationship = 'parent' \
                 UNION ALL \
                SELECT m.id, m.title, e.link_text FROM edges e JOIN memories m ON m.id = e.source_id \
                 WHERE e.target_id = ?1 AND e.relationship = 'child' \
             ) GROUP BY id, title",
            memory_id,
        )
        .await?;

        let children = fetch(
            &self.conn,
            "SELECT id, title, MIN(link_text) AS link_text FROM ( \
                SELECT m.id, m.title, e.link_text FROM edges e JOIN memories m ON m.id = e.target_id \
                 WHERE e.source_id = ?1 AND e.relationship = 'child' \
                 UNION ALL \
                SELECT m.id, m.title, e.link_text FROM edges e JOIN memories m ON m.id = e.source_id \
                 WHERE e.target_id = ?1 AND e.relationship = 'parent' \
             ) GROUP BY id, title",
            memory_id,
        )
        .await?;

        let siblings = fetch(
            &self.conn,
            "SELECT id, title, MIN(link_text) AS link_text FROM ( \
                SELECT m.id, m.title, e.link_text FROM edges e JOIN memories m ON m.id = e.target_id \
                 WHERE e.source_id = ?1 AND e.relationship = 'sibling' \
                 UNION ALL \
                SELECT m.id, m.title, e.link_text FROM edges e JOIN memories m ON m.id = e.source_id \
                 WHERE e.target_id = ?1 AND e.relationship = 'sibling' \
             ) GROUP BY id, title",
            memory_id,
        )
        .await?;

        Ok(GroupedEdges {
            parents,
            children,
            siblings,
        })
    }

    pub async fn create_edge(
        &self,
        source_id: &str,
        target_id: &str,
        relationship: &str,
    ) -> Result<crate::model::EdgeCreate> {
        self.create_edge_with_status(source_id, target_id, relationship, "active", None, None)
            .await
    }

    /// Like `create_edge`, but lets the caller set `status`/`link_text`
    /// directly instead of always defaulting to a freshly-accepted edge —
    /// used by import so a restored backup preserves pending/rejected edges
    /// and mention anchor text instead of silently promoting everything to
    /// 'active' and dropping link_text.
    pub async fn create_edge_with_status(
        &self,
        source_id: &str,
        target_id: &str,
        relationship: &str,
        status: &str,
        link_text: Option<&str>,
        reason: Option<&str>,
    ) -> Result<crate::model::EdgeCreate> {
        use crate::model::EdgeCreate;
        if !VALID_RELATIONSHIPS.contains(&relationship) || source_id == target_id {
            return Ok(EdgeCreate::InvalidRelationship);
        }
        let _w = self.write().await;
        let endpoints: i64 = {
            let mut rows = self
                .conn
                .query(
                    "SELECT COUNT(*) FROM memories WHERE id IN (?1, ?2)",
                    params![source_id, target_id],
                )
                .await?;
            rows.next().await?.unwrap().get(0)?
        };
        if endpoints != 2 {
            return Ok(EdgeCreate::MissingEndpoint);
        }
        let dup: i64 = {
            let mut rows = self
                .conn
                .query(
                    "SELECT COUNT(*) FROM edges WHERE relationship = ?3
                     AND ((source_id = ?1 AND target_id = ?2) OR (source_id = ?2 AND target_id = ?1))",
                    params![source_id, target_id, relationship],
                )
                .await?;
            rows.next().await?.unwrap().get(0)?
        };
        if dup > 0 {
            return Ok(EdgeCreate::Duplicate);
        }
        let id = format!("edge_{}", uuid::Uuid::new_v4().simple());
        self.conn
            .execute(
                "INSERT INTO edges (id, source_id, target_id, relationship, status, created_at, link_text, reason)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    id.as_str(),
                    source_id,
                    target_id,
                    relationship,
                    status,
                    chrono_now(),
                    link_text,
                    reason
                ],
            )
            .await?;
        Ok(EdgeCreate::Created(id))
    }

    /// Import's edge write: creates the edge with the backup's status, or,
    /// when importing a memory already made it from a content link (as
    /// 'active'), puts the backup's status and reason on it. Returns whether
    /// the first attempt created a new edge.
    pub async fn import_edge(
        &self,
        source_id: &str,
        target_id: &str,
        relationship: &str,
        status: &str,
        link_text: Option<&str>,
        reason: Option<&str>,
    ) -> Result<bool> {
        use crate::model::EdgeCreate;
        match self
            .create_edge_with_status(
                source_id,
                target_id,
                relationship,
                status,
                link_text,
                reason,
            )
            .await?
        {
            EdgeCreate::Created(_) => Ok(true),
            // The duplicate check also matches the reverse direction, which
            // has no row to update, so this upserts the backup's own edge.
            EdgeCreate::Duplicate => {
                let _w = self.write().await;
                self.conn
                    .execute(
                        "INSERT INTO edges (id, source_id, target_id, relationship, status, created_at, link_text, reason)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                         ON CONFLICT(source_id, target_id, relationship)
                         DO UPDATE SET status = excluded.status, reason = excluded.reason",
                        params![
                            format!("edge_{}", uuid::Uuid::new_v4().simple()),
                            source_id,
                            target_id,
                            relationship,
                            status,
                            chrono_now(),
                            link_text,
                            reason
                        ],
                    )
                    .await?;
                Ok(false)
            }
            EdgeCreate::MissingEndpoint | EdgeCreate::InvalidRelationship => Ok(false),
        }
    }

    pub async fn set_edge_status(&self, id: &str, status: &str) -> Result<bool> {
        let _w = self.write().await;
        let changed = self
            .conn
            .execute(
                "UPDATE edges SET status = ?1 WHERE id = ?2",
                params![status, id],
            )
            .await?;
        Ok(changed > 0)
    }

    pub async fn get_edge(&self, id: &str) -> Result<Option<EdgeEntry>> {
        let mut rows = self
            .conn
            .query(
                "SELECT id, source_id, target_id, relationship, status, created_at, link_text, reason
                 FROM edges WHERE id = ?1",
                params![id],
            )
            .await?;
        match rows.next().await? {
            None => Ok(None),
            Some(row) => Ok(Some(EdgeEntry {
                id: row.get(0)?,
                source_id: row.get(1)?,
                target_id: row.get(2)?,
                relationship: row.get(3)?,
                status: row.get(4)?,
                created_at: row.get(5)?,
                link_text: row.get(6)?,
                reason: row.get(7)?,
            })),
        }
    }

    /// Patch a subset of edge fields. `None` leaves a field unchanged.
    /// Returns false when no edge has this id.
    pub async fn update_edge(
        &self,
        id: &str,
        relationship: Option<&str>,
        reason: Option<&str>,
        link_text: Option<&str>,
    ) -> Result<bool> {
        if let Some(r) = relationship
            && !VALID_RELATIONSHIPS.contains(&r)
        {
            anyhow::bail!(
                "invalid relationship; valid: {}",
                VALID_RELATIONSHIPS.join(", ")
            );
        }
        let _w = self.write().await;
        let changed = self
            .conn
            .execute(
                "UPDATE edges SET
                     relationship = COALESCE(?1, relationship),
                     reason = COALESCE(?2, reason),
                     link_text = COALESCE(?3, link_text)
                 WHERE id = ?4",
                params![relationship, reason, link_text, id],
            )
            .await?;
        Ok(changed > 0)
    }

    /// Creates a feedback row, or `None` if `memory_id` does not exist.
    /// Checked explicitly rather than left to the `feedback.memory_id`
    /// foreign key: an FK violation surfaces to callers as an opaque 500,
    /// where "no such memory" is a 404/422-shaped, entirely ordinary case
    /// (a stale dashboard tab, a typo'd id from the CLI).
    pub async fn create_feedback(
        &self,
        memory_id: &str,
        signal: &str,
        note: Option<&str>,
    ) -> Result<Option<FeedbackEntry>> {
        if self.recall_by_id(memory_id).await?.is_none() {
            return Ok(None);
        }
        let id = format!("fb_{}", uuid::Uuid::new_v4().simple());
        let now = chrono_now();
        let _w = self.write().await;
        self.conn
            .execute(
                "INSERT INTO feedback (id, memory_id, signal, note, status, created_at)
                 VALUES (?1, ?2, ?3, ?4, 'pending', ?5)",
                params![id.as_str(), memory_id, signal, note, now],
            )
            .await?;
        Ok(Some(FeedbackEntry {
            id,
            memory_id: memory_id.to_string(),
            signal: signal.to_string(),
            note: note.map(|s| s.to_string()),
            status: "pending".to_string(),
            created_at: now,
        }))
    }

    pub async fn list_feedback(
        &self,
        memory_id: Option<&str>,
        status: Option<&str>,
    ) -> Result<Vec<FeedbackEntry>> {
        let mut rows = match (memory_id, status) {
            (Some(mid), Some(status)) => {
                self.conn
                    .query(
                        "SELECT id, memory_id, signal, note, status, created_at
                         FROM feedback WHERE memory_id = ?1 AND status = ?2 ORDER BY created_at DESC",
                        params![mid, status],
                    )
                    .await?
            }
            (Some(mid), None) => {
                self.conn
                    .query(
                        "SELECT id, memory_id, signal, note, status, created_at
                         FROM feedback WHERE memory_id = ?1 ORDER BY created_at DESC",
                        params![mid],
                    )
                    .await?
            }
            (None, Some(status)) => {
                self.conn
                    .query(
                        "SELECT id, memory_id, signal, note, status, created_at
                         FROM feedback WHERE status = ?1 ORDER BY created_at DESC",
                        params![status],
                    )
                    .await?
            }
            (None, None) => {
                self.conn
                    .query(
                        "SELECT id, memory_id, signal, note, status, created_at
                         FROM feedback ORDER BY created_at DESC",
                        (),
                    )
                    .await?
            }
        };
        let mut results = Vec::new();
        while let Some(row) = rows.next().await? {
            results.push(FeedbackEntry {
                id: row.get(0)?,
                memory_id: row.get(1)?,
                signal: row.get(2)?,
                note: row.get(3)?,
                status: row.get(4)?,
                created_at: row.get(5)?,
            });
        }
        Ok(results)
    }

    pub async fn set_feedback_status(&self, id: &str, status: &str) -> Result<bool> {
        let _w = self.write().await;
        let changed = self
            .conn
            .execute(
                "UPDATE feedback SET status = ?1 WHERE id = ?2",
                params![status, id],
            )
            .await?;
        Ok(changed > 0)
    }

    pub async fn resolve_conflict(&self, id: &str, resolution: &str) -> Result<bool> {
        let Some(conflict) = self.get_conflict_by_id(id).await? else {
            return Ok(false);
        };
        if conflict.status != "pending" {
            return Ok(false);
        }
        if resolution == "keep_local"
            && let Some(mem) = self.recall_by_id(&conflict.memory_id).await?
        {
            self.update(&mem.id, &mem.title, &conflict.local_content, &mem.tags)
                .await?;
        }
        let _w = self.write().await;
        let changed = self
            .conn
            .execute(
                "UPDATE conflicts SET status = ?1 WHERE id = ?2",
                params![resolution, id],
            )
            .await?;
        if changed > 0
            && let Some(device_id) = &conflict.source_device_id
        {
            self.conn
                .execute(
                    "UPDATE hive_peer_status SET pending_conflict_count = MAX(0, pending_conflict_count - 1) WHERE device_id = ?1",
                    params![device_id.as_str()],
                )
                .await?;
        }
        Ok(changed > 0)
    }

    pub async fn take_journal(&self) -> Result<Vec<JournalRow>> {
        let mut rows = self
            .conn
            .query(
                "SELECT memory_id, content, updated_at FROM sync_journal",
                (),
            )
            .await?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().await? {
            out.push(JournalRow {
                memory_id: row.get(0)?,
                content: row.get(1)?,
                updated_at: row.get(2)?,
            });
        }
        Ok(out)
    }

    pub async fn detect_conflicts(&self, journal: &[JournalRow]) -> Result<usize> {
        let mut found = 0usize;
        for j in journal {
            let current = self.recall_by_id(&j.memory_id).await?;
            if let Some(cur) = current
                && cur.content != j.content
            {
                self.write_conflict(
                    &j.memory_id,
                    &cur.content,
                    &j.content,
                    cur.updated_at,
                    j.updated_at,
                    None,
                )
                .await?;
                found += 1;
            }
            let _w = self.write().await;
            self.conn
                .execute(
                    "DELETE FROM sync_journal WHERE memory_id = ?1",
                    params![j.memory_id.as_str()],
                )
                .await?;
            drop(_w);
        }
        Ok(found)
    }

    pub async fn pending_conflict_count(&self) -> Result<i64> {
        let mut rows = self
            .conn
            .query(
                "SELECT COUNT(*) FROM conflicts WHERE status = 'pending'",
                (),
            )
            .await?;
        Ok(rows.next().await?.unwrap().get(0)?)
    }

    pub async fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        let _w = self.write().await;
        self.conn
            .execute(
                "INSERT INTO _meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .await?;
        Ok(())
    }

    pub async fn get_meta(&self, key: &str) -> Result<Option<String>> {
        let mut rows = self
            .conn
            .query("SELECT value FROM _meta WHERE key = ?1", params![key])
            .await?;
        Ok(match rows.next().await? {
            Some(row) => Some(row.get(0)?),
            None => None,
        })
    }

    /// The `tag_namespaces` registry (colors, values, descriptions): starts
    /// from `default_tag_namespaces()` and overlays whatever's stored, key by
    /// key. Falling back to bare defaults when nothing is stored yet or the
    /// stored value fails to parse. Single source of truth for the API
    /// settings endpoint, tag-cardinality validation, and the
    /// `tag_namespaces_list` MCP tool.
    ///
    /// The overlay (not a wholesale replace) matters: a namespace added to
    /// `default_tag_namespaces()` after a user's first save (e.g. `part`,
    /// added post-1.0) must still show up for anyone whose stored blob
    /// predates it, rather than being permanently shadowed by an old
    /// snapshot. Namespaces the stored blob does mention (customized or
    /// left untouched) still win over the code default.
    pub async fn tag_namespace_registry(&self) -> Value {
        let defaults = default_tag_namespaces();
        let mut registry = match self.get_meta("tag_namespaces").await {
            Ok(Some(s)) => match serde_json::from_str::<Value>(&s) {
                Ok(stored) => merge_tag_namespaces(defaults, stored),
                Err(_) => defaults,
            },
            _ => defaults,
        };
        registry.sort_all_objects(); // the Hive manifest hashes this JSON
        registry
    }

    /// The max-content-tokens guardrail (see `DEFAULT_MAX_CONTENT_TOKENS`),
    /// falling back to the default when nothing is stored yet or the stored
    /// value fails to parse. Single source of truth for the API settings
    /// endpoint and the `memory_store`/`memory_update` size check.
    pub async fn max_content_tokens(&self) -> i64 {
        match self.get_meta("max_content_tokens").await {
            Ok(Some(s)) => s.parse().unwrap_or(DEFAULT_MAX_CONTENT_TOKENS),
            _ => DEFAULT_MAX_CONTENT_TOKENS,
        }
    }

    pub async fn list_conflicts(&self, status: Option<&str>) -> Result<Vec<ConflictEntry>> {
        let mut rows = if let Some(status) = status {
            self.conn
                .query(
                    "SELECT id, memory_id, remote_content, local_content, remote_updated_at, local_updated_at, status, created_at, source_device_id
                     FROM conflicts WHERE status = ?1 ORDER BY created_at DESC",
                    params![status],
                )
                .await?
        } else {
            self.conn
                .query(
                    "SELECT id, memory_id, remote_content, local_content, remote_updated_at, local_updated_at, status, created_at, source_device_id
                     FROM conflicts ORDER BY created_at DESC",
                    (),
                )
                .await?
        };
        let mut results = Vec::new();
        while let Some(row) = rows.next().await? {
            results.push(ConflictEntry {
                id: row.get(0)?,
                memory_id: row.get(1)?,
                remote_content: row.get(2)?,
                local_content: row.get(3)?,
                remote_updated_at: row.get(4)?,
                local_updated_at: row.get(5)?,
                status: row.get(6)?,
                created_at: row.get(7)?,
                source_device_id: row.get(8)?,
            });
        }
        Ok(results)
    }

    pub async fn get_conflict_by_id(&self, id: &str) -> Result<Option<ConflictEntry>> {
        let mut rows = self
            .conn
            .query(
                "SELECT id, memory_id, remote_content, local_content, remote_updated_at, local_updated_at, status, created_at, source_device_id
                 FROM conflicts WHERE id = ?1",
                params![id],
            )
            .await?;
        if let Some(row) = rows.next().await? {
            Ok(Some(ConflictEntry {
                id: row.get(0)?,
                memory_id: row.get(1)?,
                remote_content: row.get(2)?,
                local_content: row.get(3)?,
                remote_updated_at: row.get(4)?,
                local_updated_at: row.get(5)?,
                status: row.get(6)?,
                created_at: row.get(7)?,
                source_device_id: row.get(8)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub async fn write_conflict(
        &self,
        memory_id: &str,
        remote_content: &str,
        local_content: &str,
        remote_updated_at: i64,
        local_updated_at: i64,
        source_device_id: Option<&str>,
    ) -> Result<ConflictEntry> {
        let id = format!("conflict_{}", uuid::Uuid::new_v4().simple());
        let now = chrono_now();
        let _w = self.write().await;
        self.conn
            .execute(
                "INSERT INTO conflicts (id, memory_id, remote_content, local_content, remote_updated_at, local_updated_at, status, created_at, source_device_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', ?7, ?8)",
                params![id.as_str(), memory_id, remote_content, local_content, remote_updated_at, local_updated_at, now, source_device_id],
            )
            .await?;
        if let Some(device_id) = source_device_id {
            self.increment_peer_conflict_count(device_id).await?;
        }
        Ok(ConflictEntry {
            id,
            memory_id: memory_id.to_string(),
            remote_content: remote_content.to_string(),
            local_content: local_content.to_string(),
            remote_updated_at,
            local_updated_at,
            status: "pending".to_string(),
            created_at: now,
            source_device_id: source_device_id.map(String::from),
        })
    }

    /// Upserts `hive_peer_status` if the device has no row yet (e.g. a
    /// conflict from a peer before its first ping), otherwise increments.
    async fn increment_peer_conflict_count(&self, device_id: &str) -> Result<()> {
        self.conn
            .execute(
                "INSERT INTO hive_peer_status (device_id, online, last_synced_at, pending_conflict_count)
                 VALUES (?1, 0, NULL, 1)
                 ON CONFLICT(device_id) DO UPDATE SET
                   pending_conflict_count = pending_conflict_count + 1",
                params![device_id],
            )
            .await?;
        Ok(())
    }

    async fn fetch_tags(&self, memory_id: &str) -> Result<Vec<String>> {
        let mut rows = self
            .conn
            .query(
                "SELECT tag FROM memory_tags WHERE memory_id = ?1 ORDER BY tag",
                params![memory_id],
            )
            .await?;
        let mut tags = Vec::new();
        while let Some(row) = rows.next().await? {
            tags.push(row.get(0)?);
        }
        Ok(tags)
    }

    /// SQLite bumps this counter when a DIFFERENT connection commits a write,
    /// which is exactly the cross-process signal the dashboard poller needs.
    pub async fn data_version(&self) -> Result<i64> {
        let mut rows = self.conn.query("PRAGMA data_version", ()).await?;
        let row = rows
            .next()
            .await?
            .ok_or_else(|| anyhow::anyhow!("PRAGMA data_version returned no row"))?;
        Ok(row.get(0)?)
    }

    pub async fn hive_list_roster(&self) -> Result<Vec<RosterEntry>> {
        Self::list_roster_on(&self.conn).await
    }

    /// Merges a gossiped roster into the persisted one as a single
    /// read-merge-write transaction and returns the merged result. Every
    /// caller that used to do `hive_list_roster` → `merge_roster` → N ×
    /// `hive_upsert_roster_entry` had a window between the read and the
    /// writes in which a concurrent revoke (the dashboard's revoke handler
    /// racing the ping loop's gossip refresh) could land and then be
    /// overwritten by the stale Active snapshot -- silently un-revoking the
    /// device. Doing all three steps inside one transaction closes that.
    pub async fn hive_merge_roster(&self, incoming: Vec<RosterEntry>) -> Result<Vec<RosterEntry>> {
        let _w = self.write().await;
        let tx = self.begin().await?;
        let local = Self::list_roster_on(&tx).await?;
        let merged = crate::hive::gossip::merge_roster(local, incoming);
        for entry in &merged {
            Self::upsert_roster_entry_on(&tx, entry).await?;
        }
        tx.commit().await?;
        Ok(merged)
    }

    async fn list_roster_on(conn: &Connection) -> Result<Vec<RosterEntry>> {
        let mut rows = conn
            .query(
                "SELECT device_id, public_key, name, status, joined_at, revoked_at, revoked_by, \
                 join_record, revocation_record FROM hive_devices",
                (),
            )
            .await?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().await? {
            let status_str: String = row.get(3)?;
            let join_record_json: String = row.get(7)?;
            let revocation_record_json: Option<String> = row.get(8)?;
            out.push(RosterEntry {
                device_id: row.get(0)?,
                public_key: row.get(1)?,
                name: row.get(2)?,
                status: if status_str == "revoked" {
                    RosterStatus::Revoked
                } else {
                    RosterStatus::Active
                },
                joined_at: row.get(4)?,
                revoked_at: row.get(5)?,
                revoked_by: row.get(6)?,
                join_record: serde_json::from_str::<JoinRecord>(&join_record_json)?,
                revocation_record: revocation_record_json
                    .map(|s| serde_json::from_str::<RevocationRecord>(&s))
                    .transpose()?,
            });
        }
        Ok(out)
    }

    pub async fn hive_upsert_roster_entry(&self, entry: &RosterEntry) -> Result<()> {
        Self::upsert_roster_entry_on(&self.conn, entry).await
    }

    async fn upsert_roster_entry_on(conn: &Connection, entry: &RosterEntry) -> Result<()> {
        let status_str = match entry.status {
            RosterStatus::Active => "active",
            RosterStatus::Revoked => "revoked",
        };
        let join_record_json = serde_json::to_string(&entry.join_record)?;
        let revocation_record_json = entry
            .revocation_record
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        conn
            .execute(
                "INSERT INTO hive_devices \
                 (device_id, public_key, name, status, joined_at, revoked_at, revoked_by, join_record, revocation_record) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
                 ON CONFLICT(device_id) DO UPDATE SET \
                   public_key = excluded.public_key, name = excluded.name, status = excluded.status, \
                   revoked_at = excluded.revoked_at, revoked_by = excluded.revoked_by, \
                   join_record = excluded.join_record, revocation_record = excluded.revocation_record",
                params![
                    entry.device_id.as_str(),
                    entry.public_key.as_str(),
                    entry.name.as_str(),
                    status_str,
                    entry.joined_at,
                    entry.revoked_at,
                    entry.revoked_by.as_deref(),
                    join_record_json.as_str(),
                    revocation_record_json.as_deref(),
                ],
            )
            .await?;
        Ok(())
    }

    /// Backfills `hive_content_hash` for any memory written before that
    /// column existed (V9 migration added it as nullable; only writes going
    /// through store()/update()/add_tags()/remove_tags() after that point
    /// compute it). Without this, a memory created before hive sync was ever
    /// enabled would keep a NULL hash forever and silently never appear in
    /// the manifest -- never syncing to any peer. Idempotent and cheap once
    /// caught up (the WHERE clause finds nothing on subsequent calls).
    async fn backfill_hive_content_hashes(&self) -> Result<()> {
        // Before the read, so an edit can't change a row between hashing and writing it.
        let _w = self.write().await;
        let mut rows = self
            .conn
            .query(
                "SELECT id, title, content, layer, memory_type FROM memories WHERE hive_content_hash IS NULL",
                (),
            )
            .await?;
        let mut to_backfill = Vec::new();
        while let Some(row) = rows.next().await? {
            let id: String = row.get(0)?;
            let title: String = row.get(1)?;
            let content: String = row.get(2)?;
            let layer: String = row.get(3)?;
            let memory_type: String = row.get(4)?;
            to_backfill.push((id, title, content, layer, memory_type));
        }
        if to_backfill.is_empty() {
            return Ok(());
        }
        // Tags are fetched before opening the transaction (fetch_tags reads
        // via self.conn, not a transaction handle), then every UPDATE runs
        // inside one transaction -- matching this file's convention
        // elsewhere (store/update/add_tags/remove_tags all batch their
        // writes in a single transaction) rather than one implicit
        // autocommit per row.
        let mut hashes = Vec::with_capacity(to_backfill.len());
        for (id, title, content, layer, memory_type) in &to_backfill {
            let tags = self.fetch_tags(id).await?;
            hashes.push(compute_hive_content_hash(
                title,
                content,
                &tags,
                layer,
                memory_type,
            ));
        }
        let tx = self.begin().await?;
        for ((id, ..), hash) in to_backfill.iter().zip(hashes.iter()) {
            tx.execute(
                "UPDATE memories SET hive_content_hash = ?2 WHERE id = ?1",
                params![id.as_str(), hash.as_str()],
            )
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn hive_manifest(&self) -> Result<HiveManifest> {
        self.backfill_hive_content_hashes().await?;
        let mut memories = std::collections::HashMap::new();
        let mut rows = self
            .conn
            .query(
                "SELECT id, hive_content_hash, updated_at FROM memories WHERE hive_content_hash IS NOT NULL",
                (),
            )
            .await?;
        while let Some(row) = rows.next().await? {
            let id: String = row.get(0)?;
            let hash: String = row.get(1)?;
            let updated_at: i64 = row.get(2)?;
            memories.insert(id, (hash, updated_at));
        }

        let mut tombstones = std::collections::HashMap::new();
        let mut rows = self
            .conn
            .query("SELECT memory_id, deleted_at FROM hive_tombstones", ())
            .await?;
        while let Some(row) = rows.next().await? {
            let id: String = row.get(0)?;
            let deleted_at: i64 = row.get(1)?;
            tombstones.insert(id, deleted_at);
        }

        let settings_override = self.hive_settings_override().await?;
        let (sync_s, ping_s, settings_updated_at) = settings_override.unwrap_or((300, 60, 0));
        let settings_hash = {
            use sha2::{Digest, Sha256};
            let mut hasher = Sha256::new();
            hasher.update(sync_s.to_le_bytes());
            hasher.update(ping_s.to_le_bytes());
            hex::encode(hasher.finalize())
        };

        let tag_namespaces_updated_at: i64 = self
            .get_meta("tag_namespaces_updated_at")
            .await?
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let tag_namespaces_json = self.tag_namespace_registry().await;
        let tag_namespaces_hash = {
            use sha2::{Digest, Sha256};
            let mut hasher = Sha256::new();
            hasher.update(tag_namespaces_json.to_string().as_bytes());
            hex::encode(hasher.finalize())
        };

        Ok(HiveManifest {
            memories,
            tombstones,
            settings: (settings_hash, settings_updated_at),
            tag_namespaces: (tag_namespaces_hash, tag_namespaces_updated_at),
        })
    }

    /// Returns the info a caller needs to push a just-changed memory to
    /// online peers -- call this right after a successful store()/update()/
    /// add_tags()/remove_tags(), not from inside them.
    pub async fn hive_push_payload_for(&self, id: &str) -> Result<Option<serde_json::Value>> {
        let Some(entry) = self.recall_by_id(id).await? else {
            return Ok(None);
        };
        let hash = compute_hive_content_hash(
            &entry.title,
            &entry.content,
            &entry.tags,
            &entry.layer,
            &entry.memory_type,
        );
        Ok(Some(serde_json::json!({
            "kind": "memory", "id": entry.id, "title": entry.title, "content": entry.content,
            "tags": entry.tags, "layer": entry.layer, "memory_type": entry.memory_type,
            "updated_at": entry.updated_at, "hive_content_hash": hash,
        })))
    }

    pub async fn hive_settings_override(&self) -> Result<Option<(u64, u64, i64)>> {
        let Some(raw) = self.get_meta("hive_settings_override").await? else {
            return Ok(None);
        };
        let parsed: (u64, u64, i64) = serde_json::from_str(&raw)?;
        Ok(Some(parsed))
    }

    pub async fn set_hive_settings_override(
        &self,
        sync_interval_seconds: u64,
        ping_interval_seconds: u64,
        updated_at: i64,
    ) -> Result<()> {
        let raw =
            serde_json::to_string(&(sync_interval_seconds, ping_interval_seconds, updated_at))?;
        self.set_meta("hive_settings_override", &raw).await
    }

    pub async fn hive_enabled_override(&self) -> Result<Option<bool>> {
        let Some(raw) = self.get_meta("hive_enabled_override").await? else {
            return Ok(None);
        };
        Ok(Some(raw == "true"))
    }

    pub async fn set_hive_enabled_override(&self, enabled: bool) -> Result<()> {
        self.set_meta(
            "hive_enabled_override",
            if enabled { "true" } else { "false" },
        )
        .await
    }

    pub async fn hive_trusted_networks(&self) -> Result<Vec<crate::hive::network::TrustedNetwork>> {
        let Some(raw) = self.get_meta("hive_trusted_networks").await? else {
            return Ok(Vec::new());
        };
        Ok(serde_json::from_str(&raw)?)
    }

    pub async fn add_hive_trusted_network(&self, id: &str, label: Option<String>) -> Result<()> {
        let mut current = self.hive_trusted_networks().await?;
        if !current.iter().any(|n| n.id == id) {
            current.push(crate::hive::network::TrustedNetwork {
                id: id.to_string(),
                label,
                added_at: chrono::Utc::now().timestamp(),
            });
            self.set_meta("hive_trusted_networks", &serde_json::to_string(&current)?)
                .await?;
        }
        Ok(())
    }

    pub async fn remove_hive_trusted_network(&self, id: &str) -> Result<()> {
        let mut current = self.hive_trusted_networks().await?;
        current.retain(|n| n.id != id);
        self.set_meta("hive_trusted_networks", &serde_json::to_string(&current)?)
            .await
    }

    pub async fn hive_upsert_peer_status(
        &self,
        device_id: &str,
        online: bool,
        last_synced_at: Option<i64>,
    ) -> Result<()> {
        let _w = self.write().await;
        self.conn
            .execute(
                "INSERT INTO hive_peer_status (device_id, online, last_synced_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(device_id) DO UPDATE SET
                   online = excluded.online,
                   last_synced_at = COALESCE(excluded.last_synced_at, hive_peer_status.last_synced_at)",
                params![device_id, online, last_synced_at],
            )
            .await?;
        Ok(())
    }

    pub async fn hive_get_peer_status(&self, device_id: &str) -> Result<Option<PeerStatusRow>> {
        let mut rows = self
            .conn
            .query(
                "SELECT online, last_synced_at, pending_conflict_count FROM hive_peer_status WHERE device_id = ?1",
                params![device_id],
            )
            .await?;
        Ok(match rows.next().await? {
            Some(row) => Some(PeerStatusRow {
                online: row.get::<i64>(0)? != 0,
                last_synced_at: row.get(1)?,
                pending_conflict_count: row.get(2)?,
            }),
            None => None,
        })
    }

    fn row_to_entry(&self, row: &libsql::Row) -> Result<MemoryEntry> {
        Ok(MemoryEntry {
            id: row.get(0)?,
            title: row.get(1)?,
            content: row.get(2)?,
            tags: Vec::new(),
            created_at: row.get(3)?,
            updated_at: row.get(4)?,
            token_count: row.get(5)?,
            layer: row.get(6)?,
            memory_type: row.get(7)?,
        })
    }
}

pub(crate) fn chrono_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[derive(Debug, PartialEq)]
pub enum ApplyOutcome {
    Applied,
    KeptLocal,
    Conflicted,
}

pub(crate) const HIVE_CLOCK_SKEW_TOLERANCE_SECONDS: i64 = 300;

/// Whether a peer-supplied timestamp is plausible: not further in the future
/// than the clock-skew tolerance. A far-future `updated_at`/`deleted_at` on
/// anything last-write-wins (settings, tag namespaces, tombstones) would
/// otherwise win every comparison forever, wedging that record against all
/// legitimate later edits from every device in the hive.
pub(crate) fn hive_timestamp_is_plausible(ts: i64) -> bool {
    ts <= chrono_now() + HIVE_CLOCK_SKEW_TOLERANCE_SECONDS
}

impl SqliteStore {
    /// The recorded deletion time for `id`, if this device (or a peer whose
    /// tombstone was merged in) has deleted it.
    pub async fn hive_tombstone_for(&self, id: &str) -> Result<Option<i64>> {
        let mut rows = self
            .conn
            .query(
                "SELECT deleted_at FROM hive_tombstones WHERE memory_id = ?1",
                params![id],
            )
            .await?;
        Ok(match rows.next().await? {
            Some(row) => Some(row.get(0)?),
            None => None,
        })
    }

    /// Applies a peer's tombstone. The local copy is deleted only if it is
    /// strictly older than the deletion (an edit or re-creation made after
    /// the delete wins). Whether or not a row existed, the tombstone is
    /// recorded locally at the peer's `deleted_at` (keeping the later of the
    /// two if one already exists) -- so this device won't resurrect the
    /// memory from a third peer that hasn't caught up yet, and re-advertises
    /// the deletion with its real time rather than "when I heard about it".
    /// Returns whether a local row was actually deleted.
    pub async fn apply_incoming_tombstone(&self, id: &str, deleted_at: i64) -> Result<bool> {
        // Before the comparison, so an edit can't land between it and the delete.
        let _w = self.write().await;
        if let Some(local) = self.recall_by_id(id).await?
            && local.updated_at >= deleted_at
        {
            return Ok(false);
        }
        let tx = self.begin().await?;
        let changed = tx
            .execute("DELETE FROM memories WHERE id = ?1", params![id])
            .await?;
        tx.execute(
            "INSERT INTO hive_tombstones (memory_id, deleted_at) VALUES (?1, ?2)
             ON CONFLICT(memory_id) DO UPDATE SET
               deleted_at = MAX(hive_tombstones.deleted_at, excluded.deleted_at)",
            params![id, deleted_at],
        )
        .await?;
        tx.commit().await?;
        Ok(changed > 0)
    }

    /// Applies a memory received from a peer (push or pull) under
    /// last-write-wins with a conflict row for ties and implausible clocks.
    /// The content hash is recomputed here from the incoming fields rather
    /// than trusted from the peer's manifest/push body: a peer whose
    /// advertised hash didn't match its content would otherwise be
    /// re-fetched and re-applied on every single sync round.
    pub async fn apply_incoming_memory(
        &self,
        incoming: &MemoryEntry,
        source_device_id: Option<&str>,
    ) -> Result<ApplyOutcome> {
        // A memory already deleted here (or deleted on a peer whose
        // tombstone was merged in) must not come back just because some
        // other peer hasn't processed the deletion yet: the tombstone wins
        // unless the incoming version is strictly newer than the deletion.
        if let Some(deleted_at) = self.hive_tombstone_for(&incoming.id).await?
            && incoming.updated_at <= deleted_at
        {
            return Ok(ApplyOutcome::KeptLocal);
        }

        let now = chrono_now();
        let Some(local) = self.recall_by_id(&incoming.id).await? else {
            // Not present locally at all -- no conflict is possible, this is
            // a plain new-to-us memory. Apply directly, keeping the peer's
            // timestamp (clamped to "now" if the peer's clock is implausibly
            // ahead, so a bad clock can't mint a version nobody can ever
            // overwrite).
            let updated_at = if incoming.updated_at > now + HIVE_CLOCK_SKEW_TOLERANCE_SECONDS {
                now
            } else {
                incoming.updated_at
            };
            self.store_with_timestamp(
                &NewMemoryRow {
                    id: &incoming.id,
                    title: &incoming.title,
                    content: &incoming.content,
                    tags: &incoming.tags,
                    token_count: incoming.token_count,
                    layer: &incoming.layer,
                    memory_type: &incoming.memory_type,
                },
                updated_at,
            )
            .await?;
            return Ok(ApplyOutcome::Applied);
        };

        let local_hash = compute_hive_content_hash(
            &local.title,
            &local.content,
            &local.tags,
            &local.layer,
            &local.memory_type,
        );
        let incoming_hash = compute_hive_content_hash(
            &incoming.title,
            &incoming.content,
            &incoming.tags,
            &incoming.layer,
            &incoming.memory_type,
        );
        if local_hash == incoming_hash {
            return Ok(ApplyOutcome::KeptLocal); // identical, nothing to do
        }

        if incoming.updated_at > now + HIVE_CLOCK_SKEW_TOLERANCE_SECONDS {
            self.write_conflict(
                &incoming.id,
                &incoming.content,
                &local.content,
                incoming.updated_at,
                local.updated_at,
                source_device_id,
            )
            .await?;
            return Ok(ApplyOutcome::Conflicted);
        }

        if incoming.updated_at > local.updated_at {
            self.store_with_timestamp(
                &NewMemoryRow {
                    id: &incoming.id,
                    title: &incoming.title,
                    content: &incoming.content,
                    tags: &incoming.tags,
                    token_count: incoming.token_count,
                    layer: &incoming.layer,
                    memory_type: &incoming.memory_type,
                },
                incoming.updated_at,
            )
            .await?;
            Ok(ApplyOutcome::Applied)
        } else if incoming.updated_at < local.updated_at {
            Ok(ApplyOutcome::KeptLocal)
        } else {
            self.write_conflict(
                &incoming.id,
                &incoming.content,
                &local.content,
                incoming.updated_at,
                local.updated_at,
                source_device_id,
            )
            .await?;
            Ok(ApplyOutcome::Conflicted)
        }
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
