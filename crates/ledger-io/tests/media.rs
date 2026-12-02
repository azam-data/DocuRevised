//! P9-S3: pictures are saved once under `media/`, only when shown, and need a format 4 reader.
use ledger_io::*;
use ledger_model::*;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-not-really-a-png-";

#[test]
fn shown_pictures_round_trip_once_and_unused_ones_are_dropped() {
    let mut doc = Document::new("pics");
    let name = media_name(PNG, ImageFormat::Png);
    doc.media.insert(name.clone(), Media::new(PNG.to_vec()));
    doc.media.insert("unused.png".into(), Media::new(PNG.to_vec()));
    for _ in 0..2 {
        let id = doc.ids.block();
        doc.blocks.push(Block { id, kind: BlockKind::Image { image: ImageSpec::new(&name) } });
    }
    let id = doc.ids.block();
    let side = Some(ColumnItem::Image(ImageSpec { width_pct: 80, ..ImageSpec::new(&name) }));
    doc.blocks.push(Block { id, kind: BlockKind::Columns { left: side, right: None } });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.ldg");
    save(&doc, &path).unwrap();
    let opened = open(&path).unwrap();
    assert_eq!(opened.manifest.minimum_reader_version, 4);
    assert_eq!(opened.doc.blocks, doc.blocks);
    assert_eq!(opened.doc.media.keys().collect::<Vec<_>>(), [&name]);
    assert_eq!(&*opened.doc.media[&name].0, PNG);

    // Without pictures, format 3 apps can still read the file.
    let plain = Document::new("plain");
    save(&plain, &path).unwrap();
    assert_eq!(open(&path).unwrap().manifest.minimum_reader_version, 3);
}

#[test]
fn a_chart_side_is_still_a_bare_id_in_the_file() {
    let item = ColumnItem::Chart(ChartId(7));
    assert_eq!(serde_json::to_string(&item).unwrap(), "7");
    let back: ColumnItem = serde_json::from_str("7").unwrap();
    assert_eq!(back, item);
}

#[test]
fn captions_and_references_round_trip_and_need_format_4() {
    let mut doc = Document::new("refs");
    let cap = doc.ids.block();
    let para = Paragraph { caption: Some(CaptionKind::Table), style: Some("Caption".into()), ..Paragraph::plain("Deposits") };
    doc.blocks.push(Block { id: cap, kind: BlockKind::Paragraph { para } });
    let id = doc.ids.block();
    let runs = vec![Run::Text { text: "See ".into(), style: TextStyle::default() }, Run::Ref { block: cap, page: true }];
    doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph { runs, ..Paragraph::default() } } });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("r.ldg");
    save(&doc, &path).unwrap();
    let opened = open(&path).unwrap();
    assert_eq!(opened.doc.blocks, doc.blocks);
    assert_eq!(opened.manifest.minimum_reader_version, 4);
}
