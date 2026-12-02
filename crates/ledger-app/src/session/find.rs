//! Find and replace (P9-S9) across paragraph, heading, caption and footnote
//! text and the typed text of table cells; never calculated values, formulas
//! or numbers. A match inside one run of text only. No egui here.

use ledger_model::{BlockId, BlockKind, CellInput, Command, Paragraph, Run, TableId};

use super::Session;

/// One place that holds the text.
#[derive(Debug, Clone, PartialEq)]
pub struct FindHit {
    pub block: BlockId,
    /// "Paragraph 3", "Heading 1" or "Position A2".
    pub place: String,
    /// How many times it is there.
    pub count: usize,
}

/// Where `q` is in `s`, as byte ranges in `s`.
fn matches(s: &str, q: &str, case: bool) -> Vec<(usize, usize)> {
    if q.is_empty() {
        return vec![];
    }
    let mut out = vec![];
    if case {
        let mut from = 0;
        while let Some(i) = s[from..].find(q) {
            out.push((from + i, from + i + q.len()));
            from += i + q.len();
        }
        return out;
    }
    // Case-insensitive, char by char so byte ranges stay in `s`.
    let qs: Vec<char> = q.chars().flat_map(char::to_lowercase).collect();
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut i = 0;
    while i < chars.len() {
        let mut j = i;
        let mut k = 0;
        while k < qs.len() && j < chars.len() {
            let low: Vec<char> = chars[j].1.to_lowercase().collect();
            if qs[k..].starts_with(&low) {
                k += low.len();
                j += 1;
            } else {
                break;
            }
        }
        if k == qs.len() {
            let end = chars.get(j).map_or(s.len(), |c| c.0);
            out.push((chars[i].0, end));
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

fn replace(s: &str, q: &str, with: &str, case: bool) -> (String, usize) {
    let found = matches(s, q, case);
    let mut out = String::with_capacity(s.len());
    let mut last = 0;
    for &(a, b) in &found {
        out.push_str(&s[last..a]);
        out.push_str(with);
        last = b;
    }
    out.push_str(&s[last..]);
    (out, found.len())
}

/// Replace in every text run and footnote of a paragraph.
fn replace_para(p: &Paragraph, q: &str, with: &str, case: bool) -> (Paragraph, usize) {
    let mut p = p.clone();
    let mut n = 0;
    for r in &mut p.runs {
        if let Run::Text { text, .. } | Run::Note { text } = r {
            let (t, k) = replace(text, q, with, case);
            *text = t;
            n += k;
        }
    }
    (p, n)
}

fn a1(r: usize, c: usize) -> String {
    super::roll::a1(r, c)
}

impl Session {
    /// Every place that holds `q`, in document order.
    pub fn find(&self, q: &str, case: bool) -> Vec<FindHit> {
        self.find_or_replace(q, None, case).0
    }

    /// Replace every `q` by `with`, as one undo step. Returns how many.
    pub fn replace_all(&mut self, q: &str, with: &str, case: bool) -> usize {
        if self.is_read_only() {
            return 0;
        }
        let (hits, cmds) = self.find_or_replace(q, Some(with), case);
        let n = hits.iter().map(|h| h.count).sum();
        if n == 0 || self.apply(Command::Batch(cmds)).is_err() {
            return 0;
        }
        n
    }

    fn find_or_replace(&self, q: &str, with: Option<&str>, case: bool) -> (Vec<FindHit>, Vec<Command>) {
        let (mut hits, mut cmds) = (vec![], vec![]);
        let with_or = with.unwrap_or(q);
        let (mut paras, mut heads) = (0, 0);
        for b in &self.doc.blocks {
            match &b.kind {
                BlockKind::Paragraph { para } | BlockKind::Heading { para, .. } => {
                    let heading = matches!(b.kind, BlockKind::Heading { .. });
                    let place = if heading {
                        heads += 1;
                        format!("Heading {heads}")
                    } else {
                        paras += 1;
                        format!("Paragraph {paras}")
                    };
                    let (p, count) = replace_para(para, q, with_or, case);
                    if count > 0 {
                        hits.push(FindHit { block: b.id, place, count });
                        let kind = match &b.kind {
                            BlockKind::Heading { level, .. } => BlockKind::Heading { level: *level, para: p },
                            _ => BlockKind::Paragraph { para: p },
                        };
                        cmds.push(Command::SetBlock { id: b.id, kind });
                    }
                }
                BlockKind::Table { table } => self.find_in_table(b.id, *table, q, with_or, case, &mut hits, &mut cmds),
                _ => {}
            }
        }
        (hits, cmds)
    }

    #[allow(clippy::too_many_arguments)]
    fn find_in_table(&self, block: BlockId, table: TableId, q: &str, with: &str, case: bool, hits: &mut Vec<FindHit>, cmds: &mut Vec<Command>) {
        let Some(t) = self.doc.tables.get(&table) else { return };
        for (r, &row) in t.rows.iter().enumerate() {
            for (c, col) in t.columns.iter().enumerate() {
                let Some(cell) = t.cell(row, col.id) else { continue };
                let CellInput::Text(s) = &cell.input else { continue };
                let (new, count) = replace(s, q, with, case);
                if count > 0 {
                    hits.push(FindHit { block, place: format!("{} {}", t.name, a1(r, c)), count });
                    let cell = ledger_model::Cell { input: CellInput::Text(new), ..cell.clone() };
                    cmds.push(Command::SetCell { table, row, col: col.id, cell: Some(cell) });
                }
            }
        }
    }

    /// Paragraphs still showing a template's prompt (P9-S9).
    pub fn unfilled_prompts(&self) -> Vec<(BlockId, String)> {
        self.doc
            .blocks
            .iter()
            .filter_map(|b| match &b.kind {
                BlockKind::Paragraph { para } => para.prompt().map(|p| (b.id, p.to_string())),
                _ => None,
            })
            .collect()
    }
}

impl Session {
    /// Save the document as a template (`.ldgt`, the same format as `.ldg`).
    /// The open document keeps its own file name and dirty state.
    pub fn save_template(&mut self, path: &std::path::Path) -> bool {
        let path = path.with_extension("ldgt");
        match ledger_io::save(&self.doc, &path) {
            Ok(()) => {
                self.notice = Some(super::Notice::Info(format!("Saved template {}", path.display())));
                true
            }
            Err(e) => {
                self.notice = Some(super::Notice::Error(format!("Could not save the template: {e}")));
                false
            }
        }
    }

    /// A new, unsaved document from a template file.
    pub fn new_from_template_file(&mut self, path: &std::path::Path) -> bool {
        match ledger_io::open(path) {
            Ok(o) => {
                self.replace_with(o.doc);
                true
            }
            Err(e) => {
                self.notice = Some(super::Notice::Error(format!("Could not open the template: {e}")));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{matches, replace};

    #[test]
    fn case_insensitive_matches_keep_byte_ranges() {
        assert_eq!(matches("Taka taka TAKA", "taka", false).len(), 3);
        assert_eq!(matches("Taka taka TAKA", "taka", true), [(5, 9)]);
        assert_eq!(replace("Straße straße", "STRASSE", "x", false).1, 0, "no folding beyond lower case");
        assert_eq!(replace("৳ 5 ৳", "৳", "Tk", false), ("Tk 5 Tk".to_string(), 2));
        assert_eq!(replace("aaa", "aa", "b", true), ("ba".to_string(), 1));
    }
}
