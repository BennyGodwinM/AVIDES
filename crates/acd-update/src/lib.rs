//! Self-update from GitHub Releases.
//!
//! Flow: `check` asks the GitHub API for the latest release and compares semantic versions; the
//! caller shows the release notes and the integrity status; only when the user accepts does
//! `download_verified` fetch the asset and check it against the release's `SHA256SUMS.txt`, and
//! `apply` hand over to a small helper that waits for this process to exit, installs and restarts
//! the app. On Windows that is a PowerShell script (MSI for installed copies, zip extraction for
//! portable ones); on macOS it is a shell script that mounts the release's disk image and replaces
//! the `.app` bundle.
// `notes.rs` is also compiled into the browser build (no network code), so it stays free of
// anything else in this crate.
pub mod notes;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

pub const REPO: &str = "BennyGodwinM/AVIDES";

#[derive(Debug)]
pub struct Error(pub String);
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
type Result<T> = std::result::Result<T, Error>;
mod signature;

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
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Msi,
    Zip,
    /// macOS disk image containing the `.app` bundle.
    Dmg,
}

/// Seconds the installer step takes after the download (MSI with UAC prompt, zip unpack, dmg copy).
pub fn install_secs(kind: Kind) -> f64 {
    match kind {
        Kind::Msi => 45.0,
        Kind::Zip => 20.0,
        Kind::Dmg => 25.0,
    }
}

/// Total time estimate: download at `rate` bytes/s plus verify and install.
pub fn total_secs(size: u64, rate: f64, kind: Kind) -> f64 {
    size as f64 / rate.max(1.0) + 3.0 + install_secs(kind)
}

/// Name of the app bundle inside the disk image.
pub const APP_BUNDLE: &str = "AVIDES.app";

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
        self.asset_for_arch(kind, std::env::consts::ARCH)
    }
    /// Like `asset_for` but for an explicit CPU architecture (`std::env::consts::ARCH` values).
    pub fn asset_for_arch(&self, kind: Kind, arch: &str) -> Option<&Asset> {
        self.asset(match kind {
            Kind::Msi => "-windows-x64.msi",
            Kind::Zip => "-windows-x64.zip",
            Kind::Dmg => dmg_suffix(arch),
        })
    }
    /// Parsed release notes (headline plus grouped changes).
    pub fn parsed_notes(&self) -> notes::Notes {
        notes::parse(self.body.as_deref().unwrap_or(""))
    }
    /// Size in bytes of the package this install would download.
    pub fn download_size(&self, kind: Kind) -> Option<u64> {
        self.asset_for(kind).map(|a| a.size).filter(|s| *s > 0)
    }
    pub fn sums(&self) -> Option<&Asset> {
        self.asset("SHA256SUMS.txt")
    }
}

/// Release asset suffix of the macOS disk image for `arch`: Apple silicon gets arm64, all else x64.
pub fn dmg_suffix(arch: &str) -> &'static str {
    match arch {
        "aarch64" | "arm64" => "-macos-arm64.dmg",
        _ => "-macos-x64.dmg",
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

fn refuse_offline() -> Result<()> {
    if acd_core::net::offline() {
        return Err(Error(acd_core::net::OFFLINE_MESSAGE.into()));
    }
    Ok(())
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent(concat!("acd-updater/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(600))
        .build()
}

/// Agent for the installer download: no overall deadline (a large file on a slow link must not be
/// cut off), but a stalled connection still times out.
fn download_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent(concat!("acd-updater/", env!("CARGO_PKG_VERSION")))
        .timeout_connect(std::time::Duration::from_secs(30))
        .timeout_read(std::time::Duration::from_secs(60))
        .build()
}

/// Last path component of a release asset name, so a hostile feed cannot place the download
/// outside the staging directory.
fn safe_asset_name(name: &str) -> Option<&str> {
    let n = name.rsplit(['/', '\\']).next()?;
    (!n.is_empty() && n != "." && n != ".." && !n.contains(':')).then_some(n)
}

/// Every published release newer than `current`, newest first (so a user several versions behind
/// can see everything that changed). Falls back to the latest release alone when the list is
/// unavailable.
pub fn check_all(current: &str) -> Result<Vec<Release>> {
    refuse_offline()?;
    let url = format!("{}/releases?per_page=30", feed_base());
    let list: Vec<Release> = agent()
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| err("update check failed", e))?
        .into_json()
        .map_err(|e| err("bad release data", e))?;
    Ok(newer_than(list, current))
}

/// Latest published release if it is newer than `current`.
pub fn check(current: &str) -> Result<Option<Release>> {
    Ok(check_all(current)?.into_iter().next())
}

/// Where release information comes from: GitHub, or (test hook) the server named by the
/// `ACD_UPDATE_FEED` environment variable, which must serve `<base>/releases` in the same JSON.
/// End-to-end update tests use it to serve a fake newer release from a local web server.
fn feed_base() -> String {
    match std::env::var("ACD_UPDATE_FEED") {
        Ok(u) if !u.trim().is_empty() => u.trim().trim_end_matches('/').to_string(),
        _ => format!("https://api.github.com/repos/{REPO}"),
    }
}

/// Test hook: append `event` to the file named by `ACD_UPDATE_LOG` (no-op when unset), so an
/// end-to-end test can follow an update across the restart.
pub fn log_event(event: &str) {
    if let Some(p) = std::env::var_os("ACD_UPDATE_LOG") {
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(p) {
            let _ = std::io::Write::write_all(&mut f, format!("{event}\n").as_bytes());
        }
    }
}

/// Keep published releases newer than `current`, newest first.
pub fn newer_than(mut l: Vec<Release>, current: &str) -> Vec<Release> {
    l.retain(|r| !r.draft && !r.prerelease && is_newer(&r.tag_name, current));
    l.sort_by_key(|r| std::cmp::Reverse(r.version()));
    l
}

/// Finds `name` in a `sha256sum`-style listing ("<hex>  <file>").
pub fn find_hash(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let (h, f) = l.split_once(char::is_whitespace)?;
        (f.trim().trim_start_matches('*') == name).then(|| h.to_ascii_lowercase())
    })
}

/// Stream `url` to `dest`, returning the SHA-256 hex digest. `progress(done, total)` is optional.
fn download(
    url: &str,
    dest: &Path,
    progress: &mut dyn FnMut(u64, u64),
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<String> {
    let resp = download_agent()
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
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            drop(f);
            let _ = fs::remove_file(dest);
            return Err(Error("update cancelled".into()));
        }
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
    download_verified_cancel(
        rel,
        kind,
        dir,
        progress,
        &std::sync::atomic::AtomicBool::new(false),
    )
}

/// Like `download_verified`; setting `cancel` stops the download and deletes the partial file.
pub fn download_verified_cancel(
    rel: &Release,
    kind: Kind,
    dir: &Path,
    progress: &mut dyn FnMut(u64, u64),
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<PathBuf> {
    download_checked(signature::pinned_key(), rel, kind, dir, progress, cancel)
}

fn download_checked(
    key: Option<&str>,
    rel: &Release,
    kind: Kind,
    dir: &Path,
    progress: &mut dyn FnMut(u64, u64),
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<PathBuf> {
    refuse_offline()?;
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
    if let Some(key) = key {
        let sig = rel.asset("SHA256SUMS.txt.minisig").ok_or_else(|| {
            Error("the release checksums are not signed; refusing to install".into())
        })?;
        let sig = agent()
            .get(&sig.browser_download_url)
            .call()
            .map_err(|e| err("cannot fetch the checksum signature", e))?
            .into_string()
            .map_err(|e| err("bad checksum signature", e))?;
        signature::verify(key, sums.as_bytes(), &sig)?;
    }
    let want = find_hash(&sums, &asset.name)
        .ok_or_else(|| Error(format!("{} is not listed in SHA256SUMS.txt", asset.name)))?;
    fs::create_dir_all(dir).map_err(|e| err("cannot create download folder", e))?;
    let name = safe_asset_name(&asset.name)
        .ok_or_else(|| Error(format!("unsafe asset name {:?}", asset.name)))?;
    let dest = dir.join(name);
    let got = download(&asset.browser_download_url, &dest, progress, cancel)?;
    if got != want {
        let _ = fs::remove_file(&dest);
        return Err(Error(format!(
            "checksum mismatch for {} (expected {want}, got {got})",
            asset.name
        )));
    }
    Ok(dest)
}

/// The `.app` bundle that contains `exe` (".../X.app/Contents/MacOS/bin"), if it runs from one.
pub fn bundle_path(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    let is_bundle = macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && app.extension().is_some_and(|e| e == "app");
    is_bundle.then(|| app.to_path_buf())
}

/// Disk image on macOS (bundle or bare binary); on Windows MSI when this exe lives under
/// Program Files (installed copy), zip otherwise (portable copy).
pub fn install_kind(exe: &Path) -> Kind {
    if cfg!(target_os = "macos") || bundle_path(exe).is_some() {
        return Kind::Dmg;
    }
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

fn sh_quote(p: &Path) -> String {
    format!("'{}'", p.display().to_string().replace('\'', "'\\''"))
}

/// POSIX shell script that waits for `pid`, mounts `dmg`, replaces `<dest_dir>/APP_BUNDLE` with
/// the bundle from the image, clears quarantine, detaches and relaunches the app with `open`.
pub fn dmg_helper_script(dmg: &Path, dest_dir: &Path, pid: u32) -> String {
    let dest = PathBuf::from(format!("{}/{APP_BUNDLE}", dest_dir.display()));
    format!(
        "#!/bin/sh\n\
         set -eu\n\
         DMG={dmg}\n\
         DEST={dest}\n\
         i=0\n\
         while kill -0 {pid} 2>/dev/null && [ \"$i\" -lt 120 ]; do sleep 1; i=$((i+1)); done\n\
         MNT=$(mktemp -d /tmp/acd-update-mnt.XXXXXX)\n\
         hdiutil attach -nobrowse -readonly -mountpoint \"$MNT\" \"$DMG\" >/dev/null\n\
         trap 'hdiutil detach \"$MNT\" -quiet || hdiutil detach -force \"$MNT\" -quiet; rmdir \"$MNT\" 2>/dev/null || true' EXIT\n\
         rm -rf \"$DEST.new\"\n\
         ditto \"$MNT/{app}\" \"$DEST.new\"\n\
         xattr -dr com.apple.quarantine \"$DEST.new\" 2>/dev/null || true\n\
         rm -rf \"$DEST\"\n\
         mv \"$DEST.new\" \"$DEST\"\n\
         open \"$DEST\"\n",
        dmg = sh_quote(dmg),
        dest = sh_quote(&dest),
        app = APP_BUNDLE,
    )
}

/// Helper script that waits for `pid` to exit, installs `pkg`, then restarts `exe`. For `Dmg`
/// the script is shell and `install_dir` is the folder that holds the `.app`.
pub fn helper_script(kind: Kind, pkg: &Path, install_dir: &Path, exe: &Path, pid: u32) -> String {
    if kind == Kind::Dmg {
        return dmg_helper_script(pkg, install_dir, pid);
    }
    let q = |p: &Path| p.display().to_string().replace('\'', "''");
    let install = match kind {
        Kind::Dmg => unreachable!(),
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
         # Started from PowerShell 7 the app inherits its module path, and Windows PowerShell 5.1\r\n\
         # then loads PowerShell 7's Expand-Archive, which fails. Use the machine's own path.\r\n\
         $env:PSModulePath = [Environment]::GetEnvironmentVariable('PSModulePath', 'Machine')\r\n\
         try {{ Wait-Process -Id {pid} -Timeout 120 -ErrorAction SilentlyContinue }} catch {{}}\r\n\
         {install}\r\n\
         Start-Process -FilePath '{}'\r\n",
        q(exe)
    )
}

fn writable_dir(d: &Path) -> bool {
    let probe = d.join(format!(".acd-write-test-{}", std::process::id()));
    let ok = fs::File::create(&probe).is_ok();
    let _ = fs::remove_file(&probe);
    ok
}

/// Folder the new `.app` goes into: next to the running bundle if writable, else /Applications.
pub fn mac_install_dir(exe: &Path) -> Option<PathBuf> {
    let beside = bundle_path(exe).and_then(|b| b.parent().map(Path::to_path_buf));
    beside
        .filter(|d| writable_dir(d))
        .or_else(|| Some(PathBuf::from("/Applications")).filter(|d| writable_dir(d)))
}

/// Launch the installer helper. The caller must exit the app right afterwards.
pub fn apply(kind: Kind, pkg: &Path) -> Result<()> {
    let exe = std::env::current_exe().map_err(|e| err("cannot locate exe", e))?;
    if kind == Kind::Dmg {
        return apply_dmg(pkg, &exe);
    }
    let dir = exe.parent().unwrap_or(Path::new(".")).to_path_buf();
    let ps1 = pkg.with_extension("update.ps1");
    // Windows PowerShell 5.1 reads a script without a BOM as the ANSI code page, which mangles
    // non-ASCII paths (a user name such as "José"); a UTF-8 BOM makes it read UTF-8.
    fs::write(
        &ps1,
        format!(
            "\u{feff}{}",
            helper_script(kind, pkg, &dir, &exe, std::process::id())
        ),
    )
    .map_err(|e| err("cannot write update script", e))?;
    if !cfg!(windows) {
        return Err(Error(format!(
            "automatic install is not available on this platform; the verified download is at {}",
            pkg.display()
        )));
    }
    let mut powershell = std::process::Command::new("powershell");
    acd_core::process::hide_console(&mut powershell)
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

/// macOS: run the shell helper, or open the disk image for a manual drag-install when no
/// writable install folder exists.
fn apply_dmg(dmg: &Path, exe: &Path) -> Result<()> {
    if !cfg!(target_os = "macos") {
        return Err(Error(format!(
            "automatic install is not available on this platform; the verified download is at {}",
            dmg.display()
        )));
    }
    let Some(dest) = mac_install_dir(exe) else {
        std::process::Command::new("open")
            .arg(dmg)
            .spawn()
            .map_err(|e| err("cannot open the disk image", e))?;
        return Err(Error(
            "no writable install folder; the disk image is open, drag the app to Applications"
                .into(),
        ));
    };
    let sh = dmg.with_extension("update.sh");
    fs::write(&sh, dmg_helper_script(dmg, &dest, std::process::id()))
        .map_err(|e| err("cannot write update script", e))?;
    std::process::Command::new("/bin/sh")
        .arg(&sh)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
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
    /// Release notes of an update the user accepted; shown once as "what's new" after restart.
    #[serde(default)]
    pub whats_new: Option<WhatsNew>,
}

/// Notes kept across the restart that installs an update.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WhatsNew {
    pub tag: String,
    pub body: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            check_on_startup: true,
            skipped: None,
            whats_new: None,
        }
    }
}

fn settings_path() -> Option<PathBuf> {
    let mac = || {
        std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join("Library").join("Application Support"))
            .filter(|_| cfg!(target_os = "macos"))
    };
    let base = mac()
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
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
    #[test]
    fn asset_names_cannot_escape_the_staging_dir() {
        assert_eq!(
            super::safe_asset_name("avides-1.0.zip"),
            Some("avides-1.0.zip")
        );
        assert_eq!(super::safe_asset_name("../../evil.exe"), Some("evil.exe"));
        assert_eq!(super::safe_asset_name("a\\b\\c.msi"), Some("c.msi"));
        assert_eq!(super::safe_asset_name(".."), None);
        assert_eq!(super::safe_asset_name("dir/"), None);
        assert_eq!(super::safe_asset_name("C:evil"), None);
    }

    use super::*;
    /// Serve a fake release feed and package from a local socket and run check, download and
    /// verification against it (the same path the Windows end-to-end test uses).
    #[test]
    fn feed_download_and_verify() {
        use std::io::{Read as _, Write as _};
        let pkg = b"pretend this is a zip".to_vec();
        let hash: String = Sha256::digest(&pkg)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let lis = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", lis.local_addr().unwrap());
        let name = "acd-v9.9.9-windows-x64.zip";
        let feed = format!(
            r#"[{{"tag_name":"v9.9.9","body":"Hi.\n\n### Added\n- Thing.","assets":[
            {{"name":"{name}","browser_download_url":"{base}/pkg","size":{}}},
            {{"name":"SHA256SUMS.txt","browser_download_url":"{base}/sums","size":1}}]}},
            {{"tag_name":"v0.0.1","assets":[]}}]"#,
            pkg.len()
        );
        let sums = format!("{hash}  {name}\n");
        let (p2, f2) = (pkg.clone(), feed.clone());
        std::thread::spawn(move || {
            for c in lis.incoming().take(3) {
                let mut c = c.unwrap();
                let mut buf = [0u8; 2048];
                let n = c.read(&mut buf).unwrap();
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let body: Vec<u8> = if req.starts_with("GET /releases") {
                    f2.clone().into_bytes()
                } else if req.starts_with("GET /sums") {
                    sums.clone().into_bytes()
                } else {
                    p2.clone()
                };
                let _ = write!(
                    c,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = c.write_all(&body);
            }
        });
        std::env::set_var("ACD_UPDATE_FEED", &base);
        let l = check_all("0.6.5").unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].tag_name, "v9.9.9");
        let dir = std::env::temp_dir().join(format!("acd-update-test-{}", std::process::id()));
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let p = download_checked(None, &l[0], Kind::Zip, &dir, &mut |_, _| {}, &cancel).unwrap();
        assert_eq!(fs::read(&p).unwrap(), pkg);
        std::env::remove_var("ACD_UPDATE_FEED");
        let _ = fs::remove_dir_all(dir);
    }

    /// With a key built in, the checksums must carry a valid signature before anything is fetched.
    #[test]
    fn download_refuses_unsigned_or_wrongly_signed_checksums() {
        use std::io::{Read as _, Write as _};
        let key = signature::key_line(include_str!("../tests/sig/k.pub")).unwrap();
        let other = signature::key_line(include_str!("../tests/sig/other.pub")).unwrap();
        let lis = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", lis.local_addr().unwrap());
        std::thread::spawn(move || {
            for c in lis.incoming() {
                let mut c = c.unwrap();
                let mut buf = [0u8; 2048];
                let n = c.read(&mut buf).unwrap();
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let body: &[u8] = if req.starts_with("GET /sig") {
                    include_bytes!("../tests/sig/sums.minisig")
                } else if req.starts_with("GET /sums") {
                    include_bytes!("../tests/sig/sums")
                } else {
                    b"package"
                };
                let _ = write!(
                    c,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = c.write_all(body);
            }
        });
        let asset = |name: &str, path: &str| {
            format!(r#"{{"name":"{name}","browser_download_url":"{base}/{path}","size":7}}"#)
        };
        let release = |signed: bool| -> Release {
            let mut assets = vec![
                asset("acd-v9.0.0-windows-x64.msi", "pkg"),
                asset("SHA256SUMS.txt", "sums"),
            ];
            if signed {
                assets.push(asset("SHA256SUMS.txt.minisig", "sig"));
            }
            serde_json::from_str(&format!(
                r#"{{"tag_name":"v9.0.0","assets":[{}]}}"#,
                assets.join(",")
            ))
            .unwrap()
        };
        let dir = std::env::temp_dir().join(format!("acd-sig-test-{}", std::process::id()));
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let go = |key: &str, rel: &Release| {
            download_checked(Some(key), rel, Kind::Msi, &dir, &mut |_, _| {}, &cancel)
                .unwrap_err()
                .to_string()
        };
        assert!(go(key, &release(false)).contains("not signed"));
        assert!(go(other, &release(true)).contains("signature"));
        // A good signature gets as far as the package, whose hash is not the listed one.
        assert!(go(key, &release(true)).contains("checksum mismatch"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn newer_than_filters_and_sorts() {
        let mk = |t: &str, draft, pre| Release {
            tag_name: t.into(),
            name: None,
            body: None,
            published_at: None,
            html_url: String::new(),
            assets: vec![],
            draft,
            prerelease: pre,
        };
        let l = vec![
            mk("v0.6.5", false, false),
            mk("v0.7.0", false, false),
            mk("v0.6.6", false, false),
            mk("v0.8.0", true, false),
            mk("v0.9.0-rc1", false, true),
        ];
        let v: Vec<_> = newer_than(l, "0.6.5")
            .into_iter()
            .map(|r| r.tag_name)
            .collect();
        assert_eq!(v, ["v0.7.0", "v0.6.6"]);
    }

    #[test]
    fn time_estimate() {
        assert!(total_secs(180_000_000, notes::ASSUMED_BYTES_PER_SEC, Kind::Msi) > 100.0);
    }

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
        if cfg!(target_os = "macos") {
            // On macOS every copy updates from the disk image.
            assert_eq!(install_kind(Path::new("/Applications/acd-ui")), Kind::Dmg);
        } else {
            assert_eq!(
                install_kind(Path::new(r"C:\Program Files\ACD\acd.exe")),
                Kind::Msi
            );
            assert_eq!(
                install_kind(Path::new(r"C:\Users\b\acd\acd.exe")),
                Kind::Zip
            );
        }
        let s = helper_script(
            Kind::Zip,
            Path::new("a.zip"),
            Path::new("D"),
            Path::new("D/acd-ui.exe"),
            7,
        );
        assert!(
            s.contains("Wait-Process -Id 7")
                && s.contains("Expand-Archive")
                && s.contains("PSModulePath")
        );
    }
    #[test]
    fn dmg_asset_by_arch() {
        let r: Release = serde_json::from_str(
            r#"{"tag_name":"v1.0.0","assets":[{"name":"acd-v1.0.0-macos-arm64.dmg","browser_download_url":"a"},{"name":"acd-v1.0.0-macos-x64.dmg","browser_download_url":"x"},{"name":"acd-v1.0.0-windows-x64.msi","browser_download_url":"m"}]}"#,
        )
        .unwrap();
        let url = |arch| {
            r.asset_for_arch(Kind::Dmg, arch)
                .unwrap()
                .browser_download_url
                .clone()
        };
        assert_eq!(url("aarch64"), "a");
        assert_eq!(url("x86_64"), "x");
        assert_eq!(
            r.asset_for_arch(Kind::Msi, "aarch64")
                .unwrap()
                .browser_download_url,
            "m"
        );
    }
    #[test]
    fn bundle_detection() {
        let exe = Path::new("/Applications/AVIDES.app/Contents/MacOS/acd-ui");
        assert_eq!(
            bundle_path(exe),
            Some(PathBuf::from("/Applications/AVIDES.app"))
        );
        assert_eq!(install_kind(exe), Kind::Dmg);
        assert_eq!(bundle_path(Path::new("/usr/local/bin/acd-ui")), None);
    }
    #[test]
    fn dmg_script() {
        let s = helper_script(
            Kind::Dmg,
            Path::new("/tmp/it's/a.dmg"),
            Path::new("/Users/b/Apps"),
            Path::new("/ignored"),
            42,
        );
        assert!(s.starts_with("#!/bin/sh"));
        assert!(s.contains("kill -0 42"));
        assert!(s.contains("hdiutil attach -nobrowse -readonly"));
        assert!(s.contains("DMG='/tmp/it'\\''s/a.dmg'"));
        assert!(s.contains("DEST='/Users/b/Apps/AVIDES.app'"));
        assert!(s.contains("xattr -dr com.apple.quarantine"));
        assert!(s.contains("ditto "));
        assert!(s.trim_end().ends_with("open \"$DEST\""));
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
