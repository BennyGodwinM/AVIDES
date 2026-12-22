//! Browser build: there is no installer, but a new deploy must still reach people who keep the
//! tab (or the home-screen app) open for days. Every build publishes `version.json` next to the
//! page (build id plus what changed). The app fetches it at start and every ten minutes, and when
//! the build id differs from the one compiled in it offers a reload with the notes. The reload clears the offline cache first, otherwise the service worker
//! would serve the old files once more.
use crate::{controls, notes, theme};
use eframe::egui;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use wasm_bindgen::prelude::*;

/// Build id stamped by tools/build-web.sh (`ACD_BUILD`); "dev" for local builds, which never prompt.
const BUILD: &str = match option_env!("ACD_BUILD") {
    Some(b) => b,
    None => "dev",
};
/// Seconds between checks while the app stays open.
const RECHECK: f64 = 600.0;
/// localStorage key: "off" means never request `version.json`.
const CHECK_KEY: &str = "avides.update_check";

#[wasm_bindgen]
extern "C" {
    /// Defined in index.html: unregister the service worker, drop its caches, reload the page.
    #[wasm_bindgen(js_namespace = window, js_name = avidesReload)]
    fn avides_reload();
}

#[derive(serde::Deserialize, Clone)]
struct Remote {
    build: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    notes: String,
}

#[derive(Default)]
pub struct Updater {
    slot: Rc<RefCell<Option<Remote>>>,
    found: Option<(Remote, notes::Notes)>,
    dismissed: bool,
    next: f64,
    expanded: HashSet<String>,
    /// Test hook (`?fake_update=1` in the page URL): act as if a newer build exists.
    fake: bool,
    /// Test hook (`?update_poll=5`): seconds between checks instead of ten minutes.
    poll: f64,
    /// The user turned the version check off: no `version.json` requests at all.
    off: bool,
}

fn fetch_remote(slot: Rc<RefCell<Option<Remote>>>) {
    wasm_bindgen_futures::spawn_local(async move {
        let Some(win) = web_sys::window() else { return };
        let init = web_sys::RequestInit::new();
        init.set_cache(web_sys::RequestCache::NoStore);
        let url = format!("version.json?t={}", now_ms());
        let Ok(resp) =
            wasm_bindgen_futures::JsFuture::from(win.fetch_with_str_and_init(&url, &init)).await
        else {
            return;
        };
        let Ok(resp) = resp.dyn_into::<web_sys::Response>() else {
            return;
        };
        if !resp.ok() {
            return;
        }
        let Ok(p) = resp.text() else { return };
        let Ok(t) = wasm_bindgen_futures::JsFuture::from(p).await else {
            return;
        };
        if let Some(r) = t
            .as_string()
            .and_then(|t| serde_json::from_str::<Remote>(&t).ok())
        {
            *slot.borrow_mut() = Some(r);
        }
    });
}

fn now_ms() -> u64 {
    // Cache-buster only; second resolution is plenty.
    web_sys::window()
        .and_then(|w| w.performance())
        .map(|p| p.time_origin() as u64 + p.now() as u64)
        .unwrap_or(0)
}

impl Updater {
    pub fn start(_skip: bool) -> Self {
        let q = web_sys::window()
            .and_then(|w| w.location().search().ok())
            .unwrap_or_default();
        let poll = q
            .split(['?', '&'])
            .find_map(|kv| kv.strip_prefix("update_poll="))
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(RECHECK);
        Updater {
            fake: q.contains("fake_update=1"),
            poll,
            off: crate::plat::web::local_get(CHECK_KEY).as_deref() == Some("off"),
            ..Default::default()
        }
    }

    pub fn auto_check(&self) -> bool {
        !self.off
    }

    pub fn set_auto_check(&mut self, on: bool) {
        self.off = !on;
        self.next = 0.0;
        crate::plat::web::local_set(CHECK_KEY, if on { "on" } else { "off" });
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        if self.fake && self.found.is_none() {
            let r = Remote {
                build: "fake".into(),
                version: "9.9.9".into(),
                notes: "A new version of the web app is ready.\n\n### Added\n- Design snapshots you can compare.\n- Export the Pareto front as CSV.\n\n### Fixed\n- A crash on empty projects.\n".into(),
            };
            *self.slot.borrow_mut() = Some(r);
        }
        if BUILD != "dev" || self.fake {
            if now >= self.next && !self.fake && !self.off && !acd_core::net::offline() {
                self.next = now + self.poll;
                fetch_remote(self.slot.clone());
            }
            if self.found.is_none() {
                if let Some(r) = self.slot.borrow_mut().take() {
                    if r.build != BUILD {
                        let n = notes::parse(&r.notes);
                        self.found = Some((r, n));
                    }
                }
            } else if let Some(r) = self.slot.borrow_mut().take() {
                // A still newer deploy while the prompt is up: refresh it.
                if self.found.as_ref().is_some_and(|(f, _)| f.build != r.build) && r.build != BUILD
                {
                    self.dismissed = false;
                    let n = notes::parse(&r.notes);
                    self.found = Some((r, n));
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(self.poll.min(30.0)));
        }
        let Some((r, n)) = self.found.clone() else {
            return;
        };
        let p = theme::pal(ctx);
        if self.dismissed {
            egui::Area::new(egui::Id::new("web-update-toast"))
                .anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -16.0])
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    theme::card_frame(ctx).show(ui, |ui| {
                        ui.label(egui::RichText::new("New version available").strong());
                        if controls::button(ui, "View", controls::Kind::Secondary).clicked() {
                            self.dismissed = false;
                        }
                    });
                });
            return;
        }
        let mut open = true;
        let mut later = false;
        egui::Window::new("Software update")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(480.0)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("A new version of AVIDES is available")
                        .size(20.0)
                        .strong(),
                );
                if !r.version.is_empty() {
                    ui.label(egui::RichText::new(format!("Latest: {}", r.version)).color(p.dim));
                }
                ui.add_space(6.0);
                controls::badge(ui, "Reloading takes a few seconds", p.accent);
                ui.add_space(6.0);
                crate::updater_view::render_notes(ui, &n, &mut self.expanded);
                ui.label(
                    egui::RichText::new(
                        "Download or save your project first: reloading closes the current design.",
                    )
                    .small()
                    .color(p.dim),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if controls::button(ui, "Reload now", controls::Kind::Primary).clicked() {
                        avides_reload();
                    }
                    if controls::button(ui, "Later", controls::Kind::Secondary).clicked() {
                        later = true;
                    }
                });
            });
        if !open || later {
            self.dismissed = true;
        }
    }
}
