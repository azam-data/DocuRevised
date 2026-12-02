//! Positions and ranges that run across blocks (P8-S3), and the edits on them:
//! delete and style. Every function here only *builds* a [`Command`] from the
//! document as it is (nothing is changed), so the edit is one undo step and goes
//! through `History` like any other.
//!
//! A position counts characters: a live field is one character. In a text block
//! (paragraph or heading) the offset runs `0..=length`. A table, chart or page
//! break has two places, `0` before it and `1` after it.

use crate::styles::CharStyleName;
use crate::{
    Alignment, Block, BlockId, BlockKind, ColId, Command, Document, IdGen, Paragraph, RowId, Run, TableId, TextStyle,
};

/// A place in the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DocPos {
    pub block: BlockId,
    pub offset: usize,
}

impl DocPos {
    pub fn new(block: BlockId, offset: usize) -> Self {
        Self { block, offset }
    }
}

/// A selection: where it started and where it is now (either may come first).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocRange {
    pub anchor: DocPos,
    pub focus: DocPos,
}

impl DocRange {
    pub fn new(anchor: DocPos, focus: DocPos) -> Self {
        Self { anchor, focus }
    }

    /// A caret: nothing selected.
    pub fn caret(pos: DocPos) -> Self {
        Self { anchor: pos, focus: pos }
    }

    pub fn is_collapsed(&self) -> bool {
        self.anchor == self.focus
    }

    /// Start and end in document order, offsets limited to what the blocks hold.
    /// `None` when a block is gone.
    pub fn ordered(&self, doc: &Document) -> Option<(DocPos, DocPos)> {
        let (a, b) = (clamp(doc, self.anchor)?, clamp(doc, self.focus)?);
        let key = |p: &DocPos| (doc.block_index(p.block), p.offset);
        Some(if key(&a) <= key(&b) { (a, b) } else { (b, a) })
    }
}

/// Bold, italic or underline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleProp {
    Bold,
    Italic,
    Underline,
    /// The character styles (P9-S1).
    Strong,
    Emphasis,
}

impl StyleProp {
    pub fn get(self, s: &TextStyle) -> bool {
        match self {
            StyleProp::Bold => s.bold,
            StyleProp::Italic => s.italic,
            StyleProp::Underline => s.underline,
            StyleProp::Strong => s.char_style == Some(CharStyleName::Strong),
            StyleProp::Emphasis => s.char_style == Some(CharStyleName::Emphasis),
        }
    }

    pub fn set(self, s: &mut TextStyle, on: bool) {
        match self {
            StyleProp::Bold => s.bold = on,
            StyleProp::Italic => s.italic = on,
            StyleProp::Underline => s.underline = on,
            StyleProp::Strong | StyleProp::Emphasis => {
                let name = if self == StyleProp::Strong { CharStyleName::Strong } else { CharStyleName::Emphasis };
                if on {
                    s.char_style = Some(name);
                } else if s.char_style == Some(name) {
                    s.char_style = None;
                }
            }
        }
    }
}

/// One character of a paragraph: a letter with its look, or a live field.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Item {
    Ch(char, TextStyle),
    Field(TableId, RowId, ColId),
    Ref(BlockId, bool),
    Note(String),
}

pub(crate) fn items(p: &Paragraph) -> Vec<Item> {
    let mut out = Vec::new();
    for run in &p.runs {
        match run {
            Run::Text { text, style } => out.extend(text.chars().map(|c| Item::Ch(c, *style))),
            Run::Field { table, row, col } => out.push(Item::Field(*table, *row, *col)),
            Run::Ref { block, page } => out.push(Item::Ref(*block, *page)),
            Run::Note { text } => out.push(Item::Note(text.clone())),
        }
    }
    out
}

/// Runs for the model: neighbouring letters with the same look share one run.
pub(crate) fn runs(items: &[Item]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for item in items {
        match item.clone() {
            Item::Field(table, row, col) => runs.push(Run::Field { table, row, col }),
            Item::Ref(block, page) => runs.push(Run::Ref { block, page }),
            Item::Note(text) => runs.push(Run::Note { text }),
            Item::Ch(c, style) => match runs.last_mut() {
                Some(Run::Text { text, style: s }) if *s == style => text.push(c),
                _ => runs.push(Run::Text { text: c.to_string(), style }),
            },
        }
    }
    runs
}

impl Paragraph {
    /// Number of characters (a field counts as one).
    pub fn char_len(&self) -> usize {
        self.runs
            .iter()
            .map(|r| match r {
                Run::Text { text, .. } => text.chars().count(),
                Run::Field { .. } | Run::Ref { .. } | Run::Note { .. } => 1,
            })
            .sum()
    }

    /// The characters `start..end` with the same alignment.
    pub fn slice(&self, start: usize, end: usize) -> Paragraph {
        let all = items(self);
        let end = end.min(all.len());
        Paragraph { runs: runs(&all[start.min(end)..end]), ..self.clone() }
    }
}

pub(crate) fn para_of(kind: &BlockKind) -> Option<&Paragraph> {
    match kind {
        BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } => Some(para),
        _ => None,
    }
}

/// The same kind of text block with other content.
pub(crate) fn with_para(kind: &BlockKind, para: Paragraph) -> BlockKind {
    match kind {
        BlockKind::Heading { level, .. } => BlockKind::Heading { level: *level, para },
        _ => BlockKind::Paragraph { para },
    }
}

/// The length of a block in positions: characters for text, 1 for the rest.
pub fn block_len(kind: &BlockKind) -> usize {
    para_of(kind).map_or(1, Paragraph::char_len)
}

/// `pos` with its offset limited to what its block holds; `None` if the block is gone.
pub fn clamp(doc: &Document, pos: DocPos) -> Option<DocPos> {
    let i = doc.block_index(pos.block)?;
    Some(DocPos { block: pos.block, offset: pos.offset.min(block_len(&doc.blocks[i].kind)) })
}

/// The position at the end of block `i` (after its last character, or after the block).
pub fn end_of(doc: &Document, i: usize) -> DocPos {
    DocPos { block: doc.blocks[i].id, offset: block_len(&doc.blocks[i].kind) }
}

fn remove_cmd(b: &Block) -> Command {
    match b.kind {
        BlockKind::Table { table } => Command::RemoveTable { id: table },
        _ => Command::RemoveBlock { id: b.id },
    }
}

/// Where the caret goes when blocks `first..=last` are gone: the start of the
/// block after them, else the end of the one before. If the document would be
/// empty a new paragraph is added to `cmds`.
fn after_removal(doc: &Document, ids: &mut IdGen, first: usize, last: usize, cmds: &mut Vec<Command>) -> DocPos {
    if let Some(next) = doc.blocks.get(last + 1) {
        return DocPos::new(next.id, 0);
    }
    if let Some(i) = first.checked_sub(1) {
        return end_of(doc, i);
    }
    let id = ids.block();
    cmds.push(Command::InsertBlock { index: 0, block: Block { id, kind: BlockKind::Paragraph { para: Paragraph::default() } } });
    DocPos::new(id, 0)
}

/// Delete the selection. Text between the two ends goes, blocks entirely inside
/// go (a table with its data), and the text after the end joins the block the
/// selection started in, which keeps its kind. Returns the command and where
/// the caret goes; `None` if nothing is selected. `ids` hands out the id of a
/// paragraph added when everything was deleted.
pub fn delete_range(doc: &Document, ids: &mut IdGen, range: DocRange) -> Option<(Command, DocPos)> {
    let (s, e) = range.ordered(doc)?;
    if s == e {
        return None;
    }
    let (si, ei) = (doc.block_index(s.block)?, doc.block_index(e.block)?);
    let mut cmds = Vec::new();
    let caret;
    if si == ei {
        let b = &doc.blocks[si];
        if let Some(p) = para_of(&b.kind) {
            let mut all = items(p);
            all.drain(s.offset..e.offset);
            cmds.push(Command::SetBlock { id: b.id, kind: with_para(&b.kind, Paragraph { runs: runs(&all), ..p.clone() }) });
            caret = s;
        } else {
            cmds.push(remove_cmd(b));
            caret = after_removal(doc, ids, si, si, &mut cmds);
        }
    } else {
        for b in &doc.blocks[si + 1..ei] {
            cmds.push(remove_cmd(b));
        }
        let (sb, eb) = (&doc.blocks[si], &doc.blocks[ei]);
        let head = para_of(&sb.kind).map(|p| (p, items(p)[..s.offset].to_vec()));
        let tail = para_of(&eb.kind).map(|p| items(p)[e.offset..].to_vec());
        match (head, tail) {
            (Some((p, mut h)), Some(t)) => {
                h.extend(t);
                cmds.push(Command::SetBlock { id: sb.id, kind: with_para(&sb.kind, Paragraph { runs: runs(&h), ..p.clone() }) });
                cmds.push(remove_cmd(eb));
                caret = s;
            }
            (Some((p, h)), None) => {
                cmds.push(Command::SetBlock { id: sb.id, kind: with_para(&sb.kind, Paragraph { runs: runs(&h), ..p.clone() }) });
                if e.offset == 1 {
                    cmds.push(remove_cmd(eb));
                }
                caret = s;
            }
            (None, Some(t)) => {
                if s.offset == 0 {
                    cmds.push(remove_cmd(sb));
                }
                let p = para_of(&eb.kind)?;
                cmds.push(Command::SetBlock { id: eb.id, kind: with_para(&eb.kind, Paragraph { runs: runs(&t), ..p.clone() }) });
                caret = DocPos::new(eb.id, 0);
            }
            (None, None) => {
                let from = if s.offset == 0 { si } else { si + 1 };
                let to = if e.offset == 1 { ei } else { ei - 1 };
                if s.offset == 0 {
                    cmds.push(remove_cmd(sb));
                }
                if e.offset == 1 {
                    cmds.push(remove_cmd(eb));
                }
                caret = if from > to { s } else { after_removal(doc, ids, from, to, &mut cmds) };
            }
        }
    }
    Some((Command::Batch(cmds), caret))
}

/// The characters of text block `i` that the range `s..e` covers, as `a..b`.
pub(crate) fn covered(doc: &Document, i: usize, si: usize, ei: usize, s: DocPos, e: DocPos) -> Option<(usize, usize)> {
    let len = para_of(&doc.blocks[i].kind)?.char_len();
    let a = if i == si { s.offset } else { 0 };
    let b = if i == ei { e.offset } else { len };
    (a < b).then_some((a, b))
}

/// Turn bold, italic or underline on for everything selected, or off if all of
/// it has it already (fields do not count). One undo step across blocks.
pub fn style_range(doc: &Document, range: DocRange, prop: StyleProp) -> Option<Command> {
    let (s, e) = range.ordered(doc)?;
    let (si, ei) = (doc.block_index(s.block)?, doc.block_index(e.block)?);
    let mut parts = Vec::new();
    let mut letters = 0;
    let mut all_on = true;
    for i in si..=ei {
        let Some((a, b)) = covered(doc, i, si, ei, s, e) else { continue };
        let p = para_of(&doc.blocks[i].kind)?;
        let all = items(p);
        for item in &all[a..b] {
            if let Item::Ch(_, style) = item {
                letters += 1;
                all_on &= prop.get(style);
            }
        }
        parts.push((i, a, b, all));
    }
    if letters == 0 {
        return None;
    }
    let cmds: Vec<Command> = parts
        .into_iter()
        .filter_map(|(i, a, b, mut all)| {
            let before = all.clone();
            for item in &mut all[a..b] {
                if let Item::Ch(_, style) = item {
                    prop.set(style, !all_on);
                }
            }
            let b = &doc.blocks[i];
            (all != before).then(|| Command::SetBlock {
                id: b.id,
                kind: with_para(&b.kind, Paragraph { runs: runs(&all), ..para_of(&b.kind).cloned().unwrap_or_default() }),
            })
        })
        .collect();
    (!cmds.is_empty()).then_some(Command::Batch(cmds))
}

/// Set the alignment of every paragraph and heading the range touches (a caret
/// touches its own block).
pub fn align_range(doc: &Document, range: DocRange, align: Alignment) -> Option<Command> {
    let (s, e) = range.ordered(doc)?;
    let (si, ei) = (doc.block_index(s.block)?, doc.block_index(e.block)?);
    let cmds: Vec<Command> = (si..=ei)
        .filter_map(|i| {
            let b = &doc.blocks[i];
            let p = para_of(&b.kind)?;
            (p.align != align).then(|| Command::SetBlock { id: b.id, kind: with_para(&b.kind, Paragraph { align, ..p.clone() }) })
        })
        .collect();
    (!cmds.is_empty()).then_some(Command::Batch(cmds))
}

/// The text of every block in `range`, in order (test and plain-text helper):
/// text blocks as their characters with a field as `\u{FFFC}`.
pub fn text_in(doc: &Document, range: DocRange) -> Option<String> {
    let (s, e) = range.ordered(doc)?;
    let (si, ei) = (doc.block_index(s.block)?, doc.block_index(e.block)?);
    let mut out = Vec::new();
    for i in si..=ei {
        if let Some(p) = para_of(&doc.blocks[i].kind) {
            let a = if i == si { s.offset } else { 0 };
            let b = if i == ei { e.offset } else { p.char_len() };
            let text: String = items(p)[a.min(b)..b]
                .iter()
                .map(|it| match it {
                    Item::Ch(c, _) => *c,
                    Item::Field(..) | Item::Ref(..) | Item::Note(..) => '\u{FFFC}',
                })
                .collect();
            out.push(text);
        }
    }
    Some(out.join("\n"))
}
