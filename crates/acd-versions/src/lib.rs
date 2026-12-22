//! Design versioning for the constraint-analysis app.
//!
//! * [`store`]: a `<project>.acd-snapshots/` folder next to the project file. Each snapshot holds
//!   the project TOML text, a name, a note, tags, a timestamp, its parent (so history can branch)
//!   and a [`summary::ResultSummary`] so two snapshots can be compared without re-solving.
//! * [`diff`]: a structured diff of two projects (parsed values, so formatting and comments are
//!   ignored and `5000 ft` equals `1524`), a constraint add/remove/change view, and a result diff
//!   with percentage deltas, margins, driver changes and component masses.
//! * [`attribution`]: "what caused this": each changed input is replayed on its own to estimate
//!   its share of the result change, with the interaction residual reported explicitly.
//! * [`markdown`]: text rendering of a comparison for the CLI and for reports.

pub mod attribution;
pub mod baseline;
pub mod diff;
pub mod log;
pub mod markdown;
pub mod result;
pub mod store;
pub mod summary;
pub mod time;
pub mod vfs;

pub use attribution::{attribute, attribute_with, Attribution, Contribution};
pub use diff::{
    compare, diff_projects, Change, ChangeKind, Comparison, ConstraintChange, ParamDiff,
};
pub use result::{diff_results, ResultDiff};
pub use store::{AutoReason, Snapshot, Store, StoreError};
pub use summary::{summarize, ResultSummary};
