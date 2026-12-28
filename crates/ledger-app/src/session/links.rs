//! Hyperlinks and inserted text on the session (P9-S11). No egui.

use ledger_model::direct;
use ledger_model::links::{self, Link};
use ledger_model::{Command, DocPos, DocRange, Fragment, Paragraph, Piece, Run, TextStyle};

use super::Session;

impl Session {
    /// Link the text in `r` to `link`, or with `None` take its links off. One undo step.
    pub fn set_link(&mut self, r: DocRange, link: Option<Link>) -> bool {
        if self.is_read_only() {
            return false;
        }
        self.end_typing();
        let (id, add) = match link {
            None => (None, None),
            Some(l) => match self.doc.links.iter().find(|(_, x)| **x == l) {
                Some((k, _)) => (Some(*k), None),
                None => {
                    let k = links::next_id(&self.doc);
                    (Some(k), Some(Command::SetLink { id: k, link: Some(l) }))
                }
            },
        };
        let Some(restyle) = direct::restyle_range(&self.doc, r, &move |s| s.link = id) else { return false };
        let cmd = match add {
            Some(c) => Command::Batch(vec![c, restyle]),
            None => restyle,
        };
        self.apply(cmd).is_ok()
    }

    /// Put `text`, linked to `link`, at `at`. Returns the caret after it.
    pub fn insert_link(&mut self, at: DocPos, text: &str, link: Link) -> Option<DocPos> {
        if text.is_empty() {
            return None;
        }
        let style = TextStyle { link: Some(0), ..TextStyle::default() };
        let para = Paragraph { runs: vec![Run::Text { text: text.into(), style }], ..Paragraph::default() };
        let frag = Fragment { pieces: vec![Piece::Text { heading: None, para }], links: [(0, link)].into(), ..Fragment::default() };
        self.end_typing();
        self.paste(at, &frag)
    }

    /// The link at `pos`: the text it covers and where it goes.
    pub fn link_at(&self, pos: DocPos) -> Option<(DocRange, Link)> {
        let (r, id) = links::link_span(&self.doc, pos)?;
        Some((r, self.doc.links.get(&id)?.clone()))
    }

    /// Type `text` in place of `r` (Insert > Symbol). Returns the caret after it.
    pub fn insert_text(&mut self, r: DocRange, text: &str) -> Option<DocPos> {
        if self.is_read_only() {
            return None;
        }
        self.end_typing();
        let at = match r.ordered(&self.doc) {
            Some((a, b)) if a != b => self.delete_range(r)?,
            Some((a, _)) => a,
            None => return None,
        };
        let style = direct::style_at(&self.doc, DocRange::caret(at)).map(|s| TextStyle { link: None, ..s }).unwrap_or_default();
        let para = Paragraph { runs: vec![Run::Text { text: text.into(), style }], ..Paragraph::default() };
        self.paste(at, &Fragment { pieces: vec![Piece::Text { heading: None, para }], ..Fragment::default() })
    }
}
