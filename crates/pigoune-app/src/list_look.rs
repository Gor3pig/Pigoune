use std::cell::Cell;

pub const SMALL: &str = "small";
pub const MEDIUM: &str = "medium";
pub const LARGE: &str = "large";
pub const SIZES: [&str; 3] = [SMALL, MEDIUM, LARGE];

const SMALL_SIDE: i32 = 32;
const MEDIUM_SIDE: i32 = 48;
const LARGE_SIDE: i32 = 64;
const THUMBNAIL_COLUMN_MARGIN: i32 = 24;
const SMALL_ROW_HEIGHT: i32 = 64;
const MEDIUM_ROW_HEIGHT: i32 = 112;
const LARGE_ROW_HEIGHT: i32 = 176;

pub fn mosaic_row_height(size: &str) -> i32 {
    match size {
        SMALL => SMALL_ROW_HEIGHT,
        LARGE => LARGE_ROW_HEIGHT,
        _ => MEDIUM_ROW_HEIGHT,
    }
}

pub const TIGHT: &str = "tight";
pub const NORMAL: &str = "normal";
pub const SPACIOUS: &str = "spacious";
pub const SPACINGS: [&str; 3] = [TIGHT, NORMAL, SPACIOUS];

pub fn mosaic_gap(spacing: &str) -> i32 {
    match spacing {
        TIGHT => 2,
        SPACIOUS => 10,
        _ => 4,
    }
}

pub const COMPACT: &str = "compact";
pub const STANDARD: &str = "standard";
pub const COMFORTABLE: &str = "comfortable";
pub const DENSITIES: [&str; 3] = [COMPACT, STANDARD, COMFORTABLE];
pub const DENSITY_CLASSES: [&str; 2] = ["density-compact", "density-comfortable"];

pub fn density_class(density: &str) -> Option<&'static str> {
    match density {
        COMPACT => Some(DENSITY_CLASSES[0]),
        COMFORTABLE => Some(DENSITY_CLASSES[1]),
        _ => None,
    }
}

pub fn thumbnail_side(size: &str) -> i32 {
    match size {
        SMALL => SMALL_SIDE,
        LARGE => LARGE_SIDE,
        _ => MEDIUM_SIDE,
    }
}

pub fn thumbnail_column_width(side: i32) -> i32 {
    side + THUMBNAIL_COLUMN_MARGIN
}

pub fn next_size(size: &str, step: i32) -> &'static str {
    let position = SIZES
        .iter()
        .position(|candidate| *candidate == size)
        .unwrap_or(1);
    let moved = position
        .saturating_add_signed(step as isize)
        .min(SIZES.len() - 1);
    SIZES[moved]
}

pub struct ListLook {
    pub thumbnail_side: Cell<i32>,
    pub animates_on_hover: Cell<bool>,
}

impl Default for ListLook {
    fn default() -> Self {
        Self {
            thumbnail_side: Cell::new(MEDIUM_SIDE),
            animates_on_hover: Cell::new(true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LARGE, MEDIUM, SMALL, next_size, thumbnail_column_width, thumbnail_side};

    #[test]
    fn each_size_has_its_own_thumbnail_side() {
        assert_eq!(thumbnail_side(SMALL), 32);
        assert_eq!(thumbnail_side(MEDIUM), 48);
        assert_eq!(thumbnail_side(LARGE), 64);
        assert_eq!(thumbnail_side("something else"), 48);
    }

    #[test]
    fn each_size_has_its_own_mosaic_row_height() {
        assert_eq!(super::mosaic_row_height(SMALL), 64);
        assert_eq!(super::mosaic_row_height(MEDIUM), 112);
        assert_eq!(super::mosaic_row_height(LARGE), 176);
        assert_eq!(super::mosaic_row_height("something else"), 112);
    }

    #[test]
    fn the_thumbnail_column_leaves_room_around_the_picture() {
        assert!(thumbnail_column_width(64) > 64);
    }

    #[test]
    fn stepping_stops_at_both_ends() {
        assert_eq!(next_size(SMALL, 1), MEDIUM);
        assert_eq!(next_size(MEDIUM, 1), LARGE);
        assert_eq!(next_size(LARGE, 1), LARGE);
        assert_eq!(next_size(LARGE, -1), MEDIUM);
        assert_eq!(next_size(SMALL, -1), SMALL);
        assert_eq!(next_size("unknown", -1), SMALL);
    }
}
