//! Spell check (P16-S2, no egui): Hunspell dictionaries for British and
//! American English, built into the executable (`dict/`, see its LICENSE),
//! read by `spellbook`. Words the user adds are kept in `words.txt` in the
//! profile folder.

use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use ledger_model::Language;

const FILE: &str = "words.txt";

#[derive(Default)]
pub struct Speller {
    uk: OnceCell<Option<spellbook::Dictionary>>,
    us: OnceCell<Option<spellbook::Dictionary>>,
    file: Option<PathBuf>,
    added: BTreeSet<String>,
    /// Ignored until the app closes.
    ignored: BTreeSet<String>,
    /// Counts changes to the word lists, so cached results are redone.
    pub revision: u64,
}

impl Speller {
    pub fn load(profile: &Path) -> Self {
        let file = profile.join(FILE);
        let added = fs::read_to_string(&file)
            .map(|t| t.lines().filter(|l| !l.is_empty()).map(str::to_string).collect())
            .unwrap_or_default();
        Self { file: Some(file), added, ..Self::default() }
    }

    fn dictionary(&self, language: Language) -> Option<&spellbook::Dictionary> {
        let read = |aff, dic| spellbook::Dictionary::new(aff, dic).ok();
        match language {
            Language::EnglishUk => self
                .uk
                .get_or_init(|| read(include_str!("../dict/en_GB.aff"), include_str!("../dict/en_GB.dic")))
                .as_ref(),
            Language::EnglishUs => self
                .us
                .get_or_init(|| read(include_str!("../dict/en_US.aff"), include_str!("../dict/en_US.dic")))
                .as_ref(),
            Language::Off => None,
        }
    }

    pub fn is_correct(&self, language: Language, word: &str) -> bool {
        let word = word.replace('’', "'");
        if self.added.contains(&word) || self.ignored.contains(&word) {
            return true;
        }
        self.dictionary(language).is_none_or(|d| d.check(&word))
    }

    /// The misspelled words of `text`, as character ranges.
    pub fn mistakes(&self, language: Language, text: &str) -> Vec<(usize, usize)> {
        if language == Language::Off {
            return vec![];
        }
        words(text)
            .into_iter()
            .filter(|(_, _, w)| !self.is_correct(language, w))
            .map(|(a, b, _)| (a, b))
            .collect()
    }

    pub fn suggest(&self, language: Language, word: &str) -> Vec<String> {
        let mut out = vec![];
        if let Some(d) = self.dictionary(language) {
            d.suggest(&word.replace('’', "'"), &mut out);
        }
        out.truncate(6);
        out
    }

    pub fn add(&mut self, word: &str) {
        self.added.insert(word.replace('’', "'"));
        self.revision += 1;
        if let Some(file) = &self.file {
            let text: String = self.added.iter().map(|w| format!("{w}\n")).collect();
            let _ = file.parent().map(fs::create_dir_all);
            let _ = fs::write(file, text);
        }
    }

    pub fn ignore(&mut self, word: &str) {
        self.ignored.insert(word.replace('’', "'"));
        self.revision += 1;
    }
}

/// The words worth checking, with their character ranges. Left alone: anything
/// with a digit, an `@`, `_` or `/`, a web address, a single letter, and
/// abbreviations written in capitals.
pub fn words(text: &str) -> Vec<(usize, usize, String)> {
    let mut out = vec![];
    let chars: Vec<char> = text.chars().collect();
    let mut start = 0;
    for i in 0..=chars.len() {
        if i < chars.len() && !chars[i].is_whitespace() {
            continue;
        }
        let chunk = &chars[start..i];
        let skip = chunk.iter().any(|c| c.is_ascii_digit() || matches!(c, '@' | '_' | '/' | '\\'))
            || chunk.windows(2).any(|w| w[0].is_alphabetic() && w[1] == '.')
                && chunk.iter().filter(|c| **c == '.').count() > 1
            || chunk.iter().collect::<String>().starts_with("www.");
        if !skip {
            let mut from = None;
            for j in 0..=chunk.len() {
                let letter = j < chunk.len()
                    && (chunk[j].is_alphabetic()
                        || matches!(chunk[j], '\'' | '’')
                            && from.is_some()
                            && chunk.get(j + 1).is_some_and(|c| c.is_alphabetic()));
                match (letter, from) {
                    (true, None) => from = Some(j),
                    (false, Some(f)) => {
                        let w = &chunk[f..j];
                        let capitals = w.iter().filter(|c| c.is_uppercase()).count();
                        // "ADR", "CRRs": abbreviations.
                        if w.len() > 1 && !(capitals > 1 && capitals + 1 >= w.len()) {
                            out.push((start + f, start + j, w.iter().collect()));
                        }
                        from = None;
                    }
                    _ => {}
                }
            }
        }
        start = i + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_leave_out_numbers_addresses_and_abbreviations() {
        let found: Vec<String> = words("The bank’s ADR, FY2025 e.g. www.x.org a@b.com CRRs rose—sharply.")
            .into_iter()
            .map(|w| w.2)
            .collect();
        assert_eq!(found, ["The", "bank’s", "rose", "sharply"]);
    }

    #[test]
    fn british_and_american_differ_and_added_words_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Speller::load(dir.path());
        let text = "The colour of the liquidty report";
        assert_eq!(s.mistakes(Language::EnglishUk, text), [(18, 26)]);
        assert_eq!(s.mistakes(Language::EnglishUs, text), [(4, 10), (18, 26)]);
        assert_eq!(s.mistakes(Language::Off, text), []);
        assert!(s.suggest(Language::EnglishUk, "liquidty").contains(&"liquidity".to_string()));
        assert!(!s.is_correct(Language::EnglishUk, "Mudaraba"));
        s.add("Mudaraba");
        assert!(Speller::load(dir.path()).is_correct(Language::EnglishUk, "Mudaraba"));
        assert!(s.is_correct(Language::EnglishUk, "bank’s"));
    }
}
