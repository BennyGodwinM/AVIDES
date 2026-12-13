//! End-to-end CLI tests: every bundled example through check / run / pareto, plus error handling.
use std::path::PathBuf;
use std::process::{Command, Output};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn acd(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_acd"))
        .args(args)
        .output()
        .expect("run acd")
}

fn examples() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(root().join("examples"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    v.sort();
    v
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("acd-e2e-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn every_example_checks_runs_and_writes_all_formats() {
    for p in examples() {
        let p = p.to_str().unwrap();
        assert!(acd(&["check", p]).status.success(), "check failed: {p}");
        let out = tmp("all");
        let r = acd(&["run", p, "--out", out.to_str().unwrap(), "--format", "all"]);
        assert!(
            r.status.success(),
            "run failed: {p}: {}",
            String::from_utf8_lossy(&r.stderr)
        );
        for f in [
            "report.html",
            "report.xlsx",
            "solution.json",
            "design_summary.pdf",
            "design_buildup.pdf",
        ] {
            let len = std::fs::metadata(out.join(f))
                .unwrap_or_else(|_| panic!("{p}: missing {f}"))
                .len();
            assert!(len > 1000, "{p}: {f} suspiciously small ({len} B)");
        }
        let sol: serde_json::Value =
            serde_json::from_slice(&std::fs::read(out.join("solution.json")).unwrap()).unwrap();
        let w0 = sol["design"]["sized"]["w0"].as_f64().unwrap_or(f64::NAN);
        assert!(w0.is_finite() && w0 > 0.0, "{p}: bad takeoff weight {w0}");
        let txt = std::fs::read_to_string(out.join("report.html"))
            .unwrap()
            .to_lowercase();
        assert!(
            !txt.contains("nan") || !txt.contains(">nan<"),
            "{p}: NaN in report"
        );
    }
}

/// Known bug (issue: negative engine mass with statistical weight models); remove `#[ignore]` when fixed.
#[test]
#[ignore = "known bug: negative buildup items with Raymer/Roskam/BWB weights"]
fn buildup_items_are_positive() {
    for p in examples() {
        let out = tmp("pos");
        assert!(
            acd(&["run", p.to_str().unwrap(), "--out", out.to_str().unwrap()])
                .status
                .success()
        );
        let sol: serde_json::Value =
            serde_json::from_slice(&std::fs::read(out.join("solution.json")).unwrap()).unwrap();
        for k in ["payload", "fuel", "wing", "engine", "fixed"] {
            let v = sol["design"]["sized"][k].as_f64().unwrap();
            assert!(v > 0.0, "{}: {k} = {v}", p.display());
        }
    }
}

#[test]
fn every_example_has_a_pareto_front() {
    for p in examples() {
        let r = acd(&["pareto", p.to_str().unwrap(), "--sweep", "2"]);
        assert!(r.status.success(), "pareto failed: {}", p.display());
        assert!(String::from_utf8_lossy(&r.stdout).contains("non-dominated"));
    }
}

#[test]
fn bad_inputs_fail_cleanly() {
    let d = tmp("bad");
    let bad = d.join("bad.toml");
    std::fs::write(&bad, "garbage = [").unwrap();
    let ex = root().join("examples/fighter.toml");
    let ex = ex.to_str().unwrap();
    for args in [
        vec!["run", "/no/such/file.toml"],
        vec!["run", bad.to_str().unwrap()],
        vec!["check", bad.to_str().unwrap()],
        vec!["run", ex, "--units", "furlongs"],
        vec!["run", ex, "--format", "xyz", "--out", d.to_str().unwrap()],
        vec!["pareto", ex, "--objectives", "w0,nope"],
        vec!["pareto", ex, "--objectives", "w0", "--weights", "1,2"],
        vec!["new", "--class", "nope"],
    ] {
        let r = acd(&args);
        assert!(!r.status.success(), "should fail: {args:?}");
        assert_ne!(r.status.code(), Some(101), "panic on {args:?}");
        assert!(
            String::from_utf8_lossy(&r.stderr).contains("error"),
            "no message for {args:?}"
        );
    }
}

#[test]
fn every_class_preset_generates_a_solvable_project() {
    for class in [
        "fighter",
        "trainer",
        "transport",
        "bomber",
        "patrol",
        "uas-tactical",
        "uas-male",
        "uas-hale",
        "light",
    ] {
        let f = tmp("new").join(format!("{class}.toml"));
        assert!(
            acd(&["new", "--class", class, "--out", f.to_str().unwrap()])
                .status
                .success(),
            "{class}"
        );
        assert!(
            acd(&["run", f.to_str().unwrap()]).status.success(),
            "{class} does not solve"
        );
    }
}

#[test]
fn units_switch_changes_labels_not_physics() {
    let ex = root().join("examples/fighter.toml");
    let si =
        String::from_utf8(acd(&["run", ex.to_str().unwrap(), "--units", "si"]).stdout).unwrap();
    let im = String::from_utf8(acd(&["run", ex.to_str().unwrap(), "--units", "imperial"]).stdout)
        .unwrap();
    assert!(si.contains("kg") && im.contains("lb"));
    let num = |s: &str, unit: &str| -> f64 {
        let l = s.lines().find(|l| l.contains("objective")).unwrap();
        l.split('=')
            .nth(1)
            .unwrap()
            .trim()
            .trim_end_matches(unit)
            .trim()
            .parse()
            .unwrap()
    };
    let ratio = num(&im, "lb") / num(&si, "kg");
    assert!((ratio - 2.2046).abs() < 0.005, "kg/lb ratio {ratio}");
}

/// Known bug: infeasible projects exit 0. Remove `#[ignore]` when fixed.
#[test]
#[ignore = "known bug: 'No feasible design point' exits 0"]
fn infeasible_project_exits_nonzero() {
    let d = tmp("infeasible");
    let t = std::fs::read_to_string(root().join("examples/fighter.toml"))
        .unwrap()
        .replace("range = \"250 nmi\"", "range = \"25000 nmi\"");
    let f = d.join("x.toml");
    std::fs::write(&f, t).unwrap();
    assert!(!acd(&["run", f.to_str().unwrap()]).status.success());
}

#[test]
fn fleet_commands_list_stats_regress_and_check() {
    let o = acd(&["fleet", "list", "--class", "fighter", "--search", "F-16"]);
    assert!(o.status.success());
    assert!(String::from_utf8_lossy(&o.stdout).contains("F-16"));
    let o = acd(&["fleet", "stats"]);
    assert!(o.status.success());
    assert!(String::from_utf8_lossy(&o.stdout).contains("aircraft in total"));
    let o = acd(&[
        "fleet", "regress", "--class", "fighter", "--x", "w0", "--y", "ws", "--at", "20000",
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stdout).contains("R2 ="));
    let p = root().join("examples/fighter.toml");
    let o = acd(&["fleet", "check", p.to_str().unwrap(), "--class", "fighter"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stdout).contains("Wing loading"));
    assert!(!acd(&["fleet", "list", "--class", "zeppelin"])
        .status
        .success());
}

#[test]
fn review_pdr_and_cdr_packages() {
    let ex = root().join("examples/fighter.toml");
    for kind in ["--pdr", "--cdr"] {
        let out = tmp(&format!("review{kind}"));
        let r = acd(&[
            "review",
            ex.to_str().unwrap(),
            kind,
            "--class",
            "fighter",
            "--out",
            out.to_str().unwrap(),
        ]);
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        for f in [
            "review.md",
            "review.html",
            "review.pdf",
            "requirements_trace.csv",
        ] {
            assert!(out.join(f).exists(), "{kind}: missing {f}");
        }
    }
    let r = acd(&["review", ex.to_str().unwrap(), "--out", "x"]);
    assert!(!r.status.success());
}
