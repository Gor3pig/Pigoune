use crate::ocr_words::{Area, Word, middle};

const FEWEST_ROWS: usize = 3;
const FEWEST_WORDS_PER_ROW: usize = 2;
const NARROWEST_GUTTER_PERCENT: i64 = 170;

type Line = Vec<Word>;

#[derive(Clone, Copy)]
struct Gutter {
    left: i64,
    right: i64,
}

struct Columns {
    gutter: Gutter,
    rows: usize,
}

impl Gutter {
    fn shared_with(self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left),
            right: self.right.min(other.right),
        }
    }

    fn is_wide_for(self, line: &Line) -> bool {
        let height = middle(line.iter().map(|word| word.area.height()).collect());
        (self.right - self.left) * 100 >= height.unwrap_or_default() * NARROWEST_GUTTER_PERCENT
    }

    fn within(self, line: &Line) -> Option<Self> {
        let area = area_of(line);
        if area.right <= self.left || area.left >= self.right {
            return Some(self);
        }
        gutters_of(line)
            .map(|gutter| self.shared_with(gutter))
            .find(|gutter| gutter.is_wide_for(line))
    }

    fn halves(self, line: Line) -> (Line, Line) {
        line.into_iter()
            .partition(|word| word.area.right <= self.left)
    }
}

fn area_of(line: &Line) -> Area {
    Area::around(line.iter().map(|word| &word.area)).unwrap_or_default()
}

fn gutters_of(line: &Line) -> impl Iterator<Item = Gutter> {
    line.windows(2)
        .map(|pair| Gutter {
            left: pair[0].area.right,
            right: pair[1].area.left,
        })
        .filter(|gutter| gutter.is_wide_for(line))
}

fn columns_from(lines: &[Line]) -> Option<Columns> {
    let mut gutter = gutters_of(lines.first()?).next()?;
    let mut rows = 1;
    for line in &lines[1..] {
        let Some(narrower) = gutter.within(line) else {
            break;
        };
        gutter = narrower;
        rows += 1;
    }
    Some(Columns { gutter, rows }).filter(|columns| columns.are_paragraphs(lines))
}

impl Columns {
    fn are_paragraphs(&self, lines: &[Line]) -> bool {
        let halves = || {
            lines[..self.rows]
                .iter()
                .map(|line| self.gutter.halves(line.clone()))
                .filter(|(left, right)| !left.is_empty() && !right.is_empty())
        };
        let shared = halves().count();
        let left: usize = halves().map(|(left, _)| left.len()).sum();
        let right: usize = halves().map(|(_, right)| right.len()).sum();
        shared >= FEWEST_ROWS && left.min(right) >= shared * FEWEST_WORDS_PER_ROW
    }
}

pub fn column_by_column(mut lines: Vec<Line>) -> Vec<Line> {
    let mut ordered = Vec::with_capacity(lines.len());
    while !lines.is_empty() {
        match columns_from(&lines) {
            Some(columns) => {
                let after = lines.split_off(columns.rows);
                let (left, right): (Vec<Line>, Vec<Line>) = lines
                    .into_iter()
                    .map(|line| columns.gutter.halves(line))
                    .unzip();
                for column in [left, right] {
                    let column = column.into_iter().filter(|line| !line.is_empty()).collect();
                    ordered.extend(column_by_column(column));
                }
                lines = after;
            }
            None => ordered.push(lines.remove(0)),
        }
    }
    ordered
}

#[cfg(test)]
mod tests {
    use super::{Line, column_by_column};
    use crate::ocr_words::{Area, Word};

    fn line(top: i64, words: &[(i64, &str)]) -> Line {
        words
            .iter()
            .map(|(left, text)| Word {
                text: (*text).to_owned(),
                confidence: 95.0,
                area: Area {
                    left: *left,
                    top,
                    right: left + 50,
                    bottom: top + 20,
                },
                is_confirmed: true,
            })
            .collect()
    }

    fn texts(lines: Vec<Line>) -> Vec<String> {
        column_by_column(lines)
            .iter()
            .map(|line| {
                let words: Vec<&str> = line.iter().map(|word| word.text.as_str()).collect();
                words.join(" ")
            })
            .collect()
    }

    #[test]
    fn two_paragraphs_side_by_side_are_given_one_after_the_other() {
        let lines = vec![
            line(0, &[(100, "TITRE")]),
            line(40, &[(0, "un"), (60, "deux"), (300, "sept"), (360, "huit")]),
            line(
                80,
                &[(0, "trois"), (60, "quatre"), (300, "neuf"), (360, "dix")],
            ),
            line(
                120,
                &[(0, "cinq"), (60, "six"), (300, "onze"), (360, "douze")],
            ),
        ];

        assert_eq!(
            texts(lines),
            vec![
                "TITRE",
                "un deux",
                "trois quatre",
                "cinq six",
                "sept huit",
                "neuf dix",
                "onze douze"
            ]
        );
    }

    #[test]
    fn a_table_is_still_read_row_by_row() {
        let lines = vec![
            line(0, &[(0, "Pain"), (300, "2")]),
            line(40, &[(0, "Lait"), (300, "3")]),
            line(80, &[(0, "Miel"), (300, "9")]),
        ];

        assert_eq!(texts(lines), vec!["Pain 2", "Lait 3", "Miel 9"]);
    }

    #[test]
    fn nothing_gives_nothing() {
        assert!(texts(Vec::new()).is_empty());
    }
}
