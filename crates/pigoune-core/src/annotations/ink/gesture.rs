use std::f32::consts::PI;

use super::super::Point;
use super::chance::{Drift, real};
use super::course::{Course, SHORTEST, length_between, lerp, smooth_handles};
use super::eased;

const SAMPLES_ALONG: f32 = 90.0;
const FINEST_STEP: f32 = 1.2;
const WIDEST_STEP: f32 = 14.0;
const PIECES_IN_A_SCALLOP: f32 = 12.0;
const MOST_PIECES: f32 = 400.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Mark {
    pub at: Point,
    pub along: f32,
}

pub(super) struct Wander {
    pub salt: u32,
    pub reach: f32,
    pub aside: f32,
}

pub(super) struct Gesture {
    pub sections: Vec<Vec<Mark>>,
    pub total: f32,
    closed: bool,
}

pub(super) fn end_of(sections: &[Vec<Mark>]) -> f32 {
    sections
        .last()
        .and_then(|section| section.last())
        .map_or(0.0, |mark| mark.along)
}

fn real_count(sections: &[Vec<Point>]) -> f32 {
    real(u32::try_from(sections.len()).unwrap_or(u32::MAX))
}

fn piece_count(length: f32, step: f32) -> u16 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped between 1 and a few hundred"
    )]
    let count = (length / step).ceil().clamp(1.0, MOST_PIECES) as u16;
    count
}

fn sampled(section: &[Point], loops: bool, step: f32, start: f32) -> Vec<Mark> {
    let last = section.len() - 1;
    let mut along = start;
    let mut marks = vec![Mark {
        at: section[0],
        along,
    }];
    for index in 0..last {
        let (from, to) = (section[index], section[index + 1]);
        let before = match index {
            0 if loops => section[last - 1],
            0 => from,
            _ => section[index - 1],
        };
        let after = match section.get(index + 2) {
            Some(after) => *after,
            None if loops => section[1],
            None => to,
        };
        let (first, second) = smooth_handles(before, from, to, after);
        let pieces = piece_count(length_between(from, to), step);
        for piece in 1..=pieces {
            let at = on_curve(
                [from, first, second, to],
                f32::from(piece) / f32::from(pieces),
            );
            along += length_between(marks[marks.len() - 1].at, at);
            marks.push(Mark { at, along });
        }
    }
    marks
}

fn on_curve([from, first, second, to]: [Point; 4], share: f32) -> Point {
    let rest = 1.0 - share;
    let weights = [
        rest * rest * rest,
        3.0 * rest * rest * share,
        3.0 * rest * share * share,
        share * share * share,
    ];
    let blend = |a: f32, b: f32, c: f32, d: f32| {
        weights[0] * a + weights[1] * b + weights[2] * c + weights[3] * d
    };
    Point {
        x: blend(from.x, first.x, second.x, to.x),
        y: blend(from.y, first.y, second.y, to.y),
    }
}

fn thinned(marks: &[Mark], step: f32) -> Vec<Mark> {
    let last = marks.len() - 1;
    let mut kept: Vec<Mark> = Vec::with_capacity(marks.len());
    for (index, mark) in marks.iter().enumerate() {
        let far = kept
            .last()
            .is_none_or(|previous| mark.along - previous.along >= step * 0.6);
        if index == 0 || index == last || far {
            kept.push(*mark);
        }
    }
    if kept.len() > 2 && kept[kept.len() - 1].along - kept[kept.len() - 2].along < step * 0.3 {
        kept.remove(kept.len() - 2);
    }
    kept
}

impl Gesture {
    pub fn along(course: &Course, width: f32) -> Self {
        let step = (course.length() / SAMPLES_ALONG)
            .clamp(FINEST_STEP, WIDEST_STEP)
            .min((width * 1.5).max(3.0));
        let mut total = 0.0;
        let step = if course.is_scalloped() {
            step.min(course.length() / real_count(&course.sections) / PIECES_IN_A_SCALLOP)
        } else {
            step
        };
        let sections = course
            .sections
            .iter()
            .map(|section| {
                let marks = sampled(section, course.is_smooth_loop(), step, total);
                total = marks[marks.len() - 1].along;
                thinned(&marks, step)
            })
            .collect();
        Self {
            sections,
            total,
            closed: course.closed,
        }
    }

    pub fn going_on_past_the_start(mut self, overlap: f32) -> Self {
        if !self.closed {
            return self;
        }
        let mut left = overlap;
        for index in 0..self.sections.len() {
            if left <= 0.0 {
                break;
            }
            let section = &self.sections[index];
            let start = section[0].along;
            let length = section[section.len() - 1].along - start;
            let again: Vec<Mark> = section
                .iter()
                .take_while(|mark| mark.along - start <= left)
                .map(|mark| Mark {
                    at: mark.at,
                    along: mark.along + self.total,
                })
                .collect();
            left -= length;
            if again.len() < 2 {
                continue;
            }
            if self.sections.len() == 1 {
                self.sections[0].extend(again.into_iter().skip(1));
                break;
            }
            self.sections.push(again);
        }
        self
    }

    pub fn drawn_by_hand(&self, wander: &Wander, seed: u32, meets: bool) -> Vec<Vec<Mark>> {
        let (wave, ripple_share) = if self.closed {
            (self.total / 2.8, 0.16)
        } else {
            (self.total * 0.8, 0.1)
        };
        let wave = wave.max(SHORTEST);
        let ripple = wave / 3.3;
        let drift = |index: u32| Drift {
            seed,
            salt: wander.salt + index,
        };
        let axes = [[drift(0), drift(1)], [drift(2), drift(3)]];
        let shift = |axis: usize, along: f32| {
            wander.reach
                * (axes[axis][0].at(along / wave) + ripple_share * axes[axis][1].at(along / ripple))
        };
        let gap = |axis: usize| {
            if meets {
                shift(axis, self.total) - shift(axis, 0.0)
            } else {
                0.0
            }
        };
        let gaps = (gap(0), gap(1));
        let across = self.across();
        let moved = |mark: &Mark| {
            let share = mark.along / self.total.max(SHORTEST);
            let aside = if self.closed {
                0.0
            } else {
                wander.aside * (PI * share).cos()
            };
            Mark {
                at: Point {
                    x: mark.at.x + shift(0, mark.along) + across.0 * aside - gaps.0 * share,
                    y: mark.at.y + shift(1, mark.along) + across.1 * aside - gaps.1 * share,
                },
                along: mark.along,
            }
        };
        self.sections
            .iter()
            .map(|section| section.iter().map(moved).collect())
            .collect()
    }

    pub fn drawn_beside(
        &self,
        main: &[Vec<Mark>],
        own: &[Vec<Mark>],
        bumpy: bool,
    ) -> Vec<Vec<Mark>> {
        self.sections
            .iter()
            .zip(main.iter().zip(own))
            .enumerate()
            .map(|(index, (section, (main, own)))| {
                let freedom = self.freedom_between_corners(index, bumpy);
                section
                    .iter()
                    .zip(main.iter().zip(own))
                    .map(|(clean, (main, own))| {
                        let freedom = freedom(clean.along);
                        Mark {
                            at: Point {
                                x: main.at.x + (own.at.x - clean.at.x) * freedom,
                                y: main.at.y + (own.at.y - clean.at.y) * freedom,
                            },
                            along: clean.along,
                        }
                    })
                    .collect()
            })
            .collect()
    }

    fn freedom_between_corners(&self, index: usize, bumpy: bool) -> impl Fn(f32) -> f32 {
        let section = &self.sections[index];
        let (start, end) = (section[0].along, section[section.len() - 1].along);
        let length = (end - start).max(SHORTEST);
        let at_the_seam = |along: f32| along <= 0.0 || (along - self.total).abs() < SHORTEST;
        let opens = at_the_seam(start);
        let closes = at_the_seam(end) || index + 1 == self.sections.len();
        move |along: f32| {
            let share = (along - start) / length;
            match (opens, closes) {
                _ if bumpy => (PI * share).sin(),
                (true, true) => 1.0,
                (true, false) => eased((1.0 - share) / 0.3),
                (false, true) => eased(share / 0.3),
                (false, false) => 0.0,
            }
        }
    }

    fn across(&self) -> (f32, f32) {
        let ends = self
            .sections
            .first()
            .and_then(|section| section.first())
            .zip(self.sections.last().and_then(|section| section.last()));
        ends.map_or((0.0, 0.0), |(first, last)| {
            let length = length_between(first.at, last.at).max(SHORTEST);
            (
                -(last.at.y - first.at.y) / length,
                (last.at.x - first.at.x) / length,
            )
        })
    }
}

pub(super) fn place(section: &[Mark], along: f32) -> Mark {
    let index = section
        .partition_point(|mark| mark.along < along)
        .clamp(1, section.len() - 1);
    let (before, after) = (section[index - 1], section[index]);
    let share = (along - before.along) / (after.along - before.along).max(SHORTEST);
    Mark {
        at: lerp(before.at, after.at, share.clamp(0.0, 1.0)),
        along,
    }
}

pub(super) fn inside(sections: &[Vec<Mark>], total: f32) -> Vec<Point> {
    let overlap = end_of(sections) - total;
    let second_pass = |along: f32| {
        sections
            .iter()
            .find(|section| section[0].along <= along && along <= section[section.len() - 1].along)
            .map(|section| place(section, along).at)
    };
    sections
        .iter()
        .flatten()
        .filter(|mark| mark.along <= total)
        .map(|mark| {
            if mark.along >= overlap {
                return mark.at;
            }
            second_pass(mark.along + total).map_or(mark.at, |end| {
                lerp(end, mark.at, eased(mark.along / overlap))
            })
        })
        .collect()
}

pub(super) fn part(section: &[Mark], from: f32, to: f32) -> Vec<Mark> {
    const APART: f32 = 0.4;
    let mut marks = vec![place(section, from)];
    marks.extend(
        section
            .iter()
            .filter(|mark| mark.along > from + APART && mark.along < to - APART),
    );
    marks.push(place(section, to));
    marks
}
