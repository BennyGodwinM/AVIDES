//! Messages API wire format: request builder, server-sent-event parser and the accumulator that
//! turns a stream into one finished assistant turn.
//!
//! Messages are kept as `serde_json::Value` on purpose. The API returns content blocks (thinking
//! with signatures, tool_use, text) that must be sent back unchanged on the next request, and new
//! block types appear over time; a closed Rust enum would drop what it does not know.

use serde_json::{json, Value};

pub const API_URL: &str = "https://api.anthropic.com/v1/messages";
pub const API_VERSION: &str = "2023-06-01";

/// What the user may tune per request.
#[derive(Clone, Debug)]
pub struct RequestOptions {
    pub model: String,
    pub max_tokens: u32,
    /// `low` | `medium` | `high` | `xhigh` | `max`; empty leaves the model default.
    pub effort: String,
}

impl Default for RequestOptions {
    fn default() -> Self {
        RequestOptions {
            model: crate::spend::DEFAULT_MODEL.into(),
            max_tokens: 16_000,
            effort: "medium".into(),
        }
    }
}

/// Build the JSON body of one streaming request. The conversation is append-only, so the cached
/// prefix (tools, system, earlier turns) stays byte-identical between turns; top-level automatic
/// caching moves the breakpoint to the last block.
pub fn build_request(
    opts: &RequestOptions,
    system: &str,
    tools: &[Value],
    messages: &[Value],
) -> Value {
    let mut body = json!({
        "model": opts.model,
        "max_tokens": opts.max_tokens,
        "stream": true,
        "system": system,
        "tools": tools,
        "messages": messages,
        "cache_control": {"type": "ephemeral"},
        "thinking": {"type": "adaptive"},
    });
    if !opts.effort.is_empty() {
        body["output_config"] = json!({"effort": opts.effort});
    }
    body
}

/// Token counts of one request, as the API reports them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

impl Usage {
    pub fn add(&mut self, o: &Usage) {
        self.input += o.input;
        self.output += o.output;
        self.cache_read += o.cache_read;
        self.cache_write += o.cache_write;
    }
}

/// Something the UI wants to show while the turn is still streaming.
#[derive(Clone, Debug, PartialEq)]
pub enum Live {
    Text(String),
    /// A tool call began (name only; the input arrives as it streams).
    ToolStart(String),
    /// The model is thinking (no text is shown).
    Thinking,
}

/// A finished assistant turn.
#[derive(Clone, Debug, Default)]
pub struct Turn {
    /// The content blocks exactly as the API returned them; append as the assistant message.
    pub content: Vec<Value>,
    pub stop_reason: String,
    /// Refusal category, when `stop_reason` is `refusal`.
    pub refusal_category: Option<String>,
    pub usage: Usage,
}

impl Turn {
    pub fn text(&self) -> String {
        self.content
            .iter()
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("")
    }

    /// `(id, name, input)` of each tool call, in order. A call whose streamed input did not parse
    /// has `Err` with the reason, so the caller can return an error result for it.
    pub fn tool_calls(&self) -> Vec<(String, String, Result<Value, String>)> {
        self.content
            .iter()
            .filter(|b| b["type"] == "tool_use")
            .map(|b| {
                let id = b["id"].as_str().unwrap_or("").to_string();
                let name = b["name"].as_str().unwrap_or("").to_string();
                let input = match b.get("_input_error").and_then(Value::as_str) {
                    Some(e) => Err(e.to_string()),
                    None => Ok(b["input"].clone()),
                };
                (id, name, input)
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ApiError {
    #[error("no API key is set")]
    NoKey,
    #[error("the API key was rejected (401). Check it in Settings.")]
    Unauthorized,
    #[error("rate limited (429): {0}")]
    RateLimited(String),
    #[error("the API is overloaded (529): {0}")]
    Overloaded(String),
    #[error("API error {status}: {message}")]
    Api { status: u16, message: String },
    #[error("cancelled")]
    Cancelled,
    #[error("network error: {0}")]
    Network(String),
    #[error("bad response from the API: {0}")]
    Protocol(String),
}

/// Map an HTTP status and body text to an error.
pub fn error_from_status(status: u16, body: &str) -> ApiError {
    let message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_string))
        .unwrap_or_else(|| body.chars().take(300).collect());
    match status {
        401 | 403 => ApiError::Unauthorized,
        429 => ApiError::RateLimited(message),
        529 => ApiError::Overloaded(message),
        _ => ApiError::Api { status, message },
    }
}

/// Incremental server-sent-event parser: feed raw text chunks, get complete `data:` payloads.
#[derive(Default)]
pub struct SseParser {
    buf: String,
}

impl SseParser {
    pub fn push(&mut self, chunk: &str) -> Vec<String> {
        self.buf.push_str(chunk);
        let mut out = Vec::new();
        while let Some(i) = self.buf.find('\n') {
            let line: String = self.buf.drain(..=i).collect();
            let line = line.trim_end_matches(['\n', '\r']);
            if let Some(d) = line.strip_prefix("data:") {
                out.push(d.trim_start().to_string());
            }
        }
        out
    }
}

/// Builds a [`Turn`] from stream events.
#[derive(Default)]
pub struct Accumulator {
    blocks: Vec<Value>,
    /// Partial tool-input JSON per block index.
    partial: Vec<String>,
    turn: Turn,
    pub done: bool,
}

impl Accumulator {
    /// Apply one event payload (the JSON after `data:`); returns what to show live.
    pub fn event(&mut self, data: &str) -> Result<Vec<Live>, ApiError> {
        let v: Value = serde_json::from_str(data).map_err(|e| ApiError::Protocol(e.to_string()))?;
        let mut live = Vec::new();
        match v["type"].as_str().unwrap_or("") {
            "message_start" => {
                let u = &v["message"]["usage"];
                self.turn.usage.input = u["input_tokens"].as_u64().unwrap_or(0);
                self.turn.usage.cache_read = u["cache_read_input_tokens"].as_u64().unwrap_or(0);
                self.turn.usage.cache_write =
                    u["cache_creation_input_tokens"].as_u64().unwrap_or(0);
                self.turn.usage.output = u["output_tokens"].as_u64().unwrap_or(0);
            }
            "content_block_start" => {
                let i = v["index"].as_u64().unwrap_or(0) as usize;
                let mut b = v["content_block"].clone();
                match b["type"].as_str() {
                    Some("tool_use") => {
                        live.push(Live::ToolStart(b["name"].as_str().unwrap_or("").into()));
                        b["input"] = json!({});
                    }
                    Some("text") => {
                        b["text"] = json!("");
                    }
                    Some("thinking") => live.push(Live::Thinking),
                    _ => {}
                }
                while self.blocks.len() <= i {
                    self.blocks.push(Value::Null);
                    self.partial.push(String::new());
                }
                self.blocks[i] = b;
            }
            "content_block_delta" => {
                let i = v["index"].as_u64().unwrap_or(0) as usize;
                let d = &v["delta"];
                let Some(b) = self.blocks.get_mut(i) else {
                    return Err(ApiError::Protocol("delta for an unknown block".into()));
                };
                match d["type"].as_str().unwrap_or("") {
                    "text_delta" => {
                        let t = d["text"].as_str().unwrap_or("");
                        let cur = b["text"].as_str().unwrap_or("").to_string();
                        b["text"] = json!(cur + t);
                        live.push(Live::Text(t.to_string()));
                    }
                    "input_json_delta" => {
                        self.partial[i].push_str(d["partial_json"].as_str().unwrap_or(""))
                    }
                    "thinking_delta" => {
                        let cur = b["thinking"].as_str().unwrap_or("").to_string();
                        b["thinking"] = json!(cur + d["thinking"].as_str().unwrap_or(""));
                    }
                    "signature_delta" => {
                        let cur = b["signature"].as_str().unwrap_or("").to_string();
                        b["signature"] = json!(cur + d["signature"].as_str().unwrap_or(""));
                    }
                    _ => {}
                }
            }
            "content_block_stop" => {
                let i = v["index"].as_u64().unwrap_or(0) as usize;
                if let Some(b) = self.blocks.get_mut(i) {
                    if b["type"] == "tool_use" {
                        let p = self.partial[i].trim();
                        if p.is_empty() {
                            b["input"] = json!({});
                        } else {
                            match serde_json::from_str::<Value>(p) {
                                Ok(x) => b["input"] = x,
                                Err(e) => {
                                    b["input"] = json!({});
                                    b["_input_error"] =
                                        json!(format!("tool input was not valid JSON: {e}"));
                                }
                            }
                        }
                    }
                }
            }
            "message_delta" => {
                if let Some(s) = v["delta"]["stop_reason"].as_str() {
                    self.turn.stop_reason = s.to_string();
                }
                if let Some(c) = v["delta"]["stop_details"]["category"].as_str() {
                    self.turn.refusal_category = Some(c.to_string());
                }
                if let Some(o) = v["usage"]["output_tokens"].as_u64() {
                    self.turn.usage.output = o;
                }
            }
            "message_stop" => self.done = true,
            "error" => {
                let msg = v["error"]["message"]
                    .as_str()
                    .unwrap_or("stream error")
                    .to_string();
                return Err(match v["error"]["type"].as_str() {
                    Some("overloaded_error") => ApiError::Overloaded(msg),
                    Some("rate_limit_error") => ApiError::RateLimited(msg),
                    _ => ApiError::Api {
                        status: 0,
                        message: msg,
                    },
                });
            }
            _ => {}
        }
        Ok(live)
    }

    pub fn finish(mut self) -> Result<Turn, ApiError> {
        if !self.done {
            return Err(ApiError::Protocol(
                "the stream ended before the message was complete".into(),
            ));
        }
        self.turn.content = self.blocks.into_iter().filter(|b| !b.is_null()).collect();
        Ok(self.turn)
    }
}

/// The content to send back for a finished turn: strips the private `_input_error` marker.
pub fn assistant_message(turn: &Turn) -> Value {
    let content: Vec<Value> = turn
        .content
        .iter()
        .map(|b| {
            let mut b = b.clone();
            if let Some(o) = b.as_object_mut() {
                o.remove("_input_error");
            }
            b
        })
        .collect();
    json!({"role": "assistant", "content": content})
}

/// A user message carrying tool results, one block per call, in call order.
pub fn tool_results_message(results: &[(String, String, bool)]) -> Value {
    let blocks: Vec<Value> = results
        .iter()
        .map(|(id, text, is_error)| {
            let mut b = json!({"type": "tool_result", "tool_use_id": id, "content": text});
            if *is_error {
                b["is_error"] = json!(true);
            }
            b
        })
        .collect();
    json!({"role": "user", "content": blocks})
}
