//! Pasting HTML from Word, Excel and browsers (P12-S4).

use ledger_app::clipboard::{Clipboard, paste};
use ledger_app::session::Session;
use ledger_model::{Block, BlockKind, DocPos, Document, HAlign, ListKind, Paragraph, Run, TableKind};

fn pasted(html: &str, plain: &str) -> Session {
    let mut doc = Document::new("t");
    let id = doc.ids.block();
    doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain("") } });
    let mut s = Session::with_document(doc);
    let at = DocPos::new(s.doc.blocks[0].id, 0);
    paste(&mut s, &Clipboard::default(), at, plain, Some(html)).expect("something was pasted");
    s
}

fn texts(s: &Session) -> Vec<String> {
    s.doc
        .blocks
        .iter()
        .filter_map(|b| match &b.kind {
            BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } => Some(
                para.runs.iter().filter_map(|r| if let Run::Text { text, .. } = r { Some(text.as_str()) } else { None }).collect(),
            ),
            _ => None,
        })
        .collect()
}

#[test]
fn browser_html_keeps_headings_styles_links_and_lists() {
    let html = r#"<html><body><h2>Monthly note</h2>
        <p>Deposits <b>rose</b> and <a href="https://example.com/x">see here</a>.</p>
        <ul><li>Savings</li><li>Term<ol><li>One year</li></ol></li></ul></body></html>"#;
    let mut s = pasted(html, "Monthly note\nDeposits rose and see here.\nSavings\nTerm\nOne year");
    assert_eq!(texts(&s), ["Monthly note", "Deposits rose and see here.", "Savings", "Term", "One year"]);
    assert!(matches!(s.doc.blocks[0].kind, BlockKind::Heading { level: 2, .. }));
    let BlockKind::Paragraph { para } = &s.doc.blocks[1].kind else { panic!() };
    assert!(para.runs.iter().any(|r| matches!(r, Run::Text { text, style } if text == "rose" && style.bold)));
    assert!(para.runs.iter().any(|r| matches!(r, Run::Text { style, .. } if style.link.is_some())));
    assert_eq!(s.doc.links.len(), 1);
    let item = |i: usize| match &s.doc.blocks[i].kind {
        BlockKind::Paragraph { para } => para.list.unwrap(),
        _ => panic!(),
    };
    assert_eq!((item(2).kind, item(2).level), (ListKind::Bullet, 0));
    assert_eq!((item(4).kind, item(4).level), (ListKind::Number, 1));
    // One step to undo.
    s.undo();
    assert_eq!(texts(&s), [""]);
}

#[test]
fn a_word_list_loses_its_typed_markers() {
    let html = r#"<html><body><!--StartFragment-->
        <p class=MsoListParagraph style='mso-list:l0 level1 lfo1'><!--[if !supportLists]--><span style='mso-list:Ignore'>1.<span>&nbsp;&nbsp; </span></span><!--[endif]-->First point<o:p></o:p></p>
        <p class=MsoNormal><o:p>&nbsp;</o:p></p><!--EndFragment--></body></html>"#;
    let s = pasted(html, "1.\tFirst point\n");
    assert_eq!(texts(&s), ["First point"]);
    let BlockKind::Paragraph { para } = &s.doc.blocks[0].kind else { panic!() };
    assert_eq!(para.list.unwrap().kind, ListKind::Number);
}

#[test]
fn an_excel_range_becomes_a_table_with_a_header() {
    let html = "Version:0.9\r\nStartHTML:1\r\n<html><body><table>\
        <tr><td>Branch</td><td>Deposits</td></tr>\
        <tr><td>North</td><td align=right>1,200</td></tr>\
        <tr><td>South</td><td align=right>950</td></tr></table></body></html>";
    let s = pasted(html, "Branch\tDeposits\nNorth\t1,200\nSouth\t950\n");
    let t = s.doc.tables.values().next().expect("a table");
    assert_eq!((t.kind, t.header_rows, t.rows.len(), t.columns.len()), (TableKind::Presentation, 1, 3, 2));
    assert_eq!(t.columns[1].align, Some(HAlign::Right));
}

#[test]
fn plain_or_stale_html_pastes_as_text() {
    // No formatting: the plain text wins, with its own line breaks.
    let s = pasted("<p>a b</p>", "a\nb");
    assert_eq!(texts(&s), ["a", "b"]);
    // HTML left from an earlier copy is not used.
    let s = pasted("<p><b>Old words</b></p>", "New words");
    assert_eq!(texts(&s), ["New words"]);
}
