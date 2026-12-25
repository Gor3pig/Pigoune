use std::ops::Range;

use crate::ocr_page::{LONGEST_PAGE_SIDE, to_index};
use crate::ocr_words::Area;
use crate::raster::RgbaImage;

const REACH_OF_A_CUT: u32 = 800;
const BEYOND_A_CUT_BETWEEN_LINES: u32 = 160;
const BEYOND_A_CUT_BETWEEN_WORDS: u32 = 400;
const SAME_PLACE: u32 = 4;
const CHANNELS: usize = 4;

#[derive(Debug, PartialEq)]
pub struct Piece {
    pub image: RgbaImage,
    pub start: (i64, i64),
    pub own_part: Area,
}

pub fn pieces(image: &RgbaImage) -> Vec<Piece> {
    let is_tall = image.height() >= image.width();
    let length = image.height().max(image.width());
    let beyond = if is_tall {
        BEYOND_A_CUT_BETWEEN_LINES
    } else {
        BEYOND_A_CUT_BETWEEN_WORDS
    };
    let mut pieces = Vec::new();
    let mut start = 0;
    let mut own_start = 0;
    while length - start > LONGEST_PAGE_SIDE {
        let end = start + LONGEST_PAGE_SIDE;
        let farthest = end - beyond;
        let cut = calmest_place(image, is_tall, farthest - REACH_OF_A_CUT, farthest);
        pieces.push(piece(
            image,
            is_tall,
            start..cut + beyond,
            own_start..cut + SAME_PLACE,
        ));
        start = cut - beyond;
        own_start = cut - SAME_PLACE;
    }
    pieces.push(piece(image, is_tall, start..length, own_start..length));
    pieces
}

fn piece(image: &RgbaImage, is_tall: bool, seen: Range<u32>, own: Range<u32>) -> Piece {
    let from = i64::from(own.start - seen.start);
    let to = i64::from(own.end - seen.start);
    let length = seen.end - seen.start;
    if is_tall {
        Piece {
            image: image.cropped(0, seen.start, image.width(), length),
            start: (0, i64::from(seen.start)),
            own_part: Area {
                left: 0,
                top: from,
                right: i64::from(image.width()),
                bottom: to,
            },
        }
    } else {
        Piece {
            image: image.cropped(seen.start, 0, length, image.height()),
            start: (i64::from(seen.start), 0),
            own_part: Area {
                left: from,
                top: 0,
                right: to,
                bottom: i64::from(image.height()),
            },
        }
    }
}

fn calmest_place(image: &RgbaImage, is_tall: bool, from: u32, to: u32) -> u32 {
    let changes: Vec<u64> = (from..to)
        .map(|position| changes_along(image, is_tall, to_index(position)))
        .collect();
    let calmest = changes.iter().min().copied().unwrap_or_default();
    let mut widest = 0..0;
    let mut start = 0;
    for (index, change) in changes.iter().enumerate() {
        if *change != calmest {
            start = index + 1;
        } else if index + 1 - start > widest.len() {
            widest = start..index + 1;
        }
    }
    from + u32::try_from(widest.start + widest.len() / 2).unwrap_or_default()
}

fn changes_along(image: &RgbaImage, is_tall: bool, position: usize) -> u64 {
    let (pixels, _) = image.pixels().as_chunks::<CHANNELS>();
    let width = to_index(image.width());
    let height = to_index(image.height());
    let (start, step, count) = if is_tall {
        (position * width, 1, width)
    } else {
        (position, width, height)
    };
    (1..count)
        .map(|index| start + index * step)
        .map(|index| difference(pixels[index - step], pixels[index]))
        .sum()
}

fn difference(one: [u8; CHANNELS], other: [u8; CHANNELS]) -> u64 {
    one.iter()
        .zip(other)
        .map(|(one, other)| u64::from(one.abs_diff(other)))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::{Piece, pieces};
    use crate::raster::RgbaImage;

    fn image(width: u32, height: u32, is_ink: impl Fn(u32, u32) -> bool) -> RgbaImage {
        let pixels = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                if is_ink(x, y) {
                    [0, 0, 0, 255]
                } else {
                    [255; 4]
                }
            })
            .collect();
        RgbaImage::new(width, height, pixels).expect("the image is valid")
    }

    fn parts_of(pieces: &[Piece], side: impl Fn(&Piece) -> (u32, i64, i64)) -> Vec<(i64, i64)> {
        let mut own_parts = Vec::new();
        let mut cut = 0;
        for piece in pieces {
            let (length, from, to) = side(piece);
            assert!(length <= 3200);
            let start = if own_parts.is_empty() {
                0
            } else {
                cut - from - 4
            };
            own_parts.push((start + from, start + to));
            cut = start + to - 4;
        }
        own_parts
    }

    fn assert_whole(parts: &[(i64, i64)], length: i64, is_calm: impl Fn(i64) -> bool) {
        assert_eq!(parts.first().map(|part| part.0), Some(0));
        assert_eq!(parts.last().map(|part| part.1), Some(length));
        for pair in parts.windows(2) {
            assert_eq!(pair[1].0, pair[0].1 - 8);
            assert!(is_calm(pair[0].1 - 4), "cut at {}", pair[0].1 - 4);
        }
    }

    #[test]
    fn an_ordinary_image_stays_whole() {
        let page = image(60, 3200, |x, y| (x + y) % 7 == 0);
        let pieces = pieces(&page);
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].image, page);
        assert!(pieces[0].own_part.right == 60 && pieces[0].own_part.bottom == 3200);
    }

    #[test]
    fn a_tall_image_is_cut_between_its_lines_and_loses_nothing() {
        let page = image(40, 9000, |x, y| y % 100 < 60 && x % 2 == 0);
        let parts = parts_of(&pieces(&page), |piece| {
            (
                piece.image.height(),
                piece.own_part.top,
                piece.own_part.bottom,
            )
        });
        assert!(parts.len() > 2);
        assert_whole(&parts, 9000, |cut| cut % 100 >= 60);
    }

    #[test]
    fn a_wide_image_is_cut_between_its_words() {
        let page = image(9000, 40, |x, y| x % 100 < 60 && y % 2 == 0);
        let parts = parts_of(&pieces(&page), |piece| {
            (
                piece.image.width(),
                piece.own_part.left,
                piece.own_part.right,
            )
        });
        assert_whole(&parts, 9000, |cut| cut % 100 >= 60);
    }

    #[test]
    fn a_word_on_a_cut_is_whole_in_the_two_pieces() {
        let page = image(3440, 40, |x, y| (x + y) % 2 == 0);
        let pieces = pieces(&page);
        let [first, second] = &pieces[..] else {
            panic!("{} pieces", pieces.len());
        };
        assert_eq!(i64::from(first.image.width()) - first.own_part.right, 396);
        assert_eq!(second.own_part.left, 396);
        assert_eq!(first.image.width() + second.image.width(), 3440 + 800);
    }
}
