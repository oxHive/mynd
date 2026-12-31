//! Audit proposals: fixes the background audit agent suggests, held for the
//! user to approve in the dashboard. A proposal is a list of memory writes
//! (create or update; there is no delete) applied in one transaction, and only
//! if none of the memories it touches changed since it was proposed.

use crate::store::{
    MemoryEntry, NewMemoryRow, SqliteStore, append_pointer, chrono_now, compute_hive_content_hash,
    insert_memory_tx, normalize_tags, rewrite_memory_tx, root_scope, validate_pointer,
    validate_tag_format, validate_tags_against_registry,
};
use anyhow::{Result, anyhow, bail};
use libsql::params;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// The audit check a proposal comes from. `duplicate` is report-only and is
/// the only kind allowed to carry no ops.
pub const PROPOSAL_KINDS: &[&str] = &[
    "no-root",
    "orphan",
    "several-homes",
    "broken-pointer",
    "stale-pointer",
    "oversized-index",
    "bloated",
    "legacy",
    "cross-reference",
    "duplicate",
];

/// One write in a proposal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum ProposalOp {
    /// A new memory. `ref` names it inside this proposal: a later op can use it
    /// as `parent`, and later content can link it as `(child:ref:<ref>)`.
    Create {
        r#ref: String,
        title: String,
        content: String,
        #[serde(default)]
        tags: Vec<String>,
        /// Existing memory id, or the `ref` of an earlier create. The parent
        /// gets `- [pointer](child:<new id>)` appended.
        #[serde(default)]
        parent: Option<String>,
        /// Pointer text for the parent's new line; required with `parent`.
        #[serde(default)]
        pointer: Option<String>,
    },
    /// A change to an existing memory: `content` replaces the whole content,
    /// `tags` the whole tag list.
    Update {
        id: String,
        #[serde(default)]
        content: Option<String>,
        #[serde(default)]
        tags: Option<Vec<String>>,
    },
}

pub struct NewProposal<'a> {
    pub project: &'a str,
    pub layer: &'a str,
    pub kind: &'a str,
    pub summary: &'a str,
    pub reason: &'a str,
    pub ops: &'a [ProposalOp],
}

fn serialize_layer<S: serde::Serializer>(layer: &str, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(crate::model::public_layer(layer))
}

#[derive(Debug, Clone, Serialize)]
pub struct ProposalEntry {
    pub id: String,
    pub project: String,
    #[serde(serialize_with = "serialize_layer")]
    pub layer: String,
    pub kind: String,
    pub summary: String,
    pub reason: String,
    pub ops: Vec<ProposalOp>,
    /// `base_hash` of every existing memory the ops touch, at proposal time.
    pub base: HashMap<String, String>,
    pub status: String,
    pub created_at: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ApplyOutcome {
    /// Every op committed; the ids of all memories written, sorted.
    Applied(Vec<String>),
    /// Nothing written: these memories changed since the proposal was made.
    Stale(Vec<String>),
}

static REF_NAME_RE: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"^[a-z0-9][a-z0-9-]*$").unwrap());
static REF_LINK_RE: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"\(((?:[a-z]+:)?)ref:([^)\s]+)\)").unwrap());

/// A memory's whole state, to tell whether it changed since a proposal was
/// made. Not `updated_at`: that has one-second resolution, so an edit in the
/// same second as the proposal would go unnoticed and be overwritten.
fn base_hash(m: &MemoryEntry) -> String {
    compute_hive_content_hash(&m.title, &m.content, &m.tags, &m.layer, &m.memory_type)
}

/// Every `ref:<name>` a content links must name a create that comes earlier,
/// so its row exists when the link's edge is made.
fn check_refs_defined(text: &str, earlier: &HashSet<String>) -> Result<()> {
    for cap in REF_LINK_RE.captures_iter(text) {
        if !earlier.contains(&cap[2]) {
            bail!(
                "content links ref:{} but no earlier create op defines it",
                &cap[2]
            );
        }
    }
    Ok(())
}

/// Replaces each `(ref:<name>)` or `(kind:ref:<name>)` link target with the id
/// that create got, leaving any other text alone.
pub(crate) fn substitute_refs(text: &str, ids: &HashMap<String, String>) -> String {
    REF_LINK_RE
        .replace_all(text, |c: &regex::Captures| match ids.get(&c[2]) {
            Some(id) => format!("({}{id})", &c[1]),
            None => c[0].to_string(),
        })
        .into_owned()
}

fn row_to_proposal(row: &libsql::Row) -> Result<ProposalEntry> {
    let ops: String = row.get(6)?;
    let base: String = row.get(7)?;
    Ok(ProposalEntry {
        id: row.get(0)?,
        project: row.get(1)?,
        layer: row.get(2)?,
        kind: row.get(3)?,
        summary: row.get(4)?,
        reason: row.get(5)?,
        ops: serde_json::from_str(&ops)?,
        base: serde_json::from_str(&base)?,
        status: row.get(8)?,
        created_at: row.get(9)?,
    })
}

const PROPOSAL_COLS: &str =
    "id, project, layer, kind, summary, reason, ops, base, status, created_at";

impl SqliteStore {
    /// Checks `ops` against this store (the one they would apply to) and
    /// returns their `base`: the current `base_hash` of every existing memory
    /// they touch (updated memories and existing parents).
    pub async fn validate_proposal_ops(
        &self,
        ops: &[ProposalOp],
    ) -> Result<HashMap<String, String>> {
        let mut base = HashMap::new();
        let mut earlier: HashSet<String> = HashSet::new();
        // Root scopes this proposal claims: each op is checked against the
        // store alone, so a second claim would only fail once approved.
        let mut new_roots = HashSet::new();
        // Existing parent id -> the create that appends a pointer line to it.
        let mut appended_to: HashMap<String, String> = HashMap::new();
        for op in ops {
            match op {
                ProposalOp::Create {
                    r#ref,
                    title,
                    content,
                    tags,
                    parent,
                    pointer,
                } => {
                    if !REF_NAME_RE.is_match(r#ref) {
                        bail!(
                            "create ref {:?} must be lowercase letters, digits and dashes",
                            r#ref
                        );
                    }
                    if earlier.contains(r#ref) {
                        bail!("create ref {} is defined twice", r#ref);
                    }
                    validate_tag_format(tags)?;
                    let tags = &normalize_tags(tags);
                    validate_tags_against_registry(self, tags).await?;
                    self.check_content_size(title, content).await?;
                    self.check_root_unique(&format!("ref:{}", r#ref), tags)
                        .await?;
                    if let Some(scope) = root_scope(tags)
                        && !new_roots.insert(scope)
                    {
                        bail!("create {}: this proposal already adds that root", r#ref);
                    }
                    check_refs_defined(content, &earlier)?;
                    match (parent, pointer) {
                        (Some(p), Some(ptr)) => {
                            validate_pointer(ptr)?;
                            if !earlier.contains(p) {
                                let m = self.recall_by_id(p).await?.ok_or_else(|| {
                                    anyhow!(
                                        "create {}: parent {p} not found in this store and not an earlier create",
                                        r#ref
                                    )
                                })?;
                                base.insert(p.clone(), base_hash(&m));
                                appended_to
                                    .entry(p.clone())
                                    .or_insert_with(|| r#ref.clone());
                            }
                        }
                        (None, None) => {}
                        _ => bail!("create {}: parent and pointer go together", r#ref),
                    }
                    earlier.insert(r#ref.clone());
                }
                ProposalOp::Update { id, content, tags } => {
                    if content.is_none() && tags.is_none() {
                        bail!("update {id} changes nothing");
                    }
                    // Apply appends a create's pointer to its parent; a later
                    // whole-content update of that parent would drop the line
                    // and orphan the new memory.
                    if content.is_some()
                        && let Some(r) = appended_to.get(id)
                    {
                        bail!(
                            "put the update of {id} before create {r}: the create appends its pointer line to {id}'s content, and a later content update would replace it"
                        );
                    }
                    let m = self
                        .recall_by_id(id)
                        .await?
                        .ok_or_else(|| anyhow!("update: memory {id} not found in this store"))?;
                    let new_tags = tags.as_ref().unwrap_or(&m.tags);
                    validate_tag_format(new_tags)?;
                    let new_tags = self.tags_to_store(id, &m.tags, new_tags).await;
                    validate_tags_against_registry(self, &new_tags).await?;
                    self.check_root_unique(id, &new_tags).await?;
                    if let Some(scope) = root_scope(&new_tags)
                        && root_scope(&m.tags).as_ref() != Some(&scope)
                        && !new_roots.insert(scope)
                    {
                        bail!("update {id}: this proposal already adds that root");
                    }
                    let new_content = content.as_deref().unwrap_or(&m.content);
                    self.check_content_size(&m.title, new_content).await?;
                    // Only proposed content can use refs; an unchanged memory
                    // may legitimately contain the text `(ref:x)`.
                    if let Some(c) = content {
                        check_refs_defined(c, &earlier)?;
                    }
                    base.insert(id.clone(), base_hash(&m));
                }
            }
        }
        Ok(base)
    }

    pub async fn create_proposal(
        &self,
        p: &NewProposal<'_>,
        base: &HashMap<String, String>,
    ) -> Result<String> {
        let id = format!("prop_{}", uuid::Uuid::new_v4().simple());
        let _w = self.write().await;
        self.conn
            .execute(
                "INSERT INTO audit_proposals (id, project, layer, kind, summary, reason, ops, base, status, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'pending', ?9)",
                params![
                    id.as_str(),
                    p.project,
                    p.layer,
                    p.kind,
                    p.summary,
                    p.reason,
                    serde_json::to_string(p.ops)?,
                    serde_json::to_string(base)?,
                    chrono_now()
                ],
            )
            .await?;
        Ok(id)
    }

    /// Rewrites a pending proposal in place (a revision). `false` when the id
    /// is unknown or no longer pending.
    pub async fn replace_proposal(
        &self,
        id: &str,
        p: &NewProposal<'_>,
        base: &HashMap<String, String>,
    ) -> Result<bool> {
        let _w = self.write().await;
        let changed = self
            .conn
            .execute(
                "UPDATE audit_proposals SET project = ?2, layer = ?3, kind = ?4, summary = ?5,
                   reason = ?6, ops = ?7, base = ?8
                 WHERE id = ?1 AND status = 'pending'",
                params![
                    id,
                    p.project,
                    p.layer,
                    p.kind,
                    p.summary,
                    p.reason,
                    serde_json::to_string(p.ops)?,
                    serde_json::to_string(base)?
                ],
            )
            .await?;
        Ok(changed > 0)
    }

    pub async fn list_proposals(
        &self,
        project: Option<&str>,
        status: &str,
    ) -> Result<Vec<ProposalEntry>> {
        let mut rows = match project {
            Some(p) => {
                self.conn
                    .query(
                        &format!(
                            "SELECT {PROPOSAL_COLS} FROM audit_proposals WHERE status = ?1 AND project = ?2 ORDER BY created_at, id"
                        ),
                        params![status, p],
                    )
                    .await?
            }
            None => {
                self.conn
                    .query(
                        &format!(
                            "SELECT {PROPOSAL_COLS} FROM audit_proposals WHERE status = ?1 ORDER BY created_at, id"
                        ),
                        params![status],
                    )
                    .await?
            }
        };
        let mut out = Vec::new();
        while let Some(row) = rows.next().await? {
            out.push(row_to_proposal(&row)?);
        }
        Ok(out)
    }

    pub async fn get_proposal(&self, id: &str) -> Result<Option<ProposalEntry>> {
        let mut rows = self
            .conn
            .query(
                &format!("SELECT {PROPOSAL_COLS} FROM audit_proposals WHERE id = ?1"),
                params![id],
            )
            .await?;
        match rows.next().await? {
            Some(row) => Ok(Some(row_to_proposal(&row)?)),
            None => Ok(None),
        }
    }

    /// Moves a proposal from status `from` to `to`; `false` when it was not in
    /// `from` (already applied, rejected, or unknown).
    pub async fn set_proposal_status(&self, id: &str, from: &str, to: &str) -> Result<bool> {
        let _w = self.write().await;
        let changed = self
            .conn
            .execute(
                "UPDATE audit_proposals SET status = ?3 WHERE id = ?1 AND status = ?2",
                params![id, from, to],
            )
            .await?;
        Ok(changed > 0)
    }

    /// Applies `ops` in one transaction, but only if every memory in `base`
    /// still has its recorded `base_hash`. Ops are re-validated as they run,
    /// against the transaction's own view, so a conflict that appeared after
    /// proposing (for example a new root) aborts the whole proposal.
    pub async fn apply_proposal_ops(
        &self,
        ops: &[ProposalOp],
        base: &HashMap<String, String>,
        layer: &str,
    ) -> Result<ApplyOutcome> {
        let _w = self.write().await;
        // BEGIN IMMEDIATE before any read: SQLite's write lock then covers the
        // base check and every op, so no other process can change a touched
        // memory in between.
        let tx = self.begin().await?;
        // Explicit: a remote-replica transaction does not roll back on drop,
        // and one left open blocks every later write on this connection.
        match self.write_proposal_ops(&tx, ops, base, layer).await {
            Ok(out @ ApplyOutcome::Applied(_)) => {
                tx.commit().await?;
                Ok(out)
            }
            other => {
                tx.rollback().await?;
                other
            }
        }
    }

    /// The base check and the writes of `apply_proposal_ops`, on `tx`.
    async fn write_proposal_ops(
        &self,
        tx: &libsql::Transaction,
        ops: &[ProposalOp],
        base: &HashMap<String, String>,
        layer: &str,
    ) -> Result<ApplyOutcome> {
        let mut stale = Vec::new();
        for (id, hash) in base {
            match self.recall_by_id(id).await? {
                Some(m) if base_hash(&m) == *hash => {}
                _ => stale.push(id.clone()),
            }
        }
        if !stale.is_empty() {
            stale.sort();
            return Ok(ApplyOutcome::Stale(stale));
        }

        let ids: HashMap<String, String> = ops
            .iter()
            .filter_map(|op| match op {
                ProposalOp::Create { r#ref, .. } => Some((
                    r#ref.clone(),
                    format!("mem_{}", uuid::Uuid::new_v4().simple()),
                )),
                ProposalOp::Update { .. } => None,
            })
            .collect();
        let now = chrono_now();
        // Reads below go through the same connection, so they see this
        // transaction's earlier writes.
        let mut touched = Vec::new();
        for op in ops {
            match op {
                ProposalOp::Create {
                    r#ref,
                    title,
                    content,
                    tags,
                    parent,
                    pointer,
                } => {
                    let id = &ids[r#ref];
                    let content = substitute_refs(content, &ids);
                    let tags = &self
                        .place_in_space(id, layer, None, normalize_tags(tags))
                        .await?;
                    validate_tags_against_registry(self, tags).await?;
                    self.check_content_size(title, &content).await?;
                    self.check_root_unique(id, tags).await?;
                    let tokens = crate::budget::count_entry_tokens(title, &content) as i64;
                    let hash = compute_hive_content_hash(title, &content, tags, layer, "project");
                    let row = NewMemoryRow {
                        id,
                        title,
                        content: &content,
                        tags,
                        token_count: None,
                        layer,
                        memory_type: "project",
                    };
                    insert_memory_tx(tx, &row, now, now, tokens, &hash).await?;
                    touched.push(id.clone());
                    if let (Some(p), Some(ptr)) = (parent, pointer) {
                        let pid = ids.get(p).cloned().unwrap_or_else(|| p.clone());
                        let parent = self
                            .recall_by_id(&pid)
                            .await?
                            .ok_or_else(|| anyhow!("parent {pid} not found"))?;
                        let new_content =
                            append_pointer(&parent.content, validate_pointer(ptr)?, id);
                        let p_tokens =
                            crate::budget::count_entry_tokens(&parent.title, &new_content) as i64;
                        let p_hash = compute_hive_content_hash(
                            &parent.title,
                            &new_content,
                            &parent.tags,
                            &parent.layer,
                            &parent.memory_type,
                        );
                        // Strictly newer than the version it replaces: hive
                        // last-write-wins treats equal timestamps with
                        // different content as a conflict.
                        rewrite_memory_tx(
                            tx,
                            &pid,
                            &parent.title,
                            &new_content,
                            &parent.tags,
                            now.max(parent.updated_at + 1),
                            p_tokens,
                            &p_hash,
                        )
                        .await?;
                        touched.push(pid);
                    }
                }
                ProposalOp::Update { id, content, tags } => {
                    let m = self
                        .recall_by_id(id)
                        .await?
                        .ok_or_else(|| anyhow!("memory {id} not found"))?;
                    let content = content
                        .as_deref()
                        .map(|c| substitute_refs(c, &ids))
                        .unwrap_or_else(|| m.content.clone());
                    let tags = tags.as_ref().unwrap_or(&m.tags);
                    let tags = self.tags_to_store(id, &m.tags, tags).await;
                    let tags = self
                        .place_in_space(id, &m.layer, Some(&m.tags), tags)
                        .await?;
                    validate_tags_against_registry(self, &tags).await?;
                    self.check_content_size(&m.title, &content).await?;
                    self.check_root_unique(id, &tags).await?;
                    let tokens = crate::budget::count_entry_tokens(&m.title, &content) as i64;
                    let hash = compute_hive_content_hash(
                        &m.title,
                        &content,
                        &tags,
                        &m.layer,
                        &m.memory_type,
                    );
                    let at = now.max(m.updated_at + 1);
                    rewrite_memory_tx(tx, id, &m.title, &content, &tags, at, tokens, &hash).await?;
                    touched.push(id.clone());
                }
            }
        }
        touched.sort();
        touched.dedup();
        Ok(ApplyOutcome::Applied(touched))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{NewMemoryRow, SqliteStore};
    use crate::{config::SyncSettings, db};
    use tempfile::TempDir;

    fn hid(n: u128) -> String {
        format!("mem_{n:032x}")
    }

    async fn make_store() -> (SqliteStore, TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        let database = db::open_database(&SyncSettings::default(), path.to_str().unwrap())
            .await
            .unwrap();
        let conn = database.connect().unwrap();
        db::run_migrations(&conn).await.unwrap();
        (SqliteStore::new(conn), dir)
    }

    async fn put(s: &SqliteStore, id: &str, title: &str, content: &str, tags: &[&str]) {
        let tags: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
        s.store(&NewMemoryRow {
            id,
            title,
            content,
            tags: &tags,
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    }

    fn create(r: &str, content: &str, parent: Option<&str>) -> ProposalOp {
        ProposalOp::Create {
            r#ref: r.to_string(),
            title: format!("new {r}"),
            content: content.to_string(),
            tags: vec!["project:mynd".to_string()],
            parent: parent.map(str::to_string),
            pointer: parent.map(|_| format!("{r}: what it holds; open when needed")),
        }
    }

    #[test]
    fn ops_round_trip_through_json_with_op_tag_and_ref_field() {
        let json = serde_json::json!([
            { "op": "create", "ref": "a", "title": "t", "content": "c" },
            { "op": "update", "id": "mem_x", "tags": ["project:mynd"] }
        ]);
        let ops: Vec<ProposalOp> = serde_json::from_value(json.clone()).unwrap();
        assert!(matches!(&ops[0], ProposalOp::Create { r#ref, .. } if r#ref == "a"));
        assert_eq!(serde_json::to_value(&ops).unwrap()[0]["ref"], "a");
    }

    #[tokio::test]
    async fn validate_returns_base_for_every_existing_memory_touched() {
        let (s, _d) = make_store().await;
        put(&s, &hid(1), "root", "# r", &["role:root", "project:mynd"]).await;
        put(&s, &hid(2), "leaf", "l", &["project:mynd"]).await;
        let ops = vec![
            create("idx", "# idx", Some(&hid(1))),
            ProposalOp::Update {
                id: hid(2),
                content: Some("l2".into()),
                tags: None,
            },
        ];
        let base = s.validate_proposal_ops(&ops).await.unwrap();
        let mut keys: Vec<_> = base.keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, vec![hid(1), hid(2)]);
    }

    #[tokio::test]
    async fn validate_rejects_bad_ops() {
        let (s, _d) = make_store().await;
        put(&s, &hid(1), "root", "# r", &["role:root", "project:mynd"]).await;
        let cases: Vec<(Vec<ProposalOp>, &str)> = vec![
            (vec![create("a", "c", Some(&hid(9)))], "not found"),
            (
                vec![ProposalOp::Update {
                    id: hid(9),
                    content: Some("x".into()),
                    tags: None,
                }],
                "not found",
            ),
            (
                vec![ProposalOp::Update {
                    id: hid(1),
                    content: None,
                    tags: None,
                }],
                "changes nothing",
            ),
            (vec![create("Bad Ref", "c", None)], "ref"),
            (
                vec![create("a", "c", None), create("a", "c", None)],
                "twice",
            ),
            (
                vec![
                    create("a", "- [b](child:ref:b)", None),
                    create("b", "c", None),
                ],
                "ref:b",
            ),
            (
                vec![create("b", "c", Some("later")), create("later", "c", None)],
                "parent",
            ),
            (
                vec![create("a", "- [x](child:ref:Upper)", None)],
                "ref:Upper",
            ),
            (
                vec![ProposalOp::Create {
                    r#ref: "r2".into(),
                    title: "second root".into(),
                    content: "#".into(),
                    tags: vec!["role:root".into(), "project:mynd".into()],
                    parent: None,
                    pointer: None,
                }],
                "already has a root",
            ),
        ];
        for (ops, needle) in cases {
            let err = s.validate_proposal_ops(&ops).await.unwrap_err();
            assert!(err.to_string().contains(needle), "{needle}: {err}");
        }
    }

    #[tokio::test]
    async fn proposals_crud_round_trip_and_replace_only_while_pending() {
        let (s, _d) = make_store().await;
        put(&s, &hid(1), "leaf", "l", &["project:mynd"]).await;
        let ops = vec![ProposalOp::Update {
            id: hid(1),
            content: Some("l2".into()),
            tags: None,
        }];
        let base = s.validate_proposal_ops(&ops).await.unwrap();
        let p = NewProposal {
            project: "mynd",
            layer: "workspace",
            kind: "stale-pointer",
            summary: "s",
            reason: "r",
            ops: &ops,
        };
        let id = s.create_proposal(&p, &base).await.unwrap();
        let got = s.get_proposal(&id).await.unwrap().unwrap();
        assert_eq!(got.status, "pending");
        assert_eq!(got.ops, ops);
        assert_eq!(got.base.get(&hid(1)), base.get(&hid(1)));
        assert_eq!(
            s.list_proposals(Some("mynd"), "pending")
                .await
                .unwrap()
                .len(),
            1
        );
        assert!(
            s.list_proposals(Some("other"), "pending")
                .await
                .unwrap()
                .is_empty()
        );

        let revised = NewProposal { summary: "s2", ..p };
        assert!(s.replace_proposal(&id, &revised, &base).await.unwrap());
        assert_eq!(s.get_proposal(&id).await.unwrap().unwrap().summary, "s2");

        assert!(
            s.set_proposal_status(&id, "pending", "rejected")
                .await
                .unwrap()
        );
        assert!(
            !s.set_proposal_status(&id, "pending", "applied")
                .await
                .unwrap()
        );
        assert!(!s.replace_proposal(&id, &revised, &base).await.unwrap());
    }

    #[tokio::test]
    async fn apply_creates_files_and_substitutes_refs_in_one_go() {
        let (s, _d) = make_store().await;
        put(&s, &hid(1), "root", "# r", &["role:root", "project:mynd"]).await;
        put(&s, &hid(2), "bloated", "two topics", &["project:mynd"]).await;
        let ops = vec![
            create("a", "topic a", None),
            create("b", "topic b", None),
            ProposalOp::Update {
                id: hid(2),
                content: Some(
                    "intro\n- [A: topic a](child:ref:a)\n- [B: topic b](child:ref:b)".into(),
                ),
                tags: Some(vec!["project:mynd".into(), "role:index".into()]),
            },
            create("c", "under root", Some(&hid(1))),
        ];
        let base = s.validate_proposal_ops(&ops).await.unwrap();
        let ApplyOutcome::Applied(touched) = s
            .apply_proposal_ops(&ops, &base, "workspace")
            .await
            .unwrap()
        else {
            panic!("expected Applied");
        };
        assert_eq!(
            touched.len(),
            5,
            "three creates, the update and the root parent: {touched:?}"
        );

        let idx = s.recall_by_id(&hid(2)).await.unwrap().unwrap();
        assert!(
            !idx.content.contains("ref:"),
            "refs substituted: {}",
            idx.content
        );
        assert!(idx.tags.contains(&"role:index".to_string()));
        let children = s.get_edges_grouped(&hid(2)).await.unwrap().children;
        assert_eq!(children.len(), 2, "both pointer lines became edges");
        let root = s.recall_by_id(&hid(1)).await.unwrap().unwrap();
        assert!(
            root.content.contains("](child:mem_"),
            "root got the new pointer: {}",
            root.content
        );
    }

    #[tokio::test]
    async fn apply_is_stale_and_writes_nothing_when_a_touched_memory_changed() {
        let (s, _d) = make_store().await;
        put(&s, &hid(1), "leaf", "l", &["project:mynd"]).await;
        let ops = vec![
            create("new", "fresh", None),
            ProposalOp::Update {
                id: hid(1),
                content: Some("from proposal".into()),
                tags: None,
            },
        ];
        let mut base = s.validate_proposal_ops(&ops).await.unwrap();
        // The user edited the memory after the proposal was made.
        base.insert(hid(1), "an older version".to_string());
        let out = s
            .apply_proposal_ops(&ops, &base, "workspace")
            .await
            .unwrap();
        assert_eq!(out, ApplyOutcome::Stale(vec![hid(1)]));
        assert_eq!(s.recall_by_id(&hid(1)).await.unwrap().unwrap().content, "l");
        assert_eq!(
            s.count().await.unwrap(),
            1,
            "the create did not happen either"
        );
    }

    #[tokio::test]
    async fn apply_rolls_back_every_op_when_a_later_op_fails() {
        let (s, _d) = make_store().await;
        put(&s, &hid(1), "leaf", "l", &["project:mynd"]).await;
        let ops = vec![
            create("first", "one", None),
            ProposalOp::Update {
                id: hid(1),
                content: Some("changed".into()),
                tags: None,
            },
            ProposalOp::Create {
                r#ref: "root".into(),
                title: "root".into(),
                content: "#".into(),
                tags: vec!["role:root".into(), "project:mynd".into()],
                parent: None,
                pointer: None,
            },
        ];
        let base = s.validate_proposal_ops(&ops).await.unwrap();
        // A root appears between proposing and applying.
        put(
            &s,
            &hid(5),
            "other root",
            "#",
            &["role:root", "project:mynd"],
        )
        .await;
        assert!(
            s.apply_proposal_ops(&ops, &base, "workspace")
                .await
                .is_err()
        );
        assert_eq!(s.recall_by_id(&hid(1)).await.unwrap().unwrap().content, "l");
        assert_eq!(
            s.count().await.unwrap(),
            2,
            "only the leaf and the other root exist"
        );
    }

    #[tokio::test]
    async fn applying_one_proposal_makes_an_overlapping_one_stale() {
        let (s, _d) = make_store().await;
        put(&s, &hid(1), "leaf", "l", &["project:mynd"]).await;
        let first = vec![ProposalOp::Update {
            id: hid(1),
            content: Some("one".into()),
            tags: None,
        }];
        let second = vec![ProposalOp::Update {
            id: hid(1),
            content: Some("two".into()),
            tags: None,
        }];
        let b1 = s.validate_proposal_ops(&first).await.unwrap();
        let b2 = s.validate_proposal_ops(&second).await.unwrap();
        // All within one second: the check must not depend on the clock.
        assert!(matches!(
            s.apply_proposal_ops(&first, &b1, "workspace")
                .await
                .unwrap(),
            ApplyOutcome::Applied(_)
        ));
        assert_eq!(
            s.apply_proposal_ops(&second, &b2, "workspace")
                .await
                .unwrap(),
            ApplyOutcome::Stale(vec![hid(1)])
        );
        assert_eq!(
            s.recall_by_id(&hid(1)).await.unwrap().unwrap().content,
            "one"
        );
    }

    #[tokio::test]
    async fn validate_rejects_two_new_roots_in_one_proposal() {
        let (s, _d) = make_store().await;
        let root = |r: &str| ProposalOp::Create {
            r#ref: r.into(),
            title: r.into(),
            content: "#".into(),
            tags: vec!["role:root".into(), "project:mynd".into()],
            parent: None,
            pointer: None,
        };
        let err = s
            .validate_proposal_ops(&[root("a"), root("b")])
            .await
            .unwrap_err();
        assert!(err.to_string().contains("already adds"), "{err}");
    }

    #[tokio::test]
    async fn a_tags_only_update_ignores_ref_text_already_in_the_memory() {
        let (s, _d) = make_store().await;
        put(
            &s,
            &hid(1),
            "doc",
            "use (child:ref:x) links",
            &["project:mynd"],
        )
        .await;
        let ops = vec![ProposalOp::Update {
            id: hid(1),
            content: None,
            tags: Some(vec!["project:mynd".into(), "topic:docs".into()]),
        }];
        s.validate_proposal_ops(&ops).await.unwrap();
    }

    #[test]
    fn substitute_refs_only_touches_link_targets() {
        let ids = HashMap::from([("a".to_string(), "mem_1".to_string())]);
        assert_eq!(
            substitute_refs("[x](child:ref:a) [y](ref:a) (see xref:a) (ref:b)", &ids),
            "[x](child:mem_1) [y](mem_1) (see xref:a) (ref:b)"
        );
    }

    #[tokio::test]
    async fn validate_rejects_an_update_that_would_drop_a_pointer_an_earlier_create_appended() {
        let (s, _d) = make_store().await;
        put(
            &s,
            &hid(1),
            "big index",
            "# big\n- [a](child:x)",
            &["role:index", "project:mynd"],
        )
        .await;
        // Splitting an index: the create appends its pointer to hid(1), then
        // the update replaces hid(1)'s whole content and would drop it.
        let ops = vec![
            create("sub", "# sub", Some(&hid(1))),
            ProposalOp::Update {
                id: hid(1),
                content: Some("# big".into()),
                tags: None,
            },
        ];
        let err = s.validate_proposal_ops(&ops).await.unwrap_err();
        assert!(err.to_string().contains("before create sub"), "{err}");
        // Updating first, then appending, keeps the pointer: allowed.
        let ops = vec![
            ProposalOp::Update {
                id: hid(1),
                content: Some("# big".into()),
                tags: None,
            },
            create("sub", "# sub", Some(&hid(1))),
        ];
        s.validate_proposal_ops(&ops).await.unwrap();
        // A tags-only update leaves the content, and the pointer, alone.
        let ops = vec![
            create("sub", "# sub", Some(&hid(1))),
            ProposalOp::Update {
                id: hid(1),
                content: None,
                tags: Some(vec!["role:index".into(), "project:mynd".into()]),
            },
        ];
        s.validate_proposal_ops(&ops).await.unwrap();
    }

    #[tokio::test]
    async fn an_applied_proposal_keeps_the_projects_space() {
        let (s, _dir) = make_store().await;
        put(&s, &hid(1), "a", "c", &["project:mynd", "space:oxhive"]).await;
        put(&s, &hid(2), "b", "c", &["project:mynd"]).await;
        let ops = vec![
            create("new", "text", None),
            ProposalOp::Update {
                id: hid(1),
                content: None,
                tags: Some(vec!["project:mynd".into(), "topic:x".into()]),
            },
        ];
        let base = s.validate_proposal_ops(&ops).await.unwrap();
        let out = s
            .apply_proposal_ops(&ops, &base, "workspace")
            .await
            .unwrap();
        assert!(matches!(out, ApplyOutcome::Applied(_)));
        let all = s.list_memories(10, 0).await.unwrap();
        assert_eq!(all.len(), 3);
        for m in all {
            assert!(m.tags.contains(&"space:oxhive".to_string()), "{:?}", m.tags);
        }
    }
}
