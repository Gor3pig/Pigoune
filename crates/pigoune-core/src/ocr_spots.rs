use std::collections::HashSet;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::ocr_columns::column_by_column;
use crate::ocr_words::{Area, ReadLine, Word};

const WORDS_THAT_CONFIRM_EACH_OTHER: usize = 3;
const LONE_WORD_CONFIDENCE: f32 = 90.0;
const LONE_SHORT_WORD_CONFIDENCE: f32 = 95.0;
const LONE_CONFIRMED_WORD_CONFIDENCE: f32 = 75.0;
const LONE_CONFIRMED_SHORT_WORD_CONFIDENCE: f32 = 90.0;
const CONFIRMED_CONFIDENCE: f32 = 50.0;
const UNCHECKED_CONFIDENCE: f32 = 70.0;
const DISPUTED_CONFIDENCE: f32 = 86.0;
const NO_BETTER_THAN_CHANCE: f32 = 50.0;
const SAME_PLACE_PERCENT: i64 = 40;
const SAME_HEIGHT_PERCENT: i64 = 50;
const SAME_LINE_PERCENT: i64 = 60;
const LETTERS_THAT_ALLOW_A_DOUBT: usize = 5;
const UNTOUCHED_LOOK: usize = 0;
const AS_CLEAR: f32 = 0.8;
const MANY_WORDS: usize = 400;
const NARROWEST_SPACE_PERCENT: i64 = 16;
const CLEAR_SPACE_PERCENT: i64 = 40;
const MOST_DOUBT_ABOUT_SPACES: f32 = 25.0;
const WIDEST_SPACE_PERCENT: i64 = 130;
const COVERED_PERCENT: i64 = 50;
const ECHO_PERCENT: i64 = 25;

#[derive(Debug, Clone)]
struct Reading {
    look: usize,
    words: Vec<Word>,
}

#[derive(Debug, Clone, Default)]
struct Spot {
    readings: Vec<Reading>,
}

struct Belief {
    reading: Reading,
    area: Area,
    support: f32,
}

#[derive(Debug, Default)]
struct FoundLine {
    spots: Vec<Spot>,
    was_checked: bool,
    suspected: Vec<Area>,
}

#[derive(Debug, Default)]
pub struct LineToCheck {
    pub look: usize,
    pub words: Vec<Area>,
    pub free_from: Option<i64>,
    pub free_to: Option<i64>,
}

#[derive(Debug, Default)]
pub struct FoundText {
    lines: Vec<FoundLine>,
    looks: usize,
}

fn letters_of(text: &str) -> String {
    text.nfd()
        .filter(|letter| letter.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn are_almost_the_same(first: &str, second: &str) -> bool {
    let (short, long) = if first.len() <= second.len() {
        (first, second)
    } else {
        (second, first)
    };
    short.chars().count() >= LETTERS_THAT_ALLOW_A_DOUBT
        && (long.strip_prefix(|_: char| true) == Some(short)
            || long.strip_suffix(|_: char| true) == Some(short))
}

fn accents_of(text: &str) -> usize {
    text.nfd()
        .filter(|letter| is_combining_mark(*letter))
        .count()
}

fn as_f32(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

fn are_at_the_same_place(first: &Area, second: &Area) -> bool {
    let shared = first.shared_with(second);
    let smallest = first.surface().min(second.surface());
    let (low, high) = (
        first.height().min(second.height()),
        first.height().max(second.height()),
    );
    shared.width() > 0
        && shared.height() > 0
        && shared.surface() * 100 >= smallest * SAME_PLACE_PERCENT
        && low * 100 >= high * SAME_HEIGHT_PERCENT
}

fn are_on_the_same_line(first: &Area, second: &Area) -> bool {
    let shared = first.shared_with(second).height();
    shared * 100 >= first.height().min(second.height()) * SAME_LINE_PERCENT
}

impl Reading {
    fn letters(&self) -> String {
        self.words
            .iter()
            .map(|word| letters_of(&word.text))
            .collect()
    }

    fn accents(&self) -> usize {
        self.words.iter().map(|word| accents_of(&word.text)).sum()
    }

    fn confidence(&self) -> f32 {
        let letters: usize = self.words.iter().map(Word::letters).sum();
        let sum: f32 = self
            .words
            .iter()
            .map(|word| word.confidence * as_f32(word.letters()))
            .sum();
        sum / as_f32(letters.max(1))
    }

    fn weight(&self) -> f32 {
        self.words
            .iter()
            .map(|word| (word.confidence - NO_BETTER_THAN_CHANCE) * as_f32(word.letters()))
            .sum()
    }

    fn is_cut_short_from(&self, whole: &Self) -> bool {
        let (seen, all) = (self.letters(), whole.letters());
        let (seen_area, whole_area) = (self.area(), whole.area());
        let letter = whole_area.width() / i64::try_from(all.chars().count().max(1)).unwrap_or(1);
        whole.confidence() >= DISPUTED_CONFIDENCE
            && are_almost_the_same(&seen, &all)
            && seen.len() < all.len()
            && (whole_area.width() - seen_area.width()) * 2 > letter
    }

    fn has_spaces_of(&self, percent: i64) -> bool {
        self.words.windows(2).all(|pair| {
            let gap = pair[1].area.left - pair[0].area.right;
            let height = pair[0].area.height().max(pair[1].area.height());
            gap * 100 >= height * percent
        })
    }

    fn space_like(&mut self, other: &Self) {
        if other.words.len() <= self.words.len() {
            return;
        }
        let mut letters = self
            .words
            .iter()
            .flat_map(|word| word.text.chars())
            .peekable();
        let words: Vec<Word> = other
            .words
            .iter()
            .map(|word| {
                let mut text = String::new();
                let mut missing = word.letters();
                while let Some(letter) =
                    letters.next_if(|letter| missing > 0 || !letter.is_alphanumeric())
                {
                    missing -= usize::from(letter.is_alphanumeric());
                    text.push(letter);
                }
                Word {
                    text,
                    ..word.clone()
                }
            })
            .collect();
        self.words = words;
    }

    fn area(&self) -> Area {
        Area::around(self.words.iter().map(|word| &word.area)).unwrap_or_default()
    }
}

impl Belief {
    fn is_covered_by(&self, other: &Self, is_later: bool) -> bool {
        let shared = self.area.shared_with(&other.area);
        let smallest = self.area.surface().min(other.area.surface());
        (other.support > self.support || (!is_later && other.support >= self.support))
            && shared.width() > 0
            && shared.height() > 0
            && shared.surface() * 100 >= smallest * COVERED_PERCENT
    }
}

impl Spot {
    fn read_by(look: usize, word: Word) -> Self {
        Self {
            readings: vec![Reading {
                look,
                words: vec![word],
            }],
        }
    }

    fn words(&self) -> impl Iterator<Item = &Word> {
        self.readings.iter().flat_map(|reading| &reading.words)
    }

    fn area(&self) -> Area {
        Area::around(self.words().map(|word| &word.area)).unwrap_or_default()
    }

    fn is_at_the_place_of(&self, other: &Self) -> bool {
        self.words().any(|word| {
            other
                .words()
                .any(|known| are_at_the_same_place(&word.area, &known.area))
        })
    }

    fn is_confirmed(&self) -> bool {
        self.readings.iter().enumerate().any(|(index, reading)| {
            reading.words.iter().any(|word| !word.is_short())
                && self.readings[..index]
                    .iter()
                    .any(|other| other.letters() == reading.letters())
        })
    }

    fn join(&mut self, other: Self) {
        for reading in other.readings {
            match self
                .readings
                .iter_mut()
                .find(|known| known.look == reading.look)
            {
                Some(known) => {
                    known.words.extend(reading.words);
                    known.words.sort_by_key(|word| word.area.left);
                }
                None => self.readings.push(reading),
            }
        }
    }

    fn believed(&self, is_among_others: bool) -> Option<Belief> {
        let agreeing = |reading: &Reading| {
            let letters = reading.letters();
            self.readings
                .iter()
                .filter(move |other| other.letters() == letters)
        };
        let support = |reading: &Reading| {
            let cut_short = self
                .readings
                .iter()
                .filter(|other| other.is_cut_short_from(reading));
            agreeing(reading)
                .chain(cut_short)
                .map(Reading::weight)
                .sum::<f32>()
        };
        let best = self
            .readings
            .iter()
            .max_by(|first, second| support(first).total_cmp(&support(second)))?;
        let confidence = agreeing(best).map(Reading::confidence).fold(0.0, f32::max);
        let is_confirmed = agreeing(best).count() > 1;
        let is_almost_confirmed = is_confirmed
            || self
                .readings
                .iter()
                .any(|other| are_almost_the_same(&other.letters(), &best.letters()));
        let needed = if is_confirmed {
            CONFIRMED_CONFIDENCE
        } else if self.readings.len() == 1 && is_among_others {
            UNCHECKED_CONFIDENCE
        } else {
            DISPUTED_CONFIDENCE
        };
        if confidence < needed {
            return None;
        }
        agreeing(best)
            .max_by(|first, second| {
                first
                    .accents()
                    .cmp(&second.accents())
                    .then(first.confidence().total_cmp(&second.confidence()))
            })
            .cloned()
            .map(|mut reading| {
                if let Some(spaced) = agreeing(best)
                    .filter(|other| {
                        let as_spaced = agreeing(best)
                            .filter(|one| one.words.len() >= other.words.len())
                            .count();
                        other.has_spaces_of(NARROWEST_SPACE_PERCENT)
                            && other.confidence() + MOST_DOUBT_ABOUT_SPACES >= reading.confidence()
                            && (as_spaced * 2 >= agreeing(best).count()
                                || other.has_spaces_of(CLEAR_SPACE_PERCENT))
                    })
                    .max_by_key(|other| other.words.len())
                {
                    reading.space_like(spaced);
                }
                for word in &mut reading.words {
                    word.confidence = word.confidence.max(confidence);
                    word.is_confirmed = is_almost_confirmed;
                }
                Belief {
                    area: reading.area(),
                    support: support(best),
                    reading,
                }
            })
    }
}

impl FoundLine {
    fn area(&self) -> Area {
        Area::around(
            self.spots
                .iter()
                .flat_map(Spot::words)
                .map(|word| &word.area)
                .chain(&self.suspected),
        )
        .unwrap_or_default()
    }

    fn is_beside(&self, other: &Self) -> bool {
        let (first, second) = (self.area(), other.area());
        let height = first.height().max(second.height());
        let gap = first.left.max(second.left) - first.right.min(second.right);
        are_on_the_same_line(&first, &second)
            && first.height().min(second.height()) * 100 >= height * SAME_HEIGHT_PERCENT
            && (0..=height * WIDEST_SPACE_PERCENT / 100).contains(&gap)
    }

    fn best_look(&self) -> (usize, Vec<Area>) {
        let best: Vec<&Reading> = self
            .spots
            .iter()
            .filter_map(|spot| {
                spot.readings
                    .iter()
                    .max_by(|first, second| first.weight().total_cmp(&second.weight()))
            })
            .collect();
        let clearest = best
            .iter()
            .max_by(|first, second| first.weight().total_cmp(&second.weight()));
        let look = clearest.map_or(0, |clearest| {
            let is_as_clear_without_repair = self
                .spots
                .iter()
                .flat_map(|spot| &spot.readings)
                .filter(|reading| reading.look == UNTOUCHED_LOOK)
                .any(|reading| reading.weight() >= clearest.weight() * AS_CLEAR);
            if is_as_clear_without_repair {
                UNTOUCHED_LOOK
            } else {
                clearest.look
            }
        });
        let words = best.iter().map(|reading| reading.area());
        (look, words.chain(self.suspected.iter().copied()).collect())
    }

    fn insert(&mut self, spot: Spot) {
        let left = spot.area().left;
        let position = self
            .spots
            .iter()
            .position(|known| known.area().left > left)
            .unwrap_or(self.spots.len());
        self.spots.insert(position, spot);
    }
}

impl FoundText {
    pub fn add(&mut self, lines: &[ReadLine], lowest_confidence: f32) {
        let look = self.looks;
        self.looks += 1;
        for line in lines {
            let words: Vec<Word> = line
                .words
                .iter()
                .filter(|word| word.confidence >= lowest_confidence && word.letters() > 0)
                .cloned()
                .collect();
            self.place(look, words);
        }
    }

    pub fn lines_to_check(&self) -> Vec<LineToCheck> {
        let areas: Vec<Area> = self.lines.iter().map(FoundLine::area).collect();
        self.lines
            .iter()
            .zip(&areas)
            .map(|(line, area)| {
                let beside = || {
                    areas
                        .iter()
                        .filter(|other| are_on_the_same_line(other, area))
                };
                let (look, words) = line.best_look();
                LineToCheck {
                    look,
                    words,
                    free_from: beside()
                        .map(|other| other.right)
                        .filter(|right| *right <= area.left)
                        .max(),
                    free_to: beside()
                        .map(|other| other.left)
                        .filter(|left| *left >= area.right)
                        .min(),
                }
            })
            .collect()
    }

    pub fn check(&mut self, line: usize, words: Vec<Word>) {
        let look = self.looks;
        let Some(line) = self.lines.get_mut(line) else {
            return;
        };
        line.was_checked = true;
        for word in words {
            let seen = Spot::read_by(look, word);
            let (same, others): (Vec<Spot>, Vec<Spot>) = std::mem::take(&mut line.spots)
                .into_iter()
                .partition(|spot| spot.is_at_the_place_of(&seen));
            line.spots = others;
            let mut spot = seen;
            for other in same {
                spot.join(other);
            }
            line.insert(spot);
        }
    }

    pub fn join_pieces_of_lines(&mut self) {
        let mut lines: Vec<FoundLine> = Vec::with_capacity(self.lines.len());
        for line in std::mem::take(&mut self.lines) {
            match lines.iter_mut().find(|known| known.is_beside(&line)) {
                Some(known) => {
                    for spot in line.spots {
                        known.insert(spot);
                    }
                    known.suspected.extend(line.suspected);
                }
                None => lines.push(line),
            }
        }
        self.lines = lines;
    }

    pub fn has_many_words(&self) -> bool {
        self.lines
            .iter()
            .map(|line| line.spots.len())
            .sum::<usize>()
            >= MANY_WORDS
    }

    pub fn suspect(&mut self, letters: Vec<Area>) {
        let row = FoundLine {
            suspected: letters,
            ..FoundLine::default()
        };
        let area = row.area();
        let is_known = self.lines.iter().any(|line| {
            let shared = line.area().shared_with(&area);
            shared.width() > 0 && shared.height() * 2 > area.height().min(line.area().height())
        });
        if !is_known {
            let position = self.position_for(&area);
            self.lines.insert(position, row);
        }
    }

    pub fn forget_unlikely_lines(&mut self) {
        self.lines.retain(|line| {
            line.spots
                .iter()
                .flat_map(Spot::words)
                .any(Word::looks_real)
        });
    }

    fn place(&mut self, look: usize, words: Vec<Word>) {
        let mut home = None;
        let mut unplaced = Vec::new();
        for word in words {
            let mut seen = Spot::read_by(look, word);
            let mut at = None;
            for (index, line) in self.lines.iter_mut().enumerate() {
                while let Some(position) = line.spots.iter().position(|spot| {
                    spot.readings.iter().any(|reading| reading.look != look)
                        && spot.is_at_the_place_of(&seen)
                }) {
                    let mut known = line.spots.remove(position);
                    known.join(seen);
                    seen = known;
                    at = at.or(Some(index));
                }
            }
            match at {
                Some(index) => {
                    self.lines[index].insert(seen);
                    home = home.or(at);
                }
                None => unplaced.push(seen),
            }
        }
        self.settle(home, unplaced);
        self.lines.retain(|line| !line.spots.is_empty());
    }

    fn settle(&mut self, home: Option<usize>, unplaced: Vec<Spot>) {
        let mut apart = FoundLine::default();
        for spot in unplaced {
            match home {
                Some(index) if are_on_the_same_line(&self.lines[index].area(), &spot.area()) => {
                    self.lines[index].insert(spot);
                }
                _ => apart.spots.push(spot),
            }
        }
        if !apart.spots.is_empty() {
            let position = if self.looks == 1 {
                self.lines.len()
            } else {
                self.position_for(&apart.area())
            };
            self.lines.insert(position, apart);
        }
    }

    fn position_for(&self, area: &Area) -> usize {
        let middle = area.top.midpoint(area.bottom);
        let above = self.lines.iter().rposition(|line| {
            let known = line.area();
            known.bottom <= middle && known.shared_with(area).width() > 0
        });
        let below = self.lines.iter().position(|line| {
            let known = line.area();
            known.top >= middle && known.shared_with(area).width() > 0
        });
        above
            .map(|index| index + 1)
            .or(below)
            .unwrap_or(self.lines.len())
    }

    fn believed(&self) -> Vec<Vec<Word>> {
        let lines: Vec<Vec<Belief>> = self
            .lines
            .iter()
            .map(|line| {
                let is_among_others =
                    !line.was_checked || line.spots.iter().any(Spot::is_confirmed);
                line.spots
                    .iter()
                    .filter_map(|spot| spot.believed(is_among_others))
                    .collect()
            })
            .collect();
        let all: Vec<&Belief> = lines.iter().flatten().collect();
        lines
            .iter()
            .map(|line| {
                line.iter()
                    .filter(|belief| {
                        let mut is_later = false;
                        !all.iter().any(|other| {
                            is_later |= std::ptr::eq(*other, *belief);
                            belief.is_covered_by(other, is_later)
                        })
                    })
                    .flat_map(|belief| belief.reading.words.clone())
                    .collect()
            })
            .collect()
    }

    pub fn into_trusted_text(self, own_part: Option<&Area>) -> String {
        let mut lines = without_echoes(self.believed());
        lines.retain(|line| line.iter().any(Word::looks_real));
        if !have_enough_words(&lines) {
            lines.retain(|line| line.iter().any(is_certain_alone));
        }
        if let Some(own_part) = own_part {
            for line in &mut lines {
                line.retain(|word| word.area.is_centered_in(own_part));
            }
            lines.retain(|line| !line.is_empty());
        }
        column_by_column(lines)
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

fn without_echoes(mut lines: Vec<Vec<Word>>) -> Vec<Vec<Word>> {
    let mut kept: Vec<(Area, String)> = Vec::new();
    for line in &mut lines {
        line.retain(|word| {
            let letters = letters_of(&word.text);
            let is_an_echo = kept.iter().any(|(area, known)| {
                let shared = area.shared_with(&word.area);
                let smallest = area.surface().min(word.area.surface());
                shared.width() > 0
                    && shared.height() > 0
                    && shared.surface() * 100 >= smallest * ECHO_PERCENT
                    && *known == letters
            });
            if !is_an_echo {
                kept.push((word.area, letters));
            }
            !is_an_echo
        });
    }
    lines
}

fn have_enough_words(lines: &[Vec<Word>]) -> bool {
    let words = || lines.iter().flatten().filter(|word| word.is_long_enough());
    let different: HashSet<String> = words().map(|word| letters_of(&word.text)).collect();
    different.len() >= WORDS_THAT_CONFIRM_EACH_OTHER && words().any(|word| !word.is_short())
}

fn is_certain_alone(word: &Word) -> bool {
    let needed = match (word.is_short(), word.is_confirmed) {
        (true, true) => LONE_CONFIRMED_SHORT_WORD_CONFIDENCE,
        (true, false) => LONE_SHORT_WORD_CONFIDENCE,
        (false, true) => LONE_CONFIRMED_WORD_CONFIDENCE,
        (false, false) => LONE_WORD_CONFIDENCE,
    };
    word.looks_real() && word.confidence >= needed
}

#[cfg(test)]
mod tests {
    use super::FoundText;
    use crate::ocr_words::{Area, ReadLine, Word};

    type Seen<'a> = (i64, &'a str, f32);

    fn word(top: i64, (left, text, confidence): Seen) -> Word {
        let width = i64::try_from(text.chars().count()).unwrap_or_default() * 10;
        Word {
            text: text.to_owned(),
            confidence,
            area: Area {
                left,
                top,
                right: left + width,
                bottom: top + 20,
            },
            is_confirmed: false,
        }
    }

    fn line(top: i64, words: &[Seen]) -> ReadLine {
        ReadLine {
            page: 1,
            words: words.iter().map(|seen| word(top, *seen)).collect(),
        }
    }

    fn text_of(looks: &[Vec<ReadLine>]) -> String {
        let mut text = FoundText::default();
        for look in looks {
            text.add(look, 45.0);
        }
        text.into_trusted_text(None)
    }

    #[test]
    fn doubtful_words_are_left_out_line_by_line() {
        let look = vec![
            line(
                0,
                &[(0, "Sortie", 96.0), (80, "xq", 50.0), (120, "de", 72.0)],
            ),
            line(40, &[(0, "secours", 91.0)]),
            line(80, &[(0, "bruit", 60.0)]),
            line(120, &[(0, "imm\u{e9}diat", 75.0)]),
        ];

        assert_eq!(text_of(&[look]), "Sortie de\nsecours\nimm\u{e9}diat");
    }

    #[test]
    fn the_same_place_read_twice_gives_one_word() {
        let first = vec![line(0, &[(10, "LECTRICITE", 88.0)])];
        let second = vec![line(1, &[(0, "\u{c9}LECTRICIT\u{c9}", 95.0)])];

        assert_eq!(text_of(&[first, second]), "\u{c9}LECTRICIT\u{c9}");
    }

    #[test]
    fn two_readings_cut_short_do_not_win_against_a_whole_one() {
        let cut = |confidence| vec![line(0, &[(10, "LECTRICIT\u{c9}", confidence)])];
        let whole = vec![line(0, &[(0, "\u{c9}LECTRICIT\u{c9}", 95.0)])];
        let doubtful = vec![line(0, &[(0, "\u{c9}LECTRICIT\u{c9}", 60.0)])];

        assert_eq!(
            text_of(&[cut(89.0), cut(91.0), whole]),
            "\u{c9}LECTRICIT\u{c9}"
        );
        assert_eq!(
            text_of(&[cut(89.0), cut(91.0), doubtful]),
            "LECTRICIT\u{c9}"
        );
    }

    #[test]
    fn a_line_is_checked_on_the_untouched_page_when_it_is_as_clear() {
        let look_of = |untouched, repaired| {
            let mut text = FoundText::default();
            text.add(&[line(0, &[(0, "maison", untouched)])], 45.0);
            text.add(&[line(0, &[(0, "maison", repaired)])], 45.0);
            text.lines_to_check()[0].look
        };

        assert_eq!(look_of(90.0, 93.0), 0);
        assert_eq!(look_of(60.0, 93.0), 1);
    }

    #[test]
    fn a_word_hidden_in_a_longer_reading_is_not_repeated() {
        let mut taller = line(0, &[(0, "ENTERTAINMENT.", 74.0), (142, "ALL", 97.0)]);
        for seen in &mut taller.words {
            seen.area.bottom += 30;
        }
        let mut text = FoundText::default();
        text.add(&[taller], 45.0);
        text.check(
            0,
            vec![
                word(0, (0, "ENTERTAINMENT.", 96.0)),
                word(0, (128, "ALL", 97.0)),
                word(0, (170, "RIGHTS", 96.0)),
            ],
        );

        assert_eq!(text.into_trusted_text(None), "ENTERTAINMENT. ALL RIGHTS");
    }

    #[test]
    fn a_word_shown_at_two_places_is_given_twice() {
        let look = || {
            vec![
                line(0, &[(0, "Promo", 95.0)]),
                line(40, &[(0, "maison", 95.0)]),
                line(80, &[(0, "Promo", 95.0)]),
                line(120, &[(0, "jardin", 95.0)]),
            ]
        };

        assert_eq!(text_of(&[look(), look()]), "Promo\nmaison\nPromo\njardin");
    }

    #[test]
    fn accents_win_when_the_letters_are_the_same() {
        let without = vec![line(0, &[(0, "ECOLE", 97.0)])];
        let with = vec![line(0, &[(0, "\u{c9}COLE", 91.0)])];

        assert_eq!(text_of(&[without, with]), "\u{c9}COLE");
    }

    #[test]
    fn words_glued_by_one_look_are_spaced_by_the_other() {
        let glued = vec![line(
            0,
            &[(0, "GAR\u{c7}ONDE", 92.0), (100, "caf\u{e9}", 95.0)],
        )];
        let spaced = vec![line(
            0,
            &[
                (0, "GARCON", 85.0),
                (66, "DE", 84.0),
                (100, "caf\u{e9}", 95.0),
            ],
        )];

        assert_eq!(text_of(&[glued, spaced]), "GAR\u{c7}ON DE caf\u{e9}");
    }

    #[test]
    fn what_only_the_second_look_sees_goes_to_its_place() {
        let first = vec![
            line(0, &[(0, "premier", 95.0)]),
            line(80, &[(0, "dernier", 95.0)]),
        ];
        let second = vec![line(40, &[(0, "milieu", 95.0)])];

        assert_eq!(text_of(&[first, second]), "premier\nmilieu\ndernier");
    }

    #[test]
    fn letters_scattered_in_a_photo_are_not_text() {
        let look = vec![
            line(0, &[(0, "\u{c0}", 97.0)]),
            line(40, &[(0, "4", 95.0)]),
            line(80, &[(0, "we", 96.0)]),
            line(120, &[(0, "0000", 96.0)]),
        ];

        assert_eq!(text_of(&[look]), "");
    }

    #[test]
    fn a_lone_word_needs_more_certainty_unless_two_looks_agree() {
        let once = |text, confidence| vec![line(0, &[(0, text, confidence)])];

        assert_eq!(text_of(&[once("Musee", 89.0)]), "");
        assert_eq!(text_of(&[once("Musee", 91.0)]), "Musee");
        assert_eq!(
            text_of(&[once("Musee", 80.0), once("Musee", 78.0)]),
            "Musee"
        );
        assert_eq!(text_of(&[once("Bar", 94.0)]), "");
        assert_eq!(text_of(&[once("Bar", 96.0)]), "Bar");
    }

    #[test]
    fn a_checked_line_keeps_only_what_the_check_confirms() {
        let mut text = FoundText::default();
        text.add(
            &[
                line(0, &[(0, "Grande", 90.0), (80, "F\u{ea}te", 90.0)]),
                line(40, &[(0, "wsxqz", 72.0)]),
            ],
            45.0,
        );
        text.check(
            0,
            vec![
                word(0, (0, "Grande", 96.0)),
                word(0, (80, "F\u{ea}te", 96.0)),
                word(0, (140, "ici", 92.0)),
            ],
        );
        text.check(1, vec![word(40, (0, "vvxqa", 60.0))]);

        assert_eq!(text.into_trusted_text(None), "Grande F\u{ea}te ici");
    }

    #[test]
    fn a_line_to_check_stops_at_its_neighbors() {
        let mut text = FoundText::default();
        text.add(
            &[
                line(0, &[(0, "gauche", 95.0)]),
                line(2, &[(200, "milieu", 95.0)]),
                line(0, &[(400, "droite", 95.0)]),
            ],
            45.0,
        );

        let lines = text.lines_to_check();

        assert_eq!((lines[0].free_from, lines[0].free_to), (None, Some(200)));
        assert_eq!(
            (lines[1].free_from, lines[1].free_to),
            (Some(60), Some(400))
        );
    }

    #[test]
    fn one_look_that_splits_a_word_does_not_win_over_two_that_keep_it_whole() {
        let whole = [line(0, &[(0, "english", 96.0), (140, "rester", 97.0)])];
        let split = [line(
            0,
            &[(0, "english", 96.0), (140, "re", 92.0), (164, "ster", 92.0)],
        )];

        assert_eq!(
            text_of(&[whole.to_vec(), split.to_vec(), whole.to_vec()]),
            "english rester"
        );
        assert_eq!(
            text_of(&[whole.to_vec(), split.to_vec()]),
            "english re ster"
        );
        let clear = [line(
            0,
            &[(0, "english", 96.0), (140, "re", 92.0), (170, "ster", 92.0)],
        )];
        assert_eq!(
            text_of(&[whole.to_vec(), clear.to_vec(), whole.to_vec()]),
            "english re ster"
        );
    }
}
