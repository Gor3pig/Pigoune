mod stacked;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::dressing::{Edges, final_canvas};
use super::geometry::{
    points_bounds, rotate_point, rotated_bounds, rotation_of, shape_bounds, shape_pivot,
    translated, turns_by_option,
};
use super::{
    AnnotationDocument, Companion, Crop, Dressing, Geometry, ObjectContent, OptionKind, OptionSpec,
    Point, Rect, Shape, number_to_value,
};

use stacked::Stack;
pub(super) use stacked::{Layer, Standing};

const RESTS_ON: &str = "rests_on";
const ON_THE_EDGE: f64 = 0.01;
const SAME_LENGTH: f64 = 0.01;
const FONT_SIZE: &str = "font_size";
const SMALLEST_FONT: f64 = 1.0;
const FARTHEST: f32 = 1_000_000.0;
const REMEMBERED_CAPTURES: usize = 4;
const LENGTHS: [&str; 6] = [
    "width",
    FONT_SIZE,
    "size",
    "radius",
    "cell",
    "corner_radius",
];
const HALF_TURN: f32 = 180.0;
const WHOLE_TURN: f32 = 360.0;

pub type TextExtent<'a> = &'a dyn Fn(&Shape) -> (f32, f32);

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Spot {
    x: f64,
    y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Pose {
    x: f64,
    y: f64,
    scale: f64,
    tilt: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Limits {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Card {
    pose: Pose,
    width: f64,
    image: Limits,
    whole: Limits,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Arrangement {
    first: Card,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    second: Option<Card>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<Companion>,
    is_dressed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Resting {
    home: Arrangement,
    at: Vec<Held>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shown_in: Option<Arrangement>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    lengths: Map<String, Value>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    hides_both: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    left: Option<Box<Left>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stack: Option<Stack>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Left {
    resting: Resting,
    shown_in: Arrangement,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    lengths: Map<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Held {
    #[serde(flatten)]
    spot: Spot,
    on: Ground,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Capture {
    First,
    Second,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Ground {
    Image(Capture),
    Frame(Capture),
    Margin,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Followed {
    TheFirst(Shape),
    SomethingElse(Shape),
    Nothing(Shape),
}

impl Spot {
    fn of(point: Point) -> Self {
        Self {
            x: f64::from(point.x),
            y: f64::from(point.y),
        }
    }

    fn point(self) -> Point {
        Point {
            x: narrow(self.x),
            y: narrow(self.y),
        }
    }

    fn turned(self, degrees: f64) -> Self {
        let (sine, cosine) = degrees.to_radians().sin_cos();
        Self {
            x: self.x * cosine - self.y * sine,
            y: self.x * sine + self.y * cosine,
        }
    }
}

impl Pose {
    pub(super) const FLAT: Self = Self {
        x: 0.0,
        y: 0.0,
        scale: 1.0,
        tilt: 0.0,
    };

    fn around(origin: Spot, middle: Spot, scale: f64, tilt: f64) -> Self {
        let turned = Spot {
            x: origin.x - middle.x,
            y: origin.y - middle.y,
        }
        .turned(tilt);
        Self {
            x: middle.x + turned.x,
            y: middle.y + turned.y,
            scale,
            tilt,
        }
    }

    fn content(self, seen: Spot) -> Spot {
        let straight = Spot {
            x: seen.x - self.x,
            y: seen.y - self.y,
        }
        .turned(-self.tilt);
        Spot {
            x: straight.x / self.scale,
            y: straight.y / self.scale,
        }
    }

    fn seen(self, content: Spot) -> Spot {
        let turned = Spot {
            x: content.x * self.scale,
            y: content.y * self.scale,
        }
        .turned(self.tilt);
        Spot {
            x: self.x + turned.x,
            y: self.y + turned.y,
        }
    }

    fn carried(self, spot: Spot, to: Self) -> Spot {
        to.seen(self.content(spot))
    }

    fn starting_at(self, start: Spot) -> Self {
        Self {
            x: start.x,
            y: start.y,
            ..self
        }
    }

    pub(super) fn flattened(self, point: Point) -> Point {
        self.carried(Spot::of(point), Self::FLAT).point()
    }

    pub(super) fn is_tilted(self) -> bool {
        self.tilt != 0.0
    }
}

impl Limits {
    fn around(self, sides: Edges) -> Self {
        Self {
            left: self.left - sides.left,
            top: self.top - sides.top,
            right: self.right + sides.right,
            bottom: self.bottom + sides.bottom,
        }
    }

    fn scaled(self, ratio: f64) -> Self {
        Self {
            left: self.left * ratio,
            top: self.top * ratio,
            right: self.right * ratio,
            bottom: self.bottom * ratio,
        }
    }

    fn middle(self) -> Spot {
        Spot {
            x: f64::midpoint(self.left, self.right),
            y: f64::midpoint(self.top, self.bottom),
        }
    }

    fn corners(self) -> [Spot; 4] {
        [
            (self.left, self.top),
            (self.right, self.top),
            (self.right, self.bottom),
            (self.left, self.bottom),
        ]
        .map(|(x, y)| Spot { x, y })
    }

    fn distance_to(self, at: Spot) -> f64 {
        let along = |value: f64, from: f64, to: f64| (from - value).max(value - to).max(0.0);
        along(at.x, self.left, self.right).hypot(along(at.y, self.top, self.bottom))
    }

    fn beside(self, at: Spot, to: Self, ratio: f64) -> Spot {
        Spot {
            x: kept_beside(at.x, (self.left, self.right), (to.left, to.right), ratio),
            y: kept_beside(at.y, (self.top, self.bottom), (to.top, to.bottom), ratio),
        }
    }

    fn shared_with(self, corners: Vec<Spot>) -> Vec<Spot> {
        let sides: [Side; 4] = [
            |at, limits| at.x - limits.left,
            |at, limits| limits.right - at.x,
            |at, limits| at.y - limits.top,
            |at, limits| limits.bottom - at.y,
        ];
        sides.into_iter().fold(corners, |corners, side| {
            let next = corners.iter().cycle().skip(1);
            corners
                .iter()
                .zip(next)
                .flat_map(|(one, other)| {
                    let (from, to) = (side(*one, self), side(*other, self));
                    let crossing = (from * to < 0.0).then(|| {
                        let share = from / (from - to);
                        Spot {
                            x: one.x + (other.x - one.x) * share,
                            y: one.y + (other.y - one.y) * share,
                        }
                    });
                    (from >= 0.0).then_some(*one).into_iter().chain(crossing)
                })
                .collect()
        })
    }
}

type Side = fn(Spot, Limits) -> f64;

impl Card {
    fn first(area: Crop, dressing: Option<&Dressing>) -> Self {
        let (left, top) = (f64::from(area.x), f64::from(area.y));
        let width = f64::from(area.width);
        let image = Limits {
            left,
            top,
            right: left + width,
            bottom: top + f64::from(area.height),
        };
        let frame = dressing.map(|dressing| dressing.frame(area.width, area.height));
        let whole = image.around(frame.map(|frame| frame.around).unwrap_or_default());
        let tilt = frame.map_or(0.0, |frame| frame.tilt);
        let pose = if tilt == 0.0 {
            Pose::FLAT
        } else {
            Pose::around(Spot { x: 0.0, y: 0.0 }, whole.middle(), 1.0, tilt)
        };
        Self {
            pose,
            width,
            image,
            whole,
        }
    }

    fn second(area: Crop, dressing: &Dressing, proportion: Option<f64>) -> Option<Self> {
        let frame = dressing.frame(area.width, area.height);
        let second = frame.second?;
        let (width, height) = (f64::from(area.width), f64::from(area.height));
        let away =
            |from: u32, to: u32, start: u32| f64::from(start) + f64::from(to) - f64::from(from);
        let origin = Spot {
            x: away(frame.left, second.left, area.x),
            y: away(frame.top, second.top, area.y),
        };
        let image = Limits {
            left: 0.0,
            top: 0.0,
            right: width,
            bottom: height,
        };
        let whole = image.around(frame.around);
        let middle = whole.middle();
        let middle = Spot {
            x: origin.x + middle.x,
            y: origin.y + middle.y,
        };
        let across = proportion.map_or(width, |proportion| width.max(height * proportion));
        Some(Self {
            pose: Pose::around(origin, middle, across, second.tilt),
            width,
            image: image.scaled(1.0 / across),
            whole: whole.scaled(1.0 / across),
        })
    }

    fn measured_by_itself(self) -> Self {
        let ratio = self.pose.scale / self.width;
        Self {
            pose: Pose {
                scale: self.width,
                ..self.pose
            },
            width: self.width,
            image: self.image.scaled(ratio),
            whole: self.whole.scaled(ratio),
        }
    }

    fn distance_to(&self, point: Spot) -> f64 {
        self.whole.distance_to(self.pose.content(point)) * self.pose.scale
    }

    fn distance_to_the_image(&self, point: Spot) -> f64 {
        self.image.distance_to(self.pose.content(point)) * self.pose.scale
    }

    fn corners(&self) -> [Spot; 4] {
        self.whole.corners().map(|corner| self.pose.seen(corner))
    }

    fn beside(&self, point: Spot, to: &Self) -> Spot {
        let at = self.pose.content(point);
        let ratio = self.pose.scale / to.pose.scale;
        to.pose.seen(self.whole.beside(at, to.whole, ratio))
    }

    fn beside_the_image(&self, point: Spot, to: &Self) -> Spot {
        let at = self.pose.content(point);
        to.pose.seen(self.image.beside(at, to.image, 1.0))
    }

    fn what_it_covers(&self, spots: &[Spot]) -> Vec<Spot> {
        let spots = spots.iter().map(|spot| self.pose.content(*spot)).collect();
        let shared = self.whole.shared_with(spots).into_iter();
        shared.map(|spot| self.pose.seen(spot)).collect()
    }

    fn what_it_shares_with(&self, corners: [Point; 4]) -> Vec<Spot> {
        let corners = corners.map(|corner| self.pose.content(Spot::of(corner)));
        let shared = self.image.shared_with(corners.to_vec()).into_iter();
        shared.map(|corner| self.pose.seen(corner)).collect()
    }
}

fn kept_beside(at: f64, from: (f64, f64), to: (f64, f64), ratio: f64) -> f64 {
    if at < from.0 {
        to.0 + (at - from.0) * ratio
    } else if at > from.1 {
        to.1 + (at - from.1) * ratio
    } else {
        at.clamp(to.0, to.1.max(to.0))
    }
}

impl Arrangement {
    pub(super) fn of(
        document: &AnnotationDocument,
        picture: Option<(u32, u32)>,
        proportion: Option<f64>,
    ) -> Option<Self> {
        let area = document.shown_area(picture)?;
        let dressing = document.shown_dressing();
        Some(Self {
            first: Card::first(area, dressing),
            second: dressing.and_then(|dressing| Card::second(area, dressing, proportion)),
            file: dressing.and_then(|dressing| dressing.second),
            is_dressed: dressing.is_some(),
        })
    }

    fn towards(&self, other: &Self) -> Self {
        let mut arrangement = self.clone();
        if self.file != other.file {
            arrangement.second = self.second.map(Card::measured_by_itself);
        }
        arrangement
    }

    fn ground_at(&self, point: Spot) -> Ground {
        if !self.is_dressed {
            return Ground::Image(Capture::First);
        }
        let second = self.second.map(|second| (second, Capture::Second));
        for (card, capture) in [(self.first, Capture::First)].into_iter().chain(second) {
            if card.distance_to_the_image(point) < ON_THE_EDGE {
                return Ground::Image(capture);
            }
            if card.distance_to(point) < ON_THE_EDGE {
                return Ground::Frame(capture);
            }
        }
        Ground::Margin
    }

    fn what_holds(&self, shape: &Shape, extent: TextExtent) -> Vec<Held> {
        let held = held_by(shape, extent);
        if let [middle] = held[..]
            && let Some(hidden) = self.hidden_beside(shape, middle)
        {
            return vec![hidden];
        }
        let held = held.into_iter().map(|spot| Held {
            spot,
            on: self.ground_at(spot),
        });
        held.collect()
    }

    fn hidden_beside(&self, shape: &Shape, middle: Spot) -> Option<Held> {
        if !shape.hides_content() || matches!(self.ground_at(middle), Ground::Image(_)) {
            return None;
        }
        let corners = corners_of(shape)?;
        let second = self.second.map(|second| (second, Capture::Second));
        second
            .into_iter()
            .chain([(self.first, Capture::First)])
            .filter_map(|(card, capture)| {
                let shared = card.what_it_shares_with(corners);
                let behind = match capture {
                    Capture::First => 0.0,
                    Capture::Second => area_of(&self.first.what_it_covers(&shared)),
                };
                let seen = (area_of(&shared) - behind).round();
                let spot = middle_of_all(&shared).filter(|_| seen > 0.0)?;
                let on = Ground::Image(capture);
                Some((seen, Held { spot, on }))
            })
            .max_by(|(one, _), (other, _)| one.total_cmp(other))
            .map(|(_, hidden)| hidden)
    }

    fn is_on(&self, capture: Capture, shape: &Shape, extent: TextExtent) -> bool {
        let held = self.what_holds(shape, extent);
        held.iter().all(|at| at.on == Ground::Image(capture))
    }

    pub(super) fn is_on_the_second(&self, shape: &Shape, extent: TextExtent) -> bool {
        self.is_on(Capture::Second, shape, extent)
    }

    pub(super) fn is_seen_while_cropping(&self, shape: &Shape, extent: TextExtent) -> bool {
        if let Some(resting) = shape.resting() {
            if resting.is_on_the_first() {
                return true;
            }
            if resting.is_on_the_second() && !shape.hides_content() {
                return false;
            }
        }
        let is_beside =
            |at: &Held| matches!(at.on, Ground::Image(Capture::Second) | Ground::Frame(_));
        if !shape.hides_content() && self.what_holds(shape, extent).iter().all(is_beside) {
            return false;
        }
        let flat = carried(shape, self.first.pose, Pose::FLAT, extent);
        let measured = (shape.kind == "text").then(|| extent(&flat));
        let bounds = rotated_bounds(&flat, measured).or_else(|| shape_bounds(&flat));
        let image = points_bounds(&self.first.image.corners().map(Spot::point));
        bounds
            .zip(image)
            .is_none_or(|(bounds, image)| overlap(image, bounds))
    }

    fn bounds(&self) -> (Spot, Spot) {
        let second = self.second.iter().flat_map(Card::corners);
        let corners: Vec<Spot> = self.first.corners().into_iter().chain(second).collect();
        let least = |side: fn(&Spot) -> f64| corners.iter().map(side).fold(f64::INFINITY, f64::min);
        let most =
            |side: fn(&Spot) -> f64| corners.iter().map(side).fold(f64::NEG_INFINITY, f64::max);
        (
            Spot {
                x: least(|corner| corner.x),
                y: least(|corner| corner.y),
            },
            Spot {
                x: most(|corner| corner.x),
                y: most(|corner| corner.y),
            },
        )
    }

    fn cards(&self, to: &Self, capture: Capture) -> Option<(Card, Card)> {
        match capture {
            Capture::First => Some((self.first, to.first)),
            Capture::Second => Some((self.towards(to).second?, to.towards(self).second?)),
        }
    }

    fn place_in(&self, to: &Self, held: Held) -> Option<Spot> {
        let Held {
            spot: at,
            on: ground,
        } = held;
        if self == to {
            return Some(at);
        }
        match ground {
            Ground::Image(capture) => {
                let (from, to) = self.cards(to, capture)?;
                return Some(from.pose.carried(at, to.pose));
            }
            Ground::Frame(capture) => {
                let (from, to) = self.cards(to, capture)?;
                return Some(from.beside_the_image(at, &to));
            }
            Ground::Margin => {}
        }
        let (low, high) = self.bounds();
        let (new_low, new_high) = to.bounds();
        let past = |at: f64, low: f64, high: f64, new_low: f64, new_high: f64| {
            if at < low {
                Some(new_low + (at - low))
            } else {
                (at > high).then_some(new_high + (at - high))
            }
        };
        let across = past(at.x, low.x, high.x, new_low.x, new_high.x);
        let down = past(at.y, low.y, high.y, new_low.y, new_high.y);
        let is_nearer_the_second = self
            .second
            .is_some_and(|second| second.distance_to(at) < self.first.distance_to(at));
        let beside = match (self.towards(to).second, to.towards(self).second) {
            (Some(from), Some(to)) if is_nearer_the_second => from.beside(at, &to),
            (Some(_), None) if is_nearer_the_second && across.is_none() => return None,
            _ => self.first.beside(at, &to.first),
        };
        Some(Spot {
            x: across.unwrap_or(beside.x),
            y: down.unwrap_or(beside.y),
        })
    }

    fn hides_both(&self, shape: &Shape, is_cut: bool) -> bool {
        !is_cut && shape.hides_content() && self.touches_the_second(shape)
    }

    fn freshly_resting(&self, shape: &Shape, is_cut: bool, extent: TextExtent) -> Resting {
        Resting {
            home: self.clone(),
            at: if is_cut {
                what_the_first_holds(shape, extent)
            } else {
                self.what_holds(shape, extent)
            },
            shown_in: None,
            lengths: Map::new(),
            hides_both: self.hides_both(shape, is_cut),
            left: None,
            stack: None,
        }
    }

    fn touches_the_second(&self, shape: &Shape) -> bool {
        let (Some(second), Some(bounds)) = (self.second, rotated_bounds(shape, None)) else {
            return false;
        };
        let is_in_front = |corner: Point| self.first.distance_to(Spot::of(corner)) < ON_THE_EDGE;
        if corners_of(shape).is_some_and(|corners| corners.into_iter().all(is_in_front)) {
            return false;
        }
        let corners = second.corners().map(Spot::point);
        points_bounds(&corners).is_some_and(|card| overlap(card, bounds))
    }

    pub(super) fn followed_by(
        &self,
        to: &Self,
        shape: &Shape,
        standing: Standing,
        extent: TextExtent,
    ) -> Followed {
        let Standing {
            mut resting,
            is_cut,
            is_led,
            is_leading,
        } = standing;
        if !(shape.is_away() || is_led || self.is_dressed || to.is_dressed) {
            let (from, to) = (self.first.pose, to.first.pose);
            return Followed::TheFirst(carried(shape, from, to, extent));
        }
        let now = resting.shown_in.take();
        let now = now.as_ref().unwrap_or(self);
        let is_on_the_first = resting.is_on_the_first();
        let followed = Some(to)
            .filter(|to| to.is_dressed || is_on_the_first)
            .and_then(|to| resting.followed(&shape.resting_on(&resting), now, to, extent))
            .filter(|(shape, _)| is_somewhere(shape));
        let Some((followed, resting)) = followed else {
            return Followed::Nothing(shape.resting_on(&Resting {
                shown_in: Some(now.clone()),
                ..resting
            }));
        };
        let hides_the_second = to.second.is_some()
            && shape.hides_content()
            && (resting.hides_both || now.hides_both(shape, is_cut));
        let stays_on_the_first = is_on_the_first
            && !resting.hides_both
            && resting.is_on_the_first_in(to)
            && to.is_on(Capture::First, &followed, extent);
        let is_back = resting.home == *to
            && resting.left.is_none()
            && resting.is_held_as_seen(&to.what_holds(&followed, extent));
        let needs_no_place = !is_led && !followed.resting_on(&resting).is_shrunk();
        let followed = if needs_no_place && (is_back || stays_on_the_first) {
            followed.resting_nowhere()
        } else {
            followed.resting_on(&resting)
        };
        if is_on_the_first && !hides_the_second && !is_led && !is_leading {
            Followed::TheFirst(followed)
        } else {
            Followed::SomethingElse(followed)
        }
    }

    fn straight_captures(&self, area: Crop) -> [Option<Rect>; 2] {
        let capture = |x: f64, y: f64| Rect {
            x: narrow(x),
            y: narrow(y),
            width: pixels(area.width),
            height: pixels(area.height),
        };
        let first =
            (!self.first.pose.is_tilted()).then(|| capture(f64::from(area.x), f64::from(area.y)));
        let second = self
            .second
            .filter(|second| !second.pose.is_tilted())
            .map(|second| capture(second.pose.x, second.pose.y));
        [first, second]
    }
}

impl Left {
    fn knows(&self, file: Option<Companion>) -> bool {
        self.shown_in.file == file
            || self
                .resting
                .left
                .as_ref()
                .is_some_and(|left| left.knows(file))
    }
}

impl Resting {
    fn is_on_the_first(&self) -> bool {
        self.at
            .iter()
            .all(|at| at.on == Ground::Image(Capture::First))
    }

    fn is_on_the_first_in(&self, to: &Arrangement) -> bool {
        self.at.iter().all(|at| {
            let there = self.home.place_in(to, *at);
            there.is_some_and(|there| to.first.distance_to_the_image(there) < ON_THE_EDGE)
        })
    }

    fn is_held_as_seen(&self, seen: &[Held]) -> bool {
        let held = self.at.iter().map(|at| at.on);
        held.eq(seen.iter().map(|at| at.on))
    }

    fn is_on_the_second(&self) -> bool {
        let second = [
            Ground::Image(Capture::Second),
            Ground::Frame(Capture::Second),
        ];
        self.at.iter().any(|at| second.contains(&at.on))
    }

    fn held_in(&self, there: &Arrangement) -> Option<Vec<Held>> {
        let at = self.at.iter().map(|at| {
            let spot = self.home.place_in(there, *at)?;
            Some(Held { spot, ..*at })
        });
        at.collect()
    }

    fn moved_to(&self, there: &Arrangement) -> Option<Self> {
        Some(Self {
            home: there.clone(),
            at: self.held_in(there)?,
            shown_in: None,
            lengths: Map::new(),
            hides_both: self.hides_both,
            left: None,
            stack: None,
        })
    }

    fn followed(
        &self,
        shape: &Shape,
        now: &Arrangement,
        to: &Arrangement,
        extent: TextExtent,
    ) -> Option<(Shape, Self)> {
        if now.file == to.file || to.second.is_none() || !self.is_on_the_second() {
            let mut resting = self.clone();
            let moved = resting.moved(shape, now, to, extent)?;
            return Some((moved, resting));
        }
        if let Some(left) = self.left.as_ref().filter(|left| left.knows(to.file)) {
            let there = self.back_to(left, shape, now, extent)?;
            return left.resting.followed(&there, &left.shown_in, to, extent);
        }
        let mut here = self.moved_to(now)?;
        let moved = here.moved(shape, now, to, extent)?;
        let mut resting = here.moved_to(to)?;
        resting.left = Some(Box::new(Left {
            resting: self.remembering(REMEMBERED_CAPTURES),
            shown_in: now.clone(),
            lengths: here.lengths,
        }));
        Some((moved, resting))
    }

    fn remembering(&self, count: usize) -> Self {
        let left = self.left.as_ref().filter(|_| count > 1).map(|left| {
            Box::new(Left {
                resting: left.resting.remembering(count - 1),
                ..(**left).clone()
            })
        });
        Self {
            left,
            ..self.clone()
        }
    }

    fn back_to(
        &self,
        left: &Left,
        shape: &Shape,
        now: &Arrangement,
        extent: TextExtent,
    ) -> Option<Shape> {
        let back = self.clone().moved(shape, now, &self.home, extent)?;
        let way = Way {
            from: (&self.home, &self.at),
            to: (&left.shown_in, &left.resting.held_in(&left.shown_in)?),
        };
        let there = way.taken_by(&back, extent)?;
        let Some(capture) = way.capture() else {
            return Some(there);
        };
        let mut before = Self {
            home: left.shown_in.clone(),
            lengths: left.lengths.clone(),
            ..self.clone()
        };
        Some(before.resized(&there, &self.home, &left.shown_in, capture, extent))
    }

    fn moved(
        &mut self,
        shape: &Shape,
        now: &Arrangement,
        to: &Arrangement,
        extent: TextExtent,
    ) -> Option<Shape> {
        let way = Way {
            from: (now, &self.held_in(now)?),
            to: (to, &self.held_in(to)?),
        };
        let moved = way.taken_by(shape, extent)?;
        Some(match way.capture() {
            Some(capture) => self.resized(&moved, now, to, capture, extent),
            None => moved,
        })
    }

    fn resized(
        &mut self,
        shape: &Shape,
        now: &Arrangement,
        to: &Arrangement,
        capture: Capture,
        extent: TextExtent,
    ) -> Shape {
        let growth = |there: &Arrangement| {
            let cards = self.home.cards(there, capture);
            cards.map_or(1.0, |(home, there)| there.pose.scale / home.pose.scale)
        };
        let (grown, wanted) = (growth(now), growth(to));
        if (grown - wanted).abs() < f64::EPSILON {
            return shape.clone();
        }
        let mut resized = shape.clone();
        for id in LENGTHS {
            let Some((low, high)) = limits_of(shape, id) else {
                continue;
            };
            let length = f64::from(shape.number(id));
            let known = self.lengths.get(id).cloned();
            let known = known.filter(|known| {
                let start = known.as_f64().unwrap_or_default();
                ((start * grown).clamp(low, high) - length).abs() < SAME_LENGTH
            });
            let start = known
                .or_else(|| {
                    let is_at_home = (grown - 1.0).abs() < f64::EPSILON;
                    shape.options.get(id).filter(|_| is_at_home).cloned()
                })
                .unwrap_or_else(|| Value::from(length / grown));
            let wanted_length = start.as_f64().unwrap_or(length) * wanted;
            let value = if (wanted - 1.0).abs() < f64::EPSILON {
                start.clone()
            } else {
                Value::from(wanted_length.clamp(low, high))
            };
            self.lengths.insert(id.to_owned(), start);
            resized.options.set(id, value);
        }
        let middles = (middle_of(shape, extent), middle_of(&resized, extent));
        if let (Geometry::Anchor(_), (Some(before), Some(after))) = (&shape.geometry, middles) {
            return translated(&resized, before.x - after.x, before.y - after.y);
        }
        resized
    }
}

struct Way<'a> {
    from: (&'a Arrangement, &'a [Held]),
    to: (&'a Arrangement, &'a [Held]),
}

impl Way<'_> {
    fn capture(&self) -> Option<Capture> {
        let first = self.from.1.first()?;
        let (Ground::Image(capture) | Ground::Frame(capture)) = first.on else {
            return None;
        };
        let is_alone = self.from.1.iter().all(|other| other.on == first.on);
        is_alone.then_some(capture)
    }

    fn taken_by(&self, shape: &Shape, extent: TextExtent) -> Option<Shape> {
        let ((from, starts), (to, ends)) = (self.from, self.to);
        let (start, end) = (starts.first()?.spot, ends.first()?.spot);
        if let Some(capture) = self.capture() {
            let (from, to) = from.cards(to, capture)?;
            let (from, to) = (from.pose.starting_at(start), to.pose.starting_at(end));
            return Some(carried(shape, from, to, extent));
        }
        let shifted = |point: Point, from: Spot, to: Spot| Point {
            x: narrow(f64::from(point.x) + to.x - from.x),
            y: narrow(f64::from(point.y) + to.y - from.y),
        };
        if let (Geometry::TwoPoints { from, to }, [_, last_start], [_, last_end]) =
            (&shape.geometry, starts, ends)
        {
            return Some(shape.with_geometry(Geometry::TwoPoints {
                from: shifted(*from, start, end),
                to: shifted(*to, last_start.spot, last_end.spot),
            }));
        }
        Some(translated(
            shape,
            narrow(end.x - start.x),
            narrow(end.y - start.y),
        ))
    }
}

fn limits_of(shape: &Shape, id: &str) -> Option<(f64, f64)> {
    match shape.definition()?.spec(id)?.kind {
        OptionKind::Number { max, .. } if id == FONT_SIZE => Some((SMALLEST_FONT, f64::from(max))),
        OptionKind::Number { min, max, .. } => Some((f64::from(min), f64::from(max))),
        _ => None,
    }
}

fn is_somewhere(shape: &Shape) -> bool {
    let is_near = |side: f32| side.abs() < FARTHEST;
    let is_inside = |point: &Point| is_near(point.x) && is_near(point.y);
    match &shape.geometry {
        Geometry::Anchor(at) => is_inside(at),
        Geometry::TwoPoints { from, to } => is_inside(from) && is_inside(to),
        Geometry::Polyline(points) => points.iter().all(is_inside),
        Geometry::Box(bounds) => [bounds.x, bounds.y, bounds.width, bounds.height]
            .into_iter()
            .all(is_near),
    }
}

fn middle_of_all(spots: &[Spot]) -> Option<Spot> {
    let count = f64::from(u32::try_from(spots.len()).ok()?);
    let sum = |side: fn(&Spot) -> f64| spots.iter().map(side).sum::<f64>() / count;
    (count > 0.0).then(|| Spot {
        x: sum(|spot| spot.x),
        y: sum(|spot| spot.y),
    })
}

fn area_of(corners: &[Spot]) -> f64 {
    let next = corners.iter().cycle().skip(1);
    let turns = corners.iter().zip(next);
    turns
        .map(|(one, other)| one.x * other.y - other.x * one.y)
        .sum::<f64>()
        .abs()
        / 2.0
}

fn corners_of(shape: &Shape) -> Option<[Point; 4]> {
    let Geometry::Box(bounds) = shape.geometry else {
        return None;
    };
    let pivot = shape_pivot(shape, None)?;
    let (right, bottom) = (bounds.x + bounds.width, bounds.y + bounds.height);
    let corners = [
        (bounds.x, bounds.y),
        (right, bounds.y),
        (right, bottom),
        (bounds.x, bottom),
    ];
    Some(corners.map(|(x, y)| rotate_point(Point { x, y }, pivot, rotation_of(shape))))
}

fn center_of(points: &[Point]) -> Option<Spot> {
    let spots: Vec<Spot> = points.iter().map(|point| Spot::of(*point)).collect();
    middle_of_all(&spots)
}

fn held_by(shape: &Shape, extent: TextExtent) -> Vec<Spot> {
    match &shape.geometry {
        Geometry::TwoPoints { from, to } => vec![Spot::of(*from), Spot::of(*to)],
        Geometry::Polyline(points) => center_of(points).into_iter().collect(),
        _ => middle_of(shape, extent).map(Spot::of).into_iter().collect(),
    }
}

fn what_the_first_holds(shape: &Shape, extent: TextExtent) -> Vec<Held> {
    let on = Ground::Image(Capture::First);
    let held = held_by(shape, extent).into_iter();
    held.map(|spot| Held { spot, on }).collect()
}

fn overlap(one: Rect, other: Rect) -> bool {
    one.x < other.x + other.width
        && other.x < one.x + one.width
        && one.y < other.y + other.height
        && other.y < one.y + one.height
}

fn middle_of(shape: &Shape, extent: TextExtent) -> Option<Point> {
    let extent = (shape.kind == "text").then(|| extent(shape));
    match shape.geometry {
        Geometry::Anchor(at) => shape_pivot(shape, extent).or(Some(at)),
        _ => shape_pivot(shape, extent),
    }
}

pub(super) fn carried(shape: &Shape, from: Pose, to: Pose, extent: TextExtent) -> Shape {
    if from == to {
        return shape.clone();
    }
    let there = |point: Point| from.carried(Spot::of(point), to).point();
    match &shape.geometry {
        Geometry::TwoPoints { from, to } => shape.with_geometry(Geometry::TwoPoints {
            from: there(*from),
            to: there(*to),
        }),
        Geometry::Polyline(points) => {
            let points = points.iter().map(|point| there(*point)).collect();
            shape.with_geometry(Geometry::Polyline(points))
        }
        Geometry::Box(bounds) => {
            let ratio = narrow(to.scale / from.scale);
            let middle = there(Point {
                x: bounds.x + bounds.width / 2.0,
                y: bounds.y + bounds.height / 2.0,
            });
            let (width, height) = (bounds.width * ratio, bounds.height * ratio);
            let moved = shape.with_geometry(Geometry::Box(Rect {
                x: middle.x - width / 2.0,
                y: middle.y - height / 2.0,
                width,
                height,
            }));
            turned(&moved, from, to)
        }
        Geometry::Anchor(_) => {
            let Some(middle) = middle_of(shape, extent) else {
                return shape.clone();
            };
            let seen = there(middle);
            let moved = translated(shape, seen.x - middle.x, seen.y - middle.y);
            turned(&moved, from, to)
        }
    }
}

fn turned(shape: &Shape, from: Pose, to: Pose) -> Shape {
    let change = narrow(to.tilt - from.tilt);
    if change == 0.0 || !turns_by_option(shape) {
        return shape.clone();
    }
    let mut degrees = rotation_of(shape) + change;
    if degrees > HALF_TURN {
        degrees -= WHOLE_TURN;
    } else if degrees <= -HALF_TURN {
        degrees += WHOLE_TURN;
    }
    shape.with_option("rotation", number_to_value(degrees))
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a place on the final image fits easily in f32"
)]
fn narrow(value: f64) -> f32 {
    value as f32
}

pub(super) fn pixels(length: u32) -> f32 {
    f32::from(u16::try_from(length).unwrap_or(u16::MAX))
}

impl Shape {
    fn resting(&self) -> Option<Resting> {
        serde_json::from_value(self.options.get(RESTS_ON)?.clone()).ok()
    }

    fn is_shrunk(&self) -> bool {
        let spec = self.definition().and_then(|it| it.spec(FONT_SIZE));
        spec.and_then(|spec| self.shrunk_number(spec)).is_some()
    }

    pub(super) fn shrunk_number(&self, spec: &OptionSpec) -> Option<f32> {
        let OptionKind::Number { min, .. } = spec.kind else {
            return None;
        };
        if spec.id != FONT_SIZE || !self.is_away() {
            return None;
        }
        let size = self.options.get(FONT_SIZE)?.as_f64()?;
        (size < f64::from(min)).then(|| narrow(size.max(SMALLEST_FONT)))
    }

    pub(super) fn is_away(&self) -> bool {
        self.options.get(RESTS_ON).is_some()
    }

    fn resting_on(&self, resting: &Resting) -> Self {
        let place = serde_json::to_value(resting).unwrap_or(Value::Null);
        self.with_option(RESTS_ON, place)
    }

    pub(super) fn resting_nowhere(&self) -> Self {
        let mut shape = self.clone();
        shape.options.forget(RESTS_ON);
        if self.is_shrunk() {
            let readable = shape.number(FONT_SIZE);
            shape.options.set(FONT_SIZE, number_to_value(readable));
        }
        shape
    }

    pub(super) fn is_waiting(&self) -> bool {
        self.resting()
            .is_some_and(|resting| resting.shown_in.is_some())
    }

    pub(super) fn waiting_like(&self, other: &Self) -> Self {
        if other.is_waiting() {
            self.resting_like(other)
        } else {
            self.clone()
        }
    }

    pub(super) fn resting_like(&self, other: &Self) -> Self {
        match other.options.get(RESTS_ON) {
            Some(place) => self.with_option(RESTS_ON, place.clone()),
            None => self.clone(),
        }
    }
}

impl AnnotationDocument {
    pub(crate) fn without_remembered_places(&self) -> Self {
        let mut document = self.clone();
        for object in &mut document.objects {
            if let ObjectContent::Known { shape, .. } = &mut object.content {
                *shape = shape.resting_nowhere();
            }
        }
        document
    }

    fn shown_area(&self, picture: Option<(u32, u32)>) -> Option<Crop> {
        self.crop.or_else(|| {
            picture.map(|(width, height)| Crop {
                x: 0,
                y: 0,
                width,
                height,
            })
        })
    }

    #[must_use]
    pub fn canvas(&self, picture: Option<(u32, u32)>) -> Option<Rect> {
        Some(final_canvas(
            self.shown_area(picture)?,
            self.shown_dressing(),
        ))
    }

    pub(super) fn straight_captures(&self, picture: Option<(u32, u32)>) -> [Option<Rect>; 2] {
        let Some(area) = self.shown_area(picture) else {
            return [None, None];
        };
        Arrangement::of(self, picture, None).map_or([None, None], |arrangement| {
            arrangement.straight_captures(area)
        })
    }

    pub(super) fn pose_of_the_first(&self, picture: Option<(u32, u32)>) -> Option<Pose> {
        let area = self.shown_area(picture)?;
        Some(Card::first(area, self.shown_dressing()).pose).filter(|pose| pose.is_tilted())
    }

    #[must_use]
    pub fn laid_flat(&self, picture: (u32, u32), extent: TextExtent) -> Self {
        let mut document = self.undressed();
        if let Some(pose) = self.pose_of_the_first(Some(picture)) {
            document.change_shapes(|shape| carried(shape, pose, Pose::FLAT, extent));
        }
        document
    }
}
