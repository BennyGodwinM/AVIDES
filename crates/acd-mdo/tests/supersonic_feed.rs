//! `[supersonic] feed_constraints` reaches the optimizer: the wave drag is baked into the
//! constraints' drag, so the native engine (and the Python engine, which gets the same project)
//! sees it.
use acd_mdo::EngineConfig;
use serde_json::json;

fn example() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/supersonic_fighter.toml"
    ))
    .unwrap()
    .replace("\r\n", "\n")
}

fn required(text: &str, key: &str) -> (f64, bool) {
    let p = acd_core::Project::from_toml(text).unwrap();
    let r = acd_mdo::run(
        &p,
        json!({"engine": "native"}),
        None,
        None,
        None,
        &EngineConfig::default(),
    )
    .unwrap();
    assert_eq!(r["engine"], "native");
    let v = r["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"].as_str().unwrap().contains(key))
        .unwrap()["required"]
        .as_f64()
        .unwrap();
    (v, r.get("supersonic_feed").is_some())
}

#[test]
fn native_mdo_sees_the_fed_wave_drag() {
    let (off, tagged_off) = required(&example(), "Mach 1.2");
    let on_text = example().replace("feed_constraints = false", "feed_constraints = true");
    let (on, tagged_on) = required(&on_text, "Mach 1.2");
    assert!(!tagged_off && tagged_on);
    assert!(on > off * 1.5, "{off} -> {on}");
}
