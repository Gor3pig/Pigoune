use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gettextrs::gettext;
use gtk::prelude::*;
use gtk::{gdk, gio, glib, graphene};
use pigoune_core::annotations::LayerMove;

use crate::asset_grid::MENU_KEYS;
use crate::context_menu;
use crate::held_modifiers::held;
use crate::rename_click::{NameClick, starts_renaming};
use crate::shown_name;

const HANDLE_MARGIN: f64 = 6.0;
const HANDLE_ICON: &str = "list-drag-handle-symbolic";
const IMAGE_ICON: &str = "image-x-generic-symbolic";
const CROP_ICON: &str = "crop-symbolic";
const BACKDROP_ICON: &str = "selection-background-symbolic";
const SHOWN_ICON: &str = "view-reveal-symbolic";
const HIDDEN_ICON: &str = "view-conceal-symbolic";
const FREE_ICON: &str = "changes-allow-symbolic";
const LOCKED_ICON: &str = "changes-prevent-symbolic";
const SCROLL_MARGIN: f64 = 28.0;
const SCROLL_STEP: f64 = 14.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayerAction {
    Select(u32),
    Gather(u32),
    Rename(u32, Option<String>),
    Duplicate(u32),
    Delete(u32),
    Move(u32, LayerMove),
    SetHidden(u32, bool),
    SetLocked(u32, bool),
    Drop { id: u32, target: u32, above: bool },
    OpenCrop,
    OpenBackdrop,
    SetBackdropHidden(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackdropState {
    #[default]
    Absent,
    Hidden,
    Shown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowKind {
    Annotation(u32),
    Crop,
    Backdrop,
    Inert,
}

pub type Dispatch = Rc<dyn Fn(LayerAction)>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerRow {
    pub id: u32,
    pub icon: &'static str,
    pub label: String,
    pub hidden: bool,
    pub locked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RowState {
    pub hidden: bool,
    pub locked: bool,
    pub grouped: bool,
}

impl LayerRow {
    #[must_use]
    pub fn state(&self) -> RowState {
        RowState {
            hidden: self.hidden,
            locked: self.locked,
            grouped: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SelectedPlace {
    id: u32,
    rank: i32,
    rows: usize,
}

impl SelectedPlace {
    fn needs_revealing(self, earlier: Option<Self>) -> bool {
        earlier.is_none_or(|earlier| {
            earlier.id != self.id || (earlier.rows == self.rows && earlier.rank != self.rank)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LayersView {
    pub rows: Vec<LayerRow>,
    pub selected: Option<u32>,
    pub gathered: Vec<u32>,
    pub image: String,
    pub crop: String,
    pub backdrop: BackdropState,
    pub backdrop_is_open: bool,
}

impl LayersView {
    fn same_structure(&self, other: &Self) -> bool {
        self.rows == other.rows
            && self.image == other.image
            && self.crop == other.crop
            && self.backdrop == other.backdrop
    }
}

pub struct LayersPanel {
    list: gtk::ListBox,
    scroller: gtk::ScrolledWindow,
    dispatch: Dispatch,
    kinds: RefCell<Vec<RowKind>>,
    shown: RefCell<Option<LayersView>>,
    pending: RefCell<Option<LayersView>>,
    labels: RefCell<Vec<(u32, gtk::EditableLabel)>>,
    syncing: Cell<bool>,
    editing: Cell<bool>,
    selected_place: Cell<Option<SelectedPlace>>,
    last_name_click: Cell<Option<NameClick>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuPlace {
    List,
    Image,
}

pub fn menu_for(id: u32, state: RowState, place: MenuPlace) -> gio::Menu {
    let target = id.to_variant();
    let item = |label: String, action: &str| {
        let item = gio::MenuItem::new(Some(&label), None);
        item.set_action_and_target_value(Some(action), Some(&target));
        item
    };
    let with_key = |label: String, action: &str, key: &str| {
        let item = item(label, action);
        if !state.locked && !state.grouped {
            item.set_attribute_value("accel", Some(&key.to_variant()));
        }
        item
    };
    let menu = gio::Menu::new();
    let first = gio::Menu::new();
    first.append_item(&match place {
        MenuPlace::List => with_key(gettext("Rename"), "layer.rename", "F2"),
        MenuPlace::Image => item(gettext("Rename"), "layer.rename"),
    });
    first.append_item(&with_key(
        gettext("Duplicate"),
        "layer.duplicate",
        "<Control><Shift>d",
    ));
    menu.append_section(None, &first);
    let order = gio::Menu::new();
    order.append_item(&with_key(
        gettext("Bring to Front"),
        "layer.front",
        "<Control><Shift>bracketright",
    ));
    order.append_item(&with_key(
        gettext("Bring Forward"),
        "layer.forward",
        "<Control>bracketright",
    ));
    order.append_item(&with_key(
        gettext("Send Backward"),
        "layer.backward",
        "<Control>bracketleft",
    ));
    order.append_item(&with_key(
        gettext("Send to Back"),
        "layer.back",
        "<Control><Shift>bracketleft",
    ));
    menu.append_section(None, &order);
    let visibility = gio::Menu::new();
    if state.hidden {
        visibility.append_item(&item(gettext("Show"), "layer.show"));
    } else {
        visibility.append_item(&item(gettext("Hide"), "layer.hide"));
    }
    if state.locked {
        visibility.append_item(&item(gettext("Unlock"), "layer.unlock"));
    } else {
        visibility.append_item(&item(gettext("Lock"), "layer.lock"));
    }
    menu.append_section(None, &visibility);
    let last = gio::Menu::new();
    last.append_item(&with_key(gettext("Delete"), "layer.delete", "Delete"));
    menu.append_section(None, &last);
    menu
}

fn reaches_as_far_as(handle: &gtk::Image, row: &gtk::ListBoxRow, x: f64) -> bool {
    handle.compute_bounds(row).is_some_and(|bounds| {
        let (start, end) = (
            f64::from(bounds.x()),
            f64::from(bounds.x() + bounds.width()),
        );
        (start - HANDLE_MARGIN..=end + HANDLE_MARGIN).contains(&x)
    })
}

fn has_a_group(list: &gtk::ListBox) -> bool {
    let gathered = std::iter::successors(list.first_child(), gtk::Widget::next_sibling)
        .filter(|row| row.has_css_class("layer-gathered"));
    gathered.take(2).count() > 1
}

impl LayersPanel {
    pub fn new(list: gtk::ListBox, scroller: gtk::ScrolledWindow, dispatch: Dispatch) -> Rc<Self> {
        let panel = Rc::new(Self {
            list,
            scroller,
            dispatch,
            kinds: RefCell::new(Vec::new()),
            shown: RefCell::new(None),
            pending: RefCell::new(None),
            labels: RefCell::new(Vec::new()),
            syncing: Cell::new(false),
            editing: Cell::new(false),
            selected_place: Cell::new(None),
            last_name_click: Cell::new(None),
        });
        panel.connect_list();
        panel.keep_open_backdrop_in_view();
        panel
    }

    fn connect_list(self: &Rc<Self>) {
        let panel = Rc::downgrade(self);
        self.list.connect_row_selected(move |_, row| {
            let (Some(panel), Some(row)) = (panel.upgrade(), row) else {
                return;
            };
            if panel.syncing.get() {
                return;
            }
            if let Some(id) = panel.id_of(row) {
                (panel.dispatch)(LayerAction::Select(id));
            }
        });
        let panel = Rc::downgrade(self);
        self.list.connect_row_activated(move |_, row| {
            let Some(panel) = panel.upgrade() else {
                return;
            };
            match panel.kind_of(row) {
                Some(RowKind::Crop) => (panel.dispatch)(LayerAction::OpenCrop),
                Some(RowKind::Backdrop) => (panel.dispatch)(LayerAction::OpenBackdrop),
                _ => {}
            }
        });
    }

    fn kind_of(&self, row: &gtk::ListBoxRow) -> Option<RowKind> {
        let index = usize::try_from(row.index()).ok()?;
        self.kinds.borrow().get(index).copied()
    }

    fn id_of(&self, row: &gtk::ListBoxRow) -> Option<u32> {
        match self.kind_of(row) {
            Some(RowKind::Annotation(id)) => Some(id),
            _ => None,
        }
    }

    pub fn focus_inside(&self) -> bool {
        self.list
            .root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| focus.is_ancestor(&self.list))
    }

    fn focused_row(&self) -> Option<(gtk::Widget, RowKind)> {
        let focus = self.list.root().and_then(|root| root.focus())?;
        let row = if focus.is::<gtk::ListBoxRow>() {
            focus.clone()
        } else {
            focus.ancestor(gtk::ListBoxRow::static_type())?
        };
        let row = row.downcast::<gtk::ListBoxRow>().ok()?;
        let place = usize::try_from(row.index()).ok()?;
        let is_ours = row.parent().as_ref() == Some(self.list.upcast_ref());
        let kind = self.kinds.borrow().get(place).copied()?;
        is_ours.then_some((focus, kind))
    }

    pub fn is_on_a_tool(&self) -> bool {
        self.focused_row().is_some_and(|(focus, kind)| {
            focus.is::<gtk::ListBoxRow>() && matches!(kind, RowKind::Crop | RowKind::Backdrop)
        })
    }

    fn focused_part(&self) -> Option<(RowKind, Option<usize>)> {
        let (focus, kind) = self.focused_row()?;
        if focus.is::<gtk::ListBoxRow>() {
            return Some((kind, None));
        }
        let button = focus.downcast::<gtk::Button>().ok()?;
        let before = std::iter::successors(button.prev_sibling(), WidgetExt::prev_sibling)
            .filter(gtk::Widget::is::<gtk::Button>);
        Some((kind, Some(before.count())))
    }

    fn focus_part(&self, wanted: RowKind, button: Option<usize>) {
        let row = self
            .kinds
            .borrow()
            .iter()
            .position(|kind| *kind == wanted)
            .and_then(|index| self.list.row_at_index(i32::try_from(index).ok()?));
        let Some(row) = row else {
            return;
        };
        let Some(place) = button else {
            row.grab_focus();
            return;
        };
        let button = row.child().and_then(|content| {
            std::iter::successors(content.first_child(), WidgetExt::next_sibling)
                .filter(gtk::Widget::is::<gtk::Button>)
                .nth(place)
        });
        if let Some(button) = button {
            button.grab_focus();
        }
    }

    pub fn show(self: &Rc<Self>, view: LayersView) {
        if self.editing.get() {
            self.pending.replace(Some(view));
            return;
        }
        let same = self
            .shown
            .borrow()
            .as_ref()
            .is_some_and(|shown| shown.same_structure(&view));
        if same {
            self.select_in_list(view.selected);
            self.mark_gathered(&view.gathered);
            self.mark_backdrop(view.backdrop_is_open);
            self.shown.replace(Some(view));
            return;
        }
        self.rebuild(&view);
        self.shown.replace(Some(view));
    }

    fn forget(&self) {
        self.shown.replace(None);
    }

    fn rebuild(self: &Rc<Self>, view: &LayersView) {
        let focused = self.focused_part();
        self.syncing.set(true);
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        self.kinds.borrow_mut().clear();
        self.labels.borrow_mut().clear();
        if view.rows.is_empty() {
            let row = Self::hint_row(&gettext("No annotations"));
            self.list.append(&row);
            self.kinds.borrow_mut().push(RowKind::Inert);
        }
        for layer in &view.rows {
            let row = self.build_row(layer);
            self.list.append(&row);
            self.kinds.borrow_mut().push(RowKind::Annotation(layer.id));
        }
        let background = Self::fixed_row(IMAGE_ICON, &gettext("Image"), &view.image, false);
        self.list.append(&background);
        self.kinds.borrow_mut().push(RowKind::Inert);
        let crop = Self::fixed_row(CROP_ICON, &gettext("Crop"), &view.crop, true);
        self.list.append(&crop);
        self.kinds.borrow_mut().push(RowKind::Crop);
        self.list.append(&self.backdrop_row(view.backdrop));
        self.kinds.borrow_mut().push(RowKind::Backdrop);
        if let Some((kind, button)) = focused {
            self.focus_part(kind, button);
        }
        self.syncing.set(false);
        self.select_in_list(view.selected);
        self.mark_gathered(&view.gathered);
        self.mark_backdrop(view.backdrop_is_open);
    }

    #[cfg(test)]
    pub fn marked_rows(&self) -> usize {
        std::iter::successors(self.list.first_child(), WidgetExt::next_sibling)
            .filter_map(|child| child.downcast::<gtk::ListBoxRow>().ok())
            .filter(|row| row.is_selected() || row.has_css_class("layer-gathered"))
            .count()
    }

    fn mark_gathered(&self, gathered: &[u32]) {
        for (index, kind) in self.kinds.borrow().iter().enumerate() {
            let RowKind::Annotation(id) = kind else {
                continue;
            };
            let row = i32::try_from(index)
                .ok()
                .and_then(|index| self.list.row_at_index(index));
            let Some(row) = row.filter(|row| !row.is_selected()) else {
                continue;
            };
            let is_gathered = gathered.contains(id);
            if is_gathered {
                row.add_css_class("layer-gathered");
            } else {
                row.remove_css_class("layer-gathered");
            }
            row.update_state(&[gtk::accessible::State::Selected(Some(is_gathered))]);
        }
    }

    fn gather_with_control(&self, row: &gtk::ListBoxRow, id: u32) {
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_PRIMARY);
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let dispatch = self.dispatch.clone();
        click.connect_pressed(move |gesture, _, _, _| {
            if held(gesture.current_event_state()) == gdk::ModifierType::CONTROL_MASK {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                dispatch(LayerAction::Gather(id));
            }
        });
        row.add_controller(click);
    }

    fn mark_backdrop(&self, is_open: bool) {
        let index = self
            .kinds
            .borrow()
            .iter()
            .position(|kind| *kind == RowKind::Backdrop);
        let Some(row) = index
            .and_then(|index| i32::try_from(index).ok())
            .and_then(|index| self.list.row_at_index(index))
        else {
            return;
        };
        if is_open {
            if !row.has_css_class("layer-open") {
                row.add_css_class("layer-open");
                self.reveal(&row);
            }
        } else {
            row.remove_css_class("layer-open");
        }
    }

    fn hint_row(text: &str) -> gtk::ListBoxRow {
        let row = gtk::ListBoxRow::new();
        row.set_selectable(false);
        row.set_activatable(false);
        let label = gtk::Label::new(Some(text));
        label.add_css_class("dim-label");
        label.set_margin_top(12);
        label.set_margin_bottom(12);
        row.set_child(Some(&label));
        row
    }

    fn fixed_row(icon: &str, title: &str, detail: &str, activatable: bool) -> gtk::ListBoxRow {
        let row = gtk::ListBoxRow::new();
        row.set_selectable(false);
        row.set_activatable(activatable);
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        content.set_margin_top(8);
        content.set_margin_bottom(8);
        content.set_margin_start(10);
        content.set_margin_end(10);
        let icon = gtk::Image::from_icon_name(icon);
        icon.add_css_class("dim-label");
        let title = gtk::Label::new(Some(title));
        title.set_halign(gtk::Align::Start);
        let detail = gtk::Label::new(Some(detail));
        detail.add_css_class("dim-label");
        detail.set_hexpand(true);
        detail.set_halign(gtk::Align::End);
        detail.set_ellipsize(gtk::pango::EllipsizeMode::End);
        content.append(&icon);
        content.append(&title);
        content.append(&detail);
        row.set_child(Some(&content));
        row
    }

    fn backdrop_row(&self, state: BackdropState) -> gtk::ListBoxRow {
        let detail = if state == BackdropState::Absent {
            gettext("No backdrop")
        } else {
            String::new()
        };
        let row = Self::fixed_row(BACKDROP_ICON, &gettext("Backdrop"), &detail, true);
        let hidden = state == BackdropState::Hidden;
        if state != BackdropState::Absent
            && let Some(content) = row.child().and_downcast::<gtk::Box>()
        {
            content.set_margin_top(4);
            content.set_margin_bottom(4);
            content.set_margin_end(6);
            let label = if hidden {
                gettext("Show the Backdrop")
            } else {
                gettext("Hide the Backdrop")
            };
            let button = gtk::Button::from_icon_name(if hidden { HIDDEN_ICON } else { SHOWN_ICON });
            button.add_css_class("flat");
            button.add_css_class("circular");
            button.set_focus_on_click(false);
            button.set_tooltip_text(Some(&label));
            button.update_property(&[gtk::accessible::Property::Label(&label)]);
            let dispatch = self.dispatch.clone();
            button.connect_clicked(move |_| dispatch(LayerAction::SetBackdropHidden(!hidden)));
            content.append(&button);
        }
        row
    }

    fn select_in_list(&self, selected: Option<u32>) {
        self.syncing.set(true);
        let place = selected.and_then(|id| self.place_of(id));
        let earlier = self.selected_place.replace(place);
        match place {
            Some(place) => {
                if let Some(row) = self.list.row_at_index(place.rank) {
                    if !row.is_selected() {
                        self.list.select_row(Some(&row));
                    }
                    if place.needs_revealing(earlier) {
                        self.reveal(&row);
                    }
                }
            }
            None => self.list.unselect_all(),
        }
        self.syncing.set(false);
    }

    fn place_of(&self, id: u32) -> Option<SelectedPlace> {
        let kinds = self.kinds.borrow();
        let index = kinds
            .iter()
            .position(|kind| *kind == RowKind::Annotation(id))?;
        Some(SelectedPlace {
            id,
            rank: i32::try_from(index).ok()?,
            rows: kinds.len(),
        })
    }

    fn keep_open_backdrop_in_view(self: &Rc<Self>) {
        let panel = Rc::downgrade(self);
        self.scroller
            .vadjustment()
            .connect_changed(move |adjustment| {
                let panel = panel.clone();
                let adjustment = adjustment.clone();
                glib::idle_add_local_once(move || {
                    let is_open = panel
                        .upgrade()
                        .is_some_and(|panel| panel.shows_open_backdrop());
                    if is_open {
                        adjustment.set_value(adjustment.upper() - adjustment.page_size());
                    }
                });
            });
    }

    fn shows_open_backdrop(&self) -> bool {
        self.shown
            .borrow()
            .as_ref()
            .is_some_and(|shown| shown.backdrop_is_open)
    }

    fn reveal(&self, row: &gtk::ListBoxRow) {
        let scroller = self.scroller.clone();
        let asked = row.clone();
        self.list.add_tick_callback(move |list, _| {
            let is_still_listed = asked.parent().as_ref() == Some(list.upcast_ref());
            let shown = is_still_listed
                .then(|| asked.clone())
                .or_else(|| list.selected_row());
            let Some(row) = shown else {
                return glib::ControlFlow::Break;
            };
            if row.height() == 0 {
                return glib::ControlFlow::Continue;
            }
            let Some(bounds) = row.compute_bounds(list) else {
                return glib::ControlFlow::Break;
            };
            let adjustment = scroller.vadjustment();
            let top = f64::from(bounds.y());
            let bottom = top + f64::from(bounds.height());
            if top < adjustment.value() {
                adjustment.set_value(top);
            } else if bottom > adjustment.value() + adjustment.page_size() {
                adjustment.set_value(bottom - adjustment.page_size());
            }
            glib::ControlFlow::Break
        });
    }

    pub fn start_renaming(&self, id: u32) {
        let label = self
            .labels
            .borrow()
            .iter()
            .find(|(candidate, _)| *candidate == id)
            .map(|(_, label)| label.clone());
        if let Some(label) = label {
            label.start_editing();
        }
    }

    fn build_row(self: &Rc<Self>, layer: &LayerRow) -> gtk::ListBoxRow {
        let row = gtk::ListBoxRow::new();
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        content.set_margin_top(4);
        content.set_margin_bottom(4);
        content.set_margin_start(6);
        content.set_margin_end(6);
        let handle = gtk::Image::from_icon_name(HANDLE_ICON);
        handle.add_css_class("dim-label");
        let movable = !layer.locked;
        if movable {
            handle.set_cursor_from_name(Some("grab"));
            handle.set_tooltip_text(Some(&gettext("Drag to Reorder")));
        } else {
            handle.set_opacity(0.25);
        }
        let icon = gtk::Image::from_icon_name(layer.icon);
        let label = gtk::EditableLabel::new(&layer.label);
        label.set_hexpand(true);
        label.set_halign(gtk::Align::Fill);
        label.set_can_target(false);
        shown_name::shorten(&label);
        show_full_name_on_hover(&content, &label);
        if layer.hidden {
            icon.set_opacity(0.4);
            label.set_opacity(0.4);
        }
        content.append(&handle);
        content.append(&icon);
        content.append(&label);
        content.append(&self.toggle_button(
            layer,
            layer.hidden,
            (HIDDEN_ICON, SHOWN_ICON),
            (gettext("Show"), gettext("Hide")),
            LayerAction::SetHidden,
        ));
        content.append(&self.toggle_button(
            layer,
            layer.locked,
            (LOCKED_ICON, FREE_ICON),
            (gettext("Unlock"), gettext("Lock")),
            LayerAction::SetLocked,
        ));
        row.set_child(Some(&content));
        self.labels.borrow_mut().push((layer.id, label.clone()));
        self.watch_renaming(&label, layer);
        self.attach_menu(&row, &handle, layer.id, layer.state());
        if movable && !layer.hidden {
            self.gather_with_control(&row, layer.id);
        }
        self.watch_name_clicks(&content, &row, &label, layer.id);
        if movable {
            Self::attach_drag(&row, &handle, layer.id, |_, _| true);
            let starts_on_the_name = glib::clone!(
                #[weak]
                label,
                #[weak]
                content,
                #[upgrade_or]
                false,
                move |x, y| !label.is_editing() && over(&label, &content, x, y)
            );
            Self::attach_drag(&row, &content, layer.id, starts_on_the_name);
        }
        self.attach_drop(&row, layer.id);
        row
    }

    fn toggle_button(
        &self,
        layer: &LayerRow,
        on: bool,
        (on_icon, off_icon): (&str, &str),
        (on_tip, off_tip): (String, String),
        make: fn(u32, bool) -> LayerAction,
    ) -> gtk::Button {
        let button = gtk::Button::from_icon_name(if on { on_icon } else { off_icon });
        button.add_css_class("flat");
        button.add_css_class("circular");
        button.set_valign(gtk::Align::Center);
        button.set_focus_on_click(false);
        if on_icon == LOCKED_ICON && !on {
            button.set_opacity(0.4);
        }
        let action = if on { &on_tip } else { &off_tip };
        button.set_tooltip_text(Some(action));
        let spoken = gettext("{action}: {name}")
            .replace("{action}", action)
            .replace("{name}", &layer.label);
        button.update_property(&[gtk::accessible::Property::Label(&spoken)]);
        let id = layer.id;
        let dispatch = self.dispatch.clone();
        button.connect_clicked(move |_| dispatch(make(id, !on)));
        button
    }

    fn watch_renaming(self: &Rc<Self>, label: &gtk::EditableLabel, layer: &LayerRow) {
        let panel = Rc::downgrade(self);
        let (id, original) = (layer.id, layer.label.clone());
        label.connect_editing_notify(move |label| {
            label.set_can_target(label.is_editing());
            let Some(panel) = panel.upgrade() else {
                return;
            };
            if label.is_editing() {
                panel.editing.set(true);
                return;
            }
            panel.editing.set(false);
            let text = label.text().trim().to_owned();
            if text != original {
                panel.forget();
                (panel.dispatch)(LayerAction::Rename(id, (!text.is_empty()).then_some(text)));
            }
            let pending = panel.pending.take();
            if let Some(view) = pending {
                panel.forget();
                panel.show(view);
            }
        });
    }

    fn attach_menu(&self, row: &gtk::ListBoxRow, handle: &gtk::Image, id: u32, state: RowState) {
        let popover = gtk::PopoverMenu::from_model(None::<&gio::MenuModel>);
        popover.set_parent(row);
        let unparent = popover.clone();
        row.connect_destroy(move |_| unparent.unparent());
        let list = self.list.clone();
        let open = Rc::new(glib::clone!(
            #[weak]
            row,
            move |x: i32, y: i32| {
                let grouped = row.is_selected() && has_a_group(&list);
                if !row.is_selected() {
                    list.select_row(Some(&row));
                }
                let state = RowState { grouped, ..state };
                popover.set_menu_model(Some(&menu_for(id, state, MenuPlace::List)));
                context_menu::open_beside(&popover, x, y);
            }
        ));
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_SECONDARY);
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        click.connect_pressed(glib::clone!(
            #[strong]
            open,
            move |gesture, _, x, y| {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                open(whole_pixels(x), whole_pixels(y));
            }
        ));
        row.add_controller(click);
        let long_press = gtk::GestureLongPress::builder()
            .touch_only(true)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        long_press.connect_pressed(glib::clone!(
            #[strong]
            open,
            #[weak]
            row,
            #[weak]
            handle,
            move |gesture, x, y| {
                if !state.locked && reaches_as_far_as(&handle, &row, x) {
                    gesture.set_state(gtk::EventSequenceState::Denied);
                    return;
                }
                gesture.set_state(gtk::EventSequenceState::Claimed);
                open(whole_pixels(x), whole_pixels(y));
            }
        ));
        row.add_controller(long_press);
        let keys = gtk::ShortcutController::new();
        keys.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string(MENU_KEYS),
            Some(gtk::CallbackAction::new(move |row, _| {
                open(row.width() / 2, row.height() / 2);
                glib::Propagation::Stop
            })),
        ));
        row.add_controller(keys);
    }

    fn watch_name_clicks(
        self: &Rc<Self>,
        content: &gtk::Box,
        row: &gtk::ListBoxRow,
        label: &gtk::EditableLabel,
        id: u32,
    ) {
        let was_selected = Rc::new(Cell::new(false));
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_PRIMARY);
        click.connect_pressed(glib::clone!(
            #[weak]
            row,
            #[weak]
            label,
            #[weak]
            content,
            #[strong]
            was_selected,
            move |_, _, x, y| {
                was_selected.set(row.is_selected() && over(&label, &content, x, y));
            }
        ));
        click.connect_released(glib::clone!(
            #[weak(rename_to = panel)]
            self,
            #[weak]
            label,
            #[weak]
            content,
            move |gesture, presses, x, y| {
                if label.is_editing() || !over(&label, &content, x, y) {
                    return;
                }
                let current = NameClick {
                    layer: id,
                    at_ms: gesture.current_event_time(),
                };
                let previous = panel.last_name_click.replace(Some(current));
                if starts_renaming(
                    was_selected.get(),
                    presses,
                    previous,
                    current,
                    double_click_time(),
                ) {
                    panel.last_name_click.set(None);
                    label.start_editing();
                }
            }
        ));
        content.add_controller(click);
    }

    fn attach_drag(
        row: &gtk::ListBoxRow,
        origin: &impl IsA<gtk::Widget>,
        id: u32,
        starts_here: impl Fn(f64, f64) -> bool + 'static,
    ) {
        let source = gtk::DragSource::new();
        source.set_actions(gdk::DragAction::MOVE);
        source.connect_prepare(move |_, x, y| {
            starts_here(x, y).then(|| gdk::ContentProvider::for_value(&id.to_value()))
        });
        source.connect_drag_begin(glib::clone!(
            #[weak]
            row,
            move |source, _| {
                let paintable = gtk::WidgetPaintable::new(Some(&row));
                source.set_icon(Some(&paintable), 12, 12);
            }
        ));
        origin.add_controller(source);
    }

    fn attach_drop(&self, row: &gtk::ListBoxRow, target: u32) {
        let drop = gtk::DropTarget::new(u32::static_type(), gdk::DragAction::MOVE);
        let scroller = self.scroller.clone();
        drop.connect_motion(glib::clone!(
            #[weak]
            row,
            #[upgrade_or]
            gdk::DragAction::empty(),
            move |_, _, y| {
                let above = y < f64::from(row.height()) / 2.0;
                mark(&row, Some(above));
                autoscroll(&scroller, &row, y);
                gdk::DragAction::MOVE
            }
        ));
        drop.connect_leave(glib::clone!(
            #[weak]
            row,
            move |_| mark(&row, None)
        ));
        let dispatch = self.dispatch.clone();
        drop.connect_drop(glib::clone!(
            #[weak]
            row,
            #[upgrade_or]
            false,
            move |_, value, _, y| {
                mark(&row, None);
                let Ok(id) = value.get::<u32>() else {
                    return false;
                };
                let above = y < f64::from(row.height()) / 2.0;
                dispatch(LayerAction::Drop { id, target, above });
                true
            }
        ));
        row.add_controller(drop);
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "pointer coordinates fit easily in 32 bits"
)]
fn whole_pixels(value: f64) -> i32 {
    value.round() as i32
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "pointer coordinates fit easily in 32 bits"
)]
fn single(value: f64) -> f32 {
    value as f32
}

fn show_full_name_on_hover(content: &gtk::Box, label: &gtk::EditableLabel) {
    content.set_has_tooltip(true);
    content.connect_query_tooltip(glib::clone!(
        #[weak]
        label,
        #[upgrade_or]
        false,
        move |_, _, _, _, tooltip| {
            let shortened = shown_name::is_shortened(&label);
            if shortened {
                tooltip.set_text(Some(&label.text()));
            }
            shortened
        }
    ));
}

fn over(label: &gtk::EditableLabel, area: &gtk::Box, x: f64, y: f64) -> bool {
    label.compute_bounds(area).is_some_and(|bounds| {
        let (x, y) = (single(x), single(y));
        x >= bounds.x()
            && x <= bounds.x() + bounds.width()
            && y >= bounds.y()
            && y <= bounds.y() + bounds.height()
    })
}

fn double_click_time() -> u32 {
    gtk::Settings::default()
        .and_then(|settings| u32::try_from(settings.gtk_double_click_time()).ok())
        .unwrap_or(400)
}

fn mark(row: &gtk::ListBoxRow, above: Option<bool>) {
    row.remove_css_class("layer-drop-above");
    row.remove_css_class("layer-drop-below");
    match above {
        Some(true) => row.add_css_class("layer-drop-above"),
        Some(false) => row.add_css_class("layer-drop-below"),
        None => {}
    }
}

fn autoscroll(scroller: &gtk::ScrolledWindow, row: &gtk::ListBoxRow, y: f64) {
    let Some(point) = row.compute_point(scroller, &graphene::Point::new(0.0, single(y))) else {
        return;
    };
    let position = f64::from(point.y());
    let adjustment = scroller.vadjustment();
    if position < SCROLL_MARGIN {
        adjustment.set_value(adjustment.value() - SCROLL_STEP);
    } else if position > f64::from(scroller.height()) - SCROLL_MARGIN {
        adjustment.set_value(adjustment.value() + SCROLL_STEP);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const ACTIONS: [&str; 12] = [
        "hide",
        "show",
        "lock",
        "unlock",
        "select",
        "rename",
        "duplicate",
        "delete",
        "front",
        "forward",
        "backward",
        "back",
    ];

    fn view(labels: &[&str], selected: Option<u32>) -> LayersView {
        LayersView {
            rows: labels
                .iter()
                .enumerate()
                .map(|(index, label)| LayerRow {
                    id: u32::try_from(index).expect("small") + 1,
                    icon: "rectangle-symbolic",
                    label: (*label).to_owned(),
                    hidden: false,
                    locked: false,
                })
                .collect(),
            selected,
            gathered: selected.into_iter().collect(),
            image: "1200 x 800".to_owned(),
            crop: "Not cropped".to_owned(),
            backdrop: BackdropState::Absent,
            backdrop_is_open: false,
        }
    }

    pub fn the_rows_of_an_older_list_are_freed() {
        let _ = adw::init();
        let list = gtk::ListBox::new();
        let scroller = gtk::ScrolledWindow::new();
        let panel = LayersPanel::new(list, scroller, Rc::new(|_| {}));

        panel.show(view(&["Arrow", "Text"], None));
        let older: Vec<_> = panel
            .labels
            .borrow()
            .iter()
            .map(|(_, label)| label.downgrade())
            .collect();
        panel.show(view(&["Arrow"], None));

        assert_eq!(older.len(), 2);
        assert!(older.iter().all(|label| label.upgrade().is_none()));
    }

    #[test]
    fn a_change_of_selection_alone_does_not_rebuild_the_list() {
        let first = view(&["Rectangle 1", "Arrow 1"], Some(1));
        let second = view(&["Rectangle 1", "Arrow 1"], Some(2));
        assert!(first.same_structure(&second));
    }

    #[test]
    fn a_new_name_a_new_order_or_a_new_crop_rebuilds_the_list() {
        let base = view(&["Rectangle 1", "Arrow 1"], None);
        assert!(!base.same_structure(&view(&["Titre", "Arrow 1"], None)));
        assert!(!base.same_structure(&view(&["Arrow 1", "Rectangle 1"], None)));
        let mut cropped = base.clone();
        cropped.crop = "800 x 600".to_owned();
        assert!(!base.same_structure(&cropped));
        let mut dressed = base.clone();
        dressed.backdrop = BackdropState::Shown;
        assert!(!base.same_structure(&dressed));
    }

    #[test]
    fn every_action_of_the_menu_is_one_the_editor_registers() {
        let menu = menu_for(7, RowState::default(), MenuPlace::List);
        let mut seen = Vec::new();
        for section in 0..menu.n_items() {
            let Some(link) = menu.item_link(section, "section") else {
                continue;
            };
            for item in 0..link.n_items() {
                let action = link
                    .item_attribute_value(item, "action", None)
                    .and_then(|value| value.get::<String>())
                    .expect("an action");
                let name = action.strip_prefix("layer.").expect("the layer group");
                assert!(ACTIONS.contains(&name), "{name}");
                let target = link
                    .item_attribute_value(item, "target", None)
                    .and_then(|value| value.get::<u32>());
                assert_eq!(target, Some(7), "{name} acts on the row it was opened on");
                seen.push(name.to_owned());
            }
        }
        assert_eq!(seen.len(), 9);
    }

    fn key_shown_for(action: &str, place: MenuPlace) -> Option<String> {
        key_shown_in(RowState::default(), action, place)
    }

    fn key_shown_in(state: RowState, action: &str, place: MenuPlace) -> Option<String> {
        let menu = menu_for(7, state, place);
        (0..menu.n_items())
            .filter_map(|section| menu.item_link(section, "section"))
            .find_map(|section| {
                (0..section.n_items()).find_map(|item| {
                    let value = |name| {
                        section
                            .item_attribute_value(item, name, None)
                            .and_then(|value| value.get::<String>())
                    };
                    (value("action").as_deref() == Some(action)).then(|| value("accel"))
                })
            })
            .flatten()
    }

    #[test]
    fn the_menu_shows_only_the_keys_that_act_where_it_was_opened() {
        let shown = |place| key_shown_for("layer.rename", place);
        assert_eq!(shown(MenuPlace::List).as_deref(), Some("F2"));
        assert_eq!(shown(MenuPlace::Image), None, "F2 edits the text there");
        for place in [MenuPlace::List, MenuPlace::Image] {
            assert_eq!(
                key_shown_for("layer.delete", place).as_deref(),
                Some("Delete")
            );
            assert_eq!(key_shown_for("layer.hide", place), None);
        }
    }

    #[test]
    fn no_key_is_shown_when_it_would_not_do_the_same_as_the_entry() {
        let locked = RowState {
            locked: true,
            ..RowState::default()
        };
        let grouped = RowState {
            grouped: true,
            ..RowState::default()
        };
        for state in [locked, grouped] {
            for action in ["layer.delete", "layer.duplicate", "layer.front"] {
                assert_eq!(key_shown_in(state, action, MenuPlace::List), None);
            }
        }
    }

    fn actions_of(state: RowState) -> Vec<String> {
        let menu = menu_for(3, state, MenuPlace::Image);
        let mut names = Vec::new();
        for section in 0..menu.n_items() {
            let Some(link) = menu.item_link(section, "section") else {
                continue;
            };
            for item in 0..link.n_items() {
                let action = link
                    .item_attribute_value(item, "action", None)
                    .and_then(|value| value.get::<String>())
                    .expect("an action");
                names.push(action.trim_start_matches("layer.").to_owned());
            }
        }
        names
    }

    #[test]
    fn the_menu_offers_the_opposite_of_the_current_visibility_and_lock() {
        let plain = actions_of(RowState::default());
        assert!(plain.contains(&"hide".to_owned()) && plain.contains(&"lock".to_owned()));
        assert!(!plain.contains(&"show".to_owned()) && !plain.contains(&"unlock".to_owned()));
        let frozen = actions_of(RowState {
            hidden: true,
            locked: true,
            grouped: false,
        });
        assert!(frozen.contains(&"show".to_owned()) && frozen.contains(&"unlock".to_owned()));
        assert!(!frozen.contains(&"hide".to_owned()) && !frozen.contains(&"lock".to_owned()));
        assert!(
            frozen.contains(&"delete".to_owned()),
            "a locked layer can still be deleted on purpose"
        );
    }

    #[test]
    fn a_changed_visibility_or_lock_rebuilds_the_list() {
        let base = view(&["Rectangle 1"], None);
        let mut hidden = base.clone();
        hidden.rows[0].hidden = true;
        assert!(!base.same_structure(&hidden));
        let mut locked = base.clone();
        locked.rows[0].locked = true;
        assert!(!base.same_structure(&locked));
    }
}
