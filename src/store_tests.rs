use super::*;
use crate::{config::SyncSettings, db};
use tempfile::TempDir;

async fn make_store() -> (SqliteStore, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let sync = SyncSettings::default();
    let database = db::open_database(&sync, path.to_str().unwrap())
        .await
        .unwrap();
    let conn = database.connect().unwrap();
    db::run_migrations(&conn).await.unwrap();
    (SqliteStore::new(conn), dir)
}

#[tokio::test]
async fn store_persists_row_and_tags() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(
        "mem_1",
        "My Title",
        "content here",
        &["rust".into(), "test".into()],
    ))
    .await
    .unwrap();
    let entry = s.recall_by_id("mem_1").await.unwrap().unwrap();
    assert_eq!(entry.title, "My Title");
    assert_eq!(entry.content, "content here");
    assert!(entry.tags.contains(&"rust".to_string()));
    assert!(entry.tags.contains(&"test".to_string()));
}

#[tokio::test]
async fn store_deduplicates_tags() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(
        "mem_2",
        "Title",
        "body",
        &["rust".into(), "rust".into()],
    ))
    .await
    .unwrap();
    let entry = s.recall_by_id("mem_2").await.unwrap().unwrap();
    assert_eq!(entry.tags.len(), 1);
}

#[tokio::test]
async fn store_lowercases_tags() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(
        "mem_upper",
        "Title",
        "content",
        &["Lang:Rust".into(), "PROJECT:Mynd".into()],
    ))
    .await
    .unwrap();
    let entry = s.recall_by_id("mem_upper").await.unwrap().unwrap();
    assert!(entry.tags.contains(&"lang:rust".to_string()));
    assert!(entry.tags.contains(&"project:mynd".to_string()));
}

#[tokio::test]
async fn store_rejects_more_than_one_project_tag() {
    let (s, _dir) = make_store().await;
    let result = s
        .store(&test_row(
            "mem_multi_project",
            "Title",
            "content",
            &["project:mynd".into(), "project:oxhive".into()],
        ))
        .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn store_rejects_empty_tag() {
    let (s, _dir) = make_store().await;
    let result = s
        .store(&test_row(
            "mem_empty_tag",
            "Title",
            "content",
            &["  ".into()],
        ))
        .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn store_rejects_overlong_tag() {
    let (s, _dir) = make_store().await;
    let long_tag = "x".repeat(129);
    let result = s
        .store(&test_row("mem_long_tag", "Title", "content", &[long_tag]))
        .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn custom_singleton_namespace_is_enforced_from_registry() {
    let (s, _dir) = make_store().await;
    s.set_meta(
        "tag_namespaces",
        r##"{"owner": {"color": "#fff", "values": [], "single_value": true}}"##,
    )
    .await
    .unwrap();
    let result = s
        .store(&test_row(
            "mem_two_owners",
            "Title",
            "content",
            &["owner:alice".into(), "owner:bob".into()],
        ))
        .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn tag_namespace_registry_backfills_namespace_added_to_code_after_last_save() {
    // Simulates a stored blob saved before `part` existed in
    // default_tag_namespaces() — the registry must still surface `part`
    // (and every other current default) rather than being permanently
    // shadowed by the stale snapshot.
    let (s, _dir) = make_store().await;
    s.set_meta(
        "tag_namespaces",
        r##"{"project": {"color": "#4a9eff", "values": [], "single_value": true}}"##,
    )
    .await
    .unwrap();
    let registry = s.tag_namespace_registry().await;
    assert_eq!(
        registry["part"]["values"],
        serde_json::json!(["index", "fragment"])
    );
    assert_eq!(registry["project"]["color"], "#4a9eff");
}

// Hive publishes a hash of this JSON, so its key order must not vary between versions.
#[tokio::test]
async fn tag_namespace_registry_has_sorted_keys() {
    let (s, _dir) = make_store().await;
    s.set_meta("tag_namespaces", r#"{"zz":{"b":1,"a":2},"aa":{}}"#)
        .await
        .unwrap();
    let registry = s.tag_namespace_registry().await;
    let mut sorted = registry.clone();
    sorted.sort_all_objects();
    assert_eq!(registry.to_string(), sorted.to_string());
}

#[tokio::test]
async fn tag_namespace_registry_lets_stored_customization_win_over_default() {
    let (s, _dir) = make_store().await;
    s.set_meta(
        "tag_namespaces",
        r##"{"project": {"color": "#ff0000", "values": [], "single_value": true}}"##,
    )
    .await
    .unwrap();
    let registry = s.tag_namespace_registry().await;
    assert_eq!(registry["project"]["color"], "#ff0000");
}

#[tokio::test]
async fn fixed_values_namespace_rejects_unregistered_value() {
    let (s, _dir) = make_store().await;
    s.set_meta(
        "tag_namespaces",
        r##"{"status": {"color": "#fff", "values": ["idea", "done"], "values_mode": "fixed"}}"##,
    )
    .await
    .unwrap();
    let result = s
        .store(&test_row(
            "mem_bad_status",
            "Title",
            "content",
            &["status:archived".into()],
        ))
        .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn fixed_values_namespace_accepts_registered_value_case_insensitively() {
    let (s, _dir) = make_store().await;
    s.set_meta(
        "tag_namespaces",
        r##"{"status": {"color": "#fff", "values": ["idea", "done"], "values_mode": "fixed"}}"##,
    )
    .await
    .unwrap();
    let result = s
        .store(&test_row(
            "mem_ok_status",
            "Title",
            "content",
            &["status:Done".into()],
        ))
        .await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn fixed_values_namespace_with_empty_list_is_not_restrictive() {
    let (s, _dir) = make_store().await;
    s.set_meta(
        "tag_namespaces",
        r##"{"status": {"color": "#fff", "values": [], "values_mode": "fixed"}}"##,
    )
    .await
    .unwrap();
    let result = s
        .store(&test_row(
            "mem_empty_fixed",
            "Title",
            "content",
            &["status:anything".into()],
        ))
        .await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn suggestion_mode_namespace_accepts_any_value() {
    let (s, _dir) = make_store().await;
    s.set_meta(
        "tag_namespaces",
        r##"{"status": {"color": "#fff", "values": ["idea", "done"], "values_mode": "suggestion"}}"##,
    )
    .await
    .unwrap();
    let result = s
        .store(&test_row(
            "mem_suggestion",
            "Title",
            "content",
            &["status:whatever".into()],
        ))
        .await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn add_tags_merges_without_touching_existing() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_add", "Title", "content", &["a".into()]))
        .await
        .unwrap();
    let ok = s
        .add_tags("mem_add", &["b".into(), "a".into()])
        .await
        .unwrap();
    assert!(ok);
    let entry = s.recall_by_id("mem_add").await.unwrap().unwrap();
    let mut tags = entry.tags.clone();
    tags.sort();
    assert_eq!(tags, vec!["a".to_string(), "b".to_string()]);
}

#[tokio::test]
async fn remove_tags_drops_only_named_tags() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(
        "mem_rm",
        "Title",
        "content",
        &["a".into(), "b".into()],
    ))
    .await
    .unwrap();
    let ok = s.remove_tags("mem_rm", &["a".into()]).await.unwrap();
    assert!(ok);
    let entry = s.recall_by_id("mem_rm").await.unwrap().unwrap();
    assert_eq!(entry.tags, vec!["b".to_string()]);
}

#[tokio::test]
async fn add_tags_returns_false_for_missing_memory() {
    let (s, _dir) = make_store().await;
    let ok = s.add_tags("mem_missing", &["a".into()]).await.unwrap();
    assert!(!ok);
}

#[tokio::test]
async fn update_rejects_more_than_one_project_tag() {
    let (s, _dir) = make_store().await;
    let tags: Vec<String> = vec![];
    s.store(&test_row("mem_up", "Title", "content", &tags))
        .await
        .unwrap();
    let result = s
        .update(
            "mem_up",
            "Title",
            "content",
            &["project:a".into(), "project:b".into()],
        )
        .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn delete_removes_memory_tags_and_fts() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(
        "mem_del",
        "Delete Me",
        "some content",
        &["tag1".into()],
    ))
    .await
    .unwrap();
    s.delete("mem_del").await.unwrap();
    assert!(s.recall_by_id("mem_del").await.unwrap().is_none());
    let results = s.search("some content", 10).await.unwrap();
    assert!(results.is_empty(), "FTS should not return deleted memory");
}

#[tokio::test]
async fn delete_removes_connected_edges() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_e1", "E1", "body", &["tag_e".into()]))
        .await
        .unwrap();
    s.store(&test_row("mem_e2", "E2", "body", &["tag_e".into()]))
        .await
        .unwrap();
    s.delete("mem_e1").await.unwrap();
    let edges = s.list_edges(None).await.unwrap();
    assert!(
        edges.is_empty(),
        "edges involving deleted memory should be gone"
    );
}

#[tokio::test]
async fn search_returns_results_for_matching_content() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(
        "mem_s1",
        "Rust Tips",
        "use iterators not loops",
        &[],
    ))
    .await
    .unwrap();
    let results = s.search("iterators", 10).await.unwrap();
    assert!(!results.is_empty());
    assert_eq!(results[0].id, "mem_s1");
}

#[tokio::test]
async fn conflict_round_trip() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_c1", "C1", "local content", &[]))
        .await
        .unwrap();
    let entry = s.recall_by_id("mem_c1").await.unwrap().unwrap();
    let conflict = s
        .write_conflict(
            "mem_c1",
            "remote content",
            "local content",
            entry.updated_at + 1,
            entry.updated_at,
            None,
        )
        .await
        .unwrap();
    let fetched = s.get_conflict_by_id(&conflict.id).await.unwrap().unwrap();
    assert_eq!(fetched.remote_content, "remote content");
    let resolved = s
        .resolve_conflict(&conflict.id, "keep_local")
        .await
        .unwrap();
    assert!(resolved);
    let after = s.get_conflict_by_id(&conflict.id).await.unwrap().unwrap();
    assert_eq!(after.status, "keep_local");
}

#[tokio::test]
async fn update_returns_false_for_missing_id() {
    let (s, _dir) = make_store().await;
    let updated = s
        .update("mem_nonexistent", "title", "new content", &[])
        .await
        .unwrap();
    assert!(!updated);
}

#[tokio::test]
async fn list_memories_returns_all_stored() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_a", "Alpha", "first", &["a".into()]))
        .await
        .unwrap();
    s.store(&test_row("mem_b", "Beta", "second", &["b".into()]))
        .await
        .unwrap();
    let list = s.list_memories(10, 0).await.unwrap();
    assert_eq!(list.len(), 2);
}

#[tokio::test]
async fn find_by_tag_expr_returns_matching_memories() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(
        "mem_rust",
        "Rust notes",
        "content",
        &["lang:rust".into(), "project:mynd".into()],
    ))
    .await
    .unwrap();
    s.store(&test_row(
        "mem_vue",
        "Vue notes",
        "content",
        &["lang:vue".into(), "project:mynd".into()],
    ))
    .await
    .unwrap();
    s.store(&test_row(
        "mem_other",
        "Unrelated",
        "content",
        &["project:oxhive".into()],
    ))
    .await
    .unwrap();

    let expr = crate::tag_query::parse("tag:project:mynd & tag:lang:rust").unwrap();
    let results = s.find_by_tag_expr(&expr).await.unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].title, "Rust notes");

    let expr_or = crate::tag_query::parse("tag:lang:rust | tag:lang:vue").unwrap();
    let mut results_or = s.find_by_tag_expr(&expr_or).await.unwrap();
    results_or.sort_by(|a, b| a.title.cmp(&b.title));
    assert_eq!(results_or.len(), 2);
    assert_eq!(results_or[0].title, "Rust notes");
    assert_eq!(results_or[1].title, "Vue notes");
}

#[tokio::test]
async fn list_edges_filtered_by_memory_id() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_x", "X", "body", &["shared_tag".into()]))
        .await
        .unwrap();
    s.store(&test_row("mem_y", "Y", "body", &["shared_tag".into()]))
        .await
        .unwrap();
    s.store(&test_row("mem_z", "Z", "body", &["other_tag".into()]))
        .await
        .unwrap();
    s.create_edge("mem_x", "mem_z", "sibling").await.unwrap();

    let all = s.list_edges(None).await.unwrap();
    let filtered = s.list_edges(Some("mem_x")).await.unwrap();

    assert!(all.len() >= filtered.len());
    assert!(
        filtered
            .iter()
            .all(|e| e.source_id == "mem_x" || e.target_id == "mem_x")
    );
}

#[tokio::test]
async fn set_edge_status_updates() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_p", "P", "body", &[])).await.unwrap();
    s.store(&test_row("mem_q", "Q", "body", &[])).await.unwrap();
    let edge = s.create_edge("mem_p", "mem_q", "sibling").await.unwrap();
    let crate::model::EdgeCreate::Created(edge_id) = edge else {
        panic!("expected EdgeCreate::Created");
    };
    let ok = s.set_edge_status(&edge_id, "inactive").await.unwrap();
    assert!(ok);
    let edges = s.list_edges(None).await.unwrap();
    let updated = edges.iter().find(|e| e.id == edge_id).unwrap();
    assert_eq!(updated.status, "inactive");
}

#[tokio::test]
async fn create_edge_with_reason_roundtrips() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_a", "A", "a", &[])).await.unwrap();
    s.store(&test_row("mem_b", "B", "b", &[])).await.unwrap();
    let created = s
        .create_edge_with_status(
            "mem_a",
            "mem_b",
            "sibling",
            "pending",
            None,
            Some("both cover auth"),
        )
        .await
        .unwrap();
    assert!(matches!(created, crate::model::EdgeCreate::Created(_)));
    let edges = s.list_edges(None).await.unwrap();
    assert_eq!(edges[0].reason.as_deref(), Some("both cover auth"));
    assert_eq!(edges[0].status, "pending");
}

#[tokio::test]
async fn set_edge_status_returns_false_for_missing() {
    let (s, _dir) = make_store().await;
    let ok = s
        .set_edge_status("edge_nonexistent", "inactive")
        .await
        .unwrap();
    assert!(!ok);
}

#[tokio::test]
async fn update_edge_patches_fields_in_place() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_a", "A", "a", &[])).await.unwrap();
    s.store(&test_row("mem_b", "B", "b", &[])).await.unwrap();
    let created = s
        .create_edge_with_status(
            "mem_a",
            "mem_b",
            "sibling",
            "pending",
            None,
            Some("first take"),
        )
        .await
        .unwrap();
    let crate::model::EdgeCreate::Created(id) = created else {
        panic!("expected EdgeCreate::Created");
    };
    let ok = s
        .update_edge(&id, Some("parent"), Some("refined reason"), None)
        .await
        .unwrap();
    assert!(ok);
    let e = s.get_edge(&id).await.unwrap().unwrap();
    assert_eq!(e.relationship, "parent");
    assert_eq!(e.reason.as_deref(), Some("refined reason"));
    assert_eq!(e.status, "pending", "status untouched");
}

#[tokio::test]
async fn update_edge_rejects_invalid_relationship_and_missing_id() {
    let (s, _dir) = make_store().await;
    assert!(
        !s.update_edge("edge_missing", None, Some("x"), None)
            .await
            .unwrap()
    );

    s.store(&test_row("mem_a", "A", "a", &[])).await.unwrap();
    s.store(&test_row("mem_b", "B", "b", &[])).await.unwrap();
    let crate::model::EdgeCreate::Created(id) =
        s.create_edge("mem_a", "mem_b", "sibling").await.unwrap()
    else {
        panic!("expected EdgeCreate::Created");
    };
    assert!(
        s.update_edge(&id, Some("related_to"), None, None)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn create_edge_reports_duplicate_and_missing_endpoint() {
    use crate::model::EdgeCreate;
    let (s, _dir) = make_store().await;
    let tags: Vec<String> = vec![];
    s.store(&test_row("mem_1", "A", "a", &tags)).await.unwrap();
    s.store(&test_row("mem_2", "B", "b", &tags)).await.unwrap();

    let first = s.create_edge("mem_1", "mem_2", "sibling").await.unwrap();
    assert!(matches!(first, EdgeCreate::Created(_)));
    // duplicate, even reversed
    assert_eq!(
        s.create_edge("mem_2", "mem_1", "sibling").await.unwrap(),
        EdgeCreate::Duplicate
    );
    assert_eq!(
        s.create_edge("mem_1", "mem_ghost", "sibling")
            .await
            .unwrap(),
        EdgeCreate::MissingEndpoint
    );
    assert_eq!(
        s.create_edge("mem_1", "mem_2", "banana").await.unwrap(),
        EdgeCreate::InvalidRelationship
    );
}

#[tokio::test]
async fn list_feedback_filtered_by_memory_id() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_f1", "F1", "body", &[]))
        .await
        .unwrap();
    s.store(&test_row("mem_f2", "F2", "body", &[]))
        .await
        .unwrap();
    s.create_feedback("mem_f1", "positive", None).await.unwrap();
    s.create_feedback("mem_f2", "negative", Some("outdated"))
        .await
        .unwrap();

    let all = s.list_feedback(None, None).await.unwrap();
    let filtered = s.list_feedback(Some("mem_f1"), None).await.unwrap();

    assert_eq!(all.len(), 2);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].memory_id, "mem_f1");
}

#[tokio::test]
async fn set_feedback_status_updates() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_g", "G", "body", &[])).await.unwrap();
    let fb = s
        .create_feedback("mem_g", "negative", None)
        .await
        .unwrap()
        .unwrap();
    let ok = s.set_feedback_status(&fb.id, "resolved").await.unwrap();
    assert!(ok);
    let items = s.list_feedback(Some("mem_g"), None).await.unwrap();
    assert_eq!(items[0].status, "resolved");
}

#[tokio::test]
async fn set_feedback_status_returns_false_for_missing() {
    let (s, _dir) = make_store().await;
    let ok = s
        .set_feedback_status("fb_nonexistent", "resolved")
        .await
        .unwrap();
    assert!(!ok);
}

#[tokio::test]
async fn list_conflicts_returns_entries() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_h", "H", "local", &[]))
        .await
        .unwrap();
    let entry = s.recall_by_id("mem_h").await.unwrap().unwrap();
    s.write_conflict(
        "mem_h",
        "remote",
        "local",
        entry.updated_at + 1,
        entry.updated_at,
        None,
    )
    .await
    .unwrap();
    let conflicts = s.list_conflicts(None).await.unwrap();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].memory_id, "mem_h");
}

#[tokio::test]
async fn get_conflict_by_id_returns_none_for_missing() {
    let (s, _dir) = make_store().await;
    let result = s.get_conflict_by_id("conflict_nonexistent").await.unwrap();
    assert!(result.is_none());
}

#[tokio::test]
async fn get_edges_grouped_reads_parent_and_child_from_both_directions() {
    const PARENT: &str = "mem_11111111111111111111111111111111";
    const CHILD: &str = "mem_22222222222222222222222222222222";
    let (s, _dir) = make_store().await;
    s.store(&test_row(CHILD, "Child", "child body", &[]))
        .await
        .unwrap();
    s.store(&test_row(PARENT, "Parent", "parent body", &[]))
        .await
        .unwrap();
    // CHILD asserts PARENT is its parent.
    s.update(CHILD, "Child", &format!("[the rule](parent:{PARENT})"), &[])
        .await
        .unwrap();

    let from_child = s.get_edges_grouped(CHILD).await.unwrap();
    assert_eq!(from_child.parents.len(), 1);
    assert_eq!(from_child.parents[0].id, PARENT);
    assert_eq!(from_child.parents[0].link_text.as_deref(), Some("the rule"));
    assert!(from_child.children.is_empty());

    // From the parent's side, the same edge should surface CHILD as a child,
    // even though PARENT never authored a `child:` link itself.
    let from_parent = s.get_edges_grouped(PARENT).await.unwrap();
    assert_eq!(from_parent.children.len(), 1);
    assert_eq!(from_parent.children[0].id, CHILD);
    assert!(from_parent.parents.is_empty());
}

#[tokio::test]
async fn get_edges_grouped_siblings_symmetric() {
    const A: &str = "mem_33333333333333333333333333333333";
    const B: &str = "mem_44444444444444444444444444444444";
    let (s, _dir) = make_store().await;
    s.store(&test_row(A, "A", "a", &[])).await.unwrap();
    s.store(&test_row(B, "B", &format!("[peer](sibling:{A})"), &[]))
        .await
        .unwrap();

    let from_a = s.get_edges_grouped(A).await.unwrap();
    assert_eq!(from_a.siblings.len(), 1);
    assert_eq!(from_a.siblings[0].id, B);

    let from_b = s.get_edges_grouped(B).await.unwrap();
    assert_eq!(from_b.siblings.len(), 1);
    assert_eq!(from_b.siblings[0].id, A);
}

#[tokio::test]
async fn get_edges_grouped_dedupes_mutual_reciprocal_links() {
    const A: &str = "mem_55555555555555555555555555555555";
    const B: &str = "mem_66666666666666666666666666666666";
    let (s, _dir) = make_store().await;
    s.store(&test_row(A, "A", "a", &[])).await.unwrap();
    s.store(&test_row(B, "B", "b", &[])).await.unwrap();
    // Each side independently authors a reciprocal sibling link, producing
    // two distinct edge rows: (A -> B, sibling) and (B -> A, sibling).
    s.update(A, "A", &format!("[my sibling](sibling:{B})"), &[])
        .await
        .unwrap();
    s.update(B, "B", &format!("[my sibling too](sibling:{A})"), &[])
        .await
        .unwrap();

    let from_a = s.get_edges_grouped(A).await.unwrap();
    assert_eq!(
        from_a.siblings.len(),
        1,
        "expected exactly one sibling entry, got {:?}",
        from_a.siblings
    );
    assert_eq!(from_a.siblings[0].id, B);

    let from_b = s.get_edges_grouped(B).await.unwrap();
    assert_eq!(
        from_b.siblings.len(),
        1,
        "expected exactly one sibling entry, got {:?}",
        from_b.siblings
    );
    assert_eq!(from_b.siblings[0].id, A);
}

#[tokio::test]
async fn get_edges_grouped_dedupes_mutual_parent_child_links() {
    const A: &str = "mem_77777777777777777777777777777777";
    const B: &str = "mem_88888888888888888888888888888888";
    let (s, _dir) = make_store().await;
    s.store(&test_row(A, "A", "a", &[])).await.unwrap();
    s.store(&test_row(B, "B", "b", &[])).await.unwrap();
    // A declares B as its parent, and B independently declares A as its child,
    // producing two distinct edge rows: (A -> B, parent) and (B -> A, child).
    s.update(A, "A", &format!("[my parent](parent:{B})"), &[])
        .await
        .unwrap();
    s.update(B, "B", &format!("[my child](child:{A})"), &[])
        .await
        .unwrap();

    let from_a = s.get_edges_grouped(A).await.unwrap();
    assert_eq!(
        from_a.parents.len(),
        1,
        "expected exactly one parent entry, got {:?}",
        from_a.parents
    );
    assert_eq!(from_a.parents[0].id, B);

    let from_b = s.get_edges_grouped(B).await.unwrap();
    assert_eq!(
        from_b.children.len(),
        1,
        "expected exactly one child entry, got {:?}",
        from_b.children
    );
    assert_eq!(from_b.children[0].id, A);
}

fn test_row<'a>(
    id: &'a str,
    title: &'a str,
    content: &'a str,
    tags: &'a [String],
) -> NewMemoryRow<'a> {
    NewMemoryRow {
        id,
        title,
        content,
        tags,
        token_count: None,
        layer: "workspace",
        memory_type: "project",
    }
}

#[tokio::test]
async fn store_persists_layer_and_memory_type() {
    let (s, _dir) = make_store().await;
    s.store(&NewMemoryRow {
        id: "mem_l1",
        title: "pref",
        content: "body",
        tags: &[],
        token_count: None,
        layer: "personal",
        memory_type: "preference",
    })
    .await
    .unwrap();
    let e = s.recall_by_id("mem_l1").await.unwrap().unwrap();
    assert_eq!(e.layer, "personal");
    assert_eq!(e.memory_type, "preference");
}

#[tokio::test]
async fn store_computes_token_count_when_missing() {
    let (s, _dir) = make_store().await;
    let tags: Vec<String> = vec![];
    s.store(&test_row(
        "mem_tc",
        "title here",
        "some content words",
        &tags,
    ))
    .await
    .unwrap();
    let e = s.recall_by_id("mem_tc").await.unwrap().unwrap();
    assert!(e.token_count.unwrap() > 0);
}

#[tokio::test]
async fn update_changes_title_and_recounts_tokens() {
    let (s, _dir) = make_store().await;
    let tags: Vec<String> = vec![];
    s.store(&test_row("mem_t", "old title", "short", &tags))
        .await
        .unwrap();
    let before = s.recall_by_id("mem_t").await.unwrap().unwrap();
    let long = "much longer content ".repeat(50);
    let ok = s.update("mem_t", "new title", &long, &tags).await.unwrap();
    assert!(ok);
    let after = s.recall_by_id("mem_t").await.unwrap().unwrap();
    assert_eq!(after.title, "new title");
    assert!(after.token_count.unwrap() > before.token_count.unwrap());
}

#[test]
fn fts_quote_wraps_terms_and_escapes_quotes() {
    assert_eq!(fts_quote("project/myapp"), "\"project/myapp\"");
    assert_eq!(fts_quote("c++ tips"), "\"c++\" \"tips\"");
    assert_eq!(fts_quote("say \"hi\""), "\"say\" \"\"\"hi\"\"\"");
    assert_eq!(fts_quote("   "), "");
}

#[test]
fn parse_relationship_links_defaults_bare_link_to_sibling() {
    let id = "mem_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let content = "see [plain link](mem_bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb)";
    let got = parse_relationship_links(id, content);
    assert_eq!(
        got,
        vec![(
            "plain link".to_string(),
            "sibling".to_string(),
            "mem_bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_string()
        )]
    );
}

#[test]
fn parse_relationship_links_reads_explicit_kind_prefix() {
    let id = "mem_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let content = "\
        [the rule](parent:mem_bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb) \
        [an instance](child:mem_cccccccccccccccccccccccccccccccc) \
        [a peer](sibling:mem_dddddddddddddddddddddddddddddddd)";
    let got = parse_relationship_links(id, content);
    assert_eq!(
        got,
        vec![
            (
                "the rule".to_string(),
                "parent".to_string(),
                "mem_bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_string()
            ),
            (
                "an instance".to_string(),
                "child".to_string(),
                "mem_cccccccccccccccccccccccccccccccc".to_string()
            ),
            (
                "a peer".to_string(),
                "sibling".to_string(),
                "mem_dddddddddddddddddddddddddddddddd".to_string()
            ),
        ]
    );
}

#[test]
fn parse_relationship_links_same_target_different_kinds_both_survive() {
    let id = "mem_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let content = "\
        [as parent](parent:mem_bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb) \
        [as sibling too](sibling:mem_bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb)";
    let got = parse_relationship_links(id, content);
    assert_eq!(got.len(), 2);
    assert!(got.iter().any(|(_, k, _)| k == "parent"));
    assert!(got.iter().any(|(_, k, _)| k == "sibling"));
}

#[test]
fn parse_relationship_links_drops_self_link_and_unknown_kind_word() {
    let id = "mem_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let content = "\
        [self](parent:mem_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa) \
        [bogus kind](notakind:mem_bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb) \
        [real one](sibling:mem_ccccccccccccccccccccccccccccccc)";
    let got = parse_relationship_links(id, content);
    // "bogus kind" fails the fixed parent|child|sibling alternation entirely,
    // so it doesn't match at all (not even as a bare/default link) — this is
    // the same "malformed mention falls through as inert text" behavior the
    // prior feature already had for e.g. a too-short mem_ id.
    assert_eq!(got.len(), 0);
}

const T_B: &str = "mem_bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const T_C: &str = "mem_cccccccccccccccccccccccccccccccc";

#[tokio::test]
async fn store_creates_edges_with_parsed_kind_and_link_text() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(T_B, "Target", "target body", &[]))
        .await
        .unwrap();
    let content = format!("[the rule]({T_B})");
    s.store(&test_row("mem_src", "Src", &content, &[]))
        .await
        .unwrap();

    let edges = s.list_edges(Some("mem_src")).await.unwrap();
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].relationship, "sibling");
    assert_eq!(edges[0].status, "active");
    assert_eq!(edges[0].link_text.as_deref(), Some("the rule"));
}

#[tokio::test]
async fn store_creates_explicit_kind_edge() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(T_B, "Target", "target body", &[]))
        .await
        .unwrap();
    let content = format!("[the rule](parent:{T_B})");
    s.store(&test_row("mem_src", "Src", &content, &[]))
        .await
        .unwrap();

    let edges = s.list_edges(Some("mem_src")).await.unwrap();
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].relationship, "parent");
}

#[tokio::test]
async fn update_switching_kind_deletes_old_kind_edge_and_creates_new() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(T_B, "B", "b", &[])).await.unwrap();
    s.store(&test_row(
        "mem_src",
        "Src",
        &format!("[x](parent:{T_B})"),
        &[],
    ))
    .await
    .unwrap();

    let first = s.list_edges(Some("mem_src")).await.unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].relationship, "parent");

    s.update("mem_src", "Src", &format!("[x](child:{T_B})"), &[])
        .await
        .unwrap();
    let second = s.list_edges(Some("mem_src")).await.unwrap();
    assert_eq!(
        second.len(),
        1,
        "old parent-kind edge should be gone, replaced by a child-kind one"
    );
    assert_eq!(second[0].relationship, "child");
}

#[tokio::test]
async fn update_same_target_two_kinds_keeps_both_and_only_removes_dropped_one() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(T_B, "B", "b", &[])).await.unwrap();
    s.store(&test_row(
        "mem_src",
        "Src",
        &format!("[as parent](parent:{T_B}) [as sibling](sibling:{T_B})"),
        &[],
    ))
    .await
    .unwrap();
    let first = s.list_edges(Some("mem_src")).await.unwrap();
    assert_eq!(first.len(), 2);

    // Drop the sibling-kind link, keep the parent-kind one.
    s.update("mem_src", "Src", &format!("[as parent](parent:{T_B})"), &[])
        .await
        .unwrap();
    let second = s.list_edges(Some("mem_src")).await.unwrap();
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].relationship, "parent");
}

#[tokio::test]
async fn update_dropping_one_of_two_targets_deletes_only_that_edge() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(T_B, "B", "b", &[])).await.unwrap();
    s.store(&test_row(T_C, "C", "c", &[])).await.unwrap();
    s.store(&test_row(
        "mem_src",
        "Src",
        &format!("[a]({T_B}) [b]({T_C})"),
        &[],
    ))
    .await
    .unwrap();
    let first = s.list_edges(Some("mem_src")).await.unwrap();
    assert_eq!(first.len(), 2);

    // Rephrase to drop the link to T_C, keeping only the link to T_B.
    s.update("mem_src", "Src", &format!("[a]({T_B})"), &[])
        .await
        .unwrap();
    let second = s.list_edges(Some("mem_src")).await.unwrap();
    assert_eq!(
        second.len(),
        1,
        "the T_C edge should have been stale-deleted"
    );
    assert_eq!(second[0].target_id, T_B);
}

#[tokio::test]
async fn update_does_not_delete_manually_created_edge_with_no_content_link() {
    // Edges created via create_edge_with_status (the memory_store_edge MCP
    // tool's path) have link_text: None and no corresponding [phrase](kind:id)
    // markup in either memory's content. A later content-driven sync must not
    // treat "no content link" as "this edge should be deleted" for edges it
    // never created in the first place.
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_src", "Src", "plain body, no links", &[]))
        .await
        .unwrap();
    s.store(&test_row(T_B, "Target", "plain body, no links", &[]))
        .await
        .unwrap();
    s.create_edge("mem_src", T_B, "parent").await.unwrap();

    let before = s.list_edges(Some("mem_src")).await.unwrap();
    assert_eq!(before.len(), 1);

    // Title-only edit: content is unchanged, still has no relationship links.
    s.update("mem_src", "Src (renamed)", "plain body, no links", &[])
        .await
        .unwrap();

    let after = s.list_edges(Some("mem_src")).await.unwrap();
    assert_eq!(
        after.len(),
        1,
        "manually-created edge should survive an unrelated content-sync"
    );
}

#[tokio::test]
async fn saving_a_memory_keeps_its_pending_suggestions() {
    // A pending suggestion's link is not in the text yet: accepting it adds it.
    let (s, _dir) = make_store().await;
    for id in ["mem_src", T_B, T_C] {
        s.store(&test_row(id, id, "plain body", &[])).await.unwrap();
    }
    for (target, text) in [(T_B, "to B"), (T_C, "to C")] {
        s.create_edge_with_status("mem_src", target, "sibling", "pending", Some(text), None)
            .await
            .unwrap();
    }
    let state = async || {
        let mut edges: Vec<_> = s
            .list_edges(Some("mem_src"))
            .await
            .unwrap()
            .into_iter()
            .map(|e| (e.target_id, e.status))
            .collect();
        edges.sort();
        edges
    };
    let pending = |t: &str| (t.to_string(), "pending".to_string());
    let active = |t: &str| (t.to_string(), "active".to_string());

    s.update("mem_src", "Src", "edited, no links", &[])
        .await
        .unwrap();
    assert_eq!(state().await, vec![pending(T_B), pending(T_C)]);

    // Accepting one: its status, then its link in the text.
    let edges = s.list_edges(Some("mem_src")).await.unwrap();
    let b = edges.iter().find(|e| e.target_id == T_B).unwrap();
    s.set_edge_status(&b.id, "active").await.unwrap();
    s.update("mem_src", "Src", &format!("[to B](sibling:{T_B})"), &[])
        .await
        .unwrap();
    assert_eq!(state().await, vec![active(T_B), pending(T_C)]);

    // An accepted link that leaves the text still takes its edge with it.
    s.update("mem_src", "Src", "no links again", &[])
        .await
        .unwrap();
    assert_eq!(state().await, vec![pending(T_C)]);
}

#[tokio::test]
async fn relationship_link_to_nonexistent_target_creates_no_edge() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_src", "Src", &format!("[ghost]({T_B})"), &[]))
        .await
        .unwrap();
    let edges = s.list_edges(Some("mem_src")).await.unwrap();
    assert!(edges.is_empty());
}

#[tokio::test]
async fn stale_pending_mention_edge_self_heals_to_active_on_save() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(T_B, "Target", "target body", &[]))
        .await
        .unwrap();
    s.store(&test_row("mem_src", "Src", "no links yet", &[]))
        .await
        .unwrap();

    // Simulate an import-created `sibling` edge stuck in 'pending' (e.g. from a
    // path that inserts relationship edges without activating them).
    s.conn
        .execute(
            "INSERT INTO edges (id, source_id, target_id, relationship, status, created_at, link_text)
             VALUES ('edge_pending_test', 'mem_src', ?1, 'sibling', 'pending', ?2, 'old text')",
            params![T_B, chrono_now()],
        )
        .await
        .unwrap();

    // Saving the source memory with a matching `[phrase](target_id)` link should
    // upsert the existing edge and flip it back to 'active'.
    let content = format!("relates to [the target]({T_B})");
    s.update("mem_src", "Src", &content, &[]).await.unwrap();

    let edges = s.list_edges(Some("mem_src")).await.unwrap();
    let m: Vec<_> = edges
        .iter()
        .filter(|e| e.relationship == "sibling")
        .collect();
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].id, "edge_pending_test");
    assert_eq!(m[0].status, "active");
    assert_eq!(m[0].link_text.as_deref(), Some("the target"));
}

#[tokio::test]
async fn search_tolerates_fts_special_characters() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_sp", "project/myapp", "slash content", &[]))
        .await
        .unwrap();
    // must not error, and exact-ish term still matches via quoted FTS
    let results = s.search("project/myapp", 10).await.unwrap();
    assert_eq!(results.len(), 1);
    // pure syntax garbage must not error either
    assert!(s.search("c++ ((", 10).await.unwrap().len() <= 1);
}

#[tokio::test]
async fn resolve_recall_returns_empty_for_unmatched_special_title() {
    let (s, _dir) = make_store().await;
    let r = s.resolve_recall("does/not/exist").await.unwrap();
    assert!(r.is_empty());
}

#[tokio::test]
async fn detect_conflicts_records_overwritten_local_write() {
    let (s, _dir) = make_store().await;
    let tags: Vec<String> = vec![];
    s.store(&test_row("mem_c", "C", "local version", &tags))
        .await
        .unwrap();
    let journal = s.take_journal().await.unwrap();
    assert_eq!(journal.len(), 1);
    // simulate remote frames landing during sync: content replaced out of band
    s.conn.execute(
        "UPDATE memories SET content = 'remote version', updated_at = updated_at + 10 WHERE id = 'mem_c'", (),
    ).await.unwrap();
    let found = s.detect_conflicts(&journal).await.unwrap();
    assert_eq!(found, 1);
    let conflicts = s.list_conflicts(Some("pending")).await.unwrap();
    assert_eq!(conflicts[0].remote_content, "remote version");
    assert_eq!(conflicts[0].local_content, "local version");
    assert!(
        s.take_journal().await.unwrap().is_empty(),
        "journal cleared after detection"
    );
}

#[tokio::test]
async fn detect_conflicts_is_silent_when_local_write_survived() {
    let (s, _dir) = make_store().await;
    let tags: Vec<String> = vec![];
    s.store(&test_row("mem_ok", "OK", "content", &tags))
        .await
        .unwrap();
    let journal = s.take_journal().await.unwrap();
    let found = s.detect_conflicts(&journal).await.unwrap();
    assert_eq!(found, 0);
    assert!(s.list_conflicts(Some("pending")).await.unwrap().is_empty());
}

#[tokio::test]
async fn resolve_keep_local_restores_content() {
    let (s, _dir) = make_store().await;
    let tags: Vec<String> = vec![];
    s.store(&test_row("mem_r", "R", "remote won", &tags))
        .await
        .unwrap();
    let c = s
        .write_conflict("mem_r", "remote won", "my local text", 20, 10, None)
        .await
        .unwrap();
    assert!(s.resolve_conflict(&c.id, "keep_local").await.unwrap());
    let mem = s.recall_by_id("mem_r").await.unwrap().unwrap();
    assert_eq!(mem.content, "my local text");
    let after = s.get_conflict_by_id(&c.id).await.unwrap().unwrap();
    assert_eq!(after.status, "keep_local");
}

#[tokio::test]
async fn meta_roundtrip() {
    let (s, _dir) = make_store().await;
    assert!(s.get_meta("last_synced_at").await.unwrap().is_none());
    s.set_meta("last_synced_at", "1234").await.unwrap();
    assert_eq!(s.get_meta("last_synced_at").await.unwrap().unwrap(), "1234");
}

#[tokio::test]
async fn max_content_tokens_defaults_when_unset() {
    let (s, _dir) = make_store().await;
    assert_eq!(s.max_content_tokens().await, DEFAULT_MAX_CONTENT_TOKENS);
}

#[tokio::test]
async fn max_content_tokens_reads_back_stored_value() {
    let (s, _dir) = make_store().await;
    s.set_meta("max_content_tokens", "500").await.unwrap();
    assert_eq!(s.max_content_tokens().await, 500);
}

#[tokio::test]
async fn max_content_tokens_falls_back_on_unparsable_value() {
    let (s, _dir) = make_store().await;
    s.set_meta("max_content_tokens", "not-a-number")
        .await
        .unwrap();
    assert_eq!(s.max_content_tokens().await, DEFAULT_MAX_CONTENT_TOKENS);
}

#[tokio::test]
async fn log_and_list_session_start_round_trip() {
    let (store, _dir) = make_store().await;
    let result = crate::session::SessionStartResult {
        project: "demo".to_string(),
        loaded: vec![],
        skipped: vec![crate::session::SkippedEntry {
            query: "missing pref".to_string(),
            reason: crate::session::SkipReason::NotFound,
        }],
        used_tokens: 120,
        max_tokens: 2000,
        memories_recalled: 0,
        roots_missing: false,
    };
    store
        .log_session_start("/tmp/demo-project", &result)
        .await
        .unwrap();

    let logs = store.list_session_logs(10).await.unwrap();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].project_name, "demo");
    assert_eq!(logs[0].project_path, "/tmp/demo-project");
    assert_eq!(logs[0].used_tokens, 120);
    assert_eq!(logs[0].max_tokens, 2000);
    assert_eq!(logs[0].memories_recalled, 0);
    assert!(logs[0].truncated);
    assert_eq!(logs[0].skipped[0]["query"], "missing pref");
    assert_eq!(logs[0].skipped[0]["reason"], "not_found");
}

#[tokio::test]
async fn list_session_logs_orders_newest_first() {
    let (store, _dir) = make_store().await;
    for (project, used) in [("first", 10usize), ("second", 20usize)] {
        let result = crate::session::SessionStartResult {
            project: project.to_string(),
            loaded: vec![],
            skipped: vec![],
            used_tokens: used,
            max_tokens: 2000,
            memories_recalled: 0,
            roots_missing: false,
        };
        store.log_session_start("/tmp/p", &result).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    }
    let logs = store.list_session_logs(10).await.unwrap();
    assert_eq!(logs.len(), 2);
    assert_eq!(logs[0].project_name, "second", "newest first");
    assert_eq!(logs[1].project_name, "first");
}

#[tokio::test]
async fn hive_roster_starts_empty() {
    let (s, _dir) = make_store().await;
    let roster = s.hive_list_roster().await.unwrap();
    assert!(roster.is_empty());
}

#[tokio::test]
async fn hive_upsert_then_list_round_trips() {
    let (s, _dir) = make_store().await;
    let identity = crate::hive::identity::generate();
    let join_record = crate::hive::roster::create_join_record(&identity, "alice-laptop", 1000);
    let entry = crate::hive::roster::RosterEntry {
        device_id: identity.device_id.clone(),
        public_key: crate::hive::identity::public_key_hex(&identity),
        name: "alice-laptop".to_string(),
        status: crate::hive::roster::RosterStatus::Active,
        joined_at: 1000,
        revoked_at: None,
        revoked_by: None,
        join_record,
        revocation_record: None,
    };
    s.hive_upsert_roster_entry(&entry).await.unwrap();
    let roster = s.hive_list_roster().await.unwrap();
    assert_eq!(roster.len(), 1);
    assert_eq!(roster[0].device_id, identity.device_id);
    assert_eq!(roster[0].name, "alice-laptop");
}

#[tokio::test]
async fn hive_upsert_updates_existing_entry_status() {
    let (s, _dir) = make_store().await;
    let identity = crate::hive::identity::generate();
    let join_record = crate::hive::roster::create_join_record(&identity, "bob-phone", 1000);
    let mut entry = crate::hive::roster::RosterEntry {
        device_id: identity.device_id.clone(),
        public_key: crate::hive::identity::public_key_hex(&identity),
        name: "bob-phone".to_string(),
        status: crate::hive::roster::RosterStatus::Active,
        joined_at: 1000,
        revoked_at: None,
        revoked_by: None,
        join_record,
        revocation_record: None,
    };
    s.hive_upsert_roster_entry(&entry).await.unwrap();

    entry.status = crate::hive::roster::RosterStatus::Revoked;
    entry.revoked_at = Some(2000);
    entry.revoked_by = Some("hive_someoneelse00000000".to_string());
    s.hive_upsert_roster_entry(&entry).await.unwrap();

    let roster = s.hive_list_roster().await.unwrap();
    assert_eq!(
        roster.len(),
        1,
        "upsert must replace, not duplicate, the existing row"
    );
    assert_eq!(roster[0].status, crate::hive::roster::RosterStatus::Revoked);
    assert_eq!(roster[0].revoked_at, Some(2000));
}

#[test]
fn hive_content_hash_is_stable_for_identical_input() {
    let tags = vec!["topic:sync".to_string()];
    let a =
        crate::store::compute_hive_content_hash("Title", "Content", &tags, "workspace", "project");
    let b =
        crate::store::compute_hive_content_hash("Title", "Content", &tags, "workspace", "project");
    assert_eq!(a, b);
}

#[test]
fn hive_content_hash_changes_when_tags_change_but_content_does_not() {
    let with_tag = crate::store::compute_hive_content_hash(
        "Title",
        "Content",
        &["topic:sync".to_string()],
        "workspace",
        "project",
    );
    let without_tag =
        crate::store::compute_hive_content_hash("Title", "Content", &[], "workspace", "project");
    assert_ne!(
        with_tag, without_tag,
        "a tag-only change must produce a different hash"
    );
}

#[test]
fn hive_content_hash_is_order_independent_for_tags() {
    let a = crate::store::compute_hive_content_hash(
        "Title",
        "Content",
        &["a".to_string(), "b".to_string()],
        "workspace",
        "project",
    );
    let b = crate::store::compute_hive_content_hash(
        "Title",
        "Content",
        &["b".to_string(), "a".to_string()],
        "workspace",
        "project",
    );
    assert_eq!(
        a, b,
        "tag order must not affect the hash, since memory_tags has no defined order"
    );
}

#[tokio::test]
async fn delete_writes_a_tombstone() {
    let (store, _dir) = make_store().await;
    store
        .store(&NewMemoryRow {
            id: "mem_deltest0000000000000000000001",
            title: "t",
            content: "c",
            tags: &[],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    store
        .delete("mem_deltest0000000000000000000001")
        .await
        .unwrap();
    let mut rows = store
        .conn
        .query(
            "SELECT deleted_at FROM hive_tombstones WHERE memory_id = ?1",
            libsql::params!["mem_deltest0000000000000000000001"],
        )
        .await
        .unwrap();
    assert!(rows.next().await.unwrap().is_some());
}

#[tokio::test]
async fn delete_all_writes_a_tombstone_per_memory() {
    let (store, _dir) = make_store().await;
    store
        .store(&NewMemoryRow {
            id: "mem_delalltest000000000000000001",
            title: "t",
            content: "c",
            tags: &[],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    store.delete_all().await.unwrap();
    let mut rows = store
        .conn
        .query("SELECT COUNT(*) FROM hive_tombstones", ())
        .await
        .unwrap();
    let count: i64 = rows.next().await.unwrap().unwrap().get(0).unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn hive_manifest_lists_stored_memories_with_hash_and_updated_at() {
    let (store, _dir) = make_store().await;
    store
        .store(&NewMemoryRow {
            id: "mem_manifesttest0000000000000001",
            title: "t",
            content: "c",
            tags: &[],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    let manifest = store.hive_manifest().await.unwrap();
    let (hash, _updated_at) = manifest
        .memories
        .get("mem_manifesttest0000000000000001")
        .unwrap();
    assert!(!hash.is_empty());
}

#[tokio::test]
async fn hive_manifest_backfills_hash_for_pre_existing_memories() {
    let (store, _dir) = make_store().await;
    // Simulate a memory written before hive_content_hash existed (V9's
    // migration added the column as nullable; nothing but a real write
    // through store()/update()/etc. computes it -- a row untouched since
    // before that point would have NULL here). Bypass store() and insert
    // directly so hive_content_hash stays NULL, matching a genuinely legacy
    // row rather than one that's already been backfilled by store()'s own
    // hashing.
    store
        .conn
        .execute(
            "INSERT INTO memories (id, title, content, created_at, updated_at, token_count, layer, memory_type, hive_content_hash)
             VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6, ?7, NULL)",
            libsql::params![
                "mem_legacynullhash000000000000001",
                "legacy title",
                "legacy content",
                1000i64,
                10i64,
                "workspace",
                "project",
            ],
        )
        .await
        .unwrap();

    let manifest = store.hive_manifest().await.unwrap();
    let (hash, _updated_at) = manifest
        .memories
        .get("mem_legacynullhash000000000000001")
        .expect("legacy memory with a NULL hash must be backfilled and appear in the manifest");
    assert!(!hash.is_empty());

    let expected = crate::store::compute_hive_content_hash(
        "legacy title",
        "legacy content",
        &[],
        "workspace",
        "project",
    );
    assert_eq!(hash, &expected);
}

#[tokio::test]
async fn hive_manifest_lists_tombstones() {
    let (store, _dir) = make_store().await;
    store
        .store(&NewMemoryRow {
            id: "mem_tombmanifest00000000000000001",
            title: "t",
            content: "c",
            tags: &[],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    store
        .delete("mem_tombmanifest00000000000000001")
        .await
        .unwrap();
    let manifest = store.hive_manifest().await.unwrap();
    assert!(
        manifest
            .tombstones
            .contains_key("mem_tombmanifest00000000000000001")
    );
}

#[tokio::test]
async fn hive_settings_override_round_trips() {
    let (store, _dir) = make_store().await;
    assert!(store.hive_settings_override().await.unwrap().is_none());
    store
        .set_hive_settings_override(120, 30, 1000)
        .await
        .unwrap();
    let (sync_s, ping_s, updated_at) = store.hive_settings_override().await.unwrap().unwrap();
    assert_eq!((sync_s, ping_s, updated_at), (120, 30, 1000));
}

#[tokio::test]
async fn hive_enabled_override_round_trips() {
    let (store, _dir) = make_store().await;
    assert_eq!(store.hive_enabled_override().await.unwrap(), None);
    store.set_hive_enabled_override(true).await.unwrap();
    assert_eq!(store.hive_enabled_override().await.unwrap(), Some(true));
    store.set_hive_enabled_override(false).await.unwrap();
    assert_eq!(store.hive_enabled_override().await.unwrap(), Some(false));
}

#[tokio::test]
async fn hive_trusted_networks_round_trip() {
    let (store, _dir) = make_store().await;
    assert!(store.hive_trusted_networks().await.unwrap().is_empty());

    store
        .add_hive_trusted_network("ssid:home-wifi", Some("Home".to_string()))
        .await
        .unwrap();
    let list = store.hive_trusted_networks().await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "ssid:home-wifi");
    assert_eq!(list[0].label, Some("Home".to_string()));

    // Adding the same id again does not duplicate it.
    store
        .add_hive_trusted_network("ssid:home-wifi", None)
        .await
        .unwrap();
    assert_eq!(store.hive_trusted_networks().await.unwrap().len(), 1);

    store
        .add_hive_trusted_network("mac:aabbccddeeff", None)
        .await
        .unwrap();
    assert_eq!(store.hive_trusted_networks().await.unwrap().len(), 2);

    store
        .remove_hive_trusted_network("ssid:home-wifi")
        .await
        .unwrap();
    let list = store.hive_trusted_networks().await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "mac:aabbccddeeff");
}

#[tokio::test]
async fn write_conflict_with_source_device_increments_peer_pending_count() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_srcconf", "SC", "local", &[]))
        .await
        .unwrap();
    let entry = s.recall_by_id("mem_srcconf").await.unwrap().unwrap();

    let conflict = s
        .write_conflict(
            "mem_srcconf",
            "remote",
            "local",
            entry.updated_at + 1,
            entry.updated_at,
            Some("hive_devicea"),
        )
        .await
        .unwrap();
    assert_eq!(conflict.source_device_id.as_deref(), Some("hive_devicea"));

    let status = s
        .hive_get_peer_status("hive_devicea")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(status.pending_conflict_count, 1);

    // A second conflict from the same device increments again.
    s.write_conflict(
        "mem_srcconf",
        "remote2",
        "local",
        entry.updated_at + 2,
        entry.updated_at,
        Some("hive_devicea"),
    )
    .await
    .unwrap();
    let status = s
        .hive_get_peer_status("hive_devicea")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(status.pending_conflict_count, 2);
}

#[tokio::test]
async fn resolving_a_sourced_conflict_decrements_peer_pending_count() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_resconf", "RC", "local", &[]))
        .await
        .unwrap();
    let entry = s.recall_by_id("mem_resconf").await.unwrap().unwrap();
    let conflict = s
        .write_conflict(
            "mem_resconf",
            "remote",
            "local",
            entry.updated_at + 1,
            entry.updated_at,
            Some("hive_deviceb"),
        )
        .await
        .unwrap();
    assert_eq!(
        s.hive_get_peer_status("hive_deviceb")
            .await
            .unwrap()
            .unwrap()
            .pending_conflict_count,
        1
    );

    assert!(
        s.resolve_conflict(&conflict.id, "keep_local")
            .await
            .unwrap()
    );
    assert_eq!(
        s.hive_get_peer_status("hive_deviceb")
            .await
            .unwrap()
            .unwrap()
            .pending_conflict_count,
        0
    );
}

#[tokio::test]
async fn resolving_an_unsourced_conflict_touches_no_peer_status() {
    // The cloud-sync ([sync]) path's conflicts have no source device --
    // resolving one must not panic or create a spurious hive_peer_status row.
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_nosrc", "NS", "local", &[]))
        .await
        .unwrap();
    let entry = s.recall_by_id("mem_nosrc").await.unwrap().unwrap();
    let conflict = s
        .write_conflict(
            "mem_nosrc",
            "remote",
            "local",
            entry.updated_at + 1,
            entry.updated_at,
            None,
        )
        .await
        .unwrap();
    assert!(conflict.source_device_id.is_none());
    assert!(
        s.resolve_conflict(&conflict.id, "keep_local")
            .await
            .unwrap()
    );
    // No panic, and no phantom peer-status row for an empty device id.
    assert!(s.hive_get_peer_status("").await.unwrap().is_none());
}

#[tokio::test]
async fn apply_incoming_memory_applies_when_remote_is_newer() {
    let (store, _dir) = make_store().await;
    store
        .store(&crate::store::NewMemoryRow {
            id: "mem_applytest0000000000000000001",
            title: "old",
            content: "old content",
            tags: &[],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    let mut incoming = store
        .recall_by_id("mem_applytest0000000000000000001")
        .await
        .unwrap()
        .unwrap();
    incoming.title = "new".to_string();
    incoming.content = "new content".to_string();
    incoming.updated_at += 100;
    let outcome = store.apply_incoming_memory(&incoming, None).await.unwrap();
    assert!(matches!(outcome, crate::store::ApplyOutcome::Applied));
    let after = store
        .recall_by_id("mem_applytest0000000000000000001")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after.title, "new");
}

#[tokio::test]
async fn apply_incoming_memory_keeps_local_when_local_is_newer() {
    let (store, _dir) = make_store().await;
    store
        .store(&crate::store::NewMemoryRow {
            id: "mem_applytest0000000000000000002",
            title: "local",
            content: "local content",
            tags: &[],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    let local = store
        .recall_by_id("mem_applytest0000000000000000002")
        .await
        .unwrap()
        .unwrap();
    let mut incoming = local.clone();
    incoming.title = "stale remote".to_string();
    incoming.updated_at -= 100;
    let outcome = store.apply_incoming_memory(&incoming, None).await.unwrap();
    assert!(matches!(outcome, crate::store::ApplyOutcome::KeptLocal));
    let after = store
        .recall_by_id("mem_applytest0000000000000000002")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after.title, "local");
}

#[tokio::test]
async fn apply_incoming_memory_conflicts_on_equal_timestamps() {
    let (store, _dir) = make_store().await;
    store
        .store(&crate::store::NewMemoryRow {
            id: "mem_applytest0000000000000000003",
            title: "local",
            content: "local content",
            tags: &[],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    let local = store
        .recall_by_id("mem_applytest0000000000000000003")
        .await
        .unwrap()
        .unwrap();
    let mut incoming = local.clone();
    incoming.title = "conflicting remote".to_string();
    // same updated_at as local -- ambiguous, must conflict rather than pick a winner
    let outcome = store.apply_incoming_memory(&incoming, None).await.unwrap();
    assert!(matches!(outcome, crate::store::ApplyOutcome::Conflicted));
    assert_eq!(store.pending_conflict_count().await.unwrap(), 1);
}

#[tokio::test]
async fn apply_incoming_memory_conflicts_on_implausible_future_skew() {
    let (store, _dir) = make_store().await;
    store
        .store(&crate::store::NewMemoryRow {
            id: "mem_applytest0000000000000000004",
            title: "local",
            content: "local content",
            tags: &[],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    let local = store
        .recall_by_id("mem_applytest0000000000000000004")
        .await
        .unwrap()
        .unwrap();
    let mut incoming = local.clone();
    incoming.title = "clock-skewed remote".to_string();
    incoming.updated_at = crate::store::chrono_now() + 301; // just past the 300s skew threshold
    let outcome = store.apply_incoming_memory(&incoming, None).await.unwrap();
    assert!(matches!(outcome, crate::store::ApplyOutcome::Conflicted));
}

#[tokio::test]
async fn hive_upsert_peer_status_round_trips() {
    let (store, _dir) = make_store().await;
    store
        .hive_upsert_peer_status("hive_peertest0001", true, Some(1000))
        .await
        .unwrap();
    let status = store
        .hive_get_peer_status("hive_peertest0001")
        .await
        .unwrap()
        .unwrap();
    assert!(status.online);
    assert_eq!(status.last_synced_at, Some(1000));
}

#[tokio::test]
async fn hive_upsert_peer_status_updates_existing_row() {
    let (store, _dir) = make_store().await;
    store
        .hive_upsert_peer_status("hive_peertest0002", true, Some(1000))
        .await
        .unwrap();
    store
        .hive_upsert_peer_status("hive_peertest0002", false, Some(1000))
        .await
        .unwrap();
    let status = store
        .hive_get_peer_status("hive_peertest0002")
        .await
        .unwrap()
        .unwrap();
    assert!(!status.online);
}

#[tokio::test]
async fn hive_upsert_peer_status_none_preserves_existing_last_synced_at() {
    // This is the exact case ping_once relies on: marking a peer offline
    // (online: false) after a failed contact attempt must not erase the
    // last known-good sync timestamp, only flip the online flag.
    let (store, _dir) = make_store().await;
    store
        .hive_upsert_peer_status("hive_peertest0003", true, Some(1000))
        .await
        .unwrap();
    store
        .hive_upsert_peer_status("hive_peertest0003", false, None)
        .await
        .unwrap();
    let status = store
        .hive_get_peer_status("hive_peertest0003")
        .await
        .unwrap()
        .unwrap();
    assert!(!status.online);
    assert_eq!(status.last_synced_at, Some(1000));
}

#[tokio::test]
async fn hive_push_payload_for_returns_none_for_missing_memory() {
    let (store, _dir) = make_store().await;
    assert!(
        store
            .hive_push_payload_for("mem_doesnotexist00000000000001")
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn hive_push_payload_for_includes_current_hash() {
    let (store, _dir) = make_store().await;
    store
        .store(&NewMemoryRow {
            id: "mem_pushpayload0000000000000001",
            title: "t",
            content: "c",
            tags: &[],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    let payload = store
        .hive_push_payload_for("mem_pushpayload0000000000000001")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(payload["kind"], "memory");
    assert!(!payload["hive_content_hash"].as_str().unwrap().is_empty());
}

#[tokio::test]
async fn apply_incoming_memory_preserves_the_remote_timestamp() {
    // LWW only converges if every device compares the same timestamp for
    // the same version; stamping "now" on a pulled copy made it look newer
    // than the origin, so the origin's next edit could be judged stale.
    let (store, _dir) = make_store().await;
    let remote_ts = crate::store::chrono_now() - 1000;
    let incoming = crate::store::MemoryEntry {
        id: "mem_tsapply00000000000000000001".to_string(),
        title: "from peer".to_string(),
        content: "c".to_string(),
        tags: vec![],
        created_at: remote_ts,
        updated_at: remote_ts,
        token_count: None,
        layer: "workspace".to_string(),
        memory_type: "project".to_string(),
    };
    let outcome = store.apply_incoming_memory(&incoming, None).await.unwrap();
    assert!(matches!(outcome, crate::store::ApplyOutcome::Applied));
    let stored = store
        .recall_by_id("mem_tsapply00000000000000000001")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.updated_at, remote_ts);
    assert_eq!(stored.created_at, remote_ts);

    // Overwriting an existing, older local copy keeps the remote timestamp too.
    let mut newer = incoming.clone();
    newer.title = "edited on peer".to_string();
    newer.updated_at = remote_ts + 10;
    let outcome = store.apply_incoming_memory(&newer, None).await.unwrap();
    assert!(matches!(outcome, crate::store::ApplyOutcome::Applied));
    let stored = store
        .recall_by_id("mem_tsapply00000000000000000001")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.updated_at, remote_ts + 10);
}

#[tokio::test]
async fn apply_incoming_memory_does_not_resurrect_a_tombstoned_memory() {
    let (store, _dir) = make_store().await;
    store
        .store(&crate::store::NewMemoryRow {
            id: "mem_noresurrect0000000000000001",
            title: "t",
            content: "c",
            tags: &[],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    let original = store
        .recall_by_id("mem_noresurrect0000000000000001")
        .await
        .unwrap()
        .unwrap();
    assert!(
        store
            .delete("mem_noresurrect0000000000000001")
            .await
            .unwrap()
    );
    let deleted_at = store
        .hive_tombstone_for("mem_noresurrect0000000000000001")
        .await
        .unwrap()
        .unwrap();

    // A peer that hasn't processed the tombstone still advertises the old
    // version: it must stay deleted here.
    let stale = crate::store::MemoryEntry {
        updated_at: original.updated_at.min(deleted_at),
        ..original.clone()
    };
    let outcome = store.apply_incoming_memory(&stale, None).await.unwrap();
    assert!(matches!(outcome, crate::store::ApplyOutcome::KeptLocal));
    assert!(
        store
            .recall_by_id("mem_noresurrect0000000000000001")
            .await
            .unwrap()
            .is_none()
    );

    // A genuinely newer version (edited after the deletion) does come back,
    // and clears the tombstone so it isn't advertised alongside a live row.
    let revived = crate::store::MemoryEntry {
        title: "recreated".to_string(),
        updated_at: deleted_at + 1,
        ..original
    };
    let outcome = store.apply_incoming_memory(&revived, None).await.unwrap();
    assert!(matches!(outcome, crate::store::ApplyOutcome::Applied));
    assert!(
        store
            .hive_tombstone_for("mem_noresurrect0000000000000001")
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn apply_incoming_tombstone_records_deletion_and_respects_newer_local_edit() {
    let (store, _dir) = make_store().await;
    // Unknown id: nothing to delete, but the tombstone is recorded at the
    // peer's time so a third peer's stale copy can't resurrect it later.
    assert!(
        !store
            .apply_incoming_tombstone("mem_tombrec00000000000000000001", 5000)
            .await
            .unwrap()
    );
    assert_eq!(
        store
            .hive_tombstone_for("mem_tombrec00000000000000000001")
            .await
            .unwrap(),
        Some(5000)
    );
    // A later deletion time wins; an earlier one doesn't regress it.
    store
        .apply_incoming_tombstone("mem_tombrec00000000000000000001", 6000)
        .await
        .unwrap();
    store
        .apply_incoming_tombstone("mem_tombrec00000000000000000001", 4000)
        .await
        .unwrap();
    assert_eq!(
        store
            .hive_tombstone_for("mem_tombrec00000000000000000001")
            .await
            .unwrap(),
        Some(6000)
    );

    // A local copy edited at or after the deletion time survives it.
    store
        .store(&crate::store::NewMemoryRow {
            id: "mem_tombrec00000000000000000002",
            title: "edited later",
            content: "c",
            tags: &[],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await
        .unwrap();
    let local = store
        .recall_by_id("mem_tombrec00000000000000000002")
        .await
        .unwrap()
        .unwrap();
    assert!(
        !store
            .apply_incoming_tombstone("mem_tombrec00000000000000000002", local.updated_at - 1)
            .await
            .unwrap()
    );
    assert!(
        store
            .recall_by_id("mem_tombrec00000000000000000002")
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        store
            .hive_tombstone_for("mem_tombrec00000000000000000002")
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn hive_merge_roster_persists_merge_and_keeps_revocations_sticky() {
    let (store, _dir) = make_store().await;
    let a = crate::hive::identity::generate();
    let b = crate::hive::identity::generate();
    let entry_for = |who: &crate::hive::identity::DeviceIdentity, name: &str| {
        crate::hive::roster::RosterEntry {
            device_id: who.device_id.clone(),
            public_key: crate::hive::identity::public_key_hex(who),
            name: name.to_string(),
            status: crate::hive::roster::RosterStatus::Active,
            joined_at: 1000,
            revoked_at: None,
            revoked_by: None,
            join_record: crate::hive::roster::create_join_record(who, name, 1000),
            revocation_record: None,
        }
    };

    let merged = store
        .hive_merge_roster(vec![entry_for(&a, "a"), entry_for(&b, "b")])
        .await
        .unwrap();
    assert_eq!(merged.len(), 2);
    assert_eq!(store.hive_list_roster().await.unwrap().len(), 2);

    // A revokes B; the merged result is what's persisted.
    let mut b_revoked = entry_for(&b, "b");
    b_revoked.revocation_record = Some(crate::hive::roster::create_revocation_record(
        &a,
        &b.device_id,
        2000,
    ));
    store.hive_merge_roster(vec![b_revoked]).await.unwrap();
    let b_row = store
        .hive_list_roster()
        .await
        .unwrap()
        .into_iter()
        .find(|e| e.device_id == b.device_id)
        .unwrap();
    assert_eq!(b_row.status, crate::hive::roster::RosterStatus::Revoked);

    // A later gossip of B's plain Active entry must not un-revoke it.
    store
        .hive_merge_roster(vec![entry_for(&b, "b")])
        .await
        .unwrap();
    let b_row = store
        .hive_list_roster()
        .await
        .unwrap()
        .into_iter()
        .find(|e| e.device_id == b.device_id)
        .unwrap();
    assert_eq!(b_row.status, crate::hive::roster::RosterStatus::Revoked);
}
/// All handlers share one libsql connection, and a libsql transaction is
/// just `BEGIN` on that connection. Without the store's write lock, two
/// tasks that both reach `BEGIN` fail with "cannot start a transaction
/// within a transaction", and a bystander's statement can be swallowed by
/// (and rolled back with) another task's transaction. Multi-threaded on
/// purpose so the writers genuinely interleave.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_writers_never_collide_on_the_shared_connection() {
    let (s, _dir) = make_store().await;
    let store = std::sync::Arc::new(s);
    let mut handles = Vec::new();
    for i in 0..40u32 {
        let store = store.clone();
        handles.push(tokio::spawn(async move {
            let id = format!("mem_{i:032x}");
            store
                .store(&test_row(&id, "t", "c", &["topic:x".into()]))
                .await?;
            store.update(&id, "t2", "c2", &[]).await?;
            store.set_meta("last_writer", &i.to_string()).await?;
            // What hive runs in the background, next to the writes above (#264).
            {
                let _w = store.write().await;
                let clear = "UPDATE memories SET hive_content_hash = NULL WHERE id = ?1";
                store.conn.execute(clear, params![id.as_str()]).await?;
            }
            store.hive_manifest().await?;
            store.hive_merge_roster(vec![]).await?;
            store.hive_upsert_peer_status("hive_x", true, None).await?;
            let deleted = format!("mem_d{i:031x}");
            store.apply_incoming_tombstone(&deleted, 1).await?;
            anyhow::Ok(())
        }));
    }
    for h in handles {
        h.await.unwrap().expect("no writer may fail");
    }
    assert_eq!(store.count().await.unwrap(), 40);
    for i in 0..40u32 {
        let e = store
            .recall_by_id(&format!("mem_{i:032x}"))
            .await
            .unwrap()
            .expect("every write must have landed");
        assert_eq!(e.content, "c2");
    }
}

/// The peer's deletion has to wait for a write in progress before it compares
/// dates, or it deletes the newer edit that write is saving.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_peers_deletion_does_not_remove_an_edit_being_saved() {
    let (s, _dir) = make_store().await;
    let store = std::sync::Arc::new(s);
    let id = "mem_00000000000000000000000000000001";
    store.store(&test_row(id, "t", "c", &[])).await.unwrap();
    let deleted_at = chrono_now() + 10;

    let writing = store.write().await;
    let peer = store.clone();
    let deletion = tokio::spawn(async move { peer.apply_incoming_tombstone(id, deleted_at).await });
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let edit = "UPDATE memories SET updated_at = ?2 WHERE id = ?1";
    let edited_at = deleted_at + 1;
    store
        .conn
        .execute(edit, params![id, edited_at])
        .await
        .unwrap();
    drop(writing);

    assert!(!deletion.await.unwrap().unwrap(), "nothing was deleted");
    assert!(store.recall_by_id(id).await.unwrap().is_some());
}

/// `list_memories`/`search` batch their tag lookup 500 ids at a time; cross
/// the batch boundary and check the result matches the per-id path exactly.
#[tokio::test]
async fn batched_tag_loading_matches_per_memory_recall_across_batches() {
    let (s, _dir) = make_store().await;
    for i in 0..503u32 {
        let tags: Vec<String> = match i % 3 {
            0 => vec![],
            1 => vec![format!("topic:t{i}")],
            _ => vec![
                format!("topic:t{i}"),
                "lang:rust".to_string(),
                "kind:pattern".to_string(),
            ],
        };
        s.store(&test_row(&format!("mem_{i:032x}"), "t", "c", &tags))
            .await
            .unwrap();
    }
    let listed = s.list_memories(1000, 0).await.unwrap();
    assert_eq!(listed.len(), 503);
    for e in &listed {
        let single = s.recall_by_id(&e.id).await.unwrap().unwrap();
        assert_eq!(e.tags, single.tags, "tags for {}", e.id);
    }
    let hits = s.search("c", 50).await.unwrap();
    assert!(!hits.is_empty());
    for e in &hits {
        let single = s.recall_by_id(&e.id).await.unwrap().unwrap();
        assert_eq!(e.tags, single.tags);
    }
}

#[tokio::test]
async fn create_feedback_returns_none_for_unknown_memory() {
    let (s, _dir) = make_store().await;
    let result = s
        .create_feedback("mem_nope", "incorrect", None)
        .await
        .unwrap();
    assert!(result.is_none());
}

#[tokio::test]
async fn create_feedback_returns_entry_for_known_memory() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_1", "t", "c", &[])).await.unwrap();
    let entry = s
        .create_feedback("mem_1", "outdated", Some("stale"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(entry.memory_id, "mem_1");
    assert_eq!(entry.signal, "outdated");
}

#[tokio::test]
async fn delete_all_also_clears_sync_journal_and_session_start_log() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_1", "t", "c", &[])).await.unwrap();
    assert!(
        !s.take_journal().await.unwrap().is_empty(),
        "store() journals the write"
    );
    s.log_session_start(
        "/proj",
        &crate::session::SessionStartResult {
            project: "p".to_string(),
            loaded: vec![],
            skipped: vec![],
            used_tokens: 0,
            max_tokens: 100,
            memories_recalled: 0,
            roots_missing: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(s.list_session_logs(10).await.unwrap().len(), 1);

    let deleted = s.delete_all().await.unwrap();
    assert_eq!(deleted, 1);
    assert!(
        s.take_journal().await.unwrap().is_empty(),
        "journal must be cleared too"
    );
    assert!(
        s.list_session_logs(10).await.unwrap().is_empty(),
        "session_start_log must be cleared too"
    );
}

/// A real-format memory id (`mem_` + 32 hex), so content links to it parse
/// and create edges.
fn hid(n: u128) -> String {
    format!("mem_{n:032x}")
}

#[tokio::test]
async fn role_namespace_accepts_root_and_index_and_rejects_other_values() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(
        &hid(1),
        "r",
        "c",
        &["role:root".into(), "project:p".into()],
    ))
    .await
    .unwrap();
    s.store(&test_row(
        &hid(2),
        "i",
        "c",
        &["role:index".into(), "project:p".into()],
    ))
    .await
    .unwrap();
    assert!(
        s.store(&test_row(&hid(3), "x", "c", &["role:leaf".into()]))
            .await
            .is_err(),
        "role is a fixed-values namespace"
    );
    assert!(
        s.store(&test_row(
            &hid(4),
            "y",
            "c",
            &["role:index".into(), "role:root".into()]
        ))
        .await
        .is_err(),
        "role is single_value"
    );
}

#[tokio::test]
async fn tag_namespace_registry_backfills_role_over_a_stale_saved_registry() {
    let (s, _dir) = make_store().await;
    s.set_meta(
        "tag_namespaces",
        r##"{"part": {"color": "#f0883e", "values": ["index", "fragment"], "values_mode": "fixed"}}"##,
    )
    .await
    .unwrap();
    let registry = s.tag_namespace_registry().await;
    assert_eq!(
        registry["role"]["values"],
        serde_json::json!(["root", "index"])
    );
}

#[tokio::test]
async fn find_root_matches_project_case_insensitively_and_org_wide_root_has_no_project() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(
        &hid(1),
        "mynd root",
        "c",
        &["role:root".into(), "project:mynd".into()],
    ))
    .await
    .unwrap();
    s.store(&test_row(&hid(2), "org root", "c", &["role:root".into()]))
        .await
        .unwrap();
    s.store(&test_row(
        &hid(3),
        "index",
        "c",
        &["role:index".into(), "project:mynd".into()],
    ))
    .await
    .unwrap();
    assert_eq!(s.find_root(Some("Mynd")).await.unwrap().unwrap().id, hid(1));
    assert_eq!(s.find_root(None).await.unwrap().unwrap().id, hid(2));
    assert!(s.find_root(Some("other")).await.unwrap().is_none());
}

#[tokio::test]
async fn second_root_for_same_project_is_rejected_on_store_update_and_add_tags() {
    let (s, _dir) = make_store().await;
    let root_tags: Vec<String> = vec!["role:root".into(), "project:mynd".into()];
    s.store(&test_row(&hid(1), "root", "c", &root_tags))
        .await
        .unwrap();

    let err = s
        .store(&test_row(&hid(2), "root 2", "c", &root_tags))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("already has a root"), "{err}");

    s.store(&test_row(&hid(3), "leaf", "c", &["project:mynd".into()]))
        .await
        .unwrap();
    assert!(s.update(&hid(3), "leaf", "c", &root_tags).await.is_err());
    assert!(s.add_tags(&hid(3), &["role:root".into()]).await.is_err());
    assert!(
        !s.update(&hid(9), "missing", "c", &root_tags).await.unwrap(),
        "a missing id is not-found, not a root conflict"
    );

    // Dropping project:* from a root claims the org-wide scope, so a second
    // project-less root is refused there too.
    s.store(&test_row(&hid(5), "org-wide", "c", &["role:root".into()]))
        .await
        .unwrap();
    assert!(
        s.remove_tags(&hid(1), &["project:mynd".into()])
            .await
            .is_err()
    );

    // Re-storing the root itself and a root for another project are fine.
    s.store(&test_row(&hid(1), "root", "c2", &root_tags))
        .await
        .unwrap();
    s.store(&test_row(
        &hid(4),
        "other root",
        "c",
        &["role:root".into(), "project:other".into()],
    ))
    .await
    .unwrap();
}

#[tokio::test]
async fn sync_duplicated_roots_stay_editable_and_find_root_returns_the_oldest() {
    let (s, _dir) = make_store().await;
    let root_tags: Vec<String> = vec!["role:root".into(), "project:mynd".into()];
    s.store(&test_row(&hid(1), "first", "c", &root_tags))
        .await
        .unwrap();
    // The hive apply path skips the uniqueness check: a peer's copy must always apply.
    s.store_with_timestamp(
        &test_row(&hid(2), "second", "c", &root_tags),
        chrono_now() + 5,
    )
    .await
    .unwrap();
    assert_eq!(s.find_root(Some("mynd")).await.unwrap().unwrap().id, hid(1));
    assert!(
        s.update(&hid(2), "second", "edited", &root_tags)
            .await
            .unwrap(),
        "keeping an existing root claim is allowed"
    );
}

#[test]
fn validate_pointer_trims_and_rejects_bad_text() {
    assert_eq!(
        validate_pointer("  Sync notes: libsql setup  ").unwrap(),
        "Sync notes: libsql setup"
    );
    assert!(
        validate_pointer("   ")
            .unwrap_err()
            .to_string()
            .contains("empty")
    );
    assert!(
        validate_pointer(&"x".repeat(301))
            .unwrap_err()
            .to_string()
            .contains("300")
    );
    assert!(validate_pointer(&"x".repeat(300)).is_ok());
    assert!(
        validate_pointer("a ] b")
            .unwrap_err()
            .to_string()
            .contains(']')
    );
    assert!(
        validate_pointer("two\nlines")
            .unwrap_err()
            .to_string()
            .contains("newline")
    );
    assert!(
        validate_pointer("two\rlines")
            .unwrap_err()
            .to_string()
            .contains("newline")
    );
}

#[test]
fn append_pointer_writes_one_clean_line() {
    let id = "mem_00000000000000000000000000000001";
    assert_eq!(append_pointer("", "p", id), format!("- [p](child:{id})"));
    assert_eq!(
        append_pointer("   \n\n", "p", id),
        format!("- [p](child:{id})")
    );
    assert_eq!(
        append_pointer("# Index\n\n- [a](child:x)\n\n\n", "p", id),
        format!("# Index\n\n- [a](child:x)\n- [p](child:{id})")
    );
}

#[tokio::test]
async fn store_with_parent_writes_child_appends_pointer_and_creates_home_edge() {
    let (s, _dir) = make_store().await;
    let (root, first, second) = (hid(1), hid(2), hid(3));
    s.store(&test_row(
        &root,
        "root",
        "# Root\n\n",
        &["role:root".into(), "project:p".into()],
    ))
    .await
    .unwrap();

    let out = s
        .store_with_parent(
            &test_row(&first, "first", "one", &[]),
            &root,
            " first: what one holds ",
        )
        .await
        .unwrap();
    assert!(!out.parent_oversized);
    s.store_with_parent(
        &test_row(&second, "second", "two", &[]),
        &root,
        "second: what two holds",
    )
    .await
    .unwrap();

    let parent = s.recall_by_id(&root).await.unwrap().unwrap();
    assert_eq!(
        parent.content,
        format!(
            "# Root\n- [first: what one holds](child:{first})\n- [second: what two holds](child:{second})"
        )
    );
    assert!(s.recall_by_id(&first).await.unwrap().is_some());
    let home = s.get_edges_grouped(&second).await.unwrap().parents;
    assert_eq!(home.len(), 1);
    assert_eq!(home[0].id, root);
    assert_eq!(home[0].link_text.as_deref(), Some("second: what two holds"));
}

#[tokio::test]
async fn store_with_parent_writes_nothing_when_parent_is_missing_or_pointer_bad() {
    let (s, _dir) = make_store().await;
    let err = s
        .store_with_parent(&test_row(&hid(2), "c", "c", &[]), &hid(9), "ok")
        .await
        .unwrap_err();
    assert!(err.to_string().contains("not found"), "{err}");
    s.store(&test_row(&hid(1), "root", "r", &[])).await.unwrap();
    assert!(
        s.store_with_parent(&test_row(&hid(2), "c", "c", &[]), &hid(1), "bad ] pointer")
            .await
            .is_err()
    );
    assert!(
        s.store_with_parent(&test_row(&hid(1), "self", "c", &[]), &hid(1), "ok")
            .await
            .is_err(),
        "a memory cannot be its own parent"
    );
    assert!(s.recall_by_id(&hid(2)).await.unwrap().is_none());
    assert_eq!(s.recall_by_id(&hid(1)).await.unwrap().unwrap().content, "r");
}

#[tokio::test]
async fn store_with_parent_flags_an_oversized_parent_but_still_writes() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(&hid(1), "root", "short", &[]))
        .await
        .unwrap();
    s.set_meta("max_content_tokens", "12").await.unwrap();
    let out = s
        .store_with_parent(
            &test_row(&hid(2), "c", "x", &[]),
            &hid(1),
            "a long pointer describing the child memory in many many words",
        )
        .await
        .unwrap();
    assert!(out.parent_oversized);
    assert!(s.recall_by_id(&hid(2)).await.unwrap().is_some());
    assert!(
        s.recall_by_id(&hid(1))
            .await
            .unwrap()
            .unwrap()
            .content
            .contains(&hid(2)),
        "the pointer is appended even when the parent ends up over the limit"
    );
}

#[tokio::test]
async fn an_index_oversized_by_pointers_stays_editable_but_its_own_text_is_limited() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(&hid(1), "root", "short", &[]))
        .await
        .unwrap();
    s.set_meta("max_content_tokens", "12").await.unwrap();
    for n in 2..5 {
        s.store_with_parent(
            &test_row(&hid(n), "c", "x", &[]),
            &hid(1),
            "a long pointer describing the child memory in many many words",
        )
        .await
        .unwrap();
    }
    let parent = s.recall_by_id(&hid(1)).await.unwrap().unwrap();
    let edited = parent.content.replace("short", "short, edited");
    assert!(
        s.update(&hid(1), "root", &edited, &[]).await.unwrap(),
        "pointer lines don't count toward the limit"
    );
    let padded = parent.content.replace("short", &"word ".repeat(50));
    assert!(s.update(&hid(1), "root", &padded, &[]).await.is_err());
    let smuggled = format!("short\n- [{}](child:{})", "word ".repeat(70), hid(2));
    assert!(
        s.update(&hid(1), "root", &smuggled, &[]).await.is_err(),
        "a pointer-shaped line longer than any real pointer still counts"
    );
}

#[tokio::test]
async fn rewriting_a_memory_keeps_a_rejected_content_edge_rejected() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(&hid(1), "target", "t", &[]))
        .await
        .unwrap();
    let content = format!("see [the target]({})", hid(1));
    s.store(&test_row(&hid(2), "index", &content, &[]))
        .await
        .unwrap();
    let edge_id = s.list_edges(Some(&hid(2))).await.unwrap()[0].id.clone();
    s.set_edge_status(&edge_id, "rejected").await.unwrap();

    s.store_with_parent(&test_row(&hid(3), "c", "x", &[]), &hid(2), "child")
        .await
        .unwrap();

    let edges = s.list_edges(Some(&hid(2))).await.unwrap();
    let e = edges.iter().find(|e| e.id == edge_id).unwrap();
    assert_eq!(e.status, "rejected");
}

#[tokio::test]
async fn a_link_to_a_memory_that_arrives_later_gets_its_edge() {
    // A hive pull can apply an index before the child it points to; the
    // child's arrival must still create the index's child edge.
    let (s, _dir) = make_store().await;
    let content = format!("- [the child](child:{})", hid(2));
    s.store(&test_row(&hid(1), "index", &content, &[]))
        .await
        .unwrap();
    s.store(&test_row(&hid(2), "child", "c", &[]))
        .await
        .unwrap();

    let edges = s.list_edges(Some(&hid(1))).await.unwrap();
    assert!(
        edges
            .iter()
            .any(|e| e.source_id == hid(1) && e.target_id == hid(2) && e.relationship == "child"),
        "{edges:?}"
    );
}

#[tokio::test]
async fn hive_apply_accepts_a_memory_over_max_content_tokens() {
    // store_with_parent lets a parent grow past the limit; a peer must still
    // apply it, or every pull round would abort on it.
    let (s, _dir) = make_store().await;
    s.set_meta("max_content_tokens", "12").await.unwrap();
    let incoming = MemoryEntry {
        id: hid(1),
        title: "big index".into(),
        content: "word ".repeat(100),
        tags: vec![],
        created_at: 1,
        updated_at: chrono_now(),
        token_count: None,
        layer: "workspace".into(),
        memory_type: "project".into(),
    };
    assert_eq!(
        s.apply_incoming_memory(&incoming, None).await.unwrap(),
        ApplyOutcome::Applied
    );
    assert!(
        s.store(&test_row(&hid(2), "local", &"word ".repeat(100), &[]))
            .await
            .is_err(),
        "local writes keep the limit"
    );
}

#[tokio::test]
async fn store_with_parent_rejects_a_second_root_without_writing() {
    let (s, _dir) = make_store().await;
    let root_tags: Vec<String> = vec!["role:root".into(), "project:mynd".into()];
    s.store(&test_row(&hid(1), "root", "r", &root_tags))
        .await
        .unwrap();
    let err = s
        .store_with_parent(&test_row(&hid(2), "root 2", "c", &root_tags), &hid(1), "ok")
        .await
        .unwrap_err();
    assert!(err.to_string().contains("already has a root"), "{err}");
    assert!(s.recall_by_id(&hid(2)).await.unwrap().is_none());
    assert_eq!(s.recall_by_id(&hid(1)).await.unwrap().unwrap().content, "r");
}

#[tokio::test]
async fn delete_impact_lists_dangling_links_and_children_left_without_a_home() {
    let (s, _dir) = make_store().await;
    let (idx, other_home, only_child, shared_child, linker) =
        (hid(1), hid(2), hid(3), hid(4), hid(5));
    for id in [&only_child, &shared_child] {
        s.store(&test_row(id, "child", "c", &[])).await.unwrap();
    }
    s.store(&test_row(
        &idx,
        "index",
        &format!("- [only](child:{only_child})\n- [shared](child:{shared_child})"),
        &[],
    ))
    .await
    .unwrap();
    s.store(&test_row(
        &other_home,
        "other",
        &format!("- [shared too](child:{shared_child})"),
        &[],
    ))
    .await
    .unwrap();
    s.store(&test_row(
        &linker,
        "linker",
        &format!("see [the index]({idx})"),
        &[],
    ))
    .await
    .unwrap();

    let impact = s.delete_impact(&idx).await.unwrap();
    let ids = |v: &[RelatedMemory]| v.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&impact.dangling_in), vec![linker.clone()]);
    assert_eq!(ids(&impact.orphaned_children), vec![only_child.clone()]);
    assert_eq!(
        impact.orphaned_children[0].link_text.as_deref(),
        Some("only")
    );
}

#[tokio::test]
async fn delete_impact_ignores_a_child_mention_that_is_not_a_link() {
    let (s, _dir) = make_store().await;
    let (idx, child, sample) = (hid(1), hid(2), hid(3));
    s.store(&test_row(&child, "child", "c", &[])).await.unwrap();
    s.store(&test_row(
        &idx,
        "index",
        &format!("- [c](child:{child})"),
        &[],
    ))
    .await
    .unwrap();
    // No `[label]`, so the parser (and memory_tree) see no link here.
    s.store(&test_row(
        &sample,
        "code sample",
        &format!("`(child:{child})`"),
        &[],
    ))
    .await
    .unwrap();

    let impact = s.delete_impact(&idx).await.unwrap();
    assert_eq!(impact.orphaned_children.len(), 1);
    assert_eq!(impact.orphaned_children[0].id, child);
}

#[tokio::test]
async fn delete_impact_reads_children_from_content_when_edges_are_missing() {
    // Content is the source of truth, whatever state the edges are in.
    let (s, _dir) = make_store().await;
    let (idx, other_home, only_child, shared_child) = (hid(1), hid(2), hid(3), hid(4));
    s.store(&test_row(
        &idx,
        "index",
        &format!("- [only](child:{only_child})\n- [shared](child:{shared_child})"),
        &[],
    ))
    .await
    .unwrap();
    s.store(&test_row(
        &other_home,
        "other",
        &format!("- [shared too](child:{shared_child})"),
        &[],
    ))
    .await
    .unwrap();
    for id in [&only_child, &shared_child] {
        s.store(&test_row(id, "child", "c", &[])).await.unwrap();
    }
    s.conn.execute("DELETE FROM edges", ()).await.unwrap();

    let impact = s.delete_impact(&idx).await.unwrap();
    assert_eq!(
        impact
            .orphaned_children
            .iter()
            .map(|m| m.id.clone())
            .collect::<Vec<_>>(),
        vec![only_child]
    );
    assert_eq!(
        impact.orphaned_children[0].link_text.as_deref(),
        Some("only")
    );
}

#[tokio::test]
async fn memory_tree_walks_from_root_survives_cycles_and_lists_unreached_project_memories() {
    let (s, _dir) = make_store().await;
    let (root, a, b, orphan, outsider) = (hid(1), hid(2), hid(3), hid(4), hid(5));
    let p: Vec<String> = vec!["project:mynd".into()];
    s.store(&test_row(&b, "b", "leaf b", &p)).await.unwrap();
    s.store(&test_row(
        &a,
        "a",
        &format!("- [b: the leaf](child:{b})"),
        &["project:mynd".into(), "role:index".into()],
    ))
    .await
    .unwrap();
    // b points back at a: the walk must still terminate.
    s.store(&test_row(&b, "b", &format!("- [back to a](child:{a})"), &p))
        .await
        .unwrap();
    s.store(&test_row(
        &root,
        "root",
        &format!("- [a: everything about a](child:{a})"),
        &["project:mynd".into(), "role:root".into()],
    ))
    .await
    .unwrap();
    s.store(&test_row(&orphan, "orphan", "nobody links me", &p))
        .await
        .unwrap();
    s.store(&test_row(
        &outsider,
        "other project",
        "x",
        &["project:other".into()],
    ))
    .await
    .unwrap();

    let tree = s.memory_tree("Mynd").await.unwrap();
    assert_eq!(tree.root_id.as_deref(), Some(root.as_str()));
    let order: Vec<&str> = tree.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(
        order,
        vec![root.as_str(), a.as_str(), b.as_str(), orphan.as_str()]
    );
    let node = |id: &str| tree.nodes.iter().find(|n| n.id == id).unwrap();
    assert_eq!(node(&root).role.as_deref(), Some("root"));
    assert_eq!(node(&a).role.as_deref(), Some("index"));
    assert!(node(&b).reachable);
    assert!(!node(&orphan).reachable);
    assert!(node(&orphan).homes.is_empty());
    assert_eq!(
        node(&a).homes,
        vec![root.clone(), b.clone()],
        "two homes, sorted"
    );
    assert_eq!(node(&root).pointers[0].target_id, a);
    assert_eq!(node(&root).pointers[0].text, "a: everything about a");
    assert!(node(&root).tokens > 0);
    assert!(node(&a).tags.contains(&"role:index".to_string()));
}

#[tokio::test]
async fn memory_tree_reports_broken_pointers_and_legacy_parent_links() {
    let (s, _dir) = make_store().await;
    let (root, leaf, gone) = (hid(1), hid(2), hid(9));
    s.store(&test_row(
        &root,
        "root",
        "# r",
        &["role:root".into(), "project:mynd".into()],
    ))
    .await
    .unwrap();
    s.store(&test_row(
        &leaf,
        "leaf",
        &format!("see [old index]({gone}) and [up](parent:{root}) and [lost](child:{gone})"),
        &["project:mynd".into(), "part:fragment".into()],
    ))
    .await
    .unwrap();
    let tree = s.memory_tree("mynd").await.unwrap();
    let node = tree.nodes.iter().find(|n| n.id == leaf).unwrap();
    assert_eq!(
        node.broken_pointers,
        vec![gone.clone()],
        "only child: links count as pointers"
    );
    assert_eq!(node.parent_links, vec![root.clone()]);
    assert!(node.tags.contains(&"part:fragment".to_string()));
    assert!(!node.reachable, "a parent: link is not a home");
}

#[tokio::test]
async fn memory_tree_lists_cross_references_held_by_a_leaf() {
    let (s, _dir) = make_store().await;
    let (root, a, b, gone) = (hid(1), hid(2), hid(3), hid(9));
    s.store(&test_row(
        &root,
        "root",
        &format!("- [b: what it holds](child:{b})"),
        &["role:root".into(), "project:mynd".into()],
    ))
    .await
    .unwrap();
    s.store(&test_row(&b, "b", "c", &["project:mynd".into()]))
        .await
        .unwrap();
    s.store(&test_row(
        &a,
        "a",
        &format!("uses [b's replica settings]({b}), once [an old note]({gone})"),
        &["project:mynd".into()],
    ))
    .await
    .unwrap();
    let tree = s.memory_tree("mynd").await.unwrap();
    let node = tree.nodes.iter().find(|n| n.id == a).unwrap();
    assert_eq!(node.cross_refs.len(), 1);
    assert_eq!(node.cross_refs[0].target_id, b);
    assert_eq!(node.cross_refs[0].text, "b's replica settings");
    assert_eq!(node.broken_cross_refs, vec![gone]);
    assert!(
        node.pointers.is_empty(),
        "a cross-reference is not a pointer"
    );
    let b_node = tree.nodes.iter().find(|n| n.id == b).unwrap();
    assert_eq!(b_node.homes, vec![root], "a cross-reference is not a home");
}

#[tokio::test]
async fn memory_tree_without_a_root_lists_project_memories_unreached_by_title() {
    let (s, _dir) = make_store().await;
    let p: Vec<String> = vec!["project:mynd".into()];
    s.store(&test_row(&hid(1), "zeta", "z", &p)).await.unwrap();
    s.store(&test_row(&hid(2), "alpha", "a", &p)).await.unwrap();
    let tree = s.memory_tree("mynd").await.unwrap();
    assert!(tree.root_id.is_none());
    let titles: Vec<&str> = tree.nodes.iter().map(|n| n.title.as_str()).collect();
    assert_eq!(titles, vec!["alpha", "zeta"]);
    assert!(tree.nodes.iter().all(|n| !n.reachable));
}

fn incoming_entry(id: &str, title: &str, content: &str, updated_at: i64) -> MemoryEntry {
    MemoryEntry {
        id: id.to_string(),
        title: title.to_string(),
        content: content.to_string(),
        tags: vec![],
        created_at: updated_at,
        updated_at,
        token_count: None,
        layer: "workspace".to_string(),
        memory_type: "project".to_string(),
    }
}

#[tokio::test]
async fn hive_apply_accepts_a_parent_grown_past_the_size_limit() {
    let (s, _dir) = make_store().await;
    s.set_meta("max_content_tokens", "12").await.unwrap();
    let parent = incoming_entry(&hid(1), "index", &"word ".repeat(200), 1_000);
    let outcome = s.apply_incoming_memory(&parent, None).await.unwrap();
    assert!(matches!(outcome, ApplyOutcome::Applied));
}

#[tokio::test]
async fn an_index_applied_before_its_child_still_gets_the_child_edge() {
    let (s, _dir) = make_store().await;
    let (parent, child) = (hid(1), hid(2));
    let index = incoming_entry(&parent, "index", &format!("- [c](child:{child})"), 1_000);
    s.apply_incoming_memory(&index, None).await.unwrap();
    s.apply_incoming_memory(&incoming_entry(&child, "c", "c", 1_000), None)
        .await
        .unwrap();
    let home = s.get_edges_grouped(&child).await.unwrap().parents;
    assert_eq!(home.len(), 1);
    assert_eq!(home[0].id, parent);
}

#[tokio::test]
async fn appends_in_one_second_give_the_parent_strictly_newer_versions() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(&hid(1), "root", "r", &[])).await.unwrap();
    s.store_with_parent(&test_row(&hid(2), "a", "a", &[]), &hid(1), "a")
        .await
        .unwrap();
    let first = s.recall_by_id(&hid(1)).await.unwrap().unwrap().updated_at;
    s.store_with_parent(&test_row(&hid(3), "b", "b", &[]), &hid(1), "b")
        .await
        .unwrap();
    let second = s.recall_by_id(&hid(1)).await.unwrap().unwrap().updated_at;
    assert!(second > first, "{second} must be newer than {first}");
}

#[tokio::test]
async fn appending_a_pointer_keeps_a_rejected_edge_rejected() {
    let (s, _dir) = make_store().await;
    let (root, a) = (hid(1), hid(2));
    s.store(&test_row(&root, "root", "r", &[])).await.unwrap();
    s.store_with_parent(&test_row(&a, "a", "a", &[]), &root, "a")
        .await
        .unwrap();
    let edge = s.list_edges(Some(&a)).await.unwrap().remove(0);
    s.set_edge_status(&edge.id, "rejected").await.unwrap();
    s.store_with_parent(&test_row(&hid(3), "b", "b", &[]), &root, "b")
        .await
        .unwrap();
    assert_eq!(s.list_edges(Some(&a)).await.unwrap()[0].status, "rejected");
}

#[tokio::test]
async fn remove_tags_cannot_turn_a_project_root_into_a_second_org_wide_root() {
    let (s, _dir) = make_store().await;
    s.store(&test_row(&hid(1), "org", "o", &["role:root".into()]))
        .await
        .unwrap();
    s.store(&test_row(
        &hid(2),
        "proj",
        "p",
        &["role:root".into(), "project:p".into()],
    ))
    .await
    .unwrap();
    let err = s
        .remove_tags(&hid(2), &["project:p".into()])
        .await
        .unwrap_err();
    assert!(err.to_string().contains("already has a root"), "{err}");
}

#[tokio::test]
async fn a_fixed_namespace_rejects_an_unregistered_value_in_any_case() {
    let (s, _dir) = make_store().await;
    let err = s
        .store(&test_row(&hid(1), "t", "c", &["Role:bogus".into()]))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("not a registered value"), "{err}");
}

#[tokio::test]
async fn delete_impact_counts_only_parsed_links() {
    let (s, _dir) = make_store().await;
    let (index, child) = (hid(1), hid(2));
    s.store(&test_row(&index, "index", "i", &[])).await.unwrap();
    s.store_with_parent(&test_row(&child, "c", "c", &[]), &index, "c")
        .await
        .unwrap();
    s.store(&test_row(
        &hid(3),
        "prose",
        &format!("mentions (child:{child}) and (see {index}) without a link"),
        &[],
    ))
    .await
    .unwrap();
    let impact = s.delete_impact(&index).await.unwrap();
    assert_eq!(impact.orphaned_children.len(), 1, "prose is not a home");
    assert!(impact.dangling_in.is_empty(), "prose is not a link");
}

#[tokio::test]
async fn count_tagged_counts_memories_with_the_exact_tag() {
    let (store, _dir) = make_store().await;
    store
        .store(&test_row(
            "m1",
            "a",
            "x",
            &["project:demo".into(), "role:root".into()],
        ))
        .await
        .unwrap();
    store
        .store(&test_row("m2", "b", "x", &["project:demo".into()]))
        .await
        .unwrap();
    store
        .store(&test_row("m3", "c", "x", &["project:other".into()]))
        .await
        .unwrap();
    assert_eq!(store.count_tagged("project:demo").await.unwrap(), 2);
    assert_eq!(store.count_tagged("project:none").await.unwrap(), 0);
}

#[test]
fn normalize_tag_trims_around_the_tag_and_its_first_colon() {
    for (raw, want) in [
        ("project: demo", "project:demo"),
        (" Project : Demo ", "project:demo"),
        ("\u{a0}rust\t", "rust"),
        ("topic:a b", "topic:a b"),
        ("link: http://x: y", "link:http://x: y"),
    ] {
        assert_eq!(normalize_tag(raw), want);
    }
}

#[tokio::test]
async fn spaced_and_plain_forms_are_stored_as_one_tag() {
    let (s, _dir) = make_store().await;
    let tags = ["project: demo".to_string(), "project:demo".to_string()];
    s.store(&test_row("mem_1", "t", "c", &tags)).await.unwrap();
    let entry = s.recall_by_id("mem_1").await.unwrap().unwrap();
    assert_eq!(entry.tags, ["project:demo"]);
}

#[tokio::test]
async fn spaced_project_tags_still_count_as_two_projects() {
    let (s, _dir) = make_store().await;
    let tags = [" project:a".to_string(), "project:b".to_string()];
    let err = s
        .store(&test_row("mem_1", "t", "c", &tags))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("at most one project"), "{err}");
}

#[tokio::test]
async fn spaced_root_is_refused_when_the_project_has_one() {
    let (s, _dir) = make_store().await;
    let tags = ["role:root".to_string(), "project:demo".to_string()];
    s.store(&test_row("mem_1", "t", "c", &tags)).await.unwrap();
    let spaced = ["role:root".to_string(), "project: demo".to_string()];
    assert!(s.check_root_unique("mem_2", &spaced).await.is_err());
}

#[tokio::test]
async fn add_and_remove_tags_ignore_spaces() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_1", "t", "c", &[])).await.unwrap();
    s.add_tags("mem_1", &["topic: a".into()]).await.unwrap();
    let entry = s.recall_by_id("mem_1").await.unwrap().unwrap();
    assert_eq!(entry.tags, ["topic:a"]);
    s.remove_tags("mem_1", &[" topic:a ".into()]).await.unwrap();
    let entry = s.recall_by_id("mem_1").await.unwrap().unwrap();
    assert!(entry.tags.is_empty(), "{:?}", entry.tags);
}

#[tokio::test]
async fn remove_tags_drops_a_tag_stored_with_a_space() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_1", "t", "c", &[])).await.unwrap();
    s.conn
        .execute_batch("INSERT INTO memory_tags VALUES ('mem_1', 'topic: a');")
        .await
        .unwrap();
    s.remove_tags("mem_1", &["topic:a".into()]).await.unwrap();
    let entry = s.recall_by_id("mem_1").await.unwrap().unwrap();
    assert!(entry.tags.is_empty(), "{:?}", entry.tags);
}

#[tokio::test]
async fn lookups_accept_a_spaced_tag() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_1", "t", "c", &["project:demo".into()]))
        .await
        .unwrap();
    assert_eq!(s.count_tagged("project: demo").await.unwrap(), 1);
    let expr = crate::tag_query::TagExpr::and_all(&["project: demo".into()]).unwrap();
    assert_eq!(s.find_by_tag_expr(&expr).await.unwrap().len(), 1);
}

#[tokio::test]
async fn filing_under_an_uncleaned_parent_keeps_its_tags() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_1", "t", "c", &[])).await.unwrap();
    s.conn
        .execute_batch("INSERT INTO memory_tags VALUES ('mem_1', 'project: demo');")
        .await
        .unwrap();
    s.store_with_parent(&test_row("mem_2", "t", "c", &[]), "mem_1", "child")
        .await
        .unwrap();
    let parent = s.recall_by_id("mem_1").await.unwrap().unwrap();
    assert_eq!(parent.tags, ["project: demo"]);
}

fn incoming_with_tags(tags: &[&str], updated_at: i64) -> MemoryEntry {
    MemoryEntry {
        id: "mem_1".to_string(),
        title: "t".to_string(),
        content: "c".to_string(),
        tags: tags.iter().map(|t| t.to_string()).collect(),
        created_at: updated_at,
        updated_at,
        token_count: None,
        layer: "workspace".to_string(),
        memory_type: "project".to_string(),
    }
}

#[tokio::test]
async fn removing_one_of_two_projects_trims_the_other() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_1", "t", "c", &[])).await.unwrap();
    s.conn
        .execute_batch(
            "INSERT INTO memory_tags VALUES ('mem_1', ' project:a'), ('mem_1', 'project:b');",
        )
        .await
        .unwrap();
    s.remove_tags("mem_1", &["project:b".into()]).await.unwrap();
    let entry = s.recall_by_id("mem_1").await.unwrap().unwrap();
    assert_eq!(entry.tags, ["project:a"]);
}

#[tokio::test]
async fn removing_a_tag_keeps_two_projects_as_stored() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_1", "t", "c", &[])).await.unwrap();
    s.conn
        .execute_batch(
            "INSERT INTO memory_tags VALUES ('mem_1', ' project:a'), ('mem_1', 'project:b'), ('mem_1', 'x');",
        )
        .await
        .unwrap();
    s.remove_tags("mem_1", &["x".into()]).await.unwrap();
    let entry = s.recall_by_id("mem_1").await.unwrap().unwrap();
    assert_eq!(entry.tags, [" project:a", "project:b"]);
}

/// Stores `id` with `tags` exactly as given, as an older version or a peer left them.
async fn store_raw(s: &SqliteStore, id: &str, tags: &[&str], updated_at: i64) {
    let mut m = incoming_with_tags(tags, updated_at);
    m.id = id.to_string();
    s.apply_incoming_memory(&m, None).await.unwrap();
}

async fn tags_of(s: &SqliteStore, id: &str) -> Vec<String> {
    s.recall_by_id(id).await.unwrap().unwrap().tags
}

#[tokio::test]
async fn trim_stored_tags_cleans_what_an_edit_would_accept() {
    let (s, _dir) = make_store().await;
    // (id, tags before, tags after)
    let cases: &[(&str, &[&str], &[&str])] = &[
        (
            "plain",
            &["project:x", "topic:a b"],
            &["project:x", "topic:a b"],
        ),
        (
            "space",
            &["project: x", " topic : a ", "\u{a0}foo"],
            &["foo", "project:x", "topic:a"],
        ),
        ("dupe", &["topic: a", "topic:a"], &["topic:a"]),
        (
            "two_projects",
            &[" project:a", "project:b"],
            &[" project:a", "project:b"],
        ),
        // `kind` only allows its registered values.
        ("refused_value", &["kind : foo"], &["kind : foo"]),
        (
            "forgotten",
            &["project: demo", "role:root"],
            &["project: demo", "role:root"],
        ),
        (
            "root",
            &["project:demo", "role:root"],
            &["project:demo", "role:root"],
        ),
        (
            "lone_root",
            &[" role:root", "project: solo"],
            &["project:solo", "role:root"],
        ),
    ];
    for (id, tags, _) in cases {
        store_raw(&s, id, tags, 10).await;
    }
    // The second round must find nothing left to change.
    for _ in 0..2 {
        s.trim_stored_tags().await.unwrap();
        for (id, before, after) in cases {
            assert_eq!(tags_of(&s, id).await, *after, "{id}");
            let at = s.recall_by_id(id).await.unwrap().unwrap().updated_at;
            assert_eq!(at, 10 + i64::from(before != after), "{id}");
        }
    }
    let root = s.find_root(Some("demo")).await.unwrap().unwrap();
    assert_eq!(root.id, "root");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn parallel_tag_edits_keep_each_other() {
    let (s, _dir) = make_store().await;
    let s = std::sync::Arc::new(s);
    for i in 0..50 {
        let id = format!("mem_{i}");
        s.store(&test_row(&id, "t", "c", &["old".into()]))
            .await
            .unwrap();
        let edits = ["a", "b", "old"].map(|tag| {
            let (s, id) = (s.clone(), id.clone());
            tokio::spawn(async move {
                let tags = [tag.to_string()];
                match tag {
                    "old" => s.remove_tags(&id, &tags).await,
                    _ => s.add_tags(&id, &tags).await,
                }
            })
        });
        for edit in edits {
            assert!(edit.await.unwrap().unwrap());
        }
        assert_eq!(tags_of(&s, &id).await, ["a", "b"]);
    }
}

#[tokio::test]
async fn a_refused_tag_edit_leaves_the_store_writable() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_1", "t", "c", &["project:a".into()]))
        .await
        .unwrap();
    assert!(s.add_tags("mem_1", &["project:b".into()]).await.is_err());
    s.add_tags("mem_1", &["x".into()]).await.unwrap();
    assert_eq!(tags_of(&s, "mem_1").await, ["project:a", "x"]);
}

#[tokio::test]
async fn a_newer_copy_with_only_a_space_removed_is_applied() {
    let (s, _dir) = make_store().await;
    let ts = chrono_now() - 1000;
    store_raw(&s, "mem_1", &["role:root", "project: demo"], ts).await;
    store_raw(&s, "mem_1", &["role:root", "project:demo"], ts + 1).await;
    assert!(s.find_root(Some("demo")).await.unwrap().is_some());
}

#[tokio::test]
async fn an_older_peers_quick_second_edit_is_applied() {
    let (s, _dir) = make_store().await;
    let ts = chrono_now() - 1000;
    let mut edit = incoming_with_tags(&["project: demo"], ts);
    s.apply_incoming_memory(&edit, None).await.unwrap();
    edit.updated_at = ts + 1;
    edit.content = "second".to_string();
    let outcome = s.apply_incoming_memory(&edit, None).await.unwrap();
    assert!(matches!(outcome, ApplyOutcome::Applied));
}

#[tokio::test]
async fn a_peer_memory_with_two_spaced_projects_still_arrives() {
    let (s, _dir) = make_store().await;
    store_raw(&s, "mem_1", &[" project:a", "project:b"], 10).await;
    assert_eq!(tags_of(&s, "mem_1").await, [" project:a", "project:b"]);
}

async fn store_with_forgotten_root() -> (SqliteStore, TempDir) {
    let (s, dir) = make_store().await;
    store_raw(&s, "mem_old", &["role:root", "project: demo"], 10).await;
    store_raw(&s, "mem_root", &["role:root", "project:demo"], 20).await;
    (s, dir)
}

#[tokio::test]
async fn a_forgotten_root_is_found_by_its_tag() {
    let (s, _dir) = store_with_forgotten_root().await;
    let expr = crate::tag_query::TagExpr::and_all(&["project: demo".into()]).unwrap();
    assert_eq!(s.find_by_tag_expr(&expr).await.unwrap().len(), 2);
}

#[tokio::test]
async fn a_forgotten_root_stays_editable_and_forgotten() {
    let (s, _dir) = store_with_forgotten_root().await;
    let c = s
        .write_conflict("mem_old", "remote", "local", 1, 1, None)
        .await
        .unwrap();
    assert!(s.resolve_conflict(&c.id, "keep_local").await.unwrap());
    s.add_tags("mem_old", &["Topic: A".into()]).await.unwrap();
    s.add_tags("mem_old", &["x".into()]).await.unwrap();
    s.remove_tags("mem_old", &["x".into()]).await.unwrap();
    let m = s.recall_by_id("mem_old").await.unwrap().unwrap();
    assert_eq!(m.content, "local");
    assert_eq!(m.tags, ["project: demo", "role:root", "topic:a"]);
    // Asking for the project's real tag is a new claim.
    let claim = ["role:root".to_string(), "project:demo".to_string()];
    let err = s.update("mem_old", "t", "c", &claim).await.unwrap_err();
    assert!(err.to_string().contains("already has a root"), "{err}");
}

#[tokio::test]
async fn trim_stored_tags_ignores_a_rule_that_was_broken_before() {
    let (s, _dir) = make_store().await;
    s.store(&test_row("mem_1", "t", "c", &[])).await.unwrap();
    // `kind:foo` predates the namespace's fixed values.
    s.conn
        .execute_batch(
            "INSERT INTO memory_tags VALUES ('mem_1', 'kind:foo'), ('mem_1', 'project: demo');",
        )
        .await
        .unwrap();
    s.trim_stored_tags().await.unwrap();
    assert_eq!(tags_of(&s, "mem_1").await, ["kind:foo", "project:demo"]);
}

#[tokio::test]
async fn every_row_write_stores_workspace_for_space() {
    let (s, _dir) = make_store().await;
    let row = |id: &'static str| NewMemoryRow {
        layer: "space",
        ..test_row(id, id, "c", &[])
    };
    s.store(&row("mem_00000000000000000000000000000001"))
        .await
        .unwrap();
    s.store_with_parent(
        &row("mem_00000000000000000000000000000002"),
        "mem_00000000000000000000000000000001",
        "the second",
    )
    .await
    .unwrap();
    s.restore(&row("mem_00000000000000000000000000000003"), None)
        .await
        .unwrap();
    for m in s.list_memories(10, 0).await.unwrap() {
        assert_eq!(m.layer, "workspace", "{}", m.id);
    }
}

async fn put_tagged(s: &SqliteStore, id: &str, layer: &str, tags: &[&str]) {
    let tags: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
    let row = NewMemoryRow {
        layer,
        ..test_row(id, id, "c", &tags)
    };
    s.store(&row).await.unwrap();
}

async fn stored_tags(s: &SqliteStore, id: &str) -> Vec<String> {
    s.recall_by_id(id).await.unwrap().unwrap().tags
}

#[tokio::test]
async fn untagged_space_memories_count_as_default() {
    let (s, _dir) = make_store().await;
    put_tagged(&s, "mem_1", "space", &["project:legacy"]).await;
    put_tagged(&s, "mem_2", "personal", &["project:mine"]).await;
    let space = async |p| s.project_space(p, None).await.unwrap();
    assert_eq!(space("legacy").await.as_deref(), Some("default"));
    assert_eq!(space("nothing").await, None);
    assert_eq!(space("mine").await, None, "personal memories have no space");
    let others = s.project_space("legacy", Some("mem_1")).await.unwrap();
    assert_eq!(others, None);
}

#[tokio::test]
async fn a_split_project_is_in_the_space_with_most_memories() {
    let (s, _dir) = make_store().await;
    for (id, space) in [
        ("mem_1", "a"),
        ("mem_2", "b"),
        ("mem_3", "b"),
        ("mem_4", "a"),
    ] {
        let tags = ["project:p".to_string(), format!("space:{space}")];
        s.restore(&test_row(id, id, "c", &tags), None)
            .await
            .unwrap();
    }
    let space = s.project_space("p", None).await.unwrap();
    assert_eq!(space.as_deref(), Some("a"), "a tie goes to the first name");
    let space = s.project_space("p", Some("mem_1")).await.unwrap();
    assert_eq!(space.as_deref(), Some("b"));
}

#[tokio::test]
async fn a_new_memory_joins_its_projects_existing_space() {
    let (s, _dir) = make_store().await;
    put_tagged(&s, "mem_1", "space", &["project:mynd", "space:oxhive"]).await;
    put_tagged(&s, "mem_2", "space", &["project:mynd", "space:work"]).await;
    assert_eq!(
        stored_tags(&s, "mem_2").await,
        ["project:mynd", "space:oxhive"]
    );

    let parent = "mem_00000000000000000000000000000001";
    put_tagged(&s, parent, "space", &["project:mynd"]).await;
    let tags = ["project:mynd".to_string()];
    s.store_with_parent(&test_row("mem_3", "c", "c", &tags), parent, "a child")
        .await
        .unwrap();
    assert_eq!(
        stored_tags(&s, "mem_3").await,
        ["project:mynd", "space:oxhive"]
    );
}

#[tokio::test]
async fn a_memory_joining_a_default_project_carries_no_other_space() {
    let (s, _dir) = make_store().await;
    put_tagged(&s, "mem_1", "space", &["project:legacy"]).await;
    put_tagged(&s, "mem_2", "space", &["project:legacy", "space:work"]).await;
    let space = s.project_space("legacy", Some("mem_1")).await.unwrap();
    assert_eq!(space.as_deref(), Some("default"));
}

#[tokio::test]
async fn update_without_space_tag_keeps_the_space() {
    let (s, _dir) = make_store().await;
    put_tagged(&s, "mem_1", "space", &["project:mynd", "space:oxhive"]).await;
    let tags = ["project:mynd".to_string(), "topic:x".to_string()];
    s.update("mem_1", "t", "c", &tags).await.unwrap();
    let want = ["project:mynd", "space:oxhive", "topic:x"];
    assert_eq!(stored_tags(&s, "mem_1").await, want);

    s.remove_tags("mem_1", &["space:oxhive".into(), "topic:x".into()])
        .await
        .unwrap();
    assert_eq!(
        stored_tags(&s, "mem_1").await,
        ["project:mynd", "space:oxhive"]
    );
}

#[tokio::test]
async fn changing_project_follows_the_new_projects_space() {
    let (s, _dir) = make_store().await;
    put_tagged(&s, "mem_w", "space", &["project:wardn", "space:work"]).await;
    put_tagged(&s, "mem_a", "space", &["project:mynd", "space:oxhive"]).await;
    s.update("mem_a", "t", "c", &["project:wardn".into()])
        .await
        .unwrap();
    assert_eq!(
        stored_tags(&s, "mem_a").await,
        ["project:wardn", "space:work"]
    );
}

#[tokio::test]
async fn personal_memories_never_carry_a_space() {
    let (s, _dir) = make_store().await;
    put_tagged(&s, "mem_1", "personal", &["space:oxhive", "x"]).await;
    assert_eq!(stored_tags(&s, "mem_1").await, ["x"]);
    s.add_tags("mem_1", &["space:oxhive".into()]).await.unwrap();
    assert_eq!(stored_tags(&s, "mem_1").await, ["x"]);
}

#[tokio::test]
async fn two_space_tags_are_rejected() {
    let (s, _dir) = make_store().await;
    let tags = ["space:a".to_string(), "space:b".to_string()];
    let err = s.check_tags(&tags).await.unwrap_err();
    assert!(err.to_string().contains("at most one space:*"), "{err}");
}

#[tokio::test]
async fn trimming_tags_at_start_moves_nothing() {
    let (s, _dir) = make_store().await;
    put_tagged(&s, "mem_a", "space", &["project:mynd", "space:oxhive"]).await;
    let tags = [
        "project:mynd".into(),
        "space:work".into(),
        "topic: x".into(),
    ];
    s.restore(&test_row("mem_b", "b", "c", &tags), None)
        .await
        .unwrap();
    s.trim_stored_tags().await.unwrap();
    let want = ["project:mynd", "space:work", "topic:x"];
    assert_eq!(stored_tags(&s, "mem_b").await, want);
}

#[tokio::test]
async fn hive_apply_keeps_an_incoming_space_tag() {
    let (s, _dir) = make_store().await;
    put_tagged(&s, "mem_a", "space", &["project:mynd", "space:oxhive"]).await;
    let tags = ["project:mynd".to_string(), "space:work".to_string()];
    s.store_with_timestamp(&test_row("mem_b", "b", "c", &tags), 1_700_000_000)
        .await
        .unwrap();
    assert_eq!(stored_tags(&s, "mem_b").await, tags);
}

#[tokio::test]
async fn retag_moves_every_memory_of_the_project_at_once() {
    let (s, _dir) = make_store().await;
    for id in ["mem_1", "mem_2", "mem_3"] {
        put_tagged(&s, id, "space", &["project:mynd"]).await;
    }
    put_tagged(&s, "mem_w", "space", &["project:wardn"]).await;
    put_tagged(&s, "mem_p", "personal", &["project:mynd"]).await;
    let before = s.recall_by_id("mem_1").await.unwrap().unwrap();

    let moved = s.retag_project_space("mynd", "oxhive").await.unwrap();
    assert_eq!(moved, ["mem_1", "mem_2", "mem_3"]);
    for id in &moved {
        assert_eq!(stored_tags(&s, id).await, ["project:mynd", "space:oxhive"]);
    }
    assert_eq!(stored_tags(&s, "mem_w").await, ["project:wardn"]);
    assert_eq!(stored_tags(&s, "mem_p").await, ["project:mynd"]);
    let after = s.recall_by_id("mem_1").await.unwrap().unwrap();
    assert!(after.updated_at > before.updated_at, "peers must take it");
    let hash = compute_hive_content_hash("mem_1", "c", &after.tags, "workspace", "project");
    let mut rows = s
        .conn
        .query(
            "SELECT hive_content_hash FROM memories WHERE id = 'mem_1'",
            (),
        )
        .await
        .unwrap();
    let stored: String = rows.next().await.unwrap().unwrap().get(0).unwrap();
    assert_eq!(stored, hash);

    let again = s.retag_project_space("mynd", "oxhive").await.unwrap();
    assert!(again.is_empty());
    let back = s.retag_project_space("mynd", "default").await.unwrap();
    assert_eq!(back.len(), 3);
    assert_eq!(stored_tags(&s, "mem_1").await, ["project:mynd"]);
}

// More than one batch, so none is left behind and each keeps its own content and tags.
#[tokio::test]
async fn retag_moves_a_project_larger_than_a_batch() {
    let (s, _dir) = make_store().await;
    for i in 0..101 {
        let topic = format!("topic:t{i}");
        put_tagged(&s, &format!("mem_{i}"), "space", &["project:big", &topic]).await;
    }
    let moved = s.retag_project_space("big", "work").await.unwrap();
    assert_eq!(moved.len(), 101);
    for i in [0, 100] {
        let m = s.recall_by_id(&format!("mem_{i}")).await.unwrap().unwrap();
        let topic = format!("topic:t{i}");
        assert_eq!(m.tags, ["project:big", "space:work", topic.as_str()]);
    }
    let journal = s.take_journal().await.unwrap();
    assert_eq!(journal.len(), 101);
    let again = s.retag_project_space("big", "work").await.unwrap();
    assert!(again.is_empty());
}

#[tokio::test]
async fn rename_onto_an_existing_space_is_refused() {
    let (s, _dir) = make_store().await;
    put_tagged(&s, "mem_1", "space", &["project:a", "space:work"]).await;
    put_tagged(&s, "mem_2", "space", &["project:b", "space:oxhive"]).await;
    let err = s.rename_space("oxhive", "work").await.unwrap_err();
    assert!(err.is::<SpaceExists>());
    assert_eq!(
        stored_tags(&s, "mem_2").await,
        ["project:b", "space:oxhive"]
    );
    assert_eq!(s.rename_space("oxhive", "ox").await.unwrap(), ["mem_2"]);
    assert_eq!(stored_tags(&s, "mem_2").await, ["project:b", "space:ox"]);
}

#[tokio::test]
async fn renaming_default_moves_untagged_memories() {
    let (s, _dir) = make_store().await;
    put_tagged(&s, "mem_1", "space", &["project:legacy"]).await;
    put_tagged(&s, "mem_p", "personal", &[]).await;
    assert_eq!(s.rename_space("default", "home").await.unwrap(), ["mem_1"]);
    let space = s.project_space("legacy", None).await.unwrap();
    assert_eq!(space.as_deref(), Some("home"));
    assert!(stored_tags(&s, "mem_p").await.is_empty());
}

#[tokio::test]
async fn list_spaces_groups_projects() {
    let (s, _dir) = make_store().await;
    put_tagged(&s, "mem_1", "space", &["project:mynd", "space:oxhive"]).await;
    put_tagged(&s, "mem_2", "space", &["project:mynd"]).await;
    put_tagged(&s, "mem_3", "space", &["project:legacy"]).await;
    put_tagged(&s, "mem_4", "space", &["space:oxhive"]).await;
    put_tagged(&s, "mem_p", "personal", &["project:mine"]).await;
    let space = |name: &str, project: &str, memory_count| SpaceSummary {
        name: name.into(),
        projects: vec![project.into()],
        memory_count,
    };
    let want = [space("default", "legacy", 1), space("oxhive", "mynd", 3)];
    assert_eq!(s.list_spaces().await.unwrap(), want);
}

/// Runs `write` while a move of `project:mynd` from `old` to `new` is under way.
async fn write_during_a_move<F>(s: &std::sync::Arc<SqliteStore>, write: F)
where
    F: Future<Output = ()> + Send + 'static,
{
    let moving = s.write().await;
    let write = tokio::spawn(write);
    // Long enough for the write to get as far as it can.
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    s.conn
        .execute(
            "UPDATE memory_tags SET tag = 'space:new' WHERE tag = 'space:old'",
            (),
        )
        .await
        .unwrap();
    drop(moving);
    write.await.unwrap();
}

#[tokio::test]
async fn a_write_during_a_move_lands_in_the_new_space() {
    const PARENT: &str = "mem_00000000000000000000000000000001";
    let mynd = || ["project:mynd".to_string()];
    for case in ["store", "store_with_parent", "update"] {
        let (s, _dir) = make_store().await;
        let s = std::sync::Arc::new(s);
        put_tagged(&s, PARENT, "space", &["project:mynd", "space:old"]).await;
        put_tagged(&s, "mem_u", "space", &["project:other"]).await;
        let w = s.clone();
        write_during_a_move(&s, async move {
            let row = test_row("mem_w", "w", "c", &[]);
            let row = NewMemoryRow {
                tags: &mynd(),
                ..row
            };
            match case {
                "store" => w.store(&row).await.unwrap(),
                "update" => assert!(w.update("mem_u", "u", "c", &mynd()).await.unwrap()),
                _ => {
                    w.store_with_parent(&row, PARENT, "a child").await.unwrap();
                }
            }
        })
        .await;
        let id = if case == "update" { "mem_u" } else { "mem_w" };
        let want = ["project:mynd", "space:new"];
        assert_eq!(stored_tags(&s, id).await, want, "{case}");
    }
}

#[tokio::test]
async fn removing_a_tag_from_a_stray_memory_ignores_a_rule_that_was_broken_before() {
    let (s, _dir) = make_store().await;
    put_tagged(&s, "mem_1", "space", &["project:mynd", "space:oxhive"]).await;
    let tags = ["project:mynd".to_string(), "x".into()];
    s.restore(&test_row("mem_2", "b", "c", &tags), None)
        .await
        .unwrap();
    s.conn
        .execute(
            "INSERT INTO memory_tags (memory_id, tag) VALUES ('mem_2', 'kind:foo')",
            (),
        )
        .await
        .unwrap();
    s.remove_tags("mem_2", &["x".into()]).await.unwrap();
    assert_eq!(
        stored_tags(&s, "mem_2").await,
        ["kind:foo", "project:mynd", "space:oxhive"]
    );
}
