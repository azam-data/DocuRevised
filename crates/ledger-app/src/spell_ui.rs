//! Spell check on the page (P16-S2): the wavy underline, the suggestions in the
//! right-click menu, and the Review tab's commands.

use eframe::egui::{self, Color32, Rect, Stroke, Ui, pos2};
use ledger_layout::Layout;
use ledger_model::{BlockId, Command, DocPos, DocRange, Language};

use crate::app::LedgerApp;
use crate::preview::Preview;
use crate::rich::StyledText;
use crate::session::{BlockType, Caret, Session};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellCmd {
    Next,
    Language(Language),
}

/// A misspelled word the user right-clicked.
pub(crate) struct Misspelled {
    block: BlockId,
    from: usize,
    to: usize,
    word: String,
    suggestions: Vec<String>,
}

/// The misspelled words of one block. Code blocks are not prose.
fn mistakes(preview: &Preview, session: &Session, block: BlockId) -> Vec<(usize, usize)> {
    let Some(tb) = session.text_block(block) else { return vec![] };
    if !matches!(tb.kind, BlockType::Paragraph | BlockType::Heading(_)) {
        return vec![];
    }
    preview.speller.mistakes(session.doc.language, &tb.text.text)
}

/// Underline the misspelled words of the blocks on one page.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint(ui: &Ui, preview: &mut Preview, session: &Session, blocks: &[u64], layout: &Layout, page: usize, rect: Rect, scale: f32) {
    if session.doc.language == Language::Off || session.is_read_only() {
        return;
    }
    let key = (session.revision(), preview.speller.revision);
    if preview.spelled.0 != key {
        preview.spelled = (key, Default::default());
    }
    for &b in blocks {
        if !preview.spelled.1.contains_key(&b) {
            let found = mistakes(preview, session, BlockId(b));
            preview.spelled.1.insert(b, found);
        }
        for &(from, to) in &preview.spelled.1[&b] {
            let (s, e) = (DocPos::new(BlockId(b), from), DocPos::new(BlockId(b), to));
            for r in crate::page_input::selection_rects(layout, page, s, e, rect, scale) {
                wave(ui, r, scale);
            }
        }
    }
}

fn wave(ui: &Ui, r: Rect, scale: f32) {
    let (step, high) = (1.6 * scale, 1.0 * scale);
    let y = r.bottom();
    let n = (r.width() / step).ceil().max(1.0) as usize;
    let points = (0..=n)
        .map(|i| pos2((r.left() + i as f32 * step).min(r.right()), y - if i % 2 == 0 { 0.0 } else { high }))
        .collect();
    ui.painter().add(egui::Shape::line(points, Stroke::new(1.0, Color32::from_rgb(210, 30, 30))));
}

/// The misspelled word at `pos`, with suggestions.
pub(crate) fn at(preview: &Preview, session: &Session, pos: DocPos) -> Option<Misspelled> {
    let (from, to) = mistakes(preview, session, pos.block)
        .into_iter()
        .find(|(a, b)| (*a..=*b).contains(&pos.offset))?;
    let word: String = session.text_block(pos.block)?.text.text.chars().skip(from).take(to - from).collect();
    let suggestions = preview.speller.suggest(session.doc.language, &word);
    Some(Misspelled { block: pos.block, from, to, word, suggestions })
}

pub(crate) enum Choice {
    Replace(String),
    Ignore,
    Add,
}

/// The entries at the top of the page's right-click menu.
pub(crate) fn menu(ui: &mut Ui, found: &Misspelled) -> Option<Choice> {
    let mut choice = None;
    if found.suggestions.is_empty() {
        ui.add_enabled(false, egui::Button::new("No suggestions"));
    }
    for s in &found.suggestions {
        if ui.button(s).clicked() {
            choice = Some(Choice::Replace(s.clone()));
        }
    }
    if ui.button("Ignore word").clicked() {
        choice = Some(Choice::Ignore);
    }
    if ui.button("Add to dictionary").clicked() {
        choice = Some(Choice::Add);
    }
    ui.separator();
    choice
}

pub(crate) fn apply(preview: &mut Preview, session: &mut Session, found: &Misspelled, choice: Choice) {
    match choice {
        Choice::Replace(word) => {
            if let Some(caret) = session.replace_word(found.block, found.from, found.to, &found.word, &word) {
                preview.set_selection(Some(DocRange::caret(DocPos::new(found.block, caret))));
            }
        }
        Choice::Ignore => preview.speller.ignore(&found.word),
        Choice::Add => preview.speller.add(&found.word),
    }
}

impl Session {
    /// Put `with` where `word` stands at `from..to`, in the word's style, as
    /// one undo step. Returns the offset after it.
    pub fn replace_word(&mut self, block: BlockId, from: usize, to: usize, word: &str, with: &str) -> Option<usize> {
        let tb = self.text_block(block)?;
        let chars: Vec<char> = tb.text.text.chars().collect();
        if chars.get(from..to)?.iter().collect::<String>() != word {
            return None;
        }
        let text: String = chars[..from].iter().copied().chain(with.chars()).chain(chars[to..].iter().copied()).collect();
        let mut attrs = tb.text.attrs[..from].to_vec();
        attrs.extend(std::iter::repeat_n(tb.text.attrs[from].clone(), with.chars().count()));
        attrs.extend_from_slice(&tb.text.attrs[to..]);
        let caret = from + with.chars().count();
        self.end_typing();
        self.type_text(block, StyledText { text, attrs }, caret);
        self.end_typing();
        Some(caret)
    }
}

impl LedgerApp {
    pub(crate) fn spell_command(&mut self, cmd: SpellCmd) {
        match cmd {
            SpellCmd::Language(language) => {
                if language != self.session.doc.language {
                    let _ = self.session.apply(Command::SetLanguage { language });
                }
            }
            SpellCmd::Next => self.next_mistake(),
        }
    }

    /// Select the next misspelled word after the caret, going round at the end.
    fn next_mistake(&mut self) {
        let blocks: Vec<BlockId> = self.session.doc.blocks.iter().map(|b| b.id).collect();
        let here = self.preview.selection().and_then(|r| r.ordered(&self.session.doc)).map(|(_, e)| e);
        let start = here.and_then(|p| self.session.doc.block_index(p.block)).unwrap_or(0);
        let after = here.map_or(0, |p| p.offset);
        for step in 0..=blocks.len() {
            let Some(&b) = blocks.get((start + step) % blocks.len().max(1)) else { break };
            let found = mistakes(&self.preview, &self.session, b).into_iter().find(|(from, _)| step > 0 || *from >= after);
            if let Some((from, to)) = found {
                self.preview.set_selection(Some(DocRange::new(DocPos::new(b, from), DocPos::new(b, to))));
                self.editor.focus = Some(Caret::Text { block: b, start: from, end: to });
                self.editor.scroll_to = Some(b);
                return;
            }
        }
        self.session.notice = Some(crate::session::Notice::Info("No misspelled words.".into()));
    }
}
