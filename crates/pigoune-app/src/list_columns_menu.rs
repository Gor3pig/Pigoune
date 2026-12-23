use std::cell::RefCell;
use std::rc::Rc;

use gettextrs::gettext;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::asset_list::AssetList;
use crate::held_modifiers::held;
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

    let opened_from: Rc<RefCell<Option<glib::WeakRef<gtk::Widget>>>> = Rc::default();
    popover.connect_closed(glib::clone!(
        #[strong]
        opened_from,
        move |popover| {
            let title = opened_from.take().and_then(|title| title.upgrade());
            if let (Some(title), Some(root)) = (title, popover.root()) {
                glib::idle_add_local_once(move || root.set_focus(Some(&title)));
            }
        }
    ));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[strong]
        list,
        #[weak]
        popover,
        #[weak]
        actions,
        #[strong]
        opened_from,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, modifiers| {
            let headers = HeaderKeys {
                list: &list,
                popover: &popover,
                actions: &actions,
                opened_from: &opened_from,
            };
            if headers.handle(key, modifiers) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        }
    ));
    view.add_controller(keys);
}

struct HeaderKeys<'a> {
    list: &'a AssetList,
    popover: &'a gtk::PopoverMenu,
    actions: &'a gio::SimpleActionGroup,
    opened_from: &'a Rc<RefCell<Option<glib::WeakRef<gtk::Widget>>>>,
}

impl HeaderKeys<'_> {
    fn handle(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        let view = self.list.column_view();
        let Some(focus) = view.root().and_then(|root| root.focus()) else {
            return false;
        };
        if !focus.is_ancestor(view) {
            return false;
        }
        let titles = titles_of(view);
        let on_title = titles.iter().position(|title| *title == focus);
        let plain = held(modifiers).is_empty();
        match on_title {
            None => {
                let leaving_backwards = matches!(key, gdk::Key::ISO_Left_Tab | gdk::Key::Tab)
                    && held(modifiers) == gdk::ModifierType::SHIFT_MASK;
                leaving_backwards && self.focus_title(&titles, self.sorted_title(&titles))
            }
            Some(position) => match key {
                gdk::Key::Left if plain => self.focus_title(&titles, self.neighbour(position, -1)),
                gdk::Key::Right if plain => self.focus_title(&titles, self.neighbour(position, 1)),
                gdk::Key::Tab if plain => view.grab_focus(),
                gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space if plain => {
                    self.sort_by_title(position)
                }
                gdk::Key::Menu => self.open_menu_at(&focus),
                gdk::Key::F10 if held(modifiers) == gdk::ModifierType::SHIFT_MASK => {
                    self.open_menu_at(&focus)
                }
                _ => false,
            },
        }
    }

    fn visible_positions(&self) -> Vec<usize> {
        self.list
            .column_view()
            .columns()
            .iter::<gtk::ColumnViewColumn>()
            .flatten()
            .enumerate()
            .filter(|(_, column)| column.is_visible())
            .map(|(position, _)| position)
            .collect()
    }

    fn neighbour(&self, from: usize, step: isize) -> Option<usize> {
        let visible = self.visible_positions();
        let index = visible.iter().position(|position| *position == from)?;
        visible.get(index.checked_add_signed(step)?).copied()
    }

    fn sorted_title(&self, titles: &[gtk::Widget]) -> Option<usize> {
        let sorter = self
            .list
            .column_view()
            .sorter()
            .and_downcast::<gtk::ColumnViewSorter>()?;
        let primary = sorter.primary_sort_column()?;
        let position = self
            .list
            .column_view()
            .columns()
            .iter::<gtk::ColumnViewColumn>()
            .flatten()
            .position(|column| column == primary)?;
        (position < titles.len()).then_some(position)
    }

    fn focus_title(&self, titles: &[gtk::Widget], position: Option<usize>) -> bool {
        let wanted = position.or_else(|| self.visible_positions().first().copied());
        let Some(title) = wanted.and_then(|position| titles.get(position)) else {
            return false;
        };
        let Some(root) = title.root() else {
            return false;
        };
        root.set_focus(Some(title));
        true
    }

    fn sort_by_title(&self, position: usize) -> bool {
        let view = self.list.column_view();
        let Some(column) = view
            .columns()
            .item(u32::try_from(position).unwrap_or(u32::MAX))
            .and_downcast::<gtk::ColumnViewColumn>()
            .filter(|column| column.sorter().is_some())
        else {
            return false;
        };
        let sorter = view.sorter().and_downcast::<gtk::ColumnViewSorter>();
        let ascending_now = sorter.is_some_and(|sorter| {
            sorter.primary_sort_column().as_ref() == Some(&column)
                && sorter.primary_sort_order() == gtk::SortType::Ascending
        });
        let order = if ascending_now {
            gtk::SortType::Descending
        } else {
            gtk::SortType::Ascending
        };
        view.sort_by_column(Some(&column), order);
        true
    }

    fn open_menu_at(&self, title: &gtk::Widget) -> bool {
        let view = self.list.column_view();
        let Some(bounds) = title.compute_bounds(view) else {
            return false;
        };
        show_current_state(self.list, self.actions);
        self.opened_from.replace(Some(title.downgrade()));
        self.popover
            .set_pointing_to(Some(&bounds_as_rectangle(&bounds)));
        self.popover.popup();
        true
    }
}

fn titles_of(view: &gtk::ColumnView) -> Vec<gtk::Widget> {
    let mut titles = Vec::new();
    let mut child = view.first_child();
    while let Some(header) = child {
        if header.css_name() == "header" {
            let mut title = header.first_child();
            while let Some(current) = title {
                titles.push(current.clone());
                title = current.next_sibling();
            }
        }
        child = header.next_sibling();
    }
    titles
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "bounds inside the list fit in an i32"
)]
fn bounds_as_rectangle(bounds: &gtk::graphene::Rect) -> gdk::Rectangle {
    gdk::Rectangle::new(
        bounds.x() as i32,
        bounds.y() as i32,
        bounds.width() as i32,
        bounds.height() as i32,
    )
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
