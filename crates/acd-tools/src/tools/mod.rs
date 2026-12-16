//! Per-tool deck generators and result parsers.

pub mod aswing;
pub mod aviary;
pub mod avl;
pub mod cadquery;
pub mod calculix;
pub mod ccblade;
pub mod code_aster;
pub mod dust;
pub mod flowunsteady;
pub mod mbdyn;
pub mod mystran;
pub mod openfoam;
pub mod openvsp;
pub mod pynastran;
pub mod qblade;
pub mod rcaide;
pub mod su2;
pub mod tigl;
pub mod xfoil;

use crate::error::ToolError;
use crate::tool::FILL_MARKER;
use crate::AircraftModel;

/// Primary input text: a user template (with `{{placeholders}}` substituted) if configured,
/// otherwise the bundled default.
pub(crate) fn primary_input(
    model: &AircraftModel,
    cfg: &crate::ToolConfig,
    default: impl FnOnce() -> String,
) -> Result<String, ToolError> {
    match &cfg.template {
        Some(p) => {
            let text = std::fs::read_to_string(p)
                .map_err(|e| ToolError::io(format!("reading template {}", p.display()), e))?;
            Ok(model.render_template(&text))
        }
        None => Ok(default()),
    }
}

pub(crate) fn fill() -> &'static str {
    FILL_MARKER
}

/// Find a file in `dir` whose name ends with `ext` (case-insensitive), newest name first.
pub(crate) fn find_ext(dir: &std::path::Path, ext: &str) -> Vec<std::path::PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.to_lowercase().ends_with(&ext.to_lowercase()))
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}
