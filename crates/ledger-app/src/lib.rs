//! The Ledger desktop app. The only crate that knows about egui.

pub mod app;
pub mod autosave;
pub mod chart_edit;
pub mod clipboard;
mod cell_editor;
mod chart_dialog;
pub mod chart_view;
pub mod col_width;
pub mod crash;
#[cfg(windows)]
pub mod crash_win;
mod dialogs;
pub mod docx_export;
mod docx_running;
mod doc_view;
pub mod export;
pub mod import;
pub mod field;
mod fonts;
mod format_dialog;
mod formula_bar;
pub mod formula_edit;
mod grid;
mod modal;
pub mod number_format;
pub mod page_edit;
pub mod page_format;
pub mod page_select;
mod page_actions;
mod page_input;
mod page_worker;
pub mod preview;
pub mod recent;
pub mod recovery;
mod recovery_dialog;
pub mod rich;
pub mod session;
pub mod table_edit;
mod table_layout;
mod toolbar;
pub mod table_style;

pub use app::{Action, FilePicker, LedgerApp, NativePicker};
pub use doc_view::EditorState;
pub use session::{BlockType, Caret, Session};
pub use grid::{GridSel, TableAction};
pub use table_edit::{NewTable, TableProps};
