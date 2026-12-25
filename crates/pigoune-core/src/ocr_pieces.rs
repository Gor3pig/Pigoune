use crate::ocr_page::{LONGEST_PAGE_SIDE, to_index};
use crate::raster::RgbaImage;

const REACH_OF_A_CUT: u32 = 800;
const CHANNELS: usize = 4;

pub fn pieces(image: &RgbaImage) -> Vec<RgbaImage> {
    let is_tall = image.height() >= image.width();
    let length = image.height().max(image.width());
    let mut pieces = Vec::new();
    let mut start = 0;
    while start < length {
        let end = if length - start <= LONGEST_PAGE_SIDE {
            length
        } else {
            let farthest = start + LONGEST_PAGE_SIDE;
            calmest_place(image, is_tall, farthest - REACH_OF_A_CUT, farthest)
        };
        pieces.push(if is_tall {
            image.cropped(0, start, image.width(), end - start)
        } else {
            image.cropped(start, 0, end - start, image.height())
        });
        start = end;
    }
    pieces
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
    use super::pieces;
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

    #[test]
    fn an_ordinary_image_stays_whole() {
        let page = image(60, 3200, |x, y| (x + y) % 7 == 0);
        assert_eq!(pieces(&page), [page]);
    }

    #[test]
    fn a_tall_image_is_cut_between_its_lines_and_loses_nothing() {
        let page = image(40, 9000, |x, y| y % 100 < 60 && x % 2 == 0);

        let pieces = pieces(&page);

        assert!(pieces.len() > 2);
        assert!(pieces.iter().all(|piece| piece.height() <= 3200));
        let joined: Vec<u8> = pieces
            .iter()
            .flat_map(|piece| piece.pixels().to_vec())
            .collect();
        assert_eq!(joined, page.pixels());
        let mut end = 0;
        for piece in &pieces[..pieces.len() - 1] {
            end += piece.height();
            assert!(end % 100 >= 60, "cut at {end}");
        }
    }

    #[test]
    fn a_wide_image_is_cut_between_its_words() {
        let page = image(9000, 40, |x, y| x % 100 < 60 && y % 2 == 0);

        let pieces = pieces(&page);

        let mut end = 0;
        for piece in &pieces {
            assert!(piece.width() <= 3200);
            assert_eq!(piece.height(), 40);
            end += piece.width();
            assert!(end == 9000 || end % 100 >= 60, "cut at {end}");
        }
        assert_eq!(end, 9000);
    }
}
