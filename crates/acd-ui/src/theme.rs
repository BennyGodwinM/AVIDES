//! Visual theme, shared palette, persistence of the dark/light choice and animation helpers.
//! Owned by the overview/theme developer.

use eframe::egui::{
    self, epaint::Mesh, vec2, Color32, Context, CornerRadius, FontId, Margin, Pos2, Rect, Stroke,
    StrokeKind, TextStyle, Ui,
};
use std::path::PathBuf;

/// Standard corner radius (px) used by cards, buttons and inputs.
pub const RADIUS: u8 = 8;
/// Standard duration (s) of value transitions.
pub const DUR: f64 = 0.22;

/// Semantic colours of the active theme.
#[derive(Clone, Copy)]
pub struct Pal {
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub card_hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub bad: Color32,
}

pub fn palette(dark: bool) -> Pal {
    let mut p = base_palette(dark);
    if access().high_contrast {
        if dark {
            p.text = Color32::WHITE;
            p.dim = Color32::from_rgb(0xc4, 0xc4, 0xc4);
            p.border = Color32::from_rgb(0x6a, 0x6a, 0x6a);
            p.accent = Color32::from_rgb(0x8c, 0xbf, 0xff);
        } else {
            p.text = Color32::BLACK;
            p.dim = Color32::from_rgb(0x30, 0x30, 0x30);
            p.border = Color32::from_rgb(0x70, 0x70, 0x70);
            p.accent = Color32::from_rgb(0x0b, 0x3d, 0xa8);
        }
    }
    p
}

fn base_palette(dark: bool) -> Pal {
    if dark {
        match access().scheme {
            Scheme::Instrument => {
                // Cockpit display: true black, thin grey structure, amber and green data.
                return Pal {
                    bg: Color32::BLACK,
                    panel: Color32::from_rgb(0x06, 0x08, 0x06),
                    card: Color32::from_rgb(0x0b, 0x0e, 0x0b),
                    card_hover: Color32::from_rgb(0x15, 0x1a, 0x15),
                    border: Color32::from_rgb(0x2a, 0x33, 0x2a),
                    text: Color32::from_rgb(0xe4, 0xee, 0xe4),
                    dim: Color32::from_rgb(0x84, 0x94, 0x84),
                    accent: Color32::from_rgb(0xff, 0xb0, 0x20),
                    good: Color32::from_rgb(0x3c, 0xe0, 0x6c),
                    warn: Color32::from_rgb(0xff, 0xb0, 0x20),
                    bad: Color32::from_rgb(0xff, 0x55, 0x4a),
                };
            }
            Scheme::Blueprint => {
                return Pal {
                    bg: Color32::from_rgb(0x08, 0x1a, 0x33),
                    panel: Color32::from_rgb(0x0b, 0x22, 0x42),
                    card: Color32::from_rgb(0x0e, 0x2a, 0x50),
                    card_hover: Color32::from_rgb(0x14, 0x36, 0x66),
                    border: Color32::from_rgb(0x2f, 0x58, 0x92),
                    text: Color32::from_rgb(0xf2, 0xf7, 0xff),
                    dim: Color32::from_rgb(0x9f, 0xb9, 0xdc),
                    accent: Color32::from_rgb(0x7f, 0xd4, 0xff),
                    good: Color32::from_rgb(0x7e, 0xe8, 0xb0),
                    warn: Color32::from_rgb(0xff, 0xd1, 0x66),
                    bad: Color32::from_rgb(0xff, 0x8a, 0x8a),
                };
            }
            _ => {}
        }
        // OLED: true #000 canvas, neutral grey raised surfaces, one restrained blue accent.
        Pal {
            bg: Color32::from_rgb(0x00, 0x00, 0x00),
            panel: Color32::from_rgb(0x0a, 0x0a, 0x0a),
            card: Color32::from_rgb(0x12, 0x12, 0x12),
            card_hover: Color32::from_rgb(0x1c, 0x1c, 0x1c),
            border: Color32::from_rgb(0x26, 0x26, 0x26),
            text: Color32::from_rgb(0xec, 0xec, 0xec),
            dim: Color32::from_rgb(0x8c, 0x8c, 0x8c),
            accent: Color32::from_rgb(0x5a, 0x9c, 0xf8),
            good: Color32::from_rgb(0x4a, 0xc2, 0x8a),
            warn: Color32::from_rgb(0xe0, 0xaa, 0x3a),
            bad: Color32::from_rgb(0xf0, 0x6a, 0x6a),
        }
    } else {
        Pal {
            bg: Color32::from_rgb(0xf3, 0xf5, 0xf8),
            panel: Color32::from_rgb(0xfa, 0xfb, 0xfc),
            card: Color32::WHITE,
            card_hover: Color32::from_rgb(0xee, 0xf3, 0xfc),
            border: Color32::from_rgb(0xd8, 0xde, 0xe7),
            text: Color32::from_rgb(0x11, 0x15, 0x1b),
            dim: Color32::from_rgb(0x56, 0x60, 0x6e),
            accent: Color32::from_rgb(0x1f, 0x5f, 0xd6),
            good: Color32::from_rgb(0x12, 0x80, 0x4f),
            warn: Color32::from_rgb(0x9a, 0x62, 0x00),
            bad: Color32::from_rgb(0xc6, 0x28, 0x28),
        }
    }
}

/// Palette for the theme currently applied to `ctx`.
pub fn pal(ctx: &Context) -> Pal {
    palette(ctx.style().visuals.dark_mode)
}

/// Colour-vision modes for plot series. Deuteranopia and protanopia share the Okabe-Ito set (designed to stay
/// distinguishable for red-green deficiencies); tritanopia gets a set that avoids blue/green and yellow/violet pairs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Cvd {
    #[default]
    Standard,
    Deuteranopia,
    Protanopia,
    Tritanopia,
}

impl Cvd {
    pub const ALL: [Cvd; 4] = [
        Cvd::Standard,
        Cvd::Deuteranopia,
        Cvd::Protanopia,
        Cvd::Tritanopia,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Cvd::Standard => "Standard",
            Cvd::Deuteranopia => "Deuteranopia-safe",
            Cvd::Protanopia => "Protanopia-safe",
            Cvd::Tritanopia => "Tritanopia-safe",
        }
    }
}

/// Spacing density.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

/// Look of text and number inputs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum InputStyle {
    /// Subtle filled box.
    Filled,
    /// Transparent with a hairline ring and rounded corners (Nuxt UI look, default).
    #[default]
    Outlined,
    /// Bottom line only.
    Underline,
}

impl InputStyle {
    pub const ALL: [InputStyle; 3] = [
        InputStyle::Filled,
        InputStyle::Outlined,
        InputStyle::Underline,
    ];
    pub fn label(self) -> &'static str {
        match self {
            InputStyle::Filled => "Filled",
            InputStyle::Outlined => "Outlined",
            InputStyle::Underline => "Underline",
        }
    }
}

/// Colour schemes. Paper is the light scheme; the others are dark.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Scheme {
    #[default]
    Graphite,
    Instrument,
    Blueprint,
    Paper,
}

impl Scheme {
    pub const ALL: [Scheme; 4] = [
        Scheme::Graphite,
        Scheme::Instrument,
        Scheme::Blueprint,
        Scheme::Paper,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Scheme::Graphite => "Graphite (OLED black and grey)",
            Scheme::Instrument => "Instrument (cockpit display)",
            Scheme::Blueprint => "Blueprint (navy and white line work)",
            Scheme::Paper => "Paper (light, technical journal)",
        }
    }
    pub fn is_dark(self) -> bool {
        self != Scheme::Paper
    }
}

/// Accessibility preferences. Read by every tab through the palette and series helpers.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Access {
    pub density: Density,
    pub input: InputStyle,
    pub scheme: Scheme,
    pub cvd: Cvd,
    /// Also separate plot series by line pattern, so colour is never the only cue.
    pub patterns: bool,
    pub high_contrast: bool,
    /// UI zoom, 0.8..=1.6.
    pub text_scale: f32,
}

impl Default for Access {
    fn default() -> Self {
        Access {
            density: Density::Comfortable,
            input: InputStyle::Outlined,
            scheme: Scheme::Graphite,
            cvd: Cvd::Standard,
            patterns: false,
            high_contrast: false,
            text_scale: 1.0,
        }
    }
}

static ACCESS: std::sync::Mutex<Access> = std::sync::Mutex::new(Access {
    density: Density::Comfortable,
    input: InputStyle::Outlined,
    scheme: Scheme::Graphite,
    cvd: Cvd::Standard,
    patterns: false,
    high_contrast: false,
    text_scale: 1.0,
});

pub fn access() -> Access {
    *ACCESS.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn set_access(a: Access) {
    *ACCESS.lock().unwrap_or_else(|e| e.into_inner()) = a;
}

const STANDARD: [Color32; 8] = [
    Color32::from_rgb(0x4e, 0x8c, 0xf5),
    Color32::from_rgb(0xf2, 0x8e, 0x2b),
    Color32::from_rgb(0x3f, 0xb2, 0x7a),
    Color32::from_rgb(0xe0, 0x55, 0x5d),
    Color32::from_rgb(0xa9, 0x78, 0xd6),
    Color32::from_rgb(0x2f, 0xb5, 0xc4),
    Color32::from_rgb(0xd9, 0xb3, 0x2f),
    Color32::from_rgb(0x9c, 0x75, 0x5f),
];
/// Okabe and Ito (2008), lightened where needed for black backgrounds.
const OKABE_ITO: [Color32; 8] = [
    Color32::from_rgb(0x56, 0xb4, 0xe9),
    Color32::from_rgb(0xe6, 0x9f, 0x00),
    Color32::from_rgb(0x00, 0x9e, 0x73),
    Color32::from_rgb(0xf0, 0xe4, 0x42),
    Color32::from_rgb(0xd5, 0x5e, 0x00),
    Color32::from_rgb(0xcc, 0x79, 0xa7),
    Color32::from_rgb(0x4a, 0x7f, 0xd8),
    Color32::from_rgb(0xbb, 0xbb, 0xbb),
];
const TRITAN: [Color32; 8] = [
    Color32::from_rgb(0xe8, 0x4a, 0x5f),
    Color32::from_rgb(0x10, 0xb0, 0xb0),
    Color32::from_rgb(0xf4, 0xa2, 0x61),
    Color32::from_rgb(0xe0, 0xe0, 0xe0),
    Color32::from_rgb(0xc2, 0x2f, 0x9b),
    Color32::from_rgb(0x7a, 0x86, 0xa0),
    Color32::from_rgb(0xff, 0xd1, 0x66),
    Color32::from_rgb(0x8a, 0x3a, 0x3a),
];

const INSTRUMENT: [Color32; 8] = [
    Color32::from_rgb(0x3c, 0xe0, 0x6c),
    Color32::from_rgb(0xff, 0xb0, 0x20),
    Color32::from_rgb(0x4d, 0xd0, 0xe8),
    Color32::from_rgb(0xff, 0x55, 0x4a),
    Color32::from_rgb(0xe8, 0xe8, 0xe8),
    Color32::from_rgb(0xc0, 0x8c, 0xff),
    Color32::from_rgb(0xd4, 0xe2, 0x3c),
    Color32::from_rgb(0x8a, 0x9a, 0x8a),
];
const BLUEPRINT: [Color32; 8] = [
    Color32::from_rgb(0xff, 0xff, 0xff),
    Color32::from_rgb(0x7f, 0xd4, 0xff),
    Color32::from_rgb(0xff, 0xd1, 0x66),
    Color32::from_rgb(0xff, 0x8a, 0x8a),
    Color32::from_rgb(0x7e, 0xe8, 0xb0),
    Color32::from_rgb(0xd0, 0xa8, 0xff),
    Color32::from_rgb(0xff, 0xa8, 0x5c),
    Color32::from_rgb(0x9f, 0xb9, 0xdc),
];

pub fn series_color(i: usize) -> Color32 {
    let a = access();
    let set = match a.cvd {
        Cvd::Standard if a.scheme == Scheme::Instrument => &INSTRUMENT,
        Cvd::Standard if a.scheme == Scheme::Blueprint => &BLUEPRINT,
        Cvd::Standard => &STANDARD,
        Cvd::Deuteranopia | Cvd::Protanopia => &OKABE_ITO,
        Cvd::Tritanopia => &TRITAN,
    };
    set[i % set.len()]
}

/// Line pattern for series `i`; solid unless pattern cues are on.
pub fn series_style(i: usize) -> egui_plot::LineStyle {
    use egui_plot::LineStyle as L;
    if !access().patterns {
        return L::Solid;
    }
    match i % 5 {
        0 => L::Solid,
        1 => L::dashed_loose(),
        2 => L::dotted_dense(),
        3 => L::dashed_dense(),
        _ => L::dotted_loose(),
    }
}

pub fn parse_access(text: &str) -> Access {
    let mut a = Access::default();
    for l in text.lines() {
        let Some((k, v)) = l.split_once('=') else {
            continue;
        };
        match (k.trim(), v.trim()) {
            ("cvd", v) => {
                a.cvd = Cvd::ALL
                    .into_iter()
                    .find(|c| format!("{c:?}") == v)
                    .unwrap_or_default()
            }
            ("scheme", v) => {
                a.scheme = Scheme::ALL
                    .into_iter()
                    .find(|c| format!("{c:?}") == v)
                    .unwrap_or_default()
            }
            ("density", v) => {
                a.density = if v == "Compact" {
                    Density::Compact
                } else {
                    Density::Comfortable
                }
            }
            ("input", v) => {
                a.input = InputStyle::ALL
                    .into_iter()
                    .find(|c| format!("{c:?}") == v)
                    .unwrap_or_default()
            }
            ("patterns", v) => a.patterns = v == "true",
            ("high_contrast", v) => a.high_contrast = v == "true",
            ("text_scale", v) => a.text_scale = v.parse::<f32>().unwrap_or(1.0).clamp(0.8, 1.6),
            _ => {}
        }
    }
    a
}

fn access_file() -> Option<PathBuf> {
    config_file().map(|f| f.with_file_name("access.txt"))
}

pub fn load_access() -> Access {
    #[cfg(target_arch = "wasm32")]
    return crate::plat::web::local_get("avides.access")
        .map(|t| parse_access(&t))
        .unwrap_or_default();
    #[cfg(not(target_arch = "wasm32"))]
    access_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|t| parse_access(&t))
        .unwrap_or_default()
}

pub fn save_access(a: &Access) {
    #[cfg(target_arch = "wasm32")]
    crate::plat::web::local_set(
        "avides.access",
        &format!(
            "density={:?}\ninput={:?}\nscheme={:?}\ncvd={:?}\npatterns={}\nhigh_contrast={}\ntext_scale={}\n",
            a.density, a.input, a.scheme, a.cvd, a.patterns, a.high_contrast, a.text_scale
        ),
    );
    if let Some(f) = access_file() {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(
            f,
            format!(
                "density={:?}\ninput={:?}\nscheme={:?}\ncvd={:?}\npatterns={}\nhigh_contrast={}\ntext_scale={}\n",
                a.density, a.input, a.scheme, a.cvd, a.patterns, a.high_contrast, a.text_scale
            ),
        );
    }
}

/// Install a sans and a mono font (TTF/OTF bytes) ahead of egui's defaults, which stay as glyph fallbacks.
pub fn install_fonts(ctx: &Context, sans: Vec<u8>, mono: Vec<u8>) {
    use egui::{FontData, FontDefinitions, FontFamily};
    let mut fd = FontDefinitions::default();
    fd.font_data.insert(
        "acd-sans".into(),
        std::sync::Arc::new(FontData::from_owned(sans)),
    );
    fd.font_data.insert(
        "acd-mono".into(),
        std::sync::Arc::new(FontData::from_owned(mono)),
    );
    fd.families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "acd-sans".into());
    fd.families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "acd-mono".into());
    ctx.set_fonts(fd);
}

/// Bundled fonts: Inter (UI text) and JetBrains Mono (numbers, code), both OFL.
pub fn install_bundled_fonts(ctx: &Context) {
    install_fonts(
        ctx,
        include_bytes!("../assets/fonts/Inter-Regular.otf").to_vec(),
        include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf").to_vec(),
    );
}

/// Dev aid: ACD_FONT_DIR=<dir> with Sans.ttf and Mono.ttf, used to compare font pairings.
pub fn install_fonts_from_env(ctx: &Context) {
    if let Some(d) = std::env::var_os("ACD_FONT_DIR") {
        let d = PathBuf::from(d);
        if let (Ok(a), Ok(b)) = (
            std::fs::read(d.join("Sans.ttf")),
            std::fs::read(d.join("Mono.ttf")),
        ) {
            install_fonts(ctx, a, b);
        }
    }
}

/// Apply fonts, spacing and colours at startup and when the light/dark choice changes.
pub fn apply(ctx: &Context, dark: bool) {
    let dark = dark && access().scheme.is_dark();
    let p = palette(dark);
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let r = CornerRadius::same(RADIUS - 2);
    v.panel_fill = p.bg;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.window_corner_radius = CornerRadius::same(RADIUS + 2);
    v.menu_corner_radius = CornerRadius::same(RADIUS - 2);
    v.extreme_bg_color = if dark {
        if access().scheme == Scheme::Blueprint {
            Color32::from_rgb(0x06, 0x14, 0x2a)
        } else {
            Color32::from_rgb(0x05, 0x05, 0x05)
        }
    } else {
        Color32::WHITE
    };
    v.faint_bg_color = if dark {
        Color32::from_rgb(0x0e, 0x0e, 0x0e)
    } else {
        Color32::from_rgb(0xf1, 0xf4, 0xf8)
    };
    v.code_bg_color = p.card_hover;
    v.hyperlink_color = p.accent;
    v.warn_fg_color = p.warn;
    v.error_fg_color = p.bad;
    v.weak_text_color = Some(p.dim);
    v.selection.bg_fill = p.accent.gamma_multiply(if dark { 0.45 } else { 0.30 });
    v.selection.stroke = Stroke::new(1.0_f32, p.accent);
    v.window_shadow = egui::Shadow {
        offset: [0, 6],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 120 } else { 40 }),
    };
    v.popup_shadow = v.window_shadow;
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.panel;
    w.noninteractive.weak_bg_fill = p.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.inactive.bg_fill = p.card_hover;
    w.inactive.weak_bg_fill = p.card;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    w.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.hovered.bg_fill = p.card_hover;
    w.hovered.weak_bg_fill = p.card_hover;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent.gamma_multiply(0.7));
    w.hovered.fg_stroke = Stroke::new(1.5_f32, p.text);
    w.active.bg_fill = p.accent.gamma_multiply(0.35);
    w.active.weak_bg_fill = p.accent.gamma_multiply(0.35);
    w.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    w.active.fg_stroke = Stroke::new(1.5_f32, p.text);
    w.open.bg_fill = p.card_hover;
    w.open.weak_bg_fill = p.card_hover;
    for x in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        x.corner_radius = r;
    }
    if access().input == InputStyle::Filled {
        // Filled inputs and buttons: subtle fill, no resting outline; hover and focus show the accent.
        v.extreme_bg_color = p.card_hover;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.inactive.weak_bg_fill = p.card_hover;
        v.widgets.inactive.bg_fill = p.card_hover;
    }
    if access().input != InputStyle::Filled {
        // Nuxt UI-like outline buttons: transparent with a ring, soft fill on hover.
        v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.dim);
    }
    v.selection.stroke = Stroke::new(2.0_f32, p.accent);
    if access().high_contrast {
        v.selection.stroke = Stroke::new(2.5_f32, p.accent);
        v.widgets.hovered.bg_stroke = Stroke::new(1.5_f32, p.text);
    }
    // Pin egui's own theme to ours. Otherwise egui keeps following the system appearance and, on
    // the first input event or a system change (the browser fires one on a menu click), switches to
    // its other theme's style and drops ours.
    ctx.set_theme(if dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    ctx.set_visuals(v);
    ctx.set_zoom_factor(access().text_scale);

    ctx.style_mut(|s| {
        let compact = access().density == Density::Compact;
        s.spacing.item_spacing = if compact {
            vec2(6.0, 4.0)
        } else {
            vec2(8.0, 6.0)
        };
        s.spacing.button_padding = if compact {
            vec2(10.0, 3.0)
        } else {
            vec2(12.0, 5.0)
        };
        s.spacing.interact_size.y = if compact { 24.0 } else { 28.0 };
        s.spacing.window_margin = Margin::same(14);
        s.spacing.slider_width = 150.0;
        s.spacing.combo_width = 120.0;
        s.spacing.indent = 14.0;
        s.interaction.tooltip_delay = 0.25;
        s.animation_time = 0.12;
        s.text_styles
            .insert(TextStyle::Heading, FontId::proportional(19.0));
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(13.5));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(13.5));
        s.text_styles
            .insert(TextStyle::Small, FontId::proportional(11.5));
        s.text_styles
            .insert(TextStyle::Monospace, FontId::monospace(12.5));
        crate::touch::style(s);
    });
}

// ---------------------------------------------------------------------------------------------
// Persistence of the dark/light choice.
// ---------------------------------------------------------------------------------------------

/// Per-user config directory `<base>/acd`, where base is APPDATA (Windows), ~/Library/Application Support (macOS), XDG_CONFIG_HOME or ~/.config.
pub fn config_dir_from(
    appdata: Option<&str>,
    xdg: Option<&str>,
    home: Option<&str>,
) -> Option<PathBuf> {
    fn nonempty(s: Option<&str>) -> Option<&str> {
        s.filter(|v| !v.is_empty())
    }
    let base = if cfg!(windows) {
        nonempty(appdata).map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        nonempty(home).map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        nonempty(xdg)
            .map(PathBuf::from)
            .or_else(|| nonempty(home).map(|h| PathBuf::from(h).join(".config")))
    }?;
    Some(base.join("acd"))
}

/// A file next to the theme preference, for small persisted settings (layout, ...).
#[cfg(not(target_arch = "wasm32"))]
pub fn config_sibling(name: &str) -> Option<PathBuf> {
    config_file().map(|f| f.with_file_name(name))
}

fn config_file() -> Option<PathBuf> {
    let (a, x, h) = (
        std::env::var("APPDATA").ok(),
        std::env::var("XDG_CONFIG_HOME").ok(),
        std::env::var("HOME").ok(),
    );
    config_dir_from(a.as_deref(), x.as_deref(), h.as_deref()).map(|d| d.join("theme.txt"))
}

pub fn parse_pref(text: &str) -> Option<bool> {
    match text.trim() {
        "dark" => Some(true),
        "light" => Some(false),
        _ => None,
    }
}

/// Initial theme: the ACD_THEME override, else the saved choice, else the system appearance, else dark.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn resolve_dark(env: Option<&str>, pref: Option<bool>, system: Option<bool>) -> bool {
    match env {
        Some("light") => false,
        Some("dark") => true,
        _ => pref.or(system).unwrap_or(true),
    }
}

/// Saved preference (true = dark), if any.
pub fn load_pref() -> Option<bool> {
    #[cfg(target_arch = "wasm32")]
    return crate::plat::web::local_get("avides.theme").and_then(|t| parse_pref(&t));
    #[cfg(not(target_arch = "wasm32"))]
    parse_pref(&std::fs::read_to_string(config_file()?).ok()?)
}

pub fn save_pref(dark: bool) {
    #[cfg(target_arch = "wasm32")]
    crate::plat::web::local_set("avides.theme", if dark { "dark" } else { "light" });
    if let Some(f) = config_file() {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(f, if dark { "dark" } else { "light" });
    }
}

// ---------------------------------------------------------------------------------------------
// Animation helpers.
// ---------------------------------------------------------------------------------------------

pub fn ease_out_cubic(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// A value that glides to its target. Pure (time is passed in) so it is unit-testable.
#[derive(Clone, Copy, Default, Debug)]
pub struct Tween {
    from: f64,
    to: f64,
    start: f64,
    init: bool,
}

impl Tween {
    pub fn value(&self, now: f64, dur: f64) -> f64 {
        if !self.init {
            return self.to;
        }
        let t = if dur <= 0.0 {
            1.0
        } else {
            (now - self.start) / dur
        };
        self.from + (self.to - self.from) * ease_out_cubic(t)
    }

    pub fn running(&self, now: f64, dur: f64) -> bool {
        self.init && now - self.start < dur && self.from != self.to
    }

    /// Move toward `target`; the first call snaps. Returns true when the target changed.
    pub fn set(&mut self, now: f64, dur: f64, target: f64) -> bool {
        if !self.init {
            *self = Tween {
                from: target,
                to: target,
                start: now,
                init: true,
            };
            return false;
        }
        if target == self.to {
            return false;
        }
        self.from = self.value(now, dur);
        self.to = target;
        self.start = now;
        true
    }
}

/// Animate `tw` toward `target` and schedule repaints only while it moves.
pub fn animate(ctx: &Context, tw: &mut Tween, target: f64) -> f64 {
    let now = ctx.input(|i| i.time);
    tw.set(now, DUR, target);
    if tw.running(now, DUR) {
        ctx.request_repaint();
    }
    tw.value(now, DUR)
}

/// Cheap keyed animation for values that do not need to keep state themselves.
pub fn animate_f32(ctx: &Context, id: impl std::hash::Hash, target: f32) -> f32 {
    ctx.animate_value_with_time(egui::Id::new(id), target, DUR as f32)
}

// ---------------------------------------------------------------------------------------------
// Number formatting shared by cards.
// ---------------------------------------------------------------------------------------------

/// Group digits of an integer string with commas.
pub fn group_thousands(s: &str) -> String {
    let (sign, digits) = s.strip_prefix('-').map_or(("", s), |d| ("-", d));
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("{sign}{out}")
}

/// Compact number: 3 significant figures-ish, thousands separators for large values.
pub fn fmt_num(v: f64) -> String {
    if !v.is_finite() {
        return "–".into();
    }
    let p = crate::prefs::get();
    let a = v.abs();
    let s = match p.decimals {
        crate::prefs::Decimals::Fixed(n) if a < 1000.0 => format!("{v:.*}", n as usize),
        crate::prefs::Decimals::Fixed(_) => format!("{v:.0}"),
        crate::prefs::Decimals::Auto if a >= 1000.0 => format!("{v:.0}"),
        crate::prefs::Decimals::Auto if a >= 10.0 => format!("{v:.1}"),
        crate::prefs::Decimals::Auto if a >= 1.0 => format!("{v:.2}"),
        crate::prefs::Decimals::Auto => format!("{v:.3}"),
    };
    if p.thousands && a >= 1000.0 {
        group_thousands(&s)
    } else {
        s
    }
}

// ---------------------------------------------------------------------------------------------
// Small widgets.
// ---------------------------------------------------------------------------------------------

/// Card frame: used by every panel on the dashboard.
pub fn card_frame(ctx: &Context) -> egui::Frame {
    let p = pal(ctx);
    egui::Frame::NONE
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::same(14))
}

/// Run `add` with softer line and text colours so egui_plot grids and axes stay quiet (they derive from the text colour).
pub fn plot_scope<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal(ui.ctx());
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        v.widgets.noninteractive.fg_stroke.color = p.dim.gamma_multiply(0.7);
        v.widgets.noninteractive.bg_stroke.color = p.border;
        add(ui)
    })
    .inner
}

/// Short "how to read this" line with a `?` tip; used on the plots.
pub fn caption(ui: &mut Ui, text: &str, topic: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(text).small().weak());
        crate::help::tip(ui, topic);
    });
}

/// Component layer: a titled card spanning the available width. Use for every grouped block of content.
pub fn card<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_frame(ui.ctx())
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !title.is_empty() {
                card_title(ui, title);
                ui.add_space(6.0);
            }
            add(ui)
        })
        .inner
}

/// Component layer: the single primary action of a view (accent fill, dark label).
#[allow(dead_code)]
pub fn primary_button(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    let p = pal(ui.ctx());
    let fg = if ui.visuals().dark_mode {
        Color32::BLACK
    } else {
        Color32::WHITE
    };
    ui.add_enabled(
        enabled,
        egui::Button::new(egui::RichText::new(text).color(fg).strong())
            .fill(p.accent)
            .min_size(vec2(120.0, 28.0)),
    )
}

/// Component layer: legend chips (dot + name) laid out in a wrapping row, for plots whose in-plot legend would cover data.
pub fn legend_row(ui: &mut Ui, items: &[(String, Color32)]) {
    let p = pal(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (name, c) in items {
            // One widget per chip (dot + label drawn by hand) so the row wraps between chips. A nested
            // `ui.horizontal` here never wraps and made the whole tab wider than the window.
            let font = egui::TextStyle::Small.resolve(ui.style());
            let galley = ui.painter().layout_no_wrap(name.clone(), font, p.dim);
            let (r, _) = ui.allocate_exact_size(
                vec2(9.0 + 5.0 + galley.size().x + 14.0, galley.size().y.max(9.0)),
                egui::Sense::hover(),
            );
            ui.painter()
                .circle_filled(egui::pos2(r.left() + 4.5, r.center().y), 4.0, *c);
            ui.painter().galley(
                egui::pos2(r.left() + 14.0, r.center().y - galley.size().y / 2.0),
                galley,
                p.dim,
            );
        }
    });
}

/// Text on a plot with a translucent backing pill, so it stays readable over curves and surfaces.
pub fn pill_text(
    painter: &egui::Painter,
    pos: Pos2,
    anchor: egui::Align2,
    text: String,
    font: FontId,
    color: Color32,
    bg: Color32,
) -> Rect {
    let galley = painter.layout_no_wrap(text, font, color);
    let rect = anchor
        .anchor_size(pos, galley.size())
        .expand2(vec2(5.0, 2.0));
    painter.rect_filled(rect, CornerRadius::same(4), bg.gamma_multiply(0.85));
    painter.galley(rect.min + vec2(5.0, 2.0), galley, color);
    rect
}

/// Section label inside cards.
pub fn card_title(ui: &mut Ui, text: &str) {
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .small()
            .strong()
            .weak(),
    );
}

/// Animated loading placeholder (a soft highlight sweeping across a rounded block).
pub fn shimmer(ui: &mut Ui, rect: Rect) {
    let p = pal(ui.ctx());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(6), p.card_hover);
    let t = ui.input(|i| i.time);
    let phase = ((t * 0.9) % 1.6) as f32 - 0.3;
    let w = rect.width() * 0.35;
    let x0 = rect.left() + phase * rect.width();
    let hi = Color32::from_white_alpha(if p.card.r() < 128 { 14 } else { 110 });
    let mut mesh = Mesh::default();
    let (top, bot) = (rect.top(), rect.bottom());
    mesh.colored_vertex(Pos2::new(x0, top), Color32::TRANSPARENT);
    mesh.colored_vertex(Pos2::new(x0 + w * 0.5, top), hi);
    mesh.colored_vertex(Pos2::new(x0 + w, top), Color32::TRANSPARENT);
    mesh.colored_vertex(Pos2::new(x0, bot), Color32::TRANSPARENT);
    mesh.colored_vertex(Pos2::new(x0 + w * 0.5, bot), hi);
    mesh.colored_vertex(Pos2::new(x0 + w, bot), Color32::TRANSPARENT);
    mesh.add_triangle(0, 1, 4);
    mesh.add_triangle(0, 4, 3);
    mesh.add_triangle(1, 2, 5);
    mesh.add_triangle(1, 5, 4);
    painter.add(mesh);
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(33));
}

/// Allocate a shimmering block of the given size.
pub fn skeleton(ui: &mut Ui, size: egui::Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    shimmer(ui, rect);
}

/// Small filled triangle (delta arrows, drawn to avoid depending on font glyphs).
pub fn triangle(ui: &Ui, center: Pos2, up: bool, size: f32, color: Color32) {
    let h = size * 0.5;
    let s = if up { -1.0 } else { 1.0 };
    let pts = vec![
        Pos2::new(center.x - h, center.y - s * h * 0.6),
        Pos2::new(center.x + h, center.y - s * h * 0.6),
        Pos2::new(center.x, center.y + s * h * 0.8),
    ];
    ui.painter()
        .add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Flat icon button with a hover background; `paint` draws the glyph inside the rect.
pub fn icon_button(
    ui: &mut Ui,
    id: &str,
    tip: &str,
    paint: impl FnOnce(&egui::Painter, Rect, Color32, Color32),
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(
        vec2(crate::touch::target_h(28.0), crate::touch::target_h(28.0)),
        egui::Sense::click(),
    );
    let resp = resp.on_hover_text(tip);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    let p = pal(ui.ctx());
    let a = ui
        .ctx()
        .animate_bool_with_time(egui::Id::new(("icon", id)), resp.hovered(), 0.12);
    ui.painter().rect(
        rect,
        CornerRadius::same(6),
        p.card_hover.gamma_multiply(a),
        Stroke::new(1.0_f32, p.border.gamma_multiply(a)),
        StrokeKind::Inside,
    );
    let col = if resp.hovered() { p.text } else { p.dim };
    paint(
        ui.painter(),
        rect.shrink(7.0),
        col,
        p.panel.lerp_to_gamma(p.card_hover, a),
    );
    resp
}

pub fn paint_menu(pt: &egui::Painter, r: Rect, col: Color32) {
    for k in 0..3 {
        let y = r.top() + r.height() * (0.15 + 0.35 * k as f32);
        pt.line_segment(
            [Pos2::new(r.left(), y), Pos2::new(r.right(), y)],
            Stroke::new(1.6_f32, col),
        );
    }
}

pub fn paint_theme(pt: &egui::Painter, r: Rect, col: Color32, bg: Color32, dark: bool) {
    let c = r.center();
    let rad = r.width() * 0.5;
    if dark {
        // Moon: a disc with a bite cut out in the button's background colour.
        pt.circle_filled(c, rad, col);
        pt.circle_filled(c + vec2(rad * 0.55, -rad * 0.45), rad * 0.8, bg);
    } else {
        pt.circle_filled(c, rad * 0.48, col);
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            let d = vec2(a.cos(), a.sin());
            pt.line_segment(
                [c + d * rad * 0.75, c + d * rad * 1.05],
                Stroke::new(1.5_f32, col),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_bounds_and_monotone() {
        assert_eq!(ease_out_cubic(-1.0), 0.0);
        assert_eq!(ease_out_cubic(2.0), 1.0);
        let mut last = 0.0;
        for i in 1..=20 {
            let v = ease_out_cubic(i as f64 / 20.0);
            assert!(v > last);
            last = v;
        }
        // Ease-out: fast start, more than linear progress at the midpoint.
        assert!(ease_out_cubic(0.5) > 0.5);
    }

    #[test]
    fn tween_snaps_then_glides() {
        let mut t = Tween::default();
        assert!(!t.set(0.0, 0.2, 10.0));
        assert_eq!(t.value(0.0, 0.2), 10.0);
        assert!(t.set(1.0, 0.2, 20.0));
        assert_eq!(t.value(1.0, 0.2), 10.0);
        let mid = t.value(1.1, 0.2);
        assert!(mid > 10.0 && mid < 20.0);
        assert!(t.running(1.1, 0.2));
        assert_eq!(t.value(1.3, 0.2), 20.0);
        assert!(!t.running(1.3, 0.2));
        // Retarget mid-flight starts from the current value, without a jump.
        assert!(t.set(1.5, 0.2, 5.0));
        assert_eq!(t.value(1.5, 0.2), 20.0);
    }

    #[test]
    fn number_formatting() {
        assert_eq!(group_thousands("1234567"), "1,234,567");
        assert_eq!(group_thousands("-12345"), "-12,345");
        assert_eq!(group_thousands("123"), "123");
        assert_eq!(fmt_num(21456.4), "21,456");
        assert_eq!(fmt_num(38.44), "38.4");
        assert_eq!(fmt_num(0.8512), "0.851");
        assert_eq!(fmt_num(f64::NAN), "–");
    }

    #[test]
    fn config_dir_selection() {
        let d = config_dir_from(
            Some("C:\\Users\\x\\AppData\\Roaming"),
            Some("/xdg"),
            Some("/home/x"),
        )
        .unwrap();
        if cfg!(windows) {
            assert!(d.ends_with("acd") && d.starts_with("C:\\Users"));
        } else if cfg!(target_os = "macos") {
            assert_eq!(d, PathBuf::from("/home/x/Library/Application Support/acd"));
        } else {
            assert_eq!(d, PathBuf::from("/xdg/acd"));
            assert_eq!(
                config_dir_from(None, None, Some("/home/x")).unwrap(),
                PathBuf::from("/home/x/.config/acd")
            );
            assert_eq!(
                config_dir_from(None, Some(""), Some("/home/x")).unwrap(),
                PathBuf::from("/home/x/.config/acd")
            );
        }
        assert!(config_dir_from(None, None, None).is_none());
    }

    #[test]
    fn pref_parsing() {
        assert_eq!(parse_pref("dark\n"), Some(true));
        assert_eq!(parse_pref("light"), Some(false));
        assert_eq!(parse_pref("blue"), None);
    }

    #[test]
    fn series_colors_wrap() {
        assert_eq!(series_color(0), series_color(8));
        assert_ne!(series_color(0), series_color(1));
    }
}

#[cfg(test)]
mod resolve_tests {
    use super::resolve_dark;

    #[test]
    fn env_then_saved_then_system_then_dark() {
        assert!(!resolve_dark(Some("light"), Some(true), Some(true)));
        assert!(resolve_dark(Some("dark"), Some(false), Some(false)));
        assert!(!resolve_dark(None, Some(false), Some(true)));
        assert!(!resolve_dark(None, None, Some(false)));
        assert!(resolve_dark(None, None, Some(true)));
        assert!(resolve_dark(None, None, None));
    }
}

/// Major and minor tick values for a range: a "nice" major step (1, 2 or 5 times a power of ten)
/// that is at least `min_major` apart, and minor lines at a fifth of it.
/// Returns `(major, minor)` values within `[lo, hi]`; minor values exclude the major ones.
pub fn nice_ticks(lo: f64, hi: f64, min_major: f64) -> (Vec<f64>, Vec<f64>) {
    if hi.partial_cmp(&lo) != Some(std::cmp::Ordering::Greater)
        || !min_major.is_finite()
        || min_major <= 0.0
    {
        return (Vec::new(), Vec::new());
    }
    let step = nice_step(min_major);
    let minor_step = step / 5.0;
    let (mut major, mut minor) = (Vec::new(), Vec::new());
    let mut k = (lo / minor_step).ceil() as i64;
    let k_end = (hi / minor_step).floor() as i64;
    if k_end - k > 2000 {
        return (Vec::new(), Vec::new());
    }
    while k <= k_end {
        let v = k as f64 * minor_step;
        if k.rem_euclid(5) == 0 {
            major.push(v);
        } else {
            minor.push(v);
        }
        k += 1;
    }
    (major, minor)
}

/// Smallest 1/2/5 x 10^n that is at least `x`.
fn nice_step(x: f64) -> f64 {
    let p = 10f64.powf(x.log10().floor());
    for m in [1.0, 2.0, 5.0, 10.0] {
        if p * m >= x * 0.999_999 {
            return p * m;
        }
    }
    p * 10.0
}

/// A plot with major and minor grid lines on both axes. Majors are at least ~80 pt apart and drawn
/// at full strength; minors are a fifth of that and fade in as the plot is zoomed.
pub fn gplot(id: impl std::hash::Hash) -> egui_plot::Plot<'static> {
    fn spacer(input: egui_plot::GridInput) -> Vec<egui_plot::GridMark> {
        // `base_step_size` is the value span of the fade range's minimum (8 pt).
        if input.base_step_size.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
            return Vec::new();
        }
        let major = nice_step(input.base_step_size * 10.0);
        let (lo, hi) = input.bounds;
        let mut out = Vec::new();
        let minor_step = major / 5.0;
        let mut k = (lo / minor_step).ceil() as i64;
        let k_end = (hi / minor_step).floor() as i64;
        if k_end - k > 4000 {
            return out;
        }
        while k <= k_end {
            let is_major = k.rem_euclid(5) == 0;
            out.push(egui_plot::GridMark {
                value: k as f64 * minor_step,
                step_size: if is_major { major } else { minor_step },
            });
            k += 1;
        }
        out
    }
    egui_plot::Plot::new(id)
        .grid_spacing(8.0..=80.0)
        .x_grid_spacer(spacer)
        .y_grid_spacer(spacer)
        .x_axis_formatter(|m, _| tick_text(m.value))
        .y_axis_formatter(|m, _| tick_text(m.value))
}

/// Axis tick text without float noise or trailing zeros (the stock formatter derives decimals from the
/// step size and prints 0.5 as "0" when the step is 0.5).
fn tick_text(v: f64) -> String {
    if v.abs() < 1e-12 {
        return "0".into();
    }
    if v.abs() >= 1e6 || v.abs() < 1e-4 {
        return format!("{v:.3e}");
    }
    let t = format!("{v:.6}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Cut a closed outline that is single-valued at its top and bottom in x (a band or a flight
/// envelope) into vertical trapezoids. `egui` fills polygons as if they were convex, which paints
/// outside a concave outline.
pub fn trapezoids(outline: &[[f64; 2]]) -> Vec<Vec<[f64; 2]>> {
    let mut xs: Vec<f64> = outline.iter().map(|p| p[0]).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    let edges = || outline.iter().zip(outline.iter().cycle().skip(1));
    xs.windows(2)
        .filter_map(|w| {
            let (a, b) = (w[0], w[1]);
            let (mut top, mut bot): (Option<[f64; 2]>, Option<[f64; 2]>) = (None, None);
            let height = |e: [f64; 2]| e[0] + e[1];
            for (p, q) in edges() {
                if p[0].min(q[0]) > a || p[0].max(q[0]) < b {
                    continue;
                }
                let at = |x: f64| p[1] + (q[1] - p[1]) * (x - p[0]) / (q[0] - p[0]);
                let e = [at(a), at(b)];
                if top.is_none_or(|t| height(e) > height(t)) {
                    top = Some(e);
                }
                if bot.is_none_or(|t| height(e) < height(t)) {
                    bot = Some(e);
                }
            }
            let (t, l) = (top?, bot?);
            Some(vec![[a, t[0]], [b, t[1]], [b, l[1]], [a, l[0]]])
        })
        .collect()
}

/// Fill and outline a concave band or envelope; see [`trapezoids`].
pub fn concave_polygon(
    pu: &mut egui_plot::PlotUi,
    name: impl Into<String>,
    outline: Vec<[f64; 2]>,
    fill: Color32,
    stroke: egui::Stroke,
) {
    let name = name.into();
    for t in trapezoids(&outline) {
        pu.polygon(
            egui_plot::Polygon::new(name.clone(), egui_plot::PlotPoints::from(t))
                .fill_color(fill)
                .stroke(egui::Stroke::NONE),
        );
    }
    if stroke.width > 0.0 {
        let mut closed = outline;
        closed.extend(closed.first().copied());
        pu.line(
            egui_plot::Line::new(name, egui_plot::PlotPoints::from(closed))
                .color(stroke.color)
                .width(stroke.width),
        );
    }
}

#[cfg(test)]
mod trapezoid_tests {
    use super::trapezoids;

    #[test]
    fn a_concave_outline_is_not_filled_outside_itself() {
        // A V-n like shape: the upper side follows n = (v / 10)^2 up to a flat top.
        let outline = [
            [0.0, 0.0],
            [5.0, 0.25],
            [10.0, 1.0],
            [20.0, 1.0],
            [20.0, 0.0],
        ];
        let t = trapezoids(&outline);
        assert_eq!(t.len(), 3);
        // Area under the two sloped pieces and the flat one, not the chord from the origin.
        let area: f64 = t
            .iter()
            .map(|q| (q[1][0] - q[0][0]) * 0.5 * (q[0][1] - q[3][1] + q[1][1] - q[2][1]))
            .sum();
        assert!((area - (0.625 + 3.125 + 10.0)).abs() < 1e-9, "{area}");
    }
}
