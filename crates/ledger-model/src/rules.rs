//! Conditional formatting (P11-S7): a rule colours the cells of a range whose
//! number passes a test.

use serde::{Deserialize, Serialize};

use crate::Rgb;

/// A limit is a number as text (`"100"`) or a one-cell stored reference
/// (`"[t3!r12c4]"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Test {
    Negative,
    Above(String),
    Below(String),
    /// From the first to the second, both included.
    Between(String, String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    /// Stored reference with its table, such as `[t3!r12c4:r15c4]`.
    pub range: String,
    pub test: Test,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<Rgb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Rgb>,
}
