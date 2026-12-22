//! The release checksums are signed with a key that is not on the release page: `SHA256SUMS.txt`
//! comes with `SHA256SUMS.txt.minisig`, and the public half of the key is built into the app
//! (`packaging/update-key.pub`). Someone who can replace release files therefore still cannot make
//! the updater install them.

use crate::{Error, Result};

/// The key file, or `ACD_UPDATE_PUBKEY` given at build time (the end-to-end update test builds
/// with `none`, because it serves its own unsigned release).
const BUILT_IN: &str = match option_env!("ACD_UPDATE_PUBKEY") {
    Some(k) => k,
    None => include_str!("../../../packaging/update-key.pub"),
};

/// The key line of a minisign public key file, if it has one.
pub(crate) fn key_line(file: &str) -> Option<&str> {
    file.lines()
        .map(str::trim)
        .find(|l| l.starts_with("RW") && l.len() == 56)
}

pub(crate) fn pinned_key() -> Option<&'static str> {
    key_line(BUILT_IN)
}

/// Check that `signature` (the `.minisig` text) signs exactly `data` with `key`.
pub(crate) fn verify(key: &str, data: &[u8], signature: &str) -> Result<()> {
    let bad = |e: minisign_verify::Error| {
        Error(format!(
            "the signature of SHA256SUMS.txt is not valid ({e}); refusing to install"
        ))
    };
    let key = minisign_verify::PublicKey::from_base64(key).map_err(bad)?;
    let signature = minisign_verify::Signature::decode(signature).map_err(bad)?;
    key.verify(data, &signature, false).map_err(bad)
}

#[cfg(test)]
mod tests {
    use super::*;
    const KEY: &str = include_str!("../tests/sig/k.pub");
    const OTHER: &str = include_str!("../tests/sig/other.pub");
    const SUMS: &[u8] = include_bytes!("../tests/sig/sums");
    const SIG: &str = include_str!("../tests/sig/sums.minisig");

    #[test]
    fn a_signature_made_by_minisign_verifies() {
        verify(key_line(KEY).unwrap(), SUMS, SIG).unwrap();
    }

    #[test]
    fn tampered_sums_signature_or_key_are_refused() {
        let key = key_line(KEY).unwrap();
        let mut sums = SUMS.to_vec();
        sums[0] ^= 1;
        assert!(verify(key, &sums, SIG).is_err());
        assert!(verify(key, SUMS, &SIG.replace("test", "tost")).is_err());
        assert!(verify(key_line(OTHER).unwrap(), SUMS, SIG).is_err());
        assert!(verify(key, SUMS, "nonsense").is_err());
    }

    #[test]
    fn a_key_file_without_a_key_means_no_signature_check() {
        assert_eq!(
            key_line("untrusted comment: no key yet\nuntrusted comment: none\n"),
            None
        );
        assert_eq!(key_line("none"), None);
    }
}
