//! Cryptographically secure random bytes on every target.

/// Fill `buf` from the operating system (native) or `crypto.getRandomValues` (browser).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn fill(buf: &mut [u8]) {
    getrandom::fill(buf).expect("system random source");
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn fill(buf: &mut [u8]) {
    let crypto = web_sys::window()
        .and_then(|w| w.crypto().ok())
        .expect("the browser's crypto object");
    // getRandomValues takes at most 65536 bytes at a time; we ask for tens.
    crypto
        .get_random_values_with_u8_array(buf)
        .expect("crypto.getRandomValues");
}
