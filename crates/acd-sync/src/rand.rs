//! Cryptographically secure random bytes on every target.

/// Fill `buf` from the operating system (native) or `crypto.getRandomValues` (browser).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn fill(buf: &mut [u8]) {
    getrandom::fill(buf).expect("system random source");
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn fill(buf: &mut [u8]) {
    // `window` does not exist in a Web Worker (where the sync crypto runs), so read `crypto`
    // from the global scope, which is the window on the main thread and the worker scope in a worker.
    use js_sys::wasm_bindgen::JsCast;
    let crypto = js_sys::Reflect::get(&js_sys::global(), &"crypto".into())
        .ok()
        .and_then(|c| c.dyn_into::<web_sys::Crypto>().ok())
        .expect("the browser's crypto object");
    // getRandomValues takes at most 65536 bytes at a time; we ask for tens.
    crypto
        .get_random_values_with_u8_array(buf)
        .expect("crypto.getRandomValues");
}
