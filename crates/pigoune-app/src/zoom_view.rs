use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use pigoune_core::annotations::Edges;

use crate::capture_frame::{capture_outline, turn};
use crate::compare_hold::{self, Region};
use crate::zoom_math::{self, Point, Size};

const WHEEL_ZOOM_FACTOR: f64 = 1.25;
const KEY_ZOOM_FACTOR: f64 = 1.25;
const MOVABLE_CURSOR: &str = "grab";
const MOVING_CURSOR: &str = "grabbing";
const BOUNDS_WIDTH: f32 = 1.0;
const BOUNDS_DASH: [f32; 2] = [3.0, 3.0];
const BOUNDS_OPACITY: f32 = 0.35;
const PIXEL_GRID_WIDTH: f32 = 1.0;
const PIXEL_GRID_OPACITY: f32 = 0.15;

type ZoomChangedCallback = Box<dyn Fn(f64)>;
type OverlayCallback = Rc<dyn Fn(&gtk::Snapshot, &gsk::RoundedRect, &graphene::Rect, f64)>;
type UnderlayCallback = Rc<dyn Fn(&gtk::Snapshot, &graphene::Rect, &gsk::RoundedRect, f64)>;
type PointerCallback = Rc<dyn Fn(PointerEvent) -> bool>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PointerEvent {
    Press(Point),
    Drag(Point),
    Release(Point),
    Hover(Point),
    DoublePress(Point),
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Framing {
    pub canvas: Area,
    pub shown: Area,
    pub around: Edges,
    pub top_radius: f64,
    pub radius: f64,
    pub tilt: f64,
}

mod imp {
    use std::cell::{Cell, RefCell};

    use adw::subclass::prelude::*;
    use gtk::prelude::*;
    use gtk::{gdk, glib};

    use super::{
        Edges, Framing, OverlayCallback, PointerCallback, Region, UnderlayCallback,
        ZoomChangedCallback,
    };
    use crate::zoom_math::{Point, Size};

    pub struct PigouneZoomView {
        pub texture: RefCell<Option<gdk::Texture>>,
        pub image: Cell<Size>,
        pub full: Cell<Size>,
        pub crop_origin: Cell<Point>,
        pub framing: Cell<Option<Framing>>,
        pub is_vector: Cell<bool>,
        pub fits: Cell<bool>,
        pub zoom: Cell<f64>,
        pub center: Cell<Point>,
        pub left_view: Cell<Option<(Size, f64, Point)>>,
        pub pointer: Cell<Option<Point>>,
        pub drag_start: Cell<Point>,
        pub dragging: Cell<bool>,
        pub shows_bounds: Cell<bool>,
        pub shows_pixel_grid: Cell<bool>,
        pub pinch_start: Cell<f64>,
        pub on_zoom_changed: RefCell<Option<ZoomChangedCallback>>,
        pub overlay: RefCell<Option<OverlayCallback>>,
        pub underlay: RefCell<Option<UnderlayCallback>>,
        pub on_pointer: RefCell<Option<PointerCallback>>,
        pub claimed: Cell<bool>,
        pub shift_held: Cell<bool>,
        pub alt_held: Cell<bool>,
        pub ctrl_held: Cell<bool>,
        pub drag_origin: Cell<Point>,
        pub cursor_override: RefCell<Option<String>>,
        pub comparison: RefCell<Option<(gdk::Texture, Region, Edges)>>,
        pub comparison_progress: Cell<f64>,
    }

    impl Default for PigouneZoomView {
        fn default() -> Self {
            Self {
                texture: RefCell::default(),
                image: Cell::new(Size {
                    width: 1.0,
                    height: 1.0,
                }),
                full: Cell::new(Size {
                    width: 1.0,
                    height: 1.0,
                }),
                crop_origin: Cell::new(Point { x: 0.0, y: 0.0 }),
                framing: Cell::default(),
                left_view: Cell::default(),
                is_vector: Cell::default(),
                fits: Cell::new(true),
                zoom: Cell::new(1.0),
                center: Cell::new(Point { x: 0.5, y: 0.5 }),
                pointer: Cell::default(),
                drag_start: Cell::new(Point { x: 0.0, y: 0.0 }),
                dragging: Cell::default(),
                shows_bounds: Cell::default(),
                shows_pixel_grid: Cell::default(),
                pinch_start: Cell::new(1.0),
                on_zoom_changed: RefCell::default(),
                overlay: RefCell::default(),
                underlay: RefCell::default(),
                on_pointer: RefCell::default(),
                claimed: Cell::default(),
                shift_held: Cell::default(),
                alt_held: Cell::default(),
                ctrl_held: Cell::default(),
                drag_origin: Cell::new(Point { x: 0.0, y: 0.0 }),
                cursor_override: RefCell::default(),
                comparison: RefCell::default(),
                comparison_progress: Cell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigouneZoomView {
        const NAME: &'static str = "PigouneZoomView";
        type Type = super::PigouneZoomView;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for PigouneZoomView {
        fn constructed(&self) {
            self.parent_constructed();
            let view = self.obj();
            view.set_overflow(gtk::Overflow::Hidden);
            view.set_focusable(true);
            view.set_hexpand(true);
            view.set_vexpand(true);
            view.listen_to_gestures();
        }
    }

    impl WidgetImpl for PigouneZoomView {
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            self.obj().settle_after_resize();
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            self.obj().draw(snapshot);
        }
    }
}

glib::wrapper! {
    pub struct PigouneZoomView(ObjectSubclass<imp::PigouneZoomView>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

fn size_of(width: u32, height: u32) -> Size {
    Size {
        width: f64::from(width.max(1)),
        height: f64::from(height.max(1)),
    }
}

impl PigouneZoomView {
    pub fn connect_zoom_changed(&self, callback: impl Fn(f64) + 'static) {
        self.imp().on_zoom_changed.replace(Some(Box::new(callback)));
    }

    pub fn connect_overlay(
        &self,
        callback: impl Fn(&gtk::Snapshot, &gsk::RoundedRect, &graphene::Rect, f64) + 'static,
    ) {
        self.imp().overlay.replace(Some(Rc::new(callback)));
        self.queue_draw();
    }

    pub fn connect_underlay(
        &self,
        callback: impl Fn(&gtk::Snapshot, &graphene::Rect, &gsk::RoundedRect, f64) + 'static,
    ) {
        self.imp().underlay.replace(Some(Rc::new(callback)));
        self.queue_draw();
    }

    pub fn connect_pointer(&self, callback: impl Fn(PointerEvent) -> bool + 'static) {
        self.imp().on_pointer.replace(Some(Rc::new(callback)));
    }

    pub fn shift_held(&self) -> bool {
        self.imp().shift_held.get()
    }

    pub fn alt_held(&self) -> bool {
        self.imp().alt_held.get()
    }

    pub fn ctrl_held(&self) -> bool {
        self.imp().ctrl_held.get()
    }

    pub fn set_cursor_override(&self, name: Option<&str>) {
        self.imp()
            .cursor_override
            .replace(name.map(ToOwned::to_owned));
        self.update_cursor();
    }

    pub fn view_to_image(&self, x: f64, y: f64) -> Point {
        let bounds = self.image_bounds();
        let zoom = self.zoom();
        let origin = self.imp().crop_origin.get();
        Point {
            x: (x - f64::from(bounds.x())) / zoom + origin.x,
            y: (y - f64::from(bounds.y())) / zoom + origin.y,
        }
    }

    fn send_pointer(&self, event: PointerEvent) -> bool {
        let callback = self.imp().on_pointer.borrow().clone();
        callback.is_some_and(|callback| callback(event))
    }

    pub fn zoom(&self) -> f64 {
        self.imp().zoom.get()
    }

    pub fn show_image(
        &self,
        texture: Option<&gdk::Texture>,
        width: u32,
        height: u32,
        is_vector: bool,
    ) {
        let imp = self.imp();
        imp.texture.replace(texture.cloned());
        let size = size_of(width, height);
        imp.image.set(size);
        imp.full.set(size);
        imp.framing.set(None);
        imp.crop_origin.set(Point { x: 0.0, y: 0.0 });
        imp.is_vector.set(is_vector);
        self.fit_to_view();
    }

    pub fn show_next_image(
        &self,
        texture: Option<&gdk::Texture>,
        (width, height): (u32, u32),
        is_vector: bool,
        keeps_zoom: bool,
    ) {
        let imp = self.imp();
        if !imp.fits.get() {
            imp.left_view
                .set(Some((imp.full.get(), imp.zoom.get(), imp.center.get())));
        }
        if !keeps_zoom {
            imp.left_view.set(None);
        }
        if !self.swap_for_the_same_size(texture, (width, height), is_vector, keeps_zoom) {
            self.show_image(texture, width, height, is_vector);
        }
    }

    pub fn show_loaded_image(
        &self,
        texture: &gdk::Texture,
        (width, height): (u32, u32),
        is_vector: bool,
        keeps_zoom: bool,
    ) {
        let imp = self.imp();
        let left = imp.left_view.take();
        if self.swap_for_the_same_size(Some(texture), (width, height), is_vector, keeps_zoom) {
            return;
        }
        let was_fitted = imp.fits.get();
        self.show_image(Some(texture), width, height, is_vector);
        if let Some((size, zoom, center)) = left.filter(|_| was_fitted && keeps_zoom)
            && size == size_of(width, height)
        {
            imp.fits.set(false);
            self.apply_zoom(zoom, center);
        }
    }

    fn swap_for_the_same_size(
        &self,
        texture: Option<&gdk::Texture>,
        (width, height): (u32, u32),
        is_vector: bool,
        keeps_zoom: bool,
    ) -> bool {
        let imp = self.imp();
        if !keeps_zoom || imp.fits.get() || imp.full.get() != size_of(width, height) {
            return false;
        }
        imp.texture.replace(texture.cloned());
        imp.is_vector.set(is_vector);
        self.queue_draw();
        if let Some(on_zoom_changed) = imp.on_zoom_changed.borrow().as_ref() {
            on_zoom_changed(imp.zoom.get());
        }
        true
    }

    pub fn set_framing(&self, framing: Option<Framing>) {
        self.place_framing(framing);
        self.fit_to_view();
    }

    pub fn follow_framing(&self, framing: Option<Framing>) {
        let imp = self.imp();
        if imp.framing.get() == framing {
            return;
        }
        let before = imp.crop_origin.get();
        self.place_framing(framing);
        if imp.fits.get() {
            self.fit_to_view();
            return;
        }
        let (center, after) = (imp.center.get(), imp.crop_origin.get());
        self.apply_zoom(
            imp.zoom.get(),
            Point {
                x: center.x + before.x - after.x,
                y: center.y + before.y - after.y,
            },
        );
    }

    fn place_framing(&self, framing: Option<Framing>) {
        let imp = self.imp();
        imp.framing.set(framing);
        if let Some(Framing { canvas, .. }) = framing {
            imp.crop_origin.set(Point {
                x: canvas.x,
                y: canvas.y,
            });
            imp.image.set(Size {
                width: canvas.width.max(1.0),
                height: canvas.height.max(1.0),
            });
        } else {
            imp.crop_origin.set(Point { x: 0.0, y: 0.0 });
            imp.image.set(imp.full.get());
        }
    }

    pub fn framing(&self) -> Option<Framing> {
        self.imp().framing.get()
    }

    fn shown_outline(&self, bounds: &graphene::Rect, whole: &graphene::Rect) -> gsk::RoundedRect {
        let imp = self.imp();
        let zoom = imp.zoom.get();
        match imp.framing.get() {
            Some(framing) if framing.shown != framing.canvas || framing.radius > 0.0 => {
                let shown = framing.shown;
                capture_outline(
                    graphene::Rect::new(
                        whole.x() + point_to_f32(shown.x * zoom),
                        whole.y() + point_to_f32(shown.y * zoom),
                        point_to_f32(shown.width * zoom),
                        point_to_f32(shown.height * zoom),
                    ),
                    point_to_f32(framing.top_radius * zoom),
                    point_to_f32(framing.radius * zoom),
                )
            }
            _ => gsk::RoundedRect::from_rect(*bounds, 0.0),
        }
    }

    pub fn set_comparison(&self, layer: Option<(gdk::Texture, Region, Edges)>) {
        let imp = self.imp();
        imp.comparison.replace(layer);
        imp.comparison_progress.set(0.0);
        self.queue_draw();
    }

    #[cfg(test)]
    pub fn comparison_region(&self) -> Option<Region> {
        let layer = self.imp().comparison.borrow();
        layer.as_ref().map(|(_, region, _)| *region)
    }

    #[cfg(test)]
    pub fn comparison_inset(&self) -> Option<Edges> {
        let layer = self.imp().comparison.borrow();
        layer.as_ref().map(|(_, _, inset)| *inset)
    }

    pub fn set_comparison_progress(&self, progress: f64) {
        let imp = self.imp();
        let progress = if imp.comparison.borrow().is_some() {
            progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        imp.comparison_progress.set(progress);
        self.queue_draw();
    }

    pub fn comparison_progress(&self) -> f64 {
        self.imp().comparison_progress.get()
    }

    pub fn texture(&self) -> Option<gdk::Texture> {
        self.imp().texture.borrow().clone()
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "drawing coordinates fit easily in f32"
    )]
    pub fn image_bounds(&self) -> graphene::Rect {
        let imp = self.imp();
        let zoom = imp.zoom.get();
        let image = imp.image.get();
        let center = imp.center.get();
        let view_center = self.view_center();
        graphene::Rect::new(
            (view_center.x - center.x * zoom) as f32,
            (view_center.y - center.y * zoom) as f32,
            (image.width * zoom) as f32,
            (image.height * zoom) as f32,
        )
    }

    pub fn set_shows_bounds(&self, shows_bounds: bool) {
        self.imp().shows_bounds.set(shows_bounds);
        self.queue_draw();
    }

    pub fn set_shows_pixel_grid(&self, shows_pixel_grid: bool) {
        self.imp().shows_pixel_grid.set(shows_pixel_grid);
        self.queue_draw();
    }

    pub fn replace_texture(&self, texture: &gdk::Texture) {
        self.imp().texture.replace(Some(texture.clone()));
        self.queue_draw();
    }

    pub fn fit_to_view(&self) {
        let imp = self.imp();
        imp.fits.set(true);
        self.apply_zoom(self.fit(), self.image_center());
    }

    pub fn show_actual_size(&self) {
        self.zoom_to(zoom_math::ACTUAL_SIZE, self.view_center());
    }

    pub fn zoom_in(&self) {
        self.zoom_to(self.zoom() * KEY_ZOOM_FACTOR, self.view_center());
    }

    pub fn zoom_out(&self) {
        self.zoom_to(self.zoom() / KEY_ZOOM_FACTOR, self.view_center());
    }

    pub fn pan(&self, direction_x: f64, direction_y: f64) {
        let imp = self.imp();
        let center = zoom_math::pan_center(
            imp.center.get(),
            self.view_size(),
            imp.image.get(),
            imp.zoom.get(),
            Point {
                x: direction_x,
                y: direction_y,
            },
        );
        if center != imp.center.get() {
            imp.fits.set(false);
            imp.center.set(center);
            self.queue_draw();
        }
    }

    fn zoom_to(&self, zoom: f64, anchor: Point) {
        let imp = self.imp();
        let old_zoom = self.zoom();
        let new_zoom = zoom_math::allowed_zoom(zoom, self.fit());
        imp.fits.set(false);
        let view_center = self.view_center();
        let anchor_offset = Point {
            x: anchor.x - view_center.x,
            y: anchor.y - view_center.y,
        };
        let center = zoom_math::zoom_around(imp.center.get(), anchor_offset, old_zoom, new_zoom);
        self.apply_zoom(new_zoom, center);
    }

    fn apply_zoom(&self, zoom: f64, center: Point) {
        let imp = self.imp();
        let changed = (imp.zoom.get() - zoom).abs() > f64::EPSILON;
        imp.zoom.set(zoom);
        imp.center.set(zoom_math::clamp_center(
            center,
            self.view_size(),
            imp.image.get(),
            zoom,
        ));
        self.queue_draw();
        self.update_cursor();
        if changed && let Some(on_zoom_changed) = imp.on_zoom_changed.borrow().as_ref() {
            on_zoom_changed(zoom);
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "pixel counts and drawing coordinates fit easily"
    )]
    fn draw_pixel_grid(&self, snapshot: &gtk::Snapshot, bounds: &graphene::Rect, zoom: f64) {
        let image = self.imp().image.get();
        let view = self.view_size();
        let columns = image.width.round() as u32;
        let rows = image.height.round() as u32;
        let builder = gsk::PathBuilder::new();
        for column in
            zoom_math::visible_grid_lines(f64::from(bounds.x()), zoom, columns, view.width)
        {
            let x = bounds.x() + (f64::from(column) * zoom) as f32;
            builder.move_to(x, bounds.y().max(0.0));
            builder.line_to(x, (bounds.y() + bounds.height()).min(view.height as f32));
        }
        for row in zoom_math::visible_grid_lines(f64::from(bounds.y()), zoom, rows, view.height) {
            let y = bounds.y() + (f64::from(row) * zoom) as f32;
            builder.move_to(bounds.x().max(0.0), y);
            builder.line_to((bounds.x() + bounds.width()).min(view.width as f32), y);
        }
        snapshot.append_stroke(
            &builder.to_path(),
            &gsk::Stroke::new(PIXEL_GRID_WIDTH),
            &self.color().with_alpha(PIXEL_GRID_OPACITY),
        );
    }

    fn update_cursor(&self) {
        let imp = self.imp();
        if let Some(name) = imp.cursor_override.borrow().as_deref() {
            self.set_cursor_from_name(Some(name));
            return;
        }
        let cursor = match (imp.texture.borrow().is_some(), imp.dragging.get()) {
            (true, false) if self.can_pan() => Some(MOVABLE_CURSOR),
            (true, true) if self.can_pan() => Some(MOVING_CURSOR),
            _ => None,
        };
        self.set_cursor_from_name(cursor);
    }

    fn can_pan(&self) -> bool {
        let imp = self.imp();
        zoom_math::can_pan(self.view_size(), imp.image.get(), imp.zoom.get())
    }

    fn settle_after_resize(&self) {
        let imp = self.imp();
        if imp.fits.get() {
            self.apply_zoom(self.fit(), self.image_center());
        } else {
            self.apply_zoom(imp.zoom.get(), imp.center.get());
        }
    }

    fn fit(&self) -> f64 {
        let imp = self.imp();
        zoom_math::fit_zoom(self.view_size(), imp.image.get(), imp.is_vector.get())
    }

    fn view_size(&self) -> Size {
        Size {
            width: f64::from(self.width()),
            height: f64::from(self.height()),
        }
    }

    fn view_center(&self) -> Point {
        let size = self.view_size();
        Point {
            x: size.width / 2.0,
            y: size.height / 2.0,
        }
    }

    fn image_center(&self) -> Point {
        let image = self.imp().image.get();
        Point {
            x: image.width / 2.0,
            y: image.height / 2.0,
        }
    }

    fn draw(&self, snapshot: &gtk::Snapshot) {
        let imp = self.imp();
        let Some(texture) = imp.texture.borrow().clone() else {
            return;
        };
        let zoom = imp.zoom.get();
        let full = imp.full.get();
        let bounds = self.image_bounds();
        let origin = imp.crop_origin.get();
        let whole = graphene::Rect::new(
            bounds.x() - point_to_f32(origin.x * zoom),
            bounds.y() - point_to_f32(origin.y * zoom),
            point_to_f32(full.width * zoom),
            point_to_f32(full.height * zoom),
        );
        let filter = if zoom_math::shows_sharp_pixels(
            zoom,
            full.width,
            f64::from(texture.width()),
            imp.is_vector.get(),
        ) && !self.is_tilted()
        {
            gsk::ScalingFilter::Nearest
        } else {
            gsk::ScalingFilter::Trilinear
        };
        let shown = self.shown_outline(&bounds, &whole);
        let underlay = imp.underlay.borrow().clone();
        if let Some(underlay) = underlay {
            underlay(snapshot, &bounds, &shown, zoom);
        }
        snapshot.save();
        self.tilt_as_framed(snapshot, &shown, zoom);
        push_outline(snapshot, &shown);
        let layer = imp.comparison.borrow().clone();
        let progress = imp.comparison_progress.get();
        match layer.filter(|_| progress > 0.0) {
            Some((original, region, inset)) => {
                snapshot.push_cross_fade(progress.min(1.0));
                snapshot.append_scaled_texture(&texture, filter, &whole);
                snapshot.pop();
                let shown = compare_hold::inside(
                    (bounds.x(), bounds.y(), bounds.width(), bounds.height()),
                    inset,
                );
                let (x, y, width, height) = compare_hold::destination(shown, region);
                snapshot.push_clip(&graphene::Rect::new(shown.0, shown.1, shown.2, shown.3));
                snapshot.append_scaled_texture(
                    &original,
                    filter,
                    &graphene::Rect::new(x, y, width, height),
                );
                snapshot.pop();
                snapshot.pop();
            }
            None => snapshot.append_scaled_texture(&texture, filter, &whole),
        }
        snapshot.pop();
        if imp.shows_pixel_grid.get() && zoom_math::shows_pixel_grid(zoom, imp.is_vector.get()) {
            self.draw_pixel_grid(snapshot, &bounds, zoom);
        }
        snapshot.restore();
        if imp.shows_bounds.get() {
            draw_bounds(snapshot, &bounds, &self.color());
        }
        let overlay = imp.overlay.borrow().clone();
        if let Some(overlay) = overlay {
            overlay(snapshot, &shown, &whole, zoom);
        }
    }

    fn is_tilted(&self) -> bool {
        self.imp()
            .framing
            .get()
            .is_some_and(|framing| framing.tilt != 0.0)
    }

    fn tilt_as_framed(&self, snapshot: &gtk::Snapshot, shown: &gsk::RoundedRect, zoom: f64) {
        if let Some((card, tilt)) = self.tilted_card(shown, zoom) {
            turn(snapshot, &card, tilt);
        }
    }

    fn tilted_card(&self, shown: &gsk::RoundedRect, zoom: f64) -> Option<(graphene::Rect, f32)> {
        let framing = self.imp().framing.get()?;
        let around = framing.around;
        let side = |length: f64| point_to_f32(length * zoom);
        let capture = shown.bounds();
        let card = graphene::Rect::new(
            capture.x() - side(around.left),
            capture.y() - side(around.top),
            capture.width() + side(around.left + around.right),
            capture.height() + side(around.top + around.bottom),
        );
        Some((card, point_to_f32(framing.tilt)))
    }

    pub fn push_canvas(&self, snapshot: &gtk::Snapshot) {
        snapshot.push_clip(&self.image_bounds());
    }

    fn start_pulling(&self) {
        let imp = self.imp();
        imp.drag_start.set(imp.center.get());
        imp.dragging.set(true);
        self.update_cursor();
    }

    fn pull(&self, offset_x: f64, offset_y: f64) {
        let imp = self.imp();
        if offset_x != 0.0 || offset_y != 0.0 {
            imp.fits.set(false);
        }
        let start = imp.drag_start.get();
        let zoom = imp.zoom.get();
        let pulled = Point {
            x: start.x - offset_x / zoom,
            y: start.y - offset_y / zoom,
        };
        imp.center.set(zoom_math::clamp_center(
            pulled,
            self.view_size(),
            imp.image.get(),
            zoom,
        ));
        self.queue_draw();
    }

    fn stop_pulling(&self) {
        self.imp().dragging.set(false);
        self.update_cursor();
    }

    fn listen_to_the_middle_button(&self) {
        let drag = gtk::GestureDrag::new();
        drag.set_button(gdk::BUTTON_MIDDLE);
        drag.connect_drag_begin(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |gesture, _, _| {
                if view.imp().claimed.get() || view.imp().dragging.get() {
                    gesture.set_state(gtk::EventSequenceState::Denied);
                    return;
                }
                gesture.set_state(gtk::EventSequenceState::Claimed);
                view.start_pulling();
            }
        ));
        drag.connect_drag_update(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, offset_x, offset_y| view.pull(offset_x, offset_y)
        ));
        drag.connect_end(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _| view.stop_pulling()
        ));
        self.add_controller(drag);
    }

    fn listen_to_drag(&self) {
        let drag = gtk::GestureDrag::new();
        drag.connect_drag_begin(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |gesture, x, y| {
                let imp = view.imp();
                imp.shift_held.set(shift_pressed(gesture));
                imp.alt_held.set(alt_pressed(gesture));
                imp.ctrl_held.set(ctrl_pressed(gesture));
                imp.drag_origin.set(Point { x, y });
                let claimed = view.send_pointer(PointerEvent::Press(view.view_to_image(x, y)));
                imp.claimed.set(claimed);
                if claimed {
                    return;
                }
                view.start_pulling();
            }
        ));
        drag.connect_drag_end(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |gesture, offset_x, offset_y| {
                let imp = view.imp();
                imp.shift_held.set(shift_pressed(gesture));
                imp.alt_held.set(alt_pressed(gesture));
                imp.ctrl_held.set(ctrl_pressed(gesture));
                if imp.claimed.replace(false) {
                    let origin = imp.drag_origin.get();
                    let point = view.view_to_image(origin.x + offset_x, origin.y + offset_y);
                    view.send_pointer(PointerEvent::Release(point));
                    return;
                }
                view.stop_pulling();
            }
        ));
        drag.connect_drag_update(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |gesture, offset_x, offset_y| {
                let imp = view.imp();
                imp.shift_held.set(shift_pressed(gesture));
                imp.alt_held.set(alt_pressed(gesture));
                imp.ctrl_held.set(ctrl_pressed(gesture));
                if imp.claimed.get() {
                    let origin = imp.drag_origin.get();
                    let point = view.view_to_image(origin.x + offset_x, origin.y + offset_y);
                    view.send_pointer(PointerEvent::Drag(point));
                    return;
                }
                view.pull(offset_x, offset_y);
            }
        ));
        drag.connect_cancel(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _| {
                let imp = view.imp();
                if imp.claimed.replace(false) {
                    view.send_pointer(PointerEvent::Cancel);
                    return;
                }
                view.stop_pulling();
            }
        ));
        self.add_controller(drag);
        let click = gtk::GestureClick::new();
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, presses, x, y| {
                if presses == 2 {
                    view.send_pointer(PointerEvent::DoublePress(view.view_to_image(x, y)));
                }
            }
        ));
        self.add_controller(click);
    }

    fn listen_to_gestures(&self) {
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |controller, x, y| {
                view.imp().pointer.set(Some(Point { x, y }));
                view.imp().ctrl_held.set(
                    controller
                        .current_event_state()
                        .contains(gdk::ModifierType::CONTROL_MASK),
                );
                view.send_pointer(PointerEvent::Hover(view.view_to_image(x, y)));
            }
        ));
        motion.connect_leave(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_| view.imp().pointer.set(None)
        ));
        self.add_controller(motion);

        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        wheel.connect_scroll(glib::clone!(
            #[weak(rename_to = view)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, _, vertical| {
                let anchor = view
                    .imp()
                    .pointer
                    .get()
                    .unwrap_or_else(|| view.view_center());
                view.zoom_to(view.zoom() * WHEEL_ZOOM_FACTOR.powf(-vertical), anchor);
                glib::Propagation::Stop
            }
        ));
        self.add_controller(wheel);

        self.listen_to_drag();
        self.listen_to_the_middle_button();

        let pinch = gtk::GestureZoom::new();
        pinch.connect_begin(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _| view.imp().pinch_start.set(view.zoom())
        ));
        pinch.connect_scale_changed(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |gesture, scale| {
                let anchor = gesture
                    .bounding_box_center()
                    .map_or_else(|| view.view_center(), |(x, y)| Point { x, y });
                view.zoom_to(view.imp().pinch_start.get() * scale, anchor);
            }
        ));
        self.add_controller(pinch);

        let double_click = gtk::GestureClick::new();
        double_click.connect_pressed(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, presses, x, y| {
                if presses != 2 || view.imp().on_pointer.borrow().is_some() {
                    return;
                }
                if view.imp().fits.get() {
                    view.zoom_to(zoom_math::ACTUAL_SIZE, Point { x, y });
                } else {
                    view.fit_to_view();
                }
            }
        ));
        self.add_controller(double_click);
    }
}

fn shift_pressed(gesture: &gtk::GestureDrag) -> bool {
    gesture
        .current_event_state()
        .contains(gdk::ModifierType::SHIFT_MASK)
}

fn ctrl_pressed(gesture: &gtk::GestureDrag) -> bool {
    gesture
        .current_event_state()
        .contains(gdk::ModifierType::CONTROL_MASK)
}

fn alt_pressed(gesture: &gtk::GestureDrag) -> bool {
    gesture
        .current_event_state()
        .contains(gdk::ModifierType::ALT_MASK)
}

pub fn push_outline(snapshot: &gtk::Snapshot, outline: &gsk::RoundedRect) {
    if outline.is_rectilinear() {
        snapshot.push_clip(outline.bounds());
    } else {
        snapshot.push_rounded_clip(outline);
    }
}

fn draw_bounds(snapshot: &gtk::Snapshot, bounds: &graphene::Rect, color: &gdk::RGBA) {
    let half = BOUNDS_WIDTH / 2.0;
    let outline = graphene::Rect::new(
        bounds.x() - half,
        bounds.y() - half,
        bounds.width() + BOUNDS_WIDTH,
        bounds.height() + BOUNDS_WIDTH,
    );
    let builder = gsk::PathBuilder::new();
    builder.add_rect(&outline);
    let dashed = gsk::Stroke::new(BOUNDS_WIDTH);
    dashed.set_dash(&BOUNDS_DASH);
    snapshot.append_stroke(
        &builder.to_path(),
        &dashed,
        &color.with_alpha(BOUNDS_OPACITY),
    );
}

impl Default for PigouneZoomView {
    fn default() -> Self {
        glib::Object::new()
    }
}

fn point_to_f32(value: f64) -> f32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "drawing coordinates fit easily in f32"
    )]
    let narrowed = value as f32;
    narrowed
}
