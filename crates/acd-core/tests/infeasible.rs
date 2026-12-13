use acd_core::{infeasible, solve, Project};

#[test]
fn impossible_constraint_is_named() {
    let t = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/class_fighter.toml"
    ))
    .unwrap();
    let mut p = Project::from_toml(&t).unwrap();
    // Force every cruise-like constraint's CL requirement beyond the polar by crushing CL max.
    p.aero.cl_max_clean = 0.01;
    p.aero.cl_max_takeoff = 0.01;
    p.aero.cl_max_landing = 0.01;
    let sol = solve(&p);
    assert!(sol.design.is_none(), "expected no design");
    {
        let why = infeasible::why(&sol);
        assert!(!why.is_empty());
        assert!(sol
            .notes
            .iter()
            .any(|n| n.starts_with("No feasible design")));
    }
}
