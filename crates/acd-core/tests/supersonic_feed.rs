//! `[supersonic] feed_constraints`: the wave-drag table adds drag to high-speed constraints.
use acd_core::{solve, Project};

fn example() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/supersonic_fighter.toml"
    ))
    .unwrap()
    .replace("\r\n", "\n") // Windows checkouts have CRLF
}

#[test]
fn feeding_wave_drag_raises_the_design_and_optimized_body_recovers_some() {
    let base = Project::from_toml(&example()).unwrap();
    let req = |d: &acd_core::solve::DesignPoint, key: &str| {
        d.per_constraint
            .iter()
            .find(|(n, _)| n.contains(key))
            .and_then(|(_, v)| *v)
            .expect(key)
    };
    let off = solve(&base).design.expect("feasible");

    let fed_text = example().replace("feed_constraints = false", "feed_constraints = true");
    let fed = solve(&Project::from_toml(&fed_text).unwrap());
    let on = fed.design.as_ref().expect("feasible with wave drag");
    // Takeoff drives this design; the Mach 1.2 and 0.9 conditions need clearly more thrust.
    for key in ["Mach 1.2", "Sustained 4g"] {
        assert!(req(on, key) > req(&off, key) * 1.03, "{key}");
    }
    assert!(on.loading >= off.loading * 0.999);
    assert!(
        fed.notes.iter().any(|n| n.contains("wave drag added")),
        "{:?}",
        fed.notes
    );

    let opt_text = fed_text.replace("feed_optimized = false", "feed_optimized = true");
    let opt = solve(&Project::from_toml(&opt_text).unwrap());
    let o = opt.design.as_ref().expect("feasible, optimized body");
    // The optimized body (E_WD about 1.3 against 2.0) needs less thrust at Mach 1.2 than the
    // as-drawn one, but still more than without wave drag.
    let (m_on, m_opt, m_off) = (
        req(on, "Mach 1.2"),
        req(o, "Mach 1.2"),
        req(&off, "Mach 1.2"),
    );
    assert!(m_opt < m_on && m_opt > m_off, "{m_off} {m_opt} {m_on}");
}

#[test]
fn feed_optimized_needs_the_optimizer() {
    let text = example()
        .replace("feed_constraints = false", "feed_constraints = true")
        .replace("feed_optimized = false", "feed_optimized = true")
        .replace("[supersonic.optimize]\nterms = 10\n", "");
    assert!(Project::from_toml(&text).is_err());
}
