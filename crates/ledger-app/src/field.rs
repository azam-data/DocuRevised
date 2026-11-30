//! Inline fields: a live value from a table cell inside a paragraph. The model
//! keeps `Run::Field { table, row, col }`; the text shown is the cell's value
//! under its format and follows every recalculation. No egui here.

use ledger_model::{BlockId, ColId, RowId, TableId, TableKind};

use crate::number_format;
use crate::rich::{Attr, FIELD_CHAR, FieldRef};
use crate::session::{Caret, Session, TextBlock};

/// What a field shows. A cell or table that no longer exists shows `#REF!`.
pub fn field_text(session: &Session, (table, row, col): FieldRef) -> String {
    let Some(t) = session.doc.tables.get(&table) else {
        return "#REF!".into();
    };
    match t.cell(row, col) {
        _ if t.row_index(row).is_none() || t.col_index(col).is_none() => "#REF!".into(),
        Some(cell) => number_format::shown(session.calc(), t, row, col, &cell.input),
        None => String::new(),
    }
}

impl Session {
    /// Put a field for the cell (`table`, `row`, `col`) into text block `id` at
    /// character `at` (one undo step). Returns the caret just after the field.
    /// Only computational tables can be referenced.
    pub fn insert_field(&mut self, id: BlockId, at: usize, table: TableId, row: RowId, col: ColId) -> Option<Caret> {
        let t = self.doc.tables.get(&table)?;
        if t.row_index(row).is_none() || t.col_index(col).is_none() || t.kind != TableKind::Computational {
            return None;
        }
        let tb: TextBlock = self.text_block(id)?;
        let at = at.min(tb.text.len());
        let mut text = tb.text.clone();
        let tail = text.split_off(at);
        let mut mid = crate::rich::StyledText::plain(&FIELD_CHAR.to_string());
        mid.attrs[0] = Attr { style: Default::default(), field: Some((table, row, col)) };
        text.append(mid);
        text.append(tail);
        self.end_typing();
        self.type_text(id, text, at + 1);
        self.end_typing();
        Some(Caret::at(id, at + 1))
    }
}

/// Insert > Field: the cursor cell of the selected table goes into the text block
/// the caret was last in. Returns where the caret goes.
pub(crate) fn insert_at_caret(session: &mut Session, ed: &mut crate::doc_view::EditorState) -> Option<Caret> {
    let (table, row, col) = ed.grid.as_ref()?.cursor_cell();
    let Caret::Text { block, end, .. } = ed.last_text? else {
        return None;
    };
    session.insert_field(block, end, table, row, col)
}
