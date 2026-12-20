//! Belvedere rule engine.
//!
//! Flow: a `Rule` is checked against a folder with `plan()`. This only reads
//! files and returns a list of `PlannedAction`s (a dry run, safe to show to the
//! user). `apply()` then carries out one planned action.

mod rule;
mod matching;
mod plan;
mod apply;

pub use apply::{apply, Outcome};
pub use plan::{plan, PlanOptions, PlannedAction};
pub use rule::{
    Action, Condition, DateTest, MatchMode, NumberTest, Rule, SizeUnit, TextSubject, TextTest,
    TimeUnit,
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("folder not found: {0}")]
    FolderMissing(std::path::PathBuf),
    #[error("bad regular expression: {0}")]
    BadRegex(#[from] regex::Error),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error("could not send to Recycle Bin: {0}")]
    Recycle(String),
}
