//! Captions and cross-references in Word (P9-S4). A caption is "Table " and a
//! `SEQ Table` field, inside a bookmark `_Ref<id>`; a heading carries the same
//! bookmark round its text. A reference is a `REF` or `PAGEREF` field to that
//! bookmark, with the value Ledger shows as the field's result, so the file
//! reads right before Word updates its fields.

use docx_rs::{Docx, FieldCharType, Footnote, InstrText, Paragraph, Run, TableOfContents, TableOfContentsItem};
use ledger_model::captions::{MISSING_REF, ref_text};
use ledger_model::contents::entries;
use ledger_model::{BlockId, CaptionKind, ContentsKind, Document};

use std::collections::HashMap;

pub(crate) fn bookmark(id: BlockId) -> String {
    format!("_Ref{}", id.0)
}

/// A field: `instr` with `shown` as its result.
fn field(instr: String, shown: &str) -> Vec<Run> {
    vec![
        Run::new().add_field_char(FieldCharType::Begin, false),
        Run::new().add_instr_text(InstrText::Unsupported(instr)),
        Run::new().add_field_char(FieldCharType::Separate, false),
        Run::new().add_text(shown),
        Run::new().add_field_char(FieldCharType::End, false),
    ]
}

/// The start of a caption paragraph: the bookmarked label "Table 2" then ": ".
pub fn caption_head(mut p: Paragraph, block: BlockId, kind: CaptionKind, label: &str) -> Paragraph {
    let number = label.rsplit(' ').next().unwrap_or("1");
    p = p.add_bookmark_start(block.0 as usize, bookmark(block)).add_run(Run::new().add_text(format!("{} ", kind.word())));
    for r in field(format!(" SEQ {} \\* ARABIC ", kind.word()), number) {
        p = p.add_run(r);
    }
    p.add_bookmark_end(block.0 as usize).add_run(Run::new().add_text(": "))
}

/// A heading's text inside its bookmark, so references can point at it.
pub fn bookmarked(p: Paragraph, block: BlockId, body: impl FnOnce(Paragraph) -> Paragraph) -> Paragraph {
    body(p.add_bookmark_start(block.0 as usize, bookmark(block))).add_bookmark_end(block.0 as usize)
}

/// The runs of a reference to `target`: its label or text, or its page.
pub fn ref_runs(doc: &Document, labels: &HashMap<BlockId, String>, target: BlockId, page: bool) -> Vec<Run> {
    let Some(text) = ref_text(doc, labels, target) else {
        return vec![Run::new().add_text(MISSING_REF)];
    };
    if page {
        field(format!(" PAGEREF {} \\h ", bookmark(target)), "1")
    } else {
        field(format!(" REF {} \\h ", bookmark(target)), &text)
    }
}

/// A footnote (P9-S5): Word numbers it and puts its words at the page foot.
pub fn footnote_run(text: &str) -> Run {
    let note = Footnote::new().add_content(Paragraph::new().add_run(Run::new().add_text(text)));
    Run::new().add_footnote_reference(note)
}

/// A contents block as a Word table-of-contents field (P9-S5): headings 1-3,
/// or the captions of one kind. The lines are written out with their links so
/// the file reads right at once; Word fills in the pages when it updates fields.
pub fn add_contents(d: Docx, doc: &Document, kind: ContentsKind) -> Docx {
    let toc = match kind {
        ContentsKind::Headings => TableOfContents::new().heading_styles_range(1, 3),
        ContentsKind::Tables => TableOfContents::with_instr_text("TOC \\h \\z \\c \"Table\""),
        ContentsKind::Figures => TableOfContents::with_instr_text("TOC \\h \\z \\c \"Figure\""),
    };
    let mut toc = toc.hyperlink().alias(kind.title()).dirty();
    for e in entries(doc, kind) {
        toc = toc.add_item(TableOfContentsItem::new().text(e.text).toc_key(bookmark(e.block)).level(e.level as usize).page_ref(""));
    }
    let title = Paragraph::new().add_run(Run::new().add_text(kind.title()).bold());
    d.add_paragraph(title).add_table_of_contents(toc)
}
