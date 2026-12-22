//! Report generation for acd designs: PDF (one-page summary and multi-page buildup),
//! Excel workbook, HTML, JSON and CSV.  Pure Rust, no system libraries; output is
//! deterministic for identical input.
//!
//! ```no_run
//! # use acd_report::*;
//! # fn demo(p: &acd_core::Project, s: &acd_core::Solution) -> Result<(), ReportError> {
//! let input = ReportInput::new(p, s, p.units);
//! let paths = write_all(&input, &[Format::Pdf, Format::Xlsx], std::path::Path::new("out"))?;
//! # Ok(()) }
//! ```

pub mod full;
mod pdf;
mod pdfw;
mod review;
pub mod stamp;
mod view;
mod xlsx;

pub use review::{review_markdown, write_review, ReviewKind, ReviewOptions};
pub use view::ReportInput;

use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum ReportError {
    #[error("excel export failed: {0}")]
    Xlsx(#[from] rust_xlsxwriter::XlsxError),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unknown format '{0}' (expected pdf, xlsx, html, json or csv)")]
    UnknownFormat(String),
}

/// Output formats understood by [`write_all`] and the CLI `--format` flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// `design_summary.pdf` (one page) and `design_buildup.pdf` (full).
    Pdf,
    Xlsx,
    Html,
    Json,
    /// `curve.csv` and `surface.csv`.
    Csv,
    /// Full engineering design report: `design_report.html`, `.pdf`, `.tex` and `design_report_data.xlsx`.
    Full,
}

impl Format {
    pub const ALL: [Format; 6] = [
        Format::Pdf,
        Format::Xlsx,
        Format::Html,
        Format::Json,
        Format::Csv,
        Format::Full,
    ];

    pub fn parse(s: &str) -> Result<Format, ReportError> {
        match s.trim().to_ascii_lowercase().as_str() {
            "pdf" => Ok(Format::Pdf),
            "xlsx" | "excel" => Ok(Format::Xlsx),
            "html" => Ok(Format::Html),
            "json" => Ok(Format::Json),
            "csv" => Ok(Format::Csv),
            "full" => Ok(Format::Full),
            other => Err(ReportError::UnknownFormat(other.to_string())),
        }
    }

    /// Parse a comma-separated list such as `"pdf,xlsx,html"`; `all` selects every format.
    pub fn parse_list(s: &str) -> Result<Vec<Format>, ReportError> {
        let mut out = Vec::new();
        for part in s.split(',').filter(|p| !p.trim().is_empty()) {
            if part.trim().eq_ignore_ascii_case("all") {
                return Ok(Format::ALL.to_vec());
            }
            let f = Format::parse(part)?;
            if !out.contains(&f) {
                out.push(f);
            }
        }
        Ok(out)
    }
}

/// One-page PDF design summary.
pub fn summary_pdf(r: &ReportInput) -> Vec<u8> {
    pdf::summary(r)
}

/// Full multi-page PDF buildup report.
pub fn buildup_pdf(r: &ReportInput) -> Vec<u8> {
    pdf::buildup(r)
}

/// Excel workbook (.xlsx) as bytes.
pub fn xlsx(r: &ReportInput) -> Result<Vec<u8>, ReportError> {
    xlsx::workbook(r)
}

/// Self-contained HTML report (wraps `acd_core::report::html`).
pub fn html(r: &ReportInput) -> String {
    stamp::Stamp::of(r).html(&acd_core::report::html_with(
        r.project,
        r.solution,
        r.units,
        r.design_space,
    ))
}

pub fn json(r: &ReportInput) -> Result<String, ReportError> {
    Ok(serde_json::to_string_pretty(r.solution)?)
}

pub fn curve_csv(r: &ReportInput) -> String {
    acd_core::report::curve_csv(r.solution)
}

pub fn surface_csv(r: &ReportInput) -> String {
    acd_core::report::surface_csv(r.solution)
}

/// Static stability rows and checks as CSV, or `None` when the project has no `[stability]`.
pub fn stability_csv(r: &ReportInput) -> Option<String> {
    let st = r.solution.stability.as_ref()?;
    let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    let mut s = String::from("item,value,range,result,note\n");
    for (k, v) in st.rows() {
        s += &format!("{},{},,,\n", q(&k), q(&v));
    }
    for c in &st.checks {
        s += &format!(
            "{},{:.4},{},{},{}\n",
            q(&c.name),
            c.value,
            q(&c.range_text()),
            c.status_text(),
            q(&c.note)
        );
    }
    Some(s)
}

/// Loading sequence, limits, checks and the envelope polygon as CSV, or `None` without `[balance]`.
pub fn balance_csv(r: &ReportInput) -> Option<String> {
    let b = r.solution.balance.as_ref()?;
    let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    let mut s = String::from("section,item,mass_kg,station_m,cg_percent_mac,note\n");
    for st in &b.sequence {
        s += &format!(
            "loading,{},{:.2},{:.4},{:.2},\n",
            q(&st.name),
            st.mass,
            st.station,
            100.0 * st.cg_mac
        );
    }
    for (name, st) in [("most forward", &b.forward_most), ("most aft", &b.aft_most)] {
        s += &format!(
            "extreme,{},{:.2},{:.4},{:.2},{}\n",
            q(name),
            st.mass,
            st.station,
            100.0 * st.cg_mac,
            q(&st.name)
        );
    }
    for (name, l) in [
        ("forward limit", &b.forward_limit),
        ("aft limit", &b.aft_limit),
    ] {
        if let Some(l) = l {
            s += &format!(
                "limit,{},,,{:.2},{}\n",
                q(name),
                100.0 * l.cg_mac,
                q(&l.source)
            );
        }
    }
    for (i, p) in b.envelope.iter().enumerate() {
        s += &format!("envelope,{},{:.2},,{:.2},\n", i + 1, p.1, 100.0 * p.0);
    }
    for c in &b.checks {
        s += &format!(
            "check,{},,,{:.2},{}\n",
            q(&c.name),
            100.0 * c.value,
            q(&format!("{}: {}", c.status_text(), c.note))
        );
    }
    Some(s)
}

/// Solar energy balance, seasonal closure and checks as CSV, or `None` without `[solar]`.
pub fn solar_csv(r: &ReportInput) -> Option<String> {
    let b = r.solution.solar.as_ref()?;
    let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    let mut s = String::from("section,item,value,unit,note\n");
    let mut row = |item: &str, v: f64, unit: &str, note: &str| {
        s += &format!("balance,{},{:.4},{},{}\n", q(item), v, unit, q(note));
    };
    row("latitude", b.latitude_deg, "deg", "");
    row("day of year", b.day_of_year as f64, "day", "");
    row(
        "declination",
        b.declination_deg,
        "deg",
        "Duffie and Beckman Eq. 1.6.1a",
    );
    row("day length", b.day_length_h, "h", "");
    row("night length", b.night_length_h, "h", "");
    row("noon irradiance on wing", b.noon_irradiance, "W/m2", "");
    row("daily insolation", b.daily_insolation_kwh_m2, "kWh/m2", "");
    row("mass", b.mass_kg, "kg", "");
    row("wing area", b.wing_area, "m2", "");
    row("array area", b.array_area, "m2", "");
    row("array rated power", b.array_rated_w, "W", "at 1000 W/m2");
    row("cruise CL", b.cl_cruise, "", "");
    row("cruise L/D", b.l_over_d, "", "");
    row("thrust power", b.aero_power_w, "W", "");
    row("electrical load", b.load_w, "W", "");
    row("solar energy", b.solar_wh, "Wh", "per 24 h");
    row("load energy", b.load_24h_wh, "Wh", "per 24 h");
    row("battery discharge", b.discharge_wh, "Wh", "per 24 h");
    row("surplus for charging", b.surplus_wh, "Wh", "per 24 h");
    row(
        "energy margin",
        b.margin.min(1.0e9),
        "",
        if b.closes { "closes" } else { "does not close" },
    );
    row("battery mass needed", b.battery_mass_needed, "kg", "");
    row("battery mass fitted", b.battery_mass_used, "kg", "");
    row("array mass", b.array_mass, "kg", "");
    row("sized fuel mass budget", b.mass_budget, "kg", "");
    row("night endurance", b.night_endurance_h, "h", "");
    if let Some(a) = b.required_array_area {
        row("array area to close", a, "m2", "");
    }
    if let Some(c) = b.required_coverage {
        row("cell coverage to close", c, "", "fraction of wing area");
    }
    for d in &b.seasonal {
        s += &format!(
            "season,{},{:.4},,{}\n",
            d.day_of_year,
            d.margin.min(1.0e9),
            q(&format!(
                "day {:.2} h, solar {:.0} Wh, coverage to close {}, {}",
                d.day_length_h,
                d.solar_wh,
                d.required_coverage
                    .map_or("none".into(), |c| format!("{c:.3}")),
                if d.closes { "closes" } else { "does not close" }
            ))
        );
    }
    for c in &b.checks {
        s += &format!(
            "check,{},{:.4},,{}\n",
            q(&c.name),
            c.value,
            q(&format!("{}: {}", c.status_text(), c.note))
        );
    }
    Some(s)
}

/// IR signature temperatures, band intensities, detection ranges and checks as CSV, or `None`
/// without `[ir_signature]`.
pub fn ir_signature_csv(r: &ReportInput) -> Option<String> {
    let g = r.solution.ir_signature.as_ref()?;
    let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\"\""));
    let mut s = String::from("section,item,value,unit,note\n");
    let mut row = |sec: &str, item: &str, v: f64, unit: &str, note: &str| {
        s += &format!("{sec},{},{v:.6},{unit},{}\n", q(item), q(note));
    };
    row("flight", "altitude", g.altitude_m, "m", &g.flight_source);
    row("flight", "mach", g.mach, "", "");
    row("temperature", "ambient", g.ambient_k, "K", "");
    row(
        "temperature",
        "stagnation",
        g.stagnation_k,
        "K",
        "Mattingly Eq. 1.1",
    );
    row(
        "temperature",
        "skin adiabatic wall",
        g.skin_recovery_k,
        "K",
        "recovery factor",
    );
    row("temperature", "tailpipe", g.tailpipe_k, "K", "");
    row("temperature", "plume mean", g.plume_k, "K", "");
    row("geometry", "nozzle diameter", g.nozzle_diameter_m, "m", "");
    row(
        "geometry",
        "plume projected area",
        g.plume_area_m2,
        "m2",
        "all engines",
    );
    row(
        "geometry",
        "tailpipe projected area",
        g.tailpipe_area_m2,
        "m2",
        "all engines",
    );
    for b in &g.bands {
        let band = format!(
            "{} {:.1}-{:.1} um",
            b.name, b.lambda_min_um, b.lambda_max_um
        );
        row(
            "intensity",
            &format!("{band} plume"),
            b.plume_w_sr,
            "W/sr",
            "",
        );
        row(
            "intensity",
            &format!("{band} tailpipe"),
            b.tailpipe_w_sr,
            "W/sr",
            "",
        );
        row(
            "intensity",
            &format!("{band} skin"),
            b.skin_w_sr,
            "W/sr",
            "",
        );
        row(
            "intensity",
            &format!("{band} total"),
            b.total_w_sr,
            "W/sr",
            "",
        );
        row(
            "detection",
            &format!("{band} range"),
            b.detection_range_km,
            "km",
            &format!(
                "NEI {:.3e} W/m2, SNR {}, extinction {}/km",
                b.nei_w_m2, b.snr, b.extinction_per_km
            ),
        );
        row(
            "detection",
            &format!("{band} range, no atmosphere"),
            b.detection_range_vacuum_km,
            "km",
            "",
        );
    }
    for c in &g.checks {
        row(
            "check",
            &c.name,
            c.value,
            "",
            &format!("{}: {}", c.status_text(), c.note),
        );
    }
    Some(s)
}

/// Supersonic area-rule table, Sears-Haack comparison, Mach drag table and checks as CSV, or
/// `None` without `[supersonic]`.
pub fn supersonic_csv(r: &ReportInput) -> Option<String> {
    let g = r.solution.supersonic.as_ref()?;
    let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    let mut s = String::from("section,item,value,unit,note\n");
    let mut row = |sec: &str, item: &str, v: f64, unit: &str, note: &str| {
        s += &format!("{sec},{},{v:.6},{unit},{}\n", q(item), q(note));
    };
    row("geometry", "reference area", g.ref_area, "m2", "");
    row("geometry", "length", g.length, "m", "");
    row(
        "geometry",
        "effective length",
        g.effective_length,
        "m",
        &g.length_rule,
    );
    row("geometry", "maximum cross-section", g.a_max, "m2", "");
    row(
        "geometry",
        "maximum cross-section less inlets",
        g.a_max_net,
        "m2",
        "",
    );
    row("geometry", "volume", g.volume, "m3", "");
    row(
        "sears_haack",
        "same-volume maximum area",
        g.ideal_a_max,
        "m2",
        "volume 3 pi A_max l / 16",
    );
    row(
        "sears_haack",
        "(D/q) Sears-Haack",
        g.dq_sears_haack,
        "m2",
        "Raymer Eq. 12.44",
    );
    row(
        "sears_haack",
        "(D/q) wave at Mach 1.2",
        g.dq_wave_mach12,
        "m2",
        "Raymer Eq. 12.45",
    );
    for st in &g.stations {
        row(
            "area",
            &format!("station {:.3} m", st.station),
            st.area,
            "m2",
            &format!(
                "Sears-Haack {:.4} m2, deviation {:.2} % of its maximum",
                st.ideal_area,
                100.0 * st.deviation
            ),
        );
    }
    if let Some(o) = &g.optimization {
        row(
            "optimization",
            "(D/q) baseline fit",
            o.dq_baseline,
            "m2",
            "von Karman slender-body, Mach 1",
        );
        row(
            "optimization",
            "(D/q) optimized",
            o.dq_optimized,
            "m2",
            "wing fixed, volume kept",
        );
        row(
            "optimization",
            "(D/q) same-volume Sears-Haack",
            o.dq_ideal,
            "m2",
            "lower bound",
        );
        row(
            "optimization",
            "drag reduction",
            o.reduction,
            "",
            "fraction",
        );
        row(
            "optimization",
            "E_WD equivalent baseline",
            o.ewd_baseline,
            "",
            "against Eq. 12.44",
        );
        row(
            "optimization",
            "E_WD equivalent optimized",
            o.ewd_optimized,
            "",
            "against Eq. 12.44",
        );
        row(
            "optimization",
            "fit residual",
            o.fit_residual,
            "",
            "RMS, fraction of A_max",
        );
        for st in &o.rows {
            row(
                "optimized_area",
                &format!("station {:.3} m", st.station),
                st.body_optimized,
                "m2",
                &format!(
                    "body now {:.4}, wing {:.4}, total optimized {:.4} m2",
                    st.body, st.wing, st.total_optimized
                ),
            );
        }
    }
    for m in &g.mach_table {
        let n = format!("Mach {:.3}", m.mach);
        row("cd_wave", &n, m.cd_wave, "", &m.regime);
        row("cd0", &n, m.cd0, "", "Raymer Eq. 12.41 buildup");
        row(
            "cd_wave_ideal",
            &n,
            m.cd_wave_ideal,
            "",
            "same-volume Sears-Haack body, E_WD 1",
        );
    }
    for c in &g.checks {
        row(
            "check",
            &c.name,
            c.value,
            "",
            &format!("{}: {}", c.status_text(), c.note),
        );
    }
    Some(s)
}

/// Ranked concepts with their options, ratings against the datum and Pugh scores as CSV, or
/// `None` without `[concepts]`.
pub fn concepts_csv(r: &ReportInput) -> Option<String> {
    let c = r.solution.concepts.as_ref()?;
    let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    let mut s = String::from("rank,id,datum");
    for f in &c.functions {
        s += &format!(",{}", q(f));
    }
    for k in &c.criteria {
        s += &format!(",{}", q(&format!("rating {}", k.name)));
    }
    s += ",plus,minus,same,total,weighted_total,weighted_rating\n";
    for x in &c.concepts {
        s += &format!("{},{},{}", x.rank, x.id, x.is_datum);
        for o in &x.options {
            s += &format!(",{}", q(o));
        }
        for v in &x.ratings {
            s += &format!(",{v:.4}");
        }
        s += &format!(
            ",{},{},{},{},{:.6},{:.6}\n",
            x.plus, x.minus, x.same, x.total, x.weighted_total, x.weighted_rating
        );
    }
    Some(s)
}

/// Material table and per-material structural mass, takeoff-mass and cost trade as CSV, or
/// `None` without `[materials]`.
pub fn materials_csv(r: &ReportInput) -> Option<String> {
    let m = r.solution.materials.as_ref()?;
    let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    let mut s = String::from(
        "material,label,density_kg_m3,ftu_mpa,fty_mpa,modulus_mpa,rel_cost,wing_box_kg,fuselage_kg,structure_kg,structure_fraction,delta_structure_kg,delta_structure_pct,delta_w0_kg,delta_w0_pct,cost_index,delta_cost,source\n",
    );
    for x in &m.rows {
        s += &format!(
            "{},{},{:.1},{:.1},{:.1},{:.0},{:.3},{:.3},{:.3},{:.3},{:.5},{:.3},{:.3},{:.3},{:.3},{:.4},{},{}\n",
            x.key,
            q(&x.label),
            x.density_kg_m3,
            x.ftu_mpa,
            x.fty_mpa,
            x.modulus_mpa,
            x.rel_cost,
            x.wing_box_kg,
            x.fuselage_kg,
            x.structure_kg,
            x.structure_fraction,
            x.delta_structure_kg,
            x.delta_structure_pct,
            x.delta_w0_kg,
            x.delta_w0_pct,
            x.cost_index,
            x.delta_cost.map_or(String::new(), |v| format!("{v:.2}")),
            q(&x.source)
        );
    }
    Some(s)
}

/// The decision log (newest first) as CSV, or `None` without `[[decision]]` entries.
pub fn decisions_csv(r: &ReportInput) -> Option<String> {
    let d = r.solution.decisions.as_ref()?;
    let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    let mut s = String::from("date,status,title,choice,alternatives,rationale,affects\n");
    for x in &d.entries {
        let e = &x.entry;
        s += &format!(
            "{},{},{},{},{},{},{}\n",
            e.date,
            e.status.label(),
            q(&e.title),
            q(&e.choice),
            q(&e.alternatives.join("; ")),
            q(&e.rationale),
            q(&e.affects.join("; "))
        );
    }
    Some(s)
}

/// Gear load split, angles, tire sizes and checks as CSV, or `None` without `[landing_gear]`.
pub fn landing_gear_csv(r: &ReportInput) -> Option<String> {
    let g = r.solution.landing_gear.as_ref()?;
    let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    let mut s = String::from("section,item,value,unit,note\n");
    let mut row = |sec: &str, item: &str, v: f64, unit: &str, note: &str| {
        s += &format!("{sec},{},{v:.4},{unit},{}\n", q(item), q(note));
    };
    row("geometry", "wheel base", g.wheel_base, "m", "");
    row("geometry", "track", g.track, "m", "");
    row("geometry", "takeoff mass", g.weight_kg, "kg", "");
    for l in &g.loads {
        row(
            "load_split",
            &format!("front gear, {}", l.name),
            100.0 * l.front_fraction,
            "percent_weight",
            &format!("CG station {:.3} m", l.cg_station),
        );
        row(
            "load_split",
            &format!("main gear, {}", l.name),
            100.0 * l.main_fraction,
            "percent_weight",
            "",
        );
    }
    row(
        "wheel_load",
        "main wheel static",
        g.main_wheel_load_kg,
        "kg",
        "Raymer Eq. 11.1",
    );
    row(
        "wheel_load",
        "main wheel design",
        g.main_wheel_design_kg,
        "kg",
        "with FAR 25 and growth margins",
    );
    if let Some(v) = g.nose_wheel_load_kg {
        row(
            "wheel_load",
            "nose wheel static plus braking",
            v,
            "kg",
            "Raymer Eqs. 11.2 and 11.4",
        );
    }
    if let Some(v) = g.nose_wheel_design_kg {
        row("wheel_load", "nose wheel design", v, "kg", "with margins");
    }
    for (n, t) in [
        ("main", Some(&g.main_tire)),
        ("front minimum", Some(&g.front_tire_min)),
        ("front maximum", Some(&g.front_tire_max)),
    ] {
        if let Some(t) = t {
            row(
                "tire",
                &format!("{n} diameter"),
                1000.0 * t.diameter_m,
                "mm",
                "Raymer Table 11.1",
            );
            row(
                "tire",
                &format!("{n} width"),
                1000.0 * t.width_m,
                "mm",
                "Raymer Table 11.1",
            );
        }
    }
    for (n, a) in [
        ("tip-back or CG angle", g.tipback_deg),
        ("tail strike", g.tail_strike_deg),
        (
            "tail strike, strut compressed",
            g.tail_strike_compressed_deg,
        ),
        ("lateral overturn", Some(g.overturn_deg)),
        ("wingtip clearance roll", g.wingtip_clearance_deg),
    ] {
        if let Some(a) = a {
            row("angle", n, a, "deg", "");
        }
    }
    for c in &g.checks {
        row(
            "check",
            &c.name,
            c.value,
            "",
            &format!("{}: {}", c.status_text(), c.note),
        );
    }
    Some(s)
}

/// Catapult, arrested landing, deck-run, austere-field and flotation numbers and checks as CSV,
/// or `None` without `[carrier]`.
pub fn carrier_csv(r: &ReportInput) -> Option<String> {
    let g = r.solution.carrier.as_ref()?;
    let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    let mut s = String::from("section,item,value,unit,note\n");
    let mut row = |sec: &str, item: &str, v: f64, unit: &str, note: &str| {
        s += &format!("{sec},{},{v:.4},{unit},{}\n", q(item), q(note));
    };
    let kt = 1.0 / 0.514_444;
    row("general", "takeoff mass", g.weight_kg, "kg", "");
    row("general", "wing loading", g.wing_loading_pa, "Pa", "");
    row(
        "general",
        "wind over deck",
        g.wind_over_deck_ms * kt,
        "kt",
        "ship speed plus headwind",
    );
    row(
        "takeoff",
        "stall speed",
        g.takeoff_stall_ms * kt,
        "kt",
        "CLmax takeoff",
    );
    row(
        "takeoff",
        "required launch airspeed",
        g.required_launch_ms * kt,
        "kt",
        "stall speed times the margin",
    );
    row(
        "takeoff",
        "liftoff speed",
        g.liftoff_ms * kt,
        "kt",
        "1.1 times stall, Raymer Sec. 17.8",
    );
    row(
        "catapult",
        "end speed needed",
        g.required_end_speed_ms * kt,
        "kt",
        "at this wind over deck",
    );
    if let Some(v) = g.launch_airspeed_ms {
        row(
            "catapult",
            "launch airspeed",
            v * kt,
            "kt",
            "Raymer Sec. 5.3 (Catapult Takeoff)",
        );
    }
    if let Some(v) = g.launch_margin {
        row("catapult", "launch airspeed over stall", v, "", "");
    }
    if let Some(v) = g.min_wind_over_deck_ms {
        row(
            "catapult",
            "minimum wind over deck",
            v * kt,
            "kt",
            "negative: not needed",
        );
    }
    if let Some(v) = g.max_wing_loading_pa {
        row(
            "catapult",
            "maximum wing loading",
            v,
            "Pa",
            "Raymer Eq. 5.10",
        );
    }
    row("landing", "landing mass", g.landing_mass_kg, "kg", "");
    row(
        "landing",
        "stall speed",
        g.landing_stall_ms * kt,
        "kt",
        "CLmax landing",
    );
    row(
        "landing",
        "approach speed",
        g.approach_ms * kt,
        "kt",
        "Raymer Sec. 5.3 (Arrested Landing, p. 134)",
    );
    row(
        "landing",
        "engaging speed",
        g.engaging_ms * kt,
        "kt",
        "approach minus wind over deck",
    );
    row("landing", "approach sink rate", g.sink_rate_ms, "m/s", "");
    row(
        "landing",
        "vertical energy",
        g.vertical_energy_kj,
        "kJ",
        "Raymer Eq. 11.8",
    );
    row(
        "landing",
        "stroke by rule of thumb",
        g.required_stroke_m,
        "m",
        "Raymer Sec. 11.4 (Shock Absorbers)",
    );
    for (n, v) in [
        ("deck run", g.deck_run_m),
        ("ground roll, unprepared surface", g.field_roll_m),
        ("ground roll, hard runway", g.hard_roll_m),
    ] {
        if let Some(v) = v {
            row(
                "ground_roll",
                n,
                v,
                "m",
                "Raymer Eqs. 17.100 to 17.104, with rotation",
            );
        }
    }
    for (n, v) in [
        ("tire contact pressure", g.contact_pressure_psi),
        ("allowable pressure at CBR", g.allowable_pressure_psi),
        ("CBR required", g.required_cbr),
    ] {
        if let Some(v) = v {
            row(
                "flotation",
                n,
                v,
                if n.starts_with("CBR") {
                    "percent"
                } else {
                    "psi"
                },
                "PLACEHOLDER factor",
            );
        }
    }
    for c in &g.checks {
        row(
            "check",
            &c.name,
            c.value,
            "",
            &format!("{}: {}", c.status_text(), c.note),
        );
    }
    Some(s)
}

/// Electric and hybrid powertrain cases, segment power and checks as CSV, or `None` without
/// `[powertrain]`.
pub fn powertrain_csv(r: &ReportInput) -> Option<String> {
    let b = r.solution.powertrain.as_ref()?;
    let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    let mut s = String::from("section,item,value,unit,note\n");
    let mut row = |sec: &str, item: &str, v: f64, unit: &str, note: &str| {
        s += &format!("{sec},{},{:.4},{},{}\n", q(item), v, unit, q(note));
    };
    row("baseline", "takeoff mass", b.baseline_w0_kg, "kg", "");
    row("baseline", "fuel mass", b.baseline_fuel_kg, "kg", "");
    row("baseline", "engine mass", b.baseline_engine_kg, "kg", "");
    row(
        "baseline",
        "installed power",
        b.baseline_installed_kw,
        "kW",
        "",
    );
    for c in &b.cases {
        let n = if c.converged { "" } else { "not converged" };
        row(&c.name, "takeoff mass", c.w0_kg, "kg", n);
        row(&c.name, "takeoff mass change", c.delta_w0_kg, "kg", "");
        row(&c.name, "takeoff mass change", c.delta_w0_pct, "%", "");
        row(
            &c.name,
            "battery mass",
            c.battery_kg,
            "kg",
            "larger of energy and power sizing",
        );
        row(
            &c.name,
            "battery mass, energy sized",
            c.battery_energy_kg,
            "kg",
            "Raymer Eq. 20.1",
        );
        row(
            &c.name,
            "battery mass, power sized",
            c.battery_power_kg,
            "kg",
            "",
        );
        row(
            &c.name,
            "battery energy carried",
            c.battery_kwh,
            "kWh",
            "with reserve",
        );
        row(
            &c.name,
            "battery mass fraction",
            c.battery_fraction,
            "",
            "Raymer EMF",
        );
        row(&c.name, "motor mass", c.motor_kg, "kg", "");
        row(&c.name, "inverter mass", c.inverter_kg, "kg", "");
        row(&c.name, "cooling mass", c.cooling_kg, "kg", "");
        row(&c.name, "engine mass", c.engine_kg, "kg", "");
        row(&c.name, "generator mass", c.generator_kg, "kg", "");
        row(&c.name, "fuel mass", c.fuel_kg, "kg", "with reserve");
        row(&c.name, "peak shaft power", c.peak_shaft_kw, "kW", "");
        row(&c.name, "motor rating", c.motor_kw, "kW", "");
        row(&c.name, "engine rating", c.engine_kw, "kW", "");
    }
    for g in &b.segments {
        let kw = |v: Option<f64>| v.map_or(String::new(), |v| format!("{v:.3}"));
        let note = format!(
            "time {} s, L/D {}, shaft {} kW, battery {} kW",
            g.duration_s.map_or(String::new(), |t| format!("{t:.0}")),
            kw(g.l_over_d),
            kw(g.shaft_kw),
            kw(g.battery_kw)
        );
        row("segment", &g.name, g.battery_wh, "Wh", &note);
    }
    if let Some(d) = &b.drop_in {
        row(
            "swap",
            "battery mass",
            d.battery_kg,
            "kg",
            "baseline takeoff mass",
        );
        row("swap", "range", d.range_km, "km", "Raymer Eq. 20.4");
        row("swap", "cruise endurance", d.cruise_endurance_h, "h", "");
        row(
            "swap",
            "maximum endurance",
            d.max_endurance_h,
            "h",
            "minimum power, sea level",
        );
        row("swap", "mission cruise range", d.mission_range_km, "km", "");
    }
    for c in &b.checks {
        let note = format!("{}: {}", c.status_text(), c.note);
        row("check", &c.name, c.value, "", &note);
    }
    Some(s)
}

/// Component weight buildup as CSV, or `None` when the project has no `[component_weights]`.
pub fn component_weights_csv(r: &ReportInput) -> Option<String> {
    let b = r.solution.component_weights.as_ref()?;
    let total = b.total_lb();
    let mut s = String::from("group,component,lb,percent_of_total,source\n");
    let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    for g in b.grouped() {
        for c in g.rows {
            s += &format!(
                "{},{},{:.3},{:.2},{}\n",
                g.label,
                q(&c.name),
                c.lb,
                if total > 0.0 {
                    100.0 * c.lb / total
                } else {
                    0.0
                },
                q(&c.source)
            );
        }
    }
    s += &format!("Total,,{total:.3},100.00,\n");
    Some(s)
}

/// Write the requested formats into `dir` (created if needed); returns the files written.
pub fn write_all(
    r: &ReportInput,
    formats: &[Format],
    dir: &Path,
) -> Result<Vec<PathBuf>, ReportError> {
    std::fs::create_dir_all(dir)?;
    let mut written = Vec::new();
    let mark = stamp::Stamp::of(r);
    let mut put = |name: &str, bytes: &[u8]| -> Result<(), ReportError> {
        let p = dir.join(name);
        match std::str::from_utf8(bytes) {
            Ok(text) if name.ends_with(".csv") => std::fs::write(&p, mark.csv(text))?,
            _ => std::fs::write(&p, bytes)?,
        }
        written.push(p);
        Ok(())
    };
    for f in formats {
        match f {
            Format::Pdf => {
                put("design_summary.pdf", &summary_pdf(r))?;
                put("design_buildup.pdf", &buildup_pdf(r))?;
            }
            Format::Xlsx => put("report.xlsx", &xlsx(r)?)?,
            Format::Html => put("report.html", html(r).as_bytes())?,
            Format::Json => put("solution.json", json(r)?.as_bytes())?,
            Format::Full => {
                let (h, t, p, x) = full::all(r)?;
                put("design_report.html", h.as_bytes())?;
                put("design_report.tex", t.as_bytes())?;
                put("design_report.pdf", &p)?;
                put("design_report_data.xlsx", &x)?;
            }
            Format::Csv => {
                put("curve.csv", curve_csv(r).as_bytes())?;
                put("surface.csv", surface_csv(r).as_bytes())?;
                if !r.solution.design_checks.is_empty() {
                    put(
                        "design_checks.csv",
                        r.solution.design_checks.csv().as_bytes(),
                    )?;
                }
                if let Some(c) = component_weights_csv(r) {
                    put("component_weights.csv", c.as_bytes())?;
                }
                if let Some(c) = stability_csv(r) {
                    put("stability.csv", c.as_bytes())?;
                }
                if let Some(perf) = &r.solution.performance {
                    if let Some(pr) = &perf.payload_range {
                        put("payload_range.csv", pr.csv().as_bytes())?;
                    }
                    if let Some(m) = &perf.ps_map {
                        put("ps_map.csv", m.csv().as_bytes())?;
                    }
                }
                if let Some(m) = &r.solution.multimission {
                    put("multimission.csv", m.csv().as_bytes())?;
                }
                if let Some(f) = &r.solution.family {
                    put("family.csv", f.csv().as_bytes())?;
                }
                if let Some(c) = balance_csv(r) {
                    put("balance.csv", c.as_bytes())?;
                }
                if let Some(c) = concepts_csv(r) {
                    put("concepts.csv", c.as_bytes())?;
                }
                if let Some(c) = decisions_csv(r) {
                    put("decisions.csv", c.as_bytes())?;
                }
                if let Some(q) = &r.solution.qfd {
                    put("qfd.csv", q.csv().as_bytes())?;
                }
                if let Some(c) = supersonic_csv(r) {
                    put("supersonic.csv", c.as_bytes())?;
                }
                if let Some(c) = ir_signature_csv(r) {
                    put("ir_signature.csv", c.as_bytes())?;
                }
                if let Some(c) = materials_csv(r) {
                    put("materials.csv", c.as_bytes())?;
                }
                if let Some(c) = landing_gear_csv(r) {
                    put("landing_gear.csv", c.as_bytes())?;
                }
                if let Some(c) = carrier_csv(r) {
                    put("carrier.csv", c.as_bytes())?;
                }
                if let Some(c) = solar_csv(r) {
                    put("solar.csv", c.as_bytes())?;
                }
                if let Some(c) = powertrain_csv(r) {
                    put("powertrain.csv", c.as_bytes())?;
                }
            }
        }
    }
    put("run_info.json", stamp::sidecar(r)?.as_bytes())?;
    Ok(written)
}
