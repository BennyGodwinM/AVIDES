//! Conversation state: message history (append-only, so the prompt cache holds), per-request
//! app snapshot, spend and round limits. No I/O here; the UI drives it.

use crate::spend::{cost_usd, Limits, Spend};
use crate::wire::{
    assistant_message, build_request, tool_results_message, RequestOptions, Turn, Usage,
};
use serde_json::{json, Value};

/// What the app tells the model about itself with each user message.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub tab: String,
    pub project_name: String,
    pub units: String,
    /// Full project file text. Sent only when it changed since the last message.
    pub project_toml: String,
    /// One-paragraph digest of the solution (or why there is none).
    pub solution: String,
    /// Status line or error currently on screen.
    pub status: String,
}

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub struct Call {
    pub id: String,
    pub name: String,
    pub input: Result<Value, String>,
}

pub struct Session {
    pub opts: RequestOptions,
    pub limits: Limits,
    pub spend: Spend,
    pub usage: Usage,
    system: String,
    tools: Vec<Value>,
    messages: Vec<Value>,
    sent_project_hash: Option<u64>,
    rounds: u32,
    /// Tool calls of the last assistant turn that have no result yet.
    pending: Vec<String>,
}

impl Session {
    pub fn new(opts: RequestOptions, limits: Limits) -> Session {
        Session {
            opts,
            limits,
            spend: Spend::default(),
            usage: Usage::default(),
            system: crate::prompt::SYSTEM.to_string(),
            tools: crate::tools::definitions(),
            messages: Vec::new(),
            sent_project_hash: None,
            rounds: 0,
            pending: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    /// Forget the conversation (spend is kept).
    pub fn clear(&mut self) {
        self.messages.clear();
        self.sent_project_hash = None;
        self.rounds = 0;
        self.pending.clear();
    }

    /// Append the user's question with the app snapshot. Resets the round counter.
    pub fn begin_user_message(&mut self, snap: &Snapshot, question: &str) {
        self.abandon_pending();
        let h = fnv(&snap.project_toml);
        let project = if self.sent_project_hash == Some(h) {
            "(project file unchanged since your last look; call get_project for any part)"
                .to_string()
        } else {
            self.sent_project_hash = Some(h);
            format!("```toml\n{}\n```", snap.project_toml.trim_end())
        };
        let state = format!(
            "<app_state>\ntab: {}\nproject: {} (units shown: {})\nstatus: {}\nsolution: {}\nproject_file: {}\n</app_state>",
            snap.tab,
            snap.project_name,
            snap.units,
            if snap.status.is_empty() { "-" } else { &snap.status },
            snap.solution,
            project
        );
        self.messages.push(json!({"role": "user", "content": [
            {"type": "text", "text": state},
            {"type": "text", "text": question},
        ]}));
        self.rounds = 0;
    }

    /// The next request body.
    pub fn request(&self) -> Value {
        build_request(&self.opts, &self.system, &self.tools, &self.messages)
    }

    /// `Err(reason)` when another model call must not be made.
    pub fn may_call(&self, unix: u64) -> Result<(), String> {
        if let Some(r) = self.spend.blocked(&self.limits, unix) {
            return Err(r);
        }
        if self.limits.max_rounds > 0 && self.rounds >= self.limits.max_rounds {
            return Err(format!(
                "Stopped after {} model calls for one message (the limit in Settings). Send another message to continue.",
                self.rounds
            ));
        }
        Ok(())
    }

    /// Record a finished turn: history, usage, spend. Returns its tool calls.
    pub fn accept_turn(&mut self, turn: &Turn, unix: u64) -> Vec<Call> {
        self.rounds += 1;
        self.usage.add(&turn.usage);
        self.spend
            .record(cost_usd(&self.opts.model, &turn.usage), unix);
        self.messages.push(assistant_message(turn));
        let calls: Vec<Call> = turn
            .tool_calls()
            .into_iter()
            .map(|(id, name, input)| Call { id, name, input })
            .collect();
        self.pending = calls.iter().map(|c| c.id.clone()).collect();
        calls
    }

    /// A failed request leaves the history as it was before the request.
    pub fn push_tool_results(&mut self, results: &[(String, String, bool)]) {
        self.messages.push(tool_results_message(results));
        self.pending.clear();
    }

    /// Give every unanswered tool call a cancelled result so the history stays valid.
    pub fn abandon_pending(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let r: Vec<(String, String, bool)> = self
            .pending
            .drain(..)
            .map(|id| (id, "The user cancelled before this ran.".to_string(), true))
            .collect();
        self.messages.push(tool_results_message(&r));
    }

    /// Drop the last user message (and anything after it) when a request failed before any answer.
    pub fn rollback_last_user_message(&mut self) {
        while let Some(m) = self.messages.last() {
            let is_question = m["role"] == "user"
                && m["content"]
                    .as_array()
                    .is_some_and(|c| c.iter().any(|b| b["type"] == "text"));
            self.messages.pop();
            if is_question {
                break;
            }
        }
        self.pending.clear();
        self.sent_project_hash = None;
    }

    pub fn message_count(&self) -> usize {
        self.messages.len()
    }
}
