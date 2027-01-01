//! Settings and Preferences window, opened from the top menu bar (Settings > Preferences, Ctrl+,).
//! Look-and-feel settings are `theme::Access`; everything else is `prefs::Prefs`.

use super::{gallery, library, palette, theme, App};
use crate::prefs::{self, Decimals};
use acd_core::units::UnitSystem;
use eframe::egui::{self, RichText, Ui};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Page {
    #[default]
    General,
    Appearance,
    Accessibility,
    Numbers,
    Files,
    Updates,
    Sync,
    Network,
    Shortcuts,
}

impl Page {
    pub const ALL: [(Page, &'static str); 9] = [
        (Page::General, "General"),
        (Page::Appearance, "Appearance"),
        (Page::Accessibility, "Accessibility"),
        (Page::Numbers, "Units and numbers"),
        (Page::Files, "Files and autosave"),
        (Page::Updates, "Updates"),
        (Page::Sync, "Cloud sync"),
        (Page::Network, "Network"),
        (Page::Shortcuts, "Keyboard shortcuts"),
    ];
}

#[derive(Default)]
pub struct State {
    pub open: bool,
    pub page: Page,
    /// Autosave bookkeeping: last write time (egui seconds) and the text last written.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub last_autosave: f64,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub last_text: String,
}

impl State {
    pub fn from_env() -> Self {
        let mut s = State::default();
        if let Some(n) = std::env::var("ACD_UI_SETTINGS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
        {
            if let Some((pg, _)) = Page::ALL.get(n.saturating_sub(1)) {
                s.show(*pg);
            }
        }
        s
    }

    pub fn show(&mut self, page: Page) {
        self.open = true;
        self.page = page;
    }
}

/// Every server the app can contact, from the same constants the requests use.
fn hosts() -> Vec<(String, &'static str)> {
    let host = |url: &str| {
        url.split("://")
            .nth(1)
            .and_then(|r| r.split('/').next())
            .unwrap_or(url)
            .to_string()
    };
    let sync = crate::sync_ui::server_url();
    let updates = if cfg!(target_arch = "wasm32") {
        (
            "this page's own server".to_string(),
            "New-version check (Settings > Updates).",
        )
    } else {
        (
            "api.github.com, github.com".to_string(),
            "Update check and download (Settings > Updates).",
        )
    };
    // A company gateway replaces the public address for Ask Claude (desktop only).
    let gateway = crate::assistant_store::load_prefs().base_url;
    let claude = if gateway.trim().is_empty() || cfg!(target_arch = "wasm32") {
        acd_assistant::wire::API_URL.to_string()
    } else {
        gateway
    };
    vec![
        updates,
        (host(&sync), "Cloud sync, only after you set it up."),
        (
            host(&claude),
            "Ask Claude, only when you send a message with your own key.",
        ),
    ]
}

/// Shortcut table shown in Settings (and kept in step with `App::shortcuts`).
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl K", "Search or run any command"),
    ("Ctrl O", "Open a project"),
    ("Ctrl S", "Save the project"),
    ("Ctrl Shift S", "Quick snapshot"),
    ("Ctrl B", "Show or hide the sidebar"),
    ("Ctrl 1 to 8", "Jump to a step, Analyze (7) or Help (8)"),
    ("Ctrl Alt 1 to 9", "Jump to a tab of the current step"),
    (
        "Ctrl Tab / Ctrl Shift Tab",
        "Next / previous tab of the stage",
    ),
    (
        "Alt Left / Alt Right",
        "Back / forward through the tabs visited",
    ),
    ("F1", "Help for the error shown, else for this tab"),
    ("Ctrl Z / Ctrl Y", "Undo / redo"),
    ("Ctrl ,", "Open Settings"),
    ("Tab / Shift Tab", "Move keyboard focus"),
];

fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.add_sized([190.0, 22.0], egui::Label::new(label));
        add(ui);
    });
    ui.add_space(2.0);
}

impl App {
    pub(super) fn settings_window(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma)) {
            self.settings.open = !self.settings.open;
        }
        if !self.settings.open {
            return;
        }
        let mut open = true;
        egui::Window::new("Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([720.0, 500.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(160.0);
                        for (pg, name) in Page::ALL {
                            if ui
                                .selectable_label(self.settings.page == pg, name)
                                .clicked()
                            {
                                self.settings.page = pg;
                            }
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            ui.set_min_width(480.0);
                            self.settings_page(ctx, ui);
                        });
                    });
                });
            });
        if !open {
            self.settings.open = false;
        }
    }

    fn settings_page(&mut self, ctx: &egui::Context, ui: &mut Ui) {
        let mut p = prefs::get();
        let before = p.clone();
        match self.settings.page {
            Page::General => {
                ui.heading("General");
                row(ui, "Show start screen at launch", |ui| {
                    ui.checkbox(&mut p.show_start, "");
                });
                row(ui, "Navigation", |ui| {
                    ui.radio_value(&mut p.flat_tabs, false, "Design pipeline (stages)");
                    ui.radio_value(&mut p.flat_tabs, true, "One flat tab bar");
                });
                row(ui, "Next-step bar", |ui| {
                    ui.checkbox(
                        &mut p.next_bar,
                        "Show what to do next at the bottom of the window",
                    );
                });
                row(ui, "Your name (edit history)", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut p.author).desired_width(200.0));
                });
                row(ui, "Default aircraft class", |ui| {
                    let cur = library::AircraftClass::from_id(&p.default_class)
                        .unwrap_or(library::AircraftClass::Light);
                    egui::ComboBox::from_id_salt("pref-class")
                        .selected_text(cur.label())
                        .show_ui(ui, |ui| {
                            for &c in library::classes() {
                                if ui.selectable_label(c == cur, c.label()).clicked() {
                                    p.default_class = c.id().to_string();
                                }
                            }
                        });
                });
                ui.label(RichText::new("The class used by Project > New project.").weak());
                ui.add_space(8.0);
                if ui.button("Show the start screen now").clicked() {
                    self.start.open = true;
                }
            }
            Page::Appearance => {
                let mut a = theme::access();
                let b4 = a;
                ui.heading("Appearance");
                ui.label(RichText::new("Colour scheme").strong());
                for sc in theme::Scheme::ALL {
                    ui.radio_value(&mut a.scheme, sc, sc.label());
                }
                ui.separator();
                ui.label(RichText::new("Density").strong());
                ui.horizontal(|ui| {
                    ui.radio_value(&mut a.density, theme::Density::Comfortable, "Comfortable");
                    ui.radio_value(&mut a.density, theme::Density::Compact, "Compact");
                });
                ui.separator();
                ui.label(RichText::new("Input style").strong());
                for st in theme::InputStyle::ALL {
                    ui.radio_value(&mut a.input, st, st.label());
                }
                ui.horizontal(|ui| {
                    ui.label("Text and UI size");
                    ui.add(egui::Slider::new(&mut a.text_scale, 0.8..=1.6).fixed_decimals(2));
                });
                if ui.button("Component gallery").clicked() {
                    self.gallery = Some(gallery::State::default());
                }
                ui.label(RichText::new("Fonts: Inter for text and JetBrains Mono for numbers, bundled with the app.").weak());
                self.apply_access(ctx, b4, a);
            }
            Page::Accessibility => {
                let mut a = theme::access();
                let b4 = a;
                ui.heading("Accessibility");
                ui.label(RichText::new("Plot colours").strong());
                for c in theme::Cvd::ALL {
                    ui.radio_value(&mut a.cvd, c, c.label());
                }
                ui.checkbox(
                    &mut a.patterns,
                    "Also use line patterns (colour is never the only cue)",
                );
                ui.checkbox(&mut a.high_contrast, "High contrast");
                ui.horizontal(|ui| {
                    ui.label("Text and UI size");
                    ui.add(egui::Slider::new(&mut a.text_scale, 0.8..=1.6).fixed_decimals(2));
                });
                if ui.button("Reset appearance and accessibility").clicked() {
                    a = theme::Access::default();
                }
                self.apply_access(ctx, b4, a);
            }
            Page::Numbers => {
                ui.heading("Units and numbers");
                row(ui, "Units for new projects", |ui| {
                    ui.radio_value(&mut p.default_si, false, "Imperial");
                    ui.radio_value(&mut p.default_si, true, "SI");
                });
                row(ui, "Units in this project", |ui| {
                    ui.radio_value(&mut self.units, UnitSystem::Imperial, "Imperial");
                    ui.radio_value(&mut self.units, UnitSystem::Si, "SI");
                });
                row(ui, "Decimals", |ui| {
                    let mut auto = p.decimals == Decimals::Auto;
                    if ui.checkbox(&mut auto, "Automatic").changed() {
                        p.decimals = if auto {
                            Decimals::Auto
                        } else {
                            Decimals::Fixed(2)
                        };
                    }
                    if let Decimals::Fixed(n) = &mut p.decimals {
                        ui.add(egui::Slider::new(n, 0..=6));
                    }
                });
                row(ui, "Group thousands (29,121)", |ui| {
                    ui.checkbox(&mut p.thousands, "");
                });
                ui.label(RichText::new("Applies to the cards and tables that use compact numbers. Reports keep their own precision.").weak());
                ui.add_space(6.0);
                ui.label(format!(
                    "Example: {}  {}  {}",
                    theme::fmt_num(29121.4),
                    theme::fmt_num(52.6234),
                    theme::fmt_num(0.0143)
                ));
            }
            Page::Files => {
                ui.heading("Files and autosave");
                #[cfg(not(target_arch = "wasm32"))]
                {
                    row(ui, "Autosave the open project", |ui| {
                        ui.checkbox(&mut p.autosave, "");
                    });
                    row(ui, "Every (minutes)", |ui| {
                        ui.add_enabled(p.autosave, egui::Slider::new(&mut p.autosave_mins, 1..=60));
                    });
                    ui.label(RichText::new("Saves to the project's own file, only after it has been saved once and only when something changed.").weak());
                }
                #[cfg(target_arch = "wasm32")]
                ui.label("The browser keeps your last project automatically.");
                ui.add_space(8.0);
                let n = self.start.recent_count();
                ui.label(format!("{n} recent project(s)"));
                if ui
                    .add_enabled(n > 0, egui::Button::new("Clear recent projects"))
                    .clicked()
                {
                    self.start.clear_recents();
                }
            }
            Page::Updates => {
                ui.heading("Updates");
                ui.label(concat!("Version ", env!("CARGO_PKG_VERSION")));
                if p.offline {
                    ui.label("No checks while Work offline (Settings > Network) is on.");
                }
                let mut on = self.updater.auto_check();
                if ui
                    .checkbox(&mut on, "Check for updates automatically")
                    .changed()
                {
                    self.updater.set_auto_check(on);
                }
                let note = if cfg!(target_arch = "wasm32") {
                    "Asks this web page's own server whether a newer build was published. \
                     Off: no such requests; reload the page to get a new version."
                } else {
                    "Nothing is installed until you accept. Only stable releases are offered."
                };
                ui.label(RichText::new(note).weak());
            }
            Page::Network => {
                ui.heading("Network");
                ui.checkbox(&mut p.offline, "Work offline: contact no server");
                ui.label(
                    RichText::new(if p.offline {
                        "On. Update checks, cloud sync and Ask Claude are all blocked."
                    } else {
                        "Off. AVIDES contacts only the addresses below, and there is no telemetry."
                    })
                    .weak(),
                );
                ui.add_space(8.0);
                egui::Grid::new("net-hosts")
                    .num_columns(2)
                    .spacing([16.0, 8.0])
                    .striped(true)
                    .show(ui, |ui| {
                        for (host, when) in hosts() {
                            ui.monospace(host);
                            ui.label(when);
                            ui.end_row();
                        }
                    });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "Links you click open in your own browser. External analysis tools are \
                         separate programs and are not covered by this switch.",
                    )
                    .weak(),
                );
            }
            Page::Sync => {
                ui.heading("Cloud sync");
                ui.label("Keep projects in step across devices. Off by default and end-to-end encrypted.");
                if ui.button("Open sync settings").clicked() {
                    self.sync.open = true;
                }
            }
            Page::Shortcuts => {
                ui.heading("Keyboard shortcuts");
                egui::Grid::new("shortcuts")
                    .num_columns(2)
                    .spacing([24.0, 6.0])
                    .show(ui, |ui| {
                        for (k, d) in SHORTCUTS {
                            ui.label(RichText::new(*k).monospace());
                            ui.label(*d);
                            ui.end_row();
                        }
                    });
                ui.add_space(6.0);
                if ui.button("Open the command palette").clicked() {
                    self.palette = palette::open();
                }
            }
        }
        if p != before {
            prefs::set(p);
        }
    }

    fn apply_access(&mut self, ctx: &egui::Context, before: theme::Access, a: theme::Access) {
        if a != before {
            self.commit_appearance(ctx, a);
        }
    }

    /// Desktop autosave: write the project file again when it changed since the last write.
    pub(super) fn autosave_tick(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let p = prefs::get();
            let now = ctx.input(|i| i.time);
            if !p.autosave
                || self.policy.read_only
                || self.path_text.is_empty()
                || self.invalid.is_some()
                || now - self.settings.last_autosave < p.autosave_mins as f64 * 60.0
            {
                return;
            }
            self.settings.last_autosave = now;
            if let Ok(t) = self.project_toml() {
                if t != self.settings.last_text {
                    if !self.settings.last_text.is_empty() {
                        let path = std::path::PathBuf::from(self.path_text.clone());
                        if std::fs::write(&path, &t).is_ok() {
                            self.mark_saved();
                            self.say(format!("Autosaved {}", path.display()));
                        }
                    }
                    self.settings.last_text = t;
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = ctx;
    }
}
