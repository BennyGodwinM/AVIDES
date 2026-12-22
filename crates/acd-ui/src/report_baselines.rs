//! The "Baseline difference report" card of the Report tab (P-VER-04).

use crate::{tab_versions, Ctx};
use acd_versions::baseline;
use acd_versions::store::{Snapshot, Store};
use eframe::egui::{self, RichText};

/// How often the version folder is read again (s).
const REREAD: f64 = 2.0;

#[derive(Default)]
pub(crate) struct State {
    all: Vec<Snapshot>,
    read_at: Option<(std::path::PathBuf, f64)>,
    a: Option<String>,
    b: Option<String>,
    message: Option<Result<String, String>>,
}

/// Ids of the pair to compare: the chosen ones while they exist, else the last two baselines.
fn pair(ids: &[&str], a: Option<&str>, b: Option<&str>) -> Option<(String, String)> {
    let n = ids.len();
    if n < 2 {
        return None;
    }
    let pick = |x: Option<&str>, otherwise: usize| {
        x.filter(|x| ids.contains(x))
            .unwrap_or(ids[otherwise])
            .to_string()
    };
    Some((pick(a, n - 2), pick(b, n - 1)))
}

fn combo(ui: &mut egui::Ui, label: &str, sel: &mut String, base: &[&Snapshot]) {
    let name = |id: &str| {
        base.iter()
            .find(|s| s.id == id)
            .map_or(String::new(), |s| s.name.clone())
    };
    ui.label(label);
    egui::ComboBox::from_id_salt(("baseline_pair", label))
        .selected_text(name(sel))
        .show_ui(ui, |ui| {
            for s in base {
                ui.selectable_value(sel, s.id.clone(), &s.name);
            }
        });
}

/// `folder` is the Report tab's output folder; unused in the browser, which downloads.
pub(crate) fn card(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx, folder: &str) {
    let path = ctx
        .project_path
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let dir = tab_versions::dir_for(&path);
    let now = ctx.egui.input(|i| i.time);
    if state
        .read_at
        .as_ref()
        .is_none_or(|(d, t)| d != &dir || now - t > REREAD)
    {
        state.all = Store::open(dir.clone()).list().unwrap_or_default();
        state.read_at = Some((dir, now));
    }
    crate::theme::card(ui, "Baseline difference report", |ui| {
        let base: Vec<&Snapshot> = state.all.iter().filter(|s| s.baseline.is_some()).collect();
        let ids: Vec<&str> = base.iter().map(|s| s.id.as_str()).collect();
        let Some((mut a, mut b)) = pair(&ids, state.a.as_deref(), state.b.as_deref()) else {
            ui.label(RichText::new("Needs two baselines. Save them on the Versions tab.").weak());
            return;
        };
        ui.label("Changed inputs, results and requirement status between two baselines, as Markdown, with the project's marking banner.");
        ui.horizontal_wrapped(|ui| {
            combo(ui, "From", &mut a, &base);
            combo(ui, "to", &mut b, &base);
        });
        let find = |id: &str| state.all.iter().find(|s| s.id == id);
        let report = || -> Result<String, String> {
            let (x, y) = find(&a).zip(find(&b)).ok_or("baseline not found")?;
            baseline::report(x, y, &state.all, ctx.units).map_err(|e| e.to_string())
        };
        let button = if crate::plat::WEB {
            "Download difference report"
        } else {
            "Write difference report"
        };
        if ui.add_enabled(a != b, egui::Button::new(button)).clicked() {
            state.message = Some(report().and_then(|text| save(text, folder)));
        }
        match &state.message {
            Some(Ok(m)) => ui.label(RichText::new(m).small()),
            Some(Err(e)) => ui.colored_label(crate::theme::pal(ui.ctx()).bad, e),
            None => ui.label(""),
        };
        state.a = Some(a);
        state.b = Some(b);
    });
}

const FILE: &str = "baseline_difference.md";

#[cfg(target_arch = "wasm32")]
fn save(text: String, _folder: &str) -> Result<String, String> {
    crate::plat::web::download(FILE, text.into_bytes());
    Ok(format!("Downloaded {FILE}"))
}

#[cfg(not(target_arch = "wasm32"))]
fn save(text: String, folder: &str) -> Result<String, String> {
    if folder.trim().is_empty() {
        return Err("Set an output folder first.".into());
    }
    let dir = std::path::Path::new(folder.trim());
    let file = dir.join(FILE);
    std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(&file, text))
        .map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(format!("Wrote {}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pair_defaults_to_the_last_two_and_keeps_a_choice() {
        let ids = ["s1", "s2", "s3"];
        assert_eq!(pair(&ids[..1], None, None), None);
        assert_eq!(pair(&ids, None, None), Some(("s2".into(), "s3".into())));
        assert_eq!(
            pair(&ids, Some("s1"), Some("gone")),
            Some(("s1".into(), "s3".into()))
        );
    }
}
