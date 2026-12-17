# Cloud sync (command line)

AVIDES can keep your projects, presets and settings in step across devices through a small sync server.
It is opt-in and off by default: nothing is uploaded unless you turn it on and press Push (or run the
commands below). The desktop app has a Sync settings page, and the `acd` command line can do the same; the
browser version has its own simpler Sync window (see "Sync in the browser").

```{note}
The server speaks plain HTTP. By default it keeps your files as readable text; turn on
[client-side encryption](#encrypting-your-content) to keep project content unreadable to whoever runs the
server. Run the server on your own machine or put a reverse proxy that provides HTTPS in front of it.
Sign-in by email is not built.
```

## Hosted option: Supabase (free tier)

Instead of running `acd-sync-server`, the same protocol can run on a free Supabase project: a Postgres schema
plus one Edge Function (`supabase/functions/sync`, schema in `supabase/migrations`). The Sync window opens with
this hosted server already filled in, so there is no address or token to type.

**Adding a device (pairing).** On a device that already syncs, press **Add another device** in the Sync window
(or run `acd sync invite`): it shows a one-time code such as `ABCD-2345`, valid for ten minutes. On the new
device open the Sync window, type the code and press **Pair this device** (or run
`acd sync pair --code ABCD-2345`). The new device gets its own token, kept only on that device, so you never
copy a token by hand. A code works once; ten wrong codes in ten minutes lock pairing for ten minutes.
The very first device needs one code minted by the server's owner (`select sync_pair_start(60);` in the
Supabase SQL editor); after that, everything is done from the app.

Under the hood the Edge Function stores only SHA-256 hashes of tokens and codes, row level security is on with
no public policy, and only the Edge Function (service role) touches the data.

Free tier limits (Supabase docs, December 2026): 500 MB database (read-only beyond that), 5 GB egress a
month, 500,000 Edge Function calls a month, two active free projects per account. A project file is tens of
kilobytes, so one user stays far below all of them. Free projects are **paused after about a week without
activity**; restore from the Supabase dashboard (no data is lost). `.github/workflows/sync-keepalive.yml`
pings the endpoint every few days to help avoid that.

## Sync in the browser

A browser has no folder, so the web version works on whole projects. Open **Sync** in the header, type a
pairing code from a device that already syncs, and press **Pair this browser**. The window then lists the
projects on the server: **Open** loads one into the app, and **Save to server** saves the open project (to the
same item if you opened it from the list, otherwise under the project's name). If the server's copy changed
since you opened it, your version is saved beside it as `<name> (conflict from web, <date>)`; nothing is
overwritten. The browser keeps its token in this browser's localStorage only, and **Forget this browser**
removes it.

**Encryption in the browser.** Turn on **Encrypt project content** and type the passphrase: the browser then
encrypts every save and decrypts what it opens with the same format and passphrase as the desktop app
(Argon2id + XChaCha20-Poly1305, done in the page itself, so the server only ever sees ciphertext). Opening an
encrypted project without the passphrase, or with a wrong one, changes nothing and says so. The passphrase is
never stored unless you switch on **Remember for this tab**, which keeps it in the tab's session storage until the tab is closed (a reload does not ask again). Key derivation runs in a background Web Worker, so the page stays responsive while it works and shows "Opening, decrypting if needed…" or "Encrypting…".
A desktop folder that syncs encrypted refuses plain items from the server, so keep the switch the same on
every device.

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
3. Optionally switch on **Encrypt project content** and type a passphrase (see [Encrypting your content](#encrypting-your-content)).
4. **Pull** brings server changes into the folder; **Push** sends your changes to the server. Both run in the
   background, so the app stays usable, and the page shows the **Last sync** time when one succeeds.
5. The **Conflicts** list names every conflict copy in the folder, for example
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

## Encrypting your content

Encryption is optional and per folder. When it is on, `acd` (or the Sync window) encrypts the text of each
project, preset and the settings file **on your device** before upload, so the server stores only
ciphertext.

```bash
export ACD_SYNC_TOKEN=avs_...
export ACD_SYNC_PASSPHRASE='a long passphrase'      # not on the command line, so not in shell history
acd sync push --server http://127.0.0.1:8787 --dir ~/avides --encrypt
# on every other device, the first time:
acd sync pull --server http://127.0.0.1:8787 --dir ~/avides2 --encrypt
```

Give `--encrypt` the first time on each device; the folder remembers it. The passphrase comes from
`ACD_SYNC_PASSPHRASE` or from `--passphrase-file FILE` (first line of the file; keep it readable by you only,
`chmod 600`). There is deliberately no `--passphrase VALUE` option. In the Sync window, switch on **Encrypt
project content** and type the passphrase into the masked field.

**The passphrase is not stored anywhere.** The app keeps what you type in memory until you close it and asks
again next time. `acd` reads it fresh on every run. **If you lose it, the encrypted data cannot be
recovered**, by you or by anyone else. Use the same passphrase on every device.

What is protected, and what is not:

| | Protected? |
|---|---|
| Content of projects, presets and the settings file | Yes: encrypted before upload (Argon2id from your passphrase, XChaCha20-Poly1305, a fresh random salt and nonce for every uploaded revision). Changing a stored byte is detected when you pull. |
| Item **names** (for example the project's file name) and **kinds** (project, preset, setting) | **No.** The server needs them to list items. Do not put secrets in file names. |
| Item **sizes** (the stored text is about a third larger than the content, plus about 125 bytes), the **number** of items, **when** you sync and from which token | **No.** The server sees all of it. |
| A server that **deletes** an item, or **hands back an older revision** | **Not detected.** Authentication covers each item's bytes, not the set of items or their order. |
| Your files **on your own disk** | **No.** They stay readable text; use disk encryption for that. |
| The **token** | Not related: it is stored as before. |
| Someone who **watches while the app runs** on your device, or steals the passphrase | No. The passphrase is in memory while the app is open. |

There is no forward secrecy: anyone who learns the passphrase can decrypt every revision they have copied
from the server, past and future. A weak passphrase can be guessed offline by whoever holds the stored data;
the key derivation slows that down but cannot stop it, so choose a long one.

Rules to know:

- **Wrong passphrase.** Pull, push and status stop with "could not decrypt: wrong passphrase, or the stored item
  was changed or damaged". Nothing is written locally and nothing is uploaded. The two causes cannot be told
  apart, because the cipher only says the check failed.
- **No passphrase on an encrypted folder.** Once a folder has been synced encrypted it refuses to sync without
  the passphrase, so a forgotten variable can never upload plaintext by accident.
- **Turning it on later.** Items already on the server as plaintext are uploaded again, encrypted, by the next
  push (the old revision stays in the server's history if it keeps one).
- **Mixing.** The server can hold encrypted and plaintext items. A device without the passphrase stops with a
  clear message instead of writing ciphertext into a project. An encrypted folder refuses plaintext items
  from the server (they could have been swapped in by the host); `--allow-unencrypted` accepts them and the next
  push encrypts them.
- **Conflicts** work as before and are decided on the decrypted text. The conflict copy is encrypted like any
  other item. Two devices that make the identical edit do not conflict.
- **Status** cannot tell whether an item is unchanged on the server without decrypting it, so after a change
  elsewhere it may say "conflict" for an item that a pull will resolve without one.
- Every revision has its own salt, so each item costs one key derivation (about 25 ms in a release build on the test machine; much slower in a debug build) on pull and on push.
