use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use adw::subclass::prelude::*;
use gtk::prelude::*;
use gtk::{gdk, gio, glib, graphene};

use pigoune_core::AssetId;

use crate::asset_object::PigouneAssetObject;
use crate::asset_sort::{SortCriterion, SortedAsset};
use crate::asset_tile::{PigouneAssetTile, favorite_badge_size};
use crate::context_menu;
use crate::drag_content;
use crate::drag_files::{Cleared, DragFiles, Preparation};
use crate::drag_icon;
use crate::found_flash;
use crate::grid_columns;
use crate::held_modifiers::held;
use crate::host_path;
use crate::list_diff;
use crate::thumbnails::ThumbnailCache;

mod hand_order;
mod list_behaviour;
mod list_footer_view;
mod mosaic_panel;
mod view_mode;

pub use view_mode::{LIST_MODE, MOSAIC_MODE};

fn once_dropped(source: &gtk::DragSource, drag: &gdk::Drag, renew: impl FnOnce() + 'static) {
    let source = source.downgrade();
    let renew = std::cell::RefCell::new(Some(renew));
    drag.connect_drop_performed(move |_| {
        let (Some(source), Some(renew)) = (source.upgrade(), renew.take()) else {
            return;
        };
        glib::idle_add_local_once(move || {
            if source.drag().is_some()
                && let Some(widget) = source.widget()
            {
                widget.remove_controller(&source);
                renew();
            }
        });
    });
}

#[cfg(test)]
pub mod view_tests;

#[cfg(test)]
pub mod list_tests;

#[cfg(test)]
pub mod mosaic_tests;

pub const MENU_KEYS: &str = "<Shift>F10|Menu";

type Returning = (gtk::Adjustment, [glib::SignalHandlerId; 2]);

mod imp {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::{gio, glib};

    use super::{DEFAULT_TILE_SIZE, LARGEST_TILE_SIZE, Returning, SMALLEST_TILE_SIZE};
    use crate::asset_object::PigouneAssetObject;
    use crate::asset_sort::{SortCriterion, SortOrder};
    use crate::thumbnails::ThumbnailCache;

    #[derive(gtk::CompositeTemplate, glib::Properties)]
    #[template(resource = "/io/github/gor3pig/Pigoune/ui/asset-grid.ui")]
    #[properties(wrapper_type = super::PigouneAssetGrid)]
    pub struct PigouneAssetGrid {
        #[template_child]
        pub scrolled_window: TemplateChild<gtk::ScrolledWindow>,
        #[template_child]
        pub grid_view: TemplateChild<gtk::GridView>,
        #[template_child]
        pub view_stack: TemplateChild<gtk::Stack>,
        #[template_child]
        pub list_footer: TemplateChild<gtk::Label>,
        #[template_child]
        pub grid_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub content_stack: TemplateChild<gtk::Stack>,
        #[template_child]
        pub nothing_page: TemplateChild<adw::StatusPage>,
        #[template_child]
        pub context_menu: TemplateChild<gtk::PopoverMenu>,
        #[property(get, set = Self::set_tile_size, minimum = SMALLEST_TILE_SIZE, maximum = LARGEST_TILE_SIZE, default = DEFAULT_TILE_SIZE)]
        pub tile_size: Cell<i32>,
        #[property(get, set, default = true)]
        pub show_names: Cell<bool>,
        #[property(get, set, default = true)]
        pub names_clickable: Cell<bool>,
        #[property(get, set = Self::set_animate_on_hover, default = true)]
        pub animate_on_hover: Cell<bool>,
        #[property(get, set = Self::set_show_list_footer, default = true)]
        pub show_list_footer: Cell<bool>,
        #[property(get, set = Self::set_list_thumbnail_size)]
        pub list_thumbnail_size: RefCell<String>,
        #[property(get, set = Self::set_mosaic_size)]
        pub mosaic_size: RefCell<String>,
        #[property(get, set = Self::set_list_density)]
        pub list_density: RefCell<String>,
        #[property(get, set = Self::set_mosaic_spacing)]
        pub mosaic_spacing: RefCell<String>,
        pub list_look: Rc<crate::list_look::ListLook>,
        pub size_wheel: RefCell<crate::size_wheel::SizeWheel>,
        pub relations: Rc<crate::list_relations::RelationsLoader>,
        pub footer_pending: std::cell::Cell<bool>,
        pub list_layout: RefCell<Vec<crate::list_layout::ColumnLayout>>,
        pub list_layout_changed: RefCell<Option<crate::asset_list::LayoutCallback>>,
        #[property(get, set)]
        pub show_formats: Cell<bool>,
        #[property(get, set = Self::set_tile_background)]
        pub tile_background: RefCell<String>,
        #[property(get, set = Self::set_view_mode)]
        pub view_mode: RefCell<String>,
        pub list: std::cell::OnceCell<crate::asset_list::AssetList>,
        pub mosaic: std::cell::OnceCell<super::mosaic_panel::MosaicPanel>,
        pub favorite_toggled: RefCell<Option<crate::list_columns::FavoriteToggled>>,
        pub preview_requested: RefCell<Option<super::PreviewCallback>>,
        pub rename_requested: RefCell<Option<Rc<dyn Fn()>>>,
        pub trash_requested: RefCell<Option<Rc<dyn Fn()>>>,
        pub menu_requested: RefCell<Option<Rc<dyn Fn() -> gio::MenuModel>>>,
        #[property(get, set = Self::set_sort_criterion)]
        pub sort_criterion: RefCell<String>,
        #[property(get, set = Self::set_sort_reversed)]
        pub sort_reversed: Cell<bool>,
        pub sort_order: Rc<Cell<SortOrder>>,
        pub sorter: RefCell<Option<gtk::CustomSorter>>,
        pub places: Rc<RefCell<Option<super::hand_order::Places>>>,
        pub arranged: RefCell<Option<super::hand_order::ArrangedCallback>>,
        pub hand_order_left: RefCell<Option<Rc<dyn Fn()>>>,
        pub marked_gap: RefCell<Option<super::hand_order::Gap>>,
        pub arranging_at: Cell<Option<(f64, f64)>>,
        pub arranging_scroll: RefCell<Option<gtk::TickCallbackId>>,
        pub assets: gio::ListStore,
        pub returning: RefCell<Option<Returning>>,
        pub returning_turn: Cell<u32>,
        pub thumbnails: Rc<ThumbnailCache>,
        pub export_copies: RefCell<Option<super::ExportCopies>>,
        pub drag_files: RefCell<crate::drag_files::DragFiles>,
        pub drag_preparation: RefCell<Option<super::DragPreparation>>,
        pub waiting_source: glib::WeakRef<gtk::DragSource>,
        pub drag_given_up: RefCell<Option<crate::drag_files::Cleared>>,
        pub dragged_too_early: RefCell<Option<Box<dyn Fn()>>>,
        pub drag_offer: glib::WeakRef<gtk::gdk::ContentProvider>,
        pub drag_caption: RefCell<Option<gtk::Label>>,
        pub selection_callback: RefCell<Option<super::SelectionCallback>>,
        pub removing: Cell<bool>,
        pub held_item: RefCell<Option<glib::WeakRef<gtk::ListItem>>>,
        pub awaited_release: RefCell<Option<gtk::EventControllerLegacy>>,
        pub delayed_sort: RefCell<Option<glib::SourceId>>,
        pub replaced_in_use: RefCell<Vec<glib::WeakRef<super::PigouneAssetObject>>>,
        pub activity: std::cell::OnceCell<crate::analysis_pace::Activity>,
    }

    impl Default for PigouneAssetGrid {
        fn default() -> Self {
            Self {
                returning: RefCell::default(),
                places: Rc::default(),
                arranged: RefCell::default(),
                hand_order_left: RefCell::default(),
                marked_gap: RefCell::default(),
                arranging_at: Cell::default(),
                arranging_scroll: RefCell::default(),
                returning_turn: Cell::default(),
                scrolled_window: TemplateChild::default(),
                grid_view: TemplateChild::default(),
                view_stack: TemplateChild::default(),
                list_footer: TemplateChild::default(),
                footer_pending: std::cell::Cell::new(false),
                grid_box: TemplateChild::default(),
                content_stack: TemplateChild::default(),
                nothing_page: TemplateChild::default(),
                context_menu: TemplateChild::default(),
                tile_size: Cell::new(DEFAULT_TILE_SIZE),
                show_names: Cell::new(true),
                names_clickable: Cell::new(true),
                animate_on_hover: Cell::new(true),
                show_list_footer: Cell::new(true),
                list_thumbnail_size: RefCell::default(),
                mosaic_size: RefCell::default(),
                mosaic_spacing: RefCell::default(),
                list_density: RefCell::default(),
                list_look: Rc::default(),
                size_wheel: RefCell::default(),
                relations: Rc::default(),
                list_layout: RefCell::new(crate::list_layout::defaults()),
                list_layout_changed: RefCell::default(),
                show_formats: Cell::default(),
                tile_background: RefCell::default(),
                view_mode: RefCell::default(),
                list: std::cell::OnceCell::new(),
                mosaic: std::cell::OnceCell::new(),
                favorite_toggled: RefCell::default(),
                preview_requested: RefCell::default(),
                rename_requested: RefCell::default(),
                trash_requested: RefCell::default(),
                menu_requested: RefCell::default(),
                sort_criterion: RefCell::default(),
                sort_reversed: Cell::default(),
                sort_order: Rc::default(),
                sorter: RefCell::default(),
                assets: gio::ListStore::new::<PigouneAssetObject>(),
                thumbnails: Rc::default(),
                export_copies: RefCell::default(),
                drag_files: RefCell::default(),
                drag_preparation: RefCell::default(),
                waiting_source: glib::WeakRef::new(),
                drag_given_up: RefCell::default(),
                dragged_too_early: RefCell::default(),
                drag_offer: glib::WeakRef::new(),
                drag_caption: RefCell::default(),
                selection_callback: RefCell::default(),
                removing: Cell::default(),
                held_item: RefCell::default(),
                awaited_release: RefCell::default(),
                delayed_sort: RefCell::default(),
                replaced_in_use: RefCell::default(),
                activity: std::cell::OnceCell::new(),
            }
        }
    }

    impl PigouneAssetGrid {
        fn set_animate_on_hover(&self, animates: bool) {
            self.animate_on_hover.set(animates);
            self.list_look.animates_on_hover.set(animates);
        }

        fn set_show_list_footer(&self, shown: bool) {
            self.show_list_footer.set(shown);
            let grid = self.obj();
            if grid.is_listing() {
                grid.show_footer(true);
            }
        }

        fn set_list_thumbnail_size(&self, choice: String) {
            let pixels = crate::list_look::thumbnail_side(&choice);
            self.list_thumbnail_size.replace(choice);
            self.list_look.thumbnail_side.set(pixels);
            if let Some(list) = self.list.get() {
                list.show_thumbnail_side(pixels);
            }
        }

        fn set_mosaic_size(&self, choice: String) {
            let height = crate::list_look::mosaic_row_height(&choice);
            self.mosaic_size.replace(choice);
            if let Some(panel) = self.mosaic.get() {
                panel.view.set_row_height(height);
            }
        }

        fn set_list_density(&self, choice: String) {
            if let Some(list) = self.list.get() {
                list.show_density(&choice);
            }
            self.list_density.replace(choice);
        }

        fn set_mosaic_spacing(&self, choice: String) {
            let gap = crate::list_look::mosaic_gap(&choice);
            self.mosaic_spacing.replace(choice);
            if let Some(panel) = self.mosaic.get() {
                panel.view.set_gap(gap);
            }
        }

        fn set_view_mode(&self, mode: String) {
            self.obj().show_view(&mode);
            self.view_mode.replace(mode);
        }

        fn set_sort_criterion(&self, criterion: String) {
            let order = SortOrder {
                criterion: SortCriterion::from_setting(&criterion),
                ..self.sort_order.get()
            };
            self.sort_criterion.replace(criterion);
            self.apply_sort_order(order);
        }

        fn set_sort_reversed(&self, reversed: bool) {
            let order = SortOrder {
                reversed,
                ..self.sort_order.get()
            };
            self.sort_reversed.set(reversed);
            self.apply_sort_order(order);
        }

        fn apply_sort_order(&self, order: SortOrder) {
            if self.sort_order.replace(order) == order {
                return;
            }
            self.obj().load_relations_when_sorting_by_them();
            self.obj().resort();
        }

        fn set_tile_background(&self, background: String) {
            self.grid_view.add_css_class(&format!("tiles-{background}"));
            let previous = self.tile_background.replace(background);
            if previous != *self.tile_background.borrow() {
                self.grid_view
                    .remove_css_class(&format!("tiles-{previous}"));
            }
        }

        fn set_tile_size(&self, size: i32) {
            if self.tile_size.replace(size) != size {
                self.obj().notify_tile_size();
                self.obj().fit_columns();
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigouneAssetGrid {
        const NAME: &'static str = "PigouneAssetGrid";
        type Type = super::PigouneAssetGrid;
        type ParentType = adw::Bin;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for PigouneAssetGrid {
        fn constructed(&self) {
            self.parent_constructed();
            let grid = self.obj();
            grid.set_up_grid();
            grid.resize_with_control_scroll(&self.scrolled_window);
            grid.unselect_on_empty_click();
            grid.mark_inert_names();
            grid.lasso_only_from_empty_space();
            grid.follow_visible_width();
            grid.refocus_after_the_menu();
            grid.let_go_of_the_place_by_hand();
            grid.accept_arranging(&self.scrolled_window.get());
        }
    }

    impl WidgetImpl for PigouneAssetGrid {}
    impl BinImpl for PigouneAssetGrid {}
}

glib::wrapper! {
    pub struct PigouneAssetGrid(ObjectSubclass<imp::PigouneAssetGrid>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

const REFERENCES_WHILE_LISTED: u32 = 1;
const AFTER_A_DOUBLE_CLICK: Duration = Duration::from_millis(50);

fn forget_controller(controller: &gtk::EventControllerLegacy) {
    if let Some(widget) = controller.widget() {
        widget.remove_controller(controller);
    }
}

type DragPreparation = (Vec<AssetId>, Preparation);
type ExportCopies = Rc<dyn Fn(&[AssetId]) -> DragFiles>;
type SelectionCallback = Rc<dyn Fn(Vec<PigouneAssetObject>)>;
type PreviewCallback = Rc<dyn Fn(Option<u32>)>;

const ASSETS_PAGE: &str = "assets";
const NOTHING_PAGE: &str = "nothing";
const SMALLEST_TILE_SIZE: i32 = 64;
const LARGEST_TILE_SIZE: i32 = 256;
const DEFAULT_TILE_SIZE: i32 = 128;
const TILE_SIZE_STEP: i32 = 32;
const FRAME_PADDING: i32 = 8;
const GAP_BETWEEN_TILES: i32 = 18;
const SPACE_AROUND_THUMBNAIL: i32 = 2 * FRAME_PADDING + GAP_BETWEEN_TILES;
const PIXELS_PER_SCROLL_STEP: f64 = 16.0;

impl PigouneAssetGrid {
    pub fn nothing_page(&self) -> adw::StatusPage {
        self.imp().nothing_page.get()
    }

    pub fn show_nothing(&self, nothing: bool) {
        self.imp().content_stack.set_visible_child_name(if nothing {
            NOTHING_PAGE
        } else {
            ASSETS_PAGE
        });
    }

    pub fn enlarge_tiles(&self) {
        if self.is_mosaic() {
            self.step_mosaic_rows(1);
        } else if self.is_listing() {
            self.step_list_thumbnails(1);
        } else {
            self.resize_tiles(next_larger_step(self.tile_size()));
        }
    }

    pub fn shrink_tiles(&self) {
        if self.is_mosaic() {
            self.step_mosaic_rows(-1);
        } else if self.is_listing() {
            self.step_list_thumbnails(-1);
        } else {
            self.resize_tiles(next_smaller_step(self.tile_size()));
        }
    }

    fn step_mosaic_rows(&self, step: i32) {
        let size = crate::list_look::next_size(&self.mosaic_size(), step);
        self.set_mosaic_size(size.to_owned());
    }

    fn step_list_thumbnails(&self, step: i32) {
        let size = crate::list_look::next_size(&self.list_thumbnail_size(), step);
        self.set_list_thumbnail_size(size.to_owned());
    }

    fn resize_tiles(&self, size: i32) {
        self.set_tile_size(allowed_tile_size(size));
    }

    pub fn show_assets(&self, assets: &[PigouneAssetObject]) {
        let imp = self.imp();
        let store = &imp.assets;
        let shown: Vec<PigouneAssetObject> = (0..store.n_items())
            .filter_map(|position| store.item(position).and_downcast())
            .collect();
        let (start, end) =
            list_diff::unchanged_edges(&shown, assets, PigouneAssetObject::is_unchanged_by);
        let removed = shown.len() - start - end;
        let added = &assets[start..assets.len() - end];
        if removed > 0 || !added.is_empty() {
            if self.sorts_by_relations() {
                imp.relations.load_now(added);
            }
            store.splice(
                u32::try_from(start).unwrap_or(u32::MAX),
                u32::try_from(removed).unwrap_or(u32::MAX),
                added,
            );
            self.share_edits_of_replaced(&shown[start..shown.len() - end], added);
        }
        let mut renamed = false;
        let mut starred = false;
        for (old, new) in shown[..start].iter().zip(&assets[..start]) {
            starred |= old.favorite() != new.favorite();
            renamed |= old.adopt_edits_of(new);
        }
        for (old, new) in shown[shown.len() - end..]
            .iter()
            .zip(&assets[assets.len() - end..])
        {
            starred |= old.favorite() != new.favorite();
            renamed |= old.adopt_edits_of(new);
        }
        if renamed && let Some(sorter) = imp.sorter.borrow().as_ref() {
            sorter.changed(gtk::SorterChange::Different);
        }
        if starred {
            self.resort_after_favorites_changed();
        }
    }

    fn share_edits_of_replaced(
        &self,
        replaced: &[PigouneAssetObject],
        added: &[PigouneAssetObject],
    ) {
        let mut in_use: Vec<PigouneAssetObject> = self
            .imp()
            .replaced_in_use
            .take()
            .iter()
            .filter_map(glib::WeakRef::upgrade)
            .collect();
        in_use.extend(
            replaced
                .iter()
                .filter(|asset| asset.ref_count() > REFERENCES_WHILE_LISTED)
                .cloned(),
        );
        if in_use.is_empty() {
            return;
        }
        let newest: HashMap<AssetId, &PigouneAssetObject> =
            added.iter().map(|asset| (asset.id(), asset)).collect();
        for older in &in_use {
            if let Some(newer) = newest.get(&older.id())
                && *newer != older
            {
                older.share_edits_with(newer);
            }
        }
        self.imp()
            .replaced_in_use
            .replace(in_use.iter().map(ObjectExt::downgrade).collect());
    }

    pub fn forget_assets(&self) {
        self.show_assets(&[]);
        self.imp().replaced_in_use.take();
    }

    pub fn selected_assets(&self) -> Vec<PigouneAssetObject> {
        let Some(selection) = self.selection() else {
            return Vec::new();
        };
        let chosen = selection.selection();
        (0..chosen.size())
            .filter_map(|index| u32::try_from(index).ok())
            .filter_map(|index| selection.item(chosen.nth(index)))
            .filter_map(|item| item.downcast::<PigouneAssetObject>().ok())
            .collect()
    }

    pub fn selected_asset(&self) -> Option<PigouneAssetObject> {
        let mut selected = self.selected_assets();
        if selected.len() == 1 {
            selected.pop()
        } else {
            None
        }
    }

    pub fn visible_assets(&self) -> Vec<PigouneAssetObject> {
        let Some(selection) = self.selection() else {
            return Vec::new();
        };
        (0..selection.n_items())
            .filter_map(|position| {
                selection
                    .item(position)
                    .and_downcast::<PigouneAssetObject>()
            })
            .collect()
    }

    pub fn remove_assets(&self, ids: &[AssetId]) {
        let imp = self.imp();
        let leaving: HashSet<AssetId> = ids.iter().copied().collect();
        let store = &imp.assets;
        let mut runs: Vec<(u32, u32)> = Vec::new();
        let mut removed: Vec<PigouneAssetObject> = Vec::new();
        for position in 0..store.n_items() {
            let Some(asset) = store.item(position).and_downcast::<PigouneAssetObject>() else {
                continue;
            };
            if !leaving.contains(&asset.id()) {
                continue;
            }
            match runs.last_mut() {
                Some((start, length)) if *start + *length == position => *length += 1,
                _ => runs.push((position, 1)),
            }
            removed.push(asset);
        }
        if runs.is_empty() {
            return;
        }
        imp.removing.set(true);
        let remove_runs = || {
            for (start, length) in runs.into_iter().rev() {
                store.splice(start, length, &[] as &[PigouneAssetObject]);
            }
        };
        match self.mosaic_view() {
            Some(mosaic) => mosaic.lay_out_once_after(remove_runs),
            None => remove_runs(),
        }
        self.share_edits_of_replaced(&removed, &[]);
        imp.removing.set(false);
        let callback = imp.selection_callback.borrow().clone();
        if let Some(callback) = callback {
            callback(self.selected_assets());
        }
    }

    fn sorts_by_relations(&self) -> bool {
        matches!(
            self.imp().sort_order.get().criterion,
            SortCriterion::Tags | SortCriterion::Collections
        )
    }

    pub fn load_relations_when_sorting_by_them(&self) {
        if !self.sorts_by_relations() {
            return;
        }
        let imp = self.imp();
        let assets: Vec<PigouneAssetObject> =
            imp.assets.iter::<PigouneAssetObject>().flatten().collect();
        imp.relations.load_now(&assets);
    }

    pub fn resort_after_favorites_changed(&self) {
        if self.imp().sort_order.get().criterion == SortCriterion::Favorite {
            self.resort();
        }
    }

    pub fn resort(&self) {
        self.sort_again();
        self.follow_selection_later();
    }

    pub fn resort_as_arranged(&self) {
        self.load_relations_when_sorting_by_them();
        self.sort_again();
    }

    pub fn resort_once_released(&self) {
        let Some(root) = self.root() else {
            self.resort();
            return;
        };
        let button = gtk::EventControllerLegacy::new();
        button.set_propagation_phase(gtk::PropagationPhase::Capture);
        button.connect_event(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, event| {
                match event.event_type() {
                    gdk::EventType::ButtonPress | gdk::EventType::TouchBegin => {
                        grid.keep_order_while_pressed();
                    }
                    gdk::EventType::ButtonRelease
                    | gdk::EventType::TouchEnd
                    | gdk::EventType::TouchCancel => grid.resort_after_clicks(),
                    _ => {}
                }
                glib::Propagation::Proceed
            }
        ));
        root.add_controller(button.clone());
        if let Some(earlier) = self.imp().awaited_release.replace(Some(button)) {
            forget_controller(&earlier);
        }
    }

    pub(crate) fn keep_order_while_pressed(&self) {
        if let Some(sort) = self.imp().delayed_sort.take() {
            sort.remove();
        }
    }

    pub(crate) fn resort_after_clicks(&self) {
        self.keep_order_while_pressed();
        let between_clicks = u64::try_from(self.settings().gtk_double_click_time()).unwrap_or(0);
        let sort = glib::timeout_add_local_once(
            Duration::from_millis(between_clicks) + AFTER_A_DOUBLE_CLICK,
            glib::clone!(
                #[weak(rename_to = grid)]
                self,
                move || {
                    grid.imp().delayed_sort.take();
                    if grid.is_text_being_typed() {
                        grid.resort_after_clicks();
                        return;
                    }
                    if let Some(button) = grid.imp().awaited_release.take() {
                        forget_controller(&button);
                    }
                    grid.sort_again();
                }
            ),
        );
        self.imp().delayed_sort.replace(Some(sort));
    }

    fn is_text_being_typed(&self) -> bool {
        self.root()
            .and_then(|root| root.focus())
            .is_some_and(|widget| widget.is::<gtk::Text>() || widget.is::<gtk::TextView>())
    }

    fn resort_in_place(&self) {
        let before = self.visible_assets();
        self.sort_again();
        if self.visible_assets() != before {
            self.follow_selection_later();
        }
    }

    fn sort_again(&self) {
        if let Some(sorter) = self.imp().sorter.borrow().as_ref() {
            sorter.changed(gtk::SorterChange::Different);
        }
    }

    pub fn select_asset(&self, id: AssetId) {
        self.select_assets(&[id]);
    }

    pub fn select_assets(&self, ids: &[AssetId]) {
        self.select_assets_in_place(ids);
        self.follow_selection_later();
    }

    pub fn select_assets_in_place(&self, ids: &[AssetId]) {
        let Some(selection) = self.selection() else {
            return;
        };
        let wanted: HashSet<AssetId> = ids.iter().copied().collect();
        let chosen = gtk::Bitset::new_empty();
        for position in 0..selection.n_items() {
            let is_wanted = selection
                .item(position)
                .and_downcast::<PigouneAssetObject>()
                .is_some_and(|asset| wanted.contains(&asset.id()));
            if is_wanted {
                chosen.add(position);
            }
        }
        let everything = gtk::Bitset::new_range(0, selection.n_items());
        selection.set_selection(&chosen, &everything);
    }

    pub fn thumbnail_bounds(
        &self,
        id: AssetId,
        target: &impl IsA<gtk::Widget>,
    ) -> Option<graphene::Rect> {
        if self.is_listing() {
            return self.list_thumbnail_bounds(id, target);
        }
        if self.is_mosaic() {
            return self.mosaic_thumbnail_bounds(id, target);
        }
        let grid_view = self.imp().grid_view.get();
        let visible_area = grid_view.compute_bounds(target)?;
        let mut cell = grid_view.first_child();
        while let Some(current) = cell {
            let tile = current
                .first_child()
                .and_downcast::<PigouneAssetTile>()
                .filter(|tile| tile.asset().is_some_and(|asset| asset.id() == id));
            if let Some(tile) = tile {
                return tile
                    .drawn_thumbnail(target)
                    .filter(|bounds| visible_area.contains_rect(bounds));
            }
            cell = current.next_sibling();
        }
        None
    }

    pub fn reveal_asset(&self, id: AssetId) {
        let Some(selection) = self.selection() else {
            return;
        };
        let position = (0..selection.n_items()).find(|position| {
            selection
                .item(*position)
                .and_downcast::<PigouneAssetObject>()
                .is_some_and(|asset| asset.id() == id)
        });
        if let Some(position) = position {
            self.stop_returning();
            self.scroll_to_row(position, gtk::ListScrollFlags::FOCUS);
        }
    }

    pub fn point_out_selected_next(&self) {
        let selected: HashSet<AssetId> = self
            .selected_assets()
            .iter()
            .map(PigouneAssetObject::id)
            .collect();
        let Some(selection) = self.selection() else {
            return;
        };
        let Some(first) =
            (0..selection.n_items()).find(|position| selection.is_selected(*position))
        else {
            return;
        };
        self.scroll_to_row(first, gtk::ListScrollFlags::FOCUS);
        let grid = self.downgrade();
        found_flash::flash_after_previous(move || {
            grid.upgrade()
                .is_none_or(|grid| grid.flash_tiles_of(&selected))
        });
    }

    fn flash_tiles_of(&self, ids: &HashSet<AssetId>) -> bool {
        if self.is_listing() {
            return self.flash_rows_of(ids);
        }
        if self.is_mosaic() {
            return self.flash_mosaic_of(ids);
        }
        let mut flashed = false;
        let mut child = self.imp().grid_view.first_child();
        while let Some(cell) = child {
            let wanted_tile = cell
                .first_child()
                .and_downcast::<PigouneAssetTile>()
                .filter(|tile| tile.asset().is_some_and(|asset| ids.contains(&asset.id())));
            if let Some(tile) = wanted_tile.filter(|_| cell.is_mapped()) {
                found_flash::flash(tile.frame().upcast_ref());
                flashed = true;
            }
            child = cell.next_sibling();
        }
        flashed
    }

    fn follow_selection_later(&self) {
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move || grid.follow_selection()
        ));
    }

    fn follow_selection(&self) {
        let Some(selection) = self.selection() else {
            return;
        };
        if selection.n_items() == 0 {
            return;
        }
        let chosen = selection.selection();
        if chosen.is_empty() {
            self.scroll_to_row(0, gtk::ListScrollFlags::NONE);
        } else {
            self.scroll_to_row(chosen.minimum(), gtk::ListScrollFlags::FOCUS);
        }
    }

    pub fn first_asset(&self) -> Option<PigouneAssetObject> {
        self.selection()?.item(0).and_downcast()
    }

    pub fn count(&self) -> usize {
        usize::try_from(self.imp().assets.n_items()).unwrap_or(usize::MAX)
    }

    pub fn is_empty(&self) -> bool {
        self.imp().assets.n_items() == 0
    }

    pub fn thumbnails(&self) -> Rc<ThumbnailCache> {
        Rc::clone(&self.imp().thumbnails)
    }

    pub fn connect_selection_changed(&self, callback: impl Fn(Vec<PigouneAssetObject>) + 'static) {
        let Some(selection) = self.selection() else {
            return;
        };
        let callback: SelectionCallback = Rc::new(callback);
        self.imp()
            .selection_callback
            .replace(Some(Rc::clone(&callback)));
        let on_items = Rc::clone(&callback);
        selection.connect_selection_changed(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |_, _, _| {
                if !grid.imp().removing.get() {
                    callback(grid.selected_assets());
                }
            }
        ));
        selection.connect_items_changed(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |_, _, _, _| {
                if !grid.imp().removing.get() {
                    on_items(grid.selected_assets());
                }
            }
        ));
    }

    pub fn selection(&self) -> Option<gtk::MultiSelection> {
        self.imp()
            .grid_view
            .model()
            .and_downcast::<gtk::MultiSelection>()
    }

    pub fn connect_preview_requested(&self, callback: impl Fn(Option<u32>) + 'static) {
        let callback: PreviewCallback = Rc::new(callback);
        self.imp()
            .preview_requested
            .replace(Some(Rc::clone(&callback)));
        if let Some(view) = self.list_view() {
            self.open_preview_from_rows(&view);
        }
        if let Some(view) = self.mosaic_view() {
            self.open_preview_from_mosaic(&view);
        }
        let grid_view = &self.imp().grid_view;
        let on_activate = Rc::clone(&callback);
        grid_view.connect_activate(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |_, position| {
                if grid.imp().held_item.borrow().is_none() {
                    on_activate(Some(position));
                }
            }
        ));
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
        grid_view.add_controller(space);
    }

    pub fn connect_rename_requested(&self, callback: impl Fn() + 'static) {
        let callback: Rc<dyn Fn()> = Rc::new(callback);
        self.imp()
            .rename_requested
            .replace(Some(Rc::clone(&callback)));
        if let Some(view) = self.list_view() {
            self.add_row_rename_keys(&view);
        }
        if let Some(view) = self.mosaic_view() {
            self.add_row_rename_keys(&view);
        }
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
                    gdk::Key::F2 => callback(),
                    gdk::Key::Escape => grid.escape(),
                    _ => return glib::Propagation::Proceed,
                }
                glib::Propagation::Stop
            }
        ));
        self.imp().grid_view.add_controller(keys);
    }

    pub fn connect_trash_requested(&self, callback: impl Fn() + 'static) {
        let callback: Rc<dyn Fn()> = Rc::new(callback);
        self.imp()
            .trash_requested
            .replace(Some(Rc::clone(&callback)));
        if let Some(view) = self.list_view() {
            self.add_row_trash_key(&view);
        }
        if let Some(view) = self.mosaic_view() {
            self.add_row_trash_key(&view);
        }
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            if key == gdk::Key::Delete && held(modifiers).is_empty() {
                callback();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        self.imp().grid_view.add_controller(keys);
    }

    pub fn reveal_selected(&self) {
        self.follow_selection();
    }

    pub fn focus_selected_later(&self) {
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move || {
                grid.focus_active_view();
                grid.follow_selection();
            }
        ));
    }

    pub fn forget_thumbnails(&self) {
        self.imp().thumbnails.forget_all();
    }

    fn unselect_on_empty_click(&self) {
        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_PRIMARY)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |gesture, _, x, y| {
                grid.restore_held_item();
                let hit = grid.hit_at(x, y);
                let on_empty_space = !matches!(hit, Hit::Thumbnail(_));
                if let Hit::InertName(tile) = &hit {
                    grid.hold_back_item_of(tile);
                }
                if on_empty_space {
                    grid.take_focus_from_elsewhere();
                }
                let extending = gesture
                    .current_event_state()
                    .intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK);
                if !extending
                    && on_empty_space
                    && let Some(selection) = grid.selection()
                {
                    selection.unselect_all();
                }
            }
        ));
        self.restore_item_when_press_ends(&click);
        self.imp().grid_view.add_controller(click);
    }

    fn restore_item_when_press_ends(&self, click: &gtk::GestureClick) {
        click.connect_end(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |_, _| grid.restore_held_item()
        ));
        click.connect_cancel(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |_, _| grid.restore_held_item()
        ));
        click.connect_unpaired_release(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |_, _, _, _, _| grid.restore_held_item()
        ));
    }

    fn mark_inert_names(&self) {
        self.connect_names_clickable_notify(|grid| {
            let grid_view = &grid.imp().grid_view;
            if grid.names_clickable() {
                grid_view.remove_css_class("names-inert");
            } else {
                grid_view.add_css_class("names-inert");
            }
        });
    }

    fn take_focus_from_elsewhere(&self) {
        let grid_view = &self.imp().grid_view;
        let focus_is_inside = self
            .root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| {
                focus == *grid_view.upcast_ref::<gtk::Widget>() || focus.is_ancestor(&**grid_view)
            });
        if !focus_is_inside {
            grid_view.grab_focus();
        }
    }

    fn lasso_only_from_empty_space(&self) {
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |motion, x, y| {
                let pressing = motion
                    .current_event_state()
                    .intersects(gdk::ModifierType::BUTTON1_MASK);
                let on_empty_space = grid.is_empty_space_at(x, y);
                if !pressing && grid.imp().grid_view.enables_rubberband() != on_empty_space {
                    glib::idle_add_local_once(glib::clone!(
                        #[weak]
                        grid,
                        move || grid.imp().grid_view.set_enable_rubberband(on_empty_space)
                    ));
                }
            }
        ));
        self.imp().grid_view.add_controller(motion);
    }

    fn tile_at(&self, x: f64, y: f64) -> Option<(PigouneAssetTile, bool)> {
        let widget = self.imp().grid_view.pick(x, y, gtk::PickFlags::DEFAULT)?;
        let tile = widget
            .ancestor(PigouneAssetTile::static_type())
            .and_downcast::<PigouneAssetTile>()?;
        let frame = tile.frame().upcast::<gtk::Widget>();
        let on_frame = widget == frame || widget.is_ancestor(&frame);
        Some((tile, on_frame))
    }

    fn hit_at(&self, x: f64, y: f64) -> Hit {
        let Some((tile, on_frame)) = self.tile_at(x, y) else {
            return Hit::Space;
        };
        let Some(asset) = tile.asset() else {
            return Hit::Space;
        };
        if !on_frame && !self.names_clickable() {
            Hit::InertName(tile)
        } else {
            Hit::Thumbnail(asset)
        }
    }

    fn is_empty_space_at(&self, x: f64, y: f64) -> bool {
        !matches!(self.hit_at(x, y), Hit::Thumbnail(_))
    }

    fn hold_back_item_of(&self, tile: &PigouneAssetTile) {
        let Some(item) = tile.list_item() else {
            return;
        };
        item.set_selectable(false);
        item.set_activatable(false);
        tile.frame().add_css_class("held");
        self.imp().held_item.replace(Some(item.downgrade()));
        self.imp().grid_view.set_enable_rubberband(true);
    }

    fn restore_held_item(&self) {
        let held = self.imp().held_item.take();
        if let Some(item) = held.and_then(|item| item.upgrade()) {
            item.set_selectable(true);
            item.set_activatable(true);
            if let Some(tile) = item.child().and_downcast::<PigouneAssetTile>() {
                tile.frame().remove_css_class("held");
            }
        }
    }

    pub fn connect_context_menu_requested(&self, callback: impl Fn() -> gio::MenuModel + 'static) {
        let callback: Rc<dyn Fn() -> gio::MenuModel> = Rc::new(callback);
        self.imp()
            .menu_requested
            .replace(Some(Rc::clone(&callback)));
        if let Some(view) = self.list_view() {
            self.add_row_context_menu(&view);
        }
        if let Some(view) = self.mosaic_view() {
            self.add_mosaic_context_menu(&view);
        }
        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_SECONDARY)
            .build();
        let on_click = Rc::clone(&callback);
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |gesture, _, x, y| {
                if grid.show_context_menu(x, y, &*on_click) {
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                }
            }
        ));
        self.imp().grid_view.add_controller(click);

        let long_press = gtk::GestureLongPress::builder().touch_only(true).build();
        let on_long_press = Rc::clone(&callback);
        long_press.connect_pressed(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |gesture, x, y| {
                if grid.show_context_menu(x, y, &*on_long_press) {
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                }
            }
        ));
        self.imp().grid_view.add_controller(long_press);

        let menu_keys = gtk::ShortcutController::new();
        menu_keys.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string(MENU_KEYS),
            Some(gtk::CallbackAction::new(glib::clone!(
                #[weak(rename_to = grid)]
                self,
                #[upgrade_or]
                glib::Propagation::Proceed,
                move |_, _| {
                    if grid.show_context_menu_for_focus(&*callback) {
                        glib::Propagation::Stop
                    } else {
                        glib::Propagation::Proceed
                    }
                }
            ))),
        ));
        self.imp().grid_view.add_controller(menu_keys);
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "pointer coordinates inside the grid fit in an i32"
    )]
    fn show_context_menu(&self, x: f64, y: f64, menu_model: &dyn Fn() -> gio::MenuModel) -> bool {
        let imp = self.imp();
        let Hit::Thumbnail(asset) = self.hit_at(x, y) else {
            return false;
        };
        let Some(point) = imp.grid_view.compute_point(
            &*imp.grid_box,
            &gtk::graphene::Point::new(x as f32, y as f32),
        ) else {
            return false;
        };
        let pointing_to = gdk::Rectangle::new(point.x() as i32, point.y() as i32, 1, 1);
        self.pop_up_menu_for(&asset, &pointing_to, menu_model);
        true
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "tile bounds inside the grid fit in an i32"
    )]
    fn show_context_menu_for_focus(&self, menu_model: &dyn Fn() -> gio::MenuModel) -> bool {
        let imp = self.imp();
        let Some(tile) = self.focused_tile() else {
            return false;
        };
        let (Some(asset), Some(bounds)) = (tile.asset(), tile.compute_bounds(&*imp.grid_box))
        else {
            return false;
        };
        let pointing_to = gdk::Rectangle::new(
            bounds.x() as i32,
            bounds.y() as i32,
            bounds.width() as i32,
            bounds.height() as i32,
        );
        self.pop_up_menu_for(&asset, &pointing_to, menu_model);
        true
    }

    fn focused_tile(&self) -> Option<PigouneAssetTile> {
        let focus = self.root()?.focus()?;
        if !focus.is_ancestor(&*self.imp().grid_view) {
            return None;
        }
        focus
            .downcast_ref::<PigouneAssetTile>()
            .cloned()
            .or_else(|| focus.first_child().and_downcast::<PigouneAssetTile>())
    }

    fn refocus_after_the_menu(&self) {
        self.imp().context_menu.connect_closed(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |_| {
                glib::idle_add_local_once(glib::clone!(
                    #[weak]
                    grid,
                    move || {
                        if grid.is_mapped() && !grid.is_focus_wanted_elsewhere() {
                            grid.focus_active_view();
                        }
                    }
                ));
            }
        ));
    }

    pub fn focus_later(&self) {
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move || grid.focus_active_view()
        ));
    }

    fn is_focus_wanted_elsewhere(&self) -> bool {
        self.root()
            .and_then(|root| root.focus())
            .is_some_and(|widget| {
                widget.is::<gtk::Text>() || widget.ancestor(adw::Dialog::static_type()).is_some()
            })
    }

    fn pop_up_menu_for(
        &self,
        asset: &PigouneAssetObject,
        pointing_to: &gdk::Rectangle,
        menu_model: &dyn Fn() -> gio::MenuModel,
    ) {
        let is_selected = self
            .selected_assets()
            .iter()
            .any(|selected| selected.id() == asset.id());
        if !is_selected {
            self.select_asset(asset.id());
        }
        let menu = &self.imp().context_menu;
        menu.set_menu_model(Some(&menu_model()));
        context_menu::open_on(menu, pointing_to);
    }

    fn make_draggable(&self, tile: &PigouneAssetTile) {
        let source = gtk::DragSource::builder()
            .actions(gdk::DragAction::MOVE | gdk::DragAction::COPY)
            .build();
        source.connect_prepare(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            #[weak]
            tile,
            #[upgrade_or]
            None,
            move |source, _, _| {
                if source.drag().is_some() || grid.imp().held_item.borrow().is_some() {
                    return None;
                }
                let dragged = grid.assets_dragged_from(&tile.asset()?);
                grid.content_once_ready(source, dragged)
            }
        ));
        source.connect_drag_begin(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            #[weak]
            tile,
            move |source, drag| {
                grid.show_drag_icon(source, drag, &tile.picture(), tile.asset().as_ref());
                once_dropped(source, drag, move || grid.make_draggable(&tile));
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
        tile.add_controller(source);
    }

    pub fn thumbnail_cache(&self) -> Rc<ThumbnailCache> {
        self.imp().thumbnails.clone()
    }

    pub fn connect_export_copies(&self, export: impl Fn(&[AssetId]) -> DragFiles + 'static) {
        self.imp().export_copies.replace(Some(Rc::new(export)));
    }

    fn content_once_ready(
        &self,
        source: &gtk::DragSource,
        dragged: Vec<AssetId>,
    ) -> Option<gdk::ContentProvider> {
        let content = self.drag_content(dragged);
        if content.is_none() {
            source.set_state(gtk::EventSequenceState::Claimed);
            self.imp().waiting_source.set(Some(source));
            self.keep_waiting_tile(source.widget().as_ref());
        }
        content
    }

    pub(crate) fn drag_content(&self, dragged: Vec<AssetId>) -> Option<gdk::ContentProvider> {
        let waiting = self.imp().drag_preparation.take();
        let files = match waiting {
            Some((ids, preparation)) if ids == dragged => {
                match preparation.within(Duration::ZERO) {
                    DragFiles::Preparing(preparation) => {
                        let waiting = Some((dragged, preparation));
                        self.imp().drag_preparation.replace(waiting);
                        return None;
                    }
                    files => files,
                }
            }
            other => {
                if let Some((_, preparation)) = other {
                    self.stop_preparing(preparation);
                }
                let export = self.imp().export_copies.borrow().clone();
                export.map(|export| export(&dragged)).unwrap_or_default()
            }
        };
        if let DragFiles::Preparing(preparation) = files {
            self.wait_for_drag_files(dragged, preparation);
            return None;
        }
        self.set_cursor(None);
        self.keep_waiting_tile(None);
        let offered = files.provider(&host_path::documents_mount());
        let content = drag_content::drag_provider(dragged, offered);
        self.imp().drag_files.replace(files);
        self.imp().drag_offer.set(Some(&content));
        Some(content)
    }

    fn wait_for_drag_files(&self, dragged: Vec<AssetId>, preparation: Preparation) {
        let done = preparation.done();
        self.imp()
            .drag_preparation
            .replace(Some((dragged, preparation)));
        self.set_cursor_from_name(Some("progress"));
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            async move {
                let _ = done.recv().await;
                let waiting = grid.imp().drag_preparation.borrow();
                let is_this_one = waiting
                    .as_ref()
                    .is_some_and(|(_, preparation)| preparation.done().same_channel(&done));
                drop(waiting);
                if is_this_one {
                    grid.set_cursor_from_name(Some("grabbing"));
                }
            }
        ));
    }

    fn follow_release(&self, source: &gtk::DragSource) {
        source.connect_end(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |_, _| grid.release_the_drag()
        ));
        source.connect_cancel(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |_, _| grid.give_up_drag_files()
        ));
    }

    pub(crate) fn release_the_drag(&self) {
        let Some((_, preparation)) = self.imp().drag_preparation.take() else {
            return;
        };
        self.show_no_waiting_drag();
        let Some(preparation) = preparation.unless_failed() else {
            return;
        };
        self.stop_preparing(preparation);
        if let Some(tell) = self.imp().dragged_too_early.borrow().as_ref() {
            tell();
        }
    }

    pub fn connect_dragged_too_early(&self, tell: impl Fn() + 'static) {
        self.imp().dragged_too_early.replace(Some(Box::new(tell)));
    }

    pub(crate) fn give_up_drag_files(&self) {
        if let Some((_, preparation)) = self.imp().drag_preparation.take() {
            self.stop_preparing(preparation);
            self.show_no_waiting_drag();
        }
    }

    fn show_no_waiting_drag(&self) {
        self.set_cursor(None);
        self.keep_waiting_tile(None);
    }

    fn stop_preparing(&self, preparation: Preparation) {
        self.imp()
            .drag_given_up
            .replace(Some(preparation.give_up()));
    }

    pub fn forget_drag_of_the_previous_library(&self) {
        self.cancel_waiting_drag();
        self.imp().drag_given_up.take();
    }

    pub fn drag_given_up(&self) -> Option<Cleared> {
        self.imp().drag_given_up.borrow().clone()
    }

    fn keep_waiting_tile(&self, thumbnail: Option<&gtk::Widget>) {
        if let Some(view) = self.mosaic_view() {
            view.keep_tile_of(thumbnail);
        }
    }

    pub(crate) fn escape(&self) {
        if self.cancel_waiting_drag() {
            return;
        }
        if let Some(selection) = self.selection() {
            selection.unselect_all();
        }
    }

    fn cancel_waiting_drag(&self) -> bool {
        if self.imp().drag_preparation.borrow().is_none() {
            return false;
        }
        if let Some(source) = self.imp().waiting_source.upgrade() {
            source.reset();
        }
        self.give_up_drag_files();
        true
    }

    fn is_the_last_offer(&self, content: &gdk::ContentProvider) -> bool {
        self.imp().drag_offer.upgrade().as_ref() == Some(content)
    }

    pub fn take_drag_copies(&self) -> Vec<PathBuf> {
        self.imp().drag_files.take().into_copies()
    }

    pub fn show_drag_caption(&self, markup: Option<&str>) {
        if let Some(caption) = self.imp().drag_caption.borrow().as_ref() {
            caption.set_visible(markup.is_some());
            caption.set_markup(markup.unwrap_or_default());
        }
    }

    fn show_drag_icon(
        &self,
        source: &gtk::DragSource,
        drag: &gdk::Drag,
        picture: &gtk::Picture,
        grabbed: Option<&PigouneAssetObject>,
    ) {
        let selected = self.selected_assets();
        let several = selected.len() > 1
            && grabbed
                .as_ref()
                .is_some_and(|grabbed| selected.iter().any(|asset| asset.id() == grabbed.id()));
        let front = picture
            .paintable()
            .unwrap_or_else(|| gtk::WidgetPaintable::new(Some(picture)).upcast());
        let mut layers = vec![front];
        let mut count = 1;
        if several {
            let thumbnails = &self.imp().thumbnails;
            layers.extend(
                selected
                    .iter()
                    .filter(|asset| {
                        grabbed
                            .as_ref()
                            .is_none_or(|grabbed| grabbed.id() != asset.id())
                    })
                    .filter_map(|asset| thumbnails.remembered(asset.id()))
                    .map(Cast::upcast::<gdk::Paintable>),
            );
            count = selected.len();
        }
        if let Some(icon) = drag_icon::stack_icon(self, &layers, count) {
            let caption = drag_icon::caption_label();
            let widget = drag_icon::icon_widget(&icon, &caption);
            gtk::DragIcon::for_drag(drag).set_child(Some(&widget));
            drag.set_hotspot(drag_icon::hotspot_x(&icon), icon.hot_y);
            self.imp().drag_caption.replace(Some(caption));
        } else {
            let icon = gtk::WidgetPaintable::new(Some(picture));
            source.set_icon(Some(&icon), picture.width() / 2, picture.height() / 2);
        }
    }

    fn assets_dragged_from(&self, asset: &PigouneAssetObject) -> Vec<AssetId> {
        let selected: Vec<AssetId> = self
            .selected_assets()
            .iter()
            .map(PigouneAssetObject::id)
            .collect();
        if selected.contains(&asset.id()) {
            std::iter::once(asset.id())
                .chain(selected.into_iter().filter(|id| *id != asset.id()))
                .collect()
        } else {
            self.select_asset(asset.id());
            vec![asset.id()]
        }
    }

    fn set_up_grid(&self) {
        let imp = self.imp();
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |_, item| {
                if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
                    let tile = PigouneAssetTile::new();
                    grid.bind_property("tile-size", &tile.thumbnail_space(), "smallest-side")
                        .sync_create()
                        .build();
                    grid.bind_property("tile-size", &tile.favorite_badge(), "pixel-size")
                        .transform_to(|_, size: i32| Some(favorite_badge_size(size)))
                        .sync_create()
                        .build();
                    grid.bind_property("show-names", &tile.name_label(), "visible")
                        .sync_create()
                        .build();
                    grid.bind_property("animate-on-hover", &tile, "animates-on-hover")
                        .sync_create()
                        .build();
                    grid.bind_property("names-clickable", &tile, "inert-name")
                        .transform_to(|_, clickable: bool| Some(!clickable))
                        .sync_create()
                        .build();
                    grid.bind_property("show-formats", &tile, "shows-format")
                        .sync_create()
                        .build();
                    grid.make_draggable(&tile);
                    tile.bind_property("description", item, "accessible-label")
                        .sync_create()
                        .build();
                    tile.attach_list_item(item);
                    item.set_child(Some(&tile));
                }
            }
        ));
        let thumbnails = Rc::clone(&imp.thumbnails);
        factory.connect_bind(move |_, item| {
            let Some((tile, asset)) = tile_and_asset(item) else {
                return;
            };
            if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
                item.set_selectable(true);
                item.set_activatable(true);
            }
            tile.frame().remove_css_class("held");
            tile.show_asset(&asset, &thumbnails);
        });
        factory.connect_unbind(|_, item| {
            if let Some((tile, _)) = tile_and_asset(item) {
                tile.forget_asset();
            }
        });

        imp.grid_view.set_factory(Some(&factory));
        let sort_order = Rc::clone(&imp.sort_order);
        let places = Rc::clone(&imp.places);
        let sorter = gtk::CustomSorter::new(move |first, second| {
            let (Some(first), Some(second)) = (
                first.downcast_ref::<PigouneAssetObject>(),
                second.downcast_ref::<PigouneAssetObject>(),
            ) else {
                return gtk::Ordering::Equal;
            };
            if let Some(places) = places.borrow().as_ref() {
                return hand_order::compare(places, first.asset(), second.asset()).into();
            }
            let (first_key, second_key) = (first.name_key(), second.name_key());
            let (first_tags, second_tags) = (first.tags_key(), second.tags_key());
            let (first_collections, second_collections) =
                (first.collections_key(), second.collections_key());
            sort_order
                .get()
                .compare(
                    &SortedAsset {
                        asset: first.asset(),
                        name_key: &*first_key,
                        favorite: first.favorite(),
                        tags: first_tags.as_deref(),
                        collections: first_collections.as_deref(),
                    },
                    &SortedAsset {
                        asset: second.asset(),
                        name_key: &*second_key,
                        favorite: second.favorite(),
                        tags: second_tags.as_deref(),
                        collections: second_collections.as_deref(),
                    },
                )
                .into()
        });
        imp.sorter.replace(Some(sorter.clone()));
        let sorted_assets = gtk::SortListModel::new(Some(imp.assets.clone()), Some(sorter));
        let selection = gtk::MultiSelection::new(Some(sorted_assets));
        imp.grid_view.set_enable_rubberband(true);
        imp.grid_view.set_model(Some(&selection));
    }
}

impl PigouneAssetGrid {
    fn follow_visible_width(&self) {
        self.imp()
            .scrolled_window
            .hadjustment()
            .connect_page_size_notify(glib::clone!(
                #[weak(rename_to = grid)]
                self,
                move |_| grid.fit_columns()
            ));
    }

    fn fit_columns(&self) {
        let wanted = grid_columns::column_count(
            self.imp().scrolled_window.width(),
            self.tile_size() + SPACE_AROUND_THUMBNAIL,
        );
        if self.imp().grid_view.max_columns() == wanted {
            return;
        }
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move || grid.imp().grid_view.set_max_columns(wanted)
        ));
    }

    pub fn link_size_adjustment(&self, adjustment: &gtk::Adjustment) {
        self.bind_property("tile-size", adjustment, "value")
            .transform_to(|_, size: i32| Some(f64::from(size)))
            .transform_from(|_, value: f64| Some(whole_pixels(value)))
            .bidirectional()
            .sync_create()
            .build();
    }

    fn resize_with_control_scroll(&self, view: &gtk::ScrolledWindow) {
        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        scroll.set_propagation_phase(gtk::PropagationPhase::Capture);
        scroll.connect_scroll(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |controller, _, vertical| {
                if !controller
                    .current_event_state()
                    .contains(gdk::ModifierType::CONTROL_MASK)
                {
                    grid.imp().size_wheel.borrow_mut().stopped();
                    return glib::Propagation::Proceed;
                }
                grid.resize_by_scrolling(vertical, controller.unit());
                glib::Propagation::Stop
            }
        ));
        scroll.connect_scroll_end(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |_| grid.imp().size_wheel.borrow_mut().stopped()
        ));
        view.add_controller(scroll);
    }

    fn resize_by_scrolling(&self, vertical: f64, unit: gdk::ScrollUnit) {
        if !self.is_mosaic() && !self.is_listing() {
            let change = whole_pixels(-vertical * PIXELS_PER_SCROLL_STEP);
            self.resize_tiles(self.tile_size() + change);
            return;
        }
        let steps = self
            .imp()
            .size_wheel
            .borrow_mut()
            .steps_after(vertical, unit);
        if steps == 0 {
            return;
        }
        if self.is_mosaic() {
            self.step_mosaic_rows(steps);
        } else {
            self.step_list_thumbnails(steps);
        }
    }
}

fn allowed_tile_size(size: i32) -> i32 {
    size.clamp(SMALLEST_TILE_SIZE, LARGEST_TILE_SIZE)
}

fn next_larger_step(size: i32) -> i32 {
    (size / TILE_SIZE_STEP + 1) * TILE_SIZE_STEP
}

fn next_smaller_step(size: i32) -> i32 {
    (size - 1) / TILE_SIZE_STEP * TILE_SIZE_STEP
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "tile sizes and scroll steps are a few hundred pixels at most"
)]
fn whole_pixels(value: f64) -> i32 {
    value.round() as i32
}

enum Hit {
    Space,
    InertName(PigouneAssetTile),
    Thumbnail(PigouneAssetObject),
}

fn tile_and_asset(item: &glib::Object) -> Option<(PigouneAssetTile, PigouneAssetObject)> {
    let item = item.downcast_ref::<gtk::ListItem>()?;
    let tile = item.child().and_downcast::<PigouneAssetTile>()?;
    let asset = item.item().and_downcast::<PigouneAssetObject>()?;
    Some((tile, asset))
}

impl Default for PigouneAssetGrid {
    fn default() -> Self {
        glib::Object::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        FRAME_PADDING, GAP_BETWEEN_TILES, SPACE_AROUND_THUMBNAIL, allowed_tile_size,
        next_larger_step, next_smaller_step,
    };

    #[test]
    fn requested_sizes_stay_within_the_allowed_range() {
        assert_eq!(allowed_tile_size(272), 256);
        assert_eq!(allowed_tile_size(next_larger_step(256)), 256);
        assert_eq!(allowed_tile_size(next_smaller_step(64)), 64);
        assert_eq!(allowed_tile_size(40), 64);
        assert_eq!(allowed_tile_size(150), 150);
    }

    #[test]
    fn space_around_a_thumbnail_matches_the_style_and_the_tile_layout() {
        let style = include_str!("../ui/style.css");
        let tile = include_str!("../ui/asset-tile.blp");
        assert!(style.contains(&format!("border-spacing: {GAP_BETWEEN_TILES}px;")));
        assert!(style.contains(&format!("padding: {}px;", GAP_BETWEEN_TILES / 2)));
        assert_eq!(
            tile.matches(&format!("margin-top: {FRAME_PADDING};"))
                .count(),
            2
        );
        assert_eq!(
            SPACE_AROUND_THUMBNAIL,
            2 * FRAME_PADDING + GAP_BETWEEN_TILES
        );
    }

    #[test]
    fn steps_land_on_multiples_of_32() {
        assert_eq!(next_larger_step(128), 160);
        assert_eq!(next_larger_step(100), 128);
        assert_eq!(next_smaller_step(128), 96);
        assert_eq!(next_smaller_step(100), 96);
    }
}
