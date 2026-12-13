//! iPad entry point. `ios/main.m` calls [`acd_ios_main`] from `main()`; winit then takes over
//! the UIKit run loop and never returns.

use std::io::Write;

fn log_path() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME")?;
    let dir = std::path::PathBuf::from(home).join("Documents");
    let _ = std::fs::create_dir_all(&dir);
    Some(dir.join("acd-ios.log"))
}

/// Append a line to `Documents/acd-ios.log` (visible in the Files app and to CI) and stderr.
fn log(line: &str) {
    eprintln!("acd-ios: {line}");
    if let Some(p) = log_path() {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
        {
            let _ = writeln!(f, "{line}");
        }
    }
}

/// Start the app. Must be called on the main thread.
#[no_mangle]
pub extern "C" fn acd_ios_main() {
    std::panic::set_hook(Box::new(|info| log(&format!("panic: {info}"))));
    log("starting");
    match acd_ui::run_touch_logged(log) {
        Ok(()) => log("event loop ended"),
        Err(e) => log(&format!("error: {e}")),
    }
}
