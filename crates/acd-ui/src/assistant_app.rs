//! The assistant's hands: runs model tool calls against the live app. A child module of the crate
//! root so it can use `App` and `Tab` directly. Reading tools run at once; edits are recorded so
//! they can be undone; destructive or long calls wait for the user's approval.

use super::*;
use crate::assistant::{self as asst, Cmd, EditRec, Entry, State, ToolEntry, ToolState, Waiting};
use crate::assistant_edit as edit;
use crate::assistant_net::{self, Net};
use acd_assistant::retrieve::{self, Doc, Index};
use acd_assistant::tools::{self, Risk};
use acd_assistant::{ApiError, Call, Live, Snapshot, Turn};
use serde_json::{json, Value};
use std::sync::Arc;

include!(concat!(env!("OUT_DIR"), "/guide_pages.rs"));

/// Result of running one tool call.
struct Out {
    text: String,
    err: bool,
    summary: String,
    edit: Option<EditRec>,
    /// The result will arrive later (a report is being written).
    wait: bool,
}

impl Out {
    fn ok(summary: impl Into<String>, text: impl Into<String>) -> Out {
        Out {
            text: text.into(),
            err: false,
            summary: summary.into(),
            edit: None,
            wait: false,
        }
    }
    fn fail(text: impl Into<String>) -> Out {
        let t = text.into();
        Out {
            summary: String::new(),
            text: t,
            err: true,
            edit: None,
            wait: false,
        }
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The most the model gets back from one tool, so a huge file cannot blow the budget.
const MAX_TOOL_CHARS: usize = 24_000;

fn clip(mut s: String) -> String {
    if s.len() > MAX_TOOL_CHARS {
        let mut cut = MAX_TOOL_CHARS;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
        s.push_str("\n…(truncated; ask for a narrower section)");
    }
    s
}

fn build_index() -> Index {
    let mut docs = Vec::new();
    for t in help::content::TOPICS {
        let mut text = format!("{}\n{}\n", t.summary, t.equation);
        for (a, b) in t.symbols {
            text.push_str(&format!("{a}: {b}\n"));
        }
        for (label, v) in [
            ("Typical values", t.typical),
            ("Effect", t.effect),
            ("Pitfalls", t.pitfalls),
            ("Source", t.source),
        ] {
            if !v.is_empty() {
                text.push_str(&format!("{label}: {v}\n"));
            }
        }
        docs.push(Doc {
            key: format!("help:{}", t.key),
            title: t.title.to_string(),
            text,
            kind: "help",
        });
    }
    for s in acd_core::symbols::SYMBOLS {
        docs.push(Doc {
            key: format!("symbol:{}", s.key),
            title: format!("{} ({})", s.name, s.key),
            text: format!("{}: {} [{}] group {}", s.key, s.name, s.unit, s.group),
            kind: "symbol",
        });
    }
    for (key, text) in PAGES {
        let title = text
            .lines()
            .find_map(|l| l.strip_prefix("# "))
            .unwrap_or(key)
            .to_string();
        docs.push(Doc {
            key: format!("guide:{key}"),
            title,
            text: (*text).to_string(),
            kind: "guide",
        });
    }
    Index::new(docs)
}

fn solution_digest(sol: Option<&Solution>) -> String {
    let Some(s) = sol else {
        return "no result yet (the first solve is running)".into();
    };
    match &s.design {
        Some(d) => format!(
            "feasible. design point W/S = {:.1} N/m2, {} = {:.4}, takeoff mass {:.0} kg, wing area {:.1} m2; active: {}; wing-loading ceiling set by: {}",
            d.ws,
            s.axis_label,
            d.loading,
            d.sized.w0,
            d.wing_area,
            if d.active.is_empty() { "none".into() } else { d.active.join(", ") },
            s.wing_loading_driver.clone().unwrap_or_else(|| "interior optimum".into())
        ),
        None => {
            let why: Vec<&str> = s.notes.iter().filter(|n| n.starts_with("No feasible design")).map(String::as_str).collect();
            format!("INFEASIBLE. {}", if why.is_empty() { "no design satisfies all constraints".into() } else { why.join(" ") })
        }
    }
}

impl App {
    pub(crate) fn assistant_open(&mut self, question: Option<String>) {
        let st = self
            .assistant
            .get_or_insert_with(|| Box::new(State::default()));
        #[cfg(not(target_arch = "wasm32"))]
        if st.key.is_empty() && assistant_net::mock().is_some() {
            // Scripted test run (ACD_UI_ASSISTANT_MOCK): no real key is needed or saved.
            st.key = "sk-ant-mock-key".into();
        }
        st.open = true;
        st.focus_input = true;
        if let Some(q) = question {
            st.queued = Some(q);
        }
    }

    pub(crate) fn assistant_toggle(&mut self) {
        if self.assistant.as_ref().is_some_and(|s| s.open) {
            if let Some(s) = self.assistant.as_mut() {
                s.open = false;
            }
        } else {
            self.assistant_open(None);
        }
    }

    fn assistant_snapshot(&self) -> Snapshot {
        let tab = Tab::ALL
            .iter()
            .find(|(t, _)| *t == self.tab)
            .map(|(_, l)| *l)
            .unwrap_or("?");
        Snapshot {
            tab: tab.to_string(),
            project_name: self.project.name.clone(),
            units: format!("{:?}", self.units),
            project_toml: toml::to_string_pretty(&self.project).unwrap_or_default(),
            solution: solution_digest(self.results.first().map(|r| &r.1)),
            status: self.status.text.clone(),
        }
    }

    /// Draw the window, run its commands and advance any running conversation. Call once a frame.
    pub(crate) fn assistant_frame(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.assistant.take() else {
            return;
        };
        self.assistant_poll(ctx, &mut st);
        let tab = Tab::ALL
            .iter()
            .find(|(t, _)| *t == self.tab)
            .map(|(_, l)| *l)
            .unwrap_or("?");
        let cmds = asst::show(ctx, &mut st, tab, self.dark);
        for c in cmds {
            match c {
                Cmd::Send(q) => st.queued = Some(q),
                Cmd::Stop => self.assistant_stop(&mut st),
                Cmd::Undo(id) => self.assistant_undo(&mut st, id),
            }
        }
        if let Some(q) = st.queued.take() {
            if st.open {
                self.assistant_send(ctx, &mut st, q);
            }
        }
        if st.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
        self.assistant = Some(st);
    }

    fn assistant_stop(&mut self, st: &mut State) {
        if let Some(j) = st.job.take() {
            j.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if !st.streaming.is_empty() {
            let t = std::mem::take(&mut st.streaming);
            st.entries.push(Entry::Assistant(t));
        }
        for e in st.entries.iter_mut() {
            if let Entry::Tool(t) = e {
                if matches!(t.state, ToolState::Running | ToolState::Waiting) {
                    t.state = ToolState::Declined;
                }
            }
        }
        st.flow = asst::Flow::default();
        st.live_tool = None;
        st.session.abandon_pending();
        st.entries.push(Entry::Notice("Stopped.".into()));
    }

    fn assistant_undo(&mut self, st: &mut State, id: u64) {
        let Some(pos) = st.edits.iter().position(|e| e.id == id && !e.undone) else {
            return;
        };
        // Only the newest live edit can be undone, so an older snapshot never erases a newer change.
        if st.edits.iter().skip(pos + 1).any(|e| !e.undone) {
            return;
        }
        let before = st.edits[pos].before.clone();
        st.edits[pos].undone = true;
        self.set_project_quiet(before, "Undid an assistant edit.".into());
        st.entries.push(Entry::Notice("Edit undone.".into()));
    }

    fn set_project_quiet(&mut self, p: Project, msg: String) {
        self.units = p.units;
        self.project = p;
        self.say(msg);
        self.needs_solve = true;
    }

    fn assistant_send(&mut self, ctx: &egui::Context, st: &mut State, q: String) {
        if st.busy() {
            st.queued = Some(q);
            return;
        }
        if !st.has_key() {
            return;
        }
        if let Err(r) = st.session.may_call(unix_now()) {
            st.entries.push(Entry::Error(r));
            return;
        }
        let snap = self.assistant_snapshot();
        st.entries.push(Entry::User(q.clone()));
        st.session.begin_user_message(&snap, &q);
        st.scroll_down = true;
        self.assistant_request(ctx, st);
    }

    fn assistant_request(&mut self, ctx: &egui::Context, st: &mut State) {
        st.streaming.clear();
        st.live_tool = None;
        st.thinking = false;
        let body = st.session.request();
        st.job = Some(assistant_net::start(
            ctx,
            st.key.clone(),
            st.prefs.base_url.clone(),
            body,
        ));
    }

    fn assistant_poll(&mut self, ctx: &egui::Context, st: &mut State) {
        // 1. Network events.
        let mut done: Option<Result<Turn, ApiError>> = None;
        if let Some(j) = &st.job {
            while let Ok(m) = j.rx.try_recv() {
                match m {
                    Net::Live(Live::Text(t)) => {
                        st.streaming.push_str(&t);
                        st.scroll_down = true;
                    }
                    Net::Live(Live::ToolStart(n)) => st.live_tool = Some(n),
                    Net::Live(Live::Thinking) => st.thinking = true,
                    Net::Done(r) => {
                        done = Some(r);
                        break;
                    }
                }
            }
        }
        if let Some(r) = done {
            st.job = None;
            st.live_tool = None;
            match r {
                Ok(turn) => self.assistant_turn_done(st, turn),
                Err(ApiError::Cancelled) => {}
                Err(e) => {
                    if !st.streaming.is_empty() {
                        let t = std::mem::take(&mut st.streaming);
                        st.entries.push(Entry::Assistant(t));
                    }
                    st.streaming.clear();
                    st.entries.push(Entry::Error(e.to_string()));
                    // Keep the history valid: the failed request leaves no half turn behind.
                    if matches!(e, ApiError::Unauthorized | ApiError::NoKey) {
                        st.entries
                            .push(Entry::Notice("Open Settings to check your key.".into()));
                    }
                    st.session.rollback_last_user_message();
                    st.flow = asst::Flow::default();
                }
            }
        }
        // 2. Tool flow.
        self.assistant_advance(ctx, st);
    }

    fn assistant_turn_done(&mut self, st: &mut State, turn: Turn) {
        st.streaming.clear();
        let text = turn.text();
        if !text.trim().is_empty() {
            st.entries.push(Entry::Assistant(text));
        }
        let now = unix_now();
        let calls = st.session.accept_turn(&turn, now);
        st.persist_spend();
        st.scroll_down = true;
        match turn.stop_reason.as_str() {
            "refusal" => st.entries.push(Entry::Notice(format!(
                "Claude declined this request{}. Try rephrasing it.",
                turn.refusal_category
                    .as_deref()
                    .map(|c| format!(" ({c})"))
                    .unwrap_or_default()
            ))),
            "max_tokens" => st.entries.push(Entry::Notice(
                "The answer hit the length limit and was cut off. Ask it to continue.".into(),
            )),
            _ => {}
        }
        st.flow.calls = calls.into();
        st.flow.results.clear();
    }

    /// Run queued tool calls until one needs the user, then send the results back.
    fn assistant_advance(&mut self, ctx: &egui::Context, st: &mut State) {
        // A decision on the call that was waiting.
        if let Some(Waiting::Approval { .. }) = &st.flow.waiting {
            match st.flow.decision.take() {
                Some(yes) => {
                    let Some(Waiting::Approval { call, entry }) = st.flow.waiting.take() else {
                        return;
                    };
                    if yes {
                        self.assistant_run_call(ctx, st, call, Some(entry));
                    } else {
                        if let Some(Entry::Tool(t)) = st.entries.get_mut(entry) {
                            t.state = ToolState::Declined;
                        }
                        st.flow.results.push((call.id, "The user declined this action. Do not retry it; continue without it or ask what they prefer.".into(), true));
                    }
                }
                None => return,
            }
        }
        // A report being written.
        if let Some(Waiting::Report { id, entry }) = &st.flow.waiting {
            let (id, entry) = (id.clone(), *entry);
            match tab_report::poll(&mut self.report) {
                None => return,
                Some(res) => {
                    let (text, err) = match res {
                        Ok(files) => (
                            format!(
                                "Wrote {} file(s): {}",
                                files.len(),
                                files
                                    .iter()
                                    .map(|f| f.display().to_string())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            ),
                            false,
                        ),
                        Err(e) => (format!("Report failed: {e}"), true),
                    };
                    if let Some(Entry::Tool(t)) = st.entries.get_mut(entry) {
                        t.state = if err {
                            ToolState::Failed(text.clone())
                        } else {
                            ToolState::Done
                        };
                    }
                    st.flow.results.push((id, text, err));
                    st.flow.waiting = None;
                }
            }
        }
        while st.flow.waiting.is_none() {
            let Some(call) = st.flow.calls.pop_front() else {
                break;
            };
            let risk = tools::spec(&call.name).map(|s| s.risk);
            let needs_ok = match risk {
                Some(Risk::Confirm) => true,
                Some(Risk::Edit) => st.prefs.confirm_edits,
                _ => false,
            };
            if needs_ok && call.input.is_ok() {
                let summary = describe_call(&call);
                st.entries.push(Entry::Tool(ToolEntry {
                    name: call.name.clone(),
                    summary,
                    state: ToolState::Waiting,
                    edit: None,
                }));
                let entry = st.entries.len() - 1;
                st.flow.waiting = Some(Waiting::Approval { call, entry });
                st.scroll_down = true;
            } else {
                self.assistant_run_call(ctx, st, call, None);
            }
        }
        // All calls answered: send the results, or stop if a limit says so.
        if st.flow.waiting.is_none()
            && st.flow.calls.is_empty()
            && !st.flow.results.is_empty()
            && st.job.is_none()
        {
            let results = std::mem::take(&mut st.flow.results);
            st.session.push_tool_results(&results);
            match st.session.may_call(unix_now()) {
                Ok(()) => self.assistant_request(ctx, st),
                Err(r) => {
                    st.session.abandon_pending();
                    st.entries.push(Entry::Notice(r));
                }
            }
        }
    }

    fn assistant_run_call(
        &mut self,
        ctx: &egui::Context,
        st: &mut State,
        call: Call,
        entry: Option<usize>,
    ) {
        let idx = match entry {
            Some(i) => i,
            None => {
                st.entries.push(Entry::Tool(ToolEntry {
                    name: call.name.clone(),
                    summary: describe_call(&call),
                    state: ToolState::Running,
                    edit: None,
                }));
                st.entries.len() - 1
            }
        };
        let out = match &call.input {
            Err(e) => Out::fail(format!("Your tool input was cut off or malformed ({e}). Send the call again with complete JSON.")),
            Ok(input) => self.assistant_exec(ctx, st, &call.name, input),
        };
        let mut edit_id = None;
        if let Some(mut rec) = out.edit {
            rec.id = st.next_edit;
            st.next_edit += 1;
            edit_id = Some(rec.id);
            st.edits.push(rec);
        }
        if let Some(Entry::Tool(t)) = st.entries.get_mut(idx) {
            if !out.summary.is_empty() {
                t.summary = out.summary.clone();
            }
            t.edit = edit_id;
            t.state = if out.err {
                ToolState::Failed(first_line(&out.text))
            } else if out.wait {
                ToolState::Running
            } else {
                ToolState::Done
            };
        }
        if out.wait {
            st.flow.waiting = Some(Waiting::Report {
                id: call.id,
                entry: idx,
            });
        } else {
            st.flow.results.push((call.id, clip(out.text), out.err));
        }
        st.scroll_down = true;
    }

    fn assistant_exec(
        &mut self,
        ctx: &egui::Context,
        st: &mut State,
        name: &str,
        input: &Value,
    ) -> Out {
        let s = |k: &str| {
            input
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let sol = self.results.first().map(|r| r.1.clone());
        match name {
            "get_app_state" => {
                let snap = self.assistant_snapshot();
                Out::ok("read app state", json!({
                    "tab": snap.tab,
                    "project": snap.project_name,
                    "units_shown": snap.units,
                    "method": format!("{:?}", self.project.method),
                    "solving": self.solving,
                    "solution": snap.solution,
                    "status_line": snap.status,
                    "optimizer_running": self.mdo.is_running(),
                    "unsaved_changes": self.unsaved_now,
                    "notes": sol.as_ref().map(|s| s.notes.iter().take(12).cloned().collect::<Vec<_>>()).unwrap_or_default(),
                }).to_string())
            }
            "get_project" => {
                let sec = s("section");
                let Ok(v) = toml::Value::try_from(&self.project) else {
                    return Out::fail("project could not be serialized");
                };
                if sec.is_empty() {
                    return Out::ok(
                        "read the project",
                        toml::to_string_pretty(&v).unwrap_or_default(),
                    );
                }
                match v.get(&sec) {
                    Some(x) => {
                        let mut t = toml::map::Map::new();
                        t.insert(sec.clone(), x.clone());
                        Out::ok(
                            format!("read [{sec}]"),
                            toml::to_string_pretty(&toml::Value::Table(t)).unwrap_or_default(),
                        )
                    }
                    None => Out::fail(format!(
                        "no section `{sec}` in this project. Sections present: {}",
                        v.as_table()
                            .map(|t| t.keys().cloned().collect::<Vec<_>>().join(", "))
                            .unwrap_or_default()
                    )),
                }
            }
            "get_solution" => match &sol {
                None => Out::fail("no solution yet; the first solve is still running"),
                Some(sol) => {
                    let mut v = serde_json::to_value(sol).unwrap_or(Value::Null);
                    if let Some(o) = v.as_object_mut() {
                        o.remove("curve");
                        o.remove("surface");
                    }
                    Out::ok(
                        "read the solution",
                        format!(
                            "{}\n\nunits: SI (N/m2, kg, m2, N or W); wing_loading in N/m2.\n{}",
                            solution_digest(Some(sol)),
                            v
                        ),
                    )
                }
            },
            "get_constraints" => {
                let Some(sol) = &sol else {
                    return Out::fail("no solution yet");
                };
                let d = sol.design.as_ref();
                let rows: Vec<Value> = self
                    .project
                    .constraints
                    .iter()
                    .map(|c| {
                        let req = d.and_then(|d| d.per_constraint.iter().find(|(n, _)| n == &c.name)).and_then(|(_, r)| *r);
                        json!({
                            "name": c.name,
                            "enabled": c.enabled,
                            "definition": serde_json::to_value(c).unwrap_or(Value::Null),
                            "required_loading_at_design_ws": req,
                            "active_at_design_point": d.is_some_and(|d| d.active.contains(&c.name)),
                            "wing_loading_ceiling": sol.wing_loading_limits.iter().find(|(n, _)| n == &c.name).map(|(_, v)| *v),
                        })
                    })
                    .collect();
                Out::ok("read the constraints", json!({"design_loading": d.map(|d| d.loading), "design_ws": d.map(|d| d.ws), "constraints": rows}).to_string())
            }
            "explain_design" => {
                let Some(sol) = &sol else {
                    return Out::fail("no solution yet");
                };
                match acd_core::explain::explain(&self.project, sol, self.units) {
                    Some(e) => Out::ok("analysed the design", serde_json::to_string(&e).unwrap_or_default()),
                    None => Out::fail("there is no feasible design point to explain; use get_solution for the infeasibility reasons"),
                }
            }
            "lookup_symbol" => {
                let q = s("query").to_lowercase();
                let hits: Vec<Value> = acd_core::symbols::SYMBOLS
                    .iter()
                    .filter(|x| {
                        x.key.to_lowercase() == q
                            || x.name.to_lowercase().contains(&q)
                            || x.key.to_lowercase().contains(&q)
                    })
                    .take(8)
                    .map(
                        |x| json!({"key": x.key, "name": x.name, "unit": x.unit, "group": x.group}),
                    )
                    .collect();
                if hits.is_empty() {
                    Out::ok(
                        format!("looked up “{q}”"),
                        "no symbol matched; try search_docs",
                    )
                } else {
                    Out::ok(format!("looked up “{q}”"), Value::Array(hits).to_string())
                }
            }
            "search_docs" => {
                let idx = st
                    .index
                    .get_or_insert_with(|| Arc::new(build_index()))
                    .clone();
                let q = s("query");
                let n = input
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(5)
                    .clamp(1, 8) as usize;
                let hits = idx.search(&q, n);
                if hits.is_empty() {
                    return Out::ok(
                        format!("searched docs for “{q}”"),
                        "no matches; try other words",
                    );
                }
                let rows: Vec<Value> = hits
                    .iter()
                    .map(|(d, score)| json!({"key": d.key, "title": d.title, "kind": d.kind, "score": (score * 10.0).round() / 10.0, "excerpt": retrieve::excerpt(&d.text, &q, 400)}))
                    .collect();
                Out::ok(
                    format!("searched docs for “{q}”"),
                    Value::Array(rows).to_string(),
                )
            }
            "read_doc" => {
                let idx = st
                    .index
                    .get_or_insert_with(|| Arc::new(build_index()))
                    .clone();
                let key = s("key");
                match idx.get(&key) {
                    Some(d) => {
                        let off = input.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
                        let body: String = d
                            .text
                            .chars()
                            .skip(off)
                            .take(MAX_TOOL_CHARS - 200)
                            .collect();
                        let more = d.text.chars().count() > off + body.chars().count();
                        Out::ok(
                            format!("read {}", d.title),
                            format!(
                                "# {}\n{}{}",
                                d.title,
                                body,
                                if more {
                                    format!(
                                        "\n…(more: call read_doc again with offset {})",
                                        off + body.chars().count()
                                    )
                                } else {
                                    String::new()
                                }
                            ),
                        )
                    }
                    None => Out::fail(format!("no document `{key}`; use a key from search_docs")),
                }
            }
            "open_tab" => {
                let want = s("tab").to_lowercase();
                match Tab::ALL
                    .iter()
                    .find(|(_, l)| l.to_lowercase() == want)
                    .or_else(|| {
                        Tab::ALL
                            .iter()
                            .find(|(_, l)| l.to_lowercase().contains(&want))
                    }) {
                    Some((t, l)) => {
                        let now = ctx.input(|i| i.time);
                        self.goto(*t, now);
                        Out::ok(format!("opened {l}"), format!("Opened the {l} tab."))
                    }
                    None => Out::fail(format!("no tab `{want}`. Tabs: {}", tools::TABS_HINT)),
                }
            }
            "run_sizing" => {
                self.request_solve();
                let sol = acd_core::solve(&self.project);
                Out::ok("re-solved", solution_digest(Some(&sol)))
            }
            "set_parameter" => {
                let path = s("path");
                let Some(value) = input.get("value") else {
                    return Out::fail("missing `value`");
                };
                match edit::set_path(&self.project, &path, value) {
                    Ok((np, old, new)) => {
                        self.apply_edit(np, format!("{path}: {old} → {new}"), s("reason"))
                    }
                    Err(e) => Out::fail(e),
                }
            }
            "add_constraint" => match edit::add_constraint(&self.project, &s("toml")) {
                Ok((np, name)) => {
                    self.apply_edit(np, format!("added constraint “{name}”"), s("reason"))
                }
                Err(e) => Out::fail(e),
            },
            "set_constraint_enabled" => {
                let on = input
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let n = s("name");
                match edit::set_enabled(&self.project, &n, on) {
                    Ok(np) => self.apply_edit(
                        np,
                        format!(
                            "{} constraint “{n}”",
                            if on { "enabled" } else { "disabled" }
                        ),
                        String::new(),
                    ),
                    Err(e) => Out::fail(e),
                }
            }
            "remove_constraint" => {
                let n = s("name");
                match edit::remove(&self.project, &n) {
                    Ok(np) => self.apply_edit(np, format!("removed constraint “{n}”"), s("reason")),
                    Err(e) => Out::fail(e),
                }
            }
            "undo_last_edit" => match st.edits.iter().rposition(|e| !e.undone) {
                Some(pos) => {
                    let before = st.edits[pos].before.clone();
                    st.edits[pos].undone = true;
                    self.set_project_quiet(before, "Undid an assistant edit.".into());
                    let sol = acd_core::solve(&self.project);
                    Out::ok(
                        "undid the last edit",
                        format!("Undone. {}", solution_digest(Some(&sol))),
                    )
                }
                None => Out::fail("there is no assistant edit to undo"),
            },
            "run_optimizer" => {
                if self.mdo.is_running() {
                    return Out::fail("an optimizer run is already in progress");
                }
                self.mdo.request_run();
                self.tab = Tab::Optimizer;
                Out::ok("started the optimizer", "Started. It runs in the background; results appear on the OpenMDAO tab. Ask the user to tell you when it finishes, then use get_app_state.")
            }
            "generate_report" => {
                let Some(sol) = sol else {
                    return Out::fail("no solution yet");
                };
                match tab_report::start_write(
                    &mut self.report,
                    ctx,
                    &self.project,
                    &sol,
                    self.units,
                ) {
                    Ok(()) => Out {
                        text: String::new(),
                        err: false,
                        summary: "writing the report".into(),
                        edit: None,
                        wait: true,
                    },
                    Err(e) => Out::fail(e),
                }
            }
            other => Out::fail(format!("unknown tool `{other}`")),
        }
    }

    /// Replace the project, re-solve, and describe what changed for the model and the undo record.
    fn apply_edit(&mut self, np: Project, what: String, reason: String) -> Out {
        let before = self.project.clone();
        let old = acd_core::solve(&before);
        self.set_project_quiet(np, format!("Claude changed: {what}"));
        let new = acd_core::solve(&self.project);
        let delta = match (&old.design, &new.design) {
            (Some(a), Some(b)) => format!(
                "design point moved: W/S {:.1} → {:.1} N/m2, {} {:.4} → {:.4}, takeoff mass {:.0} → {:.0} kg",
                a.ws, b.ws, new.axis_label, a.loading, b.loading, a.sized.w0, b.sized.w0
            ),
            (Some(_), None) => "the design became INFEASIBLE".to_string(),
            (None, Some(_)) => "the design became feasible".to_string(),
            (None, None) => "still infeasible".to_string(),
        };
        let summary = if reason.trim().is_empty() {
            what.clone()
        } else {
            format!("{what}  ({})", reason.trim())
        };
        Out {
            text: format!(
                "Applied: {what}. The user can undo it. After the change: {}. {delta}.",
                solution_digest(Some(&new))
            ),
            err: false,
            summary,
            edit: Some(EditRec {
                id: 0,
                before,
                undone: false,
            }),
            wait: false,
        }
    }
}

fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or("").chars().take(160).collect()
}

fn describe_call(c: &Call) -> String {
    let i = c.input.as_ref().ok();
    let g = |k: &str| {
        i.and_then(|v| v.get(k))
            .map(|v| {
                v.as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| v.to_string())
            })
            .unwrap_or_default()
    };
    match c.name.as_str() {
        "set_parameter" => format!("set {} = {}", g("path"), g("value")),
        "add_constraint" => "add a constraint".to_string(),
        "set_constraint_enabled" => format!(
            "{} “{}”",
            if g("enabled") == "true" {
                "enable"
            } else {
                "disable"
            },
            g("name")
        ),
        "remove_constraint" => format!("remove constraint “{}”", g("name")),
        "open_tab" => format!("open {}", g("tab")),
        "search_docs" => format!("search docs for “{}”", g("query")),
        "read_doc" => format!("read {}", g("key")),
        "lookup_symbol" => format!("look up “{}”", g("query")),
        "run_optimizer" => "run the optimizer".into(),
        "generate_report" => "write the design report files".into(),
        n => n.replace('_', " "),
    }
}
