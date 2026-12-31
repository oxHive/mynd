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
    let path = global_config_path();
    // Before the move, so that a locked config refuses all of it.
    set_project_space(&read_global_config_text(&path)?, &project, &space).map_err(refused)?;
    let moved = store.retag_project_space(&project, &space).await?;
    // Read again: another save may have landed during the move.
    let text = read_global_config_text(&path)?;
    let config = set_project_space(&text, &project, &space).map_err(refused)?;
    write_private_file(&path, &config)?;
    announce(&events, &hive, &store, &moved);
    Ok(Json(json!({ "moved": moved.len() })))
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
    let path = global_config_path();
    rename_space_lines(&read_global_config_text(&path)?, &from, &to).map_err(refused)?;
    if load_space_overrides(&path)?.values().any(|s| *s == to) {
        return Err(refused(SpaceExists.into()));
    }
    let renamed = store.rename_space(&from, &to).await.map_err(refused)?;
    // Read again: another save may have landed during the rename.
    let text = read_global_config_text(&path)?;
    let config = rename_space_lines(&text, &from, &to).map_err(refused)?;
    if config != text {
        write_private_file(&path, &config)?;
    }
    announce(&events, &hive, &store, &renamed);
    Ok(Json(json!({ "renamed": renamed.len() })))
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
