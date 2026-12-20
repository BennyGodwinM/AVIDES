//! Save, load, save must be byte-identical for every shipped example (P-FILE-04).
use acd_core::project::Project;

#[test]
fn every_example_saves_deterministically() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut n = 0;
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.extension().and_then(|x| x.to_str()) != Some("toml") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let Ok(p) = Project::from_toml(&text) else {
            continue; // not a project file (e.g. a side file)
        };
        let first = toml::to_string_pretty(&p).unwrap();
        let second = toml::to_string_pretty(&Project::from_toml(&first).unwrap()).unwrap();
        assert_eq!(
            first,
            second,
            "{} is not stable across save/load/save",
            path.display()
        );
        n += 1;
    }
    assert!(n >= 30, "only {n} examples checked");
}
