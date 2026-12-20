use acd_core::{solve, Project};
use std::path::PathBuf;

fn examples() -> Vec<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    v.sort();
    v
}

fn load(name: &str) -> Project {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name);
    Project::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn w0(p: &Project) -> f64 {
    solve(p).design.expect("feasible").sized.w0
}

#[test]
fn every_example_solves_feasibly() {
    for path in examples() {
        let text = std::fs::read_to_string(&path).unwrap();
        let p = Project::from_toml(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let s = solve(&p);
        let d = s
            .design
            .unwrap_or_else(|| panic!("{} has no design", path.display()));
        let x = &d.sized;
        assert!(
            (x.payload + x.fuel + x.empty - x.w0).abs() < 1e-6 * x.w0,
            "{}",
            path.display()
        );
        // Design is on the boundary of the constraints, hover floor included.
        let worst = d
            .per_constraint
            .iter()
            .filter_map(|(_, v)| *v)
            .fold(0.0_f64, f64::max);
        assert!(
            (worst - d.loading).abs() < 1e-9 * worst.max(1.0),
            "{}",
            path.display()
        );
    }
}

/// Simple model plus conventional layout: the resolved project is the original project.
#[test]
fn simple_model_is_unchanged() {
    let p = load("fighter.toml");
    assert!(p.weight_model.is_simple() && p.layout == Default::default());
    let r = p.resolve();
    assert!(r.layout.is_identity());
    let d = solve(&p).design.unwrap();
    let old = acd_core::sizing::size(&p.masses, &p.mission, &p.aero, d.ws, d.loading).unwrap();
    assert_eq!(old.w0, d.sized.w0);
    assert_eq!(old.empty, d.sized.empty);
    assert_eq!(d.sized.lift_system, 0.0);
}

#[test]
fn layout_swap_moves_design_in_expected_direction() {
    let base = load("fighter.toml");
    let w_conv = w0(&base);
    let mut fw = base.clone();
    fw.layout =
        acd_core::layout::Layout::new(acd_core::layout::LayoutKind::FlyingWing, Default::default());
    assert!(w0(&fw) < w_conv, "flying wing should be lighter");
    let mut tb = base.clone();
    tb.layout =
        acd_core::layout::Layout::new(acd_core::layout::LayoutKind::TwinBoom, Default::default());
    assert!(w0(&tb) > w_conv, "twin boom should be heavier");
    let mut cn = base.clone();
    cn.layout =
        acd_core::layout::Layout::new(acd_core::layout::LayoutKind::Canard, Default::default());
    assert!(w0(&cn) > w_conv, "canard placeholders cost weight");
}

#[test]
fn vtol_hover_requirement_drives_thrust_loading() {
    let base = load("fighter.toml");
    let d0 = solve(&base).design.unwrap();
    let v = load("layout_vstol_vectored.toml");
    let d1 = solve(&v).design.unwrap();
    assert!(d1.loading >= 1.2 - 1e-9 && d1.loading > d0.loading);
    assert!(d1.sized.w0 > d0.sized.w0);
    assert!(d1.active.iter().any(|n| n.contains("Hover")));
    // The tiltrotor hover requirement scales with the square root of disk loading.
    let mut t = load("layout_vtol_tiltrotor.toml");
    let l1 = solve(&t).design.unwrap().loading;
    t.layout.lift.disk_loading = Some(2000.0);
    let l2 = solve(&t).design.unwrap().loading;
    assert!(l2 > l1);
}

#[test]
fn stol_adds_ground_roll_constraints_and_lift() {
    let p = load("layout_stol.toml");
    let r = p.resolve();
    assert_eq!(r.constraints.len(), p.constraints.len() + 2);
    assert!(r.aero.cl_max_landing > p.aero.cl_max_landing);
    let mut shorter = p.clone();
    shorter.layout.lift.stol_distance = Some(90.0);
    assert!(w0(&shorter) > w0(&p));
}

#[test]
fn statistical_models_converge_and_respond_to_class() {
    let r = load("weights_raymer.toml");
    let d = solve(&r).design.unwrap();
    let frac = d.sized.empty / d.sized.w0;
    assert!(frac > 0.3 && frac < 0.8);
    // Heavier payload -> heavier aircraft with a statistical model too.
    let mut h = r.clone();
    h.masses.payload.0 *= 1.5;
    assert!(w0(&h) > d.sized.w0);
    // Composite construction is lighter (0.95 factor, Raymer Sec. 3.3).
    if let acd_core::weights::WeightModel::Raymer { composite, .. } = &mut h.weight_model {
        *composite = true;
    }
    assert!(
        w0(&h)
            < w0(&{
                let mut x = h.clone();
                if let acd_core::weights::WeightModel::Raymer { composite, .. } =
                    &mut x.weight_model
                {
                    *composite = false;
                }
                x
            })
    );
}

#[test]
fn project_roundtrips_through_toml() {
    for name in [
        "layout_stol.toml",
        "weights_roskam.toml",
        "layout_canard.toml",
    ] {
        let p = load(name);
        let text = toml::to_string(&p).unwrap_or_else(|e| panic!("{name}: {e}"));
        let q = Project::from_toml(&text).unwrap_or_else(|e| panic!("{name}: {e}\n{text}"));
        assert_eq!(p.layout, q.layout);
        assert_eq!(p.weight_model, q.weight_model);
    }
}

#[test]
fn disabled_constraints_are_ignored_by_resolve_and_solve() {
    let p = load("fighter.toml");
    let base = solve(&p).design.unwrap().loading;
    let mut q = p.clone();
    // Disable the constraint that drives the design: the required loading must fall.
    let driver = solve(&p).design.unwrap().active.first().cloned().unwrap();
    let c = q.constraints.iter_mut().find(|c| c.name == driver).unwrap();
    c.enabled = false;
    assert_eq!(
        q.resolve().constraints.len(),
        p.resolve().constraints.len() - 1
    );
    assert!(solve(&q).design.unwrap().loading < base);
    // `enabled = true` is not serialised.
    assert!(!toml::to_string(&p).unwrap().contains("enabled"));
    assert!(toml::to_string(&q).unwrap().contains("enabled = false"));
    // All disabled is invalid.
    for c in &mut q.constraints {
        c.enabled = false;
    }
    assert!(q.validate().is_err());
}

#[test]
fn component_weights_example_gives_positive_buildup() {
    let p = load("component_weights_gaa.toml");
    let s = solve(&p);
    let b = s.component_weights.expect("buildup present");
    let d = s.design.unwrap();
    assert!(b.total_lb() > 500.0, "{}", b.total_lb());
    // Same order of magnitude as the sized empty weight.
    let empty_lb = d.sized.empty / 0.45359237;
    assert!(
        b.total_lb() > 0.3 * empty_lb && b.total_lb() < 3.0 * empty_lb,
        "{} vs {}",
        b.total_lb(),
        empty_lb
    );
}

#[test]
fn component_weights_rejects_unknown_input_naming_method() {
    let text = std::fs::read_to_string(format!(
        "{}/../../examples/component_weights_gaa.toml",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
    .replace("\r\n", "\n");
    let bad = text.replace("n_p = 4.0", "n_p = 4.0\nbogus = 1.0");
    let e = Project::from_toml(&bad).unwrap_err().to_string();
    assert!(e.contains("raymer_ga") && e.contains("bogus"), "{e}");
    let missing = text.replace("n_p = 4.0\n", "");
    assert!(Project::from_toml(&missing).is_err());
}

#[test]
fn component_weights_absent_is_none_and_from_sizing_overrides() {
    let p = load("class_light.toml");
    assert!(solve(&p).component_weights.is_none());
    let p = load("component_weights_gaa.toml");
    let d = solve(&p).design.unwrap();
    let cw = p.component_weights.as_ref().unwrap().with_sizing(
        d.sized.w0,
        d.wing_area,
        d.installed,
        true,
    );
    let w = cw.inputs["w_dg"].as_float().unwrap();
    assert!((w - d.sized.w0 / 0.45359237).abs() < 1e-6);
}

// ---- airframe arrangement and placement -------------------------------------------------

#[test]
fn three_surface_layout_solves_and_differs_from_conventional() {
    let base = load("class_light.toml");
    let mut p = base.clone();
    p.layout.kind = acd_core::layout::LayoutKind::ThreeSurface;
    let (a, b) = (w0(&base), w0(&p));
    assert!(
        b.is_finite() && (a - b).abs() > 1e-6,
        "three-surface must change the sizing: {a} vs {b}"
    );
}

#[test]
fn high_wing_is_heavier_than_low_wing_and_the_override_wins() {
    let base = load("class_light.toml");
    let with = |pos: &str| {
        let mut p = base.clone();
        let mut t = toml::value::Table::new();
        t.insert("wing_position".into(), toml::Value::String(pos.into()));
        p.oml = Some(toml::Value::Table(t));
        p
    };
    let (low, high, shoulder) = (w0(&with("low")), w0(&with("high")), w0(&with("shoulder")));
    assert!((low - w0(&base)).abs() < 1e-9, "low wing is the baseline");
    assert!(
        high > low,
        "high wing (+20% wing structure, Sadraey 5.3.1): {high} vs {low}"
    );
    assert!((high - shoulder).abs() < 1e-9);
    let mut p = with("high");
    p.layout.overrides.wing_mass_factor = Some(1.0);
    assert!(
        (w0(&p) - low).abs() < 1e-9,
        "[layout] wing_mass_factor wins"
    );
}

#[test]
fn t_tail_scales_tail_volumes_and_efficiency() {
    use acd_core::stability::{analyse, StabilityInputs, TailType};
    let conv = StabilityInputs::default();
    let tt = StabilityInputs {
        tail_type: Some(TailType::TTail),
        ..StabilityInputs::default()
    };
    let (rc, rt) = (analyse(&conv, 16.0).unwrap(), analyse(&tt, 16.0).unwrap());
    assert!((rt.htail_volume / rc.htail_volume - 0.95).abs() < 1e-9);
    assert!((rt.vtail_volume / rc.vtail_volume - 0.95).abs() < 1e-9);
    assert!((tt.effective_tail_efficiency() - 1.0).abs() < 1e-12);
    let explicit = StabilityInputs {
        tail_type: Some(TailType::TTail),
        tail_efficiency: 0.8,
        ..StabilityInputs::default()
    };
    assert!((explicit.effective_tail_efficiency() - 0.8).abs() < 1e-12);
}

#[test]
fn placeholder_layouts_warn_and_conventional_does_not() {
    let box_wing =
        acd_core::Project::from_toml(include_str!("../../../examples/layout_box_wing.toml"))
            .unwrap();
    let s = acd_core::solve(&box_wing);
    assert!(
        s.notes.iter().any(|n| n.starts_with("Placeholder values")),
        "{:?}",
        s.notes
    );
    let fighter =
        acd_core::Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
    let s = acd_core::solve(&fighter);
    assert!(!s.notes.iter().any(|n| n.starts_with("Placeholder values")));
}
