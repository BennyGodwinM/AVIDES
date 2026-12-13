//! iPad entry point. `ios/main.m` calls [`acd_ios_main`] from `main()`; winit then takes over
//! the UIKit run loop and never returns.

/// Start the app. Must be called on the main thread.
#[no_mangle]
pub extern "C" fn acd_ios_main() {
    if let Err(e) = acd_ui::run_touch() {
        eprintln!("acd-ios: {e}");
    }
}
