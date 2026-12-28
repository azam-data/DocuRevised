//! Document model for Ledger: blocks, tables with stable ids, and undoable commands.
//!
//! Everything the editor changes goes through [`Command`]s applied with
//! [`History::apply`], which records the inverse so the change can be undone.
//! Calculated values are not stored here; they are derived by the calc engine.

pub mod captions;
pub mod comments;
pub mod contents;
pub mod dates;
pub mod direct;
mod chart;
mod command;
mod document;
mod fragment;
pub mod formula;
mod ids;
pub mod links;
pub mod lists;
mod media;
mod range;
pub mod shapes;
pub mod restructure;
pub mod review;
pub mod rules;
pub mod filter;
mod source;
mod styles;
mod table;
mod units;

pub use captions::CaptionKind;
pub use contents::ContentsKind;
pub use chart::{ChartKind, ChartRange, ChartSpec, LegendPos, LimitLine};
pub use command::{Command, CommandError, History, valid_name as valid_table_name};
pub use document::{
    Alignment, Block, BlockKind, ColumnItem, Document, HeaderFooter, Language, Margins, Meta, PageNumbers, PageSetup, Paper, Paragraph,
    ParaFormat, Run, Script, TextStyle,
};
pub use fragment::{Fragment, Piece, SidePiece, copy_range, paste, paste_rich};
pub use media::{ImageFormat, ImageSpec, Media, media_name};
pub use links::Link;
pub use shapes::{ShapeKind, ShapeSpec};
pub use lists::{ListItem, ListKind, ListStart};
pub use ids::{BlockId, ChartId, ColId, IdGen, RowId, TableId};
pub use range::{DocPos, DocRange, StyleProp, align_range, block_len, clamp, delete_range, end_of, style_range, text_in};
pub use styles::{
    CharStyle, CharStyleName, FontFamily, NORMAL, PARA_STYLES, ParaStyle, Rgb, StyleSheet, heading_level, style_slug,
};
pub use units::DisplayUnit;
pub use table::{Borders, Cell, CellBorders, CellInput, Edge, LineStyle, Column, HAlign, Merge, Shading, Table, TableKind, TableStyle};

pub mod sample;
pub mod templates;

pub use rules::{Rule, Test};
pub use filter::{Condition, TableFilter};
pub use source::SourceLink;
