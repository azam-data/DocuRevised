//! Commands added from Phase 9 on. `app.rs` is over its size limit, so new
//! commands live here as one `Action::More` variant: the registry, the ribbon
//! and search treat them like any other action.

use eframe::egui;
use ledger_model::{BlockId, ContentsKind, ListKind, ListStart, PARA_STYLES, StyleProp};

use crate::app::LedgerApp;
use crate::commands::State;
use crate::dialogs::Dialog;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum More {
    /// Character styles (P9-S1).
    Strong,
    Emphasis,
    /// Paragraph style `PARA_STYLES[i]` on the current paragraph.
    Style(u8),
    /// Format > Styles: change how a style looks.
    Styles,
    /// Lists (P9-S2).
    Bullets,
    Numbering,
    ListDeeper,
    ListShallower,
    RestartNumbering,
    ContinueNumbering,
    /// Pictures (P9-S3).
    InsertPicture,
    PastePicture,
    PictureProperties,
    PictureSideBySide,
    /// Captions and cross-references (P9-S4).
    InsertCaption,
    CrossReference,
    /// Footnotes and contents (P9-S5).
    Footnote,
    Contents(ContentsKind),
    /// Sections (P9-S6).
    SectionBreak,
    /// Roll forward (P9-S7): File > New period, the issues list, Compare
    /// with last month, and marking selected cells as inputs to clear.
    NewPeriod,
    RollIssues,
    Compare,
    RollClear,
    /// Finance checks (P9-S8): mark check cells; the document's display unit.
    CheckCell,
    DocUnit(ledger_model::DisplayUnit),
    /// Link the table to a file, and refresh linked tables (P12-S3).
    LinkFile,
    RefreshData,
    /// File > Import Word document (P12-S1).
    ImportDocx,
    ImportHtml,
    /// File > PDF options (P10-S2): PDF/A, PDF/UA and a page range.
    PdfOptions,
    /// Review > Comments (P18-S1).
    Comment(crate::comments_ui::CommentCmd),
    /// Review > Track Changes (P18-S3).
    Review(crate::review_ui::ReviewCmd),
    /// File > Export LaTeX (P13).
    ExportLatex,
    /// Templates and find and replace (P9-S9).
    NewFromTemplate,
    SaveTemplate,
    FindReplace,
    /// Direct formatting (P9-S10).
    Direct(crate::format_ui::Direct),
    FontDialog,
    ParaDialog,
    /// Hyperlinks, symbols and shapes (P9-S11).
    Link,
    RemoveLink,
    OpenLink,
    Symbol,
    Shape(ledger_model::ShapeKind),
    ShapeProperties,
    /// The Problems panel, and the trace of the selected cell (P11-S5).
    Problems,
    Trace,
    /// Named ranges (P11-S6).
    Names,
    /// Conditional formatting (P11-S7).
    Rules,
    /// The selected table full-window (P11-S8).
    SheetView,
    /// Whether tables print (P11-S9).
    TogglePrint,
    Unprinted,
    /// Every table as a sheet tab (P11-S10).
    DataView,
    /// Interface size and high contrast (P16-S1).
    Look(crate::appearance::LookCmd),
    /// Spell check (P16-S2).
    Spell(crate::spell_ui::SpellCmd),
    /// Updates and crash reports (P17-S2).
    Help(crate::update_ui::HelpCmd),
    /// Cell formatting buttons (P9-S12).
    Cell(crate::cells_ui::CellCmd),
}

impl More {
    pub fn enabled(self, s: &State) -> bool {
        match self {
            More::Strong | More::Emphasis | More::Style(_) => s.in_text,
            More::Bullets | More::Numbering | More::ListDeeper | More::ListShallower => s.in_text,
            More::RestartNumbering | More::ContinueNumbering => s.in_text,
            More::InsertPicture | More::PastePicture => s.writable,
            More::PictureProperties | More::PictureSideBySide => s.on_image,
            More::Styles => s.writable,
            More::InsertCaption => s.on_table || s.on_chart || s.on_image || s.on_columns,
            More::CrossReference | More::Footnote => s.in_text,
            More::Contents(_) | More::SectionBreak => s.writable,
            More::NewPeriod | More::RollIssues | More::Compare => s.writable,
            More::RollClear | More::CheckCell => s.in_grid,
            More::DocUnit(_) => s.writable,
            More::ImportDocx | More::ImportHtml | More::NewFromTemplate | More::SaveTemplate | More::FindReplace | More::PdfOptions | More::ExportLatex => true,
            More::Direct(_) | More::FontDialog | More::ParaDialog => s.in_text,
            More::Link | More::RemoveLink | More::Symbol => s.in_text,
            More::OpenLink => s.in_text || !s.writable,
            More::Shape(_) => s.writable,
            More::ShapeProperties => s.on_shape,
            More::Cell(_) => s.in_grid,
            More::Comment(c) => c != crate::comments_ui::CommentCmd::New || s.writable,
            More::Review(c) => s.writable || !c.edits(),
            More::Problems | More::Look(_) => true,
            More::Spell(crate::spell_ui::SpellCmd::Next) => true,
            More::Spell(_) => s.writable,
            More::Help(_) => true,
            More::Names => s.writable,
            More::Rules => s.in_grid,
            More::SheetView => s.in_grid || s.on_table,
            More::TogglePrint => (s.in_grid || s.on_table) && s.writable,
            More::Unprinted | More::DataView => true,
            More::Trace => s.in_grid,
            More::LinkFile => s.writable && s.on_table,
            More::RefreshData => s.writable,
        }
    }

    /// The style property a character-style command toggles.
    pub fn style_prop(self) -> Option<StyleProp> {
        match self {
            More::Strong => Some(StyleProp::Strong),
            More::Emphasis => Some(StyleProp::Emphasis),
            _ => None,
        }
    }
}

impl LedgerApp {
    pub(crate) fn more(&mut self, ctx: &egui::Context, m: More) {
        match m {
            More::OpenLink => return self.open_link(ctx),
            More::ImportDocx if self.session.is_dirty() => return self.dialog = Some(Dialog::UnsavedChanges(crate::app::Next::ImportDocx)),
            More::ImportDocx => return self.continue_with(ctx, crate::app::Next::ImportDocx),
            More::ImportHtml if self.session.is_dirty() => return self.dialog = Some(Dialog::UnsavedChanges(crate::app::Next::ImportHtml)),
            More::ImportHtml => return self.continue_with(ctx, crate::app::Next::ImportHtml),
            More::NewFromTemplate if self.session.is_dirty() => {
                self.session.notice = Some(crate::session::Notice::Error("Save or close this document first.".into()));
                return;
            }
            More::NewFromTemplate => return self.dialog = Some(Dialog::Template(Default::default())),
            More::SaveTemplate => return self.save_template(),
            More::FindReplace => return self.dialog = Some(Dialog::Find(Default::default())),
            // Looking at errors changes nothing, so a read-only file can too.
            More::Problems => return self.toggle_problems(),
            More::Comment(c) => return self.comment_command(c),
            More::Review(c) => return self.review_command(c),
            More::Trace => return self.trace_selected(),
            More::SheetView => return self.open_sheet(),
            More::Unprinted => return self.dialog = Some(Dialog::Unprinted),
            More::DataView => return self.toggle_data_view(),
            More::Look(c) => return self.look.run(c),
            More::Spell(c) => return self.spell_command(c),
            More::Help(c) => return self.help_command(ctx, c),
            _ => {}
        }
        if self.session.is_read_only() {
            return;
        }
        match m {
            More::Strong | More::Emphasis => self.toggle_char_style(m),
            More::Style(i) => {
                let Some(cur) = self.editor.current else { return };
                if let Some(name) = PARA_STYLES.get(i as usize) {
                    self.session.set_para_style(cur.block(), name);
                }
                self.editor.focus = Some(cur);
            }
            More::Bullets | More::Numbering | More::ListDeeper | More::ListShallower => {
                let ids = self.selected_paragraphs();
                match m {
                    More::Bullets => self.session.toggle_list(&ids, ListKind::Bullet),
                    More::Numbering => self.session.toggle_list(&ids, ListKind::Number),
                    More::ListDeeper => self.session.list_level(&ids, true),
                    _ => self.session.list_level(&ids, false),
                };
                self.keep_caret();
            }
            More::RestartNumbering | More::ContinueNumbering => {
                if let Some(cur) = self.editor.current {
                    let start = if m == More::RestartNumbering { ListStart::Restart } else { ListStart::Continue };
                    self.session.list_start(cur.block(), start);
                }
                self.keep_caret();
            }
            More::InsertPicture => self.insert_picture_from_file(),
            More::PastePicture => self.insert_picture_from_clipboard(),
            More::PictureProperties => {
                let block = self.editor.current.map(|c| c.block());
                if let Some((block, spec)) = block.and_then(|b| self.session.image_of_block(b).cloned().map(|s| (b, s))) {
                    self.dialog = Some(Dialog::Picture(crate::images_ui::PictureDraft { block, spec }));
                }
            }
            More::PictureSideBySide => {
                if let Some(cur) = self.editor.current {
                    self.editor.focus = self.session.charts_side_by_side(cur.block()).or(Some(cur));
                }
            }
            More::InsertCaption => self.insert_caption(),
            More::CrossReference => self.dialog = Some(Dialog::CrossRef(self.cross_ref_draft())),
            More::Footnote => self.dialog = self.footnote_draft().map(Dialog::Footnote),
            More::Contents(kind) => self.insert_contents(kind),
            More::SectionBreak => self.insert_section_break(),
            More::LinkFile => self.dialog = self.link_file_draft(),
            More::RefreshData => self.refresh_linked(),
            More::ExportLatex => self.export_latex(),
            More::PdfOptions => self.dialog = Some(Dialog::PdfOptions(self.pdf_options.clone())),
            More::NewPeriod => self.dialog = self.new_period_draft().map(Dialog::Roll),
            More::RollIssues => self.dialog = Some(Dialog::List(crate::roll_ui::ListDraft::issues(self.session.roll_issues()))),
            More::Compare => self.dialog = self.compare_draft().map(Dialog::List),
            More::RollClear => self.toggle_roll_clear(),
            More::CheckCell => self.toggle_check(),
            More::TogglePrint => self.toggle_table_print(),
            More::Names => self.dialog = Some(Dialog::Names(self.names_draft())),
            More::Rules => self.dialog = Some(Dialog::Rules(self.rules_draft())),
            More::ImportDocx | More::ImportHtml | More::NewFromTemplate | More::SaveTemplate | More::FindReplace | More::Problems | More::Trace | More::SheetView | More::Unprinted | More::DataView | More::Look(_) | More::Spell(_) | More::Help(_) | More::Comment(_) | More::Review(_) => {}
            More::Direct(d) => {
                self.direct(d);
                self.keep_caret();
            }
            More::FontDialog => self.dialog = self.font_draft().map(Dialog::Font),
            More::ParaDialog => self.dialog = self.para_draft().map(Dialog::Para),
            More::Link => self.dialog = self.link_draft().map(Dialog::Link),
            More::RemoveLink => self.remove_link(),
            More::OpenLink => {}
            More::Symbol => self.dialog = Some(Dialog::Symbol(Default::default())),
            More::Shape(k) => self.dialog = self.shape_draft(Some(k)).map(Dialog::Shape),
            More::ShapeProperties => self.dialog = self.shape_draft(None).map(Dialog::Shape),
            More::Cell(c) => self.cell_cmd(c),
            More::DocUnit(u) => {
                self.session.set_display_unit(u);
            }
            More::Styles => {
                let current = self.editor.current.and_then(|c| self.session.para_style(c.block()));
                self.dialog = Some(Dialog::Styles(crate::styles_ui::StylesDraft::new(&self.session.doc.styles, current)));
            }
        }
    }

    /// The blocks a paragraph command applies to: every block the page selection
    /// touches, or the block column's current block.
    pub(crate) fn selected_paragraphs(&self) -> Vec<BlockId> {
        let doc = &self.session.doc;
        if self.preview.page_active(&self.editor)
            && let Some((a, b)) = self.preview.selection().and_then(|r| r.ordered(doc))
            && let (Some(i), Some(j)) = (doc.block_index(a.block), doc.block_index(b.block))
        {
            return doc.blocks[i..=j].iter().map(|b| b.id).collect();
        }
        self.editor.current.map(|c| vec![c.block()]).unwrap_or_default()
    }

    /// Give the caret back after a ribbon click.
    fn keep_caret(&mut self) {
        if let Some(c) = self.editor.current {
            self.editor.focus = Some(c);
        }
    }

    /// Strong or Emphasis on the block column's selection (the page takes them in `page_action`).
    fn toggle_char_style(&mut self, m: More) {
        let (Some(prop), Some(cur)) = (m.style_prop(), self.editor.current) else { return };
        if let crate::session::Caret::Text { block, start, end } = cur
            && start != end
        {
            self.session.toggle_style(block, start.min(end), start.max(end), prop);
        }
        self.editor.focus = Some(cur);
    }
}
