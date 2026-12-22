use std::collections::HashSet;

use crate::library::comparable;

const REAL_WORD_LETTERS: usize = 3;
const FEWEST_DIFFERENT_LETTERS: usize = 2;
const WORDS_THAT_CONFIRM_EACH_OTHER: usize = 3;
const LONE_WORD_CONFIDENCE: f32 = 88.0;
const LONE_SHORT_WORD_CONFIDENCE: f32 = 95.0;
const CLEAR_WORDS_PERCENT: usize = 85;
const TALL_WORD: u32 = 44;
const WORD_LEVEL: &str = "5";
const LINE_COLUMNS: std::ops::Range<usize> = 2..5;
const HEIGHT_COLUMN: usize = 9;
const CONFIDENCE_COLUMN: usize = 10;
const TEXT_COLUMN: usize = 11;
const COLUMNS: usize = 12;

#[derive(Debug, Clone, PartialEq)]
struct Word {
    text: String,
    confidence: f32,
    height: u32,
}

#[derive(Debug)]
pub struct WordsOfPage {
    lines: Vec<Vec<Word>>,
}

#[derive(Debug, Default)]
pub struct FoundText {
    lines: Vec<Vec<Word>>,
}

impl Word {
    fn letters(&self) -> usize {
        self.text
            .chars()
            .filter(|letter| letter.is_alphanumeric())
            .count()
    }

    fn is_long_enough(&self) -> bool {
        self.letters() >= REAL_WORD_LETTERS
    }

    fn looks_real(&self) -> bool {
        let different: HashSet<char> = self
            .text
            .chars()
            .filter(|letter| letter.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect();
        self.is_long_enough()
            && different.len() >= FEWEST_DIFFERENT_LETTERS
            && self.letters() * 2 > self.text.chars().count()
    }

    fn is_certain_alone(&self) -> bool {
        let needed = if self.letters() == REAL_WORD_LETTERS {
            LONE_SHORT_WORD_CONFIDENCE
        } else {
            LONE_WORD_CONFIDENCE
        };
        self.looks_real() && self.confidence >= needed
    }
}

impl WordsOfPage {
    pub fn are_hard_to_read(&self, confidence: f32) -> bool {
        let words: Vec<&Word> = self.long_enough().collect();
        let clear = words
            .iter()
            .filter(|word| word.confidence >= confidence)
            .count();
        words.is_empty() || clear * 100 < words.len() * CLEAR_WORDS_PERCENT
    }

    pub fn are_tall(&self) -> bool {
        let mut heights: Vec<u32> = self.long_enough().map(|word| word.height).collect();
        heights.sort_unstable();
        heights
            .get(heights.len() / 2)
            .is_some_and(|height| *height >= TALL_WORD)
    }

    fn long_enough(&self) -> impl Iterator<Item = &Word> {
        self.lines
            .iter()
            .flatten()
            .filter(|word| word.is_long_enough())
    }
}

impl FoundText {
    pub fn add(&mut self, page: &WordsOfPage, lowest_confidence: f32) {
        let known: HashSet<String> = self
            .lines
            .iter()
            .flatten()
            .map(|word| comparable(&word.text))
            .collect();
        let seen = page.lines.iter().map(|line| {
            line.iter()
                .filter(|word| word.confidence >= lowest_confidence && word.letters() > 0)
                .cloned()
                .collect::<Vec<_>>()
        });
        self.lines.extend(seen.filter(|line| {
            line.iter().any(Word::looks_real)
                && line
                    .iter()
                    .any(|word| !known.contains(&comparable(&word.text)))
        }));
    }

    pub fn into_trusted_text(mut self) -> String {
        let different: HashSet<String> = self
            .lines
            .iter()
            .flatten()
            .filter(|word| word.is_long_enough())
            .map(|word| comparable(&word.text))
            .collect();
        if different.len() < WORDS_THAT_CONFIRM_EACH_OTHER {
            self.lines
                .retain(|line| line.iter().any(Word::is_certain_alone));
        }
        self.lines
            .iter()
            .map(|line| {
                line.iter()
                    .map(|word| word.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub fn words_from_tsv(tsv: &str) -> WordsOfPage {
    let mut lines: Vec<Vec<Word>> = Vec::new();
    let mut current = Vec::new();
    for row in tsv.lines() {
        let columns: Vec<&str> = row.splitn(COLUMNS, '\t').collect();
        if columns.len() < COLUMNS || columns[0] != WORD_LEVEL {
            continue;
        }
        let text = columns[TEXT_COLUMN].trim();
        let Ok(confidence) = columns[CONFIDENCE_COLUMN].parse() else {
            continue;
        };
        if text.is_empty() {
            continue;
        }
        if lines.is_empty() || current != columns[LINE_COLUMNS] {
            current = columns[LINE_COLUMNS].to_vec();
            lines.push(Vec::new());
        }
        if let Some(line) = lines.last_mut() {
            line.push(Word {
                text: text.to_owned(),
                confidence,
                height: columns[HEIGHT_COLUMN].parse().unwrap_or_default(),
            });
        }
    }
    WordsOfPage { lines }
}

#[cfg(test)]
mod tests {
    use super::{FoundText, words_from_tsv};

    const HEADER: &str = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext";

    fn tsv(words: &[(u32, &str, &str)]) -> String {
        tall_tsv(20, words)
    }

    fn tall_tsv(height: u32, words: &[(u32, &str, &str)]) -> String {
        let rows = words.iter().map(|(line, confidence, text)| {
            format!("5\t1\t1\t1\t{line}\t1\t10\t10\t50\t{height}\t{confidence}\t{text}")
        });
        std::iter::once(HEADER.to_owned())
            .chain(rows)
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn text_of(words: &[(u32, &str, &str)]) -> String {
        let mut text = FoundText::default();
        text.add(&words_from_tsv(&tsv(words)), 70.0);
        text.into_trusted_text()
    }

    #[test]
    fn only_confident_words_are_kept_line_by_line() {
        assert_eq!(
            text_of(&[
                (1, "96.5", "Sortie"),
                (1, "12.0", "xq"),
                (1, "70.0", "de"),
                (1, "95", "|"),
                (2, "91", "secours"),
                (3, "-1", "bruit"),
                (4, "75", "immédiat"),
            ]),
            "Sortie de\nsecours\nimmédiat"
        );
    }

    #[test]
    fn empty_and_malformed_rows_are_ignored() {
        assert_eq!(text_of(&[(1, "90", "  ")]), "");
        assert!(words_from_tsv("5\t1\t2").lines.is_empty());
        assert!(words_from_tsv("").lines.is_empty());
    }

    #[test]
    fn letters_scattered_in_a_photo_are_not_text() {
        assert_eq!(
            text_of(&[
                (1, "97", "À"),
                (2, "95", "4"),
                (3, "96", "we"),
                (4, "93", "a>")
            ]),
            ""
        );
    }

    #[test]
    fn a_repeated_pattern_is_not_a_word() {
        assert_eq!(text_of(&[(1, "96", "LLL"), (2, "95", "0000")]), "");
    }

    #[test]
    fn a_lone_word_needs_more_certainty_when_it_is_short() {
        assert_eq!(text_of(&[(1, "94", "Whe")]), "");
        assert_eq!(text_of(&[(1, "96", "Bar")]), "Bar");
        assert_eq!(text_of(&[(1, "85", "Musee")]), "");
        assert_eq!(text_of(&[(1, "89", "Musee")]), "Musee");
    }

    #[test]
    fn short_words_are_kept_next_to_a_real_one() {
        assert_eq!(text_of(&[(1, "80", "Le"), (1, "92", "café")]), "Le café");
    }

    #[test]
    fn the_second_look_only_adds_lines_with_something_new() {
        let mut text = FoundText::default();
        text.add(
            &words_from_tsv(&tsv(&[(1, "95", "Grande"), (1, "95", "Fête")])),
            70.0,
        );
        text.add(
            &words_from_tsv(&tsv(&[
                (1, "95", "GRANDE"),
                (1, "95", "fete"),
                (2, "95", "Grande"),
                (2, "95", "brocante"),
            ])),
            80.0,
        );

        assert_eq!(text.into_trusted_text(), "Grande Fête\nGrande brocante");
    }

    #[test]
    fn a_page_is_hard_to_read_when_too_many_words_are_doubtful() {
        let clear = words_from_tsv(&tsv(&[(1, "95", "clair"), (1, "20", "x")]));
        let doubtful = words_from_tsv(&tsv(&[(1, "95", "clair"), (1, "20", "flou")]));

        assert!(!clear.are_hard_to_read(70.0));
        assert!(doubtful.are_hard_to_read(70.0));
        assert!(words_from_tsv("").are_hard_to_read(70.0));
    }

    #[test]
    fn tall_words_are_recognized() {
        assert!(words_from_tsv(&tall_tsv(60, &[(1, "20", "Affiche")])).are_tall());
        assert!(!words_from_tsv(&tall_tsv(20, &[(1, "20", "Affiche")])).are_tall());
        assert!(!words_from_tsv("").are_tall());
    }
}
