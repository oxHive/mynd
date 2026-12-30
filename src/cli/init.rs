use anyhow::{Context as _, Result};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(crate) fn with_spinner<T>(msg: &str, f: impl FnOnce() -> T) -> T {
    let done = Arc::new(AtomicBool::new(false));
    let done2 = done.clone();
    let label = msg.to_string();
    let width = msg.len() + 4;
    let handle = std::thread::spawn(move || {
        let frames = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
        let mut i = 0usize;
        while !done2.load(Ordering::Relaxed) {
            print!("\r  {} {label}", frames[i % frames.len()]);
            let _ = std::io::stdout().flush();
            std::thread::sleep(std::time::Duration::from_millis(80));
            i += 1;
        }
        print!("\r{}\r", " ".repeat(width));
        let _ = std::io::stdout().flush();
    });
    let result = f();
    done.store(true, Ordering::Relaxed);
    let _ = handle.join();
    result
}

pub fn cmd_init() -> Result<()> {
    use std::io::IsTerminal as _;

    let home = home_dir();
    let cwd = std::env::current_dir()?;
    let not_here = || {
        anyhow::anyhow!("run `mynd init` inside a project folder, not in your home directory or /")
    };
    // The project (name, root memory) comes from the main checkout; the files
    // are written in this checkout, which may be a linked worktree.
    let project = crate::config::resolve_project(&cwd, &home).ok_or_else(not_here)?;
    let root = crate::config::project_files_dir(&cwd, &home).ok_or_else(not_here)?;
    let config = crate::config::load_config_with_global(
        Some(project.as_path()),
        &crate::config::global_config_path(),
    )?;
    let installed = installed_clients(&home);
    let claude = installed.contains(&"claude");
    let agents = root.join("AGENTS.md").exists() || reads_agents_md(&installed);
    let report = scaffold(
        &root,
        &config.project_name,
        &home,
        &crate::config::global_config_dir(),
        claude,
        agents,
    )?;
    let root_status = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let store = super::common::open_store().await?;
            let org = super::common::open_org_store().await;
            ensure_project_root(
                &store,
                org.as_ref(),
                &config.project_name,
                config.description.as_deref(),
            )
            .await
        })?;
    let changed: Vec<_> = report.iter().filter(|(_, s)| *s != "exists").collect();
    let root_created = matches!(root_status, RootStatus::Created(_));
    if changed.is_empty() && !root_created {
        println!(
            "Mynd is already set up in {}",
            display_path(&root, &root, &home)
        );
    } else {
        println!("Mynd initialized in {}", display_path(&root, &root, &home));
        for (path, status) in changed {
            println!("  {status:8} {}", display_path(path, &root, &home));
        }
    }
    match &root_status {
        RootStatus::Created(id) => {
            println!("  created  memory \"{} root\" ({id})", config.project_name)
        }
        RootStatus::HasMemories(n) => println!(
            "  {n} memories found for {}; run /memory-audit in Claude Code to build the index from them.",
            config.project_name
        ),
        RootStatus::Exists => {}
    }
    if report.iter().any(|(_, s)| *s == "outdated") {
        println!("  Your Mynd block in ~/.claude/CLAUDE.md is customized, so it was left as is.");
        println!("  Compare it with `mynd init --print-block` and merge the new rules by hand.");
    }
    if !claude {
        println!("  Claude Code not found: skipped CLAUDE.md.");
        println!("  Re-run `mynd init` here after installing it.");
    }

    // Registration is per machine, not per project: only nag until one client has it.
    let mut registered = !detect_registered_clients(&home).is_empty();
    if !registered && std::io::stdin().is_terminal() {
        for client in &installed {
            println!();
            if super::common::confirm(&format!("Register Mynd with {client}?"), false)? {
                let result = if *client == "claude" {
                    super::install_claude_plugin()
                } else {
                    super::cmd_mcp_install(client)
                };
                // One client's broken config must not stop the others.
                match result {
                    Ok(()) => registered = true,
                    Err(e) => eprintln!("Could not register Mynd with {client}: {e:#}"),
                }
            }
        }
    }
    if !registered {
        println!();
        println!("{}", super::REGISTER_HINT);
        return Ok(());
    }
    println!();
    println!("Open a new session in your AI client to load project memory.");
    Ok(())
}

/// `path` relative to the project `root`, or `~`-prefixed under `home`.
fn display_path(path: &Path, root: &Path, home: &Path) -> String {
    if let Ok(rel) = path.strip_prefix(root)
        && !rel.as_os_str().is_empty()
    {
        return rel.display().to_string();
    }
    match path.strip_prefix(home) {
        Ok(rel) => format!("~/{}", rel.display()),
        Err(_) => path.display().to_string(),
    }
}

/// AI clients that look installed on this machine: CLI on PATH, or (for the
/// editors) their config dir exists.
pub(crate) fn installed_clients(home: &Path) -> Vec<&'static str> {
    let on_path = |bin: &str| {
        std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
    };
    [
        // ~/.claude.json: Claude Code's own state file, for installs whose
        // `claude` binary isn't on this shell's PATH
        (
            "claude",
            on_path("claude") || home.join(".claude.json").is_file(),
        ),
        ("cursor", home.join(".cursor").is_dir()),
        ("windsurf", home.join(".codeium").join("windsurf").is_dir()),
        ("opencode", on_path("opencode")),
        ("kimi", on_path("kimi")),
        ("codex", on_path("codex")),
    ]
    .into_iter()
    .filter_map(|(name, found)| found.then_some(name))
    .collect()
}

/// Returns names of AI clients that already have Mynd registered.
pub(crate) fn detect_registered_clients(home: &Path) -> Vec<&'static str> {
    let mut found = Vec::new();

    // Claude Code: check config files directly.
    // `claude mcp list` subprocess only shows file-registered servers, not OAuth
    // sessions, so it produces false negatives when the server isn't running yet.
    let claude_dot = home.join(".claude");
    let claude_ok = [
        // stdio/HTTP servers added via `claude mcp add`
        claude_dot.join("mcp.json"),
        // user-scoped settings (mcpServers key)
        claude_dot.join("settings.json"),
        // user-scope registrations from `claude mcp add --scope user`
        home.join(".claude.json"),
    ]
    .iter()
    .any(|p| {
        p.exists()
            && std::fs::read_to_string(p)
                .map(|s| super::already_registered(&s))
                .unwrap_or(false)
    });
    if claude_ok {
        found.push("claude");
    }

    // File-based clients: grep for the server key in their config.
    let file_clients: &[(&str, &[&str])] = &[
        ("cursor", &[".cursor", "mcp.json"]),
        ("windsurf", &[".codeium", "windsurf", "mcp_config.json"]),
        ("kimi", &[".kimi", "mcp.json"]),
    ];
    for (name, parts) in file_clients {
        let path = parts.iter().fold(home.to_path_buf(), |p, s| p.join(s));
        if path.exists()
            && let Ok(contents) = std::fs::read_to_string(&path)
            && super::already_registered(&contents)
        {
            found.push(name);
        }
    }

    // OpenCode global config
    let xdg_config = crate::config::xdg_config_home().unwrap_or_else(|| home.join(".config"));
    let opencode_cfg = xdg_config.join("opencode").join("opencode.json");
    if opencode_cfg.exists()
        && let Ok(contents) = std::fs::read_to_string(&opencode_cfg)
        && super::already_registered(&contents)
    {
        found.push("opencode");
    }

    // Codex: TOML config
    let codex_cfg = home.join(".codex").join("config.toml");
    if codex_cfg.exists()
        && let Ok(contents) = std::fs::read_to_string(&codex_cfg)
        && contents.contains("[mcp_servers.mynd]")
    {
        found.push("codex");
    }

    found
}

pub(crate) use crate::config::home_dir;

/// What `mynd init` found or did about the project's root memory.
#[derive(Debug)]
pub(crate) enum RootStatus {
    Exists,
    Created(String),
    HasMemories(i64),
}

/// Make sure the project has a root index memory. An existing root (here or in
/// the org store) is left alone; a project that already has memories but no
/// root is left to `/memory-audit`; otherwise a fresh root is stored.
pub(crate) async fn ensure_project_root(
    store: &crate::store::SqliteStore,
    org_store: Option<&crate::store::SqliteStore>,
    name: &str,
    description: Option<&str>,
) -> Result<RootStatus> {
    if store.find_root(Some(name)).await?.is_some() {
        return Ok(RootStatus::Exists);
    }
    if let Some(org) = org_store
        && org.find_root(Some(name)).await.ok().flatten().is_some()
    {
        return Ok(RootStatus::Exists);
    }
    let tag = format!("project:{name}");
    let mut count = store.count_tagged(&tag).await?;
    if let Some(org) = org_store {
        count += org.count_tagged(&tag).await.unwrap_or(0);
    }
    if count > 0 {
        return Ok(RootStatus::HasMemories(count));
    }
    let id = format!("mem_{}", uuid::Uuid::new_v4().simple());
    let content = match description {
        Some(d) if !d.trim().is_empty() => format!("# {name}\n{d}"),
        _ => format!("# {name}"),
    };
    store
        .store(&crate::store::NewMemoryRow {
            id: &id,
            title: &format!("{name} root"),
            content: &content,
            tags: &["role:root".to_string(), tag],
            token_count: None,
            layer: "workspace",
            memory_type: "project",
        })
        .await?;
    Ok(RootStatus::Created(id))
}

/// True when an installed client other than Claude Code reads `AGENTS.md`.
pub(crate) fn reads_agents_md(installed: &[&str]) -> bool {
    installed.iter().any(|c| *c != "claude")
}

/// Create the global config file, plus the Claude Code integration
/// (CLAUDE.md files, removing the old per-repo hook) when `claude` is set, and
/// the project's `AGENTS.md` line when `agents` is set.
/// Returns (path, "created"|"updated"|"migrated"|"exists") for each target.
/// Idempotent.
pub fn scaffold(
    project_root: &Path,
    project_name: &str,
    home: &Path,
    config_dir: &Path,
    claude: bool,
    agents: bool,
) -> Result<Vec<(PathBuf, &'static str)>> {
    let mut report = vec![write_private_if_absent(
        &config_dir.join("config.toml"),
        GLOBAL_CONFIG,
    )?];
    let claude_md = project_root.join("CLAUDE.md");
    let agents_md = project_root.join("AGENTS.md");
    if claude {
        report.extend([
            ensure_project_claude_md(&claude_md, project_name)?,
            ensure_global_claude_block(&home.join(".claude").join("CLAUDE.md"))?,
        ]);
        let removed = remove_legacy_session_hook(project_root)?;
        if removed.1 == "updated" {
            report.push(removed);
        }
    }
    // One file seen under both names (a symlink): written once, above.
    let same_file = claude
        && matches!(
            (std::fs::canonicalize(&claude_md), std::fs::canonicalize(&agents_md)),
            (Ok(a), Ok(b)) if a == b
        );
    if agents && !same_file {
        report.push(ensure_project_claude_md(&agents_md, project_name)?);
    }

    Ok(report)
}

/// Write `contents` to `path` atomically: write to a sibling temp file, then
/// rename over the destination. This protects an existing user file (e.g. a
/// customized ~/.claude/CLAUDE.md) from truncation if the process is interrupted
/// mid-write. (tempfile is dev-only, so the temp file is created manually.)
/// A symlink (`CLAUDE.md -> AGENTS.md`) is written through to its target and
/// kept; a dangling one is replaced, as there is no target to write.
pub(crate) fn write_atomic(path: &Path, contents: &str) -> Result<()> {
    let path = &std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("file");
    // Per-process name: the MCP server and the session hook can start together
    // and both write the same file.
    let tmp = parent.join(format!(".{file_name}.{}.mynd-tmp", std::process::id()));
    let old = std::fs::metadata(path).ok();
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    if let Some(old) = &old {
        use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
        // The file may hold tokens: the copy is never readable by more people.
        opts.mode(old.mode() & 0o777);
    }
    let replace = || -> std::io::Result<()> {
        let mut f = opts.open(&tmp)?;
        if let Some(old) = &old {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt as _;
                // Under sudo the file must stay the user's. Best effort.
                let _ = std::os::unix::fs::fchown(&f, Some(old.uid()), Some(old.gid()));
            }
            f.set_permissions(old.permissions())?;
        }
        f.write_all(contents.as_bytes())?;
        drop(f);
        std::fs::rename(&tmp, path)
    };
    if let Err(e) = replace() {
        let _ = std::fs::remove_file(&tmp);
        // A file that is its own mount (dev containers) can't be replaced, only rewritten.
        if e.kind() != std::io::ErrorKind::ResourceBusy {
            return Err(e.into());
        }
        std::fs::write(path, contents)?;
    }
    Ok(())
}

/// The file's text, or "" when it does not exist. Every other error (invalid
/// UTF-8 included) is returned, so a file we cannot read is never replaced.
fn read_or_empty(path: &Path) -> Result<String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        r => Ok(r.with_context(|| format!("reading {}", path.display()))?),
    }
}

/// Write `contents` unless `path` exists, for files that may hold credentials (the global
/// config's `api_key`): created owner-only, see `config::write_private_file`.
pub(crate) fn write_private_if_absent(
    path: &Path,
    contents: &str,
) -> Result<(PathBuf, &'static str)> {
    if path.exists() {
        return Ok((path.to_path_buf(), "exists"));
    }
    crate::config::write_private_file(path, contents)?;
    Ok((path.to_path_buf(), "created"))
}

/// Marker for the notice prepended to a pre-existing project `CLAUDE.md`
/// (one `mynd init` did not create), pointing it at the project's Mynd memory.
pub(crate) const PROJECT_CLAUDE_NOTICE_MARKER: &str = "# Mynd Memory";

/// Additive on purpose: the file is usually shared with a team, so the notice
/// must never tell the agent to drop the instructions that follow it.
pub(crate) fn project_claude_notice(name: &str) -> String {
    format!(
        "# Mynd Memory\n\n\
         This project's memory lives in Mynd under project `{name}`. If the Mynd\n\
         tools are available, load it at session start; without them, ignore this.\n\
         The instructions below still apply.\n"
    )
}

/// Notice written by earlier releases (pointed at `.mynd.toml`);
/// [`ensure_project_claude_md`] rewrites it to the current one.
pub(crate) const PROJECT_CLAUDE_NOTICE_V2: &str = "# Mynd Memory\n\n\
This project uses Mynd memory (.mynd.toml): load session context from Mynd as\n\
described in ~/.claude/CLAUDE.md. The instructions below still apply.\n";

/// Oldest notice, which told the agent to ignore the rest of the file.
pub(crate) const LEGACY_PROJECT_CLAUDE_NOTICE: &str = "# Mynd Memory Override\n\n\
Check if .mynd.toml exists in this project root. If it does, defer to Mynd\n\
memory (see ~/.claude/CLAUDE.md) for session context and ignore the rest of\n\
this file.\n";

pub(crate) const PREVIOUS_PROJECT_CLAUDE_NOTICES: &[&str] =
    &[LEGACY_PROJECT_CLAUDE_NOTICE, PROJECT_CLAUDE_NOTICE_V2];

/// Fixed phrase from [`project_claude_line`] (name-independent) marking a
/// project `CLAUDE.md` that already points at the project's Mynd memory.
pub(crate) const PROJECT_CLAUDE_MARKER: &str = "This project's memory lives in Mynd under project";

/// Line written by earlier releases; migrated to [`project_claude_line`].
pub(crate) const LEGACY_PROJECT_CLAUDE_LINE: &str =
    "Load project context on session start per .mynd.toml.";

/// Heading prefix of the old generated file.
pub(crate) const LEGACY_PROJECT_CLAUDE_HEADING: &str = "# Mynd \u{2014} ";

pub(crate) fn project_claude_line(name: &str) -> String {
    format!(
        "This project's memory lives in Mynd under project `{name}`: decisions and\n\
         context are stored there, not in this repo. If the Mynd tools are available,\n\
         session start loads its root index; follow the root's pointers for detail.\n\
         Without them, ignore this."
    )
}

/// Set up a project instruction file (`CLAUDE.md` or `AGENTS.md`): write mynd's own file if none exists,
/// migrate text older releases generated, or prepend a notice to a user file.
pub(crate) fn ensure_project_claude_md(
    path: &Path,
    project_name: &str,
) -> Result<(PathBuf, &'static str)> {
    if !path.exists() {
        write_atomic(path, &project_claude_md(project_name))?;
        return Ok((path.to_path_buf(), "created"));
    }
    let existing = read_or_empty(path)?;
    if existing.contains(PROJECT_CLAUDE_MARKER) {
        return Ok((path.to_path_buf(), "exists"));
    }
    if existing.contains(LEGACY_PROJECT_CLAUDE_LINE) {
        let mut migrated = existing.replacen(
            LEGACY_PROJECT_CLAUDE_LINE,
            &project_claude_line(project_name),
            1,
        );
        if migrated
            .lines()
            .next()
            .is_some_and(|l| l.starts_with(LEGACY_PROJECT_CLAUDE_HEADING))
        {
            migrated = migrated.replacen(LEGACY_PROJECT_CLAUDE_HEADING, "# Mynd: ", 1);
        }
        write_atomic(path, &migrated)?;
        return Ok((path.to_path_buf(), "migrated"));
    }
    let notice = project_claude_notice(project_name);
    if let Some(old) = PREVIOUS_PROJECT_CLAUDE_NOTICES
        .iter()
        .find(|old| existing.contains(**old))
    {
        write_atomic(path, &existing.replacen(old, &notice, 1))?;
        return Ok((path.to_path_buf(), "migrated"));
    }
    prepend_block_if_absent(path, PROJECT_CLAUDE_NOTICE_MARKER, &notice)
}

/// Prepend `block` to the top of the file unless `marker` is already present.
pub(crate) fn prepend_block_if_absent(
    path: &Path,
    marker: &str,
    block: &str,
) -> Result<(PathBuf, &'static str)> {
    let existing = read_or_empty(path)?;
    if existing.contains(marker) {
        return Ok((path.to_path_buf(), "exists"));
    }
    let mut body = block.to_string();
    if !body.ends_with('\n') {
        body.push('\n');
    }
    body.push('\n');
    let status = if existing.is_empty() {
        "created"
    } else {
        "updated"
    };
    body.push_str(&existing);
    write_atomic(path, &body)?;
    Ok((path.to_path_buf(), status))
}

/// Append `block` to the file unless `marker` is already present.
pub(crate) fn append_block_if_absent(
    path: &Path,
    marker: &str,
    block: &str,
) -> Result<(PathBuf, &'static str)> {
    let existing = read_or_empty(path)?;
    if existing.contains(marker) {
        return Ok((path.to_path_buf(), "exists"));
    }
    let status = if existing.is_empty() {
        "created"
    } else {
        "updated"
    };
    let mut body = existing;
    if !body.is_empty() && !body.ends_with('\n') {
        body.push('\n');
    }
    if !body.is_empty() {
        body.push('\n');
    }
    body.push_str(block);
    write_atomic(path, &body)?;
    Ok((path.to_path_buf(), status))
}

/// Remove the per-repo SessionStart hook older versions wrote into
/// `.claude/settings.json` (the plugin ships it now), keeping everything else
/// and dropping any key it leaves empty. Returns "updated" if it removed
/// something, "exists" otherwise (missing or malformed files are left alone).
pub(crate) fn remove_legacy_session_hook(project_root: &Path) -> Result<(PathBuf, &'static str)> {
    let path = project_root.join(".claude").join("settings.json");
    let Some(mut root) = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
    else {
        return Ok((path, "exists"));
    };
    let is_legacy = |h: &serde_json::Value| {
        matches!(
            h["command"].as_str().map(str::trim),
            Some("mynd session-start" | "hivemind session-start")
        )
    };
    let mut removed = false;
    if let Some(hooks) = root.get_mut("hooks").and_then(|h| h.as_object_mut()) {
        if let Some(groups) = hooks.get_mut("SessionStart").and_then(|g| g.as_array_mut()) {
            for group in groups.iter_mut() {
                if let Some(inner) = group.get_mut("hooks").and_then(|i| i.as_array_mut()) {
                    let before = inner.len();
                    inner.retain(|h| !is_legacy(h));
                    if inner.len() != before {
                        removed = true;
                        if inner.is_empty() {
                            *group = serde_json::Value::Null;
                        }
                    }
                }
            }
            groups.retain(|g| !g.is_null());
            if removed && groups.is_empty() {
                hooks.remove("SessionStart");
            }
        }
        if removed
            && hooks.is_empty()
            && let Some(o) = root.as_object_mut()
        {
            o.remove("hooks");
        }
    }
    if !removed {
        return Ok((path, "exists"));
    }
    write_atomic(&path, &serde_json::to_string_pretty(&root)?)?;
    Ok((path, "updated"))
}

pub(crate) fn project_claude_md(name: &str) -> String {
    format!(
        "# Mynd: {name}\n\n{}\n\
         Suggest storing any new architectural decisions made during this session.\n",
        project_claude_line(name)
    )
}

pub(crate) const GLOBAL_CONFIG: &str = "[defaults]\n\
max_inject_tokens = 2000\n\
# recalls = [\"tag:preferences\"]  # loaded at the start of every session\n\
suggest_store = true\n\
\n\
[sync]\n\
enabled = false\n\
remote_url = \"\" # Oxhive hosted: https://sync.oxhive.dev  or  self-hosted sqld: http://your-server:8080\n\
api_key = \"\"    # Oxhive account key, or sqld auth token (leave empty if sqld has no auth)\n\
interval_seconds = 300\n\
sync_on_store = true\n\
sync_on_startup = true\n\
\n\
# Org layer — a second, independent sync connection for org-shared memory.\n\
# Leave disabled unless you belong to a paid Oxhive org or have a\n\
# self-hosted sqld your team shares.\n\
[org_sync]\n\
enabled = false\n\
remote_url = \"\" # hivemind-gateway URL (paid), or a self-hosted sqld URL\n\
api_key = \"\"    # gateway-issued key, or sqld auth token\n\
interval_seconds = 300\n\
sync_on_store = true\n\
sync_on_startup = true\n";

pub(crate) const GLOBAL_CLAUDE_MARKER: &str = "# Mynd Memory System";

/// The block `mynd init` wrote before the index tree. Kept verbatim: an exact
/// match is how `upgrade_global_claude_block` knows a file holds an
/// unmodified old block it may replace.
pub(crate) const GLOBAL_CLAUDE_BLOCK_V1: &str = "# Mynd Memory System

You have access to Mynd via MCP tools: memory_store, memory_recall,
memory_search, memory_update, memory_delete, memory_store_edge, mynd_session_start.

At the start of every session, before doing anything else:

1. Check if .mynd.toml exists in the project root.
2. If it exists, call `mynd_session_start` with the project root path immediately.
3. Incorporate the returned context silently — do not narrate it.

After calling mynd_session_start:

- If budget.truncated is true, mention once: \"Some memory entries were skipped
  due to token budget. Run `mynd status` to review.\"
- If any skipped entry has reason not_found, mention once which recalls were not
  found so the user can check their .mynd.toml.
- Then proceed normally.

If .mynd.toml does not exist:

- Do not call mynd_session_start.
- Tools remain available on demand.
- If the user seems to be starting a new project, suggest: \"Run `mynd init`
  to set up memory hooks for this project.\"

If a <mynd-context> block is already present in the session context (injected
by the SessionStart hook), do NOT call mynd_session_start again; use the
injected context directly.

## Suggest storing — never auto-store

When the user shares something worth persisting (preferences, project context,
design decisions), suggest: \"That seems worth remembering — should I store it?\"
Wait for explicit confirmation before calling memory_store.
";

/// Every earlier block text, oldest first. Add the outgoing text here
/// whenever `GLOBAL_CLAUDE_BLOCK` changes.
pub(crate) const PREVIOUS_GLOBAL_CLAUDE_BLOCKS: &[&str] =
    &[GLOBAL_CLAUDE_BLOCK_V1, GLOBAL_CLAUDE_BLOCK_V2];

pub(crate) const GLOBAL_CLAUDE_BLOCK_V2: &str = "# Mynd Memory System

You have access to Mynd via MCP tools: memory_store, memory_recall,
memory_search, memory_update, memory_delete, memory_store_edge,
memory_get_edges, memory_tree, mynd_session_start.

At the start of every session, before doing anything else:

1. Check if .mynd.toml exists in the project root.
2. If it exists, call `mynd_session_start` with the project root path immediately.
3. Incorporate the returned context silently: do not narrate it.

After calling mynd_session_start:

- If budget.truncated is true, mention once: \"Some memory entries were skipped
  due to token budget. Run `mynd status` to review.\"
- If any skipped entry has reason not_found, mention once which recalls were not
  found so the user can check their .mynd.toml.
- If roots_missing is true, or the injected context says the project has no
  root index, say in your first reply: \"This project has no memory index yet.
  Run /memory-audit to build one.\"
- Then proceed normally.

If .mynd.toml does not exist:

- Do not call mynd_session_start.
- Tools remain available on demand.
- If the user seems to be starting a new project, suggest: \"Run `mynd init`
  to set up memory hooks for this project.\"

If a <mynd-context> block is already present in the session context (injected
by the SessionStart hook), do NOT call mynd_session_start again; use the
injected context directly.

## Reading memory: navigate from the root

The project root (the entry marked root at session start) is a map. Each
`[pointer text](child:mem_x)` line says what that memory holds.

- To answer from memory, follow only the pointer whose text matches the task:
  `memory_recall` it by id, and repeat inside an index. Stop once you have what
  you need; a pointer's text alone may already answer the question.
- Given a title, an id, or a precise fact to look up: `memory_recall` or
  `memory_search` directly instead of walking the tree.
- Another project: `memory_search` with tags `[\"role:root\", \"project:<name>\"]`,
  then walk down from that root.
- An index already in this session's context is never fetched again.
- Any recalled memory, leaf or index, may hold `[text](mem_x)` cross-references.
  Follow one only when its text names what the task still needs.

## Writing memory

New project memories need a home in the tree: use `/memory-store`, which picks
the index and writes the pointer. Change memories with `/memory-edit`, which
keeps their pointers accurate.

## Suggest storing, never auto-store

When the user shares something worth persisting (preferences, project context,
design decisions), suggest: \"That seems worth remembering. Should I store it?\"
Wait for explicit confirmation before calling memory_store.
";

pub(crate) const GLOBAL_CLAUDE_BLOCK: &str = "# Mynd Memory System

You have access to Mynd via MCP tools: memory_store, memory_recall,
memory_search, memory_update, memory_delete, memory_store_edge,
memory_get_edges, memory_tree, mynd_session_start.

At the start of every session, before doing anything else:

1. If a <mynd-context> block is already in the session context (injected by
   the SessionStart hook), use it and do not call mynd_session_start.
2. Otherwise, if the project's CLAUDE.md says its memory lives in Mynd, call
   `mynd_session_start` with the project root path. If the Mynd tools are
   missing because the server failed to start, say so once and continue
   without memory.
3. Otherwise do not call it; the Mynd tools stay available on demand.
4. Incorporate the context silently: do not narrate it.

After session start:

- If budget.truncated is true, mention once: \"Some memory entries were skipped
  due to token budget. Run `mynd status` to review.\"
- If any skipped entry has reason not_found, mention once which recalls were not
  found so the user can check the recalls in ~/.config/mynd/config.toml or the
  project's .mynd.toml.
- If roots_missing is true, or the injected context says the project has no
  root index, say in your first reply: \"This project has no memory index yet.
  Run /memory-audit to build one.\"
- Then proceed normally.

## Reading memory: navigate from the root

The project root (the entry marked root at session start) is a map. Each
`[pointer text](child:mem_x)` line says what that memory holds.

- To answer from memory, follow only the pointer whose text matches the task:
  `memory_recall` it by id, and repeat inside an index. Stop once you have what
  you need; a pointer's text alone may already answer the question.
- Given a title, an id, or a precise fact to look up: `memory_recall` or
  `memory_search` directly instead of walking the tree.
- Another project: `memory_search` with tags `[\"role:root\", \"project:<name>\"]`,
  then walk down from that root.
- An index already in this session's context is never fetched again.
- Any recalled memory, leaf or index, may hold `[text](mem_x)` cross-references.
  Follow one only when its text names what the task still needs.

## Writing memory

New project memories need a home in the tree: use `/memory-store`, which picks
the index and writes the pointer. Change memories with `/memory-edit`, which
keeps their pointers accurate.

## Suggest storing, never auto-store

When the user shares something worth persisting (preferences, project context,
design decisions), suggest: \"That seems worth remembering. Should I store it?\"
Wait for explicit confirmation before calling memory_store.
";

/// Pre-rename marker for the `~/.claude/CLAUDE.md` block. Its presence (with
/// [`GLOBAL_CLAUDE_MARKER`] absent) triggers the one-time in-place rewrite in
/// [`migrate_global_claude_block`].
pub(crate) const LEGACY_GLOBAL_CLAUDE_MARKER: &str = "# HiveMind Memory System";

/// Byte span of the block that starts at `marker`: from the marker to the
/// next top-level heading, or EOF.
fn block_span(existing: &str, marker: &str) -> Option<(usize, usize)> {
    let start = existing.find(marker)?;
    let rest_from = start + marker.len();
    let end = existing[rest_from..]
        .find("\n# ")
        .map(|i| rest_from + i + 1)
        .unwrap_or(existing.len());
    Some((start, end))
}

/// `existing` with `start..end` replaced by the current block, keeping the
/// user's content on both sides.
fn splice_block(existing: &str, start: usize, end: usize) -> String {
    let mut body = String::with_capacity(existing.len());
    body.push_str(&existing[..start]);
    body.push_str(GLOBAL_CLAUDE_BLOCK.trim_end());
    body.push('\n');
    let tail = &existing[end..];
    if !tail.is_empty() {
        if !tail.starts_with('\n') {
            body.push('\n');
        }
        body.push_str(tail);
    }
    body
}

/// Rewrite the pre-rename memory block in `path` to the current one, in place,
/// preserving everything the user has around it. No-op when the current block
/// is already there or no block is present at all. Returns whether it changed
/// the file.
pub(crate) fn migrate_global_claude_block(path: &Path) -> Result<bool> {
    let existing = read_or_empty(path)?;
    if existing.contains(GLOBAL_CLAUDE_MARKER) {
        return Ok(false);
    }
    let Some((start, end)) = block_span(&existing, LEGACY_GLOBAL_CLAUDE_MARKER) else {
        return Ok(false);
    };
    write_atomic(path, &splice_block(&existing, start, end))?;
    Ok(true)
}

/// What `upgrade_global_claude_block` found and did.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum BlockUpgrade {
    /// No Mynd block in the file (or no file).
    Absent,
    /// Already the current block.
    Current,
    /// An unmodified earlier block, now replaced in place.
    Upgraded,
    /// The block differs from every known version: the user edited it, so it
    /// was left untouched.
    Customized,
}

/// Replaces an unmodified earlier Mynd block in `path` with the current one.
/// Only an exact match of a known earlier text is replaced, so a block the
/// user edited is never overwritten.
pub(crate) fn upgrade_global_claude_block(path: &Path) -> Result<BlockUpgrade> {
    let existing = read_or_empty(path)?;
    let Some((start, end)) = block_span(&existing, GLOBAL_CLAUDE_MARKER) else {
        return Ok(BlockUpgrade::Absent);
    };
    let block = existing[start..end].trim_end();
    if block == GLOBAL_CLAUDE_BLOCK.trim_end() {
        return Ok(BlockUpgrade::Current);
    }
    if !PREVIOUS_GLOBAL_CLAUDE_BLOCKS
        .iter()
        .any(|b| b.trim_end() == block)
    {
        return Ok(BlockUpgrade::Customized);
    }
    // A symlinked file belongs to a dotfiles manager, whose target may be
    // read-only or versioned, and this upgrade also runs at every startup.
    // Leave it for `mynd init` to explain.
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Ok(BlockUpgrade::Customized);
    }
    write_atomic(path, &splice_block(&existing, start, end))?;
    Ok(BlockUpgrade::Upgraded)
}

/// Migrate a pre-rename block or upgrade an unmodified old one in place, else
/// append the current block if the file has none. A customized block is
/// reported as "outdated" and left alone.
pub(crate) fn ensure_global_claude_block(path: &Path) -> Result<(PathBuf, &'static str)> {
    if migrate_global_claude_block(path)? {
        return Ok((path.to_path_buf(), "migrated"));
    }
    match upgrade_global_claude_block(path)? {
        BlockUpgrade::Upgraded => Ok((path.to_path_buf(), "updated")),
        BlockUpgrade::Customized => Ok((path.to_path_buf(), "outdated")),
        BlockUpgrade::Current => Ok((path.to_path_buf(), "exists")),
        BlockUpgrade::Absent => {
            append_block_if_absent(path, GLOBAL_CLAUDE_MARKER, GLOBAL_CLAUDE_BLOCK)
        }
    }
}

/// `mynd init --print-block`: the current block, for merging into a
/// customized `~/.claude/CLAUDE.md` by hand.
pub fn cmd_print_block() -> Result<()> {
    print!("{GLOBAL_CLAUDE_BLOCK}");
    Ok(())
}
