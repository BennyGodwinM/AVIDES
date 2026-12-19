//! Directory store: `data/state.json`, `data/items/<id>/{meta.json,content}`. No external database.
//! Every write goes to a temporary file and is renamed into place, under one lock, so a crash leaves
//! either the old or the new version of a file. Content is stored as plain text (not encrypted at rest).

use acd_sync::model::*;
use acd_sync::{SyncError, Transport};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Deleted items are kept this long so other devices can learn about the deletion (design note).
pub const TOMBSTONE_SECS: u64 = 30 * 24 * 3600;

#[derive(Serialize, Deserialize)]
struct StoredMeta {
    #[serde(flatten)]
    meta: ItemMeta,
    seq: u64,
    deleted_at: Option<u64>,
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    seq: u64,
}

pub struct Store {
    dir: PathBuf,
    lock: Mutex<()>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn ioe(what: &str, e: std::io::Error) -> SyncError {
    SyncError::Io(format!("{what}: {e}"))
}

fn write_atomic(path: &Path, content: &str) -> Result<(), SyncError> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, content).map_err(|e| ioe("write", e))?;
    fs::rename(&tmp, path).map_err(|e| ioe("rename", e))
}

impl Store {
    pub fn open(dir: &Path) -> Result<Store, SyncError> {
        fs::create_dir_all(dir.join("items")).map_err(|e| ioe("create data dir", e))?;
        Ok(Store {
            dir: dir.to_path_buf(),
            lock: Mutex::new(()),
        })
    }

    fn item_dir(&self, id: &str) -> PathBuf {
        self.dir.join("items").join(id)
    }

    fn state(&self) -> Result<State, SyncError> {
        match fs::read_to_string(self.dir.join("state.json")) {
            Ok(t) => {
                serde_json::from_str(&t).map_err(|e| SyncError::Io(format!("state.json: {e}")))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
            Err(e) => Err(ioe("read state", e)),
        }
    }

    fn next_seq(&self) -> Result<u64, SyncError> {
        let mut s = self.state()?;
        s.seq += 1;
        write_atomic(
            &self.dir.join("state.json"),
            &serde_json::to_string(&s).unwrap(),
        )?;
        Ok(s.seq)
    }

    fn read_meta(&self, id: &str) -> Result<Option<StoredMeta>, SyncError> {
        match fs::read_to_string(self.item_dir(id).join("meta.json")) {
            Ok(t) => serde_json::from_str(&t)
                .map(Some)
                .map_err(|e| SyncError::Io(format!("meta.json of {id}: {e}"))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(ioe("read meta", e)),
        }
    }

    fn write_meta(&self, m: &StoredMeta) -> Result<(), SyncError> {
        let d = self.item_dir(&m.meta.id);
        fs::create_dir_all(&d).map_err(|e| ioe("create item dir", e))?;
        write_atomic(
            &d.join("meta.json"),
            &serde_json::to_string_pretty(m).unwrap(),
        )
    }

    fn all_meta(&self) -> Result<Vec<StoredMeta>, SyncError> {
        let mut v = Vec::new();
        for e in fs::read_dir(self.dir.join("items")).map_err(|e| ioe("list items", e))? {
            let e = e.map_err(|e| ioe("list items", e))?;
            if let Some(id) = e.file_name().to_str() {
                if valid_id(id) {
                    // One unreadable item must not break every listing: skip it and say so.
                    match self.read_meta(id) {
                        Ok(Some(m)) => v.push(m),
                        Ok(None) => {}
                        Err(e) => eprintln!("skipping unreadable item {id}: {e}"),
                    }
                }
            }
        }
        Ok(v)
    }

    /// Remove tombstones older than [`TOMBSTONE_SECS`]. Returns how many were removed.
    pub fn purge(&self, now_secs: u64) -> Result<usize, SyncError> {
        let _g = self.lock.lock().unwrap();
        let mut n = 0;
        for m in self.all_meta()? {
            if m.meta.deleted
                && m.deleted_at
                    .is_some_and(|t| now_secs.saturating_sub(t) > TOMBSTONE_SECS)
            {
                fs::remove_dir_all(self.item_dir(&m.meta.id)).map_err(|e| ioe("purge", e))?;
                n += 1;
            }
        }
        Ok(n)
    }
}

impl Transport for Store {
    fn list(&self, since: u64) -> Result<ListResponse, SyncError> {
        let _g = self.lock.lock().unwrap();
        let cursor = self.state()?.seq;
        let mut v: Vec<StoredMeta> = self
            .all_meta()?
            .into_iter()
            .filter(|m| m.seq > since)
            .collect();
        v.sort_by_key(|m| m.seq);
        Ok(ListResponse {
            cursor,
            items: v.into_iter().map(|m| m.meta).collect(),
        })
    }

    fn get(&self, id: &str) -> Result<ItemBody, SyncError> {
        if !valid_id(id) {
            return Err(SyncError::NotFound);
        }
        let _g = self.lock.lock().unwrap();
        let m = self.read_meta(id)?.ok_or(SyncError::NotFound)?;
        let content = if m.meta.deleted {
            String::new()
        } else {
            fs::read_to_string(self.item_dir(id).join("content"))
                .map_err(|e| ioe("read content", e))?
        };
        Ok(ItemBody {
            meta: m.meta,
            content,
        })
    }

    fn put(&self, id: &str, req: &PutRequest) -> Result<ItemMeta, SyncError> {
        if !valid_id(id) || !valid_name(&req.name) {
            return Err(SyncError::Invalid("bad id or name".into()));
        }
        let _g = self.lock.lock().unwrap();
        let cur = self.read_meta(id)?;
        let revision = match (&cur, req.base_revision) {
            (None, None) => 1,
            (None, Some(_)) => return Err(SyncError::NotFound),
            (Some(c), Some(b)) if c.meta.revision == b => b + 1,
            (Some(c), _) => return Err(SyncError::Conflict(c.meta.clone())),
        };
        let seq = self.next_seq()?;
        let meta = ItemMeta {
            id: id.to_string(),
            kind: req.kind,
            name: req.name.clone(),
            revision,
            hash: hash_text(&req.content),
            deleted: false,
        };
        fs::create_dir_all(self.item_dir(id)).map_err(|e| ioe("create item dir", e))?;
        // Content first, then meta: a crash in between leaves the old meta pointing at newer content
        // only until the client retries, never a meta without content.
        write_atomic(&self.item_dir(id).join("content"), &req.content)?;
        self.write_meta(&StoredMeta {
            meta: meta.clone(),
            seq,
            deleted_at: None,
        })?;
        Ok(meta)
    }

    fn delete(&self, id: &str, base_revision: u64) -> Result<ItemMeta, SyncError> {
        if !valid_id(id) {
            return Err(SyncError::NotFound);
        }
        let _g = self.lock.lock().unwrap();
        let mut m = self.read_meta(id)?.ok_or(SyncError::NotFound)?;
        if m.meta.deleted {
            return Ok(m.meta);
        }
        if m.meta.revision != base_revision {
            return Err(SyncError::Conflict(m.meta));
        }
        m.seq = self.next_seq()?;
        m.meta.revision += 1;
        m.meta.deleted = true;
        m.meta.hash = hash_text("");
        m.deleted_at = Some(now());
        self.write_meta(&m)?;
        let _ = fs::remove_file(self.item_dir(id).join("content"));
        Ok(m.meta)
    }
}
