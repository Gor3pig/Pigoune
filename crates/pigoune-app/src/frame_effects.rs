use crate::capture_frame::Placement;
use crate::frame_pen::{Block, Pen, Tone};

const PANE: Tone = Tone::WHITE.faded(0.3);
const PANE_EDGE: Tone = Tone::WHITE.faded(0.65);
const NEAR_CARD: Tone = Tone::WHITE.faded(0.6);
const FAR_CARD: Tone = Tone::WHITE.faded(0.32);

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
