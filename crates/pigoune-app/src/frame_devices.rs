use gtk::prelude::*;
use gtk::{graphene, gsk};

use crate::capture_frame::Placement;
use crate::frame_pen::{Block, Pen, Tone};

const EDGE_OF_THE_BASE: f32 = 0.9;
const CURVE_OF_THE_BASE: f32 = 4.0;
const SCREEN: Tone = Tone::new(23, 24, 28);
const LENS: Tone = Tone::new(75, 78, 87);
const METAL: (Tone, Tone) = (Tone::new(236, 238, 241), Tone::new(169, 173, 181));
const NOTCH: Tone = Tone::new(143, 148, 157);
const NECK: Tone = Tone::new(154, 158, 167);
const NECK_SHADE: Tone = Tone::new(118, 122, 132);
const LIGHT: Tone = Tone::new(90, 93, 102);
const TABLET: Tone = Tone::new(26, 27, 31);
const PHONE: Tone = Tone::new(16, 17, 20);
const EDGE: Tone = Tone::new(125, 129, 139);
const BUTTON: Tone = Tone::new(93, 96, 106);
const SPEAKER: Tone = Tone::new(63, 66, 75);

fn polygon(points: &[(f32, f32)]) -> gsk::Path {
    let builder = gsk::PathBuilder::new();
    let mut points = points.iter();
    if let Some((x, y)) = points.next() {
        builder.move_to(*x, *y);
    }
    for (x, y) in points {
        builder.line_to(*x, *y);
    }
    builder.close();
    builder.to_path()
}

pub fn lid(placement: &Placement) -> Block {
    let (unit, capture) = (placement.unit, placement.capture);
    Block::new(
        capture.x - unit * 1.9,
        capture.y - unit * 1.9,
        capture.width + unit * 3.8,
        capture.height + unit * 4.3,
    )
}

pub fn keyboard(placement: &Placement) -> Block {
    let (unit, capture) = (placement.unit, placement.capture);
    Block::new(
        capture.x - unit * 7.9,
        capture.y + capture.height + unit * 2.4,
        capture.width + unit * 15.8,
        unit * 3.0,
    )
}

pub fn keyboard_outline(placement: &Placement) -> gsk::RoundedRect {
    let base = keyboard(placement);
    let flat = graphene::Size::zero();
    let curved = graphene::Size::new(
        placement.unit * CURVE_OF_THE_BASE,
        base.height - placement.unit * EDGE_OF_THE_BASE,
    );
    gsk::RoundedRect::new(base.rect(), flat, flat, curved, curved)
}

pub fn laptop(pen: &Pen, placement: &Placement) {
    let unit = placement.unit;
    let lid = lid(placement);
    pen.fill(lid, unit * 1.9, SCREEN);
    let middle = lid.x + lid.width / 2.0;
    pen.dot(middle, lid.y + unit * 0.95, unit * 0.28, LENS);
    let base = keyboard(placement);
    pen.shade(
        &bowl(base, unit * EDGE_OF_THE_BASE, unit * CURVE_OF_THE_BASE),
        base,
        METAL,
    );
    let notch = Block::new(middle - unit * 7.0, base.y, unit * 14.0, unit * 1.1);
    pen.shape(&bowl(notch, 0.0, unit * 1.2), NOTCH);
}

fn bowl(block: Block, straight: f32, curve: f32) -> gsk::Path {
    let (right, bottom) = (block.x + block.width, block.y + block.height);
    let builder = gsk::PathBuilder::new();
    builder.move_to(block.x, block.y);
    builder.line_to(right, block.y);
    builder.line_to(right, block.y + straight);
    builder.quad_to(right, bottom, right - curve, bottom);
    builder.line_to(block.x + curve, bottom);
    builder.quad_to(block.x, bottom, block.x, block.y + straight);
    builder.close();
    builder.to_path()
}

pub fn display(placement: &Placement) -> Block {
    let (unit, capture) = (placement.unit, placement.capture);
    Block::new(
        capture.x - unit * 1.3,
        capture.y - unit * 1.3,
        capture.width + unit * 2.6,
        capture.height + unit * 3.5,
    )
}

pub fn foot(placement: &Placement) -> Block {
    let unit = placement.unit;
    let display = display(placement);
    Block::new(
        display.x + display.width / 2.0 - unit * 13.0,
        display.y + display.height + unit * 7.4,
        unit * 26.0,
        unit * 1.6,
    )
}

pub fn desktop(pen: &Pen, placement: &Placement) {
    let unit = placement.unit;
    let display = display(placement);
    let middle = display.x + display.width / 2.0;
    let top = display.y + display.height - unit;
    let neck = |reach: f32, height: f32| {
        polygon(&[
            (middle - unit * 6.0, top),
            (middle + unit * 6.0, top),
            (middle + unit * reach, top + unit * height),
            (middle - unit * reach, top + unit * height),
        ])
    };
    pen.shape(&neck(7.2, 8.6), NECK);
    pen.shape(&neck(6.35, 2.6), NECK_SHADE);
    let foot = foot(placement);
    pen.snapshot
        .push_rounded_clip(&foot.rounded(foot.height / 2.0));
    pen.gradient(foot, METAL);
    pen.snapshot.pop();
    pen.fill(display, unit * 1.4, SCREEN);
    let below = placement.capture.y + placement.capture.height;
    pen.fill(
        Block::new(
            middle - unit * 0.9,
            below + unit * 0.95,
            unit * 1.8,
            unit * 0.3,
        ),
        unit * 0.15,
        LIGHT,
    );
}

fn slab(pen: &Pen, body: Block, radius: f32, edge: f32, tone: Tone) {
    pen.fill(body, radius, EDGE);
    pen.fill(body.enlarged(-edge), radius - edge, tone);
}

pub fn tablet(pen: &Pen, placement: &Placement) {
    let unit = placement.unit;
    let card = placement.card();
    slab(pen, card, unit * 4.0, unit * 0.3, TABLET);
    pen.dot(
        card.x + card.width / 2.0,
        card.y + unit * 1.7,
        unit * 0.42,
        LENS,
    );
}

pub fn phone_body(placement: &Placement) -> Block {
    placement.capture.enlarged(placement.unit * 2.0)
}

pub fn phone(pen: &Pen, placement: &Placement) {
    let unit = placement.unit;
    let body = phone_body(placement);
    let is_upright = body.height > body.width;
    let (thick, out) = (unit * 1.2, unit * 0.6);
    let buttons = if is_upright {
        let (x, y) = (
            body.x + body.width + out - thick,
            placement.capture.y + placement.capture.height * 0.2,
        );
        [
            Block::new(x, y, thick, unit * 9.0),
            Block::new(x, y + unit * 11.0, thick, unit * 6.0),
        ]
    } else {
        let (x, y) = (
            placement.capture.x + placement.capture.width * 0.62,
            body.y - out,
        );
        [
            Block::new(x, y, unit * 9.0, thick),
            Block::new(x + unit * 11.0, y, unit * 6.0, thick),
        ]
    };
    for button in buttons {
        pen.fill(button, unit * 0.4, BUTTON);
    }
    slab(pen, body, unit * 5.4, unit * 0.35, PHONE);
    let (long, thin, gap) = (unit * 6.0, unit * 0.45, unit * 0.95);
    let speaker = if is_upright {
        Block::new(body.x + (body.width - long) / 2.0, body.y + gap, long, thin)
    } else {
        Block::new(
            body.x + gap,
            body.y + (body.height - long) / 2.0,
            thin,
            long,
        )
    };
    pen.fill(speaker, thin / 2.0, SPEAKER);
}
