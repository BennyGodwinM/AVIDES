//! "Ask Claude": the in-app assistant window. State, transcript and the settings page. The model
//! calls (assistant_net), the tools (assistant_app) and the project edits (assistant_edit) live
//! in their own files; this file is what the user sees.

use crate::assistant_net::Job;
use crate::assistant_store::{self as store, Prefs};
use crate::controls::{self, Kind};
use crate::theme;
use acd_assistant::retrieve::Index;
use acd_assistant::spend::{self, MODELS};
use acd_assistant::{Call, Session};
use acd_core::Project;
use eframe::egui::{self, text::LayoutJob, Color32, FontId, RichText, TextFormat};
use std::collections::VecDeque;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum ToolState {
    Running,
    Waiting,
    Done,
    Failed(String),
    Declined,
}

#[derive(Clone, Debug)]
pub struct ToolEntry {
    pub name: String,
    pub summary: String,
    pub state: ToolState,
    /// Id of the project edit this call made, for the Undo button.
    pub edit: Option<u64>,
}

#[derive(Clone, Debug)]
pub enum Entry {
    User(String),
    Assistant(String),
    Tool(ToolEntry),
    Notice(String),
    Error(String),
}

pub struct EditRec {
    pub id: u64,
    pub before: Project,
    pub undone: bool,
}

/// What the flow is waiting for before it can continue.
pub enum Waiting {
    /// The user must approve or decline this call.
    Approval { call: Call, entry: usize },
    /// A report is being written; the result is returned when the Report tab is idle again.
    Report { id: String, entry: usize },
}

#[derive(Default)]
pub struct Flow {
    pub calls: VecDeque<Call>,
    pub results: Vec<(String, String, bool)>,
    pub waiting: Option<Waiting>,
    /// Set by the Approve / Decline buttons.
    pub decision: Option<bool>,
}

pub struct State {
    pub open: bool,
    pub settings: bool,
    pub prefs: Prefs,
    pub key: String,
    pub key_input: String,
    pub show_key: bool,
    pub key_msg: Option<(bool, String)>,
    pub session: Session,
    pub entries: Vec<Entry>,
    pub input: String,
    pub job: Option<Job>,
    /// Text of the answer being streamed.
    pub streaming: String,
    pub live_tool: Option<String>,
    pub thinking: bool,
    pub flow: Flow,
    pub edits: Vec<EditRec>,
    pub next_edit: u64,
    pub index: Option<Arc<Index>>,
    pub scroll_down: bool,
    pub focus_input: bool,
    /// Question to send on the next tick (suggestion chips, "Ask Claude about this").
    pub queued: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        let prefs = store::load_prefs();
        let key = store::load_key().unwrap_or_default();
        let mut session = Session::new(request_options(&prefs), prefs.limits);
        session.spend.month_key = prefs.month_key.clone();
        session.spend.month_usd = prefs.month_usd;
        State {
            open: false,
            settings: false,
            prefs,
            key,
            key_input: String::new(),
            show_key: false,
            key_msg: None,
            session,
            entries: Vec::new(),
            input: String::new(),
            job: None,
            streaming: String::new(),
            live_tool: None,
            thinking: false,
            flow: Flow::default(),
            edits: Vec::new(),
            next_edit: 1,
            index: None,
            scroll_down: false,
            focus_input: false,
            queued: None,
        }
    }
}

pub fn request_options(p: &Prefs) -> acd_assistant::RequestOptions {
    acd_assistant::RequestOptions {
        model: p.model.clone(),
        effort: p.effort.clone(),
        ..Default::default()
    }
}

impl State {
    pub fn busy(&self) -> bool {
        self.job.is_some() || !self.flow.calls.is_empty() || self.flow.waiting.is_some()
    }

    /// Push changed settings into the live session and the saved file.
    pub fn apply_prefs(&mut self) {
        self.session.opts = request_options(&self.prefs);
        self.session.limits = self.prefs.limits;
        store::save_prefs(&self.prefs);
    }

    pub fn persist_spend(&mut self) {
        self.prefs.month_key = self.session.spend.month_key.clone();
        self.prefs.month_usd = self.session.spend.month_usd;
        store::save_prefs(&self.prefs);
    }

    pub fn new_chat(&mut self) {
        if let Some(j) = &self.job {
            j.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.job = None;
        self.session.clear();
        self.entries.clear();
        self.streaming.clear();
        self.live_tool = None;
        self.flow = Flow::default();
    }

    pub fn has_key(&self) -> bool {
        !self.key.trim().is_empty()
    }
}

/// What the window asks the app to do.
pub enum Cmd {
    Send(String),
    Stop,
    Undo(u64),
}

const SUGGESTIONS: &[&str] = &[
    "Why is my design infeasible or heavier than I expected?",
    "Explain this design: what drives thrust and wing loading?",
    "What do the parameters on this tab mean, and where do the typical values come from?",
    "Which single change saves the most mass?",
];

pub fn show(ctx: &egui::Context, st: &mut State, tab_label: &str, dark: bool) -> Vec<Cmd> {
    let mut cmds = Vec::new();
    if !st.open {
        return cmds;
    }
    let mut open = true;
    let p = theme::pal(ctx);
    let screen = ctx.content_rect();
    let w = (screen.width() - 24.0).clamp(300.0, 470.0);
    let h = (screen.height() - 90.0).clamp(300.0, 720.0);
    egui::Window::new(RichText::new("Ask Claude").strong())
        .open(&mut open)
        .default_size([w, h])
        .default_pos(egui::pos2(
            screen.right() - w - 12.0,
            screen.bottom() - h - 12.0,
        ))
        .min_width(280.0)
        .max_width((screen.width() - 24.0).max(280.0))
        .resizable(true)
        .collapsible(true)
        .show(ctx, |ui| {
            let _ = dark;
            header(ui, st, &mut cmds);
            ui.separator();
            if !st.has_key() {
                onboarding(ui, st);
                return;
            }
            if st.settings {
                settings_page(ui, st);
                return;
            }
            let input_h = 78.0;
            let avail = ui.available_height() - input_h - 8.0;
            egui::ScrollArea::vertical()
                .max_height(avail.max(120.0))
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    transcript(ui, st, &mut cmds, tab_label);
                    if st.scroll_down {
                        ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                        st.scroll_down = false;
                    }
                });
            ui.add_space(4.0);
            input_row(ui, st, &mut cmds);
            let _ = p;
        });
    if !open {
        st.open = false;
    }
    cmds
}

fn header(ui: &mut egui::Ui, st: &mut State, cmds: &mut Vec<Cmd>) {
    let p = theme::pal(ui.ctx());
    ui.horizontal(|ui| {
        let label = spend::info(&st.prefs.model).map(|m| m.label).unwrap_or(st.prefs.model.as_str());
        controls::badge(ui, label, p.accent);
        if st.has_key() {
            let s = &st.session.spend;
            let lim = st.prefs.limits;
            let txt = if lim.session_usd > 0.0 {
                format!("${:.3} of ${:.2} this session", s.session_usd, lim.session_usd)
            } else {
                format!("${:.3} this session", s.session_usd)
            };
            let near = lim.session_usd > 0.0 && s.session_usd >= 0.8 * lim.session_usd;
            ui.label(RichText::new(txt).small().color(if near { p.warn } else { p.dim }))
                .on_hover_text("Estimated from token counts at list prices. Your Anthropic console has the real bill.");
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if st.has_key() {
                let gear = if st.settings { "Chat" } else { "Settings" };
                if controls::button(ui, gear, Kind::Ghost).clicked() {
                    st.settings = !st.settings;
                }
                if !st.entries.is_empty() && controls::button(ui, "New chat", Kind::Ghost).clicked() {
                    cmds.push(Cmd::Stop);
                    st.new_chat();
                }
            }
        });
    });
}

fn onboarding(ui: &mut egui::Ui, st: &mut State) {
    let p = theme::pal(ui.ctx());
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.add_space(4.0);
        ui.label(RichText::new("Connect your own Claude").strong().size(16.0));
        ui.add_space(4.0);
        ui.label(
            "Ask questions about your design, get errors and infeasible results explained, and let Claude make \
             small, undoable changes. It uses your own Anthropic API key, so you pay Anthropic directly and \
             AVIDES never sees your key or your project.",
        );
        ui.add_space(6.0);
        ui.hyperlink_to("Get an API key at console.anthropic.com", "https://console.anthropic.com/settings/keys");
        ui.add_space(8.0);
        key_entry(ui, st);
        ui.add_space(8.0);
        privacy_note(ui, st);
        let _ = p;
    });
}

fn key_entry(ui: &mut egui::Ui, st: &mut State) {
    let p = theme::pal(ui.ctx());
    ui.horizontal(|ui| {
        let mut buf = std::mem::take(&mut st.key_input);
        let w = (ui.available_width() - 130.0).max(100.0);
        controls::field(ui, controls::FieldState::Normal, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut buf)
                    .password(!st.show_key)
                    .hint_text("sk-ant-…")
                    .frame(false)
                    .desired_width(w),
            )
        });
        st.key_input = buf;
        if controls::button(ui, if st.show_key { "Hide" } else { "Show" }, Kind::Ghost).clicked() {
            st.show_key = !st.show_key;
        }
    });
    if cfg!(target_arch = "wasm32") {
        let mut r = st.prefs.remember_web;
        if ui
            .checkbox(
                &mut r,
                "Remember on this device (otherwise cleared when the tab closes)",
            )
            .changed()
        {
            st.prefs.remember_web = r;
            store::save_prefs(&st.prefs);
        }
    }
    ui.horizontal(|ui| {
        if controls::button(ui, "Save key", Kind::Primary).clicked() {
            match store::clean_key(&st.key_input) {
                Ok(k) => match store::save_key(&k, st.prefs.remember_web) {
                    Ok(()) => {
                        st.key = k;
                        st.key_input.clear();
                        st.key_msg = Some((
                            true,
                            format!("Saved in {}.", store::key_location(st.prefs.remember_web)),
                        ));
                    }
                    Err(e) => {
                        // Use it for this session anyway; do not silently fall back to a file.
                        st.key = k;
                        st.key_input.clear();
                        st.key_msg =
                            Some((false, format!("{e} The key is used for this session only.")));
                    }
                },
                Err(e) => st.key_msg = Some((false, e)),
            }
        }
        if let Some((ok, m)) = &st.key_msg {
            ui.label(
                RichText::new(m)
                    .small()
                    .color(if *ok { p.good } else { p.bad }),
            );
        }
    });
}

fn privacy_note(ui: &mut egui::Ui, st: &State) {
    let p = theme::pal(ui.ctx());
    theme::card(ui, "Privacy", |ui| {
        for line in [
            "Nothing is sent until you press Send. Each message goes straight from this device to api.anthropic.com with your key; there is no AVIDES server in between.".to_string(),
            "What is sent: your question, the open tab, the project file, a digest of the current result, and whatever the tools return when Claude looks something up (help pages, symbol table, constraints). Do not use it with a project you are not allowed to share with Anthropic.".to_string(),
            format!("Your key is stored in {}. It is never written to project files, reports, logs or the status line.", store::key_location(st.prefs.remember_web)),
            "Anthropic's API terms govern retention of what you send; commercial API data is not used for training by default. Check your agreement if that matters for your work.".to_string(),
        ] {
            ui.label(RichText::new(line).small().color(p.dim));
            ui.add_space(2.0);
        }
    });
}

fn settings_page(ui: &mut egui::Ui, st: &mut State) {
    let p = theme::pal(ui.ctx());
    let before = st.prefs.clone();
    egui::ScrollArea::vertical().show(ui, |ui| {
        theme::card(ui, "Model", |ui| {
            for m in MODELS {
                ui.radio_value(&mut st.prefs.model, m.id.to_string(), format!("{}  (${:.2} in / ${:.2} out per million tokens)", m.label, m.input, m.output))
                    .on_hover_text(m.note);
            }
            if spend::info(&st.prefs.model).is_none() {
                ui.label(RichText::new("Custom model id: priced like the most expensive model for limit purposes.").small().color(p.warn));
            }
            ui.horizontal(|ui| {
                ui.label("Model id");
                let mut m = st.prefs.model.clone();
                if controls::text_field(ui, &mut m, 200.0, controls::FieldState::Normal).changed() {
                    st.prefs.model = m.trim().to_string();
                }
            });
            ui.horizontal(|ui| {
                ui.label("Effort");
                for e in ["low", "medium", "high"] {
                    ui.selectable_value(&mut st.prefs.effort, e.to_string(), e);
                }
            })
            .response
            .on_hover_text("How hard the model thinks. Higher is slower and costs more.");
        });
        ui.add_space(8.0);
        theme::card(ui, "Spend limits (USD, 0 = none)", |ui| {
            let l = &mut st.prefs.limits;
            ui.horizontal(|ui| {
                ui.label("Per session");
                controls::num_field(ui, &mut l.session_usd, "$", 0.0..=1000.0);
            });
            ui.horizontal(|ui| {
                ui.label("Per month");
                controls::num_field(ui, &mut l.month_usd, "$", 0.0..=100000.0);
            });
            let mut r = l.max_rounds as f64;
            ui.horizontal(|ui| {
                ui.label("Model calls per message");
                controls::num_field(ui, &mut r, "", 0.0..=50.0);
            });
            l.max_rounds = r.round() as u32;
            ui.label(
                RichText::new(format!(
                    "This month so far: ${:.3} ({}). When a limit is reached the assistant stops until you raise it.",
                    st.session.spend.month_usd,
                    if st.session.spend.month_key.is_empty() { "none yet" } else { &st.session.spend.month_key }
                ))
                .small()
                .color(p.dim),
            );
        });
        ui.add_space(8.0);
        theme::card(ui, "Changes to your project", |ui| {
            ui.checkbox(&mut st.prefs.confirm_edits, "Ask me before every edit");
            ui.label(
                RichText::new("Edits are always listed in the chat with an Undo button. Removing a constraint, running the optimizer and writing reports always ask first.")
                    .small()
                    .color(p.dim),
            );
        });
        ui.add_space(8.0);
        if !cfg!(target_arch = "wasm32") {
            theme::card(ui, "Connection", |ui| {
                ui.horizontal(|ui| {
                    ui.label("API base URL");
                    controls::text_field(ui, &mut st.prefs.base_url, 240.0, controls::FieldState::Normal);
                });
                ui.label(RichText::new("Leave empty for api.anthropic.com. Only set this for a gateway your organization runs.").small().color(p.dim));
            });
            ui.add_space(8.0);
        }
        theme::card(ui, "API key", |ui| {
            ui.label(format!("Saved key: {}", store::mask(&st.key)));
            ui.label(RichText::new(format!("Stored in {}.", store::key_location(st.prefs.remember_web))).small().color(p.dim));
            ui.add_space(4.0);
            ui.label("Replace it:");
            key_entry(ui, st);
            ui.add_space(4.0);
            if controls::button(ui, "Remove key from this device", Kind::Danger).clicked() {
                store::clear_key();
                st.key.clear();
                st.new_chat();
                st.key_msg = Some((true, "Key removed.".into()));
            }
        });
        ui.add_space(8.0);
        privacy_note(ui, st);
    });
    if st.prefs != before {
        st.apply_prefs();
    }
}

fn input_row(ui: &mut egui::Ui, st: &mut State, cmds: &mut Vec<Cmd>) {
    let p = theme::pal(ui.ctx());
    let busy = st.busy();
    ui.horizontal(|ui| {
        let w = ui.available_width() - 74.0;
        let te = egui::TextEdit::multiline(&mut st.input)
            .desired_rows(2)
            .desired_width(w)
            .hint_text("Ask about your design, or ask Claude to change it…  (Enter sends, Shift+Enter adds a line)")
            .lock_focus(true);
        let r = ui.add_enabled(!busy, te);
        if st.focus_input {
            r.request_focus();
            st.focus_input = false;
        }
        let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
        ui.vertical(|ui| {
            if busy {
                if controls::button(ui, "Stop", Kind::Danger).clicked() {
                    cmds.push(Cmd::Stop);
                }
            } else {
                let can = !st.input.trim().is_empty();
                let clicked = ui.add_enabled(can, egui::Button::new(RichText::new("Send").strong()).fill(p.accent.gamma_multiply(if can { 1.0 } else { 0.3 })).min_size(egui::vec2(62.0, 26.0))).clicked();
                if (clicked || (enter && can)) && can {
                    let q = st.input.trim().to_string();
                    st.input.clear();
                    cmds.push(Cmd::Send(q));
                }
            }
        });
    });
}

fn transcript(ui: &mut egui::Ui, st: &mut State, cmds: &mut Vec<Cmd>, tab_label: &str) {
    let p = theme::pal(ui.ctx());
    if st.entries.is_empty() && !st.busy() {
        ui.add_space(6.0);
        ui.label(RichText::new(format!("You are on the {tab_label} tab. Ask anything about it, your numbers, or the method behind them.")).color(p.dim));
        ui.add_space(8.0);
        for s in SUGGESTIONS {
            if ui
                .add(
                    egui::Button::new(*s)
                        .wrap()
                        .fill(p.card)
                        .min_size(egui::vec2(ui.available_width(), 28.0)),
                )
                .clicked()
            {
                cmds.push(Cmd::Send((*s).to_string()));
            }
        }
        return;
    }
    let last_edit = st.edits.iter().rev().find(|e| !e.undone).map(|e| e.id);
    let mut approve: Option<bool> = None;
    let waiting_entry = match &st.flow.waiting {
        Some(crate::assistant::Waiting::Approval { entry, .. }) => Some(*entry),
        _ => None,
    };
    for (i, e) in st.entries.iter().enumerate() {
        match e {
            Entry::User(t) => {
                egui::Frame::NONE
                    .fill(p.card_hover)
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(t);
                    });
            }
            Entry::Assistant(t) => markdown(ui, t),
            Entry::Notice(t) => {
                ui.label(RichText::new(t).small().italics().color(p.dim));
            }
            Entry::Error(t) => {
                egui::Frame::NONE
                    .stroke(egui::Stroke::new(1.0_f32, p.bad.gamma_multiply(0.6)))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(t).color(p.bad));
                    });
            }
            Entry::Tool(t) => {
                ui.horizontal_wrapped(|ui| {
                    let (mark, col) = match &t.state {
                        ToolState::Running => ("…", p.dim),
                        ToolState::Waiting => ("?", p.warn),
                        ToolState::Done => ("✓", p.good),
                        ToolState::Failed(_) => ("✗", p.bad),
                        ToolState::Declined => ("–", p.dim),
                    };
                    ui.label(RichText::new(mark).color(col).strong());
                    ui.label(RichText::new(&t.name).monospace().small().color(p.dim));
                    ui.label(RichText::new(&t.summary).small());
                    if let ToolState::Failed(m) = &t.state {
                        ui.label(RichText::new(m).small().color(p.bad));
                    }
                    if let Some(id) = t.edit {
                        let undone = st.edits.iter().any(|e| e.id == id && e.undone);
                        if undone {
                            ui.label(RichText::new("undone").small().color(p.dim));
                        } else if Some(id) == last_edit {
                            if controls::button(ui, "Undo", Kind::Secondary).clicked() {
                                cmds.push(Cmd::Undo(id));
                            }
                        } else {
                            ui.label(
                                RichText::new("(undo newer edits first)")
                                    .small()
                                    .color(p.dim),
                            );
                        }
                    }
                });
                if waiting_entry == Some(i) {
                    egui::Frame::NONE
                        .stroke(egui::Stroke::new(1.0_f32, p.warn))
                        .corner_radius(egui::CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new("Claude wants to do this. Approve?").strong());
                            ui.horizontal(|ui| {
                                if controls::button(ui, "Approve", Kind::Primary).clicked() {
                                    approve = Some(true);
                                }
                                if controls::button(ui, "Decline", Kind::Secondary).clicked() {
                                    approve = Some(false);
                                }
                            });
                        });
                }
            }
        }
        ui.add_space(4.0);
    }
    if let Some(a) = approve {
        st.flow.decision = Some(a);
    }
    if !st.streaming.is_empty() {
        markdown(ui, &st.streaming);
    }
    if st.job.is_some() {
        ui.horizontal(|ui| {
            ui.spinner();
            let what = match (&st.live_tool, st.thinking, st.streaming.is_empty()) {
                (Some(t), _, _) => format!("using {t}…"),
                (None, true, true) => "thinking…".to_string(),
                _ => "writing…".to_string(),
            };
            ui.label(RichText::new(what).small().color(p.dim));
        });
    }
}

/// Small markdown subset: headings, bullets, numbered items, fenced code, **bold**, `code`.
pub fn markdown(ui: &mut egui::Ui, text: &str) {
    let p = theme::pal(ui.ctx());
    let mut in_code = false;
    let mut code = String::new();
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            if in_code {
                egui::Frame::NONE
                    .fill(p.card)
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(code.trim_end()).monospace().small());
                    });
                code.clear();
            }
            in_code = !in_code;
            continue;
        }
        if in_code {
            code.push_str(line);
            code.push('\n');
            continue;
        }
        let t = line.trim_end();
        if t.is_empty() {
            ui.add_space(3.0);
            continue;
        }
        if let Some(h) = t
            .trim_start_matches('#')
            .strip_prefix(' ')
            .filter(|_| t.starts_with('#'))
        {
            ui.label(RichText::new(h).strong());
        } else if let Some(b) = t
            .trim_start()
            .strip_prefix("- ")
            .or_else(|| t.trim_start().strip_prefix("* "))
        {
            ui.horizontal_top(|ui| {
                ui.label("•");
                inline(ui, b, p.text);
            });
        } else {
            inline(ui, t, p.text);
        }
    }
    if in_code && !code.is_empty() {
        ui.label(RichText::new(code.trim_end()).monospace().small());
    }
}

fn inline(ui: &mut egui::Ui, s: &str, color: Color32) {
    let p = theme::pal(ui.ctx());
    let mut job = LayoutJob::default();
    job.wrap.max_width = ui.available_width();
    let body = FontId::proportional(14.0);
    let mono = FontId::monospace(13.0);
    let (mut bold, mut code) = (false, false);
    let mut rest = s;
    let mut buf = String::new();
    let flush = |job: &mut LayoutJob, buf: &mut String, bold: bool, code: bool| {
        if buf.is_empty() {
            return;
        }
        let mut f = TextFormat::simple(
            if code { mono.clone() } else { body.clone() },
            if bold { p.accent } else { color },
        );
        if code {
            f.background = p.card;
        }
        job.append(buf, 0.0, f);
        buf.clear();
    };
    while !rest.is_empty() {
        if !code && rest.starts_with("**") {
            flush(&mut job, &mut buf, bold, code);
            bold = !bold;
            rest = &rest[2..];
        } else if rest.starts_with('`') {
            flush(&mut job, &mut buf, bold, code);
            code = !code;
            rest = &rest[1..];
        } else {
            let c = rest.chars().next().unwrap();
            buf.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    flush(&mut job, &mut buf, bold, code);
    ui.add(egui::Label::new(job).wrap());
}
