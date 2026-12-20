//! Assistant settings and API-key storage.
//!
//! The key never goes into a project file, a report, a log or a status line. Where it is kept:
//! - Windows and macOS: the OS credential store (Credential Manager, Keychain) through `keyring`.
//! - Linux and other native targets: a file readable only by the user in the config folder.
//! - Browser: sessionStorage (gone when the tab closes) unless the user ticks "Remember on this
//!   device", which uses localStorage. Anyone with access to the browser profile can read that.
//!
//! Settings (model, limits) are separate from the key and hold nothing secret.

use acd_assistant::spend::{Limits, DEFAULT_MODEL};

#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    pub model: String,
    pub effort: String,
    pub limits: Limits,
    /// Optional API base URL (a corporate gateway). Empty means api.anthropic.com. Native only.
    pub base_url: String,
    /// Ask before every project edit, not only before destructive and long actions.
    pub confirm_edits: bool,
    /// Browser: keep the key in localStorage instead of sessionStorage.
    pub remember_web: bool,
    /// Spend in the current month, kept so the monthly limit survives restarts.
    pub month_key: String,
    pub month_usd: f64,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            model: DEFAULT_MODEL.into(),
            effort: "medium".into(),
            limits: Limits::default(),
            base_url: String::new(),
            confirm_edits: false,
            remember_web: false,
            month_key: String::new(),
            month_usd: 0.0,
        }
    }
}

impl Prefs {
    pub fn parse(text: &str) -> Prefs {
        let mut p = Prefs::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let v = v.trim();
            match k.trim() {
                "model" if !v.is_empty() => p.model = v.into(),
                "effort" => p.effort = v.into(),
                "session_limit" => {
                    p.limits.session_usd = v.parse().unwrap_or(p.limits.session_usd).max(0.0)
                }
                "month_limit" => {
                    p.limits.month_usd = v.parse().unwrap_or(p.limits.month_usd).max(0.0)
                }
                "max_rounds" => p.limits.max_rounds = v.parse().unwrap_or(p.limits.max_rounds),
                "base_url" => p.base_url = v.into(),
                "confirm_edits" => p.confirm_edits = v == "true",
                "remember_web" => p.remember_web = v == "true",
                "month_key" => p.month_key = v.into(),
                "month_usd" => p.month_usd = v.parse().unwrap_or(0.0),
                _ => {}
            }
        }
        p
    }

    pub fn to_text(&self) -> String {
        format!(
            "model={}\neffort={}\nsession_limit={}\nmonth_limit={}\nmax_rounds={}\nbase_url={}\nconfirm_edits={}\nremember_web={}\nmonth_key={}\nmonth_usd={:.6}\n",
            self.model.replace('\n', ""),
            self.effort,
            self.limits.session_usd,
            self.limits.month_usd,
            self.limits.max_rounds,
            self.base_url.replace('\n', ""),
            self.confirm_edits,
            self.remember_web,
            self.month_key,
            self.month_usd
        )
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn prefs_file() -> Option<std::path::PathBuf> {
    crate::help::config_dir().map(|d| d.join("assistant.txt"))
}

pub fn load_prefs() -> Prefs {
    #[cfg(not(target_arch = "wasm32"))]
    {
        prefs_file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|t| Prefs::parse(&t))
            .unwrap_or_default()
    }
    #[cfg(target_arch = "wasm32")]
    {
        crate::plat::web::local_get("avides.assistant")
            .map(|t| Prefs::parse(&t))
            .unwrap_or_default()
    }
}

pub fn save_prefs(p: &Prefs) {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(f) = prefs_file() {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(f, p.to_text());
    }
    #[cfg(target_arch = "wasm32")]
    crate::plat::web::local_set("avides.assistant", &p.to_text());
}

/// Where the saved key lives, in words, for the settings page.
pub fn key_location(remember_web: bool) -> &'static str {
    if cfg!(target_arch = "wasm32") {
        if remember_web {
            "this browser's localStorage (readable by anyone using this browser profile)"
        } else {
            "this tab's sessionStorage (cleared when you close the tab)"
        }
    } else if cfg!(windows) {
        "Windows Credential Manager"
    } else if cfg!(target_os = "macos") {
        "the macOS Keychain"
    } else {
        "a file in your config folder readable only by you"
    }
}

/// Only an Anthropic-looking key is accepted, and surrounding whitespace never reaches the API.
pub fn clean_key(s: &str) -> Result<String, String> {
    let k = s.trim().trim_matches(['"', '\'']).to_string();
    if k.is_empty() {
        return Err("Paste your API key first.".into());
    }
    if !k.starts_with("sk-ant-") {
        return Err(
            "That does not look like an Anthropic API key (it should start with sk-ant-).".into(),
        );
    }
    if k.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("The key contains spaces or line breaks; paste it again.".into());
    }
    Ok(k)
}

/// Show only the start and end of a key.
pub fn mask(key: &str) -> String {
    let n = key.chars().count();
    if n <= 14 {
        return "••••".into();
    }
    let head: String = key.chars().take(7).collect();
    let tail: String = key.chars().skip(n - 4).collect();
    format!("{head}…{tail}")
}

#[cfg(any(windows, target_os = "macos"))]
mod os {
    const SERVICE: &str = "AVIDES";
    const USER: &str = "anthropic-api-key";
    pub fn load() -> Option<String> {
        keyring::Entry::new(SERVICE, USER).ok()?.get_password().ok()
    }
    pub fn save(k: &str) -> Result<(), String> {
        keyring::Entry::new(SERVICE, USER)
            .and_then(|e| e.set_password(k))
            .map_err(|e| format!("Could not save to the system credential store: {e}"))
    }
    pub fn clear() {
        if let Ok(e) = keyring::Entry::new(SERVICE, USER) {
            let _ = e.delete_credential();
        }
    }
}

#[cfg(all(not(any(windows, target_os = "macos")), not(target_arch = "wasm32")))]
mod os {
    fn file() -> Option<std::path::PathBuf> {
        crate::help::config_dir().map(|d| d.join("assistant.key"))
    }
    pub fn load() -> Option<String> {
        std::fs::read_to_string(file()?)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }
    pub fn save(k: &str) -> Result<(), String> {
        let f = file().ok_or("No config folder is available on this system.")?;
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        write_private(&f, k).map_err(|e| format!("Could not save the key: {e}"))
    }
    pub fn clear() {
        if let Some(f) = file() {
            let _ = std::fs::remove_file(f);
        }
    }
    fn write_private(path: &std::path::Path, text: &str) -> std::io::Result<()> {
        #[cfg(unix)]
        {
            use std::io::Write;
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(path)?;
            f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
            f.write_all(text.as_bytes())
        }
        #[cfg(not(unix))]
        std::fs::write(path, text)
    }
}

#[cfg(target_arch = "wasm32")]
mod os {
    const K: &str = "avides.assistant.key";
    pub fn load() -> Option<String> {
        crate::plat::web::session_get(K)
            .or_else(|| crate::plat::web::local_get(K))
            .filter(|s| !s.is_empty())
    }
    pub fn save(k: &str) -> Result<(), String> {
        crate::plat::web::session_set(K, k);
        Ok(())
    }
    pub fn save_local(k: &str) {
        crate::plat::web::local_set(K, k);
    }
    pub fn clear() {
        crate::plat::web::session_set(K, "");
        crate::plat::web::local_set(K, "");
    }
}

pub fn load_key() -> Option<String> {
    os::load()
}

/// Keep the key where [`key_location`] says. In the browser, `remember` picks localStorage.
pub fn save_key(key: &str, _remember: bool) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        if _remember {
            os::save_local(key);
        }
    }
    os::save(key)
}

pub fn clear_key() {
    os::clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefs_round_trip_and_defaults() {
        let p = Prefs {
            model: "claude-opus-5-5".into(),
            limits: Limits {
                session_usd: 2.5,
                ..Limits::default()
            },
            confirm_edits: true,
            month_key: "2026-12".into(),
            month_usd: 1.25,
            ..Prefs::default()
        };
        assert_eq!(Prefs::parse(&p.to_text()), p);
        assert_eq!(
            Prefs::parse("garbage\nsession_limit=abc\n").limits,
            Limits::default()
        );
        // Never negative.
        assert_eq!(Prefs::parse("session_limit=-5").limits.session_usd, 0.0);
    }

    #[test]
    fn keys_are_validated_and_masked() {
        assert!(clean_key("  \"sk-ant-api03-abcdefghij\"\n").is_ok());
        assert!(clean_key("sk-abc").is_err());
        assert!(clean_key("").is_err());
        assert!(clean_key("sk-ant-a b").is_err());
        let m = mask("sk-ant-api03-SECRETSECRETSECRET1234");
        assert!(m.ends_with("1234") && !m.contains("SECRET"));
        assert_eq!(mask("short"), "••••");
        // The prefs file never contains a key.
        assert!(!Prefs::default().to_text().contains("sk-ant"));
    }
}
