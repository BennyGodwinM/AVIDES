//! Remembered panel layout: sidebar and inspector widths, inspector side and visibility.
//! Desktop: `layout.txt` in the config folder. Browser: localStorage `avides.layout`.

use std::sync::atomic::{AtomicU32, Ordering};

/// Desktop sidebar width chosen by dragging its edge (bits of an f32; 0 = default).
pub static SIDEBAR_USER_W: AtomicU32 = AtomicU32::new(0);
pub const SIDEBAR_MIN_W: f32 = 240.0;
pub const SIDEBAR_MAX_W: f32 = 480.0;
pub const INSPECTOR_MIN_W: f32 = 200.0;
pub const INSPECTOR_MAX_W: f32 = 420.0;
pub const INSPECTOR_DEFAULT_W: f32 = 250.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layout {
    /// 0 = default width.
    pub sidebar_w: f32,
    pub inspector_w: f32,
    pub inspector_left: bool,
    pub inspector_open: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            sidebar_w: 0.0,
            inspector_w: INSPECTOR_DEFAULT_W,
            inspector_left: false,
            inspector_open: true,
        }
    }
}

pub fn sidebar_user_w() -> f32 {
    f32::from_bits(SIDEBAR_USER_W.load(Ordering::Relaxed))
}

pub fn set_sidebar_user_w(w: f32) {
    SIDEBAR_USER_W.store(w.to_bits(), Ordering::Relaxed);
}

pub fn parse(text: &str) -> Layout {
    let mut l = Layout::default();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let v = v.trim();
        match k.trim() {
            "sidebar_w" => {
                if let Ok(w) = v.parse::<f32>() {
                    l.sidebar_w = if w >= SIDEBAR_MIN_W && w.is_finite() {
                        w.min(SIDEBAR_MAX_W)
                    } else {
                        0.0
                    };
                }
            }
            "inspector_w" => {
                if let Ok(w) = v.parse::<f32>() {
                    if w.is_finite() {
                        l.inspector_w = w.clamp(INSPECTOR_MIN_W, INSPECTOR_MAX_W);
                    }
                }
            }
            "inspector_left" => l.inspector_left = v == "true",
            "inspector_open" => l.inspector_open = v != "false",
            _ => {}
        }
    }
    l
}

pub fn render(l: &Layout) -> String {
    format!(
        "sidebar_w={:.0}\ninspector_w={:.0}\ninspector_left={}\ninspector_open={}\n",
        l.sidebar_w, l.inspector_w, l.inspector_left, l.inspector_open
    )
}

pub fn load() -> Layout {
    #[cfg(target_arch = "wasm32")]
    return crate::plat::web::local_get("avides.layout")
        .map(|t| parse(&t))
        .unwrap_or_default();
    #[cfg(not(target_arch = "wasm32"))]
    crate::theme::config_sibling("layout.txt")
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|t| parse(&t))
        .unwrap_or_default()
}

pub fn save(l: &Layout) {
    #[cfg(target_arch = "wasm32")]
    crate::plat::web::local_set("avides.layout", &render(l));
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(f) = crate::theme::config_sibling("layout.txt") {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(f, render(l));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let l = Layout {
            sidebar_w: 400.0,
            inspector_w: 300.0,
            inspector_left: true,
            inspector_open: false,
        };
        assert_eq!(parse(&render(&l)), l);
    }

    #[test]
    fn rejects_bad_values() {
        let l = parse("sidebar_w=5\ninspector_w=99999\ninspector_left=maybe\nsidebar_w=nan\n");
        assert_eq!(l.sidebar_w, 0.0);
        assert_eq!(l.inspector_w, INSPECTOR_MAX_W);
        assert!(!l.inspector_left);
        assert_eq!(parse(""), Layout::default());
    }
}
