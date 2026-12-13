//! Self-update from GitHub Releases.
//!
//! Flow: `check` asks the GitHub API for the latest release and compares semantic versions; the
//! caller shows the release notes and the integrity status; only when the user accepts does
//! `download_verified` fetch the asset and check it against the release's `SHA256SUMS.txt`, and
//! `apply` hand over to a small PowerShell helper that waits for this process to exit, installs
//! (MSI for installed copies, zip extraction for portable ones) and restarts the app.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

pub const REPO: &str = "BennyGodwinM/Constraint-Optimization";

#[derive(Debug)]
pub struct Error(pub String);
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
type Result<T> = std::result::Result<T, Error>;
fn err<E: std::fmt::Display>(c: &str, e: E) -> Error {
    Error(format!("{c}: {e}"))
}

#[derive(Debug, Clone, Deserialize)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Msi,
    Zip,
}

impl Release {
    pub fn version(&self) -> Option<(u64, u64, u64)> {
        parse_version(&self.tag_name)
    }
    pub fn notes(&self) -> &str {
        self.body.as_deref().unwrap_or("(no release notes)")
    }
    fn asset(&self, suffix: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name.ends_with(suffix))
    }
    pub fn asset_for(&self, kind: Kind) -> Option<&Asset> {
        self.asset(match kind {
            Kind::Msi => "-windows-x64.msi",
            Kind::Zip => "-windows-x64.zip",
        })
    }
    pub fn sums(&self) -> Option<&Asset> {
        self.asset("SHA256SUMS.txt")
    }
}

/// "v0.2.3" or "0.2.3-beta" to (0, 2, 3).
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().trim_start_matches('v');
    let core = s.split(['-', '+']).next()?;
    let mut it = core.split('.');
    let v = (
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
    );
    if it.next().is_some() {
        return None;
    }
    Some(v)
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent(concat!("acd-updater/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(600))
        .build()
}

/// Latest published release if it is newer than `current`.
pub fn check(current: &str) -> Result<Option<Release>> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let rel: Release = agent()
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| err("update check failed", e))?
        .into_json()
        .map_err(|e| err("bad release data", e))?;
    Ok(is_newer(&rel.tag_name, current).then_some(rel))
}

/// Finds `name` in a `sha256sum`-style listing ("<hex>  <file>").
pub fn find_hash(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let (h, f) = l.split_once(char::is_whitespace)?;
        (f.trim().trim_start_matches('*') == name).then(|| h.to_ascii_lowercase())
    })
}

/// Stream `url` to `dest`, returning the SHA-256 hex digest. `progress(done, total)` is optional.
fn download(url: &str, dest: &Path, progress: &mut dyn FnMut(u64, u64)) -> Result<String> {
    let resp = agent()
        .get(url)
        .call()
        .map_err(|e| err("download failed", e))?;
    let total = resp
        .header("Content-Length")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut r = resp.into_reader();
    let mut f = fs::File::create(dest).map_err(|e| err("cannot write download", e))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut done = 0u64;
    loop {
        let n = r
            .read(&mut buf)
            .map_err(|e| err("download interrupted", e))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        std::io::Write::write_all(&mut f, &buf[..n]).map_err(|e| err("write failed", e))?;
        done += n as u64;
        progress(done, total);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Download the asset for `kind` into `dir` and verify it against the release's SHA256SUMS.txt.
/// The file is deleted if the hash does not match.
pub fn download_verified(
    rel: &Release,
    kind: Kind,
    dir: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<PathBuf> {
    let asset = rel
        .asset_for(kind)
        .ok_or_else(|| Error(format!("release {} has no {:?} asset", rel.tag_name, kind)))?;
    let sums_asset = rel
        .sums()
        .ok_or_else(|| Error("release has no SHA256SUMS.txt; refusing to install".into()))?;
    let sums = agent()
        .get(&sums_asset.browser_download_url)
        .call()
        .map_err(|e| err("cannot fetch SHA256SUMS", e))?
        .into_string()
        .map_err(|e| err("bad SHA256SUMS", e))?;
    let want = find_hash(&sums, &asset.name)
        .ok_or_else(|| Error(format!("{} is not listed in SHA256SUMS.txt", asset.name)))?;
    fs::create_dir_all(dir).map_err(|e| err("cannot create download folder", e))?;
    let dest = dir.join(&asset.name);
    let got = download(&asset.browser_download_url, &dest, progress)?;
    if got != want {
        let _ = fs::remove_file(&dest);
        return Err(Error(format!(
            "checksum mismatch for {} (expected {want}, got {got})",
            asset.name
        )));
    }
    Ok(dest)
}

/// MSI when this exe lives under Program Files (installed copy), zip otherwise (portable copy).
pub fn install_kind(exe: &Path) -> Kind {
    let s = exe
        .to_string_lossy()
        .to_ascii_lowercase()
        .replace('/', "\\");
    if s.contains("\\program files") {
        Kind::Msi
    } else {
        Kind::Zip
    }
}

/// PowerShell that waits for `pid` to exit, installs `pkg`, then restarts `exe`.
pub fn helper_script(kind: Kind, pkg: &Path, install_dir: &Path, exe: &Path, pid: u32) -> String {
    let q = |p: &Path| p.display().to_string().replace('\'', "''");
    let install = match kind {
        Kind::Msi => format!(
            "Start-Process msiexec -ArgumentList '/i','\"{}\"','/passive','/norestart' -Wait -Verb RunAs",
            q(pkg)
        ),
        Kind::Zip => format!(
            "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
            q(pkg),
            q(install_dir)
        ),
    };
    format!(
        "$ErrorActionPreference = 'Stop'\r\n\
         try {{ Wait-Process -Id {pid} -Timeout 120 -ErrorAction SilentlyContinue }} catch {{}}\r\n\
         {install}\r\n\
         Start-Process -FilePath '{}'\r\n",
        q(exe)
    )
}

/// Launch the installer helper. The caller must exit the app right afterwards.
pub fn apply(kind: Kind, pkg: &Path) -> Result<()> {
    let exe = std::env::current_exe().map_err(|e| err("cannot locate exe", e))?;
    let dir = exe.parent().unwrap_or(Path::new(".")).to_path_buf();
    let ps1 = pkg.with_extension("update.ps1");
    fs::write(
        &ps1,
        helper_script(kind, pkg, &dir, &exe, std::process::id()),
    )
    .map_err(|e| err("cannot write update script", e))?;
    if !cfg!(windows) {
        return Err(Error(format!(
            "automatic install is Windows-only; the verified download is at {}",
            pkg.display()
        )));
    }
    std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(&ps1)
        .spawn()
        .map_err(|e| err("cannot start updater", e))?;
    Ok(())
}

/// Where downloads are staged.
pub fn download_dir() -> PathBuf {
    std::env::temp_dir().join("acd-update")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    /// Check GitHub for a new release when the app starts.
    pub check_on_startup: bool,
    /// A version the user chose to skip.
    #[serde(default)]
    pub skipped: Option<String>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            check_on_startup: true,
            skipped: None,
        }
    }
}

fn settings_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("acd").join("update.json"))
}

impl Settings {
    pub fn load() -> Self {
        settings_path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) {
        if let Some(p) = settings_path() {
            if let Some(d) = p.parent() {
                let _ = fs::create_dir_all(d);
            }
            let _ = fs::write(p, serde_json::to_string_pretty(self).unwrap_or_default());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions() {
        assert_eq!(parse_version("v0.2.3"), Some((0, 2, 3)));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(!is_newer("v0.2.3", "0.2.3"));
        assert!(!is_newer("junk", "0.2.3"));
    }
    #[test]
    fn hashes() {
        let s = "AB12  acd-v1-windows-x64.zip\ncd34 *acd-v1-windows-x64.msi\n";
        assert_eq!(
            find_hash(s, "acd-v1-windows-x64.zip").as_deref(),
            Some("ab12")
        );
        assert_eq!(
            find_hash(s, "acd-v1-windows-x64.msi").as_deref(),
            Some("cd34")
        );
        assert_eq!(find_hash(s, "x"), None);
    }
    #[test]
    fn kinds_and_script() {
        assert_eq!(
            install_kind(Path::new(r"C:\Program Files\ACD\acd.exe")),
            Kind::Msi
        );
        assert_eq!(
            install_kind(Path::new(r"C:\Users\b\acd\acd.exe")),
            Kind::Zip
        );
        let s = helper_script(
            Kind::Zip,
            Path::new("a.zip"),
            Path::new("D"),
            Path::new("D/acd-ui.exe"),
            7,
        );
        assert!(s.contains("Wait-Process -Id 7") && s.contains("Expand-Archive"));
    }
    #[test]
    fn release_assets() {
        let r: Release = serde_json::from_str(
            r#"{"tag_name":"v1.0.0","assets":[{"name":"acd-v1.0.0-windows-x64.msi","browser_download_url":"u"},{"name":"SHA256SUMS.txt","browser_download_url":"s"}]}"#,
        )
        .unwrap();
        assert!(
            r.asset_for(Kind::Msi).is_some()
                && r.asset_for(Kind::Zip).is_none()
                && r.sums().is_some()
        );
    }
}
