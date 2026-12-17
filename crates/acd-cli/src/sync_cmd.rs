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
    /// Encrypt item content on this device before it is uploaded (client-side; the server then stores only
    /// ciphertext, but still sees item names, kinds, sizes and timing). Give it the first time on each device;
    /// afterwards the folder remembers it. The passphrase comes from ACD_SYNC_PASSPHRASE or --passphrase-file,
    /// never from the command line, and is never written to disk. Lose it and the data is gone.
    #[arg(long)]
    encrypt: bool,
    /// File whose first line is the passphrase (an alternative to ACD_SYNC_PASSPHRASE; keep it readable by you only).
    #[arg(long)]
    passphrase_file: Option<std::path::PathBuf>,
    /// In an encrypted folder, also accept items the server holds unencrypted (for example from a device that
    /// has not turned encryption on yet). The next push re-uploads them encrypted.
    #[arg(long)]
    allow_unencrypted: bool,
}

/// The passphrase from the environment or a file, never from an argument.
#[cfg(feature = "sync")]
fn read_passphrase(file: Option<&std::path::Path>) -> Result<Option<String>, String> {
    if let Ok(p) = std::env::var("ACD_SYNC_PASSPHRASE") {
        if !p.is_empty() {
            return Ok(Some(p));
        }
    }
    let Some(f) = file else { return Ok(None) };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(m) = std::fs::metadata(f) {
            if m.permissions().mode() & 0o077 != 0 {
                eprintln!(
                    "warning: {} is readable by other users; run `chmod 600` on it",
                    f.display()
                );
            }
        }
    }
    let t = std::fs::read_to_string(f)
        .map_err(|e| format!("cannot read passphrase file {}: {e}", f.display()))?;
    let line = t.lines().next().unwrap_or("").trim_end_matches('\r');
    if line.is_empty() {
        return Err(format!("passphrase file {} is empty", f.display()));
    }
    Ok(Some(line.to_string()))
}

#[derive(Subcommand)]
enum SyncCmd {
    /// Show what pull and push would do, without changing anything.
    Status(Common),
    /// Download server changes. Local edits that clash are kept as "<name> (conflict from <device>, <date>)".
    Pull(Common),
    /// Upload local changes (edits, deletions, new files). Nothing on the server is overwritten silently.
    Push(Common),
    /// Trade a one-time pairing code for this device's own token (no SQL, no hand-made tokens).
    Pair(PairArgs),
    /// Show a one-time code (valid a few minutes) that adds another device. Needs a paired device.
    Invite(InviteArgs),
}

#[derive(Args, Clone)]
pub struct PairArgs {
    /// Server base URL; defaults to the hosted AVIDES server.
    #[arg(long)]
    server: Option<String>,
    /// The code shown by `acd sync invite` or the Sync window on a paired device, for example ABCD-2345.
    #[arg(long)]
    code: String,
    /// Name of this device (stored with its token so it can be recognised and revoked).
    #[arg(long, default_value = "acd-cli")]
    device: String,
}

#[derive(Args, Clone)]
pub struct InviteArgs {
    #[arg(long)]
    server: Option<String>,
    #[arg(long)]
    token: Option<String>,
}

#[cfg(not(feature = "sync"))]
pub fn run(_a: SyncArgs) -> Result<(), String> {
    Err("this build of acd has no sync support; rebuild with `cargo build --release -p acd --features sync`".into())
}

#[cfg(feature = "sync")]
pub fn run(a: SyncArgs) -> Result<(), String> {
    use acd_sync::http::HttpTransport;
    use acd_sync::http::DEFAULT_SERVER_URL;
    use acd_sync::{Outcome, Workspace};
    match &a.cmd {
        SyncCmd::Pair(p) => {
            let server = p.server.as_deref().unwrap_or(DEFAULT_SERVER_URL);
            let got = acd_sync::http::pair_claim(server, &p.code, &p.device)
                .map_err(|e| e.to_string())?;
            println!("Paired. This device's token id is {}.", got.token_id);
            println!("Keep this token private; set it for later commands:");
            println!("ACD_SYNC_TOKEN={}", got.token);
            return Ok(());
        }
        SyncCmd::Invite(i) => {
            let server = i.server.as_deref().unwrap_or(DEFAULT_SERVER_URL);
            let token = i
                .token
                .clone()
                .or_else(|| std::env::var("ACD_SYNC_TOKEN").ok())
                .ok_or("no token: pass --token or set ACD_SYNC_TOKEN")?;
            let inv = HttpTransport::new(server, &token)
                .pair_start()
                .map_err(|e| e.to_string())?;
            println!(
                "Pairing code: {} (one use, expires in {} minutes)",
                inv.code,
                inv.expires_in_secs / 60
            );
            return Ok(());
        }
        _ => {}
    }
    let (common, which) = match &a.cmd {
        SyncCmd::Status(c) => (c.clone(), 0),
        SyncCmd::Pull(c) => (c.clone(), 1),
        SyncCmd::Push(c) => (c.clone(), 2),
        SyncCmd::Pair(_) | SyncCmd::Invite(_) => unreachable!("handled above"),
    };
    let token = common
        .token
        .clone()
        .or_else(|| std::env::var("ACD_SYNC_TOKEN").ok())
        .ok_or("no token: pass --token or set ACD_SYNC_TOKEN")?;
    let t = HttpTransport::new(&common.server, &token);
    let mut ws =
        Workspace::open(&common.dir, common.device.as_deref()).map_err(|e| e.to_string())?;
    if common.encrypt || ws.is_encrypted() {
        let pass = read_passphrase(common.passphrase_file.as_deref())?.ok_or(
            "encryption needs a passphrase: set ACD_SYNC_PASSPHRASE or use --passphrase-file FILE",
        )?;
        ws.enable_encryption(&pass, None)
            .map_err(|e| e.to_string())?;
        ws.allow_unencrypted_from_server(common.allow_unencrypted);
    } else if std::env::var_os("ACD_SYNC_PASSPHRASE").is_some() {
        eprintln!("note: ACD_SYNC_PASSPHRASE is set but this folder is not encrypted; add --encrypt to turn encryption on");
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let fail = |e: acd_sync::SyncError| {
        if matches!(e, acd_sync::SyncError::PassphraseRequired) && !common.encrypt {
            format!("{e}. On a device that has not synced this folder encrypted yet, also pass --encrypt")
        } else {
            e.to_string()
        }
    };
    if which == 0 {
        let st = ws.status(&t).map_err(fail)?;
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
    .map_err(fail)?;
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
