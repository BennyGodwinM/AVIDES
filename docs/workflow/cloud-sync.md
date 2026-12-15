# Cloud sync (command line)

AVIDES can keep your projects, presets and settings in step across devices through a small sync server.
It is opt-in and off by default: nothing is uploaded unless you turn it on and press Push (or run the
commands below). The desktop app has a Sync settings page, and the `acd` command line can do the same; the
browser version has no sync.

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

## The Sync settings page (desktop app)

Open it from **Project > Sync settings**, the **Sync** button in the header, or the command palette (Ctrl or
Cmd+K, type "sync"). It opens with the switch off and the sentence "Nothing is uploaded unless you turn this
on".

1. Turn the switch on and fill in the **Server URL** (for example `http://127.0.0.1:8787`), the **Token**
   (masked; Show reveals it), a **Device name** (used in conflict copies) and the **Folder** to sync (it holds
   `projects/*.avides`, `presets/*.toml` and `settings.json`).
2. **Check status** compares the folder with the server and changes nothing. The Status table counts items
   that are *New on server*, *Edited here*, in *Conflict* and *In sync*.
3. **Pull** brings server changes into the folder; **Push** sends your changes to the server. Both run in the
   background, so the app stays usable, and the page shows the **Last sync** time when one succeeds.
4. The **Conflicts** list names every conflict copy in the folder, for example
   `wing (conflict from ipad, 2026-12-15)`. Open both projects and keep the one you want.

Problems are written out in words: "wrong or revoked token", "the server is unreachable at ...", a missing
field, or a folder that cannot be used.

```{important}
The token is saved as plain text in this computer's local settings file (`sync.txt` in the same folder as the
theme and accessibility choices; on Linux and macOS it is readable only by you). It is never written into a
project file, so sharing a project never shares the token. Use a token you can revoke with
`acd-sync-server token --revoke`.
```

## Sync a folder from the command line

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
