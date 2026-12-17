//! Browser sync. No folder exists in a browser, so this works on whole projects: pair the browser with a
//! one-time code, see the projects the server holds, open one, or save the open project. The same
//! `/v1/items` protocol as the desktop, over `fetch` (CORS is enabled on the hosted server).
//!
//! The device token is kept in this browser's localStorage (never in a project file). Content that the
//! desktop encrypted cannot be opened here and is said so.
use crate::controls::{self, FieldState, Kind};
use crate::plat::web::{local_get, local_set, Inbox};
use crate::sync_web_core as core;
use crate::theme;
use eframe::egui::{self, RichText};
use std::sync::{Arc, Mutex};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

const K_SERVER: &str = "avides.sync.server";
const K_TOKEN: &str = "avides.sync.token";
const K_ENCRYPT: &str = "avides.sync.encrypt";

enum Msg {
    Paired(String),
    Projects(Vec<core::Item>),
    Opened(String, String),
    Saved(String),
    Failed(String),
}

type Mailbox = Arc<Mutex<Vec<Msg>>>;

pub struct State {
    pub open: bool,
    server: String,
    token: String,
    device: String,
    pair_code: String,
    items: Vec<core::Item>,
    note: Option<(bool, String)>,
    busy: bool,
    mailbox: Mailbox,
    loaded_once: bool,
    /// Server name of the project opened from the list, so Save updates that item (not a new one).
    opened: Option<String>,
    /// Encrypt on save and open encrypted projects. Only the switch is remembered; the passphrase never is.
    encrypt: bool,
    passphrase: String,
    show_pass: bool,
}

impl Default for State {
    fn default() -> Self {
        State {
            open: false,
            server: local_get(K_SERVER).unwrap_or_else(|| core::DEFAULT_SERVER_URL.into()),
            token: local_get(K_TOKEN).unwrap_or_default(),
            device: "browser".into(),
            pair_code: String::new(),
            items: Vec::new(),
            note: None,
            busy: false,
            mailbox: Default::default(),
            loaded_once: false,
            opened: None,
            encrypt: local_get(K_ENCRYPT).as_deref() == Some("1"),
            passphrase: String::new(),
            show_pass: false,
        }
    }
}

impl State {
    /// Screenshot aid, same as the desktop page.
    pub fn auto_run(&mut self, _ctx: &egui::Context, _what: &str) {
        self.open = true;
    }
}

/// One HTTP call with `fetch`: (status, body). Status 0 means the request never got an answer.
async fn http(method: &str, url: &str, token: Option<&str>, body: Option<String>) -> (u16, String) {
    let Some(window) = web_sys::window() else {
        return (0, String::new());
    };
    let opts = web_sys::RequestInit::new();
    opts.set_method(method);
    opts.set_mode(web_sys::RequestMode::Cors);
    if let Some(b) = body {
        opts.set_body(&wasm_bindgen::JsValue::from_str(&b));
    }
    let headers = web_sys::Headers::new().unwrap();
    let _ = headers.set("Content-Type", "application/json");
    if let Some(t) = token {
        let _ = headers.set("Authorization", &format!("Bearer {t}"));
    }
    opts.set_headers(&headers);
    let Ok(req) = web_sys::Request::new_with_str_and_init(url, &opts) else {
        return (0, String::new());
    };
    let Ok(resp) = JsFuture::from(window.fetch_with_request(&req)).await else {
        return (0, String::new());
    };
    let Ok(resp) = resp.dyn_into::<web_sys::Response>() else {
        return (0, String::new());
    };
    let status = resp.status();
    let text = match resp.text() {
        Ok(p) => JsFuture::from(p)
            .await
            .ok()
            .and_then(|v| v.as_string())
            .unwrap_or_default(),
        Err(_) => String::new(),
    };
    (status, text)
}

fn today() -> String {
    let d = js_sys::Date::new_0();
    format!(
        "{:04}-{:02}-{:02}",
        d.get_utc_full_year(),
        d.get_utc_month() + 1,
        d.get_utc_date()
    )
}

fn run(st: &mut State, ctx: &egui::Context, job: impl std::future::Future<Output = Msg> + 'static) {
    st.busy = true;
    st.note = None;
    let (mb, ctx) = (st.mailbox.clone(), ctx.clone());
    wasm_bindgen_futures::spawn_local(async move {
        let m = job.await;
        mb.lock().unwrap().push(m);
        ctx.request_repaint();
    });
}

fn base(st: &State) -> String {
    st.server.trim().trim_end_matches('/').to_string()
}

fn refresh(st: &mut State, ctx: &egui::Context) {
    let (url, tok) = (format!("{}/v1/items?since=0", base(st)), st.token.clone());
    run(st, ctx, async move {
        let (s, b) = http("GET", &url, Some(&tok), None).await;
        if s != 200 {
            return Msg::Failed(core::explain(s, &b));
        }
        match core::parse_projects(&b) {
            Ok(v) => Msg::Projects(v),
            Err(e) => Msg::Failed(e),
        }
    });
}

fn pair(st: &mut State, ctx: &egui::Context) {
    let code = st.pair_code.trim().to_string();
    if code.is_empty() {
        st.note = Some((false, "Type the pairing code first.".into()));
        return;
    }
    let url = format!("{}/v1/pair/claim", base(st));
    let body = serde_json::json!({ "code": code, "label": st.device }).to_string();
    run(st, ctx, async move {
        let (s, b) = http("POST", &url, None, Some(body)).await;
        if s != 200 {
            return Msg::Failed(core::explain(s, &b));
        }
        match serde_json::from_str::<serde_json::Value>(&b)
            .ok()
            .and_then(|v| v["token"].as_str().map(str::to_string))
        {
            Some(t) => Msg::Paired(t),
            None => Msg::Failed("The server's answer had no token.".into()),
        }
    });
}

fn open_item(st: &mut State, ctx: &egui::Context, item: &core::Item) {
    let url = format!("{}/v1/items/{}", base(st), item.id);
    let (tok, name) = (st.token.clone(), item.name.clone());
    let pass = if st.encrypt {
        st.passphrase.clone()
    } else {
        String::new()
    };
    run(st, ctx, async move {
        let (s, b) = http("GET", &url, Some(&tok), None).await;
        if s != 200 {
            return Msg::Failed(core::explain(s, &b));
        }
        match core::parse_content(&b).and_then(|c| core::unseal(&c, &pass)) {
            Ok(c) => Msg::Opened(name, c),
            Err(e) => Msg::Failed(e),
        }
    });
}

/// Save the open project: update the server's project of the same name, or make a new one. If the server
/// has moved on since the list was fetched, the browser's copy is saved beside it as a conflict copy.
fn save(st: &mut State, ctx: &egui::Context, name: String, text: String) {
    let text = if st.encrypt {
        match core::seal(&text, &st.passphrase) {
            Ok(t) => t,
            Err(e) => {
                st.note = Some((false, e));
                return;
            }
        }
    } else {
        text
    };
    let b = base(st);
    let tok = st.token.clone();
    let existing = st.items.iter().find(|i| i.name == name).cloned();
    run(st, ctx, async move {
        let put = |id: String, nm: String, base_rev: Option<u64>, content: String| {
            let (url, tok) = (format!("{b}/v1/items/{id}"), tok.clone());
            async move {
                http(
                    "PUT",
                    &url,
                    Some(&tok),
                    Some(core::put_body(&nm, base_rev, &content)),
                )
                .await
            }
        };
        let fresh = || core::new_id(js_sys::Math::random);
        let (s, body) = match &existing {
            Some(i) => put(i.id.clone(), name.clone(), Some(i.revision), text.clone()).await,
            None => put(fresh(), name.clone(), None, text.clone()).await,
        };
        match s {
            200 => Msg::Saved(format!("Saved \"{name}\" to the server.")),
            409 => {
                let cn = core::conflict_name(&name, &today());
                let (s2, b2) = put(fresh(), cn.clone(), None, text).await;
                if s2 == 200 {
                    Msg::Saved(format!(
                        "The server's \"{name}\" changed since you opened it, so your version was saved beside it as \"{cn}\"."
                    ))
                } else {
                    Msg::Failed(core::explain(s2, &b2))
                }
            }
            _ => Msg::Failed(core::explain(s, &body)),
        }
    });
}

/// `current` is the open project as (name, file text); only asked for when the window is open.
pub fn show(
    ctx: &egui::Context,
    st: &mut State,
    current: &dyn Fn() -> Option<(String, String)>,
    inbox: &Inbox,
) {
    if !st.open {
        return;
    }
    let msgs: Vec<Msg> = st.mailbox.lock().unwrap().drain(..).collect();
    for m in msgs {
        st.busy = false;
        match m {
            Msg::Paired(t) => {
                st.token = t;
                local_set(K_TOKEN, &st.token);
                local_set(K_SERVER, st.server.trim());
                st.pair_code.clear();
                st.note = Some((true, "Paired. This browser now has its own token.".into()));
                st.loaded_once = false;
            }
            Msg::Projects(v) => st.items = v,
            Msg::Opened(name, content) => {
                inbox
                    .lock()
                    .unwrap()
                    .push((format!("{name}.avides"), content.into_bytes()));
                st.note = Some((true, format!("Opened \"{name}\".")));
                st.opened = Some(name);
            }
            Msg::Saved(s) => {
                refresh(st, ctx);
                st.note = Some((true, s));
            }
            Msg::Failed(e) => st.note = Some((false, e)),
        }
    }
    if !st.token.is_empty() && !st.loaded_once && !st.busy {
        st.loaded_once = true;
        refresh(st, ctx);
    }
    let p = theme::pal(ctx);
    let mut open = true;
    let max_w = (ctx.content_rect().width() - 24.0).clamp(280.0, 460.0);
    egui::Window::new("Sync")
        .open(&mut open)
        .anchor(egui::Align2::RIGHT_TOP, [-12.0, 56.0])
        .collapsible(false)
        .resizable(false)
        .default_width(max_w)
        .max_width(max_w)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 170.0).max(200.0))
                .show(ui, |ui| page(ctx, ui, st, p, current, inbox));
        });
    if !open {
        st.open = false;
    }
    if st.busy {
        ctx.request_repaint_after(std::time::Duration::from_millis(150));
    }
}

fn page(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    st: &mut State,
    p: theme::Pal,
    current: &dyn Fn() -> Option<(String, String)>,
    _inbox: &Inbox,
) {
    ui.set_max_width(ui.available_width());
    ui.label(RichText::new("Sync with a server").strong());
    ui.label(RichText::new("Nothing is uploaded unless you press Save to server").color(p.dim));
    ui.separator();
    if st.token.is_empty() {
        ui.label(RichText::new("Add this browser").strong());
        ui.label(
            RichText::new(
                "On a device that already syncs, press \"Add another device\" and type the code it shows here.",
            )
            .small()
            .color(p.dim),
        );
        ui.horizontal(|ui| {
            controls::field(ui, FieldState::Normal, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut st.pair_code)
                        .hint_text("ABCD-2345")
                        .frame(false)
                        .desired_width(150.0),
                )
            });
            ui.add_enabled_ui(!st.busy, |ui| {
                if controls::button(ui, "Pair this browser", Kind::Primary).clicked() {
                    pair(st, ctx);
                }
            });
            if st.busy {
                ui.spinner();
            }
        });
    } else {
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!st.busy, |ui| {
                if let Some((own_name, text)) = current() {
                    let name = st.opened.clone().unwrap_or(own_name);
                    if controls::button(ui, "Save to server", Kind::Primary)
                        .on_hover_text(format!("Save the open project \"{name}\""))
                        .clicked()
                    {
                        save(st, ctx, name, text);
                    }
                }
                if controls::button(ui, "Refresh", Kind::Secondary).clicked() {
                    refresh(st, ctx);
                }
                if controls::button(ui, "Forget this browser", Kind::Ghost)
                    .on_hover_text(
                        "Removes the token from this browser; the server keeps your projects",
                    )
                    .clicked()
                {
                    st.token.clear();
                    local_set(K_TOKEN, "");
                    st.items.clear();
                }
            });
            if st.busy {
                ui.spinner();
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if controls::switch(ui, &mut st.encrypt).changed() {
                local_set(K_ENCRYPT, if st.encrypt { "1" } else { "0" });
            }
            ui.label("Encrypt project content").on_hover_text(
                "Projects are encrypted in this browser before upload (Argon2id + XChaCha20-Poly1305), exactly like the desktop app.",
            );
        });
        if st.encrypt {
            ui.horizontal(|ui| {
                controls::field(ui, FieldState::Normal, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut st.passphrase)
                            .hint_text("passphrase (kept in memory only)")
                            .password(!st.show_pass)
                            .frame(false)
                            .desired_width(220.0),
                    )
                });
                if controls::button(ui, if st.show_pass { "Hide" } else { "Show" }, Kind::Ghost)
                    .clicked()
                {
                    st.show_pass = !st.show_pass;
                }
            });
            ui.label(
                RichText::new("Not saved anywhere: type it again after reloading the page. Lose it and encrypted projects cannot be recovered. Opening and saving take a moment (key derivation).")
                    .small()
                    .color(p.dim),
            );
        }
        ui.add_space(6.0);
        ui.label(RichText::new("Projects on the server").strong());
        if st.items.is_empty() && !st.busy {
            ui.label(RichText::new("No projects on the server yet.").color(p.dim));
        }
        let mut to_open = None;
        for i in &st.items {
            ui.horizontal(|ui| {
                ui.label(&i.name);
                ui.label(
                    RichText::new(format!("rev {}", i.revision))
                        .small()
                        .color(p.dim),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(!st.busy, |ui| {
                        if controls::button(ui, "Open", Kind::Secondary).clicked() {
                            to_open = Some(i.clone());
                        }
                    });
                });
            });
        }
        if let Some(i) = to_open {
            open_item(st, ctx, &i);
        }
    }
    match &st.note {
        Some((false, m)) => {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                controls::badge(ui, "Problem", p.bad);
                ui.label(RichText::new(m).color(p.bad));
            });
        }
        Some((true, m)) => {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                controls::badge(ui, "Done", p.good);
                ui.label(m);
            });
        }
        None => {}
    }
    ui.add_space(4.0);
    ui.label(
        RichText::new("The token is kept in this browser only (never in a project file).")
            .small()
            .color(p.dim),
    );
}
