use gtk::prelude::*;
use gtk::{graphene, gsk};

use crate::capture_frame::Placement;
use crate::frame_pen::{Block, Pen, Tone};

const PAPER: Tone = Tone::new(253, 252, 247);
const NOTEBOOK: Tone = Tone::new(253, 253, 251);
const FINE_LINE: Tone = Tone::new(0, 0, 0).faded(0.13);
const TAPE: Tone = Tone::new(246, 227, 161).faded(0.86);
const TAPE_END: Tone = Tone::WHITE.faded(0.4);
const WOOD: (Tone, Tone) = (Tone::new(154, 106, 66), Tone::new(110, 69, 38));
const MAT: Tone = Tone::new(251, 249, 244);
const MAT_SHADE: Tone = Tone::new(0, 0, 0).faded(0.19);
const MAT_EDGE: Tone = Tone::new(228, 223, 211);
const HOLE: Tone = Tone::new(85, 88, 95);
const RING: Tone = Tone::new(138, 142, 151);
const FILM: Tone = Tone::new(26, 23, 21);
const PERFORATION: Tone = Tone::new(241, 237, 228);
const FEWEST_MARKS: f32 = 6.0;
const MOST_MARKS: f32 = 400.0;

fn marks(length: f32, spacing: f32) -> (usize, f32) {
    let count = (length / spacing.max(f32::MIN_POSITIVE))
        .round()
        .clamp(FEWEST_MARKS, MOST_MARKS);
    (whole(count), length / count)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a number of marks between six and four hundred"
)]
fn whole(count: f32) -> usize {
    count as usize
}

fn along(start: f32, length: f32, spacing: f32) -> Vec<f32> {
    let (count, step) = marks(length, spacing);
    let mut middle = start + step / 2.0;
    let mut middles = Vec::with_capacity(count);
    for _ in 0..count {
        middles.push(middle);
        middle += step;
    }
    middles
}

pub fn instant_photo(pen: &Pen, placement: &Placement) {
    let unit = placement.unit;
    pen.fill(placement.card(), unit * 0.6, PAPER);
    pen.fill(placement.capture.enlarged(unit * 0.2), 0.0, FINE_LINE);
}

pub fn sheet(placement: &Placement) -> Block {
    placement.capture.enlarged(placement.unit * 1.8)
}

pub fn taped_paper(pen: &Pen, placement: &Placement) {
    let unit = placement.unit;
    let sheet = sheet(placement);
    pen.fill(sheet, unit * 0.2, Tone::WHITE);
    let (long, wide) = (unit * 11.0, unit * 3.8);
    for (x, angle) in [(sheet.x, -45.0), (sheet.x + sheet.width, 45.0)] {
        pen.snapshot.save();
        pen.snapshot.translate(&graphene::Point::new(x, sheet.y));
        pen.snapshot.rotate(angle);
        let strip = Block::new(-long / 2.0, -wide / 2.0, long, wide);
        pen.fill(strip, 0.0, TAPE);
        let end = unit * 0.5;
        for left in [strip.x, strip.x + strip.width - end] {
            pen.fill(Block::new(left, strip.y, end, wide), 0.0, TAPE_END);
        }
        pen.snapshot.restore();
    }
}

pub fn painting(pen: &Pen, placement: &Placement) {
    let (unit, capture) = (placement.unit, placement.capture);
    let card = placement.card();
    pen.snapshot.push_rounded_clip(&card.rounded(unit * 0.4));
    pen.gradient(card, WOOD);
    pen.snapshot.pop();
    let mat = capture.enlarged(unit * 6.0);
    pen.fill(mat, 0.0, MAT);
    let shade = unit * 0.5;
    pen.fill(Block::new(mat.x, mat.y, mat.width, shade), 0.0, MAT_SHADE);
    pen.fill(
        Block::new(mat.x, mat.y + shade, shade, mat.height - shade),
        0.0,
        MAT_SHADE,
    );
    pen.fill(capture.enlarged(shade), 0.0, MAT_EDGE);
}

pub fn page(placement: &Placement) -> Block {
    let (unit, capture) = (placement.unit, placement.capture);
    Block::new(
        capture.x - unit * 2.0,
        capture.y - unit * 6.4,
        capture.width + unit * 4.0,
        capture.height + unit * 8.4,
    )
}

pub fn notebook(pen: &Pen, placement: &Placement) {
    let unit = placement.unit;
    let page = page(placement);
    pen.fill(page, unit * 0.9, NOTEBOOK);
    let hole = page.y + unit * 2.6;
    let rings = gsk::PathBuilder::new();
    for x in along(placement.capture.x, placement.capture.width, unit * 6.0) {
        pen.dot(x, hole, unit * 0.75, HOLE);
        let at = |across: f32, down: f32| (x + unit * across, hole + unit * down);
        let curve = |one: (f32, f32), two: (f32, f32), end: (f32, f32)| {
            rings.cubic_to(one.0, one.1, two.0, two.1, end.0, end.1);
        };
        rings.move_to(x, hole);
        curve(at(-1.6, -1.2), at(-1.4, -4.0), at(0.0, -4.0));
        curve(at(1.4, -4.0), at(1.2, -2.4), at(0.6, -1.6));
    }
    pen.trace(&rings.to_path(), unit * 0.5, RING);
}

pub fn film(pen: &Pen, placement: &Placement) {
    let (unit, capture) = (placement.unit, placement.capture);
    let card = placement.card();
    pen.fill(card, unit * 0.4, FILM);
    let (wide, high) = (unit * 3.2, unit * 2.6);
    let gap = (placement.around.top - high) / 2.0;
    for x in along(capture.x, capture.width, unit * 6.2) {
        for y in [card.y + gap, capture.y + capture.height + gap] {
            pen.fill(
                Block::new(x - wide / 2.0, y, wide, high),
                unit * 0.7,
                PERFORATION,
            );
        }
    }
}

pub fn stamp(pen: &Pen, placement: &Placement) {
    let card = placement.card();
    let spacing = placement.unit * 3.4;
    let bite = placement.unit * 1.05;
    let (right, bottom) = (card.x + card.width, card.y + card.height);
    let across = along(card.x, card.width, spacing);
    let down = along(card.y, card.height, spacing);
    let edge = gsk::PathBuilder::new();
    let bitten = |from: (f32, f32), to: (f32, f32)| {
        edge.line_to(from.0, from.1);
        edge.svg_arc_to(bite, bite, 0.0, false, false, to.0, to.1);
    };
    edge.move_to(card.x, card.y);
    for x in &across {
        bitten((x - bite, card.y), (x + bite, card.y));
    }
    edge.line_to(right, card.y);
    for y in &down {
        bitten((right, y - bite), (right, y + bite));
    }
    edge.line_to(right, bottom);
    for x in across.iter().rev() {
        bitten((x + bite, bottom), (x - bite, bottom));
    }
    edge.line_to(card.x, bottom);
    for y in down.iter().rev() {
        bitten((card.x, y + bite), (card.x, y - bite));
    }
    edge.close();
    pen.shape(&edge.to_path(), PAPER);
}
