pub const THUMBNAIL: &str = "thumbnail";
pub const NAME: &str = "name";
pub const TYPE: &str = "type";
pub const DIMENSIONS: &str = "dimensions";
pub const SIZE: &str = "size";
pub const ADDED: &str = "added";
pub const CREATED: &str = "created";
pub const MODIFIED: &str = "modified";
pub const TAGS: &str = "tags";
pub const COLLECTIONS: &str = "collections";
pub const FAVORITE: &str = "favorite";

pub const ALL: [&str; 11] = [
    THUMBNAIL,
    NAME,
    TYPE,
    DIMENSIONS,
    SIZE,
    ADDED,
    CREATED,
    MODIFIED,
    TAGS,
    COLLECTIONS,
    FAVORITE,
];
const HIDDEN_AT_START: [&str; 4] = [CREATED, MODIFIED, TAGS, COLLECTIONS];

const SMALLEST_WIDTH: i32 = 48;
const LARGEST_WIDTH: i32 = 1200;

pub type StoredLayout = Vec<(String, bool, i32)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnLayout {
    pub id: String,
    pub visible: bool,
    pub width: i32,
}

const DEFAULT_WIDTHS: [(&str, i32); 10] = [
    (TAGS, 220),
    (COLLECTIONS, 180),
    (NAME, 220),
    (TYPE, 80),
    (DIMENSIONS, 110),
    (SIZE, 90),
    (ADDED, 110),
    (CREATED, 110),
    (MODIFIED, 110),
    (FAVORITE, 80),
];

pub fn default_width(id: &str) -> i32 {
    DEFAULT_WIDTHS
        .iter()
        .find(|(column, _)| *column == id)
        .map_or(0, |(_, width)| *width)
}

pub fn can_be_hidden(id: &str) -> bool {
    id != NAME
}

pub fn can_be_resized(id: &str) -> bool {
    id != THUMBNAIL
}

pub fn defaults() -> Vec<ColumnLayout> {
    ALL.iter()
        .map(|id| ColumnLayout {
            id: (*id).to_owned(),
            visible: !HIDDEN_AT_START.contains(id),
            width: default_width(id),
        })
        .collect()
}

pub fn from_stored(stored: &[(String, bool, i32)]) -> Vec<ColumnLayout> {
    let mut layout = defaults();
    for (id, visible, width) in stored {
        let Some(column) = layout.iter_mut().find(|column| &column.id == id) else {
            continue;
        };
        column.visible = *visible || !can_be_hidden(id);
        if can_be_resized(id) {
            column.width = (*width).clamp(SMALLEST_WIDTH, LARGEST_WIDTH);
        }
    }
    layout
}

pub fn to_stored(layout: &[ColumnLayout]) -> StoredLayout {
    if layout == defaults() {
        return Vec::new();
    }
    layout
        .iter()
        .map(|column| (column.id.clone(), column.visible, column.width))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        ADDED, COLLECTIONS, ColumnLayout, NAME, TAGS, THUMBNAIL, TYPE, defaults, from_stored,
        to_stored,
    };

    fn stored(id: &str, visible: bool, width: i32) -> (String, bool, i32) {
        (id.to_owned(), visible, width)
    }

    fn column<'a>(layout: &'a [ColumnLayout], id: &str) -> &'a ColumnLayout {
        layout
            .iter()
            .find(|column| column.id == id)
            .expect("column")
    }

    #[test]
    fn nothing_stored_means_every_column_with_its_default_width() {
        let layout = from_stored(&[]);
        assert_eq!(layout, defaults());
        assert_eq!(layout.iter().filter(|column| column.visible).count(), 7);
        assert!(!column(&layout, TAGS).visible && !column(&layout, COLLECTIONS).visible);
        assert_eq!(column(&layout, NAME).width, 220);
    }

    #[test]
    fn a_stored_choice_is_applied_to_its_column_only() {
        let layout = from_stored(&[stored(TYPE, false, 100), stored(ADDED, true, 150)]);
        assert!(!column(&layout, TYPE).visible);
        assert_eq!(column(&layout, ADDED).width, 150);
        assert!(column(&layout, NAME).visible);
        assert_eq!(column(&layout, NAME).width, 220);
    }

    #[test]
    fn the_name_can_never_be_hidden_and_unknown_columns_are_ignored() {
        let layout = from_stored(&[stored(NAME, false, 300), stored("nonsense", false, 10)]);
        assert!(column(&layout, NAME).visible);
        assert_eq!(column(&layout, NAME).width, 300);
        assert_eq!(layout.len(), defaults().len());
    }

    #[test]
    fn absurd_widths_are_brought_back_into_range() {
        let layout = from_stored(&[stored(TYPE, true, -5), stored(ADDED, true, 99_999)]);
        assert_eq!(column(&layout, TYPE).width, 48);
        assert_eq!(column(&layout, ADDED).width, 1200);
    }

    #[test]
    fn the_thumbnail_column_keeps_its_own_width() {
        let layout = from_stored(&[stored(THUMBNAIL, true, 400)]);
        assert_eq!(column(&layout, THUMBNAIL).width, 0);
    }

    #[test]
    fn the_default_layout_is_stored_as_nothing_and_comes_back_identical() {
        assert!(to_stored(&defaults()).is_empty());
        let mut changed = defaults();
        changed[2].visible = false;
        let again = from_stored(&to_stored(&changed));
        assert_eq!(again, changed);
    }
}
