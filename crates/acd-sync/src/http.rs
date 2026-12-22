//! HTTP client for the protocol in the design note. Plain `http://` and `https://` URLs both work; the
//! reference server speaks plain HTTP and expects a reverse proxy for TLS.

use crate::model::*;
use crate::transport::{SyncError, Transport};
use std::time::Duration;

pub struct HttpTransport {
    base: String,
    token: String,
    agent: ureq::Agent,
}

impl HttpTransport {
    pub fn new(base_url: &str, token: &str) -> Self {
        HttpTransport {
            base: base_url.trim_end_matches('/').to_string(),
            token: token.to_string(),
            agent: ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(30))
                .build(),
        }
    }

    /// The only way to build a request, so offline mode covers every call.
    fn req(&self, method: &str, path: &str) -> Result<ureq::Request, SyncError> {
        refuse_offline()?;
        Ok(self
            .agent
            .request(method, &format!("{}{}", self.base, path))
            .set("Authorization", &format!("Bearer {}", self.token)))
    }

    fn finish(res: Result<ureq::Response, ureq::Error>) -> Result<ureq::Response, SyncError> {
        match res {
            Ok(r) => Ok(r),
            Err(ureq::Error::Status(401, _)) => Err(SyncError::Unauthorized),
            Err(ureq::Error::Status(404, _)) => Err(SyncError::NotFound),
            Err(ureq::Error::Status(409, r)) => match r.into_json::<ItemMeta>() {
                Ok(m) => Err(SyncError::Conflict(m)),
                Err(e) => Err(SyncError::Transport(format!("bad 409 body: {e}"))),
            },
            Err(ureq::Error::Status(code, r)) => {
                let body = r.into_string().unwrap_or_default();
                Err(SyncError::Transport(format!("HTTP {code}: {body}")))
            }
            Err(e) => Err(SyncError::Transport(e.to_string())),
        }
    }

    fn json<T: serde::de::DeserializeOwned>(r: ureq::Response) -> Result<T, SyncError> {
        r.into_json()
            .map_err(|e| SyncError::Transport(format!("bad response: {e}")))
    }

    fn check_id(id: &str) -> Result<(), SyncError> {
        if valid_id(id) {
            Ok(())
        } else {
            Err(SyncError::Invalid(format!("bad item id {id:?}")))
        }
    }
}

/// The hosted AVIDES sync server (a free Supabase project, see docs/workflow/cloud-sync.md). A public
/// address, not a secret: it only answers to device tokens and one-time pairing codes.
pub const DEFAULT_SERVER_URL: &str = "https://pseoxrwegsefwxmvlibp.supabase.co/functions/v1/sync";

/// What a pairing code can be traded for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paired {
    pub token: String,
    pub token_id: String,
}

/// A code shown on a paired device, good for one new device for a few minutes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    pub code: String,
    pub expires_in_secs: u64,
}

fn refuse_offline() -> Result<(), SyncError> {
    if acd_core::net::offline() {
        return Err(SyncError::Transport(acd_core::net::OFFLINE_MESSAGE.into()));
    }
    Ok(())
}

fn error_text(r: ureq::Response) -> String {
    r.into_json::<serde_json::Value>()
        .ok()
        .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
        .unwrap_or_default()
}

/// Trade a pairing code for this device's own token. The code needs no token (it is the credential).
pub fn pair_claim(base_url: &str, code: &str, device: &str) -> Result<Paired, SyncError> {
    refuse_offline()?;
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(30))
        .build();
    let url = format!("{}/v1/pair/claim", base_url.trim_end_matches('/'));
    let res = agent
        .post(&url)
        .send_json(serde_json::json!({ "code": code, "label": device }));
    match res {
        Ok(r) => {
            let v: serde_json::Value = r
                .into_json()
                .map_err(|e| SyncError::Transport(format!("bad response: {e}")))?;
            match (v["token"].as_str(), v["token_id"].as_str()) {
                (Some(t), Some(i)) => Ok(Paired {
                    token: t.to_string(),
                    token_id: i.to_string(),
                }),
                _ => Err(SyncError::Transport("pairing reply had no token".into())),
            }
        }
        Err(ureq::Error::Status(403, _)) => Err(SyncError::Invalid(
            "that pairing code is wrong or has expired".into(),
        )),
        Err(ureq::Error::Status(429, _)) => Err(SyncError::Invalid(
            "too many wrong codes; wait ten minutes and try again".into(),
        )),
        Err(ureq::Error::Status(404 | 501, _)) => Err(SyncError::Invalid(
            "this server does not support pairing; ask for a token instead".into(),
        )),
        Err(ureq::Error::Status(c, r)) => {
            Err(SyncError::Transport(format!("HTTP {c}: {}", error_text(r))))
        }
        Err(e) => Err(SyncError::Transport(e.to_string())),
    }
}

impl HttpTransport {
    /// Ask the server for a one-time code that adds another device.
    pub fn pair_start(&self) -> Result<Invite, SyncError> {
        let r = Self::finish(self.req("POST", "/v1/pair/start")?.send_string(""))?;
        let v: serde_json::Value = Self::json(r)?;
        match (v["code"].as_str(), v["expires_in"].as_u64()) {
            (Some(c), Some(n)) => Ok(Invite {
                code: c.to_string(),
                expires_in_secs: n,
            }),
            _ => Err(SyncError::Transport("invite reply had no code".into())),
        }
    }
}

impl Transport for HttpTransport {
    fn list(&self, since: u64) -> Result<ListResponse, SyncError> {
        Self::json(Self::finish(
            self.req("GET", &format!("/v1/items?since={since}"))?.call(),
        )?)
    }

    fn get(&self, id: &str) -> Result<ItemBody, SyncError> {
        Self::check_id(id)?;
        Self::json(Self::finish(
            self.req("GET", &format!("/v1/items/{id}"))?.call(),
        )?)
    }

    fn put(&self, id: &str, req: &PutRequest) -> Result<ItemMeta, SyncError> {
        Self::check_id(id)?;
        let body = serde_json::to_value(req).map_err(|e| SyncError::Invalid(e.to_string()))?;
        Self::json(Self::finish(
            self.req("PUT", &format!("/v1/items/{id}"))?.send_json(body),
        )?)
    }

    fn delete(&self, id: &str, base_revision: u64) -> Result<ItemMeta, SyncError> {
        Self::check_id(id)?;
        Self::json(Self::finish(
            self.req(
                "DELETE",
                &format!("/v1/items/{id}?base_revision={base_revision}"),
            )?
            .call(),
        )?)
    }
}
