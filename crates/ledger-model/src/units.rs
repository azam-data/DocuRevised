//! Display units (P9-S8): a table, or the whole document, shows its numbers
//! divided by a thousand, a million, a lakh or a crore. Only what is shown
//! changes; cells and formulas keep the full values.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayUnit {
    #[default]
    Absolute,
    Thousand,
    Million,
    Lakh,
    Crore,
}

impl DisplayUnit {
    pub const ALL: [DisplayUnit; 5] =
        [DisplayUnit::Absolute, DisplayUnit::Thousand, DisplayUnit::Million, DisplayUnit::Lakh, DisplayUnit::Crore];

    /// What a shown number is divided by.
    pub fn factor(self) -> f64 {
        match self {
            DisplayUnit::Absolute => 1.0,
            DisplayUnit::Thousand => 1e3,
            DisplayUnit::Million => 1e6,
            DisplayUnit::Lakh => 1e5,
            DisplayUnit::Crore => 1e7,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            DisplayUnit::Absolute => "Absolute",
            DisplayUnit::Thousand => "Thousand",
            DisplayUnit::Million => "Million",
            DisplayUnit::Lakh => "Lakh",
            DisplayUnit::Crore => "Crore",
        }
    }

    /// The unit caption a table gets when it has none of its own.
    pub fn caption(self) -> Option<&'static str> {
        match self {
            DisplayUnit::Absolute => None,
            DisplayUnit::Thousand => Some("figures in thousand"),
            DisplayUnit::Million => Some("figures in million"),
            DisplayUnit::Lakh => Some("figures in lakh"),
            DisplayUnit::Crore => Some("figures in crore"),
        }
    }
}
