use gtk::prelude::*;
use gtk::{gdk, graphene, gsk, pango};
use pigoune_core::annotations::{
    AnnotationDocument, Background, CaptureFrame, Color, DressedFrame, Dressing, Shadow,
};

use crate::annotation_render::{self, Backdrop};
use crate::capture_frame::{Placement, append_filled, append_frame, turn};
use crate::companion_pictures::CompanionPictures;
use crate::image_conversion;
use crate::tiled_render;
use crate::zoom_view::push_outline;

const BLURRED_FROM: i32 = 1024;
const FARTHEST_BLUR: f32 = 2.0;
const SHADOW_TINT: (f32, f32, f32) = (0.04, 0.055, 0.157);

#[derive(Debug, Clone)]
pub enum Paint {
    Plain(Background),
    Picture(gdk::Texture),
}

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
    flat: Option<gdk::Texture>,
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

fn paint_image(
    snapshot: &gtk::Snapshot,
    backdrop: &Backdrop,
    document: &AnnotationDocument,
    context: &pango::Context,
) {
    let texture = backdrop.texture;
    snapshot.append_scaled_texture(
        texture,
        gsk::ScalingFilter::Nearest,
        &graphene::Rect::new(0.0, 0.0, pixels(texture.width()), pixels(texture.height())),
    );
    annotation_render::append_document(snapshot, document, context, Some(backdrop), None);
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
        flat: None,
    };
    if let Some(dressing) = document.shown_dressing() {
        let frame = dressing.frame(u32::try_from(width).ok()?, u32::try_from(height).ok()?);
        composition.size = (
            i32::try_from(frame.width).ok()?,
            i32::try_from(frame.height).ok()?,
        );
        let paint = if dressing.background == Background::Blur {
            Paint::Picture(blurred_capture(backdrop, document, context)?)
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
    fn is_tilted(&self) -> bool {
        self.dressed
            .as_ref()
            .is_some_and(|dressed| dressed.frame.tilt != 0.0)
    }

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
            let forgets_shadows = backdrop.renderer.is::<gsk::CairoRenderer>();
            let shown = forgets_shadows.then_some(shown);
            self.paint_dressing(snapshot, scale, dressed, shown);
        }
        if let Some(flat) = &self.flat {
            snapshot.append_scaled_texture(
                flat,
                gsk::ScalingFilter::Trilinear,
                &self.capture_area(scale),
            );
            snapshot.pop();
            return;
        }
        if scale < 1.0 {
            snapshot.scale(scale, scale);
        }
        snapshot.translate(&graphene::Point::new(-pixels(self.left), -pixels(self.top)));
        paint_image(snapshot, backdrop, document, context);
        if self.dressed.is_some() {
            snapshot.pop();
        }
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
        shown: Option<&graphene::Rect>,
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
        let shown = shown.map(|shown| shown.offset_r(canvas.x(), canvas.y()));
        append_backdrop(snapshot, dressed, &canvas, &capture, scale, shown.as_ref());
        let placement = Placement::new(frame, &capture, scale);
        turn(snapshot, &placement.card().rect(), length(frame.tilt));
        push_outline(snapshot, &placement.outline());
    }
}

pub fn append_backdrop(
    snapshot: &gtk::Snapshot,
    dressed: &Dressed,
    canvas: &graphene::Rect,
    capture: &graphene::Rect,
    scale: f32,
    shown: Option<&graphene::Rect>,
) {
    let frame = &dressed.frame;
    paint_background(snapshot, &dressed.paint, canvas);
    snapshot.push_clip(canvas);
    if let Some(second) = frame.second {
        let away = |to: u32, from: u32| length(f64::from(to) - f64::from(from)) * scale;
        let area = graphene::Rect::new(
            capture.x() + away(second.left, frame.left),
            capture.y() + away(second.top, frame.top),
            capture.width(),
            capture.height(),
        );
        paint_second(snapshot, dressed, area, length(second.tilt), scale, shown);
    }
    paint_card(snapshot, dressed, capture, length(frame.tilt), scale, shown);
    snapshot.pop();
}

fn paint_second(
    snapshot: &gtk::Snapshot,
    dressed: &Dressed,
    area: graphene::Rect,
    tilt: f32,
    scale: f32,
    shown: Option<&graphene::Rect>,
) {
    let placement = Placement::new(&dressed.frame, &area, scale);
    paint_card(snapshot, dressed, &area, tilt, scale, shown);
    snapshot.save();
    turn(snapshot, &placement.card().rect(), tilt);
    push_outline(snapshot, &placement.outline());
    append_filled(snapshot, &area, dressed.second.as_ref());
    snapshot.pop();
    snapshot.restore();
}

fn paint_card(
    snapshot: &gtk::Snapshot,
    dressed: &Dressed,
    capture: &graphene::Rect,
    tilt: f32,
    scale: f32,
    shown: Option<&graphene::Rect>,
) {
    let placement = Placement::new(&dressed.frame, capture, scale);
    let card = placement.card().rect();
    let shown = shown.map(|shown| seen_from(&card, tilt, shown));
    snapshot.save();
    turn(snapshot, &card, tilt);
    append_frame(snapshot, dressed.style, &placement, |outline| {
        if let Some(shadow) = dressed.frame.shadow {
            let is_apart = |shown: &&graphene::Rect| !outline.intersects_rect(**shown);
            match shown.as_ref().filter(is_apart) {
                Some(shown) => paint_shadow_alone(snapshot, outline, shadow, scale, shown),
                None => paint_shadow(snapshot, outline, shadow, scale),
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

fn paint_background(snapshot: &gtk::Snapshot, paint: &Paint, area: &graphene::Rect) {
    match paint {
        Paint::Plain(background) => paint_plain(snapshot, *background, area),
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

fn paint_plain(snapshot: &gtk::Snapshot, background: Background, area: &graphene::Rect) {
    match background {
        Background::Transparent | Background::Picture { .. } | Background::Blur => {}
        Background::Color { color } => snapshot.append_color(&rgba(color), area),
        Background::Gradient { start, end } => {
            let reach = (area.width() + area.height()) / 4.0;
            let middle = area.center();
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

async fn drawn_yielding(
    composition: &Composition,
    backdrop: &Backdrop<'_>,
    document: &AnnotationDocument,
    context: &pango::Context,
) -> Option<gdk::Texture> {
    let (width, height) = composition.size;
    tiled_render::render_yielding(backdrop.renderer, width, height, &|snapshot, shown| {
        composition.paint(snapshot, 1.0, shown, backdrop, document, context);
    })
    .await
}

pub async fn final_texture_yielding(
    backdrop: &Backdrop<'_>,
    document: &AnnotationDocument,
    context: &pango::Context,
) -> Option<gdk::Texture> {
    let mut whole = composition(backdrop, document, context)?;
    if whole.is_tilted() {
        let plain = document.undressed();
        let flat = composition(backdrop, &plain, context)?;
        whole.flat = Some(drawn_yielding(&flat, backdrop, &plain, context).await?);
    }
    drawn_yielding(&whole, backdrop, document, context).await
}

pub fn reduced_texture(
    backdrop: &Backdrop,
    document: &AnnotationDocument,
    context: &pango::Context,
    longest_side: i32,
) -> Option<gdk::Texture> {
    let mut composition = composition(backdrop, document, context)?;
    if composition.is_tilted() {
        let plain = document.undressed();
        composition.flat = Some(reduced_texture(backdrop, &plain, context, longest_side)?);
    }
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
    let mut composition = composition(backdrop, document, context)?;
    if composition.is_tilted() {
        composition.flat = Some(final_texture(backdrop, &document.undressed(), context)?);
    }
    let (width, height) = composition.size;
    tiled_render::render(backdrop.renderer, width, height, &|snapshot, shown| {
        composition.paint(snapshot, 1.0, shown, backdrop, document, context);
    })
}
