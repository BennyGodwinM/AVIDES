//! "Take me to this field": the palette sets a target symbol, the Editor opens its sections, scrolls to
//! the row that carries that symbol and outlines it for a few seconds.

use eframe::egui::{self, Id};

/// How long the Editor keeps opening sections while it looks for the row.
const SEARCH_SECS: f64 = 1.5;
/// How long the found row stays outlined.
const OUTLINE_SECS: f64 = 4.0;

#[derive(Clone, Debug)]
struct Target {
    key: String,
    since: f64,
    found: bool,
}

fn id() -> Id {
    Id::new("focus-param")
}

/// Ask the Editor to show the row labelled with this symbol key (for example `CD0`).
pub fn request(ctx: &egui::Context, key: &str) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| {
        d.insert_temp(
            id(),
            Target {
                key: key.to_string(),
                since: now,
                found: false,
            },
        )
    });
    ctx.request_repaint();
}

fn get(ctx: &egui::Context) -> Option<Target> {
    ctx.data(|d| d.get_temp::<Target>(id()))
}

/// True while the Editor should keep every section open so the row can be found.
pub fn searching(ctx: &egui::Context) -> bool {
    let now = ctx.input(|i| i.time);
    get(ctx).is_some_and(|t| !t.found && now - t.since < SEARCH_SECS)
}

/// True when `label` is the row for the requested symbol: some word of the label equals the key.
pub fn matches(label: &str, key: &str) -> bool {
    label
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w.eq_ignore_ascii_case(key))
}

/// Called for every editor row. Scrolls to and outlines the requested row; returns nothing.
pub fn row(ui: &egui::Ui, label: &str, resp: &egui::Response) {
    let ctx = ui.ctx();
    let Some(t) = get(ctx) else {
        return;
    };
    let now = ctx.input(|i| i.time);
    if now - t.since > OUTLINE_SECS || !matches(label, &t.key) {
        return;
    }
    if !t.found {
        resp.scroll_to_me(Some(egui::Align::Center));
        ctx.data_mut(|d| d.insert_temp(id(), Target { found: true, ..t }));
    }
    let r = resp.rect.expand(3.0);
    ui.painter().rect_stroke(
        r,
        4.0,
        egui::Stroke::new(2.0_f32, crate::theme::pal(ctx).accent),
        egui::StrokeKind::Outside,
    );
    ctx.request_repaint_after(std::time::Duration::from_millis(250));
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn matches_whole_words_only() {
        assert!(matches("CD0", "cd0"));
        assert!(matches("CLmax clean", "CLmax"));
        assert!(matches("Aspect ratio AR", "AR"));
        assert!(!matches("Wing area", "W"));
        assert!(!matches("CD0 clean", "CD"));
    }
}
