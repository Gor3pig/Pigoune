use gettextrs::gettext;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::asset_list::AssetList;
use crate::list_layout;

const ACTION_GROUP: &str = "columns";
const RESET_ACTION: &str = "reset";

pub fn attach(list: &AssetList) {
    let view = list.column_view();
    let actions = gio::SimpleActionGroup::new();
    for id in list_layout::ALL {
        actions.add_action(&show_column_action(list, id));
    }
    let reset = gio::SimpleAction::new(RESET_ACTION, None);
    reset.connect_activate(glib::clone!(
        #[strong]
        list,
        move |_, _| list.reset_layout()
    ));
    actions.add_action(&reset);
    view.insert_action_group(ACTION_GROUP, Some(&actions));

    let popover = gtk::PopoverMenu::from_model(Some(&menu_model(list)));
    popover.set_parent(view);
    popover.set_has_arrow(false);
    popover.set_halign(gtk::Align::Start);
    view.connect_destroy(glib::clone!(
        #[weak]
        popover,
        move |_| popover.unparent()
    ));

    let click = gtk::GestureClick::builder()
        .button(gdk::BUTTON_SECONDARY)
        .propagation_phase(gtk::PropagationPhase::Capture)
        .build();
    click.connect_pressed(glib::clone!(
        #[strong]
        list,
        #[weak]
        popover,
        #[weak]
        actions,
        move |gesture, _, x, y| {
            if !is_on_header(list.column_view(), x, y) {
                return;
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
            show_current_state(&list, &actions);
            popover.set_pointing_to(Some(&pixel_at(x, y)));
            popover.popup();
        }
    ));
    view.add_controller(click);
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "pointer coordinates inside the list fit in an i32"
)]
fn pixel_at(x: f64, y: f64) -> gdk::Rectangle {
    gdk::Rectangle::new(x as i32, y as i32, 1, 1)
}

pub fn is_on_header(view: &gtk::ColumnView, x: f64, y: f64) -> bool {
    let mut current = view.pick(x, y, gtk::PickFlags::DEFAULT);
    while let Some(widget) = current {
        if widget == *view.upcast_ref::<gtk::Widget>() {
            return false;
        }
        if widget.css_name() == "header" {
            return true;
        }
        current = widget.parent();
    }
    false
}

fn show_column_action(list: &AssetList, id: &'static str) -> gio::SimpleAction {
    let action = gio::SimpleAction::new_stateful(&show_action_name(id), None, &true.to_variant());
    action.set_enabled(list_layout::can_be_hidden(id));
    action.connect_activate(glib::clone!(
        #[strong]
        list,
        move |_, _| {
            if let Some(column) = list.column_with_id(id) {
                column.set_visible(!column.is_visible());
            }
        }
    ));
    action
}

fn show_current_state(list: &AssetList, actions: &gio::SimpleActionGroup) {
    for id in list_layout::ALL {
        let Some(column) = list.column_with_id(id) else {
            continue;
        };
        if let Some(action) = actions.lookup_action(&show_action_name(id)) {
            action.change_state(&column.is_visible().to_variant());
        }
    }
}

fn show_action_name(id: &str) -> String {
    format!("show-{id}")
}

fn menu_model(list: &AssetList) -> gio::Menu {
    let menu = gio::Menu::new();
    let columns = gio::Menu::new();
    for id in list_layout::ALL {
        let item = gio::MenuItem::new(
            Some(&column_title(list, id)),
            Some(&format!("{ACTION_GROUP}.{}", show_action_name(id))),
        );
        columns.append_item(&item);
    }
    menu.append_section(None, &columns);
    let reset = gio::Menu::new();
    reset.append(
        Some(&gettext("Reset Columns")),
        Some(&format!("{ACTION_GROUP}.{RESET_ACTION}")),
    );
    menu.append_section(None, &reset);
    menu
}

fn column_title(list: &AssetList, id: &str) -> String {
    if id == list_layout::THUMBNAIL {
        return gettext("Thumbnail");
    }
    list.column_with_id(id)
        .and_then(|column| column.title())
        .map(|title| title.to_string())
        .unwrap_or_default()
}
