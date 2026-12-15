# Cloud sync (command line)

AVIDES can keep your projects, presets and settings in step across devices through a small sync server.
It is opt-in and off by default: nothing is uploaded unless you run these commands, and a normal AVIDES
build contains no sync code. This first version is command line only; there is no settings page in the
app yet.

```{note}
The server speaks plain HTTP and keeps your files as readable text. Run it on your own machine or put a
reverse proxy that provides HTTPS in front of it. Sign-in by email and client-side encryption are not built.
```

## Set up a server

```bash
cargo build --release -p acd-sync-server
acd-sync-server token --data ./data --label laptop     # prints a device token once
acd-sync-server token --data ./data --label ipad       # one token per device
acd-sync-server --data ./data --listen 127.0.0.1:8787
```

`acd-sync-server token --data ./data --list` shows token ids and labels; `--revoke ID` stops a token
immediately. One data directory is one account: everyone who holds a token sees the same items.

## Sync a folder

Build the `acd` command with the feature, then point it at a folder that holds `projects/*.avides`,
`presets/*.toml` and `settings.json`:

```bash
cargo build --release -p acd --features sync
export ACD_SYNC_TOKEN=avs_...          # keeps the token out of your shell history
acd sync status --server http://127.0.0.1:8787 --dir ~/avides --device laptop
acd sync push   --server http://127.0.0.1:8787 --dir ~/avides
acd sync pull   --server http://127.0.0.1:8787 --dir ~/avides
```

`status` changes nothing and lists, for every item, whether it is up to date, modified here (push), changed
on the server (pull), new, deleted, or in conflict. `--device` names this device; it is remembered after the
first `pull` or `push`.

## Conflicts

Sync never overwrites silently. If a project was changed on two devices, the server version stays as the
project and your version is saved beside it as `<name> (conflict from <device>, <date>)`; the copy is itself
synced, so every device ends up with both. Open both and keep the one you want (delete the other).
Settings merge key by key and the most recent change to each key wins. If one device deletes an item that
another device edited, the edit is kept.
