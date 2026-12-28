//! A table's saved link to the file its numbers come from (P12-S3). Rows and
//! columns are matched by their labels at each refresh, so the source may
//! reorder them.

use serde::{Deserialize, Serialize};

use crate::ids::ColId;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceLink {
    /// The file, relative to the document's folder where it can be. The file
    /// name may hold `*` and `?`; the newest match is read.
    pub path: String,
    /// Sheet of a workbook; `None` = the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    /// Cells to look in, such as `A3:F40`; `None` = the whole sheet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<String>,
    /// The column whose labels say which row is which.
    pub key: ColId,
    /// Add rows the file has and the table has not, and remove rows the file
    /// no longer has (P12-S7).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow_rows: bool,
    /// Refresh when the document is opened (P12-S7).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_open: bool,
    /// When it was last refreshed, `YYYY-MM-DD HH:MM`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refreshed: Option<String>,
}
