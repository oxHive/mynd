use anyhow::Result;
use serde_json::Value;

use super::init::{home_dir, write_atomic};

// ── mcp install ───────────────────────────────────────────────────────────────

/// Key the MCP server is registered under in every client's config.
pub(crate) const SERVER_KEY: &str = "mynd";

/// True if a client's JSON config registers Mynd, as an MCP server
/// (`"mynd"`) or a Claude Code plugin (`"mynd@<marketplace>"`). Quoted so a
/// project path like `"/home/me/mynd"` in ~/.claude.json doesn't count.
pub(crate) fn already_registered(haystack: &str) -> bool {
    haystack.contains(&format!("\"{SERVER_KEY}\""))
        || haystack.contains(&format!("\"{SERVER_KEY}@"))
}

pub(crate) fn exe_path() -> String {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.to_str().map(String::from))
        .unwrap_or_else(|| "mynd".to_string());
    homebrew_link(&exe).unwrap_or(exe)
}

/// Homebrew's link to a binary in its Cellar. Linux reports the versioned folder
/// behind the link, and the next `brew upgrade` deletes that folder.
pub(crate) fn homebrew_link(exe: &str) -> Option<String> {
    let (prefix, _) = exe.split_once("/Cellar/")?;
    let link = format!("{prefix}/bin/mynd");
    std::path::Path::new(&link).exists().then_some(link)
}

/// Shown wherever a user still has to register Mynd with a client.
pub const REGISTER_HINT: &str = "Register Mynd with your AI client (once per machine):
  Claude Code:  claude plugin marketplace add oxHive/mynd
                claude plugin install mynd@mynd
  Others:       mynd mcp install <cursor|windsurf|opencode|kimi|codex>";

pub fn cmd_mcp_install(client: &str) -> Result<()> {
    match client {
        "opencode" => install_opencode(),
        "kimi" => install_kimi(),
        "codex" => install_codex(),
        "cursor" => install_cursor(),
        "windsurf" => install_windsurf(),
        other => anyhow::bail!(
            "unknown client \"{other}\"; supported: opencode, kimi, codex, cursor, windsurf\n\
             Claude Code uses the Mynd plugin: claude plugin marketplace add oxHive/mynd, \
             then claude plugin install mynd@mynd"
        ),
    }
}

/// Install the Mynd Claude Code plugin via the `claude` CLI: adds the
/// marketplace, then the plugin. Re-running either step is harmless.
pub(crate) fn install_claude_plugin() -> Result<()> {
    for args in [
        &["plugin", "marketplace", "add", "oxHive/mynd"][..],
        &["plugin", "install", "mynd@mynd"][..],
    ] {
        let status = std::process::Command::new("claude")
            .args(args)
            .status()
            .map_err(|e| anyhow::anyhow!("could not run the claude CLI: {e}"))?;
        if !status.success() {
            anyhow::bail!("`claude {}` failed", args.join(" "));
        }
    }
    println!("Mynd plugin installed for Claude Code.");
    Ok(())
}

/// True for an entry OpenCode accepts, unless it runs a binary that is gone.
fn opencode_entry_works(entry: &Value) -> bool {
    match entry["type"].as_str() {
        Some("remote") => entry["url"].is_string(),
        Some("local") => entry["command"].as_array().is_some_and(|command| {
            command.iter().all(Value::is_string)
                && command.first().and_then(Value::as_str).is_some_and(|bin| {
                    let bin = std::path::Path::new(bin);
                    !bin.is_absolute() || bin.exists()
                })
        }),
        _ => false,
    }
}

fn install_opencode() -> Result<()> {
    // Always the config file: `opencode mcp add` only works interactively.
    // OpenCode merges this file with an `opencode.jsonc` next to it.
    let config_dir = crate::config::xdg_config_home()
        .unwrap_or_else(|| home_dir().join(".config"))
        .join("opencode");
    let config_path = config_dir.join("opencode.json");
    let kept = std::fs::read_to_string(&config_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .map(|mut root| root["mcp"][SERVER_KEY].take())
        .filter(opencode_entry_works);
    let keeps_entry = kept.is_some();
    let mut entry =
        kept.unwrap_or_else(|| serde_json::json!({ "type": "local", "command": [exe_path()] }));
    entry["enabled"] = Value::Bool(true); // installing turns the server on
    upsert_json_mcp(&config_path, SERVER_KEY, entry)?;
    println!("Written to {}", config_path.display());
    if keeps_entry {
        println!(
            "Kept your existing \"{SERVER_KEY}\" entry. \
             To replace it with this binary, delete it and run this again."
        );
    }
    if std::fs::read_to_string(&config_path).is_ok_and(|s| s.contains("\"hivemind\"")) {
        println!(
            "Delete the old \"hivemind\" entry from that file: \
             OpenCode rejects the whole config if its \"command\" is not a list."
        );
    }
    let jsonc = config_dir.join("opencode.jsonc");
    if std::fs::read_to_string(&jsonc).is_ok_and(|s| already_registered(&s)) {
        println!(
            "{} also has a \"{SERVER_KEY}\" entry, and OpenCode uses that one. \
             Remove it, or check that its \"command\" is a list: [\"mynd\"]",
            jsonc.display()
        );
    }
    println!("Mynd registered with OpenCode.");
    println!();
    println!("Next steps:");
    println!("  1. Open a new OpenCode session");
    Ok(())
}

fn install_kimi() -> Result<()> {
    let cli_available = std::process::Command::new("kimi")
        .arg("--version")
        .output()
        .is_ok();

    let exe = exe_path();
    if cli_available {
        let list_out = std::process::Command::new("kimi")
            .args(["mcp", "list"])
            .output()?;
        let listed = String::from_utf8_lossy(&list_out.stdout).into_owned();
        if listed.contains(SERVER_KEY) {
            println!("Mynd is already registered with Kimi.");
            println!("Open a new Kimi session to use it.");
            return Ok(());
        }
        let status = std::process::Command::new("kimi")
            .args(["mcp", "add", SERVER_KEY, &exe])
            .status()?;
        if !status.success() {
            anyhow::bail!("kimi mcp add failed. Check `kimi mcp list`");
        }
    } else {
        let config_path = home_dir().join(".kimi").join("mcp.json");
        upsert_json_mcp(
            &config_path,
            SERVER_KEY,
            serde_json::json!({ "command": exe, "args": [] }),
        )?;
        println!("Written to {}", config_path.display());
    }

    println!("Mynd registered with Kimi Code CLI.");
    println!();
    println!("Next steps:");
    println!("  1. Open a new Kimi session");
    Ok(())
}

/// Escape a string for use inside a basic (double-quoted) TOML string.
pub(crate) fn toml_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn install_codex() -> Result<()> {
    let config_path = home_dir().join(".codex").join("config.toml");
    std::fs::create_dir_all(config_path.parent().unwrap())?;

    let existing = std::fs::read_to_string(&config_path).unwrap_or_default();
    if existing.contains("[mcp_servers.mynd]") {
        println!("Mynd is already registered with Codex CLI.");
        println!("Open a new Codex session to use it.");
        return Ok(());
    }

    let block = format!(
        "\n[mcp_servers.mynd]\ncommand = \"{}\"\nargs = []\n",
        toml_escape(&exe_path())
    );
    let new_content = format!("{}{}", existing.trim_end(), block);
    std::fs::write(&config_path, new_content)?;
    println!("Written to {}", config_path.display());

    println!("Mynd registered with OpenAI Codex CLI.");
    println!();
    println!("Next steps:");
    println!("  1. Open a new Codex session");
    Ok(())
}

fn install_cursor() -> Result<()> {
    let config_path = home_dir().join(".cursor").join("mcp.json");
    upsert_json_mcp(
        &config_path,
        SERVER_KEY,
        serde_json::json!({ "command": exe_path(), "args": [] }),
    )?;
    println!("Written to {}", config_path.display());
    println!("Mynd registered with Cursor.");
    println!();
    println!("Next steps:");
    println!("  1. Restart Cursor completely for the change to take effect");
    Ok(())
}

fn install_windsurf() -> Result<()> {
    let config_path = home_dir()
        .join(".codeium")
        .join("windsurf")
        .join("mcp_config.json");
    upsert_json_mcp(
        &config_path,
        SERVER_KEY,
        serde_json::json!({ "command": exe_path(), "args": [] }),
    )?;
    println!("Written to {}", config_path.display());
    println!("Mynd registered with Windsurf.");
    println!();
    println!("Next steps:");
    println!("  1. Restart Windsurf for the change to take effect");
    Ok(())
}

/// Read an mcpServers-style JSON config, insert or update the named server entry, write back.
/// An update keeps what the user added to the entry, such as environment variables.
/// Creates the file and parent directories if absent. A file it can't edit (comments,
/// a syntax error, an unexpected shape) is left as it is; the error shows the entry to add.
pub(crate) fn upsert_json_mcp(path: &std::path::Path, name: &str, entry: Value) -> Result<()> {
    std::fs::create_dir_all(path.parent().unwrap())?;

    let raw = if path.exists() {
        std::fs::read_to_string(path)?
    } else {
        String::new()
    };
    let parsed = if raw.trim().is_empty() {
        Ok(serde_json::json!({}))
    } else {
        serde_json::from_str::<Value>(&raw)
    };

    // OpenCode uses {"mcp": {...}}; all other clients use {"mcpServers": {...}}.
    // Detect from existing file structure; fall back based on whether entry has "type" field.
    let has_mcp = parsed.as_ref().is_ok_and(|root| root.get("mcp").is_some());
    let servers_key = if has_mcp || entry.get("type").is_some() {
        "mcp"
    } else {
        "mcpServers"
    };

    let by_hand = |reason: String| {
        let snippet = serde_json::json!({ servers_key: { name: &entry } });
        anyhow::anyhow!(
            "{} was not changed: {reason}\n\
             Merge this into it by hand, replacing any old \"{name}\" entry:\n{snippet:#}",
            path.display()
        )
    };
    let mut root = parsed.map_err(|e| by_hand(format!("it has comments or invalid JSON ({e})")))?;
    let servers = root
        .as_object_mut()
        .map(|root| {
            root.entry(servers_key)
                .or_insert_with(|| serde_json::json!({}))
        })
        .and_then(|servers| servers.as_object_mut())
        .ok_or_else(|| by_hand(format!("it has no \"{servers_key}\" object to add to")))?;
    match (servers.get_mut(name), entry) {
        // An entry without a `command` is a remote server: nothing in it fits a local one.
        (Some(Value::Object(old)), Value::Object(new)) if old.contains_key("command") => {
            old.remove("args"); // OpenCode has none; the other clients' entries bring their own
            old.remove("disabled"); // installing turns the server on
            old.extend(new);
        }
        (_, entry) => {
            servers.insert(name.to_string(), entry);
        }
    }

    write_atomic(path, &serde_json::to_string_pretty(&root)?)
}
