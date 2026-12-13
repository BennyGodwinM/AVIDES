//! Property tests: diff symmetry, patch round trip, snapshot round trip, attribution identity.

use acd_core::Project;
use acd_versions::diff::{
    apply_all, diff_projects, diff_trees, tree, trees_equivalent, ChangeKind,
};
use acd_versions::{attribute, summarize, Store};
use proptest::prelude::*;

fn fighter() -> Project {
    Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap()
}

#[derive(Debug, Clone)]
struct Tweak {
    payload: f64,
    cd0: f64,
    k1: f64,
    fixed: f64,
    beta: f64,
    constraint: usize,
    drop: Option<usize>,
    toggle: Option<usize>,
}

fn tweak() -> impl Strategy<Value = Tweak> {
    (
        0.8..1.25f64,
        0.016..0.03f64,
        0.10..0.15f64,
        0.19..0.26f64,
        0.75..1.0f64,
        0usize..7,
        proptest::option::of(0usize..7),
        proptest::option::of(0usize..7),
    )
        .prop_map(
            |(payload, cd0, k1, fixed, beta, constraint, drop, toggle)| Tweak {
                payload,
                cd0,
                k1,
                fixed,
                beta,
                constraint,
                drop,
                toggle,
            },
        )
}

fn apply(base: &Project, t: &Tweak) -> Project {
    let mut p = base.clone();
    p.masses.payload.0 *= t.payload;
    p.aero.cd0 = t.cd0;
    p.aero.k1 = t.k1;
    p.masses.fixed_fraction = t.fixed;
    let n0 = p.constraints.len();
    p.constraints[t.constraint % n0].beta = t.beta;
    if let Some(i) = t.toggle {
        let n = p.constraints.len();
        p.constraints[i % n].enabled = false;
    }
    if let Some(i) = t.drop {
        if p.constraints.len() > 3 {
            let n = p.constraints.len();
            p.constraints.remove(i % n);
        }
    }
    if !p.constraints.iter().any(|c| c.enabled) {
        p.constraints[0].enabled = true;
    }
    p
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn diff_with_self_is_empty(t in tweak()) {
        let p = apply(&fighter(), &t);
        prop_assert!(diff_projects(&p, &p).is_empty());
    }

    #[test]
    fn diff_is_symmetric(t in tweak(), u in tweak()) {
        let (a, b) = (apply(&fighter(), &t), apply(&fighter(), &u));
        let (ab, ba) = (diff_projects(&a, &b), diff_projects(&b, &a));
        prop_assert_eq!(ab.changes.len(), ba.changes.len());
        for c in &ab.changes {
            let r = ba.changes.iter().find(|x| x.path == c.path).expect("path in both");
            prop_assert_eq!(&r.old, &c.new);
            prop_assert_eq!(&r.new, &c.old);
            let flipped = match c.kind {
                ChangeKind::Added => ChangeKind::Removed,
                ChangeKind::Removed => ChangeKind::Added,
                k => k,
            };
            prop_assert_eq!(r.kind, flipped);
        }
    }

    #[test]
    fn applying_the_diff_reproduces_b(t in tweak(), u in tweak()) {
        let (a, b) = (apply(&fighter(), &t), apply(&fighter(), &u));
        let d = diff_projects(&a, &b);
        let mut x = tree(&a);
        let tb = tree(&b);
        apply_all(&mut x, &tb, &d.changes);
        prop_assert!(trees_equivalent(&x, &tb), "{:?}", diff_trees(&x, &tb));
    }

    #[test]
    fn toml_text_roundtrip_is_not_a_change(t in tweak()) {
        let p = apply(&fighter(), &t);
        let again = Project::from_toml(&toml::to_string(&p).unwrap()).unwrap();
        prop_assert!(diff_projects(&p, &again).is_empty());
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    #[test]
    fn attribution_accounts_for_the_whole_change(t in tweak()) {
        let a = fighter();
        let b = apply(&a, &t);
        let (sa, sb) = (summarize(&a), summarize(&b));
        prop_assume!(sa.feasible() && sb.feasible());
        let at = attribute(&a, &b, &sa, &sb);
        for m in &at.metrics {
            let sum: f64 = m.contributions.iter().filter_map(|c| c.value).sum();
            // Exact identity: shares plus the reported residual are the total.
            prop_assert!((sum + m.residual - m.total).abs() <= 1e-9 * (1.0 + m.total.abs()));
            // Shares are either finite or flagged infeasible.
            for c in &m.contributions {
                prop_assert!(c.value.is_some() != c.infeasible);
            }
        }
        // The residual is the interaction between changes; it can be large when the result is
        // strongly nonlinear in the changed inputs (a bound on it is not an invariant), but it
        // must be a finite number.
        let o = at.metric("objective").unwrap();
        prop_assert!(o.residual.is_finite(), "{o:?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn snapshots_round_trip(t in tweak(), name in "[a-z][a-z0-9 ]{0,12}") {
        let p = apply(&fighter(), &t);
        let text = toml::to_string(&p).unwrap();
        let dir = std::env::temp_dir().join(format!("acd-props-{}-{}", std::process::id(), name.replace(' ', "_")));
        let _ = std::fs::remove_dir_all(&dir);
        let st = Store::open(dir.join("p.acd-snapshots"));
        let s = st.save(&text, Some(&name), "note").unwrap();
        let back = st.get(&name).unwrap();
        prop_assert_eq!(&back, &s);
        prop_assert_eq!(&back.toml, &text);
        prop_assert!(diff_projects(&p, &back.project().unwrap()).is_empty());
        prop_assert_eq!(back.summary.as_ref(), Some(&summarize(&p)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
