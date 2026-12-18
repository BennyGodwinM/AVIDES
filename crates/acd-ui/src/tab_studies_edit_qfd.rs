//! The collapsible Inputs area of the QFD card on the Design studies tab: customer needs with
//! importance weights, engineering characteristics (unit, direction of improvement, target and
//! link text), the 0/1/3/9 relationship matrix as a click-to-cycle grid and the optional
//! correlation roof.
//!
//! The editing is done by pure helpers on [`QfdInputs`] that keep the relation and correlation
//! lists consistent when a need or characteristic is added, removed, renamed or moved, so the
//! table keeps passing its own `check()`.

use crate::tab_editor::editor::fields::{self, Rule, Spec, U};
use crate::tab_studies::Action;
use crate::tab_studies_edit::area;
use crate::{controls, theme};
use acd_core::qfd::{
    Characteristic, Correlation, Direction, Need, QfdInputs, Relation, MAX_CHARACTERISTICS,
    MAX_NEEDS,
};
use acd_core::units::UnitSystem;
use eframe::egui::{self, RichText, Ui};

const TOPIC: &str = "studies.qfd_inputs";

/// Default weight of a new need (mid-scale of the 1 to 5 convention, PLACEHOLDER).
const NEW_NEED_WEIGHT: f64 = 3.0;

// ---- pure helpers -----------------------------------------------------------------------------

fn unique(base: &str, taken: impl Iterator<Item = String> + Clone) -> String {
    (1u32..)
        .map(|n| format!("{base} {n}"))
        .find(|s| !taken.clone().any(|t| &t == s))
        .unwrap_or_default()
}

fn swap_with_neighbour<T>(v: &mut [T], i: usize, down: bool) -> bool {
    let j = if down { i + 1 } else { i.wrapping_sub(1) };
    if i >= v.len() || j >= v.len() {
        return false;
    }
    v.swap(i, j);
    true
}

pub fn need_add(q: &mut QfdInputs) -> bool {
    if q.need.len() >= MAX_NEEDS {
        return false;
    }
    let name = unique("Need", q.need.iter().map(|n| n.name.clone()));
    q.need.push(Need {
        name,
        weight: NEW_NEED_WEIGHT,
    });
    true
}

/// Remove need `i` with its matrix row. The last need is kept.
pub fn need_remove(q: &mut QfdInputs, i: usize) -> bool {
    if q.need.len() <= 1 || i >= q.need.len() {
        return false;
    }
    let gone = q.need.remove(i);
    q.relation.retain(|r| r.need != gone.name);
    true
}

/// Rename need `i`, following it in the relations; a name another need has is refused.
pub fn need_rename(q: &mut QfdInputs, i: usize, new: &str) -> bool {
    if i >= q.need.len() || q.need[i].name == new || q.need.iter().any(|n| n.name == new) {
        return false;
    }
    let old = std::mem::replace(&mut q.need[i].name, new.to_string());
    for r in &mut q.relation {
        if r.need == old {
            r.need = new.to_string();
        }
    }
    true
}

pub fn need_move(q: &mut QfdInputs, i: usize, down: bool) -> bool {
    swap_with_neighbour(&mut q.need, i, down)
}

pub fn characteristic_add(q: &mut QfdInputs) -> bool {
    if q.characteristic.len() >= MAX_CHARACTERISTICS {
        return false;
    }
    let name = unique(
        "Characteristic",
        q.characteristic.iter().map(|n| n.name.clone()),
    );
    q.characteristic.push(Characteristic {
        name,
        ..Characteristic::default()
    });
    true
}

/// Remove characteristic `j` with its matrix column and roof entries. The last one is kept.
pub fn characteristic_remove(q: &mut QfdInputs, j: usize) -> bool {
    if q.characteristic.len() <= 1 || j >= q.characteristic.len() {
        return false;
    }
    let gone = q.characteristic.remove(j);
    q.relation.retain(|r| r.characteristic != gone.name);
    q.correlation
        .retain(|c| c.a != gone.name && c.b != gone.name);
    true
}

/// Rename characteristic `j`, following it in relations and correlations; duplicates refused.
pub fn characteristic_rename(q: &mut QfdInputs, j: usize, new: &str) -> bool {
    if j >= q.characteristic.len()
        || q.characteristic[j].name == new
        || q.characteristic.iter().any(|n| n.name == new)
    {
        return false;
    }
    let old = std::mem::replace(&mut q.characteristic[j].name, new.to_string());
    for r in &mut q.relation {
        if r.characteristic == old {
            r.characteristic = new.to_string();
        }
    }
    for c in &mut q.correlation {
        if c.a == old {
            c.a = new.to_string();
        }
        if c.b == old {
            c.b = new.to_string();
        }
    }
    true
}

pub fn characteristic_move(q: &mut QfdInputs, j: usize, down: bool) -> bool {
    swap_with_neighbour(&mut q.characteristic, j, down)
}

/// Cell of the relationship matrix (0 when omitted).
pub fn relation_get(q: &QfdInputs, i: usize, j: usize) -> u32 {
    let (Some(n), Some(c)) = (q.need.get(i), q.characteristic.get(j)) else {
        return 0;
    };
    q.relation
        .iter()
        .find(|r| r.need == n.name && r.characteristic == c.name)
        .map_or(0, |r| r.value)
}

/// Set a cell to 0, 1, 3 or 9 (anything else is refused). Zero removes the entry.
pub fn relation_set(q: &mut QfdInputs, i: usize, j: usize, v: u32) -> bool {
    if !matches!(v, 0 | 1 | 3 | 9) || i >= q.need.len() || j >= q.characteristic.len() {
        return false;
    }
    let (n, c) = (q.need[i].name.clone(), q.characteristic[j].name.clone());
    let had = relation_get(q, i, j);
    if had == v {
        return false;
    }
    q.relation
        .retain(|r| !(r.need == n && r.characteristic == c));
    if v != 0 {
        q.relation.push(Relation {
            need: n,
            characteristic: c,
            value: v,
        });
    }
    true
}

/// Next value of the cycle 0, 1, 3, 9, 0 (`back` goes the other way).
pub fn relation_next(v: u32, back: bool) -> u32 {
    const ORDER: [u32; 4] = [0, 1, 3, 9];
    let k = ORDER.iter().position(|&x| x == v).unwrap_or(0);
    ORDER[if back { (k + 3) % 4 } else { (k + 1) % 4 }]
}

/// Roof cell between characteristics `i` and `j` (symmetric, 0 when omitted or `i == j`).
pub fn correlation_get(q: &QfdInputs, i: usize, j: usize) -> i32 {
    let (Some(a), Some(b)) = (q.characteristic.get(i), q.characteristic.get(j)) else {
        return 0;
    };
    q.correlation
        .iter()
        .find(|c| (c.a == a.name && c.b == b.name) || (c.a == b.name && c.b == a.name))
        .map_or(0, |c| c.value)
}

/// Set a roof cell to 0, -2, -1, 1 or 2. Zero removes the entry; one entry per pair.
pub fn correlation_set(q: &mut QfdInputs, i: usize, j: usize, v: i32) -> bool {
    if i == j
        || !(-2..=2).contains(&v)
        || i >= q.characteristic.len()
        || j >= q.characteristic.len()
    {
        return false;
    }
    let (a, b) = (
        q.characteristic[i].name.clone(),
        q.characteristic[j].name.clone(),
    );
    let had = correlation_get(q, i, j);
    if had == v {
        return false;
    }
    q.correlation
        .retain(|c| !((c.a == a && c.b == b) || (c.a == b && c.b == a)));
    if v != 0 {
        q.correlation.push(Correlation { a, b, value: v });
    }
    true
}

/// Next roof value: none, +1, +2, -1, -2, none (`back` goes the other way).
pub fn correlation_next(v: i32, back: bool) -> i32 {
    const ORDER: [i32; 5] = [0, 1, 2, -1, -2];
    let k = ORDER.iter().position(|&x| x == v).unwrap_or(0);
    ORDER[if back { (k + 4) % 5 } else { (k + 1) % 5 }]
}

fn relation_text(v: u32) -> String {
    if v == 0 {
        "\u{b7}".into()
    } else {
        v.to_string()
    }
}

fn correlation_text(v: i32) -> &'static str {
    match v {
        2 => "++",
        1 => "+",
        -1 => "-",
        -2 => "--",
        _ => "\u{b7}",
    }
}

// ---- UI ---------------------------------------------------------------------------------------

enum Op {
    NeedAdd,
    NeedRemove(usize),
    NeedMove(usize, bool),
    NeedRename(usize, String),
    CharAdd,
    CharRemove(usize),
    CharMove(usize, bool),
    CharRename(usize, String),
}

fn apply_op(q: &mut QfdInputs, op: Op) -> bool {
    match op {
        Op::NeedAdd => need_add(q),
        Op::NeedRemove(i) => need_remove(q, i),
        Op::NeedMove(i, d) => need_move(q, i, d),
        Op::NeedRename(i, n) => need_rename(q, i, &n),
        Op::CharAdd => characteristic_add(q),
        Op::CharRemove(j) => characteristic_remove(q, j),
        Op::CharMove(j, d) => characteristic_move(q, j, d),
        Op::CharRename(j, n) => characteristic_rename(q, j, &n),
    }
}

fn name_width(ui: &Ui) -> f32 {
    ui.spacing().interact_size.x * 4.0
}

fn move_buttons(ui: &mut Ui, can_remove: bool) -> (bool, bool, bool) {
    let up = controls::button(ui, "Up", controls::Kind::Ghost).clicked();
    let down = controls::button(ui, "Down", controls::Kind::Ghost).clicked();
    let rm = ui.add_enabled_ui(can_remove, |ui| {
        controls::button(ui, "Remove", controls::Kind::Danger)
    });
    (up, down, rm.inner.clicked())
}

/// A square matrix cell button; returns (forward click, backward click).
fn cell(ui: &mut Ui, text: &str, fill: egui::Color32, tip: String, enabled: bool) -> (bool, bool) {
    let p = theme::pal(ui.ctx());
    let size = egui::Vec2::splat(ui.spacing().interact_size.y);
    let b = egui::Button::new(RichText::new(text).strong().color(p.text))
        .fill(fill)
        .stroke(egui::Stroke::new(1.0_f32, p.border))
        .min_size(size);
    let r = ui.add_enabled(enabled, b).on_hover_text(tip);
    (r.clicked(), r.secondary_clicked())
}

/// The Inputs area of the QFD card. Returns the edit action when something changed.
#[allow(clippy::needless_range_loop)] // the index also names the row in edit paths and ops
pub fn qfd_inputs(ui: &mut Ui, units: UnitSystem, inp: &QfdInputs) -> Option<Action> {
    let mut q = inp.clone();
    let ch = area(
        ui,
        "Inputs",
        TOPIC,
        "Customer needs, engineering characteristics, the 0/1/3/9 relationship matrix and the correlation roof. Edits re-rank the characteristics below; save the project to keep them. Weights and every cell are PLACEHOLDER judgements.",
        units,
        || inp.check(),
        |ui, cx| {
            let mut ch = false;
            let mut ops: Vec<Op> = Vec::new();
            theme::card_title(ui, "Customer needs");
            let nn = q.need.len();
            egui::Grid::new("ed_qfd_needs").spacing([8.0, 4.0]).show(ui, |ui| {
                for h in ["#", "Name", "Weight", "", "", ""] {
                    ui.label(RichText::new(h).small().weak());
                }
                ui.end_row();
                for i in 0..nn {
                    ui.label(RichText::new(format!("{}", i + 1)).strong());
                    let mut n = q.need[i].name.clone();
                    if controls::text_field(ui, &mut n, name_width(ui) * 2.2, controls::FieldState::Normal)
                        .changed()
                    {
                        ops.push(Op::NeedRename(i, n));
                    }
                    ch |= fields::num(
                        ui,
                        cx,
                        &format!("/qfd/need/{i}/weight"),
                        &mut q.need[i].weight,
                        Spec::new(U::None, Rule::Pos),
                    );
                    let (up, down, rm) = move_buttons(ui, nn > 1);
                    if up {
                        ops.push(Op::NeedMove(i, false));
                    }
                    if down {
                        ops.push(Op::NeedMove(i, true));
                    }
                    if rm {
                        ops.push(Op::NeedRemove(i));
                    }
                    ui.end_row();
                }
            });
            if add_button(ui, "Add need", nn >= MAX_NEEDS, "At most 40 needs") {
                ops.push(Op::NeedAdd);
            }
            ui.add_space(6.0);
            theme::card_title(ui, "Engineering characteristics");
            let nc = q.characteristic.len();
            egui::ScrollArea::horizontal()
                .id_salt("ed_qfd_char_scroll")
                .show(ui, |ui| {
                    egui::Grid::new("ed_qfd_chars").spacing([8.0, 4.0]).show(ui, |ui| {
                        for h in ["#", "Name", "Unit", "Direction", "Target", "Maps to (link text)", "", "", ""] {
                            ui.label(RichText::new(h).small().weak());
                        }
                        ui.end_row();
                        for j in 0..nc {
                            ui.label(RichText::new(format!("{}", j + 1)).strong());
                            let mut n = q.characteristic[j].name.clone();
                            if controls::text_field(ui, &mut n, name_width(ui), controls::FieldState::Normal)
                                .changed()
                            {
                                ops.push(Op::CharRename(j, n));
                            }
                            let w = ui.spacing().interact_size.x;
                            let ch_ref = &mut q.characteristic[j];
                            ch |= controls::text_field(ui, &mut ch_ref.unit, w, controls::FieldState::Normal).changed();
                            let mut sel = match ch_ref.direction {
                                Direction::Maximize => 0,
                                Direction::Minimize => 1,
                                Direction::Target => 2,
                            };
                            if controls::segmented(ui, &mut sel, &["Max", "Min", "Target"]) {
                                ch_ref.direction = [Direction::Maximize, Direction::Minimize, Direction::Target][sel];
                                ch = true;
                            }
                            ch |= controls::text_field(ui, &mut ch_ref.target, w, controls::FieldState::Normal).changed();
                            ch |= controls::text_field(ui, &mut ch_ref.maps_to, name_width(ui) * 1.8, controls::FieldState::Normal).changed();
                            let (up, down, rm) = move_buttons(ui, nc > 1);
                            if up {
                                ops.push(Op::CharMove(j, false));
                            }
                            if down {
                                ops.push(Op::CharMove(j, true));
                            }
                            if rm {
                                ops.push(Op::CharRemove(j));
                            }
                            ui.end_row();
                        }
                    });
                });
            if add_button(ui, "Add characteristic", nc >= MAX_CHARACTERISTICS, "At most 40 characteristics") {
                ops.push(Op::CharAdd);
            }
            for op in ops {
                ch |= apply_op(&mut q, op);
            }
            ui.add_space(6.0);
            theme::card_title(ui, "Relationship matrix");
            ui.label(
                RichText::new("Click a cell to cycle none, 1 (weak), 3 (medium), 9 (strong); right-click goes back. Columns are the numbered characteristics above.")
                    .small()
                    .weak(),
            );
            ch |= matrix(ui, &mut q);
            ui.add_space(6.0);
            theme::card_title(ui, "Correlation roof");
            ui.label(
                RichText::new("Click to cycle none, + (positive), ++ (strong positive), - (negative), -- (strong negative). Negative pairs are listed as trade-off conflicts.")
                    .small()
                    .weak(),
            );
            ch |= roof(ui, &mut q);
            ch
        },
    );
    (ch && q != *inp).then(|| Action::EditQfd(Box::new(q)))
}

fn add_button(ui: &mut Ui, text: &str, full: bool, why: &str) -> bool {
    ui.add_enabled_ui(!full, |ui| {
        controls::button(ui, text, controls::Kind::Secondary)
    })
    .inner
    .on_disabled_hover_text(why)
    .clicked()
}

#[allow(clippy::needless_range_loop)] // the index also names the row in edit paths and ops
fn matrix(ui: &mut Ui, q: &mut QfdInputs) -> bool {
    let p = theme::pal(ui.ctx());
    let mut ch = false;
    let (nn, nc) = (q.need.len(), q.characteristic.len());
    egui::ScrollArea::horizontal()
        .id_salt("ed_qfd_matrix_scroll")
        .show(ui, |ui| {
            egui::Grid::new("ed_qfd_matrix")
                .spacing([3.0, 3.0])
                .show(ui, |ui| {
                    ui.label("");
                    for j in 0..nc {
                        ui.label(RichText::new(format!("{}", j + 1)).small().weak())
                            .on_hover_text(q.characteristic[j].name.clone());
                    }
                    ui.end_row();
                    for i in 0..nn {
                        ui.label(RichText::new(&q.need[i].name).small());
                        for j in 0..nc {
                            let v = relation_get(q, i, j);
                            let fill = match v {
                                1 => p.accent.gamma_multiply(0.25),
                                3 => p.accent.gamma_multiply(0.5),
                                9 => p.accent.gamma_multiply(0.85),
                                _ => p.card_hover,
                            };
                            let tip = format!(
                                "{} x {}: {}",
                                q.need[i].name,
                                q.characteristic[j].name,
                                match v {
                                    1 => "weak (1)",
                                    3 => "medium (3)",
                                    9 => "strong (9)",
                                    _ => "none",
                                }
                            );
                            let (fwd, back) = cell(ui, &relation_text(v), fill, tip, true);
                            if fwd {
                                ch |= relation_set(q, i, j, relation_next(v, false));
                            } else if back {
                                ch |= relation_set(q, i, j, relation_next(v, true));
                            }
                        }
                        ui.end_row();
                    }
                });
        });
    ch
}

#[allow(clippy::needless_range_loop)] // the index also names the row in edit paths and ops
fn roof(ui: &mut Ui, q: &mut QfdInputs) -> bool {
    let p = theme::pal(ui.ctx());
    let mut ch = false;
    let nc = q.characteristic.len();
    if nc < 2 {
        return false;
    }
    egui::ScrollArea::horizontal()
        .id_salt("ed_qfd_roof_scroll")
        .show(ui, |ui| {
            egui::Grid::new("ed_qfd_roof")
                .spacing([3.0, 3.0])
                .show(ui, |ui| {
                    ui.label("");
                    for j in 1..nc {
                        ui.label(RichText::new(format!("{}", j + 1)).small().weak())
                            .on_hover_text(q.characteristic[j].name.clone());
                    }
                    ui.end_row();
                    for i in 0..nc - 1 {
                        ui.label(
                            RichText::new(format!("{}  {}", i + 1, q.characteristic[i].name))
                                .small(),
                        );
                        for j in 1..nc {
                            if j <= i {
                                ui.label("");
                                continue;
                            }
                            let v = correlation_get(q, i, j);
                            let fill = match v {
                                2 => p.good.gamma_multiply(0.7),
                                1 => p.good.gamma_multiply(0.35),
                                -1 => p.bad.gamma_multiply(0.35),
                                -2 => p.bad.gamma_multiply(0.7),
                                _ => p.card_hover,
                            };
                            let tip = format!(
                                "{} and {}: {}",
                                q.characteristic[i].name,
                                q.characteristic[j].name,
                                correlation_text(v)
                            );
                            let (fwd, back) = cell(ui, correlation_text(v), fill, tip, true);
                            if fwd {
                                ch |= correlation_set(q, i, j, correlation_next(v, false));
                            } else if back {
                                ch |= correlation_set(q, i, j, correlation_next(v, true));
                            }
                        }
                        ui.end_row();
                    }
                });
        });
    ch
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tab_studies::{apply, starter_qfd};
    use acd_core::Project;

    fn ok(q: &QfdInputs) {
        q.check().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test]
    fn unedited_example_report_unchanged() {
        let a = starter_qfd();
        let mut b = a.clone();
        assert!(!need_move(&mut b, 0, false));
        assert!(!relation_set(&mut b, 0, 1, 0));
        assert!(!relation_set(&mut b, 0, 0, 9)); // already 9
        assert_eq!(a, b);
        assert_eq!(
            acd_core::qfd::analyse(&a).unwrap(),
            acd_core::qfd::analyse(&b).unwrap()
        );
    }

    #[test]
    fn add_remove_keep_matrix_consistent() {
        let mut q = starter_qfd();
        assert!(need_add(&mut q) && characteristic_add(&mut q));
        ok(&q);
        let (n0, c0) = (q.need.len(), q.characteristic.len());
        let nrel = q.relation.len();
        // Remove the first need: its relations go, the others stay valid.
        let first = q.need[0].name.clone();
        let dropped = q.relation.iter().filter(|r| r.need == first).count();
        assert!(need_remove(&mut q, 0));
        assert_eq!(q.need.len(), n0 - 1);
        assert_eq!(q.relation.len(), nrel - dropped);
        ok(&q);
        // Remove the first characteristic: its column and roof entries go.
        let name = q.characteristic[0].name.clone();
        assert!(characteristic_remove(&mut q, 0));
        assert_eq!(q.characteristic.len(), c0 - 1);
        assert!(q.relation.iter().all(|r| r.characteristic != name));
        assert!(q.correlation.iter().all(|c| c.a != name && c.b != name));
        ok(&q);
        // The report is still computable and has one row per need and characteristic.
        let r = acd_core::qfd::analyse(&q).unwrap();
        assert_eq!(r.needs.len(), q.need.len());
        assert_eq!(r.characteristics.len(), q.characteristic.len());
        // Last items stay.
        let mut one = starter_qfd();
        one.need.truncate(1);
        one.characteristic.truncate(1);
        assert!(!need_remove(&mut one, 0) && !characteristic_remove(&mut one, 0));
        assert!(!need_remove(&mut one, 7));
    }

    #[test]
    fn rename_and_move_follow_references() {
        let mut q = starter_qfd();
        assert!(need_rename(&mut q, 0, "Range"));
        assert!(characteristic_rename(&mut q, 1, "Wing load"));
        ok(&q);
        assert!(q.relation.iter().any(|r| r.need == "Range"));
        assert!(q
            .correlation
            .iter()
            .any(|c| c.a == "Wing load" || c.b == "Wing load"));
        assert!(!need_rename(&mut q, 0, "Range") && !need_rename(&mut q, 1, "Range"));
        assert!(!characteristic_rename(&mut q, 0, "Wing load"));
        let before = acd_core::qfd::analyse(&q).unwrap();
        assert!(characteristic_move(&mut q, 0, true));
        assert!(need_move(&mut q, 1, false));
        ok(&q);
        let after = acd_core::qfd::analyse(&q).unwrap();
        // Importances follow the names, so the ranking by name is the same.
        let rank = |r: &acd_core::qfd::QfdReport| {
            let mut v: Vec<(String, usize)> = r
                .characteristics
                .iter()
                .map(|c| (c.name.clone(), c.rank))
                .collect();
            v.sort();
            v
        };
        assert_eq!(rank(&before), rank(&after));
    }

    #[test]
    fn cells_cycle_and_stay_valid() {
        let mut q = starter_qfd();
        let mut v = 0;
        let mut seen = vec![];
        for _ in 0..4 {
            v = relation_next(v, false);
            seen.push(v);
        }
        assert_eq!(seen, [1, 3, 9, 0]);
        assert_eq!(relation_next(0, true), 9);
        assert!(relation_set(&mut q, 4, 0, 3));
        assert_eq!(relation_get(&q, 4, 0), 3);
        assert!(relation_set(&mut q, 4, 0, 0));
        assert_eq!(relation_get(&q, 4, 0), 0);
        assert!(!relation_set(&mut q, 4, 0, 5) && !relation_set(&mut q, 99, 0, 1));
        // Roof: symmetric, one entry per pair.
        assert!(correlation_set(&mut q, 4, 0, -2));
        assert_eq!(correlation_get(&q, 0, 4), -2);
        assert!(correlation_set(&mut q, 0, 4, 1));
        assert_eq!(
            q.correlation
                .iter()
                .filter(
                    |c| (c.a == q.characteristic[0].name && c.b == q.characteristic[4].name)
                        || (c.b == q.characteristic[0].name && c.a == q.characteristic[4].name)
                )
                .count(),
            1
        );
        assert!(!correlation_set(&mut q, 1, 1, 1));
        assert_eq!(correlation_next(2, false), -1);
        assert_eq!(correlation_next(-2, false), 0);
        assert_eq!(correlation_next(0, true), -2);
        ok(&q);
    }

    #[test]
    fn edited_table_round_trips_through_toml() {
        let text = include_str!("../../../examples/qfd_light.toml");
        let mut p = Project::from_toml(text).unwrap();
        let before = acd_core::qfd::analyse(p.qfd.as_ref().unwrap()).unwrap();
        let mut q = starter_qfd();
        q.need[1].weight = 5.0;
        assert!(relation_set(&mut q, 1, 3, 9));
        assert!(characteristic_add(&mut q));
        q.characteristic[5].unit = "kg".into();
        q.characteristic[5].direction = Direction::Target;
        assert!(correlation_set(&mut q, 5, 0, 2));
        apply(&mut p, Action::EditQfd(Box::new(q.clone())));
        let back = Project::from_toml(&toml::to_string(&p).unwrap()).unwrap();
        assert_eq!(back.qfd.as_ref(), Some(&q));
        ok(&q);
        let after = acd_core::qfd::analyse(&q).unwrap();
        assert_ne!(before.characteristics, after.characteristics);
    }
}
