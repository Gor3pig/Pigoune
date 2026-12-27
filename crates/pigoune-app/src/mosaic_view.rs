use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gettextrs::gettext;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};
use pigoune_core::AssetId;

use crate::asset_facts;
use crate::asset_object::PigouneAssetObject;
use crate::list_look::ListLook;
use crate::list_thumbnail::PigouneListThumbnail;
use crate::mosaic_layout::{self, Direction, Frame, MosaicLayout};
use crate::thumbnails::ThumbnailCache;

type TileCallback = Rc<dyn Fn(&gtk::Widget)>;
type PositionCallback = Rc<dyn Fn(u32)>;

pub const GAP: i32 = 4;
pub const DEFAULT_ROW_HEIGHT: i32 = 112;
const ROWS_KEPT_OFF_SCREEN: i32 = 1;
const LASSO_SCROLL_EDGE: i32 = 24;
const LASSO_SCROLL_STEP: i32 = 40;

#[derive(Default)]
pub struct Mark {
    position: Cell<Option<u32>>,
    asset: Cell<Option<AssetId>>,
}

impl Mark {
    fn position(&self) -> Option<u32> {
        self.position.get()
    }

    fn place(&self, position: Option<u32>, view: &PigouneMosaicView) {
        self.position.set(position);
        self.asset.set(
            position
                .and_then(|position| view.asset_at(position))
                .map(|asset| asset.id()),
        );
    }

    fn clear(&self) {
        self.position.set(None);
        self.asset.set(None);
    }

    fn follow_its_asset(&self, view: &PigouneMosaicView, count: u32) {
        let Some(asset) = self.asset.get() else {
            return;
        };
        let is_at = |position: u32| {
            view.asset_at(position)
                .is_some_and(|shown| shown.id() == asset)
        };
        if self.position().is_some_and(is_at) {
            return;
        }
        match (0..count).find(|position| is_at(*position)) {
            Some(position) => self.position.set(Some(position)),
            None => self.place(self.position().filter(|position| *position < count), view),
        }
    }
}

#[cfg(test)]
thread_local! {
    pub static LAYOUTS: Cell<usize> = const { Cell::new(0) };
}

mod imp {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::rc::Rc;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::{DEFAULT_ROW_HEIGHT, Mark, MosaicTile};
    use crate::list_look::ListLook;
    use crate::mosaic_layout::MosaicLayout;
    use crate::thumbnails::ThumbnailCache;

    #[derive(glib::Properties)]
    #[properties(wrapper_type = super::PigouneMosaicView)]
    pub struct PigouneMosaicView {
        #[property(override_interface = gtk::Scrollable, get, set = Self::set_hadjustment, nullable)]
        pub hadjustment: RefCell<Option<gtk::Adjustment>>,
        #[property(override_interface = gtk::Scrollable, get, set = Self::set_vadjustment, nullable)]
        pub vadjustment: RefCell<Option<gtk::Adjustment>>,
        #[property(override_interface = gtk::Scrollable, get, set)]
        pub hscroll_policy: Cell<gtk::ScrollablePolicy>,
        #[property(override_interface = gtk::Scrollable, get, set)]
        pub vscroll_policy: Cell<gtk::ScrollablePolicy>,
        pub selection: RefCell<Option<gtk::MultiSelection>>,
        pub selection_handlers: RefCell<Vec<glib::SignalHandlerId>>,
        pub ratios: RefCell<Vec<f64>>,
        pub holds_layout: Cell<bool>,
        pub layout: RefCell<MosaicLayout>,
        pub tiles: RefCell<HashMap<u32, MosaicTile>>,
        pub pool: RefCell<Vec<MosaicTile>>,
        pub kept: RefCell<Option<MosaicTile>>,
        pub waiting: glib::WeakRef<gtk::Widget>,
        pub thumbnails: RefCell<Option<Rc<ThumbnailCache>>>,
        pub look: RefCell<Rc<ListLook>>,
        pub row_height: Cell<i32>,
        pub gap: Cell<i32>,
        pub cursor: Mark,
        pub anchor: Mark,
        pub deferred_collapse: Cell<Option<u32>>,
        pub lasso: gtk::Box,
        pub lasso_origin: Cell<Option<(i32, i32)>>,
        pub lasso_area: Cell<Option<(i32, i32, i32, i32)>>,
        pub lasso_base: RefCell<Option<gtk::Bitset>>,
        pub focused: Cell<bool>,
        pub make_draggable: RefCell<Option<super::TileCallback>>,
        pub activated: RefCell<Option<super::PositionCallback>>,
    }

    impl Default for PigouneMosaicView {
        fn default() -> Self {
            Self {
                hadjustment: RefCell::default(),
                vadjustment: RefCell::default(),
                hscroll_policy: Cell::new(gtk::ScrollablePolicy::Minimum),
                vscroll_policy: Cell::new(gtk::ScrollablePolicy::Minimum),
                selection: RefCell::default(),
                selection_handlers: RefCell::default(),
                ratios: RefCell::default(),
                holds_layout: Cell::default(),
                layout: RefCell::default(),
                tiles: RefCell::default(),
                pool: RefCell::default(),
                kept: RefCell::default(),
                waiting: glib::WeakRef::new(),
                thumbnails: RefCell::default(),
                look: RefCell::default(),
                row_height: Cell::new(DEFAULT_ROW_HEIGHT),
                gap: Cell::new(super::GAP),
                cursor: Mark::default(),
                anchor: Mark::default(),
                deferred_collapse: Cell::new(None),
                lasso: gtk::Box::default(),
                lasso_origin: Cell::new(None),
                lasso_area: Cell::new(None),
                lasso_base: RefCell::default(),
                focused: Cell::new(false),
                make_draggable: RefCell::default(),
                activated: RefCell::default(),
            }
        }
    }

    impl PigouneMosaicView {
        fn set_hadjustment(&self, adjustment: Option<gtk::Adjustment>) {
            self.hadjustment.replace(adjustment);
            self.obj().queue_allocate();
        }

        fn set_vadjustment(&self, adjustment: Option<gtk::Adjustment>) {
            if let Some(adjustment) = &adjustment {
                adjustment.connect_value_changed(glib::clone!(
                    #[weak(rename_to = view)]
                    self.obj(),
                    move |_| view.queue_allocate()
                ));
            }
            self.vadjustment.replace(adjustment);
            self.obj().queue_allocate();
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigouneMosaicView {
        const NAME: &'static str = "PigouneMosaicView";
        type Type = super::PigouneMosaicView;
        type ParentType = gtk::Widget;
        type Interfaces = (gtk::Scrollable,);
    }

    #[glib::derived_properties]
    impl ObjectImpl for PigouneMosaicView {
        fn constructed(&self) {
            self.parent_constructed();
            let view = self.obj();
            view.set_focusable(true);
            view.set_overflow(gtk::Overflow::Hidden);
            view.add_css_class("mosaic-view");
            view.set_accessible_role(gtk::AccessibleRole::Grid);
            view.update_property(&[gtk::accessible::Property::Label(&gettextrs::gettext(
                "Assets",
            ))]);
            view.setup_input();
            self.lasso.add_css_class("mosaic-lasso");
            self.lasso.set_visible(false);
            self.lasso.set_can_target(false);
            self.lasso.set_parent(&*view);
        }

        fn dispose(&self) {
            self.lasso.unparent();
            for (_, tile) in self.tiles.take() {
                tile.unparent();
            }
            for tile in self.pool.take() {
                tile.unparent();
            }
            if let Some(tile) = self.kept.take() {
                tile.unparent();
            }
        }
    }

    impl WidgetImpl for PigouneMosaicView {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            match orientation {
                gtk::Orientation::Horizontal => (0, 200, -1, -1),
                _ => (0, 0, -1, -1),
            }
        }

        fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
            self.obj().arrange(width, height);
        }

        fn grab_focus(&self) -> bool {
            self.obj().grab_focus_itself()
        }
    }

    impl ScrollableImpl for PigouneMosaicView {}
}

glib::wrapper! {
    pub struct PigouneMosaicView(ObjectSubclass<imp::PigouneMosaicView>)
        @extends gtk::Widget,
        @implements gtk::Scrollable, gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for PigouneMosaicView {
    fn default() -> Self {
        glib::Object::new()
    }
}

mod tile {
    use std::cell::{Cell, RefCell};

    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;

    use crate::list_thumbnail::PigouneListThumbnail;

    #[derive(Default)]
    pub struct MosaicTile {
        pub position: Cell<u32>,
        pub thumbnail: PigouneListThumbnail,
        pub name_binding: RefCell<Option<glib::Binding>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for MosaicTile {
        const NAME: &'static str = "PigouneMosaicTile";
        type Type = super::MosaicTile;
        type ParentType = adw::Bin;
    }

    impl ObjectImpl for MosaicTile {
        fn constructed(&self) {
            self.parent_constructed();
            let tile = self.obj();
            tile.set_child(Some(&self.thumbnail));
            tile.add_css_class("mosaic-tile");
        }
    }

    impl WidgetImpl for MosaicTile {}
    impl BinImpl for MosaicTile {}
}

glib::wrapper! {
    pub struct MosaicTile(ObjectSubclass<tile::MosaicTile>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl MosaicTile {
    fn new() -> Self {
        glib::Object::new()
    }

    pub fn position(&self) -> u32 {
        self.imp().position.get()
    }

    pub fn thumbnail(&self) -> PigouneListThumbnail {
        self.imp().thumbnail.clone()
    }

    fn follow_name(&self, asset: &PigouneAssetObject) {
        let binding = asset
            .bind_property("display-name", self, "tooltip-text")
            .sync_create()
            .build();
        if let Some(previous) = self.imp().name_binding.replace(Some(binding)) {
            previous.unbind();
        }
    }
}

impl PigouneMosaicView {
    pub fn show_model(&self, model: Option<&gtk::MultiSelection>) {
        let imp = self.imp();
        if let Some(previous) = imp.selection.take() {
            for handler in imp.selection_handlers.take() {
                previous.disconnect(handler);
            }
        }
        self.release_tiles();
        self.release_kept_tile();
        imp.cursor.clear();
        imp.anchor.clear();
        let Some(model) = model else {
            imp.ratios.take();
            imp.layout.take();
            return;
        };
        let changed = model.connect_items_changed(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _, _, _| view.items_changed()
        ));
        let selected = model.connect_selection_changed(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _, _| view.refresh_tile_states()
        ));
        imp.selection_handlers.replace(vec![changed, selected]);
        imp.selection.replace(Some(model.clone()));
        self.items_changed();
    }

    pub fn set_thumbnails(&self, thumbnails: &Rc<ThumbnailCache>) {
        self.imp().thumbnails.replace(Some(Rc::clone(thumbnails)));
    }

    pub fn set_look(&self, look: &Rc<ListLook>) {
        self.imp().look.replace(Rc::clone(look));
    }

    pub fn set_make_draggable(&self, make_draggable: TileCallback) {
        self.imp().make_draggable.replace(Some(make_draggable));
    }

    pub fn keep_tile_of(&self, thumbnail: Option<&gtk::Widget>) {
        self.imp().waiting.set(thumbnail);
    }

    pub fn connect_activated(&self, callback: PositionCallback) {
        self.imp().activated.replace(Some(callback));
    }

    pub fn set_row_height(&self, height: i32) {
        let imp = self.imp();
        if imp.row_height.replace(height) != height {
            self.relayout();
        }
    }

    pub fn set_gap(&self, gap: i32) {
        let imp = self.imp();
        if imp.gap.replace(gap) != gap {
            self.relayout();
        }
    }

    pub fn row_height(&self) -> i32 {
        self.imp().row_height.get()
    }

    pub fn selection(&self) -> Option<gtk::MultiSelection> {
        self.imp().selection.borrow().clone()
    }

    pub fn cursor(&self) -> Option<u32> {
        self.imp().cursor.position()
    }

    pub fn layout(&self) -> MosaicLayout {
        self.imp().layout.borrow().clone()
    }

    pub fn asset_at(&self, position: u32) -> Option<PigouneAssetObject> {
        self.selection()?
            .item(position)
            .and_downcast::<PigouneAssetObject>()
    }

    pub fn position_at(&self, x: f64, y: f64) -> Option<u32> {
        let offset = self.scroll_offset();
        self.imp()
            .layout
            .borrow()
            .position_at(to_i32(x), to_i32(y) + offset)
    }

    pub fn tile_for(&self, position: u32) -> Option<MosaicTile> {
        self.imp().tiles.borrow().get(&position).cloned()
    }

    pub fn tiles(&self) -> Vec<MosaicTile> {
        self.imp().tiles.borrow().values().cloned().collect()
    }

    pub fn frame_in_view(&self, position: u32) -> Option<Frame> {
        let frame = self.imp().layout.borrow().frame_of(position)?;
        Some(Frame {
            y: frame.y - self.scroll_offset(),
            ..frame
        })
    }

    pub fn move_cursor(&self, position: u32) {
        let imp = self.imp();
        imp.cursor.place(Some(position), self);
        self.scroll_to_position(position);
        self.refresh_tile_states();
        self.describe_cursor();
    }

    fn describe_cursor(&self) {
        let imp = self.imp();
        if !imp.focused.get() {
            return;
        }
        let (Some(position), Some(selection)) = (imp.cursor.position(), self.selection()) else {
            return;
        };
        let Some(asset) = self.asset_at(position) else {
            return;
        };
        let mut parts = vec![
            asset.display_name(),
            asset_facts::format_name(asset.asset().format).to_owned(),
        ];
        if asset.favorite() {
            parts.push(gettext("favorite"));
        }
        if selection.is_selected(position) {
            parts.push(gettext("selected"));
        }
        self.update_property(&[gtk::accessible::Property::Description(&parts.join(", "))]);
    }

    pub fn set_anchor(&self, position: Option<u32>) {
        self.imp().anchor.place(position, self);
    }

    pub fn anchor(&self) -> Option<u32> {
        self.imp().anchor.position()
    }

    pub fn neighbour(&self, position: u32, direction: Direction) -> Option<u32> {
        self.imp().layout.borrow().neighbour(position, direction)
    }

    pub fn page_step(&self, position: u32, direction: Direction) -> Option<u32> {
        let page = to_i32(
            self.vadjustment()
                .map_or(0.0, |adjustment| adjustment.page_size()),
        );
        self.imp()
            .layout
            .borrow()
            .page_step(position, direction, page)
    }

    pub fn count(&self) -> u32 {
        self.imp().layout.borrow().count()
    }

    pub fn set_focus_shown(&self, focused: bool) {
        self.imp().focused.set(focused);
        self.refresh_tile_states();
    }

    pub fn scroll_to_position(&self, position: u32) {
        let Some(adjustment) = self.vadjustment() else {
            return;
        };
        let Some(frame) = self.imp().layout.borrow().frame_of(position) else {
            return;
        };
        let top = f64::from(frame.y);
        let bottom = f64::from(frame.y + frame.height);
        let value = adjustment.value();
        let page = adjustment.page_size();
        if top < value {
            adjustment.set_value(top);
        } else if bottom > value + page {
            adjustment.set_value(bottom - page);
        }
    }

    pub fn scroll_to_position_centered(&self, position: u32) {
        let Some(adjustment) = self.vadjustment() else {
            return;
        };
        let Some(frame) = self.imp().layout.borrow().frame_of(position) else {
            return;
        };
        let middle = f64::from(frame.y) + f64::from(frame.height) / 2.0;
        adjustment.set_value(middle - adjustment.page_size() / 2.0);
    }

    pub fn assets_on_screen(&self) -> Vec<PigouneAssetObject> {
        let mut tiles = self.tiles();
        tiles.sort_by_key(MosaicTile::position);
        tiles
            .iter()
            .filter_map(|tile| tile.thumbnail().asset())
            .collect()
    }

    fn vadjustment(&self) -> Option<gtk::Adjustment> {
        self.imp().vadjustment.borrow().clone()
    }

    fn scroll_offset(&self) -> i32 {
        to_i32(
            self.vadjustment()
                .map_or(0.0, |adjustment| adjustment.value()),
        )
    }

    fn grab_focus_itself(&self) -> bool {
        if self.is_focusable() && self.is_sensitive() {
            self.root().is_some_and(|root| {
                root.set_focus(Some(self));
                true
            })
        } else {
            false
        }
    }

    pub fn lay_out_once_after(&self, change: impl FnOnce()) {
        self.imp().holds_layout.set(true);
        change();
        self.imp().holds_layout.set(false);
        self.items_changed();
    }

    fn items_changed(&self) {
        self.lasso_end();
        let imp = self.imp();
        if imp.holds_layout.get() {
            return;
        }
        #[cfg(test)]
        LAYOUTS.with(|count| count.set(count.get() + 1));
        let ratios: Vec<f64> = self.selection().map_or_else(Vec::new, |selection| {
            (0..selection.n_items())
                .map(|position| {
                    selection
                        .item(position)
                        .and_downcast::<PigouneAssetObject>()
                        .and_then(|asset| asset.asset().dimensions)
                        .map_or(1.0, |size| {
                            mosaic_layout::clamp_ratio(size.width(), size.height())
                        })
                })
                .collect()
        });
        let count = u32::try_from(ratios.len()).unwrap_or(u32::MAX);
        imp.ratios.replace(ratios);
        for mark in [&imp.cursor, &imp.anchor] {
            mark.follow_its_asset(self, count);
        }
        self.release_tiles();
        self.relayout();
    }

    fn relayout(&self) {
        let imp = self.imp();
        let width = self.width();
        if width > 0 {
            let layout = mosaic_layout::compute(
                imp.ratios.borrow().iter().copied(),
                width,
                imp.row_height.get(),
                imp.gap.get(),
            );
            imp.layout.replace(layout);
        }
        self.release_tiles();
        self.queue_allocate();
    }

    fn release_tiles(&self) {
        let imp = self.imp();
        let tiles = imp.tiles.take();
        let waiting = imp.waiting.upgrade();
        let mut pool = imp.pool.borrow_mut();
        for (_, tile) in tiles {
            if waiting.as_ref() == Some(tile.thumbnail().upcast_ref()) {
                imp.kept.replace(Some(tile));
                continue;
            }
            tile.thumbnail().forget_asset();
            tile.set_visible(false);
            pool.push(tile);
        }
    }

    fn arrange(&self, width: i32, height: i32) {
        let imp = self.imp();
        if imp.layout.borrow().width != width && !imp.ratios.borrow().is_empty() {
            let layout = mosaic_layout::compute(
                imp.ratios.borrow().iter().copied(),
                width,
                imp.row_height.get(),
                imp.gap.get(),
            );
            imp.layout.replace(layout);
            self.release_tiles();
        }
        let total = imp.layout.borrow().total_height;
        if let Some(adjustment) = self.vadjustment() {
            let page = f64::from(height);
            let upper = f64::from(total).max(page);
            let value = adjustment.value().clamp(0.0, upper - page);
            adjustment.configure(value, 0.0, upper, page * 0.1, page * 0.9, page);
        }
        let offset = self.scroll_offset();
        let margin = (imp.row_height.get() + imp.gap.get()) * ROWS_KEPT_OFF_SCREEN;
        let wanted: Vec<(u32, Frame)> = {
            let layout = imp.layout.borrow();
            layout
                .visible_rows(offset - margin, offset + height + margin)
                .flat_map(|index| {
                    let row = &layout.rows[index];
                    (row.first..row.first + row.count())
                        .filter_map(|position| Some((position, layout.frame_of(position)?)))
                        .collect::<Vec<_>>()
                })
                .collect()
        };
        self.place_lasso(offset);
        self.recycle_tiles_outside(&wanted);
        for (position, frame) in wanted {
            let tile = self.tile_at_position(position);
            tile.size_allocate(
                &gtk::gdk::Rectangle::new(frame.x, frame.y - offset, frame.width, frame.height),
                -1,
            );
        }
        self.release_kept_tile();
    }

    fn release_kept_tile(&self) {
        if let Some(tile) = self.imp().kept.take() {
            tile.thumbnail().forget_asset();
            tile.set_visible(false);
            self.imp().pool.borrow_mut().push(tile);
        }
    }

    fn kept_tile_showing(&self, position: u32) -> Option<MosaicTile> {
        let mut kept = self.imp().kept.borrow_mut();
        let shown = kept.as_ref()?.thumbnail().asset()?.id();
        if self.asset_at(position)?.id() == shown {
            kept.take()
        } else {
            None
        }
    }

    fn recycle_tiles_outside(&self, wanted: &[(u32, Frame)]) {
        let imp = self.imp();
        let mut tiles = imp.tiles.borrow_mut();
        let leaving: Vec<u32> = tiles
            .keys()
            .copied()
            .filter(|position| !wanted.iter().any(|(candidate, _)| candidate == position))
            .collect();
        let mut pool = imp.pool.borrow_mut();
        for position in leaving {
            if let Some(tile) = tiles.remove(&position) {
                tile.thumbnail().forget_asset();
                tile.set_visible(false);
                pool.push(tile);
            }
        }
    }

    fn tile_at_position(&self, position: u32) -> MosaicTile {
        let imp = self.imp();
        if let Some(tile) = imp.tiles.borrow().get(&position) {
            return tile.clone();
        }
        let reused = self
            .kept_tile_showing(position)
            .or_else(|| imp.pool.borrow_mut().pop());
        let tile = reused.unwrap_or_else(|| {
            let tile = MosaicTile::new();
            tile.set_parent(self);
            if let Some(make_draggable) = imp.make_draggable.borrow().as_ref() {
                make_draggable(tile.thumbnail().upcast_ref());
            }
            watch_hover(&tile, &imp.look);
            tile
        });
        tile.imp().position.set(position);
        tile.set_visible(true);
        if let (Some(asset), Some(cache)) = (
            self.asset_at(position),
            imp.thumbnails.borrow().as_ref().cloned(),
        ) {
            tile.follow_name(&asset);
            tile.thumbnail().show_asset(&asset, &cache);
        }
        imp.tiles.borrow_mut().insert(position, tile.clone());
        self.refresh_tile_state(&tile);
        tile
    }

    fn refresh_tile_states(&self) {
        for tile in self.tiles() {
            self.refresh_tile_state(&tile);
        }
    }

    fn refresh_tile_state(&self, tile: &MosaicTile) {
        let imp = self.imp();
        let position = tile.position();
        let selected = self
            .selection()
            .is_some_and(|selection| selection.is_selected(position));
        if selected {
            tile.add_css_class("selected");
        } else {
            tile.remove_css_class("selected");
        }
        if imp.focused.get() && imp.cursor.position() == Some(position) {
            tile.add_css_class("cursor");
        } else {
            tile.remove_css_class("cursor");
        }
    }
}

impl PigouneMosaicView {
    fn setup_input(&self) {
        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_PRIMARY)
            .build();
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |gesture, presses, x, y| view.pressed(gesture, presses, x, y)
        ));
        click.connect_released(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |gesture, presses, x, y| view.released(gesture, presses, x, y)
        ));
        self.add_controller(click);

        let lasso = gtk::GestureDrag::builder()
            .button(gdk::BUTTON_PRIMARY)
            .build();
        lasso.connect_drag_begin(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |gesture, x, y| view.lasso_begin(gesture, x, y)
        ));
        lasso.connect_drag_update(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |gesture, dx, dy| view.lasso_update(gesture, dx, dy)
        ));
        lasso.connect_drag_end(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _, _| view.lasso_end()
        ));
        self.add_controller(lasso);

        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = view)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, modifiers| view.key_pressed(key, modifiers)
        ));
        self.add_controller(keys);

        let focus = gtk::EventControllerFocus::new();
        focus.connect_enter(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_| view.focus_entered()
        ));
        focus.connect_leave(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_| view.set_focus_shown(false)
        ));
        self.add_controller(focus);
    }

    #[cfg(test)]
    pub fn activate_key_for_tests(&self, key: gdk::Key, modifiers: gdk::ModifierType) {
        self.key_pressed(key, modifiers);
    }

    fn lasso_begin(&self, gesture: &gtk::GestureDrag, x: f64, y: f64) {
        let imp = self.imp();
        if self.position_at(x, y).is_some() {
            gesture.set_state(gtk::EventSequenceState::Denied);
            return;
        }
        let additive = gesture
            .current_event_state()
            .contains(gdk::ModifierType::CONTROL_MASK);
        self.start_lasso_from_selection(additive);
        imp.lasso_origin
            .set(Some((to_i32(x), to_i32(y) + self.scroll_offset())));
    }

    fn start_lasso_from_selection(&self, additive: bool) {
        let base = self
            .selection()
            .filter(|_| additive)
            .map(|selection| selection.selection().copy());
        self.imp().lasso_base.replace(base);
    }

    fn lasso_update(&self, gesture: &gtk::GestureDrag, dx: f64, dy: f64) {
        let imp = self.imp();
        let Some((start_x, start_y)) = imp.lasso_origin.get() else {
            return;
        };
        let Some((_, pressed_y)) = gesture.start_point() else {
            return;
        };
        self.scroll_towards_pointer(pressed_y + dy);
        let current_x = (start_x + to_i32(dx)).clamp(0, self.width().max(1));
        let current_y = (to_i32(pressed_y + dy) + self.scroll_offset()).max(0);
        imp.lasso_area.set(Some((
            start_x.min(current_x),
            start_y.min(current_y),
            start_x.max(current_x),
            start_y.max(current_y),
        )));
        self.apply_lasso();
        self.queue_allocate();
    }

    fn scroll_towards_pointer(&self, pointer_y: f64) {
        let Some(adjustment) = self.vadjustment() else {
            return;
        };
        let edge = f64::from(LASSO_SCROLL_EDGE);
        let step = f64::from(LASSO_SCROLL_STEP);
        if pointer_y < edge {
            adjustment.set_value(adjustment.value() - step);
        } else if pointer_y > f64::from(self.height()) - edge {
            adjustment.set_value(adjustment.value() + step);
        }
    }

    fn apply_lasso(&self) {
        let imp = self.imp();
        let (Some((left, top, right, bottom)), Some(selection)) =
            (imp.lasso_area.get(), self.selection())
        else {
            return;
        };
        let chosen = imp
            .lasso_base
            .borrow()
            .as_ref()
            .map_or_else(gtk::Bitset::new_empty, gtk::Bitset::copy);
        for position in imp.layout.borrow().positions_in(left, top, right, bottom) {
            chosen.add(position);
        }
        selection.set_selection(&chosen, &gtk::Bitset::new_range(0, selection.n_items()));
    }

    #[cfg(test)]
    pub fn lasso_for_tests(&self, area: (i32, i32, i32, i32), additive: bool) {
        self.start_lasso_for_tests(area, additive);
        self.lasso_end();
    }

    #[cfg(test)]
    pub fn start_lasso_for_tests(&self, area: (i32, i32, i32, i32), additive: bool) {
        self.start_lasso_from_selection(additive);
        self.imp().lasso_origin.set(Some((area.0, area.1)));
        self.stretch_lasso_for_tests(area);
    }

    #[cfg(test)]
    pub fn stretch_lasso_for_tests(&self, area: (i32, i32, i32, i32)) {
        if self.imp().lasso_origin.get().is_some() {
            self.imp().lasso_area.set(Some(area));
            self.apply_lasso();
        }
    }

    fn lasso_end(&self) {
        let imp = self.imp();
        imp.lasso_origin.set(None);
        imp.lasso_area.set(None);
        imp.lasso_base.take();
        imp.lasso.set_visible(false);
    }

    fn place_lasso(&self, offset: i32) {
        let imp = self.imp();
        let Some((left, top, right, bottom)) = imp.lasso_area.get() else {
            return;
        };
        imp.lasso.set_visible(true);
        imp.lasso.size_allocate(
            &gdk::Rectangle::new(
                left,
                top - offset,
                (right - left).max(1),
                (bottom - top).max(1),
            ),
            -1,
        );
    }

    fn focus_entered(&self) {
        let imp = self.imp();
        if imp.cursor.position().is_none() {
            let first_selected = self.selection().and_then(|selection| {
                (0..selection.n_items()).find(|position| selection.is_selected(*position))
            });
            let start = first_selected.or_else(|| (self.count() > 0).then_some(0));
            imp.cursor.place(start, self);
            if imp.anchor.position().is_none() {
                imp.anchor.place(start, self);
            }
        }
        self.set_focus_shown(true);
    }

    fn pressed(&self, gesture: &gtk::GestureClick, presses: i32, x: f64, y: f64) {
        self.grab_focus();
        let imp = self.imp();
        imp.deferred_collapse.set(None);
        let Some(selection) = self.selection() else {
            return;
        };
        let modifiers = gesture.current_event_state();
        let extends = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
        let toggles = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
        let Some(position) = self.position_at(x, y) else {
            if !extends && !toggles {
                selection.unselect_all();
            }
            return;
        };
        if presses >= 2 && !extends && !toggles {
            let callback = imp.activated.borrow().clone();
            if let Some(callback) = callback {
                callback(position);
            }
            return;
        }
        if extends {
            let anchor = imp.anchor.position().unwrap_or(position);
            self.select_between(anchor, position, !toggles);
        } else if toggles {
            if selection.is_selected(position) {
                selection.unselect_item(position);
            } else {
                selection.select_item(position, false);
            }
            imp.anchor.place(Some(position), self);
        } else if selection.is_selected(position) {
            imp.deferred_collapse.set(Some(position));
            imp.anchor.place(Some(position), self);
        } else {
            selection.select_item(position, true);
            imp.anchor.place(Some(position), self);
        }
        imp.cursor.place(Some(position), self);
        self.refresh_tile_states();
    }

    fn released(&self, _gesture: &gtk::GestureClick, _presses: i32, x: f64, y: f64) {
        let imp = self.imp();
        let Some(pressed) = imp.deferred_collapse.take() else {
            return;
        };
        if self.position_at(x, y) == Some(pressed)
            && let Some(selection) = self.selection()
        {
            selection.select_item(pressed, true);
        }
    }

    fn select_between(&self, anchor: u32, position: u32, only_this: bool) {
        let Some(selection) = self.selection() else {
            return;
        };
        let (first, last) = if anchor <= position {
            (anchor, position)
        } else {
            (position, anchor)
        };
        selection.select_range(first, last - first + 1, only_this);
    }

    fn key_pressed(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> glib::Propagation {
        let imp = self.imp();
        let Some(selection) = self.selection() else {
            return glib::Propagation::Proceed;
        };
        let count = self.count();
        if count == 0 {
            return glib::Propagation::Proceed;
        }
        let current = imp.cursor.position().unwrap_or(0).min(count - 1);
        let extends = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
        let keeps = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
        let alt = modifiers.contains(gdk::ModifierType::ALT_MASK);
        if alt {
            return glib::Propagation::Proceed;
        }
        let target = match key {
            gdk::Key::Left | gdk::Key::KP_Left => Some(current.saturating_sub(1)),
            gdk::Key::Right | gdk::Key::KP_Right => Some((current + 1).min(count - 1)),
            gdk::Key::Up | gdk::Key::KP_Up => self.neighbour(current, Direction::Up),
            gdk::Key::Down | gdk::Key::KP_Down => self.neighbour(current, Direction::Down),
            gdk::Key::Page_Up | gdk::Key::KP_Page_Up => self.page_step(current, Direction::Up),
            gdk::Key::Page_Down | gdk::Key::KP_Page_Down => {
                self.page_step(current, Direction::Down)
            }
            gdk::Key::Home | gdk::Key::KP_Home => Some(0),
            gdk::Key::End | gdk::Key::KP_End => Some(count - 1),
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter => {
                let callback = imp.activated.borrow().clone();
                if let Some(callback) = callback {
                    callback(current);
                }
                return glib::Propagation::Stop;
            }
            gdk::Key::space if keeps => {
                if selection.is_selected(current) {
                    selection.unselect_item(current);
                } else {
                    selection.select_item(current, false);
                }
                imp.anchor.place(Some(current), self);
                return glib::Propagation::Stop;
            }
            _ => return glib::Propagation::Proceed,
        };
        let Some(target) = target else {
            return glib::Propagation::Stop;
        };
        if extends {
            let anchor = imp.anchor.position().unwrap_or(current);
            self.select_between(anchor, target, !keeps);
        } else if !keeps {
            selection.select_item(target, true);
            imp.anchor.place(Some(target), self);
        }
        self.move_cursor(target);
        glib::Propagation::Stop
    }
}

fn watch_hover(tile: &MosaicTile, look: &RefCell<Rc<ListLook>>) {
    let look = Rc::clone(&look.borrow());
    let motion = gtk::EventControllerMotion::new();
    motion.connect_enter(glib::clone!(
        #[weak]
        tile,
        #[strong]
        look,
        move |_, _, _| {
            if look.animates_on_hover.get() {
                tile.thumbnail().start_animation();
            }
        }
    ));
    motion.connect_leave(glib::clone!(
        #[weak]
        tile,
        move |_| tile.thumbnail().stop_animation()
    ));
    tile.add_controller(motion);
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "pixel coordinates of a window fit in an i32"
)]
fn to_i32(value: f64) -> i32 {
    value as i32
}
