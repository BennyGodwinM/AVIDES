//! Snapshot store: `<project>.acd-snapshots/` next to the project file.
//!
//! Layout: one `sNNNN.json` per snapshot plus a `HEAD` file naming the snapshot the working copy
//! descends from. Saving makes the new snapshot a child of HEAD and moves HEAD to it; restoring an
//! older snapshot moves HEAD back, so the next save branches. Nothing in the project file itself
//! changes, and deleting the folder removes all history.

use crate::baseline::Baseline;
use crate::summary::{summarize, ResultSummary};
use crate::time::now_unix;
use crate::vfs;
use acd_core::Project;
use serde::{Deserialize, Serialize};
#[cfg(test)]
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("{0}")]
    Io(String),
    #[error("project is not valid: {0}")]
    Project(String),
    #[error("no snapshot matches '{0}'")]
    NotFound(String),
    #[error("'{0}' matches more than one snapshot ({1}); use the id")]
    Ambiguous(String, String),
    #[error("a snapshot named '{0}' already exists")]
    NameTaken(String),
    #[error("snapshot names must be non-empty and must not contain '@'")]
    BadName,
    #[error("'{0}' is a baseline and cannot be changed or deleted; save a new baseline instead")]
    Locked(String),
    #[error("a baseline needs a name")]
    Unnamed,
}

type Result<T> = std::result::Result<T, StoreError>;

fn io<E: std::fmt::Display>(what: &str, path: &Path, e: E) -> StoreError {
    StoreError::Io(format!("{what} {}: {e}", path.display()))
}

/// Why a snapshot was taken automatically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoReason {
    /// Before the optimizer's result is applied to the project.
    OptimizerApply,
    /// Before a requirements set is imported into the project.
    ImportRequirements,
    /// Before restoring another snapshot over unsaved work.
    Restore,
    /// Before any other bulk edit (preset, tool result, ...).
    BulkEdit,
}

impl AutoReason {
    pub fn label(self) -> &'static str {
        match self {
            AutoReason::OptimizerApply => "before optimizer apply",
            AutoReason::ImportRequirements => "before requirements import",
            AutoReason::Restore => "before restore",
            AutoReason::BulkEdit => "before bulk edit",
        }
    }
}

/// Automatic snapshots beyond this many (oldest first) are pruned, unless named or tagged by hand.
pub const AUTO_KEEP: usize = 30;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Snapshot {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Seconds since the Unix epoch (UTC).
    pub created: u64,
    pub parent: Option<String>,
    /// Set for automatic snapshots: the reason's label.
    #[serde(default)]
    pub auto: Option<String>,
    /// The project file text exactly as saved.
    pub toml: String,
    /// Result at the time of the snapshot, so comparing needs no re-solve.
    pub summary: Option<ResultSummary>,
    /// Set for a locked baseline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<Baseline>,
}

impl Snapshot {
    pub fn project(&self) -> Result<Project> {
        Project::from_toml(&self.toml).map_err(|e| StoreError::Project(e.to_string()))
    }
    pub fn is_auto(&self) -> bool {
        self.auto.is_some()
    }
}

/// One row of the timeline: lane 0 is the main line, other lanes are branches.
#[derive(Clone, Debug, PartialEq)]
pub struct LineageRow {
    pub index: usize,
    pub id: String,
    pub lane: usize,
    pub parent_lane: Option<usize>,
    pub is_head: bool,
}

pub struct Store {
    dir: PathBuf,
}

/// `fighter.toml` -> `fighter.acd-snapshots` next to it.
pub fn store_dir(project: &Path) -> PathBuf {
    let stem = project
        .file_stem()
        .map_or("project".into(), |s| s.to_string_lossy().into_owned());
    project.with_file_name(format!("{stem}.acd-snapshots"))
}

/// Split `path@name` into the path and the snapshot reference (`None` when there is no `@`).
/// A reference may be an id, a name, a tag, `latest` or `head`.
pub fn split_ref(s: &str) -> (&str, Option<&str>) {
    match s.rsplit_once('@') {
        Some((p, r)) if !p.is_empty() && !r.is_empty() => (p, Some(r)),
        _ => (s, None),
    }
}

impl Store {
    /// The versions to keep inside the project file: every named or tagged one and the newest
    /// `keep_auto` automatic ones, oldest first.
    pub fn export_embedded(&self, keep_auto: usize) -> Vec<acd_core::history::EmbeddedSnapshot> {
        let all = self.list().unwrap_or_default();
        let n_auto = all
            .iter()
            .filter(|s| s.is_auto() && s.tags.is_empty())
            .count();
        let mut skip_auto = n_auto.saturating_sub(keep_auto);
        all.into_iter()
            .filter(|s| {
                if s.is_auto() && s.tags.is_empty() && skip_auto > 0 {
                    skip_auto -= 1;
                    false
                } else {
                    true
                }
            })
            .map(|s| acd_core::history::EmbeddedSnapshot {
                summary: s
                    .summary
                    .as_ref()
                    .and_then(|x| toml::Value::try_from(x).ok()),
                id: s.id,
                name: s.name,
                note: s.note,
                tags: s.tags,
                created: s.created,
                parent: s.parent,
                auto: s.auto,
                toml: s.toml,
                baseline: s.baseline.and_then(|b| toml::Value::try_from(b).ok()),
            })
            .collect()
    }

    /// Add the versions found in a project file that this store does not have yet. Returns how
    /// many were added. HEAD is only set when the store had none.
    pub fn import_embedded(&self, list: &[acd_core::history::EmbeddedSnapshot]) -> usize {
        let had_head = self.head().is_some();
        let have: std::collections::HashSet<String> = self
            .list()
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.id)
            .collect();
        let mut added = 0;
        let mut last = None;
        for e in list {
            if have.contains(&e.id) {
                continue;
            }
            let snap = Snapshot {
                id: e.id.clone(),
                name: e.name.clone(),
                note: e.note.clone(),
                tags: e.tags.clone(),
                created: e.created,
                parent: e.parent.clone(),
                auto: e.auto.clone(),
                toml: e.toml.clone(),
                summary: e.summary.clone().and_then(|v| v.try_into().ok()),
                baseline: e.baseline.clone().and_then(|v| v.try_into().ok()),
            };
            if self.write(&snap).is_ok() {
                added += 1;
                last = Some(snap.id);
            }
        }
        if !had_head {
            if let Some(id) = last {
                let _ = self.set_head(&id);
            }
        }
        added
    }

    pub fn open(dir: impl Into<PathBuf>) -> Store {
        Store { dir: dir.into() }
    }

    pub fn for_project(project: &Path) -> Store {
        Store::open(store_dir(project))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn exists(&self) -> bool {
        vfs::is_dir(&self.dir)
    }

    fn file(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    fn write_atomic(&self, path: &Path, text: &str) -> Result<()> {
        vfs::create_dir_all(&self.dir).map_err(|e| io("cannot create", &self.dir, e))?;
        let tmp = path.with_extension("tmp");
        vfs::write(&tmp, text).map_err(|e| io("cannot write", &tmp, e))?;
        vfs::rename(&tmp, path).map_err(|e| io("cannot write", path, e))
    }

    /// Refuses to touch a baseline.
    fn unlocked(&self, spec: &str) -> Result<Snapshot> {
        let s = self.get(spec)?;
        if s.baseline.is_some() {
            return Err(StoreError::Locked(s.name));
        }
        Ok(s)
    }

    pub(crate) fn write(&self, s: &Snapshot) -> Result<()> {
        let text = serde_json::to_string_pretty(s).map_err(|e| StoreError::Io(e.to_string()))?;
        self.write_atomic(&self.file(&s.id), &text)
    }

    /// All snapshots, oldest first. Unreadable files are skipped.
    pub fn list(&self) -> Result<Vec<Snapshot>> {
        let Ok(rd) = vfs::list_dir(&self.dir) else {
            return Ok(Vec::new());
        };
        let mut v: Vec<Snapshot> = rd
            .into_iter()
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .filter_map(|p| vfs::read_to_string(&p).ok())
            .filter_map(|t| serde_json::from_str(&t).ok())
            .collect();
        v.sort_by(|a, b| (a.created, &a.id).cmp(&(b.created, &b.id)));
        Ok(v)
    }

    /// Id of the snapshot the working copy descends from.
    pub fn head(&self) -> Option<String> {
        let id = vfs::read_to_string(&self.dir.join("HEAD"))
            .ok()?
            .trim()
            .to_string();
        (!id.is_empty() && vfs::exists(&self.file(&id))).then_some(id)
    }

    fn set_head(&self, id: &str) -> Result<()> {
        self.write_atomic(&self.dir.join("HEAD"), id)
    }

    fn next_id(&self, all: &[Snapshot]) -> String {
        let n = all
            .iter()
            .filter_map(|s| s.id.strip_prefix('s')?.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        format!("s{:04}", n + 1)
    }

    /// Find a snapshot by id, exact name, tag, `latest`, `head`, or a unique prefix of id or name.
    pub fn get(&self, spec: &str) -> Result<Snapshot> {
        let spec = spec.trim();
        let all = self.list()?;
        let low = spec.to_lowercase();
        let pick = |v: Vec<&Snapshot>| -> Result<Option<Snapshot>> {
            match v.len() {
                0 => Ok(None),
                1 => Ok(Some(v[0].clone())),
                _ => Err(StoreError::Ambiguous(
                    spec.into(),
                    v.iter()
                        .map(|s| s.id.clone())
                        .collect::<Vec<_>>()
                        .join(", "),
                )),
            }
        };
        if let Some(s) = pick(all.iter().filter(|s| s.id == spec).collect())? {
            return Ok(s);
        }
        if let Some(s) = pick(
            all.iter()
                .filter(|s| s.name.to_lowercase() == low)
                .collect(),
        )? {
            return Ok(s);
        }
        if let Some(s) = pick(
            all.iter()
                .filter(|s| s.tags.iter().any(|t| t.to_lowercase() == low))
                .collect(),
        )? {
            return Ok(s);
        }
        match low.as_str() {
            "head" => {
                if let Some(h) = self.head() {
                    return all
                        .into_iter()
                        .find(|s| s.id == h)
                        .ok_or(StoreError::NotFound(spec.into()));
                }
            }
            "latest" => {
                if let Some(s) = all.last() {
                    return Ok(s.clone());
                }
            }
            _ => {}
        }
        let by_prefix = all
            .iter()
            .filter(|s| s.id.starts_with(spec) || s.name.to_lowercase().starts_with(&low))
            .collect();
        pick(by_prefix)?.ok_or(StoreError::NotFound(spec.into()))
    }

    fn check_name(&self, all: &[Snapshot], name: &str, except: Option<&str>) -> Result<()> {
        if name.trim().is_empty() || name.contains('@') {
            return Err(StoreError::BadName);
        }
        let low = name.trim().to_lowercase();
        if all
            .iter()
            .any(|s| Some(s.id.as_str()) != except && s.name.to_lowercase() == low)
        {
            return Err(StoreError::NameTaken(name.into()));
        }
        Ok(())
    }

    fn make(
        &self,
        toml: &str,
        name: Option<&str>,
        note: &str,
        auto: Option<AutoReason>,
    ) -> Result<Snapshot> {
        let project = Project::from_toml(toml).map_err(|e| StoreError::Project(e.to_string()))?;
        let all = self.list()?;
        let id = self.next_id(&all);
        let name = match (name, auto) {
            (Some(n), _) => {
                self.check_name(&all, n, None)?;
                n.trim().to_string()
            }
            (None, Some(r)) => format!("auto {id}: {}", r.label()),
            (None, None) => format!("v{}", id.trim_start_matches('s').trim_start_matches('0')),
        };
        let mut name = name;
        // Default names must not collide with a user-chosen one.
        while self.check_name(&all, &name, None).is_err() {
            name.push('*');
        }
        let snap = Snapshot {
            id,
            name,
            note: note.into(),
            tags: Vec::new(),
            created: now_unix(),
            parent: self.head(),
            auto: auto.map(|r| r.label().to_string()),
            toml: toml.into(),
            summary: Some(summarize(&project)),
            baseline: None,
        };
        self.write(&snap)?;
        self.set_head(&snap.id)?;
        Ok(snap)
    }

    /// Save a named snapshot of `toml` (the project file text). The project must parse.
    pub fn save(&self, toml: &str, name: Option<&str>, note: &str) -> Result<Snapshot> {
        self.make(toml, name, note, None)
    }

    /// Take an automatic snapshot before a bulk edit. Returns `None` when the text equals the
    /// current HEAD (nothing would be lost). Old automatic snapshots are pruned.
    pub fn auto_snapshot(&self, toml: &str, reason: AutoReason) -> Result<Option<Snapshot>> {
        if let Some(h) = self.head().and_then(|h| self.get(&h).ok()) {
            if same_project(&h.toml, toml) {
                return Ok(None);
            }
        }
        let s = self.make(toml, None, "", Some(reason))?;
        self.prune_auto(AUTO_KEEP)?;
        Ok(Some(s))
    }

    /// Delete the oldest unnamed-by-hand automatic snapshots beyond `keep` (never HEAD, tagged
    /// ones, or ones with children outside the pruned set are kept consistent by re-parenting).
    pub fn prune_auto(&self, keep: usize) -> Result<usize> {
        let all = self.list()?;
        let head = self.head();
        let autos: Vec<&Snapshot> = all
            .iter()
            .filter(|s| s.is_auto() && s.tags.is_empty() && Some(&s.id) != head.as_ref())
            .collect();
        let total_auto = all.iter().filter(|s| s.is_auto()).count();
        let excess = total_auto.saturating_sub(keep);
        let victims: Vec<String> = autos.iter().take(excess).map(|s| s.id.clone()).collect();
        for v in &victims {
            self.delete(v)?;
        }
        Ok(victims.len())
    }

    pub fn rename(&self, spec: &str, new_name: &str) -> Result<Snapshot> {
        let mut s = self.unlocked(spec)?;
        self.check_name(&self.list()?, new_name, Some(&s.id))?;
        s.name = new_name.trim().into();
        self.write(&s)?;
        Ok(s)
    }

    pub fn set_note(&self, spec: &str, note: &str) -> Result<Snapshot> {
        let mut s = self.unlocked(spec)?;
        s.note = note.into();
        self.write(&s)?;
        Ok(s)
    }

    pub fn tag(&self, spec: &str, tag: &str) -> Result<Snapshot> {
        let tag = tag.trim();
        if tag.is_empty() || tag.contains('@') {
            return Err(StoreError::BadName);
        }
        let mut s = self.get(spec)?;
        // A tag names one snapshot at a time, like a git tag.
        for mut o in self.list()? {
            if o.id != s.id && o.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
                o.tags.retain(|t| !t.eq_ignore_ascii_case(tag));
                self.write(&o)?;
            }
        }
        if !s.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
            s.tags.push(tag.into());
        }
        self.write(&s)?;
        Ok(s)
    }

    pub fn untag(&self, spec: &str, tag: &str) -> Result<Snapshot> {
        let mut s = self.get(spec)?;
        s.tags.retain(|t| !t.eq_ignore_ascii_case(tag.trim()));
        self.write(&s)?;
        Ok(s)
    }

    /// Delete a snapshot; its children are attached to its parent so lineage stays connected.
    pub fn delete(&self, spec: &str) -> Result<Snapshot> {
        let s = self.unlocked(spec)?;
        for mut c in self
            .list()?
            .into_iter()
            .filter(|c| c.parent.as_deref() == Some(&s.id))
        {
            c.parent = s.parent.clone();
            self.write(&c)?;
        }
        if self.head().as_deref() == Some(&s.id) {
            match &s.parent {
                Some(p) => self.set_head(p)?,
                None => {
                    let _ = vfs::remove_file(&self.dir.join("HEAD"));
                }
            }
        }
        vfs::remove_file(&self.file(&s.id))
            .map_err(|e| io("cannot delete", &self.file(&s.id), e))?;
        Ok(s)
    }

    /// Make `spec` the working copy's ancestor and return it; the caller writes `toml` out.
    /// Use [`Store::restore_to_file`] to also write the project file safely.
    pub fn restore(&self, spec: &str) -> Result<Snapshot> {
        let s = self.get(spec)?;
        self.set_head(&s.id)?;
        Ok(s)
    }

    /// Restore into `project_file`. Unsaved work in the file is first kept as an automatic
    /// snapshot (unless it equals HEAD), so a restore never loses anything.
    pub fn restore_to_file(&self, spec: &str, project_file: &Path) -> Result<Snapshot> {
        let s = self.get(spec)?;
        if let Ok(cur) = std::fs::read_to_string(project_file) {
            if !same_project(&cur, &s.toml) {
                // The current text may not parse; keep it anyway as a plain file beside the store.
                if self.auto_snapshot(&cur, AutoReason::Restore).is_err() {
                    let bak = project_file.with_extension("toml.bak");
                    std::fs::write(&bak, &cur).map_err(|e| io("cannot write", &bak, e))?;
                }
            }
        }
        std::fs::write(project_file, &s.toml).map_err(|e| io("cannot write", project_file, e))?;
        self.set_head(&s.id)?;
        Ok(s)
    }

    /// Re-solve a snapshot and store the fresh summary (after an engine change, say).
    pub fn resummarize(&self, spec: &str) -> Result<Snapshot> {
        let mut s = self.unlocked(spec)?;
        s.summary = Some(summarize(&s.project()?));
        self.write(&s)?;
        Ok(s)
    }

    /// Timeline rows, newest first, with a lane per branch.
    pub fn lineage(&self) -> Result<Vec<LineageRow>> {
        let all = self.list()?;
        Ok(lineage_of(&all, self.head().as_deref()))
    }
}

/// True when the two project texts parse to the same design (formatting and comments ignored);
/// falls back to plain text equality when either does not parse.
pub fn same_project(a: &str, b: &str) -> bool {
    match (Project::from_toml(a), Project::from_toml(b)) {
        (Ok(x), Ok(y)) => crate::diff::diff_projects(&x, &y).is_empty(),
        _ => a == b,
    }
}

/// Assign lanes: a snapshot continues its parent's lane if it is the first child (by time),
/// otherwise it opens a new lane. Rows are returned newest first.
pub fn lineage_of(all: &[Snapshot], head: Option<&str>) -> Vec<LineageRow> {
    let mut lanes: Vec<usize> = vec![0; all.len()];
    let mut next_lane = 1usize;
    let mut first_child_taken: std::collections::HashSet<String> = Default::default();
    for (i, s) in all.iter().enumerate() {
        lanes[i] = match &s.parent {
            Some(p) => {
                let pl = all.iter().position(|x| &x.id == p).map_or(0, |j| lanes[j]);
                if first_child_taken.insert(p.clone()) {
                    pl
                } else {
                    next_lane += 1;
                    next_lane - 1
                }
            }
            None => 0,
        };
    }
    let mut rows: Vec<LineageRow> = all
        .iter()
        .enumerate()
        .map(|(i, s)| LineageRow {
            index: i,
            id: s.id.clone(),
            lane: lanes[i],
            parent_lane: s
                .parent
                .as_ref()
                .and_then(|p| all.iter().position(|x| &x.id == p))
                .map(|j| lanes[j]),
            is_head: head == Some(s.id.as_str()),
        })
        .collect();
    rows.reverse();
    rows
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "acd-versions-{tag}-{}-{}",
            std::process::id(),
            now_unix()
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    const TEXT: &str = include_str!("../../../examples/fighter.toml");

    fn variant(payload: &str) -> String {
        TEXT.replace("\"1800 kg\"", &format!("\"{payload}\""))
    }

    #[test]
    fn store_dir_is_next_to_project() {
        assert_eq!(
            store_dir(Path::new("/a/b/fighter.toml")),
            PathBuf::from("/a/b/fighter.acd-snapshots")
        );
        assert_eq!(split_ref("a/b.toml@v1"), ("a/b.toml", Some("v1")));
        assert_eq!(split_ref("b.toml"), ("b.toml", None));
    }

    #[test]
    fn save_list_roundtrip_and_summary() {
        let d = tmp("save");
        let st = Store::open(d.join("p.acd-snapshots"));
        assert!(st.list().unwrap().is_empty());
        let s = st.save(TEXT, Some("baseline"), "first look").unwrap();
        assert_eq!(s.id, "s0001");
        assert_eq!(s.parent, None);
        assert!(s.summary.as_ref().unwrap().feasible());
        let got = st.get("baseline").unwrap();
        assert_eq!(got, s);
        assert_eq!(got.toml, TEXT);
        assert_eq!(st.get("BASE").unwrap().id, "s0001");
        assert_eq!(st.head().as_deref(), Some("s0001"));
    }

    #[test]
    fn rejects_invalid_projects_and_duplicate_names() {
        let d = tmp("bad");
        let st = Store::open(d.join("s"));
        assert!(matches!(
            st.save("name = 1", None, ""),
            Err(StoreError::Project(_))
        ));
        st.save(TEXT, Some("a"), "").unwrap();
        assert!(matches!(
            st.save(TEXT, Some("A"), ""),
            Err(StoreError::NameTaken(_))
        ));
        assert!(matches!(
            st.save(TEXT, Some("x@y"), ""),
            Err(StoreError::BadName)
        ));
        assert!(matches!(st.get("zzz"), Err(StoreError::NotFound(_))));
    }

    #[test]
    fn lineage_branches_after_restore() {
        let d = tmp("branch");
        let st = Store::open(d.join("s"));
        let a = st.save(TEXT, Some("a"), "").unwrap();
        let b = st.save(&variant("2000 kg"), Some("b"), "").unwrap();
        assert_eq!(b.parent.as_deref(), Some(a.id.as_str()));
        st.restore("a").unwrap();
        let c = st.save(&variant("2500 kg"), Some("c"), "").unwrap();
        assert_eq!(c.parent.as_deref(), Some(a.id.as_str()));
        let rows = st.lineage().unwrap();
        assert_eq!(rows.len(), 3);
        let lane = |id: &str| rows.iter().find(|r| r.id == id).unwrap().lane;
        assert_eq!(lane("s0001"), 0);
        assert_eq!(lane("s0002"), 0);
        assert_ne!(lane("s0003"), 0, "second child of a opens a branch");
        assert!(rows[0].is_head);
    }

    #[test]
    fn rename_tag_note_delete() {
        let d = tmp("ops");
        let st = Store::open(d.join("s"));
        st.save(TEXT, Some("a"), "").unwrap();
        st.save(&variant("2000 kg"), Some("b"), "").unwrap();
        st.save(&variant("2100 kg"), Some("c"), "").unwrap();
        st.rename("b", "bee").unwrap();
        assert!(st.get("b").is_err() || st.get("b").unwrap().name != "b");
        st.tag("bee", "release").unwrap();
        st.tag("c", "release").unwrap(); // moves the tag
        assert_eq!(st.get("release").unwrap().name, "c");
        assert!(st.get("bee").unwrap().tags.is_empty());
        st.set_note("a", "hello").unwrap();
        assert_eq!(st.get("a").unwrap().note, "hello");
        // deleting the middle one reconnects c to a
        st.delete("bee").unwrap();
        assert_eq!(st.get("c").unwrap().parent.as_deref(), Some("s0001"));
        // deleting HEAD moves HEAD to its parent
        st.delete("c").unwrap();
        assert_eq!(st.head().as_deref(), Some("s0001"));
        st.delete("a").unwrap();
        assert_eq!(st.head(), None);
        assert!(st.list().unwrap().is_empty());
    }

    #[test]
    fn auto_snapshot_skips_unchanged_and_prunes() {
        let d = tmp("auto");
        let st = Store::open(d.join("s"));
        st.save(TEXT, Some("base"), "").unwrap();
        // same design, different formatting: nothing to keep
        assert!(st
            .auto_snapshot(&format!("# c\n{TEXT}"), AutoReason::OptimizerApply)
            .unwrap()
            .is_none());
        let a = st
            .auto_snapshot(&variant("2000 kg"), AutoReason::ImportRequirements)
            .unwrap()
            .unwrap();
        assert!(a.is_auto());
        assert!(a.name.contains("requirements import"));
        for i in 0..6 {
            st.auto_snapshot(
                &variant(&format!("{} kg", 2100 + i * 10)),
                AutoReason::BulkEdit,
            )
            .unwrap();
        }
        let pruned = st.prune_auto(3).unwrap();
        assert!(pruned > 0);
        let left = st.list().unwrap();
        assert_eq!(left.iter().filter(|s| s.is_auto()).count(), 3);
        assert!(
            left.iter().any(|s| s.name == "base"),
            "named snapshots survive pruning"
        );
        // lineage still connected
        for s in &left {
            if let Some(p) = &s.parent {
                assert!(left.iter().any(|x| &x.id == p), "{s:?}");
            }
        }
    }

    #[test]
    fn restore_to_file_keeps_unsaved_work() {
        let d = tmp("restore");
        let file = d.join("p.toml");
        fs::write(&file, TEXT).unwrap();
        let st = Store::for_project(&file);
        st.save(TEXT, Some("base"), "").unwrap();
        fs::write(&file, variant("2222 kg")).unwrap();
        st.restore_to_file("base", &file).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), TEXT);
        let autos: Vec<_> = st
            .list()
            .unwrap()
            .into_iter()
            .filter(|s| s.is_auto())
            .collect();
        assert_eq!(autos.len(), 1);
        assert!(autos[0].toml.contains("2222 kg"));
        assert_eq!(st.head().as_deref(), Some("s0001"));
    }

    #[test]
    fn resummarize_refreshes_the_stored_result() {
        let d = tmp("resum");
        let st = Store::open(d.join("s"));
        let mut s = st.save(TEXT, Some("a"), "").unwrap();
        let before = s.summary.clone();
        s.summary = None;
        st.write(&s).unwrap();
        assert!(st.get("a").unwrap().summary.is_none());
        assert_eq!(st.resummarize("a").unwrap().summary, before);
    }
}

#[cfg(test)]
mod embed_tests {
    use super::*;

    #[test]
    fn export_then_import_moves_versions_between_stores() {
        let a = Store::open(tests::tmp("embed-a"));
        let text = include_str!("../../../examples/class_fighter.toml");
        let s1 = a.save(text, Some("baseline"), "first").unwrap();
        let list = a.export_embedded(10);
        assert_eq!(list.len(), 1);
        let b = Store::open(tests::tmp("embed-b"));
        assert_eq!(b.import_embedded(&list), 1);
        assert_eq!(b.import_embedded(&list), 0);
        let got = b.list().unwrap();
        assert_eq!(got[0].name, "baseline");
        assert_eq!(got[0].id, s1.id);
        assert_eq!(b.head().as_deref(), Some(s1.id.as_str()));
        assert!(got[0].summary.is_some());
    }

    #[test]
    fn versions_survive_the_project_file() {
        let a = Store::open(tests::tmp("embed-file-a"));
        let text = include_str!("../../../examples/class_fighter.toml");
        a.save(text, Some("baseline"), "first").unwrap();
        let mut p = acd_core::project::Project::from_toml(text).unwrap();
        p.snapshots = a.export_embedded(10);
        let file = toml::to_string_pretty(&p).unwrap();
        let loaded =
            acd_core::project::Project::from_toml(&file).expect("file with versions loads");
        let b = Store::open(tests::tmp("embed-file-b"));
        assert_eq!(b.import_embedded(&loaded.snapshots), 1);
        assert_eq!(b.list().unwrap()[0].name, "baseline");
    }
}
