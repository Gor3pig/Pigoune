use adw::subclass::prelude::*;
use gettextrs::{gettext, pgettext};
use gtk::prelude::*;
use gtk::{gio, glib};
use pigoune_core::{
    AssetFilter, AssetId, AssetView, Beside, CollectionCommand, CollectionId, placed_beside,
};

use crate::settings;
use crate::shortcuts;
use crate::window::{PigouneWindow, asset_objects, import_in_progress};

pub const MOVE_EARLIER_ACTION: &str = "win.move-earlier";
pub const MOVE_LATER_ACTION: &str = "win.move-later";
const BY_HAND: &str = "by-hand";

#[derive(Debug)]
pub struct SortActions {
    criterion: gio::SimpleAction,
    by_hand: gio::SimpleAction,
    reversed: gio::SimpleAction,
}

impl SortActions {
    fn new() -> Self {
        let text = Some(glib::VariantTy::STRING);
        Self {
            criterion: gio::SimpleAction::new_stateful(
                settings::SORT_CRITERION,
                text,
                &"".to_variant(),
            ),
            by_hand: gio::SimpleAction::new_stateful("sort-by-hand", text, &"".to_variant()),
            reversed: gio::SimpleAction::new_stateful(
                settings::SORT_REVERSED,
                None,
                &false.to_variant(),
            ),
        }
    }
}

impl PigouneWindow {
    pub(crate) fn add_sort_actions(&self) {
        let actions = SortActions::new();
        actions.criterion.connect_activate(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, criterion| {
                let Some(criterion) = criterion.and_then(glib::Variant::str) else {
                    return;
                };
                if !window.leave_hand_order() {
                    return;
                }
                settings::store_string(window.settings(), settings::SORT_CRITERION, criterion);
            }
        ));
        actions.by_hand.connect_activate(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, _| window.order_by_hand()
        ));
        actions.reversed.connect_activate(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, _| {
                let settings = window.settings();
                let reversed = settings.boolean(settings::SORT_REVERSED);
                settings::store_bool(settings, settings::SORT_REVERSED, !reversed);
            }
        ));
        self.add_action(&actions.criterion);
        self.add_action(&actions.by_hand);
        self.add_action(&actions.reversed);
        self.imp().sort_actions.replace(Some(actions));
        for key in [settings::SORT_CRITERION, settings::SORT_REVERSED] {
            self.settings().connect_changed(
                Some(key),
                glib::clone!(
                    #[weak(rename_to = window)]
                    self,
                    move |_, _| window.show_sort_state()
                ),
            );
        }
        let grid = self.imp().asset_grid.get();
        grid.connect_hand_order_left(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                window.leave_hand_order();
            }
        ));
        grid.connect_arranged(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |moved, place| {
                if window.arrange_assets(moved, place) {
                    window.refresh_grid_after_analysis();
                }
            }
        ));
        self.show_sort_state();
    }

    pub(crate) fn show_sort_state(&self) {
        let imp = self.imp();
        let settings = self.settings();
        let by_hand = imp.asset_grid.is_hand_ordered();
        let criterion = settings.string(settings::SORT_CRITERION);
        if let Some(actions) = imp.sort_actions.borrow().as_ref() {
            let (chosen, hand) = if by_hand {
                ("", BY_HAND)
            } else {
                (criterion.as_str(), "")
            };
            actions.criterion.set_state(&chosen.to_variant());
            actions.by_hand.set_state(&hand.to_variant());
            actions
                .by_hand
                .set_enabled(self.collection_on_screen().is_some());
            actions
                .reversed
                .set_state(&settings.boolean(settings::SORT_REVERSED).to_variant());
            actions.reversed.set_enabled(!by_hand);
        }
        let label = if by_hand {
            gettext("Custom Order")
        } else {
            criterion_label(&criterion)
        };
        imp.grid_header.show_sort_criterion(&label);
        self.offer_hand_moves();
    }

    pub(crate) fn offer_hand_moves(&self) {
        let imp = self.imp();
        let offered = imp.asset_grid.is_hand_ordered()
            && imp.library_actions_enabled.get()
            && !self.is_previewing()
            && !self.is_editing();
        for action in [MOVE_EARLIER_ACTION, MOVE_LATER_ACTION] {
            self.action_set_enabled(action, offered);
        }
    }

    fn collection_on_screen(&self) -> Option<CollectionId> {
        self.imp().library.borrow().as_ref()?;
        match self.displayed_view() {
            AssetView::Collection(id) => Some(id),
            _ => None,
        }
    }

    fn refuse_while_importing(&self) -> bool {
        let is_away = self.imp().library.borrow().is_none();
        if is_away {
            self.show_toast(&import_in_progress());
        }
        is_away
    }

    fn is_typing(&self) -> bool {
        gtk::prelude::RootExt::focus(self)
            .is_some_and(|widget| widget.is::<gtk::Text>() || widget.is::<gtk::TextView>())
    }

    fn order_by_hand(&self) {
        if self.refuse_while_importing() {
            return;
        }
        let grid = self.imp().asset_grid.get();
        let Some(collection) = self.collection_on_screen() else {
            return;
        };
        if grid.is_hand_ordered() {
            return;
        }
        let read = self.imp().library.borrow().as_ref().map(|library| {
            asset_objects(
                library,
                AssetView::Collection(collection),
                &AssetFilter::default(),
            )
        });
        let order = match read {
            Some(Ok(assets)) => grid.order_of(&assets),
            Some(Err(error)) => {
                self.show_library_error(&error);
                return;
            }
            None => return,
        };
        let started = self.change_library(|library| library.start_hand_order(collection, &order));
        match started {
            Some(Ok(())) => {
                self.refresh_grid();
                self.show_toast(&gettext(
                    "Drag the assets of this collection to put them in the order you want",
                ));
            }
            Some(Err(error)) => self.show_collection_error(&error),
            None => {}
        }
    }

    fn leave_hand_order(&self) -> bool {
        let imp = self.imp();
        if !imp.asset_grid.is_hand_ordered() {
            return true;
        }
        if self.refuse_while_importing() {
            return false;
        }
        let Some(collection) = self.collection_on_screen() else {
            return true;
        };
        match self.change_library(|library| library.stop_hand_order(collection)) {
            Some(Ok(())) => {
                if imp.asset_grid.follow_hand_order(None) {
                    imp.asset_grid.load_relations_when_sorting_by_them();
                    imp.asset_grid.resort();
                }
                self.show_sort_state();
                true
            }
            Some(Err(error)) => {
                self.show_collection_error(&error);
                false
            }
            None => false,
        }
    }

    pub(crate) fn move_selected_by_hand(&self, forward: bool) {
        let grid = self.imp().asset_grid.get();
        if !grid.is_hand_ordered() || self.is_typing() {
            return;
        }
        let Some(place) = grid.neighbour_to_pass(forward) else {
            return;
        };
        if self.arrange_assets(&self.selected_ids(), place) {
            self.refresh_grid();
        }
    }

    pub(crate) fn arrange_assets(&self, moved: &[AssetId], place: Beside) -> bool {
        if self.refuse_while_importing() {
            return false;
        }
        let Some(collection) = self.collection_on_screen() else {
            return false;
        };
        let read = {
            let library = self.imp().library.borrow();
            library
                .as_ref()
                .map(|library| library.hand_order(collection))
        };
        let current = match read {
            Some(Ok(Some(current))) => current,
            Some(Err(error)) => {
                self.show_library_error(&error);
                return false;
            }
            Some(Ok(None)) | None => return false,
        };
        let order = placed_beside(&current, moved, place);
        if order == current {
            return false;
        }
        let command = CollectionCommand::ArrangeAssets { collection, order };
        match self.change_library(|library| library.apply_collection_command(&command)) {
            Some(Ok(_)) => true,
            Some(Err(error)) => {
                self.show_collection_error(&error);
                false
            }
            None => false,
        }
    }

    pub(crate) fn append_hand_moves(&self, menu: &gio::Menu) {
        if !self.imp().asset_grid.is_hand_ordered() {
            return;
        }
        let moves = gio::Menu::new();
        moves.append_item(&shortcuts::menu_item(
            &gettext("Move Earlier"),
            MOVE_EARLIER_ACTION,
        ));
        moves.append_item(&shortcuts::menu_item(
            &gettext("Move Later"),
            MOVE_LATER_ACTION,
        ));
        menu.append_section(None, &moves);
    }
}

fn criterion_label(criterion: &str) -> String {
    match criterion {
        "name" => gettext("Name"),
        "type" => gettext("Type"),
        "dimensions" => gettext("Dimensions"),
        "size" => gettext("Size"),
        "created" => pgettext("file date", "Created"),
        "modified" => pgettext("file date", "Modified"),
        "tags" => gettext("Tags"),
        "collections" => gettext("Collections"),
        "favorite" => gettext("Favorite"),
        _ => gettext("Date Added"),
    }
}
