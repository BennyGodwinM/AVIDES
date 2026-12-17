//! Inspector: a right-hand panel that explains whichever parameter the pointer last touched
//! (symbol, name, value, units, range, plain-language help and source). Fed by `note`.

use crate::theme;
use eframe::egui::{self, Context, RichText, Ui};

#[derive(Clone, Debug)]
struct Item {
    label: String,
    value: f64,
    lo: f64,
    hi: f64,
}

fn id() -> egui::Id {
    egui::Id::new("inspector-item")
}

/// Record the parameter under the pointer (called by sliders while hovered or dragged).
pub fn note(ctx: &Context, label: &str, value: f64, range: &std::ops::RangeInclusive<f64>) {
    let item = Item {
        label: label.to_string(),
        value,
        lo: *range.start(),
        hi: *range.end(),
    };
    ctx.data_mut(|d| d.insert_temp(id(), item));
}

fn symbol_for(label: &str) -> Option<&'static acd_core::symbols::Symbol> {
    let first = label.split_whitespace().next().unwrap_or(label);
    acd_core::symbols::SYMBOLS
        .iter()
        .find(|s| s.key == label)
        .or_else(|| acd_core::symbols::SYMBOLS.iter().find(|s| s.key == first))
}

fn num(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}

/// Draw the panel body. Returns nothing; purely informational.
pub fn body(ui: &mut Ui) {
    let Some(item) = ui.ctx().data(|d| d.get_temp::<Item>(id())) else {
        ui.label(RichText::new("Hover or drag any slider to see what it means here.").weak());
        return;
    };
    let sym = symbol_for(&item.label);
    crate::notation::label(ui, &item.label);
    if let Some(s) = sym {
        ui.label(RichText::new(s.name).strong());
    }
    ui.add_space(6.0);
    egui::Grid::new("inspector-grid")
        .num_columns(2)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            let mono = |s: String| RichText::new(s).family(egui::FontFamily::Monospace);
            ui.label(RichText::new("Value").small().weak());
            ui.label(mono(num(item.value)));
            ui.end_row();
            if let Some(s) = sym.filter(|s| !s.unit.is_empty() && s.unit != "-") {
                ui.label(RichText::new("Unit").small().weak());
                ui.label(s.unit);
                ui.end_row();
            }
            ui.label(RichText::new("Range").small().weak());
            ui.label(mono(format!("{} to {}", num(item.lo), num(item.hi))));
            ui.end_row();
            if let Some(s) = sym {
                ui.label(RichText::new("Group").small().weak());
                ui.label(s.group);
                ui.end_row();
            }
        });
    let topic = crate::help::search(&item.label).into_iter().next();
    if let Some(t) = topic {
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(4.0);
        ui.label(RichText::new(t.title).strong());
        ui.add_space(2.0);
        ui.label(t.summary);
        if !t.typical.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new("Typical").small().weak());
            ui.label(RichText::new(t.typical).small());
        }
        if !t.effect.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new("Effect").small().weak());
            ui.label(RichText::new(t.effect).small());
        }
        if !t.source.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new("Source").small().weak());
            ui.label(RichText::new(t.source).small());
        }
    }
}

/// Inspector panel docked left (next to the sidebar) or right; returns its current width.
/// Call before the central panel.
pub fn panel(ctx: &Context, left: bool, width: f32) -> f32 {
    let p = theme::pal(ctx);
    let frame = egui::Frame::NONE
        .fill(p.panel)
        .inner_margin(egui::Margin::same(14))
        .stroke(egui::Stroke::new(1.0_f32, p.border));
    let add = |ui: &mut Ui| {
        theme::card_title(ui, "Inspector");
        ui.add_space(6.0);
        egui::ScrollArea::vertical().show(ui, body);
    };
    let range = crate::layout::INSPECTOR_MIN_W..=crate::layout::INSPECTOR_MAX_W;
    let r = if left {
        egui::SidePanel::left("inspector")
            .default_width(width)
            .width_range(range)
            .resizable(true)
            .frame(frame)
            .show(ctx, |ui| add(ui))
    } else {
        egui::SidePanel::right("inspector")
            .default_width(width)
            .width_range(range)
            .resizable(true)
            .frame(frame)
            .show(ctx, |ui| add(ui))
    };
    r.response.rect.width()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_symbols_for_slider_labels() {
        assert!(symbol_for("CD0").is_some());
        assert!(symbol_for("K1").is_some());
        assert!(symbol_for("no such parameter").is_none());
    }
}
