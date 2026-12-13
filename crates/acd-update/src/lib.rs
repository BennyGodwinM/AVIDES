//! Self-update from GitHub Releases.
//!
//! The release workflow publishes `acd-vX.Y.Z-windows-x64.zip` (the whole portable tree),
//! an MSI and `SHA256SUMS.txt`. [`check`] compares the latest release tag with the running
//! version; [`download_verified`] fetches the zip and checks its SHA-256 against the sums file;
//! [`apply_zip`] swaps the files in place. A running `.exe` cannot be overwritten on Windows but
//! can be renamed, so each existing file is renamed to `<name>.old` first; [`cleanup_old`]
//! removes those leftovers on the next start.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const DEFAULT_REPO: &str = "BennyGodwinM/Constraint-Optimization";

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("network error: {0}")]
    Network(String),
    #[error("unexpected release data: {0}")]
    Release(String),
    #[error("checksum mismatch for {0}: expected {1}, got {2}")]
    Checksum(String, String, String),
    #[error("io error ({0}): {1}")]
    Io(String, std::io::Error),
    #[error("bad update archive: {0}")]
    Archive(String),
    #[error("cannot write to {0} ({1}); install the MSI from the release page instead, or run from a folder you own")]
    NotWritable(String, String),
}

fn io<T>(ctx: &str, r: std::io::Result<T>) -> Result<T, UpdateError> {
    r.map_err(|e| UpdateError::Io(ctx.to_string(), e))
}

/// Semantic version `major.minor.patch` (a leading `v` and a `-pre` suffix are tolerated;
/// a prerelease sorts before the release).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub nums: [u64; 3],
    pub pre: Option<String>,
}

impl Version {
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.trim().trim_start_matches(['v', 'V']);
        let (core, pre) = match s.split_once('-') {
            Some((c, p)) => (c, Some(p.to_string())),
            None => (s, None),
        };
        let mut it = core.split('.');
        let mut nums = [0u64; 3];
        for n in nums.iter_mut() {
            *n = it.next()?.parse().ok()?;
        }
        if it.next().is_some() {
            return None;
        }
        Some(Version { nums, pre })
    }
}

impl Ord for Version {
    fn cmp(&self, o: &Self) -> Ordering {
        self.nums
            .cmp(&o.nums)
            .then_with(|| match (&self.pre, &o.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => a.cmp(b),
            })
    }
}
impl PartialOrd for Version {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: Version,
    pub notes: String,
    pub html_url: String,
    pub zip_name: String,
    pub zip_url: String,
    pub msi_url: Option<String>,
    pub sums_url: Option<String>,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}
#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

/// Parse the JSON of GitHub's "latest release" endpoint. `None` for drafts and prereleases.
pub fn parse_release(json: &str) -> Result<Option<ReleaseInfo>, UpdateError> {
    let r: GhRelease =
        serde_json::from_str(json).map_err(|e| UpdateError::Release(e.to_string()))?;
    if r.draft || r.prerelease {
        return Ok(None);
    }
    let version = Version::parse(&r.tag_name)
        .ok_or_else(|| UpdateError::Release(format!("tag '{}' is not a version", r.tag_name)))?;
    let find = |suffix: &str| r.assets.iter().find(|a| a.name.ends_with(suffix));
    let zip = find("windows-x64.zip").ok_or_else(|| {
        UpdateError::Release(format!(
            "release {} has no windows-x64.zip asset",
            r.tag_name
        ))
    })?;
    Ok(Some(ReleaseInfo {
        tag: r.tag_name.clone(),
        version,
        notes: r.body.unwrap_or_default(),
        html_url: r.html_url,
        zip_name: zip.name.clone(),
        zip_url: zip.browser_download_url.clone(),
        msi_url: find("windows-x64.msi").map(|a| a.browser_download_url.clone()),
        sums_url: r
            .assets
            .iter()
            .find(|a| a.name.starts_with("SHA256SUMS"))
            .map(|a| a.browser_download_url.clone()),
    }))
}

fn agent() -> ureq::Agent {
    let mut b = ureq::AgentBuilder::new();
    // ureq does not read the proxy variables itself.
    if let Some(p) = ["HTTPS_PROXY", "https_proxy"]
        .iter()
        .find_map(|k| std::env::var(k).ok())
        .filter(|v| !v.is_empty())
        .and_then(|v| ureq::Proxy::new(v).ok())
    {
        b = b.proxy(p);
    }
    b.user_agent(concat!("acd-updater/", env!("CARGO_PKG_VERSION")))
        .timeout_connect(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(600))
        .build()
}

/// Latest published release of `repo` ("owner/name"), if it is newer than `current`.
pub fn check(repo: &str, current: &str) -> Result<Option<ReleaseInfo>, UpdateError> {
    let cur = Version::parse(current)
        .ok_or_else(|| UpdateError::Release(format!("running version '{current}' is invalid")))?;
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let text = agent()
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| UpdateError::Network(e.to_string()))?
        .into_string()
        .map_err(|e| UpdateError::Network(e.to_string()))?;
    Ok(parse_release(&text)?.filter(|r| r.version > cur))
}

/// SHA-256 (lowercase hex) of a file.
pub fn sha256_file(p: &Path) -> Result<String, UpdateError> {
    let mut f = io("opening file to hash", fs::File::open(p))?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = io("reading file to hash", f.read(&mut buf))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Expected hash of `name` from a `sha256sum`-style file (`<hex>  <name>`).
pub fn expected_hash(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let (h, n) = (it.next()?, it.next()?);
        (n.trim_start_matches('*') == name).then(|| h.to_ascii_lowercase())
    })
}

fn download(url: &str, dest: &Path) -> Result<(), UpdateError> {
    let resp = agent()
        .get(url)
        .call()
        .map_err(|e| UpdateError::Network(e.to_string()))?;
    let mut r = resp.into_reader();
    let mut f = io("creating download file", fs::File::create(dest))?;
    io("downloading", std::io::copy(&mut r, &mut f))?;
    io("flushing download", f.flush())
}

/// Download the release zip into `dir` and verify it against `SHA256SUMS`. A release with no
/// sums file is refused: unverified code is never installed.
pub fn download_verified(rel: &ReleaseInfo, dir: &Path) -> Result<PathBuf, UpdateError> {
    let sums_url = rel
        .sums_url
        .as_ref()
        .ok_or_else(|| UpdateError::Release("release has no SHA256SUMS file".into()))?;
    let sums = agent()
        .get(sums_url)
        .call()
        .map_err(|e| UpdateError::Network(e.to_string()))?
        .into_string()
        .map_err(|e| UpdateError::Network(e.to_string()))?;
    let want = expected_hash(&sums, &rel.zip_name).ok_or_else(|| {
        UpdateError::Release(format!("{} is not listed in SHA256SUMS", rel.zip_name))
    })?;
    io("creating download dir", fs::create_dir_all(dir))?;
    let dest = dir.join(&rel.zip_name);
    download(&rel.zip_url, &dest)?;
    let got = sha256_file(&dest)?;
    if got != want {
        let _ = fs::remove_file(&dest);
        return Err(UpdateError::Checksum(rel.zip_name.clone(), want, got));
    }
    Ok(dest)
}

/// Download the MSI (verified like the zip) for installs under a protected folder.
pub fn download_msi_verified(rel: &ReleaseInfo, dir: &Path) -> Result<PathBuf, UpdateError> {
    let url = rel
        .msi_url
        .clone()
        .ok_or_else(|| UpdateError::Release("release has no MSI asset".into()))?;
    let name = url.rsplit('/').next().unwrap_or("acd.msi").to_string();
    let r = ReleaseInfo {
        zip_name: name,
        zip_url: url,
        ..rel.clone()
    };
    download_verified(&r, dir)
}

fn old_name(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".old");
    PathBuf::from(s)
}

/// Extract `zip_path` over `install_dir`. Existing files are first renamed to `<name>.old`
/// (allowed for a running executable), so a failure part-way leaves a recoverable tree:
/// on error every file moved aside so far is put back.
pub fn apply_zip(zip_path: &Path, install_dir: &Path) -> Result<usize, UpdateError> {
    let f = io("opening update zip", fs::File::open(zip_path))?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| UpdateError::Archive(e.to_string()))?;
    // Probe writability first so a protected folder fails before anything is moved.
    let probe = install_dir.join(".acd-write-test");
    fs::write(&probe, b"x")
        .map_err(|e| UpdateError::NotWritable(install_dir.display().to_string(), e.to_string()))?;
    let _ = fs::remove_file(&probe);

    let mut moved: Vec<(PathBuf, PathBuf)> = vec![];
    let mut written: Vec<PathBuf> = vec![];
    let mut count = 0;
    let result = (|| -> Result<(), UpdateError> {
        for i in 0..z.len() {
            let mut entry = z
                .by_index(i)
                .map_err(|e| UpdateError::Archive(e.to_string()))?;
            let Some(rel) = entry.enclosed_name() else {
                return Err(UpdateError::Archive(format!(
                    "unsafe path '{}' in archive",
                    entry.name()
                )));
            };
            let target = install_dir.join(rel);
            if entry.is_dir() {
                io("creating directory", fs::create_dir_all(&target))?;
                continue;
            }
            if let Some(parent) = target.parent() {
                io("creating directory", fs::create_dir_all(parent))?;
            }
            if target.exists() {
                let old = old_name(&target);
                let _ = fs::remove_file(&old);
                io("moving old file aside", fs::rename(&target, &old))?;
                moved.push((target.clone(), old));
            }
            let mut out = io("writing new file", fs::File::create(&target))?;
            io("writing new file", std::io::copy(&mut entry, &mut out))?;
            written.push(target);
            count += 1;
        }
        Ok(())
    })();
    if let Err(e) = result {
        for w in &written {
            let _ = fs::remove_file(w);
        }
        for (t, old) in moved.iter().rev() {
            let _ = fs::rename(old, t);
        }
        return Err(e);
    }
    Ok(count)
}

/// Delete `*.old` files left by a previous update (best effort), recursively.
pub fn cleanup_old(dir: &Path) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            cleanup_old(&p);
        } else if p.extension().is_some_and(|x| x == "old") {
            let _ = fs::remove_file(&p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{"tag_name":"v0.3.0","body":"notes","html_url":"https://x/r","prerelease":false,"draft":false,
      "assets":[{"name":"acd-v0.3.0-windows-x64.msi","browser_download_url":"https://x/a.msi"},
                {"name":"acd-v0.3.0-windows-x64.zip","browser_download_url":"https://x/a.zip"},
                {"name":"SHA256SUMS.txt","browser_download_url":"https://x/s"}]}"#;

    #[test]
    fn versions_order() {
        let v = |s| Version::parse(s).unwrap();
        assert!(v("v0.2.10") > v("0.2.9"));
        assert!(v("1.0.0") > v("1.0.0-rc1"));
        assert!(Version::parse("1.2").is_none());
    }

    #[test]
    fn release_json() {
        let r = parse_release(JSON).unwrap().unwrap();
        assert_eq!(r.zip_url, "https://x/a.zip");
        assert_eq!(r.msi_url.as_deref(), Some("https://x/a.msi"));
        assert!(r.sums_url.is_some());
        assert!(
            parse_release(&JSON.replace("\"prerelease\":false", "\"prerelease\":true"))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn sums_lookup() {
        let s = "AbC123  acd-v1-windows-x64.zip\nff  *other.msi\n";
        assert_eq!(
            expected_hash(s, "acd-v1-windows-x64.zip").unwrap(),
            "abc123"
        );
        assert_eq!(expected_hash(s, "other.msi").unwrap(), "ff");
        assert!(expected_hash(s, "nope").is_none());
    }

    fn make_zip(path: &Path, files: &[(&str, &str)]) {
        let f = fs::File::create(path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let o = zip::write::SimpleFileOptions::default();
        for (n, c) in files {
            z.start_file(*n, o).unwrap();
            z.write_all(c.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("acd-upd-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn apply_swaps_files_and_cleanup_removes_old() {
        let d = tmp("apply");
        fs::write(d.join("acd.exe"), "old").unwrap();
        make_zip(
            &d.join("u.zip"),
            &[("acd.exe", "new"), ("python/x.py", "py")],
        );
        let n = apply_zip(&d.join("u.zip"), &d).unwrap();
        assert_eq!(n, 2);
        assert_eq!(fs::read_to_string(d.join("acd.exe")).unwrap(), "new");
        assert_eq!(fs::read_to_string(d.join("acd.exe.old")).unwrap(), "old");
        assert!(d.join("python/x.py").exists());
        cleanup_old(&d);
        assert!(!d.join("acd.exe.old").exists());
    }

    #[test]
    fn zip_slip_is_refused_and_rolled_back() {
        let d = tmp("slip");
        fs::write(d.join("acd.exe"), "old").unwrap();
        make_zip(
            &d.join("u.zip"),
            &[("acd.exe", "new"), ("../evil.txt", "x")],
        );
        assert!(apply_zip(&d.join("u.zip"), &d).is_err());
        assert_eq!(fs::read_to_string(d.join("acd.exe")).unwrap(), "old");
        assert!(!d.parent().unwrap().join("evil.txt").exists());
    }

    #[test]
    fn hash_roundtrip() {
        let d = tmp("hash");
        fs::write(d.join("f"), "abc").unwrap();
        assert_eq!(
            sha256_file(&d.join("f")).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}

#[cfg(test)]
mod real_json {
    #[test]
    fn parses_a_real_github_release() {
        let r = super::parse_release(include_str!("../tests/latest_release.json"))
            .unwrap()
            .unwrap();
        assert!(r.zip_name.ends_with("windows-x64.zip"));
        assert!(r.sums_url.is_some() && r.msi_url.is_some());
    }
}
