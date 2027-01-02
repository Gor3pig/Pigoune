use adw::prelude::*;
use gettextrs::gettext;
use pigoune_core::{AssetView, CollectionPath, SmartCollection, Tag, comparable};

use crate::choice_dialog::{self, COLLECTION_ICON, Choice, Rank, TAG_ICON, Wording};
use crate::shown_path::ShownPath;

const SMART_COLLECTION_ICON: &str = "media-playlist-shuffle-symbolic";
const TAG_SIGN: char = '#';

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    view: AssetView,
    path: ShownPath,
    name: String,
}

pub fn places(
    collections: &[CollectionPath],
    smart_collections: &[SmartCollection],
    tags: &[Tag],
) -> Vec<Place> {
    let mut named_tags: Vec<Place> = tags
        .iter()
        .map(|tag| Place {
            view: AssetView::Tag(tag.id),
            path: ShownPath::of_tag(tags, tag),
            name: comparable(&tag.name),
        })
        .collect();
    named_tags.sort_by_cached_key(|place| comparable(&place.path.full()));
    collections
        .iter()
        .map(|collection| {
            let path = ShownPath::of_collection(collection);
            Place {
                view: AssetView::Collection(collection.id),
                name: comparable(path.name()),
                path,
            }
        })
        .chain(smart_collections.iter().map(|collection| Place {
            view: AssetView::Smart(collection.id),
            path: ShownPath::alone(&collection.name),
            name: comparable(&collection.name),
        }))
        .chain(named_tags)
        .collect()
}

pub fn matching<'a>(all: &'a [Place], typed: &str) -> Vec<&'a Place> {
    let typed = typed.trim();
    let (only_tags, wanted) = typed
        .strip_prefix(TAG_SIGN)
        .map_or((false, typed), |name| (true, name));
    let wanted = comparable(wanted.trim());
    let mut found: Vec<&Place> = all
        .iter()
        .filter(|place| !only_tags || matches!(place.view, AssetView::Tag(_)))
        .filter(|place| comparable(&place.path.full()).contains(&wanted))
        .collect();
    found.sort_by_key(|place| {
        (
            place.name != wanted,
            !place.name.starts_with(wanted.as_str()),
        )
    });
    found
}

pub fn present(
    parent: &impl IsA<gtk::Widget>,
    all: Vec<Place>,
    on_chosen: impl Fn(AssetView) + 'static,
) {
    let wording = Wording {
        title: gettext("Go To"),
        placeholder: gettext("Search a Collection or a Tag"),
        nothing_found: gettext("No collection or tag found"),
    };
    choice_dialog::present(
        parent,
        &wording,
        move |typed| {
            matching(&all, typed)
                .into_iter()
                .map(|place| Choice {
                    path: place.path.clone(),
                    icon: icon_of(place.view),
                    rank: Rank::Listed,
                    value: place.view,
                })
                .collect()
        },
        on_chosen,
    );
}

fn icon_of(view: AssetView) -> &'static str {
    match view {
        AssetView::Tag(_) => TAG_ICON,
        AssetView::Smart(_) => SMART_COLLECTION_ICON,
        _ => COLLECTION_ICON,
    }
}

#[cfg(test)]
mod tests {
    use pigoune_core::{CollectionId, CollectionPath, Tag, TagId};

    use super::{Place, matching, places};

    fn collection(number: u8, names: &[&str]) -> CollectionPath {
        CollectionPath {
            id: CollectionId::parse(&format!("00000000-0000-7000-8000-{number:012}")).expect("id"),
            names: names.iter().map(|name| (*name).to_owned()).collect(),
        }
    }

    fn tag(number: u8, name: &str, parent: Option<u8>) -> Tag {
        let id = |number: u8| {
            TagId::parse(&format!("00000000-0000-7000-8000-{number:012}")).expect("id")
        };
        Tag {
            id: id(number),
            name: name.to_owned(),
            parent: parent.map(id),
        }
    }

    fn labels(found: Vec<&Place>) -> Vec<String> {
        found.into_iter().map(|place| place.path.full()).collect()
    }

    fn library() -> Vec<Place> {
        places(
            &[
                collection(1, &["Archives"]),
                collection(2, &["Archives", "Chats"]),
                collection(3, &["Chats"]),
            ],
            &[],
            &[tag(1, "sujet", None), tag(2, "chat", Some(1))],
        )
    }

    #[test]
    fn the_places_whose_own_name_matches_best_come_first() {
        let all = library();
        assert_eq!(all.len(), 5);
        assert_eq!(labels(matching(&all, "")).len(), 5);
        assert_eq!(
            labels(matching(&all, "CHAT")),
            ["sujet › chat", "Archives › Chats", "Chats"]
        );
        assert_eq!(
            labels(matching(&all, "arch")),
            ["Archives", "Archives › Chats"]
        );
    }

    #[test]
    fn a_hash_sign_keeps_only_the_tags() {
        let all = library();
        assert_eq!(labels(matching(&all, "#")), ["sujet", "sujet › chat"]);
        assert_eq!(labels(matching(&all, "#chat")), ["sujet › chat"]);
        assert!(matching(&all, "#archives").is_empty());
    }
}
