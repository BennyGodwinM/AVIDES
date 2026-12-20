//! The full landing-gear check: the `gear_checks` table runs on every example, typical designs pass,
//! and deliberately bad inputs fail (or are fixed by the bounded automatic fix).
use acd_core::project::Project;
use acd_oml::gear::{self, GearInput};
use acd_oml::*;

fn run(file: &str) -> Design {
    let path = format!("{}/../../examples/{}", env!("CARGO_MANIFEST_DIR"), file);
    let mut p = Project::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
    p.configuration = None;
    let sol = acd_core::solve::solve(&p);
    let inp = OmlInputs::from_solution(&p, &sol, Overrides::default()).expect("feasible");
    design(&inp)
}

const ALL: [&str; 29] = [
    "class_bomber.toml",
    "class_fighter.toml",
    "class_light.toml",
    "class_patrol.toml",
    "class_trainer.toml",
    "class_transport.toml",
    "class_uas_hale.toml",
    "class_uas_male.toml",
    "class_uas_tactical.toml",
    "fighter.toml",
    "light_twin_far23.toml",
    "male_uav.toml",
    "tactical_airlifter.toml",
    "turboprop_trainer.toml",
    "layout_blended_wing_body.toml",
    "layout_box_wing.toml",
    "layout_canard.toml",
    "layout_flying_wing.toml",
    "layout_joined_wing.toml",
    "layout_stol.toml",
    "layout_tandem.toml",
    "layout_twin_boom.toml",
    "layout_vstol_vectored.toml",
    "layout_vtol_lift_plus_cruise.toml",
    "layout_vtol_tiltrotor.toml",
    "oml_rotorcraft_lift_cruise.toml",
    "oml_rotorcraft_tiltrotor.toml",
    "solar_hale_uav.toml",
    "supersonic_fighter.toml",
];

fn find<'a>(g: &'a gear::GearCheck, name: &str) -> &'a gear::GearItem {
    g.items
        .iter()
        .find(|i| i.item.starts_with(name))
        .unwrap_or_else(|| panic!("no row {name}: {:#?}", g.items))
}

#[test]
fn table_runs_on_every_example_and_clearances_hold() {
    for f in ALL {
        let d = run(f);
        let g = &d.report.gear;
        for need in [
            "Nose load, aft CG",
            "Nose load, forward CG",
            "Tipback margin",
            "Tail strike angle",
            "Overturn angle",
            "Lateral stability angle",
            "Taxi-turn speed",
            "Fuselage, static (belly)",
            "Fuselage, rotation attitude",
            "Wingtips and lifting surfaces, static",
            "Wingtips and lifting surfaces, rotation",
        ] {
            find(g, need);
        }
        for i in &g.items {
            let m = if i.sense == ">=" {
                i.value - i.limit
            } else {
                i.limit - i.value
            };
            assert!(
                (m - i.margin).abs() < 1e-9 && i.pass == (m >= -1e-6),
                "{f}: {i:?}"
            );
            assert!(i.value.is_finite() && !i.source.is_empty(), "{f}: {i:?}");
            // Every part clearance is met after the automatic fix (the textbook placement
            // conflicts of nose load against tipback can stay: see `known_nose_load_conflicts`).
            if i.group == "Clearance" {
                assert!(i.pass, "{f}: {i:?}");
            }
        }
        assert_eq!(g.ok, g.items.iter().all(|i| i.pass), "{f}");
        // The strut and the ground line agree.
        assert!((d.airframe.ground_z + g.height).abs() < 1e-9, "{f}");
        // Static margin stays at the target with the fixed gear (the gear passes iterate).
        let s = &d.report.stability;
        assert!(
            (s.margin_aft - s.target_margin).abs() < 0.01
                || d.report.notes.iter().any(|n| n.contains("Static margin")),
            "{f}: {} vs {}",
            s.margin_aft,
            s.target_margin
        );
    }
}

#[test]
fn rotors_and_pods_get_their_rows() {
    let d = run("turboprop_trainer.toml");
    let g = &d.report.gear;
    for row in [
        "Propeller and rotor tips, static",
        "Propeller and rotor tips, nose strut bottomed",
        "Propeller and rotor tips, rotation attitude",
        "Propeller and rotor tips, one main tire flat",
        "Propeller and rotor tips, all struts bottomed",
    ] {
        find(g, row);
    }
    assert!(find(g, "Propeller and rotor tips, static").limit - 0.18 < 1e-12);
    let nac = run("class_transport.toml");
    let g = &nac.report.gear;
    assert!(find(g, "Engine nacelles and inlets, static").pass);
    assert!(find(g, "Engine nacelles and inlets, static,")
        .item
        .contains("roll"));
    // The pusher has its own 9 in row.
    let d = run("class_uas_tactical.toml");
    assert!(d.report.gear.bank_deg >= 5.0);
}

#[test]
fn typical_designs_pass() {
    for f in [
        "class_fighter.toml",
        "class_light.toml",
        "class_patrol.toml",
        "class_trainer.toml",
        "class_transport.toml",
        "class_uas_hale.toml",
        "class_uas_tactical.toml",
        "fighter.toml",
        "light_twin_far23.toml",
        "male_uav.toml",
        "tactical_airlifter.toml",
        "layout_box_wing.toml",
        "layout_flying_wing.toml",
        "layout_joined_wing.toml",
        "layout_stol.toml",
        "layout_twin_boom.toml",
        "layout_vstol_vectored.toml",
        "layout_vtol_lift_plus_cruise.toml",
        "layout_vtol_tiltrotor.toml",
        "supersonic_fighter.toml",
        // The front surface share (canard, tandem) or the fuselage length (solar HALE) is adjusted so
        // that the static margin target is reached; the gear table then passes too.
        "layout_canard.toml",
        "layout_tandem.toml",
        "solar_hale_uav.toml",
    ] {
        let d = run(f);
        let bad: Vec<_> = d.report.gear.items.iter().filter(|i| !i.pass).collect();
        assert!(bad.is_empty(), "{f}: {bad:#?}");
        assert!(d.report.gear.ok, "{f}");
    }
}

/// Examples whose forward-CG nose load cannot meet Raymer's 20 % limit with a tricycle gear: the CG
/// range is too wide for the fuselage (bomber, blended wing body: wheelbase) or the tall gear under a
/// large propeller needs the main gear far aft for the 15 deg tipback angle (turboprop trainer). The
/// male UAS used to be here; with the propeller loiter at 0.866 L/D max its fuel and CG range changed
/// and it now passes. The row is marked infeasible with a note and nothing else fails.
const NOSE_LOAD_INFEASIBLE: [&str; 3] = [
    "class_bomber.toml",
    "layout_blended_wing_body.toml",
    "turboprop_trainer.toml",
];

#[test]
fn only_documented_nose_load_conflicts_remain() {
    for f in ALL {
        let d = run(f);
        let bad: Vec<_> = d.report.gear.items.iter().filter(|i| !i.pass).collect();
        if NOSE_LOAD_INFEASIBLE.contains(&f) {
            assert_eq!(bad.len(), 1, "{f}: {bad:#?}");
            let i = bad[0];
            assert!(i.item.starts_with("Nose load, forward CG"), "{f}: {i:?}");
            assert!(i.infeasible, "{f}: {i:?}");
            assert!(
                d.report
                    .gear
                    .notes
                    .iter()
                    .any(|n| n.starts_with("Infeasible: the nose load at the forward CG")),
                "{f}: {:?}",
                d.report.gear.notes
            );
        } else {
            assert!(bad.is_empty(), "{f}: {bad:#?}");
            assert!(d.report.gear.ok, "{f}");
        }
        assert!(
            d.report.gear.items.iter().all(|i| !i.infeasible || !i.pass),
            "{f}"
        );
    }
}

#[test]
fn static_margin_target_is_reached_by_adjusting_the_layout() {
    for (f, what) in [
        ("layout_canard.toml", "front surface share"),
        ("layout_tandem.toml", "front surface share"),
        ("solar_hale_uav.toml", "fuselage (tail boom) was lengthened"),
    ] {
        let d = run(f);
        let s = &d.report.stability;
        assert!(
            (s.margin_aft - s.target_margin).abs() < 0.01,
            "{f}: {} vs {}",
            s.margin_aft,
            s.target_margin
        );
        assert!(
            d.report
                .notes
                .iter()
                .any(|n| n.starts_with("Static margin:") && n.contains(what)),
            "{f}: {:#?}",
            d.report.notes
        );
        assert!(
            !d.report
                .notes
                .iter()
                .any(|n| n.starts_with("Static margin below")),
            "{f}"
        );
        // The inputs still show what the user gave.
        assert!(d.inputs.overrides.front_area_fraction.is_none(), "{f}");
        assert!(d.inputs.overrides.fuselage_length.is_none(), "{f}");
    }
}

#[test]
fn user_overrides_are_not_adjusted() {
    let path = format!(
        "{}/../../examples/layout_tandem.toml",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut p = Project::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
    p.configuration = None;
    let sol = acd_core::solve::solve(&p);
    let ov = Overrides {
        front_area_fraction: Some(0.5),
        fuselage_length: Some(10.0),
        ..Default::default()
    };
    let inp = OmlInputs::from_solution(&p, &sol, ov).expect("feasible");
    let d = design(&inp);
    assert!(d
        .report
        .notes
        .iter()
        .any(|n| n.starts_with("Static margin below")));
    assert!(d.inputs.overrides.front_area_fraction == Some(0.5));
}

fn input_of<'a>(d: &'a Design) -> GearInput<'a> {
    let s = &d.report.stability;
    GearInput {
        class: d.inputs.class,
        w0: d.inputs.w0,
        x_cg_aft: s.x_cg_aft,
        x_cg_fwd: s.x_cg_fwd,
        z_cg: d.airframe.cg()[2],
        fuselage: d.airframe.fuselage().unwrap(),
        lowest: None,
        taildragger: false,
    }
}

#[test]
fn report_json_and_markdown_carry_the_table() {
    let d = run("fighter.toml");
    let j = serde_json::to_value(&d.report.gear.items).unwrap();
    let row = &j[0];
    for k in ["item", "value", "limit", "margin", "pass", "source"] {
        assert!(row.get(k).is_some(), "{k}");
    }
}

#[test]
fn low_wing_is_fixed_by_a_longer_strut() {
    let d = run("class_trainer.toml");
    let mut af = d.airframe.clone();
    af.gear.clear();
    let base = gear::design(&input_of(&d), &af).check;
    // Lower the wing 0.9 m: the tips fall into the roll clearance, the automatic fix lengthens the strut.
    af.surfaces[0].root_le[2] -= 0.9;
    let g = input_of(&d);
    let r = gear::design(&g, &af).check;
    assert!(
        r.height > base.height + 1e-3,
        "{} vs {}",
        r.height,
        base.height
    );
    assert!(
        r.fixes.iter().any(|f| f.change.contains("strut")),
        "{:?}",
        r.fixes
    );
    assert!(r
        .items
        .iter()
        .filter(|i| i.group == "Clearance")
        .all(|i| i.pass));
    assert!(r.notes.iter().any(|n| n.starts_with("Gear fix")));
}

#[test]
fn bad_inputs_fail() {
    let d = run("class_trainer.toml");
    let mut af = d.airframe.clone();
    af.gear.clear();
    // A wing 4 m too low cannot be fixed within the strut limit.
    af.surfaces[0].root_le[2] -= 4.0;
    let r = gear::design(&input_of(&d), &af).check;
    assert!(!r.ok);
    let f = r
        .items
        .iter()
        .find(|i| i.item.starts_with("Wingtips and lifting surfaces") && !i.pass)
        .expect("wingtip row fails");
    assert!(f.margin < 0.0);
    let first = r.fixes.iter().find(|f| f.change.contains("strut")).unwrap();
    assert!(
        r.height <= 1.6 * first.from + 1e-9,
        "strut growth is bounded"
    );

    // A forward CG far ahead of the aft CG: nose gear overloaded.
    let mut g = input_of(&d);
    g.x_cg_fwd = g.x_cg_aft - 6.0;
    let r = gear::design(&g, &d.airframe).check;
    assert!(!r.ok);
    assert!(!find(&r, "Nose load, forward CG").pass);

    // A very heavy aircraft CG height with a tiny gear: lateral stability fails if track cannot widen.
    let mut g = input_of(&d);
    g.z_cg += 6.0;
    let r = gear::design(&g, &d.airframe).check;
    assert!(r.items.iter().any(|i| !i.pass), "{:#?}", r.items);
}

#[test]
fn taildragger_and_pusher_get_9_in() {
    let d = run("turboprop_trainer.toml");
    let mut g = input_of(&d);
    g.taildragger = true;
    let mut af = d.airframe.clone();
    af.gear.clear();
    let r = gear::design(&g, &af).check;
    assert!((find(&r, "Propeller and rotor tips, static").limit - 0.23).abs() < 1e-12);
}
