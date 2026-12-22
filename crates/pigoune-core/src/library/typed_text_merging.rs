use super::comparable;

const LETTERS_PER_READING_ERROR: usize = 6;
const MOST_LINES_OF_A_PASSAGE: usize = 8;
const LETTERS_LOST_PER_ERROR: usize = 2;

type Word = Vec<char>;

#[must_use]
pub fn with_typed_texts(read: &str, typed: &[&str]) -> String {
    let typed_words: Vec<Vec<Word>> = typed.iter().map(|text| words_in(text)).collect();
    let typed_lines = typed
        .iter()
        .flat_map(|text| text.lines())
        .map(str::trim)
        .filter(|line| !line.is_empty());
    typed_lines
        .chain(lines_without(read, &typed_words))
        .collect::<Vec<_>>()
        .join("\n")
}

fn lines_without<'a>(read: &'a str, typed: &[Vec<Word>]) -> Vec<&'a str> {
    let lines: Vec<&str> = read.lines().collect();
    let letters: Vec<Word> = lines.iter().map(|line| words_in(line).concat()).collect();
    let mut kept = Vec::new();
    let mut position = 0;
    while position < lines.len() {
        let typed_lines = lines_of_typed_text(&letters[position..], typed);
        if typed_lines == 0 {
            kept.push(lines[position]);
        }
        position += typed_lines.max(1);
    }
    kept
}

fn lines_of_typed_text(letters: &[Word], typed: &[Vec<Word>]) -> usize {
    if letters[0].is_empty() {
        return 0;
    }
    let mut passage = Word::new();
    let mut best_score = 0;
    let mut best_count = 0;
    for (index, line) in letters.iter().take(MOST_LINES_OF_A_PASSAGE).enumerate() {
        passage.extend(line);
        let errors = typed
            .iter()
            .filter_map(|words| reading_errors(&passage, words))
            .min();
        let score = errors.map_or(0, |errors| {
            passage
                .len()
                .saturating_sub(errors * LETTERS_LOST_PER_ERROR)
        });
        if score > best_score {
            best_score = score;
            best_count = index + 1;
        }
    }
    best_count
}

fn words_in(text: &str) -> Vec<Word> {
    comparable(text)
        .split_whitespace()
        .map(|word| {
            word.chars()
                .filter(|letter| letter.is_alphanumeric())
                .collect()
        })
        .filter(|word: &Word| !word.is_empty())
        .collect()
}

fn reading_errors(read: &[char], words: &[Word]) -> Option<usize> {
    let allowed = read.len() / LETTERS_PER_READING_ERROR;
    let mut fewest = None;
    for start in 0..words.len() {
        let mut typed = Word::new();
        for word in &words[start..] {
            typed.extend(word);
            if typed.len() > read.len() + allowed {
                break;
            }
            if typed.len() + allowed >= read.len() && digits_of(read) == digits_of(&typed) {
                fewest = differences(read, &typed, allowed)
                    .into_iter()
                    .chain(fewest)
                    .min();
            }
        }
    }
    fewest
}

fn digits_of(text: &[char]) -> Word {
    text.iter()
        .copied()
        .filter(|letter| letter.is_numeric())
        .collect()
}

fn differences(first: &[char], second: &[char], allowed: usize) -> Option<usize> {
    let mut above: Vec<usize> = (0..=second.len()).collect();
    for (row, letter) in first.iter().enumerate() {
        let mut current = vec![row + 1];
        for (column, other) in second.iter().enumerate() {
            let replaced = above[column] + usize::from(letter != other);
            let added_or_missing = above[column + 1].min(current[column]) + 1;
            current.push(replaced.min(added_or_missing));
        }
        if current.iter().all(|errors| *errors > allowed) {
            return None;
        }
        above = current;
    }
    Some(above[second.len()]).filter(|errors| *errors <= allowed)
}
