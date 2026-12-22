//! Transports: where a request body goes. `Transport::stream` blocks and feeds raw response text
//! to a callback; the browser build has its own fetch-based path in the UI crate and shares the
//! parser and accumulator. [`Mock`] replays canned streams for tests.

#[cfg(feature = "http")]
use crate::wire::error_from_status;
use crate::wire::{Accumulator, ApiError, Live, SseParser, Turn};
use serde_json::Value;

pub trait Transport: Send + Sync {
    /// Send `body` and call `on_chunk` with response text as it arrives; it returns `false` to stop
    /// reading (the user cancelled). Non-2xx statuses are returned as errors before any chunk.
    fn stream(
        &self,
        key: &str,
        body: &Value,
        on_chunk: &mut dyn FnMut(&str) -> bool,
    ) -> Result<(), ApiError>;
}

/// Run one request: stream it, call `on_live` for each visible update, return the finished turn.
pub fn run_turn(
    t: &dyn Transport,
    key: &str,
    body: &Value,
    on_live: &mut dyn FnMut(Live),
    cancelled: &dyn Fn() -> bool,
) -> Result<Turn, ApiError> {
    if key.trim().is_empty() {
        return Err(ApiError::NoKey);
    }
    let mut parser = SseParser::default();
    let mut acc = Accumulator::default();
    let mut err: Option<ApiError> = None;
    let mut stopped = false;
    t.stream(key, body, &mut |chunk| {
        if cancelled() {
            stopped = true;
            return false;
        }
        for data in parser.push(chunk) {
            if err.is_some() {
                return false;
            }
            match acc.event(&data) {
                Ok(live) => live.into_iter().for_each(&mut *on_live),
                Err(e) => err = Some(e),
            }
        }
        err.is_none()
    })?;
    if stopped {
        return Err(ApiError::Cancelled);
    }
    if let Some(e) = err {
        return Err(e);
    }
    acc.finish()
}

/// Replays queued responses (each a full SSE text) and records the request bodies it was sent.
#[derive(Default)]
pub struct Mock {
    pub replies: std::sync::Mutex<std::collections::VecDeque<Result<String, ApiError>>>,
    pub seen: std::sync::Mutex<Vec<Value>>,
}

impl Mock {
    pub fn push_sse(&self, sse: String) {
        self.replies.lock().unwrap().push_back(Ok(sse));
    }
    pub fn push_err(&self, e: ApiError) {
        self.replies.lock().unwrap().push_back(Err(e));
    }
}

impl Transport for Mock {
    fn stream(
        &self,
        _key: &str,
        body: &Value,
        on_chunk: &mut dyn FnMut(&str) -> bool,
    ) -> Result<(), ApiError> {
        self.seen.lock().unwrap().push(body.clone());
        match self.replies.lock().unwrap().pop_front() {
            Some(Ok(s)) => {
                // Deliver in awkward 7-byte pieces to exercise the incremental parser.
                let mut i = 0;
                while i < s.len() {
                    let mut j = (i + 7).min(s.len());
                    while !s.is_char_boundary(j) {
                        j += 1;
                    }
                    if !on_chunk(&s[i..j]) {
                        return Ok(());
                    }
                    i = j;
                }
                Ok(())
            }
            Some(Err(e)) => Err(e),
            None => Err(ApiError::Network("mock has no more replies".into())),
        }
    }
}

/// Build the SSE text of a reply, for tests: text, and optionally tool calls `(id, name, input)`.
pub fn sse_reply(
    text: &str,
    tools: &[(&str, &str, Value)],
    input_tokens: u64,
    output_tokens: u64,
) -> String {
    use serde_json::json;
    let mut s = String::new();
    let mut ev = |v: Value| {
        s.push_str("event: x\ndata: ");
        s.push_str(&v.to_string());
        s.push_str("\n\n");
    };
    ev(
        json!({"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":input_tokens,"output_tokens":1,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}),
    );
    let mut idx = 0;
    if !text.is_empty() {
        ev(
            json!({"type":"content_block_start","index":idx,"content_block":{"type":"text","text":""}}),
        );
        let mid = text.len() / 2;
        let mid = (0..=mid)
            .rev()
            .find(|i| text.is_char_boundary(*i))
            .unwrap_or(0);
        for part in [&text[..mid], &text[mid..]] {
            ev(
                json!({"type":"content_block_delta","index":idx,"delta":{"type":"text_delta","text":part}}),
            );
        }
        ev(json!({"type":"content_block_stop","index":idx}));
        idx += 1;
    }
    for (id, name, input) in tools {
        ev(
            json!({"type":"content_block_start","index":idx,"content_block":{"type":"tool_use","id":id,"name":name,"input":{}}}),
        );
        let j = input.to_string();
        let mid = j.len() / 2;
        for part in [&j[..mid], &j[mid..]] {
            ev(
                json!({"type":"content_block_delta","index":idx,"delta":{"type":"input_json_delta","partial_json":part}}),
            );
        }
        ev(json!({"type":"content_block_stop","index":idx}));
        idx += 1;
    }
    let stop = if tools.is_empty() {
        "end_turn"
    } else {
        "tool_use"
    };
    ev(
        json!({"type":"message_delta","delta":{"stop_reason":stop},"usage":{"output_tokens":output_tokens}}),
    );
    ev(json!({"type":"message_stop"}));
    s
}

#[cfg(feature = "http")]
pub use native::Ureq;

#[cfg(feature = "http")]
mod native {
    use super::*;
    use std::io::Read;
    use std::time::Duration;

    /// HTTPS to api.anthropic.com (or `base_url`, e.g. a corporate proxy) through ureq.
    pub struct Ureq {
        pub url: String,
        agent: ureq::Agent,
    }

    impl Ureq {
        pub fn new(base_url: &str) -> Ureq {
            let base = base_url.trim_end_matches('/');
            let url = if base.is_empty() {
                crate::wire::API_URL.to_string()
            } else {
                format!("{base}/v1/messages")
            };
            Ureq {
                url,
                agent: ureq::AgentBuilder::new()
                    .timeout_connect(Duration::from_secs(15))
                    // No total timeout: a long answer streams for minutes. Stalls are caught by the read timeout.
                    .timeout_read(Duration::from_secs(120))
                    .build(),
            }
        }
    }

    impl Transport for Ureq {
        fn stream(
            &self,
            key: &str,
            body: &Value,
            on_chunk: &mut dyn FnMut(&str) -> bool,
        ) -> Result<(), ApiError> {
            if acd_core::net::offline() {
                return Err(ApiError::Network(acd_core::net::OFFLINE_MESSAGE.into()));
            }
            let res = self
                .agent
                .post(&self.url)
                .set("x-api-key", key.trim())
                .set("anthropic-version", crate::wire::API_VERSION)
                .set("content-type", "application/json")
                .send_string(&body.to_string());
            let resp = match res {
                Ok(r) => r,
                Err(ureq::Error::Status(code, r)) => {
                    return Err(error_from_status(
                        code,
                        &r.into_string().unwrap_or_default(),
                    ))
                }
                Err(e) => return Err(ApiError::Network(e.to_string())),
            };
            let mut reader = resp.into_reader();
            let mut buf = [0u8; 4096];
            let mut pending: Vec<u8> = Vec::new();
            loop {
                let n = reader
                    .read(&mut buf)
                    .map_err(|e| ApiError::Network(e.to_string()))?;
                if n == 0 {
                    break;
                }
                pending.extend_from_slice(&buf[..n]);
                // Hand over whole UTF-8 sequences only.
                let valid = match std::str::from_utf8(&pending) {
                    Ok(_) => pending.len(),
                    Err(e) => e.valid_up_to(),
                };
                if valid > 0 {
                    let keep_going = on_chunk(std::str::from_utf8(&pending[..valid]).unwrap());
                    pending.drain(..valid);
                    if !keep_going {
                        return Ok(());
                    }
                }
            }
            Ok(())
        }
    }
}
