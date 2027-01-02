use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::gettext;
use gtk::{gdk, gio, glib, graphene};

use pigoune_core::annotations::{AnnotationDocument, Edges};
use pigoune_core::{Asset, AssetId, Dimensions, PsdError, XcfError};

use crate::animation_player::{AnimationPlayer, PlaybackState};
use crate::annotated_files::VECTOR_PIXELS;
use crate::asset_facts;
use crate::asset_object::PigouneAssetObject;
use crate::compare_hold::{Comparison, NO_INSET, Original, PressOutcome, Region, region_of};
use crate::context_menu;
use crate::page_renderer::PageProblem;
use crate::shortcuts;
use crate::swipe_steps;
use crate::thumbnails::{self, PreviewProblem, ThumbnailCache};

const BACKGROUNDS: [&str; 5] = ["transparent", "white", "grey", "black", "checkerboard"];

pub fn background_after(shown: &str) -> &'static str {
    let next = BACKGROUNDS
        .iter()
        .position(|known| *known == shown)
        .map_or(0, |index| index + 1);
    BACKGROUNDS[next % BACKGROUNDS.len()]
}
const SMALLEST_RENDER_PIXELS: u32 = 256;
const LARGEST_VECTOR_PIXELS: u32 = 4096;
const SHARPEN_DELAY: Duration = Duration::from_millis(200);
const DETAILS_WIDTH: f64 = 320.0;
const DETAILS_SHARE: f64 = 0.25;
const NARROW_DETAILS_MINIMUM: f64 = 200.0;
const NARROW_DETAILS_SHARE: f64 = 0.8;
const CONTROLS_DELAY: Duration = Duration::from_secs(2);
const SHOWN_STEP_BUTTON: &str = "shown";
const FAVORITE_STYLE: &str = "favorite";
const FLOATING_HEADER: &str = "floating";
const MOUSE_BACK_BUTTON: u32 = 8;
const MOUSE_FORWARD_BUTTON: u32 = 9;
const COMPARE_FADE_MS: u32 = 180;

type ClosedCallback = Box<dyn Fn(Option<PigouneAssetObject>)>;
type ShownCallback = Box<dyn Fn(&PigouneAssetObject)>;

mod imp {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use adw::subclass::prelude::*;
    use gtk::prelude::*;
    use gtk::{gdk, glib};

    use super::{
        ClosedCallback, DETAILS_SHARE, DETAILS_WIDTH, NARROW_DETAILS_MINIMUM, NARROW_DETAILS_SHARE,
        ShownCallback,
    };
    use crate::animation_player::AnimationPlayer;
    use crate::asset_object::PigouneAssetObject;
    use crate::preview_strip::PigounePreviewStrip;
    use crate::swipe_steps::SwipeSteps;
    use crate::thumbnails::ThumbnailCache;
    use crate::zoom_view::PigouneZoomView;

    #[derive(Default, gtk::CompositeTemplate, glib::Properties)]
    #[template(resource = "/io/github/gor3pig/Pigoune/ui/asset-preview.ui")]
    #[properties(wrapper_type = super::PigouneAssetPreview)]
    pub struct PigouneAssetPreview {
        #[template_child]
        pub toolbar_view: TemplateChild<adw::ToolbarView>,
        #[template_child]
        pub header_bar: TemplateChild<adw::HeaderBar>,
        #[template_child]
        pub preview_title: TemplateChild<adw::WindowTitle>,
        #[template_child]
        pub background_button_swatch: TemplateChild<gtk::Box>,
        #[template_child]
        pub background_popover: TemplateChild<gtk::Popover>,
        #[template_child]
        pub action_buttons: TemplateChild<gtk::Box>,
        #[template_child]
        pub details_split: TemplateChild<adw::OverlaySplitView>,
        #[template_child]
        pub details_slot: TemplateChild<adw::Bin>,
        #[template_child]
        pub load_banner: TemplateChild<adw::Banner>,
        #[template_child]
        pub strip: TemplateChild<PigounePreviewStrip>,
        #[property(get, set = Self::set_show_strip)]
        pub show_strip: Cell<bool>,
        #[property(get, set = Self::set_show_details)]
        pub show_details: Cell<bool>,
        pub returns_after_the_tags: Cell<bool>,
        pub on_shown: RefCell<Option<ShownCallback>>,
        #[template_child]
        pub surface: TemplateChild<gtk::Box>,
        #[template_child]
        pub zoom_view: TemplateChild<PigouneZoomView>,
        #[template_child]
        pub zoom_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub favorite_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub annotate_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub icon_sizes: TemplateChild<gtk::Box>,
        #[template_child]
        pub animation_controls: TemplateChild<gtk::Box>,
        #[template_child]
        pub play_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub frame_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub context_menu: TemplateChild<gtk::PopoverMenu>,
        pub swipe: RefCell<SwipeSteps>,
        pub watched_favorite: RefCell<Option<(PigouneAssetObject, glib::SignalHandlerId)>>,
        #[property(get, set = Self::set_actionable)]
        pub actionable: Cell<bool>,
        #[template_child]
        pub previous_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub next_button: TemplateChild<gtk::Button>,
        pub controls_shown: Cell<bool>,
        pub follows_fullscreen: Cell<bool>,
        pub controls_hiding: RefCell<Option<glib::SourceId>>,
        pub pointer: Cell<Option<(f64, f64)>>,
        pub showing: RefCell<Option<PigouneAssetObject>>,
        pub vector_pixels: Cell<u32>,
        pub sharpening: RefCell<Option<glib::SourceId>>,
        pub name_binding: RefCell<Option<glib::Binding>>,
        #[property(get, set = Self::set_background)]
        pub background: RefCell<String>,
        #[property(get, set = Self::set_compact)]
        pub compact: Cell<bool>,
        #[property(get, set = Self::set_show_bounds)]
        pub show_bounds: Cell<bool>,
        #[property(get, set = Self::set_show_pixel_grid)]
        pub show_pixel_grid: Cell<bool>,
        pub items: RefCell<Vec<PigouneAssetObject>>,
        pub departed: RefCell<Vec<(usize, PigouneAssetObject)>>,
        pub position: Cell<u32>,
        pub thumbnails: RefCell<Option<Rc<ThumbnailCache>>>,
        pub loading: RefCell<Option<glib::JoinHandle<()>>>,
        #[template_child]
        pub compare_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub compare_stack: TemplateChild<gtk::Stack>,
        pub compare: Cell<crate::compare_hold::Comparison>,
        pub compare_document: RefCell<pigoune_core::annotations::AnnotationDocument>,
        pub compare_loading: RefCell<Option<glib::JoinHandle<()>>>,
        pub compare_animation: RefCell<Option<adw::TimedAnimation>>,
        pub compare_window: RefCell<Option<(glib::WeakRef<gtk::Window>, glib::SignalHandlerId)>>,
        pub keeps_zoom: Cell<bool>,
        pub player: RefCell<Option<AnimationPlayer>>,
        pub paused_frame: RefCell<Option<(gdk::Texture, usize)>>,
        pub on_closed: RefCell<Option<ClosedCallback>>,
    }

    impl PigouneAssetPreview {
        fn set_background(&self, background: String) {
            for known in super::BACKGROUNDS {
                self.surface.remove_css_class(known);
                self.background_button_swatch.remove_css_class(known);
            }
            self.surface.add_css_class(&background);
            self.background_button_swatch.add_css_class(&background);
            self.zoom_view.queue_draw();
            self.background_popover.popdown();
            self.background.replace(background);
        }

        fn set_show_bounds(&self, show_bounds: bool) {
            self.show_bounds.set(show_bounds);
            self.zoom_view.set_shows_bounds(show_bounds);
        }

        fn set_show_pixel_grid(&self, show_pixel_grid: bool) {
            self.show_pixel_grid.set(show_pixel_grid);
            self.zoom_view.set_shows_pixel_grid(show_pixel_grid);
        }

        fn set_show_strip(&self, show_strip: bool) {
            self.show_strip.set(show_strip);
            self.obj().reveal_strip();
        }

        fn set_show_details(&self, show_details: bool) {
            self.show_details.set(show_details);
            self.obj().reveal_details();
        }

        fn set_compact(&self, compact: bool) {
            if self.compact.replace(compact) == compact {
                return;
            }
            self.details_split.set_min_sidebar_width(if compact {
                NARROW_DETAILS_MINIMUM
            } else {
                DETAILS_WIDTH
            });
            self.details_split.set_sidebar_width_fraction(if compact {
                NARROW_DETAILS_SHARE
            } else {
                DETAILS_SHARE
            });
            self.show_action_buttons();
            self.obj().reveal_strip();
        }

        fn set_actionable(&self, actionable: bool) {
            self.actionable.set(actionable);
            self.show_action_buttons();
        }

        fn bind_pan_keys(class: &mut <Self as ObjectSubclass>::Class) {
            for (key, x, y) in [
                (gdk::Key::Left, -1.0, 0.0),
                (gdk::Key::Right, 1.0, 0.0),
                (gdk::Key::Up, 0.0, -1.0),
                (gdk::Key::Down, 0.0, 1.0),
            ] {
                class.add_binding(key, gdk::ModifierType::SHIFT_MASK, move |preview| {
                    preview.imp().zoom_view.pan(x, y);
                    glib::Propagation::Stop
                });
            }
        }

        fn bind_zoom_keys(class: &mut <Self as ObjectSubclass>::Class) {
            for key in [gdk::Key::plus, gdk::Key::equal, gdk::Key::KP_Add] {
                class.add_binding(key, gdk::ModifierType::empty(), |preview| {
                    preview.imp().zoom_view.zoom_in();
                    glib::Propagation::Stop
                });
            }
            for key in [gdk::Key::minus, gdk::Key::KP_Subtract] {
                class.add_binding(key, gdk::ModifierType::empty(), |preview| {
                    preview.imp().zoom_view.zoom_out();
                    glib::Propagation::Stop
                });
            }
            for (key, modifiers) in [
                (gdk::Key::_0, gdk::ModifierType::empty()),
                (gdk::Key::KP_0, gdk::ModifierType::empty()),
                (gdk::Key::_0, gdk::ModifierType::CONTROL_MASK),
            ] {
                class.add_binding(key, modifiers, |preview| {
                    preview.imp().zoom_view.fit_to_view();
                    glib::Propagation::Stop
                });
            }
            for (key, modifiers) in [
                (gdk::Key::_1, gdk::ModifierType::empty()),
                (gdk::Key::KP_1, gdk::ModifierType::empty()),
                (gdk::Key::_1, gdk::ModifierType::CONTROL_MASK),
            ] {
                class.add_binding(key, modifiers, |preview| {
                    preview.imp().zoom_view.show_actual_size();
                    glib::Propagation::Stop
                });
            }
            class.bind_template_instance_callbacks();
        }

        fn bind_step_keys(class: &mut <Self as ObjectSubclass>::Class) {
            for key in [gdk::Key::Left, gdk::Key::KP_Left] {
                class.add_binding(key, gdk::ModifierType::empty(), |preview| {
                    preview.step(-1);
                    glib::Propagation::Stop
                });
            }
            for key in [gdk::Key::Right, gdk::Key::KP_Right] {
                class.add_binding(key, gdk::ModifierType::empty(), |preview| {
                    preview.step(1);
                    glib::Propagation::Stop
                });
            }
        }

        fn show_action_buttons(&self) {
            self.action_buttons.set_visible(!self.compact.get());
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigouneAssetPreview {
        const NAME: &'static str = "PigouneAssetPreview";
        type Type = super::PigouneAssetPreview;
        type ParentType = adw::Bin;

        fn class_init(class: &mut Self::Class) {
            PigouneZoomView::ensure_type();
            PigounePreviewStrip::ensure_type();
            class.bind_template();
            class.install_action("preview.zoom-fit", None, |preview, _, _| {
                preview.imp().zoom_view.fit_to_view();
            });
            class.install_action("preview.zoom-actual", None, |preview, _, _| {
                preview.imp().zoom_view.show_actual_size();
            });
            class.install_action("preview.zoom-in", None, |preview, _, _| {
                preview.imp().zoom_view.zoom_in();
            });
            class.install_action("preview.zoom-out", None, |preview, _, _| {
                preview.imp().zoom_view.zoom_out();
            });
            Self::bind_zoom_keys(class);
            class.add_binding(gdk::Key::Escape, gdk::ModifierType::empty(), |preview| {
                if preview.is_fullscreen() {
                    preview.set_fullscreen(false);
                } else if preview.focus_is_in_details() {
                    preview.grab_focus();
                } else {
                    preview.close();
                }
                glib::Propagation::Stop
            });
            class.add_binding(gdk::Key::F11, gdk::ModifierType::empty(), |preview| {
                preview.set_fullscreen(!preview.is_fullscreen());
                glib::Propagation::Stop
            });
            class.install_action("preview.fullscreen", None, |preview, _, _| {
                preview.set_fullscreen(!preview.is_fullscreen());
            });
            class.add_binding(gdk::Key::space, gdk::ModifierType::empty(), |preview| {
                preview.close();
                glib::Propagation::Stop
            });
            class.add_binding(gdk::Key::Menu, gdk::ModifierType::empty(), |preview| {
                preview.show_context_menu(None);
                glib::Propagation::Stop
            });
            class.add_binding(gdk::Key::F10, gdk::ModifierType::SHIFT_MASK, |preview| {
                preview.show_context_menu(None);
                glib::Propagation::Stop
            });
            for key in [gdk::Key::Delete, gdk::Key::KP_Delete] {
                class.add_binding(key, gdk::ModifierType::empty(), |preview| {
                    if preview.focus_is_in_details() {
                        return glib::Propagation::Proceed;
                    }
                    if preview.imp().actionable.get() {
                        let _ = preview.activate_action("win.trash-selected", None);
                    }
                    glib::Propagation::Stop
                });
            }
            for key in [gdk::Key::Home, gdk::Key::KP_Home] {
                class.add_binding(key, gdk::ModifierType::empty(), |preview| {
                    preview.show_position(0);
                    glib::Propagation::Stop
                });
            }
            for key in [gdk::Key::End, gdk::Key::KP_End] {
                class.add_binding(key, gdk::ModifierType::empty(), |preview| {
                    preview.show_last();
                    glib::Propagation::Stop
                });
            }
            class.add_binding(gdk::Key::k, gdk::ModifierType::empty(), |preview| {
                preview.toggle_playing();
                glib::Propagation::Stop
            });
            class.add_binding(gdk::Key::comma, gdk::ModifierType::empty(), |preview| {
                preview.step_frame(-1);
                glib::Propagation::Stop
            });
            class.add_binding(gdk::Key::period, gdk::ModifierType::empty(), |preview| {
                preview.step_frame(1);
                glib::Propagation::Stop
            });
            Self::bind_pan_keys(class);
            Self::bind_step_keys(class);
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for PigouneAssetPreview {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().follow_zoom();
            self.obj().follow_pointer();
            self.obj().reveal_controls_on_tab();
            self.obj().listen_to_menu_requests();
            self.obj().listen_to_navigation();
            self.obj().take_focus_on_click();
            self.obj().follow_strip();
            self.obj().refocus_after_menus();
            self.obj().listen_to_comparison();
        }
    }
    impl WidgetImpl for PigouneAssetPreview {}
    impl BinImpl for PigouneAssetPreview {}
}

glib::wrapper! {
    pub struct PigouneAssetPreview(ObjectSubclass<imp::PigouneAssetPreview>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

#[gtk::template_callbacks]
impl PigouneAssetPreview {
    pub fn connect_closed(&self, callback: impl Fn(Option<PigouneAssetObject>) + 'static) {
        self.imp().on_closed.replace(Some(Box::new(callback)));
    }

    pub fn open(
        &self,
        items: Vec<PigouneAssetObject>,
        position: u32,
        thumbnails: Rc<ThumbnailCache>,
    ) {
        let imp = self.imp();
        self.forget_selection();
        imp.strip.show_items(&items, Rc::clone(&thumbnails));
        imp.thumbnails.replace(Some(thumbnails));
        imp.items.replace(items);
        imp.departed.take();
        self.reveal_strip();
        imp.position.set(position);
        self.show_current();
        self.follow_fullscreen();
        self.grab_focus();
    }

    pub fn connect_shown(&self, callback: impl Fn(&PigouneAssetObject) + 'static) {
        self.imp().on_shown.replace(Some(Box::new(callback)));
    }

    pub fn shown_texture(&self) -> Option<gdk::Texture> {
        self.imp().zoom_view.texture()
    }

    pub fn image_bounds(&self, target: &impl IsA<gtk::Widget>) -> Option<graphene::Rect> {
        let zoom_view = self.imp().zoom_view.get();
        if zoom_view.width() == 0 || !zoom_view.is_mapped() {
            return None;
        }
        let bounds = zoom_view.image_bounds();
        let origin =
            zoom_view.compute_point(target, &graphene::Point::new(bounds.x(), bounds.y()))?;
        Some(graphene::Rect::new(
            origin.x(),
            origin.y(),
            bounds.width(),
            bounds.height(),
        ))
    }

    pub fn hide_image(&self, hidden: bool) {
        self.imp()
            .zoom_view
            .set_opacity(if hidden { 0.0 } else { 1.0 });
    }

    pub fn hold_details(&self, details: Option<&gtk::Widget>) {
        self.imp().details_slot.set_child(details);
    }

    pub fn paused_frame(&self) -> Option<(gdk::Texture, usize)> {
        self.imp().paused_frame.borrow().clone()
    }

    pub fn shown_asset(&self) -> Option<PigouneAssetObject> {
        self.imp().showing.borrow().clone()
    }

    pub fn drop_shown(&self) {
        let imp = self.imp();
        let position = usize::try_from(imp.position.get()).unwrap_or(usize::MAX);
        let remaining = {
            let mut items = imp.items.borrow_mut();
            if position < items.len() {
                let departed = items.remove(position);
                imp.departed.borrow_mut().push((position, departed));
            }
            items.clone()
        };
        if remaining.is_empty() {
            imp.showing.replace(None);
            self.close();
            return;
        }
        self.show_among(&remaining, position);
    }

    fn show_among(&self, items: &[PigouneAssetObject], position: usize) {
        let imp = self.imp();
        if let Some(thumbnails) = imp.thumbnails.borrow().clone() {
            imp.strip.show_items(items, thumbnails);
        }
        let shown = position.min(items.len().saturating_sub(1));
        imp.position.set(u32::try_from(shown).unwrap_or(0));
        self.show_current();
    }

    pub fn set_keeps_zoom(&self, keeps_zoom: bool) {
        self.imp().keeps_zoom.set(keeps_zoom);
    }

    pub fn keep_only(&self, belonging: &HashSet<AssetId>) {
        let imp = self.imp();
        let (items, shown) = {
            let mut items = imp.items.borrow_mut();
            let mut departed = imp.departed.borrow_mut();
            let mut shown = usize::try_from(imp.position.get()).unwrap_or(0);
            let (returned, gone): (Vec<_>, Vec<_>) = departed
                .drain(..)
                .partition(|(_, asset)| belonging.contains(&asset.id()));
            *departed = gone;
            let mut changed = !returned.is_empty();
            for (position, asset) in returned.into_iter().rev() {
                shown = position.min(items.len());
                items.insert(shown, asset);
            }
            for position in (0..items.len()).rev() {
                if belonging.contains(&items[position].id()) {
                    continue;
                }
                departed.push((position, items.remove(position)));
                changed = true;
                if position < shown {
                    shown -= 1;
                }
            }
            if !changed {
                return;
            }
            (items.clone(), shown)
        };
        if items.is_empty() {
            imp.showing.replace(None);
            self.close();
        } else {
            self.show_among(&items, shown);
        }
    }

    pub fn close(&self) {
        self.release_comparison();
        self.imp().zoom_view.set_comparison(None);
        if let Some(loading) = self.imp().compare_loading.take() {
            loading.abort();
        }
        self.set_fullscreen(false);
        let last = self.imp().showing.borrow().clone();
        if let Some(on_closed) = self.imp().on_closed.borrow().as_ref() {
            on_closed(last);
        }
        self.forget_selection();
    }

    #[template_callback]
    fn on_back_clicked(&self) {
        self.close();
    }

    #[template_callback]
    fn on_play_clicked(&self) {
        self.toggle_playing();
    }

    #[template_callback]
    fn on_previous_frame_clicked(&self) {
        self.step_frame(-1);
    }

    #[template_callback]
    fn on_next_frame_clicked(&self) {
        self.step_frame(1);
    }

    fn toggle_playing(&self) {
        if let Some(player) = self.imp().player.borrow().as_ref() {
            player.toggle_playing();
        }
    }

    fn step_frame(&self, delta: isize) {
        if let Some(player) = self.imp().player.borrow().as_ref() {
            player.step(delta);
        }
    }

    #[template_callback]
    fn on_previous_clicked(&self) {
        self.step(-1);
    }

    #[template_callback]
    fn on_next_clicked(&self) {
        self.step(1);
    }

    fn offer_icon_sizes(&self, asset: &PigouneAssetObject) {
        let sizes_box = &*self.imp().icon_sizes;
        while let Some(button) = sizes_box.first_child() {
            sizes_box.remove(&button);
        }
        let sizes = &asset.asset().embedded_sizes;
        let offered = sizes.len() > 1 && asset.annotation().is_none();
        sizes_box.set_visible(offered);
        if !offered {
            return;
        }
        let largest = sizes.last().copied();
        let mut group: Option<gtk::ToggleButton> = None;
        for size in sizes.iter().copied() {
            let button = gtk::ToggleButton::builder()
                .label(icon_size_label(size))
                .tooltip_text(asset_facts::dimensions_text(Some(size)))
                .focus_on_click(false)
                .can_focus(false)
                .css_classes(["osd", "numeric", "icon-size"])
                .active(Some(size) == largest)
                .build();
            button.set_group(group.as_ref());
            button.connect_toggled(glib::clone!(
                #[weak(rename_to = preview)]
                self,
                #[weak]
                asset,
                move |button| {
                    if button.is_active() {
                        preview.show_icon_size(&asset, size);
                    }
                }
            ));
            sizes_box.append(&button);
            group.get_or_insert(button);
        }
    }

    fn show_icon_size(&self, asset: &PigouneAssetObject, size: Dimensions) {
        let imp = self.imp();
        if let Some(loading) = imp.loading.take() {
            loading.abort();
        }
        let Some(file) = asset.readable_source() else {
            return;
        };
        let shown = asset_at_size(asset.asset(), size);
        let loading = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            async move {
                let Some(icon) = thumbnails::load_icon_size(&file, size).await else {
                    return;
                };
                let imp = preview.imp();
                imp.zoom_view
                    .show_image(Some(&icon.texture), icon.width, icon.height, false);
                imp.preview_title.set_subtitle(&subtitle_text(
                    &shown,
                    imp.position.get(),
                    preview.count(),
                ));
            }
        ));
        imp.loading.replace(Some(loading));
    }

    fn watch_favorite(&self, asset: &PigouneAssetObject) {
        self.unwatch_favorite();
        let handler = asset.connect_notify_local(
            Some("favorite"),
            glib::clone!(
                #[weak(rename_to = preview)]
                self,
                move |asset, _| preview.show_favorite(asset.favorite())
            ),
        );
        self.imp()
            .watched_favorite
            .replace(Some((asset.clone(), handler)));
        self.show_favorite(asset.favorite());
    }

    fn follow_name(&self, asset: &PigouneAssetObject) {
        let imp = self.imp();
        let binding = asset
            .bind_property("display-name", &*imp.preview_title, "title")
            .sync_create()
            .build();
        if let Some(previous) = imp.name_binding.replace(Some(binding)) {
            previous.unbind();
        }
    }

    fn unwatch_favorite(&self) {
        if let Some((asset, handler)) = self.imp().watched_favorite.take() {
            asset.disconnect(handler);
        }
    }

    fn show_favorite(&self, favorite: bool) {
        let button = &self.imp().favorite_button;
        if favorite {
            button.set_icon_name("starred-symbolic");
            button.set_tooltip_text(Some(&gettext("Remove from Favorites")));
            button.add_css_class(FAVORITE_STYLE);
        } else {
            button.set_icon_name("non-starred-symbolic");
            button.set_tooltip_text(Some(&gettext("Add to Favorites")));
            button.remove_css_class(FAVORITE_STYLE);
        }
    }

    fn listen_to_menu_requests(&self) {
        let zoom_view = &*self.imp().zoom_view;
        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_SECONDARY)
            .build();
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            move |_, _, x, y| preview.show_context_menu(Some((x, y)))
        ));
        zoom_view.add_controller(click);
        let long_press = gtk::GestureLongPress::builder().touch_only(true).build();
        long_press.connect_pressed(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            move |_, x, y| preview.show_context_menu(Some((x, y)))
        ));
        zoom_view.add_controller(long_press);
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "points inside the preview fit in an i32"
    )]
    fn show_context_menu(&self, point: Option<(f64, f64)>) {
        let imp = self.imp();
        let Some(asset) = imp.showing.borrow().clone() else {
            return;
        };
        let zoom_view = &*imp.zoom_view;
        let (x, y) = point.unwrap_or_else(|| {
            (
                f64::from(zoom_view.width()) / 2.0,
                f64::from(zoom_view.height()) / 2.0,
            )
        });
        let Some(inside) = zoom_view.compute_point(
            &*imp.surface,
            &gtk::graphene::Point::new(x as f32, y as f32),
        ) else {
            return;
        };
        imp.context_menu.set_menu_model(Some(&context_menu_model(
            asset.favorite(),
            imp.actionable.get(),
            imp.annotate_button.is_sensitive(),
        )));
        context_menu::open_beside(&imp.context_menu, inside.x() as i32, inside.y() as i32);
    }

    fn reveal_controls_on_tab(&self) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, state| {
                let reaches_controls = preview.is_fullscreen()
                    && !preview.imp().controls_shown.get()
                    && key == gdk::Key::Tab
                    && !state.contains(gdk::ModifierType::CONTROL_MASK);
                if reaches_controls {
                    preview.show_controls();
                    glib::idle_add_local_once(glib::clone!(
                        #[weak]
                        preview,
                        move || {
                            preview.imp().zoom_button.grab_focus();
                        }
                    ));
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            }
        ));
        self.add_controller(keys);
    }

    fn follow_pointer(&self) {
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            move |_, x, y| {
                let moved = preview.imp().pointer.replace(Some((x, y))) != Some((x, y));
                if moved {
                    preview.show_controls();
                }
            }
        ));
        motion.connect_leave(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            move |_| {
                preview.imp().pointer.set(None);
                preview.hide_controls();
            }
        ));
        self.add_controller(motion);
    }

    fn show_controls(&self) {
        let imp = self.imp();
        imp.controls_shown.set(true);
        self.update_controls();
        if let Some(hiding) = imp.controls_hiding.take() {
            hiding.remove();
        }
        let hiding = glib::timeout_add_local_once(
            CONTROLS_DELAY,
            glib::clone!(
                #[weak(rename_to = preview)]
                self,
                move || {
                    preview.imp().controls_hiding.replace(None);
                    if preview.is_holding_controls() {
                        preview.show_controls();
                    } else {
                        preview.hide_controls();
                    }
                }
            ),
        );
        imp.controls_hiding.replace(Some(hiding));
    }

    fn hide_controls(&self) {
        let imp = self.imp();
        if let Some(hiding) = imp.controls_hiding.take() {
            hiding.remove();
        }
        imp.controls_shown.set(false);
        self.update_controls();
    }

    fn is_holding_controls(&self) -> bool {
        let imp = self.imp();
        let hovered = [
            imp.previous_button.upcast_ref::<gtk::Widget>(),
            imp.next_button.upcast_ref(),
            imp.header_bar.upcast_ref(),
        ]
        .iter()
        .any(|widget| {
            widget
                .state_flags()
                .intersects(gtk::StateFlags::PRELIGHT | gtk::StateFlags::FOCUS_WITHIN)
        });
        let menu_open = [
            imp.zoom_button.popover(),
            Some(imp.background_popover.get().upcast()),
            Some(imp.context_menu.get().upcast()),
        ]
        .iter()
        .flatten()
        .any(WidgetExt::is_visible);
        hovered || menu_open
    }

    fn window(&self) -> Option<gtk::Window> {
        self.root().and_downcast::<gtk::Window>()
    }

    fn is_fullscreen(&self) -> bool {
        self.window().is_some_and(|window| window.is_fullscreen())
    }

    fn set_fullscreen(&self, fullscreen: bool) {
        let Some(window) = self.window() else {
            return;
        };
        if fullscreen {
            window.fullscreen();
        } else if window.is_fullscreen() {
            window.unfullscreen();
        }
    }

    fn float_header(&self, floating: bool) {
        let imp = self.imp();
        imp.toolbar_view.set_extend_content_to_top_edge(floating);
        self.reveal_details();
        self.reveal_strip();
        if floating {
            imp.header_bar.add_css_class(FLOATING_HEADER);
        } else {
            imp.header_bar.remove_css_class(FLOATING_HEADER);
        }
        self.update_controls();
    }

    fn reveal_details(&self) {
        let imp = self.imp();
        let shown = imp.show_details.get() && !self.is_fullscreen();
        if !shown && self.details_hold_focus() {
            self.grab_focus();
        }
        imp.details_split.set_show_sidebar(shown);
    }

    pub fn reveal_details_panel(&self) {
        self.set_fullscreen(false);
        self.set_show_details(true);
    }

    pub fn come_back_after_the_tags(&self) {
        if !self.details_hold_focus() {
            self.imp().returns_after_the_tags.set(true);
        }
    }

    pub fn leave_details_after_the_tags(&self) {
        if self.imp().returns_after_the_tags.take() {
            self.leave_panel_controls();
        } else {
            self.leave_hidden_details();
        }
    }

    fn leave_hidden_details(&self) {
        if !self.imp().details_split.shows_sidebar() && self.details_hold_focus() {
            self.grab_focus();
        }
    }

    fn reveal_strip(&self) {
        let imp = self.imp();
        let shown = imp.show_strip.get()
            && !imp.compact.get()
            && !self.is_fullscreen()
            && imp.strip.count() > 1;
        imp.strip.set_visible(shown);
    }

    fn refocus_after_menus(&self) {
        let imp = self.imp();
        let menus = [
            imp.zoom_button.popover(),
            Some(imp.background_popover.get().upcast()),
        ];
        for menu in menus.into_iter().flatten() {
            menu.connect_closed(glib::clone!(
                #[weak(rename_to = preview)]
                self,
                move |_| {
                    glib::idle_add_local_once(glib::clone!(
                        #[weak]
                        preview,
                        move || {
                            preview.grab_focus();
                        }
                    ));
                }
            ));
        }
    }

    fn follow_strip(&self) {
        self.imp().strip.connect_chosen(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            move |position| preview.show_position(position)
        ));
    }

    fn details_hold_focus(&self) -> bool {
        let slot = self.imp().details_slot.get();
        self.root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| focus.is_ancestor(&slot))
    }

    fn take_focus_on_click(&self) {
        let click = gtk::GestureClick::new();
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            move |_, _, _, _| {
                preview.grab_focus();
            }
        ));
        self.imp().surface.add_controller(click);
        let panel_click = gtk::GestureClick::new();
        panel_click.set_propagation_phase(gtk::PropagationPhase::Capture);
        panel_click.connect_end(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            move |_, _| {
                glib::idle_add_local_once(glib::clone!(
                    #[weak]
                    preview,
                    move || preview.leave_panel_controls()
                ));
            }
        ));
        self.imp().details_slot.add_controller(panel_click);
    }

    fn focus_is_in_details(&self) -> bool {
        self.root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| focus.is_ancestor(&*self.imp().details_slot))
    }

    fn leave_panel_controls(&self) {
        let focus = self.root().and_then(|root| root.focus());
        let Some(focus) = focus else {
            return;
        };
        let in_panel = self.focus_is_in_details();
        let typing = focus.is_mapped() && (focus.is::<gtk::Text>() || focus.is::<gtk::TextView>());
        if in_panel && !typing {
            self.grab_focus();
        }
    }

    fn follow_fullscreen(&self) {
        let imp = self.imp();
        if imp.follows_fullscreen.replace(true) {
            return;
        }
        if let Some(window) = self.window() {
            window.connect_fullscreened_notify(glib::clone!(
                #[weak(rename_to = preview)]
                self,
                move |window| preview.float_header(window.is_fullscreen())
            ));
        }
    }

    fn update_controls(&self) {
        let imp = self.imp();
        let shown = imp.controls_shown.get();
        imp.toolbar_view
            .set_reveal_top_bars(shown || !self.is_fullscreen());
        let position = imp.position.get();
        let count = u32::try_from(imp.items.borrow().len()).unwrap_or(u32::MAX);
        for (button, offset) in [(&*imp.previous_button, -1), (&*imp.next_button, 1)] {
            let available = shown && neighbour(position, offset, count).is_some();
            if available {
                button.add_css_class(SHOWN_STEP_BUTTON);
            } else {
                button.remove_css_class(SHOWN_STEP_BUTTON);
            }
            button.set_can_target(available);
        }
    }

    fn forget_selection(&self) {
        let imp = self.imp();
        if let Some(loading) = imp.loading.take() {
            loading.abort();
        }
        imp.strip.clear();
        self.stop_animation();
        imp.items.replace(Vec::new());
        self.forget_sharpening();
        imp.showing.replace(None);
        imp.zoom_view.show_image(None, 1, 1, false);
        self.hide_controls();
        self.unwatch_favorite();
    }

    fn step(&self, offset: i32) {
        let count = self.count();
        if let Some(position) = neighbour(self.imp().position.get(), offset, count) {
            self.show_position(position);
        }
    }

    fn show_last(&self) {
        if let Some(last) = self.count().checked_sub(1) {
            self.show_position(last);
        }
    }

    pub(crate) fn show_position(&self, position: u32) {
        let imp = self.imp();
        if position < self.count() && position != imp.position.get() {
            imp.position.set(position);
            self.show_current();
        }
    }

    fn count(&self) -> u32 {
        u32::try_from(self.imp().items.borrow().len()).unwrap_or(u32::MAX)
    }

    fn listen_to_navigation(&self) {
        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        scroll.set_propagation_phase(gtk::PropagationPhase::Capture);
        scroll.connect_scroll_begin(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            move |_| preview.imp().swipe.borrow_mut().ended()
        ));
        scroll.connect_scroll_end(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            move |_| preview.imp().swipe.borrow_mut().ended()
        ));
        scroll.connect_scroll(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |controller, horizontal, vertical| {
                if horizontal.abs() <= vertical.abs() {
                    return glib::Propagation::Proceed;
                }
                let offset = if controller.unit() == gdk::ScrollUnit::Wheel {
                    swipe_steps::wheel_tilt_step(horizontal)
                } else {
                    preview.imp().swipe.borrow_mut().swiped(horizontal)
                };
                if let Some(offset) = offset {
                    preview.step(offset);
                }
                glib::Propagation::Stop
            }
        ));
        self.add_controller(scroll);
        for (button, offset) in [(MOUSE_BACK_BUTTON, -1), (MOUSE_FORWARD_BUTTON, 1)] {
            let click = gtk::GestureClick::builder().button(button).build();
            click.connect_pressed(glib::clone!(
                #[weak(rename_to = preview)]
                self,
                move |_, _, _, _| preview.step(offset)
            ));
            self.add_controller(click);
        }
    }

    fn show_current(&self) {
        let imp = self.imp();
        let position = imp.position.get();
        let (asset, count) = {
            let items = imp.items.borrow();
            let asset = usize::try_from(position)
                .ok()
                .and_then(|index| items.get(index))
                .cloned();
            (asset, u32::try_from(items.len()).unwrap_or(u32::MAX))
        };
        let Some(asset) = asset else {
            self.close();
            return;
        };
        imp.strip.point_out(position);
        self.follow_name(&asset);
        imp.preview_title
            .set_subtitle(&subtitle_text(asset.asset(), position, count));
        self.update_controls();
        let animated = asset.asset().is_animated;
        imp.annotate_button.set_sensitive(!animated);
        imp.annotate_button.set_tooltip_text(Some(&if animated {
            gettext("Animated images cannot be annotated yet")
        } else {
            gettext("Annotate…")
        }));
        let remembered = imp
            .thumbnails
            .borrow()
            .as_ref()
            .and_then(|thumbnails| thumbnails.remembered(asset.id()));
        let (width, height) = placeholder_size(&asset, remembered.as_ref());
        let is_vector = asset.asset().format.is_vector();
        imp.zoom_view.show_next_image(
            remembered.as_ref(),
            (width, height),
            is_vector,
            imp.keeps_zoom.get(),
        );
        imp.showing.replace(Some(asset.clone()));
        self.forget_sharpening();
        self.reset_comparison(&asset);
        if let Some(on_shown) = imp.on_shown.borrow().as_ref() {
            on_shown(&asset);
        }
        self.offer_icon_sizes(&asset);
        self.watch_favorite(&asset);
        self.stop_animation();
        imp.load_banner.set_revealed(false);
        self.load(&asset, self.render_pixels(), true);
    }

    async fn play_animation(&self, asset: &PigouneAssetObject) {
        let format = asset.asset().format;
        let Some(source) = asset.readable_source() else {
            return;
        };
        let file = source.clone();
        let timing =
            gio::spawn_blocking(move || pigoune_core::animation_timing(&file, format)).await;
        let Ok(Some(timing)) = timing else {
            return;
        };
        let preview = self.downgrade();
        let player = AnimationPlayer::start(source, timing.frames, move |frame, state| {
            if let Some(preview) = preview.upgrade() {
                preview.show_frame(frame, state);
            }
        });
        self.imp().player.replace(Some(player));
        self.imp().animation_controls.set_visible(true);
    }

    fn show_frame(&self, frame: &gdk::Texture, state: PlaybackState) {
        let imp = self.imp();
        imp.zoom_view.replace_texture(frame);
        imp.paused_frame
            .replace((!state.playing).then(|| (frame.clone(), state.index)));
        imp.frame_label
            .set_label(&format!("{} / {}", state.index + 1, state.frame_count));
        let (icon, tooltip) = if state.playing {
            ("media-playback-pause-symbolic", gettext("Pause"))
        } else {
            ("media-playback-start-symbolic", gettext("Play"))
        };
        imp.play_button.set_icon_name(icon);
        imp.play_button.set_tooltip_text(Some(&tooltip));
    }

    fn stop_animation(&self) {
        let imp = self.imp();
        imp.player.replace(None);
        imp.paused_frame.replace(None);
        imp.animation_controls.set_visible(false);
    }

    fn load(&self, asset: &PigouneAssetObject, vector_pixels: u32, first_view: bool) {
        let imp = self.imp();
        if let Some(loading) = imp.loading.take() {
            loading.abort();
        }
        let shown = asset.clone();
        let animated = asset.asset().is_animated.then(|| asset.clone());
        let has_thumbnail = imp
            .thumbnails
            .borrow()
            .as_ref()
            .is_some_and(|thumbnails| thumbnails.remembered(asset.id()).is_some());
        let loading = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            async move {
                let file = shown.display_file(&preview).await;
                let detailed = match &file {
                    Some(file) => thumbnails::load_shown(file, vector_pixels).await,
                    None => None,
                };
                let Some(detailed) = detailed else {
                    if first_view {
                        let problem = match &file {
                            Some(file) => thumbnails::preview_problem(file).await,
                            None => None,
                        };
                        preview.show_load_failure(has_thumbnail, problem);
                    }
                    return;
                };
                let imp = preview.imp();
                imp.vector_pixels.set(vector_pixels);
                if first_view && detailed.approximate {
                    preview.show_approximation();
                }
                if first_view {
                    imp.zoom_view.show_loaded_image(
                        &detailed.texture,
                        (detailed.width, detailed.height),
                        detailed.is_vector,
                        imp.keeps_zoom.get(),
                    );
                } else {
                    imp.zoom_view.replace_texture(&detailed.texture);
                }
                if let Some(animated) = animated.as_ref() {
                    preview.play_animation(animated).await;
                }
            }
        ));
        imp.loading.replace(Some(loading));
    }

    fn listen_to_comparison(&self) {
        let imp = self.imp();
        let click = gtk::GestureClick::new();
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            move |_, _, _, _| preview.press_comparison()
        ));
        let preview = self.downgrade();
        let release = move || {
            if let Some(preview) = preview.upgrade() {
                preview.release_comparison();
            }
        };
        let on_released = release.clone();
        click.connect_released(move |_, _, _, _| on_released());
        let on_cancel = release.clone();
        click.connect_cancel(move |_, _| on_cancel());
        click.connect_unpaired_release(move |_, _, _, _, _| release());
        imp.compare_button.add_controller(click);

        let motion = gtk::EventControllerMotion::new();
        motion.connect_leave(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            move |_| preview.release_comparison()
        ));
        imp.compare_button.add_controller(motion);

        let focus = gtk::EventControllerFocus::new();
        focus.connect_leave(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            move |_| preview.release_comparison()
        ));
        imp.compare_button.add_controller(focus);

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, _| {
                if !is_hold_key(key) {
                    return glib::Propagation::Proceed;
                }
                if !preview.imp().compare.get().is_held() {
                    preview.press_comparison();
                }
                glib::Propagation::Stop
            }
        ));
        keys.connect_key_released(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            move |_, key, _, _| {
                if is_hold_key(key) {
                    preview.release_comparison();
                }
            }
        ));
        imp.compare_button.add_controller(keys);

        self.connect_unmap(Self::release_comparison);
        self.connect_map(Self::follow_window_activity);
    }

    fn follow_window_activity(&self) {
        let imp = self.imp();
        let Some(window) = self.window() else {
            return;
        };
        if let Some((previous, handler)) = imp.compare_window.take()
            && let Some(previous) = previous.upgrade()
        {
            previous.disconnect(handler);
        }
        let handler = window.connect_is_active_notify(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            move |window| {
                if !window.is_active() {
                    preview.release_comparison();
                }
            }
        ));
        imp.compare_window
            .replace(Some((window.downgrade(), handler)));
    }

    fn reset_comparison(&self, asset: &PigouneAssetObject) {
        let imp = self.imp();
        self.release_comparison();
        if let Some(loading) = imp.compare_loading.take() {
            loading.abort();
        }
        imp.zoom_view.set_comparison(None);
        let Some(render) = asset.annotation() else {
            imp.compare.set(Comparison::default());
            imp.compare_document.take();
            imp.compare_button.set_visible(false);
            return;
        };
        let size = asset
            .asset()
            .dimensions
            .map(|dimensions| (dimensions.width(), dimensions.height()));
        let document = AnnotationDocument::from_json(&render.document).ok();
        let available = document.is_some()
            && asset
                .readable_source()
                .is_some_and(|source| source.is_file());
        let pixels = size.map(|(width, height)| u64::from(width) * u64::from(height));
        let mut comparison = imp.compare.get();
        let generation = comparison.show_image(available, pixels);
        imp.compare.set(comparison);
        imp.compare_document.replace(document.unwrap_or_default());
        imp.compare_button.set_visible(true);
        self.update_comparison_button();
        if comparison.original() == Original::Preparing {
            self.load_original(generation);
        }
    }

    fn load_original(&self, generation: u64) {
        let imp = self.imp();
        let Some(asset) = imp.showing.borrow().clone() else {
            return;
        };
        let Some(file) = asset.readable_source() else {
            return;
        };
        let pixels = if imp.compare_document.borrow().crop.is_some() {
            VECTOR_PIXELS
        } else {
            self.render_pixels()
        };
        if let Some(loading) = imp.compare_loading.take() {
            loading.abort();
        }
        let loading = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            async move {
                let detailed = thumbnails::load_shown(&file, pixels).await;
                preview.original_loaded(generation, detailed.map(|detailed| detailed.texture));
            }
        ));
        imp.compare_loading.replace(Some(loading));
    }

    fn original_loaded(&self, generation: u64, texture: Option<gdk::Texture>) {
        let imp = self.imp();
        let mut comparison = imp.compare.get();
        if comparison.generation() != generation {
            return;
        }
        let region = texture
            .as_ref()
            .and_then(|texture| shown_region(&imp.compare_document.borrow(), texture));
        let usable = texture.is_some() && region.is_some();
        if let (Some(texture), Some((region, inset))) = (texture, region) {
            imp.zoom_view.set_comparison(Some((texture, region, inset)));
        }
        let reveal = comparison.loaded(generation, usable);
        imp.compare.set(comparison);
        self.update_comparison_button();
        if reveal {
            self.reveal_original();
        }
    }

    fn press_comparison(&self) {
        let imp = self.imp();
        let mut comparison = imp.compare.get();
        let outcome = comparison.press();
        let generation = comparison.generation();
        imp.compare.set(comparison);
        self.update_comparison_button();
        match outcome {
            PressOutcome::Reveal => self.reveal_original(),
            PressOutcome::StartLoading => self.load_original(generation),
            PressOutcome::Wait | PressOutcome::Nothing => {}
        }
    }

    fn release_comparison(&self) {
        let imp = self.imp();
        let mut comparison = imp.compare.get();
        comparison.release();
        imp.compare.set(comparison);
        if let Some(animation) = imp.compare_animation.take() {
            animation.pause();
        }
        imp.zoom_view.set_comparison_progress(0.0);
        self.update_comparison_button();
    }

    fn reveal_original(&self) {
        let imp = self.imp();
        if !imp.compare.get().revealed() {
            return;
        }
        let preview = self.downgrade();
        let target = adw::CallbackAnimationTarget::new(move |progress| {
            let Some(preview) = preview.upgrade() else {
                return;
            };
            let imp = preview.imp();
            let shown = if imp.compare.get().revealed() {
                progress
            } else {
                0.0
            };
            imp.zoom_view.set_comparison_progress(shown);
        });
        let animation = adw::TimedAnimation::builder()
            .widget(&*imp.zoom_view)
            .value_from(0.0)
            .value_to(1.0)
            .duration(COMPARE_FADE_MS)
            .easing(adw::Easing::EaseOutCubic)
            .target(&target)
            .build();
        animation.play();
        imp.compare_animation.replace(Some(animation));
    }

    fn update_comparison_button(&self) {
        let imp = self.imp();
        let comparison = imp.compare.get();
        let unavailable = comparison.original() == Original::Unavailable;
        imp.compare_button.set_sensitive(!unavailable);
        imp.compare_button.set_tooltip_text(Some(&if unavailable {
            gettext("The original image is not available")
        } else {
            gettext("Hold to See the Original Image")
        }));
        imp.compare_stack
            .set_visible_child_name(if comparison.waiting() { "busy" } else { "icon" });
    }

    fn show_approximation(&self) {
        let banner = &self.imp().load_banner;
        banner.set_title(&gettext(
            "This GIMP image uses features Pigoune cannot draw exactly: the preview is approximate",
        ));
        banner.set_revealed(true);
    }

    fn show_load_failure(&self, has_thumbnail: bool, problem: Option<PreviewProblem>) {
        let banner = &self.imp().load_banner;
        banner.set_title(&match problem {
            Some(PreviewProblem::Pages(PageProblem::Protected)) => {
                gettext("This file is protected by a password: Pigoune cannot show it")
            }
            Some(PreviewProblem::Pages(PageProblem::Unavailable)) => {
                gettext("The program that draws this kind of file is not available")
            }
            Some(PreviewProblem::Gimp(XcfError::Unsupported)) => {
                gettext("Pigoune cannot show this kind of GIMP file")
            }
            Some(PreviewProblem::Gimp(XcfError::TooLarge)) => {
                gettext("This GIMP image is too large to be shown")
            }
            Some(PreviewProblem::Photoshop(PsdError::Unsupported)) => {
                gettext("Pigoune cannot show this kind of Photoshop file, a 32-bit one for example")
            }
            Some(PreviewProblem::Photoshop(PsdError::TooLarge)) => gettext("This Photoshop image is too large to be shown"),
            Some(PreviewProblem::Photoshop(PsdError::NoMergedImage)) => gettext(
                "This Photoshop file was saved without a preview: turn on Maximize Compatibility in Photoshop",
            ),
            _ if has_thumbnail => {
                gettext("The full-size image could not be loaded: showing its thumbnail")
            }
            _ => gettext("This image could not be loaded: its file may be missing or damaged"),
        });
        banner.set_revealed(true);
    }

    fn follow_zoom(&self) {
        let imp = self.imp();
        imp.zoom_button.set_label(&zoom_text(1.0));
        imp.zoom_view.connect_zoom_changed(glib::clone!(
            #[weak(rename_to = preview)]
            self,
            move |zoom| {
                preview.imp().zoom_button.set_label(&zoom_text(zoom));
                preview.sharpen_later(zoom);
            }
        ));
    }

    fn forget_sharpening(&self) {
        if let Some(sharpening) = self.imp().sharpening.take() {
            sharpening.remove();
        }
    }

    fn sharpen_later(&self, zoom: f64) {
        let imp = self.imp();
        self.forget_sharpening();
        let Some(asset) = imp.showing.borrow().clone() else {
            return;
        };
        if !asset.asset().format.is_vector() {
            return;
        }
        let wanted = vector_pixels_for(asset.asset().dimensions, zoom, self.scale_factor());
        if wanted <= imp.vector_pixels.get() {
            return;
        }
        let source = glib::timeout_add_local_once(
            SHARPEN_DELAY,
            glib::clone!(
                #[weak(rename_to = preview)]
                self,
                move || {
                    preview.imp().sharpening.replace(None);
                    preview.load(&asset, wanted, false);
                }
            ),
        );
        imp.sharpening.replace(Some(source));
    }

    fn render_pixels(&self) -> u32 {
        let longest_side = self
            .root()
            .map_or(0, |root| root.width().max(root.height()));
        u32::try_from(longest_side * self.scale_factor())
            .unwrap_or(0)
            .max(SMALLEST_RENDER_PIXELS)
    }
}

impl Default for PigouneAssetPreview {
    fn default() -> Self {
        glib::Object::new()
    }
}

fn is_hold_key(key: gdk::Key) -> bool {
    matches!(
        key,
        gdk::Key::space | gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::KP_Space
    )
}

fn placeholder_size(asset: &PigouneAssetObject, thumbnail: Option<&gdk::Texture>) -> (u32, u32) {
    asset
        .asset()
        .dimensions
        .map(|dimensions| (dimensions.width(), dimensions.height()))
        .or_else(|| {
            thumbnail.map(|texture| {
                (
                    u32::try_from(texture.width()).unwrap_or(1),
                    u32::try_from(texture.height()).unwrap_or(1),
                )
            })
        })
        .unwrap_or((1, 1))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the result is clamped to a few thousand pixels"
)]
fn vector_pixels_for(dimensions: Option<Dimensions>, zoom: f64, scale_factor: i32) -> u32 {
    let longest = dimensions.map_or(SMALLEST_RENDER_PIXELS, |dimensions| {
        dimensions.width().max(dimensions.height())
    });
    let wanted = (f64::from(longest) * zoom * f64::from(scale_factor)).ceil();
    (wanted.max(0.0) as u32).clamp(SMALLEST_RENDER_PIXELS, LARGEST_VECTOR_PIXELS)
}

pub fn zoom_text(zoom: f64) -> String {
    gettext("{percent}%").replace("{percent}", &format!("{:.0}", zoom * 100.0))
}

fn neighbour(current: u32, offset: i32, count: u32) -> Option<u32> {
    if current == gtk::INVALID_LIST_POSITION {
        return None;
    }
    let target = i64::from(current) + i64::from(offset);
    u32::try_from(target)
        .ok()
        .filter(|position| *position < count)
}

fn shown_region(document: &AnnotationDocument, original: &gdk::Texture) -> Option<(Region, Edges)> {
    let crop = document.crop.map(|crop| {
        (
            f64::from(crop.x),
            f64::from(crop.y),
            f64::from(crop.width),
            f64::from(crop.height),
        )
    });
    let sides = u32::try_from(original.width())
        .ok()
        .zip(u32::try_from(original.height()).ok());
    let region = region_of(crop, sides)?;
    let inset = document.shown_dressing().map_or(NO_INSET, |dressing| {
        let (width, height) = crop.map_or_else(
            || (f64::from(original.width()), f64::from(original.height())),
            |(_, _, width, height)| (width, height),
        );
        dressing.edge_shares(width, height)
    });
    Some((region, inset))
}

fn context_menu_model(favorite: bool, editing: bool, annotatable: bool) -> gio::MenuModel {
    let viewing = gio::Menu::new();
    viewing.append_item(&shortcuts::menu_item(
        &gettext("Open With…"),
        "win.open-with",
    ));
    viewing.append_item(&shortcuts::menu_item(
        &gettext("Show in Files"),
        "win.show-in-files",
    ));
    let sharing = gio::Menu::new();
    sharing.append_item(&shortcuts::menu_item(&gettext("Copy"), "win.copy-selected"));
    sharing.append_item(&shortcuts::menu_item(
        &gettext("Export To…"),
        "win.export-selected",
    ));
    sharing.append_item(&shortcuts::menu_item(
        &gettext("Convert and Export…"),
        "win.export-selected-as",
    ));
    if editing {
        sharing.append_item(&shortcuts::menu_item(
            &gettext("Frame and Set as Wallpaper…"),
            "win.set-wallpaper",
        ));
    }
    let menu = gio::Menu::new();
    menu.append_section(None, &viewing);
    if editing && annotatable {
        let creating = gio::Menu::new();
        creating.append_item(&shortcuts::menu_item(&gettext("Annotate…"), "win.annotate"));
        menu.append_section(None, &creating);
    }
    menu.append_section(None, &sharing);
    if editing {
        let organizing = gio::Menu::new();
        let favorite_label = if favorite {
            gettext("Remove from Favorites")
        } else {
            gettext("Add to Favorites")
        };
        organizing.append_item(&shortcuts::menu_item(
            &favorite_label,
            "win.toggle-favorite",
        ));
        organizing.append_item(&shortcuts::menu_item(
            &gettext("Add to a Collection…"),
            "win.add-to-collection",
        ));
        let discarding = gio::Menu::new();
        let trash = gio::MenuItem::new(Some(&gettext("Move to Trash")), Some("win.trash-selected"));
        trash.set_attribute_value("accel", Some(&"Delete".to_variant()));
        discarding.append_item(&trash);
        menu.append_section(None, &organizing);
        menu.append_section(None, &discarding);
    }
    menu.upcast()
}

fn icon_size_label(size: Dimensions) -> String {
    if size.width() == size.height() {
        size.width().to_string()
    } else {
        format!("{} × {}", size.width(), size.height())
    }
}

fn subtitle_text(asset: &Asset, position: u32, count: u32) -> String {
    [
        position_text(position, count),
        asset_facts::summary_text(asset, None),
    ]
    .join(asset_facts::SUMMARY_SEPARATOR)
}

fn asset_at_size(asset: &Asset, size: Dimensions) -> Asset {
    Asset {
        dimensions: Some(size),
        ..asset.clone()
    }
}

fn position_text(position: u32, count: u32) -> String {
    gettext("{position} of {count}")
        .replace("{position}", &(position + 1).to_string())
        .replace("{count}", &count.to_string())
}

#[cfg(test)]
mod tests {
    use pigoune_core::Dimensions;

    use super::{neighbour, vector_pixels_for};

    #[test]
    fn drawings_are_redrawn_for_the_zoom_within_limits() {
        let icon = Dimensions::new(100, 50);
        assert_eq!(vector_pixels_for(icon, 8.0, 1), 800);
        assert_eq!(vector_pixels_for(icon, 8.0, 2), 1600);
        assert_eq!(vector_pixels_for(icon, 1.0, 1), 256);
        assert_eq!(vector_pixels_for(icon, 100.0, 1), 4096);
    }

    #[test]
    fn navigation_moves_by_one_inside_the_grid() {
        assert_eq!(neighbour(3, 1, 10), Some(4));
        assert_eq!(neighbour(3, -1, 10), Some(2));
    }

    #[test]
    fn navigation_stops_at_both_ends() {
        assert_eq!(neighbour(0, -1, 10), None);
        assert_eq!(neighbour(9, 1, 10), None);
    }

    #[test]
    fn navigation_needs_a_selection() {
        assert_eq!(neighbour(gtk::INVALID_LIST_POSITION, 1, 10), None);
    }
}

#[cfg(test)]
pub mod redraw_tests {
    use gtk::subclass::prelude::ObjectSubclassIsExt;

    use super::PigouneAssetPreview;

    pub fn title_of(preview: &PigouneAssetPreview) -> String {
        preview.imp().preview_title.title().into()
    }

    pub fn a_redraw_waiting_for_an_image_is_forgotten_with_it(preview: &PigouneAssetPreview) {
        preview.imp().vector_pixels.set(0);
        preview.sharpen_later(8.0);
        assert!(preview.imp().sharpening.borrow().is_some());

        let start = preview.imp().position.get();
        preview.step(1);
        if preview.imp().position.get() == start {
            preview.step(-1);
        }
        assert_ne!(preview.imp().position.get(), start);

        assert!(
            preview.imp().sharpening.borrow().is_none(),
            "the previous image is not drawn again under the new title"
        );
    }
}
