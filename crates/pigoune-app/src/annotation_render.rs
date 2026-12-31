use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use gtk::prelude::*;
use gtk::{gdk, graphene, gsk, pango};
use pigoune_core::annotations::Turning;
use pigoune_core::annotations::{
    AnnotationDocument, Color, CropEditor, Geometry, Guide, Handle, Ink, Outline, Overflow,
    PathStep, Point, Rect, Shape, Stroke, TEXT_BACKDROP_SHARE, TEXT_OUTLINE_SHARE, Value,
    arrow_curve_control, arrow_head, bubble_parts, bubble_text_box, curve_point, curve_polyline,
    dash_pattern, guide_extent, handles_with_extent, head_size_factor, ink_ellipse, ink_line,
    ink_outline, ink_rectangle, points_bounds, rotate_point, rotated_bounds, rotation_handle,
    rotation_of, rounded_spot_radius, shape_bounds, shape_pivot, shown_handles, sketch_curve,
    sketch_line, sketch_outline, sketched_curve, step_label, text_visual_bounds,
};

use crate::capture_frame::turn;
use crate::companion_pictures::CompanionPictures;
use crate::fonts::CARTOON_FAMILY;
use crate::tiled_render;
use crate::zoom_view::push_outline;

const SHADOW_OFFSET: (f32, f32) = (2.0, 3.0);
const SHADOW_BLUR: f32 = 6.0;
const HARD_SHADOW_OFFSET: f32 = 4.0;
const SHADOW_OPACITY: f32 = 0.45;
const SHADOW_REFERENCE_WIDTH: f32 = 1200.0;
const SHADOW_LARGEST_SCALE: f32 = 4.0;
const SELECTION_COLOR: (f32, f32, f32) = (0.21, 0.52, 0.89);
const UNDERLINE_COLOR: gdk::RGBA = gdk::RGBA::new(1.0, 1.0, 1.0, 0.7);
const GUIDE_COLOR: (f32, f32, f32) = (0.93, 0.22, 0.55);
const BLUR_REACH_PER_RADIUS: f32 = 2.0;
const BLUR_STEPS_PER_RADIUS: f32 = 8.0;
const LONGEST_BLUR_STEP: f32 = 8.0;
const HAIR: f32 = 0.01;
const WHOLE_IMAGE_SLACK: f32 = 0.1;
const SELECTION_PADDING: f32 = 6.0;
const SELECTION_DASH: [f32; 2] = [5.0, 4.0];
const CROP_LINE_WIDTH: f32 = 2.0;
const CROP_SHADE_WIDTH: f32 = 4.0;
const ANGLE_LABEL_SIZE: f64 = 12.0;
const ANGLE_LABEL_GAP: f32 = 6.0;
const ANGLE_LABEL_PADDING: f32 = 4.0;
pub const HANDLE_SIZE: f32 = 10.0;
pub const HANDLE_REACH_PIXELS: f32 = 9.0;

type TileKey = ([u32; 5], u64);

struct Tracing {
    shape: Shape,
    ordinal: u32,
    fonts: u32,
    node: Option<gsk::RenderNode>,
    last_used: u64,
}

#[derive(Default)]
pub struct PixelCache {
    tracings: RefCell<Vec<Tracing>>,
    tiles: RefCell<HashMap<TileKey, (gdk::Texture, u64)>>,
    frame: Cell<u64>,
    is_translucent: Cell<Option<bool>>,
}

impl PixelCache {
    pub fn clear(&self) {
        self.tiles.borrow_mut().clear();
        self.tracings.borrow_mut().clear();
        self.is_translucent.set(None);
    }

    pub fn forget_the_tiles(&self) {
        self.tiles.borrow_mut().clear();
    }

    pub fn start_a_frame(&self) {
        let drawn = self.frame.get();
        self.tiles
            .borrow_mut()
            .retain(|_, (_, last_used)| *last_used == drawn);
        self.tracings
            .borrow_mut()
            .retain(|tracing| tracing.last_used == drawn);
        self.frame.set(drawn + 1);
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.tiles.borrow().len()
    }

    fn tile(
        &self,
        key: TileKey,
        most: usize,
        render: impl FnOnce() -> Option<gdk::Texture>,
    ) -> Option<gdk::Texture> {
        let frame = self.frame.get();
        if let Some((tile, last_used)) = self.tiles.borrow_mut().get_mut(&key) {
            *last_used = frame;
            return Some(tile.clone());
        }
        let tile = render()?;
        let mut tiles = self.tiles.borrow_mut();
        if tiles.len() >= most {
            tiles.clear();
        }
        tiles.insert(key, (tile.clone(), frame));
        Some(tile)
    }

    #[cfg(test)]
    pub fn tracings(&self) -> Vec<usize> {
        let tracings = self.tracings.borrow();
        let nodes = tracings.iter().filter_map(|tracing| tracing.node.as_ref());
        nodes.map(|node| node.as_ptr().addr()).collect()
    }

    fn tracing(
        &self,
        shape: &Shape,
        draw: &Draw,
        trace: impl FnOnce(&gtk::Snapshot),
    ) -> Option<gsk::RenderNode> {
        let (frame, fonts) = (self.frame.get(), draw.pango.serial());
        let mut tracings = self.tracings.borrow_mut();
        let known = tracings.iter_mut().find(|known| {
            known.ordinal == draw.ordinal && known.fonts == fonts && known.shape == *shape
        });
        if let Some(known) = known {
            known.last_used = frame;
            return known.node.clone();
        }
        let snapshot = gtk::Snapshot::new();
        trace(&snapshot);
        let node = snapshot.to_node();
        tracings.push(Tracing {
            shape: shape.clone(),
            ordinal: draw.ordinal,
            fonts,
            node: node.clone(),
            last_used: frame,
        });
        node
    }

    fn is_translucent(&self, texture: &gdk::Texture) -> bool {
        let known = self.is_translucent.get();
        let translucent = known.unwrap_or_else(|| lets_light_through(texture));
        self.is_translucent.set(Some(translucent));
        translucent
    }
}

const PIXEL_CACHE_LIMIT: usize = 24;

pub struct Backdrop<'a> {
    pub texture: &'a gdk::Texture,
    pub renderer: &'a gsk::Renderer,
    pub cache: &'a PixelCache,
    pub companions: &'a CompanionPictures,
}

pub struct Scene<'a> {
    pub backdrop: &'a Backdrop<'a>,
    pub document: &'a AnnotationDocument,
    pub upto: usize,
}

pub struct Draw<'a> {
    pub pango: &'a pango::Context,
    pub ordinal: u32,
    pub scene: Option<&'a Scene<'a>>,
}

type Renderer = fn(&gtk::Snapshot, &Shape, &Draw);

const RENDERERS: [(&str, Renderer); 13] = [
    ("rectangle", draw_rectangle),
    ("ellipse", draw_ellipse),
    ("line", draw_line),
    ("arrow", draw_arrow),
    ("pen", draw_pen),
    ("highlighter", draw_highlighter),
    ("step", draw_step),
    ("text", draw_text),
    ("blur", draw_blur),
    ("pixelate", draw_pixelate),
    ("spotlight", draw_spotlight),
    ("bubble", draw_bubble),
    ("picture", draw_picture),
];

#[cfg(test)]
fn drawn_kinds() -> impl Iterator<Item = &'static str> {
    RENDERERS.iter().map(|(kind, _)| *kind)
}

fn rgba(color: Color) -> gdk::RGBA {
    gdk::RGBA::new(
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0,
        f32::from(color.a) / 255.0,
    )
}

fn graphene_rect(rect: Rect) -> graphene::Rect {
    graphene::Rect::new(rect.x, rect.y, rect.width, rect.height)
}

fn stroke_of(shape: &Shape, rounded: bool) -> gsk::Stroke {
    let width = shape.number("width").max(0.5);
    let stroke = gsk::Stroke::new(width);
    stroke.set_line_join(gsk::LineJoin::Round);
    let dash = shape.choice("dash");
    if let Some(pattern) = dash_pattern(dash, width) {
        stroke.set_dash(&pattern);
    }
    stroke.set_line_cap(if rounded || dash == "dotted" {
        gsk::LineCap::Round
    } else {
        gsk::LineCap::Butt
    });
    stroke
}

fn box_of(shape: &Shape) -> Option<Rect> {
    match shape.geometry {
        Geometry::Box(rect) => Some(rect),
        _ => None,
    }
}

fn ends_of(shape: &Shape) -> Option<(Point, Point)> {
    match shape.geometry {
        Geometry::TwoPoints { from, to } => Some((from, to)),
        _ => None,
    }
}

fn segment_path(from: Point, to: Point) -> gsk::Path {
    let builder = gsk::PathBuilder::new();
    builder.move_to(from.x, from.y);
    builder.line_to(to.x, to.y);
    builder.to_path()
}

fn rounded_rectangle_path(bounds: Rect, radius: f32) -> gsk::Path {
    let limit = bounds.width.min(bounds.height) / 2.0;
    let corner = graphene::Size::new(radius.min(limit), radius.min(limit));
    let rounded = gsk::RoundedRect::new(graphene_rect(bounds), corner, corner, corner, corner);
    let builder = gsk::PathBuilder::new();
    builder.add_rounded_rect(&rounded);
    builder.to_path()
}

fn ellipse_path(bounds: Rect) -> gsk::Path {
    let half = graphene::Size::new(bounds.width / 2.0, bounds.height / 2.0);
    let rounded = gsk::RoundedRect::new(graphene_rect(bounds), half, half, half, half);
    let builder = gsk::PathBuilder::new();
    builder.add_rounded_rect(&rounded);
    builder.to_path()
}

pub struct Page<'a> {
    pub document: &'a AnnotationDocument,
    pub context: &'a pango::Context,
    pub backdrop: Option<&'a Backdrop<'a>>,
    pub skipped: Option<u32>,
    pub being_drawn: Option<&'a Shape>,
}

pub struct Edge<'a> {
    pub shown: &'a gsk::RoundedRect,
    pub on_the_image: gsk::RoundedRect,
    pub leaning: Option<Leaning>,
    pub picture: (u32, u32),
    pub enter: &'a dyn Fn(&gtk::Snapshot),
    pub scale: f32,
    pub behind: &'a Behind<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Leaning {
    pub card: graphene::Rect,
    pub tilt: f32,
}

impl Edge<'_> {
    fn open_the_image(&self, snapshot: &gtk::Snapshot) {
        snapshot.save();
        let Some(leaning) = self.leaning else {
            push_outline(snapshot, self.shown);
            snapshot.save();
            (self.enter)(snapshot);
            return;
        };
        (self.enter)(snapshot);
        turn(snapshot, &leaning.card, leaning.tilt);
        push_outline(snapshot, &self.on_the_image);
        snapshot.save();
        turn(snapshot, &leaning.card, -leaning.tilt);
    }

    fn append_the_picture(&self, snapshot: &gtk::Snapshot, picture: &dyn Fn(&gtk::Snapshot)) {
        snapshot.save();
        if let Some(leaning) = self.leaning {
            turn(snapshot, &leaning.card, leaning.tilt);
        }
        picture(snapshot);
        snapshot.restore();
    }

    fn within_the_image(&self, snapshot: &gtk::Snapshot, draw: impl Fn(&gtk::Snapshot)) {
        snapshot.save();
        if let Some(leaning) = self.leaning {
            turn(snapshot, &leaning.card, leaning.tilt);
        }
        push_outline(snapshot, &self.on_the_image);
        snapshot.save();
        if let Some(leaning) = self.leaning {
            turn(snapshot, &leaning.card, -leaning.tilt);
        }
        draw(snapshot);
        snapshot.restore();
        snapshot.pop();
        snapshot.restore();
    }

    fn laid_flat(&self, point: Point) -> Point {
        self.leaning.map_or(point, |leaning| {
            let middle = leaning.card.center();
            let middle = Point {
                x: middle.x(),
                y: middle.y(),
            };
            rotate_point(point, middle, -leaning.tilt)
        })
    }

    fn covers(&self, area: &graphene::Rect) -> bool {
        if self.leaning.is_none() {
            return self.on_the_image.contains_rect(*area);
        }
        let area = Rect {
            x: area.x(),
            y: area.y(),
            width: area.width(),
            height: area.height(),
        };
        corners_of(area).into_iter().all(|corner| {
            let corner = self.laid_flat(corner);
            self.on_the_image
                .contains_point(graphene::Point::new(corner.x, corner.y))
        })
    }

    fn has_the_whole_of(&self, mask: &Shape) -> bool {
        let Some(region) = shape_bounds(mask) else {
            return false;
        };
        let seen = |corner: Point| {
            shape_pivot(mask, None).map_or(corner, |pivot| {
                rotate_point(corner, pivot, rotation_of(mask))
            })
        };
        let image = self
            .on_the_image
            .bounds()
            .inset_r(-WHOLE_IMAGE_SLACK, -WHOLE_IMAGE_SLACK);
        corners_of(region).into_iter().all(|corner| {
            let corner = self.laid_flat(seen(corner));
            image.contains_point(&graphene::Point::new(corner.x, corner.y))
        })
    }

    fn holds(&self, area: &graphene::Rect) -> bool {
        self.leaning.is_none() && self.on_the_image.contains_rect(*area)
    }
}

fn close_the_image(snapshot: &gtk::Snapshot) {
    snapshot.restore();
    snapshot.pop();
    snapshot.restore();
}

type PaintBehind<'a> = Box<dyn Fn(&gtk::Snapshot, &Seen) + 'a>;

pub struct Behind<'a> {
    pub paint: PaintBehind<'a>,
    pub room: graphene::Rect,
    pub is_clear: bool,
    pub signature: u64,
}

pub struct Part {
    pub area: graphene::Rect,
    pub scale: f32,
    pub reach: f32,
}

pub struct Seen<'a> {
    pub part: &'a Part,
    pub shown: Option<graphene::Rect>,
}

impl Page<'_> {
    pub fn append(&self, snapshot: &gtk::Snapshot) {
        for index in 0..self.document.objects.len() {
            self.append_object(snapshot, index);
        }
        self.append_what_is_being_drawn(snapshot);
    }

    pub fn append_around(
        &self,
        snapshot: &gtk::Snapshot,
        edge: &Edge,
        picture: impl Fn(&gtk::Snapshot),
    ) {
        self.append_the_first(self.document.objects.len() + 1, snapshot, edge, &picture);
    }

    fn append_the_first(
        &self,
        count: usize,
        snapshot: &gtk::Snapshot,
        edge: &Edge,
        picture: &dyn Fn(&gtk::Snapshot),
    ) {
        edge.open_the_image(snapshot);
        edge.append_the_picture(snapshot, picture);
        let mut is_open = true;
        for index in 0..count {
            if let Some(node) = self.beyond(edge, index) {
                if is_open {
                    close_the_image(snapshot);
                    is_open = false;
                }
                snapshot.save();
                (edge.enter)(snapshot);
                snapshot.append_node(&node);
                snapshot.restore();
                continue;
            }
            if !is_open {
                edge.open_the_image(snapshot);
                is_open = true;
            }
            self.append_part(snapshot, index);
        }
        if is_open {
            close_the_image(snapshot);
        }
    }

    fn is_a_spotlight(&self, index: usize) -> bool {
        self.shape_at(index)
            .is_some_and(|shape| shape.kind == "spotlight")
    }

    fn shape_at(&self, index: usize) -> Option<&Shape> {
        match self.document.objects.get(index) {
            Some(object) => object.shape().filter(|_| object.is_rendered()),
            None => self.being_drawn,
        }
    }

    fn mask_at(&self, index: usize) -> Option<&Shape> {
        self.shape_at(index).filter(|shape| shape.hides_content())
    }

    fn may_overflow(&self, edge: &Edge, index: usize) -> bool {
        if index < self.document.objects.len() {
            let overflow = Overflow {
                document: self.document,
                picture: Some(edge.picture),
                measure: &|shape| measure_text(self.context, shape),
            };
            return overflow.allows(index);
        }
        self.document.shown_dressing().is_some()
            && self
                .being_drawn
                .is_some_and(|shape| shape.definition().is_some())
    }

    fn beyond(&self, edge: &Edge, index: usize) -> Option<gsk::RenderNode> {
        if let Some(mask) = self.mask_at(index) {
            if !self.reads_the_whole_canvas(edge, index, mask) {
                return None;
            }
            let node = self.mask_over_the_margin(edge, index, mask)?;
            if !self.keeps_the_shape_of_the_image(edge, index, mask) {
                return Some(node);
            }
            let clipped = gtk::Snapshot::new();
            edge.within_the_image(&clipped, |snapshot| snapshot.append_node(&node));
            return clipped.to_node();
        }
        if self.is_a_spotlight(index) {
            return self.veil_over_the_canvas(edge, index, self.shape_at(index)?);
        }
        if !self.may_overflow(edge, index) {
            return None;
        }
        let alone = gtk::Snapshot::new();
        self.append_part(&alone, index);
        alone.to_node().filter(|node| !edge.holds(&node.bounds()))
    }

    fn reads_the_whole_canvas(&self, edge: &Edge, index: usize, mask: &Shape) -> bool {
        let Some(covered) = rotated_bounds(mask, None).map(graphene_rect) else {
            return false;
        };
        let image = edge.on_the_image.bounds().inset_r(-HAIR, -HAIR);
        let reaches_the_backdrop = !image.contains_rect(&covered) || self.shows_the_backdrop();
        edge.leaning.is_some()
            || (reaches_the_backdrop && self.may_overflow(edge, index))
            || self.hides_what_leaves_the_image(edge, index, &covered)
    }

    fn shows_the_backdrop(&self) -> bool {
        self.backdrop
            .is_some_and(|backdrop| backdrop.cache.is_translucent(backdrop.texture))
    }

    fn keeps_the_shape_of_the_image(&self, edge: &Edge, index: usize, mask: &Shape) -> bool {
        let Some(covered) = rotated_bounds(mask, None).map(graphene_rect) else {
            return false;
        };
        let is_cut = edge.leaning.is_some() && !self.may_overflow(edge, index);
        (is_cut || edge.has_the_whole_of(mask))
            && !self.hides_what_leaves_the_image(edge, index, &covered)
    }

    fn hides_what_leaves_the_image(
        &self,
        edge: &Edge,
        upto: usize,
        covered: &graphene::Rect,
    ) -> bool {
        !edge.covers(covered)
            && (0..upto)
                .filter(|index| {
                    self.shape_at(*index)
                        .is_some_and(|shape| !covers_what_lies_below(shape))
                })
                .filter_map(|index| self.beyond(edge, index))
                .filter_map(|node| node.bounds().intersection(covered))
                .any(|hidden| !edge.covers(&hidden))
    }

    fn mask_over_the_margin(
        &self,
        edge: &Edge,
        index: usize,
        mask: &Shape,
    ) -> Option<gsk::RenderNode> {
        let snapshot = gtk::Snapshot::new();
        if mask.kind == "blur" {
            self.blur_over_the_margin(&snapshot, edge, index, mask)?;
        } else if mask.covers_with_one_color() {
            draw_solid_cover(&snapshot, mask, shape_bounds(mask)?);
        } else {
            self.cells_over_the_margin(&snapshot, edge, index, mask)?;
        }
        snapshot.to_node()
    }

    fn blur_over_the_margin(
        &self,
        snapshot: &gtk::Snapshot,
        edge: &Edge,
        index: usize,
        mask: &Shape,
    ) -> Option<()> {
        let region = shape_bounds(mask)?;
        let radius = mask.number("radius");
        let step = (radius / BLUR_STEPS_PER_RADIUS)
            .max(1.0 / edge.scale)
            .floor()
            .clamp(1.0, LONGEST_BLUR_STEP);
        let reach = radius * BLUR_REACH_PER_RADIUS + step;
        let around = |area: &graphene::Rect| area.inset_r(-reach, -reach);
        let covered = graphene_rect(rotated_bounds(mask, None)?);
        let seen = around(&covered).intersection(&around(&edge.behind.room))?;
        let (left, top) = (
            (seen.x() / step).floor() * step,
            (seen.y() / step).floor() * step,
        );
        let steps = |from: f32, to: f32| ((to - from) / step).ceil().max(1.0) * step;
        let part = Part {
            area: graphene::Rect::new(
                left,
                top,
                steps(left, seen.x() + seen.width()),
                steps(top, seen.y() + seen.height()),
            ),
            scale: 1.0 / step,
            reach,
        };
        let below = self.everything_below(edge, index, &part)?;
        push_region_clip(snapshot, mask, region);
        snapshot.push_blur(f64::from(radius));
        snapshot.append_scaled_texture(&below, gsk::ScalingFilter::Linear, &part.area);
        snapshot.pop();
        snapshot.pop();
        Some(())
    }

    fn cells_over_the_margin(
        &self,
        snapshot: &gtk::Snapshot,
        edge: &Edge,
        index: usize,
        mask: &Shape,
    ) -> Option<()> {
        let region = shape_bounds(mask)?;
        let cell = mask.number("cell").max(1.0);
        let whole = rotated_bounds(mask, None)?;
        let seen = cells_over(whole, cell, &edge.behind.room)?;
        let cells = |length: f32| (length / cell).ceil().max(1.0) * cell;
        let part = Part {
            area: graphene::Rect::new(seen.x, seen.y, cells(seen.width), cells(seen.height)),
            scale: 1.0 / cell,
            reach: cell * 2.0,
        };
        let below = self.everything_below(edge, index, &part)?;
        push_region_clip(snapshot, mask, region);
        snapshot.append_scaled_texture(&below, gsk::ScalingFilter::Nearest, &part.area);
        snapshot.pop();
        Some(())
    }

    fn veil_over_the_canvas(
        &self,
        edge: &Edge,
        index: usize,
        spot: &Shape,
    ) -> Option<gsk::RenderNode> {
        self.document.shown_dressing()?;
        let region = shape_bounds(spot)?;
        let (width, height) = (edge.behind.room.width(), edge.behind.room.height());
        let canvas = edge.behind.room.inset_r(-width, -height);
        let snapshot = gtk::Snapshot::new();
        if edge.behind.is_clear {
            snapshot.push_mask(gsk::MaskMode::Alpha);
            self.append_what_can_be_dimmed(&snapshot, edge, index);
            snapshot.pop();
        }
        let color = gdk::RGBA::new(0.0, 0.0, 0.0, spot.number("dimming"));
        let hole = spot_path(spot, region);
        if self.may_overflow(edge, index) {
            let veil = gsk::PathBuilder::new();
            veil.add_rect(&canvas);
            veil.add_path(&hole);
            snapshot.append_fill(&veil.to_path(), gsk::FillRule::EvenOdd, &color);
        } else {
            snapshot.push_mask(gsk::MaskMode::InvertedAlpha);
            edge.within_the_image(&snapshot, |snapshot| {
                snapshot.append_fill(&hole, gsk::FillRule::Winding, &gdk::RGBA::BLACK);
            });
            snapshot.pop();
            snapshot.append_color(&color, &canvas);
            snapshot.pop();
        }
        if edge.behind.is_clear {
            snapshot.pop();
        }
        snapshot.to_node()
    }

    fn append_what_can_be_dimmed(&self, snapshot: &gtk::Snapshot, edge: &Edge, upto: usize) {
        let Some(backdrop) = self.backdrop else {
            return;
        };
        let mut document = self.document.clone();
        document.objects.truncate(upto);
        document
            .objects
            .retain(|object| object.shape().is_none_or(|shape| shape.kind != "spotlight"));
        let page = Page {
            document: &document,
            skipped: self.skipped,
            being_drawn: None,
            ..*self
        };
        let part = Part {
            area: edge.behind.room,
            scale: edge.scale,
            reach: 0.0,
        };
        snapshot.save();
        snapshot.translate(&graphene::Point::new(part.area.x(), part.area.y()));
        snapshot.scale(1.0 / part.scale, 1.0 / part.scale);
        let seen = Seen {
            part: &part,
            shown: None,
        };
        let picture = |snapshot: &gtk::Snapshot| {
            if backdrop.cache.is_translucent(backdrop.texture) {
                append_smoothly(snapshot, backdrop.texture);
            } else {
                snapshot.append_color(&gdk::RGBA::BLACK, &whole_texture(backdrop.texture));
            }
        };
        page.paint_everything_below(snapshot, edge, document.objects.len(), &seen, &picture);
        snapshot.restore();
    }

    fn everything_below(&self, edge: &Edge, upto: usize, part: &Part) -> Option<gdk::Texture> {
        let backdrop = self.backdrop?;
        let scene = self.scene(upto)?;
        let area = &part.area;
        let place = Rect {
            x: area.x(),
            y: area.y(),
            width: area.width(),
            height: area.height(),
        };
        let (place, objects) = tile_key(place, part.scale, &scene);
        let mut hasher = DefaultHasher::new();
        (objects, edge.behind.signature).hash(&mut hasher);
        let page = Page {
            skipped: None,
            being_drawn: None,
            ..*self
        };
        let most = most_tiles(&scene);
        backdrop.cache.tile((place, hasher.finish()), most, || {
            tiled_render::render(
                backdrop.renderer,
                whole_side(area.width() * part.scale),
                whole_side(area.height() * part.scale),
                &|tile, shown| {
                    let shown = *shown;
                    tile.append_color(&gdk::RGBA::WHITE, &shown);
                    let shown = Some(shown);
                    let seen = Seen { part, shown };
                    page.paint_everything_below(tile, edge, upto, &seen, &|snapshot| {
                        append_smoothly(snapshot, backdrop.texture);
                    });
                },
            )
        })
    }

    fn paint_everything_below(
        &self,
        snapshot: &gtk::Snapshot,
        edge: &Edge,
        upto: usize,
        seen: &Seen,
        picture: &dyn Fn(&gtk::Snapshot),
    ) {
        let part = seen.part;
        let (area, scale) = (&part.area, part.scale);
        (edge.behind.paint)(snapshot, seen);
        let shown = seen_in_part(&edge.on_the_image, part);
        let enter = |snapshot: &gtk::Snapshot| {
            snapshot.scale(scale, scale);
            snapshot.translate(&graphene::Point::new(-area.x(), -area.y()));
        };
        let inner = Edge {
            shown: &shown,
            on_the_image: edge.on_the_image,
            leaning: edge.leaning,
            picture: edge.picture,
            enter: &enter,
            scale,
            behind: edge.behind,
        };
        self.append_the_first(upto, snapshot, &inner, picture);
    }

    fn append_part(&self, snapshot: &gtk::Snapshot, index: usize) {
        if index < self.document.objects.len() {
            self.append_object(snapshot, index);
        } else {
            self.append_what_is_being_drawn(snapshot);
        }
    }

    fn append_object(&self, snapshot: &gtk::Snapshot, index: usize) {
        let object = &self.document.objects[index];
        let Some(shape) = object.shape().filter(|_| object.is_rendered()) else {
            return;
        };
        let emptied;
        let shape = if Some(object.id) == self.skipped {
            if shape.kind != "bubble" {
                return;
            }
            emptied = shape.with_option("content", Value::from(""));
            &emptied
        } else {
            shape
        };
        let ordinal = self.document.ordinal(object.id).unwrap_or(1);
        append_shape(
            snapshot,
            shape,
            ordinal,
            self.context,
            self.scene(index).as_ref(),
        );
    }

    fn append_what_is_being_drawn(&self, snapshot: &gtk::Snapshot) {
        if let Some(shape) = self.being_drawn {
            let ordinal = self.document.ordinal_of_a_new(shape);
            let scene = self.scene(self.document.objects.len());
            append_shape(snapshot, shape, ordinal, self.context, scene.as_ref());
        }
    }

    fn scene(&self, upto: usize) -> Option<Scene<'_>> {
        self.backdrop.map(|backdrop| Scene {
            backdrop,
            document: self.document,
            upto,
        })
    }
}

fn seen_in_part(outline: &gsk::RoundedRect, part: &Part) -> gsk::RoundedRect {
    let (bounds, scale) = (outline.bounds(), part.scale);
    let place = graphene::Rect::new(
        (bounds.x() - part.area.x()) * scale,
        (bounds.y() - part.area.y()) * scale,
        bounds.width() * scale,
        bounds.height() * scale,
    );
    let [first, second, third, fourth] = outline
        .corner()
        .map(|corner| graphene::Size::new(corner.width() * scale, corner.height() * scale));
    gsk::RoundedRect::new(place, first, second, third, fourth)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the side of a part of the canvas fits in an i32"
)]
fn whole_side(side: f32) -> i32 {
    side.round().max(1.0) as i32
}

pub fn append_shape(
    snapshot: &gtk::Snapshot,
    shape: &Shape,
    ordinal: u32,
    context: &pango::Context,
    scene: Option<&Scene>,
) {
    let Some((_, renderer)) = RENDERERS.iter().find(|(kind, _)| *kind == shape.kind) else {
        return;
    };
    let draw = Draw {
        pango: context,
        ordinal,
        scene,
    };
    let trace = |snapshot: &gtk::Snapshot| {
        let turned = turn_around_pivot(snapshot, shape, context);
        if shape.toggle("shadow") && shape.choice("shadow_style") != "hard" {
            snapshot.push_shadow(&[drop_shadow(scene)]);
            renderer(snapshot, shape, &draw);
            snapshot.pop();
        } else {
            renderer(snapshot, shape, &draw);
        }
        if turned {
            snapshot.restore();
        }
    };
    match scene.filter(|_| !depends_on_pixels(shape)) {
        Some(scene) => {
            if let Some(node) = scene.backdrop.cache.tracing(shape, &draw, trace) {
                snapshot.append_node(&node);
            }
        }
        None => trace(snapshot),
    }
}

fn depends_on_pixels(shape: &Shape) -> bool {
    covers_what_lies_below(shape) || matches!(shape.kind.as_str(), "spotlight" | "picture")
}

fn turn_around_pivot(snapshot: &gtk::Snapshot, shape: &Shape, context: &pango::Context) -> bool {
    let angle = rotation_of(shape);
    if angle.abs() <= f32::EPSILON || covers_what_lies_below(shape) {
        return false;
    }
    let extent = (shape.kind == "text").then(|| measure_text(context, shape));
    let Some(pivot) = shape_pivot(shape, extent) else {
        return false;
    };
    snapshot.save();
    snapshot.translate(&graphene::Point::new(pivot.x, pivot.y));
    snapshot.rotate(angle);
    snapshot.translate(&graphene::Point::new(-pivot.x, -pivot.y));
    true
}

fn shadow_scale(scene: Option<&Scene>) -> f32 {
    scene.map_or(1.0, |scene| {
        (pixels(scene.backdrop.texture.width()) / SHADOW_REFERENCE_WIDTH)
            .clamp(1.0, SHADOW_LARGEST_SCALE)
    })
}

fn drop_shadow(scene: Option<&Scene>) -> gsk::Shadow {
    let scale = shadow_scale(scene);
    gsk::Shadow::new(
        gdk::RGBA::new(0.0, 0.0, 0.0, SHADOW_OPACITY),
        SHADOW_OFFSET.0 * scale,
        SHADOW_OFFSET.1 * scale,
        SHADOW_BLUR * scale,
    )
}

fn follow_steps(builder: &gsk::PathBuilder, stroke: &Stroke) {
    for step in stroke {
        match *step {
            PathStep::MoveTo(to) => builder.move_to(to.x, to.y),
            PathStep::LineTo(to) => builder.line_to(to.x, to.y),
            PathStep::QuadTo(control, to) => builder.quad_to(control.x, control.y, to.x, to.y),
            PathStep::CubicTo(first, second, to) => {
                builder.cubic_to(first.x, first.y, second.x, second.y, to.x, to.y);
            }
        }
    }
}

fn sketched_path(strokes: &[Stroke]) -> gsk::Path {
    let builder = gsk::PathBuilder::new();
    for stroke in strokes {
        follow_steps(&builder, stroke);
    }
    builder.to_path()
}

fn ink_path(ink: &Ink) -> gsk::Path {
    let builder = gsk::PathBuilder::new();
    for stroke in &ink.strokes {
        follow_steps(&builder, stroke);
        builder.close();
    }
    builder.to_path()
}

fn append_ink(snapshot: &gtk::Snapshot, shape: &Shape, ink: &Ink) {
    snapshot.append_fill(
        &ink_path(ink),
        gsk::FillRule::Winding,
        &rgba(shape.stroke_color()),
    );
}

fn draw_closed_ink(snapshot: &gtk::Snapshot, shape: &Shape, ink: &Ink) {
    if let Some(fill) = shape.fill_color() {
        snapshot.append_fill(
            &polygon_path(&ink.inside),
            gsk::FillRule::Winding,
            &rgba(fill),
        );
    }
    append_ink(snapshot, shape, ink);
}

fn draw_closed(snapshot: &gtk::Snapshot, shape: &Shape, path: &gsk::Path) {
    if let Some(fill) = shape.fill_color() {
        snapshot.append_fill(path, gsk::FillRule::Winding, &rgba(fill));
    }
    snapshot.append_stroke(path, &stroke_of(shape, false), &rgba(shape.stroke_color()));
}

fn draw_rectangle(snapshot: &gtk::Snapshot, shape: &Shape, _draw: &Draw) {
    if let Some(bounds) = box_of(shape) {
        let radius = shape.number("corner_radius");
        if shape.roughness().is_precise() {
            draw_closed(snapshot, shape, &rounded_rectangle_path(bounds, radius));
        } else {
            draw_closed_ink(snapshot, shape, &ink_rectangle(bounds, radius, shape.nib()));
        }
    }
}

fn draw_picture(snapshot: &gtk::Snapshot, shape: &Shape, draw: &Draw) {
    let texture = shape
        .placed_picture()
        .zip(draw.scene)
        .and_then(|(file, scene)| scene.backdrop.companions.texture_of(file));
    let (Some(texture), Some(place)) = (texture, box_of(shape)) else {
        return;
    };
    snapshot.push_opacity(f64::from(shape.number("opacity")));
    snapshot.append_scaled_texture(
        texture,
        gsk::ScalingFilter::Trilinear,
        &graphene_rect(place),
    );
    snapshot.pop();
}

fn draw_ellipse(snapshot: &gtk::Snapshot, shape: &Shape, _draw: &Draw) {
    if let Some(bounds) = box_of(shape) {
        if shape.roughness().is_precise() {
            draw_closed(snapshot, shape, &ellipse_path(bounds));
        } else {
            draw_closed_ink(snapshot, shape, &ink_ellipse(bounds, shape.nib()));
        }
    }
}

fn polygon_path(points: &[Point]) -> gsk::Path {
    let builder = gsk::PathBuilder::new();
    if let Some((first, rest)) = points.split_first() {
        builder.move_to(first.x, first.y);
        for point in rest {
            builder.line_to(point.x, point.y);
        }
        builder.close();
    }
    builder.to_path()
}

fn bubble_layout(context: &pango::Context, shape: &Shape, width: f32) -> pango::Layout {
    let layout = text_layout(context, shape);
    layout.set_width(pango_units(width));
    layout.set_wrap(pango::WrapMode::WordChar);
    layout.set_alignment(pango::Alignment::Center);
    layout
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a width in pixels fits easily in Pango units"
)]
fn pango_units(pixels: f32) -> i32 {
    (f64::from(pixels.max(1.0)) * f64::from(pango::SCALE)).round() as i32
}

pub fn bubble_text_height(context: &pango::Context, shape: &Shape, typed: &str) -> f32 {
    let Some(frame) = bubble_text_box(shape) else {
        return 0.0;
    };
    let shown = shape.with_option("content", Value::from(typed));
    pixels(bubble_layout(context, &shown, frame.width).pixel_size().1)
}

fn bubble_ink(shape: &Shape) -> Color {
    Color {
        a: shape.paint("fill_color").a,
        ..text_color_over(shape.color("fill_color"))
    }
}

fn draw_bubble_text(snapshot: &gtk::Snapshot, shape: &Shape, draw: &Draw) {
    let Some(frame) = bubble_text_box(shape) else {
        return;
    };
    if shape.text("content").is_empty() {
        return;
    }
    let layout = bubble_layout(draw.pango, shape, frame.width);
    let height = pixels(layout.pixel_size().1);
    snapshot.save();
    snapshot.translate(&graphene::Point::new(
        frame.x,
        frame.y + (frame.height - height) / 2.0,
    ));
    snapshot.append_layout(&layout, &rgba(bubble_ink(shape)));
    snapshot.restore();
}

enum BubblePart {
    Precise(Vec<Point>),
    Inked { ink: Ink, width: f32 },
}

impl BubblePart {
    fn outline(&self) -> &[Point] {
        match self {
            Self::Precise(outline) => outline,
            Self::Inked { ink, .. } => &ink.inside,
        }
    }
}

fn drawn_bubble_parts(shape: &Shape, outlines: Vec<Vec<Point>>) -> Vec<BubblePart> {
    if shape.roughness().is_precise() {
        return outlines.into_iter().map(BubblePart::Precise).collect();
    }
    (0_u32..)
        .zip(&outlines)
        .map(|(index, outline)| {
            let nib = if index == 0 {
                shape.nib()
            } else {
                shape.nib().at_most(
                    points_bounds(outline).map_or(0.0, |bounds| bounds.width)
                        * THOUGHT_CIRCLE_INK_SHARE,
                )
            };
            BubblePart::Inked {
                ink: ink_outline(outline, nib, index * BUBBLE_PART_SALT),
                width: nib.width,
            }
        })
        .collect()
}

fn draw_bubble(snapshot: &gtk::Snapshot, shape: &Shape, draw: &Draw) {
    let Some(outlines) = bubble_parts(shape) else {
        return;
    };
    let parts = drawn_bubble_parts(shape, outlines);
    if shape.toggle("shadow") && shape.choice("shadow_style") == "hard" {
        draw_bubble_shadow(snapshot, shape, &parts, draw);
    }
    for part in &parts {
        let path = polygon_path(part.outline());
        snapshot.append_fill(
            &path,
            gsk::FillRule::Winding,
            &rgba(shape.paint("fill_color")),
        );
        match part {
            BubblePart::Precise(_) => {
                snapshot.append_stroke(
                    &path,
                    &stroke_of(shape, false),
                    &rgba(shape.stroke_color()),
                );
            }
            BubblePart::Inked { ink, .. } => append_ink(snapshot, shape, ink),
        }
    }
    draw_bubble_text(snapshot, shape, draw);
}

fn draw_bubble_shadow(snapshot: &gtk::Snapshot, shape: &Shape, parts: &[BubblePart], draw: &Draw) {
    let scale = shadow_scale(draw.scene);
    let ink = gdk::RGBA::new(0.0, 0.0, 0.0, 1.0);
    let stroke = stroke_of(shape, false);
    stroke.set_dash(&[]);
    snapshot.save();
    snapshot.translate(&graphene::Point::new(
        HARD_SHADOW_OFFSET * scale,
        HARD_SHADOW_OFFSET * scale,
    ));
    for part in parts {
        let path = polygon_path(part.outline());
        if let BubblePart::Inked { width, .. } = part {
            stroke.set_line_width(*width);
        }
        snapshot.append_fill(&path, gsk::FillRule::Winding, &ink);
        snapshot.append_stroke(&path, &stroke, &ink);
    }
    snapshot.restore();
}

fn draw_line(snapshot: &gtk::Snapshot, shape: &Shape, _draw: &Draw) {
    if let Some((from, to)) = ends_of(shape) {
        if shape.roughness().is_precise() {
            snapshot.append_stroke(
                &segment_path(from, to),
                &stroke_of(shape, true),
                &rgba(shape.stroke_color()),
            );
        } else {
            append_ink(snapshot, shape, &ink_line(from, to, shape.nib()));
        }
    }
}

fn head_path(tip: Point, left: Point, right: Point, closed: bool) -> gsk::Path {
    let builder = gsk::PathBuilder::new();
    builder.move_to(left.x, left.y);
    builder.line_to(tip.x, tip.y);
    builder.line_to(right.x, right.y);
    if closed {
        builder.close();
    }
    builder.to_path()
}

const THOUGHT_CIRCLE_INK_SHARE: f32 = 0.2;
const BUBBLE_PART_SALT: u32 = 1000;
const ARROW_SHAFT_SALT: u32 = 100;
const ARROW_HEAD_SALT: u32 = 200;
const TAPER_TAIL: f32 = 0.12;
const TAPER_HEAD_SHARE: f32 = 1.6;

fn shaft_path(from: Point, control: Option<Point>, to: Point) -> gsk::Path {
    let builder = gsk::PathBuilder::new();
    builder.move_to(from.x, from.y);
    match control {
        Some(control) => builder.quad_to(control.x, control.y, to.x, to.y),
        None => builder.line_to(to.x, to.y),
    }
    builder.to_path()
}

fn tapered_shaft(from: Point, control: Option<Point>, to: Point, width: f32) -> gsk::Path {
    let middle = control.unwrap_or(Point {
        x: f32::midpoint(from.x, to.x),
        y: f32::midpoint(from.y, to.y),
    });
    let centers = curve_polyline(from, middle, to);
    let last = centers.len().saturating_sub(1);
    let mut left = Vec::with_capacity(centers.len());
    let mut right = Vec::with_capacity(centers.len());
    for (index, center) in centers.iter().enumerate() {
        let ahead = centers[(index + 1).min(last)];
        let behind = centers[index.saturating_sub(1)];
        let (dx, dy) = (ahead.x - behind.x, ahead.y - behind.y);
        let length = dx.hypot(dy).max(f32::EPSILON);
        #[expect(
            clippy::cast_precision_loss,
            reason = "the curve has a couple of dozen points"
        )]
        let progress = index as f32 / last.max(1) as f32;
        let half = width * TAPER_HEAD_SHARE / 2.0 * (TAPER_TAIL + (1.0 - TAPER_TAIL) * progress);
        left.push(Point {
            x: center.x - dy / length * half,
            y: center.y + dx / length * half,
        });
        right.push(Point {
            x: center.x + dy / length * half,
            y: center.y - dx / length * half,
        });
    }
    let builder = gsk::PathBuilder::new();
    if let Some(first) = left.first() {
        builder.move_to(first.x, first.y);
    }
    for point in left.iter().skip(1).chain(right.iter().rev()) {
        builder.line_to(point.x, point.y);
    }
    builder.close();
    builder.to_path()
}

const CURVE_SEARCH_STEPS: u8 = 64;

fn closest_curve_parameter(
    from: Point,
    control: Point,
    to: Point,
    target: Point,
    low: f32,
    high: f32,
) -> f32 {
    let mut best = (f32::MAX, low);
    for step in 0..=CURVE_SEARCH_STEPS {
        let t = low + (high - low) * f32::from(step) / f32::from(CURVE_SEARCH_STEPS);
        let at = curve_point(from, control, to, t);
        let distance = (at.x - target.x).hypot(at.y - target.y);
        if distance < best.0 {
            best = (distance, t);
        }
    }
    best.1
}

fn trimmed_curve(
    from: Point,
    control: Point,
    to: Point,
    start: (bool, Point),
    end: (bool, Point),
) -> (Point, Option<Point>, Point) {
    let first = if start.0 {
        closest_curve_parameter(from, control, to, start.1, 0.0, 0.5)
    } else {
        0.0
    };
    let last = if end.0 {
        closest_curve_parameter(from, control, to, end.1, 0.5, 1.0)
    } else {
        1.0
    };
    let weight_from = (1.0 - first) * (1.0 - last);
    let weight_control = (1.0 - first) * last + first * (1.0 - last);
    let weight_to = first * last;
    let trimmed_control = Point {
        x: weight_from * from.x + weight_control * control.x + weight_to * to.x,
        y: weight_from * from.y + weight_control * control.y + weight_to * to.y,
    };
    (
        curve_point(from, control, to, first),
        Some(trimmed_control),
        curve_point(from, control, to, last),
    )
}

fn draw_arrow(snapshot: &gtk::Snapshot, shape: &Shape, _draw: &Draw) {
    let ink = shape.stroke_color();
    let translucent = ink.a < u8::MAX;
    if translucent {
        snapshot.push_opacity(f64::from(ink.a) / 255.0);
    }
    draw_arrow_parts(snapshot, shape, rgba(Color { a: u8::MAX, ..ink }));
    if translucent {
        snapshot.pop();
    }
}

fn draw_arrow_parts(snapshot: &gtk::Snapshot, shape: &Shape, color: gdk::RGBA) {
    let Some((from, to)) = ends_of(shape) else {
        return;
    };
    let width = shape.number("width");
    let factor = head_size_factor(shape.choice("head_size"));
    let head_style = shape.choice("head");
    let control = arrow_curve_control(shape);
    let solid = gsk::Stroke::new(width.max(0.5));
    solid.set_line_join(gsk::LineJoin::Round);
    solid.set_line_cap(gsk::LineCap::Round);
    let end = arrow_head(control.unwrap_or(from), to, width, factor);
    let start = arrow_head(control.unwrap_or(to), from, width, factor);
    let double = head_style == "double";
    let shaft_from = if double { start.base } else { from };
    let shaft_to = if head_style == "none" { to } else { end.base };
    let (shaft_from, control, shaft_to) = match control {
        Some(control) => trimmed_curve(
            from,
            control,
            to,
            (double, shaft_from),
            (head_style != "none", shaft_to),
        ),
        None => (shaft_from, None, shaft_to),
    };
    let level = shape.roughness();
    let hand = shape.hand();
    if shape.choice("shaft") == "tapered" && !double {
        let tapered = if level.is_precise() {
            tapered_shaft(shaft_from, control, shaft_to, width)
        } else {
            let middle = control.unwrap_or(Point {
                x: f32::midpoint(shaft_from.x, shaft_to.x),
                y: f32::midpoint(shaft_from.y, shaft_to.y),
            });
            let (start, bend, end) =
                sketched_curve(shaft_from, middle, shaft_to, hand, ARROW_SHAFT_SALT, 0);
            tapered_shaft(start, Some(bend), end, width)
        };
        snapshot.append_fill(&tapered, gsk::FillRule::Winding, &color);
    } else {
        let path = if level.is_precise() {
            shaft_path(shaft_from, control, shaft_to)
        } else {
            let strokes = match control {
                Some(bend) => sketch_curve(shaft_from, bend, shaft_to, hand, ARROW_SHAFT_SALT),
                None => sketch_line(shaft_from, shaft_to, hand, ARROW_SHAFT_SALT),
            };
            sketched_path(&strokes)
        };
        snapshot.append_stroke(&path, &stroke_of(shape, true), &color);
    }
    let mut heads = Vec::new();
    match head_style {
        "none" => {}
        "double" => heads.extend([end, start]),
        _ => heads.push(end),
    }
    for (index, head) in heads.into_iter().enumerate() {
        let open = head_style == "open";
        let path = head_path(head.tip, head.left, head.right, !open);
        let outline = if level.is_precise() {
            path.clone()
        } else {
            let salt = ARROW_HEAD_SALT + u32::try_from(index).unwrap_or(0) * 16;
            let strokes = if open {
                sketch_outline(&[head.left, head.tip, head.right], false, hand, salt)
            } else {
                sketch_outline(&[head.tip, head.left, head.right], true, hand, salt)
            };
            sketched_path(&strokes)
        };
        if !open {
            snapshot.append_fill(&path, gsk::FillRule::Winding, &color);
        }
        snapshot.append_stroke(&outline, &solid, &color);
    }
}

fn stroke_path(points: &[Point], smooth: bool) -> gsk::Path {
    let builder = gsk::PathBuilder::new();
    match points {
        [] => {}
        [only] => {
            builder.move_to(only.x, only.y);
            builder.line_to(only.x, only.y);
        }
        [first, rest @ ..] => {
            builder.move_to(first.x, first.y);
            if smooth && points.len() >= 3 {
                for pair in points[1..].windows(2) {
                    let middle = Point {
                        x: f32::midpoint(pair[0].x, pair[1].x),
                        y: f32::midpoint(pair[0].y, pair[1].y),
                    };
                    builder.quad_to(pair[0].x, pair[0].y, middle.x, middle.y);
                }
                if let Some(last) = rest.last() {
                    builder.line_to(last.x, last.y);
                }
            } else {
                for point in rest {
                    builder.line_to(point.x, point.y);
                }
            }
        }
    }
    builder.to_path()
}

fn draw_free_stroke(snapshot: &gtk::Snapshot, shape: &Shape, cap: gsk::LineCap) {
    let Geometry::Polyline(points) = &shape.geometry else {
        return;
    };
    let width = shape.number("width").max(0.5);
    let stroke = gsk::Stroke::new(width);
    stroke.set_line_join(gsk::LineJoin::Round);
    let dash = shape.choice("dash");
    if let Some(pattern) = dash_pattern(dash, width) {
        stroke.set_dash(&pattern);
    }
    stroke.set_line_cap(if dash == "dotted" {
        gsk::LineCap::Round
    } else {
        cap
    });
    snapshot.append_stroke(
        &stroke_path(points, shape.toggle("smooth")),
        &stroke,
        &rgba(shape.stroke_color()),
    );
}

fn draw_pen(snapshot: &gtk::Snapshot, shape: &Shape, _draw: &Draw) {
    draw_free_stroke(snapshot, shape, gsk::LineCap::Round);
}

fn draw_highlighter(snapshot: &gtk::Snapshot, shape: &Shape, _draw: &Draw) {
    draw_free_stroke(snapshot, shape, gsk::LineCap::Square);
}

fn text_color_over(color: Color) -> Color {
    let luminance =
        0.2126 * f32::from(color.r) + 0.7152 * f32::from(color.g) + 0.0722 * f32::from(color.b);
    if luminance > 153.0 {
        Color {
            r: 0x24,
            g: 0x1f,
            b: 0x31,
            a: 255,
        }
    } else {
        Color {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        }
    }
}

fn draw_step(snapshot: &gtk::Snapshot, shape: &Shape, draw: &Draw) {
    let Geometry::Anchor(center) = shape.geometry else {
        return;
    };
    let radius = shape.number("size");
    let color = shape.stroke_color();
    let outlined = shape.choice("style") == "outlined";
    let disc = gsk::PathBuilder::new();
    disc.add_circle(&graphene::Point::new(center.x, center.y), radius);
    let path = disc.to_path();
    let text = if outlined {
        snapshot.append_fill(
            &path,
            gsk::FillRule::Winding,
            &gdk::RGBA::new(1.0, 1.0, 1.0, 0.92 * f32::from(color.a) / 255.0),
        );
        let ring = gsk::Stroke::new((radius * 0.16).max(1.5));
        snapshot.append_stroke(&path, &ring, &rgba(color));
        color
    } else {
        snapshot.append_fill(&path, gsk::FillRule::Winding, &rgba(color));
        text_color_over(color)
    };
    let digits = step_label(draw.ordinal, shape.choice("sequence"));
    let scale = match digits.len() {
        1 => 1.15,
        2 => 0.95,
        _ => 0.75,
    };
    let layout = pango::Layout::new(draw.pango);
    layout.set_text(&digits);
    let mut font = pango::FontDescription::from_string("Sans Bold");
    font.set_absolute_size(f64::from(radius * scale) * f64::from(pango::SCALE));
    layout.set_font_description(Some(&font));
    let (width, height) = layout.pixel_size();
    snapshot.save();
    snapshot.translate(&graphene::Point::new(
        center.x - f32::from(i16::try_from(width).unwrap_or(0)) / 2.0,
        center.y - f32::from(i16::try_from(height).unwrap_or(0)) / 2.0,
    ));
    snapshot.append_layout(
        &layout,
        &rgba(Color {
            a: if outlined { color.a } else { 255 },
            ..text
        }),
    );
    snapshot.restore();
}

fn text_family(shape: &Shape) -> &'static str {
    if shape.kind == "bubble" && shape.choice("lettering") != "normal" {
        return CARTOON_FAMILY;
    }
    match shape.choice("family") {
        "serif" => "Serif",
        "mono" => "Monospace",
        _ => "Sans",
    }
}

fn text_layout(context: &pango::Context, shape: &Shape) -> pango::Layout {
    let layout = pango::Layout::new(context);
    layout.set_text(shape.text("content"));
    let mut font = pango::FontDescription::new();
    font.set_family(text_family(shape));
    font.set_weight(if shape.toggle("bold") {
        pango::Weight::Bold
    } else {
        pango::Weight::Normal
    });
    font.set_style(if shape.toggle("italic") {
        pango::Style::Italic
    } else {
        pango::Style::Normal
    });
    font.set_absolute_size(f64::from(shape.number("font_size")) * f64::from(pango::SCALE));
    layout.set_font_description(Some(&font));
    layout
}

fn pixels(value: i32) -> f32 {
    f32::from(i16::try_from(value).unwrap_or(i16::MAX))
}

pub fn measure_text(context: &pango::Context, shape: &Shape) -> (f32, f32) {
    let layout = match bubble_text_box(shape).filter(|_| shape.kind == "bubble") {
        Some(place) => bubble_layout(context, shape, place.width),
        None => text_layout(context, shape),
    };
    let (width, height) = layout.pixel_size();
    (pixels(width), pixels(height))
}

fn draw_text(snapshot: &gtk::Snapshot, shape: &Shape, draw: &Draw) {
    let Geometry::Anchor(at) = shape.geometry else {
        return;
    };
    if shape.text("content").is_empty() {
        return;
    }
    let layout = text_layout(draw.pango, shape);
    let (width, height) = layout.pixel_size();
    snapshot.save();
    snapshot.translate(&graphene::Point::new(at.x, at.y));
    let ink = shape.stroke_color();
    let bubble = shape.choice("background") == "bubble";
    let backdrop = match shape.choice("background") {
        "light" => Some(gdk::RGBA::new(1.0, 1.0, 1.0, 0.88)),
        "dark" => Some(gdk::RGBA::new(0.0, 0.0, 0.0, 0.72)),
        "bubble" => Some(rgba(ink)),
        _ => None,
    };
    if let Some(backdrop) = backdrop {
        let padding = shape.number("font_size") * TEXT_BACKDROP_SHARE;
        let path = rounded_rectangle_path(
            Rect {
                x: -padding,
                y: -padding,
                width: pixels(width) + 2.0 * padding,
                height: pixels(height) + 2.0 * padding,
            },
            padding,
        );
        snapshot.append_fill(&path, gsk::FillRule::Winding, &backdrop);
    }
    let letters = Color {
        a: ink.a,
        ..if bubble { text_color_over(ink) } else { ink }
    };
    if shape.toggle("outline") {
        draw_outlined_text(snapshot, &layout, shape, letters);
    } else {
        snapshot.append_layout(&layout, &rgba(letters));
    }
    snapshot.restore();
}

fn draw_outlined_text(
    snapshot: &gtk::Snapshot,
    layout: &pango::Layout,
    shape: &Shape,
    letters: Color,
) {
    let translucent = letters.a < u8::MAX;
    if translucent {
        snapshot.push_opacity(f64::from(letters.a) / 255.0);
    }
    draw_text_outline(snapshot, layout, shape, text_color_over(letters));
    snapshot.append_layout(
        layout,
        &rgba(Color {
            a: u8::MAX,
            ..letters
        }),
    );
    if translucent {
        snapshot.pop();
    }
}

fn draw_text_outline(
    snapshot: &gtk::Snapshot,
    layout: &pango::Layout,
    shape: &Shape,
    color: Color,
) {
    let reach = (shape.number("font_size") * TEXT_OUTLINE_SHARE).max(1.0);
    let steps = [
        (-1.0, -1.0),
        (0.0, -1.0),
        (1.0, -1.0),
        (-1.0, 0.0),
        (1.0, 0.0),
        (-1.0, 1.0),
        (0.0, 1.0),
        (1.0, 1.0),
    ];
    for (dx, dy) in steps {
        snapshot.save();
        snapshot.translate(&graphene::Point::new(dx * reach, dy * reach));
        snapshot.append_layout(layout, &rgba(color));
        snapshot.restore();
    }
}

pub fn text_view_css(shape: &Shape, zoom: f32) -> String {
    let ink = shape.stroke_color();
    let bubble = shape.choice("background") == "bubble";
    let color = if shape.kind == "bubble" {
        bubble_ink(shape)
    } else if bubble {
        Color {
            a: ink.a,
            ..text_color_over(ink)
        }
    } else {
        ink
    };
    let bubble_background = format!(
        "rgba({}, {}, {}, {})",
        ink.r,
        ink.g,
        ink.b,
        f32::from(ink.a) / 255.0
    );
    let background = match shape.choice("background") {
        "light" => "rgba(255, 255, 255, 0.88)",
        "dark" => "rgba(0, 0, 0, 0.72)",
        "bubble" => bubble_background.as_str(),
        _ => "transparent",
    };
    format!(
        ".annotation-editor, .annotation-editor text {{ font-family: {family}; font-size: {size}px; font-weight: {weight}; font-style: {style}; color: rgba({r}, {g}, {b}, {a}); }} textview.annotation-editor text {{ background: {background}; }}",
        family = text_family(shape),
        size = shape.number("font_size") * zoom,
        weight = if shape.toggle("bold") {
            "bold"
        } else {
            "normal"
        },
        style = if shape.toggle("italic") {
            "italic"
        } else {
            "normal"
        },
        r = color.r,
        g = color.g,
        b = color.b,
        a = f32::from(color.a) / 255.0,
    )
}

fn text_bounds(shape: &Shape, context: &pango::Context) -> Option<Rect> {
    if shape.kind != "text" {
        return None;
    }
    text_visual_bounds(shape, measure_text(context, shape))
}

fn whole_texture(texture: &gdk::Texture) -> graphene::Rect {
    graphene::Rect::new(0.0, 0.0, pixels(texture.width()), pixels(texture.height()))
}

fn draw_below(
    snapshot: &gtk::Snapshot,
    scene: &Scene,
    filter: gsk::ScalingFilter,
    context: &pango::Context,
) {
    let texture = scene.backdrop.texture;
    snapshot.append_scaled_texture(texture, filter, &whole_texture(texture));
    for (index, object) in scene.document.objects[..scene.upto].iter().enumerate() {
        if !object.is_rendered() {
            continue;
        }
        if let Some(shape) = object.shape() {
            let ordinal = scene.document.ordinal(object.id).unwrap_or(1);
            let earlier = Scene {
                backdrop: scene.backdrop,
                document: scene.document,
                upto: index,
            };
            append_shape(snapshot, shape, ordinal, context, Some(&earlier));
        }
    }
}

fn spot_path(shape: &Shape, region: Rect) -> gsk::Path {
    match shape.choice("spot") {
        "ellipse" => ellipse_path(region),
        "rounded" => rounded_rectangle_path(region, rounded_spot_radius(region)),
        _ => {
            let builder = gsk::PathBuilder::new();
            builder.add_rect(&graphene_rect(region));
            builder.to_path()
        }
    }
}

fn draw_spotlight(snapshot: &gtk::Snapshot, shape: &Shape, draw: &Draw) {
    let (Some(scene), Some(region)) = (draw.scene, shape_bounds(shape)) else {
        return;
    };
    let veil = gsk::PathBuilder::new();
    veil.add_rect(&whole_texture(scene.backdrop.texture));
    veil.add_path(&spot_path(shape, region));
    snapshot.append_fill(
        &veil.to_path(),
        gsk::FillRule::EvenOdd,
        &gdk::RGBA::new(0.0, 0.0, 0.0, shape.number("dimming")),
    );
}

fn edge_axis(index: i32, length: f32, reach: f32) -> (f32, f32, f32, f32) {
    match index {
        -1 => (-reach, reach * length, -reach, reach),
        1 => (
            length - (length - 1.0) * reach,
            reach * length,
            length,
            reach,
        ),
        _ => (0.0, length, 0.0, length),
    }
}

fn append_edge_extension(snapshot: &gtk::Snapshot, texture: &gdk::Texture, reach: f32) {
    let width = pixels(texture.width());
    let height = pixels(texture.height());
    for row in -1..=1 {
        for column in -1..=1 {
            if row == 0 && column == 0 {
                continue;
            }
            let (x, scaled_width, clip_x, clip_width) = edge_axis(column, width, reach);
            let (y, scaled_height, clip_y, clip_height) = edge_axis(row, height, reach);
            snapshot.push_clip(&graphene::Rect::new(
                clip_x,
                clip_y,
                clip_width,
                clip_height,
            ));
            snapshot.append_scaled_texture(
                texture,
                gsk::ScalingFilter::Nearest,
                &graphene::Rect::new(x, y, scaled_width, scaled_height),
            );
            snapshot.pop();
        }
    }
}

fn blur_reaches_outside(region: Rect, reach: f32, texture: &gdk::Texture) -> bool {
    region.x - reach < 0.0
        || region.y - reach < 0.0
        || region.x + region.width + reach > pixels(texture.width())
        || region.y + region.height + reach > pixels(texture.height())
}

fn covers_what_lies_below(shape: &Shape) -> bool {
    shape
        .definition()
        .is_some_and(|definition| definition.outline == Outline::Region)
}

fn corners_of(region: Rect) -> [Point; 4] {
    let (right, bottom) = (region.x + region.width, region.y + region.height);
    [
        (region.x, region.y),
        (right, region.y),
        (right, bottom),
        (region.x, bottom),
    ]
    .map(|(x, y)| Point { x, y })
}

fn turned_region_path(shape: &Shape, region: Rect) -> gsk::Path {
    let angle = rotation_of(shape);
    let pivot = shape_pivot(shape, None).unwrap_or(Point {
        x: region.x + region.width / 2.0,
        y: region.y + region.height / 2.0,
    });
    let corners = corners_of(region).map(|corner| rotate_point(corner, pivot, angle));
    let builder = gsk::PathBuilder::new();
    builder.move_to(corners[0].x, corners[0].y);
    for corner in &corners[1..] {
        builder.line_to(corner.x, corner.y);
    }
    builder.close();
    builder.to_path()
}

fn push_region_clip(snapshot: &gtk::Snapshot, shape: &Shape, region: Rect) {
    if rotation_of(shape).abs() <= f32::EPSILON {
        snapshot.push_clip(&graphene_rect(region));
    } else {
        snapshot.push_fill(&turned_region_path(shape, region), gsk::FillRule::Winding);
    }
}

const SOLID_COVER: (f32, f32, f32) = (0.369, 0.361, 0.392);

const NEVER_TRANSLUCENT: [gdk::MemoryFormat; 5] = [
    gdk::MemoryFormat::R8g8b8,
    gdk::MemoryFormat::B8g8r8,
    gdk::MemoryFormat::R16g16b16,
    gdk::MemoryFormat::G8,
    gdk::MemoryFormat::G16,
];

pub fn append_smoothly(snapshot: &gtk::Snapshot, texture: &gdk::Texture) {
    let filter = gsk::ScalingFilter::Trilinear;
    snapshot.append_scaled_texture(texture, filter, &whole_texture(texture));
}

fn lets_light_through(texture: &gdk::Texture) -> bool {
    if NEVER_TRANSLUCENT.contains(&texture.format()) {
        return false;
    }
    let mut downloader = gdk::TextureDownloader::new(texture);
    downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (bytes, stride) = downloader.download_bytes();
    let row_length = usize::try_from(texture.width()).unwrap_or(0) * 4;
    bytes.chunks(stride).any(|row| {
        let (pixels, _) = row[..row_length].as_chunks::<4>();
        pixels.iter().any(|pixel| pixel[3] < u8::MAX)
    })
}

fn hide_what_shows_through(snapshot: &gtk::Snapshot, scene: &Scene, area: Rect, margin: f32) {
    if scene.backdrop.cache.is_translucent(scene.backdrop.texture) {
        snapshot.append_color(
            &gdk::RGBA::WHITE,
            &graphene::Rect::new(
                area.x - margin,
                area.y - margin,
                area.width + margin * 2.0,
                area.height + margin * 2.0,
            ),
        );
    }
}

fn tile_key(area: Rect, cell: f32, scene: &Scene) -> TileKey {
    (
        [area.x, area.y, area.width, area.height, cell].map(f32::to_bits),
        scene_signature(scene),
    )
}

fn most_tiles(scene: &Scene) -> usize {
    PIXEL_CACHE_LIMIT + scene.document.objects.len() * 2
}

fn has_an_earlier_blur(scene: &Scene) -> bool {
    scene.document.objects[..scene.upto]
        .iter()
        .filter(|object| object.is_rendered())
        .filter_map(|object| object.shape())
        .any(|shape| shape.kind == "blur")
}

fn within_texture(area: Rect, texture: &gdk::Texture) -> Option<Rect> {
    let left = area.x.floor().max(0.0);
    let top = area.y.floor().max(0.0);
    let right = (area.x + area.width).ceil().min(pixels(texture.width()));
    let bottom = (area.y + area.height).ceil().min(pixels(texture.height()));
    (right > left && bottom > top).then_some(Rect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    })
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the area lies within a texture whose sides fit in an i32"
)]
fn draw_flattened_below(snapshot: &gtk::Snapshot, scene: &Scene, area: Rect, draw: &Draw) {
    let Some(area) = within_texture(area, scene.backdrop.texture) else {
        return;
    };
    let below = scene
        .backdrop
        .cache
        .tile(tile_key(area, 0.0, scene), most_tiles(scene), || {
            tiled_render::render(
                scene.backdrop.renderer,
                area.width as i32,
                area.height as i32,
                &|tile, _| {
                    tile.translate(&graphene::Point::new(-area.x, -area.y));
                    draw_below(tile, scene, gsk::ScalingFilter::Linear, draw.pango);
                },
            )
        });
    if let Some(below) = below {
        snapshot.append_scaled_texture(&below, gsk::ScalingFilter::Linear, &graphene_rect(area));
    }
}

fn draw_blur(snapshot: &gtk::Snapshot, shape: &Shape, draw: &Draw) {
    let (Some(scene), Some(region)) = (draw.scene, shape_bounds(shape)) else {
        return;
    };
    let radius = shape.number("radius");
    let reach = radius * BLUR_REACH_PER_RADIUS;
    let covered = rotated_bounds(shape, None).unwrap_or(region);
    push_region_clip(snapshot, shape, region);
    snapshot.push_blur(f64::from(radius));
    hide_what_shows_through(snapshot, scene, covered, reach);
    if blur_reaches_outside(covered, reach, scene.backdrop.texture) {
        append_edge_extension(snapshot, scene.backdrop.texture, reach.ceil());
    }
    if has_an_earlier_blur(scene) {
        let area = Rect {
            x: covered.x - reach,
            y: covered.y - reach,
            width: covered.width + reach * 2.0,
            height: covered.height + reach * 2.0,
        };
        draw_flattened_below(snapshot, scene, area, draw);
    } else {
        draw_below(snapshot, scene, gsk::ScalingFilter::Linear, draw.pango);
    }
    snapshot.pop();
    snapshot.pop();
}

fn fill_the_cells_that_stick_out(snapshot: &gtk::Snapshot, scene: &Scene, region: Rect, cell: f32) {
    let texture = scene.backdrop.texture;
    if scene.backdrop.cache.is_translucent(texture) {
        return;
    }
    let left = region.x.min(0.0) - cell;
    let top = region.y.min(0.0) - cell;
    let right = (region.x + region.width).max(pixels(texture.width())) + cell * 2.0;
    let bottom = (region.y + region.height).max(pixels(texture.height())) + cell * 2.0;
    snapshot.append_scaled_texture(
        texture,
        gsk::ScalingFilter::Trilinear,
        &graphene::Rect::new(left, top, right - left, bottom - top),
    );
}

fn part_over_the_image(region: Rect, cell: f32, texture: &gdk::Texture) -> Option<Rect> {
    cells_over(region, cell, &whole_texture(texture))
}

fn cells_over(region: Rect, cell: f32, place: &graphene::Rect) -> Option<Rect> {
    let along = |start: f32, length: f32, from: f32, side: f32| {
        let cells_before = (((from - start) / cell).floor() - 1.0).max(0.0);
        let first = start + cells_before * cell;
        (first, (start + length).min(from + side + cell) - first)
    };
    let (x, width) = along(region.x, region.width, place.x(), place.width());
    let (y, height) = along(region.y, region.height, place.y(), place.height());
    (width > 0.0 && height > 0.0).then_some(Rect {
        x,
        y,
        width,
        height,
    })
}

fn pixel_tile(
    scene: &Scene,
    region: Rect,
    cell: f32,
    context: &pango::Context,
) -> Option<gdk::Texture> {
    let columns = (region.width / cell).ceil().max(1.0);
    let rows = (region.height / cell).ceil().max(1.0);
    let tile = gtk::Snapshot::new();
    tile.scale(1.0 / cell, 1.0 / cell);
    tile.translate(&graphene::Point::new(-region.x, -region.y));
    hide_what_shows_through(&tile, scene, region, cell * 2.0);
    fill_the_cells_that_stick_out(&tile, scene, region, cell);
    draw_below(&tile, scene, gsk::ScalingFilter::Trilinear, context);
    let node = tile.to_node()?;
    Some(
        scene
            .backdrop
            .renderer
            .render_texture(&node, Some(&graphene::Rect::new(0.0, 0.0, columns, rows))),
    )
}

fn scene_signature(scene: &Scene) -> u64 {
    let mut hasher = DefaultHasher::new();
    format!("{:?}", &scene.document.objects[..scene.upto]).hash(&mut hasher);
    hasher.finish()
}

fn draw_solid_cover(snapshot: &gtk::Snapshot, shape: &Shape, region: Rect) {
    let (red, green, blue) = SOLID_COVER;
    let color = gdk::RGBA::new(red, green, blue, 1.0);
    if rotation_of(shape).abs() <= f32::EPSILON {
        let (left, top) = (region.x.floor(), region.y.floor());
        let right = (region.x + region.width).ceil();
        let bottom = (region.y + region.height).ceil();
        let whole_pixels = graphene::Rect::new(left, top, right - left, bottom - top);
        snapshot.append_color(&color, &whole_pixels);
    } else {
        let wider = Rect {
            x: region.x - 1.0,
            y: region.y - 1.0,
            width: region.width + 2.0,
            height: region.height + 2.0,
        };
        let path = turned_region_path(shape, wider);
        snapshot.append_fill(&path, gsk::FillRule::Winding, &color);
    }
}

fn draw_pixelate(snapshot: &gtk::Snapshot, shape: &Shape, draw: &Draw) {
    if shape.covers_with_one_color() {
        if let Some(region) = shape_bounds(shape) {
            draw_solid_cover(snapshot, shape, region);
        }
        return;
    }
    let (Some(scene), Some(region)) = (draw.scene, shape_bounds(shape)) else {
        return;
    };
    let cell = shape.number("cell").max(1.0);
    let whole = rotated_bounds(shape, None).unwrap_or(region);
    let Some(seen) = part_over_the_image(whole, cell, scene.backdrop.texture) else {
        return;
    };
    let tile = scene
        .backdrop
        .cache
        .tile(tile_key(seen, cell, scene), most_tiles(scene), || {
            pixel_tile(scene, seen, cell, draw.pango)
        });
    let Some(tile) = tile else {
        return;
    };
    let covered = graphene::Rect::new(
        seen.x,
        seen.y,
        pixels(tile.width()) * cell,
        pixels(tile.height()) * cell,
    );
    push_region_clip(snapshot, shape, region);
    if scene.backdrop.cache.is_translucent(scene.backdrop.texture) {
        snapshot.push_clip(&whole_texture(scene.backdrop.texture));
        snapshot.append_scaled_texture(&tile, gsk::ScalingFilter::Nearest, &covered);
        snapshot.pop();
    } else {
        snapshot.append_scaled_texture(&tile, gsk::ScalingFilter::Nearest, &covered);
    }
    snapshot.pop();
}

pub fn append_guides(
    snapshot: &gtk::Snapshot,
    guides: &[Guide],
    whole: &graphene::Rect,
    zoom: f32,
    area: Rect,
) {
    if guides.is_empty() {
        return;
    }
    let (red, green, blue) = GUIDE_COLOR;
    let color = gdk::RGBA::new(red, green, blue, 0.9);
    let builder = gsk::PathBuilder::new();
    for guide in guides {
        let (from, to) = guide_extent(*guide, area);
        builder.move_to(whole.x() + from.x * zoom, whole.y() + from.y * zoom);
        builder.line_to(whole.x() + to.x * zoom, whole.y() + to.y * zoom);
    }
    let path = builder.to_path();
    snapshot.append_stroke(&path, &gsk::Stroke::new(3.0), &UNDERLINE_COLOR);
    snapshot.append_stroke(&path, &gsk::Stroke::new(1.0), &color);
}

fn append_selection_frame(snapshot: &gtk::Snapshot, frame: &graphene::Rect, accent: &gdk::RGBA) {
    let builder = gsk::PathBuilder::new();
    builder.add_rect(frame);
    let path = builder.to_path();
    let dashed = gsk::Stroke::new(1.0);
    dashed.set_dash(&SELECTION_DASH);
    snapshot.append_stroke(&path, &gsk::Stroke::new(3.0), &UNDERLINE_COLOR);
    snapshot.append_stroke(&path, &dashed, accent);
}

pub fn append_selection(
    snapshot: &gtk::Snapshot,
    shape: &Shape,
    bounds: &graphene::Rect,
    zoom: f32,
    context: &pango::Context,
    with_handles: bool,
    turning: Option<&Turning>,
) {
    let (red, green, blue) = SELECTION_COLOR;
    let accent = gdk::RGBA::new(red, green, blue, 1.0);
    let text_extent = (shape.kind == "text").then(|| measure_text(context, shape));
    let to_view = |point: Point| Point {
        x: bounds.x() + point.x * zoom,
        y: bounds.y() + point.y * zoom,
    };
    let rigid = turning.and_then(|turning| turning.rigid.map(|rigid| (turning, rigid)));
    let framed = match rigid {
        Some((turning, rigid)) => Some((rigid.bounds, Some(turning.pivot), turning.degrees)),
        None => shape_bounds(shape)
            .or_else(|| text_bounds(shape, context))
            .map(|rect| (rect, shape_pivot(shape, text_extent), rotation_of(shape))),
    };
    if let Some((rect, pivot, angle)) = framed {
        let corner = to_view(Point {
            x: rect.x,
            y: rect.y,
        });
        let frame = graphene::Rect::new(
            corner.x - SELECTION_PADDING,
            corner.y - SELECTION_PADDING,
            rect.width * zoom + 2.0 * SELECTION_PADDING,
            rect.height * zoom + 2.0 * SELECTION_PADDING,
        );
        let pivot = pivot.map(to_view);
        if let (Some(pivot), true) = (pivot, angle.abs() > f32::EPSILON) {
            snapshot.save();
            snapshot.translate(&graphene::Point::new(pivot.x, pivot.y));
            snapshot.rotate(angle);
            snapshot.translate(&graphene::Point::new(-pivot.x, -pivot.y));
            append_selection_frame(snapshot, &frame, &accent);
            snapshot.restore();
        } else {
            append_selection_frame(snapshot, &frame, &accent);
        }
    }
    if !with_handles {
        return;
    }
    let found = handles_with_extent(shape, text_extent);
    if let Some((turning, rigid)) = rigid {
        let top = rotate_point(
            Point {
                x: rigid.bounds.x + rigid.bounds.width / 2.0,
                y: rigid.bounds.y,
            },
            turning.pivot,
            turning.degrees,
        );
        append_round_handle(snapshot, Some(to_view(top)), to_view(rigid.handle), &accent);
        append_angle_label(snapshot, context, to_view(rigid.handle), turning.degrees);
        return;
    }
    let handle_center = append_rotation_handle(
        snapshot,
        shape,
        text_extent,
        zoom,
        &accent,
        &to_view,
        &found,
    );
    if let (Some(turning), Some(center)) = (turning, handle_center) {
        append_angle_label(snapshot, context, center, turning.degrees);
        return;
    }
    for (handle, point) in shown_handles(shape, text_extent, HANDLE_REACH_PIXELS / zoom) {
        let center = to_view(point);
        if matches!(handle, Handle::Curve | Handle::Tail) {
            let builder = gsk::PathBuilder::new();
            builder.add_circle(&graphene::Point::new(center.x, center.y), HANDLE_SIZE / 2.0);
            let path = builder.to_path();
            snapshot.append_fill(
                &path,
                gsk::FillRule::Winding,
                &gdk::RGBA::new(1.0, 1.0, 1.0, 1.0),
            );
            snapshot.append_stroke(&path, &gsk::Stroke::new(1.5), &accent);
            continue;
        }
        let square = graphene::Rect::new(
            center.x - HANDLE_SIZE / 2.0,
            center.y - HANDLE_SIZE / 2.0,
            HANDLE_SIZE,
            HANDLE_SIZE,
        );
        snapshot.append_color(&gdk::RGBA::new(1.0, 1.0, 1.0, 1.0), &square);
        let builder = gsk::PathBuilder::new();
        builder.add_rect(&square);
        snapshot.append_stroke(&builder.to_path(), &gsk::Stroke::new(1.5), &accent);
    }
}

fn append_rotation_handle(
    snapshot: &gtk::Snapshot,
    shape: &Shape,
    extent: Option<(f32, f32)>,
    zoom: f32,
    accent: &gdk::RGBA,
    to_view: &impl Fn(Point) -> Point,
    found: &[(Handle, Point)],
) -> Option<Point> {
    let reach = HANDLE_REACH_PIXELS / zoom;
    let at = rotation_handle(shape, extent, reach)?;
    let center = to_view(at);
    let frame_top = found
        .iter()
        .find(|(handle, _)| *handle == Handle::Top)
        .map(|(_, top)| *top)
        .or_else(|| {
            shape_bounds(shape).map(|bounds| Point {
                x: bounds.x + bounds.width / 2.0,
                y: bounds.y,
            })
        });
    append_round_handle(snapshot, frame_top.map(to_view), center, accent);
    Some(center)
}

fn append_round_handle(
    snapshot: &gtk::Snapshot,
    top: Option<Point>,
    center: Point,
    accent: &gdk::RGBA,
) {
    if let Some(top) = top {
        let line = gsk::PathBuilder::new();
        line.move_to(top.x, top.y);
        line.line_to(center.x, center.y);
        snapshot.append_stroke(&line.to_path(), &gsk::Stroke::new(1.0), accent);
    }
    let builder = gsk::PathBuilder::new();
    builder.add_circle(&graphene::Point::new(center.x, center.y), HANDLE_SIZE / 2.0);
    let path = builder.to_path();
    snapshot.append_fill(
        &path,
        gsk::FillRule::Winding,
        &gdk::RGBA::new(1.0, 1.0, 1.0, 1.0),
    );
    snapshot.append_stroke(&path, &gsk::Stroke::new(1.5), accent);
}

fn append_angle_label(
    snapshot: &gtk::Snapshot,
    context: &pango::Context,
    near: Point,
    degrees: f32,
) {
    let layout = pango::Layout::new(context);
    layout.set_text(&format!("{:.0}\u{b0}", degrees + 0.0));
    let mut font = pango::FontDescription::from_string("Sans Bold");
    font.set_absolute_size(ANGLE_LABEL_SIZE * f64::from(pango::SCALE));
    layout.set_font_description(Some(&font));
    let (width, height) = layout.pixel_size();
    let (width, height) = (pixels(width), pixels(height));
    let origin = Point {
        x: near.x + HANDLE_SIZE + ANGLE_LABEL_GAP,
        y: near.y - height / 2.0,
    };
    let backdrop = rounded_rectangle_path(
        Rect {
            x: origin.x - ANGLE_LABEL_PADDING,
            y: origin.y - ANGLE_LABEL_PADDING / 2.0,
            width: width + 2.0 * ANGLE_LABEL_PADDING,
            height: height + ANGLE_LABEL_PADDING,
        },
        ANGLE_LABEL_PADDING,
    );
    snapshot.append_fill(
        &backdrop,
        gsk::FillRule::Winding,
        &gdk::RGBA::new(0.0, 0.0, 0.0, 0.75),
    );
    snapshot.save();
    snapshot.translate(&graphene::Point::new(origin.x, origin.y));
    snapshot.append_layout(&layout, &gdk::RGBA::new(1.0, 1.0, 1.0, 1.0));
    snapshot.restore();
}

fn kept_in_view(frame: &graphene::Rect, whole: &graphene::Rect) -> graphene::Rect {
    let margin = CROP_SHADE_WIDTH / 2.0;
    let inside = whole.inset_r(margin, margin);
    frame.intersection(&inside).unwrap_or(*frame)
}

pub fn append_crop(
    snapshot: &gtk::Snapshot,
    editor: &CropEditor,
    whole: &graphene::Rect,
    zoom: f32,
) {
    let frame = editor.frame();
    let left = whole.x() + frame.x * zoom;
    let top = whole.y() + frame.y * zoom;
    let width = frame.width * zoom;
    let height = frame.height * zoom;
    let shade = gdk::RGBA::new(0.0, 0.0, 0.0, 0.55);
    let (right, bottom) = (whole.x() + whole.width(), whole.y() + whole.height());
    for rect in [
        graphene::Rect::new(whole.x(), whole.y(), whole.width(), top - whole.y()),
        graphene::Rect::new(
            whole.x(),
            top + height,
            whole.width(),
            bottom - top - height,
        ),
        graphene::Rect::new(whole.x(), top, left - whole.x(), height),
        graphene::Rect::new(left + width, top, right - left - width, height),
    ] {
        if rect.width() > 0.0 && rect.height() > 0.0 {
            snapshot.append_color(&shade, &rect);
        }
    }
    let guide = gdk::RGBA::new(1.0, 1.0, 1.0, 0.6);
    let under = gdk::RGBA::new(0.0, 0.0, 0.0, 0.5);
    let faint = gdk::RGBA::new(0.0, 0.0, 0.0, 0.2);
    let thirds = gsk::PathBuilder::new();
    for step in [1.0_f32, 2.0] {
        thirds.move_to(left + width * step / 3.0, top);
        thirds.line_to(left + width * step / 3.0, top + height);
        thirds.move_to(left, top + height * step / 3.0);
        thirds.line_to(left + width, top + height * step / 3.0);
    }
    let thirds = thirds.to_path();
    snapshot.append_stroke(&thirds, &gsk::Stroke::new(3.0), &faint);
    snapshot.append_stroke(&thirds, &gsk::Stroke::new(1.0), &guide);
    let seen = kept_in_view(&graphene::Rect::new(left, top, width, height), whole);
    let outline = gsk::PathBuilder::new();
    outline.add_rect(&seen);
    let outline = outline.to_path();
    snapshot.append_stroke(&outline, &gsk::Stroke::new(CROP_SHADE_WIDTH), &under);
    snapshot.append_stroke(
        &outline,
        &gsk::Stroke::new(CROP_LINE_WIDTH),
        &gdk::RGBA::new(1.0, 1.0, 1.0, 1.0),
    );
    let (red, green, blue) = SELECTION_COLOR;
    let accent = gdk::RGBA::new(red, green, blue, 1.0);
    for (_, point) in editor.shown_handles(HANDLE_REACH_PIXELS / zoom) {
        let square = graphene::Rect::new(
            whole.x() + point.x * zoom - HANDLE_SIZE / 2.0,
            whole.y() + point.y * zoom - HANDLE_SIZE / 2.0,
            HANDLE_SIZE,
            HANDLE_SIZE,
        );
        snapshot.append_color(&gdk::RGBA::new(1.0, 1.0, 1.0, 1.0), &square);
        let builder = gsk::PathBuilder::new();
        builder.add_rect(&square);
        snapshot.append_stroke(&builder.to_path(), &gsk::Stroke::new(1.5), &accent);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use pigoune_core::annotations::definitions;

    use super::drawn_kinds;

    #[test]
    fn every_registered_annotation_tool_has_a_renderer() {
        let drawn: HashSet<&str> = drawn_kinds().collect();
        for definition in definitions() {
            assert!(
                drawn.contains(definition.kind),
                "{} has no renderer",
                definition.kind
            );
        }
        assert_eq!(drawn.len(), definitions().len());
    }
}
