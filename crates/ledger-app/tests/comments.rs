//! P18-S1: review comments.
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ledger_app::comments_ui::CommentCmd;
use ledger_app::more_actions::More;
use ledger_app::{Action, FilePicker, LedgerApp, Session};
use ledger_model::comments::{self, Anchor, CellAnchor};
use ledger_model::{Block, BlockKind, Command, DocPos, DocRange, Document, Paragraph, sample};

fn doc() -> Document {
    let mut doc = Document::new("t");
    for t in ["Deposits grew this month.", "Advances held their level."] {
        let id = doc.ids.block();
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(t) } });
    }
    doc
}

fn range(s: &Session, b: usize, a: usize, e: usize) -> DocRange {
    let id = s.doc.blocks[b].id;
    DocRange::new(DocPos::new(id, a), DocPos::new(id, e))
}

fn places(s: &Session) -> Vec<(u32, usize, usize)> {
    comments::shown(&s.doc)
        .into_iter()
        .map(|(id, a)| match a {
            Anchor::Text(r) => (id, r.anchor.offset, r.focus.offset),
            Anchor::Cell(_) => (id, 0, 0),
        })
        .collect()
}

#[test]
fn a_comment_follows_its_text_and_undoes() {
    let mut s = Session::with_document(doc());
    let id = s.add_comment(range(&s, 0, 0, 8), "Why?").unwrap();
    assert_eq!(places(&s), [(id, 0, 8)]);
    // A second comment may not overlap the first.
    assert_eq!(s.add_comment(range(&s, 0, 3, 12), "again"), None);
    s.insert_text(range(&s, 0, 0, 0), "All ").unwrap();
    assert_eq!(places(&s), [(id, 4, 12)]);
    assert!(s.reply_comment(id, "Rates.") && s.resolve_comment(id, true));
    assert_eq!(s.doc.comments[&id].replies.len(), 1);
    assert!(s.delete_comment(id));
    assert!(places(&s).is_empty() && s.doc.comments.is_empty());
    assert!(s.undo());
    assert_eq!(places(&s), [(id, 4, 12)]);
    // Deleting the text hides the comment; undo brings it back.
    s.delete_range(range(&s, 0, 4, 12)).unwrap();
    assert!(places(&s).is_empty());
    s.undo();
    assert_eq!(places(&s).len(), 1);
}

#[test]
fn a_copy_drops_the_comment_and_a_cut_keeps_it() {
    let mut s = Session::with_document(doc());
    let id = s.add_comment(range(&s, 0, 0, 8), "Why?").unwrap();
    let copy = s.copy_range(range(&s, 0, 0, 8)).unwrap();
    s.paste(range(&s, 1, 0, 0).anchor, &copy).unwrap();
    assert_eq!(places(&s), [(id, 0, 8)]);
    let (cut, _) = s.cut_range(range(&s, 0, 0, 8)).unwrap();
    assert!(places(&s).is_empty());
    s.paste(range(&s, 1, 0, 0).anchor, &cut).unwrap();
    let shown = comments::shown(&s.doc);
    assert!(matches!(shown[..], [(k, Anchor::Text(r))] if k == id && r.anchor.block == s.doc.blocks[1].id));
}

#[test]
fn a_cell_comment_stays_with_its_row_and_is_saved() {
    let mut s = Session::with_document(sample::document());
    let t = s.doc.tables.values().next().unwrap().clone();
    let cell = CellAnchor { table: t.id, row: t.rows[1], col: t.columns[1].id };
    let id = s.add_cell_comment(cell, "Check this figure").unwrap();
    assert!(s.is_dirty(), "a comment is an unsaved change");
    s.apply(Command::DeleteRow { table: t.id, row: t.rows[1] }).unwrap();
    assert!(comments::shown(&s.doc).is_empty());
    s.undo();
    assert_eq!(comments::shown(&s.doc), [(id, Anchor::Cell(cell))]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("c.ldg");
    ledger_io::save(&s.doc, &path).unwrap();
    let back = ledger_io::open(&path).unwrap();
    assert_eq!(back.manifest.minimum_reader_version, 11);
    assert_eq!(back.doc.comments, s.doc.comments);
}

struct NoPicker;
impl FilePicker for NoPicker {
    fn pick_open(&mut self) -> Option<std::path::PathBuf> {
        None
    }
    fn pick_save(&mut self, _: &str) -> Option<std::path::PathBuf> {
        None
    }
}

#[test]
fn the_pane_lists_replies_and_resolves() {
    let mut s = Session::with_document(doc());
    s.add_comment(range(&s, 0, 0, 8), "Why did they grow?").unwrap();
    let mut h = Harness::builder().with_size(eframe::egui::Vec2::new(1200.0, 800.0)).build_ui_state(
        |ui, app: &mut LedgerApp| app.show(ui),
        LedgerApp::new(s, Box::new(NoPicker)),
    );
    h.run_steps(3);
    let ctx = h.ctx.clone();
    h.state_mut().run(&ctx, Action::More(More::Comment(CommentCmd::Next)));
    h.run_steps(3);
    h.get_by_label("Why did they grow?");
    h.get_by_label("Resolve").click();
    h.run_steps(3);
    assert!(h.state().session.doc.comments.values().all(|c| c.resolved));
    h.get_by_label("Reopen");
}

#[test]
fn word_export_has_the_comments_and_replies() {
    use std::io::Read;
    let mut s = Session::with_document(doc());
    let id = s.add_comment(range(&s, 0, 0, 8), "Why did they grow?").unwrap();
    s.reply_comment(id, "Rates went up.");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("c.docx");
    ledger_app::export::export_docx(&s, &path).unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut part = |name: &str| {
        let mut out = String::new();
        zip.by_name(name).unwrap().read_to_string(&mut out).unwrap();
        out
    };
    let comments = part("word/comments.xml");
    assert!(comments.contains("Why did they grow?") && comments.contains("Rates went up."));
    let body = part("word/document.xml");
    assert_eq!(body.matches("commentRangeStart").count(), 2);
    assert!(part("word/commentsExtended.xml").contains("paraIdParent"));
}
