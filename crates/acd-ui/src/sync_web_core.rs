//! Browser sync, the parts that are plain data handling (no network, no DOM) so they can be unit tested
//! on any platform. The fetch calls and the window live in `sync_ui_web.rs`.
//!
//! The browser has no folder to sync, so it works on whole projects: list what the server holds, open one,
//! save the open one. The wire format is the same `/v1/items` protocol the desktop uses.

// Used by the wasm build; on other platforms only the unit tests compile this file.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use serde::Deserialize;

/// The hosted AVIDES server (same address as `acd_sync::http::DEFAULT_SERVER_URL`; the browser build does
/// not link the native sync crate).
pub const DEFAULT_SERVER_URL: &str = "https://pseoxrwegsefwxmvlibp.supabase.co/functions/v1/sync";

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Item {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub revision: u64,
    #[serde(default)]
    pub deleted: bool,
}

#[derive(Deserialize)]
struct List {
    items: Vec<Item>,
}

/// Live (not deleted) projects from a `GET /v1/items` answer, sorted by name.
pub fn parse_projects(body: &str) -> Result<Vec<Item>, String> {
    let l: List = serde_json::from_str(body)
        .map_err(|_| "The server answered, but not like an AVIDES sync server.".to_string())?;
    let mut v: Vec<Item> = l
        .items
        .into_iter()
        .filter(|i| i.kind == "project" && !i.deleted)
        .collect();
    v.sort_by_key(|a| a.name.to_lowercase());
    Ok(v)
}

/// `content` of a `GET /v1/items/<id>` answer.
pub fn parse_content(body: &str) -> Result<String, String> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    v["content"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "The server's answer had no content.".into())
}

/// Body of a `PUT /v1/items/<id>`.
pub fn put_body(name: &str, base_revision: Option<u64>, content: &str) -> String {
    serde_json::json!({
        "kind": "project", "name": name, "base_revision": base_revision, "content": content
    })
    .to_string()
}

/// A random id in the server's alphabet from a source of 0..1 floats (`Math.random` in the browser).
pub fn new_id(mut rnd: impl FnMut() -> f64) -> String {
    let mut s = String::from("w");
    for _ in 0..24 {
        s.push(char::from_digit((rnd() * 16.0) as u32 % 16, 16).unwrap_or('0'));
    }
    s
}

pub fn conflict_name(name: &str, date: &str) -> String {
    format!("{name} (conflict from web, {date})")
}

/// The server never holds anything the browser can open if the desktop encrypted it.
pub fn looks_encrypted(content: &str) -> bool {
    !content.contains('=') && !content.contains('[')
}

/// Plain words for an HTTP failure.
pub fn explain(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v["error"].as_str().map(str::to_string))
        .unwrap_or_default();
    match status {
        0 => "Could not reach the server. Check your connection.".into(),
        401 => "The server did not accept this device. Pair it again with a new code.".into(),
        403 => "That pairing code is wrong or has expired. Ask for a new one.".into(),
        404 => "The server does not have that project any more.".into(),
        429 => "Too many wrong codes. Wait ten minutes and try again.".into(),
        _ => format!("The server answered with an error ({status}): {detail}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_live_projects_sorted() {
        let body = r#"{"cursor":9,"items":[
            {"id":"b","kind":"project","name":"wing","revision":2,"hash":"x","deleted":false},
            {"id":"a","kind":"project","name":"Alpha","revision":1,"hash":"x","deleted":false},
            {"id":"c","kind":"project","name":"gone","revision":3,"hash":"x","deleted":true},
            {"id":"d","kind":"setting","name":"settings","revision":1,"hash":"x","deleted":false}]}"#;
        let v = parse_projects(body).unwrap();
        assert_eq!(
            v.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
            ["Alpha", "wing"]
        );
        assert!(parse_projects("<html>").is_err());
    }

    #[test]
    fn put_body_and_ids() {
        let b: serde_json::Value = serde_json::from_str(&put_body("n", None, "a=1")).unwrap();
        assert_eq!(b["kind"], "project");
        assert!(b["base_revision"].is_null());
        let b: serde_json::Value = serde_json::from_str(&put_body("n", Some(4), "")).unwrap();
        assert_eq!(b["base_revision"], 4);
        let mut k = 0.0;
        let id = new_id(|| {
            k += 0.037;
            k % 1.0
        });
        assert_eq!(id.len(), 25);
        assert!(id.bytes().all(|c| c.is_ascii_alphanumeric()));
    }

    #[test]
    fn words_for_errors() {
        assert!(explain(401, "").contains("Pair it again"));
        assert!(explain(500, r#"{"error":"boom"}"#).contains("boom"));
        assert_eq!(parse_content(r#"{"content":"a=1"}"#).unwrap(), "a=1");
        assert!(looks_encrypted("AVX1:abcdef"));
        assert!(!looks_encrypted("name = \"x\"\n[a]\nb=1"));
    }
}
