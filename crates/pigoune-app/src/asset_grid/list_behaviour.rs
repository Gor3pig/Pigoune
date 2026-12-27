use std::collections::HashSet;
use std::rc::Rc;

use adw::subclass::prelude::*;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use pigoune_core::AssetId;

use super::{MENU_KEYS, PigouneAssetGrid, once_dropped};
use crate::asset_list::AssetList;
use crate::asset_object::PigouneAssetObject;
use crate::found_flash;
use crate::held_modifiers::held;
use crate::list_cell::{asset_behind, cells_in, row_of};
use crate::list_columns::{FavoriteToggled, RowBehaviour};
use crate::list_thumbnail::PigouneListThumbnail;

impl PigouneAssetGrid {
    pub(super) fn row_behaviour(&self) -> RowBehaviour {
        let favorite_toggled: FavoriteToggled = Rc::new(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |asset| {
                let callback = grid.imp().favorite_toggled.borrow().clone();
                if let Some(callback) = callback {
                    callback(asset);
                }
            }
        ));
        let make_draggable = Rc::new(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |widget: &gtk::Widget| grid.make_row_draggable(widget)
        ));
        RowBehaviour {
            favorite_toggled,
            make_draggable,
            look: Rc::clone(&self.imp().list_look),
            relations: Rc::clone(&self.imp().relations),
        }
    }

    pub(super) fn attach_list_behaviour(&self, list: &AssetList) {
        let view = list.column_view();
        self.open_preview_from_rows(view);
        self.add_row_rename_keys(view);
        self.add_row_trash_key(view);
        self.add_row_context_menu(view);
    }

    pub(super) fn open_preview_from_rows(&self, view: &gtk::ColumnView) {
        let Some(callback) = self.imp().preview_requested.borrow().clone() else {
            return;
        };
        let on_activate = Rc::clone(&callback);
        view.connect_activate(move |_, position| on_activate(Some(position)));
        let space = gtk::EventControllerKey::new();
        space.set_propagation_phase(gtk::PropagationPhase::Capture);
        space.connect_key_pressed(move |_, key, _, modifiers| {
            if key == gdk::Key::space && held(modifiers).is_empty() {
                callback(None);
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        view.add_controller(space);
    }

    pub(super) fn add_row_rename_keys(&self, view: &impl IsA<gtk::Widget>) {
        let Some(rename) = self.imp().rename_requested.borrow().clone() else {
            return;
        };
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, modifiers| {
                if !held(modifiers).is_empty() {
                    return glib::Propagation::Proceed;
                }
                match key {
                    gdk::Key::F2 => rename(),
                    gdk::Key::Escape => grid.escape(),
                    _ => return glib::Propagation::Proceed,
                }
                glib::Propagation::Stop
            }
        ));
        view.add_controller(keys);
    }

    pub(super) fn add_row_trash_key(&self, view: &impl IsA<gtk::Widget>) {
        let Some(trash) = self.imp().trash_requested.borrow().clone() else {
            return;
        };
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            if key == gdk::Key::Delete && held(modifiers).is_empty() {
                trash();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        view.add_controller(keys);
    }

    pub(super) fn add_row_context_menu(&self, view: &gtk::ColumnView) {
        let Some(menu) = self.imp().menu_requested.borrow().clone() else {
            return;
        };
        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_SECONDARY)
            .build();
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            #[strong]
            menu,
            move |gesture, _, x, y| {
                if grid.show_row_menu_at(x, y, &*menu) {
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                }
            }
        ));
        view.add_controller(click);

        let long_press = gtk::GestureLongPress::builder().touch_only(true).build();
        long_press.connect_pressed(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            #[strong]
            menu,
            move |gesture, x, y| {
                if grid.show_row_menu_at(x, y, &*menu) {
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                }
            }
        ));
        view.add_controller(long_press);

        let menu_keys = gtk::ShortcutController::new();
        menu_keys.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string(MENU_KEYS),
            Some(gtk::CallbackAction::new(glib::clone!(
                #[weak(rename_to = grid)]
                self,
                #[upgrade_or]
                glib::Propagation::Proceed,
                move |_, _| {
                    if grid.show_row_menu_for_focus(&*menu) {
                        glib::Propagation::Stop
                    } else {
                        glib::Propagation::Proceed
                    }
                }
            ))),
        ));
        view.add_controller(menu_keys);
    }

    pub(super) fn list_view(&self) -> Option<gtk::ColumnView> {
        Some(self.imp().list.get()?.column_view().clone())
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "pointer coordinates inside the list fit in an i32"
    )]
    fn show_row_menu_at(&self, x: f64, y: f64, menu: &dyn Fn() -> gio::MenuModel) -> bool {
        let Some(view) = self.list_view() else {
            return false;
        };
        let Some(asset) = view
            .pick(x, y, gtk::PickFlags::DEFAULT)
            .and_then(|widget| asset_behind(&widget).or_else(|| asset_of_row(&widget)))
        else {
            return false;
        };
        let Some(point) = view.compute_point(
            &*self.imp().grid_box,
            &gtk::graphene::Point::new(x as f32, y as f32),
        ) else {
            return false;
        };
        let pointing_to = gdk::Rectangle::new(point.x() as i32, point.y() as i32, 1, 1);
        self.pop_up_menu_for(&asset, &pointing_to, menu);
        true
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "row bounds inside the list fit in an i32"
    )]
    fn show_row_menu_for_focus(&self, menu: &dyn Fn() -> gio::MenuModel) -> bool {
        let Some(view) = self.list_view() else {
            return false;
        };
        let Some(focus) = self.root().and_then(|root| root.focus()) else {
            return false;
        };
        if !focus.is_ancestor(&view) {
            return false;
        }
        let (Some(row), Some(asset)) = (row_of(&focus), asset_of_row(&focus)) else {
            return false;
        };
        let Some(bounds) = row.compute_bounds(&*self.imp().grid_box) else {
            return false;
        };
        let pointing_to = gdk::Rectangle::new(
            bounds.x() as i32,
            bounds.y() as i32,
            bounds.width() as i32,
            bounds.height() as i32,
        );
        self.pop_up_menu_for(&asset, &pointing_to, menu);
        true
    }

    pub(super) fn make_row_draggable(&self, widget: &gtk::Widget) {
        let source = gtk::DragSource::builder()
            .actions(gdk::DragAction::MOVE | gdk::DragAction::COPY)
            .build();
        source.connect_prepare(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            #[weak]
            widget,
            #[upgrade_or]
            None,
            move |source, _, _| {
                if source.drag().is_some() {
                    return None;
                }
                let dragged = grid.assets_dragged_from(&asset_behind(&widget)?);
                grid.content_once_ready(source, dragged)
            }
        ));
        source.connect_drag_begin(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            #[weak]
            widget,
            move |source, drag| {
                if let Some(picture) = thumbnail_picture_of_row(&widget) {
                    grid.show_drag_icon(source, drag, &picture, asset_behind(&widget).as_ref());
                }
                once_dropped(source, drag, move || grid.make_row_draggable(&widget));
            }
        ));
        source.connect_drag_end(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |_, drag, _| {
                if grid.is_the_last_offer(&drag.content()) {
                    grid.imp().drag_caption.take();
                }
            }
        ));
        source.connect_drag_cancel(|_, _, reason| {
            glib::g_debug!("pigoune", "the drag out was cancelled: {reason:?}");
            false
        });
        self.follow_release(&source);
        widget.add_controller(source);
    }

    pub(super) fn list_thumbnail_bounds(
        &self,
        id: AssetId,
        target: &impl IsA<gtk::Widget>,
    ) -> Option<gtk::graphene::Rect> {
        let list = self.imp().list.get()?;
        let visible_area = list.widget().compute_bounds(target)?;
        let mut cells = Vec::new();
        cells_in(list.column_view().upcast_ref(), &mut cells);
        cells
            .iter()
            .filter_map(|cell| cell.downcast_ref::<PigouneListThumbnail>())
            .find(|thumbnail| thumbnail.asset().is_some_and(|asset| asset.id() == id))?
            .drawn_thumbnail(target)
            .filter(|bounds| visible_area.contains_rect(bounds))
    }

    pub(super) fn flash_rows_of(&self, ids: &HashSet<AssetId>) -> bool {
        let Some(view) = self.list_view() else {
            return false;
        };
        let mut cells = Vec::new();
        cells_in(view.upcast_ref(), &mut cells);
        let mut flashed = false;
        let mut already_flashed: Vec<gtk::Widget> = Vec::new();
        for cell in &cells {
            let wanted = asset_behind(cell).is_some_and(|asset| ids.contains(&asset.id()));
            if !wanted {
                continue;
            }
            if let Some(row) = row_of(cell).filter(WidgetExt::is_mapped)
                && !already_flashed.contains(&row)
            {
                found_flash::flash(&row);
                already_flashed.push(row);
                flashed = true;
            }
        }
        flashed
    }
}

fn thumbnail_picture_of_row(widget: &gtk::Widget) -> Option<gtk::Picture> {
    if let Some(thumbnail) = widget.downcast_ref::<PigouneListThumbnail>() {
        return Some(thumbnail.picture());
    }
    let row = row_of(widget)?;
    let mut cells = Vec::new();
    cells_in(&row, &mut cells);
    cells
        .iter()
        .find_map(|cell| cell.downcast_ref::<PigouneListThumbnail>())
        .map(PigouneListThumbnail::picture)
}

fn asset_of_row(widget: &gtk::Widget) -> Option<PigouneAssetObject> {
    let mut cells = Vec::new();
    cells_in(&row_of(widget)?, &mut cells);
    cells.first().and_then(asset_behind)
}
