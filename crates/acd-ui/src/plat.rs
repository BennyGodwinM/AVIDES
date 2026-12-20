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

    thread_local! {
        static UNSAVED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        static LISTENER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// Tell the browser whether the project has unsaved edits: it then asks before the tab is closed
    /// or reloaded (`beforeunload`).
    pub fn set_unsaved(on: bool) {
        UNSAVED.with(|u| u.set(on));
        if LISTENER.with(|l| l.replace(true)) {
            return;
        }
        let Some(w) = web_sys::window() else {
            return;
        };
        let cb = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
            |e: web_sys::Event| {
                if UNSAVED.with(|u| u.get()) {
                    e.prevent_default();
                }
            },
        );
        let _ = w.add_event_listener_with_callback(
            "beforeunload",
            wasm_bindgen::JsCast::unchecked_ref(cb.as_ref()),
        );
        cb.forget();
    }

    /// Remove a value from localStorage.
    pub fn local_remove(key: &str) {
        if let Some(s) = storage() {
            let _ = s.remove_item(key);
        }
    }

    /// Set the browser tab's title.
    pub fn set_title(title: &str) {
        if let Some(d) = web_sys::window().and_then(|w| w.document()) {
            d.set_title(title);
        }
    }

    /// Keep a value in localStorage; silently ignored if the browser refuses (private mode, full).
    pub fn local_set(key: &str, value: &str) {
        if let Some(s) = storage() {
            let _ = s.set_item(key, value);
        }
    }

    fn session() -> Option<web_sys::Storage> {
        web_sys::window()?.session_storage().ok()?
    }

    /// Read a value kept in sessionStorage (gone when the tab is closed).
    pub fn session_get(key: &str) -> Option<String> {
        session()?.get_item(key).ok()?
    }

    /// Keep a value in sessionStorage; an empty value removes it.
    pub fn session_set(key: &str, value: &str) {
        if let Some(s) = session() {
            if value.is_empty() {
                let _ = s.remove_item(key);
            } else {
                let _ = s.set_item(key, value);
            }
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

/// Native Files-app pickers on iPad (`ios/FilePicker.m`). Other platforms have no such thing:
/// desktop uses rfd and the browser uses upload/download, so this module only exists on iOS.
#[cfg(target_os = "ios")]
pub mod ios {
    use std::ffi::{c_char, CStr, CString};
    use std::path::PathBuf;
    use std::sync::Mutex;

    type PathCb = extern "C" fn(*const c_char);

    extern "C" {
        fn avides_pick_file(cb: PathCb);
        fn avides_export_file(path: *const c_char, cb: PathCb);
    }

    /// What a picker returned. `None` inside means the person cancelled.
    #[derive(Clone, Debug, PartialEq)]
    pub enum Picked {
        Open(Option<PathBuf>),
        Saved(Option<PathBuf>),
    }

    static RESULT: Mutex<Option<Picked>> = Mutex::new(None);
    static PENDING: Mutex<Option<(bool, eframe::egui::Context)>> = Mutex::new(None);

    fn finish(path: *const c_char) {
        let p = (!path.is_null())
            .then(|| {
                unsafe { CStr::from_ptr(path) }
                    .to_string_lossy()
                    .into_owned()
            })
            .map(PathBuf::from);
        if let Some((open, ctx)) = PENDING.lock().unwrap().take() {
            *RESULT.lock().unwrap() = Some(if open {
                Picked::Open(p)
            } else {
                Picked::Saved(p)
            });
            ctx.request_repaint();
        }
    }

    extern "C" fn on_path(path: *const c_char) {
        finish(path);
    }

    /// Show the Files "open" picker. The result arrives through [`take`].
    pub fn pick_file(ctx: &eframe::egui::Context) {
        *PENDING.lock().unwrap() = Some((true, ctx.clone()));
        unsafe { avides_pick_file(on_path) };
    }

    /// Show the Files "save" sheet for the file at `path`. The result arrives through [`take`].
    pub fn export_file(ctx: &eframe::egui::Context, path: &std::path::Path) {
        let Ok(c) = CString::new(path.to_string_lossy().as_bytes()) else {
            return;
        };
        *PENDING.lock().unwrap() = Some((false, ctx.clone()));
        unsafe { avides_export_file(c.as_ptr(), on_path) };
    }

    /// The finished picker result, if any (call once per frame).
    pub fn take() -> Option<Picked> {
        RESULT.lock().unwrap().take()
    }
}
