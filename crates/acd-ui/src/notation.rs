//! Engineering notation in the UI: renders symbols from `acd_core::symbols` with real subscripts,
//! superscripts and bars, and rewrites ASCII labels ("CD0", "CLmax", "W/S") into that notation automatically.

use acd_core::symbols::{Symbol, SYMBOLS};
use eframe::egui::{
    self,
    text::{LayoutJob, TextFormat},
    Align, Color32, FontId, TextStyle, Ui, WidgetText,
};

const SUB_SCALE: f32 = 0.68;

fn fmt(font: &FontId, color: Color32, italics: bool, valign: Align, scale: f32) -> TextFormat {
    TextFormat {
        font_id: FontId::new(font.size * scale, font.family.clone()),
        color,
        italics,
        valign,
        ..Default::default()
    }
}

/// Append one symbol to a layout job.
pub fn push_symbol(job: &mut LayoutJob, s: &Symbol, font: &FontId, color: Color32) {
    let italic = s.base.chars().count() == 1 && s.base.chars().all(|c| c.is_alphabetic());
    let mut base = s.base.to_string();
    if s.bar {
        base.push('\u{0304}');
    }
    job.append(&base, 0.0, fmt(font, color, italic, Align::Center, 1.0));
    if !s.sub.is_empty() {
        job.append(
            s.sub,
            0.5,
            fmt(font, color, false, Align::BOTTOM, SUB_SCALE),
        );
    }
    if !s.sup.is_empty() {
        job.append(s.sup, 0.5, fmt(font, color, false, Align::TOP, SUB_SCALE));
    }
}

/// Tokens that are safe to rewrite inside free text: at least two characters, ASCII form, longest first.
fn tokens() -> &'static Vec<(&'static str, &'static Symbol)> {
    static T: std::sync::OnceLock<Vec<(&'static str, &'static Symbol)>> =
        std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut v: Vec<_> = SYMBOLS
            .iter()
            .filter(|s| {
                s.ascii.chars().count() >= 2
                    && !matches!(s.id, "re" | "alpha_t" | "beta_w" | "rho" | "sigma")
            })
            .map(|s| (s.ascii, s))
            .collect();
        // Common label forms that are not the canonical ASCII.
        v.push(("ΔCD0", acd_core::symbols::get("dcd0").unwrap()));
        v.push(("K1", acd_core::symbols::get("k1").unwrap()));
        v.push(("K2", acd_core::symbols::get("k2").unwrap()));
        v.push(("CLα", acd_core::symbols::get("cla").unwrap()));
        v.sort_by_key(|(a, _)| std::cmp::Reverse(a.chars().count()));
        v
    })
}

fn boundary(c: Option<char>) -> bool {
    c.is_none_or(|c| !c.is_alphanumeric() && c != '_')
}

/// Rewrite `text`, replacing known ASCII symbols by notation. Other text is kept as is.
pub fn rich(text: &str, font: &FontId, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let plain = fmt(font, color, false, Align::Center, 1.0);
    let mut rest = text;
    let mut buf = String::new();
    let mut prev: Option<char> = None;
    'outer: while let Some(c) = rest.chars().next() {
        if boundary(prev) {
            for (tok, sym) in tokens() {
                if let Some(after) = rest.strip_prefix(tok) {
                    if boundary(after.chars().next()) {
                        if !buf.is_empty() {
                            job.append(&buf, 0.0, plain.clone());
                            buf.clear();
                        }
                        push_symbol(&mut job, sym, font, color);
                        prev = tok.chars().last();
                        rest = after;
                        continue 'outer;
                    }
                }
            }
        }
        buf.push(c);
        prev = Some(c);
        rest = &rest[c.len_utf8()..];
    }
    if !buf.is_empty() {
        job.append(&buf, 0.0, plain);
    }
    job
}

/// A label whose symbols are rendered in engineering notation.
pub fn label(ui: &mut Ui, text: &str) -> egui::Response {
    let font = TextStyle::Body.resolve(ui.style());
    let color = ui.visuals().text_color();
    ui.label(rich(text, &font, color))
}

/// Same, for APIs that take `WidgetText` (plot axis labels, collapsing headers, tooltips).
pub fn widget_text(ui: &Ui, text: &str) -> WidgetText {
    let font = TextStyle::Body.resolve(ui.style());
    rich(text, &font, ui.visuals().text_color()).into()
}

/// A symbol by id as a label.
pub fn symbol(ui: &mut Ui, id: &str) -> egui::Response {
    let Some(s) = acd_core::symbols::get(id) else {
        return ui.label(id);
    };
    let font = TextStyle::Body.resolve(ui.style());
    let mut job = LayoutJob::default();
    push_symbol(&mut job, s, &font, ui.visuals().text_color());
    ui.label(job).on_hover_text(s.name)
}
