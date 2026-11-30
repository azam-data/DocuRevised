//! Column widths: every table fills the text width on its own. No egui here.
//!
//! A column with no weight fits its content: its share of the width follows the
//! widest thing in it (header included), like Typst `auto` turned into `fr`. A
//! column with a weight gets `width × weight ÷ sum of weights` of what is left.
//! Dragging a border turns every column's current width into a weight, so the
//! total stays at the text width.

/// Weights are stored in thousandths of the table width after a drag.
pub const WEIGHT_SCALE: f32 = 1000.0;

/// Pixel widths that together fill `width`. `natural[i]` is the width column `i`
/// needs to show its widest cell on one line (padding included).
pub fn column_widths(weights: &[Option<u32>], natural: &[f32], width: f32) -> Vec<f32> {
    let n = weights.len();
    if n == 0 {
        return vec![];
    }
    let nat = |i: usize| natural.get(i).copied().unwrap_or(1.0).max(1.0);
    let w = |i: usize| weights[i].unwrap_or(0).max(1) as f32;
    let auto: Vec<usize> = (0..n).filter(|&i| weights[i].is_none()).collect();
    if auto.len() == n {
        let sum: f32 = (0..n).map(nat).sum();
        return (0..n).map(|i| width * nat(i) / sum).collect();
    }
    let sum_w: f32 = (0..n).filter(|&i| weights[i].is_some()).map(w).sum();
    if auto.is_empty() {
        return (0..n).map(|i| width * w(i) / sum_w).collect();
    }
    // Mixed: auto columns take their natural width; weighted columns share the
    // rest, keeping at least a fair minimum each (auto columns shrink for it).
    let n_weighted = (n - auto.len()) as f32;
    let need = n_weighted * width / (n as f32 * 2.0);
    let a: f32 = auto.iter().map(|&i| nat(i)).sum();
    let (auto_scale, rest) = if width - a >= need { (1.0, width - a) } else { ((width - need) / a, need) };
    (0..n)
        .map(|i| if weights[i].is_none() { nat(i) * auto_scale } else { rest * w(i) / sum_w })
        .collect()
}

/// How much to shrink the font so that content-fitted columns fit the width:
/// 1.0 when they already fit. Only for tables where every column fits content.
pub fn fit_scale(weights: &[Option<u32>], natural: &[f32], width: f32) -> f32 {
    let sum: f32 = natural.iter().sum();
    if weights.iter().all(Option::is_none) && sum > width && sum > 0.0 { width / sum } else { 1.0 }
}

/// Widths after dragging the border on the right of column `i` by `dx` pixels:
/// the column on its right gives or takes the difference, so the total is
/// unchanged. Neither column gets narrower than `min`.
pub fn drag(widths: &[f32], i: usize, dx: f32, min: f32) -> Vec<f32> {
    let mut out = widths.to_vec();
    if i + 1 >= out.len() {
        return out;
    }
    let (a, b) = (out[i], out[i + 1]);
    let min = min.min(a).min(b);
    let dx = dx.clamp(min - a, b - min);
    out[i] = a + dx;
    out[i + 1] = b - dx;
    out
}

/// Pixel widths as weights in thousandths of their total (each at least 1).
pub fn to_weights(widths: &[f32]) -> Vec<u32> {
    let total: f32 = widths.iter().sum();
    if total <= 0.0 {
        return vec![1; widths.len()];
    }
    widths.iter().map(|w| ((w / total * WEIGHT_SCALE).round() as u32).max(1)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn total(v: &[f32]) -> f32 {
        v.iter().sum()
    }

    #[test]
    fn fit_to_content_fills_the_width_in_proportion() {
        let w = column_widths(&[None, None, None], &[100.0, 50.0, 50.0], 400.0);
        assert_eq!(w, vec![200.0, 100.0, 100.0]);
    }

    #[test]
    fn weights_share_the_width() {
        let w = column_widths(&[Some(2), Some(1), Some(1)], &[10.0, 10.0, 10.0], 400.0);
        assert_eq!(w, vec![200.0, 100.0, 100.0]);
    }

    #[test]
    fn mixed_columns_still_fill_the_width() {
        let w = column_widths(&[None, Some(1), Some(3)], &[100.0, 1.0, 1.0], 500.0);
        assert_eq!(w, vec![100.0, 100.0, 300.0]);
        // An auto column too wide for the rest shrinks so the weighted ones keep a minimum.
        let w = column_widths(&[None, Some(1)], &[1000.0, 1.0], 400.0);
        assert!((total(&w) - 400.0).abs() < 0.01 && w[1] >= 100.0, "{w:?}");
    }

    #[test]
    fn the_font_shrinks_only_when_content_is_too_wide() {
        assert_eq!(fit_scale(&[None, None], &[100.0, 100.0], 400.0), 1.0);
        assert_eq!(fit_scale(&[None, None], &[400.0, 400.0], 400.0), 0.5);
        assert_eq!(fit_scale(&[Some(1), None], &[400.0, 400.0], 400.0), 1.0);
    }

    #[test]
    fn dragging_keeps_the_total_and_a_minimum() {
        let w = drag(&[100.0, 100.0, 200.0], 0, 30.0, 20.0);
        assert_eq!(w, vec![130.0, 70.0, 200.0]);
        let w = drag(&[100.0, 100.0, 200.0], 1, 500.0, 20.0);
        assert_eq!(w, vec![100.0, 280.0, 20.0]);
        assert_eq!(drag(&[100.0, 100.0], 1, 5.0, 20.0), vec![100.0, 100.0], "no border right of the last column");
        assert_eq!(to_weights(&[100.0, 300.0]), vec![250, 750]);
    }
}
