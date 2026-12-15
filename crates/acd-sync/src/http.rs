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

    fn req(&self, method: &str, path: &str) -> ureq::Request {
        self.agent
            .request(method, &format!("{}{}", self.base, path))
            .set("Authorization", &format!("Bearer {}", self.token))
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

impl Transport for HttpTransport {
    fn list(&self, since: u64) -> Result<ListResponse, SyncError> {
        Self::json(Self::finish(
            self.req("GET", &format!("/v1/items?since={since}")).call(),
        )?)
    }

    fn get(&self, id: &str) -> Result<ItemBody, SyncError> {
        Self::check_id(id)?;
        Self::json(Self::finish(
            self.req("GET", &format!("/v1/items/{id}")).call(),
        )?)
    }

    fn put(&self, id: &str, req: &PutRequest) -> Result<ItemMeta, SyncError> {
        Self::check_id(id)?;
        let body = serde_json::to_value(req).map_err(|e| SyncError::Invalid(e.to_string()))?;
        Self::json(Self::finish(
            self.req("PUT", &format!("/v1/items/{id}")).send_json(body),
        )?)
    }

    fn delete(&self, id: &str, base_revision: u64) -> Result<ItemMeta, SyncError> {
        Self::check_id(id)?;
        Self::json(Self::finish(
            self.req(
                "DELETE",
                &format!("/v1/items/{id}?base_revision={base_revision}"),
            )
            .call(),
        )?)
    }
}
