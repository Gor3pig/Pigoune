use std::collections::HashSet;

const REAL_WORD_LETTERS: usize = 3;
const FEWEST_DIFFERENT_LETTERS: usize = 2;
const CLEAR_WORDS_PERCENT: usize = 85;
const TALL_WORD: i64 = 44;
const WORD_LEVEL: &str = "5";
const PAGE_COLUMN: usize = 1;
const LINE_COLUMNS: std::ops::Range<usize> = 1..5;
const AREA_COLUMNS: std::ops::Range<usize> = 6..10;
const CONFIDENCE_COLUMN: usize = 10;
const TEXT_COLUMN: usize = 11;
const COLUMNS: usize = 12;
const APOSTROPHES: [char; 2] = ['\'', '\u{2019}'];
const DOUBT_ABOUT_APOSTROPHES: f32 = 30.0;
const HIGHEST_AFTER_DOUBT: f32 = 92.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Area {
    pub left: i64,
    pub top: i64,
    pub right: i64,
    pub bottom: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub confidence: f32,
    pub area: Area,
    pub is_confirmed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReadLine {
    pub page: usize,
    pub words: Vec<Word>,
}

impl Area {
    pub fn width(&self) -> i64 {
        self.right - self.left
    }

    pub fn height(&self) -> i64 {
        self.bottom - self.top
    }

    pub fn surface(&self) -> i64 {
        self.width().max(0) * self.height().max(0)
    }

    pub fn shared_with(&self, other: &Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    pub fn joined_with(&self, other: &Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    pub fn around<'a>(areas: impl Iterator<Item = &'a Self>) -> Option<Self> {
        areas
            .copied()
            .reduce(|whole, area| whole.joined_with(&area))
    }

    pub fn resized(&self, from: usize, to: usize) -> Self {
        let from = i64::try_from(from).unwrap_or(i64::MAX).max(1);
        let to = i64::try_from(to).unwrap_or(i64::MAX);
        Self {
            left: self.left * to / from,
            top: self.top * to / from,
            right: self.right * to / from,
            bottom: self.bottom * to / from,
        }
    }

    pub fn is_centered_in(&self, other: &Self) -> bool {
        let across = self.left.midpoint(self.right);
        let down = self.top.midpoint(self.bottom);
        (other.left..other.right).contains(&across) && (other.top..other.bottom).contains(&down)
    }

    pub fn moved(&self, right: i64, down: i64) -> Self {
        Self {
            left: self.left + right,
            top: self.top + down,
            right: self.right + right,
            bottom: self.bottom + down,
        }
    }
}

impl Word {
    pub fn letters(&self) -> usize {
        self.text
            .chars()
            .filter(|letter| letter.is_alphanumeric())
            .count()
    }

    pub fn is_long_enough(&self) -> bool {
        self.letters() >= REAL_WORD_LETTERS
    }

    pub fn is_short(&self) -> bool {
        self.letters() <= REAL_WORD_LETTERS
    }

    pub fn looks_real(&self) -> bool {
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
}

pub fn are_hard_to_read(lines: &[ReadLine], confidence: f32) -> bool {
    let words: Vec<&Word> = long_enough(lines).collect();
    let clear = words
        .iter()
        .filter(|word| word.confidence >= confidence)
        .count();
    words.is_empty() || clear * 100 < words.len() * CLEAR_WORDS_PERCENT
}

pub fn are_tall(lines: &[ReadLine]) -> bool {
    middle(long_enough(lines).map(|word| word.area.height()).collect())
        .is_some_and(|height| height >= TALL_WORD)
}

pub fn middle(mut values: Vec<i64>) -> Option<i64> {
    values.sort_unstable();
    values.get(values.len() / 2).copied()
}

fn long_enough(lines: &[ReadLine]) -> impl Iterator<Item = &Word> {
    lines
        .iter()
        .flat_map(|line| &line.words)
        .filter(|word| word.is_long_enough())
}

fn area_of(columns: &[&str]) -> Area {
    let [left, top, width, height] =
        [0, 1, 2, 3].map(|index| columns[index].parse().unwrap_or_default());
    Area {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

fn without_doubt_about_apostrophes(text: &str, confidence: f32) -> f32 {
    let joins_letters = text.split_once(APOSTROPHES).is_some_and(|(before, after)| {
        before.ends_with(char::is_alphabetic) && after.starts_with(char::is_alphabetic)
    });
    if joins_letters {
        confidence.max((confidence + DOUBT_ABOUT_APOSTROPHES).min(HIGHEST_AFTER_DOUBT))
    } else {
        confidence
    }
}

pub fn lines_from_tsv(tsv: &str) -> Vec<ReadLine> {
    let mut lines: Vec<ReadLine> = Vec::new();
    let mut current = Vec::new();
    for row in tsv.lines() {
        let columns: Vec<&str> = row.splitn(COLUMNS, '\t').collect();
        if columns.len() < COLUMNS || columns[0] != WORD_LEVEL {
            continue;
        }
        let text = columns[TEXT_COLUMN].trim();
        let Ok(confidence) = columns[CONFIDENCE_COLUMN].parse::<f32>() else {
            continue;
        };
        if text.is_empty() {
            continue;
        }
        if lines.is_empty() || current != columns[LINE_COLUMNS] {
            current = columns[LINE_COLUMNS].to_vec();
            lines.push(ReadLine {
                page: columns[PAGE_COLUMN].parse().unwrap_or(1),
                words: Vec::new(),
            });
        }
        if let Some(line) = lines.last_mut() {
            line.words.push(Word {
                text: text.to_owned(),
                confidence: without_doubt_about_apostrophes(text, confidence),
                area: area_of(&columns[AREA_COLUMNS]),
                is_confirmed: false,
            });
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::{Area, ReadLine, are_hard_to_read, are_tall, lines_from_tsv};

    const HEADER: &str = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext";

    fn read(height: u32, words: &[(u32, u32, &str, &str)]) -> Vec<ReadLine> {
        let rows = words.iter().map(|(page, line, confidence, text)| {
            format!("5\t{page}\t1\t1\t{line}\t1\t10\t20\t50\t{height}\t{confidence}\t{text}")
        });
        let tsv: Vec<String> = std::iter::once(HEADER.to_owned()).chain(rows).collect();
        lines_from_tsv(&tsv.join("\n"))
    }

    fn confidence_of(text: &str, confidence: &str) -> f32 {
        read(20, &[(1, 1, confidence, text)])[0].words[0].confidence
    }

    #[test]
    fn words_are_grouped_by_line_with_their_place() {
        let lines = read(
            20,
            &[
                (1, 1, "96", "Sortie"),
                (1, 1, "91", "de"),
                (2, 1, "90", "secours"),
            ],
        );

        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].words.len(), 2);
        assert_eq!((lines[0].page, lines[1].page), (1, 2));
        assert_eq!(
            lines[1].words[0].area,
            Area {
                left: 10,
                top: 20,
                right: 60,
                bottom: 40
            }
        );
    }

    #[test]
    fn empty_and_malformed_rows_are_ignored() {
        assert!(read(20, &[(1, 1, "90", "  "), (1, 2, "?", "mot")]).is_empty());
        assert!(lines_from_tsv("5\t1\t2").is_empty());
        assert!(lines_from_tsv("").is_empty());
    }

    #[test]
    fn an_apostrophe_between_letters_does_not_make_a_word_doubtful() {
        assert!((confidence_of("L'HEURE", "60") - 90.0).abs() < 0.1);
        assert!((confidence_of("L'HEURE", "96") - 96.0).abs() < 0.1);
        assert!((confidence_of("'HEURE", "60") - 60.0).abs() < 0.1);
    }

    #[test]
    fn a_repeated_pattern_does_not_look_like_a_word() {
        let lines = read(
            20,
            &[
                (1, 1, "96", "LLL"),
                (1, 1, "96", "a|b-c|"),
                (1, 1, "96", "Bar"),
            ],
        );
        let real: Vec<bool> = lines[0].words.iter().map(super::Word::looks_real).collect();

        assert_eq!(real, vec![false, false, true]);
    }

    #[test]
    fn a_page_is_hard_to_read_when_too_many_words_are_doubtful() {
        assert!(!are_hard_to_read(
            &read(20, &[(1, 1, "95", "clair"), (1, 1, "20", "x")]),
            70.0
        ));
        assert!(are_hard_to_read(
            &read(20, &[(1, 1, "95", "clair"), (1, 1, "20", "flou")]),
            70.0
        ));
        assert!(are_hard_to_read(&[], 70.0));
    }

    #[test]
    fn tall_words_are_recognized() {
        assert!(are_tall(&read(60, &[(1, 1, "20", "Affiche")])));
        assert!(!are_tall(&read(20, &[(1, 1, "20", "Affiche")])));
        assert!(!are_tall(&[]));
    }
}
