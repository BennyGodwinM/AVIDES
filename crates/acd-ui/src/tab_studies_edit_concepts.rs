//! The collapsible Inputs area of the concepts card on the Design studies tab: functions and
//! options, the per-option Pugh scores against the datum, the criteria with their AHP pairwise
//! judgements (Saaty 1 to 9, reciprocals kept by storing each pair once), and the incompatible
//! option pairs.
//!
//! The editing itself is done by pure helpers on [`ConceptsInputs`] that keep every reference
//! (datum, scores, comparisons, incompatibilities) consistent when something is added, removed,
//! renamed or moved, so the table keeps passing its own `check()`; the egui code only draws and
//! queues operations.

use crate::tab_editor::editor::fields::{self, Rule, Spec, U};
use crate::tab_studies::Action;
use crate::tab_studies_edit::{area, form};
use crate::{controls, theme};
use acd_core::concepts::{
    Comparison, ConceptOption, ConceptsInputs, Criterion, Function, Incompatible, MAX_CRITERIA,
    MAX_FUNCTIONS, MAX_OPTIONS,
};
use acd_core::units::UnitSystem;
use eframe::egui::{self, Margin, RichText, Ui};

const TOPIC: &str = "studies.concepts_inputs";

/// The Saaty scale as "row is N times as important as column": 9 down to 1 and 1/2 to 1/9.
const SAATY: [f64; 17] = [
    9.0,
    8.0,
    7.0,
    6.0,
    5.0,
    4.0,
    3.0,
    2.0,
    1.0,
    1.0 / 2.0,
    1.0 / 3.0,
    1.0 / 4.0,
    1.0 / 5.0,
    1.0 / 6.0,
    1.0 / 7.0,
    1.0 / 8.0,
    1.0 / 9.0,
];

// ---- pure helpers -----------------------------------------------------------------------------

/// "Base N" with the smallest N not yet in `taken`.
pub fn unique_name<'a>(base: &str, taken: impl Iterator<Item = &'a str> + Clone) -> String {
    (1u32..)
        .map(|n| format!("{base} {n}"))
        .find(|s| !taken.clone().any(|t| t == s))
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

/// Make the datum of function `f` explicit, so that removing or moving options cannot silently
/// change which one is the baseline (an omitted datum means the first option).
fn pin_datum(c: &mut ConceptsInputs, f: usize) {
    if let Some(fun) = c.function.get(f) {
        if let Some(o) = fun.option.first() {
            let (n, o) = (fun.name.clone(), o.name.clone());
            c.datum.entry(n).or_insert(o);
        }
    }
}

/// Index of the datum option of function `f`.
pub fn datum_index(c: &ConceptsInputs, f: usize) -> usize {
    let fun = &c.function[f];
    c.datum
        .get(&fun.name)
        .and_then(|d| fun.option.iter().position(|o| &o.name == d))
        .unwrap_or(0)
}

pub fn function_add(c: &mut ConceptsInputs) -> bool {
    if c.function.len() >= MAX_FUNCTIONS {
        return false;
    }
    let name = unique_name("Function", c.function.iter().map(|f| f.name.as_str()));
    c.function.push(Function {
        name,
        option: vec![ConceptOption {
            name: "Option 1".into(),
            ..ConceptOption::default()
        }],
    });
    true
}

/// Remove function `f` with its datum entry and every incompatibility that names it. The last
/// function is kept (the table needs one).
pub fn function_remove(c: &mut ConceptsInputs, f: usize) -> bool {
    if c.function.len() <= 1 || f >= c.function.len() {
        return false;
    }
    let gone = c.function.remove(f);
    c.datum.remove(&gone.name);
    c.incompatible
        .retain(|x| x.function_a != gone.name && x.function_b != gone.name);
    true
}

/// Rename function `f`, following it in the datum and the incompatibilities. A name another
/// function already has is refused (the references would become ambiguous).
pub fn function_rename(c: &mut ConceptsInputs, f: usize, new: &str) -> bool {
    if f >= c.function.len()
        || c.function[f].name == new
        || c.function.iter().any(|g| g.name == new)
    {
        return false;
    }
    let old = std::mem::replace(&mut c.function[f].name, new.to_string());
    if let Some(d) = c.datum.remove(&old) {
        c.datum.insert(new.to_string(), d);
    }
    for x in &mut c.incompatible {
        if x.function_a == old {
            x.function_a = new.to_string();
        }
        if x.function_b == old {
            x.function_b = new.to_string();
        }
    }
    true
}

pub fn function_move(c: &mut ConceptsInputs, f: usize, down: bool) -> bool {
    swap_with_neighbour(&mut c.function, f, down)
}

pub fn option_add(c: &mut ConceptsInputs, f: usize) -> bool {
    let Some(fun) = c.function.get_mut(f) else {
        return false;
    };
    if fun.option.len() >= MAX_OPTIONS {
        return false;
    }
    let name = unique_name("Option", fun.option.iter().map(|o| o.name.as_str()));
    fun.option.push(ConceptOption {
        name,
        ..ConceptOption::default()
    });
    true
}

/// Remove option `o` of function `f`, with the incompatibilities that name it. The last option
/// of a function is kept. Removing the datum option makes the first remaining one the datum.
pub fn option_remove(c: &mut ConceptsInputs, f: usize, o: usize) -> bool {
    if f >= c.function.len() || c.function[f].option.len() <= 1 || o >= c.function[f].option.len() {
        return false;
    }
    pin_datum(c, f);
    let fname = c.function[f].name.clone();
    let gone = c.function[f].option.remove(o);
    if c.datum.get(&fname) == Some(&gone.name) {
        c.datum.remove(&fname);
    }
    c.incompatible.retain(|x| {
        !(x.function_a == fname && x.option_a == gone.name
            || x.function_b == fname && x.option_b == gone.name)
    });
    true
}

/// Rename an option, following it in the datum and the incompatibilities; a name another option
/// of the same function has is refused.
pub fn option_rename(c: &mut ConceptsInputs, f: usize, o: usize, new: &str) -> bool {
    let Some(fun) = c.function.get(f) else {
        return false;
    };
    if o >= fun.option.len()
        || fun.option[o].name == new
        || fun.option.iter().any(|p| p.name == new)
    {
        return false;
    }
    let fname = fun.name.clone();
    let old = std::mem::replace(&mut c.function[f].option[o].name, new.to_string());
    if let Some(d) = c.datum.get_mut(&fname) {
        if *d == old {
            *d = new.to_string();
        }
    }
    for x in &mut c.incompatible {
        if x.function_a == fname && x.option_a == old {
            x.option_a = new.to_string();
        }
        if x.function_b == fname && x.option_b == old {
            x.option_b = new.to_string();
        }
    }
    true
}

/// Reorder options. The datum is pinned first so the baseline does not change.
pub fn option_move(c: &mut ConceptsInputs, f: usize, o: usize, down: bool) -> bool {
    pin_datum(c, f);
    match c.function.get_mut(f) {
        Some(fun) => swap_with_neighbour(&mut fun.option, o, down),
        None => false,
    }
}

pub fn set_datum(c: &mut ConceptsInputs, f: usize, o: usize) -> bool {
    let Some(name) = c
        .function
        .get(f)
        .and_then(|g| g.option.get(o))
        .map(|p| p.name.clone())
    else {
        return false;
    };
    let fname = c.function[f].name.clone();
    c.datum.insert(fname, name).as_deref() != c.function[f].option.get(o).map(|p| p.name.as_str())
}

/// Set a Pugh score, clamped to -2..2 and rounded to 0.01. Zero is stored as "omitted".
pub fn set_score(c: &mut ConceptsInputs, f: usize, o: usize, criterion: &str, v: f64) -> bool {
    let Some(opt) = c.function.get_mut(f).and_then(|g| g.option.get_mut(o)) else {
        return false;
    };
    let v = ((v.clamp(-2.0, 2.0)) * 100.0).round() / 100.0;
    if v == 0.0 {
        opt.scores.remove(criterion).is_some()
    } else {
        opt.scores.insert(criterion.to_string(), v) != Some(v)
    }
}

pub fn score(c: &ConceptsInputs, f: usize, o: usize, criterion: &str) -> f64 {
    c.function[f].option[o]
        .scores
        .get(criterion)
        .copied()
        .unwrap_or(0.0)
}

/// Add a criterion. With AHP on, the new criterion is compared with every other at 1 (equal).
pub fn criterion_add(c: &mut ConceptsInputs) -> bool {
    if c.criterion.len() >= MAX_CRITERIA {
        return false;
    }
    let name = unique_name("criterion", c.criterion.iter().map(|x| x.name.as_str()));
    if !c.compare.is_empty() {
        for x in &c.criterion {
            c.compare.push(Comparison {
                a: x.name.clone(),
                b: name.clone(),
                value: 1.0,
            });
        }
    }
    c.criterion.push(Criterion { name, weight: 1.0 });
    true
}

/// Remove criterion `i` with its scores and comparisons. The last criterion is kept.
pub fn criterion_remove(c: &mut ConceptsInputs, i: usize) -> bool {
    if c.criterion.len() <= 1 || i >= c.criterion.len() {
        return false;
    }
    let gone = c.criterion.remove(i);
    for f in &mut c.function {
        for o in &mut f.option {
            o.scores.remove(&gone.name);
        }
    }
    c.compare.retain(|x| x.a != gone.name && x.b != gone.name);
    true
}

/// Rename criterion `i`, following it in the scores and comparisons; a duplicate is refused.
pub fn criterion_rename(c: &mut ConceptsInputs, i: usize, new: &str) -> bool {
    if i >= c.criterion.len()
        || c.criterion[i].name == new
        || c.criterion.iter().any(|x| x.name == new)
    {
        return false;
    }
    let old = std::mem::replace(&mut c.criterion[i].name, new.to_string());
    for f in &mut c.function {
        for o in &mut f.option {
            if let Some(v) = o.scores.remove(&old) {
                o.scores.insert(new.to_string(), v);
            }
        }
    }
    for x in &mut c.compare {
        if x.a == old {
            x.a = new.to_string();
        }
        if x.b == old {
            x.b = new.to_string();
        }
    }
    true
}

/// Switch AHP on (every pair compared at 1, equal importance) or off (criterion weights are
/// used instead).
pub fn ahp_set(c: &mut ConceptsInputs, on: bool) {
    c.compare.clear();
    if on {
        for i in 0..c.criterion.len() {
            for j in i + 1..c.criterion.len() {
                c.compare.push(Comparison {
                    a: c.criterion[i].name.clone(),
                    b: c.criterion[j].name.clone(),
                    value: 1.0,
                });
            }
        }
    }
}

/// How many times more important criterion `i` is than `j`; `None` when the pair is not given.
/// Either storage order works: the reciprocal is derived, so the matrix stays consistent.
pub fn compare_get(c: &ConceptsInputs, i: usize, j: usize) -> Option<f64> {
    let (a, b) = (&c.criterion.get(i)?.name, &c.criterion.get(j)?.name);
    c.compare.iter().find_map(|x| {
        if &x.a == a && &x.b == b {
            Some(x.value)
        } else if &x.a == b && &x.b == a {
            Some(1.0 / x.value)
        } else {
            None
        }
    })
}

/// Set "criterion `i` is `v` times as important as `j`" (1/9 to 9), keeping one entry per pair.
pub fn compare_set(c: &mut ConceptsInputs, i: usize, j: usize, v: f64) -> bool {
    if i == j || i >= c.criterion.len() || j >= c.criterion.len() {
        return false;
    }
    let v = v.clamp(1.0 / 9.0, 9.0);
    let (a, b) = (c.criterion[i].name.clone(), c.criterion[j].name.clone());
    for x in &mut c.compare {
        if x.a == a && x.b == b {
            x.value = v;
            return true;
        }
        if x.a == b && x.b == a {
            x.value = 1.0 / v;
            return true;
        }
    }
    c.compare.push(Comparison { a, b, value: v });
    true
}

/// Add an incompatible pair between the second options (or the first) of the first two
/// functions; needs two functions.
pub fn incompatible_add(c: &mut ConceptsInputs) -> bool {
    if c.function.len() < 2 {
        return false;
    }
    let pick = |f: &Function| f.option.get(1).or(f.option.first()).map(|o| o.name.clone());
    let (Some(oa), Some(ob)) = (pick(&c.function[0]), pick(&c.function[1])) else {
        return false;
    };
    c.incompatible.push(Incompatible {
        function_a: c.function[0].name.clone(),
        option_a: oa,
        function_b: c.function[1].name.clone(),
        option_b: ob,
    });
    true
}

/// Text of a Saaty value: "3", "1/3", or two decimals for the in-between judgements of a file.
pub fn saaty_text(v: f64) -> String {
    let near = |x: f64| (x - x.round()).abs() < 1e-6;
    if v >= 1.0 - 1e-9 {
        if near(v) {
            format!("{}", v.round())
        } else {
            format!("{v:.2}")
        }
    } else if near(1.0 / v) {
        format!("1/{}", (1.0 / v).round())
    } else {
        format!("{v:.2}")
    }
}

fn score_text(v: f64) -> String {
    if v == 0.0 {
        "0".into()
    } else {
        let t = format!("{v:+.2}");
        t.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

// ---- UI ---------------------------------------------------------------------------------------

enum Op {
    FnAdd,
    FnRemove(usize),
    FnMove(usize, bool),
    FnRename(usize, String),
    OptAdd(usize),
    OptRemove(usize, usize),
    OptMove(usize, usize, bool),
    OptRename(usize, usize, String),
    Datum(usize, usize),
}

fn apply_op(c: &mut ConceptsInputs, op: Op) -> bool {
    match op {
        Op::FnAdd => function_add(c),
        Op::FnRemove(f) => function_remove(c, f),
        Op::FnMove(f, d) => function_move(c, f, d),
        Op::FnRename(f, n) => function_rename(c, f, &n),
        Op::OptAdd(f) => option_add(c, f),
        Op::OptRemove(f, o) => option_remove(c, f, o),
        Op::OptMove(f, o, d) => option_move(c, f, o, d),
        Op::OptRename(f, o, n) => option_rename(c, f, o, &n),
        Op::Datum(f, o) => set_datum(c, f, o),
    }
}

/// Width of a name field, derived from the control height rather than a pixel count.
fn name_width(ui: &Ui) -> f32 {
    ui.spacing().interact_size.x * 3.0
}

fn score_cell(ui: &mut Ui, v: &mut f64) -> bool {
    controls::underlined(ui, |ui| {
        ui.add(
            egui::DragValue::new(v)
                .range(-2.0..=2.0)
                .speed(0.02)
                .custom_formatter(|x, _| score_text(x))
                .custom_parser(|s| s.trim().trim_start_matches('+').parse::<f64>().ok()),
        )
    })
    .changed()
}

fn small_buttons(ui: &mut Ui, can_remove: bool) -> (bool, bool, bool) {
    let up = controls::button(ui, "Up", controls::Kind::Ghost).clicked();
    let down = controls::button(ui, "Down", controls::Kind::Ghost).clicked();
    let rm = ui.add_enabled_ui(can_remove, |ui| {
        controls::button(ui, "Remove", controls::Kind::Danger)
    });
    (up, down, rm.inner.clicked())
}

/// The Inputs area of the concepts card. Returns the edit action when something changed.
pub fn concepts_inputs(ui: &mut Ui, units: UnitSystem, inp: &ConceptsInputs) -> Option<Action> {
    let mut c = inp.clone();
    let ch = area(
        ui,
        "Inputs",
        TOPIC,
        "Functions, options, criteria, AHP judgements, per-option scores against the datum and incompatible pairs. Edits re-rank the concepts below; save the project to keep them. Every score and judgement is a PLACEHOLDER.",
        units,
        || inp.check(),
        |ui, cx| {
            let mut ch = false;
            form(ui, "ed_cn_general", |ui| {
                ch |= fields::row(ui, "Concept cap (max_concepts)", TOPIC, |ui| {
                    let mut on = c.max_concepts.is_some();
                    let mut r = false;
                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(&mut on, "")
                            .on_hover_text("Override the default cap of 500 enumerated concepts")
                            .changed()
                        {
                            c.max_concepts = on.then_some(500);
                            r = true;
                        }
                        match &mut c.max_concepts {
                            Some(n) => r |= fields::count(ui, cx, "/concepts/max_concepts", n, 1, 10_000),
                            None => {
                                ui.label(RichText::new("auto (500)").weak());
                            }
                        }
                    });
                    r
                });
            });
            ui.add_space(6.0);
            theme::card_title(ui, "Functions, options and scores against the datum");
            ch |= functions_editor(ui, &mut c);
            ui.add_space(6.0);
            theme::card_title(ui, "Criteria and AHP judgements");
            ch |= criteria_editor(ui, cx, &mut c);
            ui.add_space(6.0);
            theme::card_title(ui, "Incompatible options");
            ch |= incompatible_editor(ui, &mut c);
            ch
        },
    );
    (ch && c != *inp).then(|| Action::EditConcepts(Box::new(c)))
}

fn functions_editor(ui: &mut Ui, c: &mut ConceptsInputs) -> bool {
    let mut ops: Vec<Op> = Vec::new();
    let mut ch = false;
    let crit: Vec<String> = c.criterion.iter().map(|x| x.name.clone()).collect();
    let nf = c.function.len();
    for fi in 0..nf {
        ui.add_space(2.0);
        theme::card_frame(ui.ctx())
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Function {}", fi + 1)).strong());
                    let mut n = c.function[fi].name.clone();
                    if controls::text_field(
                        ui,
                        &mut n,
                        name_width(ui),
                        controls::FieldState::Normal,
                    )
                    .changed()
                    {
                        ops.push(Op::FnRename(fi, n));
                    }
                    let (up, down, rm) = small_buttons(ui, nf > 1);
                    if up {
                        ops.push(Op::FnMove(fi, false));
                    }
                    if down {
                        ops.push(Op::FnMove(fi, true));
                    }
                    if rm {
                        ops.push(Op::FnRemove(fi));
                    }
                });
                let no = c.function[fi].option.len();
                let datum = datum_index(c, fi);
                egui::ScrollArea::horizontal()
                    .id_salt(("ed_cn_scroll", fi))
                    .show(ui, |ui| {
                        egui::Grid::new(("ed_cn_opts", fi))
                            .spacing([10.0, 4.0])
                            .show(ui, |ui| {
                                ui.label(RichText::new("Datum").small().weak());
                                ui.label(RichText::new("Option").small().weak());
                                for k in &crit {
                                    ui.label(RichText::new(k).small().weak());
                                }
                                ui.end_row();
                                for oi in 0..no {
                                    if ui
                                        .radio(datum == oi, "")
                                        .on_hover_text(
                                            "Datum: the baseline every concept is scored against",
                                        )
                                        .clicked()
                                    {
                                        ops.push(Op::Datum(fi, oi));
                                    }
                                    let mut n = c.function[fi].option[oi].name.clone();
                                    if controls::text_field(
                                        ui,
                                        &mut n,
                                        name_width(ui),
                                        controls::FieldState::Normal,
                                    )
                                    .changed()
                                    {
                                        ops.push(Op::OptRename(fi, oi, n));
                                    }
                                    for k in &crit {
                                        let mut v = score(c, fi, oi, k);
                                        if score_cell(ui, &mut v) {
                                            ch |= set_score(c, fi, oi, k, v);
                                        }
                                    }
                                    ui.horizontal(|ui| {
                                        let (up, down, rm) = small_buttons(ui, no > 1);
                                        if up {
                                            ops.push(Op::OptMove(fi, oi, false));
                                        }
                                        if down {
                                            ops.push(Op::OptMove(fi, oi, true));
                                        }
                                        if rm {
                                            ops.push(Op::OptRemove(fi, oi));
                                        }
                                    });
                                    ui.end_row();
                                }
                            });
                    });
                let full = no >= MAX_OPTIONS;
                if ui
                    .add_enabled_ui(!full, |ui| {
                        controls::button(ui, "Add option", controls::Kind::Secondary)
                    })
                    .inner
                    .on_disabled_hover_text("A function has at most 12 options")
                    .clicked()
                {
                    ops.push(Op::OptAdd(fi));
                }
            });
    }
    ui.add_space(4.0);
    let full = nf >= MAX_FUNCTIONS;
    if ui
        .add_enabled_ui(!full, |ui| {
            controls::button(ui, "Add function", controls::Kind::Secondary)
        })
        .inner
        .on_disabled_hover_text("At most 12 functions")
        .clicked()
    {
        ops.push(Op::FnAdd);
    }
    for op in ops {
        ch |= apply_op(c, op);
    }
    ch
}

#[allow(clippy::needless_range_loop)] // the index also names the row in edit paths and ops
fn criteria_editor(ui: &mut Ui, cx: &fields::Cx, c: &mut ConceptsInputs) -> bool {
    let mut ch = false;
    let ahp = !c.compare.is_empty();
    form(ui, "ed_cn_ahp_toggle", |ui| {
        ch |= fields::row(ui, "Pairwise comparisons (AHP)", TOPIC, |ui| {
            let mut on = ahp;
            let r = ui
                .add_enabled_ui(c.criterion.len() >= 2, |ui| {
                    ui.checkbox(&mut on, "")
                        .on_hover_text("On: weights from the Saaty comparisons below. Off: the weight of each criterion is used.")
                })
                .inner
                .changed();
            if r {
                ahp_set(c, on);
            }
            r
        });
    });
    let mut rename: Vec<(usize, String)> = Vec::new();
    let mut remove: Option<usize> = None;
    let n = c.criterion.len();
    egui::Grid::new("ed_cn_criteria")
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            for i in 0..n {
                ui.label(RichText::new(format!("{}", i + 1)).weak());
                let mut name = c.criterion[i].name.clone();
                if controls::text_field(ui, &mut name, name_width(ui), controls::FieldState::Normal)
                    .changed()
                {
                    rename.push((i, name));
                }
                if !ahp {
                    ch |= fields::num(
                        ui,
                        cx,
                        &format!("/concepts/criterion/{i}/weight"),
                        &mut c.criterion[i].weight,
                        Spec::new(U::None, Rule::Pos),
                    );
                }
                let rm = ui.add_enabled_ui(n > 1, |ui| {
                    controls::button(ui, "Remove", controls::Kind::Danger)
                });
                if rm
                    .inner
                    .on_disabled_hover_text("At least one criterion is required")
                    .clicked()
                {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
    for (i, name) in rename {
        ch |= criterion_rename(c, i, &name);
    }
    if let Some(i) = remove {
        ch |= criterion_remove(c, i);
    }
    ui.add_space(2.0);
    let full = c.criterion.len() >= MAX_CRITERIA;
    if ui
        .add_enabled_ui(!full, |ui| {
            controls::button(ui, "Add criterion", controls::Kind::Secondary)
        })
        .inner
        .on_disabled_hover_text("At most 10 criteria")
        .clicked()
    {
        ch |= criterion_add(c);
    }
    if !c.compare.is_empty() {
        ui.add_space(4.0);
        ui.label(
            RichText::new("Row criterion is N times as important as the column criterion (Saaty 1 to 9; 1/N is the reverse). The lower triangle is the reciprocal.")
                .small()
                .weak(),
        );
        ch |= ahp_matrix(ui, c);
    }
    ch
}

fn ahp_matrix(ui: &mut Ui, c: &mut ConceptsInputs) -> bool {
    let mut ch = false;
    let names: Vec<String> = c.criterion.iter().map(|x| x.name.clone()).collect();
    let n = names.len();
    egui::ScrollArea::horizontal()
        .id_salt("ed_cn_ahp_scroll")
        .show(ui, |ui| {
            egui::Grid::new("ed_cn_ahp")
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    ui.label("");
                    for k in &names {
                        ui.label(RichText::new(k).small().weak());
                    }
                    ui.end_row();
                    for i in 0..n {
                        ui.label(RichText::new(&names[i]).small().weak());
                        for j in 0..n {
                            let v = compare_get(c, i, j).unwrap_or(1.0);
                            if i == j {
                                ui.label(RichText::new("1").weak());
                            } else if j < i {
                                ui.label(RichText::new(saaty_text(v)).weak());
                            } else {
                                let mut pick = None;
                                let r = egui::ComboBox::from_id_salt(("ed_cn_cmp", i, j))
                                    .selected_text(saaty_text(v))
                                    .width(ui.spacing().interact_size.x)
                                    .show_ui(ui, |ui| {
                                        for s in SAATY {
                                            if ui
                                                .selectable_label(
                                                    (s - v).abs() < 1e-6,
                                                    saaty_text(s),
                                                )
                                                .clicked()
                                            {
                                                pick = Some(s);
                                            }
                                        }
                                    });
                                r.response.on_hover_text(format!(
                                    "{} is {} times as important as {}",
                                    names[i],
                                    saaty_text(v),
                                    names[j]
                                ));
                                if let Some(s) = pick {
                                    ch |= compare_set(c, i, j, s);
                                }
                            }
                        }
                        ui.end_row();
                    }
                });
        });
    ch
}

fn name_combo(ui: &mut Ui, id: impl std::hash::Hash, cur: &mut String, items: &[String]) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id)
        .selected_text(cur.as_str())
        .show_ui(ui, |ui| {
            for it in items {
                if ui.selectable_label(cur == it, it).clicked() && cur != it {
                    *cur = it.clone();
                    changed = true;
                }
            }
        });
    changed
}

fn incompatible_editor(ui: &mut Ui, c: &mut ConceptsInputs) -> bool {
    let mut ch = false;
    let fnames: Vec<String> = c.function.iter().map(|f| f.name.clone()).collect();
    let opts = |c: &ConceptsInputs, f: &str| -> Vec<String> {
        c.function
            .iter()
            .find(|g| g.name == f)
            .map(|g| g.option.iter().map(|o| o.name.clone()).collect())
            .unwrap_or_default()
    };
    let mut remove = None;
    egui::Grid::new("ed_cn_incompat")
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            for i in 0..c.incompatible.len() {
                let old = c.incompatible[i].clone();
                let mut x = old.clone();
                if name_combo(ui, ("ed_cn_ia", i), &mut x.function_a, &fnames) {
                    x.option_a = opts(c, &x.function_a)
                        .into_iter()
                        .next()
                        .unwrap_or_default();
                }
                name_combo(
                    ui,
                    ("ed_cn_ib", i),
                    &mut x.option_a,
                    &opts(c, &x.function_a),
                );
                ui.label(RichText::new("cannot combine with").small().weak());
                if name_combo(ui, ("ed_cn_ic", i), &mut x.function_b, &fnames) {
                    x.option_b = opts(c, &x.function_b)
                        .into_iter()
                        .next()
                        .unwrap_or_default();
                }
                name_combo(
                    ui,
                    ("ed_cn_id", i),
                    &mut x.option_b,
                    &opts(c, &x.function_b),
                );
                if controls::button(ui, "Remove", controls::Kind::Danger).clicked() {
                    remove = Some(i);
                }
                ui.end_row();
                if x != old {
                    c.incompatible[i] = x;
                    ch = true;
                }
            }
        });
    if let Some(i) = remove {
        c.incompatible.remove(i);
        ch = true;
    }
    let can = c.function.len() >= 2;
    if ui
        .add_enabled_ui(can, |ui| {
            controls::button(ui, "Add incompatible pair", controls::Kind::Secondary)
        })
        .inner
        .on_disabled_hover_text("Needs at least two functions")
        .clicked()
    {
        ch |= incompatible_add(c);
    }
    ch
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tab_studies::{apply, starter_concepts};
    use acd_core::Project;

    fn ok(c: &ConceptsInputs) {
        c.check().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test]
    fn unedited_example_ranking_unchanged() {
        let a = starter_concepts();
        let mut b = a.clone();
        // No-op edits must not change the table or the ranking.
        assert!(!function_move(&mut b, 0, false));
        assert!(!set_score(&mut b, 0, 0, "cost", 0.0));
        assert_eq!(a, b);
        let ra = acd_core::concepts::analyse(&a).unwrap();
        let rb = acd_core::concepts::analyse(&b).unwrap();
        assert_eq!(ra, rb);
        // Pinning the datum or moving things there and back keeps the same report.
        assert!(option_move(&mut b, 0, 0, true));
        assert!(option_move(&mut b, 0, 1, false));
        ok(&b);
        assert_eq!(
            acd_core::concepts::analyse(&b).unwrap().concepts,
            ra.concepts
        );
    }

    #[test]
    fn add_remove_keep_references_consistent() {
        let mut c = starter_concepts();
        assert!(function_add(&mut c));
        assert!(option_add(&mut c, 4));
        ok(&c);
        // Remove the function named by the incompatible pair (Engine): the pair and datum go.
        let e = c.function.iter().position(|f| f.name == "Engine").unwrap();
        assert!(function_remove(&mut c, e));
        assert!(c.incompatible.is_empty());
        assert!(!c.datum.contains_key("Engine"));
        ok(&c);
        // Remove the datum option of Wing: the first remaining one becomes the datum.
        assert!(option_remove(&mut c, 0, 0));
        assert_eq!(c.function[0].option[datum_index(&c, 0)].name, "High wing");
        ok(&c);
        // Remove a criterion: scores and comparisons follow, AHP stays complete.
        assert!(criterion_remove(&mut c, 1));
        assert_eq!(c.compare.len(), 3);
        assert!(c.function.iter().all(|f| f
            .option
            .iter()
            .all(|o| !o.scores.contains_key("performance"))));
        ok(&c);
        // Last items cannot be removed.
        let mut one = starter_concepts();
        one.function.truncate(1);
        one.function[0].option.truncate(1);
        one.incompatible.clear();
        assert!(!function_remove(&mut one, 0) && !option_remove(&mut one, 0, 0));
        one.criterion.truncate(1);
        assert!(!criterion_remove(&mut one, 0));
        assert!(!function_remove(&mut one, 9) && !option_remove(&mut one, 9, 0));
    }

    #[test]
    fn rename_follows_references_and_refuses_duplicates() {
        let mut c = starter_concepts();
        assert!(function_rename(&mut c, 2, "Powerplant"));
        assert!(option_rename(&mut c, 2, 1, "Rear pusher"));
        assert!(criterion_rename(&mut c, 0, "price"));
        ok(&c);
        assert_eq!(c.incompatible[0].function_a, "Powerplant");
        assert_eq!(c.incompatible[0].option_a, "Rear pusher");
        assert!(c.datum.contains_key("Powerplant"));
        assert!(c.compare.iter().any(|x| x.a == "price"));
        assert!(c.function[0].option[1].scores.contains_key("price"));
        assert!(!function_rename(&mut c, 0, "Tail"));
        assert!(!option_rename(&mut c, 0, 1, "Low wing"));
        assert!(!criterion_rename(&mut c, 0, "risk"));
        // A renamed datum option stays the datum.
        assert!(option_rename(&mut c, 0, 0, "Low-wing"));
        assert_eq!(c.datum["Wing"], "Low-wing");
        ok(&c);
    }

    #[test]
    fn ahp_toggle_and_reciprocals() {
        let mut c = starter_concepts();
        assert_eq!(compare_get(&c, 0, 1), Some(2.0));
        assert_eq!(compare_get(&c, 1, 0), Some(0.5));
        assert!(compare_set(&mut c, 1, 0, 5.0)); // performance is 5x cost
        assert_eq!(compare_get(&c, 0, 1), Some(0.2));
        assert_eq!(c.compare.len(), 6);
        ok(&c);
        assert!(criterion_add(&mut c));
        assert_eq!(c.compare.len(), 10);
        ok(&c);
        ahp_set(&mut c, false);
        assert!(c.compare.is_empty());
        ok(&c);
        ahp_set(&mut c, true);
        assert_eq!(c.compare.len(), 10);
        assert!(c.compare.iter().all(|x| x.value == 1.0));
        ok(&c);
        assert_eq!(saaty_text(0.5), "1/2");
        assert_eq!(saaty_text(3.0), "3");
        assert_eq!(saaty_text(1.5), "1.50");
        assert_eq!(SAATY.len(), 17);
    }

    #[test]
    fn scores_clamp_and_zero_is_omitted() {
        let mut c = starter_concepts();
        assert!(set_score(&mut c, 0, 1, "cost", 7.0));
        assert_eq!(score(&c, 0, 1, "cost"), 2.0);
        assert!(set_score(&mut c, 0, 1, "cost", 0.0));
        assert!(!c.function[0].option[1].scores.contains_key("cost"));
        ok(&c);
    }

    #[test]
    fn incompatible_and_datum() {
        let mut c = starter_concepts();
        assert!(incompatible_add(&mut c));
        ok(&c);
        assert!(set_datum(&mut c, 1, 2));
        assert_eq!(datum_index(&c, 1), 2);
        // Moving the datum option keeps it the datum.
        assert!(option_move(&mut c, 1, 2, false));
        assert_eq!(datum_index(&c, 1), 1);
        ok(&c);
    }

    #[test]
    fn edited_table_round_trips_through_toml_and_changes_ranking() {
        let text = include_str!("../../../examples/concepts_light.toml");
        let mut p = Project::from_toml(text).unwrap();
        let before = acd_core::concepts::analyse(p.concepts.as_ref().unwrap()).unwrap();
        let mut c = starter_concepts();
        assert!(compare_set(&mut c, 0, 1, 1.0 / 9.0));
        assert!(set_score(&mut c, 0, 1, "performance", 2.0));
        assert!(option_add(&mut c, 0));
        assert!(function_add(&mut c));
        apply(&mut p, Action::EditConcepts(Box::new(c.clone())));
        let back = Project::from_toml(&toml::to_string(&p).unwrap()).unwrap();
        assert_eq!(back.concepts.as_ref(), Some(&c));
        ok(&c);
        let after = acd_core::concepts::analyse(&c).unwrap();
        assert_ne!(before.concepts, after.concepts);
    }
}
