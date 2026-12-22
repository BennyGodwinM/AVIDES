//! App preferences that are not look-and-feel (those live in `theme::Access`): start screen,
//! default units and class, number format, autosave. Desktop: `prefs.txt` in the config folder.
//! Browser: localStorage `avides.prefs`. Read anywhere through [`get`], changed through [`set`].

use std::sync::Mutex;

/// How numbers are rounded for display (`theme::fmt_num`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Decimals {
    /// Fewer decimals for big numbers (the default).
    #[default]
    Auto,
    /// Always this many decimals (0 to 6) below 1000.
    Fixed(u8),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Prefs {
    /// Show the start screen when the app launches.
    pub show_start: bool,
    /// Units for new projects: true = SI.
    pub default_si: bool,
    /// Aircraft class id for "New project" (`library::AircraftClass::id`).
    pub default_class: String,
    pub decimals: Decimals,
    /// Group thousands with commas (29,121).
    pub thousands: bool,
    /// Desktop: save the open project file every few minutes while it changes.
    pub autosave: bool,
    pub autosave_mins: u32,
    /// Show the Next-step bar at the bottom of the window.
    pub next_bar: bool,
    /// Show the old flat tab bar instead of the stage rail (expert mode).
    pub flat_tabs: bool,
    /// The Advanced switch: show every tool, not only what the six steps need.
    pub advanced: bool,
    /// Name recorded in the edit history.
    pub author: String,
    /// "Work offline": contact no server at all.
    pub offline: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            show_start: true,
            default_si: false,
            default_class: "light".into(),
            decimals: Decimals::Auto,
            thousands: true,
            autosave: false,
            autosave_mins: 5,
            next_bar: true,
            flat_tabs: false,
            advanced: false,
            author: default_author(),
            offline: false,
        }
    }
}

fn default_author() -> String {
    ["USERNAME", "USER"]
        .iter()
        .find_map(|k| std::env::var(k).ok())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "unknown".into())
}

static PREFS: Mutex<Option<Prefs>> = Mutex::new(None);

pub fn get() -> Prefs {
    let mut g = PREFS.lock().unwrap();
    g.get_or_insert_with(|| {
        let p = load();
        acd_core::net::set_offline(p.offline);
        p
    })
    .clone()
}

pub fn set(p: Prefs) {
    acd_core::net::set_offline(p.offline);
    save(&p);
    *PREFS.lock().unwrap() = Some(p);
}

pub fn parse(text: &str) -> Prefs {
    let mut p = Prefs::default();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let v = v.trim();
        match k.trim() {
            "show_start" => p.show_start = v != "false",
            "default_si" => p.default_si = v == "true",
            "default_class" if !v.is_empty() => p.default_class = v.to_string(),
            "decimals" => {
                p.decimals = match v.parse::<u8>() {
                    Ok(n) if n <= 6 => Decimals::Fixed(n),
                    _ => Decimals::Auto,
                }
            }
            "author" if !v.is_empty() => p.author = v.to_string(),
            "next_bar" => p.next_bar = v != "false",
            "flat_tabs" => p.flat_tabs = v == "true",
            "advanced" => p.advanced = v == "true",
            "offline" => p.offline = v == "true",
            "thousands" => p.thousands = v != "false",
            "autosave" => p.autosave = v == "true",
            "autosave_mins" => {
                if let Ok(n) = v.parse::<u32>() {
                    p.autosave_mins = n.clamp(1, 60);
                }
            }
            _ => {}
        }
    }
    p
}

pub fn render(p: &Prefs) -> String {
    let dec = match p.decimals {
        Decimals::Auto => "auto".to_string(),
        Decimals::Fixed(n) => n.to_string(),
    };
    format!(
        "show_start={}\ndefault_si={}\ndefault_class={}\ndecimals={}\nthousands={}\nautosave={}\nautosave_mins={}\nnext_bar={}\nflat_tabs={}\nadvanced={}\nauthor={}\noffline={}\n",
        p.show_start, p.default_si, p.default_class, dec, p.thousands, p.autosave, p.autosave_mins, p.next_bar, p.flat_tabs, p.advanced, p.author.replace('\n', " "), p.offline
    )
}

fn load() -> Prefs {
    #[cfg(target_arch = "wasm32")]
    return crate::plat::web::local_get("avides.prefs")
        .map(|t| parse(&t))
        .unwrap_or_default();
    #[cfg(not(target_arch = "wasm32"))]
    crate::theme::config_sibling("prefs.txt")
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|t| parse(&t))
        .unwrap_or_default()
}

fn save(p: &Prefs) {
    #[cfg(target_arch = "wasm32")]
    crate::plat::web::local_set("avides.prefs", &render(p));
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(f) = crate::theme::config_sibling("prefs.txt") {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(f, render(p));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let p = Prefs {
            show_start: false,
            default_si: true,
            default_class: "fighter".into(),
            decimals: Decimals::Fixed(3),
            thousands: false,
            autosave: true,
            autosave_mins: 10,
            next_bar: false,
            flat_tabs: true,
            advanced: true,
            author: "Ann Lee".into(),
            offline: true,
        };
        assert_eq!(parse(&render(&p)), p);
    }

    #[test]
    fn bad_values_fall_back() {
        let p = parse("decimals=99\nautosave_mins=0\nshow_start=maybe\njunk\n");
        assert_eq!(p.decimals, Decimals::Auto);
        assert_eq!(p.autosave_mins, 1);
        assert!(p.show_start);
    }
}
