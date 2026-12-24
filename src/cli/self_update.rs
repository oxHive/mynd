use anyhow::{Context, Result};
use serde_json::json;
use std::path::Path;

use super::common::{block_on, confirm, print_json};
use super::service::{ServiceUnit, restart_service_unit, running_service_units};
use crate::update::{
    BINARY_NAME, GitHubVersionSource, InstallMethod, ScriptOutput, is_newer_than_current,
    run_install_script,
};

/// `mynd update`: check GitHub releases for a newer version. Never installs
/// anything — that's `mynd upgrade`.
pub fn cmd_update(json: bool) -> Result<()> {
    block_on(async move {
        let current = env!("CARGO_PKG_VERSION");
        let release = GitHubVersionSource::new().latest().await?;
        let is_newer = is_newer_than_current(&release.version);
        let method = InstallMethod::detect();
        if json {
            print_json(&json!({
                "current_version": current,
                "latest_version": release.version,
                "available": is_newer,
                "release_url": release.html_url,
                "install_method": method,
                "upgrade_command": method.upgrade_hint(),
            }));
        } else if is_newer {
            println!("update available: v{current} -> v{}", release.version);
            println!("{}", release.html_url);
            println!();
            println!("upgrade with: {}", method.upgrade_hint());
        } else {
            println!("v{current} is up to date (latest: v{})", release.version);
        }
        Ok(())
    })
}

/// `mynd upgrade`: replace this binary with the latest release by re-running
/// the install script, then offer to restart a running background service.
/// Only for script installs: Homebrew and cargo own their binaries, and the
/// install script can't replace a renamed one, so for those this prints how to
/// upgrade instead.
pub fn cmd_upgrade(yes: bool) -> Result<()> {
    // Read before the install script: once it replaces this binary, Linux
    // reports it as "<path> (deleted)" (see `do_update`).
    let exe = std::env::current_exe().context("locating the mynd binary")?;
    cmd_upgrade_with(
        &exe,
        yes,
        confirm,
        running_service_units,
        restart_service_unit,
    )
}

pub(crate) fn cmd_upgrade_with(
    exe: &Path,
    yes: bool,
    mut confirm: impl FnMut(&str, bool) -> Result<bool>,
    running: impl FnOnce(&Path) -> Vec<ServiceUnit>,
    restart: impl FnMut(&ServiceUnit) -> Result<()>,
) -> Result<()> {
    let method = InstallMethod::detect_from(exe);
    let InstallMethod::Script { install_dir } = &method else {
        println!("{}", method.refusal_message());
        return Ok(());
    };

    block_on(async {
        let current = env!("CARGO_PKG_VERSION");
        let release = GitHubVersionSource::new().latest().await?;
        if !is_newer_than_current(&release.version) {
            println!("v{current} is up to date (latest: v{})", release.version);
            return Ok(());
        }
        let prompt = format!(
            "Upgrade mynd v{current} -> v{} in {}?",
            release.version,
            install_dir.display()
        );
        if !confirm(&prompt, yes)? {
            println!("Cancelled.");
            return Ok(());
        }
        run_install_script(install_dir, ScriptOutput::Inherit).await?;
        println!("upgraded to v{}.", release.version);
        // The file the script wrote, which may not be the path mynd runs as.
        let upgraded = install_dir.join(BINARY_NAME);
        println!(
            "{}",
            restart_after_upgrade(
                &release.version,
                yes,
                &running(&upgraded),
                &mut confirm,
                restart
            )?
        );
        Ok(())
    })
}

/// After a successful upgrade: asks to restart the `running` service units
/// and returns the text to print after the prompt. A unit that runs another
/// binary is not offered: its note leads the text instead. A failed restart
/// is reported in that text, not as an error: the upgrade itself is done.
pub(crate) fn restart_after_upgrade(
    version: &str,
    yes: bool,
    running: &[ServiceUnit],
    confirm: impl FnOnce(&str, bool) -> Result<bool>,
    mut restart: impl FnMut(&ServiceUnit) -> Result<()>,
) -> Result<String> {
    if running.is_empty() {
        return Ok(
            "Restart `mynd up` (or the background service) to run the new version.".to_string(),
        );
    }
    let mut lines: Vec<String> = running
        .iter()
        .filter_map(|u| u.other_binary_note.clone())
        .collect();
    let restartable: Vec<&ServiceUnit> = running
        .iter()
        .filter(|u| u.other_binary_note.is_none())
        .collect();
    if restartable.is_empty() {
        return Ok(lines.join("\n"));
    }
    let names: Vec<&str> = restartable.iter().map(|u| u.name).collect();
    let prompt = format!(
        "mynd is running as a background service ({}).\nRestart it now to run v{version}?",
        names.join(", ")
    );
    // A prompt that can't be read counts as "no": the upgrade is already done.
    if !confirm(&prompt, yes).unwrap_or(false) {
        lines.push("not restarted. Restart with:".to_string());
        lines.extend(
            restartable
                .iter()
                .map(|u| format!("  {}", u.restart_command())),
        );
        return Ok(lines.join("\n"));
    }
    lines.extend(restartable.iter().map(|u| match restart(u) {
        Ok(()) => format!("restarted {}", u.name),
        Err(e) => format!(
            "could not restart {}: {e:#}\nrestart it with: {}",
            u.name,
            u.restart_command()
        ),
    }));
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(name: &'static str) -> ServiceUnit {
        ServiceUnit {
            name,
            restart_argv: ["systemctl", "--user", "restart", name]
                .map(String::from)
                .to_vec(),
            other_binary_note: None,
        }
    }

    fn foreign(name: &'static str) -> ServiceUnit {
        ServiceUnit {
            other_binary_note: Some(format!("NOTE {name}")),
            ..unit(name)
        }
    }

    #[test]
    fn units_running_another_binary_get_notes_and_no_prompt() {
        let out = restart_after_upgrade(
            "9.9.9",
            false,
            &[foreign("mynd"), foreign("mynd-matrix")],
            |_, _| panic!("no prompt"),
            |_| panic!("no restart"),
        )
        .unwrap();
        assert_eq!(out, "NOTE mynd\nNOTE mynd-matrix");
    }

    #[test]
    fn mixed_units_offer_only_the_upgraded_ones_and_note_the_rest() {
        let mut prompt = String::new();
        let mut restarted = Vec::new();
        let out = restart_after_upgrade(
            "9.9.9",
            false,
            &[foreign("mynd"), unit("mynd-matrix")],
            |p, _| {
                prompt = p.to_string();
                Ok(true)
            },
            |u| {
                restarted.push(u.name);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(
            prompt,
            "mynd is running as a background service (mynd-matrix).\nRestart it now to run v9.9.9?"
        );
        assert_eq!(restarted, ["mynd-matrix"]);
        assert_eq!(out, "NOTE mynd\nrestarted mynd-matrix");
    }

    #[test]
    fn declined_mixed_restart_lists_only_the_upgraded_units() {
        let out = restart_after_upgrade(
            "9.9.9",
            false,
            &[foreign("mynd"), unit("mynd-matrix")],
            |_, _| Ok(false),
            |_| panic!("declined"),
        )
        .unwrap();
        assert_eq!(
            out,
            "NOTE mynd\nnot restarted. Restart with:\n  systemctl --user restart mynd-matrix"
        );
    }

    #[test]
    fn no_running_service_keeps_the_mynd_up_hint() {
        let out = restart_after_upgrade(
            "9.9.9",
            false,
            &[],
            |_, _| panic!("no prompt"),
            |_| panic!("no restart"),
        )
        .unwrap();
        assert_eq!(
            out,
            "Restart `mynd up` (or the background service) to run the new version."
        );
    }

    #[test]
    fn confirmed_restart_restarts_each_running_unit_in_order() {
        let mut prompt = String::new();
        let mut restarted = Vec::new();
        let out = restart_after_upgrade(
            "9.9.9",
            false,
            &[unit("mynd"), unit("mynd-matrix")],
            |p, _| {
                prompt = p.to_string();
                Ok(true)
            },
            |u| {
                restarted.push(u.name);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(
            prompt,
            "mynd is running as a background service (mynd, mynd-matrix).\nRestart it now to run v9.9.9?"
        );
        assert_eq!(restarted, ["mynd", "mynd-matrix"]);
        assert_eq!(out, "restarted mynd\nrestarted mynd-matrix");
    }

    #[test]
    fn yes_reaches_the_restart_confirm() {
        let mut asked_with = None;
        restart_after_upgrade(
            "9.9.9",
            true,
            &[unit("mynd")],
            |_, yes| {
                asked_with = Some(yes);
                Ok(yes)
            },
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(asked_with, Some(true));
    }

    #[test]
    fn declined_restart_prints_each_command_and_restarts_nothing() {
        let out = restart_after_upgrade(
            "9.9.9",
            false,
            &[unit("mynd"), unit("mynd-matrix")],
            |_, _| Ok(false),
            |_| panic!("declined"),
        )
        .unwrap();
        assert_eq!(
            out,
            "not restarted. Restart with:\n  systemctl --user restart mynd\n  systemctl --user restart mynd-matrix"
        );
    }

    #[test]
    fn unreadable_restart_prompt_counts_as_declined() {
        let out = restart_after_upgrade(
            "9.9.9",
            false,
            &[unit("mynd")],
            |_, _| Err(anyhow::anyhow!("stdin closed")),
            |_| panic!("declined"),
        )
        .unwrap();
        assert_eq!(
            out,
            "not restarted. Restart with:\n  systemctl --user restart mynd"
        );
    }

    #[test]
    fn failed_restart_reports_the_error_and_command_and_continues() {
        let out = restart_after_upgrade(
            "9.9.9",
            false,
            &[unit("mynd"), unit("mynd-matrix")],
            |_, _| Ok(true),
            |u| {
                if u.name == "mynd" {
                    Err(anyhow::anyhow!("unit failed"))
                } else {
                    Ok(())
                }
            },
        )
        .unwrap();
        assert_eq!(
            out,
            "could not restart mynd: unit failed\nrestart it with: systemctl --user restart mynd\nrestarted mynd-matrix"
        );
    }
}
