use super::super::sketch::Stroke;
use super::Nib;
use super::chance::{real, signed, whole};
use super::course::{Course, SHORTEST};
use super::eased;
use super::gesture::{Mark, part, place};
use super::ribbon::{Spot, disc, ribbon};

const MOST_DASHES: f32 = 24_000.0;
const DOT_SALT: u32 = 97;

struct Dash {
    marks: Vec<Mark>,
    number: u32,
}

pub(super) fn broken(
    sections: &[Vec<Mark>],
    course: &Course,
    nib: Nib,
    salt: u32,
    pattern: [f32; 2],
) -> Vec<Stroke> {
    let section_count = u32::try_from(sections.len()).unwrap_or(u32::MAX);
    let pen = DashPen {
        nib,
        salt,
        dash: pattern[0],
        period: pattern[0] + pattern[1],
        most_in_a_section: (MOST_DASHES / real(section_count)).max(1.0),
    };
    if pattern[0] < nib.width {
        pen.dots(sections, course)
    } else {
        pen.dashes(sections, course)
            .iter()
            .flat_map(|dash| pen.dash(dash))
            .collect()
    }
}

struct DashPen {
    nib: Nib,
    salt: u32,
    dash: f32,
    period: f32,
    most_in_a_section: f32,
}

fn span(section: &[Mark]) -> (f32, f32) {
    (section[0].along, section[section.len() - 1].along)
}

impl DashPen {
    fn count_along(&self, length: f32) -> u32 {
        whole((length / self.period).round().min(self.most_in_a_section)).max(1)
    }

    fn dots(&self, sections: &[Vec<Mark>], course: &Course) -> Vec<Stroke> {
        let mut dots = Vec::new();
        let mut remaining = sections.len();
        for (number, section) in (0_u32..).zip(sections) {
            remaining -= 1;
            let (first, last) = span(section);
            let length = last - first;
            let count = self.count_along(length);
            let mut dot = |step: u32, share: f32| {
                let index = step + DOT_SALT * number;
                let size = 1.0 + 0.12 * signed(self.nib.seed, self.salt + 5, index);
                dots.push(disc(
                    place(section, first + length * share).at,
                    self.nib.width / 2.0 * size,
                ));
            };
            if course.is_scalloped() {
                for step in 0..count {
                    dot(step, (real(step) + 0.5) / real(count));
                }
            } else if !course.closed && length < self.period * 0.75 {
                dot(0, 0.5);
            } else {
                let from = u32::from(number > 0 || course.is_smooth_loop());
                let closes_on_the_first_dot =
                    course.closed && !course.is_smooth_loop() && remaining == 0;
                let to = if closes_on_the_first_dot {
                    count - 1
                } else {
                    count
                };
                for step in from..=to {
                    dot(step, real(step) / real(count));
                }
            }
        }
        dots
    }

    fn dashes(&self, sections: &[Vec<Mark>], course: &Course) -> Vec<Dash> {
        let mut dashes: Vec<Dash> = Vec::new();
        let last = sections.len() - 1;
        for (index, section) in sections.iter().enumerate() {
            let pieces = if course.is_scalloped() {
                self.centred_dashes(section)
            } else {
                self.dashes_from_end_to_end(
                    section,
                    !course.closed && index == 0,
                    !course.closed && index == last,
                )
            };
            for (piece, marks) in pieces.into_iter().enumerate() {
                let turns_the_corner = piece == 0 && index > 0 && !course.is_scalloped();
                let number = dashes
                    .last()
                    .map_or(0, |dash| dash.number + u32::from(!turns_the_corner));
                dashes.push(Dash { marks, number });
            }
        }
        if course.closed && !course.is_scalloped() && dashes.len() > 1 {
            close_the_loop(&mut dashes, course.closes_without_a_corner());
        }
        dashes
    }

    fn centred_dashes(&self, section: &[Mark]) -> Vec<Vec<Mark>> {
        let (first, last) = span(section);
        let length = last - first;
        let count = self.count_along(length);
        let half = (length * self.dash / self.period / real(count) / 2.0).max(self.nib.width * 0.2);
        (0..count)
            .map(|step| first + length * (real(step) + 0.5) / real(count))
            .map(|middle| part(section, middle - half, middle + half))
            .collect()
    }

    fn dashes_from_end_to_end(
        &self,
        section: &[Mark],
        starts_free: bool,
        ends_free: bool,
    ) -> Vec<Vec<Mark>> {
        let (first, last) = span(section);
        let length = last - first;
        let at_the_end = |free: bool| if free { self.dash } else { self.dash / 2.0 };
        let (head, tail) = (at_the_end(starts_free), at_the_end(ends_free));
        let gaps = ((length - head - tail + self.dash) / self.period)
            .round()
            .min(self.most_in_a_section);
        if gaps < 1.0 {
            return vec![section.to_vec()];
        }
        let gap = self.period - self.dash;
        let scale = length / (head + tail + gaps * gap + (gaps - 1.0) * self.dash);
        let mut from = first;
        let mut to = first + head * scale;
        let mut pieces = Vec::new();
        for _ in 0..whole(gaps) {
            pieces.push(part(section, from, to));
            from = to + gap * scale;
            to = from + self.dash * scale;
        }
        pieces.push(part(section, from, last));
        pieces
    }

    fn dash(&self, dash: &Dash) -> Vec<Stroke> {
        let (from, to) = span(&dash.marks);
        let variation = signed(self.nib.seed, self.salt + 5, dash.number);
        let half = self.nib.width / 2.0 * (1.0 + 0.1 * variation);
        let spots: Vec<Spot> = dash
            .marks
            .iter()
            .map(|mark| {
                let share = (mark.along - from) / (to - from).max(SHORTEST);
                let start = 0.9 + 0.1 * eased(share / 0.3);
                let end = 0.8 + 0.2 * eased((1.0 - share) / 0.35);
                Spot {
                    at: mark.at,
                    half: half * start.min(end),
                }
            })
            .collect();
        ribbon(&spots)
    }
}

fn close_the_loop(dashes: &mut Vec<Dash>, joins: bool) {
    if !joins {
        let first = dashes[0].number;
        if let Some(last) = dashes.last_mut() {
            last.number = first;
        }
        return;
    }
    let opening = dashes.remove(0);
    if let Some(last) = dashes.last_mut() {
        let end = span(&last.marks).1;
        let start = opening.marks[0].along;
        last.marks
            .extend(opening.marks.into_iter().skip(1).map(|mark| Mark {
                at: mark.at,
                along: mark.along - start + end,
            }));
    }
}
