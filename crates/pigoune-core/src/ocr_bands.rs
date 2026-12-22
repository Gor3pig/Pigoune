use crate::ocr_page::Page;
use crate::ocr_words::{Area, middle};

const DARK_INK: u8 = 100;
const LIGHT_INK: u8 = 215;
const SMALLEST_LETTER: i64 = 10;
const TALLEST_LETTER_PERCENT: i64 = 60;
const WIDEST_LETTER_PERCENT: i64 = 300;
const THINNEST_INK_PERCENT: i64 = 8;
const MOST_SHAPES: usize = 6000;
const FEWEST_LETTERS: usize = 4;
const WIDEST_GAP_PERCENT: i64 = 110;
const SAME_ROW_PERCENT: i64 = 50;
const SMALLEST_NEIGHBOR_PERCENT: i64 = 40;
const REGULAR_HEIGHT_PERCENT: std::ops::RangeInclusive<i64> = 60..=150;
const SAME_FOOT_PERCENT: i64 = 18;
const REGULAR_LETTERS_PERCENT: usize = 65;
const MOST_BANDS: usize = 12;

struct Band {
    letters: Vec<Area>,
}

pub fn rows_of_letters(page: &Page) -> Vec<Vec<Area>> {
    let even = page.evenly_lit();
    let mut bands: Vec<Band> = [
        even.shapes(|shade| shade < DARK_INK),
        even.shapes(|shade| shade > LIGHT_INK),
    ]
    .into_iter()
    .filter(|shapes| shapes.len() <= MOST_SHAPES)
    .flat_map(chained)
    .filter(Band::is_regular)
    .collect();
    bands.sort_by_key(|band| std::cmp::Reverse(band.letters.len()));
    bands.truncate(MOST_BANDS);
    bands.into_iter().map(|band| band.letters).collect()
}

fn chained(mut shapes: Vec<Area>) -> Vec<Band> {
    shapes.sort_by_key(|shape| shape.left);
    let mut bands: Vec<Band> = Vec::new();
    for shape in shapes {
        let nearest = bands
            .iter_mut()
            .rev()
            .filter(|band| band.continues_with(&shape))
            .max_by_key(|band| band.letters.last().map(|last| last.right));
        match nearest {
            Some(band) => band.letters.push(shape),
            None => bands.push(Band {
                letters: vec![shape],
            }),
        }
    }
    bands
}

impl Band {
    fn continues_with(&self, shape: &Area) -> bool {
        self.letters.last().is_some_and(|last| {
            let (low, high) = (
                last.height().min(shape.height()),
                last.height().max(shape.height()),
            );
            let gap = shape.left - last.right;
            gap * 100 <= high * WIDEST_GAP_PERCENT
                && low * 100 >= high * SMALLEST_NEIGHBOR_PERCENT
                && last.shared_with(shape).height() * 100 >= low * SAME_ROW_PERCENT
        })
    }

    fn is_regular(&self) -> bool {
        let (Some(height), Some(foot)) = (
            middle(self.letters.iter().map(Area::height).collect()),
            middle(self.letters.iter().map(|letter| letter.bottom).collect()),
        ) else {
            return false;
        };
        let regular = self
            .letters
            .iter()
            .filter(|letter| {
                REGULAR_HEIGHT_PERCENT.contains(&(letter.height() * 100 / height.max(1)))
                    && (letter.bottom - foot).abs() * 100 <= height * SAME_FOOT_PERCENT
            })
            .count();
        self.letters.len() >= FEWEST_LETTERS
            && regular * 100 >= self.letters.len() * REGULAR_LETTERS_PERCENT
    }
}

impl Page {
    fn shapes(&self, is_ink: impl Fn(u8) -> bool) -> Vec<Area> {
        let mut seen: Vec<bool> = self.pixels.iter().map(|shade| !is_ink(*shade)).collect();
        let mut shapes = Vec::new();
        for start in 0..seen.len() {
            if seen[start] {
                continue;
            }
            let shape = self.shape_from(start, &mut seen);
            let area = self.area_of_shape(&shape);
            if self.could_be_a_letter(&area, shape.len()) {
                shapes.push(area);
            }
        }
        shapes
    }

    pub fn area_of_shape(&self, shape: &[usize]) -> Area {
        let mut area = Area {
            left: i64::MAX,
            top: i64::MAX,
            right: 0,
            bottom: 0,
        };
        for position in shape {
            let x = i64::try_from(position % self.width).unwrap_or(i64::MAX);
            let y = i64::try_from(position / self.width).unwrap_or(i64::MAX);
            area.left = area.left.min(x);
            area.top = area.top.min(y);
            area.right = area.right.max(x + 1);
            area.bottom = area.bottom.max(y + 1);
        }
        area
    }

    fn could_be_a_letter(&self, area: &Area, ink: usize) -> bool {
        let height = area.height();
        height >= SMALLEST_LETTER
            && height * 100 <= self.area().height() * TALLEST_LETTER_PERCENT
            && area.width() * 100 <= height * WIDEST_LETTER_PERCENT
            && i64::try_from(ink).unwrap_or(i64::MAX) * 100 >= area.surface() * THINNEST_INK_PERCENT
    }
}

#[cfg(test)]
mod tests {
    use super::rows_of_letters;
    use crate::ocr_page::Page;

    fn page_with(shapes: &[(usize, usize, usize, usize)]) -> Page {
        let mut page = Page::blank(600, 300);
        for (left, top, width, height) in shapes {
            for y in *top..top + height {
                page.pixels[y * 600 + left..y * 600 + left + width].fill(10);
            }
        }
        page
    }

    #[test]
    fn letters_side_by_side_make_a_row() {
        let letters: Vec<_> = (0..6)
            .map(|index| (100 + index * 30, 100, 18, 40))
            .collect();

        let rows = rows_of_letters(&page_with(&letters));

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].len(), 6);
    }

    #[test]
    fn a_few_or_scattered_shapes_make_no_row() {
        let few = [(100, 100, 18, 40), (130, 100, 18, 40)];
        let scattered: Vec<_> = (0..6)
            .map(|index| (40 + index * 90, 20 + index * 40, 18, 40))
            .collect();

        assert!(rows_of_letters(&page_with(&few)).is_empty());
        assert!(rows_of_letters(&page_with(&scattered)).is_empty());
        assert!(rows_of_letters(&page_with(&[])).is_empty());
    }
}
