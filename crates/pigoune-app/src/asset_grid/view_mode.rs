use std::cell::Cell;
use std::rc::Rc;

use adw::subclass::prelude::*;
use gtk::glib;
use gtk::prelude::*;

use super::PigouneAssetGrid;
use crate::analysis_pace::Activity;
use crate::asset_list::AssetList;
use crate::asset_object::PigouneAssetObject;
use crate::asset_sort::SortCriterion;

const GRID_VIEW_PAGE: &str = "grid";
const LIST_VIEW_PAGE: &str = "list";
pub const MOSAIC_VIEW_PAGE: &str = "mosaic";
pub const LIST_MODE: &str = "list";
pub const MOSAIC_MODE: &str = "mosaic";

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActiveView {
    Grid,
    List,
    Mosaic,
}

const FRAMES_TO_SETTLE: u32 = 20;
const SAME_PLACE: f64 = 1.0;

impl ActiveView {
    fn of_mode(mode: &str) -> Self {
        match mode {
            LIST_MODE => Self::List,
            MOSAIC_MODE => Self::Mosaic,
            _ => Self::Grid,
        }
    }

    fn page(self) -> &'static str {
        match self {
            Self::Grid => GRID_VIEW_PAGE,
            Self::List => LIST_VIEW_PAGE,
            Self::Mosaic => MOSAIC_VIEW_PAGE,
        }
    }
}

impl PigouneAssetGrid {
    pub fn is_listing(&self) -> bool {
        self.active_view() == ActiveView::List
    }

    fn active_view(&self) -> ActiveView {
        match self.imp().view_stack.visible_child_name().as_deref() {
            Some(LIST_VIEW_PAGE) => ActiveView::List,
            Some(MOSAIC_VIEW_PAGE) => ActiveView::Mosaic,
            _ => ActiveView::Grid,
        }
    }

    pub(super) fn show_view(&self, mode: &str) {
        let wanted = ActiveView::of_mode(mode);
        if wanted == self.active_view() {
            return;
        }
        let imp = self.imp();
        let fraction = self.scrolled_fraction();
        let had_focus = self.holds_focus();
        self.release_inactive_models();
        match wanted {
            ActiveView::List => self.list().show_model(self.selection().as_ref()),
            ActiveView::Mosaic => {
                self.mosaic().view.show_model(self.selection().as_ref());
            }
            ActiveView::Grid => {}
        }
        imp.view_stack.set_visible_child_name(wanted.page());
        self.show_footer(wanted == ActiveView::List);
        self.scroll_to_fraction_later(fraction, had_focus);
    }

    fn release_inactive_models(&self) {
        let imp = self.imp();
        if let Some(list) = imp.list.get() {
            list.show_model(None);
        }
        if let Some(panel) = imp.mosaic.get() {
            panel.view.show_model(None);
        }
    }

    pub fn connect_favorite_toggled(&self, callback: impl Fn(&PigouneAssetObject) + 'static) {
        self.imp().favorite_toggled.replace(Some(Rc::new(callback)));
    }

    pub fn notice_scrolling(&self, activity: &Activity) {
        let imp = self.imp();
        if imp.activity.set(activity.clone()).is_ok() {
            activity.notice_scrolling(&imp.scrolled_window);
            if let Some(list) = imp.list.get() {
                activity.notice_scrolling(list.widget());
            }
            if let Some(mosaic) = imp.mosaic.get() {
                activity.notice_scrolling(&mosaic.scrolled_window);
            }
        }
    }

    fn list(&self) -> &AssetList {
        let imp = self.imp();
        imp.list.get_or_init(|| {
            let list = AssetList::new(&imp.thumbnails, &self.row_behaviour());
            imp.view_stack
                .add_named(list.widget(), Some(LIST_VIEW_PAGE));
            if let Some(activity) = imp.activity.get() {
                activity.notice_scrolling(list.widget());
            }
            self.resize_with_control_scroll(list.widget());
            list.show_density(&self.list_density());
            self.link_layout_with(&list);
            self.link_sort_with(&list);
            self.attach_list_behaviour(&list);
            self.link_footer();
            list
        })
    }

    pub fn connect_relations_provider(&self, provider: crate::list_relations::RelationsProvider) {
        self.imp().relations.set_provider(provider);
    }

    pub fn refresh_relations(&self) {
        let imp = self.imp();
        for asset in imp.assets.iter::<PigouneAssetObject>().flatten() {
            if asset.has_relations() {
                asset.forget_relations();
            }
        }
        if self.sorts_by_relations() {
            self.load_relations_when_sorting_by_them();
            self.resort_in_place();
            return;
        }
        let Some(list) = imp.list.get() else {
            return;
        };
        if !list.shows_relations() {
            return;
        }
        for asset in list.assets_on_screen() {
            imp.relations.request(&asset);
        }
    }

    pub fn set_list_layout(&self, layout: Vec<crate::list_layout::ColumnLayout>) {
        let imp = self.imp();
        if let Some(list) = imp.list.get() {
            list.apply_layout(&layout);
        }
        imp.list_layout.replace(layout);
    }

    pub fn connect_list_layout_changed(
        &self,
        callback: impl Fn(&[crate::list_layout::ColumnLayout]) + 'static,
    ) {
        self.imp()
            .list_layout_changed
            .replace(Some(Rc::new(callback)));
    }

    fn link_layout_with(&self, list: &AssetList) {
        list.apply_layout(&self.imp().list_layout.borrow());
        list.connect_layout_changed(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |layout| {
                grid.imp().list_layout.replace(layout.to_vec());
                let callback = grid.imp().list_layout_changed.borrow().clone();
                if let Some(callback) = callback {
                    callback(layout);
                }
            }
        ));
        crate::list_columns_menu::attach(list);
    }

    fn link_sort_with(&self, list: &AssetList) {
        list.show_sort(
            SortCriterion::from_setting(&self.sort_criterion()),
            self.sort_reversed(),
        );
        list.connect_sort_requested(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |criterion, reversed| {
                let _settled_together = grid.freeze_notify();
                grid.set_sort_reversed(reversed);
                grid.set_sort_criterion(criterion.setting_value().to_owned());
            }
        ));
        for property in ["sort-criterion", "sort-reversed"] {
            self.connect_notify_local(
                Some(property),
                glib::clone!(
                    #[strong]
                    list,
                    move |grid, _| list.show_sort(
                        SortCriterion::from_setting(&grid.sort_criterion()),
                        grid.sort_reversed()
                    )
                ),
            );
        }
    }

    fn active_scrolled_window(&self) -> gtk::ScrolledWindow {
        let imp = self.imp();
        match (self.active_view(), imp.list.get(), imp.mosaic.get()) {
            (ActiveView::List, Some(list), _) => list.widget().clone(),
            (ActiveView::Mosaic, _, Some(panel)) => panel.scrolled_window.clone(),
            _ => imp.scrolled_window.get(),
        }
    }

    #[cfg(test)]
    pub fn scrolling_of_the_view(&self) -> gtk::Adjustment {
        self.active_scrolled_window().vadjustment()
    }

    pub fn scrolled_fraction(&self) -> f64 {
        let adjustment = self.active_scrolled_window().vadjustment();
        let scrollable = adjustment.upper() - adjustment.page_size();
        if scrollable <= 0.0 {
            return 0.0;
        }
        (adjustment.value() / scrollable).clamp(0.0, 1.0)
    }

    pub fn start_at_the_top_without_selection(&self) {
        let nothing_chosen = self
            .selection()
            .is_none_or(|selection| selection.selection().is_empty());
        self.stop_returning();
        if nothing_chosen {
            self.active_scrolled_window().vadjustment().set_value(0.0);
        }
    }

    pub(super) fn stop_returning(&self) {
        let imp = self.imp();
        imp.returning_turn
            .set(imp.returning_turn.get().wrapping_add(1));
        if let Some((adjustment, handlers)) = imp.returning.take() {
            for handler in handlers {
                adjustment.disconnect(handler);
            }
        }
    }

    fn has_a_selection(&self) -> bool {
        self.selection()
            .is_some_and(|selection| !selection.selection().is_empty())
    }

    pub fn return_to_fraction(&self, fraction: f64) {
        self.stop_returning();
        let adjustment = self.active_scrolled_window().vadjustment();
        let turn = self.imp().returning_turn.get();
        let wanted = Rc::new(Cell::new(place_at(&adjustment, fraction)));
        let place_again = glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move || {
                glib::idle_add_local_once(move || {
                    if grid.imp().returning_turn.get() == turn && !grid.has_a_selection() {
                        place_at(&grid.active_scrolled_window().vadjustment(), fraction);
                    }
                });
            }
        );
        let resized = adjustment.connect_upper_notify(glib::clone!(
            #[strong]
            wanted,
            #[strong]
            place_again,
            move |adjustment| {
                wanted.set(fraction * scrollable_height(adjustment));
                place_again();
            }
        ));
        let moved = adjustment.connect_value_changed(move |adjustment| {
            if (adjustment.value() - wanted.get()).abs() > SAME_PLACE {
                wanted.set(fraction * scrollable_height(adjustment));
                place_again();
            }
        });
        self.imp()
            .returning
            .replace(Some((adjustment, [resized, moved])));
        let frames = Cell::new(0);
        self.add_tick_callback(move |grid, _| {
            if grid.imp().returning_turn.get() != turn {
                return glib::ControlFlow::Break;
            }
            frames.set(frames.get() + 1);
            if frames.get() < FRAMES_TO_SETTLE {
                return glib::ControlFlow::Continue;
            }
            grid.stop_returning();
            glib::ControlFlow::Break
        });
    }

    pub fn is_returning(&self) -> bool {
        self.imp().returning.borrow().is_some() && !self.has_a_selection()
    }

    pub(super) fn let_go_of_the_place_by_hand(&self) {
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        wheel.connect_scroll(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, _, _| {
                grid.stop_returning();
                glib::Propagation::Proceed
            }
        ));
        self.add_controller(wheel);
        let press = gtk::GestureClick::builder()
            .button(0)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        press.connect_pressed(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |_, _, _, _| grid.stop_returning()
        ));
        self.add_controller(press);
    }

    fn scroll_to_fraction_later(&self, fraction: f64, had_focus: bool) {
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move || {
                if had_focus {
                    grid.focus_active_view();
                    grid.focus_the_selection();
                }
                let adjustment = grid.active_scrolled_window().vadjustment();
                let scrollable = adjustment.upper() - adjustment.page_size();
                adjustment.set_value(fraction * scrollable.max(0.0));
            }
        ));
    }

    fn focus_the_selection(&self) {
        let chosen = self.selection().map(|selection| selection.selection());
        if let Some(chosen) = chosen.filter(|chosen| !chosen.is_empty()) {
            self.scroll_to_row(chosen.minimum(), gtk::ListScrollFlags::FOCUS);
        }
    }

    pub(crate) fn holds_focus(&self) -> bool {
        self.root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| focus.is_ancestor(&*self.imp().view_stack))
    }

    pub(super) fn focus_active_view(&self) {
        let imp = self.imp();
        match (self.active_view(), imp.list.get(), imp.mosaic.get()) {
            (ActiveView::List, Some(list), _) => list.column_view().grab_focus(),
            (ActiveView::Mosaic, _, Some(panel)) => panel.view.grab_focus(),
            _ => imp.grid_view.grab_focus(),
        };
    }

    pub(super) fn scroll_to_row(&self, row: u32, flags: gtk::ListScrollFlags) {
        let imp = self.imp();
        match (self.active_view(), imp.list.get(), imp.mosaic.get()) {
            (ActiveView::List, Some(list), _) => {
                list.column_view()
                    .scroll_to(row, None::<&gtk::ColumnViewColumn>, flags, None);
            }
            (ActiveView::Mosaic, _, Some(panel)) => {
                if flags.contains(gtk::ListScrollFlags::FOCUS) {
                    panel.view.move_cursor(row);
                }
                panel.view.scroll_to_position_centered(row);
            }
            _ => imp.grid_view.scroll_to(row, flags, None),
        }
    }
}

fn scrollable_height(adjustment: &gtk::Adjustment) -> f64 {
    (adjustment.upper() - adjustment.page_size()).max(0.0)
}

fn place_at(adjustment: &gtk::Adjustment, fraction: f64) -> f64 {
    let wanted = fraction * scrollable_height(adjustment);
    adjustment.set_value(wanted);
    wanted
}
