use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const DEFAULT_MAX_TOKENS: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecallSource {
    Project,
    Local,
    /// From the global config's `[defaults] recalls`.
    Global,
}

#[derive(Debug, Clone)]
pub struct Recall {
    pub query: String,
    pub source: RecallSource,
}

#[derive(Debug, Clone)]
pub struct MyndConfig {
    pub project_name: String,
    pub description: Option<String>,
    /// The `.mynd.toml` / `.hivemind.toml` that was read, if any.
    pub config_file: Option<PathBuf>,
    /// The project's folder; `None` when there is no project.
    pub project_dir: Option<PathBuf>,
    /// `[spaces]` in the global config: project name to space name.
    pub space_overrides: BTreeMap<String, String>,
    pub max_tokens: usize,
    pub recalls: Vec<Recall>,
    pub file_open_rule_count: usize,
    pub mention_trigger_count: usize,
}

#[derive(Debug, Default, Deserialize)]
struct RawProject {
    #[serde(default)]
    project: RawProjectMeta,
    #[serde(default)]
    hooks: RawHooks,
}

#[derive(Debug, Default, Deserialize)]
struct RawProjectMeta {
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
}

#[derive(Debug, Default, Deserialize)]
struct RawHooks {
    #[serde(default)]
    on_session_start: RawSessionStart,
    #[serde(default)]
    on_file_open: RawFileOpen,
    #[serde(default)]
    on_mention: RawMention,
}

#[derive(Debug, Default, Deserialize)]
struct RawSessionStart {
    max_tokens: Option<usize>,
    #[serde(default)]
    recalls: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawFileOpen {
    #[serde(default)]
    rules: Vec<toml::Value>,
}

#[derive(Debug, Default, Deserialize)]
struct RawMention {
    #[serde(default)]
    triggers: Vec<toml::Value>,
}

#[derive(Debug, Default, Deserialize)]
struct RawLocal {
    #[serde(default)]
    hooks: RawLocalHooks,
}

#[derive(Debug, Default, Deserialize)]
struct RawLocalHooks {
    #[serde(default)]
    on_session_start: RawLocalSessionStart,
}

#[derive(Debug, Default, Deserialize)]
struct RawLocalSessionStart {
    max_tokens: Option<usize>,
    #[serde(default)]
    recalls: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawServer {
    host: Option<String>,
    port: Option<u16>,
}

#[derive(Debug, Default, Deserialize)]
struct RawDashboard {
    port: Option<u16>,
    api_url: Option<String>,
    /// The origin the browser sends when loading the dashboard.
    /// Set this when the dashboard is accessed via a hostname other than
    /// 127.0.0.1 / localhost (e.g. `http://pi.local:3459`).
    cors_origin: Option<String>,
    /// `false` makes every config.toml-backed field read-only in the
    /// dashboard and rejects `POST /api/v1/settings/config`. Never writable
    /// from the dashboard itself. Default `true`.
    allow_config_edit: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
struct RawSync {
    enabled: Option<bool>,
    remote_url: Option<String>,
    api_key: Option<String>,
    interval_seconds: Option<u64>,
    sync_on_store: Option<bool>,
    sync_on_startup: Option<bool>,
    /// `[org_sync]` only; ignored under `[sync]`.
    wardn_url: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawUpdate {
    enabled: Option<bool>,
    check_interval_seconds: Option<u64>,
    allow_apply_from_api: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
struct RawAgent {
    command: Option<String>,
    args: Option<Vec<String>>,
    kind: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawTags {
    guard_predefined_namespaces: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
struct RawHive {
    enabled: Option<bool>,
    sync_interval_seconds: Option<u64>,
    ping_interval_seconds: Option<u64>,
}

#[derive(Debug, Default, Deserialize)]
struct RawMatrix {
    homeserver_url: Option<String>,
    user_id: Option<String>,
    #[serde(default)]
    allowed_users: Vec<String>,
    #[serde(default)]
    rooms: Vec<RawMatrixRoom>,
    session_ttl_seconds: Option<u64>,
}

#[derive(Debug, Default, Deserialize)]
struct RawMatrixRoom {
    room_id: Option<String>,
    alias: Option<String>,
    #[serde(default)]
    base_tags: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawDiscord {
    application_id: Option<String>,
    #[serde(default)]
    allowed_users: Vec<String>,
    permission_gate: Option<String>,
    #[serde(default)]
    channels: Vec<RawDiscordChannel>,
    session_ttl_seconds: Option<u64>,
}

#[derive(Debug, Default, Deserialize)]
struct RawDiscordChannel {
    channel_id: Option<String>,
    alias: Option<String>,
    #[serde(default)]
    base_tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncSettings {
    pub enabled: bool,
    pub remote_url: String,
    pub api_key: String,
    pub interval_seconds: u64,
    pub sync_on_store: bool,
    pub sync_on_startup: bool,
    /// The team's Wardn server (`[org_sync] wardn_url`); `None` under `[sync]`.
    pub wardn_url: Option<String>,
}

impl Default for SyncSettings {
    fn default() -> Self {
        SyncSettings {
            enabled: false,
            remote_url: String::new(),
            api_key: String::new(),
            interval_seconds: 300,
            sync_on_store: true,
            sync_on_startup: true,
            wardn_url: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateSettings {
    pub enabled: bool,
    pub check_interval_seconds: u64,
    /// Whether the dashboard (`POST /api/v1/update/apply`) may trigger a
    /// self-update and restart. `mynd upgrade` on the CLI is always
    /// available. Either way, only install-script installs can self-update.
    pub allow_apply_from_api: bool,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        UpdateSettings {
            enabled: true,
            check_interval_seconds: 600,
            allow_apply_from_api: true,
        }
    }
}

/// NOTE (Plan 2, Task 7): these two interval fields are resolved from TOML
/// only, at config-load time, before the DB is opened — there is no
/// `SqliteStore` handle available yet here. But `SqliteStore::hive_settings_override`
/// / `set_hive_settings_override` let a device persist a runtime override to
/// `_meta`, and `SqliteStore::hive_manifest` hashes whichever value is
/// currently in effect (override if present, else these TOML defaults) for
/// sync comparison. Whatever loop actually *uses* these intervals (sync loop:
/// Task 10, ping loop: Task 12) MUST check `hive_settings_override()` first
/// and fall back to `settings.hive.sync_interval_seconds` /
/// `ping_interval_seconds` at the point it reads the interval — not rely on
/// these TOML-sourced fields alone — or a device-side override saved via the
/// API will silently have no effect on the loop's actual cadence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HiveSettings {
    pub enabled: bool,
    pub sync_interval_seconds: u64,
    pub ping_interval_seconds: u64,
}

impl Default for HiveSettings {
    fn default() -> Self {
        HiveSettings {
            enabled: false,
            sync_interval_seconds: 300,
            ping_interval_seconds: 60,
        }
    }
}

/// Which headless-agent CLI `mynd audit` / the Matrix bot shell out to.
/// Explicit rather than sniffed from `command`'s file name, so a wrapper
/// script or a renamed binary doesn't silently change which flags get used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentKind {
    Claude,
    OpenCode,
}

impl AgentKind {
    /// Back-compat default for configs written before `[agent] kind` existed:
    /// guess from the command's file stem.
    fn detect(command: &str) -> Self {
        let name = std::path::Path::new(command)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(command);
        if name.eq_ignore_ascii_case("opencode") {
            AgentKind::OpenCode
        } else {
            AgentKind::Claude
        }
    }

    fn parse(kind: &str) -> anyhow::Result<Self> {
        match kind {
            "claude" => Ok(AgentKind::Claude),
            "opencode" => Ok(AgentKind::OpenCode),
            other => {
                anyhow::bail!(
                    "unknown [agent] kind \"{other}\" (expected \"claude\" or \"opencode\")"
                )
            }
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            AgentKind::Claude => "claude",
            AgentKind::OpenCode => "opencode",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSettings {
    pub command: String,
    pub args: Vec<String>,
    pub kind: AgentKind,
}

impl Default for AgentSettings {
    fn default() -> Self {
        AgentSettings {
            command: "claude".into(),
            args: Vec::new(),
            kind: AgentKind::Claude,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatrixRoomMapping {
    pub room_id: String,
    pub alias: Option<String>,
    pub base_tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatrixSettings {
    pub homeserver_url: String,
    pub user_id: String,
    pub allowed_users: Vec<String>,
    pub rooms: Vec<MatrixRoomMapping>,
    /// How long (in seconds) a room's agent session stays resumable after
    /// its last message before the next message starts a fresh one.
    pub session_ttl_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscordChannelMapping {
    pub channel_id: String,
    pub alias: Option<String>,
    pub base_tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscordSettings {
    pub application_id: String,
    pub allowed_users: Vec<String>,
    /// One of `"manage_guild"`, `"administrator"`, `"manage_channels"`,
    /// `"manage_messages"`, `"kick_members"`, `"ban_members"` — or `None` to
    /// leave `/mynd` open to every guild member (the default).
    pub permission_gate: Option<String>,
    pub channels: Vec<DiscordChannelMapping>,
    pub session_ttl_seconds: u64,
}

pub const DEFAULT_SESSION_TTL_SECONDS: u64 = 120;

#[derive(Debug, Default, Deserialize)]
struct RawGlobal {
    #[serde(default)]
    defaults: RawDefaults,
    #[serde(default)]
    server: RawServer,
    #[serde(default)]
    dashboard: RawDashboard,
    #[serde(default)]
    sync: RawSync,
    #[serde(default)]
    org_sync: RawSync,
    #[serde(default)]
    update: RawUpdate,
    #[serde(default)]
    agent: RawAgent,
    #[serde(default)]
    matrix: RawMatrix,
    #[serde(default)]
    discord: RawDiscord,
    #[serde(default)]
    tags: RawTags,
    #[serde(default)]
    hive: RawHive,
    // Any value, so that `next.js = "work"` (a nested table) can't fail the whole file.
    #[serde(default)]
    spaces: BTreeMap<String, toml::Value>,
}

#[derive(Debug, Default, Deserialize)]
struct RawDefaults {
    max_inject_tokens: Option<usize>,
    #[serde(default)]
    recalls: Vec<String>,
}

/// Project config filename, current then legacy. `discover_project_root` and
/// `load_config_with_global` accept either; a not-yet-migrated repo keeps
/// working with `.hivemind.toml`.
pub const PROJECT_CONFIG_NAMES: [&str; 2] = [".mynd.toml", ".hivemind.toml"];
pub const PROJECT_LOCAL_CONFIG_NAMES: [&str; 2] = [".mynd.local.toml", ".hivemind.local.toml"];

/// Path to the project config in `root`, preferring the current name and
/// falling back to the legacy one. Returns the current-name path when neither
/// exists (callers surface that as "no config found").
pub fn project_config_file(root: &Path) -> PathBuf {
    PROJECT_CONFIG_NAMES
        .iter()
        .map(|n| root.join(n))
        .find(|p| p.is_file())
        .unwrap_or_else(|| root.join(PROJECT_CONFIG_NAMES[0]))
}

fn project_local_config_file(root: &Path) -> Option<PathBuf> {
    PROJECT_LOCAL_CONFIG_NAMES
        .iter()
        .map(|n| root.join(n))
        .find(|p| p.is_file())
}

pub fn discover_project_root(start: &Path) -> Option<PathBuf> {
    let start = start.canonicalize().ok()?;
    let mut dir: &Path = &start;
    loop {
        if PROJECT_CONFIG_NAMES.iter().any(|n| dir.join(n).is_file()) {
            return Some(dir.to_path_buf());
        }
        dir = dir.parent()?;
    }
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The project directory for `start`: the nearest ancestor with a
/// `.mynd.toml`, else the enclosing git repo (a linked worktree maps to its
/// main checkout's project), else `start`. A `.git` or `.mynd.toml` in `home` (dotfiles
/// repo, stray init) is ignored. `None` at `home` or `/`, which are never
/// projects.
pub fn resolve_project(start: &Path, home: &Path) -> Option<PathBuf> {
    resolve_dir(start, home, true)
}

/// Where `mynd init` writes the project's files for `start`: like
/// [`resolve_project`], but a linked worktree stays itself, so init never
/// edits the main checkout (another branch) from a worktree.
pub fn project_files_dir(start: &Path, home: &Path) -> Option<PathBuf> {
    resolve_dir(start, home, false)
}

fn resolve_dir(start: &Path, home: &Path, map_worktree: bool) -> Option<PathBuf> {
    let start = start.canonicalize().ok()?;
    let home = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    let dir = discover_project_root(&start)
        .filter(|d| *d != home)
        .or_else(|| {
            let git_root = start
                .ancestors()
                .find(|d| *d != home.as_path() && d.join(".git").exists())?;
            // A worktree of the home repo (dotfiles) keeps itself: home is never a project.
            let main = map_worktree
                .then(|| main_checkout(git_root))
                .filter(|m| *m != home);
            Some(match main {
                // Same project as the main checkout, which may sit under a `.mynd.toml`
                // (a submodule inside its superproject).
                Some(main) => discover_project_root(&main)
                    .filter(|d| *d != home)
                    .unwrap_or(main),
                None => git_root.to_path_buf(),
            })
        })
        .unwrap_or(start);
    (dir != home && dir.parent().is_some()).then_some(dir)
}

/// For a linked worktree (`.git` is a file pointing at `<main>/.git/worktrees/x`)
/// the main checkout; otherwise `git_root` unchanged. The candidates are the
/// folder the common dir's `core.worktree` names (a submodule's checkout),
/// then the common dir's parent. One counts only when its own `.git` leads to
/// that common dir: a bare repo's (`x.git`) parent is just the folder holding
/// it, even when that folder is a checkout of another repo.
fn main_checkout(git_root: &Path) -> PathBuf {
    let resolve = || -> Option<PathBuf> {
        let gitdir = git_dir_of(git_root)?;
        let common = std::fs::read_to_string(gitdir.join("commondir")).ok()?;
        let common = gitdir.join(common.trim()).canonicalize().ok()?;
        core_worktrees(&common)
            .into_iter()
            .filter_map(|p| p.canonicalize().ok())
            .chain(common.parent().map(Path::to_path_buf))
            .find(|main| {
                git_dir_of(main)
                    .and_then(|g| g.canonicalize().ok())
                    .is_some_and(|g| g == common)
            })
    };
    resolve().unwrap_or_else(|| git_root.to_path_buf())
}

/// The git dir `<root>/.git` stands for: the folder itself, or the target of
/// its `gitdir:` line when it is a file (linked worktree, `.bare` container).
fn git_dir_of(root: &Path) -> Option<PathBuf> {
    let dot_git = root.join(".git");
    if dot_git.is_dir() {
        return Some(dot_git);
    }
    // Like git, only a regular file: a FIFO or device would block or never end.
    if !dot_git.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(&dot_git).ok()?;
    Some(root.join(text.lines().next()?.strip_prefix("gitdir:")?.trim()))
}

/// The folders `core.worktree` names, resolved against `common` as git does.
/// Git sets it for a submodule, whose checkout is not the common dir's
/// parent. `config.worktree`'s value comes first: with
/// `extensions.worktreeConfig` (which `git sparse-checkout` turns on) git reads
/// it after `config`, so it wins; without, git ignores it, so `config`'s value
/// stays a candidate.
// shortcut: no escapes, inline comments, [include] or "[core] key = v" on one line; upgrade if a real core.worktree uses them.
fn core_worktrees(common: &Path) -> Vec<PathBuf> {
    let read = |file: &str| {
        let text = std::fs::read_to_string(common.join(file)).ok()?;
        let mut value = None;
        let mut section = String::new();
        for line in text.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[') {
                section = name.trim_end_matches(']').trim().to_lowercase();
            } else if section == "core"
                && let Some((key, v)) = line.split_once('=')
                && key.trim().eq_ignore_ascii_case("worktree")
            {
                let v = v.trim();
                let v = v
                    .strip_prefix('"')
                    .and_then(|q| q.strip_suffix('"'))
                    .unwrap_or(v);
                value = Some(common.join(v));
            }
        }
        value
    };
    ["config.worktree", "config"]
        .into_iter()
        .filter_map(read)
        .collect()
}

pub fn project_name_for(dir: &Path) -> String {
    dir.file_name()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
}

/// `XDG_CONFIG_HOME`, if set. The XDG spec treats an empty value as unset.
pub(crate) fn xdg_config_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
}

fn config_base() -> PathBuf {
    if let Some(xdg) = xdg_config_home() {
        return xdg;
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".config")
}

pub fn global_config_dir() -> PathBuf {
    config_base().join("mynd")
}

/// Pre-rename global config dir (`hivemind` instead of `mynd`); source for the
/// one-time directory relocation in [`crate::dir_migrate`].
pub fn legacy_global_config_dir() -> PathBuf {
    config_base().join("hivemind")
}

pub fn global_config_path() -> PathBuf {
    global_config_dir().join("config.toml")
}

pub fn load_config(start: &Path) -> Result<MyndConfig> {
    load_config_with_global(
        resolve_project(start, &home_dir()).as_deref(),
        &global_config_path(),
    )
}

pub fn load_config_with_global(
    project_root: Option<&Path>,
    global_path: &Path,
) -> Result<MyndConfig> {
    let raw_global: RawGlobal = if global_path.is_file() {
        toml::from_str(&std::fs::read_to_string(global_path)?)
            .with_context(|| format!("parsing {}", global_path.display()))?
    } else {
        RawGlobal::default()
    };
    let global_default = raw_global.defaults.max_inject_tokens;

    let project_file = project_root
        .map(project_config_file)
        .filter(|f| f.is_file());
    let raw_project: RawProject = match &project_file {
        Some(f) => toml::from_str(
            &std::fs::read_to_string(f).with_context(|| format!("reading {}", f.display()))?,
        )
        .with_context(|| format!("parsing {}", f.display()))?,
        None => RawProject::default(),
    };

    let base_max = raw_project
        .hooks
        .on_session_start
        .max_tokens
        .or(global_default)
        .unwrap_or(DEFAULT_MAX_TOKENS);

    let mut recalls: Vec<Recall> = raw_global
        .defaults
        .recalls
        .iter()
        .map(|q| Recall {
            query: q.clone(),
            source: RecallSource::Global,
        })
        .collect();
    recalls.extend(
        raw_project
            .hooks
            .on_session_start
            .recalls
            .iter()
            .map(|q| Recall {
                query: q.clone(),
                source: RecallSource::Project,
            }),
    );

    let mut max_tokens = base_max;
    if let Some(local_file) = project_root.and_then(project_local_config_file) {
        let raw_local: RawLocal = toml::from_str(&std::fs::read_to_string(&local_file)?)
            .with_context(|| format!("parsing {}", local_file.display()))?;
        max_tokens =
            max_tokens.saturating_add(raw_local.hooks.on_session_start.max_tokens.unwrap_or(0));
        for q in &raw_local.hooks.on_session_start.recalls {
            recalls.push(Recall {
                query: q.clone(),
                source: RecallSource::Local,
            });
        }
    }

    let project_name = match (raw_project.project.name.as_str(), project_root) {
        ("", Some(root)) => project_name_for(root),
        ("", None) => String::new(),
        (name, _) => name.to_string(),
    };
    let description = Some(raw_project.project.description).filter(|d| !d.is_empty());

    Ok(MyndConfig {
        project_name,
        description,
        config_file: project_file,
        project_dir: project_root.map(Path::to_path_buf),
        space_overrides: space_overrides(raw_global.spaces),
        max_tokens,
        recalls,
        file_open_rule_count: raw_project.hooks.on_file_open.rules.len(),
        mention_trigger_count: raw_project.hooks.on_mention.triggers.len(),
    })
}

/// `[spaces]` as project and space names are stored. A line whose space name
/// can't be used is skipped, so it can't take the other projects down with it.
fn space_overrides(raw: BTreeMap<String, toml::Value>) -> BTreeMap<String, String> {
    raw.into_iter()
        .filter_map(|(project, space)| {
            let name = match space.as_str() {
                Some(name) => crate::space::normalize(name),
                None => Err(anyhow::anyhow!(
                    "a space name must be text, and a project name with a dot needs quotes"
                )),
            };
            match name {
                Ok(name) => Some((project.trim().to_lowercase(), name)),
                Err(e) => {
                    tracing::warn!("[spaces] {project} = {space} ignored: {e}");
                    None
                }
            }
        })
        .collect()
}

/// The `[spaces]` table of the global config; empty when there is no file.
pub fn load_space_overrides(global_path: &Path) -> Result<BTreeMap<String, String>> {
    let raw: RawGlobal = toml::from_str(&read_global_config_text(global_path)?)
        .with_context(|| format!("parsing {}", global_path.display()))?;
    Ok(space_overrides(raw.spaces))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerSettings {
    pub host: String,
    pub port: u16,
    pub dashboard_port: u16,
    /// API base URL the dashboard frontend should call.
    pub api_url: String,
    /// Origin allowed in CORS — what the browser sends as the `Origin` header
    /// when the dashboard page makes requests to the API. Defaults to
    /// `http://127.0.0.1:<dashboard_port>` so both `127.0.0.1` and `localhost`
    /// variants work out of the box. Override when the dashboard is accessed
    /// via a custom hostname (e.g. `http://pi.local:3459`).
    pub cors_origin: String,
    pub sync: SyncSettings,
    /// The org-layer sync connection, if `[org_sync]` is configured and
    /// enabled with a non-empty `remote_url`. `None` means the org layer is
    /// unavailable — every org-layer code path must degrade cleanly on `None`.
    pub org_sync: Option<SyncSettings>,
    pub update: UpdateSettings,
    pub agent: AgentSettings,
    pub hive: HiveSettings,
    /// Whether predefined tag namespaces (project, topic, status, lang, kind,
    /// scope, part) can be deleted or modified via the dashboard/API. On by
    /// default; set `[tags] guard_predefined_namespaces = false` in the
    /// global config to disable.
    pub guard_predefined_namespaces: bool,
}

/// Env vars that override the `api_key` fields in the global config, so the
/// sync credentials never have to be written to disk at all.
pub const SYNC_API_KEY_ENV: &str = "MYND_SYNC_API_KEY";
pub const ORG_SYNC_API_KEY_ENV: &str = "MYND_ORG_SYNC_API_KEY";

fn env_non_empty(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// Writes `contents` to `path` atomically with mode 0600 (owner-only), for
/// files that may hold credentials: the global config carries the sync
/// `api_key`. Same temp-file-then-rename pattern as `cli::write_atomic`, which
/// writes through a symlink too.
pub fn write_private_file(path: &Path, contents: &str) -> Result<()> {
    use std::io::Write as _;
    let path = &std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("file");
    // Several `mynd` processes that start together may write the same file.
    let tmp = parent.join(format!(".{file_name}.{}.mynd-tmp", std::process::id()));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp)?;
    f.write_all(contents.as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)?;
    #[cfg(unix)]
    {
        // The rename keeps the temp file's mode, but tighten an existing
        // destination that was created 0644 by an older build too.
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// True if `path` is readable by group or others. Only meaningful on Unix;
/// elsewhere always false.
pub fn is_readable_by_others(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(path)
            .map(|m| m.permissions().mode() & 0o077 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

pub fn load_server_settings(global_path: &std::path::Path) -> anyhow::Result<ServerSettings> {
    let raw: RawGlobal = if global_path.is_file() {
        toml::from_str(&std::fs::read_to_string(global_path)?)
            .with_context(|| format!("parsing {}", global_path.display()))?
    } else {
        RawGlobal::default()
    };
    let file_has_key = raw.sync.api_key.as_deref().is_some_and(|k| !k.is_empty())
        || raw
            .org_sync
            .api_key
            .as_deref()
            .is_some_and(|k| !k.is_empty());
    if file_has_key && is_readable_by_others(global_path) {
        tracing::warn!(
            "{} holds a sync api_key but is readable by other users; run `chmod 600 {}` \
             or move the key to the {SYNC_API_KEY_ENV} / {ORG_SYNC_API_KEY_ENV} env vars",
            global_path.display(),
            global_path.display()
        );
    }
    server_settings_from_raw(raw)
}

fn server_settings_from_raw(raw: RawGlobal) -> Result<ServerSettings> {
    let host = raw.server.host.unwrap_or_else(|| "127.0.0.1".to_string());
    let port = raw.server.port.unwrap_or(3456);
    // Not 3457/3458: those are `port + 1` (hive mTLS sync) and `port + 2`
    // (hive pairing listener) at the default `port` of 3456 -- both bind
    // whenever hive is enabled, and this default must not collide with them.
    let dashboard_port = raw.dashboard.port.unwrap_or(3459);
    // Wildcard bind addresses (0.0.0.0 / ::) are not something a browser can
    // dial, so every browser-facing default — the dashboard's own origin
    // (cors_origin) and the URL it's told to call the API at (api_url) —
    // falls back to loopback instead. An explicit override in either field
    // still wins.
    let browser_host = match host.as_str() {
        "0.0.0.0" | "::" => "127.0.0.1",
        h => h,
    };
    let api_url = raw
        .dashboard
        .api_url
        .filter(|u| !u.trim().is_empty())
        .unwrap_or_else(|| format!("http://{browser_host}:{port}"));
    let cors_origin = raw
        .dashboard
        .cors_origin
        .unwrap_or_else(|| format!("http://{browser_host}:{dashboard_port}"));
    let sync = SyncSettings {
        enabled: raw.sync.enabled.unwrap_or(false),
        remote_url: raw.sync.remote_url.unwrap_or_default(),
        api_key: env_non_empty(SYNC_API_KEY_ENV)
            .unwrap_or_else(|| raw.sync.api_key.unwrap_or_default()),
        interval_seconds: raw.sync.interval_seconds.unwrap_or(300),
        sync_on_store: raw.sync.sync_on_store.unwrap_or(true),
        sync_on_startup: raw.sync.sync_on_startup.unwrap_or(true),
        wardn_url: None,
    };
    let org_sync = {
        let enabled = raw.org_sync.enabled.unwrap_or(false);
        let remote_url = raw.org_sync.remote_url.unwrap_or_default();
        if enabled && !remote_url.is_empty() {
            Some(SyncSettings {
                enabled: true,
                remote_url,
                api_key: env_non_empty(ORG_SYNC_API_KEY_ENV)
                    .unwrap_or_else(|| raw.org_sync.api_key.unwrap_or_default()),
                interval_seconds: raw.org_sync.interval_seconds.unwrap_or(300),
                sync_on_store: raw.org_sync.sync_on_store.unwrap_or(true),
                sync_on_startup: raw.org_sync.sync_on_startup.unwrap_or(true),
                wardn_url: raw
                    .org_sync
                    .wardn_url
                    .map(|u| u.trim().trim_end_matches('/').to_string())
                    .filter(|u| !u.is_empty()),
            })
        } else {
            None
        }
    };
    let update = UpdateSettings {
        enabled: raw.update.enabled.unwrap_or(true),
        check_interval_seconds: raw.update.check_interval_seconds.unwrap_or(600),
        allow_apply_from_api: raw.update.allow_apply_from_api.unwrap_or(true),
    };
    let agent_command = raw.agent.command.unwrap_or_else(|| "claude".into());
    let agent_kind = match raw.agent.kind {
        Some(k) => AgentKind::parse(&k)?,
        None => AgentKind::detect(&agent_command),
    };
    let agent = AgentSettings {
        command: agent_command,
        args: raw.agent.args.unwrap_or_default(),
        kind: agent_kind,
    };
    let guard_predefined_namespaces = raw.tags.guard_predefined_namespaces.unwrap_or(true);
    let hive = HiveSettings {
        enabled: raw.hive.enabled.unwrap_or(false),
        sync_interval_seconds: raw.hive.sync_interval_seconds.unwrap_or(300),
        ping_interval_seconds: raw.hive.ping_interval_seconds.unwrap_or(60),
    };
    if sync.enabled && hive.enabled {
        anyhow::bail!(
            "[sync] and [hive] are mutually exclusive - enable only one. \
             A device runs either cloud sync (hub-and-spoke) or Hive Mode (LAN peer-to-peer), not both."
        );
    }
    Ok(ServerSettings {
        host,
        port,
        dashboard_port,
        api_url,
        cors_origin,
        sync,
        org_sync,
        update,
        agent,
        hive,
        guard_predefined_namespaces,
    })
}

pub fn load_matrix_settings(global_path: &Path) -> Result<Option<MatrixSettings>> {
    if !global_path.is_file() {
        return Ok(None);
    }
    let raw: RawGlobal = toml::from_str(&std::fs::read_to_string(global_path)?)
        .with_context(|| format!("parsing {}", global_path.display()))?;
    matrix_settings_from_raw(raw)
}

fn matrix_settings_from_raw(raw: RawGlobal) -> Result<Option<MatrixSettings>> {
    if raw.matrix.homeserver_url.is_none() && raw.matrix.user_id.is_none() {
        return Ok(None);
    }
    let homeserver_url = raw
        .matrix
        .homeserver_url
        .ok_or_else(|| anyhow::anyhow!("[matrix] is present but homeserver_url is missing"))?;
    let user_id = raw
        .matrix
        .user_id
        .ok_or_else(|| anyhow::anyhow!("[matrix] is present but user_id is missing"))?;
    let rooms = raw
        .matrix
        .rooms
        .into_iter()
        .filter_map(|r| {
            r.room_id.map(|room_id| MatrixRoomMapping {
                room_id,
                alias: r.alias,
                base_tags: r.base_tags,
            })
        })
        .collect();
    Ok(Some(MatrixSettings {
        homeserver_url,
        user_id,
        allowed_users: raw.matrix.allowed_users,
        rooms,
        session_ttl_seconds: raw
            .matrix
            .session_ttl_seconds
            .unwrap_or(DEFAULT_SESSION_TTL_SECONDS),
    }))
}

/// Writes `homeserver_url`/`user_id` into the global config's `[matrix]` table,
/// preserving every other section and any existing `allowed_users`/`[[matrix.rooms]]`.
/// Used by `mynd matrix login` after a successful login.
pub fn write_matrix_login(global_path: &Path, homeserver_url: &str, user_id: &str) -> Result<()> {
    let mut doc: toml::Value = if global_path.is_file() {
        toml::from_str(&std::fs::read_to_string(global_path)?)
            .with_context(|| format!("parsing {}", global_path.display()))?
    } else {
        toml::Value::Table(toml::map::Map::new())
    };
    let table = doc
        .as_table_mut()
        .ok_or_else(|| anyhow::anyhow!("global config root is not a table"))?;
    let matrix = table
        .entry("matrix")
        .or_insert_with(|| toml::Value::Table(toml::map::Map::new()));
    let matrix_table = matrix
        .as_table_mut()
        .ok_or_else(|| anyhow::anyhow!("[matrix] is not a table"))?;
    matrix_table.insert(
        "homeserver_url".to_string(),
        toml::Value::String(homeserver_url.to_string()),
    );
    matrix_table.insert(
        "user_id".to_string(),
        toml::Value::String(user_id.to_string()),
    );
    write_private_file(global_path, &toml::to_string_pretty(&doc)?)?;
    Ok(())
}

pub fn load_discord_settings(global_path: &Path) -> Result<Option<DiscordSettings>> {
    if !global_path.is_file() {
        return Ok(None);
    }
    let raw: RawGlobal = toml::from_str(&std::fs::read_to_string(global_path)?)
        .with_context(|| format!("parsing {}", global_path.display()))?;
    discord_settings_from_raw(raw)
}

fn discord_settings_from_raw(raw: RawGlobal) -> Result<Option<DiscordSettings>> {
    let Some(application_id) = raw.discord.application_id else {
        return Ok(None);
    };
    let channels = raw
        .discord
        .channels
        .into_iter()
        .filter_map(|c| {
            c.channel_id.map(|channel_id| DiscordChannelMapping {
                channel_id,
                alias: c.alias,
                base_tags: c.base_tags,
            })
        })
        .collect();
    Ok(Some(DiscordSettings {
        application_id,
        allowed_users: raw.discord.allowed_users,
        permission_gate: raw.discord.permission_gate,
        channels,
        session_ttl_seconds: raw
            .discord
            .session_ttl_seconds
            .unwrap_or(DEFAULT_SESSION_TTL_SECONDS),
    }))
}

/// Writes `application_id` into the global config's `[discord]` table,
/// preserving every other section and any existing `allowed_users`/
/// `permission_gate`/`[[discord.channels]]`. Used by `mynd discord login`
/// after a successful token validation.
pub fn write_discord_login(global_path: &Path, application_id: &str) -> Result<()> {
    let mut doc: toml::Value = if global_path.is_file() {
        toml::from_str(&std::fs::read_to_string(global_path)?)
            .with_context(|| format!("parsing {}", global_path.display()))?
    } else {
        toml::Value::Table(toml::map::Map::new())
    };
    let table = doc
        .as_table_mut()
        .ok_or_else(|| anyhow::anyhow!("global config root is not a table"))?;
    let discord = table
        .entry("discord")
        .or_insert_with(|| toml::Value::Table(toml::map::Map::new()));
    let discord_table = discord
        .as_table_mut()
        .ok_or_else(|| anyhow::anyhow!("[discord] is not a table"))?;
    discord_table.insert(
        "application_id".to_string(),
        toml::Value::String(application_id.to_string()),
    );
    if let Some(dir) = global_path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(global_path, toml::to_string_pretty(&doc)?)?;
    Ok(())
}

/// `(section, keys)` the dashboard may write to the global config. Left out
/// on purpose: `[agent]` (names a program the server runs), `[dashboard]
/// allow_config_edit` (the lock can't unlock itself), `[hive]` (the
/// dashboard's Hive tab persists DB overrides that win over these), and the
/// Matrix/Discord identity fields written by `mynd matrix|discord login`.
pub const DASHBOARD_EDITABLE_KEYS: &[(&str, &[&str])] = &[
    ("defaults", &["max_inject_tokens"]),
    ("server", &["host", "port"]),
    ("dashboard", &["port", "api_url", "cors_origin"]),
    ("sync", SYNC_KEYS),
    ("org_sync", SYNC_KEYS),
    (
        "update",
        &["enabled", "check_interval_seconds", "allow_apply_from_api"],
    ),
    ("tags", &["guard_predefined_namespaces"]),
    ("matrix", &["allowed_users", "rooms", "session_ttl_seconds"]),
    (
        "discord",
        &[
            "allowed_users",
            "permission_gate",
            "channels",
            "session_ttl_seconds",
        ],
    ),
];
const SYNC_KEYS: &[&str] = &[
    "enabled",
    "remote_url",
    "api_key",
    "interval_seconds",
    "sync_on_store",
    "sync_on_startup",
];

/// Returned by every edit of the config text when `[dashboard] allow_config_edit
/// = false`.
#[derive(Debug)]
pub struct ConfigLocked;

impl std::fmt::Display for ConfigLocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("config.toml editing is disabled by [dashboard] allow_config_edit = false")
    }
}

impl std::error::Error for ConfigLocked {}

pub fn read_global_config_text(global_path: &Path) -> Result<String> {
    if global_path.is_file() {
        Ok(std::fs::read_to_string(global_path)?)
    } else {
        Ok(String::new())
    }
}

/// What the dashboard's settings page shows: the file's own values (not
/// defaults) for every editable section plus read-only `[agent]`. `api_key`
/// values never leave the server; `api_keys` reports where each comes from
/// (`"env"`, `"file"` or `"none"`).
pub fn dashboard_config_view(text: &str) -> Result<serde_json::Value> {
    let table: toml::Table = toml::from_str(text).context("parsing config.toml")?;
    let raw: RawGlobal = toml::from_str(text).context("parsing config.toml")?;
    let mut values = serde_json::Map::new();
    for section in DASHBOARD_EDITABLE_KEYS
        .iter()
        .map(|(s, _)| *s)
        .chain(["agent"])
    {
        if let Some(toml::Value::Table(t)) = table.get(section) {
            let mut t = t.clone();
            t.remove("api_key");
            values.insert(section.to_string(), serde_json::to_value(t)?);
        }
    }
    let key_source = |file: &Option<String>, env: &str| {
        if env_non_empty(env).is_some() {
            "env"
        } else if file.as_deref().is_some_and(|k| !k.is_empty()) {
            "file"
        } else {
            "none"
        }
    };
    Ok(serde_json::json!({
        "editable": raw.dashboard.allow_config_edit.unwrap_or(true),
        "values": values,
        "api_keys": {
            "sync": key_source(&raw.sync.api_key, SYNC_API_KEY_ENV),
            "org_sync": key_source(&raw.org_sync.api_key, ORG_SYNC_API_KEY_ENV),
        },
    }))
}

/// Applies a dashboard patch (`{section: {key: value}}`, `null` removes the
/// key so it falls back to its default) to the config text, keeping comments
/// and formatting. Returns the new text and the settings it resolves to;
/// rejects keys outside [`DASHBOARD_EDITABLE_KEYS`], [`ConfigLocked`], and
/// anything the startup loaders would refuse, so an invalid file is never
/// returned for writing.
pub fn patch_dashboard_config(
    text: &str,
    patch: &serde_json::Map<String, serde_json::Value>,
) -> Result<(String, ServerSettings)> {
    let mut doc = editable_config(text)?;
    for (section, fields) in patch {
        let allowed = DASHBOARD_EDITABLE_KEYS
            .iter()
            .find(|(s, _)| s == section)
            .map(|(_, keys)| *keys)
            .unwrap_or_default();
        let fields = fields
            .as_object()
            .ok_or_else(|| anyhow::anyhow!("[{section}] must be an object"))?;
        for (key, value) in fields {
            if !allowed.contains(&key.as_str()) {
                anyhow::bail!("{section}.{key} cannot be edited from the dashboard");
            }
            if value.is_null() {
                if let Some(t) = doc.get_mut(section).and_then(|i| i.as_table_like_mut()) {
                    t.remove(key);
                }
            } else {
                // Index-assigning into a missing section would create an
                // inline `section = {}`; a real (implicit) table keeps
                // `[section]` / `[[section.rows]]` headers instead.
                if !doc.contains_key(section) {
                    let mut t = toml_edit::Table::new();
                    t.set_implicit(true);
                    doc.insert(section, toml_edit::Item::Table(t));
                }
                doc[section.as_str()][key.as_str()] =
                    json_to_toml_item(value).with_context(|| format!("{section}.{key}"))?;
            }
        }
    }
    let out = doc.to_string();
    let parse = || toml::from_str::<RawGlobal>(&out).context("invalid config");
    let settings = server_settings_from_raw(parse()?)?;
    matrix_settings_from_raw(parse()?)?;
    discord_settings_from_raw(parse()?)?;
    Ok((out, settings))
}

/// The config text parsed for an edit; [`ConfigLocked`] when edits are off.
fn editable_config(text: &str) -> Result<toml_edit::DocumentMut> {
    let raw: RawGlobal = toml::from_str(text).context("parsing config.toml")?;
    if !raw.dashboard.allow_config_edit.unwrap_or(true) {
        return Err(ConfigLocked.into());
    }
    text.parse().context("parsing config.toml")
}

/// The config text with `project` in `space`, keeping comments and formatting.
pub fn set_project_space(text: &str, project: &str, space: &str) -> Result<String> {
    let mut doc = editable_config(text)?;
    let project = project.trim().to_lowercase();
    let spaces = doc
        .entry("spaces")
        .or_insert_with(toml_edit::table)
        .as_table_like_mut()
        .context("[spaces] must be a table")?;
    // The same project in another case would be a second, conflicting line.
    let others: Vec<String> = spaces
        .iter()
        .map(|(key, _)| key.to_string())
        .filter(|key| *key != project && key.trim().to_lowercase() == project)
        .collect();
    for key in others {
        spaces.remove(&key);
    }
    match spaces.get_mut(&project) {
        Some(line) => set_space_of_line(line, space),
        None => {
            spaces.insert(&project, toml_edit::value(space));
        }
    }
    Ok(doc.to_string())
}

/// `insert` and a plain assignment would drop the comments of the line.
fn set_space_of_line(line: &mut toml_edit::Item, space: &str) {
    let mut value = toml_edit::Value::from(space);
    if let Some(old) = line.as_value() {
        *value.decor_mut() = old.decor().clone();
    }
    *line = toml_edit::Item::Value(value);
}

/// The config text with every project in the space `from` moved to `to`.
pub fn rename_space_lines(text: &str, from: &str, to: &str) -> Result<String> {
    let mut doc = editable_config(text)?;
    if let Some(spaces) = doc.get_mut("spaces").and_then(|i| i.as_table_like_mut()) {
        for (_, item) in spaces.iter_mut() {
            let space = item.as_str().map(crate::space::normalize);
            if matches!(space, Some(Ok(s)) if s == from) {
                set_space_of_line(item, to);
            }
        }
    }
    Ok(doc.to_string())
}

/// A non-empty array of objects becomes an array of tables (`[[matrix.rooms]]`);
/// everything else an inline value.
fn json_to_toml_item(v: &serde_json::Value) -> Result<toml_edit::Item> {
    let rows = v
        .as_array()
        .filter(|a| !a.is_empty() && a.iter().all(serde_json::Value::is_object));
    let Some(rows) = rows else {
        return Ok(toml_edit::value(json_to_toml_value(v)?));
    };
    let mut aot = toml_edit::ArrayOfTables::new();
    for row in rows {
        let mut t = toml_edit::Table::new();
        for (k, v) in row.as_object().into_iter().flatten() {
            if !v.is_null() {
                t[k.as_str()] = toml_edit::value(json_to_toml_value(v)?);
            }
        }
        aot.push(t);
    }
    Ok(toml_edit::Item::ArrayOfTables(aot))
}

fn json_to_toml_value(v: &serde_json::Value) -> Result<toml_edit::Value> {
    use serde_json::Value as J;
    Ok(match v {
        J::Bool(b) => (*b).into(),
        J::Number(n) => n
            .as_i64()
            .ok_or_else(|| anyhow::anyhow!("{n} is not an integer"))?
            .into(),
        J::String(s) => s.as_str().into(),
        J::Array(items) => items
            .iter()
            .map(json_to_toml_value)
            .collect::<Result<toml_edit::Array>>()?
            .into(),
        J::Null | J::Object(_) => anyhow::bail!("unsupported value {v}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[cfg(unix)]
    #[test]
    fn write_private_file_is_owner_only_and_tightens_existing_files() {
        use std::os::unix::fs::PermissionsExt as _;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(is_readable_by_others(&path));
        write_private_file(&path, "[sync]\napi_key = \"secret\"\n").unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "[sync]\napi_key = \"secret\"\n"
        );
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(!is_readable_by_others(&path));
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1, "no temp file");
    }

    // A start can rewrite config.toml: a link into a dotfiles folder must stay one.
    #[cfg(unix)]
    #[test]
    fn write_private_file_keeps_a_symlink() {
        let tmp = tempfile::tempdir().unwrap();
        let (link, target) = (tmp.path().join("config.toml"), tmp.path().join("dotfile"));
        fs::write(&target, "old").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        write_private_file(&link, "new").unwrap();
        assert!(link.is_symlink());
        assert_eq!(fs::read_to_string(&target).unwrap(), "new");
    }

    #[test]
    fn sync_api_keys_can_come_from_the_environment() {
        let mut env = crate::test_env_lock::lock_env();
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        fs::write(
            &path,
            "[sync]\nenabled = true\nremote_url = \"http://s\"\napi_key = \"from-file\"\n\
             [org_sync]\nenabled = true\nremote_url = \"http://o\"\napi_key = \"org-file\"\n",
        )
        .unwrap();
        env.set(SYNC_API_KEY_ENV, "from-env");
        env.set(ORG_SYNC_API_KEY_ENV, "   ");
        let settings = load_server_settings(&path).unwrap();
        assert_eq!(
            settings.sync.api_key, "from-env",
            "env var wins over the file"
        );
        assert_eq!(
            settings.org_sync.unwrap().api_key,
            "org-file",
            "a blank env var does not blank out the file value"
        );
    }

    #[test]
    fn org_sync_reads_wardn_url() {
        let _lock = crate::test_env_lock::lock_env();
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        fs::write(
            &path,
            "[sync]\nenabled = true\nremote_url = \"http://s\"\n\
             [org_sync]\nenabled = true\nremote_url = \"http://o\"\n\
             wardn_url = \"https://wardn.northwind.dev/\"\n",
        )
        .unwrap();
        let settings = load_server_settings(&path).unwrap();
        assert_eq!(
            settings.org_sync.unwrap().wardn_url.as_deref(),
            Some("https://wardn.northwind.dev")
        );
        assert_eq!(settings.sync.wardn_url, None);
    }

    #[test]
    fn org_sync_blank_wardn_url_is_none() {
        let _lock = crate::test_env_lock::lock_env();
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        fs::write(
            &path,
            "[org_sync]\nenabled = true\nremote_url = \"http://o\"\nwardn_url = \"   \"\n",
        )
        .unwrap();
        let settings = load_server_settings(&path).unwrap();
        assert_eq!(settings.org_sync.unwrap().wardn_url, None);
    }

    fn write(dir: &std::path::Path, name: &str, body: &str) {
        fs::write(dir.join(name), body).unwrap();
    }

    #[test]
    fn discover_walks_up_to_find_legacy_hivemind_toml() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(root, ".hivemind.toml", "[project]\nname=\"x\"\n");
        let nested = root.join("internal").join("svc");
        fs::create_dir_all(&nested).unwrap();
        let found = discover_project_root(&nested).unwrap();
        assert_eq!(found, root.canonicalize().unwrap());
    }

    #[test]
    fn discover_walks_up_to_find_mynd_toml() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(root, ".mynd.toml", "[project]\nname=\"x\"\n");
        let nested = root.join("internal").join("svc");
        fs::create_dir_all(&nested).unwrap();
        let found = discover_project_root(&nested).unwrap();
        assert_eq!(found, root.canonicalize().unwrap());
    }

    #[test]
    fn discover_returns_none_when_absent() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(discover_project_root(tmp.path()).is_none());
    }

    #[test]
    fn load_reads_mynd_toml_and_mynd_local_toml() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            ".mynd.toml",
            "[project]\nname=\"p\"\n[hooks.on_session_start]\nmax_tokens=2000\nrecalls=[\"team\"]\n",
        );
        write(
            tmp.path(),
            ".mynd.local.toml",
            "[hooks.on_session_start]\nmax_tokens=500\nrecalls=[\"mine\"]\n",
        );
        let missing_global = tmp.path().join("no-global.toml");
        let cfg = load_config_with_global(Some(tmp.path()), &missing_global).unwrap();
        assert_eq!(cfg.project_name, "p");
        assert_eq!(cfg.max_tokens, 2500);
        assert_eq!(cfg.recalls.len(), 2);
        assert_eq!(cfg.recalls[1].query, "mine");
    }

    #[test]
    fn load_prefers_mynd_toml_over_hivemind_toml_when_both_present() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), ".hivemind.toml", "[project]\nname=\"old\"\n");
        write(tmp.path(), ".mynd.toml", "[project]\nname=\"new\"\n");
        let missing_global = tmp.path().join("no-global.toml");
        let cfg = load_config_with_global(Some(tmp.path()), &missing_global).unwrap();
        assert_eq!(cfg.project_name, "new");
    }

    #[test]
    fn load_uses_project_name_recalls_and_max_tokens() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            ".hivemind.toml",
            "[project]\nname=\"oxhive-api\"\n[hooks.on_session_start]\nmax_tokens=1500\nrecalls=[\"a\",\"b\"]\n",
        );
        let missing_global = tmp.path().join("no-global.toml");
        let cfg = load_config_with_global(Some(tmp.path()), &missing_global).unwrap();
        assert_eq!(cfg.project_name, "oxhive-api");
        assert_eq!(cfg.max_tokens, 1500);
        assert_eq!(cfg.recalls.len(), 2);
        assert_eq!(cfg.recalls[0].query, "a");
        assert!(matches!(cfg.recalls[0].source, RecallSource::Project));
    }

    #[test]
    fn local_config_is_additive() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            ".hivemind.toml",
            "[project]\nname=\"p\"\n[hooks.on_session_start]\nmax_tokens=2000\nrecalls=[\"team\"]\n",
        );
        write(
            tmp.path(),
            ".hivemind.local.toml",
            "[hooks.on_session_start]\nmax_tokens=500\nrecalls=[\"mine\"]\n",
        );
        let missing_global = tmp.path().join("no-global.toml");
        let cfg = load_config_with_global(Some(tmp.path()), &missing_global).unwrap();
        assert_eq!(cfg.max_tokens, 2500, "local max_tokens adds to team budget");
        assert_eq!(cfg.recalls.len(), 2);
        assert_eq!(cfg.recalls[1].query, "mine");
        assert!(matches!(cfg.recalls[1].source, RecallSource::Local));
    }

    #[test]
    fn default_max_tokens_is_2000_when_unset() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), ".hivemind.toml", "[project]\nname=\"p\"\n");
        let missing_global = tmp.path().join("no-global.toml");
        let cfg = load_config_with_global(Some(tmp.path()), &missing_global).unwrap();
        assert_eq!(cfg.max_tokens, 2000);
        assert_eq!(cfg.recalls.len(), 0);
    }

    #[test]
    fn counts_file_open_and_mention_rules() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            ".hivemind.toml",
            "[project]\nname=\"p\"\n\
             [hooks.on_file_open]\nrules=[{pattern=\"*.go\",recall=\"x\"},{pattern=\"*.rs\",recall=\"y\"}]\n\
             [hooks.on_mention]\ntriggers=[{keyword=\"@db\",recall=\"z\"}]\n",
        );
        let missing_global = tmp.path().join("no-global.toml");
        let cfg = load_config_with_global(Some(tmp.path()), &missing_global).unwrap();
        assert_eq!(cfg.file_open_rule_count, 2);
        assert_eq!(cfg.mention_trigger_count, 1);
    }

    #[test]
    fn server_settings_defaults_when_global_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let s = load_server_settings(&tmp.path().join("no-global.toml")).unwrap();
        assert_eq!(s.host, "127.0.0.1");
        assert_eq!(s.port, 3456);
        assert_eq!(s.dashboard_port, 3459);
        assert_eq!(s.api_url, "http://127.0.0.1:3456");
        assert_eq!(s.cors_origin, "http://127.0.0.1:3459");
    }

    #[test]
    fn server_settings_reads_overrides() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[server]\nhost=\"0.0.0.0\"\nport=4000\n[dashboard]\nport=4001\napi_url=\"http://pi.local:4000\"\n",
        );
        let s = load_server_settings(&tmp.path().join("config.toml")).unwrap();
        assert_eq!(s.host, "0.0.0.0");
        assert_eq!(s.port, 4000);
        assert_eq!(s.dashboard_port, 4001);
        assert_eq!(s.api_url, "http://pi.local:4000");
        // wildcard bind → CORS default falls back to loopback
        assert_eq!(s.cors_origin, "http://127.0.0.1:4001");
    }

    #[test]
    fn empty_api_url_falls_back_to_the_default() {
        // The dashboard's CSP is built from api_url, so "" would block every API call.
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[server]\nport = 4000\n[dashboard]\napi_url = \" \"\n",
        );
        let s = load_server_settings(&tmp.path().join("config.toml")).unwrap();
        assert_eq!(s.api_url, "http://127.0.0.1:4000");
    }

    #[test]
    fn wildcard_bind_remaps_api_url_default_to_loopback_like_cors_origin() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[server]\nhost = \"0.0.0.0\"\nport = 9000\n[dashboard]\nport = 9001\n",
        );
        let s = load_server_settings(&tmp.path().join("config.toml")).unwrap();
        assert_eq!(s.api_url, "http://127.0.0.1:9000");
        assert_eq!(s.cors_origin, "http://127.0.0.1:9001");
    }

    #[test]
    fn server_settings_cors_origin_explicit_override() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[server]\nhost=\"0.0.0.0\"\nport=4000\n[dashboard]\nport=4001\napi_url=\"http://pi.local:4000\"\ncors_origin=\"http://pi.local:4001\"\n",
        );
        let s = load_server_settings(&tmp.path().join("config.toml")).unwrap();
        assert_eq!(s.cors_origin, "http://pi.local:4001");
    }

    #[test]
    fn sync_settings_defaults_when_global_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let s = load_server_settings(&tmp.path().join("no-global.toml")).unwrap();
        assert!(!s.sync.enabled);
        assert!(s.sync.remote_url.is_empty());
        assert_eq!(s.sync.interval_seconds, 300);
        assert!(s.sync.sync_on_store);
        assert!(s.sync.sync_on_startup);
    }

    #[test]
    fn sync_settings_reads_from_global_config() {
        // Reads an api_key from the file: must not overlap with the tests
        // that set MYND_*_API_KEY, which override the file for the whole
        // process. Same lock those tests hold.
        let mut env = crate::test_env_lock::lock_env();
        env.remove(SYNC_API_KEY_ENV);
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[sync]\nenabled=true\nremote_url=\"http://pi.local:3456\"\napi_key=\"secret\"\ninterval_seconds=60\nsync_on_store=false\n",
        );
        let s = load_server_settings(&tmp.path().join("config.toml")).unwrap();
        assert!(s.sync.enabled);
        assert_eq!(s.sync.remote_url, "http://pi.local:3456");
        assert_eq!(s.sync.api_key, "secret");
        assert_eq!(s.sync.interval_seconds, 60);
        assert!(!s.sync.sync_on_store);
    }

    #[test]
    fn org_sync_absent_by_default() {
        let tmp = tempfile::tempdir().unwrap();
        let s = load_server_settings(&tmp.path().join("no-global.toml")).unwrap();
        assert_eq!(s.org_sync, None);
    }

    #[test]
    fn org_sync_none_when_present_but_disabled() {
        let tmp = tempfile::tempdir().unwrap();
        let global = tmp.path().join("config.toml");
        std::fs::write(
            &global,
            "[org_sync]\nenabled = false\nremote_url = \"https://gateway.oxhive.dev\"\napi_key = \"x\"\n",
        )
        .unwrap();
        let s = load_server_settings(&global).unwrap();
        assert_eq!(s.org_sync, None);
    }

    #[test]
    fn org_sync_some_when_enabled_with_remote_url() {
        // Reads an api_key from the file: must not overlap with the tests
        // that set MYND_*_API_KEY, which override the file for the whole
        // process. Same lock those tests hold.
        let mut env = crate::test_env_lock::lock_env();
        env.remove(ORG_SYNC_API_KEY_ENV);
        let tmp = tempfile::tempdir().unwrap();
        let global = tmp.path().join("config.toml");
        std::fs::write(
            &global,
            "[org_sync]\nenabled = true\nremote_url = \"https://gateway.oxhive.dev\"\napi_key = \"hm_org_x\"\ninterval_seconds = 60\n",
        )
        .unwrap();
        let s = load_server_settings(&global).unwrap();
        let org = s.org_sync.expect("org_sync should be Some");
        assert_eq!(org.remote_url, "https://gateway.oxhive.dev");
        assert_eq!(org.api_key, "hm_org_x");
        assert_eq!(org.interval_seconds, 60);
    }

    #[test]
    fn org_sync_none_when_enabled_but_remote_url_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let global = tmp.path().join("config.toml");
        std::fs::write(&global, "[org_sync]\nenabled = true\nremote_url = \"\"\n").unwrap();
        let s = load_server_settings(&global).unwrap();
        assert_eq!(s.org_sync, None);
    }

    #[test]
    fn update_settings_defaults_when_global_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let s = load_server_settings(&tmp.path().join("no-global.toml")).unwrap();
        assert!(s.update.enabled);
        assert_eq!(s.update.check_interval_seconds, 600);
    }

    #[test]
    fn update_settings_reads_from_global_config() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[update]\nenabled=false\ncheck_interval_seconds=120\n",
        );
        let s = load_server_settings(&tmp.path().join("config.toml")).unwrap();
        assert!(!s.update.enabled);
        assert_eq!(s.update.check_interval_seconds, 120);
    }

    #[test]
    fn hive_settings_defaults_when_global_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let s = load_server_settings(&tmp.path().join("no-global.toml")).unwrap();
        assert!(!s.hive.enabled);
        assert_eq!(s.hive.sync_interval_seconds, 300);
        assert_eq!(s.hive.ping_interval_seconds, 60);
    }

    #[test]
    fn hive_settings_reads_from_global_config() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[hive]\nenabled=true\nsync_interval_seconds=120\nping_interval_seconds=30\n",
        );
        let s = load_server_settings(&tmp.path().join("config.toml")).unwrap();
        assert!(s.hive.enabled);
        assert_eq!(s.hive.sync_interval_seconds, 120);
        assert_eq!(s.hive.ping_interval_seconds, 30);
    }

    #[test]
    fn hive_and_sync_both_enabled_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[sync]\nenabled=true\nremote_url=\"http://example.com\"\n[hive]\nenabled=true\n",
        );
        let err = load_server_settings(&tmp.path().join("config.toml")).unwrap_err();
        assert!(err.to_string().contains("hive") && err.to_string().contains("sync"));
    }

    #[test]
    fn guard_predefined_namespaces_defaults_to_true_when_global_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let s = load_server_settings(&tmp.path().join("no-global.toml")).unwrap();
        assert!(s.guard_predefined_namespaces);
    }

    #[test]
    fn guard_predefined_namespaces_can_be_disabled_via_global_config() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[tags]\nguard_predefined_namespaces=false\n",
        );
        let s = load_server_settings(&tmp.path().join("config.toml")).unwrap();
        assert!(!s.guard_predefined_namespaces);
    }

    #[test]
    fn load_without_a_project_file_uses_folder_name_and_global_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("My App");
        fs::create_dir_all(&proj).unwrap();
        write(
            tmp.path(),
            "global.toml",
            "[defaults]\nmax_inject_tokens = 1500\nrecalls = [\"tag:preferences\"]\n",
        );
        let cfg =
            load_config_with_global(Some(proj.as_path()), &tmp.path().join("global.toml")).unwrap();
        assert_eq!(cfg.project_name, "my-app");
        assert_eq!(cfg.max_tokens, 1500);
        assert!(cfg.config_file.is_none());
        assert_eq!(cfg.recalls.len(), 1);
        assert!(matches!(cfg.recalls[0].source, RecallSource::Global));
    }

    #[test]
    fn global_recalls_come_before_project_and_local_recalls() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            ".mynd.toml",
            "[hooks.on_session_start]\nrecalls=[\"team\"]\n",
        );
        write(
            tmp.path(),
            ".mynd.local.toml",
            "[hooks.on_session_start]\nrecalls=[\"mine\"]\n",
        );
        write(
            tmp.path(),
            "global.toml",
            "[defaults]\nrecalls = [\"tag:preferences\"]\n",
        );
        let cfg =
            load_config_with_global(Some(tmp.path()), &tmp.path().join("global.toml")).unwrap();
        let q: Vec<_> = cfg.recalls.iter().map(|r| r.query.as_str()).collect();
        assert_eq!(q, ["tag:preferences", "team", "mine"]);
        assert_eq!(cfg.config_file, Some(tmp.path().join(".mynd.toml")));
    }

    #[test]
    fn no_project_loads_only_global_recalls() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "global.toml",
            "[defaults]\nrecalls = [\"tag:preferences\"]\n",
        );
        let cfg = load_config_with_global(None, &tmp.path().join("global.toml")).unwrap();
        assert_eq!(cfg.project_name, "");
        assert_eq!(cfg.recalls.len(), 1);
    }

    #[test]
    fn description_comes_from_the_project_file() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            ".mynd.toml",
            "[project]\nname=\"p\"\ndescription = \"Memory server\"\n",
        );
        let missing = tmp.path().join("no-global.toml");
        let cfg = load_config_with_global(Some(tmp.path()), &missing).unwrap();
        assert_eq!(cfg.description.as_deref(), Some("Memory server"));
        write(
            tmp.path(),
            ".mynd.toml",
            "[project]\nname=\"p\"\ndescription = \"\"\n",
        );
        assert_eq!(
            load_config_with_global(Some(tmp.path()), &missing)
                .unwrap()
                .description,
            None
        );
    }

    #[test]
    fn load_config_succeeds_with_project_toml_present() {
        let mut env = crate::test_env_lock::lock_env();
        let tmp = tempfile::tempdir().unwrap();
        // load_config also reads the global config: keep the real one out.
        env.set("XDG_CONFIG_HOME", tmp.path());
        write(
            tmp.path(),
            ".hivemind.toml",
            "[project]\nname=\"myproject\"\n",
        );
        let cfg = load_config(tmp.path()).unwrap();
        assert_eq!(cfg.project_name, "myproject");
    }

    #[test]
    fn global_config_dir_uses_xdg_when_set() {
        let mut env = crate::test_env_lock::lock_env();
        let tmp = tempfile::tempdir().unwrap();
        env.set("XDG_CONFIG_HOME", tmp.path());
        let dir = global_config_dir();
        let legacy = legacy_global_config_dir();
        assert_eq!(dir, tmp.path().join("mynd"));
        assert_eq!(legacy, tmp.path().join("hivemind"));
    }

    #[test]
    fn global_config_path_ends_with_config_toml() {
        let path = global_config_path();
        assert_eq!(path.file_name().unwrap(), "config.toml");
    }

    #[test]
    fn project_name_falls_back_to_directory_name_when_empty() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), ".hivemind.toml", "[project]\n");
        let missing_global = tmp.path().join("no-global.toml");
        let cfg = load_config_with_global(Some(tmp.path()), &missing_global).unwrap();
        let dir_name = tmp.path().file_name().unwrap().to_string_lossy();
        assert_eq!(cfg.project_name, dir_name.to_lowercase());
    }

    #[test]
    fn load_config_with_global_reads_max_inject_tokens_from_global_file() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            ".hivemind.toml",
            "[project]\nname=\"test\"\n[hooks.on_session_start]\nrecalls=[]\n",
        );
        let global_dir = tempfile::tempdir().unwrap();
        let global_path = global_dir.path().join("config.toml");
        fs::write(&global_path, "[defaults]\nmax_inject_tokens=4000\n").unwrap();
        let cfg = load_config_with_global(Some(tmp.path()), &global_path).unwrap();
        assert_eq!(cfg.max_tokens, 4000);
    }

    #[test]
    fn agent_settings_default_to_claude() {
        let tmp = tempfile::tempdir().unwrap();
        let s = load_server_settings(&tmp.path().join("no-global.toml")).unwrap();
        assert_eq!(s.agent.command, "claude");
        assert!(s.agent.args.is_empty());
        assert_eq!(s.agent.kind, AgentKind::Claude);
    }

    #[test]
    fn agent_kind_explicit_overrides_command_sniffing() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[agent]\ncommand=\"/opt/bin/my-claude-wrapper\"\nkind=\"claude\"\n",
        );
        let s = load_server_settings(&tmp.path().join("config.toml")).unwrap();
        assert_eq!(s.agent.kind, AgentKind::Claude);
    }

    #[test]
    fn agent_kind_defaults_to_opencode_when_command_looks_like_it() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "config.toml", "[agent]\ncommand=\"opencode\"\n");
        let s = load_server_settings(&tmp.path().join("config.toml")).unwrap();
        assert_eq!(s.agent.kind, AgentKind::OpenCode);
    }

    #[test]
    fn agent_kind_rejects_unknown_value() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "config.toml", "[agent]\nkind=\"gpt\"\n");
        let err = load_server_settings(&tmp.path().join("config.toml")).unwrap_err();
        assert!(err.to_string().contains("unknown [agent] kind"));
    }

    #[test]
    fn agent_settings_read_from_global_config() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[agent]\ncommand=\"/usr/local/bin/claude\"\nargs=[\"--model\",\"opus\"]\n",
        );
        let s = load_server_settings(&tmp.path().join("config.toml")).unwrap();
        assert_eq!(s.agent.command, "/usr/local/bin/claude");
        assert_eq!(s.agent.args, vec!["--model", "opus"]);
    }

    #[test]
    fn matrix_settings_none_when_absent() {
        let tmp = tempfile::tempdir().unwrap();
        let s = load_matrix_settings(&tmp.path().join("no-global.toml")).unwrap();
        assert!(s.is_none());
    }

    #[test]
    fn matrix_settings_parses_full_config() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[matrix]\n\
             homeserver_url=\"https://matrix.org\"\n\
             user_id=\"@mynd-bot:matrix.org\"\n\
             allowed_users=[\"@you:matrix.org\"]\n\
             \n\
             [[matrix.rooms]]\n\
             room_id=\"!abc123:matrix.org\"\n\
             alias=\"mynd-project\"\n\
             base_tags=[\"project:mynd\"]\n",
        );
        let s = load_matrix_settings(&tmp.path().join("config.toml"))
            .unwrap()
            .expect("matrix settings should be present");
        assert_eq!(s.homeserver_url, "https://matrix.org");
        assert_eq!(s.user_id, "@mynd-bot:matrix.org");
        assert_eq!(s.allowed_users, vec!["@you:matrix.org".to_string()]);
        assert_eq!(s.rooms.len(), 1);
        assert_eq!(s.rooms[0].room_id, "!abc123:matrix.org");
        assert_eq!(s.rooms[0].alias.as_deref(), Some("mynd-project"));
        assert_eq!(s.rooms[0].base_tags, vec!["project:mynd".to_string()]);
        assert_eq!(s.session_ttl_seconds, DEFAULT_SESSION_TTL_SECONDS);
    }

    #[test]
    fn matrix_settings_defaults_allowed_users_and_rooms_to_empty() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[matrix]\nhomeserver_url=\"https://matrix.org\"\nuser_id=\"@bot:matrix.org\"\n",
        );
        let s = load_matrix_settings(&tmp.path().join("config.toml"))
            .unwrap()
            .unwrap();
        assert!(s.allowed_users.is_empty());
        assert!(s.rooms.is_empty());
        assert_eq!(s.session_ttl_seconds, DEFAULT_SESSION_TTL_SECONDS);
    }

    #[test]
    fn matrix_settings_honors_configured_session_ttl() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[matrix]\nhomeserver_url=\"https://matrix.org\"\nuser_id=\"@bot:matrix.org\"\n\
             session_ttl_seconds=30\n",
        );
        let s = load_matrix_settings(&tmp.path().join("config.toml"))
            .unwrap()
            .unwrap();
        assert_eq!(s.session_ttl_seconds, 30);
    }

    #[test]
    fn matrix_settings_errors_when_homeserver_url_missing() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[matrix]\nuser_id=\"@bot:matrix.org\"\n",
        );
        let err = load_matrix_settings(&tmp.path().join("config.toml")).unwrap_err();
        assert!(err.to_string().contains("homeserver_url"));
    }

    #[test]
    fn write_matrix_login_creates_new_matrix_section() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        write_matrix_login(&path, "https://matrix.org", "@bot:matrix.org").unwrap();
        let s = load_matrix_settings(&path).unwrap().unwrap();
        assert_eq!(s.homeserver_url, "https://matrix.org");
        assert_eq!(s.user_id, "@bot:matrix.org");
    }

    #[test]
    fn write_matrix_login_preserves_other_sections_and_room_mappings() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        write(
            tmp.path(),
            "config.toml",
            "[defaults]\nmax_inject_tokens=1500\n\
             [matrix]\nhomeserver_url=\"https://old.example\"\nuser_id=\"@old:example\"\n\
             allowed_users=[\"@you:matrix.org\"]\n\
             [[matrix.rooms]]\nroom_id=\"!abc:matrix.org\"\nbase_tags=[\"project:mynd\"]\n",
        );
        write_matrix_login(&path, "https://matrix.org", "@bot:matrix.org").unwrap();
        let s = load_matrix_settings(&path).unwrap().unwrap();
        assert_eq!(s.homeserver_url, "https://matrix.org");
        assert_eq!(s.user_id, "@bot:matrix.org");
        assert_eq!(
            s.allowed_users,
            vec!["@you:matrix.org".to_string()],
            "room mappings/allowlist survive a re-login"
        );
        assert_eq!(s.rooms.len(), 1);
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(
            raw.contains("max_inject_tokens"),
            "unrelated [defaults] section survives"
        );
    }

    #[test]
    fn discord_settings_none_when_absent() {
        let tmp = tempfile::tempdir().unwrap();
        let s = load_discord_settings(&tmp.path().join("no-global.toml")).unwrap();
        assert!(s.is_none());
    }

    #[test]
    fn discord_settings_parses_full_config() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[discord]\n\
             application_id=\"123456789012345678\"\n\
             allowed_users=[\"111111111111111111\"]\n\
             permission_gate=\"manage_guild\"\n\
             \n\
             [[discord.channels]]\n\
             channel_id=\"222222222222222222\"\n\
             alias=\"mynd-project\"\n\
             base_tags=[\"project:mynd\"]\n",
        );
        let s = load_discord_settings(&tmp.path().join("config.toml"))
            .unwrap()
            .expect("discord settings should be present");
        assert_eq!(s.application_id, "123456789012345678");
        assert_eq!(s.allowed_users, vec!["111111111111111111".to_string()]);
        assert_eq!(s.permission_gate, Some("manage_guild".to_string()));
        assert_eq!(s.channels.len(), 1);
        assert_eq!(s.channels[0].channel_id, "222222222222222222");
        assert_eq!(s.channels[0].alias, Some("mynd-project".to_string()));
    }

    #[test]
    fn discord_settings_defaults_allowed_users_permission_gate_and_channels() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[discord]\napplication_id=\"123456789012345678\"\n",
        );
        let s = load_discord_settings(&tmp.path().join("config.toml"))
            .unwrap()
            .unwrap();
        assert!(s.allowed_users.is_empty());
        assert_eq!(s.permission_gate, None);
        assert!(s.channels.is_empty());
        assert_eq!(s.session_ttl_seconds, DEFAULT_SESSION_TTL_SECONDS);
    }

    #[test]
    fn discord_settings_honors_configured_session_ttl() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "config.toml",
            "[discord]\napplication_id=\"123456789012345678\"\nsession_ttl_seconds=60\n",
        );
        let s = load_discord_settings(&tmp.path().join("config.toml"))
            .unwrap()
            .unwrap();
        assert_eq!(s.session_ttl_seconds, 60);
    }

    #[test]
    fn write_discord_login_creates_new_discord_section() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        write_discord_login(&path, "123456789012345678").unwrap();
        let s = load_discord_settings(&path).unwrap().unwrap();
        assert_eq!(s.application_id, "123456789012345678");
    }

    #[test]
    fn write_discord_login_preserves_other_sections_and_channel_mappings() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        write(
            tmp.path(),
            "config.toml",
            "[server]\nport=3456\n\
             [discord]\napplication_id=\"000000000000000000\"\n\
             allowed_users=[\"111111111111111111\"]\n\
             [[discord.channels]]\nchannel_id=\"222222222222222222\"\nbase_tags=[\"project:mynd\"]\n",
        );
        write_discord_login(&path, "999999999999999999").unwrap();
        let s = load_discord_settings(&path).unwrap().unwrap();
        assert_eq!(s.application_id, "999999999999999999");
        assert_eq!(s.allowed_users, vec!["111111111111111111".to_string()]);
        assert_eq!(s.channels.len(), 1);
        assert_eq!(s.channels[0].channel_id, "222222222222222222");
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(raw.contains("[server]"));
        assert!(raw.contains("port = 3456"));
    }

    fn patch(v: serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn dashboard_patch_keeps_comments_and_removes_null_keys() {
        let text = "# my server\n[server]\nport = 4000 # custom\n\n[sync]\ninterval_seconds = 60\n";
        let (out, settings) = patch_dashboard_config(
            text,
            &patch(serde_json::json!({
                "server": { "host": "0.0.0.0" },
                "sync": { "interval_seconds": null },
                "matrix": { "rooms": [{ "room_id": "!a:x", "base_tags": ["t:1"] }] },
            })),
        )
        .unwrap();
        assert!(out.contains("# my server"), "{out}");
        assert!(out.contains("port = 4000 # custom"), "{out}");
        assert!(out.contains("[[matrix.rooms]]"), "{out}");
        assert!(!out.contains("interval_seconds"), "{out}");
        assert_eq!(settings.host, "0.0.0.0");
        assert_eq!(settings.sync.interval_seconds, 300);
    }

    #[test]
    fn dashboard_patch_rejects_lock_agent_and_invalid_values() {
        let locked = "[dashboard]\nallow_config_edit = false\n";
        let err = patch_dashboard_config(locked, &patch(serde_json::json!({}))).unwrap_err();
        assert!(err.is::<ConfigLocked>());

        for bad in [
            serde_json::json!({ "agent": { "command": "/bin/sh" } }),
            serde_json::json!({ "dashboard": { "allow_config_edit": true } }),
            serde_json::json!({ "server": { "port": "nope" } }),
            serde_json::json!({ "server": { "port": 70000 } }),
            serde_json::json!({ "sync": { "enabled": true }, "hive": { "enabled": true } }),
        ] {
            assert!(
                patch_dashboard_config("", &patch(bad.clone())).is_err(),
                "{bad}"
            );
        }
        // [hive] isn't editable, but the file's own [hive] still conflicts with [sync].
        assert!(
            patch_dashboard_config(
                "[hive]\nenabled = true\n",
                &patch(serde_json::json!({ "sync": { "enabled": true } }))
            )
            .is_err()
        );
    }

    #[test]
    fn dashboard_view_hides_api_keys() {
        let mut env = crate::test_env_lock::lock_env();
        env.remove(ORG_SYNC_API_KEY_ENV);
        let text = "[sync]\nremote_url = \"https://x\"\napi_key = \"secret\"\n[agent]\ncommand = \"claude\"\n";
        let view = dashboard_config_view(text).unwrap();
        assert!(!view.to_string().contains("secret"));
        assert_eq!(view["values"]["sync"]["remote_url"], "https://x");
        assert_eq!(view["values"]["agent"]["command"], "claude");
        assert_eq!(view["editable"], true);
        assert_eq!(view["api_keys"]["org_sync"], "none");
    }

    #[test]
    fn resolve_project_prefers_config_then_git_root_then_cwd() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let repo = home.join("repo");
        let sub = repo.join("a").join("b");
        fs::create_dir_all(&sub).unwrap();
        assert_eq!(resolve_project(&sub, &home), Some(sub.clone()));
        fs::create_dir_all(repo.join(".git")).unwrap();
        assert_eq!(resolve_project(&sub, &home), Some(repo.clone()));
        fs::write(repo.join("a").join(".mynd.toml"), "").unwrap();
        assert_eq!(resolve_project(&sub, &home), Some(repo.join("a")));
    }

    #[test]
    fn resolve_project_skips_a_dotfiles_repo_and_has_no_project_at_home_or_root() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        fs::create_dir_all(home.join(".git")).unwrap();
        let other = home.join("other");
        fs::create_dir_all(&other).unwrap();
        assert_eq!(resolve_project(&other, &home), Some(other.clone()));
        assert_eq!(resolve_project(&home, &home), None);
        assert_eq!(resolve_project(Path::new("/"), &home), None);
    }

    #[test]
    fn resolve_project_ignores_a_mynd_toml_in_home() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        fs::write(home.join(".mynd.toml"), "[project]\nname = \"home\"\n").unwrap();
        let proj = home.join("src").join("proj");
        fs::create_dir_all(proj.join(".git")).unwrap();
        fs::create_dir_all(proj.join("sub")).unwrap();
        assert_eq!(resolve_project(&proj.join("sub"), &home), Some(proj));
    }

    #[test]
    fn resolve_project_maps_a_linked_worktree_to_its_main_checkout() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let main = home.join("mynd");
        let gitdir = main.join(".git").join("worktrees").join("feat-x");
        fs::create_dir_all(&gitdir).unwrap();
        fs::write(gitdir.join("commondir"), "../..\n").unwrap();
        let wt = main.join(".worktrees").join("feat-x");
        fs::create_dir_all(&wt).unwrap();
        fs::write(wt.join(".git"), format!("gitdir: {}\n", gitdir.display())).unwrap();
        assert_eq!(resolve_project(&wt, &home), Some(main));
    }

    #[test]
    fn resolve_project_keeps_a_worktree_whose_gitdir_is_gone() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let wt = home.join("orphan-wt");
        fs::create_dir_all(&wt).unwrap();
        fs::write(wt.join(".git"), "gitdir: /no/such/gitdir\n").unwrap();
        assert_eq!(resolve_project(&wt, &home), Some(wt));
    }

    /// A linked worktree whose `.git` file says `gitdir: <gitdir>`, with
    /// `<gitdir>/commondir` holding `commondir`.
    fn linked_worktree(wt: &Path, gitdir_line: &str, gitdir: &Path, commondir: &str) {
        fs::create_dir_all(gitdir).unwrap();
        fs::write(gitdir.join("commondir"), format!("{commondir}\n")).unwrap();
        fs::create_dir_all(wt).unwrap();
        fs::write(wt.join(".git"), format!("gitdir: {gitdir_line}\n")).unwrap();
    }

    #[test]
    fn project_files_dir_keeps_a_linked_worktree_while_the_name_comes_from_main() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let main = home.join("wtmain");
        let gitdir = main.join(".git").join("worktrees").join("feat");
        let wt = main.join(".claude").join("worktrees").join("feat");
        linked_worktree(&wt, &gitdir.display().to_string(), &gitdir, "../..");
        fs::create_dir_all(wt.join("sub")).unwrap();
        assert_eq!(project_files_dir(&wt.join("sub"), &home), Some(wt.clone()));
        assert_eq!(resolve_project(&wt.join("sub"), &home), Some(main.clone()));
        assert_eq!(project_files_dir(&main, &home), Some(main));
        assert_eq!(project_files_dir(&home, &home), None);
    }

    #[test]
    fn resolve_project_keeps_a_worktree_of_a_bare_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let src = home.join("src");
        for name in ["alpha", "beta"] {
            let gitdir = src
                .join(format!("{name}.git"))
                .join("worktrees")
                .join("main");
            let wt = src.join(format!("{name}-main"));
            linked_worktree(&wt, &gitdir.display().to_string(), &gitdir, "../..");
            assert_eq!(resolve_project(&wt, &home), Some(wt));
        }
    }

    #[test]
    fn resolve_project_maps_a_bare_container_worktree_to_the_container() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let container = home.join("delta");
        fs::create_dir_all(container.join(".bare")).unwrap();
        fs::write(container.join(".git"), "gitdir: ./.bare\n").unwrap();
        let gitdir = container.join(".bare").join("worktrees").join("main");
        let wt = container.join("main");
        linked_worktree(&wt, &gitdir.display().to_string(), &gitdir, "../..");
        assert_eq!(resolve_project(&wt, &home), Some(container));
    }

    #[test]
    fn resolve_project_keeps_a_worktree_of_the_home_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let gitdir = home.join(".git").join("worktrees").join("dots");
        let wt = home.join("dots");
        linked_worktree(&wt, &gitdir.display().to_string(), &gitdir, "../..");
        assert_eq!(resolve_project(&wt, &home), Some(wt));
    }

    #[test]
    fn resolve_project_keeps_a_bare_repo_worktree_when_the_folder_holding_it_is_a_checkout() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        // A dotfiles checkout at home, and a checkout that also holds bare repos.
        for holder in [home.join("code"), home.clone()] {
            fs::create_dir_all(holder.join(".git")).unwrap();
            let gitdir = holder.join("foo.git").join("worktrees").join("main");
            let wt = holder.join("foo-main");
            linked_worktree(&wt, &gitdir.display().to_string(), &gitdir, "../..");
            assert_eq!(
                resolve_project(&wt, &home),
                Some(wt),
                "bare repo in {holder:?}"
            );
        }
        // A holder whose `.git` is a file leading to another repo's git dir.
        let holder = home.join("sub");
        let gitdir = holder.join("foo.git").join("worktrees").join("main");
        let wt = holder.join("foo-main");
        linked_worktree(&wt, &gitdir.display().to_string(), &gitdir, "../..");
        fs::write(holder.join(".git"), "gitdir: ../code/.git\n").unwrap();
        assert_eq!(resolve_project(&wt, &home), Some(wt));
    }

    #[test]
    fn core_worktree_reads_the_value_git_writes_for_a_submodule() {
        let tmp = tempfile::tempdir().unwrap();
        let common = tmp.path();
        // Verbatim from `git submodule add` (git 2.56.1).
        fs::write(
            common.join("config"),
            "[core]\n\trepositoryformatversion = 0\n\tfilemode = true\n\tbare = false\n\
             \tlogallrefupdates = true\n\tworktree = ../../../sub\n\
             [remote \"origin\"]\n\turl = /x/lib\n",
        )
        .unwrap();
        assert_eq!(core_worktrees(common), vec![common.join("../../../sub")]);
    }

    #[test]
    fn core_worktrees_is_empty_without_a_core_worktree_key() {
        let tmp = tempfile::tempdir().unwrap();
        let common = tmp.path();
        assert!(core_worktrees(common).is_empty());
        fs::write(
            common.join("config"),
            "[core]\n\tbare = false\n[remote \"origin\"]\n\tworktree = ../x\n",
        )
        .unwrap();
        assert!(core_worktrees(common).is_empty());
    }

    #[test]
    fn core_worktrees_puts_config_worktree_before_config() {
        let tmp = tempfile::tempdir().unwrap();
        let common = tmp.path();
        // Where `git sparse-checkout set` moves it (extensions.worktreeConfig).
        fs::write(
            common.join("config"),
            "[core]\n\tbare = false\n[extensions]\n\tworktreeConfig = true\n",
        )
        .unwrap();
        fs::write(
            common.join("config.worktree"),
            "[core]\n\tworktree = ../../../sp\n",
        )
        .unwrap();
        assert_eq!(core_worktrees(common), vec![common.join("../../../sp")]);
        fs::write(common.join("config"), "[core]\n\tworktree = ../old\n").unwrap();
        assert_eq!(
            core_worktrees(common),
            vec![common.join("../../../sp"), common.join("../old")]
        );
    }

    #[test]
    fn core_worktrees_follows_git_config_syntax() {
        let tmp = tempfile::tempdir().unwrap();
        let common = tmp.path();
        let read = |config: &str| {
            fs::write(common.join("config"), config).unwrap();
            core_worktrees(common)
        };
        assert_eq!(
            read(
                "[Core]\n# worktree = ../hash\n; worktree = ../semi\n\tWorkTree = ../first\n\tworktree = ../last\n"
            ),
            vec![common.join("../last")]
        );
        assert_eq!(
            read("[core]\n\tworktree = \"../with space\"\n"),
            vec![common.join("../with space")]
        );
        assert_eq!(
            read("[core]\n\tworktree = /abs/sub\n"),
            vec![PathBuf::from("/abs/sub")]
        );
    }

    /// A submodule: `common` holds a config with `core.worktree`, and
    /// `checkout`'s `.git` file points at `common`.
    fn submodule(checkout: &Path, common: &Path, core_worktree: &str) {
        fs::create_dir_all(common).unwrap();
        fs::write(
            common.join("config"),
            format!("[core]\n\tbare = false\n\tworktree = {core_worktree}\n"),
        )
        .unwrap();
        fs::create_dir_all(checkout).unwrap();
        fs::write(
            checkout.join(".git"),
            format!("gitdir: {}\n", common.display()),
        )
        .unwrap();
    }

    #[test]
    fn resolve_project_maps_a_submodule_worktree_to_the_submodule_checkout() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let sup = home.join("super");
        let common = sup.join(".git").join("modules").join("sub");
        submodule(&sup.join("sub"), &common, "../../../sub");
        let gitdir = common.join("worktrees").join("sub-wt");
        let wt = home.join("sub-wt");
        linked_worktree(&wt, &gitdir.display().to_string(), &gitdir, "../..");
        assert_eq!(resolve_project(&wt, &home), Some(sup.join("sub")));
        assert_eq!(
            resolve_project(&sup.join("sub"), &home),
            Some(sup.join("sub"))
        );
        // A stale config.worktree (extensions.worktreeConfig since unset) is skipped.
        fs::write(
            common.join("config.worktree"),
            "[core]\n\tworktree = ../../../gone\n",
        )
        .unwrap();
        assert_eq!(resolve_project(&wt, &home), Some(sup.join("sub")));
        // A `.mynd.toml` in the superproject claims the checkout and its worktree.
        fs::write(sup.join(".mynd.toml"), "").unwrap();
        assert_eq!(resolve_project(&sup.join("sub"), &home), Some(sup.clone()));
        assert_eq!(resolve_project(&wt, &home), Some(sup));
    }

    #[test]
    fn resolve_project_maps_a_nested_submodule_worktree() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let top = home.join("top");
        let common = top.join(".git/modules/lib/modules/inner");
        submodule(&top.join("lib/inner"), &common, "../../../../../lib/inner");
        let gitdir = common.join("worktrees").join("inner-wt");
        let wt = home.join("inner-wt");
        linked_worktree(&wt, &gitdir.display().to_string(), &gitdir, "../..");
        assert_eq!(resolve_project(&wt, &home), Some(top.join("lib/inner")));
    }

    #[test]
    fn resolve_project_falls_back_when_core_worktree_does_not_lead_back() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let linked = |common: &Path, worktree: &str, wt: &Path| {
            fs::write(
                common.join("config"),
                format!("[core]\n\tworktree = {worktree}\n"),
            )
            .unwrap();
            let gitdir = common.join("worktrees").join("w");
            linked_worktree(wt, &gitdir.display().to_string(), &gitdir, "../..");
        };
        // A bare repo whose core.worktree names another repo's checkout.
        fs::create_dir_all(home.join("other").join(".git")).unwrap();
        fs::create_dir_all(home.join("x.git")).unwrap();
        let wt = home.join("x-main");
        linked(&home.join("x.git"), "../other", &wt);
        assert_eq!(resolve_project(&wt, &home), Some(wt));
        // A bare repo whose core.worktree folder is gone.
        fs::create_dir_all(home.join("y.git")).unwrap();
        let wt = home.join("y-main");
        linked(&home.join("y.git"), "../gone", &wt);
        assert_eq!(resolve_project(&wt, &home), Some(wt));
        // A normal repo with a stray core.worktree still maps to its checkout.
        let app = home.join("app");
        fs::create_dir_all(app.join(".git")).unwrap();
        fs::create_dir_all(app.join("elsewhere")).unwrap();
        let wt = home.join("app-feat");
        linked(&app.join(".git"), "../elsewhere", &wt);
        assert_eq!(resolve_project(&wt, &home), Some(app));
    }

    #[test]
    fn resolve_project_follows_a_relative_gitdir_and_an_absolute_commondir() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let main = home.join("mynd");
        let gitdir = main.join(".git").join("worktrees").join("feat");
        let wt = home.join("feat");
        let common = main.join(".git").display().to_string();
        linked_worktree(&wt, "../mynd/.git/worktrees/feat", &gitdir, &common);
        assert_eq!(resolve_project(&wt, &home), Some(main));
    }

    #[test]
    fn project_name_for_lowercases_and_dashes_whitespace() {
        assert_eq!(project_name_for(Path::new("/x/My App")), "my-app");
        assert_eq!(project_name_for(Path::new("/x/mynd")), "mynd");
    }

    #[cfg(unix)]
    #[test]
    fn resolve_project_compares_against_a_symlinked_home() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().canonicalize().unwrap().join("real");
        fs::create_dir_all(real.join("other")).unwrap();
        fs::create_dir_all(real.join(".git")).unwrap();
        let link_home = tmp.path().canonicalize().unwrap().join("link");
        std::os::unix::fs::symlink(&real, &link_home).unwrap();
        assert_eq!(resolve_project(&link_home, &link_home), None);
        assert_eq!(
            resolve_project(&link_home.join("other"), &link_home),
            Some(real.join("other"))
        );
    }

    #[test]
    fn space_overrides_load_normalized() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        assert!(load_space_overrides(&path).unwrap().is_empty());
        fs::write(
            &path,
            "[spaces]\nMynd = \"OxHive\"\n\"A b\" = \"My Work\"\n",
        )
        .unwrap();
        let want = [("a b", "my-work"), ("mynd", "oxhive")];
        let got = load_space_overrides(&path).unwrap();
        assert!(got.iter().map(|(k, v)| (k.as_str(), v.as_str())).eq(want));
        let config = load_config_with_global(Some(tmp.path()), &path).unwrap();
        assert_eq!(config.space_overrides, got);
        assert_eq!(config.project_dir.as_deref(), Some(tmp.path()));
    }

    // One bad line must not take the other projects' spaces, or session start, down with it.
    #[test]
    fn a_reserved_space_name_in_the_config_is_skipped() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        fs::write(&path, "[spaces]\nmynd = \"all\"\nwardn = \"oxhive\"\n").unwrap();
        let got = load_space_overrides(&path).unwrap();
        assert_eq!(got.into_keys().collect::<Vec<_>>(), ["wardn"]);
    }

    #[test]
    fn a_space_line_that_is_not_text_is_skipped() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        // An unquoted dot makes `next` a table.
        let text =
            "[spaces]\nnext.js = \"work\"\nmynd = 1\nwardn = \"oxhive\"\n[server]\nport = 4000\n";
        fs::write(&path, text).unwrap();
        let got = load_space_overrides(&path).unwrap();
        assert_eq!(got.into_keys().collect::<Vec<_>>(), ["wardn"]);
        assert_eq!(load_server_settings(&path).unwrap().port, 4000);
    }

    #[test]
    fn a_worktree_resolves_to_its_main_checkouts_parent_space() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let main = home.join("oxhive").join("mynd");
        let gitdir = main.join(".git").join("worktrees").join("feat");
        let wt = home.join("trees").join("feat");
        linked_worktree(&wt, &gitdir.display().to_string(), &gitdir, "../..");
        let project = resolve_project(&wt, &home).unwrap();
        assert_eq!(
            crate::space::parent_folder_space(&project, &home).as_deref(),
            Some("oxhive")
        );
    }

    #[test]
    fn set_project_space_keeps_comments_and_adds_the_table() {
        let out = set_project_space("# mine\n[server]\nport = 3456\n", "mynd", "oxhive").unwrap();
        assert!(out.contains("# mine"), "{out}");
        assert!(out.contains("[spaces]\nmynd = \"oxhive\""), "{out}");
        let renamed = rename_space_lines(&out, "oxhive", "ox").unwrap();
        assert!(renamed.contains("mynd = \"ox\""), "{renamed}");
        assert_eq!(rename_space_lines(&renamed, "other", "x").unwrap(), renamed);
        assert_eq!(rename_space_lines("", "other", "x").unwrap(), "");
    }

    #[test]
    fn a_space_change_keeps_the_comments_of_its_line() {
        let text = "[spaces]\n# above\nmynd = \"a\" # behind\n";
        let moved = set_project_space(text, "mynd", "b").unwrap();
        assert_eq!(moved, text.replace("\"a\"", "\"b\""));
        let renamed = rename_space_lines(text, "a", "b").unwrap();
        assert_eq!(renamed, moved);
    }

    #[test]
    fn set_project_space_replaces_a_line_written_in_another_case() {
        let out = set_project_space("[spaces]\nMynd = \"Work\"\nb = \"WORK\"\n", "mynd", "ox");
        let out = out.unwrap();
        assert!(!out.contains("Mynd"), "{out}");
        assert!(out.contains("mynd = \"ox\""), "{out}");
        let renamed = rename_space_lines(&out, "work", "home").unwrap();
        assert!(renamed.contains("b = \"home\""), "{renamed}");
    }

    #[test]
    fn a_locked_config_refuses_space_changes() {
        let text = "[dashboard]\nallow_config_edit = false\n[spaces]\na = \"b\"\n";
        let err = set_project_space(text, "mynd", "oxhive").unwrap_err();
        assert!(err.is::<ConfigLocked>());
        let err = rename_space_lines(text, "b", "c").unwrap_err();
        assert!(err.is::<ConfigLocked>());
    }
}
