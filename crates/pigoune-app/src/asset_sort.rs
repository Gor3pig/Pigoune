use std::cmp::Ordering;

use pigoune_core::{Asset, AssetFormat};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortCriterion {
    #[default]
    Added,
    Name,
    Type,
    Dimensions,
    Size,
    Created,
    Modified,
    Tags,
    Collections,
    Favorite,
}

impl SortCriterion {
    pub fn from_setting(value: &str) -> Self {
        match value {
            "name" => Self::Name,
            "type" => Self::Type,
            "dimensions" => Self::Dimensions,
            "size" => Self::Size,
            "created" => Self::Created,
            "modified" => Self::Modified,
            "tags" => Self::Tags,
            "collections" => Self::Collections,
            "favorite" => Self::Favorite,
            _ => Self::Added,
        }
    }
}

impl SortCriterion {
    pub fn setting_value(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Name => "name",
            Self::Type => "type",
            Self::Dimensions => "dimensions",
            Self::Size => "size",
            Self::Created => "created",
            Self::Modified => "modified",
            Self::Tags => "tags",
            Self::Collections => "collections",
            Self::Favorite => "favorite",
        }
    }

    fn natural_direction_is_descending(self) -> bool {
        matches!(
            self,
            Self::Added
                | Self::Dimensions
                | Self::Size
                | Self::Created
                | Self::Modified
                | Self::Favorite
        )
    }

    pub fn is_shown_descending(self, reversed: bool) -> bool {
        self.natural_direction_is_descending() != reversed
    }

    pub fn is_reversed_when_shown(self, descending: bool) -> bool {
        self.natural_direction_is_descending() != descending
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SortOrder {
    pub criterion: SortCriterion,
    pub reversed: bool,
}

impl SortOrder {
    pub fn compare<Key: Ord + ?Sized>(
        self,
        first: &SortedAsset<Key>,
        second: &SortedAsset<Key>,
    ) -> Ordering {
        if let Some(unknown_last) = self.unknown_last(first, second) {
            return unknown_last;
        }
        let natural = match self.criterion {
            SortCriterion::Added => Ordering::Equal,
            SortCriterion::Name => first.name_key.cmp(second.name_key),
            SortCriterion::Type => {
                format_rank(first.asset.format).cmp(&format_rank(second.asset.format))
            }
            SortCriterion::Dimensions => area(second.asset).cmp(&area(first.asset)),
            SortCriterion::Size => second.asset.byte_size.cmp(&first.asset.byte_size),
            SortCriterion::Created => second
                .asset
                .file_created_at_unix_ms
                .cmp(&first.asset.file_created_at_unix_ms),
            SortCriterion::Modified => second
                .asset
                .file_modified_at_unix_ms
                .cmp(&first.asset.file_modified_at_unix_ms),
            SortCriterion::Tags => first.tags.cmp(&second.tags),
            SortCriterion::Collections => first.collections.cmp(&second.collections),
            SortCriterion::Favorite => second.favorite.cmp(&first.favorite),
        };
        let ordering = natural.then_with(|| newest_first(first.asset, second.asset));
        if self.reversed {
            ordering.reverse()
        } else {
            ordering
        }
    }
}

impl SortOrder {
    fn unknown_last<Key: Ord + ?Sized>(
        self,
        first: &SortedAsset<Key>,
        second: &SortedAsset<Key>,
    ) -> Option<Ordering> {
        let is_known = |asset: &SortedAsset<Key>| match self.criterion {
            SortCriterion::Created => Some(asset.asset.file_created_at_unix_ms.is_some()),
            SortCriterion::Modified => Some(asset.asset.file_modified_at_unix_ms.is_some()),
            SortCriterion::Tags => Some(asset.tags.is_some()),
            SortCriterion::Collections => Some(asset.collections.is_some()),
            _ => None,
        };
        match (is_known(first)?, is_known(second)?) {
            (false, true) => Some(Ordering::Greater),
            (true, false) => Some(Ordering::Less),
            _ => None,
        }
    }
}

pub struct SortedAsset<'a, Key: Ord + ?Sized> {
    pub asset: &'a Asset,
    pub name_key: &'a Key,
    pub favorite: bool,
    pub tags: Option<&'a Key>,
    pub collections: Option<&'a Key>,
}

fn newest_first(first: &Asset, second: &Asset) -> Ordering {
    second
        .added_at_unix_ms
        .cmp(&first.added_at_unix_ms)
        .then_with(|| second.id.cmp(&first.id))
}

fn area(asset: &Asset) -> u64 {
    asset.dimensions.map_or(0, |dimensions| {
        u64::from(dimensions.width()) * u64::from(dimensions.height())
    })
}

fn format_rank(format: AssetFormat) -> usize {
    AssetFormat::ALL
        .iter()
        .position(|candidate| *candidate == format)
        .unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use pigoune_core::{Asset, AssetFormat, AssetId, Dimensions};

    use super::{SortCriterion, SortOrder, SortedAsset};

    fn asset(name: &str, format: AssetFormat, side: u32, byte_size: u64, added: i64) -> Asset {
        Asset {
            id: AssetId::parse(&format!("00000000-0000-7000-8000-{added:012}")).expect("valid id"),
            display_name: name.to_owned(),
            original_file_name: name.to_owned(),
            stored_path: name.into(),
            format,
            dimensions: Dimensions::new(side, side),
            byte_size,
            content_hash: String::new(),
            is_animated: false,
            embedded_sizes: Vec::new(),
            added_at_unix_ms: added,
            file_created_at_unix_ms: None,
            file_modified_at_unix_ms: None,
            trashed_at_unix_ms: None,
            is_favorite: false,
            note: String::new(),
            source_url: String::new(),
            license: String::new(),
            author: String::new(),
            colors: Vec::new(),
        }
    }

    fn sorted_names(assets: &[Asset], keys: &[&str], order: SortOrder) -> Vec<String> {
        let mut entries: Vec<SortedAsset<str>> = assets
            .iter()
            .zip(keys)
            .map(|(asset, name_key)| SortedAsset {
                asset,
                name_key: *name_key,
                favorite: asset.is_favorite,
                tags: None,
                collections: None,
            })
            .collect();
        entries.sort_by(|first, second| order.compare(first, second));
        entries
            .iter()
            .map(|entry| entry.asset.display_name.clone())
            .collect()
    }

    #[test]
    fn the_arrow_of_a_header_tells_the_real_direction_and_comes_back() {
        for criterion in [
            SortCriterion::Added,
            SortCriterion::Name,
            SortCriterion::Type,
            SortCriterion::Dimensions,
            SortCriterion::Size,
            SortCriterion::Created,
            SortCriterion::Modified,
            SortCriterion::Tags,
            SortCriterion::Collections,
            SortCriterion::Favorite,
        ] {
            for reversed in [false, true] {
                let descending = criterion.is_shown_descending(reversed);
                assert_eq!(criterion.is_reversed_when_shown(descending), reversed);
            }
            assert_eq!(
                SortCriterion::from_setting(criterion.setting_value()),
                criterion
            );
        }
        assert!(SortCriterion::Added.is_shown_descending(false));
        assert!(!SortCriterion::Name.is_shown_descending(false));
        assert!(SortCriterion::Size.is_shown_descending(false));
        assert!(!SortCriterion::Size.is_shown_descending(true));
    }

    #[test]
    fn the_shown_direction_matches_the_order_of_the_rows() {
        let assets = samples();
        let keys = ["b", "a", "c"];
        for (criterion, descending, expected) in [
            (SortCriterion::Name, false, ["a", "b", "c"]),
            (SortCriterion::Name, true, ["c", "b", "a"]),
            (SortCriterion::Size, true, ["b", "c", "a"]),
            (SortCriterion::Size, false, ["a", "c", "b"]),
            (SortCriterion::Dimensions, true, ["c", "b", "a"]),
        ] {
            let reversed = criterion.is_reversed_when_shown(descending);
            assert_eq!(
                sorted_names(&assets, &keys, order(criterion, reversed)),
                expected,
                "{criterion:?} descending={descending}"
            );
        }
    }

    fn samples() -> Vec<Asset> {
        vec![
            asset("b", AssetFormat::Png, 64, 300, 1),
            asset("a", AssetFormat::Svg, 16, 100, 2),
            asset("c", AssetFormat::Gif, 256, 200, 3),
        ]
    }

    fn order(criterion: SortCriterion, reversed: bool) -> SortOrder {
        SortOrder {
            criterion,
            reversed,
        }
    }

    #[test]
    fn every_criterion_has_its_natural_direction() {
        let assets = samples();
        let keys = ["b", "a", "c"];
        let by = |criterion| sorted_names(&assets, &keys, order(criterion, false));
        assert_eq!(by(SortCriterion::Added), ["c", "a", "b"]);
        assert_eq!(by(SortCriterion::Name), ["a", "b", "c"]);
        assert_eq!(by(SortCriterion::Type), ["a", "b", "c"]);
        assert_eq!(by(SortCriterion::Dimensions), ["c", "b", "a"]);
        assert_eq!(by(SortCriterion::Size), ["b", "c", "a"]);
    }

    #[test]
    fn the_reverse_order_flips_the_natural_direction() {
        let assets = samples();
        let keys = ["b", "a", "c"];
        assert_eq!(
            sorted_names(&assets, &keys, order(SortCriterion::Name, true)),
            ["c", "b", "a"]
        );
        assert_eq!(
            sorted_names(&assets, &keys, order(SortCriterion::Added, true)),
            ["b", "a", "c"]
        );
    }

    #[test]
    fn ties_are_broken_by_newest_first() {
        let assets = vec![
            asset("old", AssetFormat::Png, 64, 100, 1),
            asset("new", AssetFormat::Png, 64, 100, 2),
        ];
        let keys = ["same", "same"];
        assert_eq!(
            sorted_names(&assets, &keys, order(SortCriterion::Type, false)),
            ["new", "old"]
        );
    }

    #[test]
    fn numbers_inside_names_are_compared_by_value() {
        let names = ["logo 10", "logo 2", "logo 1"];
        let assets: Vec<Asset> = names
            .iter()
            .zip(1..)
            .map(|(name, added)| asset(name, AssetFormat::Png, 64, 100, added))
            .collect();
        let keys: Vec<gtk::glib::FilenameCollationKey> = names
            .iter()
            .map(gtk::glib::FilenameCollationKey::from)
            .collect();
        let mut entries: Vec<SortedAsset<gtk::glib::FilenameCollationKey>> = assets
            .iter()
            .zip(&keys)
            .map(|(asset, name_key)| SortedAsset {
                asset,
                name_key,
                favorite: asset.is_favorite,
                tags: None,
                collections: None,
            })
            .collect();
        entries.sort_by(|first, second| order(SortCriterion::Name, false).compare(first, second));
        let sorted: Vec<&str> = entries
            .iter()
            .map(|entry| entry.asset.display_name.as_str())
            .collect();
        assert_eq!(sorted, ["logo 1", "logo 2", "logo 10"]);
    }

    #[test]
    fn unknown_settings_fall_back_to_the_date_added() {
        assert_eq!(SortCriterion::from_setting("bogus"), SortCriterion::Added);
        assert_eq!(SortCriterion::from_setting("size"), SortCriterion::Size);
    }

    fn dated(name: &str, added: i64, created: Option<i64>, modified: Option<i64>) -> Asset {
        Asset {
            file_created_at_unix_ms: created,
            file_modified_at_unix_ms: modified,
            ..asset(name, AssetFormat::Png, 64, 100, added)
        }
    }

    #[test]
    fn file_dates_sort_newest_first_and_unknown_dates_stay_last_in_both_directions() {
        let assets = vec![
            dated("old", 1, Some(100), Some(900)),
            dated("unknown", 2, None, None),
            dated("new", 3, Some(300), Some(700)),
            dated("middle", 4, Some(200), Some(800)),
        ];
        let keys = ["a", "b", "c", "d"];
        let by = |criterion, reversed| sorted_names(&assets, &keys, order(criterion, reversed));
        assert_eq!(
            by(SortCriterion::Created, false),
            ["new", "middle", "old", "unknown"]
        );
        assert_eq!(
            by(SortCriterion::Created, true),
            ["old", "middle", "new", "unknown"]
        );
        assert_eq!(
            by(SortCriterion::Modified, false),
            ["old", "middle", "new", "unknown"]
        );
        assert_eq!(
            by(SortCriterion::Modified, true),
            ["new", "middle", "old", "unknown"]
        );
    }

    #[test]
    fn two_unknown_dates_fall_back_to_newest_added_first() {
        let assets = vec![
            dated("first", 1, None, None),
            dated("second", 2, None, None),
        ];
        assert_eq!(
            sorted_names(&assets, &["a", "b"], order(SortCriterion::Created, false)),
            ["second", "first"]
        );
    }

    struct Labelled {
        asset: Asset,
        tags: Option<&'static str>,
        collections: Option<&'static str>,
    }

    fn labelled(name: &str, added: i64, tags: Option<&'static str>, favorite: bool) -> Labelled {
        Labelled {
            asset: Asset {
                is_favorite: favorite,
                ..asset(name, AssetFormat::Png, 64, 100, added)
            },
            tags,
            collections: tags,
        }
    }

    fn sorted_by_labels(
        items: &[Labelled],
        criterion: SortCriterion,
        reversed: bool,
    ) -> Vec<String> {
        let mut entries: Vec<SortedAsset<str>> = items
            .iter()
            .map(|item| SortedAsset {
                asset: &item.asset,
                name_key: "",
                favorite: item.asset.is_favorite,
                tags: item.tags,
                collections: item.collections,
            })
            .collect();
        entries.sort_by(|first, second| order(criterion, reversed).compare(first, second));
        entries
            .iter()
            .map(|entry| entry.asset.display_name.clone())
            .collect()
    }

    fn labelled_samples() -> Vec<Labelled> {
        vec![
            labelled("none", 1, None, false),
            labelled("zebra", 2, Some("zebra"), true),
            labelled("apple", 3, Some("apple"), false),
            labelled("mango", 4, Some("mango"), false),
        ]
    }

    #[test]
    fn tags_and_collections_sort_alphabetically_with_the_unlabelled_last_both_ways() {
        let items = labelled_samples();
        for criterion in [SortCriterion::Tags, SortCriterion::Collections] {
            assert_eq!(
                sorted_by_labels(&items, criterion, false),
                ["apple", "mango", "zebra", "none"]
            );
            assert_eq!(
                sorted_by_labels(&items, criterion, true),
                ["zebra", "mango", "apple", "none"]
            );
        }
    }

    #[test]
    fn favorites_come_first_and_the_reverse_puts_them_last() {
        let items = labelled_samples();
        assert_eq!(
            sorted_by_labels(&items, SortCriterion::Favorite, false),
            ["zebra", "mango", "apple", "none"]
        );
        assert_eq!(
            sorted_by_labels(&items, SortCriterion::Favorite, true),
            ["none", "apple", "mango", "zebra"]
        );
    }
}
