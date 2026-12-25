use crate::ocr_words::Area;
use crate::raster::RgbaImage;

pub const LONGEST_PAGE_SIDE: u32 = 3200;
const LARGEST_ENLARGEMENT: usize = 2;
const SMALLEST_READABLE_SIDE: usize = 10;
const CHANNELS: usize = 4;
const WHITE: u8 = 255;
const BRIGHT_CONTENT: u64 = 150;
const HALF_OPAQUE: u8 = 127;
const LIGHT_LETTER: u8 = 225;
const FEWEST_LIGHT_PER_THOUSAND: usize = 2;
const MOST_LIGHT_PER_THOUSAND: usize = 400;
const FIXED_BITS: u32 = 16;
const FIXED_ONE: i64 = 1 << FIXED_BITS;
const TILT_SAMPLE_SIDE: usize = 700;
const TILT_CONTRAST: u8 = 60;
const STEEPEST_TILT: i32 = 20;
const HALF_DEGREES_PER_DEGREE: f64 = 2.0;
const CLEARLY_BETTER_PERCENT: u64 = 300;
const EDGE_REACH: usize = 2;
const FAINTEST_CONTRAST: u64 = 8;
const BACKGROUND_MARGIN: u64 = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

#[derive(Debug)]
pub struct PreparedPages {
    pub whole: Page,
    pub light_letters: Option<Page>,
    pub is_grainy: bool,
    pub is_unevenly_lit: bool,
    shades: Page,
    tilt: i32,
    size_before_turning: (usize, usize),
}

impl PreparedPages {
    pub fn smooth(&self) -> Page {
        self.shades
            .smoothed()
            .with_clear_letters()
            .upright(self.tilt)
    }

    pub fn evenly_lit(&self) -> Page {
        self.shades.enlarged().evenly_lit().upright(self.tilt)
    }

    pub fn sharp(&self) -> Page {
        self.shades.sharpened().closely_lit().upright(self.tilt)
    }

    pub fn place_in_image(&self, area: &Area) -> Area {
        let (sine, cosine) = fixed_sine_and_cosine(self.tilt);
        let (width, height) = self.size_before_turning;
        let across = area.left + area.right - to_fixed(self.whole.width);
        let down = area.top + area.bottom - to_fixed(self.whole.height);
        let twice_x = ((across * cosine - down * sine) >> FIXED_BITS) + to_fixed(width);
        let twice_y = ((across * sine + down * cosine) >> FIXED_BITS) + to_fixed(height);
        let left = (twice_x - area.width()) / 2;
        let top = (twice_y - area.height()) / 2;
        Area {
            left,
            top,
            right: left + area.width(),
            bottom: top + area.height(),
        }
        .resized(width, self.shades.width)
    }
}

impl Page {
    pub fn blank(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![WHITE; width * height],
        }
    }

    pub fn to_pgm(&self) -> Vec<u8> {
        let mut file = format!("P5\n{} {}\n255\n", self.width, self.height).into_bytes();
        file.extend_from_slice(&self.pixels);
        file
    }

    fn with_clear_letters(mut self) -> Self {
        let (mut dark, mut bright, mut weights) = (0_u64, 0_u64, 0_u64);
        for row in self.pixels.chunks(self.width) {
            for (left, right) in row.iter().zip(row.iter().skip(EDGE_REACH)) {
                let weight = u64::from(left.abs_diff(*right)).pow(2);
                dark += u64::from(*left.min(right)) * weight;
                bright += u64::from(*left.max(right)) * weight;
                weights += weight;
            }
        }
        if weights == 0 {
            return self;
        }
        let (dark, bright) = (dark / weights, bright / weights);
        if bright - dark < FAINTEST_CONTRAST {
            return self;
        }
        let bright = bright - (bright - dark) / BACKGROUND_MARGIN;
        for pixel in &mut self.pixels {
            let above = u64::from(*pixel).saturating_sub(dark);
            *pixel = u8::try_from(above * 255 / (bright - dark)).unwrap_or(WHITE);
        }
        self
    }

    fn enlarged(&self) -> Self {
        let longest = self.width.max(self.height);
        let target = (longest * LARGEST_ENLARGEMENT).min(to_index(LONGEST_PAGE_SIDE));
        if target <= longest {
            return self.clone();
        }
        self.scaled_to(
            self.width * target / longest,
            self.height * target / longest,
        )
    }

    pub fn scaled_to(&self, width: usize, height: usize) -> Self {
        let across = to_fixed(self.width) * FIXED_ONE / to_fixed(width.max(1));
        let down = to_fixed(self.height) * FIXED_ONE / to_fixed(height.max(1));
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            let source_y = centered(y, down);
            for x in 0..width {
                pixels.push(self.blended(centered(x, across), source_y));
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    fn blended(&self, x: i64, y: i64) -> u8 {
        let (left, across) = whole_and_part(x, self.width);
        let (top, down) = whole_and_part(y, self.height);
        let right = (left + 1).min(self.width - 1);
        let bottom = (top + 1).min(self.height - 1);
        let mix =
            |from: i64, to: i64, part: i64| (from * (FIXED_ONE - part) + to * part) >> FIXED_BITS;
        let at = |x: usize, y: usize| i64::from(self.pixels[y * self.width + x]);
        let upper = mix(at(left, top), at(right, top), across);
        let lower = mix(at(left, bottom), at(right, bottom), across);
        u8::try_from(mix(upper, lower, down)).unwrap_or(WHITE)
    }

    pub fn sampled(&self) -> Self {
        self.reduced(
            self.width
                .max(self.height)
                .div_ceil(TILT_SAMPLE_SIDE)
                .max(1),
        )
    }

    pub fn reduced(&self, step: usize) -> Self {
        let step = step.min(self.width).min(self.height).max(1);
        let width = self.width / step;
        let height = self.height / step;
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let sum: usize = (0..step)
                    .map(|row| {
                        let start = (y * step + row) * self.width + x * step;
                        self.pixels[start..start + step]
                            .iter()
                            .map(|pixel| usize::from(*pixel))
                            .sum::<usize>()
                    })
                    .sum();
                pixels.push(u8::try_from(sum / (step * step)).unwrap_or(WHITE));
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    fn background(&self) -> u8 {
        let mut counts = [0_usize; 256];
        for pixel in &self.pixels {
            counts[usize::from(*pixel)] += 1;
        }
        let mut seen = 0;
        for (value, count) in counts.iter().enumerate() {
            seen += count;
            if seen * 2 >= self.pixels.len() {
                return u8::try_from(value).unwrap_or(WHITE);
            }
        }
        WHITE
    }

    fn tilt_in_half_degrees(&self) -> i32 {
        let sample = self.sampled();
        let background = sample.background();
        let marks: Vec<(i64, i64)> = sample
            .pixels
            .iter()
            .enumerate()
            .filter(|(_, pixel)| pixel.abs_diff(background) > TILT_CONTRAST)
            .map(|(index, _)| {
                (
                    to_fixed(index % sample.width.max(1)),
                    to_fixed(index / sample.width.max(1)),
                )
            })
            .collect();
        if marks.is_empty() || marks.len() * 2 > sample.pixels.len() {
            return 0;
        }
        let straight = line_sharpness(&marks, 0, sample.width, sample.height);
        let best = (-STEEPEST_TILT..=STEEPEST_TILT)
            .map(|tilt| {
                (
                    line_sharpness(&marks, tilt, sample.width, sample.height),
                    tilt,
                )
            })
            .max_by_key(|(sharpness, tilt)| (*sharpness, -tilt.abs()));
        match best {
            Some((sharpness, tilt))
                if sharpness * 100 >= straight.max(1) * CLEARLY_BETTER_PERCENT =>
            {
                tilt
            }
            _ => 0,
        }
    }

    fn upright(self, tilt: i32) -> Self {
        if tilt == 0 {
            self
        } else {
            self.straightened(tilt, self.background())
        }
    }

    fn straightened(&self, tilt: i32, fill: u8) -> Self {
        let (sine, cosine) = fixed_sine_and_cosine(tilt);
        let half_width = to_fixed(self.width) / 2;
        let half_height = to_fixed(self.height) / 2;
        let beside = room_for_corners(self.height, sine);
        let above = room_for_corners(self.width, sine);
        let width = self.width + 2 * beside;
        let height = self.height + 2 * above;
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            let down = to_fixed(y) - to_fixed(above) - half_height;
            for x in 0..width {
                let across = to_fixed(x) - to_fixed(beside) - half_width;
                let source_x = across * cosine - down * sine + (half_width << FIXED_BITS);
                let source_y = across * sine + down * cosine + (half_height << FIXED_BITS);
                let inside = source_x >= 0
                    && source_y >= 0
                    && source_x >> FIXED_BITS < to_fixed(self.width)
                    && source_y >> FIXED_BITS < to_fixed(self.height);
                pixels.push(if inside {
                    self.blended(source_x, source_y)
                } else {
                    fill
                });
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    fn only_light_letters(mut self) -> Option<Self> {
        let light = self
            .pixels
            .iter()
            .filter(|pixel| **pixel >= LIGHT_LETTER)
            .count();
        let share = light * 1000 / self.pixels.len().max(1);
        if !(FEWEST_LIGHT_PER_THOUSAND..=MOST_LIGHT_PER_THOUSAND).contains(&share) {
            return None;
        }
        for pixel in &mut self.pixels {
            *pixel = if *pixel >= LIGHT_LETTER { 0 } else { WHITE };
        }
        Some(self)
    }
}

pub fn prepare(image: &RgbaImage) -> Option<PreparedPages> {
    let width = to_index(image.width());
    let height = to_index(image.height());
    if width.min(height) < SMALLEST_READABLE_SIDE {
        return None;
    }
    let backdrop = backdrop_of(image);
    let mut shades = Vec::with_capacity(width * height);
    let mut darkest = Vec::with_capacity(width * height);
    for pixel in image.pixels().as_chunks::<CHANNELS>().0 {
        let [red, green, blue] = [0, 1, 2].map(|channel| over(pixel[channel], pixel[3], backdrop));
        shades.push(luminance(red, green, blue));
        darkest.push(red.min(green).min(blue));
    }
    let page = |pixels| Page {
        width,
        height,
        pixels,
    };
    let shades = page(shades);
    let whole = shades.clone().with_clear_letters().enlarged();
    let tilt = whole.tilt_in_half_degrees();
    let size_before_turning = (whole.width, whole.height);
    Some(PreparedPages {
        whole: whole.upright(tilt),
        light_letters: page(darkest).enlarged().upright(tilt).only_light_letters(),
        is_grainy: shades.is_grainy(),
        is_unevenly_lit: shades.is_unevenly_lit(),
        shades,
        tilt,
        size_before_turning,
    })
}

fn backdrop_of(image: &RgbaImage) -> u8 {
    let pixels = image.pixels();
    if pixels
        .as_chunks::<CHANNELS>()
        .0
        .iter()
        .all(|pixel| pixel[3] == WHITE)
    {
        return WHITE;
    }
    let (sum, count) = pixels
        .as_chunks::<CHANNELS>()
        .0
        .iter()
        .filter(|pixel| pixel[3] > HALF_OPAQUE)
        .fold((0_u64, 0_u64), |(sum, count), pixel| {
            (
                sum + u64::from(luminance(pixel[0], pixel[1], pixel[2])),
                count + 1,
            )
        });
    if sum > count * BRIGHT_CONTENT {
        0
    } else {
        WHITE
    }
}

fn over(channel: u8, alpha: u8, backdrop: u8) -> u8 {
    let alpha = u32::from(alpha);
    let mixed = u32::from(channel) * alpha + u32::from(backdrop) * (255 - alpha);
    u8::try_from((mixed + 127) / 255).unwrap_or(WHITE)
}

fn luminance(red: u8, green: u8, blue: u8) -> u8 {
    let sum = u32::from(red) * 299 + u32::from(green) * 587 + u32::from(blue) * 114;
    u8::try_from(sum / 1000).unwrap_or(WHITE)
}

fn line_sharpness(marks: &[(i64, i64)], tilt: i32, width: usize, height: usize) -> u64 {
    let (sine, cosine) = fixed_sine_and_cosine(tilt);
    let margin = to_fixed(width);
    let mut rows = vec![0_i64; height + 2 * width + 1];
    for (x, y) in marks {
        let row = ((y * cosine - x * sine) >> FIXED_BITS) + margin;
        if let Some(count) = usize::try_from(row).ok().and_then(|row| rows.get_mut(row)) {
            *count += 1;
        }
    }
    rows.windows(2)
        .map(|pair| (pair[1] - pair[0]).pow(2).unsigned_abs())
        .sum()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a sine times the fixed-point unit always fits"
)]
fn fixed_sine_and_cosine(tilt: i32) -> (i64, i64) {
    let angle = (f64::from(tilt) / HALF_DEGREES_PER_DEGREE).to_radians();
    let unit = f64::from(1_u32 << FIXED_BITS);
    (
        (angle.sin() * unit).round() as i64,
        (angle.cos() * unit).round() as i64,
    )
}

fn room_for_corners(length: usize, sine: i64) -> usize {
    let room = (to_fixed(length) * sine.abs()) >> (FIXED_BITS + 1);
    usize::try_from(room).unwrap_or_default()
}

fn whole_and_part(position: i64, length: usize) -> (usize, i64) {
    let position = position.clamp(0, to_fixed(length - 1) << FIXED_BITS);
    (
        usize::try_from(position >> FIXED_BITS).unwrap_or_default(),
        position & (FIXED_ONE - 1),
    )
}

fn centered(position: usize, ratio: i64) -> i64 {
    (to_fixed(position) * 2 + 1) * ratio / 2 - FIXED_ONE / 2
}

pub fn to_index(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

fn to_fixed(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::{FIXED_ONE, Page, fixed_sine_and_cosine, prepare, to_fixed, to_index};
    use crate::ocr_words::Area;
    use crate::raster::RgbaImage;

    fn image(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> RgbaImage {
        let pixels = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| pixel(x, y))
            .collect();
        RgbaImage::new(width, height, pixels).expect("the image is valid")
    }

    fn stripes(slope_per_thousand: i64) -> Page {
        let mut page = Page::blank(1000, 600);
        for y in 0..600_i64 {
            for x in 0..1000_i64 {
                let row = y - x * slope_per_thousand / 1000;
                if (100..500).contains(&row) && row % 40 < 12 && x % 9 < 6 {
                    let index = usize::try_from(y * 1000 + x).expect("inside");
                    page.pixels[index] = 0;
                }
            }
        }
        page
    }

    #[test]
    fn light_letters_without_a_background_are_put_on_black() {
        let pages = prepare(&image(40, 40, |x, _| {
            if x < 10 {
                [255, 255, 255, 255]
            } else {
                [0, 0, 0, 0]
            }
        }))
        .expect("prepared");

        assert_eq!(pages.whole.pixels[0], 255);
        assert_eq!(*pages.whole.pixels.last().expect("pixels"), 0);
    }

    #[test]
    fn dark_letters_without_a_background_are_put_on_white() {
        let pages = prepare(&image(40, 40, |x, _| {
            if x < 10 {
                [10, 10, 10, 255]
            } else {
                [0, 0, 0, 0]
            }
        }))
        .expect("prepared");

        assert_eq!(*pages.whole.pixels.last().expect("pixels"), 255);
    }

    #[test]
    fn small_images_are_enlarged_and_large_ones_are_kept() {
        let small = prepare(&image(100, 50, |_, _| [9, 9, 9, 255])).expect("prepared");
        let wide = prepare(&image(2400, 20, |_, _| [9, 9, 9, 255])).expect("prepared");
        let full = prepare(&image(3200, 20, |_, _| [9, 9, 9, 255])).expect("prepared");

        assert_eq!((small.whole.width, small.whole.height), (200, 100));
        assert_eq!(wide.whole.width, 3200);
        assert_eq!((full.whole.width, full.whole.height), (3200, 20));
        assert!(small.whole.pixels.iter().all(|pixel| *pixel == 9));
    }

    #[test]
    fn an_image_too_small_for_letters_is_not_read() {
        assert!(prepare(&image(1, 1, |_, _| [0, 0, 0, 255])).is_none());
        assert!(prepare(&image(500, 9, |_, _| [0, 0, 0, 255])).is_none());
    }

    #[test]
    fn the_corners_of_a_tilted_page_stay_on_the_straightened_page() {
        let page = stripes(87);
        let tilt = page.tilt_in_half_degrees();
        let straight = page.straightened(tilt, 255);
        let ink = |page: &Page| page.pixels.iter().filter(|pixel| **pixel < 128).count();
        let (before, after) = (ink(&page), ink(&straight));
        assert!(
            before.abs_diff(after) * 100 < before,
            "{before} then {after}"
        );
    }

    #[test]
    fn a_place_on_the_straightened_page_is_found_again_in_the_image() {
        let page = stripes(87);
        let marked = image(1000, 600, |x, y| {
            let is_ink = page.pixels[to_index(y) * page.width + to_index(x)] < 128;
            if is_ink { [0, 0, 0, 255] } else { [255; 4] }
        });
        let pages = prepare(&marked).expect("prepared");
        let (sine, cosine) = fixed_sine_and_cosine(pages.tilt);
        assert!(pages.tilt != 0 && pages.whole.width > 2000);
        for (x, y) in [(20, 20), (980, 30), (500, 300), (15, 580), (990, 590)] {
            let (across, down) = (2 * x - 1000, 2 * y - 600);
            let middle_x = (across * cosine + down * sine) / FIXED_ONE;
            let middle_y = (down * cosine - across * sine) / FIXED_ONE;
            let left = middle_x + to_fixed(pages.whole.width) / 2;
            let top = middle_y + to_fixed(pages.whole.height) / 2;
            let found = pages.place_in_image(&Area {
                left: left - 10,
                top: top - 4,
                right: left + 10,
                bottom: top + 4,
            });
            assert!((found.left + 5 - x).abs() <= 2, "{x} {y} {found:?}");
            assert!((found.top + 2 - y).abs() <= 2, "{x} {y} {found:?}");
        }
    }

    #[test]
    fn tilted_lines_are_measured_and_straightened() {
        assert_eq!(stripes(0).tilt_in_half_degrees(), 0);
        for (slope, expected) in [(87, 10), (-87, -10), (52, 6)] {
            let page = stripes(slope);
            let tilt = page.tilt_in_half_degrees();
            assert_eq!(tilt, expected, "slope {slope}");
            assert_eq!(page.straightened(tilt, 255).tilt_in_half_degrees(), 0);
        }
    }

    #[test]
    fn a_blank_page_is_not_tilted() {
        assert_eq!(Page::blank(400, 300).tilt_in_half_degrees(), 0);
        assert_eq!(Page::blank(1, 1).tilt_in_half_degrees(), 0);
    }

    #[test]
    fn light_letters_are_read_apart_only_when_there_are_some() {
        let caption = prepare(&image(100, 100, |x, _| {
            if x < 10 {
                [255, 255, 255, 255]
            } else {
                [200, 120, 30, 255]
            }
        }))
        .expect("prepared");
        let paper = prepare(&image(100, 100, |_, _| [255, 255, 255, 255])).expect("prepared");
        let night = prepare(&image(100, 100, |_, _| [5, 5, 5, 255])).expect("prepared");

        let letters = caption.light_letters.expect("letters");
        assert_eq!(letters.pixels[0], 0);
        assert_eq!(*letters.pixels.last().expect("pixels"), 255);
        assert!(paper.light_letters.is_none());
        assert!(night.light_letters.is_none());
    }

    #[test]
    fn a_gray_panel_and_the_background_become_the_same_white_behind_letters() {
        let pages = prepare(&image(400, 200, |x, y| {
            let shade = match (x, y) {
                (30..60 | 250..280, 40..44) => 40,
                (0..150, _) => 235,
                _ => 250,
            };
            [shade, shade, shade, 255]
        }))
        .expect("prepared");
        let at = |x: usize, y: usize| pages.whole.pixels[2 * y * pages.whole.width + 2 * x];

        assert_eq!((at(100, 100), at(300, 100)), (255, 255));
        assert_eq!((at(45, 42), at(265, 42)), (0, 0));
    }

    #[test]
    fn a_page_is_written_as_a_portable_graymap() {
        assert_eq!(
            Page::blank(2, 1).to_pgm(),
            b"P5\n2 1\n255\n\xff\xff".to_vec()
        );
    }
}
