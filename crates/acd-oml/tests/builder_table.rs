//! With a `[configuration]`, the report table must agree with the key numbers.

#[test]
fn builder_geometry_reaches_the_report_table() {
    let text = include_str!("../../../examples/c172.toml");
    let p = acd_core::project::Project::from_toml(text).unwrap();
    let sol = acd_core::solve::solve(&p);
    let o = acd_oml::Overrides::from_project(&p).unwrap_or_default();
    let inp = acd_oml::OmlInputs::from_solution(&p, &sol, o).unwrap();
    assert!(inp.configuration.is_some());
    let d = acd_oml::design(&inp);
    let line = |g: &str, n: &str| {
        d.report
            .lines
            .iter()
            .find(|l| l.group == g && l.name == n)
            .unwrap()
            .value
    };
    let st = &d.report.stability;
    assert!((line("Balance", "Static margin (aft CG)") - st.margin_aft * 100.0).abs() < 1e-9);
    assert!((line("Balance", "Neutral point") - st.x_np).abs() < 1e-9);
    assert!((line("Wing", "MAC") - st.mac).abs() < 1e-9);
}
