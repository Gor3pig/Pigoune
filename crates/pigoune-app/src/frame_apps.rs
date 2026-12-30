use gtk::prelude::*;
use gtk::{graphene, gsk};

use crate::capture_frame::Placement;
use crate::frame_hand;
use crate::frame_pen::{Block, Pen, Tone, polygon};

const CODE: Tone = Tone::new(32, 36, 47);
const CODE_TABS: Tone = Tone::new(42, 47, 60);
const CODE_TAB: Tone = Tone::new(58, 65, 82);
const CODE_ACCENT: Tone = Tone::new(122, 162, 255);
const CODE_ORANGE: Tone = Tone::new(242, 166, 90);
const CODE_GREEN: Tone = Tone::new(139, 212, 156);
const CODE_TITLE: Tone = Tone::new(228, 232, 242);
const CODE_OTHER: Tone = Tone::new(115, 124, 146);
const CODE_STATUS: Tone = Tone::new(70, 100, 200);
const CODE_LIGHTS: [Tone; 3] = [
    Tone::new(255, 107, 97),
    Tone::new(249, 190, 75),
    Tone::new(87, 198, 92),
];
const PLAYER: Tone = Tone::new(23, 24, 29);
const PLAYER_TRACK: Tone = Tone::new(85, 88, 99);
const PLAYER_PLAYED: Tone = Tone::new(255, 176, 46);
const PLAYER_SIGN: Tone = Tone::new(201, 204, 214);
const PLAYER_TIME: Tone = Tone::new(138, 142, 155);
const SKETCH_PAPER: Tone = Tone::new(255, 253, 246);
const SKETCH_INK: Tone = Tone::new(35, 36, 43);
const SKETCH_LIGHTS: [Tone; 3] = [
    Tone::new(255, 139, 123),
    Tone::new(255, 209, 102),
    Tone::new(143, 214, 148),
];

pub const CODE_CORNERS: f32 = 1.7;
pub const SKETCH_CORNERS: f32 = 3.0;

pub fn code_editor(pen: &Pen, placement: &Placement) {
    let (unit, capture) = (placement.unit, placement.capture);
    let card = placement.card();
    let clip = card.rounded(unit * CODE_CORNERS);
    pen.snapshot.push_rounded_clip(&clip);
    pen.fill(card, 0.0, CODE);
    let below = capture.y + capture.height;
    let status = Block::new(card.x, below, card.width, placement.around.bottom);
    pen.fill(status, 0.0, CODE_STATUS);
    let label = |x: f32| Block::new(x, below + unit * 1.1, unit * 7.0, unit * 0.8);
    for x in [card.x + unit * 2.0, card.x + card.width - unit * 9.0] {
        pen.fill(label(x), unit * 0.4, CODE_TITLE);
    }
    code_tabs(pen, placement);
    pen.snapshot.pop();
    let mut light = card.x + unit * 1.9;
    for tone in CODE_LIGHTS {
        pen.dot(light, card.y + unit * 1.8, unit * 0.68, tone);
        light += unit * 2.1;
    }
    code_tools(pen, (card.x + unit * 2.2, capture.y + unit * 2.2), unit);
}

fn code_tabs(pen: &Pen, placement: &Placement) {
    let (unit, capture) = (placement.unit, placement.capture);
    let top = capture.y - unit * 4.4;
    let height = unit * 4.4;
    pen.fill(
        Block::new(capture.x, top, capture.width, height),
        0.0,
        CODE_TABS,
    );
    let first = Block::new(capture.x, top, unit * 19.0, height);
    pen.fill(first, 0.0, CODE_TAB);
    pen.fill(
        Block::new(first.x, top, first.width, unit * 0.45),
        0.0,
        CODE_ACCENT,
    );
    for (start, width, sign, title) in [
        (0.0, 9.0, CODE_ACCENT, CODE_TITLE),
        (19.6, 7.0, CODE_ORANGE, CODE_OTHER),
        (35.0, 8.0, CODE_GREEN, CODE_OTHER),
    ] {
        let left = capture.x + unit * start;
        pen.dot(left + unit * 2.4, top + unit * 2.3, unit * 0.75, sign);
        pen.fill(
            Block::new(
                left + unit * 4.2,
                top + unit * 1.85,
                unit * width,
                unit * 0.9,
            ),
            unit * 0.45,
            title,
        );
    }
}

fn code_tools(pen: &Pen, (left, top): (f32, f32), unit: f32) {
    let thin = unit * 0.45;
    let at = |x: f32, y: f32| (left + unit * x, top + unit * y);
    let page = at(0.0, 0.0);
    pen.border(
        Block::new(page.0, page.1, unit * 2.8, unit * 3.5),
        unit * 0.5,
        thin,
        CODE_TITLE,
    );
    let lens = at(-0.2, 5.8);
    pen.border(
        Block::new(lens.0, lens.1, unit * 2.8, unit * 2.8),
        unit * 1.4,
        thin,
        CODE_OTHER,
    );
    pen.lines(
        &[
            &[at(2.3, 8.3), at(3.5, 9.5)],
            &[at(0.4, 12.0), at(0.4, 15.4)],
            &[at(2.8, 12.9), at(2.4, 14.0), at(0.4, 14.6)],
        ],
        thin,
        CODE_OTHER,
    );
    let branch = at(2.8, 12.7);
    pen.dot(branch.0, branch.1, unit * 0.7, CODE_OTHER);
    for (x, y) in [(0.0, 18.0), (2.0, 18.0), (0.0, 20.0), (2.0, 20.0)] {
        let square = at(x, y);
        pen.fill(
            Block::new(square.0, square.1, unit * 1.4, unit * 1.4),
            unit * 0.2,
            CODE_OTHER,
        );
    }
}

pub fn video_player(pen: &Pen, placement: &Placement) {
    let (unit, capture) = (placement.unit, placement.capture);
    let card = placement.card();
    let below = capture.y + capture.height;
    let top = below.floor();
    pen.snapshot
        .push_rounded_clip(&card.rounded(placement.top_radius));
    pen.fill(
        Block::new(card.x, top, card.width, card.y + card.height - top),
        0.0,
        PLAYER,
    );
    pen.snapshot.pop();
    let inset = (unit * 2.4).max(placement.top_radius * 0.6);
    let track = Block::new(
        card.x + inset,
        below + unit * 2.1,
        card.width - inset * 2.0,
        unit * 0.8,
    );
    let played = track.width * 0.42;
    pen.fill(track, unit * 0.4, PLAYER_TRACK);
    pen.fill(
        Block::new(track.x, track.y, played, track.height),
        unit * 0.4,
        PLAYER_PLAYED,
    );
    pen.dot(
        track.x + played,
        track.y + unit * 0.4,
        unit * 1.05,
        Tone::WHITE,
    );
    player_buttons(pen, (track.x + unit * 0.4, below + unit * 6.1), unit);
    player_corners(
        pen,
        (track.x + track.width - unit * 3.6, below + unit * 4.7),
        unit,
    );
}

fn player_buttons(pen: &Pen, (left, middle): (f32, f32), unit: f32) {
    let at = |x: f32, y: f32| (left + unit * x, middle + unit * y);
    let play = [at(0.0, -1.6), at(2.8, 0.0), at(0.0, 1.6)];
    pen.shape(&polygon(&play), Tone::WHITE);
    let next = [at(5.6, -1.4), at(7.9, 0.0), at(5.6, 1.4)];
    pen.shape(&polygon(&next), PLAYER_SIGN);
    let end = at(8.0, -1.4);
    pen.fill(
        Block::new(end.0, end.1, unit * 0.6, unit * 2.8),
        0.0,
        PLAYER_SIGN,
    );
    let speaker = [
        at(11.6, -0.8),
        at(12.6, -0.8),
        at(14.0, -2.0),
        at(14.0, 2.0),
        at(12.6, 0.8),
        at(11.6, 0.8),
    ];
    pen.shape(&polygon(&speaker), PLAYER_SIGN);
    let sound = gsk::PathBuilder::new();
    let (from, over, to) = (at(15.0, -1.1), at(16.3, 0.0), at(15.0, 1.1));
    sound.move_to(from.0, from.1);
    sound.quad_to(over.0, over.1, to.0, to.1);
    pen.trace(&sound.to_path(), unit * 0.5, PLAYER_SIGN);
    let time = at(18.2, -0.45);
    pen.fill(
        Block::new(time.0, time.1, unit * 8.0, unit * 0.9),
        unit * 0.45,
        PLAYER_TIME,
    );
}

fn player_corners(pen: &Pen, (left, top): (f32, f32), unit: f32) {
    let at = |x: f32, y: f32| (left + unit * x, top + unit * y);
    pen.lines(
        &[
            &[at(1.0, 0.0), at(0.0, 0.0), at(0.0, 0.9)],
            &[at(2.2, 0.0), at(3.2, 0.0), at(3.2, 0.9)],
            &[at(0.0, 1.9), at(0.0, 2.8), at(1.0, 2.8)],
            &[at(3.2, 1.9), at(3.2, 2.8), at(2.2, 2.8)],
        ],
        unit * 0.5,
        Tone::WHITE,
    );
}

pub fn sketched_sheet(placement: &Placement) -> Block {
    placement.card().enlarged(placement.unit * -0.9)
}

pub fn sketched_window(pen: &Pen, placement: &Placement) {
    let unit = placement.unit;
    let sheet = sketched_sheet(placement);
    pen.fill(sheet, unit * SKETCH_CORNERS, SKETCH_PAPER);
    for side in frame_hand::outline(sheet, unit, 0.3, 3) {
        pen.trace(&side, unit * 0.6, SKETCH_INK);
    }
    for side in frame_hand::outline(sheet, unit, 0.6, 41) {
        pen.trace(&side, unit * 0.28, SKETCH_INK);
    }
    let bar = placement.capture.y - unit * 1.2;
    pen.trace(
        &frame_hand::line(
            (sheet.x + unit * 0.3, sheet.x + sheet.width - unit * 0.3),
            bar,
            unit,
            0.3,
            7,
        ),
        unit * 0.45,
        SKETCH_INK,
    );
    let middle = f32::midpoint(sheet.y, bar);
    let mut light = placement.capture.x + unit * 1.4;
    for tone in SKETCH_LIGHTS {
        pen.dot(light, middle, unit * 1.05, tone);
        let around = gsk::PathBuilder::new();
        around.add_circle(
            &graphene::Point::new(light + unit * 0.12, middle - unit * 0.1),
            unit * 1.1,
        );
        pen.trace(&around.to_path(), unit * 0.35, SKETCH_INK);
        light += unit * 3.1;
    }
    let right = placement.capture.x + placement.capture.width;
    pen.trace(
        &frame_hand::wave((right - unit * 15.0, middle), unit * 13.6, unit * 0.75),
        unit * 0.4,
        SKETCH_INK,
    );
}
