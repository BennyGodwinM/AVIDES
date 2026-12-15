//! Cloud sync client core (issue 175, build-plan step 1; see docs/development/cloud-sync.md).
//!
//! * [`model`]: item ids, kinds, revisions and SHA-256 hashes.
//! * [`transport`]: the [`Transport`] trait plus an in-memory server for tests.
//! * [`engine`]: the local manifest, change detection, pull, push and conflict copies.
//! * [`settings`]: the per-key settings merge.
//! * `http` (cargo feature `http`, off by default): the HTTP client for `acd-sync-server`.
//!
//! Nothing here touches the network unless a caller builds an `HttpTransport` and passes it in.

pub mod engine;
pub mod model;
pub mod settings;
pub mod transport;

#[cfg(feature = "http")]
pub mod http;

pub use engine::{Action, Event, Outcome, Report, StatusEntry, Workspace};
pub use model::{ItemBody, ItemKind, ItemMeta, ListResponse, PutRequest};
pub use transport::{MemoryServer, SyncError, Transport};
