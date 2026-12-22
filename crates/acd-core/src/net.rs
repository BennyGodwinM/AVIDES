//! The "Work offline" switch. Every place that opens a network connection asks [`offline`] first
//! (the list is in docs/about/security.md). The app sets it from the user's preference; the
//! command line and scripts set `ACD_OFFLINE=1`.

use std::sync::atomic::{AtomicBool, Ordering};

static OFFLINE: AtomicBool = AtomicBool::new(false);

/// What a refused request says.
pub const OFFLINE_MESSAGE: &str = "offline mode is on: AVIDES will not contact any server \
                                   (Settings > Network, or ACD_OFFLINE=1)";

pub fn set_offline(on: bool) {
    OFFLINE.store(on, Ordering::Relaxed);
}

pub fn offline() -> bool {
    OFFLINE.load(Ordering::Relaxed) || std::env::var("ACD_OFFLINE").is_ok_and(|v| v == "1")
}
