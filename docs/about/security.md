# Network use and project files

What AVIDES can send off your computer, and what a project file from someone else can do.

## Network connections

There is no telemetry and no account. These are all the places the code can use the network:

| Source file | What it contacts | When |
|---|---|---|
| `crates/acd-update/src/lib.rs` | `api.github.com` and GitHub release downloads | At start on the desktop unless **Settings > Updates** is off, and when you install an update |
| `crates/acd-ui/src/updater_web.rs` | The server the browser app came from (`version.json`) | At start and every ten minutes, unless **Settings > Updates** is off |
| `crates/acd-ui/web/sw.js` | The server the browser app came from | To keep the app available offline |
| `crates/acd-sync/src/http.rs` | The sync server you set | Only after you set up cloud sync |
| `crates/acd-ui/src/sync_ui_web.rs` | The sync server you set | Only after you set up cloud sync (browser) |
| `crates/acd-sync-server/src/lib.rs` | Listens for connections | Only when you run the sync server |
| `crates/acd-assistant/src/transport.rs` | `api.anthropic.com`, or the gateway you set | Only when you send a message in Ask Claude with your own key |
| `crates/acd-ui/src/assistant_net.rs` | `api.anthropic.com` | Only when you send a message in Ask Claude (browser) |

Links you click open in your own browser. External analysis tools are separate programs with their own behaviour.

A CI check fails when a source file starts using the network without a row here, and another runs the whole test suite on Linux with the network removed.

## Work offline

**Settings > Network > Work offline** blocks every connection in the table above that the app itself would make: update checks and downloads, cloud sync and Ask Claude. The same page lists the addresses for your setup. On the command line, set `ACD_OFFLINE=1`. External analysis tools are separate programs and are not covered.

## Project files and external tools

A project file can carry settings for the external analysis tools. It can never choose which program runs: program paths in a project file are ignored. It can ask for extra command-line arguments, commands typed into the program, or a template deck, and some templates are scripts. Those do nothing until you allow them:

- In the app, the **Tools** tab lists the exact lines and offers **Allow these settings**. Editing the lines or the template file asks again.
- On the command line, `acd tools run` refuses and names the lines. Set `ACD_TRUST_PROJECT_TOOLS=1` if you wrote the file or trust who did.
