use gtk::prelude::*;
use gtk::{graphene, gsk};

use crate::capture_frame::Placement;
use crate::frame_hand::{self, Dice};
use crate::frame_pen::{Block, Pen, Tone};

const WOOD: (Tone, Tone) = (Tone::new(169, 116, 74), Tone::new(120, 74, 40));
const CORK: Tone = Tone::new(207, 159, 104);
const CORK_GRAINS: [Tone; 2] = [Tone::new(168, 118, 66), Tone::new(230, 189, 139)];
const SHEET: Tone = Tone::new(255, 254, 250);
const SHEET_SHADE: Tone = Tone::new(0, 0, 0).faded(0.18);
const PIN_SHADE: Tone = Tone::new(0, 0, 0).faded(0.22);
const PIN_LIGHT: Tone = Tone::WHITE.faded(0.7);
const PINS: [Tone; 4] = [
    Tone::new(224, 72, 62),
    Tone::new(47, 127, 214),
    Tone::new(240, 180, 41),
    Tone::new(61, 163, 93),
];
const BOARD: Tone = Tone::new(44, 58, 55);
const CHALK: Tone = Tone::new(228, 227, 217);
const FAINT_CHALK: Tone = Tone::new(163, 168, 160);
const CHALK_DUST: Tone = Tone::WHITE.faded(0.07);
const LEDGE: Tone = Tone::new(138, 87, 48);
const WHITE_CHALK: Tone = Tone::new(251, 250, 244);
const YELLOW_CHALK: Tone = Tone::new(246, 198, 91);
const ERASER: Tone = Tone::new(185, 124, 74);
const ERASER_FELT: Tone = Tone::new(217, 214, 203);
const CARDBOARD: Tone = Tone::new(229, 189, 116);
const CARDBOARD_FOLD: Tone = Tone::new(201, 154, 76);
const BLUE_TAB: Tone = Tone::new(127, 183, 216);
const PINK_TAB: Tone = Tone::new(239, 154, 134);

pub const CORK_CORNERS: f32 = 1.4;
pub const BOARD_CORNERS: f32 = 1.8;
pub const LEDGE_CORNERS: f32 = 0.7;
pub const FOLDER_CORNERS: f32 = 1.4;

fn wooden(pen: &Pen, block: Block, radius: f32) {
    pen.snapshot.push_rounded_clip(&block.rounded(radius));
    pen.gradient(block, WOOD);
    pen.snapshot.pop();
}

pub fn cork_board(pen: &Pen, placement: &Placement) {
    let (unit, capture) = (placement.unit, placement.capture);
    wooden(pen, placement.card(), unit * CORK_CORNERS);
    pen.fill(capture.enlarged(unit * 7.8), unit * 0.3, CORK);
    for (tone, seed) in CORK_GRAINS.into_iter().zip([1, 2]) {
        for band in grains(capture, unit, seed) {
            pen.shape(&band, tone);
        }
    }
    let sheet = capture.enlarged(unit * 3.6);
    let shade = Block::new(
        sheet.x + unit * 0.4,
        sheet.y + unit * 0.7,
        sheet.width,
        sheet.height,
    );
    pen.fill(shade, unit * 0.2, SHEET_SHADE);
    pen.fill(sheet, unit * 0.2, SHEET);
    let holes = capture.enlarged(unit * 1.8);
    let (right, bottom) = (holes.x + holes.width, holes.y + holes.height);
    let corners = [
        (holes.x, holes.y),
        (right, holes.y),
        (holes.x, bottom),
        (right, bottom),
    ];
    for ((x, y), tone) in corners.into_iter().zip(PINS) {
        pen.dot(x + unit * 0.3, y + unit * 0.4, unit * 1.3, PIN_SHADE);
        pen.dot(x, y, unit * 1.3, tone);
        pen.dot(x - unit * 0.35, y - unit * 0.4, unit * 0.42, PIN_LIGHT);
    }
}

fn grains(capture: Block, unit: f32, seed: u32) -> [gsk::Path; 4] {
    let mut dice = Dice::new(seed);
    let area = capture.enlarged(unit * 7.2);
    let band = unit * 3.2;
    let (right, bottom) = (area.x + area.width - band, area.y + area.height - band);
    let across = frame_hand::spread(area.x, area.width, unit * 1.9);
    let down = frame_hand::spread(area.y, area.height, unit * 1.9);
    let mut scattered = |places: Vec<(f32, f32)>, (wide, high): (f32, f32)| {
        let path = gsk::PathBuilder::new();
        for (x, y) in places {
            let grain = graphene::Point::new(x + wide * dice.roll(), y + high * dice.roll());
            path.add_circle(&grain, unit * dice.between(0.18, 0.46));
        }
        path.to_path()
    };
    let row = |y: f32| across.iter().map(|x| (*x, y)).collect();
    let column = |x: f32| down.iter().map(|y| (x, *y)).collect();
    [
        scattered(row(area.y), (0.0, band)),
        scattered(row(bottom), (0.0, band)),
        scattered(column(area.x), (band, 0.0)),
        scattered(column(right), (band, 0.0)),
    ]
}

pub fn board(placement: &Placement) -> Block {
    placement.capture.enlarged(placement.unit * 8.0)
}

pub fn ledge(placement: &Placement) -> Block {
    let unit = placement.unit;
    let board = board(placement);
    Block::new(board.x, board.y + board.height, board.width, unit * 2.8)
}

pub fn chalkboard(pen: &Pen, placement: &Placement) {
    let (unit, capture) = (placement.unit, placement.capture);
    let below = capture.y + capture.height;
    wooden(pen, board(placement), unit * BOARD_CORNERS);
    pen.fill(capture.enlarged(unit * 5.6), unit * 0.6, BOARD);
    for (start, y) in [
        (0.08, capture.y - unit * 4.1),
        (0.55, capture.y - unit * 3.4),
        (0.3, below + unit * 3.6),
        (0.66, below + unit * 4.2),
    ] {
        let left = capture.x + capture.width * start;
        pen.lines(
            &[&[(left, y), (left + capture.width * 0.24, y - unit * 0.4)]],
            unit * 1.5,
            CHALK_DUST,
        );
    }
    let line = capture.enlarged(unit * 2.5);
    for side in frame_hand::outline(line, unit, 0.55, 77) {
        pen.trace(&side, unit * 0.25, FAINT_CHALK);
    }
    for side in frame_hand::outline(line, unit, 0.35, 8) {
        pen.trace(&side, unit * 0.55, CHALK);
    }
    pen.fill(ledge(placement), unit * LEDGE_CORNERS, LEDGE);
    let left = capture.x + capture.width * 0.12;
    let right = capture.x + capture.width - unit * 15.0;
    let lying = |x: f32, down: f32, width: f32, height: f32, radius: f32, tone: Tone| {
        pen.fill(
            Block::new(x, below + unit * down, unit * width, unit * height),
            unit * radius,
            tone,
        );
    };
    lying(left, 6.7, 9.0, 1.5, 0.7, WHITE_CHALK);
    lying(left + unit * 11.0, 6.7, 5.0, 1.5, 0.7, YELLOW_CHALK);
    lying(right, 5.6, 11.0, 1.4, 0.4, ERASER);
    lying(right, 6.8, 11.0, 1.4, 0.2, ERASER_FELT);
}

pub fn folder_front(placement: &Placement) -> Block {
    let (unit, capture) = (placement.unit, placement.capture);
    Block::new(
        capture.x - unit * 5.0,
        capture.y - unit * 5.5,
        capture.width + unit * 10.0,
        capture.height + unit * 10.5,
    )
}

pub fn folder(pen: &Pen, placement: &Placement) {
    let (unit, capture) = (placement.unit, placement.capture);
    let front = folder_front(placement);
    let radius = unit * FOLDER_CORNERS;
    let tab = (unit * 24.0).min(capture.width * 0.4);
    for (start, width, height, tone) in [(0.55, 0.75, 4.6, BLUE_TAB), (1.35, 0.6, 4.2, PINK_TAB)] {
        let left = front.x + tab * start;
        pen.shape(
            &slanted_tab(
                Block::new(
                    left,
                    front.y - unit * height,
                    tab * width + unit * 3.2,
                    unit * (height + 2.0),
                ),
                unit * 1.6,
            ),
            tone,
        );
    }
    pen.shape(&folder_tab(front, tab, unit), CARDBOARD);
    pen.fill(front, radius, CARDBOARD);
    let fold = front.y + unit * 1.3;
    pen.lines(
        &[&[
            (front.x + unit * 0.6, fold),
            (front.x + front.width - unit * 0.6, fold),
        ]],
        unit * 0.35,
        CARDBOARD_FOLD,
    );
    pen.fill(
        Block::new(
            front.x + unit * 2.6,
            front.y - unit * 3.7,
            tab * 0.55,
            unit * 2.6,
        ),
        unit * 0.4,
        SHEET,
    );
    let sheet = capture.enlarged(unit * 2.0);
    pen.fill(
        Block::new(
            sheet.x + unit * 0.3,
            sheet.y + unit * 0.6,
            sheet.width,
            sheet.height,
        ),
        unit * 0.2,
        SHEET_SHADE,
    );
    pen.fill(sheet, unit * 0.2, SHEET);
}

fn slanted_tab(block: Block, slant: f32) -> gsk::Path {
    let (right, bottom) = (block.x + block.width, block.y + block.height);
    crate::frame_pen::polygon(&[
        (block.x, bottom),
        (block.x + slant, block.y),
        (right - slant, block.y),
        (right, bottom),
    ])
}

fn folder_tab(front: Block, width: f32, unit: f32) -> gsk::Path {
    let top = front.y - unit * 5.4;
    let at = |across: f32, down: f32| (front.x + across, top + unit * down);
    let end = width * 0.72 + unit * 1.6;
    let tab = gsk::PathBuilder::new();
    tab.move_to(front.x, front.y + unit * 3.0);
    tab.line_to(front.x, top + unit * 1.6);
    let (corner, start) = (at(0.0, 0.0), at(unit * 1.6, 0.0));
    tab.quad_to(corner.0, corner.1, start.0, start.1);
    let (over, turn) = (at(end, 0.0), at(end + unit * 1.4, 0.0));
    tab.line_to(over.0, over.1);
    let slope = at(end + unit * 2.2, 1.5);
    tab.quad_to(turn.0, turn.1, slope.0, slope.1);
    tab.line_to(front.x + end + unit * 5.4, front.y + unit * 1.0);
    tab.line_to(front.x + end + unit * 5.4, front.y + unit * 3.0);
    tab.close();
    tab.to_path()
}
