use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use gtk::prelude::*;
use gtk::{gdk, graphene, gsk, pango};
use pigoune_core::annotations::{
    AnnotationDocument, Background, CaptureFrame, Color, DressedFrame, Dressing, Shadow,
};

use crate::annotation_render::{
    Backdrop, Behind, Edge, Leaning, Page, Part, Seen, append_smoothly, measure_text,
};
use crate::capture_frame::{Placement, append_filled, append_frame, turn};
use crate::color_sampler;
use crate::companion_pictures::CompanionPictures;
use crate::image_conversion;
use crate::tiled_render;
use crate::zoom_math::SHARP_PIXELS_FROM;
use crate::zoom_view::push_outline;

const BLURRED_FROM: i32 = 1024;
const FARTHEST_BLUR: f32 = 2.0;
const SMALL_SHADOW_BLUR: f32 = 16.0;
const SHADOW_TINT: (f32, f32, f32) = (0.04, 0.055, 0.157);

#[derive(Debug, Clone)]
pub enum Paint {
    Plain(Background),
    Picture(gdk::Texture),
}

#[derive(Debug)]
pub struct Dressed {
    pub paint: Paint,
    pub style: CaptureFrame,
    pub frame: DressedFrame,
    pub second: Option<gdk::Texture>,
}

struct Composition {
    left: i32,
    top: i32,
    capture: (i32, i32),
    size: (i32, i32),
    dressed: Option<Dressed>,
}

fn pixels(value: i32) -> f32 {
    f32::from(i16::try_from(value).unwrap_or(i16::MAX))
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "lengths inside an image fit easily in f32"
)]
fn length(value: f64) -> f32 {
    value as f32
}

fn page<'a>(
    backdrop: &'a Backdrop<'a>,
    document: &'a AnnotationDocument,
    context: &'a pango::Context,
) -> Page<'a> {
    Page {
        document,
        context,
        backdrop: Some(backdrop),
        skipped: None,
        being_drawn: None,
    }
}

fn paint_picture_itself(snapshot: &gtk::Snapshot, texture: &gdk::Texture) {
    snapshot.append_scaled_texture(texture, gsk::ScalingFilter::Nearest, &extent_of(texture));
}

fn paint_reduced_picture(
    snapshot: &gtk::Snapshot,
    texture: &gdk::Texture,
    shown: &graphene::Rect,
    scale: f32,
) {
    let place = seen_at(&extent_of(texture), shown, scale);
    snapshot.append_scaled_texture(texture, gsk::ScalingFilter::Trilinear, &place);
}

fn extent_of(texture: &gdk::Texture) -> graphene::Rect {
    graphene::Rect::new(0.0, 0.0, pixels(texture.width()), pixels(texture.height()))
}

pub fn blurred_capture(
    backdrop: &Backdrop,
    document: &AnnotationDocument,
    context: &pango::Context,
) -> Option<gdk::Texture> {
    let plain = document.only_masks();
    let small = reduced_texture(backdrop, &plain, context, BLURRED_FROM)?;
    image_conversion::blurred(&small)
}

pub fn paint_of(dressing: &Dressing, companions: &CompanionPictures) -> Paint {
    match dressing.background {
        Background::Picture { file, tint } => companions
            .texture_of(file)
            .map_or(Paint::Plain(Background::Color { color: tint }), |texture| {
                Paint::Picture(texture.clone())
            }),
        background => Paint::Plain(background),
    }
}

pub fn second_of(dressing: &Dressing, companions: &CompanionPictures) -> Option<gdk::Texture> {
    companions.texture_of(dressing.second?).cloned()
}

fn composition(
    backdrop: &Backdrop<'_>,
    document: &AnnotationDocument,
    context: &pango::Context,
) -> Option<Composition> {
    let (left, top, width, height) = match document.crop {
        Some(crop) => (
            i32::try_from(crop.x).ok()?,
            i32::try_from(crop.y).ok()?,
            i32::try_from(crop.width).ok()?,
            i32::try_from(crop.height).ok()?,
        ),
        None => (0, 0, backdrop.texture.width(), backdrop.texture.height()),
    };
    let mut composition = Composition {
        left,
        top,
        capture: (width, height),
        size: (width, height),
        dressed: None,
    };
    if let Some(dressing) = document.shown_dressing() {
        let frame = dressing.frame(u32::try_from(width).ok()?, u32::try_from(height).ok()?);
        composition.size = (
            i32::try_from(frame.width).ok()?,
            i32::try_from(frame.height).ok()?,
        );
        let paint = if dressing.background == Background::Blur {
            let picture = (
                u32::try_from(backdrop.texture.width()).ok()?,
                u32::try_from(backdrop.texture.height()).ok()?,
            );
            let flat = document.laid_flat(picture, &|shape| measure_text(context, shape));
            Paint::Picture(blurred_capture(backdrop, &flat, context)?)
        } else {
            paint_of(dressing, backdrop.companions)
        };
        composition.dressed = Some(Dressed {
            paint,
            style: dressing.frame,
            frame,
            second: second_of(dressing, backdrop.companions),
        });
    }
    Some(composition)
}

impl Composition {
    fn paint(
        &self,
        snapshot: &gtk::Snapshot,
        scale: f32,
        shown: &graphene::Rect,
        backdrop: &Backdrop,
        document: &AnnotationDocument,
        context: &pango::Context,
    ) {
        if let Some(dressed) = &self.dressed {
            let sight = Sight::of(backdrop.renderer, Some(*shown));
            self.paint_dressing(snapshot, scale, dressed, sight);
        }
        let whole = self.capture_on_the_image();
        self.paint_page(snapshot, scale, &whole, &page(backdrop, document, context));
    }

    fn paint_page(
        &self,
        snapshot: &gtk::Snapshot,
        scale: f32,
        shown: &graphene::Rect,
        page: &Page,
    ) {
        let Some(texture) = page.backdrop.map(|backdrop| backdrop.texture) else {
            return;
        };
        let is_reduced = scale < 1.0;
        let enter = |snapshot: &gtk::Snapshot| {
            if is_reduced {
                snapshot.scale(scale, scale);
            }
            snapshot.translate(&graphene::Point::new(-shown.x(), -shown.y()));
        };
        let capture = seen_at(&self.capture_on_the_image(), shown, scale);
        let Some(outline) = self.outline(&capture, scale) else {
            if is_reduced {
                paint_reduced_picture(snapshot, texture, shown, scale);
            }
            enter(snapshot);
            if !is_reduced {
                paint_picture_itself(snapshot, texture);
            }
            page.append(snapshot);
            return;
        };
        let Some(behind) = self.behind(page) else {
            return;
        };
        let Some(edge) = self.edge(&outline, texture, &enter, scale, &behind) else {
            return;
        };
        let leans = edge.leaning.is_some();
        if is_reduced && !leans {
            push_outline(snapshot, &outline);
            paint_reduced_picture(snapshot, texture, shown, scale);
            snapshot.pop();
        }
        page.append_around(snapshot, &edge, |snapshot| {
            if leans {
                append_smoothly(snapshot, texture);
            } else if !is_reduced {
                paint_picture_itself(snapshot, texture);
            }
        });
    }

    fn outline(&self, capture: &graphene::Rect, scale: f32) -> Option<gsk::RoundedRect> {
        let frame = &self.dressed.as_ref()?.frame;
        Some(Placement::new(frame, capture, scale).outline())
    }

    fn edge<'a>(
        &self,
        shown: &'a gsk::RoundedRect,
        texture: &gdk::Texture,
        enter: &'a dyn Fn(&gtk::Snapshot),
        scale: f32,
        behind: &'a Behind<'a>,
    ) -> Option<Edge<'a>> {
        let capture = self.capture_on_the_image();
        Some(Edge {
            shown,
            on_the_image: self.outline(&capture, 1.0)?,
            leaning: leaning_of(&self.dressed.as_ref()?.frame, &capture),
            picture: (
                u32::try_from(texture.width()).ok()?,
                u32::try_from(texture.height()).ok()?,
            ),
            enter,
            scale: scale.min(1.0),
            behind,
        })
    }

    fn behind(&self, page: &Page) -> Option<Behind<'_>> {
        let renderer = page.backdrop?.renderer;
        Some(what_lies_behind(
            self.dressed.as_ref()?,
            self.capture_on_the_image(),
            renderer,
        ))
    }

    fn capture_on_the_image(&self) -> graphene::Rect {
        let (width, height) = self.capture;
        graphene::Rect::new(
            pixels(self.left),
            pixels(self.top),
            pixels(width),
            pixels(height),
        )
    }

    fn capture_area(&self, scale: f32) -> graphene::Rect {
        let (width, height) = self.capture;
        graphene::Rect::new(0.0, 0.0, pixels(width) * scale, pixels(height) * scale)
    }

    fn paint_dressing(
        &self,
        snapshot: &gtk::Snapshot,
        scale: f32,
        dressed: &Dressed,
        sight: Option<Sight>,
    ) {
        let frame = &dressed.frame;
        let (width, height) = self.size;
        let edge = |side: u32| pixels(i32::try_from(side).unwrap_or(0)) * scale;
        let capture = self.capture_area(scale);
        snapshot.translate(&graphene::Point::new(edge(frame.left), edge(frame.top)));
        let canvas = graphene::Rect::new(
            -edge(frame.left),
            -edge(frame.top),
            pixels(width) * scale,
            pixels(height) * scale,
        );
        let sight = sight.map(|sight| Sight {
            area: sight.area.map(|area| area.offset_r(canvas.x(), canvas.y())),
            ..sight
        });
        append_backdrop(snapshot, dressed, &canvas, &capture, scale, sight);
    }
}

pub fn leaning_of(frame: &DressedFrame, capture: &graphene::Rect) -> Option<Leaning> {
    (frame.tilt != 0.0).then(|| Leaning {
        card: Placement::new(frame, capture, 1.0).card().rect(),
        tilt: length(frame.tilt),
    })
}

pub fn what_lies_behind<'a>(
    dressed: &'a Dressed,
    capture: graphene::Rect,
    renderer: &gsk::Renderer,
) -> Behind<'a> {
    let renderer = renderer.clone();
    let frame = &dressed.frame;
    let mut hasher = DefaultHasher::new();
    format!("{dressed:?}{capture:?}").hash(&mut hasher);
    Behind {
        room: canvas_around(frame, &capture, 1.0),
        is_clear: matches!(dressed.paint, Paint::Plain(Background::Transparent)),
        signature: hasher.finish(),
        paint: Box::new(move |snapshot, seen| {
            let part = seen.part;
            let place = seen_at(&capture, &part.area, part.scale);
            let canvas = canvas_around(frame, &place, part.scale);
            let side = |side: f32| side * part.scale;
            let sight = Sight::of(&renderer, seen.shown);
            let further = canvas.inset_r(-side(part.reach), -side(part.reach));
            paint_background(snapshot, &dressed.paint, &further, &canvas);
            append_backdrop(snapshot, dressed, &canvas, &place, part.scale, sight);
        }),
    }
}

fn canvas_around(frame: &DressedFrame, capture: &graphene::Rect, scale: f32) -> graphene::Rect {
    let side = |side: u32| pixels(i32::try_from(side).unwrap_or(0)) * scale;
    graphene::Rect::new(
        capture.x() - side(frame.left),
        capture.y() - side(frame.top),
        side(frame.width),
        side(frame.height),
    )
}

fn seen_at(area: &graphene::Rect, shown: &graphene::Rect, scale: f32) -> graphene::Rect {
    graphene::Rect::new(
        (area.x() - shown.x()) * scale,
        (area.y() - shown.y()) * scale,
        area.width() * scale,
        area.height() * scale,
    )
}

#[derive(Clone, Copy)]
pub struct Sight<'a> {
    pub area: Option<graphene::Rect>,
    pub tilt: f32,
    pub renderer: &'a gsk::Renderer,
}

impl<'a> Sight<'a> {
    pub fn of(renderer: &'a gsk::Renderer, area: Option<graphene::Rect>) -> Option<Self> {
        renderer.is::<gsk::CairoRenderer>().then_some(Self {
            area,
            tilt: 0.0,
            renderer,
        })
    }

    fn turned(self, card: &graphene::Rect, tilt: f32) -> Self {
        Self {
            area: self.area.map(|area| seen_from(card, tilt, &area)),
            tilt: self.tilt + tilt,
            ..self
        }
    }
}

pub fn append_backdrop(
    snapshot: &gtk::Snapshot,
    dressed: &Dressed,
    canvas: &graphene::Rect,
    capture: &graphene::Rect,
    scale: f32,
    sight: Option<Sight>,
) {
    let frame = &dressed.frame;
    paint_background(snapshot, &dressed.paint, canvas, canvas);
    snapshot.push_clip(canvas);
    if let Some(second) = frame.second {
        let away = |to: u32, from: u32| length(f64::from(to) - f64::from(from)) * scale;
        let area = graphene::Rect::new(
            capture.x() + away(second.left, frame.left),
            capture.y() + away(second.top, frame.top),
            capture.width(),
            capture.height(),
        );
        paint_second(snapshot, dressed, area, length(second.tilt), scale, sight);
    }
    paint_card(snapshot, dressed, capture, length(frame.tilt), scale, sight);
    snapshot.pop();
}

fn paint_second(
    snapshot: &gtk::Snapshot,
    dressed: &Dressed,
    area: graphene::Rect,
    tilt: f32,
    scale: f32,
    sight: Option<Sight>,
) {
    let placement = Placement::new(&dressed.frame, &area, scale);
    paint_card(snapshot, dressed, &area, tilt, scale, sight);
    snapshot.save();
    turn(snapshot, &placement.card().rect(), tilt);
    push_outline(snapshot, &placement.outline());
    let filter = if tilt == 0.0 && f64::from(scale) >= SHARP_PIXELS_FROM {
        gsk::ScalingFilter::Nearest
    } else {
        gsk::ScalingFilter::Trilinear
    };
    append_filled(snapshot, &area, dressed.second.as_ref(), filter);
    snapshot.pop();
    snapshot.restore();
}

fn paint_card(
    snapshot: &gtk::Snapshot,
    dressed: &Dressed,
    capture: &graphene::Rect,
    tilt: f32,
    scale: f32,
    sight: Option<Sight>,
) {
    let placement = Placement::new(&dressed.frame, capture, scale);
    let card = placement.card().rect();
    let sight = sight.map(|sight| sight.turned(&card, tilt));
    snapshot.save();
    turn(snapshot, &card, tilt);
    append_frame(snapshot, dressed.style, &placement, |outline| {
        if let Some(shadow) = dressed.frame.shadow {
            let Some(sight) = sight else {
                paint_shadow(snapshot, outline, shadow, scale);
                return;
            };
            match sight.area.filter(|_| sight.tilt == 0.0) {
                None => paint_pictured_shadow(snapshot, outline, shadow, scale, sight.renderer),
                Some(area) if !outline.intersects_rect(area) => {
                    paint_shadow_alone(snapshot, outline, shadow, scale, &area);
                }
                Some(_) => paint_shadow(snapshot, outline, shadow, scale),
            }
        }
    });
    snapshot.restore();
}

fn seen_from(card: &graphene::Rect, tilt: f32, shown: &graphene::Rect) -> graphene::Rect {
    let middle = card.center();
    gsk::Transform::new()
        .translate(&middle)
        .rotate(-tilt)
        .translate(&graphene::Point::new(-middle.x(), -middle.y()))
        .transform_bounds(shown)
}

fn rgba(color: Color) -> gdk::RGBA {
    let share = |channel: u8| f32::from(channel) / f32::from(u8::MAX);
    gdk::RGBA::new(
        share(color.r),
        share(color.g),
        share(color.b),
        share(color.a),
    )
}

fn paint_background(
    snapshot: &gtk::Snapshot,
    paint: &Paint,
    area: &graphene::Rect,
    canvas: &graphene::Rect,
) {
    match paint {
        Paint::Plain(background) => paint_plain(snapshot, *background, area, canvas),
        Paint::Picture(texture) => paint_picture(snapshot, texture, area),
    }
}

fn paint_picture(snapshot: &gtk::Snapshot, texture: &gdk::Texture, area: &graphene::Rect) {
    let (width, height) = (pixels(texture.width()), pixels(texture.height()));
    let scale = (area.width() / width).max(area.height() / height);
    let (width, height) = (width * scale, height * scale);
    snapshot.push_clip(area);
    snapshot.append_scaled_texture(
        texture,
        gsk::ScalingFilter::Trilinear,
        &graphene::Rect::new(
            area.x() + (area.width() - width) / 2.0,
            area.y() + (area.height() - height) / 2.0,
            width,
            height,
        ),
    );
    snapshot.pop();
}

fn paint_plain(
    snapshot: &gtk::Snapshot,
    background: Background,
    area: &graphene::Rect,
    canvas: &graphene::Rect,
) {
    match background {
        Background::Transparent | Background::Picture { .. } | Background::Blur => {}
        Background::Color { color } => snapshot.append_color(&rgba(color), area),
        Background::Gradient { start, end } => {
            let reach = (canvas.width() + canvas.height()) / 4.0;
            let middle = canvas.center();
            let (middle_x, middle_y) = (middle.x(), middle.y());
            snapshot.append_linear_gradient(
                area,
                &graphene::Point::new(middle_x - reach, middle_y - reach),
                &graphene::Point::new(middle_x + reach, middle_y + reach),
                &[
                    gsk::ColorStop::new(0.0, rgba(start)),
                    gsk::ColorStop::new(1.0, rgba(end)),
                ],
            );
        }
    }
}

fn shadow_color(shadow: Shadow) -> gdk::RGBA {
    let (red, green, blue) = SHADOW_TINT;
    gdk::RGBA::new(red, green, blue, length(shadow.opacity))
}

fn paint_shadow_alone(
    snapshot: &gtk::Snapshot,
    outline: &gsk::RoundedRect,
    shadow: Shadow,
    scale: f32,
    shown: &graphene::Rect,
) {
    let blur = length(shadow.blur) * scale;
    let mut cast = *outline;
    cast.offset(0.0, length(shadow.drop) * scale);
    let nearby = shown.inset_r(-blur * FARTHEST_BLUR, -blur * FARTHEST_BLUR);
    if let Some(area) = cast.bounds().intersection(&nearby) {
        snapshot.push_blur(f64::from(blur));
        snapshot.push_rounded_clip(&cast);
        snapshot.append_color(&shadow_color(shadow), &area);
        snapshot.pop();
        snapshot.pop();
    }
}

fn paint_pictured_shadow(
    snapshot: &gtk::Snapshot,
    outline: &gsk::RoundedRect,
    shadow: Shadow,
    scale: f32,
    renderer: &gsk::Renderer,
) {
    snapshot.push_mask(gsk::MaskMode::InvertedAlpha);
    snapshot.push_rounded_clip(outline);
    snapshot.append_color(&gdk::RGBA::BLACK, outline.bounds());
    snapshot.pop();
    snapshot.pop();
    let blur = length(shadow.blur) * scale;
    let shrunk = (SMALL_SHADOW_BLUR / blur).min(1.0);
    let further = blur * FARTHEST_BLUR;
    let area = outline
        .bounds()
        .offset_r(0.0, length(shadow.drop) * scale)
        .inset_r(-further, -further);
    let small = snapshot_of_a_shadow(outline, shadow, scale, shrunk);
    let bounds = area.scale(shrunk, shrunk);
    if let Some(node) = small.to_node() {
        let texture = renderer.render_texture(node, Some(&bounds));
        snapshot.append_scaled_texture(&texture, gsk::ScalingFilter::Linear, &area);
    }
    snapshot.pop();
}

fn snapshot_of_a_shadow(
    outline: &gsk::RoundedRect,
    shadow: Shadow,
    scale: f32,
    shrunk: f32,
) -> gtk::Snapshot {
    let bounds = outline.bounds().scale(shrunk, shrunk);
    let [top_left, top_right, bottom_right, bottom_left] = outline
        .corner()
        .map(|corner| graphene::Size::new(corner.width() * shrunk, corner.height() * shrunk));
    let mut cast = gsk::RoundedRect::new(bounds, top_left, top_right, bottom_right, bottom_left);
    cast.offset(0.0, length(shadow.drop) * scale * shrunk);
    let snapshot = gtk::Snapshot::new();
    snapshot.push_blur(f64::from(length(shadow.blur) * scale * shrunk));
    snapshot.push_rounded_clip(&cast);
    snapshot.append_color(&shadow_color(shadow), cast.bounds());
    snapshot.pop();
    snapshot.pop();
    snapshot
}

fn paint_shadow(snapshot: &gtk::Snapshot, outline: &gsk::RoundedRect, shadow: Shadow, scale: f32) {
    snapshot.append_outset_shadow(
        outline,
        &shadow_color(shadow),
        0.0,
        length(shadow.drop) * scale,
        0.0,
        length(shadow.blur) * scale,
    );
}

pub async fn final_texture_yielding(
    backdrop: &Backdrop<'_>,
    document: &AnnotationDocument,
    context: &pango::Context,
) -> Option<gdk::Texture> {
    let composition = composition(backdrop, document, context)?;
    let (width, height) = composition.size;
    tiled_render::render_yielding(backdrop.renderer, width, height, &|snapshot, shown| {
        composition.paint(snapshot, 1.0, shown, backdrop, document, context);
    })
    .await
}

pub fn reduced_texture(
    backdrop: &Backdrop,
    document: &AnnotationDocument,
    context: &pango::Context,
    longest_side: i32,
) -> Option<gdk::Texture> {
    let composition = composition(backdrop, document, context)?;
    let (width, height) = composition.size;
    let longest = width.max(height);
    let target = longest_side.min(longest);
    let scale = pixels(target) / pixels(longest);
    let reduced = |side: i32| (side * target / longest).max(1);
    tiled_render::render(
        backdrop.renderer,
        reduced(width),
        reduced(height),
        &|snapshot, shown| {
            composition.paint(snapshot, scale, shown, backdrop, document, context);
        },
    )
}

pub fn final_texture(
    backdrop: &Backdrop,
    document: &AnnotationDocument,
    context: &pango::Context,
) -> Option<gdk::Texture> {
    let composition = composition(backdrop, document, context)?;
    let (width, height) = composition.size;
    tiled_render::render(backdrop.renderer, width, height, &|snapshot, shown| {
        composition.paint(snapshot, 1.0, shown, backdrop, document, context);
    })
}

pub fn color_under(
    backdrop: &Backdrop,
    dressed: &Dressed,
    capture: graphene::Rect,
    at: graphene::Point,
) -> Option<Color> {
    let behind = what_lies_behind(dressed, capture, backdrop.renderer);
    if !behind.room.contains_point(&at) {
        return None;
    }
    let part = Part {
        area: graphene::Rect::new(at.x().floor(), at.y().floor(), 1.0, 1.0),
        scale: 1.0,
        reach: 0.0,
    };
    let pixel = graphene::Rect::new(0.0, 0.0, 1.0, 1.0);
    let snapshot = gtk::Snapshot::new();
    let seen = Seen {
        part: &part,
        shown: Some(pixel),
    };
    (behind.paint)(&snapshot, &seen);
    snapshot.translate(&graphene::Point::new(-part.area.x(), -part.area.y()));
    let leaning = leaning_of(&dressed.frame, &capture);
    if let Some(leaning) = leaning {
        turn(&snapshot, &leaning.card, leaning.tilt);
    }
    push_outline(
        &snapshot,
        &Placement::new(&dressed.frame, &capture, 1.0).outline(),
    );
    if leaning.is_some() {
        append_smoothly(&snapshot, backdrop.texture);
    } else {
        paint_picture_itself(&snapshot, backdrop.texture);
    }
    snapshot.pop();
    let seen = color_sampler::color_of(backdrop.renderer, &snapshot.to_node()?)?;
    (seen.a > 0).then_some(Color { a: u8::MAX, ..seen })
}
