//! Project edits the assistant can make. Pure functions: take a project, return a new validated
//! project or an error message the model can read and correct. Nothing here touches the app.

use acd_core::Project;
use serde_json::Value as Json;
use toml::Value as Toml;

fn to_toml_value(old: Option<&Toml>, new: &Json) -> Result<Toml, String> {
    match (old, new) {
        (Some(Toml::Float(_)), Json::Number(n)) => n
            .as_f64()
            .map(Toml::Float)
            .ok_or_else(|| "number out of range".into()),
        (Some(Toml::Integer(_)), Json::Number(n)) if n.is_i64() => {
            Ok(Toml::Integer(n.as_i64().unwrap()))
        }
        (_, Json::Number(n)) => Ok(match n.as_i64() {
            Some(i) => Toml::Integer(i),
            None => Toml::Float(n.as_f64().ok_or("number out of range")?),
        }),
        (_, Json::Null) => Err(
            "null cannot be stored in a project file; remove the key by editing the file instead"
                .into(),
        ),
        (_, v) => Toml::try_from(v.clone()).map_err(|e| format!("cannot store that value: {e}")),
    }
}

fn describe(v: &Toml) -> String {
    match v {
        Toml::String(s) => format!("{s:?}"),
        other => other.to_string(),
    }
}

/// Change one value by dotted path (array items by index or by their `name`). Returns the new
/// project, the old value text and the new value text.
pub fn set_path(
    p: &Project,
    path: &str,
    value: &Json,
) -> Result<(Project, String, String), String> {
    let mut root = Toml::try_from(p).map_err(|e| format!("project could not be read: {e}"))?;
    let segs: Vec<&str> = path
        .split('.')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let Some((last, parents)) = segs.split_last() else {
        return Err("path is empty".into());
    };
    let mut cur = &mut root;
    for (depth, seg) in parents.iter().enumerate() {
        let here = segs[..=depth].join(".");
        cur = match cur {
            Toml::Table(t) => {
                if !t.contains_key(*seg) {
                    // Allow starting an optional section (e.g. stability) by writing into it.
                    t.insert((*seg).to_string(), Toml::Table(Default::default()));
                }
                t.get_mut(*seg).unwrap()
            }
            Toml::Array(a) => {
                let idx = seg
                    .parse::<usize>()
                    .ok()
                    .or_else(|| {
                        a.iter()
                            .position(|x| x.get("name").and_then(Toml::as_str) == Some(*seg))
                    })
                    .ok_or_else(|| format!("no item `{seg}` at `{here}`"))?;
                a.get_mut(idx)
                    .ok_or_else(|| format!("index {idx} is out of range at `{here}`"))?
            }
            _ => return Err(format!("`{here}` is a value, not a section")),
        };
    }
    let (old_text, new_val) = match cur {
        Toml::Table(t) => {
            let old = t.get(*last);
            let nv = to_toml_value(old, value)?;
            let ot = old.map(describe).unwrap_or_else(|| "(not set)".into());
            let nt = describe(&nv);
            t.insert((*last).to_string(), nv);
            (ot, nt)
        }
        Toml::Array(a) => {
            let idx = last
                .parse::<usize>()
                .ok()
                .or_else(|| {
                    a.iter()
                        .position(|x| x.get("name").and_then(Toml::as_str) == Some(*last))
                })
                .ok_or_else(|| format!("no item `{last}` in `{path}`"))?;
            let old = a.get(idx).cloned();
            let nv = to_toml_value(old.as_ref(), value)?;
            let ot = old.as_ref().map(describe).unwrap_or_default();
            let nt = describe(&nv);
            a[idx] = nv;
            (ot, nt)
        }
        _ => return Err(format!("the parent of `{last}` is a value, not a section")),
    };
    let text = toml::to_string(&root).map_err(|e| e.to_string())?;
    let np = Project::from_toml(&text).map_err(|e| format!("rejected by validation: {e}"))?;
    // Show the stored value (SI), not the text the model typed, so old and new compare like for like.
    let stored = Toml::try_from(&np).ok().and_then(|r| {
        let mut cur = &r;
        for seg in &segs {
            cur = match cur {
                Toml::Table(t) => t.get(*seg)?,
                Toml::Array(a) => {
                    let idx = seg.parse::<usize>().ok().or_else(|| {
                        a.iter()
                            .position(|x| x.get("name").and_then(Toml::as_str) == Some(*seg))
                    })?;
                    a.get(idx)?
                }
                _ => return None,
            };
        }
        Some(describe(cur))
    });
    Ok((np, old_text, stored.unwrap_or(new_val)))
}

/// Add a constraint from a TOML table body.
pub fn add_constraint(p: &Project, body: &str) -> Result<(Project, String), String> {
    let t: Toml = toml::from_str(body).map_err(|e| format!("constraint TOML is not valid: {e}"))?;
    let name = t
        .get("name")
        .and_then(Toml::as_str)
        .ok_or("the constraint needs a `name`")?
        .to_string();
    if p.constraints.iter().any(|c| c.name == name) {
        return Err(format!("a constraint named `{name}` already exists; choose another name or edit it with set_parameter"));
    }
    let mut root = Toml::try_from(p).map_err(|e| e.to_string())?;
    let arr = root
        .get_mut("constraints")
        .and_then(Toml::as_array_mut)
        .ok_or("the project has no constraints list")?;
    arr.push(t);
    let text = toml::to_string(&root).map_err(|e| e.to_string())?;
    let np = Project::from_toml(&text).map_err(|e| format!("rejected by validation: {e}"))?;
    Ok((np, name))
}

pub fn set_enabled(p: &Project, name: &str, enabled: bool) -> Result<Project, String> {
    let mut np = p.clone();
    let c = np
        .constraints
        .iter_mut()
        .find(|c| c.name == name)
        .ok_or_else(|| format!("no constraint named `{name}` (names: {})", names(p)))?;
    c.enabled = enabled;
    Ok(np)
}

pub fn remove(p: &Project, name: &str) -> Result<Project, String> {
    if !p.constraints.iter().any(|c| c.name == name) {
        return Err(format!(
            "no constraint named `{name}` (names: {})",
            names(p)
        ));
    }
    let mut np = p.clone();
    np.constraints.retain(|c| c.name != name);
    Ok(np)
}

fn names(p: &Project) -> String {
    p.constraints
        .iter()
        .map(|c| c.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fighter() -> Project {
        Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap()
    }

    #[test]
    fn sets_float_by_path_and_by_constraint_name() {
        let p = fighter();
        let (np, old, new) = set_path(&p, "aero.cd0", &json!(0.03)).unwrap();
        assert_eq!(np.aero.cd0, 0.03);
        assert_ne!(old, new);
        // An integer JSON value into a float field stays a float.
        let (np, _, _) = set_path(&p, "aero.k1", &json!(1)).unwrap();
        assert_eq!(np.aero.k1, 1.0);
        let first = p.constraints[0].name.clone();
        let (np, _, _) = set_path(&p, &format!("constraints.{first}.beta"), &json!(0.9)).unwrap();
        assert_eq!(np.constraints[0].beta, 0.9);
        let (np, _, _) = set_path(&p, "constraints.0.beta", &json!(0.8)).unwrap();
        assert_eq!(np.constraints[0].beta, 0.8);
    }

    #[test]
    fn rejects_bad_edits_with_readable_errors() {
        let p = fighter();
        assert!(set_path(&p, "", &json!(1)).is_err());
        assert!(set_path(&p, "aero.cd0", &json!("big"))
            .unwrap_err()
            .contains("validation"));
        assert!(set_path(&p, "aero.cd0", &json!(null)).is_err());
        assert!(set_path(&p, "constraints.nope.beta", &json!(1))
            .unwrap_err()
            .contains("no item"));
        assert!(set_path(&p, "name.x", &json!(1)).is_err());
        // The original is untouched.
        assert!(p.aero.cd0 > 0.0);
    }

    #[test]
    fn constraint_add_enable_remove() {
        let p = fighter();
        let n = p.constraints.len();
        let existing = p.constraints[0].name.clone();
        let dup = format!("name = \"{existing}\"\ntype = \"cruise\"");
        assert!(add_constraint(&p, &dup)
            .unwrap_err()
            .contains("already exists"));
        assert!(add_constraint(&p, "type = \"cruise\"").is_err());
        assert!(add_constraint(&p, "not toml [").is_err());
        let np = set_enabled(&p, &existing, false).unwrap();
        assert!(!np.constraints[0].enabled);
        assert!(set_enabled(&p, "zzz", false)
            .unwrap_err()
            .contains(&existing));
        let np = remove(&p, &existing).unwrap();
        assert_eq!(np.constraints.len(), n - 1);
    }
}
