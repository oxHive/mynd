use super::init::home_dir;
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

// ── service management ────────────────────────────────────────────────────────
// Unit / agent names carry the `mynd` name (launchd labels use reverse-DNS of
// oxhive.dev).
//
// Structured the same way as wardn's `service` module: each unit-level
// operation is a pure function returning `Result<String>` — a hard error on
// a real failure (`run_ok`), a composed human-readable message on success —
// and the `cmd_service_*` entry points below print the composed result once,
// instead of the individual steps printing (or warning) as they go.

#[cfg(target_os = "linux")]
const CURRENT_UNIT: &str = "mynd";
#[cfg(target_os = "linux")]
const CURRENT_MATRIX_UNIT: &str = "mynd-matrix";
#[cfg(target_os = "linux")]
const CURRENT_DISCORD_UNIT: &str = "mynd-discord";

pub fn cmd_service_install(
    dashboard: bool,
    matrix: bool,
    hive: bool,
    discord: bool,
    no_linger: bool,
) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let _ = no_linger; // launchd has no linger equivalent — see service_install_macos.
        println!(
            "{}",
            service_install_macos(dashboard, matrix, hive, discord)?
        );
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        println!(
            "{}",
            service_install_linux(dashboard, matrix, hive, discord, !no_linger)?
        );
        Ok(())
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (dashboard, matrix, hive, discord, no_linger);
        bail!("mynd service install is only supported on Linux and macOS");
    }
}

pub fn cmd_service_uninstall() -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        println!("{}", service_uninstall_macos()?);
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        println!("{}", service_uninstall_linux()?);
        Ok(())
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    bail!("mynd service uninstall is only supported on Linux and macOS");
}

pub fn cmd_service_status() -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        println!("{}", service_status_macos()?);
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        println!("{}", service_status_linux()?);
        Ok(())
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    bail!("mynd service status is only supported on Linux and macOS");
}

pub fn cmd_service_restart() -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        println!("{}", service_restart_macos(run_argv)?);
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        println!("{}", service_restart_linux(run_argv)?);
        Ok(())
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    bail!("mynd service restart is only supported on Linux and macOS");
}

// ── shared helpers ──────────────────────────────────────────────────────────

/// Runs `cmd`, hard-failing with its stderr on a non-zero exit — ported from
/// wardn's `service::run_ok` so a failed `systemctl`/`launchctl` call aborts
/// the command instead of printing a warning and silently continuing.
#[allow(dead_code)]
fn run_ok(cmd: &mut Command) -> Result<()> {
    let program = format!("{cmd:?}");
    let output = cmd.output().with_context(|| format!("running {program}"))?;
    if !output.status.success() {
        bail!(
            "{program} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

#[allow(dead_code)]
fn command_stdout(cmd: &mut Command) -> Option<String> {
    let text = cmd
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())?;
    (!text.is_empty()).then_some(text)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
const NO_SERVICE_INSTALLED: &str = "no mynd service is installed; run `mynd service install`";

/// The real command runner for `mynd service restart`; tests pass a fake.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn run_argv(argv: &[&str]) -> Result<()> {
    run_ok(Command::new(argv[0]).args(&argv[1..]))
}

/// Restarts each unit with `restart`, carrying on past a failure. `report`
/// holds the lines so far; any failure turns the whole report into an error
/// so the command exits non-zero.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn restart_each(
    units: &[&'static str],
    mut report: Vec<String>,
    mut restart: impl FnMut(&str) -> Result<()>,
) -> Result<String> {
    let mut failed = Vec::new();
    for &unit in units {
        match restart(unit) {
            Ok(()) => report.push(format!("Restarted {unit}.")),
            Err(e) => {
                report.push(format!("Could not restart {unit}: {e:#}"));
                failed.push(unit);
            }
        }
    }
    if !failed.is_empty() {
        bail!(
            "could not restart {}\n{}",
            failed.join(", "),
            report.join("\n")
        );
    }
    Ok(report.join("\n"))
}

// ── did it start? ─────────────────────────────────────────────────────────────
// systemd and launchd report success once the process exists, even if it exits
// a moment later, say because its port is taken. So install waits for the
// daemon's own pidfile, which it writes once it is up.

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[derive(Debug, PartialEq, Eq)]
enum StartCheck {
    Ready,
    /// It kept running, but its pidfile did not show up where we look, e.g.
    /// because the service has another `XDG_DATA_HOME` than this shell.
    Unconfirmed,
    Down,
}

/// Well under systemd's `RestartSec=5`, so a crash is seen before the restart.
#[cfg(any(target_os = "linux", target_os = "macos"))]
const START_CHECK_PAUSE: std::time::Duration = std::time::Duration::from_millis(200);
#[cfg(any(target_os = "linux", target_os = "macos"))]
const START_CHECK_SECONDS: usize = 15;

/// Watches a just started service for up to `checks` looks. `pid` is its
/// current PID, `None` while it is not running.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn wait_for_start(
    mut pid: impl FnMut() -> Option<u32>,
    ready: impl Fn(u32) -> bool,
    mut pause: impl FnMut(),
    checks: usize,
) -> StartCheck {
    let mut first = None;
    for i in 0..checks {
        if i > 0 {
            pause();
        }
        let now = pid();
        if first.is_some() && now != first {
            return StartCheck::Down;
        }
        first = now;
        if now.is_some_and(&ready) {
            return StartCheck::Ready;
        }
    }
    match first {
        Some(_) => StartCheck::Unconfirmed,
        None => StartCheck::Down,
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn pidfile_holds(path: &Path, pid: u32) -> bool {
    std::fs::read_to_string(path).is_ok_and(|s| s.trim().parse() == Ok(pid))
}

/// What install says about one unit; `Err` if it did not stay up. That is not
/// a reason to stop: the other units and linger still get set up.
#[cfg(any(target_os = "linux", target_os = "macos"))]
type Unit = std::result::Result<String, String>;

/// Install's whole output: an error, failures first, if any unit is down.
/// `rest` only makes sense when all are up.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn install_report(units: Vec<Unit>, login_note: &str, rest: Vec<String>) -> Result<String> {
    let (mut up, mut down) = (Vec::new(), Vec::new());
    for unit in units {
        match unit {
            Ok(message) => up.push(message),
            Err(message) => down.push(message),
        }
    }
    if !down.is_empty() {
        up.push(login_note.to_string());
        bail!(
            "{}\n\nThe rest of the install:\n{}",
            down.join("\n\n"),
            up.join("\n")
        );
    }
    up.push("\nMynd will now start automatically on login.".to_string());
    up.push(login_note.to_string());
    up.extend(rest);
    Ok(up.join("\n"))
}

/// Install's message for `unit`, or the error when it did not stay up.
/// `installed` is the first part of the message, `logs` says where the log is
/// and `tail` is its end.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn start_report(
    check: StartCheck,
    installed: &str,
    unit: &str,
    logs: &str,
    tail: Option<&str>,
) -> Unit {
    match check {
        StartCheck::Ready => Ok(format!(
            "{installed} and started it (enabled to run on login)."
        )),
        StartCheck::Unconfirmed => Ok(format!(
            "{installed} (enabled to run on login). {unit} is running, but could not be \
             confirmed as ready after {START_CHECK_SECONDS} seconds. Check its log: {logs}"
        )),
        StartCheck::Down => {
            let tail = tail
                .map(|t| format!("Last log lines:\n{t}\n\n"))
                .unwrap_or_default();
            Err(format!(
                "{installed}, but {unit} did not stay up.\n\
                 {tail}See the full log: {logs}\n\
                 It stays installed and keeps trying to start. Fix the problem and run \
                 `mynd service install` again, or remove it with `mynd service uninstall`."
            ))
        }
    }
}

/// Waits for `unit`, whose PID `pid` reads, and reports how it went.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn check_started(
    unit: &str,
    pidfile: &Path,
    installed: &str,
    logs: &str,
    pid: impl FnMut() -> Option<u32>,
    tail: &mut Command,
) -> Unit {
    let check = wait_for_start(
        pid,
        |pid| pidfile_holds(pidfile, pid),
        || std::thread::sleep(START_CHECK_PAUSE),
        START_CHECK_SECONDS * 1000 / START_CHECK_PAUSE.as_millis() as usize,
    );
    let tail = match check {
        StartCheck::Down => command_stdout(tail),
        _ => None,
    };
    start_report(check, installed, unit, logs, tail.as_deref())
}

// ── Linux / systemd user unit ─────────────────────────────────────────────────

#[cfg(target_os = "linux")]
fn systemd_unit_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"))
        .join("systemd")
        .join("user")
}

#[cfg(target_os = "linux")]
fn systemd_unit_path(unit_name: &str) -> PathBuf {
    systemd_unit_dir().join(format!("{unit_name}.service"))
}

/// Quotes `s` as one word of a unit file setting. `$` stays single: systemd
/// expands no variables in the binary path or in `Environment=`, and `$$`
/// there would not turn back into `$`. systemd ends a line at `\n` and at
/// `\r`, and drops a setting whose quote is still open there.
#[cfg(target_os = "linux")]
fn systemd_quote(s: &str) -> String {
    let escaped = s
        .replace('\\', r"\\")
        .replace('"', "\\\"")
        .replace('%', "%%")
        .replace('\n', r"\n")
        .replace('\r', r"\r");
    format!("\"{escaped}\"")
}

#[cfg(target_os = "linux")]
fn systemd_unit_content(description: &str, exe: &Path, exec_args: &[&str]) -> String {
    let mut exec = systemd_quote(&exe.display().to_string());
    for arg in exec_args {
        exec.push(' ');
        exec.push_str(arg);
    }
    // Carry over the installing shell's PATH — systemd user services start
    // with a bare PATH that omits ~/.cargo/bin, ~/.local/bin, etc., which
    // breaks self-update (it shells out to `sh`) and any other
    // subprocess the daemon spawns by name.
    let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into());
    let path_env = systemd_quote(&format!("PATH={path}"));
    format!(
        "[Unit]\n\
         Description={description}\n\
         After=network.target\n\
         \n\
         [Service]\n\
         Type=simple\n\
         Environment={path_env}\n\
         ExecStart={exec}\n\
         Restart=on-failure\n\
         RestartSec=5\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n"
    )
}

/// The binary on a unit file's `ExecStart=` line, with `systemd_quote` undone.
/// Units from versions that did not quote the path stay on disk until
/// `mynd service install` runs again. There the path comes unquoted before the
/// args, and no arg contains `/`, so it ends at the first space after its
/// last `/`.
#[cfg(target_os = "linux")]
fn systemd_unit_exe(unit: &str) -> Option<PathBuf> {
    let exec = unit.lines().find_map(|l| l.strip_prefix("ExecStart="))?;
    if let Some(quoted) = exec.strip_prefix('"') {
        let mut path = String::new();
        let mut chars = quoted.chars();
        loop {
            match chars.next()? {
                '"' => return Some(PathBuf::from(path)),
                // `\x` is `x` and `%%` is `%`: keep the second character.
                '\\' | '%' => path.push(chars.next()?),
                c => path.push(c),
            }
        }
    }
    if !exec.starts_with('/') {
        return None;
    }
    let name_start = exec.rfind('/')?;
    let end = exec[name_start..]
        .find(' ')
        .map_or(exec.len(), |i| name_start + i);
    Some(PathBuf::from(&exec[..end]))
}

/// The major version in `systemctl --version` ("systemd 262 (262.2-1.fc45)").
#[cfg(target_os = "linux")]
fn systemd_version() -> Option<u32> {
    command_stdout(Command::new("systemctl").arg("--version"))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}

/// systemd refuses these characters in the binary path even when escaped
/// ("Executable path contains special characters"). Versions before 261 do run
/// a path with `*`, `?` or `[`; an unknown `version` counts as a newer one.
#[cfg(target_os = "linux")]
fn check_systemd_exe(exe: &Path, version: Option<u32>) -> Result<()> {
    let path = exe.display().to_string();
    let refused = if version.is_some_and(|v| v < 261) {
        "\"'\\"
    } else {
        "\"'\\*?["
    };
    if path.contains(|c: char| refused.contains(c) || c.is_ascii_control()) {
        bail!(
            "systemd can't run a binary whose path contains a quote, a backslash, *, ?, [ or a control character: {path}\n\
             Move mynd to another directory, then run `mynd service install` again."
        );
    }
    Ok(())
}

/// The PID in `systemctl show -p MainPID --value`, which is 0 while the unit
/// is not running.
#[cfg(target_os = "linux")]
fn systemd_main_pid(show: &str) -> Option<u32> {
    show.trim().parse().ok().filter(|&pid| pid != 0)
}

#[cfg(target_os = "linux")]
fn check_started_linux(unit_name: &str, pidfile: &Path, installed: &str) -> Unit {
    check_started(
        unit_name,
        pidfile,
        installed,
        &format!("journalctl --user -u {unit_name}"),
        || {
            let show = ["--user", "show", unit_name, "-p", "MainPID", "--value"];
            systemd_main_pid(&command_stdout(Command::new("systemctl").args(show))?)
        },
        Command::new("journalctl").args([
            "--user",
            "-u",
            unit_name,
            "-n",
            "10",
            "--no-pager",
            "-o",
            "cat",
        ]),
    )
}

#[cfg(target_os = "linux")]
fn service_install_unit_linux(
    unit_name: &str,
    description: &str,
    exec_args: &[&str],
    pidfile: &Path,
) -> Result<Unit> {
    let exe = std::env::current_exe().context("locating the mynd binary")?;
    check_systemd_exe(&exe, systemd_version())?;
    let unit = systemd_unit_content(description, &exe, exec_args);

    let unit_path = systemd_unit_path(unit_name);
    if let Some(parent) = unit_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    std::fs::write(&unit_path, &unit)
        .with_context(|| format!("writing {}", unit_path.display()))?;

    run_ok(Command::new("systemctl").args(["--user", "daemon-reload"]))?;
    run_ok(Command::new("systemctl").args(["--user", "enable", "--now", unit_name]))?;
    // `enable --now` only starts the unit if it wasn't already running, so a
    // reinstall (e.g. after `--dashboard` changed) needs an explicit restart
    // to pick up the rewritten ExecStart/Environment lines.
    run_ok(Command::new("systemctl").args(["--user", "restart", unit_name]))?;

    Ok(check_started_linux(
        unit_name,
        pidfile,
        &format!("Installed {}", unit_path.display()),
    ))
}

#[cfg(target_os = "linux")]
fn service_uninstall_unit_linux(unit_name: &str) -> Result<String> {
    let unit_path = systemd_unit_path(unit_name);
    if !unit_path.exists() {
        return Ok(format!(
            "{} is not installed — nothing to do",
            unit_path.display()
        ));
    }
    // Best-effort: an already-stopped or half-broken unit shouldn't block
    // removing its file.
    let _ = Command::new("systemctl")
        .args(["--user", "disable", "--now", unit_name])
        .output();
    std::fs::remove_file(&unit_path)
        .with_context(|| format!("removing {}", unit_path.display()))?;
    let _ = Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .output();
    Ok(format!("Stopped and removed {}", unit_path.display()))
}

#[cfg(target_os = "linux")]
fn service_status_unit_linux(unit_name: &str) -> Result<String> {
    let unit_path = systemd_unit_path(unit_name);
    if !unit_path.exists() {
        return Ok(format!(
            "{unit_name}: not installed (expected {})",
            unit_path.display()
        ));
    }
    let enabled =
        command_stdout(Command::new("systemctl").args(["--user", "is-enabled", unit_name]));
    let active = command_stdout(Command::new("systemctl").args(["--user", "is-active", unit_name]));
    Ok(format!(
        "{unit_name}: installed ({}) — enabled={} active={}",
        unit_path.display(),
        enabled.as_deref().unwrap_or("unknown"),
        active.as_deref().unwrap_or("unknown"),
    ))
}

/// Whether `loginctl enable-linger` ran, and how it went — mirrors wardn's
/// `service::LingerOutcome`, kept the same shape across both products since
/// the underlying systemd behavior (and the message a user reads) is
/// identical.
#[cfg(target_os = "linux")]
enum LingerOutcome {
    Skipped,
    Enabled,
    Failed(String),
}

/// `WantedBy=default.target` alone only starts a systemd --user unit when
/// this user logs in — a `systemd --user` manager doesn't run at boot
/// unless lingering is on. Without it, a headless box that reboots stays
/// down until someone logs in again.
#[cfg(target_os = "linux")]
fn enable_linger_now() -> LingerOutcome {
    match std::process::Command::new("loginctl")
        .arg("enable-linger")
        .output()
    {
        Ok(out) if out.status.success() => LingerOutcome::Enabled,
        Ok(out) => LingerOutcome::Failed(String::from_utf8_lossy(&out.stderr).trim().to_string()),
        Err(e) => LingerOutcome::Failed(e.to_string()),
    }
}

#[cfg(target_os = "linux")]
fn linger_note(outcome: &LingerOutcome) -> String {
    match outcome {
        LingerOutcome::Enabled => {
            "Linger enabled — this also starts the service at boot, without needing a login."
                .to_string()
        }
        LingerOutcome::Skipped => {
            "Linger not enabled (--no-linger) — the service starts on login, not at boot. \
             Enable it later with `loginctl enable-linger $USER`."
                .to_string()
        }
        LingerOutcome::Failed(err) => format!(
            "Could not enable linger automatically ({err}) — the service still starts on \
             login, but not at boot until you run `loginctl enable-linger $USER` yourself."
        ),
    }
}

#[cfg(target_os = "linux")]
fn linger_status_line() -> String {
    let username = std::process::Command::new("whoami")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty());
    let linger = username.and_then(|user| {
        std::process::Command::new("loginctl")
            .args(["show-user", "--value", "-p", "Linger", &user])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    });
    match linger.as_deref() {
        Some("yes") => {
            "linger: enabled — this service also starts at boot, without needing a login"
                .to_string()
        }
        Some("no") => "linger: disabled — starts on login only (`loginctl enable-linger $USER` \
                        to also start at boot)"
            .to_string(),
        _ => "linger: unknown".to_string(),
    }
}

#[cfg(target_os = "linux")]
fn service_install_linux(
    dashboard: bool,
    matrix: bool,
    hive: bool,
    discord: bool,
    enable_linger: bool,
) -> Result<String> {
    let (args, desc): (&[&str], &str) = if dashboard {
        (&["up"], "Mynd server (API + dashboard)")
    } else {
        (&["up", "--headless"], "Mynd server (API only)")
    };
    let mut units = vec![service_install_unit_linux(
        CURRENT_UNIT,
        desc,
        args,
        &crate::db::up_pidfile_path(),
    )?];

    if matrix {
        let configured = crate::config::load_matrix_settings(&crate::config::global_config_path())
            .ok()
            .flatten()
            .is_some();
        if !configured {
            bail!(
                "--matrix was passed but Matrix is not configured.\n\
                 Run `mynd matrix login` first, then re-run `mynd service install --matrix`."
            );
        }
        units.push(service_install_unit_linux(
            CURRENT_MATRIX_UNIT,
            "Mynd Matrix chat bot",
            &["matrix", "run"],
            &crate::db::matrix_pidfile_path(),
        )?);
    }

    if hive {
        let configured = crate::config::load_server_settings(&crate::config::global_config_path())
            .map(|s| s.hive.enabled)
            .unwrap_or(false);
        if !configured {
            bail!(
                "--hive was passed but Hive Mode is not enabled.\n\
                 Set [hive] enabled = true in ~/.config/mynd/config.toml first, \
                 then re-run `mynd service install --hive`."
            );
        }
        // Hive sync runs inside the main `mynd up` process (unlike the Matrix
        // bot, which is a wholly separate daemon) -- no separate systemd unit to
        // install here. This block exists purely as the same fail-fast precondition
        // check the --matrix flag already does, for consistency.
    }

    if discord {
        let configured = crate::config::load_discord_settings(&crate::config::global_config_path())
            .ok()
            .flatten()
            .is_some();
        if !configured {
            bail!(
                "--discord was passed but Discord is not configured.\n\
                 Run `mynd discord login` first, then re-run `mynd service install --discord`."
            );
        }
        units.push(service_install_unit_linux(
            CURRENT_DISCORD_UNIT,
            "Mynd Discord chat bot",
            &["discord", "run"],
            &crate::db::discord_pidfile_path(),
        )?);
    }

    let linger = if enable_linger {
        enable_linger_now()
    } else {
        LingerOutcome::Skipped
    };

    let mut messages = Vec::new();
    if dashboard {
        let port = crate::config::load_server_settings(&crate::config::global_config_path())
            .map(|s| s.dashboard_port)
            .unwrap_or(3457);
        messages.push(format!("Dashboard: http://127.0.0.1:{port}"));
    }
    if matrix || hive || discord {
        messages.push(String::new());
        messages.push(
            "Note: Hive/Matrix/Discord store a secret in the OS keyring. On a headless \
             box with no D-Bus secret service, Mynd falls back to the Linux kernel keyring \
             automatically, but that fallback doesn't survive a reboot -- see the README's \
             \"A background service on a headless box keeps restarting\" section."
                .to_string(),
        );
    }
    messages.push("Check on it any time with `mynd service status`.".to_string());

    install_report(units, &linger_note(&linger), messages)
}

#[cfg(target_os = "linux")]
fn service_uninstall_linux() -> Result<String> {
    let messages = [
        service_uninstall_unit_linux(CURRENT_UNIT)?,
        service_uninstall_unit_linux(CURRENT_MATRIX_UNIT)?,
        service_uninstall_unit_linux(CURRENT_DISCORD_UNIT)?,
    ];
    Ok(messages.join("\n"))
}

/// `mynd service restart`: reload the unit files once, then restart every
/// installed unit, stopped ones included.
#[cfg(target_os = "linux")]
fn service_restart_linux(mut run: impl FnMut(&[&str]) -> Result<()>) -> Result<String> {
    let installed: Vec<&'static str> = [CURRENT_UNIT, CURRENT_MATRIX_UNIT, CURRENT_DISCORD_UNIT]
        .into_iter()
        .filter(|unit| systemd_unit_path(unit).exists())
        .collect();
    if installed.is_empty() {
        bail!("{NO_SERVICE_INSTALLED}");
    }
    run(&["systemctl", "--user", "daemon-reload"]).context("reloading systemd user units")?;
    restart_each(
        &installed,
        vec!["Reloaded systemd user units.".to_string()],
        |unit| run(&["systemctl", "--user", "restart", unit]),
    )
}

#[cfg(target_os = "linux")]
fn service_status_linux() -> Result<String> {
    let mut messages = vec![
        service_status_unit_linux(CURRENT_UNIT)?,
        service_status_unit_linux(CURRENT_MATRIX_UNIT)?,
        service_status_unit_linux(CURRENT_DISCORD_UNIT)?,
    ];
    messages.push(linger_status_line());
    Ok(messages.join("\n"))
}

#[cfg(all(test, target_os = "linux"))]
mod matrix_service_tests {
    use super::*;

    #[test]
    fn systemd_unit_content_for_matrix_names_the_unit_and_subcommand() {
        let content = systemd_unit_content(
            "Mynd Matrix chat bot",
            &std::path::PathBuf::from("/usr/local/bin/mynd"),
            &["matrix", "run"],
        );
        assert!(content.contains("Description=Mynd Matrix chat bot"));
        assert!(content.contains(r#"ExecStart="/usr/local/bin/mynd" matrix run"#));
        assert!(content.contains("WantedBy=default.target"));
    }

    #[test]
    fn systemd_unit_content_for_discord_names_the_unit_and_subcommand() {
        let content = systemd_unit_content(
            "Mynd Discord chat bot",
            &std::path::PathBuf::from("/usr/local/bin/mynd"),
            &["discord", "run"],
        );
        assert!(content.contains("Description=Mynd Discord chat bot"));
        assert!(content.contains(r#"ExecStart="/usr/local/bin/mynd" discord run"#));
        assert!(content.contains("WantedBy=default.target"));
    }

    #[test]
    fn systemd_unit_content_for_up_matches_existing_bare_invocation() {
        // Preserves exact current behavior: the `up` unit has always run the
        // bare binary (stdio MCP mode), zero args — not `up --headless` as
        // one might expect. Not this task's job to change that; just don't
        // silently break it while adding the parameterization.
        let content = systemd_unit_content(
            "Mynd MCP memory server",
            &std::path::PathBuf::from("/usr/local/bin/mynd"),
            &[],
        );
        assert!(content.contains("ExecStart=\"/usr/local/bin/mynd\"\n"));
    }

    #[test]
    fn systemd_unit_content_quotes_the_path_and_env() {
        let mut env = crate::test_env_lock::lock_env();
        // Keep the real entries: other tests look up programs without the lock.
        let real = std::env::var("PATH").unwrap();
        env.set(
            "PATH",
            format!(r#"/home/John Smith/bin:/100%h:/a"b:/c\d:{real}"#),
        );
        let content =
            systemd_unit_content("d", Path::new("/home/John Smith/100%h/$x/mynd"), &["up"]);
        assert!(
            content.contains("ExecStart=\"/home/John Smith/100%%h/$x/mynd\" up\n"),
            "{content}"
        );
        assert!(
            content.contains(r#"Environment="PATH=/home/John Smith/bin:/100%%h:/a\"b:/c\\d:"#),
            "{content}"
        );
    }

    #[test]
    fn check_systemd_exe_refuses_what_systemd_cannot_run() {
        for bad in [
            "/a\"b/mynd",
            "/a'b/mynd",
            "/a\\b/mynd",
            "/a\nb/mynd",
            "/a*b/mynd",
            "/a?b/mynd",
            "/[a]/mynd",
        ] {
            let err = check_systemd_exe(Path::new(bad), Some(261))
                .unwrap_err()
                .to_string();
            assert!(err.contains(bad), "{err}");
            assert!(err.contains("mynd service install"), "{err}");
        }
        for ok in ["/usr/local/bin/mynd", "/home/John Smith/100%/$x/mynd"] {
            check_systemd_exe(Path::new(ok), Some(261)).unwrap();
        }
    }

    #[test]
    fn check_systemd_exe_allows_globs_before_systemd_261() {
        for path in ["/a*b/mynd", "/a?b/mynd", "/[a]/mynd"] {
            check_systemd_exe(Path::new(path), Some(260)).unwrap();
            check_systemd_exe(Path::new(path), None).unwrap_err();
        }
        check_systemd_exe(Path::new("/a'b/mynd"), Some(260)).unwrap_err();
    }

    #[test]
    fn systemd_quote_keeps_line_breaks_inside_the_quotes() {
        assert_eq!(systemd_quote("PATH=/a:\n/b\r"), r#""PATH=/a:\n/b\r""#);
    }

    /// A throwaway unit in the runtime dir, away from the user's own units.
    struct TestUnit {
        name: String,
        file: PathBuf,
    }

    impl Drop for TestUnit {
        fn drop(&mut self) {
            let systemctl = |verb| {
                let _ = Command::new("systemctl")
                    .args(["--user", verb, &self.name])
                    .output();
            };
            systemctl("stop");
            let _ = std::fs::remove_file(&self.file);
            systemctl("reset-failed");
        }
    }

    #[test]
    #[ignore = "needs a running systemd user manager"]
    fn unit_with_a_space_and_percent_in_the_path_starts() {
        use std::os::unix::fs::PermissionsExt;

        let mut env = crate::test_env_lock::lock_env();
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("John Smith 100%h");
        std::fs::create_dir(&bin).unwrap();
        let exe = bin.join("mynd");
        std::fs::write(
            &exe,
            "#!/bin/sh\nprintf '%s' \"$PATH\" > \"$0.path\"\nexec sleep 60\n",
        )
        .unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        env.set("PATH", &path);

        let units =
            PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap()).join("systemd/user");
        std::fs::create_dir_all(&units).unwrap();
        let name = format!("mynd-quoting-test-{}.service", std::process::id());
        let unit = TestUnit {
            file: units.join(&name),
            name,
        };
        std::fs::write(&unit.file, systemd_unit_content("d", &exe, &["up"])).unwrap();
        run_ok(Command::new("systemctl").args(["--user", "start", &unit.name])).unwrap();

        let seen = || std::fs::read_to_string(bin.join("mynd.path")).unwrap_or_default();
        for _ in 0..50 {
            if !seen().is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert_eq!(seen(), path);
        assert_eq!(
            command_stdout(Command::new("systemctl").args(["--user", "is-active", &unit.name]))
                .as_deref(),
            Some("active")
        );
    }

    #[test]
    #[ignore = "needs a running systemd user manager"]
    fn crash_looping_unit_is_reported_down() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("mynd");
        std::fs::write(&exe, "#!/bin/sh\nsleep 2\necho boom >&2\nexit 1\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let units =
            PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap()).join("systemd/user");
        std::fs::create_dir_all(&units).unwrap();
        let name = format!("mynd-crash-test-{}.service", std::process::id());
        let unit = TestUnit {
            file: units.join(&name),
            name,
        };
        std::fs::write(&unit.file, systemd_unit_content("d", &exe, &["up"])).unwrap();
        run_ok(Command::new("systemctl").args(["--user", "start", &unit.name])).unwrap();

        let err = check_started_linux(&unit.name, &dir.path().join("none.pid"), "Installed x")
            .unwrap_err();
        assert!(err.contains("did not stay up"), "{err}");
        assert!(err.contains("boom"), "{err}");
    }

    #[test]
    fn linger_note_enabled_mentions_boot() {
        assert!(linger_note(&LingerOutcome::Enabled).contains("boot"));
    }

    #[test]
    fn linger_note_skipped_explains_how_to_enable_it_later() {
        let note = linger_note(&LingerOutcome::Skipped);
        assert!(note.contains("--no-linger"));
        assert!(note.contains("loginctl enable-linger $USER"));
    }

    #[test]
    fn linger_note_failed_surfaces_the_underlying_error() {
        let note = linger_note(&LingerOutcome::Failed(
            "Interactive authentication required.".into(),
        ));
        assert!(note.contains("Interactive authentication required."));
        assert!(note.contains("loginctl enable-linger $USER"));
    }

    #[test]
    fn service_uninstall_unit_linux_reports_when_nothing_is_installed() {
        let mut env = crate::test_env_lock::lock_env();
        // systemd_unit_path resolves under XDG_CONFIG_HOME/systemd/user, so
        // pointing it at an empty temp dir guarantees "not installed" without
        // touching the real machine's systemd user config.
        let dir = tempfile::tempdir().unwrap();
        env.set("XDG_CONFIG_HOME", dir.path());
        let message = service_uninstall_unit_linux("definitely-not-a-real-mynd-unit").unwrap();
        assert!(message.contains("is not installed — nothing to do"));
    }

    #[test]
    fn service_status_unit_linux_reports_when_nothing_is_installed() {
        let mut env = crate::test_env_lock::lock_env();
        let dir = tempfile::tempdir().unwrap();
        env.set("XDG_CONFIG_HOME", dir.path());
        let message = service_status_unit_linux("definitely-not-a-real-mynd-unit").unwrap();
        assert!(message.contains("not installed (expected"));
    }

    #[test]
    fn unit_names_carry_the_mynd_name() {
        assert_eq!(CURRENT_UNIT, "mynd");
        assert_eq!(CURRENT_MATRIX_UNIT, "mynd-matrix");
        assert_eq!(CURRENT_DISCORD_UNIT, "mynd-discord");
        assert!(
            systemd_unit_path(CURRENT_UNIT).ends_with("mynd.service"),
            "unit path: {}",
            systemd_unit_path(CURRENT_UNIT).display()
        );
    }
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod start_check_tests {
    use super::*;

    /// Runs `wait_for_start` with one entry of `pids` per check, the service
    /// being ready from check number `ready_at` on. Also returns the pauses.
    fn check(pids: &[Option<u32>], ready_at: usize) -> (StartCheck, usize) {
        let (seen, pauses) = (std::cell::Cell::new(0), std::cell::Cell::new(0));
        let result = wait_for_start(
            || {
                seen.set(seen.get() + 1);
                pids[seen.get() - 1]
            },
            |_| seen.get() >= ready_at,
            || pauses.set(pauses.get() + 1),
            4,
        );
        (result, pauses.get())
    }
    const NEVER: usize = usize::MAX;

    #[test]
    fn ready_as_soon_as_the_pidfile_matches() {
        assert_eq!(check(&[Some(7), Some(7)], 2), (StartCheck::Ready, 1));
    }

    #[test]
    fn down_when_a_running_service_stops() {
        assert_eq!(check(&[Some(7), None], NEVER), (StartCheck::Down, 1));
    }

    #[test]
    fn down_when_it_was_restarted() {
        assert_eq!(check(&[Some(7), Some(8)], NEVER), (StartCheck::Down, 1));
    }

    #[test]
    fn a_late_first_pid_is_not_a_failure() {
        let pids = [None, Some(7), Some(7)];
        assert_eq!(check(&pids, 3), (StartCheck::Ready, 2));
    }

    #[test]
    fn down_when_it_never_ran() {
        assert_eq!(check(&[None; 4], NEVER), (StartCheck::Down, 3));
    }

    #[test]
    fn unconfirmed_when_it_runs_but_never_reports() {
        assert_eq!(check(&[Some(7); 4], NEVER), (StartCheck::Unconfirmed, 3));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_pid_is_read_from_systemctl() {
        assert_eq!(systemd_main_pid("2062\n"), Some(2062));
        assert_eq!(systemd_main_pid("0\n"), None);
    }

    #[test]
    fn the_pid_is_read_from_launchctl() {
        let list = "{\n\t\"Label\" = \"dev.oxhive.mynd\";\n\t\"LastExitStatus\" = 256;\n\t\"PID\" = 812;\n};\n";
        assert_eq!(launchd_pid(list), Some(812));
        assert_eq!(launchd_pid("{\n\t\"LastExitStatus\" = 256;\n};\n"), None);
    }

    #[test]
    fn another_processs_pidfile_does_not_count() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("mynd.pid");
        assert!(!pidfile_holds(&file, 7));
        std::fs::write(&file, "6").unwrap();
        assert!(!pidfile_holds(&file, 7));
        std::fs::write(&file, "7").unwrap();
        assert!(pidfile_holds(&file, 7));
    }

    fn report(check: StartCheck, tail: Option<&str>) -> Unit {
        start_report(
            check,
            "Installed /u/mynd.service",
            "mynd",
            "journalctl --user -u mynd",
            tail,
        )
    }

    #[test]
    fn the_report_says_started_only_when_ready() {
        assert_eq!(
            report(StartCheck::Ready, None).unwrap(),
            "Installed /u/mynd.service and started it (enabled to run on login)."
        );
        assert_eq!(
            report(StartCheck::Unconfirmed, None).unwrap(),
            "Installed /u/mynd.service (enabled to run on login). mynd is running, but could \
             not be confirmed as ready after 15 seconds. Check its log: journalctl --user -u mynd"
        );
    }

    #[test]
    fn a_service_that_is_down_does_not_hide_the_rest_of_the_install() {
        let units = vec![Ok("up".to_string()), Err("bot down".to_string())];
        let err = install_report(units, "linger note", vec!["Dashboard: x".to_string()])
            .unwrap_err()
            .to_string();
        assert_eq!(err, "bot down\n\nThe rest of the install:\nup\nlinger note");

        assert_eq!(
            install_report(
                vec![Ok("up".to_string())],
                "linger note",
                vec!["Dashboard: x".to_string()]
            )
            .unwrap(),
            "up\n\nMynd will now start automatically on login.\nlinger note\nDashboard: x"
        );
    }

    /// Reloads an agent whose old process 7 answers `kill -0` `alive` times.
    fn reload(old: Option<u32>, alive: usize) -> (Vec<String>, usize) {
        let (mut ran, mut left, mut pauses) = (Vec::new(), alive, 0);
        reload_launch_agent(
            "l",
            "p",
            old,
            |argv| {
                ran.push(argv.join(" "));
                if argv[0] == "kill" {
                    if left == 0 {
                        bail!("no such process");
                    }
                    left -= 1;
                }
                Ok(())
            },
            || pauses += 1,
        )
        .unwrap();
        (ran, pauses)
    }

    #[test]
    fn a_reload_waits_for_the_old_process_to_exit() {
        let (ran, pauses) = reload(Some(7), 2);
        assert_eq!(
            ran,
            [
                "launchctl unload p",
                "kill -0 7",
                "kill -0 7",
                "kill -0 7",
                "launchctl load -w p",
                "launchctl list l",
            ]
        );
        assert_eq!(pauses, 2);
    }

    #[test]
    fn a_reload_does_not_wait_forever() {
        let (ran, pauses) = reload(Some(7), usize::MAX);
        assert_eq!(pauses, 50);
        assert_eq!(ran.last().unwrap(), "launchctl list l");
    }

    #[test]
    fn the_report_of_a_failure_shows_the_log() {
        let rest = "See the full log: journalctl --user -u mynd\n\
             It stays installed and keeps trying to start. Fix the problem and run `mynd service \
             install` again, or remove it with `mynd service uninstall`.";
        let first = "Installed /u/mynd.service, but mynd did not stay up.";
        assert_eq!(
            report(StartCheck::Down, Some("Error: x")).unwrap_err(),
            format!("{first}\nLast log lines:\nError: x\n\n{rest}")
        );
        assert_eq!(
            report(StartCheck::Down, None).unwrap_err(),
            format!("{first}\n{rest}")
        );
    }
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod service_restart_tests {
    use super::*;

    /// Runs `service_restart_linux` against fake unit files for `installed`
    /// under a temp XDG_CONFIG_HOME, recording each argv and failing those
    /// `fail` matches.
    #[cfg(target_os = "linux")]
    fn restart_linux(
        installed: &[&str],
        fail: impl Fn(&[&str]) -> bool,
    ) -> (Result<String>, Vec<String>) {
        let mut env = crate::test_env_lock::lock_env();
        let dir = tempfile::tempdir().unwrap();
        env.set("XDG_CONFIG_HOME", dir.path());
        for unit in installed {
            let path = systemd_unit_path(unit);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        let mut calls = Vec::new();
        let result = service_restart_linux(|argv| {
            calls.push(argv.join(" "));
            if fail(argv) {
                bail!("boom");
            }
            Ok(())
        });
        (result, calls)
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn restart_reloads_once_then_restarts_each_installed_unit() {
        let (result, calls) = restart_linux(&["mynd-discord", "mynd", "mynd-matrix"], |_| false);
        assert_eq!(
            calls,
            [
                "systemctl --user daemon-reload",
                "systemctl --user restart mynd",
                "systemctl --user restart mynd-matrix",
                "systemctl --user restart mynd-discord",
            ]
        );
        assert_eq!(
            result.unwrap(),
            "Reloaded systemd user units.\nRestarted mynd.\nRestarted mynd-matrix.\nRestarted mynd-discord."
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn restart_skips_units_that_are_not_installed() {
        let (result, calls) = restart_linux(&["mynd-discord"], |_| false);
        assert_eq!(
            calls,
            [
                "systemctl --user daemon-reload",
                "systemctl --user restart mynd-discord"
            ]
        );
        assert_eq!(
            result.unwrap(),
            "Reloaded systemd user units.\nRestarted mynd-discord."
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn failed_reload_restarts_nothing() {
        let (result, calls) = restart_linux(&["mynd"], |argv| argv.contains(&"daemon-reload"));
        assert_eq!(calls, ["systemctl --user daemon-reload"]);
        assert_eq!(
            format!("{:#}", result.unwrap_err()),
            "reloading systemd user units: boom"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn failed_restart_is_reported_and_the_rest_still_restart() {
        let (result, calls) = restart_linux(&["mynd", "mynd-matrix", "mynd-discord"], |argv| {
            argv.last() == Some(&"mynd-matrix")
        });
        assert_eq!(calls.len(), 4, "{calls:?}");
        assert_eq!(
            format!("{:#}", result.unwrap_err()),
            "could not restart mynd-matrix\nReloaded systemd user units.\nRestarted mynd.\nCould not restart mynd-matrix: boom\nRestarted mynd-discord."
        );
    }

    // A unit from a pre-rename build is not a mynd unit.
    #[cfg(target_os = "linux")]
    #[test]
    fn nothing_installed_runs_nothing() {
        let (result, calls) = restart_linux(&["hivemind"], |_| true);
        assert!(calls.is_empty(), "{calls:?}");
        assert_eq!(
            result.unwrap_err().to_string(),
            "no mynd service is installed; run `mynd service install`"
        );
    }

    /// Runs `service_restart_macos` against fake plists for `installed` under
    /// a temp HOME, recording each argv (temp dir shown as `~`) and failing
    /// those `fail` matches.
    fn restart_macos(
        installed: &[&str],
        fail: impl Fn(&[&str]) -> bool,
    ) -> (Result<String>, Vec<String>) {
        let mut env = crate::test_env_lock::lock_env();
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().into_owned();
        env.set("HOME", dir.path());
        for label in installed {
            let path = launch_agent_path(label);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        let mut calls = Vec::new();
        let result = service_restart_macos(|argv| {
            calls.push(argv.join(" ").replace(&home, "~"));
            if fail(argv) {
                bail!("boom");
            }
            Ok(())
        });
        (result, calls)
    }

    #[test]
    fn restart_unloads_and_loads_each_installed_agent() {
        let (result, calls) =
            restart_macos(&["dev.oxhive.mynd-discord", "dev.oxhive.mynd"], |_| false);
        assert_eq!(
            calls,
            [
                "launchctl unload ~/Library/LaunchAgents/dev.oxhive.mynd.plist",
                "launchctl load -w ~/Library/LaunchAgents/dev.oxhive.mynd.plist",
                "launchctl list dev.oxhive.mynd",
                "launchctl unload ~/Library/LaunchAgents/dev.oxhive.mynd-discord.plist",
                "launchctl load -w ~/Library/LaunchAgents/dev.oxhive.mynd-discord.plist",
                "launchctl list dev.oxhive.mynd-discord",
            ]
        );
        assert_eq!(
            result.unwrap(),
            "Restarted dev.oxhive.mynd.\nRestarted dev.oxhive.mynd-discord."
        );
    }

    #[test]
    fn an_agent_that_is_not_loaded_still_gets_loaded() {
        let (result, calls) = restart_macos(&["dev.oxhive.mynd"], |argv| argv[1] == "unload");
        assert_eq!(calls.len(), 3, "{calls:?}");
        assert_eq!(result.unwrap(), "Restarted dev.oxhive.mynd.");
    }

    // Legacy `launchctl load` exits 0 even when it refuses the plist, so only
    // `launchctl list` failing afterwards shows the agent did not load.
    #[test]
    fn a_plist_that_does_not_load_is_reported() {
        let (result, calls) =
            restart_macos(&["dev.oxhive.mynd", "dev.oxhive.mynd-matrix"], |argv| {
                argv == ["launchctl", "list", "dev.oxhive.mynd"]
            });
        assert_eq!(calls.len(), 6, "{calls:?}");
        let err = format!("{:#}", result.unwrap_err());
        assert!(
            err.starts_with("could not restart dev.oxhive.mynd\n"),
            "{err}"
        );
        assert!(
            err.contains("Could not restart dev.oxhive.mynd: the plist did not load; check it with `plutil -lint "),
            "{err}"
        );
        assert!(err.contains("dev.oxhive.mynd.plist`: boom"), "{err}");
        assert!(err.ends_with("Restarted dev.oxhive.mynd-matrix."), "{err}");
    }

    #[test]
    fn nothing_installed_runs_nothing_on_macos() {
        let (result, calls) = restart_macos(&[], |_| true);
        assert!(calls.is_empty(), "{calls:?}");
        assert_eq!(result.unwrap_err().to_string(), NO_SERVICE_INSTALLED);
    }
}

// ── macOS / launchd ───────────────────────────────────────────────────────────

// Reverse-DNS of the domain oxHive controls (oxhive.dev).
#[cfg(any(target_os = "macos", test))]
const LAUNCH_AGENT_LABEL: &str = "dev.oxhive.mynd";

#[cfg(any(target_os = "macos", test))]
const MATRIX_LAUNCH_AGENT_LABEL: &str = "dev.oxhive.mynd-matrix";

#[cfg(any(target_os = "macos", test))]
const DISCORD_LAUNCH_AGENT_LABEL: &str = "dev.oxhive.mynd-discord";

#[cfg(any(target_os = "macos", test))]
fn launch_agent_path(label: &str) -> PathBuf {
    home_dir()
        .join("Library")
        .join("LaunchAgents")
        .join(format!("{label}.plist"))
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn launch_agent_plist_content(
    label: &str,
    exe: &Path,
    exec_args: &[&str],
    path_env: &str,
) -> String {
    let mut program_arguments = format!("<string>{}</string>\n", exe.display());
    for arg in exec_args {
        program_arguments.push_str("             <string>");
        program_arguments.push_str(arg);
        program_arguments.push_str("</string>\n");
    }
    let log_dir = home_dir().join("Library").join("Logs");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
           <key>Label</key>\n\
           <string>{label}</string>\n\
           <key>ProgramArguments</key>\n\
           <array>\n\
             {program_arguments}\
           </array>\n\
           <key>EnvironmentVariables</key>\n\
           <dict>\n\
             <key>PATH</key>\n\
             <string>{path_env}</string>\n\
           </dict>\n\
           <key>RunAtLoad</key>\n\
           <true/>\n\
           <key>KeepAlive</key>\n\
           <true/>\n\
           <key>StandardOutPath</key>\n\
           <string>{log_dir}/mynd.log</string>\n\
           <key>StandardErrorPath</key>\n\
           <string>{log_dir}/mynd.log</string>\n\
         </dict>\n\
         </plist>\n",
        log_dir = log_dir.display(),
    )
}

/// The binary a LaunchAgent plist runs: its first `ProgramArguments` string.
/// `launch_agent_plist_content` writes it unescaped, so it is read as is.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn launch_agent_exe(plist: &str) -> Option<PathBuf> {
    let (_, args) = plist.split_once("<key>ProgramArguments</key>")?;
    let (_, first) = args.split_once("<string>")?;
    let (exe, _) = first.split_once("</string>")?;
    (!exe.is_empty()).then(|| PathBuf::from(exe))
}

/// 10 seconds of `START_CHECK_PAUSE`, twice the server's own shutdown limit.
#[cfg(any(target_os = "macos", test))]
const RELOAD_WAIT_CHECKS: usize = 50;

/// launchd re-reads a plist only on load, so a change needs unload and load.
/// `old` is the PID that ran before, if known. `unload` may return while it is
/// still shutting down, and loading then can fail, so wait for it to exit.
#[cfg(any(target_os = "macos", test))]
fn reload_launch_agent(
    label: &str,
    plist: &str,
    old: Option<u32>,
    mut run: impl FnMut(&[&str]) -> Result<()>,
    mut pause: impl FnMut(),
) -> Result<()> {
    // Legacy load/unload exit 0 even when they fail (launchctl(1)), so the
    // unload result means nothing and `list` checks that the load took.
    let _ = run(&["launchctl", "unload", plist]);
    if let Some(old) = old.map(|pid| pid.to_string()) {
        for _ in 0..RELOAD_WAIT_CHECKS {
            if run(&["kill", "-0", &old]).is_err() {
                break;
            }
            pause();
        }
    }
    run(&["launchctl", "load", "-w", plist])?;
    run(&["launchctl", "list", label])
        .with_context(|| format!("the plist did not load; check it with `plutil -lint {plist}`"))
}

/// The PID in `launchctl list <label>`, which has none while the agent is not
/// running.
#[cfg(any(target_os = "macos", test))]
fn launchd_pid(list: &str) -> Option<u32> {
    list.lines()
        .find_map(|l| l.trim().strip_prefix("\"PID\" = "))?
        .trim_end_matches(';')
        .parse()
        .ok()
}

/// Unlike a systemd --user unit, a LaunchAgent has no lingering equivalent:
/// it only ever starts when this user's launchd session starts, which
/// happens on login, never unattended at boot — matches wardn's launchd
/// install, which skips the linger flag entirely for the same reason.
#[cfg(target_os = "macos")]
fn service_install_unit_macos(
    label: &str,
    exec_args: &[&str],
    description: &str,
    pidfile: &Path,
) -> Result<Unit> {
    let exe = std::env::current_exe().context("locating the mynd binary")?;
    let plist_path = launch_agent_path(label);
    // See the systemd path_env comment in service_install_unit_linux: launchd
    // agents get the same minimal-PATH problem, so bake in the PATH from this
    // (interactive) invocation.
    let path_env =
        std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".to_string());
    let plist = launch_agent_plist_content(label, &exe, exec_args, &path_env);

    if let Some(parent) = plist_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    std::fs::write(&plist_path, &plist)
        .with_context(|| format!("writing {}", plist_path.display()))?;

    let pid = || {
        launchd_pid(&command_stdout(
            Command::new("launchctl").args(["list", label]),
        )?)
    };
    let old = pid();
    reload_launch_agent(label, &plist_path.to_string_lossy(), old, run_argv, || {
        std::thread::sleep(START_CHECK_PAUSE)
    })?;

    Ok(check_started(
        label,
        pidfile,
        &format!("Installed {} ({description})", plist_path.display()),
        "~/Library/Logs/mynd.log (shared by all Mynd services)",
        // If the old process is still around, it is not the new one.
        || pid().filter(|&pid| Some(pid) != old),
        Command::new("tail")
            .args(["-n", "10"])
            .arg(home_dir().join("Library/Logs/mynd.log")),
    ))
}

#[cfg(target_os = "macos")]
fn service_uninstall_unit_macos(label: &str) -> Result<String> {
    let plist_path = launch_agent_path(label);
    if !plist_path.exists() {
        return Ok(format!(
            "{} is not installed — nothing to do",
            plist_path.display()
        ));
    }
    let _ = Command::new("launchctl")
        .args(["unload", "-w", plist_path.to_str().unwrap()])
        .output();
    std::fs::remove_file(&plist_path)
        .with_context(|| format!("removing {}", plist_path.display()))?;
    Ok(format!("Stopped and removed {}", plist_path.display()))
}

#[cfg(target_os = "macos")]
fn service_status_unit_macos(label: &str) -> Result<String> {
    let plist_path = launch_agent_path(label);
    if !plist_path.exists() {
        return Ok(format!(
            "{label}: not installed (expected {})",
            plist_path.display()
        ));
    }
    match Command::new("launchctl").args(["list", label]).output() {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            Ok(format!(
                "{label}: installed ({}) — loaded\n{}",
                plist_path.display(),
                text.trim()
            ))
        }
        _ => Ok(format!(
            "{label}: installed ({}) but not loaded — run `mynd service install` again",
            plist_path.display()
        )),
    }
}

#[cfg(target_os = "macos")]
fn service_install_macos(
    dashboard: bool,
    matrix: bool,
    hive: bool,
    discord: bool,
) -> Result<String> {
    let (args, desc): (&[&str], &str) = if dashboard {
        (&["up"], "Mynd server (API + dashboard)")
    } else {
        (&["up", "--headless"], "Mynd server (API only)")
    };
    let mut units = vec![service_install_unit_macos(
        LAUNCH_AGENT_LABEL,
        args,
        desc,
        &crate::db::up_pidfile_path(),
    )?];

    if matrix {
        let configured = crate::config::load_matrix_settings(&crate::config::global_config_path())
            .ok()
            .flatten()
            .is_some();
        if !configured {
            bail!(
                "--matrix was passed but Matrix is not configured.\n\
                 Run `mynd matrix login` first, then re-run `mynd service install --matrix`."
            );
        }
        units.push(service_install_unit_macos(
            MATRIX_LAUNCH_AGENT_LABEL,
            &["matrix", "run"],
            "Mynd Matrix chat bot",
            &crate::db::matrix_pidfile_path(),
        )?);
    }

    if hive {
        let configured = crate::config::load_server_settings(&crate::config::global_config_path())
            .map(|s| s.hive.enabled)
            .unwrap_or(false);
        if !configured {
            bail!(
                "--hive was passed but Hive Mode is not enabled.\n\
                 Set [hive] enabled = true in ~/.config/mynd/config.toml first, \
                 then re-run `mynd service install --hive`."
            );
        }
        // Hive sync runs inside the main `mynd up` process (unlike the Matrix
        // bot, which is a wholly separate daemon) -- no separate systemd unit to
        // install here. This block exists purely as the same fail-fast precondition
        // check the --matrix flag already does, for consistency.
    }

    if discord {
        let configured = crate::config::load_discord_settings(&crate::config::global_config_path())
            .ok()
            .flatten()
            .is_some();
        if !configured {
            bail!(
                "--discord was passed but Discord is not configured.\n\
                 Run `mynd discord login` first, then re-run `mynd service install --discord`."
            );
        }
        units.push(service_install_unit_macos(
            DISCORD_LAUNCH_AGENT_LABEL,
            &["discord", "run"],
            "Mynd Discord chat bot",
            &crate::db::discord_pidfile_path(),
        )?);
    }

    let login_note = "This starts again on login, not unattended at boot — see auto-login if \
         this needs to survive a reboot with nobody signed in.";
    let mut messages = Vec::new();
    if dashboard {
        let port = crate::config::load_server_settings(&crate::config::global_config_path())
            .map(|s| s.dashboard_port)
            .unwrap_or(3457);
        messages.push(format!("Dashboard: http://127.0.0.1:{port}"));
    }
    messages.push("Logs: ~/Library/Logs/mynd.log".to_string());
    messages.push("Check on it any time with `mynd service status`.".to_string());

    install_report(units, login_note, messages)
}

#[cfg(target_os = "macos")]
fn service_uninstall_macos() -> Result<String> {
    let messages = [
        service_uninstall_unit_macos(LAUNCH_AGENT_LABEL)?,
        service_uninstall_unit_macos(MATRIX_LAUNCH_AGENT_LABEL)?,
        service_uninstall_unit_macos(DISCORD_LAUNCH_AGENT_LABEL)?,
    ];
    Ok(messages.join("\n"))
}

/// `mynd service restart`: launchd has no daemon-reload and re-reads a plist
/// only on load, so each installed agent is unloaded and loaded again, as
/// install does on reinstall.
#[cfg(any(target_os = "macos", test))]
fn service_restart_macos(mut run: impl FnMut(&[&str]) -> Result<()>) -> Result<String> {
    let installed: Vec<&'static str> = [
        LAUNCH_AGENT_LABEL,
        MATRIX_LAUNCH_AGENT_LABEL,
        DISCORD_LAUNCH_AGENT_LABEL,
    ]
    .into_iter()
    .filter(|label| launch_agent_path(label).exists())
    .collect();
    if installed.is_empty() {
        bail!("{NO_SERVICE_INSTALLED}");
    }
    restart_each(&installed, Vec::new(), |label| {
        let plist = launch_agent_path(label).to_string_lossy().into_owned();
        reload_launch_agent(label, &plist, None, &mut run, || {})
    })
}

#[cfg(target_os = "macos")]
fn service_status_macos() -> Result<String> {
    let messages = [
        service_status_unit_macos(LAUNCH_AGENT_LABEL)?,
        service_status_unit_macos(MATRIX_LAUNCH_AGENT_LABEL)?,
        service_status_unit_macos(DISCORD_LAUNCH_AGENT_LABEL)?,
    ];
    Ok(messages.join("\n"))
}

// ── restart after `mynd upgrade` ──────────────────────────────────────────────

/// A service unit `mynd service install` writes, with the command that
/// restarts it, so `mynd upgrade` can offer to restart what is running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServiceUnit {
    pub name: &'static str,
    pub restart_argv: Vec<String>,
    /// Set when the unit runs another mynd binary than the upgraded one: the
    /// note to print instead of restarting it.
    pub other_binary_note: Option<String>,
}

impl ServiceUnit {
    /// The restart command as one line, for the user to run by hand.
    pub fn restart_command(&self) -> String {
        self.restart_argv.join(" ")
    }
}

#[cfg(target_os = "linux")]
fn service_unit(name: &'static str) -> ServiceUnit {
    ServiceUnit {
        name,
        restart_argv: ["systemctl", "--user", "restart", name]
            .map(String::from)
            .to_vec(),
        other_binary_note: None,
    }
}

// `launchctl stop` acts in the caller's launchd session, the same one the
// `launchctl list` check and install's `launchctl load` use, and the plist's
// KeepAlive relaunches the agent on the new binary. `kickstart gui/<uid>/...`
// would miss an agent loaded over SSH, which lands outside the gui domain.
#[cfg(target_os = "macos")]
fn service_unit(name: &'static str) -> ServiceUnit {
    ServiceUnit {
        name,
        restart_argv: ["launchctl", "stop", name].map(String::from).to_vec(),
        other_binary_note: None,
    }
}

/// What `mynd upgrade` prints instead of restarting `name` when its
/// `unit_file` (parsed with `exe_in`) does not run `upgraded`; `None` when it
/// does. An unreadable or unparsable file counts as another binary.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn other_binary_note(
    name: &str,
    unit_file: &Path,
    exe_in: fn(&str) -> Option<PathBuf>,
    upgraded: &Path,
) -> Option<String> {
    let reinstall = "Reinstall it with `mynd service install` and the flags you installed it with (such as --dashboard or --matrix) to run the new version.";
    let Some(runs) = std::fs::read_to_string(unit_file)
        .ok()
        .and_then(|content| exe_in(&content))
    else {
        return Some(format!(
            "{name} runs an unknown binary (could not read {}), not the upgraded {}.\n{reinstall}",
            unit_file.display(),
            upgraded.display()
        ));
    };
    let same = match (
        std::fs::canonicalize(&runs),
        std::fs::canonicalize(upgraded),
    ) {
        (Ok(a), Ok(b)) => a == b,
        _ => runs == upgraded,
    };
    (!same).then(|| {
        format!(
            "{name} runs {}, not the upgraded {}.\n{reinstall}",
            runs.display(),
            upgraded.display()
        )
    })
}

/// The service units that are installed and running, for `mynd upgrade` to
/// offer a restart. The unit file is checked first, so systemctl/launchctl
/// only run for units that are installed. A unit whose file runs another
/// binary than `upgraded` carries the note to print instead.
pub(crate) fn running_service_units(upgraded: &Path) -> Vec<ServiceUnit> {
    #[cfg(target_os = "linux")]
    {
        [CURRENT_UNIT, CURRENT_MATRIX_UNIT, CURRENT_DISCORD_UNIT]
            .into_iter()
            .filter(|&unit| {
                systemd_unit_path(unit).exists()
                    && command_stdout(Command::new("systemctl").args(["--user", "is-active", unit]))
                        .as_deref()
                        == Some("active")
            })
            .map(|unit| ServiceUnit {
                other_binary_note: other_binary_note(
                    unit,
                    &systemd_unit_path(unit),
                    systemd_unit_exe,
                    upgraded,
                ),
                ..service_unit(unit)
            })
            .collect()
    }
    #[cfg(target_os = "macos")]
    {
        [
            LAUNCH_AGENT_LABEL,
            MATRIX_LAUNCH_AGENT_LABEL,
            DISCORD_LAUNCH_AGENT_LABEL,
        ]
        .into_iter()
        .filter(|&label| {
            launch_agent_path(label).exists()
                && Command::new("launchctl")
                    .args(["list", label])
                    .output()
                    .is_ok_and(|o| o.status.success())
        })
        .map(|label| ServiceUnit {
            other_binary_note: other_binary_note(
                label,
                &launch_agent_path(label),
                launch_agent_exe,
                upgraded,
            ),
            ..service_unit(label)
        })
        .collect()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = upgraded;
        Vec::new()
    }
}

/// Restarts one unit from `running_service_units` (`mynd upgrade`).
pub(crate) fn restart_service_unit(unit: &ServiceUnit) -> Result<()> {
    let (program, args) = unit
        .restart_argv
        .split_first()
        .context("empty restart command")?;
    run_ok(Command::new(program).args(args))
}

#[cfg(all(test, unix))]
mod upgrade_restart_tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn systemd_unit_exe_reads_the_path_with_and_without_args() {
        let exe = Path::new("/usr/local/bin/mynd");
        assert_eq!(
            systemd_unit_exe(&systemd_unit_content("d", exe, &[])).as_deref(),
            Some(exe)
        );
        assert_eq!(
            systemd_unit_exe(&systemd_unit_content("d", exe, &["up", "--headless"])).as_deref(),
            Some(exe)
        );
        assert_eq!(systemd_unit_exe("[Unit]\nDescription=d\n"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn systemd_unit_exe_undoes_the_quoting() {
        for path in [
            "/home/John Smith/mynd",
            "/opt/100%/mynd",
            "/opt/%%h/mynd",
            r#"/opt/a"b/mynd"#,
            r"/opt/a\b/mynd",
            r#"/opt/a\" up/mynd"#,
        ] {
            let exe = Path::new(path);
            assert_eq!(
                systemd_unit_exe(&systemd_unit_content("d", exe, &["matrix", "run"])).as_deref(),
                Some(exe)
            );
        }
        assert_eq!(systemd_unit_exe("ExecStart=\"/opt/mynd up\n"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn systemd_unit_exe_reads_an_old_unquoted_unit() {
        for (line, exe) in [
            ("ExecStart=/usr/local/bin/mynd\n", "/usr/local/bin/mynd"),
            (
                "ExecStart=/usr/local/bin/mynd up --headless\n",
                "/usr/local/bin/mynd",
            ),
            (
                "ExecStart=/home/me/my apps/mynd matrix run\n",
                "/home/me/my apps/mynd",
            ),
            ("ExecStart=/opt/100%/mynd up\n", "/opt/100%/mynd"),
        ] {
            assert_eq!(systemd_unit_exe(line).as_deref(), Some(Path::new(exe)));
        }
    }

    #[test]
    fn launch_agent_exe_reads_the_first_program_argument() {
        let exe = Path::new("/Users/me/my apps/mynd");
        let plist = launch_agent_plist_content("dev.oxhive.mynd", exe, &["up"], "/usr/bin");
        assert_eq!(launch_agent_exe(&plist).as_deref(), Some(exe));
        assert_eq!(launch_agent_exe("<plist></plist>"), None);
    }

    /// Creates an empty file at `path`, parents included.
    #[cfg(target_os = "linux")]
    fn touch(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }

    /// The note `other_binary_note` gives for `unit_file` running `runs`.
    #[cfg(target_os = "linux")]
    fn note_for(unit_file: &Path, runs: &Path, upgraded: &Path) -> Option<String> {
        std::fs::write(unit_file, systemd_unit_content("d", runs, &["up"])).unwrap();
        other_binary_note("mynd", unit_file, systemd_unit_exe, upgraded)
    }

    #[cfg(target_os = "linux")]
    fn other_note(runs: &Path, upgraded: &Path) -> String {
        format!(
            "mynd runs {}, not the upgraded {}.\nReinstall it with `mynd service install` and the flags you installed it with (such as --dashboard or --matrix) to run the new version.",
            runs.display(),
            upgraded.display()
        )
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn unit_running_the_upgraded_binary_gets_no_note() {
        let dir = tempfile::tempdir().unwrap();
        let upgraded = dir.path().join("my apps").join("mynd");
        touch(&upgraded);
        assert_eq!(
            note_for(&dir.path().join("mynd.service"), &upgraded, &upgraded),
            None
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn unit_running_the_binary_through_a_symlink_gets_no_note() {
        let dir = tempfile::tempdir().unwrap();
        let upgraded = dir.path().join("real").join("mynd");
        touch(&upgraded);
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&upgraded, &link).unwrap();
        assert_eq!(
            note_for(&dir.path().join("mynd.service"), &link, &upgraded),
            None
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn unit_running_another_binary_gets_the_note() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a/mynd"), dir.path().join("b/mynd"));
        touch(&a);
        touch(&b);
        assert_eq!(
            note_for(&dir.path().join("mynd.service"), &a, &b),
            Some(other_note(&a, &b))
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn unit_running_a_deleted_binary_gets_the_note() {
        let dir = tempfile::tempdir().unwrap();
        let (gone, b) = (dir.path().join("gone/mynd"), dir.path().join("b/mynd"));
        touch(&b);
        assert_eq!(
            note_for(&dir.path().join("mynd.service"), &gone, &b),
            Some(other_note(&gone, &b))
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn unreadable_or_unparsable_unit_gets_the_unknown_note() {
        let dir = tempfile::tempdir().unwrap();
        let b = dir.path().join("b/mynd");
        touch(&b);
        let unit_file = dir.path().join("mynd.service");
        let unknown = Some(format!(
            "mynd runs an unknown binary (could not read {}), not the upgraded {}.\nReinstall it with `mynd service install` and the flags you installed it with (such as --dashboard or --matrix) to run the new version.",
            unit_file.display(),
            b.display()
        ));
        assert_eq!(
            other_binary_note("mynd", &unit_file, systemd_unit_exe, &b),
            unknown
        );
        std::fs::write(&unit_file, "[Unit]\n").unwrap();
        assert_eq!(
            other_binary_note("mynd", &unit_file, systemd_unit_exe, &b),
            unknown
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn systemd_unit_restarts_with_systemctl_user() {
        let unit = service_unit("mynd");
        assert_eq!(unit.name, "mynd");
        assert_eq!(
            unit.restart_argv,
            ["systemctl", "--user", "restart", "mynd"]
        );
        assert_eq!(unit.restart_command(), "systemctl --user restart mynd");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn launch_agent_restarts_with_launchctl_stop() {
        assert_eq!(
            service_unit("dev.oxhive.mynd").restart_argv,
            ["launchctl", "stop", "dev.oxhive.mynd"]
        );
    }

    // On a machine with a real, active `mynd` user unit this fails if the
    // unit-file check is skipped; on CI there is no user bus either way.
    #[cfg(target_os = "linux")]
    #[test]
    fn no_unit_files_means_no_running_units() {
        let mut env = crate::test_env_lock::lock_env();
        let dir = tempfile::tempdir().unwrap();
        env.set("XDG_CONFIG_HOME", dir.path());
        let running = running_service_units(Path::new("/usr/local/bin/mynd"));
        assert!(running.is_empty(), "{running:?}");
    }

    #[cfg(unix)]
    #[test]
    fn restart_service_unit_runs_the_argv_and_reports_failure() {
        let unit = |argv: &[&str]| ServiceUnit {
            name: "mynd",
            restart_argv: argv.iter().map(|s| s.to_string()).collect(),
            other_binary_note: None,
        };
        restart_service_unit(&unit(&["true"])).unwrap();
        let err = restart_service_unit(&unit(&["sh", "-c", "echo boom >&2; exit 1"])).unwrap_err();
        assert!(format!("{err:#}").contains("boom"), "{err:#}");
        assert!(restart_service_unit(&unit(&[])).is_err());
    }
}
