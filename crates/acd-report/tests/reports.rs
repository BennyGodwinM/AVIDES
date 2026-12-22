use acd_core::pareto::{pareto_front, Metric};
use acd_core::units::UnitSystem;
use acd_core::{solve, Project};
use acd_report::*;
use calamine::{open_workbook_from_rs, Data, Reader, Xlsx};
use std::io::Cursor;

const EXAMPLE: &str = include_str!("../../../examples/fighter.toml");

fn setup() -> (Project, acd_core::Solution) {
    let p = Project::from_toml(EXAMPLE).unwrap();
    let s = solve(&p);
    (p, s)
}

fn count(hay: &[u8], needle: &str) -> usize {
    let n = needle.as_bytes();
    hay.windows(n.len()).filter(|w| *w == n).count()
}

#[test]
fn summary_pdf_is_one_page_with_expected_content() {
    let (p, s) = setup();
    let r = ReportInput::new(&p, &s, UnitSystem::Imperial);
    let pdf = summary_pdf(&r);
    assert!(pdf.starts_with(b"%PDF-1.4"));
    assert!(pdf.ends_with(b"%%EOF\n"));
    assert_eq!(count(&pdf, "/Type /Page "), 1);
    for t in [
        "Lightweight fighter",
        "Takeoff 1500 ft",
        "Weight buildup".to_uppercase().as_str(),
        "Mission",
        "lb",
        "psf",
    ] {
        assert!(count(&pdf, t) > 0, "missing {t}");
    }
    assert_eq!(pdf, summary_pdf(&r), "deterministic");
    let si = summary_pdf(&ReportInput::new(&p, &s, UnitSystem::Si));
    assert!(count(&si, "kg") > 0 && count(&si, "psf") == 0);
}

#[test]
fn buildup_pdf_is_multi_page_and_includes_pareto() {
    let (p, s) = setup();
    let pr = pareto_front(
        &p,
        &s,
        &[Metric::TakeoffWeight, Metric::FuelWeight],
        Some(&[0.5, 0.5]),
    );
    let r = ReportInput::new(&p, &s, UnitSystem::Si).with_pareto(&pr);
    let pdf = buildup_pdf(&r);
    assert!(count(&pdf, "/Type /Page ") >= 4);
    assert!(count(&pdf, "TRADE STUDY") > 0);
    assert_eq!(pdf, buildup_pdf(&r));
    let plain = buildup_pdf(&ReportInput::new(&p, &s, UnitSystem::Si));
    assert!(count(&plain, "TRADE STUDY") == 0);
}

#[test]
fn xlsx_has_sheets_values_and_chart() {
    let (p, s) = setup();
    let pr = pareto_front(
        &p,
        &s,
        &[Metric::TakeoffWeight, Metric::InstalledPower],
        None,
    );
    let r = ReportInput::new(&p, &s, UnitSystem::Imperial).with_pareto(&pr);
    let bytes = xlsx(&r).unwrap();
    assert!(count(&bytes, "xl/charts/chart1.xml") > 0, "embedded chart");
    assert_eq!(bytes, xlsx(&r).unwrap(), "deterministic");
    let mut wb: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes)).unwrap();
    let names = wb.sheet_names();
    for n in [
        "Inputs",
        "Constraint curves",
        "Design point",
        "Weight buildup",
        "Mission",
        "Surface grid",
        "Pareto",
    ] {
        assert!(names.iter().any(|x| x == n), "sheet {n} in {names:?}");
    }
    let d = s.design.as_ref().unwrap();
    // Design point: first quantity is takeoff weight in lb.
    let dp = wb.worksheet_range("Design point").unwrap();
    assert_eq!(dp.get((3, 0)), Some(&Data::String("Takeoff weight".into())));
    let Some(Data::Float(w0)) = dp.get((3, 1)) else {
        panic!("w0 cell")
    };
    assert!((w0 - d.sized.w0 / 0.45359237).abs() < 1e-6);
    assert_eq!(dp.get((3, 2)), Some(&Data::String("lb".into())));
    // Weight buildup fractions sum to one.
    let wbs = wb.worksheet_range("Weight buildup").unwrap();
    let total: f64 = (3..8)
        .map(|r| match wbs.get((r, 1)) {
            Some(Data::Float(v)) => *v,
            other => panic!("{other:?}"),
        })
        .sum();
    assert!((total - d.sized.w0 / 0.45359237).abs() < 1e-6);
    // Curves: header plus one row per sample.
    let cc = wb.worksheet_range("Constraint curves").unwrap();
    assert_eq!(cc.height() as usize, s.curve.len() + 1);
    // Surface grid dimensions.
    let sg = wb.worksheet_range("Surface grid").unwrap();
    assert_eq!(sg.height() as usize, s.surface.loading.len() + 2);
    // Mission rows.
    let ms = wb.worksheet_range("Mission").unwrap();
    assert!(ms.height() as usize >= d.sized.mission.segments.len() + 3);
    // Pareto sheet has every front point.
    let ps = wb.worksheet_range("Pareto").unwrap();
    assert_eq!(ps.height() as usize, pr.front.len() + 3);
    // Inputs include the project name path.
    let inp = wb.worksheet_range("Inputs").unwrap();
    assert!(inp
        .rows()
        .any(|row| row[0] == Data::String("aero.cd0".into())));
}

#[test]
fn infeasible_design_still_produces_files() {
    let (mut p, _) = setup();
    p.masses.fixed_fraction = 0.99;
    let s = solve(&p);
    assert!(s.design.is_none());
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    assert!(count(&summary_pdf(&r), "No feasible design point") > 0);
    assert!(buildup_pdf(&r).starts_with(b"%PDF"));
    assert!(xlsx(&r).unwrap().len() > 1000);
}

#[test]
fn write_all_creates_requested_files() {
    let (p, s) = setup();
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    let dir = std::env::temp_dir().join(format!("acd-report-test-{}", std::process::id()));
    let formats = Format::parse_list("pdf,xlsx,html,json,csv").unwrap();
    let files = write_all(&r, &formats, &dir).unwrap();
    assert_eq!(files.len(), 12); // includes design_checks.csv, stability.csv (the example has [stability]), payload_range.csv, ps_map.csv and run_info.json
    assert!(files.iter().all(|f| f.metadata().unwrap().len() > 100));
    assert!(Format::parse_list("pdf,doc").is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn every_format_carries_the_same_run_id_and_the_marking() {
    let (mut p, _) = setup();
    p.marking = Some(acd_core::marking::Marking {
        banner: "TEST BANNER".into(),
        ..Default::default()
    });
    let s = solve(&p);
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    let dir = std::env::temp_dir().join(format!("acd-report-mark-{}", std::process::id()));
    let formats = Format::parse_list("all").unwrap();
    let files = write_all(&r, &formats, &dir).unwrap();
    let side: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("run_info.json")).unwrap()).unwrap();
    let run = format!("Run {}", side["run_id"].as_str().unwrap());
    assert_eq!(side["marking"]["banner"], "TEST BANNER");
    for f in &files {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        // Excel files are zip archives; JSON is covered by the sidecar.
        if name.ends_with(".xlsx") || name.ends_with(".json") {
            continue;
        }
        let text = String::from_utf8_lossy(&std::fs::read(f).unwrap()).to_string();
        assert!(text.contains("TEST BANNER"), "{name} has no banner");
        assert!(text.contains(&run), "{name} has no run ID");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn balance_example_writes_csv_and_html_plot() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/balance_light.toml"
    ))
    .unwrap();
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = solve(&p);
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    let csv = acd_report::balance_csv(&r).expect("balance.csv");
    assert!(csv.contains("limit,\"aft limit\"") && csv.contains("envelope,1,"));
    assert!(html(&r).contains("Weight and balance"));
}

#[test]
fn landing_gear_example_writes_csv_and_html() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/landing_gear_light.toml"
    ))
    .unwrap();
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = solve(&p);
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    let csv = acd_report::landing_gear_csv(&r).expect("landing_gear.csv");
    assert!(csv.contains("wheel_load,\"main wheel static\"") && csv.contains("check,"));
    assert!(html(&r).contains("Landing gear"));
}

#[test]
fn design_checks_appear_in_html_json_and_csv() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/landing_gear_light.toml"
    ))
    .unwrap();
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = solve(&p);
    let dc = &s.design_checks;
    assert!(!dc.is_empty());
    // Every check of the sections that have them is collected, in section order.
    let want = s.stability.as_ref().map_or(0, |r| r.checks.len())
        + s.balance.as_ref().map_or(0, |r| r.checks.len())
        + s.landing_gear.as_ref().map_or(0, |r| r.checks.len());
    assert!(want > 0);
    assert_eq!(dc.checks.len(), want);
    let t = dc.tally();
    assert_eq!(t.pass + t.warn + t.fail, want);
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    let h = html(&r);
    let at = h.find("Design checks").expect("design checks section");
    assert!(at < h.find("Constraint diagram").unwrap(), "near the top");
    assert!(h.contains(&dc.summary()));
    let j: serde_json::Value = serde_json::from_str(&json(&r).unwrap()).unwrap();
    let arr = j["design_checks"]["checks"].as_array().unwrap();
    assert_eq!(arr.len(), want);
    assert!(arr
        .iter()
        .any(|c| c["section"] == "landing_gear" && c["status"].is_string()));
    let dir = std::env::temp_dir().join(format!("acd_dc_{}", std::process::id()));
    let files = write_all(&r, &[Format::Csv], &dir).unwrap();
    assert!(files.iter().any(|f| f.ends_with("design_checks.csv")));
    let csv = std::fs::read_to_string(dir.join("design_checks.csv")).unwrap();
    assert!(csv.starts_with("section,name,value,lo,hi,status,note\n"));
    assert_eq!(csv.lines().count(), want + 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn carrier_example_writes_csv_and_html() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/carrier_trainer.toml"
    ))
    .unwrap();
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = solve(&p);
    assert!(s.carrier.is_some(), "{:?}", s.notes);
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    let csv = acd_report::carrier_csv(&r).expect("carrier.csv");
    assert!(csv.contains("catapult,\"launch airspeed\"") && csv.contains("check,"));
    assert!(csv.contains("flotation,\"tire contact pressure\""));
    assert!(html(&r).contains("Carrier and austere-field operations"));
}

#[test]
fn materials_example_writes_csv_and_html() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/materials_light.toml"
    ))
    .unwrap();
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = solve(&p);
    let m = s.materials.as_ref().expect("materials report");
    assert!(m.rows.len() >= 8, "{:?}", s.notes);
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    let csv = acd_report::materials_csv(&r).expect("materials.csv");
    assert!(csv.contains("\ncfrp_ud,") && csv.contains("\nal_li_2195,"));
    assert!(html(&r).contains("Materials trade"));
}

#[test]
fn solar_example_writes_csv_and_html_section() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/solar_hale_uav.toml"
    ))
    .unwrap();
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = solve(&p);
    assert!(s.solar.as_ref().expect("solar report").closes);
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    let csv = acd_report::solar_csv(&r).expect("solar.csv");
    assert!(csv.contains("balance,\"energy margin\"") && csv.contains("season,162,"));
    assert!(html(&r).contains("Solar energy balance"));
}
#[test]
fn decisions_example_writes_csv_and_html() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/decisions_light.toml"
    ))
    .unwrap();
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = solve(&p);
    let cands = acd_core::pareto::candidates(&p, &s);
    let ds = acd_core::design_space::summarize(&s, &cands, p.propulsion.is_propeller()).unwrap();
    let r = ReportInput::new(&p, &s, UnitSystem::Si).with_design_space(&ds);
    let csv = acd_report::decisions_csv(&r).expect("decisions.csv");
    assert!(csv.starts_with("date,status,title,") && csv.lines().count() > 2);
    // newest first
    let dates: Vec<&str> = csv.lines().skip(1).map(|l| &l[..10]).collect();
    assert!(dates.windows(2).all(|w| w[0] >= w[1]), "{dates:?}");
    let h = html(&r);
    assert!(h.contains("Decision log") && h.contains("Design space"));
}

fn example(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/../../examples/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

/// Light aircraft with loads, structures, aeroelastics and environment tables.
fn depth_project() -> (Project, acd_core::Solution) {
    let mut text = example("structures_light.toml");
    text.push_str(
        "\n[aeroelastics]\ntorsion_frequency_hz = 18.0\nbending_frequency_hz = 6.0\naspect_ratio = 7.5\ntaper_ratio = 0.5\nwing_mass_fraction = 0.09\nea_offset_chords = 0.10\nradius_of_gyration_chords = 0.30\n\n[environment]\nfuel = \"avgas\"\nco2_kg_per_kg_fuel = 3.1\n",
    );
    let p = Project::from_toml(&text).unwrap();
    let s = solve(&p);
    (p, s)
}

#[test]
fn depth_sections_appear_in_html_json_pdf_xlsx_and_full_report() {
    let (p, s) = depth_project();
    let d = s.depth.as_ref().expect("depth modules evaluated");
    assert!(d.loads.is_some() && d.structures.is_some() && d.aeroelastics.is_some());
    assert!(d.environment.is_some(), "errors: {:?}", d.errors);
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    let h = html(&r);
    for t in [
        "Flight loads",
        "Structures (wing box",
        "Aeroelastics",
        "Environment",
    ] {
        assert!(h.contains(t), "html missing {t}");
    }
    assert!(h.contains("aria-label='V-n diagram'"), "V-n plot in html");
    let j: serde_json::Value = serde_json::from_str(&json(&r).unwrap()).unwrap();
    assert!(j["depth"]["loads"]["vd"].as_f64().unwrap() > 0.0);
    assert!(j["depth"]["structures"]["total_kg"].as_f64().unwrap() > 0.0);
    let pdf = buildup_pdf(&r);
    assert!(count(&pdf, "Load factor n") > 0, "V-n plot in pdf");
    assert!(count(&pdf, "FLIGHT LOADS") > 0 || count(&pdf, "Flight loads") > 0);
    let wb: Xlsx<_> = open_workbook_from_rs(Cursor::new(xlsx(&r).unwrap())).unwrap();
    let names = wb.sheet_names();
    for n in ["Loads", "Structures", "Aeroelastics", "Environment"] {
        assert!(names.iter().any(|x| x == n), "missing sheet {n}: {names:?}");
    }
    assert!(!names
        .iter()
        .any(|x| x == "Installation" || x == "Subsystems"));
    let (fh, _, _, _) = acd_report::full::all(&r).unwrap();
    assert!(fh.contains("V-n diagram"));
    assert!(!fh.contains("Add `[loads]`"));
}

#[test]
fn projects_without_the_tables_have_no_depth_sections() {
    let (p, s) = setup();
    assert!(s.depth.is_none());
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    assert!(!json(&r).unwrap().contains("\"depth\""));
    assert!(!html(&r).contains("Flight loads"));
    let wb: Xlsx<_> = open_workbook_from_rs(Cursor::new(xlsx(&r).unwrap())).unwrap();
    assert!(!wb.sheet_names().iter().any(|x| x == "Loads"));
}

#[test]
fn installation_and_subsystems_reports_and_unevaluable_tables() {
    // Jet example with an [installation] table.
    let p = Project::from_toml(&example("engine_catalog_transport.toml")).unwrap();
    let s = solve(&p);
    let d = s.depth.as_ref().expect("installation evaluated");
    assert!(d.installation.is_some(), "errors: {:?}", d.errors);
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    assert!(html(&r).contains("Propulsion installation"));
    // Subsystems on the twin; a [loads] table without vc_eas_ms is reported, not fatal.
    let mut text = example("subsystems_light_twin.toml");
    text.push_str("\n[loads]\ncategory = \"ga_normal\"\n");
    let p = Project::from_toml(&text).unwrap();
    let s = solve(&p);
    let d = s.depth.as_ref().unwrap();
    assert!(d.subsystems.is_some());
    assert!(d.loads.is_none() && d.errors.iter().any(|e| e.contains("[loads]")));
    let h = html(&ReportInput::new(&p, &s, UnitSystem::Si));
    assert!(h.contains("Subsystems") && h.contains("Not evaluated"));
}

#[test]
fn family_example_writes_csv_and_html_table() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/family_utility.toml"
    ))
    .unwrap();
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = solve(&p);
    let f = s.family.as_ref().expect("family");
    assert!(f.csv().contains("\"Stretch +0.8 m, shared wing\",0.800"));
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    assert!(html(&r).contains("Aircraft family"));
}

#[test]
fn multimission_example_writes_csv_and_html_table() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/multimission_trainer.toml"
    ))
    .unwrap();
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = solve(&p);
    let m = s.multimission.as_ref().expect("multimission");
    assert!(m.csv().contains("\"Light strike\",false"));
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    assert!(html(&r).contains("Multi-mission envelope"));
}

#[test]
fn supersonic_example_writes_csv_and_html() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/supersonic_fighter.toml"
    ))
    .unwrap();
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = solve(&p);
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    let csv = acd_report::supersonic_csv(&r).expect("supersonic.csv");
    assert!(
        csv.contains("sears_haack,\"(D/q) Sears-Haack\"") && csv.contains("cd0,\"Mach 1.200\"")
    );
    assert!(html(&r).contains("Supersonic first look"));
    assert!(csv.contains("optimization,\"(D/q) optimized\"") && csv.contains("optimized_area,"));
    assert!(html(&r).contains("Area-rule optimization"));
    let full = acd_report::full::html(&r);
    assert!(
        full.contains("Supersonic wave drag and area rule")
            && full.contains("Optimized body area distribution")
    );
}

#[test]
fn trades_sections_appear_in_pdf_and_xlsx() {
    let (p, s) = setup();
    let t = acd_trades::tornado(&p, &acd_trades::TornadoOpts::default(), None).unwrap();
    let g = acd_trades::growth(&p, None).unwrap();
    let plain = ReportInput::new(&p, &s, UnitSystem::Imperial);
    let r = plain.with_trades(&t, Some(&g));
    let pdf = buildup_pdf(&r);
    assert!(pdf.starts_with(b"%PDF"));
    assert!(count(&pdf, "SENSITIVITY") > 0, "tornado section heading");
    assert!(count(&pdf, "payload and crew") > 0);
    assert!(count(&pdf, "GROWTH FACTORS") > 0);
    assert_eq!(count(&buildup_pdf(&plain), "SENSITIVITY"), 0);
    let book = xlsx(&r).unwrap();
    let mut wb: Xlsx<_> = open_workbook_from_rs(Cursor::new(book)).unwrap();
    let sh = wb.worksheet_range("Sensitivity").unwrap();
    assert!(sh.height() as usize >= t.entries.len() + 3);
    assert!(sh
        .rows()
        .any(|row| row[0] == Data::String("payload and crew".into())));
    assert!(sh
        .rows()
        .any(|row| row[0] == Data::String("Payload".into())));
    let plain_book = xlsx(&plain).unwrap();
    let wb2: Xlsx<_> = open_workbook_from_rs(Cursor::new(plain_book)).unwrap();
    assert!(!wb2.sheet_names().iter().any(|n| n == "Sensitivity"));
}

#[test]
fn concepts_example_writes_csv_and_html() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/concepts_light.toml"
    ))
    .unwrap();
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = solve(&p);
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    let csv = acd_report::concepts_csv(&r).expect("concepts.csv");
    assert!(csv.starts_with("rank,id,datum,") && csv.lines().count() > 2);
    assert!(html(&r).contains("Concept down-select"));
}

#[test]
fn qfd_example_writes_html() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/qfd_light.toml"
    ))
    .unwrap();
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = solve(&p);
    let q = s.qfd.as_ref().expect("qfd report");
    assert!(q.csv().starts_with("rank,characteristic,"));
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    assert!(html(&r).contains("Requirements derivation (QFD)"));
}

#[test]
fn powertrain_example_writes_csv_and_html_section() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/powertrain_trainer.toml"
    ))
    .unwrap();
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = solve(&p);
    let pt = s.powertrain.as_ref().expect("powertrain report");
    assert!(pt.cases.iter().all(|c| c.converged));
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    let csv = acd_report::powertrain_csv(&r).expect("powertrain.csv");
    assert!(csv.contains("All-electric,\"takeoff mass\"") && csv.contains("segment,"));
    assert!(html(&r).contains("Electric and hybrid powertrain"));
}

#[test]
fn uncertainty_sheet_appears_only_with_a_study() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/fighter.toml"
    ))
    .unwrap();
    let p = Project::from_toml(&text).unwrap();
    let s = solve(&p);
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    let wb: Xlsx<_> = open_workbook_from_rs(Cursor::new(xlsx(&r).unwrap())).unwrap();
    assert!(!wb.sheet_names().iter().any(|n| n == "Uncertainty"));
    let spec = acd_uncertainty::spec::UncertaintySpec {
        inputs: acd_uncertainty::presets::default_inputs(&p),
        ..Default::default()
    };
    let opts = acd_uncertainty::study::RunOptions {
        samples: Some(60),
        ..Default::default()
    };
    let u = acd_uncertainty::run(&p, &spec, &opts, None).unwrap();
    let r = r.with_uncertainty(&u);
    let mut wb: Xlsx<_> = open_workbook_from_rs(Cursor::new(xlsx(&r).unwrap())).unwrap();
    let sh = wb.worksheet_range("Uncertainty").unwrap();
    assert!(sh
        .rows()
        .any(|row| matches!(&row[0], Data::String(t) if t.starts_with("Takeoff weight"))));
}

#[test]
fn ir_signature_example_writes_csv_and_html() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/ir_signature_fighter.toml"
    ))
    .unwrap();
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = solve(&p);
    let r = ReportInput::new(&p, &s, UnitSystem::Si);
    let csv = acd_report::ir_signature_csv(&r).expect("ir_signature.csv");
    assert!(csv.contains("intensity,\"MWIR 3.0-5.0 um total\"") && csv.contains("detection,"));
    assert!(html(&r).contains("IR signature"));
}
