use std::f32::consts::{FRAC_PI_2, PI, SQRT_2, TAU};

use super::geometry::{normalized, points_bounds};
use super::sketch::{Roughness, Stroke};
use super::{Point, Rect};

mod chance;
mod course;
mod dashes;
mod gesture;
mod ribbon;

use chance::{Drift, side, signed};
use course::{Course, SHORTEST, length_between, lerp, starting_far_from_a_corner};
use dashes::broken;
use gesture::{Gesture, Mark, Wander, end_of, inside};
use ribbon::{Spot, disc, ribbon};

const THINNEST_ACCENT: f32 = 0.7;
const SMALLEST_SHAPE_WITH_AN_ACCENT: f32 = 3.0;
const FARTHEST_WANDER: f32 = 1.16 * SQRT_2;
const LONGEST_COURSE: f32 = 1.0e6;
const THINNEST_HALF: f32 = 0.3;
const SHARPEST_CORNER_RADIUS: f32 = 0.5;
const SMALLEST_LOOP_WITH_AN_OVERLAP: f32 = 17.0;
const ELLIPSE_POINTS: u8 = 72;
const POINTS_IN_A_CORNER: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Nib {
    pub level: Roughness,
    pub seed: u32,
    pub width: f32,
    pub pattern: Option<[f32; 2]>,
}

impl Nib {
    #[must_use]
    pub fn at_most(self, widest: f32) -> Self {
        let width = self.width.min(widest).max(0.5);
        let share = width / self.width.max(SHORTEST);
        Self {
            width,
            pattern: self.pattern.map(|[dash, gap]| [dash * share, gap * share]),
            ..self
        }
    }

    #[must_use]
    pub fn farthest_drift(self, bounds: Rect) -> f32 {
        let around = 2.0 * (bounds.width + bounds.height);
        self.reach(around, bounds.width.min(bounds.height)) * FARTHEST_WANDER
    }

    #[must_use]
    pub fn farthest_drift_of_a_line(self, length: f32) -> f32 {
        self.reach(length, length) * FARTHEST_WANDER
    }

    fn freedom(self) -> f32 {
        match self.level {
            Roughness::Precise => 0.0,
            Roughness::Sketchy => 1.0,
            Roughness::VerySketchy => 2.1,
        }
    }

    fn reach(self, total: f32, across: f32) -> f32 {
        let free = 0.16 * self.width + 0.13 * total.sqrt();
        free.min(across * 0.035).min(total * 0.03) * self.freedom()
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ink {
    pub strokes: Vec<Stroke>,
    pub inside: Vec<Point>,
}

struct Pressure {
    width: f32,
    start: f32,
    end: f32,
    trim: (f32, f32),
}

fn eased(share: f32) -> f32 {
    let share = share.clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

impl Pressure {
    fn draw(&self, sections: &[Vec<Mark>], seed: u32, salt: u32) -> Vec<Stroke> {
        let whole = end_of(sections);
        let (from, to) = (self.trim.0, whole - self.trim.1);
        let breath = Drift {
            seed,
            salt: salt + 4,
        };
        let rhythm = (whole / 5.0).min(260.0).max(self.width * 4.0 + 1.0);
        let strength = (whole / (self.width * 4.0)).clamp(0.0, 1.0);
        let start = (whole * 0.22).min(self.width * 7.0).max(SHORTEST);
        let end = (whole * 0.3).min(self.width * 11.0).max(SHORTEST);
        let half_at = |along: f32| {
            let grown = 1.0 + 0.2 * strength * breath.at(along / rhythm);
            let opening = self.start + (1.0 - self.start) * eased((along - from) / start);
            let closing = self.end + (1.0 - self.end) * eased((to - along) / end);
            let taper = 1.0 + (opening.min(closing) - 1.0) * strength;
            (self.width / 2.0 * grown * taper).max(THINNEST_HALF)
        };
        sections
            .iter()
            .map(|section| {
                section
                    .iter()
                    .filter(|mark| mark.along >= from && mark.along <= to)
                    .map(|mark| Spot {
                        at: mark.at,
                        half: half_at(mark.along),
                    })
                    .collect::<Vec<Spot>>()
            })
            .filter(|spots| spots.len() > 1)
            .flat_map(|spots| ribbon(&spots))
            .collect()
    }
}

struct Drawing<'a> {
    course: &'a Course,
    accents: &'a [Course],
    across: f32,
    nib: Nib,
    salt: u32,
}

impl Drawing<'_> {
    fn ink(&self) -> Ink {
        if !(SHORTEST..LONGEST_COURSE).contains(&self.course.length()) {
            return Ink::default();
        }
        let nib = self.nib;
        let main = Gesture::along(self.course, nib.width);
        let total = main.total;
        let reach = nib.reach(total, self.across);
        let wander = Wander {
            salt: self.salt,
            reach,
            aside: 0.0,
        };
        if let Some(pattern) = nib.pattern {
            let sections = main.drawn_by_hand(&wander, nib.seed, self.course.closed);
            return Ink {
                strokes: broken(&sections, self.course, nib, self.salt, pattern),
                inside: inside(&sections, total),
            };
        }
        let tiny = self.course.closed && total < nib.width * SMALLEST_LOOP_WITH_AN_OVERLAP;
        let neat = tiny || self.course.is_scalloped();
        let overlap = if neat {
            0.0
        } else {
            (total * 0.05 * nib.freedom().sqrt()).min(nib.width * 9.0 + 12.0)
        };
        let sections = main
            .going_on_past_the_start(overlap)
            .drawn_by_hand(&wander, nib.seed, neat);
        let (start, end) = if neat {
            (0.8, 0.8)
        } else if self.course.closed {
            (0.5, 0.25)
        } else {
            (0.8, 0.55)
        };
        let pressure = Pressure {
            width: nib.width,
            start,
            end,
            trim: (0.0, 0.0),
        };
        let mut strokes = pressure.draw(&sections, nib.seed, self.salt);
        for round in 0..self.accent_rounds(tiny) {
            for (index, accent) in (0_u32..).zip(self.accents) {
                let salt = self.salt + 16 * (1 + index) + 128 * (1 + round);
                strokes.extend(self.accent(accent, round, salt, reach, overlap));
            }
        }
        Ink {
            strokes,
            inside: inside(&sections, total),
        }
    }

    fn accent_rounds(&self, tiny: bool) -> u32 {
        if tiny || self.across < self.nib.width * SMALLEST_SHAPE_WITH_AN_ACCENT {
            0
        } else if self.nib.level == Roughness::VerySketchy && !self.course.is_scalloped() {
            2
        } else {
            1
        }
    }

    fn accent(
        &self,
        course: &Course,
        round: u32,
        salt: u32,
        reach: f32,
        overlap: f32,
    ) -> Vec<Stroke> {
        if course.is_empty() {
            return Vec::new();
        }
        let nib = self.nib;
        let share = if round == 0 { 0.36 } else { 0.24 };
        let thin = (nib.width * share).max(THINNEST_ACCENT);
        let gesture = Gesture::along(course, thin).going_on_past_the_start(overlap * 0.7);
        let wander = self.accent_wander(course, round, salt, reach, thin);
        let meets = course.closed && overlap <= 0.0;
        let own = gesture.drawn_by_hand(&wander, nib.seed, meets);
        let sections = if course.closed && !course.is_smooth_loop() {
            let main = Wander {
                salt: self.salt,
                reach,
                aside: 0.0,
            };
            let main = gesture.drawn_by_hand(&main, nib.seed, meets);
            gesture.drawn_beside(&main, &own, course.is_scalloped())
        } else {
            own
        };
        let trim = |index: u32| {
            if course.closed {
                0.0
            } else {
                gesture.total * 0.025 * (1.0 + signed(nib.seed, salt + 9, index))
            }
        };
        let pressure = Pressure {
            width: thin,
            start: 0.4,
            end: 0.15,
            trim: (trim(0), trim(1)),
        };
        pressure.draw(&sections, nib.seed, salt)
    }

    fn accent_wander(
        &self,
        course: &Course,
        round: u32,
        salt: u32,
        reach: f32,
        thin: f32,
    ) -> Wander {
        let nib = self.nib;
        let spread = (reach * 0.7 + nib.width * 0.6)
            .min(self.across * 0.05 * nib.freedom().sqrt())
            .max(thin);
        if !course.closed {
            let away = side(nib.seed, salt, 77) * if round == 0 { 1.0 } else { -1.0 };
            return Wander {
                salt,
                reach: spread * 0.55,
                aside: away * (nib.width * 0.62 + reach * 0.35).min(self.across * 0.08),
            };
        }
        let reach = if course.is_scalloped() {
            (spread * 1.2).min(course.shortest_section() * 0.3)
        } else if course.is_smooth_loop() {
            spread
        } else {
            spread * 1.5
        };
        Wander {
            salt,
            reach,
            aside: 0.0,
        }
    }
}

#[must_use]
pub fn ink_line(from: Point, to: Point, nib: Nib) -> Ink {
    let course = Course::through(&[from, to], false);
    if course.is_empty() {
        return Ink {
            strokes: vec![disc(from, nib.width / 2.0)],
            inside: vec![from],
        };
    }
    Drawing {
        course: &course,
        accents: std::slice::from_ref(&course),
        across: length_between(from, to),
        nib,
        salt: 0,
    }
    .ink()
}

#[must_use]
pub fn ink_outline(points: &[Point], nib: Nib, salt: u32) -> Ink {
    let course = Course::through(&starting_far_from_a_corner(points), true);
    let across = points_bounds(points).map_or(0.0, |bounds| bounds.width.min(bounds.height));
    Drawing {
        course: &course,
        accents: std::slice::from_ref(&course),
        across,
        nib,
        salt,
    }
    .ink()
}

#[must_use]
pub fn ink_ellipse(bounds: Rect, nib: Nib) -> Ink {
    let bounds = normalized(bounds);
    let radii = (bounds.width / 2.0, bounds.height / 2.0);
    let squeeze = (nib.width * 0.55).min(radii.0.min(radii.1) * 0.2) * side(nib.seed, 0, 78);
    Drawing {
        course: &ellipse_course(bounds, nib.seed, 0, 0.0),
        accents: &[ellipse_course(bounds, nib.seed, 1, squeeze)],
        across: bounds.width.min(bounds.height),
        nib,
        salt: 0,
    }
    .ink()
}

fn ellipse_course(bounds: Rect, seed: u32, index: u32, squeeze: f32) -> Course {
    let center = Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    };
    let radius_x = (bounds.width / 2.0 + squeeze).max(0.0);
    let radius_y = (bounds.height / 2.0 - squeeze).max(0.0);
    let start = -PI * 0.68 + 0.5 * signed(seed, 11, index);
    let points: Vec<Point> = (0..ELLIPSE_POINTS)
        .map(|step| {
            let angle = start + TAU * f32::from(step) / f32::from(ELLIPSE_POINTS);
            Point {
                x: center.x + radius_x * angle.cos(),
                y: center.y + radius_y * angle.sin(),
            }
        })
        .collect();
    Course::through(&points, true)
}

#[must_use]
pub fn ink_rectangle(bounds: Rect, corner: f32, nib: Nib) -> Ink {
    let bounds = normalized(bounds);
    let across = bounds.width.min(bounds.height);
    let corner = corner.min(across / 2.0).max(0.0);
    if corner > SHARPEST_CORNER_RADIUS {
        return ink_outline(&rounded_corners(bounds, corner), nib, 0);
    }
    let corners = corners_of(bounds);
    Drawing {
        course: &Course::through(&corners, true),
        accents: &crossing_sides(corners, across, nib),
        across,
        nib,
        salt: 0,
    }
    .ink()
}

fn corners_of(bounds: Rect) -> [Point; 4] {
    let (left, top) = (bounds.x, bounds.y);
    let (right, bottom) = (left + bounds.width, top + bounds.height);
    [(left, top), (right, top), (right, bottom), (left, bottom)].map(|(x, y)| Point { x, y })
}

fn crossing_sides(corners: [Point; 4], across: f32, nib: Nib) -> Vec<Course> {
    let half_turn = length_between(corners[0], corners[1]) + length_between(corners[1], corners[2]);
    let beyond = (nib.width * 0.9 + 0.24 * half_turn.sqrt() * nib.freedom()).min(across * 0.12);
    (0_u32..)
        .zip(corners.iter().zip(corners.iter().cycle().skip(1)))
        .map(|(index, (from, to))| {
            let length = length_between(*from, *to).max(SHORTEST);
            let past =
                |end: u32| beyond * (0.7 + 0.5 * signed(nib.seed, 12, index * 2 + end)) / length;
            let ends = [lerp(*from, *to, -past(0)), lerp(*from, *to, 1.0 + past(1))];
            Course::through(&ends, false)
        })
        .collect()
}

fn rounded_corners(bounds: Rect, corner: f32) -> Vec<Point> {
    const LONG_SIDE: f32 = 8.0;
    let inner = Rect {
        x: bounds.x + corner,
        y: bounds.y + corner,
        width: bounds.width - 2.0 * corner,
        height: bounds.height - 2.0 * corner,
    };
    let [top_left, top_right, bottom_right, bottom_left] = corners_of(inner);
    let turns = [
        (top_right, -FRAC_PI_2, inner.height),
        (bottom_right, 0.0, inner.width),
        (bottom_left, FRAC_PI_2, inner.height),
        (top_left, PI, inner.width),
    ];
    let mut points = Vec::new();
    for (center, start, side) in turns {
        points.extend((0..=POINTS_IN_A_CORNER).map(|step| {
            let angle = start + FRAC_PI_2 * f32::from(step) / f32::from(POINTS_IN_A_CORNER);
            Point {
                x: center.x + corner * angle.cos(),
                y: center.y + corner * angle.sin(),
            }
        }));
        if side > LONG_SIDE {
            let along = start + PI;
            let from = points[points.len() - 1];
            points.extend([0.25, 0.5, 0.75].map(|share| Point {
                x: from.x + side * share * along.cos(),
                y: from.y + side * share * along.sin(),
            }));
        }
    }
    points.rotate_right(4);
    points
}
