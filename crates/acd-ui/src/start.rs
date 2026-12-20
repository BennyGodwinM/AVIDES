//! Start screen: New project, Open, recent projects and bundled examples, shown on launch.
//!
//! The screen is a full-window overlay over the app. It never loads anything itself: it returns an
//! [`Action`] and the shell does the loading, so every path reuses the same code as the menus.

use crate::controls::{self, Kind};
use crate::{tab_learn, theme, touch};
use eframe::egui::{self, vec2, Color32, CornerRadius, RichText, Sense, Stroke};
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

/// How many recent projects are kept.
pub const MAX_RECENT: usize = 8;

/// A recently used project: a file on disk (desktop) or a copy kept in the browser (web).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recent {
    /// Display name (the file stem, or the project name in the browser).
    pub name: String,
    /// Full path on disk; empty in the browser.
    pub path: String,
}

pub enum Action {
    /// Close the start screen and keep working on the open project.
    Continue,
    /// A blank starting project.
    New,
    /// A new project from an aircraft class.
    NewClass(acd_core::library::AircraftClass),
    /// The file dialog (browser: upload).
    Open,
    Recent(Recent),
    /// A bundled example project: its text (from `examples/*.toml`).
    Example(&'static str),
    /// A guided tutorial, by index into `tab_learn::TUTORIALS`.
    Tutorial(usize),
    /// Replay the Quick tour.
    Tour,
}

pub struct State {
    pub open: bool,
    pub show_on_launch: bool,
    recents: Vec<Recent>,
    examples: Vec<(&'static str, String, String)>,
    /// A tour step held back while the start screen is up.
    pub deferred_tour: Option<usize>,
    filter: String,
}

mod generated {
    include!(concat!(env!("OUT_DIR"), "/examples_gen.rs"));
}

/// Every `examples/*.toml` that is a complete sizing project: (text, name, one-line description).
/// The list is generated at build time, so a new example file shows up without touching the UI.
fn bundled_examples() -> Vec<(&'static str, String, String)> {
    let mut v: Vec<(&'static str, String, String)> = generated::ALL
        .iter()
        .filter_map(|(stem, text)| {
            let p = acd_core::Project::from_toml(text).ok()?;
            let name = if p.name.trim().is_empty() {
                stem.replace('_', " ")
            } else {
                p.name.clone()
            };
            let blurb = text
                .lines()
                .take_while(|l| l.starts_with('#'))
                .map(|l| l.trim_start_matches('#').trim())
                .collect::<Vec<_>>()
                .join(" ");
            Some((*text, name, blurb))
        })
        .collect();
    // Two files can share a project name: tell them apart by file name.
    let names: Vec<String> = v.iter().map(|e| e.1.clone()).collect();
    for e in v.iter_mut() {
        if names.iter().filter(|n| **n == e.1).count() > 1 {
            if let Some((stem, _)) = generated::ALL.iter().find(|(_, t)| std::ptr::eq(*t, e.0)) {
                e.1 = format!("{} ({stem}.toml)", e.1);
            }
        }
    }
    v.sort_by_key(|e| e.1.to_lowercase());
    v
}

// ---- persistence -------------------------------------------------------------------------------

#[cfg(not(target_arch = "wasm32"))]
fn recent_file() -> Option<PathBuf> {
    crate::help::config_dir().map(|d| d.join("recent"))
}

#[cfg(not(target_arch = "wasm32"))]
fn launch_file() -> Option<PathBuf> {
    crate::help::config_dir().map(|d| d.join("start_off"))
}

/// Parse the recent list: one path per line, newest first, blanks and duplicates dropped.
#[cfg(not(target_arch = "wasm32"))]
pub fn parse_recents(text: &str) -> Vec<Recent> {
    let mut out: Vec<Recent> = Vec::new();
    for l in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let r = recent_from_path(Path::new(l));
        if !out.contains(&r) {
            out.push(r);
        }
        if out.len() == MAX_RECENT {
            break;
        }
    }
    out
}

#[cfg(not(target_arch = "wasm32"))]
pub fn render_recents(list: &[Recent]) -> String {
    list.iter()
        .map(|r| r.path.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn recent_from_path(p: &Path) -> Recent {
    Recent {
        name: p
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| p.display().to_string()),
        path: p.display().to_string(),
    }
}

/// Move `r` to the front of `list`, dropping an older copy and anything past [`MAX_RECENT`].
pub fn push_recent(list: &mut Vec<Recent>, r: Recent) {
    list.retain(|x| *x != r);
    list.insert(0, r);
    list.truncate(MAX_RECENT);
}

#[cfg(not(target_arch = "wasm32"))]
fn load_recents() -> Vec<Recent> {
    let mut v = recent_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|t| parse_recents(&t))
        .unwrap_or_default();
    // A file that was deleted or moved is not offered again.
    v.retain(|r| Path::new(&r.path).is_file());
    v
}

#[cfg(target_arch = "wasm32")]
fn load_recents() -> Vec<Recent> {
    crate::plat::web::local_get("avides.recent")
        .map(|t| {
            t.lines()
                .filter(|l| !l.trim().is_empty())
                .take(MAX_RECENT)
                .map(|l| Recent {
                    name: l.trim().to_string(),
                    path: String::new(),
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(not(target_arch = "wasm32"))]
fn save_recents(list: &[Recent]) {
    if let Some(f) = recent_file() {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(f, render_recents(list));
    }
}

#[cfg(target_arch = "wasm32")]
fn save_recents(list: &[Recent]) {
    let names = list
        .iter()
        .map(|r| r.name.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    crate::plat::web::local_set("avides.recent", &names);
}

/// Browser: key under which the text of a recent project is kept.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn web_key(name: &str) -> String {
    let mut h: u32 = 2166136261;
    for b in name.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    format!("avides.recent.{h:08x}")
}

pub(crate) fn launch_enabled() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        crate::plat::web::local_get("avides.start_off").as_deref() != Some("1")
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        !launch_file().is_some_and(|f| f.exists())
    }
}

fn set_launch(on: bool) {
    #[cfg(target_arch = "wasm32")]
    crate::plat::web::local_set("avides.start_off", if on { "0" } else { "1" });
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(f) = launch_file() {
        if on {
            let _ = std::fs::remove_file(f);
        } else {
            if let Some(d) = f.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(f, "1");
        }
    }
}

impl State {
    /// `want`: whether this launch should show the screen at all (false for scripted starts).
    pub fn new(want: bool) -> Self {
        let show_on_launch = launch_enabled();
        let examples = bundled_examples();
        State {
            open: want && show_on_launch,
            show_on_launch,
            recents: load_recents(),
            examples,
            deferred_tour: None,
            filter: String::new(),
        }
    }

    /// Remember a project the user opened or saved.
    pub fn note(&mut self, r: Recent) {
        push_recent(&mut self.recents, r);
        save_recents(&self.recents);
    }

    pub fn clear_recents(&mut self) {
        self.recents.clear();
        save_recents(&self.recents);
    }

    pub fn recent_list(&self) -> &[Recent] {
        &self.recents
    }

    pub fn recent_count(&self) -> usize {
        self.recents.len()
    }

    pub fn forget(&mut self, r: &Recent) {
        self.recents.retain(|x| x != r);
        save_recents(&self.recents);
    }
}

// ---- drawing -----------------------------------------------------------------------------------

/// A clickable list row: title, one-line detail and a small tag on the right.
fn row(ui: &mut egui::Ui, title: &str, detail: &str, tag: &str) -> egui::Response {
    let p = theme::pal(ui.ctx());
    let h = touch::target_h(44.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{title}. {detail}"))
    });
    let hv = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hv"), resp.hovered(), 0.12);
    let painter = ui.painter_at(rect);
    painter.rect(
        rect,
        CornerRadius::same(theme::RADIUS - 2),
        Color32::TRANSPARENT.lerp_to_gamma(p.card_hover, hv),
        Stroke::new(1.0_f32, p.border.gamma_multiply(0.4 + 0.6 * hv)),
        egui::StrokeKind::Inside,
    );
    let tag_w = if tag.is_empty() { 0.0 } else { 78.0 };
    let clip = egui::Rect::from_min_max(
        rect.min + vec2(10.0, 0.0),
        rect.max - vec2(10.0 + tag_w, 0.0),
    );
    let lp = ui.painter_at(clip);
    let line = |text: &str, size: f32, color: Color32| {
        // One line, cut with an ellipsis at the row's width (never mid-glyph clipping).
        let mut job = egui::text::LayoutJob::simple_singleline(
            text.to_string(),
            egui::FontId::proportional(size),
            color,
        );
        job.wrap = egui::text::TextWrapping {
            max_width: clip.width(),
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        };
        lp.layout_job(job)
    };
    let t = line(title, 14.0, p.text);
    lp.galley(clip.left_top() + vec2(0.0, 6.0), t, p.text);
    let d = line(detail, 11.5, p.dim);
    let dy = d.size().y;
    lp.galley(clip.left_bottom() - vec2(0.0, 6.0 + dy), d, p.dim);
    if !tag.is_empty() {
        painter.text(
            rect.right_center() - vec2(10.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            tag,
            egui::FontId::proportional(11.0),
            p.accent,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn short_detail(path: &str) -> String {
    if path.is_empty() {
        return "Kept in this browser".into();
    }
    let p = Path::new(path);
    p.parent()
        .map(|d| d.display().to_string())
        .unwrap_or_default()
}

/// Draw the screen when open. Returns the user's choice, if any.
pub fn show(ctx: &egui::Context, st: &mut State) -> Option<Action> {
    if !st.open {
        return None;
    }
    let p = theme::pal(ctx);
    let mut action = None;
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        action = Some(Action::Continue);
    }
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::new("avides_start"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            ui.set_clip_rect(screen);
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
            ui.painter().rect_filled(rect, 0.0, p.bg);
            let width = screen.width();
            let wide = width >= 760.0;
            let inner_w = (width - 40.0).clamp(280.0, 1000.0);
            let left = (width - inner_w) / 2.0;
            let body = egui::Rect::from_min_size(
                rect.min + vec2(left, 20.0),
                vec2(inner_w, screen.height() - 40.0),
            );
            let mut ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(body)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            egui::ScrollArea::vertical()
                .id_salt("start_scroll")
                .auto_shrink([false, false])
                .show(&mut ui, |ui| {
                    ui.set_width(inner_w - 16.0);
                    header(ui, &mut action);
                    ui.add_space(14.0);
                    if wide {
                        let gap = 18.0;
                        let col = (inner_w - 16.0 - gap) / 2.0;
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            ui.vertical(|ui| {
                                ui.set_width(col);
                                left_column(ui, st, &mut action);
                            });
                            ui.vertical(|ui| {
                                ui.set_width(col);
                                right_column(ui, st, &mut action);
                            });
                        });
                    } else {
                        left_column(ui, st, &mut action);
                        ui.add_space(12.0);
                        right_column(ui, st, &mut action);
                    }
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        if controls::switch(ui, &mut st.show_on_launch).changed() {
                            set_launch(st.show_on_launch);
                        }
                        ui.label(RichText::new("Show this screen when AVIDES starts").weak());
                    });
                    ui.add_space(12.0);
                });
        });
    if let Some(a) = &action {
        if matches!(a, Action::Continue) {
            st.open = false;
        }
    }
    action
}

fn header(ui: &mut egui::Ui, action: &mut Option<Action>) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("AVIDES").heading().strong());
            ui.label(
                RichText::new("Air Vehicle Integrated DEsign Synthesis")
                    .weak()
                    .small(),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if controls::button(ui, "Continue to the app", Kind::Secondary).clicked() {
                *action = Some(Action::Continue);
            }
        });
    });
}

fn left_column(ui: &mut egui::Ui, st: &mut State, action: &mut Option<Action>) {
    theme::card(ui, "Start", |ui| {
        ui.horizontal_wrapped(|ui| {
            if controls::button(ui, "New project", Kind::Primary).clicked() {
                *action = Some(Action::New);
            }
            if controls::button(ui, "Open…", Kind::Secondary).clicked() {
                *action = Some(Action::Open);
            }
        });
        ui.add_space(8.0);
        ui.label(
            RichText::new("New from an aircraft class (typical starting values)")
                .small()
                .weak(),
        );
        ui.horizontal_wrapped(|ui| {
            for &c in acd_core::library::classes() {
                if controls::button(ui, c.label(), Kind::Ghost)
                    .on_hover_text("Typical starting values for this class, marked \"default\" until you set them. Not a design of any real aircraft.")
                    .clicked()
                {
                    *action = Some(Action::NewClass(c));
                }
            }
        });
    });
    ui.add_space(12.0);
    theme::card(ui, "Recent projects", |ui| {
        if st.recents.is_empty() {
            ui.label(
                RichText::new("Projects you open or save will be listed here.")
                    .weak()
                    .small(),
            );
        }
        let mut drop = None;
        for r in st.recents.clone() {
            let resp = row(ui, &r.name, &short_detail(&r.path), "");
            if resp.clicked() {
                *action = Some(Action::Recent(r.clone()));
            }
            resp.context_menu(|ui| {
                if ui.button("Remove from the list").clicked() {
                    drop = Some(r.clone());
                    ui.close();
                }
            });
            ui.add_space(3.0);
        }
        if let Some(r) = drop {
            st.forget(&r);
        }
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    /// A real aircraft redesigned from its published requirements (cited benchmark).
    Real,
    /// A layout concept with illustrative, uncited numbers.
    Layout,
    /// A class or feature demo built on typical values.
    Demo,
}

impl Group {
    fn heading(self) -> (&'static str, &'static str) {
        match self {
            Group::Real => (
                "Real aircraft, from public requirements",
                "Each is redesigned from published requirements only; sources and how the result compares are in the Benchmarks guide page.",
            ),
            Group::Layout => (
                "Layout concepts (illustrative numbers)",
                "Show how an unconventional layout is set up. The numbers are illustrative, not from a real aircraft.",
            ),
            Group::Demo => (
                "Class and feature demos (typical values)",
                "Starting points that show a feature. They use typical class values and are not a design of any real aircraft.",
            ),
        }
    }
    fn tag(self) -> &'static str {
        match self {
            Group::Real => "Real aircraft",
            Group::Layout => "Illustrative",
            Group::Demo => "Typical values",
        }
    }
}

fn group_of(e: &(&'static str, String, String)) -> Group {
    if e.2.starts_with("BENCHMARK") {
        return Group::Real;
    }
    let stem = generated::ALL
        .iter()
        .find(|(_, t)| std::ptr::eq(*t, e.0))
        .map(|(s, _)| *s)
        .unwrap_or("");
    if stem.starts_with("layout_") || stem.starts_with("oml_rotorcraft_") {
        Group::Layout
    } else {
        Group::Demo
    }
}

fn right_column(ui: &mut egui::Ui, st: &mut State, action: &mut Option<Action>) {
    theme::card(ui, "Guided tutorials", |ui| {
        for (i, t) in tab_learn::TUTORIALS.iter().enumerate() {
            if row(ui, t.title, t.blurb, "Tutorial").clicked() {
                *action = Some(Action::Tutorial(i));
            }
            ui.add_space(3.0);
        }
        ui.add_space(4.0);
        if controls::button(ui, "Replay the quick tour", Kind::Ghost).clicked() {
            *action = Some(Action::Tour);
        }
    });
    ui.add_space(12.0);
    theme::card(ui, "Examples", |ui| {
        ui.label(RichText::new("Filter examples").small().weak());
        controls::text_field(
            ui,
            &mut st.filter,
            ui.available_width().min(260.0),
            controls::FieldState::Normal,
        );
        ui.add_space(6.0);
        let q = st.filter.trim().to_lowercase();
        let mut shown = 0;
        for g in [Group::Real, Group::Layout, Group::Demo] {
            let items: Vec<&(&'static str, String, String)> = st
                .examples
                .iter()
                .filter(|e| group_of(e) == g)
                .filter(|(_, name, blurb)| {
                    q.is_empty()
                        || name.to_lowercase().contains(&q)
                        || blurb.to_lowercase().contains(&q)
                })
                .collect();
            if items.is_empty() {
                continue;
            }
            shown += items.len();
            let (title, note) = g.heading();
            let draw = |ui: &mut egui::Ui, action: &mut Option<Action>| {
                ui.label(RichText::new(note).small().weak());
                ui.add_space(4.0);
                for (text, name, blurb) in &items {
                    if row(ui, name, blurb, g.tag()).clicked() {
                        *action = Some(Action::Example(text));
                    }
                    ui.add_space(3.0);
                }
            };
            if g == Group::Real || !q.is_empty() {
                ui.label(RichText::new(format!("{title} ({})", items.len())).strong());
                draw(ui, action);
                ui.add_space(6.0);
            } else {
                egui::CollapsingHeader::new(format!("{title} ({})", items.len()))
                    .id_salt(("start_group", title))
                    .default_open(false)
                    .show(ui, |ui| draw(ui, action));
            }
        }
        if shown == 0 {
            ui.label(RichText::new("No example matches.").weak().small());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recents_dedupe_cap_and_order() {
        let mut v = Vec::new();
        for i in 0..12 {
            push_recent(
                &mut v,
                recent_from_path(Path::new(&format!("/p/a{i}.avides"))),
            );
        }
        assert_eq!(v.len(), MAX_RECENT);
        assert_eq!(v[0].name, "a11");
        push_recent(&mut v, recent_from_path(Path::new("/p/a8.avides")));
        assert_eq!(v[0].name, "a8");
        assert_eq!(v.iter().filter(|r| r.name == "a8").count(), 1);
    }

    #[test]
    fn recents_round_trip_and_ignore_blanks() {
        let l = parse_recents("/x/one.avides\n\n/x/two.toml\n/x/one.avides\n");
        assert_eq!(l.len(), 2);
        assert_eq!(l[1].name, "two");
        assert_eq!(parse_recents(&render_recents(&l)), l);
    }

    #[test]
    fn web_keys_differ_by_name() {
        assert_ne!(web_key("a"), web_key("b"));
        assert_eq!(web_key("a"), web_key("a"));
    }

    #[test]
    fn examples_are_found_and_named() {
        let v = bundled_examples();
        assert!(v.len() >= 10, "found {}", v.len());
        assert!(v.iter().all(|e| !e.1.is_empty()));
    }

    #[test]
    fn real_aircraft_are_grouped_first_and_layouts_labelled() {
        let v = bundled_examples();
        let real = v.iter().filter(|e| group_of(e) == Group::Real).count();
        assert!(real >= 6, "real aircraft: {real}");
        assert!(v.iter().any(|e| group_of(e) == Group::Layout));
    }
}
