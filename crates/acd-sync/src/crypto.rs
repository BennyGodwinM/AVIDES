//! Client-side encryption of item content (opt-in per workspace; see docs/development/cloud-sync.md).
//!
//! Nothing here is home-made cryptography: the key comes from a passphrase through Argon2id (`argon2`
//! crate) and the content is sealed with XChaCha20-Poly1305 (`chacha20poly1305` crate), both from the
//! RustCrypto project. This module only arranges them: a versioned header, a fresh random salt and nonce
//! for every sealed revision, and the whole header bound into the AEAD as associated data.
//!
//! Wire format of an encrypted item (what the server stores as the item content, which is text):
//!
//! ```text
//! AVIDES-ENCRYPTED v1\n
//! <base64 of: header || ciphertext || tag>
//!
//! header (60 bytes):
//!   0..4    magic "AVSE"
//!   4       format version (1)
//!   5       KDF id (1 = Argon2id, version 0x13)
//!   6       AEAD id (1 = XChaCha20-Poly1305)
//!   7       reserved (0)
//!   8..12   Argon2 memory cost in KiB (u32 LE)
//!   12..16  Argon2 iterations (u32 LE)
//!   16..20  Argon2 parallelism (u32 LE)
//!   20..36  salt (16 random bytes)
//!   36..60  nonce (24 random bytes)
//! ```
//!
//! Every byte of the header is authenticated (it is the AEAD's associated data), so changing the KDF
//! parameters, the salt or the nonce makes opening fail rather than silently derive a different key.
//! The server therefore cannot weaken the parameters of an item without the client noticing.

use crate::transport::SyncError;
use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine as _;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use std::cell::RefCell;
use std::collections::HashMap;
use zeroize::{Zeroize, Zeroizing};

pub const MAGIC: &[u8; 4] = b"AVSE";
pub const FORMAT_VERSION: u8 = 1;
const KDF_ARGON2ID: u8 = 1;
const AEAD_XCHACHA20POLY1305: u8 = 1;
pub const HEADER_LEN: usize = 60;
pub const SALT_LEN: usize = 16;
pub const NONCE_LEN: usize = 24;
const TAG_LEN: usize = 16;
/// First line of every encrypted item; lets any client recognise (and refuse to misread) encrypted content.
pub const TEXT_PREFIX: &str = "AVIDES-ENCRYPTED v1\n";

// Limits on parameters read back from a header, so a hostile server cannot make a client allocate
// gigabytes or spin for hours just by editing the stored text.
const MAX_M_KIB: u32 = 1 << 20; // 1 GiB
const MAX_T: u32 = 16;
const MAX_P: u32 = 16;

/// Argon2id cost parameters, stored in every item header.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KdfParams {
    pub m_kib: u32,
    pub t: u32,
    pub p: u32,
}

impl KdfParams {
    /// New items: 19 MiB, 2 passes, 1 lane (the OWASP password-storage minimum for Argon2id). Items
    /// already stored keep whatever parameters their header says.
    pub const DEFAULT: KdfParams = KdfParams {
        m_kib: 19_456,
        t: 2,
        p: 1,
    };
    /// Very cheap parameters for unit tests only. Never use for real data.
    pub const TEST_ONLY_WEAK: KdfParams = KdfParams {
        m_kib: 64,
        t: 1,
        p: 1,
    };
}

/// The decoded header of an encrypted item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub version: u8,
    pub params: KdfParams,
    pub salt: [u8; SALT_LEN],
    pub nonce: [u8; NONCE_LEN],
}

impl Header {
    fn to_bytes(&self) -> [u8; HEADER_LEN] {
        let mut b = [0u8; HEADER_LEN];
        b[0..4].copy_from_slice(MAGIC);
        b[4] = self.version;
        b[5] = KDF_ARGON2ID;
        b[6] = AEAD_XCHACHA20POLY1305;
        b[8..12].copy_from_slice(&self.params.m_kib.to_le_bytes());
        b[12..16].copy_from_slice(&self.params.t.to_le_bytes());
        b[16..20].copy_from_slice(&self.params.p.to_le_bytes());
        b[20..36].copy_from_slice(&self.salt);
        b[36..60].copy_from_slice(&self.nonce);
        b
    }

    fn parse(b: &[u8]) -> Result<Header, SyncError> {
        if b.len() < HEADER_LEN + TAG_LEN {
            return Err(SyncError::Crypto(
                "the encrypted item is truncated (shorter than its header)".into(),
            ));
        }
        if &b[0..4] != MAGIC {
            return Err(SyncError::Crypto(
                "the encrypted item does not start with the AVIDES magic bytes".into(),
            ));
        }
        if b[4] != FORMAT_VERSION {
            return Err(SyncError::Crypto(format!(
                "the item uses encryption format version {}, which this program does not know (it knows {FORMAT_VERSION}); update AVIDES",
                b[4]
            )));
        }
        if b[5] != KDF_ARGON2ID || b[6] != AEAD_XCHACHA20POLY1305 {
            return Err(SyncError::Crypto(
                "the item uses an unknown key-derivation or cipher id".into(),
            ));
        }
        let u32le = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        let params = KdfParams {
            m_kib: u32le(8),
            t: u32le(12),
            p: u32le(16),
        };
        if params.m_kib > MAX_M_KIB || params.t > MAX_T || params.p > MAX_P || params.t == 0 {
            return Err(SyncError::Crypto(format!(
                "the item asks for key-derivation settings outside the accepted range (m={} KiB, t={}, p={}); refusing",
                params.m_kib, params.t, params.p
            )));
        }
        Ok(Header {
            version: b[4],
            params,
            salt: b[20..36].try_into().unwrap(),
            nonce: b[36..60].try_into().unwrap(),
        })
    }
}

/// True if `text` is an encrypted item (it starts with [`TEXT_PREFIX`]).
pub fn is_encrypted(text: &str) -> bool {
    text.starts_with(TEXT_PREFIX)
}

/// Read the header of an encrypted item without needing the passphrase (for tests and diagnostics).
pub fn read_header(text: &str) -> Result<Header, SyncError> {
    let raw = decode_text(text)?;
    Header::parse(&raw)
}

fn decode_text(text: &str) -> Result<Vec<u8>, SyncError> {
    let body = text
        .strip_prefix(TEXT_PREFIX)
        .ok_or_else(|| SyncError::Crypto("the item is not encrypted".into()))?;
    let compact: String = body.split_whitespace().collect();
    base64::engine::general_purpose::STANDARD
        .decode(compact.as_bytes())
        .map_err(|_| SyncError::Crypto("the encrypted item is damaged (bad base64)".into()))
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("system random source");
    b
}

type KeyCache = HashMap<([u8; SALT_LEN], KdfParams), Zeroizing<[u8; 32]>>;

/// A passphrase held in memory for the session. Never written to disk by this crate; wiped when dropped.
pub struct Cipher {
    passphrase: Zeroizing<String>,
    params: KdfParams,
    /// Derived keys by (salt, params): opening many items that share a salt costs one derivation.
    cache: RefCell<KeyCache>,
}

impl Cipher {
    pub fn new(passphrase: &str) -> Result<Cipher, SyncError> {
        Self::with_params(passphrase, KdfParams::DEFAULT)
    }

    /// Choose the cost parameters for newly sealed items.
    pub fn with_params(passphrase: &str, params: KdfParams) -> Result<Cipher, SyncError> {
        if passphrase.is_empty() {
            return Err(SyncError::Crypto("the passphrase is empty".into()));
        }
        // Reject parameters the Argon2 implementation would refuse, early and in words.
        Params::new(params.m_kib, params.t, params.p, Some(32))
            .map_err(|e| SyncError::Crypto(format!("bad key-derivation settings: {e}")))?;
        Ok(Cipher {
            passphrase: Zeroizing::new(passphrase.to_string()),
            params,
            cache: RefCell::new(HashMap::new()),
        })
    }

    pub fn params(&self) -> KdfParams {
        self.params
    }

    fn key(&self, salt: &[u8; SALT_LEN], p: KdfParams) -> Result<Zeroizing<[u8; 32]>, SyncError> {
        if let Some(k) = self.cache.borrow().get(&(*salt, p)) {
            return Ok(k.clone());
        }
        let params = Params::new(p.m_kib, p.t, p.p, Some(32))
            .map_err(|e| SyncError::Crypto(format!("bad key-derivation settings: {e}")))?;
        let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        let mut out = Zeroizing::new([0u8; 32]);
        argon
            .hash_password_into(self.passphrase.as_bytes(), salt, &mut *out)
            .map_err(|e| SyncError::Crypto(format!("key derivation failed: {e}")))?;
        self.cache.borrow_mut().insert((*salt, p), out.clone());
        Ok(out)
    }

    /// Encrypt `plaintext` into the text stored on the server. A new random salt and nonce are used every
    /// time, so sealing the same content twice gives different text.
    pub fn seal(&self, plaintext: &str) -> Result<String, SyncError> {
        let header = Header {
            version: FORMAT_VERSION,
            params: self.params,
            salt: random::<SALT_LEN>(),
            nonce: random::<NONCE_LEN>(),
        };
        let hb = header.to_bytes();
        let mut key = self.key(&header.salt, header.params)?;
        let aead = XChaCha20Poly1305::new(Key::from_slice(&*key));
        key.zeroize();
        let ct = aead
            .encrypt(
                XNonce::from_slice(&header.nonce),
                Payload {
                    msg: plaintext.as_bytes(),
                    aad: &hb,
                },
            )
            .map_err(|_| SyncError::Crypto("encryption failed".into()))?;
        let mut raw = Vec::with_capacity(HEADER_LEN + ct.len());
        raw.extend_from_slice(&hb);
        raw.extend_from_slice(&ct);
        let mut text = String::from(TEXT_PREFIX);
        text.push_str(&base64::engine::general_purpose::STANDARD.encode(&raw));
        text.push('\n');
        // The cache held the key for this one-off salt; it is of no further use.
        self.cache
            .borrow_mut()
            .remove(&(header.salt, header.params));
        Ok(text)
    }

    /// Decrypt text produced by [`Cipher::seal`]. A wrong passphrase and a modified item both fail the
    /// authentication check; the AEAD cannot tell them apart, so the error says both.
    pub fn open(&self, text: &str) -> Result<String, SyncError> {
        let raw = decode_text(text)?;
        let header = Header::parse(&raw)?;
        let key = self.key(&header.salt, header.params)?;
        let aead = XChaCha20Poly1305::new(Key::from_slice(&*key));
        let pt = aead
            .decrypt(
                XNonce::from_slice(&header.nonce),
                Payload {
                    msg: &raw[HEADER_LEN..],
                    aad: &raw[..HEADER_LEN],
                },
            )
            .map_err(|_| SyncError::WrongPassphrase)?;
        String::from_utf8(pt)
            .map_err(|_| SyncError::Crypto("the decrypted item is not valid text".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weak(p: &str) -> Cipher {
        Cipher::with_params(p, KdfParams::TEST_ONLY_WEAK).unwrap()
    }

    #[test]
    fn round_trip_and_fresh_randomness() {
        let c = weak("correct horse");
        let a = c.seal("hello wing").unwrap();
        let b = c.seal("hello wing").unwrap();
        assert_ne!(a, b, "salt and nonce are random per seal");
        assert!(is_encrypted(&a));
        assert!(!a.contains("hello wing"));
        assert_eq!(c.open(&a).unwrap(), "hello wing");
        assert_eq!(weak("correct horse").open(&b).unwrap(), "hello wing");
    }

    #[test]
    fn empty_and_unicode_content() {
        let c = weak("pw");
        assert_eq!(c.open(&c.seal("").unwrap()).unwrap(), "");
        let t = "Flügel Ø 3 m — 翼\n";
        assert_eq!(c.open(&c.seal(t).unwrap()).unwrap(), t);
    }

    #[test]
    fn wrong_passphrase_is_a_clear_error() {
        let a = weak("right").seal("secret").unwrap();
        let e = weak("wrong").open(&a).unwrap_err();
        assert!(matches!(e, SyncError::WrongPassphrase), "{e:?}");
        assert!(e.to_string().contains("passphrase"));
    }

    #[test]
    fn every_flipped_byte_is_detected() {
        let c = weak("pw");
        let text = c.seal("tamper me").unwrap();
        let raw = decode_text(&text).unwrap();
        for i in 0..raw.len() {
            let mut r = raw.clone();
            r[i] ^= 0x01;
            let t = format!(
                "{TEXT_PREFIX}{}\n",
                base64::engine::general_purpose::STANDARD.encode(&r)
            );
            assert!(c.open(&t).is_err(), "flipping byte {i} must fail");
        }
    }

    #[test]
    fn truncation_and_garbage_fail() {
        let c = weak("pw");
        let text = c.seal("x").unwrap();
        let raw = decode_text(&text).unwrap();
        for n in [0, 3, HEADER_LEN, raw.len() - 1] {
            let t = format!(
                "{TEXT_PREFIX}{}\n",
                base64::engine::general_purpose::STANDARD.encode(&raw[..n])
            );
            assert!(c.open(&t).is_err());
        }
        assert!(c.open(&format!("{TEXT_PREFIX}!!!not base64")).is_err());
        assert!(c.open("plain text").is_err());
    }

    #[test]
    fn header_stores_the_kdf_parameters_and_version() {
        let p = KdfParams {
            m_kib: 96,
            t: 2,
            p: 2,
        };
        let c = Cipher::with_params("pw", p).unwrap();
        let text = c.seal("x").unwrap();
        let h = read_header(&text).unwrap();
        assert_eq!(h.params, p);
        assert_eq!(h.version, FORMAT_VERSION);
        let raw = decode_text(&text).unwrap();
        assert_eq!(&raw[0..4], MAGIC);
        assert_eq!(raw[4], 1);
        // A reader with different default parameters still opens it, using the stored ones.
        assert_eq!(weak("pw").open(&text).unwrap(), "x");
    }

    #[test]
    fn default_parameters_are_the_documented_ones() {
        let c = Cipher::new("pw").unwrap();
        assert_eq!(
            c.params(),
            KdfParams {
                m_kib: 19_456,
                t: 2,
                p: 1
            }
        );
        let h = read_header(&c.seal("x").unwrap()).unwrap();
        assert_eq!(h.params, KdfParams::DEFAULT);
    }

    #[test]
    fn unknown_version_and_absurd_parameters_are_refused() {
        let c = weak("pw");
        let raw = decode_text(&c.seal("x").unwrap()).unwrap();
        let wrap = |r: &[u8]| {
            format!(
                "{TEXT_PREFIX}{}\n",
                base64::engine::general_purpose::STANDARD.encode(r)
            )
        };
        let mut v = raw.clone();
        v[4] = 2;
        let e = c.open(&wrap(&v)).unwrap_err();
        assert!(e.to_string().contains("version 2"), "{e}");
        let mut m = raw.clone();
        m[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        let e = c.open(&wrap(&m)).unwrap_err();
        assert!(e.to_string().contains("outside the accepted range"), "{e}");
    }

    #[test]
    fn empty_passphrase_is_refused() {
        assert!(Cipher::new("").is_err());
    }
}
