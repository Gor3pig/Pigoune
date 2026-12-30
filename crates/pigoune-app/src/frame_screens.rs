use gtk::prelude::*;

use crate::capture_frame::Placement;
use crate::frame_pen::{Block, Pen, Tone, polygon};

const WOOD: (Tone, Tone) = (Tone::new(169, 116, 74), Tone::new(120, 74, 40));
const WOODEN_FOOT: Tone = Tone::new(85, 51, 28);
const IVORY: Tone = Tone::new(233, 220, 193);
const TUBE: Tone = Tone::new(27, 27, 30);
const ANTENNA: Tone = Tone::new(155, 160, 170);
const ANTENNA_TIP: Tone = Tone::new(228, 230, 235);
const ANTENNA_BASE: Tone = Tone::new(51, 52, 58);
const KNOB: Tone = Tone::new(58, 51, 48);
const KNOB_FACE: Tone = Tone::new(201, 180, 140);
const GRILLE: Tone = Tone::new(141, 119, 82);
const CONSOLE: Tone = Tone::new(240, 187, 69);
const CONSOLE_SCREEN: Tone = Tone::new(29, 30, 34);
const CONSOLE_KEY: Tone = Tone::new(44, 45, 51);
const CONSOLE_STICK: Tone = Tone::new(74, 76, 85);
const CONSOLE_SLOT: Tone = Tone::new(184, 137, 42);
const CONSOLE_BUTTONS: [(f32, f32, Tone); 4] = [
    (0.0, -3.1, Tone::new(239, 106, 90)),
    (3.1, 0.0, Tone::new(90, 169, 230)),
    (0.0, 3.1, Tone::new(123, 198, 126)),
    (-3.1, 0.0, Tone::new(141, 123, 224)),
];
const CASE: (Tone, Tone) = (Tone::new(52, 53, 59), Tone::new(23, 24, 28));
const CASE_LIGHT: Tone = Tone::WHITE.faded(0.25);
const CANVAS: Tone = Tone::new(253, 253, 251);
const CANVAS_EDGE: Tone = Tone::new(30, 31, 36);
const POLE: (Tone, Tone) = (Tone::new(238, 240, 243), Tone::new(163, 168, 177));
const TRIPOD: Tone = Tone::new(75, 78, 87);
const TRIPOD_END: Tone = Tone::new(37, 38, 43);

pub const CABINET_CORNERS: f32 = 4.5;
pub const CASE_CORNERS: f32 = 1.8;

fn polished(pen: &Pen, block: Block, radius: f32, tones: (Tone, Tone)) {
    pen.snapshot.push_rounded_clip(&block.rounded(radius));
    pen.gradient(block, tones);
    pen.snapshot.pop();
}

pub fn cabinet(placement: &Placement) -> Block {
    let (unit, capture) = (placement.unit, placement.capture);
    Block::new(
        capture.x - unit * 5.0,
        capture.y - unit * 5.0,
        capture.width + unit * 22.0,
        capture.height + unit * 10.0,
    )
}

pub fn television(pen: &Pen, placement: &Placement) {
    let (unit, capture) = (placement.unit, placement.capture);
    let cabinet = cabinet(placement);
    let middle = cabinet.x + cabinet.width / 2.0;
    let base = capture.y - unit * 6.0;
    for (x, y) in [(-13.0, -16.8), (11.0, -17.0)] {
        let tip = (middle + unit * x, capture.y + unit * y);
        pen.lines(&[&[(middle, base), tip]], unit * 0.7, ANTENNA);
        pen.dot(tip.0, tip.1, unit * 0.85, ANTENNA_TIP);
    }
    pen.fill(
        Block::new(
            middle - unit * 4.0,
            base - unit * 1.8,
            unit * 8.0,
            unit * 6.0,
        ),
        unit * 3.0,
        ANTENNA_BASE,
    );
    let floor = cabinet.y + cabinet.height;
    for (x, slant) in [
        (capture.x + unit * 2.0, -1.0),
        (capture.x + capture.width + unit * 10.0, 1.0),
    ] {
        let at = |across: f32, down: f32| (x + unit * across, floor + unit * down);
        pen.shape(
            &polygon(&[
                at(-1.6, -1.0),
                at(1.6, -1.0),
                at(slant * 1.8 + 0.7, 5.7),
                at(slant * 1.8 - 0.7, 5.7),
            ]),
            WOODEN_FOOT,
        );
    }
    polished(pen, cabinet, unit * CABINET_CORNERS, WOOD);
    pen.fill(capture.enlarged(unit * 3.0), unit * 6.0, IVORY);
    pen.fill(capture.enlarged(unit * 1.6), unit * 5.2, TUBE);
    television_controls(pen, placement);
}

fn television_controls(pen: &Pen, placement: &Placement) {
    let (unit, capture) = (placement.unit, placement.capture);
    let right = capture.x + capture.width;
    pen.fill(
        Block::new(
            right + unit * 4.6,
            capture.y - unit * 3.0,
            unit * 10.4,
            capture.height + unit * 6.0,
        ),
        unit * 2.4,
        IVORY,
    );
    let middle = right + unit * 9.8;
    for (down, turn) in [(4.2, -1.2), (13.2, 1.2)] {
        let y = capture.y + unit * down;
        pen.dot(middle, y, unit * 3.0, KNOB);
        pen.dot(middle, y, unit * 2.1, KNOB_FACE);
        pen.lines(
            &[&[(middle, y), (middle + unit * turn, y - unit * 1.4)]],
            unit * 0.55,
            KNOB,
        );
    }
    let mut slit = capture.y + capture.height - unit;
    for _ in 0..9 {
        pen.fill(
            Block::new(right + unit * 6.4, slit, unit * 6.8, unit * 0.8),
            unit * 0.4,
            GRILLE,
        );
        slit -= unit * 2.0;
    }
}

fn is_held_upright(placement: &Placement) -> bool {
    placement.around.bottom > placement.around.left
}

pub fn console_corners(placement: &Placement) -> f32 {
    placement.unit
        * if is_held_upright(placement) {
            5.0
        } else {
            10.0
        }
}

pub fn console(pen: &Pen, placement: &Placement) {
    let (unit, capture) = (placement.unit, placement.capture);
    let card = placement.card();
    pen.fill(card, console_corners(placement), CONSOLE);
    pen.fill(capture.enlarged(unit * 2.2), unit * 1.7, CONSOLE_SCREEN);
    let below = capture.y + capture.height;
    let key = |x: f32, y: f32, width: f32, height: f32| {
        pen.fill(
            Block::new(
                x - unit * width / 2.0,
                y - unit * height / 2.0,
                unit * width,
                unit * height,
            ),
            unit * 0.7,
            CONSOLE_KEY,
        );
    };
    let cross = |x: f32, y: f32| {
        key(x, y, 3.0, 8.8);
        key(x, y, 8.8, 3.0);
    };
    let buttons = |x: f32, y: f32| {
        for (across, down, tone) in CONSOLE_BUTTONS {
            pen.dot(x + unit * across, y + unit * down, unit * 1.5, tone);
        }
    };
    let slots = |x: f32, y: f32| {
        for across in [-2.4, 0.0, 2.4] {
            pen.fill(
                Block::new(x + unit * (across - 0.6), y, unit * 1.2, unit * 3.0),
                unit * 0.6,
                CONSOLE_SLOT,
            );
        }
    };
    if is_held_upright(placement) {
        let middle = capture.x + capture.width / 2.0;
        cross(capture.x + capture.width * 0.2, below + unit * 13.0);
        buttons(capture.x + capture.width * 0.8, below + unit * 13.0);
        key(middle - unit * 3.0, below + unit * 23.7, 4.0, 1.4);
        key(middle + unit * 3.0, below + unit * 23.7, 4.0, 1.4);
        slots(capture.x + capture.width - unit * 4.0, below + unit * 23.0);
        return;
    }
    let stick = |x: f32, y: f32| {
        pen.dot(x, y, unit * 3.4, CONSOLE_KEY);
        pen.dot(x, y, unit * 2.4, CONSOLE_STICK);
    };
    let left = capture.x - unit * 9.5;
    let right = capture.x + capture.width + unit * 9.5;
    stick(left, capture.y + capture.height * 0.24);
    cross(left, capture.y + capture.height * 0.6);
    key(left, below - unit * 1.5, 3.0, 1.1);
    buttons(right, capture.y + capture.height * 0.28);
    stick(right, capture.y + capture.height * 0.64);
    slots(right, below - unit * 3.0);
}

pub fn canvas(placement: &Placement) -> Block {
    let (unit, capture) = (placement.unit, placement.capture);
    Block::new(
        capture.x - unit * 2.4,
        capture.y - unit * 4.0,
        capture.width + unit * 4.8,
        capture.height + unit * 7.0,
    )
}

pub fn case(placement: &Placement) -> Block {
    let (unit, capture) = (placement.unit, placement.capture);
    Block::new(
        capture.x - unit * 3.0,
        capture.y - unit * 6.8,
        capture.width + unit * 6.0,
        unit * 4.0,
    )
}

pub fn projection_screen(pen: &Pen, placement: &Placement) {
    let (unit, capture) = (placement.unit, placement.capture);
    let below = capture.y + capture.height;
    let middle = capture.x + capture.width / 2.0;
    let reach = (capture.width * 0.36).min(unit * 24.0);
    let hub = (middle, below + unit * 13.0);
    let floor = below + unit * 23.8;
    for x in [middle - reach, middle + reach] {
        pen.lines(&[&[hub, (x, floor)]], unit * 1.3, TRIPOD);
    }
    polished(
        pen,
        Block::new(
            middle - unit * 0.9,
            below + unit * 2.0,
            unit * 1.8,
            unit * 21.8,
        ),
        unit * 0.8,
        POLE,
    );
    pen.fill(
        Block::new(
            middle - unit * 1.7,
            below + unit * 11.5,
            unit * 3.4,
            unit * 3.0,
        ),
        unit * 0.7,
        TRIPOD,
    );
    for x in [middle - reach, middle, middle + reach] {
        pen.fill(
            Block::new(x - unit * 1.4, floor - unit * 0.4, unit * 2.8, unit * 1.3),
            unit * 0.6,
            TRIPOD_END,
        );
    }
    pen.fill(canvas(placement), 0.0, CANVAS);
    pen.fill(capture.enlarged(unit), 0.0, CANVAS_EDGE);
    let case = case(placement);
    polished(pen, case, unit * CASE_CORNERS, CASE);
    pen.fill(
        Block::new(
            case.x + unit * 1.6,
            case.y + unit * 0.7,
            case.width - unit * 3.2,
            unit * 0.6,
        ),
        unit * 0.3,
        CASE_LIGHT,
    );
    let rail = Block::new(case.x, below + unit * 2.6, case.width, unit * 1.9);
    polished(pen, rail, unit * 0.9, CASE);
}
