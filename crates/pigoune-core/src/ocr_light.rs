use crate::ocr_page::{Page, to_index};

const WHITE: u8 = 255;
const LIGHT_REACH: usize = 80;
const CLOSE_LIGHT_REACH: usize = 25;
const EVEN_LIGHT: i64 = 160;
const EVEN_SPREAD: i64 = 70;
const FLATTEST_SPREAD: i64 = 12;
const GRAIN_REACH: usize = 1;
const EDGE_REACH: usize = 2;
const STRONGEST_GRAIN: usize = 8 * 255;
const GRAINY: usize = 60;
const PATCHES_ALONG_A_PAGE: usize = 25;
const SOFT_LIGHT_CHANGE: std::ops::RangeInclusive<u8> = 3..=40;
const UNEVEN_LIGHT_PERCENT: usize = 20;

impl Page {
    pub fn evenly_lit(&self) -> Self {
        self.lit_within(LIGHT_REACH)
    }

    pub fn closely_lit(&self) -> Self {
        self.lit_within(CLOSE_LIGHT_REACH)
    }

    pub fn smoothed(&self) -> Self {
        self.averaged(GRAIN_REACH)
            .averaged(GRAIN_REACH)
            .averaged(GRAIN_REACH)
    }

    pub fn sharpened(&self) -> Self {
        let mut sharp = self.averaged(EDGE_REACH).averaged(EDGE_REACH);
        for (soft, pixel) in sharp.pixels.iter_mut().zip(&self.pixels) {
            *soft = pixel
                .saturating_add(pixel.saturating_sub(*soft))
                .saturating_sub(soft.saturating_sub(*pixel));
        }
        sharp
    }

    pub fn is_grainy(&self) -> bool {
        self.grain() >= GRAINY
    }

    pub fn is_unevenly_lit(&self) -> bool {
        let sample = self.sampled();
        let patch = (sample.width.max(sample.height) / PATCHES_ALONG_A_PAGE).max(1);
        let rows: Vec<Vec<u8>> = (0..sample.height)
            .step_by(patch)
            .map(|y| {
                (0..sample.width)
                    .step_by(patch)
                    .map(|x| sample.brightness_of_patch(x, y, patch))
                    .collect()
            })
            .collect();
        let across = rows
            .iter()
            .flat_map(|row| row.windows(2))
            .map(|pair| pair[0].abs_diff(pair[1]));
        let down = rows.windows(2).flat_map(|pair| {
            pair[0]
                .iter()
                .zip(&pair[1])
                .map(|(above, below)| above.abs_diff(*below))
        });
        let changes: Vec<u8> = across.chain(down).collect();
        let soft = changes
            .iter()
            .filter(|change| SOFT_LIGHT_CHANGE.contains(change))
            .count();
        !changes.is_empty() && soft * 100 >= changes.len() * UNEVEN_LIGHT_PERCENT
    }

    fn brightness_of_patch(&self, left: usize, top: usize, side: usize) -> u8 {
        let right = (left + side).min(self.width);
        let mut shades: Vec<u8> = (top..(top + side).min(self.height))
            .flat_map(|y| &self.pixels[y * self.width + left..y * self.width + right])
            .copied()
            .collect();
        shades.sort_unstable();
        shades[shades.len() - 1 - shades.len() / 5]
    }

    fn averaged(&self, reach: usize) -> Self {
        self.compared_with_surroundings(reach, |_, mean, _| mean)
    }

    fn lit_within(&self, reach: usize) -> Self {
        self.compared_with_surroundings(reach, |pixel, mean, spread| {
            EVEN_LIGHT + (pixel - mean) * EVEN_SPREAD / spread.max(FLATTEST_SPREAD)
        })
    }

    fn compared_with_surroundings(
        &self,
        reach: usize,
        shade: impl Fn(i64, i64, i64) -> i64,
    ) -> Self {
        let mut columns = vec![(0_u64, 0_u64); self.width];
        let mut pixels = Vec::with_capacity(self.pixels.len());
        let row = |y: usize| &self.pixels[y * self.width..(y + 1) * self.width];
        for y in 0..reach.min(self.height) {
            add_row(&mut columns, row(y));
        }
        for y in 0..self.height {
            if y + reach < self.height {
                add_row(&mut columns, row(y + reach));
            }
            if y > reach {
                remove_row(&mut columns, row(y - reach - 1));
            }
            let rows = (y + reach + 1).min(self.height) - y.saturating_sub(reach);
            let mut sums = columns[..reach.min(self.width)]
                .iter()
                .fold((0, 0), |sums, column| {
                    (sums.0 + column.0, sums.1 + column.1)
                });
            for x in 0..self.width {
                if let Some(column) = columns.get(x + reach) {
                    sums = (sums.0 + column.0, sums.1 + column.1);
                }
                if x > reach {
                    let column = columns[x - reach - 1];
                    sums = (sums.0 - column.0, sums.1 - column.1);
                }
                let across = (x + reach + 1).min(self.width) - x.saturating_sub(reach);
                let count = u64::try_from(rows * across).unwrap_or(1);
                let mean = sums.0 / count;
                let spread = (sums.1 / count).saturating_sub(mean * mean).isqrt();
                let shade = shade(
                    i64::from(row(y)[x]),
                    i64::try_from(mean).unwrap_or_default(),
                    i64::try_from(spread).unwrap_or_default(),
                );
                pixels.push(u8::try_from(shade.clamp(0, 255)).unwrap_or(WHITE));
            }
        }
        Self {
            width: self.width,
            height: self.height,
            pixels,
        }
    }

    fn grain(&self) -> usize {
        let mut counts = vec![0_usize; STRONGEST_GRAIN + 1];
        let mut total = 0;
        for y in 1..self.height.saturating_sub(1) {
            let [above, here, below] =
                [y - 1, y, y + 1].map(|y| &self.pixels[y * self.width..(y + 1) * self.width]);
            for ((above, here), below) in
                above.windows(3).zip(here.windows(3)).zip(below.windows(3))
            {
                let corners = [above[0], above[2], below[0], below[2]].map(u32::from);
                let sides = [above[1], here[0], here[2], below[1]].map(u32::from);
                let raised = corners.iter().sum::<u32>() + 4 * u32::from(here[1]);
                counts[to_index(raised.abs_diff(2 * sides.iter().sum::<u32>()))] += 1;
                total += 1;
            }
        }
        let mut seen = 0;
        counts
            .iter()
            .position(|count| {
                seen += count;
                seen * 2 >= total
            })
            .unwrap_or_default()
    }
}

fn add_row(columns: &mut [(u64, u64)], row: &[u8]) {
    for (column, pixel) in columns.iter_mut().zip(row) {
        let pixel = u64::from(*pixel);
        *column = (column.0 + pixel, column.1 + pixel * pixel);
    }
}

fn remove_row(columns: &mut [(u64, u64)], row: &[u8]) {
    for (column, pixel) in columns.iter_mut().zip(row) {
        let pixel = u64::from(*pixel);
        *column = (column.0 - pixel, column.1 - pixel * pixel);
    }
}

#[cfg(test)]
mod tests {
    use crate::ocr_page::Page;

    fn page(width: usize, height: usize, shade: impl Fn(usize, usize) -> usize) -> Page {
        Page {
            width,
            height,
            pixels: (0..width * height)
                .map(|index| {
                    u8::try_from(shade(index % width, index / width)).expect("a valid shade")
                })
                .collect(),
        }
    }

    fn letter(x: usize, y: usize) -> bool {
        x % 40 < 6 && y % 40 < 20
    }

    fn at(page: &Page, x: usize, y: usize) -> u8 {
        page.pixels[y * page.width + x]
    }

    #[test]
    fn letters_in_a_shadow_become_as_clear_as_the_others() {
        let shaded = page(800, 200, |x, y| {
            let paper = 250 - x / 4;
            if letter(x, y) { paper / 2 } else { paper }
        });

        let even = shaded.evenly_lit();

        for x in [205, 725] {
            let (letter, paper) = (at(&even, x - 3, 90), at(&even, x + 15, 90));
            assert!(letter < 80 && paper > 150, "{letter} on {paper} at {x}");
        }
        assert!(shaded.is_unevenly_lit());
    }

    #[test]
    fn a_screenshot_with_panels_is_evenly_lit() {
        let screenshot = page(800, 600, |x, y| match (x, letter(x, y)) {
            (_, true) => 30,
            (0..200, _) => 225,
            _ => 250,
        });

        assert!(!screenshot.is_unevenly_lit());
        assert!(!Page::blank(1, 1).is_unevenly_lit());
    }

    #[test]
    fn only_a_noisy_image_is_grainy_and_smoothing_calms_it() {
        let clean = page(400, 200, |x, y| if letter(x, y) { 20 } else { 240 });
        let noisy = page(400, 200, |x, y| {
            let noise = (x * 7919 + y * 104_729 + x * y * 31) % 97;
            if letter(x, y) {
                20 + noise
            } else {
                150 + noise
            }
        });

        assert!(!clean.is_grainy());
        assert!(noisy.is_grainy());
        assert!(!noisy.smoothed().is_grainy());
        assert!(!Page::blank(1, 1).is_grainy());
    }

    #[test]
    fn soft_edges_become_steeper() {
        let soft = page(100, 10, |x, _| (x.clamp(45, 55) - 45) * 10 + 80);

        let sharp = soft.sharpened();

        assert!(at(&sharp, 45, 5) < at(&soft, 45, 5));
        assert!(at(&sharp, 55, 5) > at(&soft, 55, 5));
        assert_eq!(at(&sharp, 5, 5), at(&soft, 5, 5));
    }
}
