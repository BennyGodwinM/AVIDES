//! Starting helper programs (Python, solvers, the updater) from the app.

use std::process::Command;

/// Stop a child program from opening its own console window. The desktop app has no console, so on
/// Windows every console program it starts would otherwise pop up a terminal. Output that is piped
/// or discarded is unaffected, and the program's own children share the hidden console. Does
/// nothing on other systems.
pub fn hide_console(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(cmd, CREATE_NO_WINDOW);
    }
    cmd
}
