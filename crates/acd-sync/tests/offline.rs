#![cfg(feature = "http")]
use acd_sync::http::{pair_claim, HttpTransport};

#[test]
fn offline_mode_refuses_every_sync_call() {
    // A listener that must never be reached.
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.set_nonblocking(true).unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    acd_core::net::set_offline(true);
    let e = pair_claim(&url, "code", "dev").unwrap_err();
    assert!(e.to_string().contains("offline mode"), "{e}");
    let e = HttpTransport::new(&url, "t").pair_start().unwrap_err();
    assert!(e.to_string().contains("offline mode"), "{e}");
    assert!(l.accept().is_err(), "a connection was made");
}
