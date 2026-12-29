use gtk::prelude::*;

use crate::capture_frame::Placement;
use crate::frame_pen::{Block, Pen, Tone};

const BAR: Tone = Tone::new(222, 222, 223);
const DOT: Tone = Tone::new(154, 154, 162);
const NIGHT_BAR: Tone = Tone::new(42, 42, 47);
const NIGHT_DOT: Tone = Tone::new(116, 116, 126);
const NIGHT_ADDRESS: Tone = Tone::new(70, 70, 78);
const NIGHT_EDGE: Tone = Tone::WHITE.faded(0.16);
const GNOME_BAR: Tone = Tone::new(250, 250, 251);
const GNOME_BUTTON: Tone = Tone::new(230, 230, 233);
const GNOME_SIGN: Tone = Tone::new(61, 61, 67);
const GNOME_TITLE: Tone = Tone::new(85, 85, 92);
const GNOME_LINE: Tone = Tone::new(0, 0, 0).faded(0.13);
const TABS: Tone = Tone::new(204, 211, 222);
const TAB_SIGN: Tone = Tone::new(232, 116, 92);
const TAB_TITLE: Tone = Tone::new(107, 114, 128);
const TAB_OTHER: Tone = Tone::new(139, 148, 163);
const TAB_ADDRESS: Tone = Tone::new(237, 240, 244);
const SHELL: Tone = Tone::new(21, 23, 27);
const SHELL_PROMPT: Tone = Tone::new(87, 227, 137);
const SHELL_CLOSE: Tone = Tone::new(224, 100, 92);
const SHELL_BUTTON: Tone = Tone::new(74, 78, 87);
const OLD_FACE: Tone = Tone::new(201, 201, 201);
const OLD_LIGHT: Tone = Tone::WHITE;
const OLD_SHADE: Tone = Tone::new(110, 110, 110);
const OLD_BAR: Tone = Tone::new(27, 58, 140);
const OLD_SIGN: Tone = Tone::new(255, 215, 94);
const OLD_INK: Tone = Tone::new(34, 34, 34);

const PADDING_SHARE: f32 = 24.0 / 70.0;
const DOT_SHARE: f32 = 21.0 / 70.0;
const GAP_SHARE: f32 = 13.0 / 70.0;
const ADDRESS_MARGIN_SHARE: f32 = 110.0 / 70.0;
const ADDRESS_HEIGHT_SHARE: f32 = 44.0 / 70.0;
const ADDRESS_RADIUS_SHARE: f32 = 14.0 / 70.0;

pub struct Look {
    bar: Tone,
    dot: Tone,
    address: Tone,
    edge: Option<Tone>,
}

pub const DAY: Look = Look {
    bar: BAR,
    dot: DOT,
    address: Tone::WHITE,
    edge: None,
};

pub const NIGHT: Look = Look {
    bar: NIGHT_BAR,
    dot: NIGHT_DOT,
    address: NIGHT_ADDRESS,
    edge: Some(NIGHT_EDGE),
};

fn title_bar(pen: &Pen, placement: &Placement, tone: Tone) -> Block {
    let card = placement.card();
    let bottom = (card.y + placement.around.top).ceil();
    let bar = Block::new(card.x, card.y, card.width, bottom - card.y);
    fill_inside_the_card(pen, placement, bar, tone);
    bar
}

fn fill_inside_the_card(pen: &Pen, placement: &Placement, area: Block, tone: Tone) {
    pen.snapshot
        .push_rounded_clip(&placement.card().rounded(placement.radius));
    pen.fill(area, 0.0, tone);
    pen.snapshot.pop();
}

pub fn window(pen: &Pen, placement: &Placement, look: &Look, has_an_address: bool) {
    let area = title_bar(pen, placement, look.bar);
    let bar = placement.around.top;
    let dot = bar * DOT_SHARE;
    let mut left = area.x + (bar * PADDING_SHARE).max(placement.radius / 2.0);
    for _ in 0..3 {
        pen.fill(
            Block::new(left, area.y + (bar - dot) / 2.0, dot, dot),
            dot / 2.0,
            look.dot,
        );
        left += dot + bar * GAP_SHARE;
    }
    if has_an_address {
        let start = left + bar * ADDRESS_MARGIN_SHARE;
        let end = area.x + area.width - bar * (PADDING_SHARE + ADDRESS_MARGIN_SHARE);
        let height = bar * ADDRESS_HEIGHT_SHARE;
        pen.fill(
            Block::new(start, area.y + (bar - height) / 2.0, end - start, height),
            bar * ADDRESS_RADIUS_SHARE,
            look.address,
        );
    }
    if let Some(edge) = look.edge {
        let width = placement.unit * 0.14;
        pen.border(
            placement.card().enlarged(width),
            placement.radius + width,
            width,
            edge,
        );
    }
}

pub fn gnome(pen: &Pen, placement: &Placement) {
    let area = title_bar(pen, placement, GNOME_BAR);
    let bar = placement.around.top;
    let line = placement.unit * 0.1;
    pen.fill(
        Block::new(area.x, area.y + area.height - line, area.width, line),
        0.0,
        GNOME_LINE,
    );
    let inset = (bar * 0.25).max(placement.radius / 2.0);
    let middle = area.y + bar / 2.0;
    let (left, right) = (area.x + inset, area.x + area.width - inset);
    let button = bar * 0.6;
    pen.fill(
        Block::new(left, middle - button / 2.0, button, button),
        bar * 0.16,
        GNOME_BUTTON,
    );
    let (sign, stroke) = (bar * 0.13, bar * 0.045);
    let plus = left + button / 2.0;
    pen.lines(
        &[
            &[(plus - sign, middle), (plus + sign, middle)],
            &[(plus, middle - sign), (plus, middle + sign)],
        ],
        stroke,
        GNOME_SIGN,
    );
    pen.fill(
        Block::new(
            area.x + area.width / 2.0 - bar * 1.3,
            middle - bar * 0.09,
            bar * 2.6,
            bar * 0.18,
        ),
        bar * 0.09,
        GNOME_TITLE,
    );
    let close = right - bar * 0.25;
    for step in [-1.0, 0.0, 1.0] {
        pen.dot(
            close - bar * 1.1,
            middle + step * bar * 0.16,
            stroke,
            GNOME_SIGN,
        );
    }
    pen.dot(close, middle, bar * 0.25, GNOME_BUTTON);
    cross(pen, (close, middle), bar * 0.09, stroke, GNOME_SIGN);
}

fn cross(pen: &Pen, (x, y): (f32, f32), reach: f32, width: f32, tone: Tone) {
    pen.lines(
        &[
            &[(x - reach, y - reach), (x + reach, y + reach)],
            &[(x + reach, y - reach), (x - reach, y + reach)],
        ],
        width,
        tone,
    );
}

pub fn tabs(pen: &Pen, placement: &Placement) {
    let unit = placement.unit;
    let area = title_bar(pen, placement, TABS);
    let address = placement.around.top * 4.8 / 9.2;
    let below = area.y + area.height - address;
    let tab = (area.width * 0.3).min(unit * 24.0);
    let left = area.x + (unit * 1.4).max(placement.radius);
    let top = area.y + unit * 0.8;
    pen.fill(Block::new(left, top, tab, below - top), unit, Tone::WHITE);
    pen.fill(
        Block::new(left, top + unit, tab, below - top - unit),
        0.0,
        Tone::WHITE,
    );
    let title = (area.y + below + unit * 0.8) / 2.0;
    pen.dot(left + unit * 2.0, title, unit * 0.8, TAB_SIGN);
    let label = |start: f32, width: f32| Block::new(start, title - unit * 0.35, width, unit * 0.7);
    pen.fill(label(left + unit * 3.6, tab * 0.5), unit * 0.35, TAB_TITLE);
    pen.fill(
        label(left + tab + unit * 2.0, tab * 0.45),
        unit * 0.35,
        TAB_OTHER,
    );
    fill_inside_the_card(
        pen,
        placement,
        Block::new(area.x, below, area.width, address),
        Tone::WHITE,
    );
    let middle = below + address / 2.0;
    let arrow = |tip: f32, tail: f32| {
        let head = if tip < tail { unit * 0.8 } else { unit * -0.8 };
        pen.lines(
            &[
                &[
                    (tip + head, middle - unit * 0.8),
                    (tip, middle),
                    (tip + head, middle + unit * 0.8),
                ],
                &[(tip, middle), (tail, middle)],
            ],
            unit * 0.28,
            TAB_TITLE,
        );
    };
    arrow(area.x + unit * 2.0, area.x + unit * 3.8);
    arrow(area.x + unit * 7.6, area.x + unit * 5.8);
    pen.fill(
        Block::new(
            area.x + unit * 9.6,
            middle - unit * 1.5,
            area.width - unit * 11.6,
            unit * 3.0,
        ),
        unit * 1.5,
        TAB_ADDRESS,
    );
}

pub fn terminal(pen: &Pen, placement: &Placement) {
    let unit = placement.unit;
    let card = placement.card();
    pen.fill(card, unit * 1.2, SHELL);
    let middle = card.y + placement.around.top / 2.0;
    let left = placement.capture.x + unit;
    pen.lines(
        &[
            &[
                (left, middle - unit * 0.8),
                (left + unit * 0.9, middle),
                (left, middle + unit * 0.8),
            ],
            &[
                (left + unit * 1.6, middle + unit * 0.8),
                (left + unit * 3.2, middle + unit * 0.8),
            ],
        ],
        unit * 0.36,
        SHELL_PROMPT,
    );
    let mut right = placement.capture.x + placement.capture.width - unit * 1.6;
    for tone in [SHELL_CLOSE, SHELL_BUTTON, SHELL_BUTTON] {
        pen.fill(
            Block::new(right, middle - unit * 0.5, unit, unit),
            unit * 0.2,
            tone,
        );
        right -= unit * 2.2;
    }
}

fn raised(pen: &Pen, block: Block, width: f32) {
    pen.fill(block, 0.0, OLD_SHADE);
    pen.fill(
        Block::new(block.x, block.y, block.width - width, block.height - width),
        0.0,
        OLD_LIGHT,
    );
    pen.fill(block.enlarged(-width), 0.0, OLD_FACE);
}

pub fn retro(pen: &Pen, placement: &Placement) {
    let unit = placement.unit;
    let card = placement.card();
    let capture = placement.capture;
    raised(pen, card, unit * 0.3);
    let top = card.y + unit * 0.9;
    let bar = Block::new(capture.x, top, capture.width, unit * 4.2);
    pen.fill(bar, 0.0, OLD_BAR);
    pen.fill(
        Block::new(bar.x + unit * 0.8, top + unit, unit * 2.2, unit * 2.2),
        0.0,
        OLD_SIGN,
    );
    pen.fill(
        Block::new(
            bar.x + unit * 4.0,
            top + unit * 1.7,
            unit * 14.0,
            unit * 0.8,
        ),
        0.0,
        Tone::WHITE,
    );
    let button = |rank: f32| {
        Block::new(
            bar.x + bar.width - unit * (3.3 + rank * 3.0),
            top + unit * 0.8,
            unit * 2.6,
            unit * 2.6,
        )
    };
    let (close, enlarge, reduce) = (button(0.0), button(1.0), button(2.0));
    for block in [close, enlarge, reduce] {
        raised(pen, block, unit * 0.2);
    }
    let center = close.enlarged(-unit * 1.3);
    cross(pen, (center.x, center.y), unit * 0.5, unit * 0.25, OLD_INK);
    pen.border(enlarge.enlarged(-unit * 0.7), 0.0, unit * 0.22, OLD_INK);
    pen.fill(
        Block::new(
            reduce.x + unit * 0.7,
            reduce.y + unit * 1.65,
            unit * 1.2,
            unit * 0.3,
        ),
        0.0,
        OLD_INK,
    );
}
