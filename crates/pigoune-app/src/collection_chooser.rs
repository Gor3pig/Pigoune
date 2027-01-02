use adw::prelude::*;
use gettextrs::gettext;
use pigoune_core::{CollectionId, CollectionPath, comparable};

use crate::choice_dialog::{self, COLLECTION_ICON, Choice, Rank, Wording};
use crate::collection_choice;
use crate::shown_path::ShownPath;

const CREATE_ICON: &str = "list-add-symbolic";

#[derive(Default)]
pub struct Offer {
    pub title: String,
    pub all: Vec<CollectionPath>,
    pub left_out: Vec<CollectionId>,
    pub recent: Vec<CollectionId>,
    pub top_level: Option<String>,
    pub can_create: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chosen {
    TopLevel,
    Existing(CollectionId),
    New(String),
}

pub fn present(parent: &impl IsA<gtk::Widget>, offer: Offer, on_chosen: impl Fn(Chosen) + 'static) {
    let nothing_found = if !offer.all.is_empty() || offer.top_level.is_some() {
        gettext("No collection found")
    } else if offer.can_create {
        gettext("No collections yet. Type a name to create one.")
    } else {
        gettext("No collections yet. Create one with the “+” button in the sidebar.")
    };
    let wording = Wording {
        title: offer.title.clone(),
        placeholder: gettext("Search a Collection"),
        nothing_found,
    };
    choice_dialog::present(
        parent,
        &wording,
        move |typed| choices(&offer, typed),
        on_chosen,
    );
}

fn choices(offer: &Offer, typed: &str) -> Vec<Choice<Chosen>> {
    let found = collection_choice::choices(&offer.all, typed, &offer.left_out);
    let (ahead, listed) = collection_choice::recent_ahead(found, &offer.recent, typed);
    let wanted = comparable(typed.trim());
    let top_level = offer
        .top_level
        .iter()
        .filter(|label| comparable(label).contains(&wanted))
        .map(|label| Choice {
            path: ShownPath::alone(label),
            icon: COLLECTION_ICON,
            rank: Rank::Listed,
            value: Chosen::TopLevel,
        });
    let existing = |rank: Rank| {
        move |path: &CollectionPath| Choice {
            path: ShownPath::of_collection(path),
            icon: COLLECTION_ICON,
            rank,
            value: Chosen::Existing(path.id),
        }
    };
    let new = offer
        .can_create
        .then(|| collection_choice::name_to_create(&offer.all, typed))
        .flatten()
        .map(|name| Choice {
            path: ShownPath::alone(gettext("Create “{name}”").replace("{name}", name)),
            icon: CREATE_ICON,
            rank: Rank::OnlyOnPurpose,
            value: Chosen::New(name.to_owned()),
        });
    ahead
        .into_iter()
        .map(existing(Rank::Ahead))
        .chain(top_level)
        .chain(listed.into_iter().map(existing(Rank::Listed)))
        .chain(new)
        .collect()
}
