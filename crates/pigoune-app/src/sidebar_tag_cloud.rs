use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use adw::subclass::prelude::*;
use gettextrs::{gettext, ngettext};
use gtk::prelude::*;
use gtk::{gdk, glib};
use pigoune_core::{AssetView, TagId};

use crate::asset_grid::MENU_KEYS;
use crate::drag_content::{DraggedAssets, DraggedTag};
use crate::focus_steps::{Place, Step, target_of};
use crate::held_modifiers::held;
use crate::shortened_label::name_label;
use crate::sidebar::{HoveredDrop, PigouneSidebar};
use crate::sidebar_row::{control_is_held, tag_menu};
use crate::tag_tree;

const MOST_PILLS: usize = 12;
const PILL_SPACING: i32 = 4;
const SELECTED: &str = "selected";
const OPENING_DELAY: Duration = Duration::from_secs(1);
const PEEK_MOVEMENT: f64 = 12.0;
const EMPTY: &str = "empty";
const DROP_HIGHLIGHT: &str = "drop-highlight";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CloudPlace {
    show_all: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeldStop {
    Tag(TagId),
    More,
    Root,
}

pub type SharedCloudPlace = Rc<Cell<CloudPlace>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagPill {
    pub id: TagId,
    pub name: String,
    pub parent: Option<TagId>,
    pub count: Option<usize>,
}

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use adw::subclass::prelude::*;
    use gtk::glib;
    use gtk::prelude::*;
    use pigoune_core::TagId;

    use super::TagPill;

    #[derive(Default)]
    pub struct PigouneSidebarTagCloud {
        pub crumbs: OnceCell<gtk::Box>,
        pub wrap: OnceCell<adw::WrapBox>,
        pub more: OnceCell<gtk::Button>,
        pub menu: OnceCell<gtk::PopoverMenu>,
        pub tags: RefCell<Vec<TagPill>>,
        pub pills: RefCell<Vec<(TagId, gtk::Button)>>,
        pub crumb_buttons: RefCell<Vec<(TagId, gtk::Button)>>,
        pub selected: Cell<Option<TagId>>,
        pub level: Cell<Option<TagId>>,
        pub show_all: Cell<bool>,
        pub place: RefCell<Option<super::SharedCloudPlace>>,
        pub opening: RefCell<Option<glib::SourceId>>,
        pub peeking: Cell<bool>,
        pub pointer: Cell<(f64, f64)>,
        pub peek_origin: Cell<Option<(f64, f64)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigouneSidebarTagCloud {
        const NAME: &'static str = "PigouneSidebarTagCloud";
        type Type = super::PigouneSidebarTagCloud;
        type ParentType = gtk::Box;
    }

    impl ObjectImpl for PigouneSidebarTagCloud {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().build();
        }

        fn dispose(&self) {
            if let Some(menu) = self.menu.get() {
                menu.unparent();
            }
        }
    }

    impl WidgetImpl for PigouneSidebarTagCloud {}
    impl BoxImpl for PigouneSidebarTagCloud {}
}

glib::wrapper! {
    pub struct PigouneSidebarTagCloud(ObjectSubclass<imp::PigouneSidebarTagCloud>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl PigouneSidebarTagCloud {
    pub fn show_tags(&self, tags: Vec<TagPill>, selected: Option<TagId>, place: &SharedCloudPlace) {
        let imp = self.imp();
        let remembered = place.get();
        let same_place = imp
            .place
            .borrow()
            .as_ref()
            .is_some_and(|current| Rc::ptr_eq(current, place));
        let unchanged = same_place
            && *imp.tags.borrow() == tags
            && imp.selected.get() == selected
            && imp.show_all.get() == remembered.show_all;
        if unchanged {
            return;
        }
        imp.place.replace(Some(place.clone()));
        imp.tags.replace(tags);
        imp.show_all.set(remembered.show_all);
        imp.selected.set(selected);
        self.follow(selected);
        self.rebuild();
    }

    fn remember_place(&self) {
        let imp = self.imp();
        if let Some(place) = imp.place.borrow().as_ref() {
            place.set(CloudPlace {
                show_all: imp.show_all.get(),
            });
        }
    }

    pub fn highlight(&self, selected: Option<TagId>) {
        let imp = self.imp();
        imp.selected.set(selected);
        if self.follow(selected) {
            self.rebuild();
        } else {
            self.mark_selected();
            self.remember_place();
        }
    }

    pub fn pill_of(&self, tag: TagId) -> Option<gtk::Button> {
        if let Some(shown) = self.shown_button_of(tag) {
            return Some(shown);
        }
        if !self.knows(tag) {
            return None;
        }
        let imp = self.imp();
        let level = self.level_of(tag);
        if imp.level.get() != level || !imp.show_all.get() {
            imp.level.set(level);
            imp.show_all.set(true);
            self.rebuild();
        }
        self.shown_button_of(tag)
    }

    fn shown_button_of(&self, tag: TagId) -> Option<gtk::Button> {
        let imp = self.imp();
        let in_pills = imp
            .pills
            .borrow()
            .iter()
            .find(|(id, _)| *id == tag)
            .map(|(_, pill)| pill.clone());
        in_pills.or_else(|| {
            imp.crumb_buttons
                .borrow()
                .iter()
                .find(|(id, _)| *id == tag)
                .map(|(_, crumb)| crumb.clone())
        })
    }

    fn knows(&self, tag: TagId) -> bool {
        self.imp().tags.borrow().iter().any(|known| known.id == tag)
    }

    fn level_of(&self, tag: TagId) -> Option<TagId> {
        let tags = self.imp().tags.borrow();
        let known = tags.iter().find(|candidate| candidate.id == tag)?;
        if tags.iter().any(|child| child.parent == Some(tag)) {
            Some(tag)
        } else {
            known.parent
        }
    }

    fn follow(&self, selected: Option<TagId>) -> bool {
        let imp = self.imp();
        if imp.peeking.replace(false) {
            self.set_height_request(-1);
        }
        let wanted = selected
            .filter(|tag| self.knows(*tag))
            .and_then(|tag| self.level_of(tag));
        let changed = imp.level.get() != wanted;
        imp.level.set(wanted);
        changed
    }

    fn watch_hover_to_open(&self, widget: &impl IsA<gtk::Widget>, level: Option<TagId>) {
        let motion = gtk::DropControllerMotion::new();
        motion.connect_enter(glib::clone!(
            #[weak(rename_to = cloud)]
            self,
            move |motion, _, _| {
                let carries_assets = motion
                    .drop()
                    .is_some_and(|drop| drop.formats().contains_type(DraggedAssets::static_type()));
                if carries_assets {
                    cloud.schedule_peek(level);
                }
            }
        ));
        motion.connect_leave(glib::clone!(
            #[weak(rename_to = cloud)]
            self,
            move |_| cloud.cancel_opening()
        ));
        widget.add_controller(motion);
    }

    pub fn schedule_peek(&self, level: Option<TagId>) {
        self.cancel_opening();
        let imp = self.imp();
        if imp.level.get() == level {
            return;
        }
        let cloud = self.downgrade();
        let opening = glib::timeout_add_local_once(OPENING_DELAY, move || {
            if let Some(cloud) = cloud.upgrade() {
                cloud.imp().opening.take();
                if cloud.pointer_moved_since_peek() {
                    cloud.peek(level);
                }
            }
        });
        imp.opening.replace(Some(opening));
    }

    fn cancel_opening(&self) {
        if let Some(opening) = self.imp().opening.take() {
            opening.remove();
        }
    }

    fn pointer_moved_since_peek(&self) -> bool {
        let imp = self.imp();
        imp.peek_origin.get().is_none_or(|(x, y)| {
            let (now_x, now_y) = imp.pointer.get();
            (now_x - x).hypot(now_y - y) >= PEEK_MOVEMENT
        })
    }

    fn peek(&self, level: Option<TagId>) {
        let imp = self.imp();
        imp.peek_origin.set(Some(imp.pointer.get()));
        if !imp.peeking.get() {
            let row_height = self.parent().map_or(self.height(), |row| row.height());
            self.set_height_request(row_height);
        }
        imp.level.set(level);
        imp.peeking.set(true);
        if let Some(sidebar) = self.sidebar() {
            sidebar.assets_hovered(None);
        }
        self.rebuild();
    }

    fn end_peek(&self) {
        self.cancel_opening();
        let imp = self.imp();
        imp.peek_origin.set(None);
        if imp.peeking.get() {
            let cloud = self.downgrade();
            glib::idle_add_local_once(move || {
                if let Some(cloud) = cloud.upgrade() {
                    cloud.close_peek();
                }
            });
        }
    }

    fn close_peek(&self) {
        let imp = self.imp();
        if imp.peeking.get() && imp.peek_origin.get().is_none() {
            self.follow(imp.selected.get());
            self.rebuild();
        }
    }

    fn mark_selected(&self) {
        let selected = self.imp().selected.get();
        for (id, pill) in self.imp().pills.borrow().iter() {
            mark_button(pill, Some(*id) == selected);
        }
        for (id, crumb) in self.imp().crumb_buttons.borrow().iter() {
            mark_button(crumb, Some(*id) == selected);
        }
    }

    pub fn enter(&self, step: Step) -> bool {
        let stops = self.stops();
        let entrance = match step {
            Step::Above | Step::Last => stops.last(),
            _ => stops.first(),
        };
        entrance.is_some_and(|stop| self.focus_stop(stop))
    }

    fn focus_stop(&self, stop: &gtk::Widget) -> bool {
        let reached = stop.grab_focus();
        if let Some(sidebar) = self.sidebar() {
            sidebar.reveal(stop);
        }
        reached
    }

    fn stops(&self) -> Vec<gtk::Widget> {
        let imp = self.imp();
        let crumbs = part(&imp.crumbs);
        let mut stops = Vec::new();
        if crumbs.is_visible() {
            let mut child = crumbs.first_child();
            while let Some(crumb) = child {
                child = crumb.next_sibling();
                if crumb.is::<gtk::Button>() {
                    stops.push(crumb);
                }
            }
        }
        stops.extend(
            imp.pills
                .borrow()
                .iter()
                .map(|(_, pill)| pill.clone().upcast::<gtk::Widget>()),
        );
        let more = part(&imp.more);
        if more.is_visible() {
            stops.push(more.upcast());
        }
        stops
    }

    fn focused_stop(&self, stops: &[gtk::Widget]) -> Option<usize> {
        let focus = self.root()?.focus()?;
        stops
            .iter()
            .position(|stop| *stop == focus || focus.is_ancestor(stop))
    }

    fn step_focus(&self, step: Step) -> bool {
        let stops = self.stops();
        let Some(current) = self.focused_stop(&stops) else {
            return false;
        };
        let places: Vec<Place> = stops.iter().map(|stop| self.place_of(stop)).collect();
        if let Some(target) = target_of(step, &places, current) {
            self.focus_stop(&stops[target]);
        } else if let Some(sidebar) = self.sidebar() {
            match step {
                Step::Above => sidebar.move_to_next_entry(-1),
                Step::Below => sidebar.move_to_next_entry(1),
                _ => {}
            }
        }
        true
    }

    fn place_of(&self, stop: &gtk::Widget) -> Place {
        stop.compute_bounds(self).map_or(
            Place {
                center_x: 0.0,
                center_y: 0.0,
                height: 0.0,
            },
            |bounds| Place {
                center_x: bounds.center().x(),
                center_y: bounds.center().y(),
                height: bounds.height(),
            },
        )
    }

    fn step_with_arrows(&self) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = cloud)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, modifiers| {
                let right_to_left = cloud.direction() == gtk::TextDirection::Rtl;
                match Step::of_key(key, right_to_left) {
                    Some(step) if held(modifiers).is_empty() && cloud.step_focus(step) => {
                        glib::Propagation::Stop
                    }
                    _ => glib::Propagation::Proceed,
                }
            }
        ));
        self.add_controller(keys);
    }

    fn rebuild(&self) {
        let held = self.held_stop();
        self.rebuild_content();
        let Some(held) = held else {
            return;
        };
        let more = part(&self.imp().more);
        let again = match held {
            HeldStop::Tag(tag) => self.shown_button_of(tag),
            HeldStop::More => more.is_visible().then_some(more),
            HeldStop::Root => None,
        };
        let stop = again
            .map(gtk::Button::upcast)
            .or_else(|| self.stops().into_iter().next());
        if let Some(stop) = stop {
            stop.grab_focus();
        }
    }

    fn held_stop(&self) -> Option<HeldStop> {
        let imp = self.imp();
        let focus = self.root()?.focus()?;
        if !focus.is_ancestor(self) {
            return None;
        }
        let holds_focus = |button: &gtk::Button| focus == *button || focus.is_ancestor(button);
        if holds_focus(&part(&imp.more)) {
            return Some(HeldStop::More);
        }
        let pills = imp.pills.borrow();
        let crumbs = imp.crumb_buttons.borrow();
        let tag = pills
            .iter()
            .chain(crumbs.iter())
            .find(|(_, button)| holds_focus(button))
            .map(|(id, _)| HeldStop::Tag(*id));
        Some(tag.unwrap_or(HeldStop::Root))
    }

    fn rebuild_content(&self) {
        let imp = self.imp();
        self.rebuild_crumbs();
        let wrap = part(&imp.wrap);
        wrap.remove_all();
        let level = imp.level.get();
        let all = imp.tags.borrow().clone();
        let tags: Vec<TagPill> = all
            .iter()
            .filter(|tag| tag.parent == level)
            .cloned()
            .collect();
        let selected = imp.selected.get();
        let hidden = tags.len().saturating_sub(MOST_PILLS);
        let selected_hidden = tags
            .iter()
            .skip(MOST_PILLS)
            .any(|tag| Some(tag.id) == selected);
        let show_all = imp.show_all.get() || hidden == 0 || selected_hidden;
        let shown = if show_all { tags.len() } else { MOST_PILLS };
        let mut pills = Vec::new();
        for tag in tags.iter().take(shown) {
            let has_children = all.iter().any(|child| child.parent == Some(tag.id));
            let pill = self.pill(tag, has_children);
            wrap.append(&pill);
            pills.push((tag.id, pill));
        }
        imp.pills.replace(pills);
        self.mark_selected();
        self.remember_place();
        let more = part(&imp.more);
        more.set_visible(shows_more_button(hidden, selected_hidden));
        more.set_label(&if show_all {
            gettext("Show Fewer")
        } else {
            ngettext(
                "+ {count} other",
                "+ {count} others",
                count_for_plural(hidden),
            )
            .replace("{count}", &hidden.to_string())
        });
    }

    fn rebuild_crumbs(&self) {
        let imp = self.imp();
        let crumbs = part(&imp.crumbs);
        while let Some(child) = crumbs.first_child() {
            crumbs.remove(&child);
        }
        imp.crumb_buttons.borrow_mut().clear();
        let Some(level) = imp.level.get() else {
            crumbs.set_visible(false);
            return;
        };
        crumbs.set_visible(true);
        let trail: Vec<(TagId, String)> = tag_tree::branch(&imp.tags.borrow(), level)
            .into_iter()
            .map(|tag| (tag.id, tag.name.clone()))
            .collect();
        crumbs.append(&self.crumb_to_root());
        for (id, name) in trail {
            crumbs.append(
                &gtk::Image::builder()
                    .icon_name("go-next-symbolic")
                    .pixel_size(12)
                    .css_classes(["dim-label"])
                    .build(),
            );
            let crumb = self.crumb(&name, id);
            imp.crumb_buttons.borrow_mut().push((id, crumb.clone()));
            crumbs.append(&crumb);
        }
    }

    fn crumb_to_root(&self) -> gtk::Button {
        let button = gtk::Button::builder()
            .label(gettext("Tags"))
            .css_classes(["flat", "sidebar-tag-crumb"])
            .tooltip_text(gettext("Show the Whole Library"))
            .build();
        button.connect_clicked(glib::clone!(
            #[weak(rename_to = cloud)]
            self,
            move |_| {
                if let Some(sidebar) = cloud.sidebar() {
                    sidebar.choose_view(AssetView::All);
                }
            }
        ));
        self.accept_tag_drops(&button, None);
        self.watch_hover_to_open(&button, None);
        button
    }

    fn crumb(&self, name: &str, id: TagId) -> gtk::Button {
        let button = gtk::Button::builder()
            .child(&name_label(name))
            .css_classes(["flat", "sidebar-tag-crumb"])
            .tooltip_text(gettext("Open the Tag “{name}”").replace("{name}", name))
            .build();
        button.connect_clicked(glib::clone!(
            #[weak(rename_to = cloud)]
            self,
            move |_| {
                if let Some(sidebar) = cloud.sidebar() {
                    sidebar.choose_tag(id);
                }
            }
        ));
        self.open_menu_on_secondary_click(&button, id);
        Self::rename_on_f2(&button, id);
        self.accept_drops(&button, id);
        self.accept_tag_drops(&button, Some(id));
        self.watch_hover_to_open(&button, Some(id));
        button
    }

    fn pill(&self, tag: &TagPill, has_children: bool) -> gtk::Button {
        let content = gtk::Box::builder().spacing(6).build();
        content.append(&name_label(&tag.name));
        if let Some(count) = tag.count.filter(|count| *count > 0) {
            content.append(
                &gtk::Label::builder()
                    .label(count.to_string())
                    .css_classes(["dim-label", "numeric", "caption"])
                    .build(),
            );
        }
        if has_children {
            content.append(
                &gtk::Image::builder()
                    .icon_name("go-next-symbolic")
                    .pixel_size(12)
                    .css_classes(["dim-label"])
                    .build(),
            );
        }
        let opening = if has_children {
            gettext("Open the Tag “{name}” and Its Sub-tags")
        } else {
            gettext("Open the Tag “{name}”")
        };
        let pill = gtk::Button::builder()
            .child(&content)
            .css_classes(["flat", "sidebar-tag-pill"])
            .tooltip_text(opening.replace("{name}", &tag.name))
            .build();
        pill.update_property(&[gtk::accessible::Property::Label(&spoken_label(
            tag,
            has_children,
        ))]);
        if tag.count == Some(0) {
            pill.add_css_class(EMPTY);
        }
        let id = tag.id;
        pill.connect_clicked(glib::clone!(
            #[weak(rename_to = cloud)]
            self,
            move |_| {
                if let Some(sidebar) = cloud.sidebar() {
                    sidebar.choose_tag(id);
                }
            }
        ));
        self.open_menu_on_secondary_click(&pill, id);
        Self::rename_on_f2(&pill, id);
        self.accept_drops(&pill, id);
        Self::offer_tag_drag(&pill, id);
        self.accept_tag_drops(&pill, Some(id));
        if has_children {
            self.watch_hover_to_open(&pill, Some(id));
        }
        pill
    }

    fn offer_tag_drag(pill: &gtk::Button, id: TagId) {
        let source = gtk::DragSource::builder()
            .actions(gdk::DragAction::MOVE)
            .build();
        source.connect_prepare(move |_, _, _| {
            Some(gdk::ContentProvider::for_value(&DraggedTag(id).to_value()))
        });
        source.connect_drag_begin(glib::clone!(
            #[weak]
            pill,
            move |source, _| {
                source.set_icon(Some(&gtk::WidgetPaintable::new(Some(&pill))), 0, 0);
            }
        ));
        pill.add_controller(source);
    }

    fn accept_tag_drops(&self, target_widget: &impl IsA<gtk::Widget>, target: Option<TagId>) {
        let widget = target_widget.as_ref();
        let drop_target = gtk::DropTarget::new(DraggedTag::static_type(), gdk::DragAction::MOVE);
        drop_target.set_preload(true);
        let hover = glib::clone!(
            #[weak(rename_to = cloud)]
            self,
            #[weak]
            widget,
            #[upgrade_or]
            gdk::DragAction::empty(),
            move |drop_target: &gtk::DropTarget, _: f64, _: f64| {
                let dragged = drop_target
                    .value()
                    .and_then(|value| value.get::<DraggedTag>().ok());
                if dragged.is_some_and(|dragged| !cloud.can_move_into(dragged.0, target)) {
                    widget.remove_css_class(DROP_HIGHLIGHT);
                    return gdk::DragAction::empty();
                }
                widget.add_css_class(DROP_HIGHLIGHT);
                gdk::DragAction::MOVE
            }
        );
        drop_target.connect_enter(hover.clone());
        drop_target.connect_motion(hover);
        drop_target.connect_leave(glib::clone!(
            #[weak]
            widget,
            move |_| widget.remove_css_class(DROP_HIGHLIGHT)
        ));
        drop_target.connect_drop(glib::clone!(
            #[weak(rename_to = cloud)]
            self,
            #[weak]
            widget,
            #[upgrade_or]
            false,
            move |_, value, _, _| {
                widget.remove_css_class(DROP_HIGHLIGHT);
                let (Some(sidebar), Ok(dragged)) = (cloud.sidebar(), value.get::<DraggedTag>())
                else {
                    return false;
                };
                if !cloud.can_move_into(dragged.0, target) {
                    return false;
                }
                sidebar.tag_dropped(dragged.0, target);
                true
            }
        ));
        widget.add_controller(drop_target);
    }

    fn can_move_into(&self, dragged: TagId, target: Option<TagId>) -> bool {
        let tags = self.imp().tags.borrow();
        let already_there = tag_tree::find(&tags, dragged).is_some_and(|tag| tag.parent == target);
        let inside_itself =
            target.is_some_and(|target| tag_tree::is_within(&tags, target, dragged));
        !already_there && !inside_itself
    }

    fn open_menu_on_secondary_click(&self, pill: &gtk::Button, id: TagId) {
        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_SECONDARY)
            .build();
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = cloud)]
            self,
            #[weak]
            pill,
            move |gesture, _, _, _| {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                cloud.show_menu(&pill, id);
            }
        ));
        pill.add_controller(click);
        let long_press = gtk::GestureLongPress::builder()
            .touch_only(true)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        long_press.connect_pressed(glib::clone!(
            #[weak(rename_to = cloud)]
            self,
            #[weak]
            pill,
            move |gesture, _, _| {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                cloud.show_menu(&pill, id);
            }
        ));
        pill.add_controller(long_press);
        let keys = gtk::ShortcutController::new();
        keys.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string(MENU_KEYS),
            Some(gtk::CallbackAction::new(glib::clone!(
                #[weak(rename_to = cloud)]
                self,
                #[weak]
                pill,
                #[upgrade_or]
                glib::Propagation::Proceed,
                move |_, _| {
                    cloud.show_menu(&pill, id);
                    glib::Propagation::Stop
                }
            ))),
        ));
        pill.add_controller(keys);
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "the bounds of a pill inside the sidebar fit in an i32"
    )]
    fn show_menu(&self, pill: &gtk::Button, id: TagId) {
        let menu = part(&self.imp().menu);
        menu.set_menu_model(Some(&tag_menu(&id.to_string())));
        if let Some(bounds) = pill.compute_bounds(self) {
            menu.set_pointing_to(Some(&gdk::Rectangle::new(
                bounds.x() as i32,
                bounds.y() as i32,
                bounds.width() as i32,
                bounds.height() as i32,
            )));
        }
        menu.popup();
    }

    fn rename_on_f2(pill: &gtk::Button, id: TagId) {
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak]
            pill,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, modifiers| {
                let action = match key {
                    gdk::Key::F2 => "win.rename-tag",
                    gdk::Key::Delete => "win.delete-tag",
                    _ => return glib::Propagation::Proceed,
                };
                if !held(modifiers).is_empty() {
                    return glib::Propagation::Proceed;
                }
                let _ = pill.activate_action(action, Some(&id.to_string().to_variant()));
                glib::Propagation::Stop
            }
        ));
        pill.add_controller(keys);
    }

    fn accept_drops(&self, pill: &gtk::Button, id: TagId) {
        let view = AssetView::Tag(id);
        let target = gtk::DropTarget::new(glib::Type::INVALID, gdk::DragAction::COPY);
        target.set_preload(true);
        target.set_types(&[DraggedAssets::static_type()]);
        let hover = glib::clone!(
            #[weak(rename_to = cloud)]
            self,
            #[weak]
            pill,
            #[upgrade_or]
            gdk::DragAction::empty(),
            move |target: &gtk::DropTarget, _: f64, _: f64| {
                let refused = cloud
                    .sidebar()
                    .is_some_and(|sidebar| sidebar.drop_offer(view).is_refused());
                if refused {
                    cloud.forget_hover(&pill);
                    return gdk::DragAction::empty();
                }
                pill.add_css_class(DROP_HIGHLIGHT);
                let dragged = target
                    .value()
                    .and_then(|value| value.get::<DraggedAssets>().ok());
                if let (Some(sidebar), Some(dragged)) = (cloud.sidebar(), dragged) {
                    sidebar.assets_hovered(Some(HoveredDrop {
                        view,
                        assets: dragged.0,
                        keep_source: control_is_held(&pill),
                    }));
                }
                gdk::DragAction::COPY
            }
        );
        target.connect_enter(hover.clone());
        target.connect_motion(hover);
        target.connect_leave(glib::clone!(
            #[weak(rename_to = cloud)]
            self,
            #[weak]
            pill,
            move |_| cloud.forget_hover(&pill)
        ));
        target.connect_drop(glib::clone!(
            #[weak(rename_to = cloud)]
            self,
            #[weak]
            pill,
            #[upgrade_or]
            false,
            move |_, value, _, _| {
                cloud.forget_hover(&pill);
                cloud.receive(&pill, view, value)
            }
        ));
        pill.add_controller(target);
    }

    fn forget_hover(&self, pill: &gtk::Button) {
        pill.remove_css_class(DROP_HIGHLIGHT);
        if let Some(sidebar) = self.sidebar() {
            sidebar.assets_hovered(None);
        }
    }

    fn receive(&self, pill: &gtk::Button, view: AssetView, value: &glib::Value) -> bool {
        self.end_peek();
        let Some(sidebar) = self.sidebar() else {
            return false;
        };
        let Ok(dragged) = value.get::<DraggedAssets>() else {
            return false;
        };
        sidebar.assets_dropped(view, dragged.0, control_is_held(pill));
        true
    }

    fn sidebar(&self) -> Option<PigouneSidebar> {
        self.ancestor(PigouneSidebar::static_type())
            .and_downcast::<PigouneSidebar>()
    }

    fn build(&self) {
        let imp = self.imp();
        self.set_orientation(gtk::Orientation::Vertical);
        self.set_spacing(PILL_SPACING);
        self.add_css_class("sidebar-tag-cloud");
        let wrap = adw::WrapBox::builder()
            .child_spacing(PILL_SPACING)
            .line_spacing(PILL_SPACING)
            .build();
        let crumbs = gtk::Box::builder()
            .spacing(2)
            .css_classes(["sidebar-tag-crumbs"])
            .visible(false)
            .build();
        let more = gtk::Button::builder()
            .halign(gtk::Align::Start)
            .css_classes(["flat", "sidebar-tag-more"])
            .visible(false)
            .build();
        more.connect_clicked(glib::clone!(
            #[weak(rename_to = cloud)]
            self,
            move |_| {
                let imp = cloud.imp();
                imp.show_all.set(!imp.show_all.get());
                cloud.rebuild();
            }
        ));
        let menu = gtk::PopoverMenu::builder().has_arrow(false).build();
        menu.set_parent(self);
        let leaving = gtk::DropControllerMotion::new();
        leaving.connect_motion(glib::clone!(
            #[weak(rename_to = cloud)]
            self,
            move |_, x, y| cloud.imp().pointer.set((x, y))
        ));
        leaving.connect_leave(glib::clone!(
            #[weak(rename_to = cloud)]
            self,
            move |_| cloud.end_peek()
        ));
        self.add_controller(leaving);
        self.append(&crumbs);
        self.append(&wrap);
        self.append(&more);
        set_part(&imp.crumbs, crumbs);
        set_part(&imp.wrap, wrap);
        set_part(&imp.more, more);
        set_part(&imp.menu, menu);
        self.step_with_arrows();
    }
}

impl Default for PigouneSidebarTagCloud {
    fn default() -> Self {
        glib::Object::new()
    }
}

fn shows_more_button(hidden: usize, selected_hidden: bool) -> bool {
    hidden > 0 && !selected_hidden
}

fn mark_button(button: &gtk::Button, selected: bool) {
    if selected {
        button.add_css_class(SELECTED);
    } else {
        button.remove_css_class(SELECTED);
    }
    button.update_state(&[gtk::accessible::State::Pressed(if selected {
        gtk::AccessibleTristate::True
    } else {
        gtk::AccessibleTristate::False
    })]);
}

fn spoken_label(tag: &TagPill, has_children: bool) -> String {
    let name = if has_children {
        gettext("Tag {name}, with sub-tags")
    } else {
        gettext("Tag {name}")
    }
    .replace("{name}", &tag.name);
    match tag.count {
        Some(count) => ngettext(
            "{name}, {count} asset",
            "{name}, {count} assets",
            count_for_plural(count),
        )
        .replace("{name}", &name)
        .replace("{count}", &count.to_string()),
        None => name,
    }
}

fn count_for_plural(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn part<Widget: Clone>(cell: &std::cell::OnceCell<Widget>) -> Widget {
    cell.get()
        .cloned()
        .expect("the tag cloud builds its parts at construction")
}

fn set_part<Widget>(cell: &std::cell::OnceCell<Widget>, widget: Widget) {
    if cell.set(widget).is_err() {
        unreachable!("the tag cloud builds its parts once");
    }
}

#[cfg(test)]
mod tests {
    use super::shows_more_button;

    #[test]
    fn the_more_button_is_shown_only_when_it_can_do_something() {
        assert!(shows_more_button(3, false));
        assert!(!shows_more_button(0, false));
        assert!(!shows_more_button(3, true));
    }
}
