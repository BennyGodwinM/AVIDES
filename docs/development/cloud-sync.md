# Cloud sync design (issue 175)

Status: first slice built (build-plan steps 1 and 2, plus step 3: the CLI and the UI settings page); see "What is built" at the
end. Decision (Benny, 2026-12-15): an AVIDES-hosted, self-hostable service. AVIDES stays fully usable
offline and without an account.

## Goals and limits

- Opt-in. Without signing in, AVIDES behaves exactly as before: no network calls, no account.
- Syncs three kinds of item across a user's devices (Windows, macOS, iPad, browser): **projects** (the
  `.avides` TOML text), **presets** (user-made constraint and requirements presets) and **settings**
  (units, theme, accessibility choices).
- Free to use. The server is small and self-hostable (a single binary plus a directory or SQLite file), so
  the open-source promise holds even if the hosted instance goes away.
- Not real-time collaboration. Two people editing one project at the same moment is a later step.

## Data model

Every item has an id (UUID), a kind, a name, a `revision` (integer, server assigned) and a content hash
(SHA-256 of the bytes). The content is stored as the file text itself, so the server can be inspected and
the data is never locked in. Each device keeps, per item, the `base_revision` it last synced.

## Protocol (HTTPS, JSON)

| Call | Purpose |
|---|---|
| `POST /v1/auth/device` | Start a device sign-in (code shown in the app, approved in a browser). |
| `GET /v1/items?since=<cursor>` | List changed items (id, kind, name, revision, hash, deleted). |
| `GET /v1/items/<id>` | Fetch the content of the current revision. |
| `PUT /v1/items/<id>` | Upload; body carries `base_revision`; refused with 409 if the server has moved on. |
| `DELETE /v1/items/<id>` | Mark deleted (kept 30 days so another device can learn about it). |

## Conflicts

Sync never overwrites silently. When a device uploads against an old `base_revision`, the server answers
409 and the client keeps both: the server version stays as the item, and the local version is saved
beside it as "<name> (conflict from <device>, <date>)". The user then picks one; for projects a text diff
of the TOML is shown. Settings merge key by key (latest write wins per key), because they are independent
values.

## Privacy and security

- Projects are design data and may be export-controlled or proprietary. Transport is TLS only; the server
  stores content encrypted at rest. A later option is client-side encryption with a passphrase, so the
  host cannot read projects; the protocol carries opaque bytes either way.
- Accounts: email sign-in with a one-time link, no password to leak. Device tokens are revocable.
- Nothing is uploaded unless the user turns sync on, and the settings page lists exactly what is synced.
- Deleting an account deletes its items.

## Build plan

1. `acd-sync` crate: item model, change detection against a local manifest, conflict-copy logic, a
   transport trait (so tests use an in-memory server), and the HTTP client behind a feature flag.
2. `acd-sync-server` crate: the protocol above over a directory store, runnable locally
   (`acd-sync-server --data ./data`), used by CI tests as the real peer.
3. CLI: `acd sync status | pull | push`, and a Settings page in the UI with sign-in, last sync time and
   conflicts list.

## Open items needing the owner

- Where the hosted instance runs, who pays for it, and the domain name.
- Whether to offer client-side encryption from the first release.

## What is built (first slice)

- UI: a Sync settings page in `acd-ui` (`sync_ui.rs`; desktop only, the browser shows "not available").
  Pull, Push and Check status run on a worker thread. The page shows the four status counts, the last sync
  time, the conflict copies and errors in words. Settings persist in `<config dir>/sync.txt`, never in a
  project file; the pure logic is unit tested without a display.

- `acd-sync` (crate): item model (id, kind, name, revision, SHA-256 hash), the local manifest with
  `base_revision` per item, change detection, pull and push, the conflict-copy rule exactly as above
  ("<name> (conflict from <device>, <date>)", both versions kept, nothing overwritten silently), the
  per-key settings merge, and the `Transport` trait with an in-memory server for tests. The HTTP client is
  behind the cargo feature `http`, off by default, so a default build has no network code.
- `acd-sync-server` (crate and binary): `GET /v1/items?since=`, `GET|PUT|DELETE /v1/items/<id>` over a
  directory store (`items/<id>/meta.json` and `content`, plain files, no database), deleted items kept 30
  days, and bearer device tokens issued with `acd-sync-server token` (only the SHA-256 of a token is stored;
  tokens can be listed and revoked while the server runs). Run it with
  `acd-sync-server --data DIR --listen 127.0.0.1:PORT`.
- CLI: `acd sync status|pull|push --server URL --token T --dir DIR` in a build with `--features sync`
  (see the user guide page "Cloud sync").
- Tests: unit and engine tests against the in-memory server, and an integration test that starts the real
  server on a free port and drives two devices through push, pull, a conflict, a delete and a settings merge.

### Rules the code follows where the note was open

- Directory layout on a device: `projects/<name>.avides`, `presets/<name>.toml`, `settings.json`.
  The settings are one item with the fixed id `settings`; the other ids are random UUIDs.
- Settings file format: `{ "key": { "value": ..., "updated": <unix seconds> } }`. Merging keeps, per key, the
  entry with the later `updated` (ties broken by comparing the value text, so every device agrees). Keys
  cannot be deleted yet (no tombstones).
- Edit against delete never loses the edit: if one device deleted an item that another edited, the edit is
  kept (restored, or uploaded again as a new item).
- Two items with the same name made on different devices both survive; the second is placed as `<name> 2`.
- A 409 on push is resolved immediately with the same rules as a pull, so pushing without pulling first is
  safe. The conflict copy is then uploaded as an ordinary new item.

### What is not built

- **Email sign-in and `POST /v1/auth/device`.** The server answers 501. Tokens are issued by hand on the
  server machine. One data directory is one account; there are no accounts, quotas or account deletion.
- **TLS.** The server speaks plain HTTP. For anything beyond localhost put a reverse proxy that terminates
  TLS in front of it; the bearer token is only as private as the connection that carries it. The client
  accepts `https://` URLs.
- **Encryption at rest and client-side encryption.** Content is stored as readable text on the server's
  disk. Use disk encryption on the host if that matters. Nothing in this slice hides projects from the
  server operator.
- **Sign-in in the UI.** The Sync settings page takes a pasted device token; there is no email sign-in flow.
  The page syncs only when you press Pull or Push (there is no background or automatic sync), and the token is
  kept as plain text in the local settings file `sync.txt` (owner-only on Unix).
- Rate limiting, request logging, token expiry, a conflict diff view, and syncing anything other than the
  three item kinds. Moving a file counts as a delete plus a new item.
