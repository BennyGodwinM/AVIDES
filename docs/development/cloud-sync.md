# Cloud sync design (issue 175)

Status: design. Decision (Benny, 2026-12-15): an AVIDES-hosted service. Nothing here ships until the
client module and the reference server below are built and tested; AVIDES stays fully usable offline and
without an account.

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
