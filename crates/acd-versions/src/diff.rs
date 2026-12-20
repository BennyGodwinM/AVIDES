//! Field-level diff of two projects.
//!
//! Both projects are parsed and re-serialised through [`acd_core::Project`] first, so the diff
//! compares *parsed* values: comments, key order, number formatting and units written in the
//! file (`"5000 ft"` versus `1524`) never show up as changes. Constraints and other keyed lists
//! are matched by `name`, not by position, so a reorder is not a change.

use crate::result::{diff_results, ResultDiff};
use crate::summary::ResultSummary;
use acd_core::units::{Dim, UnitSystem};
use acd_core::Project;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use toml::Value;

/// One step in the path to a value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Seg {
    Key(String),
    /// Element of a list whose items all carry a unique `name`.
    Name(String),
    Index(usize),
}

pub fn path_string(segs: &[Seg]) -> String {
    let mut s = String::new();
    for g in segs {
        match g {
            Seg::Key(k) => {
                if !s.is_empty() {
                    s.push('.');
                }
                s.push_str(k);
            }
            Seg::Name(n) => s.push_str(&format!("[{n}]")),
            Seg::Index(i) => s.push_str(&format!("[{i}]")),
        }
    }
    s
}

/// A leaf value as stored (SI for quantities).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Leaf {
    Num(f64),
    Bool(bool),
    Str(String),
    /// A whole table or list that was added or removed, described in words.
    Group(String),
}

/// Physical dimension of a value, so it can be shown in the user's unit system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quantity {
    Length,
    Speed,
    Mass,
    Time,
    WingLoading,
    Sfc,
}

impl Quantity {
    pub fn dim(self) -> Dim {
        match self {
            Quantity::Length => Dim::Length,
            Quantity::Speed => Dim::Speed,
            Quantity::Mass => Dim::Mass,
            Quantity::Time => Dim::Time,
            Quantity::WingLoading => Dim::WingLoading,
            Quantity::Sfc => Dim::Sfc,
        }
    }
}

/// Dimension of the value at `segs`, from the project file schema.
fn quantity_of(segs: &[Seg]) -> Option<Quantity> {
    let Some(Seg::Key(last)) = segs.last() else {
        return None;
    };
    let top = match segs.first() {
        Some(Seg::Key(k)) => k.as_str(),
        _ => "",
    };
    match last.as_str() {
        "altitude" | "distance" | "obstacle_height" | "range" => Some(Quantity::Length),
        "speed" | "rate" | "ps" => Some(Quantity::Speed),
        "endurance" => Some(Quantity::Time),
        "sfc" if top == "propulsion" || top == "mission" || top == "constraints" => {
            Some(Quantity::Sfc)
        }
        "ws_min" | "ws_max" => Some(Quantity::WingLoading),
        "payload" if top == "masses" => Some(Quantity::Mass),
        _ => None,
    }
}

/// Format a number with four significant figures (no trailing zeros).
pub fn format_sig(v: f64) -> String {
    if !v.is_finite() {
        return format!("{v}");
    }
    if v == 0.0 {
        return "0".into();
    }
    let mag = v.abs().log10().floor() as i32;
    if !(-4..=9).contains(&mag) {
        return format!("{v:.3e}");
    }
    let dec = (3 - mag).clamp(0, 9) as usize;
    let s = format!("{v:.dec$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

impl Leaf {
    /// Text for display in `sys`, converting the unit when `q` is known.
    pub fn show(&self, sys: UnitSystem, q: Option<Quantity>) -> String {
        match self {
            Leaf::Num(v) => match q {
                Some(q) => {
                    let (x, u) = sys.show(q.dim(), *v);
                    format!("{} {u}", format_sig(x))
                }
                None => format_sig(*v),
            },
            Leaf::Bool(b) => b.to_string(),
            Leaf::Str(s) => s.clone(),
            Leaf::Group(s) => s.clone(),
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Leaf::Num(v) => Some(*v),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Changed,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub path: String,
    pub segs: Vec<Seg>,
    /// Top-level project section (`aero`, `constraints`, ...).
    pub group: String,
    /// Named list element the field belongs to, such as a constraint name.
    pub entity: Option<String>,
    /// Field within the section or entity.
    pub field: String,
    pub kind: ChangeKind,
    pub old: Option<Leaf>,
    pub new: Option<Leaf>,
    pub quantity: Option<Quantity>,
    /// Relative change in percent when both sides are non-zero numbers.
    pub pct: Option<f64>,
}

impl Change {
    pub fn old_text(&self, sys: UnitSystem) -> String {
        self.old
            .as_ref()
            .map_or("(none)".into(), |l| l.show(sys, self.quantity))
    }
    pub fn new_text(&self, sys: UnitSystem) -> String {
        self.new
            .as_ref()
            .map_or("(none)".into(), |l| l.show(sys, self.quantity))
    }
    /// Short readable name: `takeoff: distance` or `aero.cd0`.
    pub fn label(&self) -> String {
        match &self.entity {
            Some(e) if self.field.is_empty() => e.clone(),
            Some(e) => format!("{e}: {}", self.field),
            None => self.path.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstraintStatus {
    Added,
    Removed,
    Modified,
    Enabled,
    Disabled,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConstraintChange {
    pub name: String,
    pub status: ConstraintStatus,
    /// Fields that changed (for `Modified`).
    pub fields: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ParamDiff {
    pub changes: Vec<Change>,
    pub constraints: Vec<ConstraintChange>,
}

impl ParamDiff {
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }
    /// Sections in file order, each with its changes.
    pub fn groups(&self) -> Vec<(String, Vec<&Change>)> {
        let mut out: Vec<(String, Vec<&Change>)> = Vec::new();
        for c in &self.changes {
            match out.iter_mut().find(|(g, _)| *g == c.group) {
                Some((_, v)) => v.push(c),
                None => out.push((c.group.clone(), vec![c])),
            }
        }
        out.sort_by_key(|(g, _)| group_rank(g));
        out
    }
}

const GROUPS: &[(&str, &str)] = &[
    ("name", "Project"),
    ("units", "Project"),
    ("objective", "Objective"),
    ("method", "Method"),
    ("aero", "Aerodynamics"),
    ("aero_buildup", "Drag buildup"),
    ("aero_cfd", "CFD polar"),
    ("propulsion", "Propulsion"),
    ("masses", "Masses"),
    ("weight_model", "Weight model"),
    ("layout", "Layout"),
    ("mission", "Mission"),
    ("constraints", "Constraints"),
    ("sweep", "Sweep"),
    ("component_weights", "Component weights"),
    ("mdo", "Optimizer"),
];

pub fn group_title(g: &str) -> String {
    GROUPS
        .iter()
        .find(|(k, _)| *k == g)
        .map_or_else(|| g.replace('_', " "), |(_, t)| (*t).to_string())
}

fn group_rank(g: &str) -> usize {
    GROUPS
        .iter()
        .position(|(k, _)| *k == g)
        .unwrap_or(GROUPS.len())
}

/// Parsed form of a project used for diffing and patching.
pub fn tree(p: &Project) -> Value {
    let mut v = Value::try_from(p).unwrap_or(Value::Table(Default::default()));
    // The edit history describes the project; it is not part of the design being compared.
    if let Value::Table(t) = &mut v {
        t.remove("history");
        t.remove("snapshots");
    }
    v
}

fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Integer(i) => Some(*i as f64),
        Value::Float(f) => Some(*f),
        _ => None,
    }
}

fn nums_equal(x: f64, y: f64) -> bool {
    x == y || (x - y).abs() <= 1e-12 * x.abs().max(y.abs())
}

fn leaf(v: &Value) -> Leaf {
    match v {
        Value::Integer(_) | Value::Float(_) => Leaf::Num(num(v).unwrap_or(f64::NAN)),
        Value::Boolean(b) => Leaf::Bool(*b),
        Value::String(s) => Leaf::Str(s.clone()),
        Value::Datetime(d) => Leaf::Str(d.to_string()),
        Value::Array(a) => Leaf::Group(format!("list of {}", a.len())),
        Value::Table(t) => Leaf::Group(format!("section with {} fields", t.len())),
    }
}

fn name_of(v: &Value) -> Option<&str> {
    v.get("name").and_then(Value::as_str)
}

/// A list is keyed when every item is a table with a unique `name`.
fn keyed(a: &[Value]) -> bool {
    let mut seen = BTreeSet::new();
    !a.is_empty()
        && a.iter()
            .all(|v| v.is_table() && name_of(v).is_some_and(|n| seen.insert(n.to_string())))
}

/// Value the field takes when it is absent from a saved file (the serializer omits defaults).
fn default_of(key: &str) -> Option<Value> {
    Some(match key {
        "enabled" => Value::Boolean(true),
        "beta" | "thrust_factor" => Value::Float(1.0),
        "delta_isa" | "cdr" | "reverse_thrust" | "chute_cd" => Value::Float(0.0),
        _ => return None,
    })
}

struct Walker {
    out: Vec<Change>,
}

impl Walker {
    fn push(&mut self, segs: &[Seg], kind: ChangeKind, a: Option<&Value>, b: Option<&Value>) {
        let group = match segs.first() {
            Some(Seg::Key(k)) => k.clone(),
            _ => String::new(),
        };
        let entity = segs.iter().find_map(|s| match s {
            Seg::Name(n) => Some(n.clone()),
            Seg::Index(i) => Some(format!("#{}", i + 1)),
            _ => None,
        });
        let field = {
            let start = segs
                .iter()
                .position(|s| !matches!(s, Seg::Key(_)))
                .map_or(segs.len(), |i| i + 1);
            let tail: Vec<String> = segs[start.min(segs.len())..]
                .iter()
                .map(|s| match s {
                    Seg::Key(k) => k.clone(),
                    Seg::Name(n) => format!("[{n}]"),
                    Seg::Index(i) => format!("[{i}]"),
                })
                .collect();
            if entity.is_some() {
                tail.join(".")
            } else {
                // No list in the path: everything below the section.
                segs.iter()
                    .skip(1)
                    .map(|s| match s {
                        Seg::Key(k) => k.clone(),
                        _ => String::new(),
                    })
                    .collect::<Vec<_>>()
                    .join(".")
            }
        };
        let (old, new) = (a.map(leaf), b.map(leaf));
        let pct = match (
            old.as_ref().and_then(Leaf::as_f64),
            new.as_ref().and_then(Leaf::as_f64),
        ) {
            (Some(x), Some(y)) if x != 0.0 && x.is_finite() && y.is_finite() => {
                Some((y - x) / x.abs() * 100.0)
            }
            _ => None,
        };
        self.out.push(Change {
            path: path_string(segs),
            segs: segs.to_vec(),
            group,
            entity,
            field,
            kind,
            old,
            new,
            quantity: quantity_of(segs),
            pct,
        });
    }

    fn walk(&mut self, a: Option<&Value>, b: Option<&Value>, segs: &mut Vec<Seg>) {
        // Absent fields that the serializer omits at their default compare as that default.
        let (mut a, mut b) = (a.cloned(), b.cloned());
        if let (Some(Seg::Key(k)), true) = (segs.last(), a.is_some() != b.is_some()) {
            if let Some(d) = default_of(k) {
                let slot = if a.is_none() { &mut a } else { &mut b };
                *slot = Some(d);
            }
        }
        let (a, b) = (a.as_ref(), b.as_ref());
        match (a, b) {
            (None, None) => {}
            (Some(x), None) => self.push(segs, ChangeKind::Removed, Some(x), None),
            (None, Some(y)) => self.push(segs, ChangeKind::Added, None, Some(y)),
            (Some(Value::Table(x)), Some(Value::Table(y))) => {
                let keys: BTreeSet<&String> = x.keys().chain(y.keys()).collect();
                for k in keys {
                    segs.push(Seg::Key(k.clone()));
                    self.walk(x.get(k), y.get(k), segs);
                    segs.pop();
                }
            }
            (Some(Value::Array(x)), Some(Value::Array(y))) => {
                if keyed(x) && keyed(y) {
                    let nx: Vec<&str> = x.iter().filter_map(name_of).collect();
                    let ny: Vec<&str> = y.iter().filter_map(name_of).collect();
                    // Order of the first list, then new items in the order of the second.
                    let mut names: Vec<&str> = nx.clone();
                    names.extend(ny.iter().filter(|n| !nx.contains(n)));
                    for n in names {
                        let find =
                            |l: &'_ [Value]| l.iter().find(|v| name_of(v) == Some(n)).cloned();
                        segs.push(Seg::Name(n.to_string()));
                        let (fa, fb) = (find(x), find(y));
                        self.walk(fa.as_ref(), fb.as_ref(), segs);
                        segs.pop();
                    }
                } else {
                    for i in 0..x.len().max(y.len()) {
                        segs.push(Seg::Index(i));
                        self.walk(x.get(i), y.get(i), segs);
                        segs.pop();
                    }
                }
            }
            (Some(x), Some(y)) => {
                let same = match (num(x), num(y)) {
                    (Some(p), Some(q)) => nums_equal(p, q),
                    _ => {
                        x == y
                            || leaf(x) == leaf(y) && !matches!(x, Value::Table(_) | Value::Array(_))
                    }
                };
                if !same {
                    self.push(segs, ChangeKind::Changed, Some(x), Some(y));
                }
            }
        }
    }
}

/// Diff two parsed trees (see [`tree`]).
pub fn diff_trees(a: &Value, b: &Value) -> ParamDiff {
    let mut w = Walker { out: Vec::new() };
    w.walk(Some(a), Some(b), &mut Vec::new());
    let mut changes = w.out;
    changes.sort_by_key(|c| group_rank(&c.group));
    let constraints = constraint_changes(&changes);
    ParamDiff {
        changes,
        constraints,
    }
}

/// Structured diff of two projects.
pub fn diff_projects(a: &Project, b: &Project) -> ParamDiff {
    diff_trees(&tree(a), &tree(b))
}

fn constraint_changes(changes: &[Change]) -> Vec<ConstraintChange> {
    let mut out: Vec<ConstraintChange> = Vec::new();
    for c in changes {
        let [Seg::Key(k), Seg::Name(n), rest @ ..] = c.segs.as_slice() else {
            continue;
        };
        if k != "constraints" {
            continue;
        }
        let status = if rest.is_empty() {
            match c.kind {
                ChangeKind::Added => ConstraintStatus::Added,
                ChangeKind::Removed => ConstraintStatus::Removed,
                ChangeKind::Changed => ConstraintStatus::Modified,
            }
        } else if matches!(rest, [Seg::Key(e)] if e == "enabled") {
            match c.new {
                Some(Leaf::Bool(false)) => ConstraintStatus::Disabled,
                _ => ConstraintStatus::Enabled,
            }
        } else {
            ConstraintStatus::Modified
        };
        let field = c.field.clone();
        match out.iter_mut().find(|x| &x.name == n) {
            Some(x) => {
                if status == ConstraintStatus::Modified {
                    x.fields.push(field);
                    if x.status != ConstraintStatus::Added && x.status != ConstraintStatus::Removed
                    {
                        x.status = ConstraintStatus::Modified;
                    }
                }
            }
            None => out.push(ConstraintChange {
                name: n.clone(),
                status,
                fields: if status == ConstraintStatus::Modified {
                    vec![field]
                } else {
                    vec![]
                },
            }),
        }
    }
    out
}

// ---- patching (used by attribution and tests) ----

fn find_child<'a>(v: &'a mut Value, s: &Seg) -> Option<&'a mut Value> {
    match (v, s) {
        (Value::Table(t), Seg::Key(k)) => t.get_mut(k),
        (Value::Array(a), Seg::Name(n)) => a.iter_mut().find(|x| name_of(x) == Some(n)),
        (Value::Array(a), Seg::Index(i)) => a.get_mut(*i),
        _ => None,
    }
}

/// The value at `segs` in `v`.
pub fn get<'a>(v: &'a Value, segs: &[Seg]) -> Option<&'a Value> {
    let mut cur = v;
    for s in segs {
        cur = match (cur, s) {
            (Value::Table(t), Seg::Key(k)) => t.get(k)?,
            (Value::Array(a), Seg::Name(n)) => a.iter().find(|x| name_of(x) == Some(n))?,
            (Value::Array(a), Seg::Index(i)) => a.get(*i)?,
            _ => return None,
        };
    }
    Some(cur)
}

fn set(v: &mut Value, segs: &[Seg], new: Value) {
    let Some((first, rest)) = segs.split_first() else {
        *v = new;
        return;
    };
    if rest.is_empty() {
        match (&mut *v, first) {
            (Value::Table(t), Seg::Key(k)) => {
                t.insert(k.clone(), new);
            }
            (Value::Array(a), Seg::Name(n)) => match a.iter_mut().find(|x| name_of(x) == Some(n)) {
                Some(x) => *x = new,
                None => a.push(new),
            },
            (Value::Array(a), Seg::Index(i)) => {
                if *i < a.len() {
                    a[*i] = new;
                } else {
                    a.push(new);
                }
            }
            _ => {}
        }
        return;
    }
    if let Value::Table(t) = v {
        if let Seg::Key(k) = first {
            t.entry(k.clone())
                .or_insert_with(|| Value::Table(Default::default()));
        }
    }
    if let Some(child) = find_child(v, first) {
        set(child, rest, new);
    }
}

fn remove(v: &mut Value, segs: &[Seg]) {
    let Some((first, rest)) = segs.split_first() else {
        return;
    };
    if rest.is_empty() {
        match (v, first) {
            (Value::Table(t), Seg::Key(k)) => {
                t.remove(k);
            }
            (Value::Array(a), Seg::Name(n)) => a.retain(|x| name_of(x) != Some(n)),
            (Value::Array(a), Seg::Index(i)) if *i < a.len() => {
                a.remove(*i);
            }
            _ => {}
        }
    } else if let Some(child) = find_child(v, first) {
        remove(child, rest);
    }
}

/// Apply one change of `a -> b` to `a`, taking the new value from `b`.
pub fn apply_change(a: &mut Value, b: &Value, c: &Change) {
    match c.kind {
        ChangeKind::Removed => remove(a, &c.segs),
        _ => {
            match get(b, &c.segs) {
                Some(v) => set(a, &c.segs, v.clone()),
                // Absent in B means "at its default" (the serializer omits defaults).
                None => remove(a, &c.segs),
            }
        }
    }
}

/// Apply every change; removals of numbered list items run from the back so indices stay valid.
pub fn apply_all(a: &mut Value, b: &Value, changes: &[Change]) {
    let idx = |c: &Change| match c.segs.last() {
        Some(Seg::Index(i)) => *i,
        _ => 0,
    };
    let mut order: Vec<&Change> = changes.iter().collect();
    order.sort_by(|x, y| {
        (x.kind == ChangeKind::Removed)
            .cmp(&(y.kind == ChangeKind::Removed))
            .then_with(|| {
                if x.kind == ChangeKind::Removed {
                    idx(y).cmp(&idx(x))
                } else {
                    idx(x).cmp(&idx(y))
                }
            })
    });
    for c in order {
        apply_change(a, b, c);
    }
}

/// Two parsed trees equal after number normalisation, ignoring defaulted fields.
pub fn trees_equivalent(a: &Value, b: &Value) -> bool {
    diff_trees(a, b).is_empty()
}

/// Everything the Versions tab and the CLI show about A against B.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Comparison {
    pub a_label: String,
    pub b_label: String,
    pub params: ParamDiff,
    pub result: ResultDiff,
}

/// Compare two versions from their projects and stored result summaries.
pub fn compare(
    a_label: &str,
    a: &Project,
    a_sum: &ResultSummary,
    b_label: &str,
    b: &Project,
    b_sum: &ResultSummary,
) -> Comparison {
    Comparison {
        a_label: a_label.into(),
        b_label: b_label.into(),
        params: diff_projects(a, b),
        result: diff_results(a_sum, b_sum),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fighter() -> Project {
        Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap()
    }

    #[test]
    fn identical_projects_have_no_diff() {
        let p = fighter();
        assert!(diff_projects(&p, &p).is_empty());
    }

    #[test]
    fn formatting_units_and_comments_do_not_matter() {
        let text = include_str!("../../../examples/fighter.toml");
        let a = Project::from_toml(text).unwrap();
        // Write every number differently and add comments: same parsed project.
        let reflowed = format!("# comment\n\n{}\n# trailer\n", toml::to_string(&a).unwrap());
        let b = Project::from_toml(&reflowed).unwrap();
        assert!(diff_projects(&a, &b).is_empty());
    }

    #[test]
    fn units_in_text_compare_by_value() {
        let text = include_str!("../../../examples/fighter.toml");
        let a = Project::from_toml(text).unwrap();
        // 1800 kg written in pounds is a different spelling of (almost) the same value; written
        // as the same SI number in another unit it must not diff.
        let b = Project::from_toml(&text.replace("\"1800 kg\"", "\"1.8e3 kg\"")).unwrap();
        assert!(diff_projects(&a, &b).is_empty());
        let c = Project::from_toml(&text.replace("\"1800 kg\"", "\"4000 lb\"")).unwrap();
        let d = diff_projects(&a, &c);
        assert_eq!(d.changes.len(), 1);
        assert_eq!(d.changes[0].path, "masses.payload");
    }

    #[test]
    fn reports_scalar_constraint_and_default_changes() {
        let a = fighter();
        let mut b = a.clone();
        b.aero.cd0 = 0.031;
        b.constraints[0].enabled = false;
        let removed = b.constraints.remove(1);
        let mut extra = b.constraints[1].clone();
        extra.name = "extra".into();
        b.constraints.push(extra);
        let d = diff_projects(&a, &b);
        let cd0 = d.changes.iter().find(|c| c.path == "aero.cd0").unwrap();
        assert_eq!(cd0.kind, ChangeKind::Changed);
        assert!((cd0.pct.unwrap() - 55.0).abs() < 1.0);
        let find = |n: &str| d.constraints.iter().find(|c| c.name == n).map(|c| c.status);
        assert_eq!(
            find(&a.constraints[0].name),
            Some(ConstraintStatus::Disabled)
        );
        assert_eq!(find(&removed.name), Some(ConstraintStatus::Removed));
        assert_eq!(find("extra"), Some(ConstraintStatus::Added));
    }

    #[test]
    fn reorder_is_not_a_change() {
        let a = fighter();
        let mut b = a.clone();
        b.constraints.reverse();
        assert!(diff_projects(&a, &b).is_empty());
    }

    #[test]
    fn display_uses_unit_system() {
        let a = fighter();
        let mut b = a.clone();
        b.masses.payload.0 += 100.0;
        let d = diff_projects(&a, &b);
        let c = d
            .changes
            .iter()
            .find(|c| c.path == "masses.payload")
            .unwrap();
        assert!(c.new_text(UnitSystem::Imperial).ends_with("lb"));
        assert!(c.new_text(UnitSystem::Si).ends_with("kg"));
    }

    #[test]
    fn applying_all_changes_reaches_b() {
        let a = fighter();
        let mut b = a.clone();
        b.aero.cd0 = 0.04;
        b.constraints.remove(0);
        b.constraints[0].beta = 0.8;
        let d = diff_projects(&a, &b);
        let (ta, tb) = (tree(&a), tree(&b));
        let mut t = ta.clone();
        apply_all(&mut t, &tb, &d.changes);
        assert!(trees_equivalent(&t, &tb), "{:?}", diff_trees(&t, &tb));
    }
}
