use super::*;

// --- export / import ---

pub(super) async fn export(State(store): State<Store>) -> Result<Json<Value>, ApiError> {
    let memories = store.list_memories(100_000, 0).await?;
    let edges = store.list_edges(None).await?;
    Ok(Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "exported_at": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        "memories": memories.iter().map(|e| {
            let mut m = entry_json(e);
            m["layer"] = json!(e.layer); // as stored: an older Mynd can't import "space"
            m
        }).collect::<Vec<_>>(),
        "edges": edges,
    })))
}

#[derive(Deserialize)]
pub(super) struct ImportBody {
    #[serde(default)]
    memories: Vec<ImportMemory>,
    #[serde(default)]
    edges: Vec<ImportEdge>,
}

#[derive(Deserialize)]
pub(super) struct ImportMemory {
    id: String,
    title: String,
    content: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    created_at: Option<i64>,
    #[serde(default)]
    token_count: Option<i64>,
    #[serde(default = "default_layer")]
    layer: String,
    #[serde(default = "default_memory_type")]
    memory_type: String,
}

fn default_layer() -> String {
    "workspace".into()
}

fn default_memory_type() -> String {
    "project".into()
}

#[derive(Deserialize)]
pub(super) struct ImportEdge {
    source_id: String,
    target_id: String,
    relationship: String,
    #[serde(default = "default_edge_status")]
    status: String,
    #[serde(default)]
    link_text: Option<String>,
    #[serde(default)]
    reason: Option<String>,
}

fn default_edge_status() -> String {
    "active".into()
}

/// Checks every memory in an import the way `restore()` will, before any
/// row is written, so a bad export is rejected whole (422 naming the
/// offending ids) instead of leaving a half-applied import behind. Root
/// uniqueness is not checked: import, like hive apply, keeps what it is given.
pub(crate) async fn validate_import_memories<'a>(
    store: &crate::store::SqliteStore,
    memories: impl Iterator<Item = (&'a str, &'a str, &'a str, &'a str, &'a str, &'a [String])>,
) -> Result<(), String> {
    let mut problems = Vec::new();
    for (id, title, content, layer, memory_type, tags) in memories {
        if let Err(e) = layer.parse::<crate::model::Layer>() {
            problems.push(format!("{id}: {e}"));
        }
        if let Err(e) = memory_type.parse::<crate::model::MemoryType>() {
            problems.push(format!("{id}: {e}"));
        }
        if let Err(e) = store.check_content_size(title, content).await {
            problems.push(format!("{id}: {e}"));
        }
        if let Err(e) = store.check_tags(tags).await {
            problems.push(format!("{id}: {e}"));
        }
        if problems.len() >= 10 {
            problems.push("…".to_string());
            break;
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "import rejected, nothing was written: {}",
            problems.join("; ")
        ))
    }
}

pub(super) async fn import(
    State(store): State<Store>,
    Json(b): Json<ImportBody>,
) -> Result<Json<Value>, ApiError> {
    validate_import_memories(
        &store,
        b.memories.iter().map(|m| {
            (
                m.id.as_str(),
                m.title.as_str(),
                m.content.as_str(),
                m.layer.as_str(),
                m.memory_type.as_str(),
                m.tags.as_slice(),
            )
        }),
    )
    .await
    .map_err(|e| ApiError(StatusCode::UNPROCESSABLE_ENTITY, e))?;
    let mut mem_count = 0usize;
    for m in &b.memories {
        store
            .restore(
                &crate::store::NewMemoryRow {
                    id: &m.id,
                    title: &m.title,
                    content: &m.content,
                    tags: &m.tags,
                    token_count: m.token_count,
                    layer: &m.layer,
                    memory_type: &m.memory_type,
                },
                m.created_at,
            )
            .await?;
        mem_count += 1;
    }
    store.trim_stored_tags().await?;
    let mut edge_count = 0usize;
    for e in &b.edges {
        if !["active", "pending", "rejected"].contains(&e.status.as_str()) {
            continue;
        }
        if store
            .import_edge(
                &e.source_id,
                &e.target_id,
                &e.relationship,
                &e.status,
                e.link_text.as_deref(),
                e.reason.as_deref(),
            )
            .await?
        {
            edge_count += 1;
        }
    }
    Ok(Json(
        json!({ "imported_memories": mem_count, "imported_edges": edge_count }),
    ))
}
