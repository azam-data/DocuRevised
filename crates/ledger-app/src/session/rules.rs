//! Conditional formatting (P11-S7): add, list and remove rules.

use ledger_model::formula::{ABS_COL, ABS_ROW, Ref, from_a1, map_refs, stored_ref, to_a1};
use ledger_model::{ColId, Command, Rgb, RowId, Rule, TableId, TableKind, Test};

use super::{Notice, Session};

/// Which test a rule makes, with the limits as typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TestKind {
    #[default]
    Negative,
    Above,
    Below,
    Between,
}

fn sole_ref(stored: &str) -> Option<Ref> {
    let mut found = None;
    let rest = map_refs(stored, |r| {
        found = Some(*r);
        String::new()
    });
    found.filter(|_| rest.trim_start_matches('=').is_empty())
}

impl Session {
    /// A typed limit (`1,000` or `Rates!B2`) in the stored form.
    fn limit(&self, table: TableId, typed: &str) -> Option<String> {
        let typed = typed.trim().trim_start_matches('=');
        if let Some(n) = ledger_numfmt::parse_plain_number(typed) {
            return Some(n.to_string());
        }
        let r = sole_ref(&from_a1(&self.doc, table, &format!("={typed}"))).filter(|r| r.end.is_none())?;
        // A limit is one fixed cell, so it is written `$B$2`.
        Some(stored_ref(&Ref { table: Some(r.table.unwrap_or(table)), abs: ABS_ROW | ABS_COL, ..r }))
    }

    /// Colour the cells `rows` × `cols` that pass the test.
    #[allow(clippy::too_many_arguments)]
    pub fn add_rule(
        &mut self,
        table: TableId,
        rows: &[RowId],
        cols: &[ColId],
        kind: TestKind,
        limits: [&str; 2],
        text: Option<Rgb>,
        fill: Option<Rgb>,
    ) -> bool {
        if !self.doc.tables.get(&table).is_some_and(|t| t.kind == TableKind::Computational) {
            return false;
        }
        let (Some(&r0), Some(&r1), Some(&c0), Some(&c1)) = (rows.first(), rows.last(), cols.first(), cols.last())
        else {
            return false;
        };
        let range = stored_ref(&Ref {
            table: Some(table),
            start: (r0, c0),
            end: ((r0, c0) != (r1, c1)).then_some((r1, c1)),
            abs: 0,
        });
        let test = match kind {
            TestKind::Negative => Some(Test::Negative),
            TestKind::Above => self.limit(table, limits[0]).map(Test::Above),
            TestKind::Below => self.limit(table, limits[0]).map(Test::Below),
            TestKind::Between => {
                self.limit(table, limits[0]).zip(self.limit(table, limits[1])).map(|(a, b)| Test::Between(a, b))
            }
        };
        let Some(test) = test else {
            self.notice = Some(Notice::Error("Type a number, or a cell such as B2 or Rates!B2.".into()));
            return false;
        };
        let mut rules = self.doc.rules.clone();
        rules.push(Rule { range, test, text, fill });
        self.apply(Command::SetRules { rules }).is_ok()
    }

    pub fn remove_rule(&mut self, index: usize) -> bool {
        let mut rules = self.doc.rules.clone();
        if index >= rules.len() {
            return false;
        }
        rules.remove(index);
        self.apply(Command::SetRules { rules }).is_ok()
    }

    /// The rules of `table` in words, with their positions among all rules.
    pub fn rules_of(&self, table: TableId) -> Vec<(usize, String)> {
        // No table has id 0, so a reference is written with its sheet.
        let shown = |stored: &str| {
            if stored.starts_with('[') { to_a1(&self.doc, table, stored) } else { stored.to_string() }
        };
        self.doc
            .rules
            .iter()
            .enumerate()
            .filter(|(_, r)| sole_ref(&r.range).and_then(|r| r.table) == Some(table))
            .map(|(i, r)| {
                let test = match &r.test {
                    Test::Negative => "negative".into(),
                    Test::Above(a) => format!("above {}", shown(a)),
                    Test::Below(a) => format!("below {}", shown(a)),
                    Test::Between(a, b) => format!("between {} and {}", shown(a), shown(b)),
                };
                (i, format!("{}: {test}", to_a1(&self.doc, table, &r.range)))
            })
            .collect()
    }
}
