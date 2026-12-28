//! `ledger --office-corpus <folder>` (P14-S1): the exports that
//! `scripts/office_check.ps1` opens in real Excel and Word, and what each
//! formula cell must show there.

use std::path::Path;

use ledger_calc::Value;
use ledger_model::{Block, BlockKind, CellInput, DocPos, DocRange, Document, Paragraph, Run, sample, templates};
use serde_json::{Value as Json, json};

use crate::Session;

/// A paragraph to comment on and change, at the end of the document.
fn reviewed() -> Result<Session, String> {
    let mut doc = sample::document();
    for text in ["Deposits grew this month.", "Advances held their level."] {
        let id = doc.ids.block();
        doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: Paragraph::plain(text) } });
    }
    let id = doc.ids.block();
    let note = Paragraph { runs: vec![Run::Note { text: "Made-up figures.".into() }], ..Default::default() };
    doc.blocks.push(Block { id, kind: BlockKind::Paragraph { para: note } });
    let mut s = Session::with_document(doc);
    let n = s.doc.blocks.len();
    let (first, second) = (s.doc.blocks[n - 3].id, s.doc.blocks[n - 2].id);
    s.add_comment(DocRange::new(DocPos::new(first, 0), DocPos::new(first, 8)), "Why?").ok_or("no comment")?;
    s.set_tracking(true);
    s.insert_text(DocRange::caret(DocPos::new(second, 0)), "Net ").ok_or("no insert")?;
    s.delete_range(DocRange::new(DocPos::new(second, 13), DocPos::new(second, 17))).ok_or("no delete")?;
    Ok(s)
}

/// The documents exported, by file name.
fn corpus() -> Result<Vec<(&'static str, Session)>, String> {
    let small = Session::with_document(ledger_layout::bench::report(0.02));
    Ok(vec![
        ("sample", Session::with_document(sample::document())),
        ("memo", Session::with_document(templates::board_memo())),
        ("review", reviewed()?),
        ("large", small),
    ])
}

/// How far Excel may be from Ledger: half a unit of the last shown place,
/// or the last digits of a double.
fn tolerance(format: Option<&str>, v: f64) -> f64 {
    let places = format.and_then(|f| f.split(';').next()).map(|f| {
        let decimals = f.split('.').nth(1).map_or(0, |d| d.chars().take_while(|c| matches!(c, '0' | '#')).count());
        if f.contains('%') { decimals + 2 } else { decimals }
    });
    let shown = places.map_or(0.0, |p| 0.5 * 10f64.powi(-(p as i32)));
    shown.max(v.abs() * 1e-9)
}

/// Every formula (and filled) cell of `doc` with its value, as the workbook
/// addresses it: sheet = table name, row and column from 1.
pub fn expected(session: &Session) -> Vec<Json> {
    let doc: &Document = &session.doc;
    let mut out = Vec::new();
    for t in doc.tables.values() {
        for (r, &row) in t.rows.iter().enumerate() {
            for (c, col) in t.columns.iter().enumerate() {
                let computed = matches!(t.cell(row, col.id).map(|x| &x.input), Some(CellInput::Formula(_)))
                    || session.calc().filled_from(t.id, row, col.id).is_some();
                let Some(v) = computed.then(|| session.calc().value(t.id, row, col.id)).flatten() else { continue };
                let format = ledger_calc::show::shown_format(session.calc(), t, row, col.id);
                let (kind, value, tol) = match v {
                    Value::Number(n) => ("number", json!(n), tolerance(format.as_deref(), *n)),
                    Value::Bool(b) => ("bool", json!(b), 0.0),
                    Value::Text(s) => ("text", json!(s), 0.0),
                    Value::Error(e) => ("error", json!(e.kind.code()), 0.0),
                };
                out.push(json!({"sheet": t.name, "row": r + 1, "col": c + 1, "kind": kind, "value": value, "tol": tol}));
            }
        }
    }
    out
}

/// Write the corpus into `folder`: `<name>.docx`, `<name>.xlsx` and
/// `expected.json`. Returns the number of documents.
pub fn write(folder: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("Could not make {}: {e}", folder.display()))?;
    let corpus = corpus()?;
    let mut files = Vec::new();
    for (name, session) in &corpus {
        crate::export::export_docx(session, &folder.join(format!("{name}.docx")))?;
        crate::export::export_xlsx(session, &folder.join(format!("{name}.xlsx")))?;
        files.push(json!({
            "name": name,
            "comments": session.doc.comments.len(),
            "tracked": !session.changes().is_empty(),
            "cells": expected(session),
        }));
    }
    let text = serde_json::to_string_pretty(&json!({ "files": files })).map_err(|e| e.to_string())?;
    std::fs::write(folder.join("expected.json"), text).map_err(|e| format!("Could not write expected.json: {e}"))?;
    Ok(corpus.len())
}
