//! Site policy: an optional `policy.toml` that an administrator (or a program office) places on the
//! machine. It can make the app read-only and show a handling marking (for example
//! `CUI // PROPRIETARY`) in a banner at the top and bottom of the window.
//!
//! ```toml
//! read_only = true
//! [marking]
//! text = "CUI // PROPRIETARY"
//! color = "red"        # green, blue, amber, red or purple; default amber
//! ```
//!
//! Where it is looked for, first match wins: the file named by `ACD_POLICY`, then
//! `%ProgramData%\AVIDES\policy.toml` (Windows), `/Library/Application Support/AVIDES/policy.toml`
//! (macOS) or `/etc/avides/policy.toml` (elsewhere). The browser build has no policy file.
//! A file that exists but cannot be read or parsed fails closed: read-only, with a marking that says so.

use eframe::egui::{self, Color32, RichText};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marking {
    pub text: String,
    pub color: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Policy {
    pub read_only: bool,
    pub marking: Option<Marking>,
    /// The file the policy came from, for the banner tooltip and the docs.
    pub source: Option<String>,
}

impl Policy {
    pub fn is_active(&self) -> bool {
        self.read_only || self.marking.is_some()
    }

    /// Parse the text of a policy file. Unknown keys are an error, so a typo cannot silently
    /// leave a restriction off.
    pub fn parse(text: &str) -> Result<Policy, String> {
        let v: toml::Value = toml::from_str(text).map_err(|e| e.to_string())?;
        let t = v.as_table().ok_or("the policy must be a table")?;
        let mut p = Policy::default();
        for (k, val) in t {
            match k.as_str() {
                "read_only" => {
                    p.read_only = val.as_bool().ok_or("read_only must be true or false")?;
                }
                "marking" => {
                    let m = val.as_table().ok_or("[marking] must be a table")?;
                    let mut mk = Marking {
                        text: String::new(),
                        color: "amber".into(),
                    };
                    for (mk_k, mk_v) in m {
                        let s = mk_v
                            .as_str()
                            .ok_or_else(|| format!("marking.{mk_k} must be a string"))?;
                        match mk_k.as_str() {
                            "text" => mk.text = s.trim().to_string(),
                            "color" => mk.color = s.trim().to_lowercase(),
                            other => return Err(format!("unknown key marking.{other}")),
                        }
                    }
                    if mk.text.is_empty() {
                        return Err("marking.text is empty".into());
                    }
                    if color(&mk.color).is_none() {
                        return Err(format!(
                            "marking.color \"{}\" is not one of green, blue, amber, red, purple",
                            mk.color
                        ));
                    }
                    p.marking = Some(mk);
                }
                other => return Err(format!("unknown key {other}")),
            }
        }
        Ok(p)
    }

    /// The policy that applies on this machine (none when there is no file).
    pub fn load() -> Policy {
        #[cfg(target_arch = "wasm32")]
        {
            Policy::default()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(path) = locate() else {
                return Policy::default();
            };
            let shown = path.display().to_string();
            let parsed = std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| Policy::parse(&t));
            match parsed {
                Ok(mut p) => {
                    p.source = Some(shown);
                    p
                }
                Err(e) => Policy {
                    read_only: true,
                    marking: Some(Marking {
                        text: "POLICY FILE INVALID: READ-ONLY".into(),
                        color: "red".into(),
                    }),
                    source: Some(format!("{shown} ({e})")),
                },
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn locate() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("ACD_POLICY").filter(|p| !p.is_empty()) {
        return Some(p.into());
    }
    let machine: Option<std::path::PathBuf> = if cfg!(windows) {
        std::env::var_os("ProgramData")
            .map(|d| std::path::Path::new(&d).join("AVIDES").join("policy.toml"))
    } else if cfg!(target_os = "macos") {
        Some("/Library/Application Support/AVIDES/policy.toml".into())
    } else {
        Some("/etc/avides/policy.toml".into())
    };
    machine.filter(|p| p.exists())
}

fn color(name: &str) -> Option<Color32> {
    Some(match name {
        "green" => Color32::from_rgb(0x2e, 0x7d, 0x32),
        "blue" => Color32::from_rgb(0x1f, 0x5f, 0xbf),
        "amber" => Color32::from_rgb(0xb2, 0x7a, 0x00),
        "red" => Color32::from_rgb(0xb7, 0x1c, 0x1c),
        "purple" => Color32::from_rgb(0x6a, 0x1b, 0x9a),
        _ => return None,
    })
}

/// A full-width marking bar. `id` keeps the top and bottom panels apart.
pub fn banner(ctx: &egui::Context, p: &Policy, top: bool) {
    if !p.is_active() {
        return;
    }
    let (text, bg) = match (&p.marking, p.read_only) {
        (Some(m), _) => (m.text.clone(), color(&m.color).unwrap_or(Color32::DARK_RED)),
        (None, true) => (
            "READ-ONLY".to_string(),
            color("blue").unwrap_or(Color32::BLUE),
        ),
        (None, false) => return,
    };
    let panel = if top {
        egui::TopBottomPanel::top("policy_banner_top")
    } else {
        egui::TopBottomPanel::bottom("policy_banner_bottom")
    };
    panel
        .exact_height(20.0)
        .show_separator_line(false)
        .frame(egui::Frame::NONE.fill(bg))
        .show(ctx, |ui| {
            let mut label = text;
            if p.read_only && top && p.marking.is_some() {
                label.push_str("   ·   READ-ONLY");
            }
            ui.centered_and_justified(|ui| {
                let r = ui.label(RichText::new(label).strong().small().color(Color32::WHITE));
                if let Some(s) = &p.source {
                    r.on_hover_text(format!("Set by the site policy file: {s}"));
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_marking_and_read_only() {
        let p = Policy::parse(
            "read_only = true\n[marking]\ntext = \"CUI // PROPRIETARY\"\ncolor = \"Red\"\n",
        )
        .unwrap();
        assert!(p.read_only);
        let m = p.marking.unwrap();
        assert_eq!(
            (m.text.as_str(), m.color.as_str()),
            ("CUI // PROPRIETARY", "red")
        );
    }

    #[test]
    fn empty_policy_is_inactive() {
        assert!(!Policy::parse("").unwrap().is_active());
    }

    #[test]
    fn typos_and_bad_values_are_errors() {
        assert!(Policy::parse("read-only = true").is_err());
        assert!(Policy::parse("read_only = \"yes\"").is_err());
        assert!(Policy::parse("[marking]\ntext = \"\"").is_err());
        assert!(Policy::parse("[marking]\ntext = \"X\"\ncolor = \"pink\"").is_err());
        assert!(Policy::parse("[marking]\ntext = \"X\"\nsize = \"big\"").is_err());
    }
}
