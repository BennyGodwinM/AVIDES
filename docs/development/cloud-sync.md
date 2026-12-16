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
  should store content encrypted at rest (not built). Optional client-side encryption with a passphrase, so the
  host cannot read project content, is built: see "Client-side encryption" below. The protocol carries opaque
  text either way.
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
- Whether to offer client-side encryption from the first release. (It is built and opt-in; the owner still
  decides whether to recommend it by default.)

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
- **Encryption at rest on the server.** Unless the client encrypts (below), content is stored as readable text
  on the server's disk. Use disk encryption on the host if that matters.
- **Sign-in in the UI.** The Sync settings page takes a pasted device token; there is no email sign-in flow.
  The page syncs only when you press Pull or Push (there is no background or automatic sync), and the token is
  kept as plain text in the local settings file `sync.txt` (owner-only on Unix).
- Rate limiting, request logging, token expiry, a conflict diff view, and syncing anything other than the
  three item kinds. Moving a file counts as a delete plus a new item.

## Client-side encryption

Opt-in per workspace (`acd sync ... --encrypt`, or the Sync window switch). Implemented in
`crates/acd-sync/src/crypto.rs` and wired through `Workspace::enable_encryption`.

### Primitives (no home-made crypto)

| Purpose | Choice | Crate (licence) |
|---|---|---|
| Key from passphrase | Argon2id v1.3, default m = 19456 KiB, t = 2, p = 1 (the OWASP minimum for Argon2id), 32-byte key | `argon2` 0.5 (MIT OR Apache-2.0) |
| Content encryption | XChaCha20-Poly1305 (192-bit random nonce, 128-bit tag) | `chacha20poly1305` 0.10 (Apache-2.0 OR MIT) |
| Text armour | base64 (standard alphabet) | `base64` 0.22 (already in the lockfile) |
| Wiping | `zeroize` | `zeroize` (already in the lockfile) |

New lockfile entries from this change (all RustCrypto, dual MIT or Apache-2.0): `argon2`, `blake2`,
`base64ct`, `chacha20poly1305`, `chacha20` 0.9 (a second version next to the 0.10 that `rand` uses),
`poly1305`, `aead`, `cipher`, `inout`, `universal-hash`, `opaque-debug`. Random bytes come from the `getrandom`
crate the project already used for ids.

### Format

An encrypted item is text, so the unchanged protocol can carry it:

```text
AVIDES-ENCRYPTED v1
<base64( header(60 bytes) || ciphertext || 16-byte tag )>
header: "AVSE" | version=1 | kdf=1 (Argon2id) | aead=1 | 0 | m_kib u32 | t u32 | p u32 | salt[16] | nonce[24]
```

Every header byte is the AEAD's associated data, so the KDF parameters, salt and nonce cannot be altered
without failing authentication; a host cannot trade a client down to cheap parameters. A fresh random salt
and nonce are drawn for **every uploaded revision**; the key is therefore derived once per revision (cached
per salt within a session). A reader uses the parameters in the header (so the defaults can change later),
refuses versions it does not know, and refuses absurd parameters (more than 1 GiB, 16 passes or 16 lanes) so
a hostile server cannot make a client exhaust memory.

### What the server sees, and the hash decision

The server sees the item id, kind, **name**, revision, deletion flag, the ciphertext length and timing, and
`hash`. **The server-side `hash` is SHA-256 of the stored ciphertext text**, which is what the unchanged
server computes anyway. This is deliberate: a hash of the plaintext would let the host confirm a guess at the
content, and would let it recognise identical content across items. The price is that the server's hash can
no longer tell a client "same as my file".

The client therefore keeps a second hash in its manifest: `plain_hash`, the SHA-256 of the local plaintext
at the last sync. Change detection (edited here?) compares the local file with `plain_hash`, never with the
server hash. Deciding whether both sides made the same edit is done after decrypting. The manifest is local
and holds only hashes, never the passphrase or any content. Local files stay plaintext.

### Rules

- Wrong passphrase or modified item: `SyncError::WrongPassphrase`; pull aborts before writing the file, push
  aborts before uploading (it first opens one existing encrypted item on the server as a key check, so a typo
  cannot start a second set of items under a different key).
- A folder with `manifest.encrypted` set refuses to sync without a passphrase (`PassphraseRequired`).
- Encrypted workspace and a plaintext item on the server: refused unless `allow_unencrypted_from_server`; then
  it is accepted, flagged (`Entry.encrypted = false`) and re-uploaded encrypted by the next push.
- Plaintext workspace and an encrypted item: `PassphraseRequired`.
- Enabling encryption on a folder whose items were synced in plaintext marks them for re-upload.
- Conflicts and settings merge run on plaintext; conflict copies are sealed on upload like any item.
- Existing manifests load unchanged (`plain_hash` empty falls back to `hash`).

### Not protected, not claimed

Names, kinds, sizes, item count, timing and token identity are visible. A malicious server can delete items or
serve an older revision of an item (each item is authenticated alone; there is no signed item list or
rollback counter). No forward secrecy: one passphrase protects all revisions. No passphrase rotation: to
change it, create a new folder and server, or re-encrypt by hand. The passphrase lives in process memory
while in use (cleared when the cipher is dropped, but not protected against a memory dump or swap). Argon2id
cost is only as good as the passphrase. A lost passphrase means lost data; there is no recovery key.
The code has not had an independent cryptographic review.

### Tests

`crates/acd-sync/src/crypto.rs` (round trip, fresh salt/nonce, every single-byte flip rejected, truncation,
wrong passphrase, KDF parameters and version stored in the header, default parameters, version and range
checks), `crates/acd-sync/tests/encryption.rs` (two devices on the in-memory server, wrong passphrase on pull
and push, missing passphrase, server tampering, conflict copies, identical edits, settings merge, delete,
migration of plaintext items, mixed servers), and `crates/acd-sync-server/tests/encrypted.rs` (two devices
against the real HTTP server; every file in the server's data directory is read back and must contain none of
the plaintext).
