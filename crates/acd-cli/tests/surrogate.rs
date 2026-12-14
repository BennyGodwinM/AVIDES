//! `acd surrogate fit|predict` end to end on a 1-D sine run table.
use std::process::{Command, Output};

fn acd(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_acd"))
        .args(args)
        .output()
        .expect("run acd")
}

#[test]
fn fit_cv_and_predict_sine() {
    let d = std::env::temp_dir().join(format!("acd-surrogate-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let mut t = String::from("x,y\n");
    for i in 0..12 {
        let x = 6.0 * i as f64 / 11.0;
        t += &format!("{x},{}\n", x.sin());
    }
    let (tr, q) = (d.join("train.csv"), d.join("q.csv"));
    std::fs::write(&tr, t).unwrap();
    std::fs::write(&q, "x\n1.5\n9.0\n").unwrap();
    let trs = tr.to_str().unwrap();

    for model in ["rbf", "kriging"] {
        let o = acd(&[
            "surrogate",
            "fit",
            trs,
            "--inputs",
            "x",
            "--output",
            "y",
            "--model",
            model,
            "--cv",
        ]);
        let out = String::from_utf8_lossy(&o.stdout).into_owned();
        assert!(o.status.success(), "{out}");
        assert!(out.contains("leave-one-out cross-validation"), "{out}");
        assert!(out.contains("trustworthy"), "{out}");

        let o = acd(&[
            "surrogate",
            "predict",
            trs,
            "--inputs",
            "x",
            "--output",
            "y",
            "--model",
            model,
            "--at",
            q.to_str().unwrap(),
        ]);
        let out = String::from_utf8_lossy(&o.stdout).into_owned();
        let err = String::from_utf8_lossy(&o.stderr).into_owned();
        assert!(o.status.success(), "{err}");
        let row: Vec<&str> = out.lines().nth(1).unwrap().split(',').collect();
        let v: f64 = row[1].parse().unwrap();
        assert!((v - 1.5f64.sin()).abs() < 0.02, "{out}");
        assert!(out.lines().nth(2).unwrap().ends_with(",no"), "{out}");
        assert!(err.contains("outside the training range"), "{err}");
    }

    let o = acd(&["surrogate", "fit", trs, "--inputs", "nope", "--output", "y"]);
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("no column 'nope'"));
}
