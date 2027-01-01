//! The Detail checks view of Structural sizing: pick a check, type the part and its ultimate load,
//! read the margin of each failure mode. All arithmetic is `acd_core::detail`.

use crate::controls::{self, Kind};
use crate::tab_structure::row;
use crate::{theme, Ctx};
use acd_core::detail::{
    BondSpec, CheckResult, ColumnSpec, Core, CrackSpec, DetailSpec, EdgesFree, EndFixity,
    FatigueBlock, FatigueSpec, PlySpec, Unit,
};
use acd_core::structures::WingStation;
use acd_core::units::UnitSystem;
use eframe::egui::{self, vec2, Align2, Color32, FontId, Pos2, RichText, Sense, Stroke};
use egui_plot::{Line, PlotPoints, Points};

const CHECKS: [&str; 9] = [
    "Column and crippling",
    "Fastened joint",
    "Lug and pin",
    "Cutout and hole",
    "Bonded joint",
    "Sandwich panel",
    "Composite ply",
    "Fatigue",
    "Crack growth",
];
/// MPa sqrt(m) in one ksi sqrt(in).
const MPA_M_PER_KSI_IN: f64 = 1.098_843;

/// Which check is open, and the wing box station a load is taken from.
pub struct State {
    selected: usize,
    station: usize,
    /// Stringer pitch (mm): how much cover one column carries.
    pitch_mm: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            selected: 0,
            station: 0,
            pitch_mm: 150.0,
        }
    }
}

/// The sized wing box, when there is one.
pub struct Wing<'a> {
    pub stations: &'a [WingStation],
    pub semi_m: f64,
}

/// Display factors from the stored mm, MPa, GPa and kN.
#[derive(Clone, Copy)]
struct U {
    len: (f64, &'static str),
    stress: (f64, &'static str),
    modulus: (f64, &'static str),
    force: (f64, &'static str),
    line: (f64, &'static str),
}

fn units(u: UnitSystem) -> U {
    match u {
        UnitSystem::Si => U {
            len: (1.0, "mm"),
            stress: (1.0, "MPa"),
            modulus: (1.0, "GPa"),
            force: (1.0, "kN"),
            line: (1.0, "N/mm"),
        },
        UnitSystem::Imperial => U {
            len: (1.0 / 25.4, "in"),
            stress: (0.145_037_737_7, "ksi"),
            modulus: (0.145_037_737_7, "Msi"),
            force: (224.808_943, "lbf"),
            line: (5.710_147, "lbf/in"),
        },
    }
}

fn result_of(check: usize, s: &DetailSpec) -> Result<CheckResult, String> {
    match check {
        0 => s.column.check(),
        1 => s.joint.check(),
        2 => s.lug.check(),
        3 => s.hole.check(),
        4 => s.bond.check(),
        5 => s.sandwich.check(),
        6 => s.ply.check(),
        7 => s.fatigue.check(),
        _ => s.crack.check(),
    }
}

/// Draw the view; returns the edited table when an input changed.
pub fn show(
    state: &mut State,
    ui: &mut egui::Ui,
    c: &Ctx,
    wing: Option<Wing>,
) -> Option<DetailSpec> {
    let spec = c.project.detail_checks.clone().unwrap_or_default();
    let mut edited = spec.clone();
    let mut selected = state.selected.min(CHECKS.len() - 1);
    theme::caption(
        ui,
        "Hand checks of one part under one ultimate load that you give. The starting values are a worked example: replace them with your part. Nothing here changes the sized aircraft.",
        "loads.structures",
    );
    ui.add_space(6.0);
    let u = units(c.units);
    let width = ui.available_width();
    if width > 820.0 {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(190.0);
                theme::card(ui, "Check", |ui| {
                    for (i, name) in CHECKS.iter().enumerate() {
                        if ui.selectable_label(selected == i, *name).clicked() {
                            selected = i;
                        }
                    }
                });
            });
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.set_width(270.0);
                inputs(selected, ui, &u, &mut edited);
                from_wing(state, selected, ui, &u, wing.as_ref(), &mut edited);
            });
            ui.add_space(8.0);
            ui.vertical(|ui| outputs(selected, ui, &u, &edited));
        });
    } else {
        ui.horizontal_wrapped(|ui| {
            for (i, name) in CHECKS.iter().enumerate() {
                if ui.selectable_label(selected == i, *name).clicked() {
                    selected = i;
                }
            }
        });
        ui.add_space(6.0);
        outputs(selected, ui, &u, &edited);
        ui.add_space(8.0);
        inputs(selected, ui, &u, &mut edited);
        from_wing(state, selected, ui, &u, wing.as_ref(), &mut edited);
    }
    state.selected = selected;
    (edited != spec).then_some(edited)
}

/// Fill the check's load from the cover load at a wing box station.
fn from_wing(
    state: &mut State,
    check: usize,
    ui: &mut egui::Ui,
    u: &U,
    wing: Option<&Wing>,
    s: &mut DetailSpec,
) {
    // A lug carries a fitting load, and ply, fatigue and crack inputs are stresses: the cover
    // load per width gives none of them.
    if check == 2 || check > 5 {
        return;
    }
    theme::card(ui, "From the wing box", |ui| {
        let Some(w) = wing.filter(|w| !w.stations.is_empty()) else {
            ui.label(
                RichText::new(
                    "Size the wing box (first view) to take a load from one of its stations.",
                )
                .small()
                .weak(),
            );
            return;
        };
        state.station = state.station.min(w.stations.len() - 1);
        ui.horizontal(|ui| {
            ui.label("Station");
            ui.add(
                egui::Slider::new(&mut state.station, 0..=w.stations.len() - 1)
                    .custom_formatter(|v, _| format!("{:.2}", w.stations[v as usize].y / w.semi_m)),
            );
        });
        let running = cover_load_n_mm(&w.stations[state.station]);
        ui.label(
            RichText::new(format!(
                "Cover load at ultimate: {} {} (upper in compression, lower in tension).",
                theme::fmt_num(round3(running * u.line.0)),
                u.line.1
            ))
            .small(),
        );
        if check == 0 {
            row(
                ui,
                "Stringer pitch",
                &mut state.pitch_mm,
                u.len.0,
                u.len.1,
                "The width of cover that one column carries.",
            );
        }
        if controls::button(ui, "Use this load", Kind::Secondary).clicked() {
            apply_wing_load(s, check, running, state.pitch_mm);
        }
    });
}

/// Cover load per unit box width at ultimate (N/mm).
fn cover_load_n_mm(st: &WingStation) -> f64 {
    st.cap_load_ult_n / st.box_width_m / 1000.0
}

fn apply_wing_load(s: &mut DetailSpec, check: usize, n_mm: f64, pitch_mm: f64) {
    match check {
        0 => s.column.load_kn = n_mm * pitch_mm / 1000.0,
        1 => s.joint.load_kn = n_mm * s.joint.width_mm / 1000.0,
        3 => s.hole.load_kn = n_mm * s.hole.width_mm / 1000.0,
        4 => s.bond.load_n_mm = n_mm,
        5 => s.sandwich.compression_n_mm = n_mm,
        _ => {}
    }
}

fn count(ui: &mut egui::Ui, label: &str, value: &mut u32, max: u32, tip: &str) {
    ui.horizontal(|ui| {
        ui.label(label).on_hover_text(tip);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            controls::underlined(ui, |ui| ui.add(egui::DragValue::new(value).range(1..=max)));
        });
    });
}

fn inputs(check: usize, ui: &mut egui::Ui, u: &U, s: &mut DetailSpec) {
    let (lf, l) = u.len;
    let (sf, st) = u.stress;
    let (ff, f) = u.force;
    match check {
        0 => {
            let c = &mut s.column;
            theme::card(ui, "Load", |ui| {
                row(
                    ui,
                    "Ultimate load",
                    &mut c.load_kn,
                    ff,
                    f,
                    "Compression, already at ultimate (limit times 1.5).",
                );
                row(
                    ui,
                    "Extra factor",
                    &mut c.factor,
                    1.0,
                    "",
                    "A fitting or casting factor on top of ultimate.",
                );
            });
            theme::card(ui, "Formed angle", |ui| {
                row(ui, "Leg h", &mut c.leg_h_mm, lf, l, "One leg.");
                row(ui, "Leg b", &mut c.leg_b_mm, lf, l, "The other leg.");
                row(
                    ui,
                    "Thickness t",
                    &mut c.thickness_mm,
                    lf,
                    l,
                    "Sheet thickness.",
                );
                row(
                    ui,
                    "Bend radius r",
                    &mut c.bend_radius_mm,
                    lf,
                    l,
                    "Inside bend radius.",
                );
                let mut edges = match c.edges_free {
                    EdgesFree::Two => 0,
                    EdgesFree::One => 1,
                    EdgesFree::None => 2,
                };
                ui.label("Free edges").on_hover_text(
                    "How many leg edges are free; a stringer attached along a leg holds that edge.",
                );
                if controls::segmented(ui, &mut edges, &["Two", "One", "None"]) {
                    c.edges_free = [EdgesFree::Two, EdgesFree::One, EdgesFree::None][edges];
                }
                row(
                    ui,
                    "Radius of gyration",
                    &mut c.gyration_mm,
                    lf,
                    l,
                    "About the weakest axis of the section.",
                );
            });
            theme::card(ui, "Length and ends", |ui| {
                row(ui, "Length L", &mut c.length_mm, lf, l, "Between supports.");
                const FIX: [(EndFixity, &str); 4] = [
                    (EndFixity::FixedFree, "Fixed, free (c 0.25)"),
                    (EndFixity::Pinned, "Pinned (c 1)"),
                    (EndFixity::FixedPinned, "Fixed, pinned (c 2.05)"),
                    (EndFixity::Fixed, "Fixed (c 4)"),
                ];
                ui.label("Ends")
                    .on_hover_text("End restraint. Real ends lie between pinned and fixed.");
                let now = FIX.iter().find(|x| x.0 == c.end_fixity).map_or("", |x| x.1);
                egui::ComboBox::from_id_salt("detail_ends")
                    .selected_text(now)
                    .show_ui(ui, |ui| {
                        for (v, name) in FIX {
                            ui.selectable_value(&mut c.end_fixity, v, name);
                        }
                    });
            });
            theme::card(ui, "Material", |ui| {
                row(
                    ui,
                    "Compression yield",
                    &mut c.fcy_mpa,
                    sf,
                    st,
                    "F_cy from your handbook.",
                );
                row(
                    ui,
                    "Modulus E",
                    &mut c.e_gpa,
                    u.modulus.0,
                    u.modulus.1,
                    "Compression modulus.",
                );
            });
        }
        1 => {
            let j = &mut s.joint;
            theme::card(ui, "Load", |ui| {
                row(
                    ui,
                    "Ultimate load",
                    &mut j.load_kn,
                    ff,
                    f,
                    "Total on the joint, already at ultimate.",
                );
                row(
                    ui,
                    "Fitting factor",
                    &mut j.factor,
                    1.0,
                    "",
                    "At least 1.15 (14 CFR 25.625) unless the joint is covered by test data.",
                );
            });
            theme::card(ui, "Fasteners", |ui| {
                count(
                    ui,
                    "Number in the row",
                    &mut j.fasteners,
                    40,
                    "One row, sharing the load equally.",
                );
                ui.label("Shear planes")
                    .on_hover_text("1 for a lap joint, 2 for a double strap.");
                let mut plane = usize::from(j.shear_planes > 1);
                if controls::segmented(ui, &mut plane, &["One", "Two"]) {
                    j.shear_planes = plane as u32 + 1;
                }
                row(
                    ui,
                    "Diameter D",
                    &mut j.diameter_mm,
                    lf,
                    l,
                    "Hole diameter.",
                );
                row(
                    ui,
                    "Shear, one plane",
                    &mut j.fastener_shear_kn,
                    ff,
                    f,
                    "From the fastener's table.",
                );
            });
            theme::card(ui, "Sheet", |ui| {
                row(
                    ui,
                    "Thickness t",
                    &mut j.thickness_mm,
                    lf,
                    l,
                    "The thinner, loaded sheet.",
                );
                row(ui, "Width w", &mut j.width_mm, lf, l, "Across the row.");
                row(
                    ui,
                    "Edge distance e",
                    &mut j.edge_mm,
                    lf,
                    l,
                    "Hole centre to the sheet end, along the load.",
                );
                row(
                    ui,
                    "Tension ultimate",
                    &mut j.ftu_mpa,
                    sf,
                    st,
                    "F_tu of the sheet.",
                );
                row(
                    ui,
                    "Bearing ultimate",
                    &mut j.fbru_mpa,
                    sf,
                    st,
                    "F_bru at your e/D.",
                );
                row(
                    ui,
                    "Shear ultimate",
                    &mut j.fsu_mpa,
                    sf,
                    st,
                    "F_su of the sheet.",
                );
            });
        }
        2 => {
            let g = &mut s.lug;
            theme::card(ui, "Load", |ui| {
                row(
                    ui,
                    "Ultimate load",
                    &mut g.load_kn,
                    ff,
                    f,
                    "Along the lug, already at ultimate.",
                );
                row(
                    ui,
                    "Fitting factor",
                    &mut g.factor,
                    1.0,
                    "",
                    "At least 1.15 (14 CFR 25.625) unless covered by test data.",
                );
            });
            theme::card(ui, "Geometry", |ui| {
                row(
                    ui,
                    "Pin diameter D",
                    &mut g.diameter_mm,
                    lf,
                    l,
                    "No bushing.",
                );
                row(
                    ui,
                    "Edge distance e",
                    &mut g.edge_mm,
                    lf,
                    l,
                    "Hole centre to the end of the lug.",
                );
                row(
                    ui,
                    "Lug width w",
                    &mut g.width_mm,
                    lf,
                    l,
                    "Across the hole.",
                );
                row(ui, "Male lug t", &mut g.male_mm, lf, l, "The middle lug.");
                row(
                    ui,
                    "Each female lug t",
                    &mut g.female_mm,
                    lf,
                    l,
                    "The two outer lugs.",
                );
                row(
                    ui,
                    "Gap g",
                    &mut g.gap_mm,
                    lf,
                    l,
                    "Between the male and each female lug.",
                );
            });
            theme::card(ui, "Lug material", |ui| {
                row(
                    ui,
                    "F_tu, load direction",
                    &mut g.ftu_mpa,
                    sf,
                    st,
                    "For net tension.",
                );
                row(
                    ui,
                    "F_ty, load direction",
                    &mut g.fty_mpa,
                    sf,
                    st,
                    "For net tension.",
                );
                row(
                    ui,
                    "F_tu, cross grain",
                    &mut g.ftux_mpa,
                    sf,
                    st,
                    "F_tux, for shear-bearing.",
                );
                row(
                    ui,
                    "F_ty, cross grain",
                    &mut g.ftyx_mpa,
                    sf,
                    st,
                    "F_tyx, for shear-bearing.",
                );
            });
            theme::card(ui, "Chart values and pin", |ui| {
                row(
                    ui,
                    "K",
                    &mut g.k,
                    1.0,
                    "",
                    "Shear-bearing coefficient: read AFFDL-TR-69-42 Fig. 9-2 at your e/D.",
                );
                row(
                    ui,
                    "K_n",
                    &mut g.kn,
                    1.0,
                    "",
                    "Net tension coefficient: read AFFDL-TR-69-42 Fig. 9-4 for your material.",
                );
                ui.label(
                    RichText::new("K and K_n exist only as charts, so read them and type them in. Update K when e/D changes.")
                        .small()
                        .color(theme::pal(ui.ctx()).warn),
                );
                row(
                    ui,
                    "Pin F_su",
                    &mut g.pin_fsu_mpa,
                    sf,
                    st,
                    "Pin ultimate shear.",
                );
                row(
                    ui,
                    "Pin F_tu",
                    &mut g.pin_ftu_mpa,
                    sf,
                    st,
                    "Pin ultimate tension; ductile pin.",
                );
            });
        }
        3 => hole_inputs(ui, u, s),
        4 => bond_inputs(ui, u, &mut s.bond),
        5 => sandwich_inputs(ui, u, s),
        6 => ply_inputs(ui, u, &mut s.ply),
        7 => fatigue_inputs(ui, u, &mut s.fatigue),
        _ => crack_inputs(ui, u, &mut s.crack),
    }
}

fn hole_inputs(ui: &mut egui::Ui, u: &U, s: &mut DetailSpec) {
    let h = &mut s.hole;
    let (lf, l) = u.len;
    let (sf, st) = u.stress;
    theme::card(ui, "Load", |ui| {
        row(
            ui,
            "Ultimate load",
            &mut h.load_kn,
            u.force.0,
            u.force.1,
            "Tension along the strip.",
        );
        row(
            ui,
            "Extra factor",
            &mut h.factor,
            1.0,
            "",
            "On top of ultimate.",
        );
    });
    theme::card(ui, "Strip and hole", |ui| {
        row(ui, "Width W", &mut h.width_mm, lf, l, "Across the load.");
        row(
            ui,
            "Hole diameter d",
            &mut h.diameter_mm,
            lf,
            l,
            "On the centre line, unloaded.",
        );
        row(
            ui,
            "Thickness t",
            &mut h.thickness_mm,
            lf,
            l,
            "Sheet thickness.",
        );
    });
    theme::card(ui, "Material", |ui| {
        row(ui, "Tension ultimate", &mut h.ftu_mpa, sf, st, "F_tu.");
        row(ui, "Tension yield", &mut h.fty_mpa, sf, st, "F_ty.");
    });
}

fn bond_inputs(ui: &mut egui::Ui, u: &U, b: &mut BondSpec) {
    let (lf, l) = u.len;
    let (sf, st) = u.stress;
    theme::card(ui, "Load", |ui| {
        row(
            ui,
            "Load per width",
            &mut b.load_n_mm,
            u.line.0,
            u.line.1,
            "Total through the joint, per unit width.",
        );
        row(
            ui,
            "Extra factor",
            &mut b.factor,
            1.0,
            "",
            "On top of ultimate.",
        );
    });
    theme::card(ui, "Double lap", |ui| {
        row(
            ui,
            "Overlap",
            &mut b.overlap_mm,
            lf,
            l,
            "Length of each bond line.",
        );
        row(
            ui,
            "Inner sheet t",
            &mut b.inner_mm,
            lf,
            l,
            "The middle sheet.",
        );
        row(
            ui,
            "Each outer sheet t",
            &mut b.outer_mm,
            lf,
            l,
            "The two outer sheets.",
        );
        row(
            ui,
            "Sheet modulus E",
            &mut b.e_gpa,
            u.modulus.0,
            u.modulus.1,
            "All sheets the same material.",
        );
        row(
            ui,
            "Sheet F_tu",
            &mut b.ftu_mpa,
            sf,
            st,
            "Ultimate tension of the sheets.",
        );
    });
    theme::card(ui, "Adhesive", |ui| {
        row(
            ui,
            "Shear modulus G",
            &mut b.g_mpa,
            sf,
            st,
            "Of the adhesive.",
        );
        row(
            ui,
            "Bond line t",
            &mut b.bond_mm,
            lf,
            l,
            "Adhesive thickness.",
        );
        row(
            ui,
            "Shear ultimate",
            &mut b.shear_mpa,
            sf,
            st,
            "For your temperature and moisture.",
        );
    });
}

fn sandwich_inputs(ui: &mut egui::Ui, u: &U, s: &mut DetailSpec) {
    let p = &mut s.sandwich;
    let (lf, l) = u.len;
    let (sf, st) = u.stress;
    theme::card(ui, "Ultimate loads per width", |ui| {
        row(
            ui,
            "Compression N",
            &mut p.compression_n_mm,
            u.line.0,
            u.line.1,
            "In-plane compression.",
        );
        // A moment per unit width is a force: N mm per mm.
        row(
            ui,
            "Moment M",
            &mut p.moment_n,
            u.force.0 / 1000.0,
            if u.force.0 > 1.0 {
                "lbf in/in"
            } else {
                "N mm/mm"
            },
            "Bending moment per unit width.",
        );
        row(
            ui,
            "Shear V",
            &mut p.shear_n_mm,
            u.line.0,
            u.line.1,
            "Transverse shear.",
        );
        row(
            ui,
            "Extra factor",
            &mut p.factor,
            1.0,
            "",
            "On top of ultimate.",
        );
    });
    theme::card(ui, "Faces", |ui| {
        row(ui, "Each face t", &mut p.face_mm, lf, l, "Two equal faces.");
        row(
            ui,
            "Modulus E",
            &mut p.face_e_gpa,
            u.modulus.0,
            u.modulus.1,
            "Face compression modulus.",
        );
        row(
            ui,
            "Compression yield",
            &mut p.face_fcy_mpa,
            sf,
            st,
            "Face F_cy.",
        );
    });
    theme::card(ui, "Core", |ui| {
        let mut kind = usize::from(p.core == Core::Foam);
        if controls::segmented(ui, &mut kind, &["Honeycomb", "Foam or solid"]) {
            p.core = [Core::Honeycomb, Core::Foam][kind];
        }
        row(ui, "Depth t_c", &mut p.core_mm, lf, l, "Between the faces.");
        row(
            ui,
            "Compression E_c",
            &mut p.core_e_mpa,
            sf,
            st,
            "Normal to the faces.",
        );
        if p.core == Core::Foam {
            row(
                ui,
                "Shear G_c",
                &mut p.core_g_mpa,
                sf,
                st,
                "In the loaded direction.",
            );
        }
        row(
            ui,
            "Shear strength",
            &mut p.core_shear_mpa,
            sf,
            st,
            "From the core data sheet.",
        );
    });
}

/// A labelled number that may be negative.
fn signed(ui: &mut egui::Ui, label: &str, value: &mut f64, factor: f64, unit: &str, tip: &str) {
    ui.horizontal(|ui| {
        ui.label(label).on_hover_text(tip);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut shown = *value * factor;
            if controls::num_field(ui, &mut shown, unit, -1.0e9..=1.0e9).changed() {
                *value = shown / factor;
            }
        });
    });
}

fn ply_inputs(ui: &mut egui::Ui, u: &U, p: &mut PlySpec) {
    let (sf, st) = u.stress;
    theme::card(ui, "Ply stresses, ultimate", |ui| {
        signed(
            ui,
            "\u{3c3}1, along fibre",
            &mut p.s1_mpa,
            sf,
            st,
            "Compression is negative.",
        );
        signed(
            ui,
            "\u{3c3}2, across",
            &mut p.s2_mpa,
            sf,
            st,
            "Compression is negative.",
        );
        signed(
            ui,
            "\u{3c4}6, shear",
            &mut p.s6_mpa,
            sf,
            st,
            "In-plane shear.",
        );
        row(
            ui,
            "Extra factor",
            &mut p.factor,
            1.0,
            "",
            "On top of ultimate.",
        );
    });
    theme::card(ui, "Ply strengths", |ui| {
        row(ui, "X tension", &mut p.xt_mpa, sf, st, "Along the fibre.");
        row(
            ui,
            "X compression",
            &mut p.xc_mpa,
            sf,
            st,
            "Along the fibre, as a positive number.",
        );
        row(ui, "Y tension", &mut p.yt_mpa, sf, st, "Across the fibre.");
        row(
            ui,
            "Y compression",
            &mut p.yc_mpa,
            sf,
            st,
            "Across the fibre, as a positive number.",
        );
        row(ui, "S shear", &mut p.s_mpa, sf, st, "In-plane shear.");
    });
}

fn fatigue_inputs(ui: &mut egui::Ui, u: &U, f: &mut FatigueSpec) {
    let (sf, st) = u.stress;
    theme::card(ui, "Life wanted", |ui| {
        row(ui, "Flights", &mut f.flights, 1.0, "", "Service life.");
        row(ui, "Scatter factor", &mut f.scatter, 1.0, "", "On life.");
    });
    theme::card(ui, "S-N curve, zero mean", |ui| {
        row(ui, "A", &mut f.sn_a_mpa, sf, st, "S_a = A (2N)^b.");
        signed(ui, "b", &mut f.sn_b, 1.0, "", "Negative slope exponent.");
        row(
            ui,
            "F_tu",
            &mut f.ftu_mpa,
            sf,
            st,
            "For the mean-stress correction.",
        );
    });
    theme::card(ui, "One flight", |ui| {
        let mut remove = None;
        let only = f.blocks.len() == 1;
        for (i, b) in f.blocks.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.label(
                    RichText::new(format!("Load level {}", i + 1))
                        .small()
                        .weak(),
                );
                row(
                    ui,
                    "Amplitude",
                    &mut b.amplitude_mpa,
                    sf,
                    st,
                    "Half the peak-to-peak stress.",
                );
                signed(
                    ui,
                    "Mean",
                    &mut b.mean_mpa,
                    sf,
                    st,
                    "Mean stress of the cycle.",
                );
                row(ui, "Cycles", &mut b.cycles, 1.0, "", "Per flight.");
                if !only && controls::button(ui, "Remove", Kind::Ghost).clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            f.blocks.remove(i);
        }
        if f.blocks.len() < 12
            && controls::button(ui, "Add a load level", Kind::Secondary).clicked()
        {
            f.blocks.push(FatigueBlock {
                amplitude_mpa: 100.0,
                mean_mpa: 0.0,
                cycles: 1.0,
            });
        }
    });
}

/// Factor from the stored growth constant (m/cycle, MPa sqrt m) to the shown one.
fn growth_factor(u: &U, m: f64) -> f64 {
    if u.len.0 < 1.0 {
        MPA_M_PER_KSI_IN.powf(m) / 0.0254
    } else {
        1.0
    }
}

fn crack_inputs(ui: &mut egui::Ui, u: &U, k: &mut CrackSpec) {
    let (lf, l) = u.len;
    let (sf, st) = u.stress;
    let imperial = lf < 1.0;
    let (kf, ku) = if imperial {
        (1.0 / MPA_M_PER_KSI_IN, "ksi\u{221a}in")
    } else {
        (1.0, "MPa\u{221a}m")
    };
    theme::card(ui, "Crack and load", |ui| {
        row(
            ui,
            "Starting crack a0",
            &mut k.start_mm,
            lf,
            l,
            "Assumed flaw in a wide sheet.",
        );
        row(
            ui,
            "Detectable crack",
            &mut k.detectable_mm,
            lf,
            l,
            "What inspection finds.",
        );
        row(
            ui,
            "Stress range",
            &mut k.range_mpa,
            sf,
            st,
            "Largest minus smallest, each cycle.",
        );
        signed(
            ui,
            "Stress ratio R",
            &mut k.r,
            1.0,
            "",
            "Smallest over largest stress.",
        );
        row(
            ui,
            "Limit stress",
            &mut k.limit_mpa,
            sf,
            st,
            "The cracked part must still carry it.",
        );
        row(
            ui,
            "Geometry factor \u{3b2}",
            &mut k.beta,
            1.0,
            "",
            "1 for a through crack in a wide sheet.",
        );
    });
    theme::card(ui, "Material", |ui| {
        let shown_unit = if imperial { "in/cycle" } else { "m/cycle" };
        let factor = growth_factor(u, k.m);
        ui.horizontal(|ui| {
            ui.label("C").on_hover_text(format!(
                "Growth constant, {shown_unit} with \u{394}K in {ku}."
            ));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut shown = k.c * factor;
                let r = controls::underlined(ui, |ui| {
                    ui.add(
                        egui::DragValue::new(&mut shown)
                            .speed(0.0)
                            .custom_formatter(|v, _| format!("{v:.3e}"))
                            .custom_parser(|t| t.trim().parse().ok()),
                    )
                });
                if r.changed() && shown > 0.0 {
                    k.c = shown / factor;
                }
            });
        });
        row(ui, "m", &mut k.m, 1.0, "", "Growth exponent.");
        row(ui, "p", &mut k.r_exp, 1.0, "", "Exponent on 1 \u{2212} R.");
        row(
            ui,
            "K_c",
            &mut k.kc,
            kf,
            ku,
            "Fracture toughness at this thickness.",
        );
    });
    theme::card(ui, "Life wanted", |ui| {
        row(
            ui,
            "Service cycles",
            &mut k.cycles,
            1.0,
            "",
            "Cycles the part must last.",
        );
        row(
            ui,
            "Factor",
            &mut k.inspect_factor,
            1.0,
            "",
            "On life and on the inspection window; at least 2.",
        );
    });
}

fn outputs(check: usize, ui: &mut egui::Ui, u: &U, s: &DetailSpec) {
    let p = theme::pal(ui.ctx());
    let r = match result_of(check, s) {
        Ok(r) => r,
        Err(e) => {
            theme::card(ui, "Result", |ui| {
                ui.label(RichText::new(e).color(p.bad));
            });
            return;
        }
    };
    let title = format!("Result: {} governs", r.modes[0].mode);
    theme::card(ui, &title, |ui| {
        egui::Grid::new("detail_modes")
            .num_columns(3)
            .spacing([24.0, 4.0])
            .striped(true)
            .show(ui, |ui| {
                for h in ["Mode", "Strength", "Margin"] {
                    ui.label(RichText::new(h).small().weak());
                }
                ui.end_row();
                for m in &r.modes {
                    ui.label(m.mode);
                    let (factor, unit) = match m.unit {
                        Unit::Force => u.force,
                        Unit::Stress => u.stress,
                        Unit::LineLoad => u.line,
                        // A life in flights or cycles, or a plain strength ratio.
                        Unit::Count => (1.0, ["", "flights", "cycles"][(check.max(6) - 6).min(2)]),
                    };
                    ui.label(
                        format!("{} {unit}", theme::fmt_num(round3(m.strength * factor)))
                            .trim_end(),
                    );
                    let color = if m.ms < 0.0 { p.bad } else { p.good };
                    controls::badge(ui, &format!("{:+.2}", m.ms), color);
                    ui.end_row();
                }
            });
        if r.modes[0].ms < 0.0 {
            ui.label(
                RichText::new("A negative margin: this part does not carry the load.").color(p.bad),
            );
        }
        for w in &r.warnings {
            ui.label(RichText::new(w).small().color(p.warn));
        }
    });
    ui.add_space(8.0);
    match check {
        0 => column_curve(ui, u, &s.column),
        1 => theme::card(ui, "Sketch (from your inputs)", |ui| joint_sketch(ui, s)),
        2 => theme::card(ui, "Sketch (from your inputs)", |ui| lug_sketch(ui, s)),
        3 => hole_card(ui, u, s),
        4 => bond_curve(ui, u, &s.bond),
        6 => ply_envelope(ui, u, &s.ply),
        7 => sn_curve(ui, u, &s.fatigue),
        8 => crack_curve(ui, u, &s.crack),
        _ => theme::card(ui, "Section (not to scale through the faces)", |ui| {
            sandwich_sketch(ui, s)
        }),
    }
    ui.add_space(8.0);
    theme::card(ui, "How it is calculated", |ui| {
        let (formulas, source) = explain(check);
        for f in formulas {
            ui.label(RichText::new(*f).monospace());
        }
        ui.add_space(4.0);
        ui.label(RichText::new(source).small().weak());
    });
}

fn round3(v: f64) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let step = 10f64.powi(v.abs().log10().floor() as i32 - 2);
    (v / step).round() * step
}

fn explain(check: usize) -> (&'static [&'static str], &'static str) {
    match check {
        0 => (
            &[
                "b' = (h + b) / 2",
                "A = (b'/t \u{2212} 0.214 r/t) \u{b7} 2t\u{b2}",
                "F_cc = C_e \u{221a}(F_cy E) / (b'/t)^0.75, at most F_cy",
                "L' = L / \u{221a}c",
                "F = F_cc [1 \u{2212} F_cc (L'/\u{3c1})\u{b2} / (4\u{3c0}\u{b2}E)]   short",
                "F = \u{3c0}\u{b2}E / (L'/\u{3c1})\u{b2}                     long",
                "margin = F A / (load \u{b7} factor) \u{2212} 1",
            ],
            "AFFDL-TR-69-42, Table 2-1 and Eqs. 2-10, 2-26 and 2-28. C_e is 0.316 with two edges free, 0.342 with one, 0.366 with none. Torsional and inter-rivet buckling are not checked.",
        ),
        1 => (
            &[
                "fastener shear  = n \u{b7} planes \u{b7} P_s",
                "bearing         = n \u{b7} F_bru \u{b7} D \u{b7} t",
                "net tension     = F_tu \u{b7} (w \u{2212} n D) \u{b7} t",
                "shear-out       = n \u{b7} 2t (e \u{2212} D/2) \u{b7} F_su",
                "margin = strength / (load \u{b7} factor) \u{2212} 1",
            ],
            "Statics of one fastener row sharing equally, with no friction; fitting factor from 14 CFR 25.625. Several rows do not share equally, a single lap also bends, and pull-through is not checked.",
        ),
        2 => (
            &[
                "shear-bearing = K F_tux D t      (K a F_tux t if e/D < 1.5, a = e \u{2212} D/2)",
                "net tension   = K_n F_tu (w \u{2212} D) t",
                "pin shear     = 1.571 D\u{b2} F_su",
                "pin bending   = 0.1963 \u{b7} 1.56 D\u{b3} F_tu / (t_f/2 + t_m/4 + g)",
                "margin = strength / (load \u{b7} factor) \u{2212} 1",
            ],
            "AFFDL-TR-69-42, Eqs. 9-1 to 9-7, 9-12 and 9-15. Where F_tu is over 1.304 F_ty, 1.304 F_ty replaces it. Bushings, oblique load and lug yield are not checked.",
        ),
        3 => (
            &[
                "x = d / W",
                "K_t = 3.00 \u{2212} 3.13x + 3.66x\u{b2} \u{2212} 1.53x\u{b3}",
                "net stress = load \u{b7} factor / (t (W \u{2212} d))",
                "peak = K_t \u{b7} net stress",
                "margin = F_tu / net \u{2212} 1,  F_ty / peak \u{2212} 1",
            ],
            "Central unloaded hole in a finite strip under uniaxial load (Roark, Table 17.1, case 7a; Heywood's 2 + (1 \u{2212} x)\u{b3} agrees). Reinforcement, biaxial load and shear are not covered.",
        ),
        4 => (
            &[
                "\u{3bb}\u{b2} = (G/t_a) (1/(E t_o) + 2/(E t_i))",
                "\u{3c4}'' = \u{3bb}\u{b2} \u{3c4}      along the overlap",
                "balanced joint: \u{3c4}_max / \u{3c4}_av = (\u{3bb}l/2) / tanh(\u{3bb}l/2)",
                "\u{3c4}_av = P / (2 l)",
            ],
            "Elastic shear lag of a double lap (Volkersen; Hart-Smith, NASA CR-112235). t_a is the bond line thickness. A longer overlap stops helping once the middle carries almost nothing.",
        ),
        5 => (
            &[
                "face stress = (N / (2 t_f) + M / (t_f (t_c + t_f))) \u{b7} factor",
                "core shear  = V / (t_c + t_f) \u{b7} factor",
                "wrinkling, honeycomb = 0.33 E_f \u{221a}(E_c t_f / (E_f t_c))",
                "wrinkling, foam      = 0.50 (E_f E_c G_c)^(1/3)",
            ],
            "Face wrinkling: NASA CR-1457 Eqs. 2.2-14 and 2.2-5, elastic. The foam form leaves out the face Poisson term, which is on the safe side.",
        ),
        6 => (
            &[
                "ratio = strength / (|stress| \u{b7} factor),  margin = ratio \u{2212} 1",
                "Tsai-Hill: (\u{3c3}1/X)\u{b2} \u{2212} \u{3c3}1\u{3c3}2/X\u{b2} + (\u{3c3}2/Y)\u{b2} + (\u{3c4}6/S)\u{b2} = 1",
                "ply strength ratio = 1 / \u{221a}(left side)",
            ],
            "Maximum stress and Tsai-Hill (ESDU 83014, Eq. 9.1), with the tension or compression strength by the sign of each stress. Not a laminate analysis.",
        ),
        7 => (
            &[
                "S-N curve: S_a = A (2N)^b",
                "Goodman: S_a0 = S_a / (1 \u{2212} S_m / F_tu)",
                "damage a flight = \u{3a3} n_i / N_i",
                "life = 1 / damage",
                "margin = life / (flights \u{b7} scatter) \u{2212} 1",
            ],
            "Palmgren-Miner sum. Goodman: Megson Eq. 15.4. AC 25.571-1D starts from a scatter factor of 3 on test lives. Notches are not modelled: use an S-N curve for your detail.",
        ),
        _ => (
            &[
                "\u{394}K = \u{3b2} \u{394}S \u{221a}(\u{3c0}a)",
                "da/dN = C \u{394}K^m / (1 \u{2212} R)^p",
                "a_c = (K_c / (\u{3b2} S_limit))\u{b2} / \u{3c0}",
                "margin = cycles to a_c / (service cycles \u{b7} factor) \u{2212} 1",
                "inspect every (cycles from detectable to a_c) / factor",
            ],
            "Linear fracture mechanics with a Walker-type stress-ratio term; 14 CFR 25.571 asks for the damage-tolerance evaluation. C is per cycle in the units shown.",
        ),
    }
}

fn column_curve(ui: &mut egui::Ui, u: &U, c: &ColumnSpec) {
    let Ok(s) = c.state() else { return };
    let end = (s.slenderness * 1.3).max(s.transition * 1.6);
    let curve: Vec<[f64; 2]> = (1..=120)
        .map(|i| {
            let x = end * f64::from(i) / 120.0;
            [x, c.allowable_mpa(s.fcc_mpa, x) * u.stress.0]
        })
        .collect();
    let here = [s.slenderness, s.fc_mpa * u.stress.0];
    let applied = c.load_kn * c.factor * 1000.0 / s.area_mm2 * u.stress.0;
    theme::card(ui, "Column curve", |ui| {
        theme::legend_row(
            ui,
            &[
                ("allowable".into(), theme::series_color(0)),
                (
                    "your member, at the applied stress".into(),
                    theme::series_color(1),
                ),
            ],
        );
        let unit = u.stress.1;
        theme::plot_scope(ui, |ui| {
            theme::gplot("detail_column")
                .height(170.0)
                .x_axis_label("Slenderness L'/\u{3c1}")
                .y_axis_label(unit)
                .include_x(0.0)
                .include_y(0.0)
                .allow_scroll(false)
                .allow_drag(false)
                .allow_zoom(false)
                .show(ui, |pu| {
                    pu.line(
                        Line::new("allowable", PlotPoints::from(curve))
                            .color(theme::series_color(0))
                            .width(2.0_f32),
                    );
                    pu.points(
                        Points::new("applied", vec![[here[0], applied]])
                            .color(theme::series_color(1))
                            .radius(5.0_f32),
                    );
                });
        });
        ui.label(
            RichText::new(format!(
                "Slenderness {:.0}, Johnson below {:.0}. Allowable {:.1} {unit}, applied {:.1} {unit}.",
                here[0], s.transition, here[1], applied
            ))
            .small()
            .weak(),
        );
    });
}

fn hole_card(ui: &mut egui::Ui, u: &U, s: &DetailSpec) {
    let Ok(st) = s.hole.state() else { return };
    theme::card(ui, "Sketch (from your inputs)", |ui| {
        let pal = theme::pal(ui.ctx());
        let h = &s.hole;
        let long = h.width_mm * 2.0;
        let (p, at, scale) = canvas(ui, long, h.width_mm);
        let line = Stroke::new(1.5_f32, pal.text);
        let outline = [
            at(0.0, 0.0),
            at(long, 0.0),
            at(long, h.width_mm),
            at(0.0, h.width_mm),
        ];
        for i in 0..4 {
            p.line_segment([outline[i], outline[(i + 1) % 4]], line);
        }
        let centre = at(long / 2.0, h.width_mm / 2.0);
        p.circle_stroke(
            centre,
            h.diameter_mm as f32 / 2.0 * scale,
            Stroke::new(1.5_f32, pal.accent),
        );
        label(&p, centre, Align2::CENTER_CENTER, "d", pal.dim);
        label(
            &p,
            at(0.0, h.width_mm / 2.0) - vec2(8.0, 0.0),
            Align2::RIGHT_CENTER,
            "W",
            pal.dim,
        );
        let tip = at(long, h.width_mm / 2.0);
        p.arrow(tip, vec2(30.0, 0.0), Stroke::new(1.5_f32, pal.warn));
        label(
            &p,
            tip + vec2(16.0, -6.0),
            Align2::CENTER_BOTTOM,
            "P",
            pal.warn,
        );
        ui.label(
            RichText::new(format!(
                "K_t {:.2} on a net stress of {:.1} {unit}: peak {:.1} {unit}.",
                st.kt,
                st.net_mpa * u.stress.0,
                st.peak_mpa * u.stress.0,
                unit = u.stress.1
            ))
            .small()
            .weak(),
        );
    });
}

fn bond_curve(ui: &mut egui::Ui, u: &U, b: &BondSpec) {
    let Ok(tau) = b.shear_along(160) else { return };
    let points: Vec<[f64; 2]> = tau
        .iter()
        .map(|t| [t[0] * u.len.0, t[1] * u.stress.0])
        .collect();
    let average = b.load_n_mm * b.factor / (2.0 * b.overlap_mm) * u.stress.0;
    let end = b.overlap_mm * u.len.0;
    theme::card(ui, "Adhesive shear along the overlap", |ui| {
        theme::legend_row(
            ui,
            &[
                ("elastic shear".into(), theme::series_color(0)),
                ("average".into(), theme::series_color(1)),
            ],
        );
        theme::plot_scope(ui, |ui| {
            theme::gplot("detail_bond")
                .height(170.0)
                .x_axis_label(format!("Along the overlap ({})", u.len.1))
                .y_axis_label(u.stress.1)
                .include_x(0.0)
                .include_y(0.0)
                .allow_scroll(false)
                .allow_drag(false)
                .allow_zoom(false)
                .show(ui, |pu| {
                    pu.line(
                        Line::new("elastic shear", PlotPoints::from(points))
                            .color(theme::series_color(0))
                            .width(2.0_f32),
                    );
                    pu.line(
                        Line::new(
                            "average",
                            PlotPoints::from(vec![[0.0, average], [end, average]]),
                        )
                        .color(theme::series_color(1))
                        .style(theme::series_style(1))
                        .width(2.0_f32),
                    );
                });
        });
    });
}

fn sandwich_sketch(ui: &mut egui::Ui, s: &DetailSpec) {
    let pal = theme::pal(ui.ctx());
    let core = s.sandwich.core_mm;
    // Faces drawn thick enough to see.
    let face = (core * 0.08).max(s.sandwich.face_mm);
    let long = core * 5.0;
    let (p, at, _) = canvas(ui, long, core + 2.0 * face);
    let line = Stroke::new(1.5_f32, pal.text);
    for (top, h, stroke) in [
        (0.0, face, Stroke::new(1.5_f32, pal.accent)),
        (face, core, line),
        (face + core, face, Stroke::new(1.5_f32, pal.accent)),
    ] {
        let q = [
            at(0.0, top),
            at(long, top),
            at(long, top + h),
            at(0.0, top + h),
        ];
        for i in 0..4 {
            p.line_segment([q[i], q[(i + 1) % 4]], stroke);
        }
    }
    let mid = face + core / 2.0;
    label(
        &p,
        at(long / 2.0, mid),
        Align2::CENTER_CENTER,
        "core, depth t_c",
        pal.dim,
    );
    label(
        &p,
        at(0.0, face / 2.0) - vec2(8.0, 0.0),
        Align2::RIGHT_CENTER,
        "face",
        pal.dim,
    );
    let tip = at(long, mid) + vec2(34.0, 0.0);
    p.arrow(tip, vec2(-28.0, 0.0), Stroke::new(1.5_f32, pal.warn));
    label(
        &p,
        tip + vec2(-14.0, -6.0),
        Align2::CENTER_BOTTOM,
        "N",
        pal.warn,
    );
}

fn legend(ui: &mut egui::Ui, first: &str, second: &str) {
    theme::legend_row(
        ui,
        &[
            (first.into(), theme::series_color(0)),
            (second.into(), theme::series_color(1)),
        ],
    );
}

fn plot(id: &str) -> egui_plot::Plot<'static> {
    theme::gplot(id)
        .height(170.0)
        .allow_scroll(false)
        .allow_drag(false)
        .allow_zoom(false)
}

/// The Tsai-Hill envelope in the (sigma1, sigma2) plane at the applied shear, and the ply's state.
fn ply_envelope(ui: &mut egui::Ui, u: &U, p: &PlySpec) {
    let shear = (p.s6_mpa * p.factor / p.s_mpa).powi(2);
    if shear >= 1.0 || !shear.is_finite() {
        return;
    }
    let points: Vec<[f64; 2]> = (0..=180)
        .map(|i| {
            let (sin, cos) = (f64::from(i) * std::f64::consts::PI / 90.0).sin_cos();
            let x = if cos >= 0.0 { p.xt_mpa } else { p.xc_mpa };
            let y = if sin >= 0.0 { p.yt_mpa } else { p.yc_mpa };
            let r = ((1.0 - shear) / (cos * cos - cos * sin * y / x + sin * sin)).sqrt();
            [r * cos * x * u.stress.0, r * sin * y * u.stress.0]
        })
        .collect();
    let here = [
        p.s1_mpa * p.factor * u.stress.0,
        p.s2_mpa * p.factor * u.stress.0,
    ];
    theme::card(ui, "Tsai-Hill envelope at your shear", |ui| {
        legend(ui, "failure", "your ply");
        plot("detail_ply")
            .x_axis_label(format!("\u{3c3}1 ({})", u.stress.1))
            .y_axis_label(format!("\u{3c3}2 ({})", u.stress.1))
            .show(ui, |pu| {
                pu.line(
                    Line::new("failure", PlotPoints::from(points))
                        .color(theme::series_color(0))
                        .width(2.0_f32),
                );
                pu.points(
                    Points::new("your ply", vec![here])
                        .color(theme::series_color(1))
                        .radius(5.0_f32),
                );
            });
    });
}

fn sn_curve(ui: &mut egui::Ui, u: &U, f: &FatigueSpec) {
    let Ok(damage) = f.damage_per_flight() else {
        return;
    };
    // Each level at the life it would have alone, in log10 cycles.
    let levels: Vec<[f64; 2]> = f
        .blocks
        .iter()
        .zip(&damage)
        .filter(|(_, d)| **d > 0.0)
        .map(|(b, d)| {
            let equivalent = b.amplitude_mpa / (1.0 - b.mean_mpa.max(0.0) / f.ftu_mpa);
            [(b.cycles / d).log10(), equivalent * u.stress.0]
        })
        .collect();
    let lo = levels.iter().map(|l| l[0]).fold(4.0, f64::min) - 0.5;
    let hi = levels.iter().map(|l| l[0]).fold(6.0, f64::max) + 0.5;
    let curve: Vec<[f64; 2]> = (0..=120)
        .map(|i| {
            let log_n = lo + (hi - lo) * f64::from(i) / 120.0;
            [
                log_n,
                f.sn_a_mpa * (2.0 * 10f64.powf(log_n)).powf(f.sn_b) * u.stress.0,
            ]
        })
        .collect();
    let total: f64 = damage.iter().sum();
    theme::card(ui, "S-N curve and your load levels", |ui| {
        legend(ui, "S-N curve", "load levels");
        plot("detail_sn")
            .x_axis_label("log10 cycles to failure")
            .y_axis_label(u.stress.1)
            .include_y(0.0)
            .show(ui, |pu| {
                pu.line(
                    Line::new("S-N curve", PlotPoints::from(curve))
                        .color(theme::series_color(0))
                        .width(2.0_f32),
                );
                pu.points(
                    Points::new("load levels", levels)
                        .color(theme::series_color(1))
                        .radius(5.0_f32),
                );
            });
        if total > 0.0 {
            let shares: Vec<String> = damage
                .iter()
                .enumerate()
                .map(|(i, d)| format!("level {} {:.0} %", i + 1, d / total * 100.0))
                .collect();
            ui.label(
                RichText::new(format!("Share of the damage: {}.", shares.join(", ")))
                    .small()
                    .weak(),
            );
        }
    });
}

fn crack_curve(ui: &mut egui::Ui, u: &U, k: &CrackSpec) {
    let (Ok(st), Ok(curve)) = (k.state(), k.curve(80)) else {
        return;
    };
    let points: Vec<[f64; 2]> = curve.iter().map(|p| [p[0], p[1] * u.len.0]).collect();
    let found = k.detectable_mm * u.len.0;
    theme::card(ui, "Crack length against cycles", |ui| {
        legend(ui, "crack length", "detectable");
        plot("detail_crack")
            .x_axis_label("Cycles")
            .y_axis_label(u.len.1)
            .include_y(0.0)
            .show(ui, |pu| {
                pu.line(
                    Line::new("crack length", PlotPoints::from(points))
                        .color(theme::series_color(0))
                        .width(2.0_f32),
                );
                pu.hline(
                    egui_plot::HLine::new("detectable", found)
                        .color(theme::series_color(1))
                        .width(2.0_f32),
                );
            });
        ui.label(
            RichText::new(format!(
                "Critical at {} {}. Inspect at least every {} cycles.",
                theme::fmt_num(round3(st.critical_mm * u.len.0)),
                u.len.1,
                theme::fmt_num(round3(st.window / k.inspect_factor))
            ))
            .small()
            .weak(),
        );
    });
}

/// A canvas that maps millimetres to the card, returning the painter and the mapping.
fn canvas(
    ui: &mut egui::Ui,
    w_mm: f64,
    h_mm: f64,
) -> (egui::Painter, impl Fn(f64, f64) -> Pos2, f32) {
    let size = vec2(ui.available_width().min(460.0), 200.0);
    let (rect, painter) = {
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        (rect, ui.painter_at(rect))
    };
    let scale = ((f64::from(size.x) - 80.0) / w_mm).min((f64::from(size.y) - 50.0) / h_mm) as f32;
    let origin = rect.center() - vec2(w_mm as f32, h_mm as f32) * scale / 2.0;
    let map = move |x: f64, y: f64| origin + vec2(x as f32, y as f32) * scale;
    (painter, map, scale)
}

fn label(p: &egui::Painter, at: Pos2, align: Align2, text: &str, color: Color32) {
    p.text(at, align, text, FontId::proportional(13.0), color);
}

/// Sheet seen face on: load to the right, one column of holes `edge` in from the left end.
fn joint_sketch(ui: &mut egui::Ui, s: &DetailSpec) {
    let pal = theme::pal(ui.ctx());
    let j = &s.joint;
    let long = (j.edge_mm * 3.0).max(j.width_mm * 0.8);
    let (p, at, scale) = canvas(ui, long, j.width_mm);
    let line = Stroke::new(1.5_f32, pal.text);
    let outline = [
        at(0.0, 0.0),
        at(long, 0.0),
        at(long, j.width_mm),
        at(0.0, j.width_mm),
    ];
    for i in 0..4 {
        p.line_segment([outline[i], outline[(i + 1) % 4]], line);
    }
    let n = j.fasteners.max(1);
    let pitch = j.width_mm / f64::from(n);
    for i in 0..n {
        let c = at(j.edge_mm, pitch * (f64::from(i) + 0.5));
        p.circle_stroke(
            c,
            j.diameter_mm as f32 / 2.0 * scale,
            Stroke::new(1.5_f32, pal.accent),
        );
    }
    let y = j.width_mm;
    p.line_segment(
        [
            at(0.0, y) + vec2(0.0, 8.0),
            at(j.edge_mm, y) + vec2(0.0, 8.0),
        ],
        Stroke::new(1.0_f32, pal.dim),
    );
    label(
        &p,
        at(j.edge_mm / 2.0, y) + vec2(0.0, 10.0),
        Align2::CENTER_TOP,
        "e",
        pal.dim,
    );
    label(
        &p,
        at(0.0, y / 2.0) - vec2(8.0, 0.0),
        Align2::RIGHT_CENTER,
        "w",
        pal.dim,
    );
    let tip = at(long, y / 2.0);
    p.arrow(tip, vec2(30.0, 0.0), Stroke::new(1.5_f32, pal.warn));
    label(
        &p,
        tip + vec2(16.0, -6.0),
        Align2::CENTER_BOTTOM,
        "P",
        pal.warn,
    );
}

/// Male lug seen face on: rounded end to the right, load along it.
fn lug_sketch(ui: &mut egui::Ui, s: &DetailSpec) {
    let pal = theme::pal(ui.ctx());
    let g = &s.lug;
    let half = g.width_mm / 2.0;
    let centre = (g.edge_mm * 1.6).max(g.width_mm);
    let (p, at, scale) = canvas(ui, centre + g.edge_mm, g.width_mm);
    let line = Stroke::new(1.5_f32, pal.text);
    // Top edge, end arc of radius e about the hole (clipped to the width), bottom edge.
    let mut points = vec![at(0.0, 0.0)];
    for i in 0..=48 {
        let a = std::f64::consts::PI * (f64::from(i) / 48.0 - 0.5);
        let (x, y) = (g.edge_mm * a.cos(), half + g.edge_mm * a.sin());
        points.push(at(centre + x, y.clamp(0.0, g.width_mm)));
    }
    points.push(at(0.0, g.width_mm));
    points.push(at(0.0, 0.0));
    p.add(egui::Shape::line(points, line));
    let hole = at(centre, half);
    let radius = g.diameter_mm as f32 / 2.0 * scale;
    p.circle_stroke(hole, radius, Stroke::new(1.5_f32, pal.accent));
    label(
        &p,
        hole + vec2(0.0, radius + 4.0),
        Align2::CENTER_TOP,
        "D",
        pal.dim,
    );
    p.line_segment(
        [hole, at(centre + g.edge_mm, half)],
        Stroke::new(1.0_f32, pal.dim),
    );
    label(
        &p,
        at(centre + g.edge_mm * 0.75, half),
        Align2::CENTER_BOTTOM,
        "e",
        pal.dim,
    );
    label(
        &p,
        at(0.0, half) - vec2(8.0, 0.0),
        Align2::RIGHT_CENTER,
        "w",
        pal.dim,
    );
    let tip = at(centre + g.edge_mm, half);
    p.arrow(tip, vec2(30.0, 0.0), Stroke::new(1.5_f32, pal.warn));
    label(
        &p,
        tip + vec2(16.0, -6.0),
        Align2::CENTER_BOTTOM,
        "P",
        pal.warn,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wing_load_fills_each_check() {
        let mut s = DetailSpec::default();
        apply_wing_load(&mut s, 0, 400.0, 150.0);
        assert!((s.column.load_kn - 60.0).abs() < 1e-9);
        apply_wing_load(&mut s, 1, 400.0, 150.0);
        assert!((s.joint.load_kn - 400.0 * s.joint.width_mm / 1000.0).abs() < 1e-9);
        apply_wing_load(&mut s, 4, 400.0, 150.0);
        apply_wing_load(&mut s, 5, 400.0, 150.0);
        assert_eq!(
            (s.bond.load_n_mm, s.sandwich.compression_n_mm),
            (400.0, 400.0)
        );
    }

    #[test]
    fn every_check_has_a_result_and_an_explanation() {
        let s = DetailSpec::default();
        for i in 0..CHECKS.len() {
            assert!(!result_of(i, &s).unwrap().modes.is_empty());
            assert!(!explain(i).0.is_empty());
        }
        assert!((round3(34_688.0) - 34_700.0).abs() < 1e-6);
        // 2.5e-10 in/cycle with ksi sqrt(in) is what the crack check starts from.
        let us = units(UnitSystem::Imperial);
        assert!((s.crack.c * growth_factor(&us, s.crack.m) / 2.5e-10 - 1.0).abs() < 0.01);
    }
}
