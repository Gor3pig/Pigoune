use std::collections::HashSet;
use std::rc::Rc;

use adw::subclass::prelude::*;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use pigoune_core::AssetId;

use super::{MENU_KEYS, PigouneAssetGrid};
use crate::found_flash;
use crate::held_modifiers::held;
use crate::mosaic_view::{MosaicTile, PigouneMosaicView};

pub struct MosaicPanel {
    pub scrolled_window: gtk::ScrolledWindow,
    pub view: PigouneMosaicView,
}

impl PigouneAssetGrid {
    pub fn is_mosaic(&self) -> bool {
        self.imp().view_stack.visible_child_name().as_deref()
            == Some(super::view_mode::MOSAIC_VIEW_PAGE)
    }

    pub(super) fn mosaic(&self) -> &MosaicPanel {
        let imp = self.imp();
        imp.mosaic.get_or_init(|| {
            let view = PigouneMosaicView::default();
            view.set_thumbnails(&imp.thumbnails);
            view.set_look(&imp.list_look);
            view.set_row_height(crate::list_look::mosaic_row_height(&self.mosaic_size()));
            view.set_gap(crate::list_look::mosaic_gap(&self.mosaic_spacing()));
            view.set_make_draggable(Rc::new(glib::clone!(
                #[weak(rename_to = grid)]
                self,
                move |widget: &gtk::Widget| grid.make_row_draggable(widget)
            )));
            let scrolled_window = gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(&view)
                .build();
            scrolled_window.add_css_class("view");
            imp.view_stack
                .add_named(&scrolled_window, Some(super::view_mode::MOSAIC_VIEW_PAGE));
            if let Some(activity) = imp.activity.get() {
                activity.notice_scrolling(&scrolled_window);
            }
            self.resize_with_control_scroll(&scrolled_window);
            self.accept_arranging(&scrolled_window);
            let panel = MosaicPanel {
                scrolled_window,
                view,
            };
            self.attach_mosaic_behaviour(&panel.view);
            panel
        })
    }

    pub(super) fn mosaic_view(&self) -> Option<PigouneMosaicView> {
        Some(self.imp().mosaic.get()?.view.clone())
    }

    pub(super) fn attach_mosaic_behaviour(&self, view: &PigouneMosaicView) {
        self.open_preview_from_mosaic(view);
        self.add_row_rename_keys(view);
        self.add_row_trash_key(view);
        self.add_mosaic_context_menu(view);
    }

    pub(super) fn open_preview_from_mosaic(&self, view: &PigouneMosaicView) {
        let Some(callback) = self.imp().preview_requested.borrow().clone() else {
            return;
        };
        let on_activate = Rc::clone(&callback);
        view.connect_activated(Rc::new(move |position| on_activate(Some(position))));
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

    pub(super) fn add_mosaic_context_menu(&self, view: &PigouneMosaicView) {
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
                if grid.show_mosaic_menu_at(x, y, &*menu) {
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
                if grid.show_mosaic_menu_at(x, y, &*menu) {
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
                    if grid.show_mosaic_menu_for_cursor(&*menu) {
                        glib::Propagation::Stop
                    } else {
                        glib::Propagation::Proceed
                    }
                }
            ))),
        ));
        view.add_controller(menu_keys);
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "pointer coordinates inside the mosaic fit in an i32"
    )]
    fn show_mosaic_menu_at(&self, x: f64, y: f64, menu: &dyn Fn() -> gio::MenuModel) -> bool {
        let Some(view) = self.mosaic_view() else {
            return false;
        };
        let Some(asset) = view
            .position_at(x, y)
            .and_then(|position| view.asset_at(position))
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
        clippy::cast_precision_loss,
        reason = "tile bounds inside the mosaic fit in an i32 and an f32"
    )]
    fn show_mosaic_menu_for_cursor(&self, menu: &dyn Fn() -> gio::MenuModel) -> bool {
        let Some(view) = self.mosaic_view() else {
            return false;
        };
        let Some(position) = view.cursor() else {
            return false;
        };
        let (Some(asset), Some(frame)) = (view.asset_at(position), view.frame_in_view(position))
        else {
            return false;
        };
        let Some(origin) = view.compute_point(
            &*self.imp().grid_box,
            &gtk::graphene::Point::new(frame.x as f32, frame.y as f32),
        ) else {
            return false;
        };
        let pointing_to = gdk::Rectangle::new(
            origin.x() as i32,
            origin.y() as i32,
            frame.width,
            frame.height,
        );
        self.pop_up_menu_for(&asset, &pointing_to, menu);
        true
    }

    pub(super) fn mosaic_thumbnail_bounds(
        &self,
        id: AssetId,
        target: &impl IsA<gtk::Widget>,
    ) -> Option<gtk::graphene::Rect> {
        let panel = self.imp().mosaic.get()?;
        let visible_area = panel.scrolled_window.compute_bounds(target)?;
        panel
            .view
            .tiles()
            .iter()
            .map(MosaicTile::thumbnail)
            .find(|thumbnail| thumbnail.asset().is_some_and(|asset| asset.id() == id))?
            .drawn_thumbnail(target)
            .filter(|bounds| visible_area.contains_rect(bounds))
    }

    pub(super) fn flash_mosaic_of(&self, ids: &HashSet<AssetId>) -> bool {
        let Some(view) = self.mosaic_view() else {
            return false;
        };
        let mut flashed = false;
        for tile in view.tiles() {
            let wanted = tile
                .thumbnail()
                .asset()
                .is_some_and(|asset| ids.contains(&asset.id()));
            if wanted && tile.is_mapped() {
                found_flash::flash(tile.upcast_ref());
                flashed = true;
            }
        }
        flashed
    }
}
