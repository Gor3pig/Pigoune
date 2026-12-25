use crate::ocr_page::Page;
use crate::ocr_spots::LineToCheck;
use crate::ocr_words::{Area, middle};

const SIDE_MARGIN_PERCENT: i64 = 60;
const TOP_MARGIN_PERCENT: i64 = 35;
const BOTTOM_MARGIN_PERCENT: i64 = 25;
const WIDEST_SPACE_PERCENT: i64 = 130;
const TEXT_HEIGHT: usize = 44;
const LARGEST_ENLARGEMENT: usize = 6;
const WIDEST_PICTURE: usize = 12_000;
const TALLEST_PICTURE: usize = 400;
const BORDER: usize = 12;
const INK_CONTRAST: u8 = 70;
const INK_AMONG_LETTERS_PERCENT: usize = 90;
const SPECKS_IN_A_SQUARE: i64 = 160;
const THICKEST_STROKE_PERCENT: usize = 30;
const WIDEST_LETTER_PERCENT: i64 = 150;
const FIELD_LONG: u16 = 4;
const FIELD_SHORT: u16 = 3;
const FIELD_BYTES: usize = 12;

#[derive(Debug)]
pub struct LinePicture {
    pub page: Page,
    frame: Area,
    own_width: usize,
    whole_width: usize,
}

fn to_signed(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn to_size(value: i64) -> usize {
    usize::try_from(value).unwrap_or_default()
}

impl LinePicture {
    pub fn of(page: &Page, whole_width: usize, line: &LineToCheck) -> Option<Self> {
        let words: Vec<Area> = line
            .words
            .iter()
            .map(|word| word.resized(whole_width, page.width))
            .collect();
        let text = Area::around(words.iter())?.shared_with(&page.area());
        let height = middle(words.iter().map(Area::height).collect())?.max(1);
        if text.surface() == 0 {
            return None;
        }
        let page_area = page.area();
        let band = Area {
            left: 0,
            top: text.top - height * TOP_MARGIN_PERCENT / 100,
            right: page_area.right,
            bottom: text.bottom + height * BOTTOM_MARGIN_PERCENT / 100,
        }
        .shared_with(&page_area);
        let strip = page.cut(&band);
        let background = strip.background_of_the_edge();
        let strip = strip.without_intruders(&text.moved(0, -band.top), background);
        let own = |position: i64| position * to_signed(page.width) / to_signed(whole_width);
        let free = Area {
            left: line.free_from.map_or(0, own),
            right: line.free_to.map_or(page_area.right, own),
            ..band
        };
        let widest_space = height * WIDEST_SPACE_PERCENT / 100;
        let (left, right) = strip.ends_of_the_line(&text, widest_space, background);
        let frame = Area {
            left: left - height * SIDE_MARGIN_PERCENT / 100,
            right: right + height * SIDE_MARGIN_PERCENT / 100,
            ..band
        }
        .shared_with(&free)
        .shared_with(&page_area);
        if frame.surface() == 0 {
            return None;
        }
        Some(Self {
            page: strip
                .cut(&frame.moved(0, -band.top))
                .with_text_height(to_size(height))
                .with_border(background),
            frame,
            own_width: page.width,
            whole_width,
        })
    }

    pub fn place_on_the_page(&self, area: &Area) -> Area {
        area.moved(-to_signed(BORDER), -to_signed(BORDER))
            .resized(self.page.width - 2 * BORDER, to_size(self.frame.width()))
            .moved(self.frame.left, self.frame.top)
            .resized(self.own_width, self.whole_width)
    }
}

impl Page {
    pub fn area(&self) -> Area {
        Area {
            left: 0,
            top: 0,
            right: to_signed(self.width),
            bottom: to_signed(self.height),
        }
    }

    fn ends_of_the_line(&self, text: &Area, widest_space: i64, background: u8) -> (i64, i64) {
        let mut has_ink = vec![false; self.width];
        for row in self.pixels.chunks(self.width) {
            for (ink, pixel) in has_ink.iter_mut().zip(row) {
                *ink |= pixel.abs_diff(background) >= INK_CONTRAST;
            }
        }
        let end_from = |start: i64, columns: &mut dyn Iterator<Item = usize>| {
            let mut end = start;
            for column in columns {
                if has_ink[column] {
                    end = to_signed(column);
                } else if (to_signed(column) - end).abs() > widest_space {
                    break;
                }
            }
            end
        };
        (
            end_from(text.left, &mut (0..to_size(text.left)).rev()),
            end_from(text.right, &mut (to_size(text.right)..self.width)),
        )
    }

    fn cut(&self, frame: &Area) -> Self {
        let pixels = self
            .pixels
            .chunks(self.width)
            .skip(to_size(frame.top))
            .take(to_size(frame.height()))
            .flat_map(|row| &row[to_size(frame.left)..to_size(frame.right)])
            .copied()
            .collect();
        Self {
            width: to_size(frame.width()),
            height: to_size(frame.height()),
            pixels,
        }
    }

    fn with_text_height(self, height: usize) -> Self {
        let height = height
            .max(TEXT_HEIGHT / LARGEST_ENLARGEMENT)
            .max((self.width * TEXT_HEIGHT).div_ceil(WIDEST_PICTURE))
            .max((self.height * TEXT_HEIGHT).div_ceil(TALLEST_PICTURE));
        let sharp = self.reduced((height / TEXT_HEIGHT).max(1));
        sharp.scaled_to(
            (self.width * TEXT_HEIGHT / height).max(1),
            (self.height * TEXT_HEIGHT / height).max(1),
        )
    }

    fn background_of_the_edge(&self) -> u8 {
        let mut edge: Vec<u8> = self
            .upper_and_lower_edges()
            .map(|position| self.pixels[position])
            .collect();
        edge.sort_unstable();
        edge[edge.len() / 2]
    }

    fn contrast_of_the_letters(&self, text: &Area, background: u8) -> u8 {
        let mut contrasts: Vec<u8> = self
            .cut(text)
            .pixels
            .iter()
            .map(|pixel| pixel.abs_diff(background))
            .collect();
        contrasts.sort_unstable();
        contrasts
            .get(contrasts.len() * INK_AMONG_LETTERS_PERCENT / 100)
            .copied()
            .unwrap_or_default()
    }

    fn without_intruders(mut self, text: &Area, background: u8) -> Self {
        let text = text.shared_with(&self.area());
        let ink = (self.contrast_of_the_letters(&text, background) / 2).max(INK_CONTRAST);
        let mut seen: Vec<bool> = self
            .pixels
            .iter()
            .map(|pixel| pixel.abs_diff(background) < ink)
            .collect();
        for start in self.upper_and_lower_edges() {
            if seen[start] {
                continue;
            }
            let shape = self.shape_from(start, &mut seen);
            if shape
                .iter()
                .filter(|spot| self.is_in(**spot, &text))
                .count()
                * 2
                <= shape.len()
            {
                self.erase_intruder(&shape, &text, background);
            }
        }
        self
    }

    fn erase_intruder(&mut self, shape: &[usize], text: &Area, background: u8) {
        let mut is_known = vec![true; self.pixels.len()];
        for position in self.thin_parts(shape, to_size(text.height())) {
            is_known[position] = false;
        }
        for position in shape.iter().copied() {
            if is_known[position] {
                self.erase_around(position, background);
            }
        }
        for start in shape.iter().copied() {
            if !is_known[start] {
                let piece = self.shape_from(start, &mut is_known);
                self.erase_all_but_letters(piece, text, background);
            }
        }
    }

    fn erase_all_but_letters(&mut self, piece: Vec<usize>, text: &Area, background: u8) {
        let area = self.area_of_shape(&piece);
        let is_a_letter = area.top > 0
            && area.bottom < to_signed(self.height)
            && area.width() * 100 <= text.height() * WIDEST_LETTER_PERCENT;
        let (letter, rest): (Vec<usize>, Vec<usize>) = piece
            .into_iter()
            .partition(|position| is_a_letter || self.is_in(*position, text));
        let is_a_speck =
            to_signed(letter.len()) * SPECKS_IN_A_SQUARE < text.height() * text.height();
        let erased = if is_a_speck { letter } else { Vec::new() };
        for position in rest.into_iter().chain(erased) {
            self.erase_around(position, background);
        }
    }

    fn thin_parts(&self, shape: &[usize], text_height: usize) -> Vec<usize> {
        let side = (text_height * THICKEST_STROKE_PERCENT / 100).max(2);
        let area = self.area_of_shape(shape);
        let (left, top, width) = (to_size(area.left), to_size(area.top), to_size(area.width()));
        let place =
            |position: &usize| (position / self.width - top) * width + position % self.width - left;
        let mut inside = vec![false; width * to_size(area.height())];
        for position in shape {
            inside[place(position)] = true;
        }
        let thick = squares(
            &squares(&inside, width, side, side),
            width,
            side + side / 2,
            1,
        );
        shape
            .iter()
            .copied()
            .filter(|position| !thick[place(position)])
            .collect()
    }

    fn upper_and_lower_edges(&self) -> impl Iterator<Item = usize> + use<> {
        let last_row = self.pixels.len() - self.width;
        (0..self.width).chain(last_row..self.pixels.len())
    }

    pub fn shape_from(&self, start: usize, seen: &mut [bool]) -> Vec<usize> {
        seen[start] = true;
        let mut shape = vec![start];
        let mut next = 0;
        while let Some(position) = shape.get(next).copied() {
            next += 1;
            for neighbor in self.neighbors(position) {
                if !seen[neighbor] {
                    seen[neighbor] = true;
                    shape.push(neighbor);
                }
            }
        }
        shape
    }

    fn neighbors(&self, position: usize) -> impl Iterator<Item = usize> + use<> {
        let column = position % self.width;
        [
            (column > 0).then(|| position - 1),
            (column + 1 < self.width).then_some(position + 1),
            position.checked_sub(self.width),
            Some(position + self.width).filter(|below| *below < self.pixels.len()),
        ]
        .into_iter()
        .flatten()
    }

    fn is_in(&self, position: usize, area: &Area) -> bool {
        let x = to_signed(position % self.width);
        let y = to_signed(position / self.width);
        (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y)
    }

    fn erase_around(&mut self, position: usize, background: u8) {
        self.pixels[position] = background;
        let around: Vec<usize> = self.neighbors(position).collect();
        for neighbor in around {
            self.pixels[neighbor] = background;
        }
    }

    fn with_border(self, background: u8) -> Self {
        let mut framed = Self::blank(self.width + 2 * BORDER, self.height + 2 * BORDER);
        framed.pixels.fill(background);
        for (y, row) in self.pixels.chunks(self.width).enumerate() {
            let start = (y + BORDER) * framed.width + BORDER;
            framed.pixels[start..start + self.width].copy_from_slice(row);
        }
        framed
    }
}

fn squares(mask: &[bool], width: usize, side: usize, fewest: usize) -> Vec<bool> {
    let height = mask.len() / width;
    let mut across = vec![false; mask.len()];
    for row in 0..height {
        fill_along(mask, &mut across, side, fewest, |x| row * width + x, width);
    }
    let mut squares = vec![false; mask.len()];
    for column in 0..width {
        fill_along(
            &across,
            &mut squares,
            side,
            fewest,
            |y| y * width + column,
            height,
        );
    }
    squares
}

fn fill_along(
    mask: &[bool],
    result: &mut [bool],
    side: usize,
    fewest: usize,
    at: impl Fn(usize) -> usize,
    length: usize,
) {
    let before = side / 2;
    let after = side - before;
    let mut count = (0..after.min(length))
        .filter(|index| mask[at(*index)])
        .count();
    for index in 0..length {
        result[at(index)] = count >= fewest;
        if index + after < length {
            count += usize::from(mask[at(index + after)]);
        }
        if index >= before {
            count -= usize::from(mask[at(index - before)]);
        }
    }
}

pub fn to_tiff(pages: &[&Page]) -> Vec<u8> {
    let mut file = b"II*\0".to_vec();
    let mut starts = Vec::with_capacity(pages.len());
    let mut start = file.len() + 4;
    for page in pages {
        starts.push(start);
        start += page.pixels.len().next_multiple_of(2);
    }
    file.extend(to_field(start).to_le_bytes());
    for page in pages {
        file.extend_from_slice(&page.pixels);
        file.resize(file.len().next_multiple_of(2), 0);
    }
    for (index, (page, start)) in pages.iter().zip(starts).enumerate() {
        file.extend(description(
            page,
            start,
            file.len(),
            index + 1 == pages.len(),
        ));
    }
    file
}

fn description(page: &Page, pixels: usize, position: usize, is_last: bool) -> Vec<u8> {
    let fields = [
        (256_u16, FIELD_LONG, to_field(page.width)),
        (257, FIELD_LONG, to_field(page.height)),
        (258, FIELD_SHORT, 8),
        (259, FIELD_SHORT, 1),
        (262, FIELD_SHORT, 1),
        (273, FIELD_LONG, to_field(pixels)),
        (277, FIELD_SHORT, 1),
        (278, FIELD_LONG, to_field(page.height)),
        (279, FIELD_LONG, to_field(page.pixels.len())),
    ];
    let mut description = u16::try_from(fields.len())
        .unwrap_or_default()
        .to_le_bytes()
        .to_vec();
    for (tag, kind, value) in fields {
        description.extend(tag.to_le_bytes());
        description.extend(kind.to_le_bytes());
        description.extend(1_u32.to_le_bytes());
        description.extend(value.to_le_bytes());
    }
    let next = position + 2 + fields.len() * FIELD_BYTES + 4;
    description.extend(if is_last { 0 } else { to_field(next) }.to_le_bytes());
    description
}

fn to_field(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::{LinePicture, to_tiff};
    use crate::ocr_page::Page;
    use crate::ocr_spots::LineToCheck;
    use crate::ocr_words::Area;

    const INK: u8 = 20;

    fn area(left: i64, top: i64, right: i64, bottom: i64) -> Area {
        Area {
            left,
            top,
            right,
            bottom,
        }
    }

    fn page_with(shapes: &[Area]) -> Page {
        let mut page = Page::blank(400, 200);
        for (position, pixel) in page.pixels.iter_mut().enumerate() {
            let x = i64::try_from(position % 400).unwrap_or_default();
            let y = i64::try_from(position / 400).unwrap_or_default();
            if shapes.iter().any(|shape| {
                (shape.left..shape.right).contains(&x) && (shape.top..shape.bottom).contains(&y)
            }) {
                *pixel = INK;
            }
        }
        page
    }

    fn line_around(words: Vec<Area>) -> LineToCheck {
        LineToCheck {
            words,
            ..LineToCheck::default()
        }
    }

    fn ink_in(picture: &LinePicture) -> usize {
        let pixels = picture.page.pixels.iter();
        pixels.filter(|pixel| **pixel < 100).count()
    }

    #[test]
    fn a_tall_word_against_the_edge_still_has_a_picture() {
        let word = area(0, 0, 3, 200);
        let page = page_with(&[word]);

        let line = LineToCheck {
            free_to: Some(3),
            ..line_around(vec![word])
        };
        let picture = LinePicture::of(&page, 400, &line).expect("there is a line");

        assert!(ink_in(&picture) > 0);
    }

    #[test]
    fn a_letter_missed_at_the_start_of_the_line_is_in_the_picture() {
        let missed = area(100, 90, 106, 130);
        let read = area(120, 90, 126, 130);
        let page = page_with(&[missed, read]);

        let picture =
            LinePicture::of(&page, 400, &line_around(vec![read])).expect("there is a line");

        assert!(picture.frame.left < missed.left);
        assert!(picture.frame.right > read.right);
    }

    #[test]
    fn a_big_shape_that_crosses_the_line_is_erased_but_not_the_letters() {
        let letters = [area(120, 90, 126, 130), area(140, 90, 146, 130)];
        let shape = area(60, 0, 110, 200);
        let line = line_around(letters.to_vec());

        let alone = LinePicture::of(&page_with(&letters), 400, &line).expect("there is a line");
        let crossed = LinePicture::of(&page_with(&[letters[0], letters[1], shape]), 400, &line)
            .expect("there is a line");

        assert!(ink_in(&alone) > 0);
        assert!(ink_in(&crossed).abs_diff(ink_in(&alone)) * 20 < ink_in(&alone));
    }

    #[test]
    fn a_picture_never_reaches_the_neighboring_line() {
        let page = page_with(&[area(100, 90, 160, 130), area(170, 90, 230, 130)]);
        let line = LineToCheck {
            words: vec![area(100, 90, 160, 130)],
            free_to: Some(168),
            ..LineToCheck::default()
        };

        let picture = LinePicture::of(&page, 400, &line).expect("there is a line");

        assert_eq!(picture.frame.right, 168);
    }

    #[test]
    fn a_word_found_in_the_picture_goes_back_to_its_place() {
        let word = area(100, 90, 180, 130);
        let picture = LinePicture::of(
            &page_with(&[word]),
            800,
            &line_around(vec![word.resized(400, 800)]),
        )
        .expect("there is a line");
        let whole = area(
            12,
            12,
            i64::try_from(picture.page.width).unwrap_or_default() - 12,
            i64::try_from(picture.page.height).unwrap_or_default() - 12,
        );

        let place = picture.place_on_the_page(&whole);

        assert!((place.left - picture.frame.left * 2).abs() <= 2);
        assert!((place.right - picture.frame.right * 2).abs() <= 2);
        assert!((place.top - picture.frame.top * 2).abs() <= 2);
        assert!((place.bottom - picture.frame.bottom * 2).abs() <= 4);
    }

    #[test]
    fn a_line_outside_the_page_or_without_height_gives_no_picture() {
        let page = page_with(&[]);

        for words in [
            Vec::new(),
            vec![area(500, 90, 560, 130)],
            vec![area(100, 90, 160, 90)],
        ] {
            assert!(LinePicture::of(&page, 400, &line_around(words)).is_none());
        }
    }

    #[test]
    fn tiny_words_do_not_make_huge_pictures() {
        let page = page_with(&[area(0, 90, 400, 91)]);
        let line = line_around(vec![area(0, 90, 400, 91), area(0, 20, 1, 21)]);

        let picture = LinePicture::of(&page, 400, &line).expect("there is a line");

        assert!(picture.page.pixels.len() < 3_000_000);
    }

    #[test]
    fn a_file_holds_one_page_per_picture() {
        let first = Page::blank(3, 3);
        let second = Page::blank(4, 2);

        let file = to_tiff(&[&first, &second]);
        let number = |at: usize| {
            u32::from_le_bytes(file[at..at + 4].try_into().expect("four bytes")) as usize
        };
        let first_page = number(4);
        let second_page = number(first_page + 2 + 9 * 12);

        assert_eq!(&file[..4], b"II*\0");
        assert_eq!(number(first_page + 2 + 8), 3);
        assert_eq!(number(second_page + 2 + 8), 4);
        assert_eq!(number(second_page + 2 + 9 * 12), 0);
        assert_eq!(file.len(), second_page + 2 + 9 * 12 + 4);
    }
}
