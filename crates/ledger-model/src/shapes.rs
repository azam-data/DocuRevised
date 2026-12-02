//! Simple shapes as block objects (P9-S11): rectangle, rounded box, line,
//! arrow and callout, with fill, outline and text. Typst draws them on the
//! page; Word gets a picture of them.

use serde::{Deserialize, Serialize};

use crate::{Alignment, Rgb};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    Rectangle,
    #[default]
    Rounded,
    Line,
    Arrow,
    Callout,
}

impl ShapeKind {
    pub const ALL: [ShapeKind; 5] = [ShapeKind::Rectangle, ShapeKind::Rounded, ShapeKind::Line, ShapeKind::Arrow, ShapeKind::Callout];

    pub fn name(self) -> &'static str {
        match self {
            ShapeKind::Rectangle => "Rectangle",
            ShapeKind::Rounded => "Rounded box",
            ShapeKind::Line => "Line",
            ShapeKind::Arrow => "Arrow",
            ShapeKind::Callout => "Callout",
        }
    }

    /// The Typst name passed to `ledger-shape`.
    pub fn slug(self) -> &'static str {
        match self {
            ShapeKind::Rectangle => "rect",
            ShapeKind::Rounded => "rounded",
            ShapeKind::Line => "line",
            ShapeKind::Arrow => "arrow",
            ShapeKind::Callout => "callout",
        }
    }

    /// A box with a fill and its text inside; a line or arrow has its text above it.
    pub fn is_box(self) -> bool {
        !matches!(self, ShapeKind::Line | ShapeKind::Arrow)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShapeSpec {
    pub kind: ShapeKind,
    /// Width, a percentage of the text width.
    #[serde(default = "full")]
    pub width_pct: u8,
    /// Height of a box in millimetres (a callout's tail comes below it).
    #[serde(default = "height")]
    pub height_mm: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Rgb>,
    /// `None` draws no outline (a line or arrow is then black).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<Rgb>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default = "centre")]
    pub align: Alignment,
}

fn full() -> u8 {
    100
}

fn height() -> u16 {
    20
}

fn centre() -> Alignment {
    Alignment::Center
}

impl ShapeSpec {
    pub const MAX_HEIGHT_MM: u16 = 200;
    /// Light blue fill, dark blue outline.
    pub const FILL: Rgb = Rgb(221, 235, 247);
    pub const OUTLINE: Rgb = Rgb(31, 56, 100);

    pub fn new(kind: ShapeKind) -> Self {
        let boxed = kind.is_box();
        Self {
            kind,
            width_pct: 100,
            height_mm: 20,
            fill: boxed.then_some(Self::FILL),
            outline: Some(Self::OUTLINE),
            text: String::new(),
            align: Alignment::Center,
        }
    }

    /// The colour of a line or arrow.
    pub fn stroke(&self) -> Rgb {
        self.outline.unwrap_or(Rgb(0, 0, 0))
    }
}
