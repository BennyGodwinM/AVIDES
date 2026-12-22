#![cfg(feature = "http")]
use acd_assistant::transport::{Transport, Ureq};

#[test]
fn offline_mode_refuses_ask_claude() {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.set_nonblocking(true).unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    acd_core::net::set_offline(true);
    let e = Ureq::new(&url)
        .stream("key", &serde_json::json!({}), &mut |_| true)
        .unwrap_err();
    assert!(e.to_string().contains("offline mode"), "{e}");
    assert!(l.accept().is_err(), "a connection was made");
}
