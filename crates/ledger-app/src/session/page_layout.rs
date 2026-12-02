//! Sections, report date, logo and watermark on the session (P9-S6). The page
//! setup dialog edits the document's setup or a section break's; either way
//! the change, the report date and a new logo file are one undo step.

use ledger_model::{Block, BlockId, BlockKind, Command, ImageFormat, Media, PageSetup, media_name};

use super::{Notice, Session};

/// What the page setup dialog hands back.
#[derive(Debug, Clone, PartialEq)]
pub struct PageChange {
    /// The section break edited, or `None` for the document's own setup.
    pub section: Option<BlockId>,
    pub page: PageSetup,
    pub restart_at: Option<u32>,
    /// `YYYY-MM-DD`, or empty for none.
    pub report_date: String,
    /// A new logo picture's bytes.
    pub logo: Option<Vec<u8>>,
}

impl Session {
    /// The page setup in force at block `id`: the last section break's above
    /// it, or the document's.
    pub fn page_at(&self, id: BlockId) -> (PageSetup, Option<u32>) {
        let end = self.doc.block_index(id).map_or(self.doc.blocks.len(), |i| i + 1);
        self.doc.blocks[..end]
            .iter()
            .rev()
            .find_map(|b| match &b.kind {
                BlockKind::SectionBreak { page, restart_at } => Some(((**page).clone(), *restart_at)),
                _ => None,
            })
            .unwrap_or_else(|| (self.doc.page.clone(), None))
    }

    /// A section break after block `after` (at the end if `None`); the new
    /// section starts with the setup in force there.
    pub fn insert_section_break(&mut self, after: Option<BlockId>) -> Option<BlockId> {
        if self.is_read_only() {
            return None;
        }
        let index = after.and_then(|a| self.doc.block_index(a)).map_or(self.doc.blocks.len(), |i| i + 1);
        let page = match after {
            Some(a) => self.page_at(a).0,
            None => self.doc.page.clone(),
        };
        let id = self.doc.ids.block();
        let kind = BlockKind::SectionBreak { page: Box::new(page), restart_at: None };
        self.apply(Command::InsertBlock { index, block: Block { id, kind } }).ok()?;
        Some(id)
    }

    /// Apply the page setup dialog: one undo step.
    pub fn change_page(&mut self, mut c: PageChange) -> bool {
        if !c.page.is_valid() {
            self.notice = Some(Notice::Error(format!(
                "Margins leave too little room: the text area must be at least {} mm each way.",
                PageSetup::MIN_TEXT_MM
            )));
            return false;
        }
        let date = Some(c.report_date.trim().to_string()).filter(|d| !d.is_empty());
        if let Some(d) = &date
            && ledger_model::dates::parse(d).is_none()
        {
            self.notice = Some(Notice::Error(format!("\"{d}\" is not a date: write it as YYYY-MM-DD, such as 2026-12-31.")));
            return false;
        }
        let mut cmds = vec![];
        if let Some(bytes) = c.logo.take() {
            let Some(format) = ImageFormat::sniff(&bytes) else {
                self.notice = Some(Notice::Error("Only PNG, JPEG and SVG pictures can be a logo.".into()));
                return false;
            };
            let name = media_name(&bytes, format);
            if !self.doc.media.contains_key(&name) {
                cmds.push(Command::PutMedia { name: name.clone(), media: Some(Media::new(bytes)) });
            }
            c.page.running.logo = Some(name);
        }
        match c.section {
            None if c.page != self.doc.page => cmds.push(Command::SetPage { page: c.page }),
            Some(id) => {
                let kind = BlockKind::SectionBreak { page: Box::new(c.page), restart_at: c.restart_at };
                let same = self.doc.block_index(id).is_some_and(|i| self.doc.blocks[i].kind == kind);
                if !same {
                    cmds.push(Command::SetBlock { id, kind });
                }
            }
            None => {}
        }
        if date != self.doc.meta.report_date {
            cmds.push(Command::SetReportDate { date });
        }
        !cmds.is_empty() && self.apply(Command::Batch(cmds)).is_ok()
    }
}
