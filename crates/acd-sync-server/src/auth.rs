//! Device tokens. `acd-sync-server token` issues one and prints it once; only its SHA-256 is stored in
//! `data/tokens.json`, so the data directory does not contain usable credentials. The file is re-read on
//! every request, so tokens issued or revoked while the server runs take effect immediately.
//! This is a bearer token over whatever transport carries it: TLS is the reverse proxy's job.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Serialize, Deserialize)]
pub struct TokenRecord {
    pub id: String,
    pub label: String,
    pub created: u64,
    pub sha256: String,
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    tokens: Vec<TokenRecord>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn hash_token(t: &str) -> String {
    hex(&Sha256::digest(t.as_bytes()))
}

fn load(dir: &Path) -> File {
    fs::read_to_string(dir.join("tokens.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save(dir: &Path, f: &File) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let tmp = dir.join("tokens.json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(f).unwrap())?;
    fs::rename(tmp, dir.join("tokens.json"))
}

/// Create a token. Returns `(id, token)`; the token is not recoverable afterwards.
pub fn issue(dir: &Path, label: &str) -> std::io::Result<(String, String)> {
    let mut raw = [0u8; 32];
    getrandom::fill(&mut raw).map_err(|e| std::io::Error::other(e.to_string()))?;
    let token = format!("avs_{}", hex(&raw));
    let mut f = load(dir);
    let id = hex(&Sha256::digest(token.as_bytes()))[..8].to_string();
    f.tokens.push(TokenRecord {
        id: id.clone(),
        label: label.to_string(),
        created: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        sha256: hash_token(&token),
    });
    save(dir, &f)?;
    Ok((id, token))
}

pub fn list(dir: &Path) -> Vec<TokenRecord> {
    load(dir).tokens
}

/// Returns true if a token with that id existed.
pub fn revoke(dir: &Path, id: &str) -> std::io::Result<bool> {
    let mut f = load(dir);
    let before = f.tokens.len();
    f.tokens.retain(|t| t.id != id);
    save(dir, &f)?;
    Ok(f.tokens.len() != before)
}

/// Check an `Authorization` header value (`Bearer <token>`).
pub fn check(dir: &Path, header: Option<&str>) -> bool {
    let Some(tok) = header.and_then(|h| h.strip_prefix("Bearer ")) else {
        return false;
    };
    let want = hash_token(tok.trim());
    // Compare hashes without early exit.
    load(dir).tokens.iter().fold(false, |ok, t| {
        let diff = t
            .sha256
            .bytes()
            .zip(want.bytes())
            .fold(t.sha256.len() ^ want.len(), |a, (x, y)| {
                a | (x ^ y) as usize
            });
        ok | (diff == 0)
    })
}
