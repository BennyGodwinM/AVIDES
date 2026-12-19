//! Recording and reverting the per-project edit history ([`acd_core::history`]).

use crate::diff::{diff_trees, group_title, tree, Seg};
use acd_core::history::{trim, ChangeRec, HistoryEntry};
use acd_core::project::Project;
use acd_core::units::UnitSystem;
use toml::Value;

/// Entry describing the edit that turned `prev` into `cur`, or `None` when nothing changed.
pub fn record(
    prev: &Project,
    cur: &Project,
    by: &str,
    now: u64,
    sys: UnitSystem,
) -> Option<HistoryEntry> {
    let ta = tree(prev);
    let tb = tree(cur);
    let d = diff_trees(&ta, &tb);
    if d.is_empty() {
        return None;
    }
    let mut sections: Vec<String> = Vec::new();
    for c in &d.changes {
        if let Some(Seg::Key(k)) = c.segs.first() {
            if !sections.contains(k) {
                sections.push(k.clone());
            }
        }
    }
    let mut before = toml::Table::new();
    let mut absent_before = Vec::new();
    for k in &sections {
        match ta.get(k) {
            Some(v) => {
                before.insert(k.clone(), v.clone());
            }
            None => absent_before.push(k.clone()),
        }
    }
    let changes: Vec<ChangeRec> = d
        .changes
        .iter()
        .map(|c| ChangeRec {
            label: c.label(),
            old: c.old_text(sys),
            new: c.new_text(sys),
        })
        .collect();
    let summary = if changes.len() == 1 {
        let c = &changes[0];
        format!("{}: {} to {}", c.label, c.old, c.new)
    } else {
        let names: Vec<String> = sections.iter().map(|s| group_title(s)).collect();
        format!("{} changes in {}", changes.len(), names.join(", "))
    };
    Some(HistoryEntry {
        t: now,
        by: if by.trim().is_empty() {
            "unknown".into()
        } else {
            by.trim().into()
        },
        summary,
        why: String::new(),
        changes,
        before,
        absent_before,
    })
}

/// Append `entry` and keep the log within its size limit.
pub fn push(log: &mut Vec<HistoryEntry>, entry: HistoryEntry) {
    log.push(entry);
    trim(log);
}

/// The project as it was just before `log[index]`: apply the saved earlier sections of that
/// entry and every later one, newest first. The history itself is not part of the result.
pub fn revert_before(
    project: &Project,
    log: &[HistoryEntry],
    index: usize,
) -> Result<Project, String> {
    if index >= log.len() {
        return Err("no such history entry".into());
    }
    let mut t = tree(project);
    let Value::Table(table) = &mut t else {
        return Err("project did not serialize".into());
    };
    for e in log[index..].iter().rev() {
        for (k, v) in &e.before {
            table.insert(k.clone(), v.clone());
        }
        for k in &e.absent_before {
            table.remove(k);
        }
    }
    let text = toml::to_string(&t).map_err(|e| e.to_string())?;
    Project::from_toml(&text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::trees_equivalent;

    fn base() -> Project {
        Project::from_toml(include_str!("../../../examples/class_fighter.toml")).unwrap()
    }

    #[test]
    fn records_and_reverts_a_chain() {
        let p0 = base();
        let mut p1 = p0.clone();
        p1.aero.cd0 += 0.002;
        let mut p2 = p1.clone();
        p2.masses.fixed_fraction += 0.01;
        let mut log = Vec::new();
        let e1 = record(&p0, &p1, "ann", 10, UnitSystem::Si).unwrap();
        assert!(
            e1.summary.contains("cd0") || e1.summary.to_lowercase().contains("cd"),
            "{}",
            e1.summary
        );
        push(&mut log, e1);
        push(
            &mut log,
            record(&p1, &p2, "bob", 20, UnitSystem::Si).unwrap(),
        );
        assert!(record(&p2, &p2, "x", 30, UnitSystem::Si).is_none());
        let back1 = revert_before(&p2, &log, 1).unwrap();
        assert!(trees_equivalent(&tree(&back1), &tree(&p1)));
        let back0 = revert_before(&p2, &log, 0).unwrap();
        assert!(trees_equivalent(&tree(&back0), &tree(&p0)));
    }

    #[test]
    fn history_survives_save_and_reload() {
        let p0 = base();
        let mut p1 = p0.clone();
        p1.constraints.pop();
        p1.aero.cd0 += 0.001;
        let mut e = record(&p0, &p1, "ann", 10, UnitSystem::Si).unwrap();
        e.why = "removed the landing case".into();
        let mut saved = p1.clone();
        push(&mut saved.history, e);
        let text = toml::to_string_pretty(&saved).unwrap();
        let loaded = Project::from_toml(&text).expect("a file with history loads");
        assert_eq!(loaded.history, saved.history);
        // The history is not part of the design: comparing ignores it.
        assert!(trees_equivalent(&tree(&loaded), &tree(&p1)));
        let back = revert_before(&loaded, &loaded.history, 0).unwrap();
        assert!(trees_equivalent(&tree(&back), &tree(&p0)));
    }
}
