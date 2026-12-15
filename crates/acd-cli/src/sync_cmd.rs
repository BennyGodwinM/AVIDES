//! `acd sync status|pull|push --server URL --token T --dir DIR` (issue 175).
//! The commands need the `sync` cargo feature; without it the subcommand explains how to get it.

use clap::{Args, Subcommand};

#[derive(Args)]
pub struct SyncArgs {
    #[command(subcommand)]
    cmd: SyncCmd,
}

#[derive(Args, Clone)]
pub struct Common {
    /// Server base URL, for example https://sync.example.org or http://127.0.0.1:8787.
    #[arg(long)]
    server: String,
    /// Device token from `acd-sync-server token`. Prefer the ACD_SYNC_TOKEN environment variable, which
    /// keeps the token out of shell history and process listings.
    #[arg(long)]
    token: Option<String>,
    /// Directory holding projects/, presets/ and settings.json (created if missing).
    #[arg(long, default_value = ".")]
    dir: std::path::PathBuf,
    /// Name of this device, used in conflict copies (remembered after the first use).
    #[arg(long)]
    device: Option<String>,
}

#[derive(Subcommand)]
enum SyncCmd {
    /// Show what pull and push would do, without changing anything.
    Status(Common),
    /// Download server changes. Local edits that clash are kept as "<name> (conflict from <device>, <date>)".
    Pull(Common),
    /// Upload local changes (edits, deletions, new files). Nothing on the server is overwritten silently.
    Push(Common),
}

#[cfg(not(feature = "sync"))]
pub fn run(_a: SyncArgs) -> Result<(), String> {
    Err("this build of acd has no sync support; rebuild with `cargo build --release -p acd --features sync`".into())
}

#[cfg(feature = "sync")]
pub fn run(a: SyncArgs) -> Result<(), String> {
    use acd_sync::http::HttpTransport;
    use acd_sync::{Outcome, Workspace};
    let (common, which) = match &a.cmd {
        SyncCmd::Status(c) => (c.clone(), 0),
        SyncCmd::Pull(c) => (c.clone(), 1),
        SyncCmd::Push(c) => (c.clone(), 2),
    };
    let token = common
        .token
        .clone()
        .or_else(|| std::env::var("ACD_SYNC_TOKEN").ok())
        .ok_or("no token: pass --token or set ACD_SYNC_TOKEN")?;
    let t = HttpTransport::new(&common.server, &token);
    let mut ws =
        Workspace::open(&common.dir, common.device.as_deref()).map_err(|e| e.to_string())?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if which == 0 {
        let st = ws.status(&t).map_err(|e| e.to_string())?;
        if st.is_empty() {
            println!("nothing to sync");
        }
        for s in st {
            println!("{:<9} {:<50} {}", s.kind.as_str(), s.path, s.action);
        }
        return Ok(());
    }
    let rep = if which == 1 {
        ws.pull(&t, now)
    } else {
        ws.push(&t, now)
    }
    .map_err(|e| e.to_string())?;
    if rep.events.is_empty() {
        println!("already up to date");
    }
    for e in &rep.events {
        println!("{e}");
    }
    if rep.count(Outcome::ConflictCopy) > 0 {
        println!(
            "{} conflict(s): the server version was kept and your version saved beside it; open both and keep the one you want.",
            rep.conflicts()
        );
    }
    Ok(())
}
