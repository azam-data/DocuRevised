//! Tables, charts and page breaks as objects on the page (P8-S8): which one
//! is selected as a whole, moving it, and a chart's width. No egui.

use ledger_model::{BlockId, BlockKind, ChartSpec, Command, DocPos, DocRange, Document};

use crate::chart_edit::Side;
use crate::session::Session;

/// The block a selection holds as a whole: the range runs from before to
/// after a table, chart or page break, and nothing else.
pub fn selected_block(doc: &Document, sel: DocRange) -> Option<BlockId> {
    let (s, e) = sel.ordered(doc)?;
    if s.block != e.block || (s.offset, e.offset) != (0, 1) {
        return None;
    }
    let b = doc.blocks.get(doc.block_index(s.block)?)?;
    match b.kind {
        BlockKind::Paragraph { .. } | BlockKind::Heading { .. } => None,
        _ => Some(b.id),
    }
}

/// The selection for block `id` selected as a whole.
pub fn whole(id: BlockId) -> DocRange {
    DocRange::new(DocPos::new(id, 0), DocPos::new(id, 1))
}

impl Session {
    /// Move block `id` to where block `target` is (a drop onto it): after it
    /// when it was above `target`, before it when it was below. One undo step.
    pub fn move_block_onto(&mut self, id: BlockId, target: BlockId) -> bool {
        let (Some(from), Some(to)) = (self.doc.block_index(id), self.doc.block_index(target)) else { return false };
        from != to && self.apply(Command::MoveBlock { id, to }).is_ok()
    }

    /// Set a chart's or picture's width, a percentage of the text width (P9-S3).
    pub fn set_object_width(&mut self, block: BlockId, pct: u8) -> bool {
        match self.image_of_block(block).cloned() {
            Some(spec) => self.set_image(block, ledger_model::ImageSpec { width_pct: pct.max(ChartSpec::MIN_WIDTH_PCT), ..spec }),
            None => self.set_chart_width(block, pct),
        }
    }

    /// Set a chart block's width, a percentage of the text width.
    pub fn set_chart_width(&mut self, block: BlockId, pct: u8) -> bool {
        let Some(id) = self.chart_of_block(block, Side::Only) else { return false };
        let Some(mut spec) = self.doc.charts.get(&id).cloned() else { return false };
        spec.width_pct = pct.clamp(ChartSpec::MIN_WIDTH_PCT, 100);
        self.set_chart(spec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledger_model::sample;

    #[test]
    fn a_whole_table_or_chart_is_a_selected_block_but_text_is_not() {
        let s = Session::with_document(sample::document());
        let table = s.doc.blocks[1].id;
        assert_eq!(selected_block(&s.doc, whole(table)), Some(table));
        assert_eq!(selected_block(&s.doc, DocRange::new(DocPos::new(table, 1), DocPos::new(table, 0))), Some(table), "either direction");
        assert_eq!(selected_block(&s.doc, DocRange::caret(DocPos::new(table, 0))), None);
        let text = s.doc.blocks[0].id;
        assert_eq!(selected_block(&s.doc, DocRange::new(DocPos::new(text, 0), DocPos::new(text, 1))), None);
    }

    #[test]
    fn dropping_a_block_onto_another_moves_it_past_it_and_undo_restores() {
        let mut s = Session::with_document(sample::document());
        let ids: Vec<_> = s.doc.blocks.iter().map(|b| b.id).collect();
        assert!(ids.len() >= 4);
        assert!(s.move_block_onto(ids[1], ids[3]));
        let now: Vec<_> = s.doc.blocks.iter().map(|b| b.id).collect();
        assert_eq!(now[3], ids[1], "after the block it was dropped on");
        assert_eq!(now[1], ids[2]);
        assert!(s.move_block_onto(ids[1], ids[0]), "dropping on a block above puts it before that block");
        assert_eq!(s.doc.blocks[0].id, ids[1]);
        assert!(!s.move_block_onto(ids[1], ids[1]));
        assert!(s.undo() && s.undo());
        assert_eq!(s.doc.blocks.iter().map(|b| b.id).collect::<Vec<_>>(), ids);
    }

    #[test]
    fn a_chart_width_is_clamped_and_one_undo_step() {
        let mut s = Session::with_document(sample::document());
        let chart = s.doc.blocks.iter().find(|b| matches!(b.kind, BlockKind::Chart { .. })).unwrap().id;
        assert!(s.set_chart_width(chart, 60));
        let id = s.chart_of_block(chart, Side::Only).unwrap();
        assert_eq!(s.doc.charts[&id].width_pct, 60);
        assert!(s.set_chart_width(chart, 5));
        assert_eq!(s.doc.charts[&id].width_pct, ChartSpec::MIN_WIDTH_PCT);
        assert!(s.undo());
        assert_eq!(s.doc.charts[&id].width_pct, 60);
        assert!(!s.set_chart_width(s.doc.blocks[0].id, 50), "a paragraph has no chart");
    }
}
