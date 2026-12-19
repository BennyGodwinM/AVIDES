//! Reference sync server for AVIDES cloud sync (issue 175, build-plan step 2).
//!
//! Implements `GET /v1/items?since=`, `GET|PUT|DELETE /v1/items/<id>` over a directory store with
//! bearer device tokens. `POST /v1/auth/device` (browser-approved sign-in) is not implemented in this
//! slice: tokens come from `acd-sync-server token`. One data directory is one account.
//! The server speaks plain HTTP; put a TLS-terminating reverse proxy in front of it for real use.

pub mod auth;
pub mod store;

use acd_sync::model::{ItemMeta, PutRequest};
use acd_sync::{SyncError, Transport};
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;
use store::Store;

/// Largest request body accepted (one project file is tens of kilobytes).
pub const MAX_BODY: usize = 8 * 1024 * 1024;

pub struct App {
    pub data_dir: PathBuf,
    pub store: Store,
}

impl App {
    pub fn open(data_dir: PathBuf) -> Result<App, SyncError> {
        let store = Store::open(&data_dir)?;
        Ok(App { data_dir, store })
    }
}

pub struct Response {
    pub status: u16,
    pub body: String,
}

fn json<T: serde::Serialize>(status: u16, v: &T) -> Response {
    Response {
        status,
        body: serde_json::to_string(v).unwrap(),
    }
}

fn err(status: u16, msg: &str) -> Response {
    json(status, &serde_json::json!({ "error": msg }))
}

fn from_sync<T: serde::Serialize>(r: Result<T, SyncError>) -> Response {
    match r {
        Ok(v) => json(200, &v),
        Err(SyncError::Conflict(m)) => json::<ItemMeta>(409, &m),
        Err(SyncError::NotFound) => err(404, "not found"),
        Err(SyncError::Invalid(m)) => err(400, &m),
        Err(e) => err(500, &e.to_string()),
    }
}

fn query_u64(query: &str, key: &str) -> Option<u64> {
    query
        .split('&')
        .filter_map(|p| p.split_once('='))
        .find(|(k, _)| *k == key)
        .and_then(|(_, v)| v.parse().ok())
}

/// Route one request. Pure of any socket code so it can be tested directly.
pub fn handle(
    app: &App,
    method: &str,
    url: &str,
    auth_header: Option<&str>,
    body: &str,
) -> Response {
    if !auth::check(&app.data_dir, auth_header) {
        return err(401, "missing or unknown device token");
    }
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    if path == "/v1/items" && method == "GET" {
        return from_sync(app.store.list(query_u64(query, "since").unwrap_or(0)));
    }
    if let Some(id) = path.strip_prefix("/v1/items/") {
        return match method {
            "GET" => from_sync(app.store.get(id)),
            "PUT" => match serde_json::from_str::<PutRequest>(body) {
                Ok(req) => from_sync(app.store.put(id, &req)),
                Err(e) => err(400, &format!("bad body: {e}")),
            },
            "DELETE" => match query_u64(query, "base_revision") {
                Some(b) => from_sync(app.store.delete(id, b)),
                None => err(400, "base_revision is required"),
            },
            _ => err(405, "method not allowed"),
        };
    }
    if path == "/v1/auth/device" {
        return err(
            501,
            "device sign-in is not implemented; issue a token with `acd-sync-server token`",
        );
    }
    err(404, "unknown path")
}

/// A running server; dropping it does not stop it, call [`Running::stop`].
pub struct Running {
    server: Arc<tiny_http::Server>,
    workers: Vec<JoinHandle<()>>,
}

impl Running {
    pub fn addr(&self) -> std::net::SocketAddr {
        self.server.server_addr().to_ip().expect("ip listener")
    }
    pub fn stop(self) {
        for _ in 0..self.workers.len() {
            self.server.unblock();
        }
        for w in self.workers {
            let _ = w.join();
        }
    }
    /// Block until the workers exit (they only do on `stop`).
    pub fn wait(self) {
        for w in self.workers {
            let _ = w.join();
        }
    }
}

pub fn serve(listen: &str, app: Arc<App>, workers: usize) -> Result<Running, String> {
    let server = Arc::new(tiny_http::Server::http(listen).map_err(|e| e.to_string())?);
    let mut handles = Vec::new();
    for _ in 0..workers.max(1) {
        let (s, a) = (server.clone(), app.clone());
        handles.push(std::thread::spawn(move || {
            while let Ok(mut req) = s.recv() {
                let method = req.method().as_str().to_string();
                let url = req.url().to_string();
                let auth = req
                    .headers()
                    .iter()
                    .find(|h| h.field.equiv("Authorization"))
                    .map(|h| h.value.as_str().to_string());
                let too_big = req.body_length().is_some_and(|n| n > MAX_BODY);
                let mut body = String::new();
                let resp = if !auth::check(&a.data_dir, auth.as_deref()) {
                    // Refuse before reading the body: an unauthenticated client must not make us
                    // read megabytes.
                    err(401, "missing or unknown device token")
                } else if too_big {
                    err(413, "body too large")
                } else if req
                    .as_reader()
                    .take(MAX_BODY as u64 + 1)
                    .read_to_string(&mut body)
                    .is_err()
                    || body.len() > MAX_BODY
                {
                    err(400, "unreadable or oversized body")
                } else {
                    handle(&a, &method, &url, auth.as_deref(), &body)
                };
                let ct = tiny_http::Header::from_bytes("Content-Type", "application/json").unwrap();
                let _ = req.respond(
                    tiny_http::Response::from_string(resp.body)
                        .with_status_code(resp.status)
                        .with_header(ct),
                );
            }
        }));
    }
    Ok(Running {
        server,
        workers: handles,
    })
}
