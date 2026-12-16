//! The transport boundary. The engine only talks to a server through this trait, so tests use
//! [`MemoryServer`] and the real thing is the HTTP client (feature `http`) against `acd-sync-server`.

use crate::model::*;
use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    /// The server has moved on; carries the server's current metadata (HTTP 409).
    #[error("conflict: the server has revision {} of this item", .0.revision)]
    Conflict(ItemMeta),
    #[error("not found on the server")]
    NotFound,
    #[error("the server refused the token (unauthorized)")]
    Unauthorized,
    #[error("invalid request: {0}")]
    Invalid(String),
    #[error("transport error: {0}")]
    Transport(String),
    #[error("local file error: {0}")]
    Io(String),
    /// An encrypted item could not be opened. The cipher cannot tell a wrong passphrase from a changed
    /// item, so the message names both.
    #[error("could not decrypt: wrong passphrase, or the stored item was changed or damaged; nothing was changed here")]
    WrongPassphrase,
    /// Encrypted items exist (or this folder is set to sync encrypted) but no passphrase was given.
    #[error("this folder syncs encrypted content, so a passphrase is needed (set ACD_SYNC_PASSPHRASE, or enter it in the Sync window); nothing was changed")]
    PassphraseRequired,
    /// Any other encryption problem (unknown format version, plaintext where encryption is required, ...).
    #[error("encryption: {0}")]
    Crypto(String),
}

pub trait Transport {
    /// Items changed after `since` (use 0 for everything), including deleted ones.
    fn list(&self, since: u64) -> Result<ListResponse, SyncError>;
    fn get(&self, id: &str) -> Result<ItemBody, SyncError>;
    /// Create (`base_revision: None`) or update. `Conflict` if the server's revision differs.
    fn put(&self, id: &str, req: &PutRequest) -> Result<ItemMeta, SyncError>;
    /// Mark deleted. `Conflict` if the server's revision differs from `base_revision`.
    fn delete(&self, id: &str, base_revision: u64) -> Result<ItemMeta, SyncError>;
}

struct MemItem {
    meta: ItemMeta,
    content: String,
    seq: u64,
}

#[derive(Default)]
struct MemState {
    seq: u64,
    items: BTreeMap<String, MemItem>,
}

/// An in-memory server with the same rules as the real one, for tests.
#[derive(Default)]
pub struct MemoryServer {
    state: Mutex<MemState>,
}

impl MemoryServer {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Transport for MemoryServer {
    fn list(&self, since: u64) -> Result<ListResponse, SyncError> {
        let s = self.state.lock().unwrap();
        let mut v: Vec<&MemItem> = s.items.values().filter(|i| i.seq > since).collect();
        v.sort_by_key(|i| i.seq);
        Ok(ListResponse {
            cursor: s.seq,
            items: v.into_iter().map(|i| i.meta.clone()).collect(),
        })
    }

    fn get(&self, id: &str) -> Result<ItemBody, SyncError> {
        let s = self.state.lock().unwrap();
        let i = s.items.get(id).ok_or(SyncError::NotFound)?;
        Ok(ItemBody {
            meta: i.meta.clone(),
            content: i.content.clone(),
        })
    }

    fn put(&self, id: &str, req: &PutRequest) -> Result<ItemMeta, SyncError> {
        if !valid_id(id) || !valid_name(&req.name) {
            return Err(SyncError::Invalid("bad id or name".into()));
        }
        let mut s = self.state.lock().unwrap();
        let revision = match (s.items.get(id), req.base_revision) {
            (None, None) => 1,
            (None, Some(_)) => return Err(SyncError::NotFound),
            (Some(cur), Some(b)) if cur.meta.revision == b => b + 1,
            (Some(cur), _) => return Err(SyncError::Conflict(cur.meta.clone())),
        };
        s.seq += 1;
        let meta = ItemMeta {
            id: id.to_string(),
            kind: req.kind,
            name: req.name.clone(),
            revision,
            hash: hash_text(&req.content),
            deleted: false,
        };
        let seq = s.seq;
        s.items.insert(
            id.to_string(),
            MemItem {
                meta: meta.clone(),
                content: req.content.clone(),
                seq,
            },
        );
        Ok(meta)
    }

    fn delete(&self, id: &str, base_revision: u64) -> Result<ItemMeta, SyncError> {
        let mut s = self.state.lock().unwrap();
        let cur = s.items.get(id).ok_or(SyncError::NotFound)?;
        if cur.meta.deleted {
            return Ok(cur.meta.clone());
        }
        if cur.meta.revision != base_revision {
            return Err(SyncError::Conflict(cur.meta.clone()));
        }
        s.seq += 1;
        let seq = s.seq;
        let i = s.items.get_mut(id).unwrap();
        i.meta.revision += 1;
        i.meta.deleted = true;
        i.content.clear();
        i.meta.hash = hash_text("");
        i.seq = seq;
        Ok(i.meta.clone())
    }
}
