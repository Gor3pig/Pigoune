use gtk::{graphene, gsk};

use crate::capture_frame::Placement;
use crate::frame_pen::{Block, Pen, Tone};

const PANE: Tone = Tone::WHITE.faded(0.3);
const PANE_EDGE: Tone = Tone::WHITE.faded(0.65);
const NEAR_CARD: Tone = Tone::WHITE.faded(0.6);
const FAR_CARD: Tone = Tone::WHITE.faded(0.32);
const NEON_PANEL: Tone = Tone::new(26, 20, 38);
const NEON_EDGE: Tone = Tone::new(58, 45, 82);
const NEON_CLIP: Tone = Tone::new(75, 63, 99);
const PINK_TUBE: Tone = Tone::new(255, 79, 163);
const BLUE_TUBE: Tone = Tone::new(53, 214, 240);
const COMIC_INK: Tone = Tone::new(17, 17, 17);
const COMIC_DOT: Tone = Tone::new(226, 59, 52);

const DOT_STEP: f32 = 1.35;
const MOST_DOTS: f32 = 1200.0;
const DOT_ROWS: [(f32, bool); 4] = [(0.0, false), (1.0, true), (2.0, false), (3.0, true)];

pub const NEON_CORNERS: f32 = 3.0;

pub fn glass(pen: &Pen, placement: &Placement) {
    let unit = placement.unit;
    let reach = unit * 2.7;
    let pane = placement.capture.enlarged(reach);
    pen.fill(pane, placement.radius + reach, PANE);
    pen.border(pane, placement.radius + reach, unit * 0.22, PANE_EDGE);
}

pub fn outer_outline(pen: &Pen, placement: &Placement) {
    let reach = placement.unit * 3.4;
    pen.border(
        placement.capture.enlarged(reach),
        placement.radius + reach,
        placement.unit * 0.8,
        Tone::WHITE,
    );
}

pub fn inner_outline(pen: &Pen, placement: &Placement) {
    let width = placement.unit * 0.8;
    pen.border(
        placement.capture.enlarged(width),
        placement.radius + width,
        width,
        Tone::WHITE,
    );
}

pub fn stack(pen: &Pen, placement: &Placement) {
    let (unit, capture) = (placement.unit, placement.capture);
    for (inset, rise, tone) in [(8.0, 5.6, FAR_CARD), (4.0, 2.9, NEAR_CARD)] {
        pen.fill(
            Block::new(
                capture.x + unit * inset,
                capture.y - unit * rise,
                capture.width - unit * inset * 2.0,
                capture.height / 2.0,
            ),
            placement.radius,
            tone,
        );
    }
}

pub fn viewfinder(pen: &Pen, placement: &Placement) {
    let unit = placement.unit;
    let around = placement.capture.enlarged(unit * 2.8);
    let arm = unit * 8.0;
    let (left, top) = (around.x, around.y);
    let (right, bottom) = (left + around.width, top + around.height);
    pen.lines(
        &[
            &[(left, top + arm), (left, top), (left + arm, top)],
            &[(right - arm, top), (right, top), (right, top + arm)],
            &[
                (right, bottom - arm),
                (right, bottom),
                (right - arm, bottom),
            ],
            &[(left + arm, bottom), (left, bottom), (left, bottom - arm)],
        ],
        unit * 0.9,
        Tone::WHITE,
    );
}

pub fn neon(pen: &Pen, placement: &Placement) {
    let (unit, capture) = (placement.unit, placement.capture);
    let panel = placement.card();
    pen.fill(panel, unit * NEON_CORNERS, NEON_PANEL);
    pen.border(
        panel.enlarged(unit * -0.25),
        unit * (NEON_CORNERS - 0.25),
        unit * 0.35,
        NEON_EDGE,
    );
    tube(pen, capture.enlarged(unit * 5.2), unit, 3.0, PINK_TUBE);
    tube(pen, capture.enlarged(unit * 2.5), unit, 1.8, BLUE_TUBE);
    for x in [0.22, 0.78] {
        let left = capture.x + capture.width * x - unit * 0.8;
        for y in [
            capture.y - unit * 6.4,
            capture.y + capture.height + unit * 1.4,
        ] {
            pen.fill(
                Block::new(left, y, unit * 1.6, unit * 5.0),
                unit * 0.5,
                NEON_CLIP,
            );
        }
    }
}

fn tube(pen: &Pen, path: Block, unit: f32, radius: f32, tone: Tone) {
    let halo = tone.faded(0.09);
    let mut width = 3.8;
    while width > 1.1 {
        ring(pen, path, unit, radius, width, halo);
        width -= 0.3;
    }
    ring(pen, path, unit, radius, 1.1, tone.faded(0.75));
    ring(pen, path, unit, radius, 0.5, Tone::WHITE);
}

fn ring(pen: &Pen, path: Block, unit: f32, radius: f32, width: f32, tone: Tone) {
    let half = width / 2.0;
    pen.border(
        path.enlarged(unit * half),
        unit * (radius + half),
        unit * width,
        tone,
    );
}

pub fn comic_box(placement: &Placement) -> Block {
    placement.capture.enlarged(placement.unit * 2.6)
}

pub fn comic(pen: &Pen, placement: &Placement) {
    let (unit, capture) = (placement.unit, placement.capture);
    let ink = comic_box(placement);
    for dots in halftone(ink, unit) {
        pen.shape(&dots, COMIC_DOT);
    }
    pen.fill(ink, unit * 0.4, COMIC_INK);
    pen.fill(capture.enlarged(unit * 1.4), 0.0, Tone::WHITE);
    pen.fill(capture.enlarged(unit * 0.45), 0.0, COMIC_INK);
}

fn halftone(ink: Block, unit: f32) -> [gsk::Path; 2] {
    let near = unit * DOT_STEP;
    let origin = (
        ink.x + ink.width + unit * 0.4,
        ink.y + ink.height + unit * 0.4,
    );
    let start = unit * 5.0;
    let (below, beside) = (gsk::PathBuilder::new(), gsk::PathBuilder::new());
    let dot = |path: &gsk::PathBuilder, x: f32, y: f32, row: f32| {
        let middle = graphene::Point::new(origin.0 + x, origin.1 + y);
        path.add_circle(&middle, unit * (0.86 - row * 0.16));
    };
    for (row, is_shifted) in DOT_ROWS {
        let away = row * near;
        for along in dots_before(ink.width - start, near, is_shifted) {
            dot(&below, -along, away, row);
        }
        for along in dots_before(ink.height - start, near, is_shifted) {
            dot(&beside, away, -along, row);
        }
        for (column, is_other_shifted) in DOT_ROWS {
            if is_shifted == is_other_shifted {
                dot(&below, column * near, away, row.max(column));
            }
        }
    }
    [below.to_path(), beside.to_path()]
}

fn dots_before(length: f32, near: f32, is_shifted: bool) -> Vec<f32> {
    let step = near.max(length / MOST_DOTS);
    let mut along = if is_shifted { step } else { step * 2.0 };
    let mut places = Vec::new();
    while along < length {
        places.push(along);
        along += step * 2.0;
    }
    places
}
