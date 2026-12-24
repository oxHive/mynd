use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "mynd",
    version,
    about = "Mynd — persistent memory for AI coding agents"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
    /// Write the CLAUDE.md / AGENTS.md line and create the project root memory
    Init {
        /// Print the current ~/.claude/CLAUDE.md memory block and exit, for
        /// merging into a customized one by hand
        #[arg(long)]
        print_block: bool,
    },
    /// Show config and preview what session start will inject
    Status {
        /// Force plain-text output even on a real terminal
        #[arg(long)]
        plain: bool,
    },
    /// Start the HTTP server: MCP at /mcp, REST at /api/v1, plus the dashboard
    Up {
        /// Serve only MCP + REST API — no dashboard
        #[arg(long)]
        headless: bool,
        /// Force plain log output even on a real terminal
        #[arg(long)]
        plain: bool,
    },
    /// Serve the dashboard only, attached to an already-running server
    Dashboard {
        /// Open the dashboard in a browser
        #[arg(long)]
        open: bool,
    },
    /// Manage MCP client integrations
    Mcp {
        #[command(subcommand)]
        action: McpAction,
    },
    /// Manage Mynd as a background service
    Service {
        #[command(subcommand)]
        action: ServiceAction,
    },
    /// Matrix chat interface: capture/recall Mynd memories from a room or DM
    Matrix {
        #[command(subcommand)]
        action: MatrixAction,
    },
    /// Discord chat interface: capture/recall Mynd memories from a channel or DM
    Discord {
        #[command(subcommand)]
        action: DiscordAction,
    },
    /// Pair this device into a Hive without the dashboard (for headless boxes)
    Hive {
        #[command(subcommand)]
        action: HiveAction,
    },
    /// Migrate the database from the legacy ~/.hivemind/ path to XDG data dir
    Migrate,
    /// Print the session-start memory context for the current project (for hooks and scripts)
    SessionStart {
        /// Emit machine-readable JSON instead of tagged text
        #[arg(long)]
        json: bool,
        /// Set by the plugin's SessionStart hook; a bare call yields to it
        #[arg(long, hide = true)]
        plugin: bool,
    },
    /// Manage memories (list, search, create, edit, delete, tag)
    Memory {
        #[command(subcommand)]
        action: MemoryAction,
    },
    /// Manage the memory relationship graph (edges between memories)
    Edge {
        #[command(subcommand)]
        action: EdgeAction,
    },
    /// Review and triage flagged-memory feedback
    Feedback {
        #[command(subcommand)]
        action: FeedbackAction,
    },
    /// Review and resolve sync conflicts
    Conflict {
        #[command(subcommand)]
        action: ConflictAction,
    },
    /// Manage the tag namespace registry (colors, values, descriptions)
    Tags {
        #[command(subcommand)]
        action: TagsAction,
    },
    /// Manage the max-content-tokens guardrail
    Limits {
        #[command(subcommand)]
        action: LimitsAction,
    },
    /// Export/import memories, or wipe all local data
    Data {
        #[command(subcommand)]
        action: DataAction,
    },
    /// Background memory audit and its proposals (requires `mynd up` to be running)
    Audit {
        #[command(subcommand)]
        action: AuditAction,
    },
    /// Check GitHub releases for a newer Mynd version
    Update {
        /// Emit machine-readable JSON instead of a text summary
        #[arg(long)]
        json: bool,
    },
    /// Upgrade to the latest release (install-script installs only; Homebrew
    /// and cargo installs get the command to run instead, a renamed binary gets
    /// manual steps)
    Upgrade {
        /// Skip the confirmation prompt
        #[arg(long)]
        yes: bool,
    },
    /// Show analytics: tag/type/project counts, activity by day, and recall session logs
    Analytics {
        /// Emit machine-readable JSON instead of a text summary
        #[arg(long)]
        json: bool,
        /// How many days of activity-by-day history to include
        #[arg(long, default_value_t = 90)]
        days: i64,
        /// How many recent recall sessions to show
        #[arg(long, default_value_t = 50)]
        limit: i64,
    },
}

#[derive(Subcommand)]
pub enum ServiceAction {
    /// Install and enable Mynd as a user-level background service
    Install {
        /// Also serve the dashboard from the background service
        #[arg(long)]
        dashboard: bool,
        /// Also install the Matrix bot unit (requires `mynd matrix login` first)
        #[arg(long)]
        matrix: bool,
        /// Enable Hive Mode (requires [hive] enabled = true in the global config first)
        #[arg(long)]
        hive: bool,
        /// Also install the Discord bot unit (requires `mynd discord login` first)
        #[arg(long)]
        discord: bool,
        /// (Linux only) Skip `loginctl enable-linger`. Without linger the
        /// service only starts when you log in, not unattended at boot.
        #[arg(long)]
        no_linger: bool,
    },
    /// Stop and remove the Mynd background service
    Uninstall,
    /// Show the status of the Mynd background service
    Status,
    /// Reload the unit files and restart every installed Mynd service
    Restart,
}

#[derive(Subcommand)]
pub enum MatrixAction {
    /// Log into a Matrix account once; persists the session to the OS keyring
    Login,
    /// Run the Matrix bot daemon (requires `mynd matrix login` first)
    Run {
        /// Print verbose connection/message logs to stderr
        #[arg(long)]
        debug: bool,
    },
    /// Show whether the daemon is running and its sync/session state
    Status,
    /// Send a one-off DM to a user (connectivity smoke test, no daemon needed)
    Send {
        /// Recipient's Matrix user ID (e.g. @oxgrad:matrix.org)
        user_id: String,
        /// Message text to send
        message: String,
    },
}

#[derive(Subcommand)]
pub enum DiscordAction {
    /// Log into a Discord bot account once; persists the token to the OS keyring
    Login,
    /// Run the Discord bot daemon (requires `mynd discord login` first)
    Run {
        /// Print verbose connection/message logs to stderr
        #[arg(long)]
        debug: bool,
    },
    /// Show whether the daemon is running and its sync/session state
    Status,
    /// Send a one-off DM to a user (connectivity smoke test, no daemon needed)
    Send {
        /// Recipient's Discord user ID (snowflake, e.g. 111111111111111111)
        user_id: String,
        /// Message text to send
        message: String,
    },
}

#[derive(Subcommand)]
pub enum HiveAction {
    /// Issue a pairing code on this device (run on the inviter, e.g. a headless box)
    Pair,
    /// Redeem a pairing code issued by another device (run on the joiner)
    Join {
        /// The pairing code shown by `mynd hive pair` on the other device
        code: String,
        /// The other device's `host:port` (printed alongside the code)
        peer_address: String,
        /// The other device's public key (printed alongside the code)
        peer_public_key: String,
    },
}

#[derive(Subcommand)]
pub enum McpAction {
    /// Register Mynd as an MCP server in a supported AI coding client
    Install {
        /// Client to register with: opencode, kimi, codex, cursor, windsurf
        /// (Claude Code: install the Mynd plugin instead)
        client: String,
    },
}

mod analytics;
mod audit;
pub(crate) mod common;
mod data;
mod discord_cmds;
mod edge;
mod feedback;
mod hive_cmds;
mod init;
mod limits;
mod matrix_cmds;
mod mcp_install;
mod memory;
mod self_update;
mod service;
mod status;
mod tags;
#[cfg(test)]
mod tests;

pub use analytics::*;
pub use audit::*;
pub use data::*;
pub use discord_cmds::*;
pub use edge::*;
pub use feedback::*;
pub use hive_cmds::*;
pub use init::*;
pub use limits::*;
pub use matrix_cmds::*;
pub use mcp_install::*;
pub use memory::*;
pub use self_update::*;
pub use service::*;
pub use status::*;
pub use tags::*;
