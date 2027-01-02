use pigoune_core::{CollectionPath, Tag};

use crate::collection_choice::PATH_SEPARATOR;
use crate::tag_input;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownPath {
    parents: Vec<String>,
    name: String,
}

impl ShownPath {
    pub fn alone(name: impl Into<String>) -> Self {
        Self {
            parents: Vec::new(),
            name: name.into(),
        }
    }

    pub fn of_collection(path: &CollectionPath) -> Self {
        let (name, parents) = path
            .names
            .split_last()
            .map_or_else(Default::default, |(name, parents)| {
                (name.clone(), parents.to_vec())
            });
        Self { parents, name }
    }

    pub fn of_tag(all: &[Tag], tag: &Tag) -> Self {
        Self {
            parents: tag_input::ancestors_of(all, tag)
                .into_iter()
                .map(str::to_owned)
                .collect(),
            name: tag.name.clone(),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn parents(&self) -> Option<String> {
        (!self.parents.is_empty()).then(|| self.parents.join(PATH_SEPARATOR))
    }

    pub fn full(&self) -> String {
        self.parents().map_or_else(
            || self.name.clone(),
            |parents| format!("{parents}{PATH_SEPARATOR}{}", self.name),
        )
    }
}

#[cfg(test)]
mod tests {
    use pigoune_core::{CollectionId, CollectionPath, Tag, TagId};

    use super::ShownPath;

    fn collection(names: &[&str]) -> CollectionPath {
        CollectionPath {
            id: CollectionId::parse("00000000-0000-7000-8000-000000000001").expect("id"),
            names: names.iter().map(|name| (*name).to_owned()).collect(),
        }
    }

    #[test]
    fn a_collection_shows_its_name_apart_from_its_parents() {
        let deep = ShownPath::of_collection(&collection(&["Clients", "Nova", "Logos › 2026"]));
        assert_eq!(deep.name(), "Logos › 2026");
        assert_eq!(deep.parents().as_deref(), Some("Clients › Nova"));
        assert_eq!(deep.full(), "Clients › Nova › Logos › 2026");

        let top = ShownPath::of_collection(&collection(&["Clients"]));
        assert_eq!((top.name(), top.parents()), ("Clients", None));
        assert_eq!(top.full(), "Clients");
    }

    #[test]
    fn a_tag_shows_its_name_apart_from_its_parents() {
        let id = |number: u8| {
            TagId::parse(&format!("00000000-0000-7000-8000-{number:012}")).expect("id")
        };
        let all = [
            Tag {
                id: id(1),
                name: "sujet".to_owned(),
                parent: None,
            },
            Tag {
                id: id(2),
                name: "chat".to_owned(),
                parent: Some(id(1)),
            },
        ];
        let path = ShownPath::of_tag(&all, &all[1]);
        assert_eq!(path.name(), "chat");
        assert_eq!(path.parents().as_deref(), Some("sujet"));
        assert_eq!(path.full(), "sujet › chat");
    }
}
