//! Update prompt, in the style of consumer software: checks GitHub Releases in the background (at
//! startup and every few hours), shows what changed since the running version grouped as Added,
//! Changed and Fixed, the download size and how long the update should take, a live progress bar
//! with time remaining, and a "what's new" card after the restart. Nothing is installed unless the
//! user accepts.
use crate::{controls, theme};
use acd_update as up;
use acd_update::notes::{self, Notes};
use eframe::egui;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How often a running app looks for a new release again.
const RECHECK: Duration = Duration::from_secs(6 * 3600);
/// Bullets shown per section before "Show all".
const SHOWN: usize = 4;

enum Msg {
    Found(Vec<up::Release>),
    Progress(u64, u64),
    Ready(std::path::PathBuf, up::Kind),
    Failed(String),
}

#[derive(Default)]
pub struct Updater {
    rx: Option<Receiver<Msg>>,
    /// Newer releases, newest first.
    releases: Vec<up::Release>,
    notes: Notes,
    /// (done, total) bytes and when the download started.
    progress: Option<(u64, u64)>,
    started: Option<Instant>,
    cancel: Arc<AtomicBool>,
    ready: Option<(std::path::PathBuf, up::Kind)>,
    error: Option<String>,
    /// The dialog is closed; a small card in the corner remains.
    dismissed: bool,
    settings: Option<up::Settings>,
    expanded: HashSet<String>,
    next_check: Option<Instant>,
    checking: bool,
    /// "What's new" after an update was installed.
    whats_new: Option<(String, Notes)>,
    kind: Option<up::Kind>,
    /// ACD_UPDATE_AUTO: accept, install and exit by themselves (end-to-end test).
    auto: bool,
}

fn spawn_check(tx: std::sync::mpsc::Sender<Msg>, skipped: Option<String>) {
    std::thread::spawn(move || {
        if let Ok(l) = up::check_all(env!("CARGO_PKG_VERSION")) {
            let l: Vec<_> = l
                .into_iter()
                .filter(|r| skipped.as_deref() != Some(&r.tag_name))
                .collect();
            if !l.is_empty() {
                let _ = tx.send(Msg::Found(l));
            }
        }
    });
}

/// Test hook: `ACD_UI_FAKE_UPDATE=1` shows a sample update (for screenshots and self-tests);
/// `ACD_UI_FAKE_UPDATE=0.4` shows it mid-download at 40 %.
fn fake_update() -> Option<(Vec<up::Release>, Option<f32>)> {
    let v = std::env::var("ACD_UI_FAKE_UPDATE").ok()?;
    let mk = |tag: &str, date: &str, body: &str, mb: u64| up::Release {
        tag_name: tag.into(),
        name: None,
        body: Some(body.into()),
        published_at: Some(format!("{date}T12:00:00Z")),
        html_url: format!("https://github.com/{}/releases/tag/{tag}", up::REPO),
        assets: [
            "-windows-x64.msi",
            "-windows-x64.zip",
            "-macos-arm64.dmg",
            "-macos-x64.dmg",
            "SHA256SUMS.txt",
        ]
        .iter()
        .map(|s| up::Asset {
            name: format!("acd-{tag}{s}"),
            browser_download_url: String::new(),
            size: mb * 1_000_000,
        })
        .collect(),
        draft: false,
        prerelease: false,
    };
    let l = vec![
        mk("v9.1.0", "2027-01-20", "v9.1.0 adds saved design snapshots and makes large trade studies noticeably faster.\n\n### Added\n- Design snapshots: save the current design under a name and compare it with any later change. Shown in the Versions tab.\n- Export the Pareto front as a CSV file from the Trade study tab.\n- A guided tour for new users on first launch.\n- Keyboard shortcut Ctrl+Shift+P opens the command palette on every tab.\n- Dark and light theme follow the system setting.\n- Report section for propeller noise.\n\n### Changed\n- Trade studies run about twice as fast on machines with many cores.\n- The Tools tab remembers the path of each external solver.\n\n### Fixed\n- Fixed a crash when opening a project with an empty [mdo] table.\n- Fixed the constraint diagram label overlap on small windows.\n", 186),
        mk("v9.0.1", "2027-01-12", "v9.0.1 fixes two report problems.\n\n### Fixed\n- The HTML report no longer drops the mass table when a component weight is zero.\n- Units in the cost table now follow the unit setting.\n", 184),
    ];
    let p = v
        .parse::<f32>()
        .ok()
        .filter(|p| (0.0..1.0).contains(p) && v != "1");
    Some((l, p))
}

impl Updater {
    /// Start the startup check unless the user opted out (or `skip`, e.g. in CI self-tests).
    pub fn start(skip: bool) -> Self {
        let mut settings = up::Settings::load();
        let mut u = Self::default();
        up::log_event(&format!("started {}", env!("CARGO_PKG_VERSION")));
        // After an update: show what is new once.
        if let Some(w) = settings.whats_new.clone() {
            match (
                up::parse_version(&w.tag),
                up::parse_version(env!("CARGO_PKG_VERSION")),
            ) {
                (Some(a), Some(b)) if b >= a => {
                    up::log_event(&format!("whats_new {}", w.tag));
                    u.whats_new = Some((w.tag, notes::parse(&w.body)));
                    settings.whats_new = None;
                    settings.save();
                }
                _ => {}
            }
        }
        u.settings = Some(settings.clone());
        u.cancel = Arc::new(AtomicBool::new(false));
        if let Some((l, prog)) = fake_update() {
            u.notes = notes::merge(&l.iter().map(|r| r.parsed_notes()).collect::<Vec<_>>());
            u.releases = l;
            u.kind = Some(up::Kind::Msi);
            if let Some(p) = prog {
                u.progress = Some(((p * 186e6) as u64, 186_000_000));
                u.started = Some(Instant::now() - Duration::from_secs(20));
            }
            return u;
        }
        // Test hook for the end-to-end update test: take the update without clicking.
        u.auto = std::env::var_os("ACD_UPDATE_AUTO").is_some();
        let skip = skip && !u.auto;
        if skip || !settings.check_on_startup || cfg!(not(any(windows, target_os = "macos"))) {
            u.dismissed = true;
            return u;
        }
        let (tx, rx) = channel();
        u.rx = Some(rx);
        u.next_check = Some(Instant::now() + RECHECK);
        spawn_check(tx, settings.skipped);
        u
    }

    fn latest(&self) -> Option<&up::Release> {
        self.releases.first()
    }

    fn install_kind(&mut self) -> up::Kind {
        *self.kind.get_or_insert_with(|| {
            std::env::current_exe()
                .map(|e| up::install_kind(&e))
                .unwrap_or(up::Kind::Zip)
        })
    }

    fn accept(&mut self) {
        let Some(rel) = self.latest().cloned() else {
            return;
        };
        let kind = self.install_kind();
        // Keep the notes so the next start can say what changed.
        let mut s = self.settings.clone().unwrap_or_default();
        s.whats_new = Some(up::WhatsNew {
            tag: rel.tag_name.clone(),
            body: notes::to_markdown(&self.notes),
        });
        s.save();
        self.settings = Some(s);
        self.cancel.store(false, Ordering::Relaxed);
        let cancel = self.cancel.clone();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.progress = Some((0, 0));
        self.started = Some(Instant::now());
        std::thread::spawn(move || {
            let t2 = tx.clone();
            match up::download_verified_cancel(
                &rel,
                kind,
                &up::download_dir(),
                &mut |d, t| {
                    let _ = t2.send(Msg::Progress(d, t));
                },
                &cancel,
            ) {
                Ok(p) => tx.send(Msg::Ready(p, kind)),
                Err(e) => tx.send(Msg::Failed(e.to_string())),
            }
            .ok();
        });
    }

    /// Bytes per second so far, once at least a moment of data exists.
    fn rate(&self) -> Option<f64> {
        let (d, _) = self.progress?;
        let t = self.started?.elapsed().as_secs_f64();
        (t > 0.8 && d > 0).then(|| d as f64 / t)
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let mut take = false;
        if let Some(rx) = &self.rx {
            while let Ok(m) = rx.try_recv() {
                match m {
                    Msg::Found(l) => {
                        self.checking = false;
                        if self.releases.first().map(|r| &r.tag_name)
                            != l.first().map(|r| &r.tag_name)
                        {
                            // A newer release than the one the user already saw: show it again.
                            self.dismissed = false;
                        }
                        self.notes =
                            notes::merge(&l.iter().map(|r| r.parsed_notes()).collect::<Vec<_>>());
                        up::log_event(&format!(
                            "found {}",
                            l.first().map(|r| r.tag_name.as_str()).unwrap_or("")
                        ));
                        self.releases = l;
                        take = self.auto;
                    }
                    Msg::Progress(d, t) => self.progress = Some((d, t)),
                    Msg::Ready(p, k) => {
                        up::log_event("verified");
                        if self.auto {
                            up::log_event("applying");
                            match up::apply(k, &p) {
                                Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                                Err(e) => up::log_event(&format!("apply failed: {e}")),
                            }
                        }
                        self.progress = None;
                        self.ready = Some((p, k));
                        self.dismissed = false;
                    }
                    Msg::Failed(e) => {
                        up::log_event(&format!("failed: {e}"));
                        self.progress = None;
                        self.error = Some(e);
                        self.dismissed = false;
                    }
                }
            }
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if take {
            self.accept();
        }
        // Look again every few hours while the app stays open.
        let due = self.next_check.is_some_and(|t| Instant::now() >= t);
        let idle = self.progress.is_none() && self.ready.is_none() && !self.checking;
        if due && idle && self.settings.as_ref().is_none_or(|s| s.check_on_startup) {
            let (tx, rx) = channel();
            self.rx = Some(rx);
            self.checking = true;
            self.next_check = Some(Instant::now() + RECHECK);
            spawn_check(tx, self.settings.as_ref().and_then(|s| s.skipped.clone()));
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        self.poll(ctx);
        self.show_whats_new(ctx);
        if self.latest().is_none() {
            return;
        }
        if self.dismissed {
            self.show_toast(ctx);
        } else {
            self.show_dialog(ctx);
        }
    }

    fn show_whats_new(&mut self, ctx: &egui::Context) {
        let Some((tag, n)) = self.whats_new.clone() else {
            return;
        };
        let mut open = true;
        let mut done = false;
        egui::Window::new(format!("AVIDES updated to {}", tag.trim_start_matches('v')))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.colored_label(
                    theme::pal(ctx).good,
                    "The update was installed and verified.",
                );
                ui.add_space(4.0);
                self.render_notes(ui, &n);
                ui.add_space(8.0);
                if controls::button(ui, "Got it", controls::Kind::Primary).clicked() {
                    done = true;
                }
            });
        if !open || done || self.auto {
            self.whats_new = None;
            if self.auto {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Header numbers: size, time estimate.
    fn facts(&mut self) -> (Option<u64>, f64, bool) {
        let kind = self.install_kind();
        let size = self.latest().and_then(|r| r.download_size(kind));
        let measured = self.rate();
        let rate = measured.unwrap_or(notes::ASSUMED_BYTES_PER_SEC);
        (
            size,
            notes::total_secs(size.unwrap_or(0), rate, kind),
            measured.is_some(),
        )
    }

    fn render_notes(&mut self, ui: &mut egui::Ui, n: &Notes) {
        let p = theme::pal(ui.ctx());
        if !n.headline.is_empty() {
            ui.label(egui::RichText::new(&n.headline).size(14.0));
            ui.add_space(6.0);
        }
        if n.sections.is_empty() {
            return;
        }
        egui::ScrollArea::vertical()
            .max_height(300.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for s in &n.sections {
                    let col = match s.title.as_str() {
                        "Added" => p.good,
                        "Changed" => p.accent,
                        "Fixed" => p.warn,
                        _ => p.dim,
                    };
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(&s.title).strong().color(col));
                        controls::badge(ui, &s.items.len().to_string(), col);
                    });
                    let all = self.expanded.contains(&s.title);
                    let shown = if all {
                        s.items.len()
                    } else {
                        SHOWN.min(s.items.len())
                    };
                    for c in &s.items[..shown] {
                        ui.horizontal_top(|ui| {
                            ui.label(egui::RichText::new("•").color(col));
                            let r = ui.add(egui::Label::new(&c.summary).wrap());
                            if c.full.chars().count() > c.summary.chars().count() + 1 {
                                r.on_hover_text(&c.full);
                            }
                        });
                    }
                    if s.items.len() > SHOWN {
                        let t = if all {
                            "Show fewer".to_string()
                        } else {
                            format!("Show all {}", s.items.len())
                        };
                        if ui.link(t).clicked() {
                            if all {
                                self.expanded.remove(&s.title);
                            } else {
                                self.expanded.insert(s.title.clone());
                            }
                        }
                    }
                    ui.add_space(6.0);
                }
            });
    }

    fn show_dialog(&mut self, ctx: &egui::Context) {
        let Some(rel) = self.latest().cloned() else {
            return;
        };
        let p = theme::pal(ctx);
        let kind = self.install_kind();
        let (size, total, measured) = self.facts();
        let behind = self.releases.len();
        let n = self.notes.clone();
        let mut open = true;
        let mut hide = false;
        egui::Window::new("Software update")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(540.0)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(format!("AVIDES {} is available", rel.tag_name.trim_start_matches('v')))
                        .size(20.0)
                        .strong(),
                );
                let date = rel.published_at.as_deref().map(|d| d.chars().take(10).collect::<String>());
                ui.label(
                    egui::RichText::new(format!(
                        "You have {}{}{}",
                        env!("CARGO_PKG_VERSION"),
                        date.map(|d| format!(" · released {d}")).unwrap_or_default(),
                        if behind > 1 {
                            format!(" · {behind} releases since yours")
                        } else {
                            String::new()
                        },
                    ))
                    .color(p.dim),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if let Some(sz) = size {
                        controls::badge(ui, &format!("Download {}", notes::fmt_size(sz)), p.accent);
                    }
                    controls::badge(
                        ui,
                        &format!(
                            "{}{}",
                            if self.ready.is_some() { "Install " } else { "Takes " },
                            if self.ready.is_some() {
                                notes::fmt_duration(notes::install_secs(kind))
                            } else {
                                notes::fmt_duration(total)
                            }
                        ),
                        p.accent,
                    );
                    controls::badge(ui, "SHA-256 verified before install", p.good);
                });
                ui.add_space(8.0);
                self.render_notes(ui, &n);
                if behind > 1 {
                    egui::CollapsingHeader::new("Releases included").show(ui, |ui| {
                        for r in &self.releases {
                            let h = r.parsed_notes().headline;
                            ui.label(format!(
                                "{}  {}",
                                r.tag_name,
                                if h.is_empty() { "(no summary)".into() } else { h }
                            ));
                        }
                    });
                }
                ui.hyperlink_to("Full release notes on GitHub", &rel.html_url);
                ui.add_space(6.0);
                if let Some(e) = &self.error {
                    ui.colored_label(p.bad, e);
                    ui.add_space(4.0);
                }
                if let Some((d, t)) = self.progress {
                    let f = if t > 0 { d as f32 / t as f32 } else { 0.0 };
                    let left = match (self.rate(), t) {
                        (Some(r), t) if t > 0 => {
                            Some((t.saturating_sub(d)) as f64 / r + 3.0 + notes::install_secs(kind))
                        }
                        _ => None,
                    };
                    ui.add(egui::ProgressBar::new(f).animate(true).text(format!(
                        "{} of {}  ·  {}",
                        notes::fmt_size(d),
                        notes::fmt_size(t),
                        left.map_or("estimating time…".to_string(), |l| format!(
                            "{} left",
                            notes::fmt_duration(l)
                        ))
                    )));
                    if let Some(r) = self.rate() {
                        ui.label(
                            egui::RichText::new(format!("{:.1} MB/s", r / 1e6)).small().color(p.dim),
                        );
                    }
                    ui.horizontal(|ui| {
                        if controls::button(ui, "Keep working", controls::Kind::Secondary).clicked() {
                            hide = true;
                        }
                        if controls::button(ui, "Cancel", controls::Kind::Ghost).clicked() {
                            self.cancel.store(true, Ordering::Relaxed);
                        }
                    });
                } else if let Some((pk, k)) = self.ready.clone() {
                    ui.label(format!(
                        "Downloaded and verified. AVIDES will close, install the update{} and reopen. Save your work first.",
                        if k == up::Kind::Msi { " (Windows asks for administrator approval once)" } else { "" }
                    ));
                    ui.horizontal(|ui| {
                        if controls::button(ui, "Restart and install", controls::Kind::Primary).clicked() {
                            match up::apply(k, &pk) {
                                Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                                Err(e) => self.error = Some(e.to_string()),
                            }
                        }
                        if controls::button(ui, "Install when I quit later", controls::Kind::Ghost).clicked() {
                            hide = true;
                        }
                    });
                } else {
                    ui.label(
                        egui::RichText::new(format!(
                            "{}. Your projects are not touched.{}",
                            if measured {
                                format!("About {} in total", notes::fmt_duration(total).trim_start_matches("about "))
                            } else {
                                format!(
                                    "Estimated {} on a typical connection (download, check, install)",
                                    notes::fmt_duration(total).trim_start_matches("about ")
                                )
                            },
                            if kind == up::Kind::Msi { " Windows asks for administrator approval once." } else { "" }
                        ))
                        .small()
                        .color(p.dim),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if controls::button(ui, "Update now", controls::Kind::Primary).clicked() {
                            self.error = None;
                            self.accept();
                        }
                        if controls::button(ui, "Remind me later", controls::Kind::Secondary).clicked() {
                            hide = true;
                        }
                        if controls::button(ui, "Skip this version", controls::Kind::Ghost).clicked() {
                            let mut s = self.settings.clone().unwrap_or_default();
                            s.skipped = Some(rel.tag_name.clone());
                            s.save();
                            self.settings = Some(s);
                            self.releases.clear();
                        }
                    });
                }
                ui.add_space(4.0);
                let mut on = self.settings.as_ref().map(|s| s.check_on_startup).unwrap_or(true);
                if ui.checkbox(&mut on, "Check for updates automatically").changed() {
                    let mut s = self.settings.clone().unwrap_or_default();
                    s.check_on_startup = on;
                    s.save();
                    self.settings = Some(s);
                }
            });
        if !open || hide {
            self.dismissed = true;
        }
    }

    /// A small card in the bottom-right corner while the dialog is closed.
    fn show_toast(&mut self, ctx: &egui::Context) {
        let Some(rel) = self.latest().cloned() else {
            return;
        };
        let p = theme::pal(ctx);
        let mut reopen = false;
        egui::Area::new(egui::Id::new("update-toast"))
            .anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -16.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                theme::card_frame(ctx).show(ui, |ui| {
                    ui.set_max_width(280.0);
                    if let Some((d, t)) = self.progress {
                        let f = if t > 0 { d as f32 / t as f32 } else { 0.0 };
                        ui.label(egui::RichText::new("Downloading update…").strong());
                        ui.add(egui::ProgressBar::new(f).desired_height(6.0));
                    } else if self.ready.is_some() {
                        ui.label(
                            egui::RichText::new("Update ready to install")
                                .strong()
                                .color(p.good),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new(format!(
                                "Update {} available",
                                rel.tag_name.trim_start_matches('v')
                            ))
                            .strong(),
                        );
                    }
                    if controls::button(ui, "View", controls::Kind::Secondary).clicked() {
                        reopen = true;
                    }
                });
            });
        if reopen {
            self.dismissed = false;
        }
    }
}
