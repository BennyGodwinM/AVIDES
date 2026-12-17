//! File access for the snapshot store. On desktop it is `std::fs`. The browser has no filesystem,
//! so there the same calls go to an in-memory map that the app mirrors into `localStorage` through
//! [`set_persist`]; the store code is the same on both.

use std::io;
use std::path::{Path, PathBuf};

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::*;
    pub fn create_dir_all(p: &Path) -> io::Result<()> {
        std::fs::create_dir_all(p)
    }
    pub fn write(p: &Path, text: &str) -> io::Result<()> {
        std::fs::write(p, text)
    }
    pub fn rename(a: &Path, b: &Path) -> io::Result<()> {
        std::fs::rename(a, b)
    }
    pub fn read_to_string(p: &Path) -> io::Result<String> {
        std::fs::read_to_string(p)
    }
    pub fn remove_file(p: &Path) -> io::Result<()> {
        std::fs::remove_file(p)
    }
    pub fn list_dir(p: &Path) -> io::Result<Vec<PathBuf>> {
        Ok(std::fs::read_dir(p)?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .collect())
    }
    pub fn exists(p: &Path) -> bool {
        p.exists()
    }
    pub fn is_dir(p: &Path) -> bool {
        p.is_dir()
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    pub use super::mem::*;
}

/// In-memory map used by the browser build (compiled everywhere so it can be tested).
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) mod mem {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::{Mutex, OnceLock};

    type Persist = (fn() -> Option<String>, fn(&str));
    static PERSIST: OnceLock<Persist> = OnceLock::new();

    /// Files by path string; a directory is any prefix of a file path or one made with `create_dir_all`.
    pub struct Mem {
        files: BTreeMap<String, String>,
        dirs: std::collections::BTreeSet<String>,
        loaded: bool,
    }

    pub static MEM: Mutex<Mem> = Mutex::new(Mem {
        files: BTreeMap::new(),
        dirs: std::collections::BTreeSet::new(),
        loaded: false,
    });

    #[cfg(target_arch = "wasm32")]
    pub fn install(p: Persist) {
        let _ = PERSIST.set(p);
    }

    fn key(p: &Path) -> String {
        p.to_string_lossy().replace('\\', "/")
    }

    impl Mem {
        fn ensure(&mut self) {
            if self.loaded {
                return;
            }
            self.loaded = true;
            if let Some((load, _)) = PERSIST.get() {
                if let Some(text) = load() {
                    if let Ok(m) = serde_json::from_str::<BTreeMap<String, String>>(&text) {
                        self.files = m;
                    }
                }
            }
        }
        fn save(&self) {
            if let Some((_, save)) = PERSIST.get() {
                if let Ok(t) = serde_json::to_string(&self.files) {
                    save(&t);
                }
            }
        }
    }

    fn lock() -> std::sync::MutexGuard<'static, Mem> {
        let mut g = MEM.lock().unwrap_or_else(|e| e.into_inner());
        g.ensure();
        g
    }

    pub fn create_dir_all(p: &Path) -> io::Result<()> {
        lock().dirs.insert(key(p));
        Ok(())
    }
    pub fn write(p: &Path, text: &str) -> io::Result<()> {
        let mut g = lock();
        g.files.insert(key(p), text.to_string());
        g.save();
        Ok(())
    }
    pub fn rename(a: &Path, b: &Path) -> io::Result<()> {
        let mut g = lock();
        let t = g
            .files
            .remove(&key(a))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such file"))?;
        g.files.insert(key(b), t);
        g.save();
        Ok(())
    }
    pub fn read_to_string(p: &Path) -> io::Result<String> {
        lock()
            .files
            .get(&key(p))
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such file"))
    }
    pub fn remove_file(p: &Path) -> io::Result<()> {
        let mut g = lock();
        g.files
            .remove(&key(p))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such file"))?;
        g.save();
        Ok(())
    }
    pub fn list_dir(p: &Path) -> io::Result<Vec<PathBuf>> {
        let prefix = format!("{}/", key(p).trim_end_matches('/'));
        let g = lock();
        let v: Vec<PathBuf> = g
            .files
            .keys()
            .filter(|k| k.strip_prefix(&prefix).is_some_and(|r| !r.contains('/')))
            .map(PathBuf::from)
            .collect();
        if v.is_empty() && !g.dirs.contains(&key(p)) {
            return Err(io::Error::new(io::ErrorKind::NotFound, "no such directory"));
        }
        Ok(v)
    }
    pub fn exists(p: &Path) -> bool {
        let g = lock();
        let k = key(p);
        g.files.contains_key(&k) || g.dirs.contains(&k)
    }
    pub fn is_dir(p: &Path) -> bool {
        let g = lock();
        let k = key(p);
        g.dirs.contains(&k) || g.files.keys().any(|f| f.starts_with(&format!("{k}/")))
    }
}

pub(crate) use imp::*;

/// Browser only: where the in-memory files are loaded from and saved to (one JSON text). The app
/// passes `localStorage` accessors. Call once at start-up, before the first snapshot call.
#[cfg(target_arch = "wasm32")]
pub fn set_persist(load: fn() -> Option<String>, save: fn(&str)) {
    mem::install((load, save));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_files_behave_like_a_folder() {
        use super::mem::*;
        let d = Path::new("/avides/t.acd-snapshots");
        assert!(list_dir(d).is_err());
        create_dir_all(d).unwrap();
        assert!(is_dir(d));
        write(&d.join("s0001.tmp"), "{}").unwrap();
        rename(&d.join("s0001.tmp"), &d.join("s0001.json")).unwrap();
        write(&d.join("HEAD"), "s0001").unwrap();
        let l = list_dir(d).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(read_to_string(&d.join("HEAD")).unwrap(), "s0001");
        remove_file(&d.join("HEAD")).unwrap();
        assert!(!exists(&d.join("HEAD")));
        assert!(exists(&d.join("s0001.json")));
    }
}
