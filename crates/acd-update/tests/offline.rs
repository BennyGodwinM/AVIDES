#[test]
fn offline_mode_refuses_the_update_check() {
    acd_core::net::set_offline(true);
    let e = acd_update::check("0.0.1").unwrap_err();
    assert!(e.to_string().contains("offline mode"), "{e}");
}
