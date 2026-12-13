//! Touch-first adaptation for iPad (and any touchscreen). Everything here is a runtime switch:
//! desktop behaviour is unchanged unless touch mode is on.
//!
//! Touch mode is on when any of these hold:
//! * the target is iOS (`cfg(target_os = "ios")`),
//! * `ACD_UI_TOUCH=1` is set (lets the touch layout be screenshotted on Linux under xvfb),
//! * a real touch event has been seen (latched, so a touchscreen laptop switches on first touch).
//!
//! Separately, [`compact`] is true when the window is narrower than [`COMPACT_W`] (iPad split
//! view / Slide Over); the layout then uses a drawer instead of a fixed sidebar. The desktop
//! minimum window width is 900 px, so desktop windows never become compact.
use eframe::egui::{self, vec2, Context, Event, Vec2};
use std::sync::atomic::{AtomicBool, Ordering};

/// Apple's minimum comfortable hit target, in points.
pub const MIN_TARGET: f32 = 44.0;
/// Below this width the sidebar becomes a drawer.
pub const COMPACT_W: f32 = 900.0;

static FORCED: AtomicBool = AtomicBool::new(false);
static SEEN_TOUCH: AtomicBool = AtomicBool::new(false);
static PENCIL_OR_MOUSE: AtomicBool = AtomicBool::new(false);

/// Read the platform and environment once at startup.
pub fn init() {
    let env = std::env::var("ACD_UI_TOUCH").is_ok_and(|v| !v.is_empty() && v != "0");
    FORCED.store(cfg!(target_os = "ios") || env, Ordering::Relaxed);
}

pub fn forced() -> bool {
    FORCED.load(Ordering::Relaxed)
}

pub fn is_touch() -> bool {
    FORCED.load(Ordering::Relaxed) || SEEN_TOUCH.load(Ordering::Relaxed)
}

/// Call once per frame. Latches touch mode on the first touch event and tracks whether the
/// last pointer was precise (mouse, trackpad or Apple Pencil hover) or a finger.
/// Returns true when touch mode just switched on, so the caller can re-apply the style.
pub fn note_input(ctx: &Context) -> bool {
    let was = is_touch();
    ctx.input(|i| {
        for e in &i.events {
            match e {
                Event::Touch { .. } => {
                    SEEN_TOUCH.store(true, Ordering::Relaxed);
                    PENCIL_OR_MOUSE.store(false, Ordering::Relaxed);
                }
                Event::PointerMoved(_) if !i.any_touches() => {
                    PENCIL_OR_MOUSE.store(true, Ordering::Relaxed);
                }
                _ => {}
            }
        }
    });
    is_touch() && !was
}

/// Window narrower than a regular iPad layout (split view, Slide Over).
pub fn compact(ctx: &Context) -> bool {
    ctx.content_rect().width() < COMPACT_W
}

/// Picking radius in points: generous for a finger, tight for the Pencil or a mouse.
#[allow(dead_code)] // used by the plot picking added on top of this change
pub fn pick_radius() -> f32 {
    if is_touch() && !PENCIL_OR_MOUSE.load(Ordering::Relaxed) {
        24.0
    } else if is_touch() {
        10.0
    } else {
        8.0
    }
}

/// Plot navigation for touch: pinch zoom is egui_plot's own (egui feeds multi-touch into
/// `zoom_delta`). Double-tap resets the view. Boxed zoom is a right-button gesture and is
/// switched off. While two fingers are down the single-finger drag is suspended so the
/// two-finger pan below is not applied twice. `inline` plots sit inside scrolling pages, so a
/// one-finger drag must scroll the page instead of panning the plot.
pub fn plot_nav<'a>(plot: egui_plot::Plot<'a>, ctx: &Context, inline: bool) -> egui_plot::Plot<'a> {
    if !is_touch() {
        return plot;
    }
    let two = ctx.input(|i| i.multi_touch().is_some());
    plot.allow_boxed_zoom(false).allow_drag(!inline && !two)
}

/// Two-finger pan for plots (call inside the plot closure).
pub fn plot_pan(pu: &mut egui_plot::PlotUi<'_>) {
    if !is_touch() {
        return;
    }
    if let Some(mt) = pu.ctx().input(|i| i.multi_touch()) {
        pu.translate_bounds(-mt.translation_delta);
    }
}

/// Scale a desktop height up to at least the touch target when in touch mode.
pub fn target_h(desktop: f32) -> f32 {
    if is_touch() {
        desktop.max(MIN_TARGET)
    } else {
        desktop
    }
}

/// Larger bars, spacing and rails. Called from `theme::apply` after the desktop style is set.
pub fn style(s: &mut egui::Style) {
    if !is_touch() {
        return;
    }
    let sp = &mut s.spacing;
    sp.interact_size = Vec2::splat(MIN_TARGET);
    sp.item_spacing = vec2(10.0, 10.0);
    sp.button_padding = vec2(14.0, 10.0);
    sp.icon_width = 24.0;
    sp.icon_width_inner = 12.0;
    sp.icon_spacing = 10.0;
    sp.slider_width = 200.0;
    sp.slider_rail_height = 10.0;
    sp.combo_height = 400.0;
    sp.indent = 20.0;
    sp.scroll = egui::style::ScrollStyle {
        bar_width: 14.0,
        handle_min_length: 44.0,
        floating: false,
        ..egui::style::ScrollStyle::solid()
    };
    s.interaction.interact_radius = 8.0;
    s.interaction.resize_grab_radius_side = 12.0;
    s.interaction.tooltip_delay = 0.0;
    s.interaction.show_tooltips_only_when_still = false;
    use egui::TextStyle::*;
    for (ts, size) in [
        (Body, 16.0),
        (Button, 16.0),
        (Small, 13.5),
        (Heading, 22.0),
        (Monospace, 15.0),
    ] {
        if let Some(f) = s.text_styles.get_mut(&ts) {
            f.size = size;
        }
    }
}

/// Shown in place of features that need another program (OpenMDAO, SU2, XFOIL, file manager).
pub fn companion_note(ui: &mut egui::Ui) {
    if !forced() {
        return;
    }
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(egui::RichText::new("Runs on a Mac/PC companion").strong());
        ui.label(
            "The OpenMDAO optimizer, the external analysis tools (SU2, XFOIL, OpenVSP and others) and automatic updates start other programs, which an iPad does not allow. Run them in the desktop app on a Mac or PC; the project file is the same, so copy it across with the Files app.",
        );
    });
}
