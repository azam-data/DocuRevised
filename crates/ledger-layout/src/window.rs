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
use crate::{PRELUDE, page_setup_full};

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
    /// The last section break before the window (P9-S6), whose page rules hold there.
    pub section: Option<usize>,
    /// The page number the window's first page shows.
    pub first_number: usize,
}

/// Pages that follow the edited page and are laid out to be sure it is complete.
const AFTER: usize = 2;

/// Whole pages the start of a document is laid out to first (P15-S2).
pub(crate) const HEAD_PAGES: usize = 2;
/// Bytes of block source to begin with: a few pages of text and tables.
pub(crate) const HEAD_SOURCE: usize = 24_000;

/// The first blocks, with `size` bytes of source; `None` if that is all of them.
pub(crate) fn head_plan(src: &DocSource, size: usize) -> Option<Plan> {
    let mut sum = 0;
    let to = 1 + src.parts.iter().position(|p| {
        sum += p.text.len();
        sum >= size
    })?;
    (to < src.parts.len()).then_some(Plan {
        from: 0,
        to,
        first_page: 0,
        skip: 0,
        spacer: None,
        first_y: 0.0,
        notes_before: 0,
        page_notes: vec![],
        section: None,
        first_number: 1,
    })
}

/// `at`: lay out around this block although nothing changed (warming Typst's
/// cache where the caret was put, so the first keystroke there is fast).
pub(crate) fn plan(prev: &Layout, src: &DocSource, at: Option<u64>) -> Option<Plan> {
    if prev.first_page != 0 || prev.page != src.page || prev.styles != src.head_key() {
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
    // The section the window starts in (P9-S6), and the number its first page shows.
    let section = src.parts[..from].iter().rposition(|p| p.section.is_some());
    let mut first_number = first_page + 1;
    if let Some(k) = section {
        let restart = (0..=k).rev().find_map(|j| src.parts[j].section.as_ref().and_then(|s| s.restart_at).map(|n| (j, n)));
        if let Some((j, n)) = restart {
            // The section's first page is the one after its break's mark.
            let start = pos.get(&src.parts[j].block).map(|x| x.0 + 1)?;
            first_number = (n as usize + first_page).checked_sub(start)?;
        }
    }
    Some(Plan { from, to, first_page, skip: e - first_page, spacer, first_y, notes_before, page_notes, section, first_number })
}

/// `main.typ` of a window: page numbers continue from `first_page`, "of y" is
/// the last full layout's count.
pub(crate) fn main_source(src: &DocSource, total: usize, plan: &Plan, spacer: Option<f64>, parts: &[Arc<Part>]) -> String {
    let mut out = String::from(PRELUDE);
    out.push('\n');
    let page = match plan.section.and_then(|k| src.parts[k].section.as_ref()) {
        Some(s) => &s.page,
        None => &src.page,
    };
    out.push_str(&page_setup_full(page, &src.fields, Some(total)));
    out.push_str(&src.styles);
    let _ = writeln!(out, "#counter(page).update({})", plan.first_number);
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
        if let Some(s) = &p.section {
            out.push_str(&s.text(&src.fields, Some(total)));
        }
    }
    out
}
