//! The sync engine: a local manifest, change detection and the pull and push passes.
//!
//! Layout of a synced directory:
//!
//! ```text
//! projects/<name>.avides     kind project
//! presets/<name>.toml        kind preset
//! settings.json              kind setting (one item, id "settings")
//! .avides-sync/manifest.json per item: id, path, base_revision, hash of the last synced content
//! ```
//!
//! Rules (design note, "Conflicts"): nothing is overwritten silently. If both sides changed an item the
//! server version becomes the item and the local version is saved beside it as
//! "<name> (conflict from <device>, <date>)", which then uploads as a new item. Settings merge per key.
//! If one side edited and the other deleted, the edit is kept.

use crate::crypto::{self, Cipher, KdfParams};
use crate::model::*;
use crate::settings;
use crate::transport::{SyncError, Transport};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

pub const SETTINGS_ID: &str = "settings";
const SETTINGS_PATH: &str = "settings.json";
const MANIFEST_DIR: &str = ".avides-sync";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub kind: ItemKind,
    pub name: String,
    /// Relative path, `/` separated.
    pub path: String,
    /// The server revision this device last synced.
    pub base_revision: u64,
    /// The server's hash of the content at that revision (of the ciphertext when the item is encrypted).
    /// Empty means "never synced" (used while adopting an item).
    pub hash: String,
    /// SHA-256 of the local plaintext at that revision. This, not `hash`, is what change detection compares
    /// local files against, because ciphertext differs on every upload. Empty in manifests written before
    /// encryption existed, where it equals `hash`.
    #[serde(default)]
    pub plain_hash: String,
    /// True if the server's copy of this revision is encrypted.
    #[serde(default)]
    pub encrypted: bool,
}

impl Entry {
    /// Hash of the local plaintext as of the last sync.
    fn base_plain(&self) -> &str {
        if self.plain_hash.is_empty() {
            &self.hash
        } else {
            &self.plain_hash
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Manifest {
    pub device: String,
    pub cursor: u64,
    /// Set once encryption has been turned on for this folder. From then on a passphrase is required to
    /// sync it, so a forgotten passphrase can never upload content unencrypted by accident.
    #[serde(default)]
    pub encrypted: bool,
    pub items: BTreeMap<String, Entry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    UpToDate,
    Upload,
    UploadNew,
    DeleteRemote,
    Download,
    DownloadNew,
    DeleteLocal,
    /// Both sides changed; the string says how.
    Conflict(&'static str),
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Action::UpToDate => write!(f, "up to date"),
            Action::Upload => write!(f, "modified here (push)"),
            Action::UploadNew => write!(f, "new here (push)"),
            Action::DeleteRemote => write!(f, "deleted here (push deletes on server)"),
            Action::Download => write!(f, "changed on server (pull)"),
            Action::DownloadNew => write!(f, "new on server (pull)"),
            Action::DeleteLocal => write!(f, "deleted on server (pull deletes here)"),
            Action::Conflict(why) => write!(f, "CONFLICT: {why}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct StatusEntry {
    pub kind: ItemKind,
    pub name: String,
    pub path: String,
    pub action: Action,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Uploaded,
    UploadedNew,
    Downloaded,
    DeletedLocal,
    DeletedRemote,
    /// Both sides changed: server version kept, local version saved as a conflict copy.
    ConflictCopy,
    /// Settings merged key by key.
    Merged,
    /// Local deletion lost to a newer server edit; the edited item was restored.
    Restored,
    /// Local edit kept although the server deleted the item; it uploads as a new item.
    KeptLocal,
}

#[derive(Clone, Debug)]
pub struct Event {
    pub outcome: Outcome,
    pub path: String,
    pub detail: String,
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tag = match self.outcome {
            Outcome::Uploaded => "uploaded",
            Outcome::UploadedNew => "uploaded (new)",
            Outcome::Downloaded => "downloaded",
            Outcome::DeletedLocal => "deleted here",
            Outcome::DeletedRemote => "deleted on server",
            Outcome::ConflictCopy => "CONFLICT",
            Outcome::Merged => "merged",
            Outcome::Restored => "restored",
            Outcome::KeptLocal => "kept local",
        };
        if self.detail.is_empty() {
            write!(f, "{tag}: {}", self.path)
        } else {
            write!(f, "{tag}: {} ({})", self.path, self.detail)
        }
    }
}

#[derive(Debug, Default)]
pub struct Report {
    pub events: Vec<Event>,
}

impl Report {
    pub fn count(&self, o: Outcome) -> usize {
        self.events.iter().filter(|e| e.outcome == o).count()
    }
    pub fn conflicts(&self) -> usize {
        self.count(Outcome::ConflictCopy)
    }
}

pub struct Workspace {
    root: PathBuf,
    pub manifest: Manifest,
    cipher: Option<Cipher>,
    allow_plaintext: bool,
}

fn io<T>(r: std::io::Result<T>, what: &str) -> Result<T, SyncError> {
    r.map_err(|e| SyncError::Io(format!("{what}: {e}")))
}

fn sanitize(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c => c,
        })
        .collect();
    let s = s.trim().trim_start_matches('.').to_string();
    if s.is_empty() {
        "item".into()
    } else {
        s
    }
}

pub fn path_for(kind: ItemKind, name: &str) -> String {
    match kind {
        ItemKind::Project => format!("projects/{}.avides", sanitize(name)),
        ItemKind::Preset => format!("presets/{}.toml", sanitize(name)),
        ItemKind::Setting => SETTINGS_PATH.to_string(),
    }
}

struct LocalFile {
    kind: ItemKind,
    name: String,
    path: String,
}

impl Workspace {
    /// Open (or start) a synced directory. `device` names this device in conflict copies; when omitted the
    /// stored name is kept (default "device").
    pub fn open(root: &Path, device: Option<&str>) -> Result<Workspace, SyncError> {
        io(fs::create_dir_all(root), "create sync directory")?;
        let mpath = root.join(MANIFEST_DIR).join("manifest.json");
        let mut manifest: Manifest = match fs::read_to_string(&mpath) {
            Ok(t) => serde_json::from_str(&t).map_err(|e| {
                SyncError::Io(format!(
                    "manifest is damaged ({e}); delete {MANIFEST_DIR}/ to start over"
                ))
            })?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Manifest {
                device: "device".into(),
                ..Manifest::default()
            },
            Err(e) => return Err(SyncError::Io(format!("read manifest: {e}"))),
        };
        if let Some(d) = device {
            manifest.device = sanitize(d);
        }
        Ok(Workspace {
            root: root.to_path_buf(),
            manifest,
            cipher: None,
            allow_plaintext: false,
        })
    }

    /// Turn on client-side encryption for this folder (or supply the passphrase of a folder that already
    /// has it). The passphrase is kept in memory only; the manifest records just that encryption is on.
    /// Items that are already on the server unencrypted are uploaded again, encrypted, on the next push.
    pub fn enable_encryption(
        &mut self,
        passphrase: &str,
        params: Option<KdfParams>,
    ) -> Result<(), SyncError> {
        self.cipher = Some(Cipher::with_params(
            passphrase,
            params.unwrap_or(KdfParams::DEFAULT),
        )?);
        if !self.manifest.encrypted {
            self.manifest.encrypted = true;
            self.save()?;
        }
        Ok(())
    }

    /// Accept unencrypted items from the server in an encrypted folder (they are re-uploaded encrypted by the
    /// next push). Off by default: a server that swaps an item for plaintext is then reported, not believed.
    pub fn allow_unencrypted_from_server(&mut self, yes: bool) {
        self.allow_plaintext = yes;
    }

    pub fn is_encrypted(&self) -> bool {
        self.manifest.encrypted
    }

    fn require_mode(&self) -> Result<(), SyncError> {
        if self.manifest.encrypted && self.cipher.is_none() {
            return Err(SyncError::PassphraseRequired);
        }
        Ok(())
    }

    /// Text to send to the server for local plaintext.
    fn seal(&self, plain: &str) -> Result<String, SyncError> {
        match &self.cipher {
            Some(c) => c.seal(plain),
            None => Ok(plain.to_string()),
        }
    }

    /// Plaintext of server content, and whether the server's copy was encrypted.
    fn unseal(&self, path: &str, remote: &str) -> Result<(String, bool), SyncError> {
        if crypto::is_encrypted(remote) {
            match &self.cipher {
                None => Err(SyncError::PassphraseRequired),
                Some(c) => c.open(remote).map(|p| (p, true)).map_err(|e| match e {
                    SyncError::Crypto(m) => SyncError::Crypto(format!("{path}: {m}")),
                    e => e,
                }),
            }
        } else if self.cipher.is_some() && !self.allow_plaintext {
            Err(SyncError::Crypto(format!(
                "{path} is stored on the server without encryption, but this folder syncs encrypted. \
                 It was not downloaded. If you trust it (another device has not turned encryption on yet), \
                 pull again with unencrypted items allowed (`acd sync pull --allow-unencrypted`); the next push re-uploads it encrypted"
            )))
        } else {
            Ok((remote.to_string(), false))
        }
    }

    /// Before the first upload of a session, check the passphrase against one item that is already on the
    /// server, so a mistyped passphrase cannot start a second, incompatible set of encrypted items.
    fn verify_passphrase(&self, t: &dyn Transport) -> Result<(), SyncError> {
        let Some(c) = &self.cipher else { return Ok(()) };
        let all = t.list(0)?;
        for m in all.items.iter().filter(|m| !m.deleted) {
            let body = t.get(&m.id)?;
            if crypto::is_encrypted(&body.content) {
                c.open(&body.content)?;
                return Ok(());
            }
        }
        Ok(())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn save(&self) -> Result<(), SyncError> {
        let dir = self.root.join(MANIFEST_DIR);
        io(fs::create_dir_all(&dir), "create manifest dir")?;
        let text = serde_json::to_string_pretty(&self.manifest).expect("manifest serializes");
        write_atomic(&dir.join("manifest.json"), &text)
    }

    fn abs(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn read_local(&self, rel: &str) -> Result<Option<String>, SyncError> {
        match fs::read_to_string(self.abs(rel)) {
            Ok(t) => Ok(Some(t)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(SyncError::Io(format!("read {rel}: {e}"))),
        }
    }

    fn write_local(&self, rel: &str, content: &str) -> Result<(), SyncError> {
        write_atomic(&self.abs(rel), content)
    }

    fn scan(&self) -> Result<Vec<LocalFile>, SyncError> {
        let mut out = Vec::new();
        for (dir, ext, kind) in [
            ("projects", "avides", ItemKind::Project),
            ("presets", "toml", ItemKind::Preset),
        ] {
            let d = self.root.join(dir);
            let Ok(rd) = fs::read_dir(&d) else { continue };
            let mut names: Vec<String> = rd
                .filter_map(|e| e.ok())
                .filter(|e| e.path().is_file())
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| n.ends_with(&format!(".{ext}")))
                .collect();
            names.sort();
            for n in names {
                let stem = n[..n.len() - ext.len() - 1].to_string();
                out.push(LocalFile {
                    kind,
                    name: stem,
                    path: format!("{dir}/{n}"),
                });
            }
        }
        if self.root.join(SETTINGS_PATH).is_file() {
            out.push(LocalFile {
                kind: ItemKind::Setting,
                name: "settings".into(),
                path: SETTINGS_PATH.into(),
            });
        }
        Ok(out)
    }

    fn tracked_paths(&self) -> BTreeSet<String> {
        self.manifest
            .items
            .values()
            .map(|e| e.path.clone())
            .collect()
    }

    fn id_for_path(&self, path: &str) -> Option<&String> {
        self.manifest
            .items
            .iter()
            .find(|(_, e)| e.path == path)
            .map(|(id, _)| id)
    }

    /// A name (and its path) that nothing local uses yet, by appending " 2", " 3", ... when needed.
    fn unique(&self, kind: ItemKind, base: &str) -> (String, String) {
        let tracked = self.tracked_paths();
        let mut n = 1;
        loop {
            let name = if n == 1 {
                base.to_string()
            } else {
                format!("{base} {n}")
            };
            let path = path_for(kind, &name);
            if !tracked.contains(&path) && !self.abs(&path).exists() {
                return (name, path);
            }
            n += 1;
        }
    }

    // ---------------------------------------------------------------- status

    /// What `pull` and `push` would do. Reads the server list but changes nothing.
    pub fn status(&self, t: &dyn Transport) -> Result<Vec<StatusEntry>, SyncError> {
        self.require_mode()?;
        let remote: BTreeMap<String, ItemMeta> = t
            .list(self.manifest.cursor)?
            .items
            .into_iter()
            .map(|m| (m.id.clone(), m))
            .collect();
        let mut out = Vec::new();
        for (id, e) in &self.manifest.items {
            let local = self.read_local(&e.path)?.map(|c| hash_text(&c));
            let rem = remote.get(id).filter(|m| m.revision > e.base_revision);
            let action = match (&local, rem) {
                // An item that is still plaintext on the server is re-uploaded encrypted by the next push.
                (Some(h), None) if h == e.base_plain() => {
                    if self.cipher.is_some() && !e.encrypted {
                        Action::Upload
                    } else {
                        Action::UpToDate
                    }
                }
                (Some(_), None) => Action::Upload,
                (None, None) => Action::DeleteRemote,
                (None, Some(m)) if m.deleted => Action::UpToDate,
                (None, Some(_)) => Action::Conflict("deleted here, edited on the server"),
                (Some(h), Some(m)) if m.deleted => {
                    if h == e.base_plain() {
                        Action::DeleteLocal
                    } else {
                        Action::Conflict("edited here, deleted on the server")
                    }
                }
                (Some(h), Some(m)) => {
                    if h == e.base_plain() {
                        Action::Download
                    } else if self.cipher.is_none() && *h == m.hash {
                        // Only possible without encryption: ciphertext hashes never match plaintext.
                        Action::UpToDate
                    } else if e.kind == ItemKind::Setting {
                        Action::Conflict("settings changed on both sides (will merge per key)")
                    } else {
                        Action::Conflict("edited on both sides")
                    }
                }
            };
            out.push(StatusEntry {
                kind: e.kind,
                name: e.name.clone(),
                path: e.path.clone(),
                action,
            });
        }
        let tracked = self.tracked_paths();
        for f in self.scan()? {
            if !tracked.contains(&f.path) {
                out.push(StatusEntry {
                    kind: f.kind,
                    name: f.name,
                    path: f.path,
                    action: Action::UploadNew,
                });
            }
        }
        for m in remote.values() {
            if !m.deleted && !self.manifest.items.contains_key(&m.id) {
                out.push(StatusEntry {
                    kind: m.kind,
                    name: m.name.clone(),
                    path: path_for(m.kind, &m.name),
                    action: Action::DownloadNew,
                });
            }
        }
        Ok(out)
    }

    // ---------------------------------------------------------------- pull

    /// Apply server changes since the last pull. `now` is Unix seconds (for the conflict-copy date).
    pub fn pull(&mut self, t: &dyn Transport, now: u64) -> Result<Report, SyncError> {
        self.require_mode()?;
        let mut rep = Report::default();
        let resp = t.list(self.manifest.cursor)?;
        for meta in &resp.items {
            if !valid_id(&meta.id) {
                return Err(SyncError::Invalid(format!(
                    "server sent a bad id {:?}",
                    meta.id
                )));
            }
            if !self.manifest.items.contains_key(&meta.id) {
                if meta.deleted {
                    continue;
                }
                // Adopt as a new local item; reconcile does the rest (download, merge or conflict copy).
                let (name, path) = if meta.kind == ItemKind::Setting {
                    (meta.name.clone(), SETTINGS_PATH.to_string())
                } else {
                    let p = path_for(meta.kind, &meta.name);
                    if self.tracked_paths().contains(&p) {
                        self.unique(meta.kind, &meta.name)
                    } else {
                        (meta.name.clone(), p)
                    }
                };
                self.manifest.items.insert(
                    meta.id.clone(),
                    Entry {
                        kind: meta.kind,
                        name,
                        path,
                        base_revision: 0,
                        hash: String::new(),
                        plain_hash: String::new(),
                        encrypted: false,
                    },
                );
            }
            self.reconcile(t, &meta.id, meta, now, &mut rep)?;
            self.save()?;
        }
        self.manifest.cursor = resp.cursor;
        self.save()?;
        Ok(rep)
    }

    /// Bring one tracked item in line with a server meta that is newer than our base revision.
    fn reconcile(
        &mut self,
        t: &dyn Transport,
        id: &str,
        meta: &ItemMeta,
        now: u64,
        rep: &mut Report,
    ) -> Result<(), SyncError> {
        let e = self.manifest.items.get(id).cloned().expect("tracked item");
        if meta.revision <= e.base_revision {
            return Ok(());
        }
        let local = self.read_local(&e.path)?;
        let local_hash = local.as_ref().map(|c| hash_text(c));
        let never_synced = e.base_revision == 0;
        let local_deleted = local.is_none();
        let local_changed = local_hash.as_deref().is_some_and(|h| h != e.base_plain());
        let ev = |outcome, detail: &str| Event {
            outcome,
            path: e.path.clone(),
            detail: detail.to_string(),
        };

        if meta.deleted {
            if local_deleted {
                self.manifest.items.remove(id);
            } else if !local_changed {
                io(fs::remove_file(self.abs(&e.path)), "delete local file")?;
                self.manifest.items.remove(id);
                rep.events
                    .push(ev(Outcome::DeletedLocal, "deleted on another device"));
            } else {
                self.manifest.items.remove(id);
                rep.events.push(ev(
                    Outcome::KeptLocal,
                    "deleted on the server but edited here; it will upload as a new item",
                ));
            }
            return Ok(());
        }

        if self.cipher.is_none() && local_hash.as_deref() == Some(meta.hash.as_str()) {
            // Same content on both sides (for example the same edit made twice): just record it. (With
            // encryption the server's hash is of ciphertext, so equality is decided on plaintext below.)
            let en = self.manifest.items.get_mut(id).unwrap();
            en.base_revision = meta.revision;
            en.hash = meta.hash.clone();
            en.plain_hash = meta.hash.clone();
            en.encrypted = false;
            en.name = meta.name.clone();
            return Ok(());
        }

        if local_deleted || !local_changed {
            let body = t.get(id)?;
            if body.meta.deleted {
                return Ok(()); // deleted since the list; the next pull sees it
            }
            let (plain, was_enc) = self.unseal(&e.path, &body.content)?;
            if local.as_deref() != Some(plain.as_str()) {
                self.write_local(&e.path, &plain)?;
            }
            self.record(id, &body.meta, &plain, was_enc);
            let (o, d) = if local_deleted && !never_synced {
                (Outcome::Restored, "deleted here but edited on the server")
            } else {
                (Outcome::Downloaded, "")
            };
            rep.events.push(ev(o, d));
            return Ok(());
        }

        // Both sides changed, with different content.
        let body = t.get(id)?;
        if body.meta.deleted {
            return Ok(());
        }
        let local_text = local.expect("local present");
        let (remote_text, was_enc) = self.unseal(&e.path, &body.content)?;
        if remote_text == local_text {
            // The same edit on both sides (decided on plaintext, so it also works when encrypted).
            self.record(id, &body.meta, &remote_text, was_enc);
            return Ok(());
        }
        if e.kind == ItemKind::Setting {
            let merged = settings::merge_text(&local_text, &remote_text)?;
            self.write_local(&e.path, &merged)?;
            self.record(id, &body.meta, &remote_text, was_enc);
            // The merged file differs from the server's hash when we contributed keys, so push sends it.
            rep.events
                .push(ev(Outcome::Merged, "settings merged key by key"));
            return Ok(());
        }
        let base = format!(
            "{} (conflict from {}, {})",
            e.name,
            self.manifest.device,
            date_string(now)
        );
        let (cname, cpath) = self.unique(e.kind, &base);
        self.write_local(&cpath, &local_text)?;
        self.write_local(&e.path, &remote_text)?;
        self.record(id, &body.meta, &remote_text, was_enc);
        rep.events.push(Event {
            outcome: Outcome::ConflictCopy,
            path: e.path.clone(),
            detail: format!("server version kept; your version saved as \"{cname}\""),
        });
        Ok(())
    }

    /// Remember that this device is at revision `m` with local plaintext `plain`.
    fn record(&mut self, id: &str, m: &ItemMeta, plain: &str, encrypted: bool) {
        let en = self.manifest.items.get_mut(id).expect("tracked item");
        en.base_revision = m.revision;
        en.hash = m.hash.clone();
        en.plain_hash = hash_text(plain);
        en.encrypted = encrypted;
        en.name = m.name.clone();
    }

    // ---------------------------------------------------------------- push

    /// Upload local changes: edits, deletions, then new files. A 409 from the server is resolved with the
    /// same rules as `pull` (nothing is overwritten); conflict copies are uploaded as new items.
    pub fn push(&mut self, t: &dyn Transport, now: u64) -> Result<Report, SyncError> {
        self.require_mode()?;
        self.verify_passphrase(t)?;
        let mut rep = Report::default();
        let ids: Vec<String> = self.manifest.items.keys().cloned().collect();
        for id in ids {
            self.push_tracked(t, &id, now, &mut rep)?;
            self.save()?;
        }
        // New files (including conflict copies and kept-local files made above).
        let tracked = self.tracked_paths();
        for f in self.scan()? {
            if tracked.contains(&f.path) || self.id_for_path(&f.path).is_some() {
                continue;
            }
            self.push_new(t, f, now, &mut rep)?;
            self.save()?;
        }
        Ok(rep)
    }

    fn push_tracked(
        &mut self,
        t: &dyn Transport,
        id: &str,
        now: u64,
        rep: &mut Report,
    ) -> Result<(), SyncError> {
        for _attempt in 0..3 {
            let Some(e) = self.manifest.items.get(id).cloned() else {
                return Ok(());
            };
            let local = self.read_local(&e.path)?;
            match local {
                None => match t.delete(id, e.base_revision) {
                    Ok(_) | Err(SyncError::NotFound) => {
                        self.manifest.items.remove(id);
                        rep.events.push(Event {
                            outcome: Outcome::DeletedRemote,
                            path: e.path,
                            detail: String::new(),
                        });
                        return Ok(());
                    }
                    Err(SyncError::Conflict(m)) => {
                        // Edited elsewhere since we last synced: the edit wins over our deletion.
                        self.reconcile(t, id, &m, now, rep)?;
                        return Ok(());
                    }
                    Err(e) => return Err(e),
                },
                Some(c)
                    if hash_text(&c) == e.base_plain()
                        && !(self.cipher.is_some() && !e.encrypted) =>
                {
                    return Ok(())
                }
                Some(c) => {
                    let req = PutRequest {
                        kind: e.kind,
                        name: e.name.clone(),
                        base_revision: Some(e.base_revision),
                        content: self.seal(&c)?,
                    };
                    match t.put(id, &req) {
                        Ok(m) => {
                            self.record(id, &m, &c, self.cipher.is_some());
                            rep.events.push(Event {
                                outcome: Outcome::Uploaded,
                                path: e.path,
                                detail: format!("revision {}", m.revision),
                            });
                            return Ok(());
                        }
                        Err(SyncError::Conflict(m)) => {
                            self.reconcile(t, id, &m, now, rep)?;
                            if e.kind != ItemKind::Setting {
                                return Ok(());
                            }
                            // Settings: the merged file is pushed on the next attempt.
                        }
                        Err(e) => return Err(e),
                    }
                }
            }
        }
        Err(SyncError::Transport(
            "gave up after repeated conflicts; run pull and try again".into(),
        ))
    }

    fn push_new(
        &mut self,
        t: &dyn Transport,
        f: LocalFile,
        now: u64,
        rep: &mut Report,
    ) -> Result<(), SyncError> {
        let id = if f.kind == ItemKind::Setting {
            SETTINGS_ID.to_string()
        } else {
            new_id()
        };
        let content = self
            .read_local(&f.path)?
            .ok_or_else(|| SyncError::Io(format!("{} vanished", f.path)))?;
        if !valid_name(&f.name) {
            return Err(SyncError::Invalid(format!(
                "file name {:?} is not a valid item name",
                f.name
            )));
        }
        let req = PutRequest {
            kind: f.kind,
            name: f.name.clone(),
            base_revision: None,
            content: self.seal(&content)?,
        };
        match t.put(&id, &req) {
            Ok(m) => {
                self.manifest.items.insert(
                    id.clone(),
                    Entry {
                        kind: f.kind,
                        name: f.name,
                        path: f.path.clone(),
                        base_revision: m.revision,
                        hash: m.hash,
                        plain_hash: hash_text(&content),
                        encrypted: self.cipher.is_some(),
                    },
                );
                rep.events.push(Event {
                    outcome: Outcome::UploadedNew,
                    path: f.path,
                    detail: String::new(),
                });
                Ok(())
            }
            Err(SyncError::Conflict(m)) if f.kind == ItemKind::Setting => {
                // Another device created the settings item first: adopt it and merge.
                self.manifest.items.insert(
                    id.clone(),
                    Entry {
                        kind: f.kind,
                        name: f.name,
                        path: f.path,
                        base_revision: 0,
                        hash: String::new(),
                        plain_hash: String::new(),
                        encrypted: false,
                    },
                );
                self.reconcile(t, &id, &m, now, rep)?;
                self.push_tracked(t, &id, now, rep)
            }
            Err(e) => Err(e),
        }
    }
}

fn write_atomic(path: &Path, content: &str) -> Result<(), SyncError> {
    if let Some(p) = path.parent() {
        io(fs::create_dir_all(p), "create directory")?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".sync-tmp");
    let tmp = PathBuf::from(tmp);
    io(fs::write(&tmp, content), "write file")?;
    io(fs::rename(&tmp, path), "replace file")
}
