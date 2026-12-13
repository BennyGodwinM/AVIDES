//! Platform shim: the same UI code runs natively (threads, real files) and in the browser
//! (WebAssembly: one thread, files through the browser's download/upload).

/// Run `f` on a background thread natively. In the browser there are no threads, so it runs
/// inline (these jobs are short: solves, trade studies and the native optimizer).
pub fn spawn<F: FnOnce() + Send + 'static>(name: &str, f: F) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::thread::Builder::new()
            .name(name.into())
            .spawn(f)
            .expect("spawn thread");
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = name;
        f();
    }
}

/// True when running as the browser build.
pub const WEB: bool = cfg!(target_arch = "wasm32");

/// Worker threads available to the solver (1 in the browser).
pub fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

#[cfg(target_arch = "wasm32")]
pub mod web {
    //! Browser file upload and download.
    use std::sync::{Arc, Mutex};

    pub type Inbox = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

    /// Ask the browser for a file; the (name, bytes) arrive in `inbox` and the UI repaints.
    pub fn pick(inbox: Inbox, ctx: eframe::egui::Context, exts: &'static [&'static str]) {
        wasm_bindgen_futures::spawn_local(async move {
            if let Some(h) = rfd::AsyncFileDialog::new()
                .add_filter("File", exts)
                .pick_file()
                .await
            {
                let bytes = h.read().await;
                inbox.lock().unwrap().push((h.file_name(), bytes));
                ctx.request_repaint();
            }
        });
    }

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    /// Read a value kept in the browser's localStorage (survives closing the tab).
    pub fn local_get(key: &str) -> Option<String> {
        storage()?.get_item(key).ok()?
    }

    /// Keep a value in localStorage; silently ignored if the browser refuses (private mode, full).
    pub fn local_set(key: &str, value: &str) {
        if let Some(s) = storage() {
            let _ = s.set_item(key, value);
        }
    }

    /// Hand `bytes` to the browser as a download called `name`.
    pub fn download(name: &str, bytes: Vec<u8>) {
        let name = name.to_string();
        wasm_bindgen_futures::spawn_local(async move {
            if let Some(h) = rfd::AsyncFileDialog::new()
                .set_file_name(&name)
                .save_file()
                .await
            {
                let _ = h.write(&bytes).await;
            }
        });
    }
}

/// True where the Python engine cannot run (browser, iPad): the optimizer uses the built-in
/// Rust engine only. `ACD_UI_TOUCH=1` on a desktop behaves the same so it can be tested there.
pub fn native_only() -> bool {
    WEB || cfg!(target_os = "ios") || crate::touch::forced()
}
