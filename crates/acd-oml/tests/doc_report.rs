//! Prints the layout report of the two long guide examples in a fixed text format.
//! `docs/tools/oml_report.py` runs this test and stores the output under `docs/_generated/oml/`,
//! which the user guide quotes. Run by hand with
//! `cargo test -p acd-oml --test doc_report -- --nocapture --test-threads=1`.
use acd_core::project::Project;
use acd_oml::*;

fn dump(file: &str) {
    let path = format!("{}/../../examples/{}", env!("CARGO_MANIFEST_DIR"), file);
    let p = Project::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
    let sol = acd_core::solve::solve(&p);
    let inp = OmlInputs::from_solution(&p, &sol, Overrides::default()).expect("feasible");
    let d = design(&inp);
    let r = &d.report;
    println!("DOC-BEGIN {file}");
    println!(
        "INPUT class={} w0={:.0} S={:.2} mach={:.2} mach_max={:.2} cruise_cl={:.2} empty={:.0} fuel={:.0} payload={:.0}",
        inp.class.label(),
        inp.w0,
        inp.wing_area,
        inp.mach,
        inp.mach_max,
        inp.cruise_cl,
        inp.empty_mass,
        inp.fuel_mass,
        inp.payload_mass
    );
    for l in &r.lines {
        println!(
            "LINE|{}|{}|{:.3}|{}|{}",
            l.group, l.name, l.value, l.unit, l.source
        );
    }
    for c in &r.cg_cases {
        println!(
            "CG|{}|{:.0}|{:.3}|{:.3}|{:.1}",
            c.name, c.mass, c.x_cg, c.static_margin, c.pct_mac
        );
    }
    for n in &r.notes {
        println!("NOTE|{n}");
    }
    let f = &r.fuel;
    println!(
        "FUEL|{:.3}|{:.3}|{:.3}|{:.3}",
        f.required_m3, f.wing_m3, f.fuselage_m3, f.wing_capacity_m3
    );
    if let Some(a) = &r.area_rule {
        println!(
            "AREA|{}|{:.3}|{:.2}|{:.3}|{:.3}",
            a.applied, a.volume, a.length, a.deviation, a.waist_min_scale
        );
    }
    println!("AIRFOIL|{}", r.wing_airfoil);
    println!("DOC-END");
}

#[test]
fn doc_fighter() {
    dump("fighter.toml");
}

#[test]
fn doc_airlifter() {
    dump("tactical_airlifter.toml");
}
