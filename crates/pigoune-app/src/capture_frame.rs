use gtk::prelude::*;
use gtk::{gdk, graphene, gsk};
use pigoune_core::annotations::CaptureFrame;

use crate::zoom_view::push_outline;

const BAR_COLOR: gdk::RGBA = gdk::RGBA::new(0.871, 0.871, 0.875, 1.0);
const DOT_COLOR: gdk::RGBA = gdk::RGBA::new(0.604, 0.604, 0.635, 1.0);
const ADDRESS_COLOR: gdk::RGBA = gdk::RGBA::new(1.0, 1.0, 1.0, 1.0);
const DOTS: u8 = 3;
const PADDING_SHARE: f32 = 24.0 / 70.0;
const DOT_SHARE: f32 = 21.0 / 70.0;
const GAP_SHARE: f32 = 13.0 / 70.0;
const ADDRESS_MARGIN_SHARE: f32 = 110.0 / 70.0;
const ADDRESS_HEIGHT_SHARE: f32 = 44.0 / 70.0;
const ADDRESS_RADIUS_SHARE: f32 = 14.0 / 70.0;

pub fn capture_outline(capture: graphene::Rect, bar: f32, radius: f32) -> gsk::RoundedRect {
    let round = graphene::Size::new(radius, radius);
    let above = if bar > 0.0 {
        graphene::Size::zero()
    } else {
        round
    };
    gsk::RoundedRect::new(capture, above, above, round, round)
}

pub fn card_outline(capture: &graphene::Rect, bar: f32, radius: f32) -> gsk::RoundedRect {
    gsk::RoundedRect::from_rect(
        graphene::Rect::new(
            capture.x(),
            capture.y() - bar,
            capture.width(),
            capture.height() + bar,
        ),
        radius,
    )
}

fn append_rounded(snapshot: &gtk::Snapshot, area: graphene::Rect, radius: f32, color: &gdk::RGBA) {
    snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(area, radius));
    snapshot.append_color(color, &area);
    snapshot.pop();
}

pub fn append_bar(
    snapshot: &gtk::Snapshot,
    frame: CaptureFrame,
    card: &gsk::RoundedRect,
    bar: f32,
) {
    if frame == CaptureFrame::None || bar <= 0.0 {
        return;
    }
    let area = card.bounds();
    let radius = card.corner()[0].width();
    let bottom = (area.y() + bar).ceil();
    push_outline(snapshot, card);
    snapshot.append_color(
        &BAR_COLOR,
        &graphene::Rect::new(area.x(), area.y(), area.width(), bottom - area.y()),
    );
    snapshot.pop();
    let dot = bar * DOT_SHARE;
    let mut left = area.x() + (bar * PADDING_SHARE).max(radius / 2.0);
    for _ in 0..DOTS {
        let top = area.y() + (bar - dot) / 2.0;
        append_rounded(
            snapshot,
            graphene::Rect::new(left, top, dot, dot),
            dot / 2.0,
            &DOT_COLOR,
        );
        left += dot + bar * GAP_SHARE;
    }
    if frame == CaptureFrame::Browser {
        let start = left + bar * ADDRESS_MARGIN_SHARE;
        let end = area.x() + area.width() - bar * (PADDING_SHARE + ADDRESS_MARGIN_SHARE);
        let height = bar * ADDRESS_HEIGHT_SHARE;
        append_rounded(
            snapshot,
            graphene::Rect::new(
                start,
                area.y() + (bar - height) / 2.0,
                (end - start).max(0.0),
                height,
            ),
            bar * ADDRESS_RADIUS_SHARE,
            &ADDRESS_COLOR,
        );
    }
}

pub fn turn(snapshot: &gtk::Snapshot, card: &graphene::Rect, degrees: f32) {
    if degrees == 0.0 {
        return;
    }
    let middle = card.center();
    snapshot.translate(&middle);
    snapshot.rotate(degrees);
    snapshot.translate(&graphene::Point::new(-middle.x(), -middle.y()));
}

pub fn append_filled(
    snapshot: &gtk::Snapshot,
    area: &graphene::Rect,
    texture: Option<&gdk::Texture>,
) {
    let Some(texture) = texture else {
        snapshot.append_color(&BAR_COLOR, area);
        return;
    };
    let (width, height) = (side(texture.width()), side(texture.height()));
    let scale = (area.width() / width).max(area.height() / height);
    snapshot.append_scaled_texture(
        texture,
        gsk::ScalingFilter::Trilinear,
        &graphene::Rect::new(area.x(), area.y(), width * scale, height * scale),
    );
}

fn side(length: i32) -> f32 {
    f32::from(i16::try_from(length).unwrap_or(i16::MAX)).max(1.0)
}
