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
fn trade_sweeps_ranks_and_flags_infeasible() {
    let ex = root().join("examples/fighter.toml");
    let ex = ex.to_str().unwrap();
    let out = tmp("trade");
    let r = acd(&[
        "trade",
        ex,
        "--vary",
        "range=300:900000:4",
        "--out",
        out.to_str().unwrap(),
    ]);
    let stdout = String::from_utf8_lossy(&r.stdout);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(stdout.contains("INFEASIBLE"), "{stdout}");
    assert!(stdout.contains("Sensitivity ranking"));
    let csv = std::fs::read_to_string(out.join("trade_range.csv")).unwrap();
    assert!(csv.lines().count() >= 4 && csv.contains("false"), "{csv}");
    assert!(
        std::fs::metadata(out.join("trade_ranking.csv"))
            .unwrap()
            .len()
            > 50
    );
    // No --vary: ranks every requirement, payload first on the fighter.
    let r = acd(&["trade", ex]);
    assert!(r.status.success());
    let t = String::from_utf8_lossy(&r.stdout);
    assert!(
        t.lines().any(|l| l.trim_start().starts_with("1 payload")),
        "{t}"
    );
    for args in [
        vec!["trade", ex, "--vary", "range=900:300"],
        vec!["trade", ex, "--vary", "nope=1:2"],
        vec!["trade", ex, "--vary", "range"],
        vec!["trade", ex, "--vary", "constraint:zzz=1:2"],
    ] {
        let r = acd(&args);
        assert!(!r.status.success(), "should fail: {args:?}");
        assert!(String::from_utf8_lossy(&r.stderr).contains("error"));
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

/// `--strict` exits 1 when a design check fails, after writing every report; without it the run
/// succeeds. A project whose checks only pass or warn is not affected.
#[test]
fn strict_exits_nonzero_on_a_failing_check_after_writing_reports() {
    let hale = root().join("examples/class_uas_hale.toml");
    let hale = hale.to_str().unwrap();
    let d = tmp("strict");
    let out = d.to_str().unwrap();
    let r = acd(&["run", hale, "--out", out]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let text = String::from_utf8_lossy(&r.stdout);
    assert!(
        text.contains("Design checks: 10 pass, 0 warn, 2 fail"),
        "{text}"
    );
    assert!(text.contains("[stability] Cn_beta"), "{text}");
    let _ = std::fs::remove_dir_all(&d);
    let r = acd(&["run", hale, "--out", out, "--strict"]);
    assert_eq!(r.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&r.stderr).contains("design check"));
    assert!(d.join("report.html").exists() && d.join("design_checks.csv").exists());
    let sol: serde_json::Value =
        serde_json::from_slice(&std::fs::read(d.join("solution.json")).unwrap()).unwrap();
    assert!(sol["design_checks"]["checks"].as_array().unwrap().len() >= 12);
    let ok = root().join("examples/landing_gear_light.toml");
    let r = acd(&["run", ok.to_str().unwrap(), "--strict"]);
    assert!(r.status.success(), "warnings must not fail --strict");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn infeasible_project_exits_nonzero() {
    let d = tmp("infeasible");
    let t = std::fs::read_to_string(root().join("examples/fighter.toml"))
        .unwrap()
        .replace("range = \"250 nmi\"", "range = \"25000 nmi\"");
    let f = d.join("x.toml");
    std::fs::write(&f, t).unwrap();
    assert!(!acd(&["run", f.to_str().unwrap()]).status.success());
}

/// An infeasible constraint is named in the error, not just "relax a constraint".
#[test]
fn infeasible_error_names_the_unreachable_constraint() {
    let d = tmp("infeasible-named");
    let f = d.join("x.toml");
    let out = acd(&[
        "new",
        "--class",
        "fighter",
        "--requirements",
        "mil3013",
        "--out",
        f.to_str().unwrap(),
    ]);
    assert!(out.status.success());
    // The preset solves; shorten its 50 ft obstacle takeoff to a distance nothing can meet.
    let text = std::fs::read_to_string(&f).unwrap();
    let text = text.replace("distance = 548.64", "distance = 243.84");
    assert!(text.contains("distance = 243.84"), "takeoff row not found");
    std::fs::write(&f, text).unwrap();
    let r = acd(&["run", f.to_str().unwrap()]);
    assert_eq!(r.status.code(), Some(1));
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("Takeoff 1800 ft over 50 ft"), "{err}");
}

/// Non-finite numbers in a project file are rejected with a message, never solved into `inf`.
#[test]
fn infinite_inputs_are_rejected() {
    let d = tmp("nonfinite");
    let base = std::fs::read_to_string(root().join("examples/fighter.toml")).unwrap();
    for repl in [
        "payload = inf",
        "payload = \"inf kg\"",
        "payload = \"1e999 kg\"",
    ] {
        let t = base.replace("payload = \"1800 kg\"", repl);
        let f = d.join("x.toml");
        std::fs::write(&f, t).unwrap();
        let r = acd(&["run", f.to_str().unwrap()]);
        assert_eq!(r.status.code(), Some(1), "{repl}");
        let err = String::from_utf8_lossy(&r.stderr);
        assert!(
            err.contains("error:") && !err.contains("panicked"),
            "{repl}: {err}"
        );
    }
}

#[test]
fn compliance_prints_text_csv_and_json() {
    let ex = root().join("examples/fighter.toml");
    let path = ex.to_str().unwrap();
    let text = String::from_utf8(acd(&["compliance", path]).stdout).unwrap();
    assert!(text.contains(" of ") && text.contains("met"), "{text}");
    let csv = String::from_utf8(acd(&["compliance", path, "--format", "csv"]).stdout).unwrap();
    assert!(csv.starts_with(
        "constraint,requirement,source,basis,quantity,required,provided,margin,status"
    ));
    assert!(csv.lines().count() > 2, "{csv}");
    let out = acd(&["compliance", path, "--format", "json"]);
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["met"], v["total"]);
    assert!(v["rows"].as_array().unwrap().len() > 1);
    assert!(!acd(&["compliance", path, "--format", "xml"])
        .status
        .success());
}

#[test]
fn learn_lists_examples_and_writes_a_project_that_matches_the_book() {
    let list = acd(&["learn"]);
    assert!(list.status.success());
    let text = String::from_utf8_lossy(&list.stdout);
    assert!(text.contains("mattingly-aaf-supercruise"), "{text}");
    let dir = tmp("learn");
    let out = dir.join("x.toml");
    let r = acd(&["learn", "sadraey-4-4-stall", "--out", out.to_str().unwrap()]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(String::from_utf8_lossy(&r.stdout).contains("44.8"));
    assert!(acd(&["check", out.to_str().unwrap()]).status.success());
    assert!(!acd(&["learn", "nope"]).status.success());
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

/// Project files may use the `.avides` (or earlier `.acdx`) extension (TOML inside); the content decides.
#[test]
fn avides_and_acdx_extensions_run_like_toml() {
    let d = tmp("avides");
    for ext in ["avides", "acdx"] {
        let f = d.join(format!("fighter.{ext}"));
        std::fs::copy(root().join("examples/fighter.toml"), &f).unwrap();
        let r = acd(&["run", f.to_str().unwrap()]);
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        assert!(acd(&["check", f.to_str().unwrap()]).status.success());
    }
}

#[test]
fn oml_writes_stl_and_reports_for_examples() {
    for ex in [
        "class_fighter.toml",
        "class_transport.toml",
        "male_uav.toml",
    ] {
        let p = root().join("examples").join(ex);
        let out = tmp("oml");
        let r = acd(&["oml", p.to_str().unwrap(), "--out", out.to_str().unwrap()]);
        assert!(
            r.status.success(),
            "{ex}: {}",
            String::from_utf8_lossy(&r.stderr)
        );
        assert!(std::fs::metadata(out.join("airframe.stl")).unwrap().len() > 1000);
        let j: serde_json::Value =
            serde_json::from_slice(&std::fs::read(out.join("oml-report.json")).unwrap()).unwrap();
        assert!(!j["parameters"].as_array().unwrap().is_empty());
        let md = std::fs::read_to_string(out.join("oml-report.md")).unwrap();
        assert!(md.contains("## Centre of gravity cases"), "{ex}");
    }
}

#[test]
fn oml_class_formats_guided_and_errors() {
    let p = root().join("examples/class_fighter.toml");
    let p = p.to_str().unwrap();
    let out = tmp("oml2");
    let o = out.to_str().unwrap();
    let r = acd(&[
        "oml",
        p,
        "--out",
        o,
        "--class",
        "jet_trainer",
        "--formats",
        "json",
        "--guided",
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(!out.join("airframe.stl").exists());
    assert!(String::from_utf8_lossy(&r.stdout).contains("Guided walkthrough"));
    let r = acd(&["oml", p, "--out", o, "--formats", "bogus"]);
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("unknown format"));
    let r = acd(&["oml", p, "--out", o, "--class", "bogus"]);
    assert!(String::from_utf8_lossy(&r.stderr).contains("unknown aircraft class"));
}

#[test]
fn oml_table_in_project_is_read_and_unknown_keys_rejected() {
    let base = std::fs::read_to_string(root().join("examples/class_fighter.toml")).unwrap();
    let d = tmp("oml3");
    let good = d.join("good.toml");
    std::fs::write(
        &good,
        format!("{base}\n[oml]\nclass = \"jet_trainer\"\naspect_ratio = 4.5\n"),
    )
    .unwrap();
    assert!(acd(&["check", good.to_str().unwrap()]).status.success());
    let r = acd(&[
        "oml",
        good.to_str().unwrap(),
        "--out",
        d.join("o").to_str().unwrap(),
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let j: serde_json::Value =
        serde_json::from_slice(&std::fs::read(d.join("o/oml-report.json")).unwrap()).unwrap();
    assert_eq!(j["class"], "jet_trainer");
    let bad = d.join("bad.toml");
    std::fs::write(&bad, format!("{base}\n[oml]\nwingspan = 3.0\n")).unwrap();
    let r = acd(&[
        "oml",
        bad.to_str().unwrap(),
        "--out",
        d.join("o2").to_str().unwrap(),
    ]);
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("[oml]"));
}

#[test]
fn engines_lists_the_catalog_and_examples_show_the_scale_factor() {
    let o = acd(&["engines"]);
    assert!(o.status.success());
    let t = String::from_utf8_lossy(&o.stdout);
    assert!(t.contains("cfm56-7b27") && t.contains("f100-pw-229"), "{t}");
    let j = acd(&["engines", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&j.stdout).unwrap();
    assert!(v.as_array().unwrap().len() >= 10);
    let ex = root().join("examples/engine_catalog_transport.toml");
    let out = tmp("engine");
    let r = acd(&["run", ex.to_str().unwrap(), "--out", out.to_str().unwrap()]);
    assert!(r.status.success());
    let text = String::from_utf8_lossy(&r.stdout);
    assert!(
        text.contains("Engine: CFM56-7B27") && text.contains("scale factor"),
        "{text}"
    );
    let html = std::fs::read_to_string(out.join("report.html")).unwrap();
    assert!(
        html.contains("Scale factor"),
        "report lacks the engine section"
    );
    // A mismatched engine is rejected when the project loads.
    let bad = std::fs::read_to_string(ex)
        .unwrap()
        .replace("cfm56-7b27", "j79-ge-17");
    let p = out.join("bad.toml");
    std::fs::write(&p, bad).unwrap();
    let c = acd(&["check", p.to_str().unwrap()]);
    assert!(!c.status.success());
    assert!(String::from_utf8_lossy(&c.stderr).contains("turbojet"));
}

#[test]
fn oml_propeller_override_meshes_blades_relative_to_project() {
    let d = tmp("oml-prop");
    let proj = std::fs::read_to_string(root().join("examples/layout_vtol_tiltrotor.toml")).unwrap();
    std::fs::write(
        d.join("p.toml"),
        format!("{proj}\n[oml]\npropeller = \"sub/prop.toml\"\n"),
    )
    .unwrap();
    std::fs::create_dir_all(d.join("sub")).unwrap();
    std::fs::copy(
        root().join("examples/propeller/light_single.toml"),
        d.join("sub/prop.toml"),
    )
    .unwrap();
    let o = d.join("o");
    let r = acd(&[
        "oml",
        d.join("p.toml").to_str().unwrap(),
        "--out",
        o.to_str().unwrap(),
        "--formats",
        "stl,svg,vsp3,vspscript",
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let md = std::fs::read_to_string(o.join("oml-report.md")).unwrap();
    assert!(md.contains("lofted blades"), "{md}");
    // The 2D and OpenVSP outputs show the blades too.
    let svg = std::fs::read_to_string(o.join("three-view.svg")).unwrap();
    assert!(svg.contains("Rotor disk or blades"));
    let vs = std::fs::read_to_string(o.join("airframe.vspscript")).unwrap();
    assert!(vs.contains("SetPCurve( r0, PROP_CHORD"), "{vs}");
    let v3 = std::fs::read_to_string(o.join("airframe.vsp3")).unwrap();
    assert!(v3.contains("<!-- blade r/R"));
    // A missing propeller file is a clear error.
    std::fs::remove_file(d.join("sub/prop.toml")).unwrap();
    let r = acd(&[
        "oml",
        d.join("p.toml").to_str().unwrap(),
        "--out",
        o.to_str().unwrap(),
    ]);
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("[oml] propeller"));
}

#[test]
fn oml_smooth_step_and_vsp3_are_written_and_vsp3_imports() {
    let p = root().join("examples/fighter.toml");
    let out = tmp("oml-smooth");
    let r = acd(&[
        "oml",
        p.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
        "--formats",
        "step-smooth,vsp3",
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(!out.join("airframe.step").exists());
    let step = std::fs::read_to_string(out.join("airframe_smooth.step")).unwrap();
    assert!(step.contains("B_SPLINE_SURFACE_WITH_KNOTS") && step.contains("MANIFOLD_SOLID_BREP"));
    assert!(!step.contains("FACETED_BREP") && !step.contains("POLY_LOOP"));
    let vsp3 = std::fs::read_to_string(out.join("airframe.vsp3")).unwrap();
    assert!(vsp3.starts_with("<?xml"));
    // the acd importer reads the wing back (planform sections, symmetric)
    let m = acd_tools::import::parse_vsp3(&vsp3, "fighter").expect("vsp3 imports");
    assert!(m.wing_sections.len() >= 2);
    assert!(m.ref_span > 5.0);
}

#[test]
fn oml_cpacs_is_written_and_imports_as_a_starter_project() {
    let p = root().join("examples/fighter.toml");
    let out = tmp("oml-cpacs");
    let r = acd(&[
        "oml",
        p.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
        "--formats",
        "cpacs",
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let f = out.join("airframe.cpacs.xml");
    assert!(std::fs::read_to_string(&f)
        .unwrap()
        .contains("<cpacsVersion>3.4"));
    let af = out.join("airframe.json");
    let proj = out.join("starter.toml");
    let r = acd(&[
        "import",
        f.to_str().unwrap(),
        "--out",
        proj.to_str().unwrap(),
        "--airframe",
        af.to_str().unwrap(),
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(String::from_utf8_lossy(&r.stderr).contains("CPACS model"));
    let json = std::fs::read_to_string(&af).unwrap();
    assert!(json.contains("\"surfaces\"") && json.contains("\"bodies\""));
    assert!(std::fs::read_to_string(&proj)
        .unwrap()
        .contains("[tools.inputs]"));
    // --airframe is refused for other formats
    let r = acd(&[
        "import",
        root().join("examples/models/").to_str().unwrap(),
        "--airframe",
        af.to_str().unwrap(),
    ]);
    assert!(!r.status.success());
}

/// A Python 3 that can import OpenCASCADE (`pip install cadquery-ocp`), or `None` (the united-STEP tests skip).
fn python_with_ocp() -> Option<String> {
    let cands = std::env::var("ACD_PYTHON")
        .ok()
        .into_iter()
        .chain(["python3".to_string(), "python".to_string()]);
    cands.into_iter().find(|py| {
        Command::new(py)
            .args(["-I", "-c", "import OCP"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    })
}

/// `acd oml --formats step-united` on a layout; returns the stdout lines starting with `unite:`.
fn united(py: &str, example: &str) -> Vec<String> {
    let out = tmp(&format!("united-{example}"));
    let o = Command::new(env!("CARGO_BIN_EXE_acd"))
        .env("ACD_PYTHON", py)
        .args([
            "oml",
            root()
                .join(format!("examples/{example}.toml"))
                .to_str()
                .unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--formats",
            "step-united",
        ])
        .output()
        .expect("run acd oml");
    let text = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(o.status.success(), "{example}: {text}");
    assert!(
        out.join("airframe_united.step").is_file(),
        "{example}: no airframe_united.step\n{text}\n{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(
        !String::from_utf8_lossy(&o.stderr).contains("warning"),
        "{example}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("unite: ").map(String::from))
        .collect()
}

/// The united STEP of the rotorcraft layouts is valid, fuses the whole airframe into one solid and keeps the rotor
/// disks separate. Skipped when no Python with `cadquery-ocp` is installed.
#[test]
fn united_step_is_valid_on_fighter_and_tiltrotor() {
    let Some(py) = python_with_ocp() else {
        eprintln!("skipped: no Python with cadquery-ocp");
        return;
    };
    for ex in ["fighter", "layout_vtol_tiltrotor"] {
        let lines = united(&py, ex);
        let u = lines
            .iter()
            .find(|l| l.starts_with("united solids"))
            .unwrap_or_else(|| panic!("{ex}: no united line in {lines:?}"));
        assert!(u.contains("valid: True"), "{ex}: {u}");
        let a = lines
            .iter()
            .find(|l| l.starts_with("airframe solid"))
            .unwrap();
        assert!(a.contains("Fuselage") && a.contains("Wing"), "{ex}: {a}");
        if ex == "layout_vtol_tiltrotor" {
            assert!(
                a.contains("Nacelle (left)") && a.contains("Nacelle (right)"),
                "{a}"
            );
            assert!(
                lines
                    .iter()
                    .any(|l| l.contains("rotating parts") && l.contains("Rotor (left)")),
                "{lines:?}"
            );
        }
    }
}

/// The booms of the lift+cruise layout are joined to the wing by pylons, so the united STEP fuses them into the
/// airframe solid (only the gear and the rotors stay separate). Skipped without Python with `cadquery-ocp`.
#[test]
fn united_step_fuses_lift_cruise_booms_through_pylons() {
    let Some(py) = python_with_ocp() else {
        eprintln!("skipped: no Python with cadquery-ocp");
        return;
    };
    let ex = "layout_vtol_lift_plus_cruise";
    let lines = united(&py, ex);
    let u = lines
        .iter()
        .find(|l| l.starts_with("united solids"))
        .unwrap_or_else(|| panic!("{ex}: no united line in {lines:?}"));
    assert!(u.contains("valid: True"), "{u}");
    let a = lines
        .iter()
        .find(|l| l.starts_with("airframe solid"))
        .unwrap();
    for n in [
        "Boom (left)",
        "Boom (right)",
        "Pylon (left) 1",
        "Pylon (right) 2",
        "Wing",
        "Fuselage",
    ] {
        assert!(a.contains(n), "{n} not in the airframe solid: {a}");
    }
    let apart = lines.iter().find(|l| l.contains("no contact")).unwrap();
    assert!(
        !apart.contains("Boom") && !apart.contains("Pylon"),
        "{apart}"
    );
}

#[test]
fn benchmark_command_prints_the_comparison_and_rejects_unknown_ids() {
    // The 777-200 and T-46A cases carry documented misses, so the full run exits 1 and says which.
    let r = acd(&["benchmark"]);
    assert!(!r.status.success());
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("b777_raymer") && err.contains("t46a"), "{err}");
    assert!(!err.contains("f16") && !err.contains("c172"), "{err}");
    let text = String::from_utf8_lossy(&r.stdout);
    for c in ["Cessna 172S", "737-800", "F-16A", "777-200", "T-46A"] {
        assert!(text.contains(c), "{c} missing");
    }
    assert!(text.contains("pass") && text.contains("FAIL"));
    let one = acd(&["benchmark", "f16"]);
    assert!(
        one.status.success(),
        "{}",
        String::from_utf8_lossy(&one.stderr)
    );
    let md = acd(&["benchmark", "f16", "--markdown"]);
    assert!(String::from_utf8_lossy(&md.stdout).contains("| Quantity |"));
    assert!(!acd(&["benchmark", "nope"]).status.success());
}

#[test]
fn airfoil_generate_and_analyse() {
    let d = tmp("airfoil");
    let r = acd(&[
        "airfoil",
        "generate",
        "--naca",
        "2412",
        "--out",
        d.to_str().unwrap(),
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let dat = std::fs::read_to_string(d.join("naca_2412.dat")).unwrap();
    assert!(dat.starts_with("NACA 2412\n"));
    let dat_path = d.join("naca_2412.dat");
    let r = acd(&[
        "airfoil",
        "analyse",
        "--dat",
        dat_path.to_str().unwrap(),
        "--re",
        "6e6",
        "--out",
        d.to_str().unwrap(),
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let out = String::from_utf8_lossy(&r.stdout);
    assert!(out.contains("alpha_L0       -2."), "{out}");
    assert!(out.contains("Accuracy:"));
    let csv = std::fs::read_to_string(d.join("polar.csv")).unwrap();
    assert!(csv.starts_with("alpha_deg,cl,cd,cm_c4"));
    // Bad input is an error, not a panic.
    let r = acd(&["airfoil", "generate", "--naca", "99"]);
    assert!(!r.status.success());
}

#[test]
fn airfoil_inverse_recovers_a_naca_section() {
    let d = tmp("airfoil-inverse");
    let r = acd(&[
        "airfoil",
        "inverse",
        "--demo-naca",
        "4412",
        "--alpha",
        "2",
        "--out",
        d.to_str().unwrap(),
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let out = String::from_utf8_lossy(&r.stdout);
    assert!(out.contains("Cp mismatch (rms)"), "{out}");
    // the designed section is the 12 percent cambered one that made the target
    assert!(out.contains("t/c 0.12"), "{out}");
    let csv = std::fs::read_to_string(d.join("inverse_cp.csv")).unwrap();
    assert!(csv.starts_with("surface,x,cp_target,cp_design"));
    assert!(d.join("designed.dat").exists());
    // a bad target file is an error, not a panic
    let bad = d.join("bad.csv");
    std::fs::write(&bad, "0.1,1\n").unwrap();
    let r = acd(&["airfoil", "inverse", bad.to_str().unwrap()]);
    assert!(!r.status.success());
}
