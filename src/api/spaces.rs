use super::*;
use crate::config::{
    ConfigLocked, global_config_path, load_space_overrides, read_global_config_text,
    rename_space_lines, set_project_space, write_private_file,
};
use crate::store::{SpaceExists, SpaceSummary};

fn unprocessable(msg: impl ToString) -> ApiError {
    ApiError(StatusCode::UNPROCESSABLE_ENTITY, msg.to_string())
}

/// `raw` as a space name; 422 when it can't be one.
pub(super) fn space_name(raw: &str) -> Result<String, ApiError> {
    crate::space::normalize(raw).map_err(unprocessable)
}

fn refused(e: anyhow::Error) -> ApiError {
    let status = if e.is::<ConfigLocked>() {
        StatusCode::FORBIDDEN
    } else if e.is::<SpaceExists>() {
        StatusCode::CONFLICT
    } else {
        StatusCode::INTERNAL_SERVER_ERROR
    };
    ApiError(status, format!("{e:#}"))
}

/// Spaces with memories, and those config.toml names for a project without any.
pub(super) async fn list_spaces(State(store): State<Store>) -> Result<Json<Value>, ApiError> {
    let mut spaces = store.list_spaces().await?;
    for (project, name) in load_space_overrides(&global_config_path())? {
        if spaces.iter().any(|s| s.projects.contains(&project)) {
            continue;
        }
        match spaces.iter_mut().find(|s| s.name == name) {
            Some(space) => space.projects.push(project),
            None => spaces.push(SpaceSummary {
                name,
                projects: vec![project],
                memory_count: 0,
            }),
        }
    }
    spaces.sort_by(|a, b| a.name.cmp(&b.name));
    let spaces: Vec<Value> = spaces
        .iter()
        .map(|s| {
            json!({
                "name": s.name,
                "projects": s.projects,
                "memory_count": s.memory_count,
                "connected": false,
            })
        })
        .collect();
    Ok(Json(json!({ "spaces": spaces })))
}

#[derive(Deserialize)]
pub(super) struct MoveBody {
    project: String,
    space: String,
}

pub(super) async fn move_project(
    State(store): State<Store>,
    Extension(events): Extension<Events>,
    Extension(hive): Extension<HivePushConfig>,
    Json(b): Json<MoveBody>,
) -> Result<Json<Value>, ApiError> {
    let space = space_name(&b.space)?;
    let project = b.project.trim().to_lowercase();
    if project.is_empty() {
        return Err(unprocessable("project must not be empty"));
    }
    to_the_end(async move {
        let path = global_config_path();
        let text = read_global_config_text(&path)?;
        let config = set_project_space(&text, &project, &space).map_err(refused)?;
        let change = store.retag_project_space(&project, &space);
        let moved = config_first(&path, &text, &config, change).await?;
        mark_applied(&store, [(project, space)].into(), None).await;
        announce(&events, &hive, &store, &moved);
        Ok(Json(json!({ "moved": moved.len() })))
    })
    .await
}

#[derive(Deserialize)]
pub(super) struct RenameBody {
    from: String,
    to: String,
}

pub(super) async fn rename_space(
    State(store): State<Store>,
    Extension(events): Extension<Events>,
    Extension(hive): Extension<HivePushConfig>,
    Json(b): Json<RenameBody>,
) -> Result<Json<Value>, ApiError> {
    let (from, to) = (space_name(&b.from)?, space_name(&b.to)?);
    to_the_end(async move {
        let path = global_config_path();
        let text = read_global_config_text(&path)?;
        let config = rename_space_lines(&text, &from, &to).map_err(refused)?;
        let mut lines = load_space_overrides(&path)?;
        if lines.values().any(|s| *s == to) {
            return Err(refused(SpaceExists.into()));
        }
        let renamed = config_first(&path, &text, &config, store.rename_space(&from, &to)).await?;
        lines.retain(|_, space| *space == from);
        lines.values_mut().for_each(|space| space.clone_from(&to));
        mark_applied(&store, lines, Some(&from)).await;
        announce(&events, &hive, &store, &renamed);
        Ok(Json(json!({ "renamed": renamed.len() })))
    })
    .await
}

/// Runs `work` as its own task. A client that goes away drops its handler, and
/// that must not happen between writing the config and changing the tags.
async fn to_the_end<T: Send + 'static>(
    work: impl Future<Output = Result<T, ApiError>> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::spawn(work).await.map_err(|e| refused(e.into()))?
}

/// Writes the config, then runs `change` on the database, so that a config that
/// can't be written changes nothing. Puts the config back when `change` fails.
async fn config_first<T>(
    path: &std::path::Path,
    before: &str,
    after: &str,
    change: impl Future<Output = anyhow::Result<T>>,
) -> Result<T, ApiError> {
    if after != before {
        write_private_file(path, after)?;
    }
    let out = change.await;
    // Unless another save landed meanwhile, which must not be lost.
    if out.is_err()
        && after != before
        && read_global_config_text(path).is_ok_and(|now| now == after)
        && let Err(e) = write_private_file(path, before)
    {
        tracing::warn!("could not put config.toml back: {e:#}");
    }
    out.map_err(refused)
}

/// The change is made by now, so failing to note it is no error.
async fn mark_applied(
    store: &Store,
    lines: std::collections::BTreeMap<String, String>,
    renamed: Option<&str>,
) {
    let path = crate::db::spaces_applied_path();
    if let Err(e) = crate::space::mark_applied(store, &path, lines, renamed).await {
        tracing::warn!("could not note the applied [spaces] lines: {e:#}");
    }
}

fn announce(events: &Events, hive: &HivePushConfig, store: &Store, ids: &[String]) {
    let _ = events.send(json!({ "type": "changed" }));
    let Some(identity) = hive.identity.clone().filter(|_| hive.enabled) else {
        return;
    };
    let (store, ids) = (store.clone(), ids.to_vec());
    // One after another: a project can have more memories than there are sockets.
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
