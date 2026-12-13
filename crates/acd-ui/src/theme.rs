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
    if dark {
        Pal {
            bg: Color32::from_rgb(0x0c, 0x0e, 0x12),
            panel: Color32::from_rgb(0x11, 0x14, 0x19),
            card: Color32::from_rgb(0x17, 0x1b, 0x22),
            card_hover: Color32::from_rgb(0x1e, 0x23, 0x2c),
            border: Color32::from_rgb(0x2a, 0x30, 0x3a),
            text: Color32::from_rgb(0xe6, 0xe9, 0xee),
            dim: Color32::from_rgb(0x95, 0x9d, 0xab),
            accent: Color32::from_rgb(0x4c, 0x8d, 0xff),
            good: Color32::from_rgb(0x3e, 0xcf, 0x8e),
            warn: Color32::from_rgb(0xf0, 0xb4, 0x29),
            bad: Color32::from_rgb(0xff, 0x6b, 0x6b),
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

/// Categorical plot colours shared by every tab (readable on both backgrounds).
const SERIES: [Color32; 8] = [
    Color32::from_rgb(0x4e, 0x8c, 0xf5),
    Color32::from_rgb(0xf2, 0x8e, 0x2b),
    Color32::from_rgb(0x3f, 0xb2, 0x7a),
    Color32::from_rgb(0xe0, 0x55, 0x5d),
    Color32::from_rgb(0xa9, 0x78, 0xd6),
    Color32::from_rgb(0x2f, 0xb5, 0xc4),
    Color32::from_rgb(0xd9, 0xb3, 0x2f),
    Color32::from_rgb(0x9c, 0x75, 0x5f),
];

pub fn series_color(i: usize) -> Color32 {
    SERIES[i % SERIES.len()]
}

/// Apply fonts, spacing and colours at startup and when the light/dark choice changes.
pub fn apply(ctx: &Context, dark: bool) {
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
        Color32::from_rgb(0x0a, 0x0c, 0x10)
    } else {
        Color32::WHITE
    };
    v.faint_bg_color = if dark {
        Color32::from_rgb(0x14, 0x18, 0x1e)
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
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(10.0, 4.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.window_margin = Margin::same(12);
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
    let a = v.abs();
    if a >= 1000.0 {
        group_thousands(&format!("{v:.0}"))
    } else if a >= 10.0 {
        format!("{v:.1}")
    } else if a >= 1.0 {
        format!("{v:.2}")
    } else {
        format!("{v:.3}")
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
        .inner_margin(Margin::same(12))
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
