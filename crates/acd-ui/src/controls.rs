//! Control component layer: input fields in three selectable styles, buttons, switch, segmented control, badges.
//! Every tab should build forms from these so the chosen style applies everywhere.

use crate::theme::{self, InputStyle};
use eframe::egui::{self, vec2, Color32, CornerRadius, Margin, Response, RichText, Stroke, Ui};

#[derive(Clone, Copy, PartialEq)]
pub enum FieldState {
    Normal,
    Error,
}

/// Wrap a frameless editor (`TextEdit::frame(false)`, `DragValue`, ...) in the active input style.
pub fn field(ui: &mut Ui, state: FieldState, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    let p = theme::pal(ui.ctx());
    let style = theme::access().input;
    let enabled = ui.is_enabled();
    let (fill, radius, margin) = match style {
        InputStyle::Filled => (p.card_hover, 6, Margin::symmetric(8, 4)),
        InputStyle::Outlined => (Color32::TRANSPARENT, 6, Margin::symmetric(8, 4)),
        InputStyle::Underline => (Color32::TRANSPARENT, 0, Margin::symmetric(2, 3)),
    };
    let frame = egui::Frame::NONE
        .fill(fill)
        .corner_radius(CornerRadius::same(radius))
        .inner_margin(margin);
    let mut prep = frame.begin(ui);
    let h = ui.spacing().interact_size.y;
    prep.content_ui.set_max_height(h);
    {
        let w = &mut prep.content_ui.visuals_mut().widgets;
        for x in [&mut w.inactive, &mut w.hovered, &mut w.active] {
            x.bg_fill = Color32::TRANSPARENT;
            x.weak_bg_fill = Color32::TRANSPARENT;
            x.bg_stroke = Stroke::NONE;
        }
    }
    let r = add(&mut prep.content_ui);
    let focused = r.has_focus();
    let hovered = r.hovered() && enabled;
    let line = match (state, focused, hovered) {
        (FieldState::Error, _, _) => p.bad,
        (_, true, _) => p.accent,
        (_, _, true) => p.dim,
        _ => p.border,
    };
    let w = if focused { 2.0_f32 } else { 1.0_f32 };
    if style != InputStyle::Underline {
        prep.frame.stroke = Stroke::new(w, line);
    }
    let rect = prep
        .content_ui
        .min_rect()
        .expand2(vec2(margin.left as f32, margin.top as f32));
    prep.end(ui);
    if style == InputStyle::Underline {
        let y = rect.bottom() + 1.0;
        ui.painter().line_segment(
            [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
            Stroke::new(if focused { 2.0_f32 } else { w }, line),
        );
    }
    if !enabled {
        ui.painter()
            .rect_filled(rect, 4.0, p.bg.gamma_multiply(0.35));
    }
    r
}

/// Wrap any existing editor in the active input style (used by every text and number box).
pub fn underlined(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    field(ui, FieldState::Normal, add)
}

/// Single-line text field.
pub fn text_field(ui: &mut Ui, text: &mut String, width: f32, state: FieldState) -> Response {
    field(ui, state, |ui| {
        ui.add(
            egui::TextEdit::singleline(text)
                .frame(false)
                .desired_width(width),
        )
    })
}

/// Number field with a unit suffix and inline validation against `min..=max`.
pub fn num_field(
    ui: &mut Ui,
    value: &mut f64,
    unit: &str,
    range: std::ops::RangeInclusive<f64>,
) -> Response {
    let p = theme::pal(ui.ctx());
    let state = if range.contains(value) {
        FieldState::Normal
    } else {
        FieldState::Error
    };
    let r = field(ui, state, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let r = ui.add(
                egui::DragValue::new(value)
                    .speed(0.01)
                    .custom_formatter(|v, _| theme::fmt_num(v)),
            );
            if !unit.is_empty() {
                ui.label(RichText::new(unit).small().color(p.dim));
            }
            r
        })
        .inner
    });
    if state == FieldState::Error {
        ui.label(
            RichText::new(format!(
                "must be {} to {}",
                theme::fmt_num(*range.start()),
                theme::fmt_num(*range.end())
            ))
            .small()
            .color(p.bad),
        );
    }
    r
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

pub fn button(ui: &mut Ui, text: &str, kind: Kind) -> Response {
    let p = theme::pal(ui.ctx());
    let dark = ui.visuals().dark_mode;
    let on_fill = if dark { Color32::BLACK } else { Color32::WHITE };
    let b = match kind {
        Kind::Primary => {
            egui::Button::new(RichText::new(text).color(on_fill).strong()).fill(p.accent)
        }
        Kind::Secondary => egui::Button::new(text)
            .fill(p.card_hover)
            .stroke(Stroke::new(1.0_f32, p.border)),
        Kind::Ghost => egui::Button::new(RichText::new(text).color(p.dim))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE),
        Kind::Danger => egui::Button::new(RichText::new(text).color(p.bad))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0_f32, p.bad.gamma_multiply(0.6))),
    };
    ui.add(
        b.min_size(vec2(0.0, 26.0))
            .corner_radius(CornerRadius::same(6)),
    )
}

/// On/off switch.
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let p = theme::pal(ui.ctx());
    let (rect, mut r) = ui.allocate_exact_size(vec2(34.0, 18.0), egui::Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    let checked = *on;
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, checked, "switch")
    });
    let t = ui
        .ctx()
        .animate_bool_with_time(r.id, *on, theme::DUR as f32 * 0.6);
    ui.painter().rect(
        rect,
        CornerRadius::same(9),
        p.border.lerp_to_gamma(p.accent, t),
        Stroke::NONE,
        egui::StrokeKind::Inside,
    );
    let x = egui::lerp(rect.left() + 9.0..=rect.right() - 9.0, t);
    ui.painter().circle_filled(
        egui::pos2(x, rect.center().y),
        6.5,
        if ui.visuals().dark_mode {
            Color32::BLACK
        } else {
            Color32::WHITE
        }
        .lerp_to_gamma(p.text, 0.0),
    );
    r
}

/// Segmented control; returns true when the selection changed.
pub fn segmented(ui: &mut Ui, sel: &mut usize, items: &[&str]) -> bool {
    let p = theme::pal(ui.ctx());
    let mut changed = false;
    egui::Frame::NONE
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (i, t) in items.iter().enumerate() {
                    let on = *sel == i;
                    let b =
                        egui::Button::new(RichText::new(*t).color(if on { p.text } else { p.dim }))
                            .fill(if on {
                                p.card_hover
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(4));
                    if ui.add(b).clicked() && !on {
                        *sel = i;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// Small pill: use for sources (Raymer, Roskam) and statuses (verified, template only).
pub fn badge(ui: &mut Ui, text: &str, color: Color32) {
    let galley =
        ui.painter()
            .layout_no_wrap(text.to_string(), egui::FontId::proportional(11.0), color);
    let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(12.0, 4.0), egui::Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(6),
        color.gamma_multiply(0.12),
        Stroke::new(1.0_f32, color.gamma_multiply(0.5)),
        egui::StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.min + vec2(6.0, 2.0), galley, color);
}

/// Slider paired with a number field, kept in sync.
#[allow(dead_code)]
pub fn slider_field(
    ui: &mut Ui,
    label: &str,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    unit: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_sized([110.0, 20.0], egui::Label::new(label));
        changed |= ui
            .add(egui::Slider::new(value, range.clone()).show_value(false))
            .changed();
        changed |= num_field(ui, value, unit, range).changed();
    });
    changed
}
