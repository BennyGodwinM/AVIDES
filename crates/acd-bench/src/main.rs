//! `scaling`: wall-clock thread-scaling report for the solve, surface and sweep paths, with a budget.
//! Usage: `cargo run --release -p acd-bench --bin scaling [-- --budget-ms <live solve ms>]`.
//! Exits non-zero if the single-thread live-slider solve exceeds the budget (default 16 ms, one frame at 60 Hz).

use acd_core::{solve, solve_methods, Method, Project};
use std::time::Instant;

const FIGHTER: &str = include_str!("../../../examples/fighter.toml");

fn time_ms<F: FnMut()>(mut f: F, reps: usize) -> f64 {
    f(); // warm up
    let mut best = f64::INFINITY;
    for _ in 0..reps {
        let t = Instant::now();
        f();
        best = best.min(t.elapsed().as_secs_f64() * 1e3);
    }
    best
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let budget = args
        .iter()
        .position(|a| a == "--budget-ms")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(16.0);
    let max = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let mut threads = vec![1usize];
    let mut t = 2;
    while t < max {
        threads.push(t);
        t *= 2;
    }
    if max > 1 {
        threads.push(max);
    }
    let base = Project::from_toml(FIGHTER).unwrap();
    let mut live = base.clone();
    live.sweep.n_ws = 120;
    live.sweep.n_loading = 40;
    let mut dense = base.clone();
    dense.sweep.n_ws = 800;
    dense.sweep.n_loading = 300;

    println!("logical cores: {max}");
    println!(
        "{:<26}{}",
        "case (best of 10, ms)",
        threads
            .iter()
            .map(|t| format!("{:>10}", format!("{t} thr")))
            .collect::<String>()
            + "   speedup@max"
    );
    let mut live1 = 0.0;
    type Case<'a> = (&'a str, Box<dyn Fn() + Sync + 'a>);
    let cases: Vec<Case> = vec![
        (
            "solve live 120x40",
            Box::new(|| drop(acd_core::solve_live(&live))),
        ),
        ("solve 400x100", Box::new(|| drop(solve(&base)))),
        ("solve dense 800x300", Box::new(|| drop(solve(&dense)))),
        (
            "3 methods 400x100",
            Box::new(|| drop(solve_methods(&base, &Method::ALL))),
        ),
        (
            "3 methods dense",
            Box::new(|| drop(solve_methods(&dense, &Method::ALL))),
        ),
    ];
    for (i, (name, f)) in cases.iter().enumerate() {
        let mut row = Vec::new();
        for &n in &threads {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(n)
                .build()
                .unwrap();
            row.push(time_ms(|| pool.install(f), 10));
        }
        if i == 0 {
            live1 = row[0];
        }
        println!(
            "{:<26}{}   {:.2}x",
            name,
            row.iter().map(|v| format!("{v:>10.2}")).collect::<String>(),
            row[0] / row[row.len() - 1]
        );
    }
    println!("\nbudget: single-thread live solve {live1:.2} ms vs {budget} ms");
    if live1 > budget {
        eprintln!("FAIL: live solve over budget");
        std::process::exit(1);
    }
}
