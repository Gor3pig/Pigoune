use super::comparable;

const LETTERS_PER_READING_ERROR: usize = 6;
const MOST_LINES_OF_A_PASSAGE: usize = 8;
const LETTERS_LOST_PER_ERROR: usize = 2;
const MOST_TYPED_LETTERS: usize = 8_000;
const MOST_LETTERS_OF_A_LINE: usize = 400;
const IMPOSSIBLE: usize = usize::MAX / 4;

type Letters = Vec<char>;

struct TypedText {
    letters: Letters,
    starts_a_word: Vec<bool>,
}

#[must_use]
pub fn with_typed_texts(read: &str, typed: &[&str]) -> String {
    let texts: Vec<TypedText> = typed.iter().map(|text| TypedText::new(text)).collect();
    let is_comparable =
        texts.iter().map(|text| text.letters.len()).sum::<usize>() <= MOST_TYPED_LETTERS;
    let typed_lines = typed
        .iter()
        .flat_map(|text| text.lines())
        .map(str::trim)
        .filter(|line| !line.is_empty());
    typed_lines
        .chain(if is_comparable {
            lines_without(read, &texts)
        } else {
            read.lines().collect()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn lines_without<'a>(read: &'a str, typed: &[TypedText]) -> Vec<&'a str> {
    let lines: Vec<&str> = read.lines().collect();
    let letters: Vec<Letters> = lines.iter().map(|line| words_in(line).concat()).collect();
    let mut kept = Vec::new();
    let mut position = 0;
    while position < lines.len() {
        let typed_lines = typed
            .iter()
            .map(|text| text.passage_at(&letters[position..]))
            .max()
            .map_or(0, |(_, count)| count);
        if typed_lines == 0 {
            kept.push(lines[position]);
        }
        position += typed_lines.max(1);
    }
    kept
}

fn words_in(text: &str) -> Vec<Letters> {
    comparable(text)
        .split_whitespace()
        .map(|word| {
            word.chars()
                .filter(|letter| letter.is_alphanumeric())
                .collect()
        })
        .filter(|word: &Letters| !word.is_empty())
        .collect()
}

fn cost_of_missing(letter: char) -> usize {
    if letter.is_numeric() { IMPOSSIBLE } else { 1 }
}

fn cost_of_replacing(read: char, typed: char) -> usize {
    match (read == typed, read.is_numeric() || typed.is_numeric()) {
        (true, _) => 0,
        (false, true) => IMPOSSIBLE,
        (false, false) => 1,
    }
}

impl TypedText {
    fn new(text: &str) -> Self {
        let mut letters = Letters::new();
        let mut starts_a_word = Vec::new();
        for word in words_in(text) {
            starts_a_word.extend((0..word.len()).map(|index| index == 0));
            letters.extend(word);
        }
        starts_a_word.push(true);
        Self {
            letters,
            starts_a_word,
        }
    }

    fn passage_at(&self, lines: &[Letters]) -> (usize, usize) {
        let mut best = (0, 0);
        if lines[0].is_empty() || self.letters.is_empty() {
            return best;
        }
        let longest: usize = lines
            .iter()
            .take(MOST_LINES_OF_A_PASSAGE)
            .map(Vec::len)
            .sum();
        let mut errors = self.before_the_first_letter();
        let mut read = 0;
        for (index, line) in lines.iter().take(MOST_LINES_OF_A_PASSAGE).enumerate() {
            if line.len() > MOST_LETTERS_OF_A_LINE {
                break;
            }
            for letter in line {
                errors = self.after_letter(*letter, &errors);
            }
            read += line.len();
            let fewest = self.fewest_errors(&errors);
            if fewest <= read / LETTERS_PER_READING_ERROR {
                let score = read.saturating_sub(fewest * LETTERS_LOST_PER_ERROR);
                if score > best.0 {
                    best = (score, index + 1);
                }
            }
            let is_hopeless = errors
                .iter()
                .all(|errors| *errors > longest / LETTERS_PER_READING_ERROR);
            if is_hopeless {
                break;
            }
        }
        best
    }

    fn before_the_first_letter(&self) -> Vec<usize> {
        let mut errors = Vec::with_capacity(self.starts_a_word.len());
        for (position, starts_a_word) in self.starts_a_word.iter().enumerate() {
            errors.push(if *starts_a_word {
                0
            } else {
                IMPOSSIBLE.min(errors[position - 1] + cost_of_missing(self.letters[position - 1]))
            });
        }
        errors
    }

    fn after_letter(&self, read: char, before: &[usize]) -> Vec<usize> {
        let mut errors = Vec::with_capacity(before.len());
        errors.push(IMPOSSIBLE.min(before[0] + cost_of_missing(read)));
        for (position, typed) in self.letters.iter().enumerate() {
            let replaced = before[position] + cost_of_replacing(read, *typed);
            let added = before[position + 1] + cost_of_missing(read);
            let missed = errors[position] + cost_of_missing(*typed);
            errors.push(IMPOSSIBLE.min(replaced.min(added).min(missed)));
        }
        errors
    }

    fn fewest_errors(&self, errors: &[usize]) -> usize {
        errors
            .iter()
            .zip(&self.starts_a_word)
            .filter(|(_, ends_a_word)| **ends_a_word)
            .map(|(errors, _)| *errors)
            .min()
            .unwrap_or(IMPOSSIBLE)
    }
}
