use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Rule {
    pub name: String,
    pub folder: PathBuf,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub recursive: bool,
    #[serde(default)]
    pub match_mode: MatchMode,
    pub conditions: Vec<Condition>,
    pub action: Action,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MatchMode {
    #[default]
    All,
    Any,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Condition {
    /// Test the file name (without extension) or the extension (without dot).
    Text { subject: TextSubject, test: TextTest },
    /// Test the file size.
    Size { test: NumberTest, value: f64, unit: SizeUnit },
    /// Test the "last modified" date. Windows does not track "last opened"
    /// by default, so Belvedere 2 does not offer it.
    Modified { test: DateTest, amount: u64, unit: TimeUnit },
    /// Test the "created" date.
    Created { test: DateTest, amount: u64, unit: TimeUnit },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TextSubject {
    Name,
    Extension,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", content = "value", rename_all = "snake_case")]
pub enum TextTest {
    Is(String),
    IsNot(String),
    Contains(String),
    DoesNotContain(String),
    ContainsOneOf(Vec<String>),
    IsOneOf(Vec<String>),
    IsNotOneOf(Vec<String>),
    Regex(String),
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NumberTest {
    Is,
    IsNot,
    GreaterThan,
    GreaterOrEqual,
    LessThan,
    LessOrEqual,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DateTest {
    /// Date is within the last N units (newer than).
    InTheLast,
    /// Date is older than N units. Example: "not modified in 14 days".
    NotInTheLast,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SizeUnit {
    Bytes,
    Kb,
    Mb,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TimeUnit {
    Seconds,
    Minutes,
    Hours,
    Days,
    Weeks,
}

impl TimeUnit {
    pub fn seconds(self) -> u64 {
        match self {
            TimeUnit::Seconds => 1,
            TimeUnit::Minutes => 60,
            TimeUnit::Hours => 3_600,
            TimeUnit::Days => 86_400,
            TimeUnit::Weeks => 604_800,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    /// Move to `destination`. A relative path is relative to the watched folder.
    /// The folder is created if needed. A name clash gets " (1)", " (2)", ...
    Move { destination: PathBuf },
    Copy { destination: PathBuf },
    /// Rename with a template. Tokens: [filename] [fullname] [ext] [YYYY] [MM] [DD].
    Rename { template: String },
    /// Safe delete. Files go to the Recycle Bin and can be restored.
    Recycle,
    /// Permanent delete. Not offered as a default. The UI must warn.
    DeletePermanently,
}
