//! Spaces group a user's projects. A project's memories say which one with a
//! `space:<name>` tag; memories without one are in the default space.

use crate::store::{MAX_TAG_LEN, SqliteStore, normalize_tag};
use anyhow::{Result, bail};
use std::collections::BTreeMap;
use std::path::Path;

pub const DEFAULT_SPACE: &str = "default";
/// Every space, where a space name is asked for. Never a space itself.
pub const ALL_SPACES: &str = "all";

const PREFIX: &str = "space:";

/// A space name as it is stored: lowercase, whitespace as `-`, like a
/// project name taken from its folder.
pub fn normalize(raw: &str) -> Result<String> {
    let name = raw
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-");
    if name.is_empty() {
        bail!("a space needs a name");
    }
    if name == ALL_SPACES {
        bail!("\"{ALL_SPACES}\" is reserved and can't name a space");
    }
    // Else its tag is too long to store: no later write of the project would pass.
    if PREFIX.len() + name.len() > MAX_TAG_LEN {
        bail!(
            "a space name is too long: max {} chars",
            MAX_TAG_LEN - PREFIX.len()
        );
    }
    Ok(name)
}

fn is_space_tag(tag: &str) -> bool {
    normalize_tag(tag).starts_with(PREFIX)
}

/// The value of the `space:` tag, if there is one.
pub fn space_tag(tags: &[String]) -> Option<&str> {
    tags.iter().find_map(|t| t.strip_prefix(PREFIX))
}

/// Makes `space` the only space `tags` names. The default space has no tag.
pub fn set_space_tag(tags: &mut Vec<String>, space: Option<&str>) {
    tags.retain(|t| !is_space_tag(t));
    if let Some(s) = space.filter(|s| *s != DEFAULT_SPACE) {
        tags.push(format!("{PREFIX}{s}"));
    }
}

/// How many `space:` tags there are.
pub(crate) fn count_space_tags(tags: &[String]) -> usize {
    tags.iter().filter(|t| is_space_tag(t)).count()
}

/// The space a project folder's parent names. None directly in `home` or at
/// the filesystem root, and for a parent whose name can't be a space.
pub fn parent_folder_space(project_dir: &Path, home: &Path) -> Option<String> {
    let parent = project_dir.parent().filter(|p| *p != home)?;
    normalize(&parent.file_name()?.to_string_lossy()).ok()
}

/// The space `project` is in: its config line, else where its memories are,
/// else its parent folder, else `fallback`, else the default space.
pub async fn resolve(
    store: &SqliteStore,
    project: &str,
    overrides: &BTreeMap<String, String>,
    project_dir: Option<&Path>,
    home: &Path,
    fallback: Option<&str>,
) -> Result<String> {
    let project = project.trim().to_lowercase();
    if let Some(space) = overrides.get(&project) {
        return Ok(space.clone());
    }
    if let Some(space) = store.project_space(&project, None).await? {
        return Ok(space);
    }
    // Project folders are canonical; HOME may be a symlink.
    let home = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    Ok(project_dir
        .and_then(|dir| parent_folder_space(dir, &home))
        .or_else(|| fallback.map(str::to_string))
        .unwrap_or_else(|| DEFAULT_SPACE.to_string()))
}

/// Moves each project named in `[spaces]` to the space its line says. Returns
/// (project, space, memories moved) for the lines that moved something.
pub async fn reconcile(
    store: &SqliteStore,
    overrides: &BTreeMap<String, String>,
) -> Result<Vec<(String, String, usize)>> {
    let mut out = Vec::new();
    for (project, space) in overrides {
        // This runs at every start, and on a synced store a transaction costs several round trips.
        if !store.is_outside_space(project, space).await? {
            continue;
        }
        let moved = store.retag_project_space(project, space).await?.len();
        if moved > 0 {
            out.push((project.clone(), space.clone(), moved));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::NewMemoryRow;
    use crate::{config::SyncSettings, db};
    use std::time::Duration;
    use tempfile::TempDir;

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

    async fn put(s: &SqliteStore, id: &str, tags: &[&str]) {
        let tags: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
        s.store(&NewMemoryRow {
            id,
            title: id,
            content: "c",
            tags: &tags,
            token_count: None,
            layer: "space",
            memory_type: "project",
        })
        .await
        .unwrap();
    }

    #[test]
    fn normalize_follows_project_name_rules() {
        assert_eq!(normalize("My Projects").unwrap(), "my-projects");
        assert!(normalize("All").is_err());
        assert!(normalize("  ").is_err());
        assert!(normalize(&"x".repeat(122)).is_ok());
        assert!(normalize(&"x".repeat(123)).is_err());
    }

    #[test]
    fn parent_folder_names_the_space() {
        let home = Path::new("/home/u");
        let space = |dir: &str| parent_folder_space(Path::new(dir), home);
        assert_eq!(
            space("/home/u/projects/oxhive/mynd").as_deref(),
            Some("oxhive")
        );
        assert_eq!(
            space("/home/u/My Projects/mynd").as_deref(),
            Some("my-projects")
        );
        assert_eq!(space("/home/u/mynd"), None);
        assert_eq!(space("/home/u/x/all/mynd"), None);
        assert_eq!(space("/mynd"), None);
    }

    #[test]
    fn set_space_tag_replaces_every_space_tag() {
        let mut tags = vec!["space:a".to_string(), "x".into(), "Space: b".into()];
        set_space_tag(&mut tags, Some("c"));
        assert_eq!(tags, ["x", "space:c"]);
        assert_eq!(space_tag(&tags), Some("c"));
        set_space_tag(&mut tags, Some(DEFAULT_SPACE));
        assert_eq!(tags, ["x"], "the default space is the absence of a tag");
        assert_eq!(space_tag(&tags), None);
        tags.push("space:a".into());
        set_space_tag(&mut tags, None);
        assert_eq!(tags, ["x"]);
    }

    #[tokio::test]
    async fn resolve_applies_the_rules_in_order() {
        let (s, _dir) = make_store().await;
        put(&s, "mem_1", &["project:old", "space:work"]).await;
        let home = Path::new("/home/u");
        let over = BTreeMap::from([("mynd".to_string(), "oxhive".to_string())]);
        let none = BTreeMap::new();
        for (project, overrides, dir, fallback, want) in [
            ("mynd", &over, Some("/home/u/a/b/mynd"), Some("x"), "oxhive"),
            ("Mynd", &over, None, None, "oxhive"),
            ("old", &none, Some("/home/u/p/other/old"), Some("x"), "work"),
            (
                "new",
                &none,
                Some("/home/u/p/oxhive/new"),
                Some("x"),
                "oxhive",
            ),
            ("new", &none, None, Some("x"), "x"),
            ("new", &none, None, None, "default"),
        ] {
            let got = resolve(&s, project, overrides, dir.map(Path::new), home, fallback)
                .await
                .unwrap();
            assert_eq!(got, want, "{project} {dir:?}");
        }
    }

    #[tokio::test]
    async fn reconcile_moves_a_stray_memory_and_is_idempotent() {
        let (s, _dir) = make_store().await;
        put(&s, "mem_1", &["project:mynd", "space:oxhive"]).await;
        put(&s, "mem_2", &["project:mynd"]).await;
        let tags = ["project:mynd".to_string()];
        let stray = NewMemoryRow {
            id: "mem_3",
            title: "stray",
            content: "c",
            tags: &tags,
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        };
        s.restore(&stray, None).await.unwrap();
        let over = BTreeMap::from([
            ("mynd".to_string(), "oxhive".to_string()),
            ("absent".to_string(), "work".to_string()),
        ]);
        let moved = reconcile(&s, &over).await.unwrap();
        assert_eq!(moved, [("mynd".to_string(), "oxhive".to_string(), 1)]);
        let _busy = s.write().await;
        let again = tokio::time::timeout(Duration::from_secs(5), reconcile(&s, &over));
        let again = again.await.expect("nothing to move must not wait to write");
        assert!(again.unwrap().is_empty());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_symlinked_home_is_not_a_space() {
        let (s, dir) = make_store().await;
        let real = dir.path().canonicalize().unwrap().join("real");
        std::fs::create_dir_all(real.join("mynd")).unwrap();
        let home = dir.path().join("home");
        std::os::unix::fs::symlink(&real, &home).unwrap();
        // Project folders are canonical, HOME need not be.
        let project = real.join("mynd");
        let none = BTreeMap::new();
        let got = resolve(&s, "mynd", &none, Some(&project), &home, None)
            .await
            .unwrap();
        assert_eq!(got, "default");
    }
}
