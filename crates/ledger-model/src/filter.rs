//! Row filters (P11-S8): which body rows of a table are shown.

use serde::{Deserialize, Serialize};

use crate::ColId;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    /// The shown text is one of these (the value list).
    OneOf(Vec<String>),
    /// The shown text holds this, without regard to case.
    Contains(String),
    /// The number is above or below this one, kept as text.
    Above(String),
    Below(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TableFilter {
    /// A row is shown when it passes every column's condition.
    pub columns: Vec<(ColId, Condition)>,
    /// Print every row, filtered or not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub print_all: bool,
}
