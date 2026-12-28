//! P18-S2: Track Changes through the session: typing, tables, undo, files.
use ledger_app::Session;
use ledger_app::rich::StyledText;
use ledger_layout::bench;
use ledger_model::review::ChangeKind::{self, *};
use ledger_model::*;

fn doc() -> Document {
    let mut doc = Document::new("t");
    for t in ["Deposits grew this month.", "Advances held their level."] {
        let id = doc.ids.block();
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(t) } });
    }
    doc
}

fn list(s: &Session) -> Vec<(ChangeKind, String)> {
    s.changes().into_iter().map(|c| (c.kind, c.text)).collect()
}

fn text(s: &Session, b: usize) -> String {
    s.text_block(s.doc.blocks[b].id).unwrap().text.text
}

/// Type `more` at `at` in block `b`, a letter at a time.
fn type_in(s: &mut Session, b: usize, at: usize, more: &str) {
    let id = s.doc.blocks[b].id;
    for (n, c) in more.chars().enumerate() {
        let mut t: StyledText = s.text_block(id).unwrap().text;
        let tail = t.split_off(at + n);
        t.append(StyledText::plain(&c.to_string()));
        t.append(tail);
        s.type_text(id, t, at + n + 1);
    }
}

fn opened(path: &std::path::Path) -> Session {
    let mut s = Session::default();
    s.open_anyway(path, false).unwrap(); // the first session still has it open
    s
}

fn blocks_and_tables(d: &Document) -> (Vec<Block>, std::collections::BTreeMap<TableId, Table>) {
    (d.blocks.clone(), d.tables.clone())
}

#[test]
fn typing_is_one_change_and_undoes_by_word() {
    let mut s = Session::with_document(doc());
    type_in(&mut s, 0, 0, "Oh ");
    assert!(s.changes().is_empty(), "not tracked yet");
    assert!(s.set_tracking(true) && s.is_dirty() && !s.set_tracking(true));
    type_in(&mut s, 0, 3, "all core ");
    assert_eq!(list(&s), [(Inserted, "all core ".into())]);
    s.undo();
    assert_eq!((text(&s, 0).as_str(), list(&s)), ("Oh all Deposits grew this month.", vec![(Inserted, "all ".into())]));
    s.redo();
    assert_eq!(list(&s), [(Inserted, "all core ".into())]);
    // Deleting what was just typed leaves nothing.
    let id = s.doc.blocks[0].id;
    s.delete_range(DocRange::new(DocPos::new(id, 3), DocPos::new(id, 12))).unwrap();
    assert!(s.changes().is_empty());
    s.delete_range(DocRange::new(DocPos::new(id, 0), DocPos::new(id, 3))).unwrap();
    assert_eq!(list(&s), [(Deleted, "Oh ".into())]);
    let c = s.changes().remove(0);
    assert!(s.answer_change(&c, false));
    assert!(text(&s, 0).starts_with("Oh Deposits") && s.changes().is_empty());
    s.undo();
    assert!(text(&s, 0).starts_with("Deposits") && s.changes().len() == 1);
    // Tracking off: the change waits, new edits are not recorded.
    assert!(s.set_tracking(false));
    type_in(&mut s, 1, 0, "Net ");
    assert_eq!(list(&s), [(Deleted, "Oh ".into())]);
    assert!(s.answer_all_changes(false) && !s.answer_all_changes(false));
    assert_eq!((text(&s, 0).as_str(), text(&s, 1).as_str()), ("Oh Deposits grew this month.", "Net Advances held their level."));
    assert!(s.doc.review.is_none(), "nothing left to keep");
}

#[test]
fn cells_and_rows_come_back_with_their_totals() {
    let mut s = Session::with_document(sample::document());
    s.set_tracking(true);
    let before = blocks_and_tables(&s.doc);
    let t = s.doc.tables.values().next().unwrap().clone();
    let (row, col) = t
        .cells
        .iter()
        .find(|(k, c)| matches!(c.input, CellInput::Number(_)) && t.row_index(k.0) > Some(1))
        .map(|(k, _)| (k.0, k.1))
        .unwrap();
    let values = s.calc().values();
    let was = ledger_calc::show::cell_shown(s.calc(), &t, row, col);
    assert!(s.set_cell_text(t.id, row, col, "12345"));
    assert_eq!(list(&s), [(CellChanged, was)]);
    assert!(s.delete_rows(t.id, &[t.rows[1]]));
    assert!(list(&s).contains(&(RowsDeleted, "1 row".into())), "{:?}", list(&s));

    // Saved and opened again, the changes are still there to answer.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.ldg");
    let after = blocks_and_tables(&s.doc);
    assert!(s.save_as(&path).is_ok());
    let mut o = opened(&path);
    assert!(o.tracking() && !o.is_dirty());
    assert_eq!((o.doc.review.clone(), list(&o)), (s.doc.review.clone(), list(&s)));
    assert_eq!(ledger_io::read_manifest(&path).unwrap().minimum_reader_version, 12);
    for s in [&mut s, &mut o] {
        assert!(s.answer_all_changes(false));
        assert!(blocks_and_tables(&s.doc) == before && s.calc().values() == values && s.tracking());
        s.undo();
        assert!(blocks_and_tables(&s.doc) == after);
        assert!(s.answer_all_changes(true));
        assert!(blocks_and_tables(&s.doc) == after && s.changes().is_empty());
    }
}

#[test]
fn a_deleted_picture_is_saved_until_the_deletion_is_accepted() {
    let mut s = Session::with_document(doc());
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"></svg>"#.to_vec();
    let id = s.insert_image(None, svg).unwrap();
    s.set_tracking(true);
    s.apply(Command::RemoveBlock { id }).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.ldg");
    assert!(s.save_as(&path).is_ok());
    assert_eq!(opened(&path).doc.media.len(), 1);
    assert!(s.answer_all_changes(true) && s.save_as(&path).is_ok());
    assert_eq!(opened(&path).doc.media.len(), 0);
}

#[test]
fn a_new_period_starts_without_changes() {
    let mut s = Session::with_document(doc());
    s.set_tracking(true);
    type_in(&mut s, 0, 0, "Now ");
    let opts = ledger_app::session::RollOptions { report_date: "2026-01-31".into(), keep_previous: false };
    let next = ledger_app::session::rolled(&s.doc, s.calc(), &opts);
    assert!(next.review.is_none() && next.blocks == s.doc.blocks);
}

/// Recording must not be felt while typing in a long report.
#[test]
fn typing_stays_fast_while_tracking() {
    let mut s = Session::with_document(bench::report(1.0));
    let b = s.doc.blocks.iter().position(|b| matches!(b.kind, BlockKind::Paragraph { .. })).unwrap();
    let time = |s: &mut Session| {
        let t = std::time::Instant::now();
        type_in(s, b, 0, "Sixty letters typed to see how long the recording of it takes. ");
        t.elapsed()
    };
    let plain = time(&mut s);
    s.set_tracking(true);
    let tracked = time(&mut s);
    println!("plain {plain:?}, tracked {tracked:?}");
    assert!(tracked < plain * 3 + std::time::Duration::from_millis(200), "plain {plain:?}, tracked {tracked:?}");
}
