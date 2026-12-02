//! Insert > Symbol (P9-S11): the symbols offered, by group, with names to
//! search by. Each one has a glyph in the bundled fonts (Source Sans 3, or
//! the Taka subset): egui draws a box for a missing glyph, and Typst too.
//! No egui.

pub type Symbol = (char, &'static str);

pub const GROUPS: [(&str, &[Symbol]); 4] = [
    (
        "Currency",
        &[
            ('৳', "Taka"),
            ('₹', "Indian rupee"),
            ('$', "Dollar"),
            ('€', "Euro"),
            ('£', "Pound"),
            ('¥', "Yen, yuan"),
            ('¢', "Cent"),
            ('₽', "Ruble"),
            ('₩', "Won"),
            ('₺', "Turkish lira"),
            ('₦', "Naira"),
            ('₱', "Peso"),
            ('₫', "Dong"),
        ],
    ),
    (
        "Arrows",
        &[
            ('←', "Left arrow"),
            ('→', "Right arrow"),
            ('↑', "Up arrow"),
            ('↓', "Down arrow"),
            ('↔', "Left right arrow"),
            ('↕', "Up down arrow"),
            ('↗', "Up right arrow (increase)"),
            ('↘', "Down right arrow (decrease)"),
            ('⇒', "Implies"),
            ('⇐', "Implied by"),
            ('▲', "Up triangle"),
            ('▼', "Down triangle"),
            ('►', "Right pointer"),
            ('◄', "Left pointer"),
        ],
    ),
    (
        "Maths",
        &[
            ('±', "Plus or minus"),
            ('×', "Multiply"),
            ('÷', "Divide"),
            ('−', "Minus"),
            ('≤', "Less than or equal"),
            ('≥', "Greater than or equal"),
            ('≠', "Not equal"),
            ('≈', "Approximately"),
            ('∑', "Sum"),
            ('∏', "Product"),
            ('√', "Square root"),
            ('∞', "Infinity"),
            ('∆', "Change (delta)"),
            ('°', "Degree"),
            ('%', "Percent"),
            ('‰', "Per mille"),
            ('µ', "Micro"),
            ('½', "One half"),
            ('¼', "One quarter"),
            ('¾', "Three quarters"),
            ('²', "Squared"),
            ('³', "Cubed"),
        ],
    ),
    (
        "Other",
        &[
            ('©', "Copyright"),
            ('®', "Registered"),
            ('™', "Trade mark"),
            ('§', "Section"),
            ('¶', "Paragraph mark"),
            ('•', "Bullet"),
            ('…', "Ellipsis"),
            ('–', "En dash"),
            ('—', "Em dash"),
            ('“', "Left double quote"),
            ('”', "Right double quote"),
            ('‘', "Left single quote"),
            ('’', "Right single quote, apostrophe"),
            ('«', "Left guillemet"),
            ('»', "Right guillemet"),
            ('†', "Dagger"),
            ('‡', "Double dagger"),
            ('✓', "Check mark"),
            ('✗', "Cross mark"),
            ('□', "Empty box"),
            ('■', "Filled box"),
            ('●', "Filled circle"),
            ('○', "Circle"),
            ('◆', "Diamond"),
        ],
    ),
];

/// Every symbol, in group order.
pub fn all() -> impl Iterator<Item = Symbol> {
    GROUPS.iter().flat_map(|(_, s)| s.iter().copied())
}

/// The symbols whose name holds every word of `q` (any case), or that are `q`.
pub fn search(q: &str) -> Vec<Symbol> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    all()
        .filter(|(c, name)| {
            let n = name.to_lowercase();
            q == c.to_string() || words.iter().all(|w| n.contains(w))
        })
        .collect()
}

/// The name of `c`, if it is offered.
pub fn name(c: char) -> Option<&'static str> {
    all().find(|(s, _)| *s == c).map(|(_, n)| n)
}

/// `recent` with `c` moved to the front, at most eight.
pub fn remember(recent: &mut Vec<char>, c: char) {
    recent.retain(|r| *r != c);
    recent.insert(0, c);
    recent.truncate(8);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_by_name_or_symbol() {
        assert_eq!(search("taka"), [('৳', "Taka")]);
        assert_eq!(search("৳"), [('৳', "Taka")]);
        assert!(search("right arrow").iter().any(|(c, _)| *c == '→'));
        assert!(search("zzz").is_empty());
        let mut r = vec!['€', '৳'];
        remember(&mut r, '৳');
        assert_eq!(r, ['৳', '€']);
    }

    /// Every symbol has a glyph in a bundled font, so neither the screen nor the PDF shows a box.
    #[test]
    fn every_symbol_has_a_glyph() {
        let faces: Vec<ttf_parser::Face> =
            ledger_layout::fonts::all().filter_map(|d| ttf_parser::Face::parse(d, 0).ok()).collect();
        for (c, name) in all() {
            assert!(faces.iter().any(|f| f.glyph_index(c).is_some()), "{name} ({c}) has no glyph");
        }
    }
}
