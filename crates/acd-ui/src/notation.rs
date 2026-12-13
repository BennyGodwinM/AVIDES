//! Engineering notation in the UI: renders symbols from `acd_core::symbols` with real subscripts,
//! superscripts and bars, and rewrites ASCII labels ("CD0", "CLmax", "W/S") into that notation automatically.

use acd_core::symbols::{runs, tex_of, SYMBOLS};
use eframe::egui::{
    self,
    text::{LayoutJob, TextFormat},
    Align, Color32, FontId, TextStyle, Ui, WidgetText,
};

/// Append markup (`C_{D_0}`, `\\Lambda_{LE}`) to a layout job, using `acd_core::symbols::runs`.
pub fn push_tex(job: &mut LayoutJob, tex: &str, font: &FontId, color: Color32) {
    for r in runs(tex) {
        let valign = if r.scale >= 1.0 {
            Align::Center
        } else if r.dy < 0.0 {
            Align::TOP
        } else {
            Align::BOTTOM
        };
        job.append(
            &r.unicode,
            if r.scale < 1.0 { 0.5 } else { 0.0 },
            TextFormat {
                font_id: FontId::new(font.size * r.scale as f32, font.family.clone()),
                color,
                italics: r.italic,
                valign,
                ..Default::default()
            },
        );
    }
}

/// Keys that are safe to rewrite inside free text (they cannot be mistaken for ordinary words).
fn auto_key(k: &str) -> bool {
    let mut ch = k.chars();
    let (a, b) = (ch.next(), ch.next());
    k.chars().count() >= 2
        && (k.chars().any(|c| c.is_ascii_digit())
            || k.contains('/')
            || matches!(k, "AR" | "CD" | "CL" | "CDi")
            || (a == Some('C')
                && b.is_some_and(|b| b.is_uppercase() || matches!(b, 'm' | 'n' | 'l'))))
        && !k.contains(['|', '*', ' '])
}

fn tokens() -> &'static Vec<(&'static str, &'static str)> {
    static T: std::sync::OnceLock<Vec<(&'static str, &'static str)>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut v: Vec<(&'static str, &'static str)> = SYMBOLS
            .iter()
            .filter(|s| auto_key(s.key))
            .map(|s| (s.key, s.tex))
            .collect();
        v.push(("ΔCD0", "\\Delta C_{D_0}"));
        v.push(("K2", "K_2"));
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
    let plain = TextFormat {
        font_id: font.clone(),
        color,
        valign: Align::Center,
        ..Default::default()
    };
    let mut rest = text;
    let mut buf = String::new();
    let mut prev: Option<char> = None;
    'outer: while let Some(c) = rest.chars().next() {
        if boundary(prev) {
            for (tok, tex) in tokens() {
                if let Some(after) = rest.strip_prefix(tok) {
                    if boundary(after.chars().next()) {
                        if !buf.is_empty() {
                            job.append(&buf, 0.0, plain.clone());
                            buf.clear();
                        }
                        push_tex(&mut job, tex, font, color);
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

/// A symbol by table key as a label.
#[allow(dead_code)]
pub fn symbol(ui: &mut Ui, key: &str) -> egui::Response {
    let Some(tex) = tex_of(key) else {
        return ui.label(key);
    };
    let font = TextStyle::Body.resolve(ui.style());
    let mut job = LayoutJob::default();
    push_tex(&mut job, tex, &font, ui.visuals().text_color());
    ui.label(job)
}
