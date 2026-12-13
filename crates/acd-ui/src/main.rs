#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    acd_ui::run_native()
}

#[cfg(target_arch = "wasm32")]
fn main() {
    acd_ui::run_web();
}
