//! Tracked changes in Word export (P18-S3): `w:ins` and `w:del` for text and
//! cells. Added and removed rows are marked in their cells; removed ones are
//! named under the table.

use docx_rs::{Delete, Insert, Paragraph, Run};
use ledger_model::review::Markup;
use ledger_model::{Cell, Document};

fn who(doc: &Document, m: Markup) -> (String, String) {
    doc.markup.get(usize::from(m.stamp)).cloned().unwrap_or_default()
}

/// `run` as inserted or deleted by who made the change. A deleted run holds
/// its text as deleted text already.
pub(crate) fn run(p: Paragraph, doc: &Document, m: Markup, run: Run) -> Paragraph {
    let (author, at) = who(doc, m);
    if m.deleted {
        p.add_delete(Delete::new().add_run(run).author(author).date(at))
    } else {
        p.add_insert(Insert::new(run).author(author).date(at))
    }
}

/// A cell's text: a changed cell as the old value deleted and the new one
/// inserted, a cell of a new row or column as inserted.
pub(crate) fn cell(p: Paragraph, doc: &Document, cell: Option<&Cell>, half_pt: usize, new: Run) -> Paragraph {
    let Some(m) = cell.and_then(|c| c.markup.as_deref()) else { return p.add_run(new) };
    let p = match &m.was {
        Some(was) if !was.is_empty() => run(p, doc, Markup { deleted: true, ..m.mark }, Run::new().add_delete_text(was).size(half_pt)),
        _ => p,
    };
    run(p, doc, m.mark, new)
}
