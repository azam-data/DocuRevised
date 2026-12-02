//! Which blocks a window compile lays out (P8-S2).
//!
//! An edit can only move what comes after it. Take the page `e` where the first
//! changed block (or the one before it) started in the last full layout, and the
//! last unchanged block `j` that started on an earlier page `q`, at height `y`.
//! Laying out blocks `j..` on a fresh page, pushed down by a spacer so that `j`
//! starts at `y` again, gives the same page breaks as the full document; so
//! window page `e - q` is document page `e`. Blocks are taken up to two pages
//! past `e`; the window's last page may miss content and is not kept.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Arc;


use crate::compile::Layout;
use crate::source::{DocSource, Part};
use crate::{PRELUDE, page_setup_with};

/// Points per millimetre.
const PT_PER_MM: f64 = 72.0 / 25.4;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Plan {
    /// Parts `from..to` of the new source are laid out.
    pub from: usize,
    pub to: usize,
    /// Document page of the window's first page.
    pub first_page: usize,
    /// Window pages before the first page that may have changed.
    pub skip: usize,
    /// Space above the first block, when it does not start at the top of the document.
    pub spacer: Option<f64>,
    /// Where the first block started (points from the page top).
    pub first_y: f32,
    /// Footnotes before the window, not counting `page_notes` (P9-S5).
    pub notes_before: usize,
    /// Footnotes of earlier blocks on the window's first page.
    pub page_notes: Vec<String>,
}

/// Pages that follow the edited page and are laid out to be sure it is complete.
const AFTER: usize = 2;

/// `at`: lay out around this block although nothing changed (warming Typst's
/// cache where the caret was put, so the first keystroke there is fast).
pub(crate) fn plan(prev: &Layout, src: &DocSource, at: Option<u64>) -> Option<Plan> {
    if prev.first_page != 0 || prev.page != src.page || prev.styles != src.styles {
        return None;
    }
    let same = |a: &Arc<Part>, b: &Arc<Part>| Arc::ptr_eq(a, b) || a == b;
    let n = src.parts.len().min(prev.parts.len());
    let i = match at {
        Some(b) => src.parts.iter().position(|p| p.block == b)?,
        None => (0..n).find(|&k| !same(&src.parts[k], &prev.parts[k])).unwrap_or(n),
    };
    if i == src.parts.len() && i == prev.parts.len() {
        return None;
    }
    let pos: HashMap<u64, (usize, f32)> = prev.blocks.iter().map(|b| (b.block, (b.page, b.y_pt))).collect();
    let at = |p: Option<&Arc<Part>>| p.and_then(|p| pos.get(&p.block)).map(|x| x.0);
    let e = [at(i.checked_sub(1).and_then(|k| src.parts.get(k))), at(src.parts.get(i)), at(prev.parts.get(i))]
        .into_iter()
        .flatten()
        .min()?;
    // The last unchanged block that started before page `e`.
    let start = (0..i).rev().find_map(|k| pos.get(&src.parts[k].block).filter(|p| p.0 < e).map(|p| (k, *p)));
    let (from, first_page, spacer, first_y) = match start {
        Some((k, (page, y))) if e > 0 => (k, page, Some(y as f64 - src.page.margins.top_mm as f64 * PT_PER_MM), y),
        _ => (0, 0, None, 0.0),
    };
    // Footnotes of blocks before the window whose words sit on its first page
    // (or later) take room there: the window sets them too (P9-S5).
    let page_notes: Vec<String> = src.parts[..from]
        .iter()
        .flat_map(|p| p.notes.iter().enumerate().map(move |(k, n)| (p.block, k, n)))
        .filter(|(b, k, _)| prev.note_pages.get(&(*b, *k)).is_some_and(|pg| *pg >= first_page))
        .map(|(_, _, n)| n.clone())
        .collect();
    let notes_before = src.parts[..from].iter().map(|p| p.notes.len()).sum::<usize>() - page_notes.len();
    let to = (i + 1..src.parts.len())
        .find(|&k| pos.get(&src.parts[k].block).is_some_and(|p| p.0 > e + AFTER))
        .unwrap_or(src.parts.len());
    Some(Plan { from, to, first_page, skip: e - first_page, spacer, first_y, notes_before, page_notes })
}

/// `main.typ` of a window: page numbers continue from `first_page`, "of y" is
/// the last full layout's count.
pub(crate) fn main_source(src: &DocSource, total: usize, plan: &Plan, spacer: Option<f64>, parts: &[Arc<Part>]) -> String {
    let first_page = plan.first_page;
    let mut out = String::from(PRELUDE);
    out.push('\n');
    out.push_str(&page_setup_with(&src.page, Some(total)));
    out.push_str(&src.styles);
    let _ = writeln!(out, "#counter(page).update({})", first_page + 1);
    if plan.notes_before > 0 {
        let _ = writeln!(out, "#counter(footnote).update({})", plan.notes_before);
    }
    for n in &plan.page_notes {
        let _ = writeln!(out, "#place(top + left, hide(footnote[#{}]))", crate::text::str_lit(n));
    }
    if let Some(s) = spacer {
        let _ = writeln!(out, "#v({:.3}pt)", s.max(0.0));
    }
    for p in parts {
        let _ = write!(out, "\n#include \"{}\"\n", p.file_name());
    }
    out
}
