//! A tiny WebAssembly module that the browser build loads inside a Web Worker, so the slow Argon2id key
//! derivation never blocks the page. It is separate from the app's own wasm because that one starts the
//! whole UI when it loads, which a worker cannot do.
//!
//! `crypto(op, text, pass)` takes `op` = "seal" or "open" and answers with JSON: `{"ok": "<text>"}` or
//! `{"err": "<words>"}`. Content that is not encrypted passes through "open" unchanged.

use acd_sync::{crypto::is_encrypted, Cipher};
use wasm_bindgen::prelude::*;

/// The work itself, a plain function so native tests can call it.
pub fn run(op: &str, text: &str, pass: &str) -> Result<String, String> {
    match op {
        "open" => {
            if !is_encrypted(text) {
                return Ok(text.to_string());
            }
            if pass.is_empty() {
                return Err("This project is encrypted. Turn on \"Encrypt project content\" and type the passphrase first.".into());
            }
            Cipher::new(pass)
                .and_then(|c| c.open(text))
                .map_err(|e| e.to_string())
        }
        "seal" => Cipher::new(pass)
            .and_then(|c| c.seal(text))
            .map_err(|e| e.to_string()),
        other => Err(format!("unknown operation {other}")),
    }
}

#[wasm_bindgen]
pub fn crypto(op: &str, text: &str, pass: &str) -> String {
    match run(op, text, pass) {
        Ok(t) => serde_json::json!({ "ok": t }),
        Err(e) => serde_json::json!({ "err": e }),
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_then_open_and_failures() {
        let sealed = run("seal", "wing = 2", "pw").unwrap();
        assert!(is_encrypted(&sealed));
        assert_eq!(run("open", &sealed, "pw").unwrap(), "wing = 2");
        assert!(run("open", &sealed, "bad")
            .unwrap_err()
            .contains("wrong passphrase"));
        assert!(run("open", &sealed, "")
            .unwrap_err()
            .contains("passphrase first"));
        assert_eq!(run("open", "plain = 1", "").unwrap(), "plain = 1");
        let v: serde_json::Value = serde_json::from_str(&crypto("open", "plain = 1", "")).unwrap();
        assert_eq!(v["ok"], "plain = 1");
        assert!(run("nope", "", "").is_err());
    }
}
