use acd_sync_server::{auth, serve, App};
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Parser)]
#[command(
    name = "acd-sync-server",
    about = "AVIDES cloud sync reference server (plain HTTP; put a TLS reverse proxy in front)"
)]
struct Cli {
    /// Data directory (created if missing). One directory is one account.
    #[arg(long, global = true, default_value = "./data")]
    data: PathBuf,
    /// Address to listen on.
    #[arg(long, default_value = "127.0.0.1:8787")]
    listen: String,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Issue a device token (printed once), or list or revoke tokens.
    Token {
        /// A label for the device, for example "laptop".
        #[arg(long, default_value = "device")]
        label: String,
        /// List issued tokens (ids and labels only).
        #[arg(long)]
        list: bool,
        /// Revoke the token with this id.
        #[arg(long)]
        revoke: Option<String>,
    },
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("acd-sync-server: {e}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<(), String> {
    match cli.cmd {
        Some(Cmd::Token {
            label,
            list,
            revoke,
        }) => {
            if list {
                for t in auth::list(&cli.data) {
                    println!("{}  {}  created {}", t.id, t.label, t.created);
                }
            } else if let Some(id) = revoke {
                if auth::revoke(&cli.data, &id).map_err(|e| e.to_string())? {
                    println!("revoked {id}");
                } else {
                    return Err(format!("no token with id {id}"));
                }
            } else {
                let (id, token) = auth::issue(&cli.data, &label).map_err(|e| e.to_string())?;
                println!("token id: {id}");
                println!("token:    {token}");
                eprintln!("Keep this token secret; it is not stored and cannot be shown again.");
            }
            Ok(())
        }
        None => {
            let app = Arc::new(App::open(cli.data.clone()).map_err(|e| e.to_string())?);
            let purged = app.store.purge(now()).map_err(|e| e.to_string())?;
            if purged > 0 {
                eprintln!("purged {purged} deleted items older than 30 days");
            }
            if auth::list(&cli.data).is_empty() {
                eprintln!(
                    "no device tokens yet: run `acd-sync-server token --data {}`",
                    cli.data.display()
                );
            }
            let running = serve(&cli.listen, app, 8)?;
            eprintln!(
                "listening on http://{} (plain HTTP: terminate TLS in a reverse proxy)",
                running.addr()
            );
            running.wait();
            Ok(())
        }
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
