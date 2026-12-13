//! Plain-text summary of a native result, in SI (the CLI prints it when Python is not used).

use serde_json::Value;
use std::fmt::Write;

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

pub fn summary_text(r: &Value) -> String {
    let mut s = String::new();
    let d = &r["design"];
    let _ = writeln!(
        s,
        "{} (native optimizer, {})",
        r["project"].as_str().unwrap_or(""),
        r["optimizer"].as_str().unwrap_or("")
    );
    let _ = writeln!(
        s,
        "status: {}   iterations: {}",
        r["status"].as_str().unwrap_or("?"),
        r["solver"]["iterations"]
    );
    let _ = writeln!(
        s,
        "design: W/S {:.2} N/m2, loading {:.4}, W0 {:.1} kg (empty {:.1}, fuel {:.1}), wing area {:.2} m2",
        num(&d["ws"]),
        num(&d["loading"]),
        num(&d["w0"]),
        num(&d["empty"]),
        num(&d["fuel"]),
        num(&d["wing_area"])
    );
    let _ = writeln!(s, "constraints:");
    for c in r["constraints"].as_array().into_iter().flatten() {
        let _ = writeln!(
            s,
            "  {:<40} {}  margin {:>8.3} %  multiplier {:.4e}",
            c["name"].as_str().unwrap_or(""),
            if c["active"] == true {
                "ACTIVE  "
            } else {
                "inactive"
            },
            num(&c["margin_percent"]),
            num(&c["multiplier"])
        );
    }
    let k = &r["kkt"];
    let _ = writeln!(
        s,
        "KKT: stationarity {:.2e}, max violation {:.2e}, {}",
        num(&k["stationarity"]),
        num(&k["max_violation"]),
        if k["satisfied"] == true {
            "satisfied"
        } else {
            "NOT satisfied"
        }
    );
    if let Some(m) = r.get("multistart") {
        let _ = writeln!(
            s,
            "multistart: {} starts, {} feasible, {} distinct optimum(a)",
            m["starts"], m["feasible"], m["distinct_optima"]
        );
    }
    for k in r["skipped"].as_array().into_iter().flatten() {
        let _ = writeln!(
            s,
            "note: [mdo] {} is not run by the native optimizer (use the Python engine)",
            k.as_str().unwrap_or("")
        );
    }
    s
}
