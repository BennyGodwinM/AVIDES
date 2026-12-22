use acd_validation::dossier::{check, run, textbook_cases};

#[test]
fn every_case_matches_its_documented_result() {
    let d = run().unwrap();
    let bad: Vec<String> = d
        .unexpected()
        .iter()
        .map(|c| {
            format!(
                "{}: {:+.2}% (tol {:.2}%)",
                c.id, c.error_percent, c.tolerance_percent
            )
        })
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn ids_are_unique_and_every_case_is_sourced() {
    let d = run().unwrap();
    let mut ids: Vec<&str> = d.cases.iter().map(|c| c.id.as_str()).collect();
    let n = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), n);
    for c in &d.cases {
        assert!(!c.source.is_empty() && !c.locator.is_empty(), "{}", c.id);
        assert!(
            !c.tolerance_origin.is_empty() && c.published != 0.0,
            "{}",
            c.id
        );
    }
}

#[test]
fn a_wrong_value_flips_a_case_to_fail() {
    let mut c = textbook_cases()
        .unwrap()
        .into_iter()
        .find(|c| c.id == "aaf_supercruise_ws60")
        .unwrap();
    assert!(!check(&c).unwrap().unexpected());
    // The same as a 5 percent change in the engine's zero-lift drag.
    let aero = c.inputs["aero"].as_table_mut().unwrap();
    aero.insert("cd0".into(), toml::Value::Float(0.028 * 1.05));
    assert!(check(&c).unwrap().unexpected());
}

#[test]
fn every_test_file_is_listed_as_a_suite() {
    let d = run().unwrap();
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");
    let mut files: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".rs").map(str::to_string))
        .filter(|n| n != "dossier")
        .collect();
    files.sort();
    let mut listed: Vec<String> = d.suites.iter().map(|s| s.file.clone()).collect();
    listed.sort();
    assert_eq!(files, listed);
}
