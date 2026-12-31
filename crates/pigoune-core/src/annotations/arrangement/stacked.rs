use serde::{Deserialize, Serialize};
use serde_json::Map;

use super::super::geometry::{rotate_point, rotation_of, shape_bounds, unturned_box};
use super::super::{Point, Rect, Shape};
use super::{Arrangement, Capture, Ground, Limits, Resting, Spot, TextExtent, area_of};

const COVERED_SHARE: f64 = 0.25;
const SAME_PLACE: f64 = 0.01;

#[derive(Debug, Clone)]
pub(in crate::annotations) struct Layer {
    pub id: u32,
    pub shape: Shape,
    pub is_cut: bool,
    pub is_shown: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Stack {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    followed: Option<Met>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    met: Vec<Met>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Met {
    id: u32,
    corners: Vec<Spot>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    is_placed: bool,
}

#[derive(Debug, Clone)]
pub(in crate::annotations) struct Standing {
    pub(super) resting: Resting,
    pub(super) is_cut: bool,
    pub(super) is_led: bool,
    pub(super) is_leading: bool,
}

impl Resting {
    fn capture(&self) -> Option<Capture> {
        let first = self.at.first()?.on;
        let Ground::Image(capture) = first else {
            return None;
        };
        let is_alone = self.at.iter().all(|at| at.on == first);
        is_alone.then_some(capture)
    }

    fn has_left_like(&self, other: &Self) -> bool {
        let is_left_alike = match (&self.left, &other.left) {
            (None, None) => true,
            (Some(one), Some(other)) => {
                one.shown_in == other.shown_in && one.resting.has_left_like(&other.resting)
            }
            _ => false,
        };
        is_left_alike && self.shown_in == other.shown_in
    }

    fn is_held_like(&self, other: &Self) -> bool {
        let is_left_alike = match (&self.left, &other.left) {
            (Some(one), Some(other)) => one.resting.is_held_like(&other.resting),
            _ => true,
        };
        is_left_alike && self.has_left_like(other) && self.home == other.home && self.at == other.at
    }
}

#[derive(Debug, Clone)]
pub(in crate::annotations) struct Ties {
    leaders: Vec<Option<usize>>,
    placed: Vec<Vec<usize>>,
}

struct Patch {
    corners: [Point; 4],
    straight: Rect,
    pivot: Point,
    turn: f32,
}

struct Candidate {
    index: usize,
    is_whole: bool,
    area: f64,
}

struct Pile<'a> {
    arrangement: &'a Arrangement,
    layers: &'a [Layer],
    patches: Vec<Option<Patch>>,
    extent: TextExtent<'a>,
}

impl Met {
    fn with(index: usize, pile: &Pile) -> Self {
        Self {
            id: pile.layers[index].id,
            corners: pile.corners(index),
            is_placed: false,
        }
    }

    fn found_in(&self, pile: &Pile, follower: usize) -> Option<usize> {
        let found = pile.layers.iter().position(|layer| layer.id == self.id)?;
        let is_in_order = (found < follower) == pile.layers[follower].shape.hides_content();
        let corners = pile.corners(found);
        let is_near = |(one, other): (&Spot, &Spot)| {
            (one.x - other.x).abs() < SAME_PLACE && (one.y - other.y).abs() < SAME_PLACE
        };
        let is_untouched = pile.layers[found].is_shown
            && self.corners.len() == corners.len()
            && self.corners.iter().zip(&corners).all(is_near);
        (is_in_order && is_untouched).then_some(found)
    }
}

impl Layer {
    fn hides(&self) -> bool {
        self.is_shown && !self.is_cut && self.shape.hides_content()
    }

    fn is_a_picture(&self) -> bool {
        self.shape.kind == "picture"
    }

    fn can_be_read(&self) -> bool {
        matches!(self.shape.kind.as_str(), "text" | "bubble" | "picture")
    }

    fn patch(&self, extent: TextExtent) -> Option<Patch> {
        let extent = (self.shape.kind == "text").then(|| extent(&self.shape));
        let straight = unturned_box(&self.shape, extent).or_else(|| shape_bounds(&self.shape))?;
        let pivot = Point {
            x: straight.x + straight.width / 2.0,
            y: straight.y + straight.height / 2.0,
        };
        let turn = rotation_of(&self.shape);
        let (right, bottom) = (straight.x + straight.width, straight.y + straight.height);
        let corners = [
            (straight.x, straight.y),
            (right, straight.y),
            (right, bottom),
            (straight.x, bottom),
        ];
        Some(Patch {
            corners: corners.map(|(x, y)| rotate_point(Point { x, y }, pivot, turn)),
            straight,
            pivot,
            turn,
        })
    }
}

impl Patch {
    fn limits(&self) -> Limits {
        let (x, y) = (f64::from(self.straight.x), f64::from(self.straight.y));
        Limits {
            left: x,
            top: y,
            right: x + f64::from(self.straight.width),
            bottom: y + f64::from(self.straight.height),
        }
    }

    fn straightened(&self, point: Point) -> Spot {
        Spot::of(rotate_point(point, self.pivot, -self.turn))
    }

    fn holds(&self, point: Point) -> bool {
        self.limits().distance_to(self.straightened(point)) <= 0.0
    }

    fn area(&self) -> f64 {
        f64::from(self.straight.width) * f64::from(self.straight.height)
    }

    fn covered_area(&self, other: &Self) -> f64 {
        let corners = other.corners.map(|corner| self.straightened(corner));
        area_of(&self.limits().shared_with(corners.to_vec()))
    }

    fn covers(&self, other: &Self) -> bool {
        other.corners.iter().all(|corner| self.holds(*corner))
    }
}

impl<'a> Pile<'a> {
    fn new(arrangement: &'a Arrangement, layers: &'a [Layer], extent: TextExtent<'a>) -> Self {
        let is_simple =
            !arrangement.is_dressed && !layers.iter().any(|layer| layer.shape.is_away());
        let is_flat = is_simple || !layers.iter().any(Layer::hides);
        let patches = layers
            .iter()
            .map(|layer| layer.patch(extent).filter(|_| !is_flat));
        Self {
            arrangement,
            layers,
            patches: patches.collect(),
            extent,
        }
    }

    fn corners(&self, index: usize) -> Vec<Spot> {
        let patch = self.patches[index].iter();
        patch
            .flat_map(|patch| patch.corners.map(Spot::of))
            .collect()
    }

    fn stack(&self, index: usize) -> Option<Stack> {
        self.layers[index].shape.resting()?.stack
    }

    fn known_leader(&self, index: usize) -> Option<usize> {
        self.stack(index)?.followed?.found_in(self, index)
    }

    fn standing_alone(&self, index: usize) -> Resting {
        let layer = &self.layers[index];
        let known = layer.shape.resting().filter(|known| {
            let followed = known
                .stack
                .as_ref()
                .and_then(|stack| stack.followed.as_ref());
            known.shown_in.is_some()
                || followed.is_none_or(|followed| followed.found_in(self, index).is_some())
        });
        let alone = known.unwrap_or_else(|| {
            self.arrangement
                .freshly_resting(&layer.shape, layer.is_cut, self.extent)
        });
        Resting {
            stack: None,
            ..alone
        }
    }

    fn move_alike(&self, index: usize, other: usize) -> bool {
        let (one, other) = (self.standing_alone(index), self.standing_alone(other));
        one.is_held_like(&other)
            || (one.capture().is_some()
                && one.capture() == other.capture()
                && one.has_left_like(&other))
    }

    fn candidates(&self, index: usize) -> Vec<Candidate> {
        let layer = &self.layers[index];
        let Some(patch) = self.patches[index].as_ref().filter(|_| !layer.is_cut) else {
            return Vec::new();
        };
        if layer.shape.hides_content() {
            let below = (0..index).rev().filter(|_| layer.is_shown);
            let pictures = below.filter(|below| {
                let picture = &self.layers[*below];
                let holds = |below: &Patch| below.holds(patch.pivot);
                picture.is_a_picture()
                    && picture.is_shown
                    && !picture.is_cut
                    && self.patches[*below].as_ref().is_some_and(holds)
            });
            return pictures
                .map(|index| Candidate {
                    index,
                    is_whole: true,
                    area: patch.area(),
                })
                .collect();
        }
        let above = (index + 1..self.layers.len()).filter(|above| self.layers[*above].hides());
        let masks = above.filter_map(|above| {
            let mask = self.patches[above].as_ref()?;
            let (is_whole, area) = (mask.covers(patch), mask.covered_area(patch));
            let is_covered = is_whole
                || (layer.can_be_read()
                    && area > COVERED_SHARE * mask.area().min(patch.area())
                    && self.standing_alone(index).capture().is_none());
            is_covered.then_some(Candidate {
                index: above,
                is_whole,
                area,
            })
        });
        masks.collect()
    }

    fn picture_below(&self, index: usize) -> Option<usize> {
        self.known_leader(index).or_else(|| {
            let news = self.news(index);
            news.first().map(|candidate| candidate.index)
        })
    }

    fn news(&self, index: usize) -> Vec<Candidate> {
        let stack = self.stack(index);
        let has_a_leader = self.known_leader(index).is_some();
        let met = stack.into_iter().flat_map(|stack| stack.met);
        let set_aside: Vec<usize> = met
            .filter(|met| has_a_leader || !met.is_placed)
            .filter_map(|met| met.found_in(self, index))
            .collect();
        let mut news = self.candidates(index);
        news.retain(|candidate| !set_aside.contains(&candidate.index));
        news
    }

    fn offers(&self, index: usize, leaders: &[Option<usize>]) -> Vec<Candidate> {
        let is_a_mask = self.layers[index].shape.hides_content();
        let carries = leaders.contains(&Some(index));
        let mut offers = self.news(index);
        offers.retain(|offer| {
            (is_a_mask || !carries || offer.is_whole) && !leads_to(leaders, offer.index, index)
        });
        offers
    }

    fn placed_by_the_user(&self, index: usize, leaders: &[Option<usize>]) -> Vec<usize> {
        let stack = self.stack(index);
        let met = stack.into_iter().flat_map(|stack| stack.met);
        let known = met
            .filter(|met| met.is_placed)
            .filter_map(|met| met.found_in(self, index));
        let offers = self.offers(index, leaders).into_iter();
        let offers = offers
            .map(|offer| offer.index)
            .filter(|other| !self.layers[*other].shape.is_waiting());
        known.chain(offers).collect()
    }

    fn mask_above(&self, index: usize, leaders: &[Option<usize>]) -> Option<usize> {
        let known = self.known_leader(index);
        let lost_its_mask = known.is_none()
            && self
                .stack(index)
                .is_some_and(|stack| stack.followed.is_some());
        let can_wait = self.layers[index].shape.is_waiting() || lost_its_mask;
        let known = known.filter(|mask| !leads_to(leaders, *mask, index));
        let news = self.offers(index, leaders).into_iter();
        let news = news.filter(|offer| can_wait || !self.layers[offer.index].shape.is_waiting());
        let best = news.max_by(|one, other| {
            let is_beside = |offer: &Candidate| self.move_alike(index, offer.index);
            let wholes = one.is_whole.cmp(&other.is_whole);
            wholes
                .then_with(|| is_beside(one).cmp(&is_beside(other)))
                .then_with(|| one.area.round().total_cmp(&other.area.round()))
        });
        let covers = |mask: usize| {
            let patches = self.patches[mask]
                .as_ref()
                .zip(self.patches[index].as_ref());
            patches.is_some_and(|(mask, patch)| mask.covers(patch))
        };
        match (known, best) {
            (Some(known), Some(best)) if best.is_whole && !covers(known) => Some(best.index),
            (Some(known), _) => Some(known),
            (None, best) => best.map(|best| best.index),
        }
    }

    fn leaders(&self) -> Vec<Option<usize>> {
        let is_a_mask = |index: usize| self.layers[index].shape.hides_content();
        let all = 0..self.layers.len();
        let below = |index: usize| self.picture_below(index).filter(|_| is_a_mask(index));
        let mut leaders: Vec<Option<usize>> = all.clone().map(below).collect();
        for index in all.clone().filter(|index| !is_a_mask(*index)) {
            leaders[index] = self.mask_above(index, &leaders);
        }
        all.map(|index| {
            leaders[index].filter(|leader| {
                let next = |index: &usize| leaders[*index];
                let first = std::iter::successors(Some(*leader), next).last();
                self.known_leader(index) == Some(*leader)
                    || first.is_none_or(|first| !self.move_alike(index, first))
            })
        })
        .collect()
    }

    fn resting_with(&self, index: usize, leaders: &[Option<usize>]) -> Resting {
        let Some(leader) = leaders[index] else {
            return self.standing_alone(index);
        };
        let layer = &self.layers[index];
        let lead = self.resting_with(leader, leaders);
        let known = layer.shape.resting();
        if let Some(known) = known.filter(|known| known.is_held_like(&lead)) {
            return Resting {
                stack: None,
                ..known
            };
        }
        Resting {
            lengths: Map::new(),
            hides_both: self.arrangement.hides_both(&layer.shape, layer.is_cut),
            ..lead
        }
    }
}

fn leads_to(leaders: &[Option<usize>], from: usize, to: usize) -> bool {
    std::iter::successors(Some(from), |index| leaders[*index]).any(|index| index == to)
}

impl Arrangement {
    pub(in crate::annotations) fn standings(
        &self,
        layers: &[Layer],
        extent: TextExtent,
    ) -> (Vec<Standing>, Ties) {
        let pile = Pile::new(self, layers, extent);
        let leaders = pile.leaders();
        let standings = (0..layers.len())
            .map(|index| Standing {
                resting: pile.resting_with(index, &leaders),
                is_cut: layers[index].is_cut,
                is_led: leaders[index].is_some(),
                is_leading: !layers[index].is_cut && leaders.contains(&Some(index)),
            })
            .collect();
        let placed = (0..layers.len()).map(|index| pile.placed_by_the_user(index, &leaders));
        let placed = placed.collect();
        (standings, Ties { leaders, placed })
    }

    pub(in crate::annotations) fn with_what_is_stacked(
        &self,
        layers: &[Layer],
        ties: &Ties,
        extent: TextExtent,
    ) -> Vec<Shape> {
        let pile = Pile::new(self, layers, extent);
        let marked = layers.iter().enumerate().map(|(index, layer)| {
            let leader = ties.leaders[index];
            let placed = &ties.placed[index];
            let is_a_mask = layer.shape.hides_content();
            let mut others: Vec<usize> = pile
                .candidates(index)
                .into_iter()
                .map(|candidate| candidate.index)
                .filter(|other| placed.contains(other) || !pile.move_alike(index, *other))
                .collect();
            others.extend(placed.iter().filter(|_| !is_a_mask));
            others.sort_unstable();
            others.dedup();
            let others = others.into_iter();
            let met = others.filter(|other| leader != Some(*other));
            let met = met.map(|other| Met {
                is_placed: placed.contains(&other),
                ..Met::with(other, &pile)
            });
            let met: Vec<Met> = met.collect();
            let known = layer.shape.resting();
            if known.is_none() && met.is_empty() {
                return layer.shape.clone();
            }
            let followed = leader.map(|leader| Met::with(leader, &pile));
            let stack = Some(Stack { followed, met });
            let stack = stack.filter(|stack| stack.followed.is_some() || !stack.met.is_empty());
            let resting = known.unwrap_or_else(|| pile.standing_alone(index));
            layer.shape.resting_on(&Resting { stack, ..resting })
        });
        marked.collect()
    }
}
