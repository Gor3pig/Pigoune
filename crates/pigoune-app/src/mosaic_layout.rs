const SMALLEST_RATIO: f64 = 0.2;
const LARGEST_RATIO: f64 = 5.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MosaicRow {
    pub first: u32,
    pub top: i32,
    pub height: i32,
    pub widths: Vec<i32>,
}

impl MosaicRow {
    pub fn count(&self) -> u32 {
        u32::try_from(self.widths.len()).unwrap_or(u32::MAX)
    }

    pub fn contains(&self, position: u32) -> bool {
        position >= self.first && position < self.first + self.count()
    }

    pub fn left_of(&self, position: u32, gap: i32) -> i32 {
        let before = usize::try_from(position - self.first).unwrap_or(0);
        self.widths[..before].iter().map(|width| width + gap).sum()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MosaicLayout {
    pub rows: Vec<MosaicRow>,
    pub width: i32,
    pub gap: i32,
    pub total_height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
}

pub fn clamp_ratio(width: u32, height: u32) -> f64 {
    if width == 0 || height == 0 {
        return 1.0;
    }
    (f64::from(width) / f64::from(height)).clamp(SMALLEST_RATIO, LARGEST_RATIO)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "pixel sizes of a window fit in an i32"
)]
fn to_pixels(value: f64) -> i32 {
    value.floor() as i32
}

pub fn compute(
    ratios: impl IntoIterator<Item = f64>,
    width: i32,
    target_height: i32,
    gap: i32,
) -> MosaicLayout {
    let ratios: Vec<f64> = ratios.into_iter().collect();
    let width = width.max(1);
    let target_height = target_height.max(1);
    let mut layout = MosaicLayout {
        width,
        gap,
        ..MosaicLayout::default()
    };
    let target = f64::from(target_height);
    let mut start = 0;
    let mut top = 0_i32;
    while start < ratios.len() {
        let (end, fills_the_width) = row_end(&ratios, start, width, target, gap);
        let row = &ratios[start..end];
        let sum: f64 = row.iter().sum();
        let height = if fills_the_width {
            (f64::from(width - gaps_of(row.len(), gap)) / sum).max(1.0)
        } else {
            target
        };
        push_row(
            &mut layout,
            &mut top,
            u32::try_from(start).unwrap_or(0),
            row,
            height,
            fills_the_width,
        );
        start = end;
    }
    layout.total_height = (top - gap).max(0);
    layout
}

fn gaps_of(count: usize, gap: i32) -> i32 {
    gap * i32::try_from(count.saturating_sub(1)).unwrap_or(i32::MAX)
}

fn height_filling(width: i32, ratios: &[f64], gap: i32) -> f64 {
    f64::from(width - gaps_of(ratios.len(), gap)) / ratios.iter().sum::<f64>()
}

fn row_end(ratios: &[f64], start: usize, width: i32, target: f64, gap: i32) -> (usize, bool) {
    let mut end = start;
    let mut sum = 0.0;
    loop {
        sum += ratios[end];
        end += 1;
        let overflows = sum * target + f64::from(gaps_of(end - start, gap)) >= f64::from(width);
        if overflows {
            break;
        }
        if end == ratios.len() {
            return (end, false);
        }
    }
    if end - start >= 2 {
        let with_last = height_filling(width, &ratios[start..end], gap);
        let without_last = height_filling(width, &ratios[start..end - 1], gap);
        if (without_last - target).abs() < (with_last - target).abs() {
            end -= 1;
        }
    }
    (end, true)
}

fn push_row(
    layout: &mut MosaicLayout,
    top: &mut i32,
    first: u32,
    ratios: &[f64],
    height: f64,
    fills_the_width: bool,
) {
    let gaps = layout.gap * i32::try_from(ratios.len() - 1).unwrap_or(i32::MAX);
    let mut widths: Vec<i32> = ratios
        .iter()
        .map(|ratio| to_pixels(ratio * height).max(1))
        .collect();
    if fills_the_width {
        let others: i32 = widths[..widths.len() - 1].iter().sum();
        let last = layout.width - gaps - others;
        if let Some(width) = widths.last_mut() {
            *width = last.max(1);
        }
    }
    let row_height = to_pixels(height + 0.5).max(1);
    layout.rows.push(MosaicRow {
        first,
        top: *top,
        height: row_height,
        widths,
    });
    *top += row_height + layout.gap;
}

impl MosaicLayout {
    pub fn count(&self) -> u32 {
        self.rows.last().map_or(0, |row| row.first + row.count())
    }

    pub fn row_index_at(&self, y: i32) -> Option<usize> {
        if self.rows.is_empty() || y < 0 {
            return None;
        }
        let after = self.rows.partition_point(|row| row.top <= y);
        after.checked_sub(1)
    }

    pub fn row_of(&self, position: u32) -> Option<&MosaicRow> {
        let after = self.rows.partition_point(|row| row.first <= position);
        let row = self.rows.get(after.checked_sub(1)?)?;
        row.contains(position).then_some(row)
    }

    pub fn frame_of(&self, position: u32) -> Option<Frame> {
        let row = self.row_of(position)?;
        let index = usize::try_from(position - row.first).ok()?;
        Some(Frame {
            x: row.left_of(position, self.gap),
            y: row.top,
            width: row.widths[index],
            height: row.height,
        })
    }

    pub fn position_at(&self, x: i32, y: i32) -> Option<u32> {
        let row = self.rows.get(self.row_index_at(y)?)?;
        if y >= row.top + row.height || x < 0 {
            return None;
        }
        let mut left = 0;
        for (index, width) in row.widths.iter().enumerate() {
            if x < left + width {
                return Some(row.first + u32::try_from(index).ok()?);
            }
            left += width + self.gap;
            if x < left {
                return None;
            }
        }
        None
    }

    pub fn visible_rows(&self, top: i32, bottom: i32) -> std::ops::Range<usize> {
        let first = self.rows.partition_point(|row| row.top + row.height <= top);
        let last = self.rows.partition_point(|row| row.top < bottom);
        first..last.max(first)
    }

    pub fn positions_in(&self, left: i32, top: i32, right: i32, bottom: i32) -> Vec<u32> {
        let mut found = Vec::new();
        for index in self.visible_rows(top, bottom + 1) {
            let row = &self.rows[index];
            let mut x = 0;
            for (offset, width) in row.widths.iter().enumerate() {
                if x <= right && x + width > left {
                    found.push(row.first + u32::try_from(offset).unwrap_or(0));
                }
                x += width + self.gap;
            }
        }
        found
    }

    pub fn neighbour(&self, position: u32, direction: Direction) -> Option<u32> {
        let row = self.row_of(position)?;
        let frame = self.frame_of(position)?;
        let index = self
            .rows
            .partition_point(|candidate| candidate.first < row.first);
        let other = match direction {
            Direction::Up => self.rows.get(index.checked_sub(1)?)?,
            Direction::Down => self.rows.get(index + 1)?,
        };
        let centre = frame.x + frame.width / 2;
        let mut left = 0;
        let mut nearest = (other.first, i32::MAX);
        for (offset, width) in other.widths.iter().enumerate() {
            let distance = (left + width / 2 - centre).abs();
            if distance < nearest.1 {
                nearest = (other.first + u32::try_from(offset).ok()?, distance);
            }
            left += width + self.gap;
        }
        Some(nearest.0)
    }

    pub fn page_step(&self, position: u32, direction: Direction, page_height: i32) -> Option<u32> {
        let mut current = position;
        let start = self.frame_of(position)?.y;
        while let Some(next) = self.neighbour(current, direction) {
            current = next;
            let travelled = (self.frame_of(next)?.y - start).abs();
            if travelled >= page_height {
                break;
            }
        }
        Some(current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows_of(ratios: &[f64], width: i32, height: i32, gap: i32) -> MosaicLayout {
        compute(ratios.iter().copied(), width, height, gap)
    }

    #[test]
    fn every_full_row_fills_the_width_exactly() {
        let ratios = [1.5, 1.0, 0.7, 2.0, 1.2, 0.9, 1.1, 1.6, 0.8, 1.3];
        let layout = rows_of(&ratios, 640, 100, 6);
        assert!(layout.rows.len() >= 2);
        for row in &layout.rows[..layout.rows.len() - 1] {
            let gaps = 6 * (i32::try_from(row.widths.len()).unwrap() - 1);
            assert_eq!(row.widths.iter().sum::<i32>() + gaps, 640);
        }
    }

    #[test]
    fn a_full_row_stays_close_to_the_target_height() {
        let ratios = [1.0; 30];
        let layout = rows_of(&ratios, 500, 100, 4);
        for row in &layout.rows[..layout.rows.len() - 1] {
            assert!((75..=125).contains(&row.height), "{}", row.height);
        }
    }

    #[test]
    fn a_row_takes_the_tile_count_that_lands_nearest_to_the_target() {
        let layout = rows_of(&[1.0; 20], 900, 176, 4);
        for row in &layout.rows[..layout.rows.len() - 1] {
            assert_eq!(row.widths.len(), 5);
            assert!(row.height >= 176, "{}", row.height);
        }
        let layout = rows_of(&[1.0; 20], 840, 176, 4);
        for row in &layout.rows[..layout.rows.len() - 1] {
            assert_eq!(row.widths.len(), 5);
        }
    }

    #[test]
    fn the_last_row_keeps_the_target_height_and_is_not_stretched() {
        let layout = rows_of(&[1.0, 1.0, 1.0], 1000, 100, 5);
        assert_eq!(layout.rows.len(), 1);
        assert_eq!(layout.rows[0].height, 100);
        assert_eq!(layout.rows[0].widths, vec![100, 100, 100]);
    }

    #[test]
    fn a_very_wide_picture_gets_a_row_of_its_own_and_fits_the_width() {
        let layout = rows_of(&[5.0, 1.0], 300, 100, 4);
        assert_eq!(layout.rows[0].widths, vec![300]);
        assert!(layout.rows[0].height <= 61);
    }

    #[test]
    fn positions_are_continuous_over_the_rows() {
        let layout = rows_of(&[1.0; 25], 400, 100, 4);
        let mut expected = 0;
        for row in &layout.rows {
            assert_eq!(row.first, expected);
            expected += row.count();
        }
        assert_eq!(layout.count(), 25);
    }

    #[test]
    fn rows_are_stacked_with_the_gap_and_the_total_height_has_no_trailing_gap() {
        let layout = rows_of(&[1.0; 12], 400, 100, 8);
        let mut top = 0;
        for row in &layout.rows {
            assert_eq!(row.top, top);
            top += row.height + 8;
        }
        assert_eq!(layout.total_height, top - 8);
    }

    #[test]
    fn nothing_gives_an_empty_layout() {
        let layout = rows_of(&[], 400, 100, 4);
        assert!(layout.rows.is_empty());
        assert_eq!(layout.total_height, 0);
        assert_eq!(layout.count(), 0);
        assert_eq!(layout.position_at(10, 10), None);
    }

    #[test]
    fn a_point_finds_its_tile_and_the_gaps_find_nothing() {
        let layout = rows_of(&[1.0; 10], 400, 100, 10);
        let first = layout.rows[0].clone();
        assert_eq!(layout.position_at(5, 5), Some(0));
        let gap_x = first.widths[0] + 5;
        assert_eq!(layout.position_at(gap_x, 5), None);
        assert_eq!(layout.position_at(first.widths[0] + 10 + 5, 5), Some(1));
        assert_eq!(layout.position_at(5, first.height + 5), None);
        let second = &layout.rows[1];
        assert_eq!(layout.position_at(5, second.top + 3), Some(second.first));
        assert_eq!(layout.position_at(5, layout.total_height + 50), None);
        assert_eq!(layout.position_at(-3, 5), None);
    }

    #[test]
    fn the_frame_of_a_position_matches_the_point_lookup() {
        let layout = rows_of(&[1.5, 0.8, 1.1, 2.0, 0.6, 1.0, 1.3, 0.9], 420, 90, 6);
        for position in 0..layout.count() {
            let frame = layout.frame_of(position).expect("a frame");
            let found = layout.position_at(frame.x + frame.width / 2, frame.y + frame.height / 2);
            assert_eq!(found, Some(position));
        }
        assert_eq!(layout.frame_of(layout.count()), None);
    }

    #[test]
    fn the_visible_rows_cover_the_window_and_nothing_more() {
        let layout = rows_of(&[1.0; 60], 400, 100, 4);
        let range = layout.visible_rows(0, 250);
        assert_eq!(range.start, 0);
        let shown_bottom = layout.rows[range.end - 1].top;
        assert!(shown_bottom < 250);
        assert!(layout.rows[range.end].top >= 250);
        let later = layout.visible_rows(layout.rows[5].top + 10, layout.rows[5].top + 20);
        assert_eq!(later, 5..6);
    }

    #[test]
    fn a_rectangle_picks_the_tiles_it_touches() {
        let layout = rows_of(&[1.0; 40], 440, 100, 8);
        let first = &layout.rows[0];
        let second = &layout.rows[1];
        let everything = layout.positions_in(0, 0, 440, layout.total_height);
        assert_eq!(everything.len(), 40);
        let corner = layout.positions_in(0, 0, 5, 5);
        assert_eq!(corner, vec![0]);
        let across = layout.positions_in(0, first.height - 2, 5, second.top + 2);
        assert_eq!(across, vec![0, second.first]);
        let in_a_gap = layout.positions_in(first.widths[0] + 2, 10, first.widths[0] + 4, 20);
        assert!(in_a_gap.is_empty());
        let gap_to_tile = layout.positions_in(first.widths[0] + 2, 10, first.widths[0] + 12, 20);
        assert_eq!(gap_to_tile, vec![1]);
    }

    #[test]
    fn moving_up_and_down_picks_the_nearest_tile_of_the_next_row() {
        let layout = rows_of(&[1.0; 40], 440, 100, 8);
        let row = &layout.rows[1];
        let position = row.first + 2;
        let below = layout.neighbour(position, Direction::Down).expect("below");
        assert!(layout.rows[2].contains(below));
        let above = layout.neighbour(position, Direction::Up).expect("above");
        assert!(layout.rows[0].contains(above));
        assert_eq!(layout.neighbour(0, Direction::Up), None);
        let last = layout.count() - 1;
        assert_eq!(layout.neighbour(last, Direction::Down), None);
    }

    #[test]
    fn a_page_step_moves_by_about_a_page_and_stops_at_the_ends() {
        let layout = rows_of(&[1.0; 200], 440, 100, 8);
        let far = layout.page_step(0, Direction::Down, 450).expect("a step");
        let frame = layout.frame_of(far).expect("frame");
        assert!(frame.y >= 450);
        let end = layout
            .page_step(layout.count() - 1, Direction::Down, 450)
            .expect("a step");
        assert_eq!(end, layout.count() - 1);
    }

    #[test]
    fn unknown_or_extreme_dimensions_give_a_reasonable_ratio() {
        assert!((clamp_ratio(0, 0) - 1.0).abs() < f64::EPSILON);
        assert!((clamp_ratio(1000, 10) - LARGEST_RATIO).abs() < f64::EPSILON);
        assert!((clamp_ratio(10, 1000) - SMALLEST_RATIO).abs() < f64::EPSILON);
        assert!((clamp_ratio(300, 200) - 1.5).abs() < f64::EPSILON);
    }
}
