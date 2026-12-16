//! QBlade: wind-turbine and rotor design program (separate program, GPL). Detection only.
//!
//! QBlade (<https://qblade.org>, the Community Edition is listed on SourceForge under the GNU
//! General Public License version 2.0) is a GUI program. AVIDES neither links nor bundles it and
//! writes no input for it: `acd tools detect` only reports whether it is installed so the user
//! knows it can be opened next to the AVIDES blade export (`acd prop --out DIR` writes
//! `blade.csv`). Permissive BEMT code (CCBlade) is wrapped instead: see [`super::ccblade`].

use crate::error::ToolError;
use crate::result::ToolResult;
use crate::settings::ToolConfig;
use crate::tool::{Deck, Tool, Verification};
use crate::{AircraftModel, ToolId};
use std::path::Path;

pub struct Qblade;

impl Tool for Qblade {
    fn id(&self) -> ToolId {
        ToolId::Qblade
    }
    fn executable_names(&self) -> &'static [&'static str] {
        &["QBlade", "qblade", "QBladeCE", "QBlade_CE"]
    }
    fn verification(&self) -> Verification {
        Verification::TemplateOnly
    }
    fn build_deck(&self, _m: &AircraftModel, _cfg: &ToolConfig) -> Result<Deck, ToolError> {
        Err(ToolError::Model(
            "QBlade is detection only: it is GPL software that runs as its own program, and AVIDES writes no input for it. Use `acd prop FILE --out DIR` for the blade table, or `acd tools run ccblade` for the BEMT cross-check".into(),
        ))
    }
    fn parse_results(
        &self,
        _dir: &Path,
        _log: &[String],
        _m: &AircraftModel,
    ) -> Result<ToolResult, ToolError> {
        Err(ToolError::Model("QBlade is detection only".into()))
    }
}
