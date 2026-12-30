use std::f32::consts::PI;

use gtk::gsk;

use crate::frame_pen::Block;

const HAND_STEP: f32 = 7.0;
const FEWEST_MARKS: f32 = 4.0;
const MOST_MARKS: f32 = 400.0;

pub struct Dice(u32);

impl Dice {
    pub const fn new(seed: u32) -> Self {
        Self(seed)
    }

    pub fn roll(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let high = u16::try_from(self.0 >> 16).unwrap_or(u16::MAX);
        f32::from(high) / f32::from(u16::MAX)
    }

    pub fn between(&mut self, least: f32, most: f32) -> f32 {
        least + (most - least) * self.roll()
    }
}

pub fn spread(start: f32, length: f32, spacing: f32) -> Vec<f32> {
    let count = (length / spacing.max(f32::MIN_POSITIVE))
        .round()
        .clamp(FEWEST_MARKS, MOST_MARKS);
    let step = length / count;
    let mut places = Vec::new();
    let mut rank = 0.0;
    while rank < count {
        places.push(start + step * rank);
        rank += 1.0;
    }
    places
}

pub fn outline(block: Block, unit: f32, amplitude: f32, seed: u32) -> [gsk::Path; 4] {
    let mut dice = Dice::new(seed);
    let (right, bottom) = (block.x + block.width, block.y + block.height);
    let across = spread(block.x, block.width, unit * HAND_STEP);
    let down = spread(block.y, block.height, unit * HAND_STEP);
    let reach = unit * amplitude;
    let mut shaken = |x: f32, y: f32| {
        (
            x + dice.between(-reach, reach),
            y + dice.between(-reach, reach),
        )
    };
    let sides: [Vec<(f32, f32)>; 4] = [
        across.iter().map(|x| shaken(*x, block.y)).collect(),
        down.iter().map(|y| shaken(right, *y)).collect(),
        across
            .iter()
            .map(|x| shaken(block.x + right - x, bottom))
            .collect(),
        down.iter()
            .map(|y| shaken(block.x, block.y + bottom - y))
            .collect(),
    ];
    let [above, beside, below, before] = &sides;
    [
        side(before, above, beside),
        side(above, beside, below),
        side(beside, below, before),
        side(below, before, above),
    ]
}

fn halfway(one: (f32, f32), two: (f32, f32)) -> (f32, f32) {
    (f32::midpoint(one.0, two.0), f32::midpoint(one.1, two.1))
}

fn side(before: &[(f32, f32)], points: &[(f32, f32)], after: &[(f32, f32)]) -> gsk::Path {
    let builder = gsk::PathBuilder::new();
    if let (Some(first), Some(previous)) = (points.first(), before.last()) {
        let start = halfway(*previous, *first);
        builder.move_to(start.0, start.1);
    }
    let following = points.iter().chain(after).skip(1);
    for (point, next) in points.iter().zip(following) {
        let end = halfway(*point, *next);
        builder.quad_to(point.0, point.1, end.0, end.1);
    }
    builder.to_path()
}

pub fn line((from, to): (f32, f32), y: f32, unit: f32, amplitude: f32, seed: u32) -> gsk::Path {
    let mut dice = Dice::new(seed);
    let builder = gsk::PathBuilder::new();
    let reach = unit * amplitude;
    let mut last = (from, y);
    builder.move_to(from, y);
    for x in spread(from, to - from, unit * HAND_STEP)
        .into_iter()
        .skip(1)
    {
        let next = (x, y + dice.between(-reach, reach));
        let end = halfway(last, next);
        builder.quad_to(last.0, last.1, end.0, end.1);
        last = next;
    }
    builder.quad_to(last.0, last.1, to, y);
    builder.to_path()
}

pub fn wave(from: (f32, f32), length: f32, height: f32) -> gsk::Path {
    let builder = gsk::PathBuilder::new();
    let steps = spread(0.0, length, length / 24.0);
    for (rank, across) in steps.into_iter().enumerate() {
        let (x, y) = (
            from.0 + across,
            from.1 + (across / length * PI * 8.0).sin() * height,
        );
        if rank == 0 {
            builder.move_to(x, y);
        } else {
            builder.line_to(x, y);
        }
    }
    builder.to_path()
}
