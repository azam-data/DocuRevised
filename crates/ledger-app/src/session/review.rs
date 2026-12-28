//! Track Changes on the session (P18-S2): every edit goes through [`Session::run`],
//! which records it while changes are tracked. No egui.

use std::collections::HashMap;

use ledger_calc::show;
use ledger_model::review::{self, Change, Refused, Stamp};
use ledger_model::{Command, CommandError};

use super::comments::{author, now};
use super::{Notice, Session};

/// Who is editing and when, to the minute: typing on makes one record, not one a second.
fn stamp() -> Stamp {
    let mut at = now();
    at.replace_range(17..19, "00");
    Stamp::new(author(), at)
}

impl Session {
    /// Apply `cmd` as an undo step (`merged`: as part of the last one) and
    /// keep the record of changes in step.
    pub(super) fn run(&mut self, cmd: Command, merged: bool) -> Result<(), CommandError> {
        if !review::active(&self.doc) {
            return match merged {
                true => self.history.apply_merged(&mut self.doc, cmd),
                false => self.history.apply(&mut self.doc, cmd),
            };
        }
        // What the cells to change show now, before the edit.
        let mut cells = Vec::new();
        review::cells_set(&cmd, &mut cells);
        let shown: HashMap<_, _> = cells
            .into_iter()
            .filter_map(|(t, r, c)| Some(((t, r, c), show::cell_shown(&self.calc, self.doc.tables.get(&t)?, r, c))))
            .collect();
        let inverse = review::apply(&mut self.doc, cmd, &stamp(), &|k| shown.get(&k).cloned().unwrap_or_default())?;
        self.history.applied(inverse, merged);
        Ok(())
    }

    /// Whether edits are recorded as changes.
    pub fn tracking(&self) -> bool {
        self.doc.review.as_ref().is_some_and(|r| r.on)
    }

    /// Start or stop tracking. Changes recorded so far stay until answered.
    pub fn set_tracking(&mut self, on: bool) -> bool {
        if self.is_read_only() || on == self.tracking() {
            return false;
        }
        self.apply(review::set_tracking(&self.doc, on)).is_ok()
    }

    /// The changes waiting for an answer, in document order.
    pub fn changes(&self) -> Vec<Change> {
        review::changes(&self.doc)
    }

    /// Accept or reject one of [`Session::changes`], as one undo step.
    pub fn answer_change(&mut self, change: &Change, accept: bool) -> bool {
        let cmd = review::resolve(&self.doc, change, accept);
        self.answered(cmd)
    }

    /// Accept or reject every change, as one undo step.
    pub fn answer_all_changes(&mut self, accept: bool) -> bool {
        if self.changes().is_empty() {
            return false;
        }
        let cmd = review::resolve_all(&self.doc, accept);
        self.answered(cmd)
    }

    fn answered(&mut self, cmd: Result<Command, Refused>) -> bool {
        if self.is_read_only() {
            return false;
        }
        match cmd {
            Ok(cmd) => self.apply(cmd).is_ok(),
            Err(e) => {
                self.notice = Some(Notice::Error(format!("Not changed: {e}.")));
                false
            }
        }
    }
}
