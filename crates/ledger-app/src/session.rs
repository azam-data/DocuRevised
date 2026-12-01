//! The open document and everything about it that is not drawing: file path,
//! undo history, unsaved changes, zoom. Kept free of egui so it can be tested
//! without a window.

use std::path::{Path, PathBuf};

use ledger_calc::Calc;
use ledger_io::FileError;
use ledger_model::{
    Alignment, Block, BlockId, BlockKind, Command, CommandError, Document, History, PageSetup, Paragraph,
};

use crate::rich::{StyleProp, StyledText, diff};

/// Screen pixels per millimetre at 100% zoom (96 pixels per inch, as on the web).
pub const PX_PER_MM: f32 = 96.0 / 25.4;
/// Screen pixels per typographic point at 100% zoom.
pub const PX_PER_PT: f32 = 96.0 / 72.0;
/// The zoom levels that Zoom in and Zoom out step through.
pub const ZOOM_STEPS: [f32; 12] = [0.5, 0.67, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];

pub const UNTITLED: &str = "Untitled";

/// A message for the status bar.
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    Info(String),
    Error(String),
}

/// Why a plain Save could not go ahead without asking for a file name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NeedsName {
    /// The document has never been saved.
    NeverSaved,
    /// The file was written by a newer version, so it must not be saved over.
    ReadOnly,
}

pub struct Session {
    pub doc: Document,
    history: History,
    path: Option<PathBuf>,
    /// The document as last opened or saved, to tell whether there are unsaved changes.
    saved: Document,
    dirty: bool,
    /// Fields and files of a newer minor version of the format, written back on save.
    extras: ledger_io::Extras,
    /// Set by `open` when the file is damaged but a readable backup exists: the app
    /// offers to open the backup.
    pub damaged: Option<PathBuf>,
    /// Changes with every edit and every new document (see `revision`).
    revision: u64,
    read_only: bool,
    zoom: f32,
    pub notice: Option<Notice>,
    /// The block being typed into, while typing still adds to the same undo step.
    typing: Option<BlockId>,
    /// Formula values, kept in step with `doc` after every change.
    calc: Calc,
    /// View > Show formulas: formula cells show their text instead of their value.
    pub show_formulas: bool,
}

/// Where the caret goes after an edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caret {
    /// In a paragraph or heading, selecting characters `start..end` (equal for a plain caret).
    Text { block: BlockId, start: usize, end: usize },
    /// A table, chart or page break, selected as a whole.
    Block(BlockId),
}

impl Caret {
    pub fn at(block: BlockId, pos: usize) -> Self {
        Caret::Text { block, start: pos, end: pos }
    }

    pub fn block(&self) -> BlockId {
        match *self {
            Caret::Text { block, .. } | Caret::Block(block) => block,
        }
    }
}

/// What a text block is: a paragraph or a heading level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockType {
    Paragraph,
    Heading(u8),
}

/// A paragraph or heading taken apart for editing.
#[derive(Debug, Clone, PartialEq)]
pub struct TextBlock {
    pub text: StyledText,
    pub align: Alignment,
    pub kind: BlockType,
}

impl TextBlock {
    pub fn of(kind: &BlockKind) -> Option<Self> {
        let (para, kind) = match kind {
            BlockKind::Paragraph { para } => (para, BlockType::Paragraph),
            BlockKind::Heading { level, para } => (para, BlockType::Heading(*level)),
            _ => return None,
        };
        Some(Self { text: StyledText::from_runs(&para.runs), align: para.align, kind })
    }

    pub fn to_kind(&self) -> BlockKind {
        let para = Paragraph { runs: self.text.to_runs(), align: self.align };
        match self.kind {
            BlockType::Paragraph => BlockKind::Paragraph { para },
            BlockType::Heading(level) => BlockKind::Heading { level, para },
        }
    }

    /// The block that Enter starts after this one: a heading continues as a
    /// paragraph when nothing of it moves down, as in a word processor.
    fn continued(&self, text: StyledText) -> Self {
        let kind = match self.kind {
            BlockType::Heading(_) if text.is_empty() => BlockType::Paragraph,
            k => k,
        };
        Self { text, align: self.align, kind }
    }
}

impl Default for Session {
    fn default() -> Self {
        Self::with_document(Document::new(UNTITLED))
    }
}

impl Session {
    /// A session for a document that has never been saved.
    pub fn with_document(doc: Document) -> Self {
        Self {
            calc: Calc::new(&doc),
            saved: doc.clone(),
            doc,
            history: History::default(),
            path: None,
            dirty: false,
            extras: Default::default(),
            damaged: None,
            revision: next_revision(),
            read_only: false,
            zoom: 1.0,
            notice: None,
            typing: None,
            show_formulas: false,
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// A number that is new after every edit, undo, redo and new or opened document
    /// (autosave uses it to see that something changed).
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Computed values of the document's formulas.
    pub fn calc(&self) -> &Calc {
        &self.calc
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// File name shown in the title bar, with `*` when there are unsaved changes.
    pub fn window_title(&self) -> String {
        let name = match &self.path {
            Some(p) => p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            None => UNTITLED.to_string(),
        };
        let star = if self.dirty { "*" } else { "" };
        let ro = if self.read_only { " (read-only)" } else { "" };
        format!("{star}{name}{ro} - Ledger")
    }

    // ---- Editing -------------------------------------------------------

    pub fn apply(&mut self, cmd: Command) -> Result<(), CommandError> {
        self.typing = None;
        self.history.apply(&mut self.doc, cmd)?;
        self.update_dirty();
        Ok(())
    }

    pub fn undo(&mut self) -> bool {
        self.typing = None;
        let done = self.history.undo(&mut self.doc);
        self.update_dirty();
        done
    }

    pub fn redo(&mut self) -> bool {
        self.typing = None;
        let done = self.history.redo(&mut self.doc);
        self.update_dirty();
        done
    }

    /// Change the page setup as one undoable step. Invalid setups are refused.
    pub fn set_page(&mut self, page: PageSetup) -> bool {
        if !page.is_valid() {
            self.notice = Some(Notice::Error(format!(
                "Margins leave too little room: the text area must be at least {} mm each way.",
                PageSetup::MIN_TEXT_MM
            )));
            return false;
        }
        if page == self.doc.page {
            return true;
        }
        self.apply(Command::SetPage { page }).is_ok()
    }

    // ---- Writing ------------------------------------------------------

    pub fn text_block(&self, id: BlockId) -> Option<TextBlock> {
        let i = self.doc.block_index(id)?;
        TextBlock::of(&self.doc.blocks[i].kind)
    }

    fn new_block(&mut self, kind: BlockKind) -> Block {
        Block { id: self.doc.ids.block(), kind }
    }

    /// The text of block `id` after typing in it. `caret` is where the caret is in
    /// `text`. Line breaks (Enter, or pasted lines) start new blocks, all in one
    /// undo step, and the returned caret is where typing goes on. A run of typing
    /// is one undo step per word: a step ends after a space or line break, when
    /// the caret moves to another block, and at any other command.
    pub fn type_text(&mut self, id: BlockId, text: StyledText, caret: usize) -> Option<Caret> {
        let mut tb = self.text_block(id)?;
        if text.text.contains('\r') {
            let mut clean = text.clone();
            while let Some(i) = clean.text.chars().position(|c| c == '\r') {
                clean.remove(i, i + 1);
            }
            let removed_before = text.text.chars().take(caret).filter(|c| *c == '\r').count();
            return self.type_text(id, clean, caret - removed_before);
        }
        if text == tb.text {
            return None;
        }
        if text.text.contains('\n') {
            let index = self.doc.block_index(id)?;
            let mut lines = Vec::new();
            let mut rest = text;
            while let Some(i) = rest.text.chars().position(|c| c == '\n') {
                let mut tail = rest.split_off(i);
                tail.remove(0, 1);
                lines.push(rest);
                rest = tail;
            }
            lines.push(rest);
            // Which line the caret ends on, and where in it.
            let (mut line, mut pos) = (0, caret);
            while line + 1 < lines.len() && pos > lines[line].len() {
                pos -= lines[line].len() + 1;
                line += 1;
            }
            let mut lines = lines.into_iter();
            let first = lines.next().unwrap_or_default();
            let mut cmds = vec![Command::SetBlock { id, kind: TextBlock { text: first, ..tb.clone() }.to_kind() }];
            let mut ids = vec![id];
            for (n, text) in lines.enumerate() {
                let block = self.new_block(tb.continued(text).to_kind());
                ids.push(block.id);
                cmds.push(Command::InsertBlock { index: index + 1 + n, block });
            }
            self.apply(Command::Batch(cmds)).ok()?;
            return Some(Caret::at(ids[line], pos));
        }
        let (_, _, inserted) = diff(&tb.text.text, &text.text);
        let ends_word = inserted.ends_with(char::is_whitespace);
        tb.text = text;
        let cmd = Command::SetBlock { id, kind: tb.to_kind() };
        let result = if self.typing == Some(id) {
            self.history.apply_merged(&mut self.doc, cmd)
        } else {
            self.history.apply(&mut self.doc, cmd)
        };
        self.update_dirty();
        self.typing = if result.is_ok() && !ends_word { Some(id) } else { None };
        None
    }

    /// End the current typing step, so the next typing starts a new undo step.
    pub fn end_typing(&mut self) {
        self.typing = None;
    }

    /// Backspace at the start of a block: join it to the block above. A page break
    /// above is removed; a table or chart above is selected instead.
    pub fn join_backward(&mut self, id: BlockId) -> Option<Caret> {
        let index = self.doc.block_index(id)?;
        let prev = self.doc.blocks.get(index.checked_sub(1)?)?.clone();
        let cur = self.text_block(id)?;
        if let Some(mut above) = TextBlock::of(&prev.kind) {
            let at = above.text.len();
            above.text.append(cur.text);
            self.apply(Command::Batch(vec![
                Command::SetBlock { id: prev.id, kind: above.to_kind() },
                Command::RemoveBlock { id },
            ]))
            .ok()?;
            return Some(Caret::at(prev.id, at));
        }
        match prev.kind {
            BlockKind::PageBreak => {
                self.apply(Command::RemoveBlock { id: prev.id }).ok()?;
                Some(Caret::at(id, 0))
            }
            _ => {
                if cur.text.is_empty() {
                    self.apply(Command::RemoveBlock { id }).ok()?;
                }
                Some(Caret::Block(prev.id))
            }
        }
    }

    /// Delete at the end of a block: join the block below to it. A page break
    /// below is removed; a table or chart below is left alone.
    pub fn join_forward(&mut self, id: BlockId) -> Option<Caret> {
        let index = self.doc.block_index(id)?;
        let next = self.doc.blocks.get(index + 1)?.clone();
        let mut cur = self.text_block(id)?;
        let at = cur.text.len();
        if let Some(below) = TextBlock::of(&next.kind) {
            cur.text.append(below.text);
            self.apply(Command::Batch(vec![
                Command::SetBlock { id, kind: cur.to_kind() },
                Command::RemoveBlock { id: next.id },
            ]))
            .ok()?;
            return Some(Caret::at(id, at));
        }
        if next.kind == BlockKind::PageBreak {
            self.apply(Command::RemoveBlock { id: next.id }).ok()?;
            return Some(Caret::at(id, at));
        }
        None
    }

    /// Put a page break at the caret. In text, the block is split there and
    /// writing goes on in the part after the break.
    pub fn insert_page_break(&mut self, at: Caret) -> Option<Caret> {
        let index = self.doc.block_index(at.block())?;
        let page_break = self.new_block(BlockKind::PageBreak);
        match (at, self.text_block(at.block())) {
            (Caret::Text { block, start, end }, Some(mut tb)) => {
                tb.text.remove(start.min(end), start.max(end));
                let tail = tb.text.split_off(start.min(end));
                let after = self.new_block(tb.continued(tail).to_kind());
                let caret = Caret::at(after.id, 0);
                self.apply(Command::Batch(vec![
                    Command::SetBlock { id: block, kind: tb.to_kind() },
                    Command::InsertBlock { index: index + 1, block: page_break },
                    Command::InsertBlock { index: index + 2, block: after },
                ]))
                .ok()?;
                Some(caret)
            }
            _ => {
                let id = page_break.id;
                self.apply(Command::InsertBlock { index: index + 1, block: page_break }).ok()?;
                Some(Caret::Block(id))
            }
        }
    }

    /// Add an empty paragraph after block `id`, or at the end when `id` is `None`.
    pub fn insert_paragraph_after(&mut self, id: Option<BlockId>) -> Option<Caret> {
        let index = match id {
            Some(id) => self.doc.block_index(id)? + 1,
            None => self.doc.blocks.len(),
        };
        let block = self.new_block(BlockKind::Paragraph { para: Paragraph::default() });
        let caret = Caret::at(block.id, 0);
        self.apply(Command::InsertBlock { index, block }).ok()?;
        Some(caret)
    }

    /// Delete a whole block (a table goes with its data). The caret moves to the
    /// block that takes its place, or the one above it at the end.
    pub fn delete_block(&mut self, id: BlockId) -> Option<Caret> {
        let index = self.doc.block_index(id)?;
        let cmd = match self.doc.blocks[index].kind {
            BlockKind::Table { table } => Command::RemoveTable { id: table },
            _ => Command::RemoveBlock { id },
        };
        self.apply(cmd).ok()?;
        let near = self.doc.blocks.get(index).or_else(|| self.doc.blocks.get(index.checked_sub(1)?))?;
        Some(self.caret_in(near.id, false))
    }

    /// The caret at the start (or end) of a text block, or a non-text block selected.
    pub fn caret_in(&self, id: BlockId, at_end: bool) -> Caret {
        match self.text_block(id) {
            Some(tb) => Caret::at(id, if at_end { tb.text.len() } else { 0 }),
            None => Caret::Block(id),
        }
    }

    /// The block above (`up`) or below `id`.
    pub fn neighbour(&self, id: BlockId, up: bool) -> Option<BlockId> {
        let index = self.doc.block_index(id)?;
        let other = if up { index.checked_sub(1)? } else { index + 1 };
        self.doc.blocks.get(other).map(|b| b.id)
    }

    /// Move block `id` one place up or down. Returns false at the top or bottom.
    pub fn move_block(&mut self, id: BlockId, up: bool) -> bool {
        let Some(index) = self.doc.block_index(id) else {
            return false;
        };
        let to = if up { index.checked_sub(1) } else { Some(index + 1) };
        match to {
            Some(to) if to < self.doc.blocks.len() => self.apply(Command::MoveBlock { id, to }).is_ok(),
            _ => false,
        }
    }

    pub fn set_block_type(&mut self, id: BlockId, kind: BlockType) -> bool {
        let Some(mut tb) = self.text_block(id) else {
            return false;
        };
        if tb.kind == kind {
            return false;
        }
        tb.kind = kind;
        self.apply(Command::SetBlock { id, kind: tb.to_kind() }).is_ok()
    }

    pub fn set_align(&mut self, id: BlockId, align: Alignment) -> bool {
        let Some(mut tb) = self.text_block(id) else {
            return false;
        };
        if tb.align == align {
            return false;
        }
        tb.align = align;
        self.apply(Command::SetBlock { id, kind: tb.to_kind() }).is_ok()
    }

    /// Turn bold, italic or underline on for characters `start..end` of block `id`,
    /// or off if they all have it already.
    pub fn toggle_style(&mut self, id: BlockId, start: usize, end: usize, prop: StyleProp) -> bool {
        let Some(mut tb) = self.text_block(id) else {
            return false;
        };
        if start >= end {
            return false;
        }
        tb.text.toggle(start, end, prop);
        self.apply(Command::SetBlock { id, kind: tb.to_kind() }).is_ok()
    }

    /// After every change to `doc`: recalculate and update the unsaved-changes flag.
    fn update_dirty(&mut self) {
        self.revision = next_revision();
        self.calc.sync(&self.doc);
        // The id generator only moves forward, so it is not part of "changed".
        let (a, b) = (&self.doc, &self.saved);
        self.dirty = a.meta != b.meta
            || a.page != b.page
            || a.blocks != b.blocks
            || a.tables != b.tables
            || a.charts != b.charts;
    }

    // ---- Files ---------------------------------------------------------

    /// Replace the session with a new, empty document.
    pub fn new_document(&mut self) {
        *self = Self { zoom: self.zoom, show_formulas: self.show_formulas, ..Self::default() };
    }

    /// Replace the session with `doc`, unsaved (used for the sample document).
    pub fn replace_with(&mut self, doc: Document) {
        *self = Self { zoom: self.zoom, show_formulas: self.show_formulas, ..Self::with_document(doc) };
    }

    pub fn open(&mut self, path: &Path) -> Result<(), FileError> {
        let opened = match ledger_io::open_exact(path) {
            Ok(o) => o,
            Err(e) => {
                // Damaged, with a good backup next to it: the app offers to open that.
                let backup = ledger_io::backup_path(path);
                if matches!(e, FileError::Corrupt(_)) && ledger_io::open_exact(&backup).is_ok() {
                    self.damaged = Some(path.to_path_buf());
                }
                return Err(e);
            }
        };
        let notice = opened.from_newer.then(|| {
            Notice::Info(
                "This file was made by a newer version of Ledger. What this version does not know is kept when you save."
                    .into(),
            )
        });
        self.load(opened, path, notice);
        Ok(())
    }

    /// Open the `.bak` of a damaged file, as unsaved changes to `path`: saving repairs the file.
    pub fn open_backup(&mut self, path: &Path) -> Result<(), FileError> {
        let opened = ledger_io::open_exact(&ledger_io::backup_path(path))?;
        let notice = Notice::Error(
            "The file was damaged, so the previous version was opened from its backup. Save to repair it.".into(),
        );
        self.load(opened, path, Some(notice));
        self.dirty = true;
        Ok(())
    }

    fn load(&mut self, opened: ledger_io::Opened, path: &Path, notice: Option<Notice>) {
        *self = Self {
            calc: Calc::new(&opened.doc),
            saved: opened.doc.clone(),
            doc: opened.doc,
            history: History::default(),
            path: Some(path.to_path_buf()),
            dirty: false,
            extras: opened.extras,
            damaged: None,
            revision: next_revision(),
            read_only: false,
            zoom: self.zoom,
            notice,
            typing: None,
            show_formulas: self.show_formulas,
        };
    }

    /// Open a document recovered after a crash: unsaved, from `original` (saving
    /// writes there) or from no file (Save As asks for a name).
    pub fn restore(&mut self, doc: Document, original: Option<PathBuf>) {
        self.replace_with(doc);
        self.path = original;
        // Different from anything on disk, so edits and undo keep it "unsaved".
        self.saved = Document::new(UNTITLED);
        self.dirty = true;
        self.notice = Some(Notice::Info("Recovered the unsaved changes. Save to keep them.".into()));
    }

    /// Save to the current path. Returns `Err(NeedsName)` when Save As is needed instead.
    pub fn save(&mut self) -> Result<Result<(), FileError>, NeedsName> {
        if self.read_only {
            return Err(NeedsName::ReadOnly);
        }
        let Some(path) = self.path.clone() else {
            return Err(NeedsName::NeverSaved);
        };
        Ok(self.write(&path))
    }

    /// Save to `path` (adding `.ldg` if it has no extension) and make it the current file.
    pub fn save_as(&mut self, path: &Path) -> Result<(), FileError> {
        let path = with_ldg_extension(path);
        self.write(&path)?;
        self.path = Some(path);
        self.read_only = false;
        Ok(())
    }

    fn write(&mut self, path: &Path) -> Result<(), FileError> {
        self.typing = None;
        match ledger_io::save_with_extras(&self.doc, path, &self.extras) {
            Ok(()) => {
                self.saved = self.doc.clone();
                self.dirty = false;
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                self.notice = Some(Notice::Info(format!("Saved {name}")));
                Ok(())
            }
            Err(e) => {
                self.notice = Some(Notice::Error(format!("Could not save: {e}")));
                Err(e)
            }
        }
    }

    // ---- Zoom ----------------------------------------------------------

    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    pub fn zoom_in(&mut self) {
        if let Some(z) = ZOOM_STEPS.iter().find(|z| **z > self.zoom + 1e-3) {
            self.zoom = *z;
        }
    }

    pub fn zoom_out(&mut self) {
        if let Some(z) = ZOOM_STEPS.iter().rev().find(|z| **z < self.zoom - 1e-3) {
            self.zoom = *z;
        }
    }

    pub fn zoom_reset(&mut self) {
        self.zoom = 1.0;
    }

    /// Width of the editor column in screen pixels: the page's text width at the current zoom.
    pub fn text_width_px(&self) -> f32 {
        self.doc.page.text_width_mm() * PX_PER_MM * self.zoom
    }
}

pub fn with_ldg_extension(path: &Path) -> PathBuf {
    if path.extension().is_some() { path.to_path_buf() } else { path.with_extension("ldg") }
}

/// The next value of [`Session::revision`]; unique across sessions.
fn next_revision() -> u64 {
    static REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// The backup file kept next to `path`.
pub fn backup_of(path: &Path) -> PathBuf {
    ledger_io::backup_path(path)
}
