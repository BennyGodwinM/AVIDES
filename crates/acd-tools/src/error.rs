//! Error type for the tool hooks.

use crate::ToolId;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error("{0} is disabled in the tool settings")]
    Disabled(ToolId),
    #[error("{0} was not found; set its path in the tool settings or add it to PATH")]
    NotFound(ToolId),
    #[error("the {0} deck still contains the placeholder {1}; supply a completed template (see docs/external-tools.md)")]
    TemplateIncomplete(ToolId, &'static str),
    #[error("invalid model: {0}")]
    Model(String),
    #[error("io error ({context}): {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },
    #[error("cannot start {program}: {source}")]
    Spawn {
        program: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{0} timed out after {1} s and was killed")]
    Timeout(ToolId, u64),
    #[error("{0} was cancelled")]
    Cancelled(ToolId),
    #[error("{tool} exited with status {code:?}; last log lines:\n{tail}")]
    ExitStatus {
        tool: ToolId,
        code: Option<i32>,
        tail: String,
    },
    #[error("cannot parse {tool} output: {msg}")]
    Parse { tool: ToolId, msg: String },
    #[error("blocked: the project file sets how {tool} runs ({what}). Check these, then allow them on the Tools tab, or set ACD_TRUST_PROJECT_TOOLS=1 for this command")]
    Untrusted { tool: ToolId, what: String },
    #[error("invalid tool settings: {0}")]
    Settings(String),
}

impl ToolError {
    pub fn io(context: impl Into<String>, source: std::io::Error) -> Self {
        ToolError::Io {
            context: context.into(),
            source,
        }
    }
}
