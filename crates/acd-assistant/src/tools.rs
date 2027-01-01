//! Tool definitions the model may call, and how risky each one is. The UI crate implements them
//! against the live app; this file is the contract (names, input schemas, risk class).

use serde_json::{json, Value};

/// How the UI treats a call before running it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Risk {
    /// Reads state only; runs at once.
    Read,
    /// Moves around the app or recomputes; runs at once.
    Navigate,
    /// Changes the project; runs at once, is shown in the transcript and can be undone.
    Edit,
    /// Destructive, long or writes files: waits for the user's approval.
    Confirm,
}

pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub risk: Risk,
    /// JSON Schema of the input object (properties and required only).
    pub schema: fn() -> Value,
}

fn obj(props: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": props, "required": required, "additionalProperties": false})
}

pub const TABS_HINT: &str = "Overview, Editor, Requirements, Learn, Diagram, 3D surface, Buildup, Loads, Structural sizing, Performance, Energy, Vehicle studies, Propulsion, Studies, Pareto, Sensitivity, Uncertainty, Surrogates, OpenMDAO, Tools, Propeller, VTOL, Layout, Report, Fleet, Versions";

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "get_app_state",
        description: "Which tab is open, the project name, units, method, whether the last solve is feasible and any error or status message on screen. Call this first when the user asks why something looks wrong.",
        risk: Risk::Read,
        schema: || obj(json!({}), &[]),
    },
    ToolSpec {
        name: "get_project",
        description: "The project as TOML, with every quantity normalized to plain SI numbers (m, kg, N, s, Pa) whatever units the user's file or display uses. Pass `section` (a top-level key such as aero, propulsion, masses, constraints, mission, sweep) for just that part. The full file can be long; prefer a section.",
        risk: Risk::Read,
        schema: || obj(json!({"section": {"type": "string", "description": "Top-level section name; omit for the whole project."}}), &[]),
    },
    ToolSpec {
        name: "get_solution",
        description: "The current sizing result: design point (wing loading, thrust or power loading, wing area, installed thrust, masses), the active constraints, every wing-loading ceiling and the notes. If no design point exists the problem is infeasible and the reason is included.",
        risk: Risk::Read,
        schema: || obj(json!({}), &[]),
    },
    ToolSpec {
        name: "get_constraints",
        description: "Every constraint with its kind, enabled flag, required loading at the design wing loading, whether it is active, and its slack.",
        risk: Risk::Read,
        schema: || obj(json!({}), &[]),
    },
    ToolSpec {
        name: "explain_design",
        description: "The deterministic design assistant's analysis of the current design: which constraints drive thrust and wing loading, cost of each in mass, and ranked levers with the mass each would save.",
        risk: Risk::Read,
        schema: || obj(json!({}), &[]),
    },
    ToolSpec {
        name: "lookup_symbol",
        description: "Look up an engineering symbol or parameter name (for example CD0, K1, beta, W/S, CLmax): its meaning, unit and group.",
        risk: Risk::Read,
        schema: || obj(json!({"query": {"type": "string"}}), &["query"]),
    },
    ToolSpec {
        name: "search_docs",
        description: "Search the in-app help, user guide and theory pages (offline). Returns titles, keys and short excerpts. Use read_doc for the full text.",
        risk: Risk::Read,
        schema: || obj(json!({"query": {"type": "string"}, "limit": {"type": "integer", "minimum": 1, "maximum": 8}}), &["query"]),
    },
    ToolSpec {
        name: "read_doc",
        description: "Full text of one help topic, symbol or guide page by key (keys come from search_docs). Includes the cited source of each method where the app records one.",
        risk: Risk::Read,
        schema: || obj(json!({"key": {"type": "string"}, "offset": {"type": "integer", "description": "Character offset for long pages."}}), &["key"]),
    },
    ToolSpec {
        name: "open_tab",
        description: "Switch the app to a tab so the user can see it.",
        risk: Risk::Navigate,
        schema: || obj(json!({"tab": {"type": "string", "description": TABS_HINT}}), &["tab"]),
    },
    ToolSpec {
        name: "run_sizing",
        description: "Re-solve the sizing problem with the current project and return the new design point. Edits already re-solve; use this to confirm a state.",
        risk: Risk::Navigate,
        schema: || obj(json!({}), &[]),
    },
    ToolSpec {
        name: "set_parameter",
        description: "Change one project value by dotted path, for example `aero.cd0`, `masses.empty_weight_fraction`, `constraints.cruise.beta` (array items are addressed by their name or by index). `value` is the new TOML value as JSON (number, string, boolean). The change is applied, the project re-solved, and the user can undo it. get_project shows quantities as plain SI numbers (m, kg, N, s, Pa); a value can be given as an SI number or as a string with a unit such as \"1500 ft\" or \"110 kt\". A wrong type or an invalid value is rejected with a message, and nothing changes.",
        risk: Risk::Edit,
        schema: || obj(json!({"path": {"type": "string"}, "value": {}, "reason": {"type": "string", "description": "One short sentence for the user on why."}}), &["path", "value"]),
    },
    ToolSpec {
        name: "add_constraint",
        description: "Add a constraint. `toml` is one `[[constraints]]` table body as TOML text (name, kind fields and optional beta, cdr, thrust_factor...). Constraints use `type = \"takeoff_roll\"|\"landing_roll\"|\"stall\"|\"cruise\"|...` plus fields such as altitude, distance, speed; copy the shape of an existing constraint from get_project (quantities may be SI numbers or strings with units, e.g. altitude = \"30000 ft\").",
        risk: Risk::Edit,
        schema: || obj(json!({"toml": {"type": "string"}, "reason": {"type": "string"}}), &["toml"]),
    },
    ToolSpec {
        name: "set_constraint_enabled",
        description: "Enable or disable a constraint by name without deleting it.",
        risk: Risk::Edit,
        schema: || obj(json!({"name": {"type": "string"}, "enabled": {"type": "boolean"}}), &["name", "enabled"]),
    },
    ToolSpec {
        name: "undo_last_edit",
        description: "Undo the most recent project edit made through this assistant.",
        risk: Risk::Edit,
        schema: || obj(json!({}), &[]),
    },
    ToolSpec {
        name: "remove_constraint",
        description: "Delete a constraint from the project. Destructive: the user must approve. Prefer set_constraint_enabled to try an idea.",
        risk: Risk::Confirm,
        schema: || obj(json!({"name": {"type": "string"}, "reason": {"type": "string"}}), &["name"]),
    },
    ToolSpec {
        name: "run_optimizer",
        description: "Start the optimizer run (the OpenMDAO tab's Optimize). Long-running: the user must approve. Results appear on the OpenMDAO tab.",
        risk: Risk::Confirm,
        schema: || obj(json!({}), &[]),
    },
    ToolSpec {
        name: "generate_report",
        description: "Write the design report files (HTML, PDF, Excel, LaTeX per the Report tab selection) to the report folder. Writes files, so the user must approve.",
        risk: Risk::Confirm,
        schema: || obj(json!({}), &[]),
    },
];

pub fn spec(name: &str) -> Option<&'static ToolSpec> {
    TOOLS.iter().find(|t| t.name == name)
}

/// The `tools` array for a request. Strict schemas are not requested: the app validates inputs
/// itself and reports problems back to the model as tool errors it can correct.
pub fn definitions() -> Vec<Value> {
    TOOLS
        .iter()
        .map(
            |t| json!({"name": t.name, "description": t.description, "input_schema": (t.schema)()}),
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schemas_are_objects_and_names_unique() {
        let defs = definitions();
        let mut names: Vec<&str> = TOOLS.iter().map(|t| t.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), defs.len());
        for d in &defs {
            assert_eq!(d["input_schema"]["type"], "object");
            assert!(d["description"].as_str().unwrap().len() > 20);
        }
        assert_eq!(spec("remove_constraint").unwrap().risk, Risk::Confirm);
        assert_eq!(spec("set_parameter").unwrap().risk, Risk::Edit);
    }
}
