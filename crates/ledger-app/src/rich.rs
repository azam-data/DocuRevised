//! A paragraph's text as one string with a style for every character, which is
//! what a text box edits. Converts to and from the model's runs.

use ledger_model::{BlockId, ColId, RowId, Run, TableId, TextStyle};

/// The character that stands for a live field inside the edited string.
pub const FIELD_CHAR: char = '\u{FFFC}';

pub type FieldRef = (TableId, RowId, ColId);

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Attr {
    pub style: TextStyle,
    pub field: Option<FieldRef>,
    /// A cross-reference (P9-S4): target block, and whether it shows the page.
    pub reference: Option<(BlockId, bool)>,
    /// A footnote's words (P9-S5).
    pub note: Option<std::sync::Arc<str>>,
}

pub use ledger_model::StyleProp;

/// Text with one [`Attr`] per character. `attrs.len()` is always the number of chars.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StyledText {
    pub text: String,
    pub attrs: Vec<Attr>,
}

impl StyledText {
    pub fn from_runs(runs: &[Run]) -> Self {
        let mut out = Self::default();
        for run in runs {
            match run {
                Run::Text { text, style } => {
                    out.text.push_str(text);
                    out.attrs.extend(text.chars().map(|_| Attr { style: *style, ..Attr::default() }));
                }
                Run::Field { table, row, col } => {
                    out.text.push(FIELD_CHAR);
                    out.attrs.push(Attr { field: Some((*table, *row, *col)), ..Attr::default() });
                }
                Run::Note { text } => {
                    out.text.push(FIELD_CHAR);
                    out.attrs.push(Attr { note: Some(text.as_str().into()), ..Attr::default() });
                }
                Run::Ref { block, page } => {
                    out.text.push(FIELD_CHAR);
                    out.attrs.push(Attr { reference: Some((*block, *page)), ..Attr::default() });
                }
            }
        }
        out
    }

    pub fn plain(text: &str) -> Self {
        Self { text: text.into(), attrs: vec![Attr::default(); text.chars().count()] }
    }

    /// Runs for the model: neighbouring characters with the same style share one run.
    pub fn to_runs(&self) -> Vec<Run> {
        let mut runs: Vec<Run> = Vec::new();
        for (ch, attr) in self.text.chars().zip(&self.attrs) {
            if let Some((table, row, col)) = attr.field {
                runs.push(Run::Field { table, row, col });
                continue;
            }
            if let Some(text) = &attr.note {
                runs.push(Run::Note { text: text.to_string() });
                continue;
            }
            if let Some((block, page)) = attr.reference {
                runs.push(Run::Ref { block, page });
                continue;
            }
            match runs.last_mut() {
                Some(Run::Text { text, style }) if *style == attr.style => text.push(ch),
                _ => runs.push(Run::Text { text: ch.to_string(), style: attr.style }),
            }
        }
        runs
    }

    /// Number of characters.
    pub fn len(&self) -> usize {
        self.attrs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.attrs.is_empty()
    }

    /// The style a character typed at `at` takes: that of the character before it,
    /// or the one after it at the start. Fields do not pass their look on.
    pub fn style_for_insert_at(&self, at: usize) -> TextStyle {
        let before = at.checked_sub(1).and_then(|i| self.attrs.get(i));
        before.or(self.attrs.get(at)).map(|a| a.style).unwrap_or_default()
    }

    /// Take on `new` as the text after an edit in a text box. Characters in the
    /// unchanged start and end keep their attributes; inserted ones get
    /// `typing_style`, or else the style of the text they were typed next to.
    pub fn update_text(&mut self, new: &str, typing_style: Option<TextStyle>) {
        if new == self.text {
            return;
        }
        let (prefix, removed, inserted) = diff(&self.text, new);
        let style = typing_style.unwrap_or_else(|| self.style_for_insert_at(prefix));
        let added = inserted.chars().map(|_| Attr { style, ..Attr::default() });
        self.attrs.splice(prefix..prefix + removed, added);
        self.text = new.to_string();
    }

    /// Split at character `at`; `self` keeps the start, the end is returned.
    pub fn split_off(&mut self, at: usize) -> StyledText {
        let at = at.min(self.len());
        let byte = byte_index(&self.text, at);
        StyledText { text: self.text.split_off(byte), attrs: self.attrs.split_off(at) }
    }

    pub fn append(&mut self, other: StyledText) {
        self.text.push_str(&other.text);
        self.attrs.extend(other.attrs);
    }

    /// Remove the characters in `range` (char indices).
    pub fn remove(&mut self, start: usize, end: usize) {
        let (a, b) = (byte_index(&self.text, start), byte_index(&self.text, end));
        self.text.replace_range(a..b, "");
        self.attrs.drain(start..end);
    }

    /// Whether every character in `start..end` has `prop` (false for an empty range).
    pub fn all_have(&self, start: usize, end: usize, prop: StyleProp) -> bool {
        let slice = &self.attrs[start.min(self.len())..end.min(self.len())];
        !slice.is_empty() && slice.iter().all(|a| prop.get(&a.style))
    }

    /// Turn `prop` on for `start..end`, or off if every character there has it already.
    pub fn toggle(&mut self, start: usize, end: usize, prop: StyleProp) {
        let on = !self.all_have(start, end, prop);
        let end = end.min(self.len());
        for a in &mut self.attrs[start.min(end)..end] {
            prop.set(&mut a.style, on);
        }
    }
}

/// `(prefix, removed, inserted)`: the characters before the change, how many
/// characters of `old` were replaced, and what replaced them.
pub fn diff<'a>(old: &str, new: &'a str) -> (usize, usize, &'a str) {
    let prefix = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).count();
    let (old_len, new_len) = (old.chars().count(), new.chars().count());
    let max_suffix = old_len.min(new_len) - prefix;
    let suffix = old.chars().rev().zip(new.chars().rev()).take(max_suffix).take_while(|(a, b)| a == b).count();
    let inserted = &new[byte_index(new, prefix)..byte_index(new, new_len - suffix)];
    (prefix, old_len - prefix - suffix, inserted)
}

pub fn byte_index(s: &str, char_index: usize) -> usize {
    s.char_indices().nth(char_index).map(|(i, _)| i).unwrap_or(s.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold() -> TextStyle {
        TextStyle { bold: true, ..Default::default() }
    }

    #[test]
    fn runs_round_trip_and_merge() {
        let runs = vec![
            Run::Text { text: "Total ".into(), style: TextStyle::default() },
            Run::Text { text: "deposits".into(), style: bold() },
            Run::Field { table: TableId(1), row: RowId(2), col: ColId(3) },
            Run::Text { text: ".".into(), style: TextStyle::default() },
        ];
        let st = StyledText::from_runs(&runs);
        assert_eq!(st.len(), 16);
        assert_eq!(st.to_runs(), runs);
        let split = vec![
            Run::Text { text: "a".into(), style: TextStyle::default() },
            Run::Text { text: "b".into(), style: TextStyle::default() },
        ];
        assert_eq!(
            StyledText::from_runs(&split).to_runs(),
            vec![Run::Text { text: "ab".into(), style: TextStyle::default() }]
        );
        assert!(StyledText::default().to_runs().is_empty());
    }

    #[test]
    fn diff_finds_the_changed_middle() {
        assert_eq!(diff("hello", "help me"), (3, 2, "p me"));
        assert_eq!(diff("aaa", "aaaa"), (3, 0, "a"));
        assert_eq!(diff("abc", "ac"), (1, 1, ""));
        assert_eq!(diff("৳১০০", "৳২০০"), (1, 1, "২"));
    }

    #[test]
    fn typing_takes_the_style_of_the_text_before_it() {
        let mut st = StyledText::from_runs(&[
            Run::Text { text: "ab".into(), style: bold() },
            Run::Text { text: "cd".into(), style: TextStyle::default() },
        ]);
        st.update_text("abXcd", None);
        assert!(st.attrs[2].style.bold);
        st.update_text("YabXcd", None);
        assert!(st.attrs[0].style.bold, "at the start, the style after");
        st.update_text("YabXcdZ", Some(TextStyle { italic: true, ..Default::default() }));
        assert!(st.attrs[6].style.italic && !st.attrs[6].style.bold);
        assert_eq!(st.attrs.len(), 7);
    }

    #[test]
    fn toggling_a_range() {
        let mut st = StyledText::plain("hello world");
        st.toggle(0, 5, StyleProp::Bold);
        assert!(st.all_have(0, 5, StyleProp::Bold));
        assert!(!st.all_have(0, 6, StyleProp::Bold));
        st.toggle(0, 6, StyleProp::Bold);
        assert!(st.all_have(0, 6, StyleProp::Bold), "mixed becomes all on");
        st.toggle(0, 6, StyleProp::Bold);
        assert!(!st.attrs.iter().any(|a| a.style.bold), "all on becomes off");
    }

    #[test]
    fn split_and_append() {
        let mut st = StyledText::plain("৳ one two");
        let tail = st.split_off(5);
        assert_eq!((st.text.as_str(), tail.text.as_str()), ("৳ one", " two"));
        st.append(tail);
        assert_eq!(st, StyledText::plain("৳ one two"));
        st.remove(1, 5);
        assert_eq!(st.text, "৳ two");
    }
}
