//! `acd snapshot` and `acd diff` end to end.
use std::path::PathBuf;
use std::process::{Command, Output};

fn acd(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_acd"))
        .args(args)
        .output()
        .expect("run acd")
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)
}

fn work(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("acd-versions-cli-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/fighter.toml");
    std::fs::copy(src, d.join("p.toml")).unwrap();
    d
}

#[test]
fn snapshot_lifecycle_and_diff() {
    let d = work("life");
    let p = d.join("p.toml");
    let ps = p.to_str().unwrap();
    let o = acd(&[
        "snapshot", "save", ps, "--name", "base", "--note", "start", "--tag", "ref",
    ]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(d.join("p.acd-snapshots").is_dir());

    let src = std::fs::read_to_string(&p).unwrap();
    std::fs::write(&p, src.replace("\"1800 kg\"", "\"2100 kg\"")).unwrap();
    assert!(acd(&["snapshot", "save", ps, "--name", "heavy"])
        .status
        .success());

    let l = text(&acd(&["snapshot", "list", ps]));
    assert!(
        l.contains("base") && l.contains("heavy") && l.contains("[ref]"),
        "{l}"
    );

    let a = format!("{ps}@base");
    let b = format!("{ps}@heavy");
    let md = text(&acd(&["diff", &a, &b, "--markdown", "--why"]));
    assert!(
        md.contains("# Design comparison") && md.contains("masses.payload"),
        "{md}"
    );
    assert!(md.contains("What caused it"), "{md}");

    let j = acd(&["diff", &a, &b, "--json", "--why"]);
    let v: serde_json::Value = serde_json::from_slice(&j.stdout).unwrap();
    assert!(
        v["comparison"]["params"]["changes"]
            .as_array()
            .unwrap()
            .len()
            == 1
    );
    assert!(v["attribution"]["metrics"].as_array().is_some());

    // Identical sides.
    let same = text(&acd(&["diff", &a, &a]));
    assert!(same.contains("identical"), "{same}");

    // A plain file against a snapshot, and snapshot against current file.
    assert!(acd(&["diff", ps, &a]).status.success());
    assert!(acd(&["diff", &b]).status.success());

    // Restore puts the base text back and keeps the unsaved edit.
    std::fs::write(&p, src.replace("\"1800 kg\"", "\"2999 kg\"")).unwrap();
    assert!(acd(&["snapshot", "restore", ps, "base"]).status.success());
    assert_eq!(std::fs::read_to_string(&p).unwrap(), src);
    let l = text(&acd(&["snapshot", "list", ps]));
    assert!(l.contains("auto"), "{l}");

    assert!(acd(&["snapshot", "rename", ps, "heavy", "heavier"])
        .status
        .success());
    assert!(acd(&["snapshot", "delete", ps, "heavier"]).status.success());
    let bad = acd(&["snapshot", "show", ps, "heavier"]);
    assert!(!bad.status.success());
}

#[test]
fn errors_are_reported() {
    let d = work("err");
    let ps = d.join("p.toml");
    let ps = ps.to_str().unwrap();
    let o = acd(&["snapshot", "show", ps, "nothing"]);
    assert!(!o.status.success());
    assert!(text(&o).contains("no snapshot"), "{}", text(&o));
    assert!(!acd(&["diff", ps]).status.success());
}
