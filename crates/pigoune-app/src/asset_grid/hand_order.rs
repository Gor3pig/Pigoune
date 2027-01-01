use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::Rc;

use adw::subclass::prelude::*;
use gtk::prelude::*;
use gtk::{gdk, gio, glib, graphene};
use pigoune_core::{Asset, AssetId, Beside};

use super::PigouneAssetGrid;
use crate::asset_object::PigouneAssetObject;
use crate::asset_sort::SortCriterion;
use crate::asset_tile::PigouneAssetTile;
use crate::drag_content::DraggedAssets;
use crate::list_cell::{asset_behind, cells_in, row_of};

const SCROLL_EDGE: f64 = 48.0;
const SCROLL_STEP: f64 = 12.0;

pub type Places = HashMap<AssetId, usize>;
pub type ArrangedCallback = Rc<dyn Fn(&[AssetId], Beside)>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Flow {
    Lines,
    Rows,
}

#[derive(Clone, PartialEq)]
struct Shown {
    widget: gtk::Widget,
    asset: AssetId,
    bounds: graphene::Rect,
}

#[derive(Clone, PartialEq)]
pub struct Gap {
    widget: gtk::Widget,
    place: Beside,
    flow: Flow,
}

impl Gap {
    #[cfg(test)]
    pub(crate) fn place(&self) -> Beside {
        self.place
    }

    fn class(&self) -> &'static str {
        match (self.flow, self.place) {
            (Flow::Lines, Beside::Before(_)) => "arrange-before",
            (Flow::Lines, Beside::After(_)) => "arrange-after",
            (Flow::Rows, Beside::Before(_)) => "arrange-above",
            (Flow::Rows, Beside::After(_)) => "arrange-below",
        }
    }
}

pub fn compare(places: &Places, first: &Asset, second: &Asset) -> Ordering {
    match (places.get(&first.id), places.get(&second.id)) {
        (Some(first), Some(second)) => first.cmp(second),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => first
            .added_at_unix_ms
            .cmp(&second.added_at_unix_ms)
            .then_with(|| first.id.cmp(&second.id)),
    }
}

impl PigouneAssetGrid {
    pub fn is_hand_ordered(&self) -> bool {
        self.imp().places.borrow().is_some()
    }

    pub fn follow_hand_order(&self, order: Option<&[AssetId]>) -> bool {
        let imp = self.imp();
        let places: Option<Places> = order.map(|order| {
            order
                .iter()
                .enumerate()
                .map(|(place, id)| (*id, place))
                .collect()
        });
        if *imp.places.borrow() == places {
            return false;
        }
        imp.places.replace(places);
        if let Some(list) = imp.list.get() {
            self.show_sort_on(list);
        }
        true
    }

    pub(super) fn show_sort_on(&self, list: &crate::asset_list::AssetList) {
        if self.is_hand_ordered() {
            list.show_no_sort();
        } else {
            list.show_sort(
                SortCriterion::from_setting(&self.sort_criterion()),
                self.sort_reversed(),
            );
        }
    }

    pub fn order_of(&self, assets: &[PigouneAssetObject]) -> Vec<AssetId> {
        if self.sorts_by_relations() {
            self.imp().relations.load_now(assets);
        }
        let store: gio::ListStore = assets.iter().cloned().collect();
        let sorted = gtk::SortListModel::new(Some(store), self.imp().sorter.borrow().clone());
        sorted
            .iter::<glib::Object>()
            .flatten()
            .filter_map(|item| item.downcast::<PigouneAssetObject>().ok())
            .map(|asset| asset.id())
            .collect()
    }

    pub fn neighbour_to_pass(&self, forward: bool) -> Option<Beside> {
        let selected: Vec<AssetId> = self
            .selected_assets()
            .iter()
            .map(PigouneAssetObject::id)
            .collect();
        let shown: Vec<AssetId> = self
            .visible_assets()
            .iter()
            .map(PigouneAssetObject::id)
            .collect();
        let is_selected = |id: &AssetId| selected.contains(id);
        if forward {
            let last = shown.iter().rposition(is_selected)?;
            shown.get(last + 1).copied().map(Beside::After)
        } else {
            let first = shown.iter().position(is_selected)?;
            let before = first.checked_sub(1)?;
            shown.get(before).copied().map(Beside::Before)
        }
    }

    pub fn connect_arranged(&self, callback: impl Fn(&[AssetId], Beside) + 'static) {
        self.imp().arranged.replace(Some(Rc::new(callback)));
    }

    pub fn connect_hand_order_left(&self, callback: impl Fn() + 'static) {
        self.imp().hand_order_left.replace(Some(Rc::new(callback)));
    }

    pub(super) fn leave_hand_order(&self) -> bool {
        if !self.is_hand_ordered() {
            return true;
        }
        let callback = self.imp().hand_order_left.borrow().clone();
        if let Some(callback) = callback {
            callback();
        }
        !self.is_hand_ordered()
    }

    pub(super) fn accept_arranging(&self, area: &impl IsA<gtk::Widget>) {
        let area = area.upcast_ref::<gtk::Widget>();
        let drop = gtk::DropTarget::new(DraggedAssets::static_type(), gdk::DragAction::MOVE);
        drop.connect_accept(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            #[upgrade_or]
            false,
            move |_, drop| {
                grid.is_hand_ordered() && drop.formats().contains_type(DraggedAssets::static_type())
            }
        ));
        drop.connect_motion(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            #[weak]
            area,
            #[upgrade_or]
            gdk::DragAction::empty(),
            move |_, x, y| {
                grid.hover_gap(&area, x, y);
                gdk::DragAction::MOVE
            }
        ));
        drop.connect_leave(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |_| grid.stop_hovering_gaps()
        ));
        drop.connect_drop(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            #[weak]
            area,
            #[upgrade_or]
            false,
            move |_, value, x, y| {
                let gap = grid.gap_at(&area, x, y);
                grid.stop_hovering_gaps();
                let (Ok(dragged), Some(gap)) = (value.get::<DraggedAssets>(), gap) else {
                    return false;
                };
                let callback = grid.imp().arranged.borrow().clone();
                if let Some(callback) = callback {
                    callback(&dragged.0, gap.place);
                }
                true
            }
        ));
        area.add_css_class("arranging-area");
        area.add_controller(drop);
    }

    fn hover_gap(&self, area: &gtk::Widget, x: f64, y: f64) {
        self.mark_gap(self.gap_at(area, x, y));
        let imp = self.imp();
        imp.arranging_at.set(Some((x, y)));
        if self.is_mosaic() && imp.arranging_scroll.borrow().is_none() {
            let tick = area.add_tick_callback(glib::clone!(
                #[weak(rename_to = grid)]
                self,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move |area, _| {
                    grid.scroll_mosaic_towards_edge(area);
                    glib::ControlFlow::Continue
                }
            ));
            imp.arranging_scroll.replace(Some(tick));
        }
    }

    fn scroll_mosaic_towards_edge(&self, area: &gtk::Widget) {
        let (Some((x, y)), Some(panel)) = (self.imp().arranging_at.get(), self.imp().mosaic.get())
        else {
            return;
        };
        let adjustment = panel.scrolled_window.vadjustment();
        let before = adjustment.value();
        if y < SCROLL_EDGE {
            adjustment.set_value(before - SCROLL_STEP);
        } else if y > f64::from(area.height()) - SCROLL_EDGE {
            adjustment.set_value(before + SCROLL_STEP);
        }
        if (adjustment.value() - before).abs() > f64::EPSILON {
            self.mark_gap(self.gap_at(area, x, y));
        }
    }

    fn stop_hovering_gaps(&self) {
        let imp = self.imp();
        imp.arranging_at.set(None);
        if let Some(tick) = imp.arranging_scroll.take() {
            tick.remove();
        }
        self.mark_gap(None);
    }

    fn mark_gap(&self, gap: Option<Gap>) {
        let imp = self.imp();
        if *imp.marked_gap.borrow() == gap {
            return;
        }
        if let Some(earlier) = imp.marked_gap.replace(gap.clone()) {
            earlier.widget.remove_css_class(earlier.class());
        }
        if let Some(gap) = gap {
            gap.widget.add_css_class(gap.class());
        }
    }

    pub(crate) fn gap_at(&self, area: &gtk::Widget, x: f64, y: f64) -> Option<Gap> {
        let flow = if self.is_listing() {
            Flow::Rows
        } else {
            Flow::Lines
        };
        let shown = self.shown_places(area);
        let bounds: Vec<graphene::Rect> = shown.iter().map(|shown| shown.bounds).collect();
        let (index, is_before) = nearest_side(&bounds, flow, x, y)?;
        let nearest = &shown[index];
        Some(Gap {
            widget: nearest.widget.clone(),
            place: if is_before {
                Beside::Before(nearest.asset)
            } else {
                Beside::After(nearest.asset)
            },
            flow,
        })
    }

    fn shown_places(&self, area: &gtk::Widget) -> Vec<Shown> {
        self.shown_widgets()
            .into_iter()
            .filter(|(widget, _)| widget.is_mapped())
            .filter_map(|(widget, asset)| {
                let bounds = widget.compute_bounds(area)?;
                (bounds.width() > 0.0 && bounds.height() > 0.0).then_some(Shown {
                    widget,
                    asset,
                    bounds,
                })
            })
            .collect()
    }

    fn shown_widgets(&self) -> Vec<(gtk::Widget, AssetId)> {
        let imp = self.imp();
        if self.is_listing() {
            let mut cells = Vec::new();
            if let Some(list) = imp.list.get() {
                cells_in(list.column_view().upcast_ref(), &mut cells);
            }
            let mut rows: Vec<(gtk::Widget, AssetId)> = cells
                .iter()
                .filter_map(|cell| Some((row_of(cell)?, asset_behind(cell)?.id())))
                .collect();
            rows.dedup_by(|second, first| second.0 == first.0);
            return rows;
        }
        if let Some(view) = self.mosaic_view().filter(|_| self.is_mosaic()) {
            return view
                .tiles()
                .into_iter()
                .filter_map(|tile| {
                    let asset = view.asset_at(tile.position())?;
                    Some((tile.upcast(), asset.id()))
                })
                .collect();
        }
        std::iter::successors(imp.grid_view.first_child(), WidgetExt::next_sibling)
            .filter_map(|cell| {
                let tile = cell.first_child().and_downcast::<PigouneAssetTile>()?;
                let asset = tile.asset()?;
                Some((cell, asset.id()))
            })
            .collect()
    }
}

fn nearest_side(bounds: &[graphene::Rect], flow: Flow, x: f64, y: f64) -> Option<(usize, bool)> {
    let lowest = bounds.iter().map(bottom).max_by(f64::total_cmp)?;
    let below_everything = y > lowest;
    let (index, nearest) = bounds
        .iter()
        .enumerate()
        .min_by(|(_, first), (_, second)| {
            distance(first, x, y, below_everything)
                .partial_cmp(&distance(second, x, y, below_everything))
                .unwrap_or(Ordering::Equal)
        })?;
    let middle = nearest.center();
    let is_before = match flow {
        Flow::Rows => y < f64::from(middle.y()),
        Flow::Lines => !below_everything && x < f64::from(middle.x()),
    };
    Some((index, is_before))
}

fn bottom(bounds: &graphene::Rect) -> f64 {
    f64::from(bounds.y() + bounds.height())
}

fn distance(bounds: &graphene::Rect, x: f64, y: f64, rightmost: bool) -> (f64, f64) {
    let (left, top) = (f64::from(bounds.x()), f64::from(bounds.y()));
    let right = left + f64::from(bounds.width());
    let vertical = (top - y).max(y - bottom(bounds)).max(0.0);
    let horizontal = if rightmost {
        -right
    } else {
        (left - x).max(x - right).max(0.0)
    };
    (vertical, horizontal)
}

#[cfg(test)]
mod tests {
    use gtk::graphene::Rect;

    use super::{Flow, nearest_side};

    #[test]
    fn a_dropped_asset_goes_to_the_nearest_gap() {
        let tiles: Vec<Rect> = [(0.0, 0.0), (110.0, 0.0), (220.0, 0.0), (0.0, 110.0)]
            .map(|(x, y)| Rect::new(x, y, 100.0, 100.0))
            .to_vec();
        let at = |x, y| nearest_side(&tiles, Flow::Lines, x, y);
        assert_eq!(at(10.0, 50.0), Some((0, true)));
        assert_eq!(at(90.0, 50.0), Some((0, false)));
        assert_eq!(at(104.0, 50.0), Some((0, false)), "between two tiles");
        assert_eq!(at(900.0, 50.0), Some((2, false)), "after the line");
        assert_eq!(at(300.0, 150.0), Some((3, false)), "after the last one");
        assert_eq!(at(5.0, 900.0), Some((3, false)), "under everything");
        assert_eq!(nearest_side(&[], Flow::Lines, 1.0, 1.0), None);
    }

    #[test]
    fn a_row_of_the_list_is_split_by_its_height() {
        let rows = [
            Rect::new(0.0, 0.0, 500.0, 40.0),
            Rect::new(0.0, 40.0, 500.0, 40.0),
        ];
        let at = |y| nearest_side(&rows, Flow::Rows, 450.0, y);
        assert_eq!(at(-5.0), Some((0, true)));
        assert_eq!(at(30.0), Some((0, false)));
        assert_eq!(at(50.0), Some((1, true)));
        assert_eq!(at(400.0), Some((1, false)));
    }
}
