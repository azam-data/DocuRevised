use ledger_app::session::{NeedsName, Notice, PX_PER_MM, Session};
use ledger_model::*;

fn edit(s: &mut Session, title: &str) {
    s.apply(Command::SetTitle { title: title.into() }).unwrap();
}

#[test]
fn a_new_session_is_clean_and_untitled() {
    let s = Session::default();
    assert!(!s.is_dirty() && !s.can_undo() && s.path().is_none());
    assert_eq!(s.window_title(), "Untitled - Ledger");
}

#[test]
fn edits_mark_dirty_and_undo_back_to_saved_is_clean() {
    let mut s = Session::default();
    edit(&mut s, "One");
    assert!(s.is_dirty());
    assert_eq!(s.window_title(), "*Untitled - Ledger");
    s.undo();
    assert!(!s.is_dirty(), "back to the saved state");
    s.redo();
    assert!(s.is_dirty());
}

#[test]
fn save_needs_a_name_first_then_saves_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::with_document(sample::document());
    assert_eq!(s.save().unwrap_err(), NeedsName::NeverSaved);
    s.save_as(&dir.path().join("report")).unwrap();
    let path = dir.path().join("report.ldg");
    assert_eq!(s.path(), Some(path.as_path()), ".ldg is added");
    assert!(!s.is_dirty());
    edit(&mut s, "Changed");
    s.save().unwrap().unwrap();
    assert!(!s.is_dirty());
    // Close it (the file is then free for another window), and open it again.
    s.new_document();
    let mut other = Session::default();
    other.open(&path).unwrap();
    assert_eq!(other.doc.meta.title, "Changed");
    assert_eq!(other.window_title(), "report.ldg - Ledger");
}

#[test]
fn a_newer_file_opens_editable_and_keeps_what_it_does_not_know() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("newer.ldg");
    ledger_io::save(&sample::document(), &path).unwrap();
    bump_format_version(&path);
    let mut s = Session::default();
    s.open(&path).unwrap();
    assert!(!s.is_read_only());
    assert!(matches!(s.notice, Some(Notice::Info(_))));
    s.apply(ledger_model::Command::SetTitle { title: "Edited".into() }).unwrap();
    s.save().unwrap().unwrap();
    // Still a newer-format file, now with the edit.
    let again = ledger_io::open(&path).unwrap();
    assert_eq!(again.doc.meta.title, "Edited");
    assert!(again.from_newer);
}

#[test]
fn a_damaged_file_offers_its_backup_and_opening_it_is_marked_unsaved() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("r.ldg");
    let doc = sample::document();
    ledger_io::save(&doc, &path).unwrap();
    ledger_io::save(&doc, &path).unwrap();
    std::fs::write(&path, b"not a zip").unwrap();
    let mut s = Session::default();
    assert!(s.open(&path).is_err());
    assert_eq!(s.damaged.as_deref(), Some(path.as_path()), "the app offers the backup");
    s.open_backup(&path).unwrap();
    assert_eq!(s.doc, doc);
    assert!(s.is_dirty(), "saving will repair the damaged file");
    assert!(matches!(s.notice, Some(Notice::Error(_))));
    assert!(s.damaged.is_none());
    s.save().unwrap().unwrap();
    assert!(ledger_io::open_exact(&path).is_ok());
}

#[test]
fn a_damaged_file_without_a_backup_is_just_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("r.ldg");
    std::fs::write(&path, b"not a zip").unwrap();
    let mut s = Session::default();
    assert!(s.open(&path).is_err());
    assert!(s.damaged.is_none());
}

#[test]
fn page_setup_is_undoable_and_invalid_setups_are_refused() {
    let mut s = Session::default();
    let mut page = s.doc.page.clone();
    page.paper = Paper::Letter;
    page.landscape = true;
    assert!(s.set_page(page.clone()));
    assert_eq!(s.doc.page, page);
    assert!(s.is_dirty());
    s.undo();
    assert_eq!(s.doc.page, PageSetup::default());

    let mut bad = s.doc.page.clone();
    bad.margins.left_mm = 90.0;
    bad.margins.right_mm = 90.0;
    assert!(!s.set_page(bad));
    assert_eq!(s.doc.page, PageSetup::default());
    assert!(matches!(s.notice, Some(Notice::Error(_))));
}

#[test]
fn editor_column_is_the_text_width_at_100_percent() {
    let mut s = Session::default();
    // A4 with 20 mm margins: 170 mm of text, about 642.5 screen pixels at 96 dpi.
    assert!((s.text_width_px() - 170.0 * PX_PER_MM).abs() < 1e-3);
    assert!((s.text_width_px() - 642.52).abs() < 0.01);
    s.zoom_in();
    assert_eq!(s.zoom(), 1.1);
    assert!((s.text_width_px() - 170.0 * PX_PER_MM * 1.1).abs() < 1e-3);
    s.zoom_reset();
    for _ in 0..20 {
        s.zoom_out();
    }
    assert_eq!(s.zoom(), 0.5, "stops at the smallest step");
    for _ in 0..20 {
        s.zoom_in();
    }
    assert_eq!(s.zoom(), 3.0, "stops at the largest step");
}

#[test]
fn opening_keeps_the_zoom() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("z.ldg");
    ledger_io::save(&sample::document(), &path).unwrap();
    let mut s = Session::default();
    s.zoom_in();
    s.open(&path).unwrap();
    assert_eq!(s.zoom(), 1.1);
    s.new_document();
    assert_eq!(s.zoom(), 1.1);
}

/// Rewrite the manifest to claim a newer format.
fn bump_format_version(path: &std::path::Path) {
    use std::io::Write;
    let bytes = std::fs::read(path).unwrap();
    let mut src = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for i in 0..src.len() {
        let mut f = src.by_index(i).unwrap();
        let name = f.name().unwrap().to_string();
        out.start_file(&name, zip::write::SimpleFileOptions::default()).unwrap();
        if name == "manifest.json" {
            let m = ledger_io::Manifest {
                format_version: ledger_io::FORMAT_VERSION + 1,
                minimum_reader_version: 1,
                app: "future".into(),
            };
            out.write_all(&serde_json::to_vec(&m).unwrap()).unwrap();
        } else {
            std::io::copy(&mut f, &mut out).unwrap();
        }
    }
    out.finish().unwrap();
}

// ---- P1-S3 writing ------------------------------------------------------

use ledger_app::rich::{FIELD_CHAR, StyledText};
use ledger_app::{BlockType, Caret};

fn kinds(s: &Session) -> Vec<&'static str> {
    s.doc
        .blocks
        .iter()
        .map(|b| match b.kind {
            BlockKind::Paragraph { .. } => "p",
            BlockKind::Heading { .. } => "h",
            BlockKind::Table { .. } => "table",
            BlockKind::Chart { .. } => "chart",
            BlockKind::Columns { .. } => "columns",
            BlockKind::PageBreak => "break",
            BlockKind::Image { .. } => "image",
            BlockKind::Contents { .. } => "contents",
            BlockKind::Shape { .. } => "shape",
            BlockKind::SectionBreak { .. } => "section",
        })
        .collect()
}

#[test]
fn backspace_below_a_table_selects_it_and_deleting_the_table_is_undoable() {
    let mut s = Session::with_document(sample::document());
    // Sample: heading, table, paragraph, chart, ...
    assert_eq!(&kinds(&s)[..3], ["h", "table", "p"]);
    let (table_block, para) = (s.doc.blocks[1].id, s.doc.blocks[2].id);
    let before = s.doc.clone();
    assert_eq!(s.join_backward(para), Some(Caret::Block(table_block)), "non-empty paragraph stays");
    assert_eq!(s.doc, before);

    let tables = s.doc.tables.len();
    assert_eq!(s.delete_block(table_block), Some(Caret::at(para, 0)));
    assert_eq!(s.doc.tables.len(), tables - 1, "the table's data goes with its block");
    assert!(s.undo());
    assert_eq!(s.doc, before);
}

#[test]
fn fields_survive_typing_around_them() {
    let mut s = Session::with_document(sample::document());
    let para = s.doc.blocks[2].id;
    let tb = s.text_block(para).unwrap();
    let at = tb.text.text.chars().position(|c| c == FIELD_CHAR).unwrap();
    let mut text = tb.text.clone();
    let mut edited = tb.text.text.clone();
    edited.insert_str(ledger_app::rich::byte_index(&edited, at), "Tk ");
    text.update_text(&edited, None);
    s.type_text(para, text, at + 3);
    let BlockKind::Paragraph { para: p } = &s.doc.blocks[2].kind else { panic!() };
    assert!(matches!(p.runs[1], Run::Field { .. }), "the field is still a field");
    assert_eq!(p.runs[0], Run::Text { text: "Total deposits stand at Tk ".into(), style: TextStyle::default() });
}

#[test]
fn enter_in_the_middle_of_a_heading_keeps_both_halves_headings() {
    let mut s = Session::default();
    let c = s.insert_paragraph_after(None).unwrap();
    s.type_text(c.block(), StyledText::plain("Liquidity risk"), 14);
    s.set_block_type(c.block(), BlockType::Heading(2));
    let caret = s.type_text(c.block(), StyledText::plain("Liquidity\n risk"), 10).unwrap();
    assert_eq!(kinds(&s), ["h", "h"]);
    assert_eq!(caret, Caret::at(s.doc.blocks[1].id, 0));
    // At the end of a heading, the new block is a paragraph.
    let last = s.doc.blocks[1].id;
    s.type_text(last, StyledText::plain(" risk\n"), 6);
    assert_eq!(kinds(&s), ["h", "h", "p"]);
}

#[test]
fn page_break_on_a_selected_block_goes_after_it() {
    let mut s = Session::with_document(sample::document());
    let table_block = s.doc.blocks[1].id;
    let c = s.insert_page_break(Caret::Block(table_block)).unwrap();
    assert_eq!(kinds(&s)[2], "break");
    assert_eq!(c, Caret::Block(s.doc.blocks[2].id));
    assert!(s.move_block(s.doc.blocks[2].id, true));
    assert_eq!(&kinds(&s)[..3], ["h", "break", "table"]);
    assert!(!s.move_block(s.doc.blocks[0].id, true), "the first block cannot move up");
}
