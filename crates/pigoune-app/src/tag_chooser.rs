use adw::prelude::*;
use gettextrs::gettext;
use pigoune_core::{Tag, TagId, comparable};

use crate::choice_dialog::{self, Choice, Rank, TAG_ICON, Wording};
use crate::shown_path::ShownPath;
use crate::tag_tree;

pub struct TagChoice {
    pub id: Option<TagId>,
    pub path: ShownPath,
}

pub fn destinations(
    all: &[Tag],
    moving: TagId,
    top_level_label: Option<&str>,
    leave_current_parent: bool,
) -> Vec<TagChoice> {
    let excluded = tag_tree::descendants(all, moving);
    let current_parent = all
        .iter()
        .find(|tag| tag.id == moving)
        .and_then(|tag| tag.parent);
    let mut choices = Vec::new();
    if let (Some(label), Some(_)) = (top_level_label, current_parent) {
        choices.push(TagChoice {
            id: None,
            path: ShownPath::alone(label),
        });
    }
    let mut named: Vec<TagChoice> = all
        .iter()
        .filter(|tag| !excluded.contains(&tag.id))
        .filter(|tag| !(leave_current_parent && Some(tag.id) == current_parent))
        .map(|tag| TagChoice {
            id: Some(tag.id),
            path: ShownPath::of_tag(all, tag),
        })
        .collect();
    named.sort_by_cached_key(|choice| comparable(&choice.path.full()));
    choices.extend(named);
    choices
}

pub fn matching<'a>(all: &'a [TagChoice], typed: &str) -> Vec<&'a TagChoice> {
    let typed = comparable(typed.trim());
    all.iter()
        .filter(|choice| comparable(&choice.path.full()).contains(&typed))
        .collect()
}

pub fn present(
    parent: &impl IsA<gtk::Widget>,
    title: &str,
    all: Vec<TagChoice>,
    on_chosen: impl Fn(Option<TagId>) + 'static,
) {
    let wording = Wording {
        title: title.to_owned(),
        placeholder: gettext("Search a Tag"),
        nothing_found: gettext("No tag found"),
    };
    choice_dialog::present(
        parent,
        &wording,
        move |typed| {
            matching(&all, typed)
                .into_iter()
                .map(|choice| Choice {
                    path: choice.path.clone(),
                    icon: TAG_ICON,
                    rank: Rank::Listed,
                    value: choice.id,
                })
                .collect()
        },
        on_chosen,
    );
}

#[cfg(test)]
mod tests {
    use pigoune_core::{Tag, TagId};

    use super::{ShownPath, TagChoice, destinations, matching};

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

    fn choice(label: &str) -> TagChoice {
        TagChoice {
            id: None,
            path: ShownPath::alone(label),
        }
    }

    #[test]
    fn choices_match_any_part_of_the_path_without_accents_or_case() {
        let all = [
            choice("Sujet"),
            choice("Sujet › Animaux"),
            choice("Sujet › Animaux › chèvre"),
            choice("Style"),
        ];
        let labels = |found: Vec<&TagChoice>| {
            found
                .into_iter()
                .map(|choice| choice.path.full())
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(matching(&all, "")).len(), 4);
        assert_eq!(
            labels(matching(&all, "CHEVRE")),
            ["Sujet › Animaux › chèvre"]
        );
        assert_eq!(labels(matching(&all, "animaux")).len(), 2);
    }

    #[test]
    fn a_tag_can_go_anywhere_but_into_itself_or_below_itself_or_where_it_already_is() {
        let all = [
            tag(1, "Sujet", None),
            tag(2, "Animaux", Some(1)),
            tag(3, "chèvre", Some(2)),
            tag(4, "Style", None),
        ];
        let moving = all[1].id;
        let labels = |found: Vec<TagChoice>| {
            found
                .into_iter()
                .map(|choice| choice.path.full())
                .collect::<Vec<_>>()
        };

        assert_eq!(
            labels(destinations(&all, moving, Some("Top Level"), true)),
            ["Top Level", "Style"]
        );
        assert_eq!(
            labels(destinations(&all, moving, None, false)),
            ["Style", "Sujet"]
        );
        assert_eq!(
            labels(destinations(&all, all[0].id, Some("Top Level"), true)),
            ["Style"]
        );
    }
}
