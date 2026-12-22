//! Runs one streaming request off the UI thread and reports back over a channel: a thread with
//! ureq on desktop, `fetch` with a streamed body in the browser.

use acd_assistant::{ApiError, Live, Turn};
use serde_json::Value;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc};

pub enum Net {
    Live(Live),
    Done(Result<Turn, ApiError>),
}

pub struct Job {
    pub rx: mpsc::Receiver<Net>,
    pub cancel: Arc<AtomicBool>,
}

/// Send `body` with `key`. `base_url` is a gateway override (desktop only).
pub fn start(ctx: &eframe::egui::Context, key: String, base_url: String, body: Value) -> Job {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let c = cancel.clone();
    let ctx = ctx.clone();
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::thread::Builder::new()
            .name("assistant".into())
            .spawn(move || {
                let real = acd_assistant::transport::Ureq::new(&base_url);
                let t: &dyn acd_assistant::transport::Transport = match mock() {
                    Some(m) => m,
                    None => &real,
                };
                let tx2 = tx.clone();
                let ctx2 = ctx.clone();
                let r = acd_assistant::transport::run_turn(
                    t,
                    &key,
                    &body,
                    &mut |l| {
                        let _ = tx2.send(Net::Live(l));
                        ctx2.request_repaint();
                    },
                    &|| c.load(std::sync::atomic::Ordering::Relaxed),
                );
                let _ = tx.send(Net::Done(r));
                ctx.request_repaint();
            })
            .expect("spawn assistant thread");
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = base_url;
        wasm_bindgen_futures::spawn_local(async move {
            let r = web::fetch_turn(&key, &body, &tx, &ctx, &c).await;
            let _ = tx.send(Net::Done(r));
            ctx.request_repaint();
        });
    }
    Job { rx, cancel }
}

/// Test hook (desktop only): `ACD_UI_ASSISTANT_MOCK=<file.json>` answers every request from a script
/// instead of calling the API, so the whole chat can be exercised and screenshotted without a key or
/// any network. The file is an array of replies, used in order:
/// `[{"text": "...", "tools": [{"id": "t1", "name": "get_solution", "input": {}}]}, ...]`.
#[cfg(not(target_arch = "wasm32"))]
pub fn mock() -> Option<&'static acd_assistant::transport::Mock> {
    use std::sync::OnceLock;
    static M: OnceLock<Option<acd_assistant::transport::Mock>> = OnceLock::new();
    M.get_or_init(|| {
        let path = std::env::var_os("ACD_UI_ASSISTANT_MOCK")?;
        let v: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
        let m = acd_assistant::transport::Mock::default();
        for r in v.as_array()? {
            let text = r["text"].as_str().unwrap_or("");
            let tools: Vec<(String, String, Value)> = r["tools"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|t| {
                            (
                                t["id"].as_str().unwrap_or("t").to_string(),
                                t["name"].as_str().unwrap_or("").to_string(),
                                t["input"].clone(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            let refs: Vec<(&str, &str, Value)> = tools
                .iter()
                .map(|(a, b, c)| (a.as_str(), b.as_str(), c.clone()))
                .collect();
            m.push_sse(acd_assistant::transport::sse_reply(text, &refs, 1500, 120));
        }
        Some(m)
    })
    .as_ref()
}

#[cfg(target_arch = "wasm32")]
mod web {
    use super::*;
    use acd_assistant::wire::{error_from_status, Accumulator, SseParser, API_URL, API_VERSION};
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;

    fn net(e: JsValue) -> ApiError {
        ApiError::Network(format!(
            "{}",
            e.as_string().unwrap_or_else(|| "request failed".into())
        ))
    }

    pub async fn fetch_turn(
        key: &str,
        body: &Value,
        tx: &mpsc::Sender<Net>,
        ctx: &eframe::egui::Context,
        cancel: &AtomicBool,
    ) -> Result<Turn, ApiError> {
        if acd_core::net::offline() {
            return Err(ApiError::Network(acd_core::net::OFFLINE_MESSAGE.into()));
        }
        if key.trim().is_empty() {
            return Err(ApiError::NoKey);
        }
        let window = web_sys::window().ok_or_else(|| ApiError::Network("no window".into()))?;
        let headers = web_sys::Headers::new().map_err(net)?;
        headers.set("x-api-key", key.trim()).map_err(net)?;
        headers.set("anthropic-version", API_VERSION).map_err(net)?;
        headers
            .set("content-type", "application/json")
            .map_err(net)?;
        // Required by Anthropic for calls made straight from a browser with the user's own key.
        headers
            .set("anthropic-dangerous-direct-browser-access", "true")
            .map_err(net)?;
        let init = web_sys::RequestInit::new();
        init.set_method("POST");
        init.set_headers(&headers);
        init.set_mode(web_sys::RequestMode::Cors);
        init.set_body(&JsValue::from_str(&body.to_string()));
        let req = web_sys::Request::new_with_str_and_init(API_URL, &init).map_err(net)?;
        let resp: web_sys::Response = JsFuture::from(window.fetch_with_request(&req))
            .await
            .map_err(|_| ApiError::Network("could not reach api.anthropic.com (offline, blocked by an extension or a firewall?)".into()))?
            .dyn_into()
            .map_err(net)?;
        if !resp.ok() {
            let text = match resp.text() {
                Ok(p) => JsFuture::from(p)
                    .await
                    .ok()
                    .and_then(|v| v.as_string())
                    .unwrap_or_default(),
                Err(_) => String::new(),
            };
            return Err(error_from_status(resp.status(), &text));
        }
        let stream = resp
            .body()
            .ok_or_else(|| ApiError::Protocol("empty response body".into()))?;
        let reader: web_sys::ReadableStreamDefaultReader = stream.get_reader().unchecked_into();
        let mut parser = SseParser::default();
        let mut acc = Accumulator::default();
        let mut pending: Vec<u8> = Vec::new();
        loop {
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                let _ = reader.cancel();
                return Err(ApiError::Cancelled);
            }
            let chunk = JsFuture::from(reader.read()).await.map_err(net)?;
            let done = js_sys::Reflect::get(&chunk, &"done".into())
                .ok()
                .and_then(|d| d.as_bool())
                .unwrap_or(true);
            if done {
                break;
            }
            let value = js_sys::Reflect::get(&chunk, &"value".into()).map_err(net)?;
            pending.extend_from_slice(&js_sys::Uint8Array::new(&value).to_vec());
            let valid = match std::str::from_utf8(&pending) {
                Ok(_) => pending.len(),
                Err(e) => e.valid_up_to(),
            };
            let text = String::from_utf8_lossy(&pending[..valid]).into_owned();
            pending.drain(..valid);
            for data in parser.push(&text) {
                for l in acc.event(&data)? {
                    let _ = tx.send(Net::Live(l));
                }
            }
            ctx.request_repaint();
        }
        acc.finish()
    }
}
