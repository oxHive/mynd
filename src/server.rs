use crate::prompt_data::{DATA_NOTICE, single_line};
use crate::store::SqliteStore;
use rmcp::{
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ErrorData, PromptMessage, Role},
    prompt, prompt_handler, prompt_router, schemars, tool, tool_handler, tool_router,
};
use serde::Deserialize;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) const SERVER_INSTRUCTIONS: &str = "Mynd is the user's persistent memory for their projects. At the start of a session, unless a <mynd-context> block is already in context, call mynd_session_start with the absolute path of the current project when the project's instruction file (CLAUDE.md or AGENTS.md) says its memory lives in Mynd; otherwise do not call it. If the Mynd tools fail to start, say so once and continue without memory. Never store a memory without the user's confirmation.";

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MemoryStoreInput {
    /// Short descriptive title for this memory
    pub title: String,
    /// Full content to store
    pub content: String,
    /// Tags for search and auto-linking
    #[serde(default)]
    pub tags: Vec<String>,
    /// Optional token count hint
    #[serde(default)]
    pub token_count: Option<i64>,
    /// Memory layer: "personal" (follows the user) or "space" (project-scoped; "workspace" is still accepted). Default: space.
    #[serde(default)]
    pub layer: Option<String>,
    /// Memory type: "preference" | "project" | "history". Default: project.
    #[serde(default)]
    pub memory_type: Option<String>,
    /// Id of the index memory to file this under (its home). Pass together
    /// with `pointer`. Must live in the same store as this memory.
    #[serde(default)]
    pub parent_id: Option<String>,
    /// One line (max 300 chars, no "]" or newline) saying what this memory
    /// contains and when to open it. Appended to the parent as
    /// `- [pointer](child:<new id>)`.
    #[serde(default)]
    pub pointer: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MemoryRecallInput {
    /// Memory ID (mem_xxx) — use this or title, not both
    #[serde(default)]
    pub id: Option<String>,
    /// Exact title — use this or id, not both
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MemorySearchInput {
    /// Keywords to search memory titles and content. Optional if `tags` is
    /// provided — a pure tag-boolean search with no keyword component.
    #[serde(default)]
    pub query: Option<String>,
    /// Require all of these tags (namespace:value form, e.g. "lang:rust").
    /// ANDed together, and ANDed with `query` if both are provided.
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    /// Max results (default 5, capped at 10)
    #[serde(default)]
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MemoryUpdateInput {
    /// ID of the memory to update (mem_xxx)
    pub id: String,
    /// New title (omit to keep current)
    #[serde(default)]
    pub title: Option<String>,
    /// New content (omit to keep current)
    #[serde(default)]
    pub content: Option<String>,
    /// Replace all tags with these (omit to keep current)
    #[serde(default)]
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MemoryDeleteInput {
    /// ID of the memory to delete (mem_xxx)
    pub id: String,
    /// Must be true. Confirm with the user before deleting — deletion is permanent.
    pub confirm: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MemorySearchPromptInput {
    /// Keywords to search for in memory titles and content
    pub query: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MemoryIdInput {
    /// Memory ID to target (e.g. mem_abc123)
    pub id: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MemoryFlagInput {
    /// Memory ID to flag
    pub id: String,
    /// Reason for flagging: "incorrect", "outdated", "duplicate", "other"
    #[serde(default = "default_flag_reason")]
    pub reason: String,
    /// Optional note explaining the issue
    #[serde(default)]
    pub note: Option<String>,
}

fn default_flag_reason() -> String {
    "other".to_string()
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ConflictIdInput {
    /// Conflict ID to merge (conflict_xxx)
    pub id: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct TagNamespacesListInput {}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SessionStartInput {
    /// Absolute path to the project's root directory (the session's working directory).
    pub project_path: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MemoryStoreEdgeInput {
    /// Source memory ID (mem_xxx)
    pub source_id: String,
    /// Target memory ID (mem_xxx)
    pub target_id: String,
    /// Relationship type: "parent" (target is a broader principle/context this
    /// falls under) | "child" (target is a specific instance of this) |
    /// "sibling" (a peer, no hierarchy implied)
    pub relationship: String,
    /// Optional lifecycle status: "active" (default, confirmed) or "pending"
    /// (a suggestion awaiting user review in the dashboard).
    #[serde(default)]
    pub status: Option<String>,
    /// Short rationale for the connection, shown to the user during review.
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MemoryUpdateEdgeInput {
    /// Edge ID to update (edge_xxx)
    pub id: String,
    /// New relationship: "parent" | "child" | "sibling". Omit to keep current.
    #[serde(default)]
    pub relationship: Option<String>,
    /// New rationale shown during review. Omit to keep current.
    #[serde(default)]
    pub reason: Option<String>,
    /// New mention anchor text. Omit to keep current.
    #[serde(default)]
    pub link_text: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MemoryGetEdgesInput {
    /// Memory ID (mem_xxx) to get connections for
    pub memory_id: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MemoryTreeInput {
    /// Project name, i.e. the value of its project:* tag (e.g. "mynd")
    pub project: String,
    /// Which store to walk: "space" (default, "workspace" is still accepted; also holds personal
    /// memories) or "org"
    #[serde(default)]
    pub layer: Option<String>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct MemoryProposeInput {
    /// Project the fix belongs to (its project:* value)
    pub project: String,
    /// "space" (default, "workspace" is still accepted) or "org": the store the ops apply to
    #[serde(default)]
    pub layer: Option<String>,
    /// The audit check that found this: no-root, orphan, several-homes,
    /// broken-pointer, stale-pointer, oversized-index, bloated, legacy,
    /// cross-reference or duplicate
    pub kind: String,
    /// One line the user reads first, e.g. "File 'Old matrix notes' under Sync"
    pub summary: String,
    /// Why this fix is right, in one or two sentences
    pub reason: String,
    /// The writes, in the order they must happen. Empty only for kind "duplicate".
    #[serde(default)]
    pub ops: Vec<crate::proposals::ProposalOp>,
    /// Revise this pending proposal in place instead of adding a new one
    #[serde(default)]
    pub replaces: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MemoryAuditPromptInput {
    /// Project to audit (its project:* value)
    pub project: String,
}

#[derive(Clone)]
pub struct Mynd {
    store: Arc<SqliteStore>,
    org_store: Option<Arc<SqliteStore>>,
    sync_trigger: Option<Arc<tokio::sync::Notify>>,
    org_sync_trigger: Option<Arc<tokio::sync::Notify>>,
    events: Option<tokio::sync::broadcast::Sender<serde_json::Value>>,
    hive_identity: Option<crate::hive::identity::DeviceIdentity>,
    scope: Arc<std::sync::RwLock<Option<SessionScope>>>,
    global_config: PathBuf,
}

/// The project an MCP session works in.
#[derive(Debug, Clone)]
pub struct SessionScope {
    pub project: String,
    pub project_dir: PathBuf,
}

impl SessionScope {
    fn from_config(config: &crate::config::MyndConfig) -> Option<Self> {
        Some(Self {
            project: config.project_name.clone(),
            project_dir: config.project_dir.clone()?,
        })
    }
}

impl Mynd {
    #[cfg(test)]
    pub fn new(store: SqliteStore) -> Self {
        Self {
            store: Arc::new(store),
            org_store: None,
            sync_trigger: None,
            org_sync_trigger: None,
            events: None,
            hive_identity: None,
            scope: Arc::default(),
            // Never the config of whoever runs the tests.
            global_config: PathBuf::from("/nonexistent/config.toml"),
        }
    }

    pub fn with_store(store: Arc<SqliteStore>) -> Self {
        Self {
            store,
            org_store: None,
            sync_trigger: None,
            org_sync_trigger: None,
            events: None,
            hive_identity: None,
            scope: Arc::default(),
            global_config: crate::config::global_config_path(),
        }
    }

    pub fn with_sync(store: Arc<SqliteStore>, trigger: Arc<tokio::sync::Notify>) -> Self {
        Self {
            store,
            org_store: None,
            sync_trigger: Some(trigger),
            org_sync_trigger: None,
            events: None,
            hive_identity: None,
            scope: Arc::default(),
            global_config: crate::config::global_config_path(),
        }
    }

    /// Attaches the org-layer store. No-op on the org layer's absence — every
    /// org-layer tool path checks `self.org_store` and degrades to "org layer
    /// not configured" or "skip" rather than assuming this was called.
    pub fn with_org_store(mut self, org_store: Arc<SqliteStore>) -> Self {
        self.org_store = Some(org_store);
        self
    }

    /// Lets an org-layer write wake the org sync loop immediately, the same
    /// way `with_sync`'s trigger does for the primary store. Optional —
    /// without it, org syncs still happen, just only on the interval timer.
    pub fn with_org_sync_trigger(mut self, trigger: Arc<tokio::sync::Notify>) -> Self {
        self.org_sync_trigger = Some(trigger);
        self
    }

    /// Broadcasts a "changed" signal to dashboard SSE subscribers whenever a
    /// memory or edge is created/updated/deleted through this MCP handle.
    pub fn with_events(mut self, tx: tokio::sync::broadcast::Sender<serde_json::Value>) -> Self {
        self.events = Some(tx);
        self
    }

    /// Enables push-on-change (Plan 2 Task 11) for memory_store/memory_update
    /// calls made through this MCP handle: a successful write spawns a
    /// best-effort push to currently-online peers, signed with `identity`.
    pub fn with_hive(mut self, identity: crate::hive::identity::DeviceIdentity) -> Self {
        self.hive_identity = Some(identity);
        self
    }

    /// Puts the session in the project `dir` belongs to, if any. For stdio
    /// servers, which agents start in the project folder.
    pub fn with_session_dir(self, dir: &Path) -> Self {
        match crate::config::load_config(dir) {
            Ok(config) => self.set_scope(&config),
            Err(e) => tracing::warn!("no session project for {}: {e:#}", dir.display()),
        }
        self
    }

    pub fn with_global_config(mut self, path: PathBuf) -> Self {
        self.global_config = path;
        self
    }

    fn set_scope(&self, config: &crate::config::MyndConfig) {
        *self.scope.write().unwrap() = SessionScope::from_config(config);
    }

    /// The space of the session's project; `None` outside a project.
    pub(crate) async fn session_space(&self) -> anyhow::Result<Option<String>> {
        let Some(scope) = self.scope.read().unwrap().clone() else {
            return Ok(None);
        };
        let dir = Some(scope.project_dir.as_path());
        let space = self.resolve_space(&scope.project, dir, None).await?;
        Ok(Some(space))
    }

    async fn resolve_space(
        &self,
        project: &str,
        project_dir: Option<&Path>,
        fallback: Option<&str>,
    ) -> anyhow::Result<String> {
        let overrides =
            crate::config::load_space_overrides(&self.global_config).unwrap_or_else(|e| {
                tracing::warn!("ignoring [spaces]: {e:#}");
                Default::default()
            });
        let home = crate::config::home_dir();
        crate::space::resolve(
            &self.store,
            project,
            &overrides,
            project_dir,
            &home,
            fallback,
        )
        .await
    }

    /// `tags` for a new space-layer memory, with the space it belongs in: its
    /// project's, else `hint`, else the session's, else the one `tags` names.
    pub(crate) async fn file_in_space(
        &self,
        tags: &[String],
        hint: Option<&str>,
    ) -> anyhow::Result<Vec<String>> {
        let mut tags = crate::store::normalize_tags(tags);
        let fallback = match hint {
            Some(hint) => Some(hint.to_string()),
            None => self.session_space().await?,
        }
        .or_else(|| crate::space::space_tag(&tags).map(str::to_string));
        let space = match tags.iter().find_map(|t| t.strip_prefix("project:")) {
            Some(project) => {
                let scope = self.scope.read().unwrap().clone();
                let dir = scope
                    .filter(|s| s.project.to_lowercase() == project)
                    .map(|s| s.project_dir);
                Some(
                    self.resolve_space(project, dir.as_deref(), fallback.as_deref())
                        .await?,
                )
            }
            None => fallback,
        };
        crate::space::set_space_tag(&mut tags, space.as_deref());
        Ok(tags)
    }

    fn notify_change(&self) {
        if let Some(tx) = &self.events {
            let _ = tx.send(serde_json::json!({ "type": "changed" }));
        }
    }

    /// Spawns a best-effort push-on-change attempt after a successful
    /// store()/update() call, if Hive Mode is enabled on this handle. Ids are
    /// pushed one after another, in order: a peer only creates a content
    /// link's edge when the target already exists there, so a child must
    /// land before the parent that links to it.
    fn spawn_hive_push(&self, memory_ids: &[&str]) {
        if let Some(identity) = &self.hive_identity {
            let (store, identity) = (self.store.clone(), identity.clone());
            let ids: Vec<String> = memory_ids.iter().map(|id| id.to_string()).collect();
            tokio::spawn(async move {
                for id in ids {
                    crate::hive::sync_loop::push_memory_change_to_online_peers(
                        store.clone(),
                        identity.clone(),
                        id,
                    )
                    .await;
                }
            });
        }
    }

    /// Rejects content whose title+content token count exceeds the
    /// dashboard-configurable `max_content_tokens` guardrail (default
    /// `DEFAULT_MAX_CONTENT_TOKENS`). Applied to both `memory_store` and
    /// `memory_update` so the limit holds on edits too, not just creation.
    /// Takes the target store explicitly so an org-layer write is checked
    /// against the org store's own configured limit, not the primary
    /// store's.
    async fn check_content_size(
        &self,
        store: &SqliteStore,
        title: &str,
        content: &str,
    ) -> Result<(), ErrorData> {
        store
            .check_content_size(title, content)
            .await
            .map_err(|e| ErrorData::invalid_params(e.to_string(), None))
    }

    /// The store a memory of `layer` lives in: org for the org layer (an
    /// error when no org store is configured), the primary store otherwise.
    fn store_for_layer(&self, layer: &crate::model::Layer) -> Result<&Arc<SqliteStore>, ErrorData> {
        if *layer != crate::model::Layer::Org {
            return Ok(&self.store);
        }
        self.org_store.as_ref().ok_or_else(|| {
            ErrorData::invalid_params(
                "org layer not configured: set [org_sync] in the global config",
                None,
            )
        })
    }

    /// Tries the primary store first, then the org store if configured.
    /// Returns the store that has a memory with this id, or `None` if
    /// neither does. Used by every ID-addressed tool (recall/update/delete)
    /// so a caller never needs to know which layer an id belongs to.
    async fn find_owning_store(&self, id: &str) -> Result<Option<&Arc<SqliteStore>>, ErrorData> {
        if self
            .store
            .recall_by_id(id)
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?
            .is_some()
        {
            return Ok(Some(&self.store));
        }
        if let Some(org) = &self.org_store {
            match org.recall_by_id(id).await {
                Ok(Some(_)) => return Ok(Some(org)),
                Ok(None) => {}
                Err(e) => {
                    tracing::warn!(
                        "org store lookup failed for id {id}: {e:#}; treating as not found in org"
                    );
                }
            }
        }
        Ok(None)
    }

    pub async fn do_memory_store(&self, p: MemoryStoreInput) -> Result<CallToolResult, ErrorData> {
        let id = format!("mem_{}", uuid::Uuid::new_v4().simple());
        let title = p.title.clone();

        let layer = p.layer.as_deref().unwrap_or("space");
        let parsed_layer = layer
            .parse::<crate::model::Layer>()
            .map_err(|e| ErrorData::invalid_params(e.to_string(), None))?;

        let memory_type = p.memory_type.as_deref().unwrap_or("project");
        memory_type
            .parse::<crate::model::MemoryType>()
            .map_err(|e| ErrorData::invalid_params(e.to_string(), None))?;

        let target_store = self.store_for_layer(&parsed_layer)?;

        self.check_content_size(target_store, &p.title, &p.content)
            .await?;
        target_store
            .check_root_unique(&id, &p.tags)
            .await
            .map_err(|e| ErrorData::invalid_params(e.to_string(), None))?;

        let parent = match (p.parent_id.as_deref(), p.pointer.as_deref()) {
            (None, None) => None,
            (Some(pid), Some(ptr)) => {
                let ptr = crate::store::validate_pointer(ptr)
                    .map_err(|e| ErrorData::invalid_params(e.to_string(), None))?;
                let exists = target_store
                    .recall_by_id(pid)
                    .await
                    .map_err(|e| ErrorData::internal_error(e.to_string(), None))?
                    .is_some();
                if !exists {
                    return Err(ErrorData::invalid_params(
                        format!(
                            "parent {pid} not found in the {layer} store: a memory's home must live in the same store as the memory"
                        ),
                        None,
                    ));
                }
                Some((pid, ptr))
            }
            _ => {
                return Err(ErrorData::invalid_params(
                    "parent_id and pointer must be passed together",
                    None,
                ));
            }
        };

        let tags = if parsed_layer == crate::model::Layer::Space {
            self.file_in_space(&p.tags, None)
                .await
                .map_err(|e| ErrorData::internal_error(e.to_string(), None))?
        } else {
            p.tags
        };
        let row = crate::store::NewMemoryRow {
            id: &id,
            title: &p.title,
            content: &p.content,
            tags: &tags,
            token_count: p.token_count,
            layer,
            memory_type,
        };
        let mut parent_oversized = false;
        match parent {
            Some((pid, ptr)) => {
                parent_oversized = target_store
                    .store_with_parent(&row, pid, ptr)
                    .await
                    .map_err(|e| ErrorData::internal_error(e.to_string(), None))?
                    .parent_oversized;
            }
            None => target_store
                .store(&row)
                .await
                .map_err(|e| ErrorData::internal_error(e.to_string(), None))?,
        }
        let trigger = if parsed_layer == crate::model::Layer::Org {
            &self.org_sync_trigger
        } else {
            &self.sync_trigger
        };
        if let Some(t) = trigger {
            t.notify_one();
        }
        self.notify_change();
        let mut out = json!({ "id": id, "title": title });
        if let Some((pid, _)) = parent {
            self.spawn_hive_push(&[&id, pid]);
            out["parent_id"] = json!(pid);
            out["parent_oversized"] = json!(parent_oversized);
        } else {
            self.spawn_hive_push(&[&id]);
        }
        Ok(CallToolResult::structured(out))
    }

    pub async fn do_memory_recall(
        &self,
        p: MemoryRecallInput,
    ) -> Result<CallToolResult, ErrorData> {
        let entry = if let Some(ref id) = p.id {
            match self.find_owning_store(id).await? {
                Some(store) => store.recall_by_id(id).await,
                None => Ok(None),
            }
        } else if let Some(ref title) = p.title {
            match self.store.recall_by_title(title).await {
                Ok(Some(e)) => Ok(Some(e)),
                Ok(None) => match &self.org_store {
                    Some(org) => match org.recall_by_title(title).await {
                        Ok(found) => Ok(found),
                        Err(e) => {
                            tracing::warn!(
                                "org store recall_by_title failed: {e:#}; treating as not found in org"
                            );
                            Ok(None)
                        }
                    },
                    None => Ok(None),
                },
                Err(e) => Err(e),
            }
        } else {
            return Err(ErrorData::invalid_params(
                "provide either 'id' or 'title'",
                None,
            ));
        }
        .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;

        match entry {
            None => Ok(CallToolResult::structured(json!({ "found": false }))),
            Some(e) => Ok(CallToolResult::structured(json!({
                "found": true,
                "id": e.id,
                "title": e.title,
                "content": e.content,
                "tags": e.tags,
                "created_at": e.created_at,
                "updated_at": e.updated_at,
                "layer": crate::model::public_layer(&e.layer),
                "memory_type": e.memory_type,
            }))),
        }
    }

    /// Runs the query/tags search logic against a single store. Factored out
    /// of `do_memory_search` so it can be run once for the primary store and
    /// once more for the org store, merging results with primary-first
    /// priority.
    async fn search_in(
        &self,
        store: &SqliteStore,
        query: Option<&str>,
        tags: Option<&[String]>,
        limit: i64,
    ) -> Result<Vec<crate::store::MemoryEntry>, ErrorData> {
        match (query, tags) {
            (Some(q), Some(tags)) => {
                let expr =
                    crate::tag_query::TagExpr::and_all(tags).expect("tags checked non-empty above");
                let candidates = store
                    .search(q, 50)
                    .await
                    .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
                let mut filtered: Vec<_> = candidates
                    .into_iter()
                    .filter(|e| expr.eval(&e.tags))
                    .collect();
                filtered.truncate(limit as usize);
                Ok(filtered)
            }
            (Some(q), None) => store
                .search(q, limit)
                .await
                .map_err(|e| ErrorData::internal_error(e.to_string(), None)),
            (None, Some(tags)) => {
                let expr =
                    crate::tag_query::TagExpr::and_all(tags).expect("tags checked non-empty above");
                let mut results = store
                    .find_by_tag_expr(&expr)
                    .await
                    .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
                results.truncate(limit as usize);
                Ok(results)
            }
            (None, None) => unreachable!("caller returns early before calling this"),
        }
    }

    pub async fn do_memory_search(
        &self,
        p: MemorySearchInput,
    ) -> Result<CallToolResult, ErrorData> {
        let limit = p.limit.unwrap_or(5).clamp(1, 10);
        let query = p.query.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let tags = p.tags.filter(|t| !t.is_empty());

        if query.is_none() && tags.is_none() {
            return Ok(CallToolResult::structured(json!({
                "count": 0,
                "results": [],
            })));
        }

        let mut hits = self
            .search_in(&self.store, query, tags.as_deref(), limit)
            .await?;

        if hits.len() < limit as usize
            && let Some(org) = &self.org_store
        {
            match self
                .search_in(org, query, tags.as_deref(), limit - hits.len() as i64)
                .await
            {
                Ok(org_hits) => hits.extend(org_hits),
                Err(e) => {
                    tracing::warn!(
                        "org store search failed: {}; showing primary results only",
                        e.message
                    );
                }
            }
        }

        let results: Vec<_> = hits
            .iter()
            .map(|h| {
                let snippet: String = h.content.chars().take(200).collect();
                json!({
                    "id": h.id,
                    "title": h.title,
                    "snippet": snippet,
                    "tags": h.tags,
                    "layer": crate::model::public_layer(&h.layer),
                })
            })
            .collect();
        Ok(CallToolResult::structured(json!({
            "count": results.len(),
            "results": results,
        })))
    }

    /// Returns the tag namespace registry (color, allowed values,
    /// single_value flag, and human-written description per namespace) so
    /// an agent can pick correct namespaces/values instead of inventing new
    /// ones. Call this before tagging a new or edited memory.
    pub async fn do_tag_namespaces_list(
        &self,
        _p: TagNamespacesListInput,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(CallToolResult::structured(
            self.store.tag_namespace_registry().await,
        ))
    }

    pub async fn do_memory_update(
        &self,
        p: MemoryUpdateInput,
    ) -> Result<CallToolResult, ErrorData> {
        // Fetch current state to fill in unchanged fields
        let owning_store = match self.find_owning_store(&p.id).await? {
            Some(s) => s,
            None => {
                return Ok(CallToolResult::structured(json!({
                    "updated": false,
                    "id": p.id,
                })));
            }
        };
        let current = match owning_store
            .recall_by_id(&p.id)
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?
        {
            Some(c) => c,
            // Vanished between find_owning_store's existence check and this
            // fetch (e.g. a concurrent delete on a shared, cloned store).
            // Treat identically to "never existed" rather than panicking.
            None => {
                return Ok(CallToolResult::structured(json!({
                    "updated": false,
                    "id": p.id,
                })));
            }
        };
        let title = p.title.as_deref().unwrap_or(&current.title);
        let content = p.content.as_deref().unwrap_or(&current.content);
        let tags = p.tags.as_deref().unwrap_or(&current.tags);

        self.check_content_size(owning_store, title, content)
            .await?;
        owning_store
            .check_root_unique(&p.id, tags)
            .await
            .map_err(|e| ErrorData::invalid_params(e.to_string(), None))?;

        let updated = owning_store
            .update(&p.id, title, content, tags)
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        if updated {
            self.notify_change();
            self.spawn_hive_push(&[&p.id]);
        }
        Ok(CallToolResult::structured(json!({
            "updated": updated,
            "id": p.id,
        })))
    }

    pub async fn do_memory_delete(
        &self,
        p: MemoryDeleteInput,
    ) -> Result<CallToolResult, ErrorData> {
        if !p.confirm {
            return Err(ErrorData::invalid_params(
                "Deletion is permanent and requires confirm: true. Confirm with the user first.",
                None,
            ));
        }
        let (deleted, impact) = match self.find_owning_store(&p.id).await? {
            Some(store) => {
                let impact = store
                    .delete_impact(&p.id)
                    .await
                    .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
                let deleted = store
                    .delete(&p.id)
                    .await
                    .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
                (deleted, if deleted { impact } else { Default::default() })
            }
            None => (false, crate::store::DeleteImpact::default()),
        };
        if deleted {
            self.notify_change();
        }
        Ok(CallToolResult::structured(json!({
            "deleted": deleted,
            "id": p.id,
            "dangling_in": impact.dangling_in,
            "orphaned_children": impact.orphaned_children,
        })))
    }

    async fn do_memory_list_prompt(&self) -> Result<Vec<PromptMessage>, ErrorData> {
        let memories = self
            .store
            .list_memories(50, 0)
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        let org_memories = match &self.org_store {
            Some(org) => match org.list_memories(50, 0).await {
                Ok(m) => m,
                Err(e) => {
                    tracing::warn!("org store list_memories failed: {e:#}; omitting org memories");
                    vec![]
                }
            },
            None => vec![],
        };
        let count = memories.len() + org_memories.len();
        let body = if memories.is_empty() && org_memories.is_empty() {
            "No memories stored yet. Use memory_store to add some.".to_string()
        } else {
            let mut lines: Vec<String> = memories
                .iter()
                .map(|m| {
                    let tags = if m.tags.is_empty() {
                        String::new()
                    } else {
                        format!(" [{}]", single_line(&m.tags.join(", ")))
                    };
                    format!("• {} — {}{}", m.id, single_line(&m.title), tags)
                })
                .collect();
            lines.extend(org_memories.iter().map(|m| {
                let tags = if m.tags.is_empty() {
                    String::new()
                } else {
                    format!(" [{}]", single_line(&m.tags.join(", ")))
                };
                format!("• {} — {}{} [org]", m.id, single_line(&m.title), tags)
            }));
            format!(
                "Mynd Memory List ({count} memories):\n\n{}",
                lines.join("\n")
            )
        };
        Ok(vec![PromptMessage::new_text(Role::User, body)])
    }

    async fn do_memory_status_prompt(&self) -> Result<Vec<PromptMessage>, ErrorData> {
        let count = self
            .store
            .count()
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        let org_count = match &self.org_store {
            Some(org) => match org.count().await {
                Ok(c) => c,
                Err(e) => {
                    tracing::warn!("org store count failed: {e:#}; treating org count as 0");
                    0
                }
            },
            None => 0,
        };
        let count = count + org_count;
        let recent = self
            .store
            .list_memories(5, 0)
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;

        let mut recent_lines: Vec<String> = recent
            .iter()
            .map(|m| format!("  \u{2022} {} \u{2014} {}", m.id, single_line(&m.title)))
            .collect();

        if recent_lines.len() < 5
            && let Some(org) = &self.org_store
        {
            match org.list_memories(5, 0).await {
                Ok(org_recent) => {
                    recent_lines.extend(org_recent.iter().take(5 - recent_lines.len()).map(|m| {
                        format!(
                            "  \u{2022} {} \u{2014} {} [org]",
                            m.id,
                            single_line(&m.title)
                        )
                    }));
                }
                Err(e) => {
                    tracing::warn!(
                        "org store list_memories failed: {e:#}; showing primary recents only"
                    );
                }
            }
        }

        let mut parts = vec![
            "Mynd Status".to_string(),
            "\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}".to_string(),
            format!("Total memories: {count}"),
        ];
        if !recent_lines.is_empty() {
            parts.push("\nRecent memories:".to_string());
            parts.extend(recent_lines);
        }
        parts.push("\nTip: Use /memory-list to browse all memories, or /memory-search <query> to find specific ones.".to_string());

        Ok(vec![PromptMessage::new_text(Role::User, parts.join("\n"))])
    }

    async fn do_memory_search_prompt(
        &self,
        p: MemorySearchPromptInput,
    ) -> Result<Vec<PromptMessage>, ErrorData> {
        let trimmed = p.query.trim().to_string();
        let hits = if trimmed.is_empty() {
            vec![]
        } else {
            let mut hits = self
                .search_in(&self.store, Some(&trimmed), None, 10)
                .await?;
            if hits.len() < 10
                && let Some(org) = &self.org_store
            {
                match self
                    .search_in(org, Some(&trimmed), None, 10 - hits.len() as i64)
                    .await
                {
                    Ok(org_hits) => hits.extend(org_hits),
                    Err(e) => {
                        tracing::warn!(
                            "org store search failed: {}; showing primary results only",
                            e.message
                        );
                    }
                }
            }
            hits
        };
        let body = if hits.is_empty() {
            format!(
                "No memories found matching \"{}\".\n\nTip: Try broader keywords or use /memory-list to browse all memories.",
                p.query
            )
        } else {
            let lines: Vec<String> = hits
                .iter()
                .map(|h| {
                    let snippet: String = h.content.chars().take(200).collect();
                    format!(
                        "\u{2022} {} \u{2014} {}\n  {}",
                        h.id,
                        single_line(&h.title),
                        single_line(&snippet)
                    )
                })
                .collect();
            format!(
                "Search results for \"{}\" ({} found):\n{DATA_NOTICE}\n\n{}\n\nUse memory_recall with an ID for full content.",
                p.query,
                hits.len(),
                lines.join("\n\n")
            )
        };
        Ok(vec![PromptMessage::new_text(Role::User, body)])
    }

    async fn do_memory_edit_prompt(
        &self,
        p: MemoryIdInput,
    ) -> Result<Vec<PromptMessage>, ErrorData> {
        let mem = self
            .store
            .recall_by_id(&p.id)
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?
            .ok_or_else(|| ErrorData::invalid_params(format!("Memory {} not found", p.id), None))?;
        let tags = mem.tags.join(", ");
        let body = format!(
            "Memory to edit ({DATA_NOTICE}):\n\
             ━━━━━━━━━━━━━━\n\
             ID:      {}\n\
             Title:   {}\n\
             Tags:    {}\n\
             Content:\n{}\n\
             ━━━━━━━━━━━━━━\n\n\
             Ask the user what changes they want to make, then call memory_update with ID {} to save.\n\
             You can update content and/or tags. Omit fields you are not changing.",
            mem.id,
            single_line(&mem.title),
            single_line(&tags),
            mem.content,
            mem.id
        );
        Ok(vec![PromptMessage::new_text(Role::User, body)])
    }

    async fn do_memory_flag_prompt(
        &self,
        p: MemoryFlagInput,
    ) -> Result<Vec<PromptMessage>, ErrorData> {
        let mem = self
            .store
            .recall_by_id(&p.id)
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?
            .ok_or_else(|| ErrorData::invalid_params(format!("Memory {} not found", p.id), None))?;
        // `mem` above already confirmed p.id exists, so `None` here would
        // mean it was deleted in the instant between that fetch and this
        // insert — vanishingly unlikely, and internal_error is the right
        // shape for it (a normal caller can't hit this any other way).
        self.store
            .create_feedback(&p.id, &p.reason, p.note.as_deref())
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?
            .ok_or_else(|| {
                ErrorData::internal_error(format!("memory {} vanished mid-flag", p.id), None)
            })?;
        let body = format!(
            "Flagged memory \"{}\" ({}) as \"{}\".\n\
             A feedback record has been created and will appear in the dashboard under Feedback.\n\
             The memory has not been deleted — it remains available until a human reviews the flag.\n\
             {}",
            single_line(&mem.title),
            mem.id,
            single_line(&p.reason),
            p.note
                .as_ref()
                .map(|n| format!("Note: {n}"))
                .unwrap_or_default()
        );
        Ok(vec![PromptMessage::new_text(Role::User, body)])
    }

    pub async fn do_memory_propose(
        &self,
        p: MemoryProposeInput,
    ) -> Result<CallToolResult, ErrorData> {
        let invalid = |m: String| ErrorData::invalid_params(m, None);
        if !crate::proposals::PROPOSAL_KINDS.contains(&p.kind.as_str()) {
            return Err(invalid(format!(
                "unknown kind {:?}; use one of {}",
                p.kind,
                crate::proposals::PROPOSAL_KINDS.join(", ")
            )));
        }
        if (p.kind == "duplicate") != p.ops.is_empty() {
            return Err(invalid(
                "ops must be empty for kind duplicate and non-empty for every other kind".into(),
            ));
        }
        let layer = p.layer.as_deref().unwrap_or("space");
        let parsed = layer
            .parse::<crate::model::Layer>()
            .map_err(|e| invalid(e.to_string()))?;
        let target = if parsed == crate::model::Layer::Org {
            self.org_store.as_ref().ok_or_else(|| {
                invalid("org layer not configured: set [org_sync] in the global config".into())
            })?
        } else {
            &self.store
        };
        let mut base = target
            .validate_proposal_ops(&p.ops)
            .await
            .map_err(|e| invalid(e.to_string()))?;
        let project = p.project.trim().to_lowercase();
        let entry = crate::proposals::NewProposal {
            project: &project,
            layer: &parsed.to_string(),
            kind: &p.kind,
            summary: &p.summary,
            reason: &p.reason,
            ops: &p.ops,
        };
        let internal = |e: anyhow::Error| ErrorData::internal_error(e.to_string(), None);
        let (id, replaced) = match &p.replaces {
            Some(old) => {
                // A revision keeps the original base: the resumed agent
                // rewrites from what it recalled back then, so a memory edited
                // since must still read as stale on apply.
                if let Some(original) = self.store.get_proposal(old).await.map_err(internal)? {
                    for (id, hash) in original.base {
                        base.entry(id).and_modify(|h| *h = hash);
                    }
                }
                if !self
                    .store
                    .replace_proposal(old, &entry, &base)
                    .await
                    .map_err(internal)?
                {
                    return Err(invalid(format!("no pending proposal {old} to replace")));
                }
                (old.clone(), true)
            }
            None => (
                self.store
                    .create_proposal(&entry, &base)
                    .await
                    .map_err(internal)?,
                false,
            ),
        };
        if let Some(tx) = &self.events {
            let _ = tx.send(json!({ "type": "audit_proposals" }));
        }
        Ok(CallToolResult::structured(json!({
            "id": id,
            "status": "pending",
            "replaced": replaced,
        })))
    }

    pub async fn do_memory_audit_prompt(
        &self,
        p: MemoryAuditPromptInput,
    ) -> Result<Vec<PromptMessage>, ErrorData> {
        let body = crate::audit_prompt::build_audit_prompt(&self.store, p.project.trim(), "space")
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        Ok(vec![PromptMessage::new_text(Role::User, body)])
    }

    async fn do_review_feedback_prompt(&self) -> Result<Vec<PromptMessage>, ErrorData> {
        let open_items = self
            .store
            .list_feedback(None, Some("pending"))
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;

        if open_items.is_empty() {
            return Ok(vec![PromptMessage::new_text(
                Role::User,
                "No open feedback items. All flagged memories have been reviewed.\n\
                 Tip: Use /memory-flag <id> to flag a memory that needs attention."
                    .to_string(),
            )]);
        }

        let mut lines = vec![
            format!("Open Feedback Items ({} total)", open_items.len()),
            DATA_NOTICE.to_string(),
            "\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}".to_string(),
        ];

        for (i, item) in open_items.iter().enumerate() {
            let note = single_line(item.note.as_deref().unwrap_or("(no note)"));
            lines.push(format!(
                "\n{}. [{}] Memory: {} | {}\n   Note: {}",
                i + 1,
                single_line(&item.signal),
                item.memory_id,
                item.id,
                note
            ));
        }

        lines.push("\n\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}\u{2501}".to_string());
        lines.push("For each item, choose an action:".to_string());
        lines.push(
            "  \u{2022} Fix the memory \u{2014} call memory_update with the memory ID".to_string(),
        );
        lines.push(
            "  \u{2022} Delete if truly wrong \u{2014} call memory_delete with confirm:true"
                .to_string(),
        );
        lines.push("\nAsk the user how to handle each item before taking action.".to_string());

        Ok(vec![PromptMessage::new_text(Role::User, lines.join("\n"))])
    }

    pub async fn do_session_start(
        &self,
        p: SessionStartInput,
    ) -> Result<CallToolResult, ErrorData> {
        let canon = std::fs::canonicalize(&p.project_path).map_err(|_| {
            ErrorData::invalid_params(
                format!("project_path does not exist: {}", p.project_path),
                None,
            )
        })?;
        if !canon.is_dir() {
            return Err(ErrorData::invalid_params(
                "project_path is not a directory",
                None,
            ));
        }

        let config = crate::config::load_config(&canon)
            .map_err(|e| ErrorData::invalid_params(e.to_string(), None))?;
        self.set_scope(&config);

        let result =
            crate::session::execute_session_start(&config, &self.store, self.org_store.as_deref())
                .await
                .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;

        if !result.is_empty()
            && let Err(e) = self
                .store
                .log_session_start(&canon.to_string_lossy(), &result)
                .await
        {
            tracing::warn!("failed to write session_start_log entry: {e:#}");
        }

        Ok(CallToolResult::structured(result.to_json()))
    }

    pub async fn do_memory_tree(&self, p: MemoryTreeInput) -> Result<CallToolResult, ErrorData> {
        let project = p.project.trim();
        if project.is_empty() {
            return Err(ErrorData::invalid_params("project must not be empty", None));
        }
        let layer = p.layer.as_deref().unwrap_or("space");
        let parsed = layer
            .parse::<crate::model::Layer>()
            .map_err(|e| ErrorData::invalid_params(e.to_string(), None))?;
        let tree = self
            .store_for_layer(&parsed)?
            .memory_tree(project)
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        Ok(CallToolResult::structured(json!({
            "project": project.to_lowercase(),
            "layer": crate::model::public_layer(layer),
            "root_id": tree.root_id,
            "nodes": tree.nodes,
        })))
    }
}

#[tool_router]
impl Mynd {
    #[tool(
        description = "Store a memory, preference, or project context for future recall across sessions. Use when the user explicitly asks to remember something, or when important context should persist beyond this session. Call tag_namespaces_list first to pick tags that match the project's existing namespaces/values rather than inventing new ones. To file the memory under an index, pass parent_id (the index's id) and pointer (one line saying what this memory contains and when to open it); the server appends `- [pointer](child:<new id>)` to the parent in the same write. A response with parent_oversized: true means the parent index should be split."
    )]
    async fn memory_store(
        &self,
        Parameters(p): Parameters<MemoryStoreInput>,
    ) -> Result<CallToolResult, ErrorData> {
        self.do_memory_store(p).await
    }

    #[tool(
        description = "List the tag namespace registry: color, allowed values, single_value flag, and a human-written description per namespace (e.g. what \"topic\" vs \"status\" means for this project). Call before choosing tags for memory_store or memory_update — reuse an existing namespace/value when one fits; only fall back to a new bare (non-namespaced) tag for a genuine one-off."
    )]
    async fn tag_namespaces_list(
        &self,
        Parameters(p): Parameters<TagNamespacesListInput>,
    ) -> Result<CallToolResult, ErrorData> {
        self.do_tag_namespaces_list(p).await
    }

    #[tool(
        description = "Recall a memory by exact title or ID. Returns full content. Use memory_search to find candidates first."
    )]
    async fn memory_recall(
        &self,
        Parameters(p): Parameters<MemoryRecallInput>,
    ) -> Result<CallToolResult, ErrorData> {
        self.do_memory_recall(p).await
    }

    #[tool(
        description = "Search stored memories by keyword (FTS). Returns ranked snippets to conserve context — use memory_recall with an id for full content. Default 5 results, max 10."
    )]
    async fn memory_search(
        &self,
        Parameters(p): Parameters<MemorySearchInput>,
    ) -> Result<CallToolResult, ErrorData> {
        self.do_memory_search(p).await
    }

    #[tool(
        description = "Update an existing memory's content or tags by id. Providing tags replaces all tags on the memory — call tag_namespaces_list first if you're changing tags, to stay consistent with the project's registered namespaces."
    )]
    async fn memory_update(
        &self,
        Parameters(p): Parameters<MemoryUpdateInput>,
    ) -> Result<CallToolResult, ErrorData> {
        self.do_memory_update(p).await
    }

    #[tool(
        description = "Permanently delete a memory by id. Requires confirm=true; always confirm with the user before calling. The response lists dangling_in (memories whose content still links here) and orphaned_children (memories this was the only home of), so you can offer to remove the stale links and re-home the children."
    )]
    async fn memory_delete(
        &self,
        Parameters(p): Parameters<MemoryDeleteInput>,
    ) -> Result<CallToolResult, ErrorData> {
        self.do_memory_delete(p).await
    }

    #[tool(
        description = "Call once at the start of a session, unless a <mynd-context> block is already present, when the project's instruction file (CLAUDE.md or AGENTS.md) says its memory lives in Mynd. Returns the project's root index and configured recalls."
    )]
    async fn mynd_session_start(
        &self,
        Parameters(p): Parameters<SessionStartInput>,
    ) -> Result<CallToolResult, ErrorData> {
        self.do_session_start(p).await
    }

    #[tool(
        description = "Store a confirmed connection between two memories. Use after the user or Claude explicitly decides two memories are related. Valid relationships: parent (target is a broader principle/context source falls under), child (target is a specific instance of source), sibling (a peer, no hierarchy)."
    )]
    async fn memory_store_edge(
        &self,
        Parameters(p): Parameters<MemoryStoreEdgeInput>,
    ) -> Result<CallToolResult, ErrorData> {
        self.do_memory_store_edge(p).await
    }

    pub async fn do_memory_store_edge(
        &self,
        p: MemoryStoreEdgeInput,
    ) -> Result<CallToolResult, ErrorData> {
        use crate::model::EdgeCreate;
        let status = p.status.as_deref().unwrap_or("active");
        if !["active", "pending"].contains(&status) {
            return Err(ErrorData::invalid_params(
                "status must be \"active\" or \"pending\"",
                None,
            ));
        }
        let primary_result = self
            .store
            .create_edge_with_status(
                &p.source_id,
                &p.target_id,
                &p.relationship,
                status,
                None,
                p.reason.as_deref(),
            )
            .await;
        let result = match (&primary_result, &self.org_store) {
            (Ok(EdgeCreate::MissingEndpoint), Some(org)) => {
                match org
                    .create_edge_with_status(
                        &p.source_id,
                        &p.target_id,
                        &p.relationship,
                        status,
                        None,
                        p.reason.as_deref(),
                    )
                    .await
                {
                    Ok(r) => Ok(r),
                    Err(e) => {
                        tracing::warn!(
                            "org store lookup failed while resolving edge endpoints: {e:#}"
                        );
                        primary_result
                    }
                }
            }
            _ => primary_result,
        };
        match result {
            Ok(EdgeCreate::Created(id)) => {
                self.notify_change();
                Ok(CallToolResult::structured(json!({
                    "created": true, "id": id,
                    "source_id": p.source_id, "target_id": p.target_id, "relationship": p.relationship,
                    "status": status,
                })))
            }
            Ok(EdgeCreate::Duplicate) => Ok(CallToolResult::structured(json!({
                "created": false, "reason": "an edge between these memories with this relationship already exists",
            }))),
            Ok(EdgeCreate::MissingEndpoint) => Err(ErrorData::invalid_params(
                "source_id and target_id must both be existing, distinct memory IDs",
                None,
            )),
            Ok(EdgeCreate::InvalidRelationship) => Err(ErrorData::invalid_params(
                format!(
                    "relationship must be one of: {}",
                    crate::store::VALID_RELATIONSHIPS.join(", ")
                ),
                None,
            )),
            Err(e) => Err(ErrorData::internal_error(e.to_string(), None)),
        }
    }

    pub async fn do_memory_update_edge(
        &self,
        p: MemoryUpdateEdgeInput,
    ) -> Result<CallToolResult, ErrorData> {
        let primary = self
            .store
            .update_edge(
                &p.id,
                p.relationship.as_deref(),
                p.reason.as_deref(),
                p.link_text.as_deref(),
            )
            .await;
        let result = match (&primary, &self.org_store) {
            (Ok(false), Some(org)) => {
                match org
                    .update_edge(
                        &p.id,
                        p.relationship.as_deref(),
                        p.reason.as_deref(),
                        p.link_text.as_deref(),
                    )
                    .await
                {
                    Ok(r) => Ok(r),
                    Err(e) => {
                        tracing::warn!("org store lookup failed while updating edge: {e:#}");
                        primary
                    }
                }
            }
            _ => primary,
        };
        match result {
            Ok(true) => {
                self.notify_change();
                Ok(CallToolResult::structured(
                    json!({ "updated": true, "id": p.id }),
                ))
            }
            Ok(false) => Ok(CallToolResult::structured(
                json!({ "updated": false, "id": p.id }),
            )),
            Err(e) => Err(ErrorData::invalid_params(e.to_string(), None)),
        }
    }

    #[tool(
        description = "Update an existing connection between memories: change its relationship, reason, or link text. Use when revising a suggested connection after user feedback. Does not change status; the user approves or rejects in the dashboard."
    )]
    async fn memory_update_edge(
        &self,
        Parameters(p): Parameters<MemoryUpdateEdgeInput>,
    ) -> Result<CallToolResult, ErrorData> {
        self.do_memory_update_edge(p).await
    }

    #[tool(
        description = "Get a memory's connections to other memories, grouped by relationship: parents (broader context this falls under), children (specific instances of this), and siblings (peers, no hierarchy). Call after memory_recall to see how a memory connects to the rest of what's stored."
    )]
    async fn memory_get_edges(
        &self,
        Parameters(p): Parameters<MemoryGetEdgesInput>,
    ) -> Result<CallToolResult, ErrorData> {
        let store = self
            .find_owning_store(&p.memory_id)
            .await?
            .unwrap_or(&self.store);
        match store.get_edges_grouped(&p.memory_id).await {
            Ok(grouped) => Ok(CallToolResult::structured(
                serde_json::to_value(grouped).unwrap(),
            )),
            Err(e) => Err(ErrorData::internal_error(e.to_string(), None)),
        }
    }

    #[tool(
        description = "Get a project's memory index tree without any content: the root, every memory reachable through [pointer](child:mem_x) links, and the project's memories that walk does not reach (reachable: false): ones nothing points to, and subtrees cut off from the root. Each node lists its role, token cost, homes, outgoing pointers and outgoing [text](mem_x) cross-references. Use to audit structure or see a project's layout cheaply before deciding what to recall."
    )]
    async fn memory_tree(
        &self,
        Parameters(p): Parameters<MemoryTreeInput>,
    ) -> Result<CallToolResult, ErrorData> {
        self.do_memory_tree(p).await
    }

    #[tool(
        description = "Propose one fix to a project's memory index tree for the user to review in the dashboard. Never writes memories itself. ops are create/update writes applied together on approval, and only if none of the touched memories changed meanwhile. Pass replaces to revise a pending proposal after user feedback."
    )]
    async fn memory_propose(
        &self,
        Parameters(p): Parameters<MemoryProposeInput>,
    ) -> Result<CallToolResult, ErrorData> {
        self.do_memory_propose(p).await
    }
}

#[prompt_router]
impl Mynd {
    /// List all memories with titles and tags
    #[prompt(
        name = "memory-list",
        description = "List all stored memories with titles and tags. Use to browse what Mynd knows before searching or editing."
    )]
    async fn memory_list_prompt(&self) -> Result<Vec<PromptMessage>, ErrorData> {
        self.do_memory_list_prompt().await
    }

    /// Show the current memory count and recent activity
    #[prompt(
        name = "memory-status",
        description = "Show total memory count and recent memories. Use at the start of a session to understand what context is available."
    )]
    async fn memory_status_prompt(&self) -> Result<Vec<PromptMessage>, ErrorData> {
        self.do_memory_status_prompt().await
    }

    /// Search memories by keyword and present results
    #[prompt(
        name = "memory-search",
        description = "Search Mynd memories by keyword. Returns matching memories with content snippets. Follow up with memory_recall for full content."
    )]
    async fn memory_search_prompt(
        &self,
        Parameters(p): Parameters<MemorySearchPromptInput>,
    ) -> Result<Vec<PromptMessage>, ErrorData> {
        self.do_memory_search_prompt(p).await
    }

    /// Fetch a memory and return a prompt for editing its content or tags
    #[prompt(
        name = "memory-edit",
        description = "Fetch a specific memory by ID and present its current content for editing. After reviewing, call memory_update to save changes."
    )]
    async fn memory_edit_prompt(
        &self,
        Parameters(p): Parameters<MemoryIdInput>,
    ) -> Result<Vec<PromptMessage>, ErrorData> {
        self.do_memory_edit_prompt(p).await
    }

    /// Flag a memory as incorrect, outdated, or duplicate
    #[prompt(
        name = "memory-flag",
        description = "Flag a memory for review. Creates a feedback record with the specified reason."
    )]
    async fn memory_flag_prompt(
        &self,
        Parameters(p): Parameters<MemoryFlagInput>,
    ) -> Result<Vec<PromptMessage>, ErrorData> {
        self.do_memory_flag_prompt(p).await
    }

    /// Audit a project's index tree and propose fixes for dashboard review
    #[prompt(
        name = "memory-audit",
        description = "Audit a project's memory index tree and propose fixes, which the user reviews in the dashboard's Audit panel."
    )]
    async fn memory_audit_prompt(
        &self,
        Parameters(p): Parameters<MemoryAuditPromptInput>,
    ) -> Result<Vec<PromptMessage>, ErrorData> {
        self.do_memory_audit_prompt(p).await
    }

    /// Surface all open feedback items for interactive review and resolution
    #[prompt(
        name = "review-feedback",
        description = "Fetch open feedback items (flagged memories) and present them for interactive resolution."
    )]
    async fn review_feedback_prompt(&self) -> Result<Vec<PromptMessage>, ErrorData> {
        self.do_review_feedback_prompt().await
    }
}

#[tool_handler]
#[prompt_handler]
impl rmcp::ServerHandler for Mynd {
    fn get_info(&self) -> rmcp::model::ServerConfig {
        rmcp::model::ServerConfig::new(
            rmcp::model::ServerCapabilities::builder()
                .enable_tools()
                .enable_prompts()
                .build(),
        )
        .with_server_info(rmcp::model::Implementation::new(
            "mynd",
            env!("CARGO_PKG_VERSION"),
        ))
        .with_instructions(SERVER_INSTRUCTIONS)
    }
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;
