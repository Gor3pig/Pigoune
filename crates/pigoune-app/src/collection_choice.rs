use pigoune_core::{
    Collection, CollectionId, CollectionPath, comparable, is_the_same_collection_name,
};

pub const PATH_SEPARATOR: &str = " › ";
const MOST_RECENT: usize = 3;

pub fn path_label(path: &CollectionPath) -> String {
    path.names.join(PATH_SEPARATOR)
}

pub fn choices<'a>(
    all: &'a [CollectionPath],
    typed: &str,
    held_by_all: &[CollectionId],
) -> Vec<&'a CollectionPath> {
    let typed = comparable(typed.trim());
    all.iter()
        .filter(|path| !held_by_all.contains(&path.id))
        .filter(|path| comparable(&path_label(path)).contains(&typed))
        .collect()
}

pub fn recent_ahead<'a>(
    found: Vec<&'a CollectionPath>,
    recent: &[CollectionId],
    typed: &str,
) -> (Vec<&'a CollectionPath>, Vec<&'a CollectionPath>) {
    let typed = typed.trim();
    let is_named = |path: &&CollectionPath| {
        let name = path.names.last();
        name.is_some_and(|name| is_the_same_collection_name(name, typed))
    };
    let used: Vec<&CollectionPath> = recent
        .iter()
        .filter_map(|id| found.iter().find(|path| path.id == *id).copied())
        .collect();
    let (mut ahead, others): (Vec<_>, Vec<_>) = used.into_iter().partition(is_named);
    let named = found
        .iter()
        .copied()
        .filter(is_named)
        .filter(|path| !recent.contains(&path.id));
    ahead.extend(named);
    ahead.extend(others);
    let listed = found
        .into_iter()
        .filter(|path| !ahead.iter().any(|first| first.id == path.id))
        .collect();
    (ahead, listed)
}

pub fn remember(recent: &mut Vec<CollectionId>, used: CollectionId) {
    recent.retain(|known| *known != used);
    recent.insert(0, used);
    recent.truncate(MOST_RECENT);
}

pub fn name_to_create<'a>(all: &[CollectionPath], typed: &'a str) -> Option<&'a str> {
    let typed = typed.trim();
    let is_taken = all.iter().any(
        |path| matches!(path.names.as_slice(), [name] if is_the_same_collection_name(name, typed)),
    );
    (!typed.is_empty() && !is_taken).then_some(typed)
}

pub fn unavailable_destinations(
    collections: &[Collection],
    moving: CollectionId,
) -> Vec<CollectionId> {
    let mut unavailable = vec![moving];
    let mut index = 0;
    while index < unavailable.len() {
        let parent = unavailable[index];
        unavailable.extend(
            collections
                .iter()
                .filter(|collection| collection.parent == Some(parent))
                .map(|collection| collection.id),
        );
        index += 1;
    }
    unavailable.extend(
        collections
            .iter()
            .find(|collection| collection.id == moving)
            .and_then(|collection| collection.parent),
    );
    unavailable
}

#[cfg(test)]
mod tests {
    use pigoune_core::{Collection, CollectionId, CollectionLook, CollectionPath};

    use super::{
        choices, name_to_create, path_label, recent_ahead, remember, unavailable_destinations,
    };

    fn id(number: u8) -> CollectionId {
        CollectionId::parse(&format!("00000000-0000-7000-8000-{number:012}")).expect("id")
    }

    fn collection(number: u8, parent: Option<u8>) -> Collection {
        Collection {
            id: id(number),
            name: format!("Collection {number}"),
            parent: parent.map(id),
            position: 0,
            created_at_unix_ms: 0,
            look: CollectionLook::default(),
            skip_duplicates: false,
        }
    }

    #[test]
    fn a_collection_cannot_go_into_itself_its_descendants_or_its_own_parent() {
        let all = [
            collection(1, None),
            collection(2, Some(1)),
            collection(3, Some(2)),
            collection(4, Some(2)),
            collection(5, None),
        ];
        let unavailable = unavailable_destinations(&all, id(2));
        for blocked in [1, 2, 3, 4] {
            assert!(unavailable.contains(&id(blocked)), "{blocked}");
        }
        assert!(!unavailable.contains(&id(5)));
    }

    #[test]
    fn a_top_level_collection_blocks_only_itself_and_what_it_holds() {
        let all = [
            collection(1, None),
            collection(2, Some(1)),
            collection(3, None),
        ];
        let unavailable = unavailable_destinations(&all, id(1));
        assert!(unavailable.contains(&id(1)) && unavailable.contains(&id(2)));
        assert!(!unavailable.contains(&id(3)));
    }

    fn path(number: u8, names: &[&str]) -> CollectionPath {
        CollectionPath {
            id: CollectionId::parse(&format!("00000000-0000-7000-8000-{number:012}")).expect("id"),
            names: names.iter().map(|name| (*name).to_owned()).collect(),
        }
    }

    #[test]
    fn a_path_reads_from_the_root() {
        assert_eq!(path_label(&path(1, &["Marques", "Tech"])), "Marques › Tech");
        assert_eq!(path_label(&path(2, &["Icônes"])), "Icônes");
    }

    #[test]
    fn choices_match_any_part_of_the_path_and_skip_full_collections() {
        let all = [
            path(1, &["Icônes"]),
            path(2, &["Marques"]),
            path(3, &["Marques", "Tech"]),
        ];
        let labels =
            |found: Vec<&CollectionPath>| found.into_iter().map(path_label).collect::<Vec<_>>();
        assert_eq!(
            labels(choices(&all, "", &[])),
            ["Icônes", "Marques", "Marques › Tech"]
        );
        assert_eq!(
            labels(choices(&all, " MARQ ", &[])),
            ["Marques", "Marques › Tech"]
        );
        assert_eq!(labels(choices(&all, "tech", &[])), ["Marques › Tech"]);
        assert_eq!(
            labels(choices(&all, "", &[all[1].id])),
            ["Icônes", "Marques › Tech"]
        );
    }

    #[test]
    fn a_collection_named_in_full_comes_before_the_recent_ones() {
        let all = [
            path(1, &["Art"]),
            path(2, &["Départ"]),
            path(3, &["Voyages", "art"]),
        ];
        let labels =
            |found: Vec<&CollectionPath>| found.into_iter().map(path_label).collect::<Vec<_>>();
        let (ahead, listed) = recent_ahead(choices(&all, "Art ", &[]), &[id(2)], "Art ");
        assert_eq!(labels(ahead), ["Art", "Voyages › art", "Départ"]);
        assert!(listed.is_empty());
        let (ahead, listed) = recent_ahead(choices(&all, "ar", &[]), &[id(2)], "ar");
        assert_eq!(labels(ahead), ["Départ"]);
        assert_eq!(labels(listed), ["Art", "Voyages › art"]);
    }

    #[test]
    fn the_last_three_collections_used_come_first_and_only_once() {
        let all = [
            path(1, &["Icônes"]),
            path(2, &["Marques"]),
            path(3, &["Papiers"]),
            path(4, &["Voyages"]),
        ];
        let mut recent = Vec::new();
        for used in [4, 1, 2, 4, 3] {
            remember(&mut recent, id(used));
        }
        assert_eq!(recent, [id(3), id(4), id(2)]);

        let labels =
            |found: Vec<&CollectionPath>| found.into_iter().map(path_label).collect::<Vec<_>>();
        let (ahead, listed) = recent_ahead(choices(&all, "", &[id(4)]), &recent, "");
        assert_eq!(labels(ahead), ["Papiers", "Marques"]);
        assert_eq!(labels(listed), ["Icônes"]);
        let (ahead, listed) = recent_ahead(choices(&all, "ic", &[]), &recent, "ic");
        assert!(ahead.is_empty());
        assert_eq!(labels(listed), ["Icônes"]);
    }

    #[test]
    fn a_name_already_at_the_top_is_never_offered_again() {
        let all = [path(1, &["Icônes"]), path(2, &["Marques", "Tech"])];
        assert_eq!(name_to_create(&all, "  "), None);
        assert_eq!(name_to_create(&all, "ICÔNES "), None);
        assert_eq!(name_to_create(&all, " icône"), Some("icône"));
        assert_eq!(name_to_create(&all, "Tech"), Some("Tech"));
    }

    #[test]
    fn choices_ignore_accents_and_ligatures() {
        let all = [path(1, &["Icônes"]), path(2, &["Cœurs"])];
        let labels =
            |found: Vec<&CollectionPath>| found.into_iter().map(path_label).collect::<Vec<_>>();
        assert_eq!(labels(choices(&all, "icones", &[])), ["Icônes"]);
        assert_eq!(labels(choices(&all, "coeurs", &[])), ["Cœurs"]);
    }
}
