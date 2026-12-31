use super::geometry::{self, Handle};
use super::options::number_to_value;
use super::session::EditSession;
use super::snapping::{self, Guide, Snapping};
use super::tools::{GeometryKind, ToolDefinition};

use super::{Options, Point, Rect, Shape};

const ROTATION_STEP: f32 = 15.0;
const STILL_SHARE_OF_REACH: f32 = 1.0 / 3.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tool {
    Select,
    Draw(&'static ToolDefinition),
    Place,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorKind {
    Default,
    Crosshair,
    Move,
    Resize(Handle),
}

#[derive(Debug, Clone)]
enum State {
    Idle,
    Drawing {
        definition: &'static ToolDefinition,
        from: Point,
        options: Options,
        points: Vec<Point>,
        is_straight: bool,
    },
    Moving {
        id: u32,
        origin: Point,
        original: Shape,
    },
    MovingTogether {
        origin: Point,
        bounds: Rect,
    },
    Resizing {
        handle: Handle,
        original: Shape,
        grabbed: (f32, f32),
    },
    Rotating {
        original: Shape,
        pivot: Point,
        grabbed: f32,
        applied: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    Across,
    Down,
}

impl Axis {
    fn followed_by(dx: f32, dy: f32) -> Self {
        if dx.abs() >= dy.abs() {
            Self::Across
        } else {
            Self::Down
        }
    }

    fn kept(axis: Option<Self>, dx: f32, dy: f32) -> (f32, f32) {
        match axis {
            Some(Self::Across) => (dx, 0.0),
            Some(Self::Down) => (0.0, dy),
            None => (dx, dy),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RigidFrame {
    pub bounds: Rect,
    pub handle: Point,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turning {
    pub pivot: Point,
    pub degrees: f32,
    pub rigid: Option<RigidFrame>,
}

#[derive(Debug, Clone, Copy)]
enum StillClick {
    KeepsOnly(u32),
    TakesAway(u32),
}

#[derive(Debug, Clone)]
pub struct Interaction {
    state: State,
    still_click: Option<StillClick>,
    pending: Option<Shape>,
    still_at: Option<Point>,
    still_radius: f32,
    constrained: bool,
    temporary_select: bool,
    snapping: Option<Snapping>,
    guides: Vec<Guide>,
}

impl Default for Interaction {
    fn default() -> Self {
        Self {
            state: State::Idle,
            still_click: None,
            pending: None,
            still_at: None,
            still_radius: 0.0,
            constrained: false,
            temporary_select: false,
            snapping: None,
            guides: Vec::new(),
        }
    }
}

impl Interaction {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_constrained(&mut self, constrained: bool) {
        self.constrained = constrained;
    }

    pub fn set_temporary_select(&mut self, temporary: bool) {
        self.temporary_select = temporary;
    }

    #[must_use]
    pub fn acts_as_select(&self, tool: Tool) -> bool {
        tool == Tool::Select || (self.temporary_select && tool != Tool::Unsupported)
    }

    pub fn set_snapping(&mut self, snapping: Option<Snapping>) {
        self.snapping = snapping;
    }

    #[must_use]
    pub fn guides(&self) -> &[Guide] {
        &self.guides
    }

    #[must_use]
    pub fn pending(&self) -> Option<&Shape> {
        self.pending.as_ref()
    }

    #[must_use]
    pub fn turning(&self, reach: f32) -> Option<Turning> {
        let State::Rotating {
            original,
            pivot,
            applied,
            ..
        } = &self.state
        else {
            return None;
        };
        let rigid = if geometry::turns_by_option(original) {
            None
        } else {
            geometry::shape_bounds(original)
                .zip(geometry::rotation_handle(original, None, reach))
                .map(|(bounds, handle)| RigidFrame {
                    bounds,
                    handle: geometry::rotate_point(handle, *pivot, *applied),
                })
        };
        Some(Turning {
            pivot: *pivot,
            degrees: *applied,
            rigid,
        })
    }

    #[must_use]
    pub fn is_active(&self) -> bool {
        !matches!(self.state, State::Idle)
    }

    pub fn press(
        &mut self,
        session: &mut EditSession,
        tool: Tool,
        options: &Options,
        point: Point,
        reach: f32,
    ) -> bool {
        self.cancel(session);
        session.settle_open_gesture();
        self.still_radius = reach * STILL_SHARE_OF_REACH;
        if self.acts_as_select(tool) {
            self.still_at = Some(point);
            if self.temporary_select && tool == Tool::Select {
                return self.press_to_gather(session, point, reach);
            }
            return self.press_select(session, point, reach);
        }
        match tool {
            Tool::Draw(definition) => {
                self.state = State::Drawing {
                    definition,
                    from: point,
                    options: options.clone(),
                    points: vec![point],
                    is_straight: self.constrained && definition.geometry == GeometryKind::Polyline,
                };
                self.pending = geometry::shape_from_anchor(definition, point, options);
                true
            }
            _ => false,
        }
    }

    fn press_select(&mut self, session: &mut EditSession, point: Point, reach: f32) -> bool {
        if let Some((id, handle)) = handle_at(session, point, reach) {
            if session.begin_change(id)
                && let Some(original) = session.shape_of(id).cloned()
            {
                self.state = if handle == Handle::Rotate {
                    rotating_from(session, original, point)
                } else {
                    State::Resizing {
                        handle,
                        grabbed: grabbed_beside(session, &original, handle, point),
                        original,
                    }
                };
            }
            return true;
        }
        if let Some(id) = session.pick(point, reach) {
            if session.is_a_group() && session.selection().contains(&id) {
                self.still_click = Some(StillClick::KeepsOnly(id));
                self.begin_moving_together(session, point);
            } else {
                session.select(Some(id));
                self.begin_move(session, id, point);
            }
            return true;
        }
        session.select(None);
        false
    }

    fn press_to_gather(&mut self, session: &mut EditSession, point: Point, reach: f32) -> bool {
        if let Some((id, _)) = handle_at(session, point, reach) {
            self.still_click = Some(StillClick::TakesAway(id));
            return self.press_select(session, point, reach);
        }
        let Some(id) = session.pick(point, reach) else {
            return false;
        };
        if session.selection().contains(&id) {
            self.still_click = Some(StillClick::TakesAway(id));
        } else {
            session.toggle_in_selection(id);
        }
        if session.is_a_group() {
            self.begin_moving_together(session, point);
        } else {
            self.begin_move(session, id, point);
        }
        true
    }

    fn begin_moving_together(&mut self, session: &mut EditSession, origin: Point) {
        if let Some(bounds) = session.group_bounds()
            && session.begin_moving_together()
        {
            self.state = State::MovingTogether { origin, bounds };
        }
    }

    fn begin_move(&mut self, session: &mut EditSession, id: u32, point: Point) {
        if session.begin_change(id)
            && let Some(original) = session.shape_of(id).cloned()
        {
            self.state = State::Moving {
                id,
                origin: point,
                original,
            };
        }
    }

    pub fn drag(&mut self, session: &mut EditSession, point: Point) {
        let still_radius = self.still_radius;
        if self
            .still_at
            .is_some_and(|start| farthest_side(start, point) < still_radius || start == point)
        {
            return;
        }
        self.still_at = None;
        let constrained = self.constrained;
        let snapping = self.snapping;
        match &mut self.state {
            State::Idle => {}
            State::Drawing {
                definition,
                from,
                options,
                points,
                is_straight,
            } => {
                if definition.geometry == GeometryKind::Anchor {
                    self.pending = geometry::shape_from_anchor(definition, point, options);
                } else if definition.geometry == GeometryKind::Polyline {
                    gather_stroke(points, point, *is_straight, constrained);
                    self.pending = geometry::shape_from_points(definition, points, options, false);
                } else {
                    let end = if constrained {
                        geometry::constrained_end(*from, point, definition.geometry)
                    } else {
                        point
                    };
                    self.pending = (farthest_side(*from, end) >= still_radius)
                        .then(|| geometry::shape_from_drag(definition, *from, end, options))
                        .flatten();
                }
            }
            State::Moving {
                id,
                origin,
                original,
            } => {
                let (dx, dy) = (point.x - origin.x, point.y - origin.y);
                let axis = constrained.then(|| Axis::followed_by(dx, dy));
                let (dx, dy) = Axis::kept(axis, dx, dy);
                let moved = geometry::translated(original, dx, dy);
                let (moved, guides) = snapped(session, *id, moved, snapping, axis);
                self.guides = guides;
                session.preview(moved);
            }
            State::MovingTogether { origin, bounds } => {
                let (dx, dy) = (point.x - origin.x, point.y - origin.y);
                let axis = constrained.then(|| Axis::followed_by(dx, dy));
                let (dx, dy) = Axis::kept(axis, dx, dy);
                let moved = Rect {
                    x: bounds.x + dx,
                    y: bounds.y + dy,
                    ..*bounds
                };
                let (more, guides) = snapped_together(session, moved, snapping, axis);
                self.guides = guides;
                session.preview_moving_together(dx + more.0, dy + more.1);
            }
            State::Rotating {
                original,
                pivot,
                grabbed,
                applied,
            } => {
                let change = angle_to(*pivot, point) - *grabbed;
                let (turned, degrees) = turned_by(original, *pivot, change, constrained);
                *applied = degrees;
                session.preview(turned);
            }
            State::Resizing {
                handle,
                original,
                grabbed,
            } => {
                let extent = session.text_extent(original);
                let mut point = Point {
                    x: point.x + grabbed.0,
                    y: point.y + grabbed.1,
                };
                if constrained || original.is_a_picture() {
                    point = geometry::proportional_target(original, *handle, point);
                }
                session.preview(geometry::resized_with_extent(
                    original, *handle, point, extent,
                ));
            }
        }
    }

    pub fn release(&mut self, session: &mut EditSession, point: Point) -> Option<u32> {
        self.drag(session, point);
        let never_moved = self.still_at.take().is_some();
        let mut created = None;
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Idle => {}
            State::Drawing {
                definition,
                options,
                points,
                ..
            } => {
                let finished = if definition.geometry == GeometryKind::Polyline {
                    geometry::shape_from_points(definition, &points, &options, true)
                } else {
                    self.pending.take()
                };
                if let Some(shape) = finished {
                    created = Some(session.add(shape));
                }
            }
            State::Moving { .. }
            | State::MovingTogether { .. }
            | State::Resizing { .. }
            | State::Rotating { .. } => {
                session.end_change();
            }
        }
        match self.still_click.take().filter(|_| never_moved) {
            Some(StillClick::KeepsOnly(id)) => session.select(Some(id)),
            Some(StillClick::TakesAway(id)) => {
                session.toggle_in_selection(id);
            }
            None => {}
        }
        self.pending = None;
        self.guides.clear();
        created
    }

    pub fn straighten(
        &mut self,
        session: &mut EditSession,
        tool: Tool,
        point: Point,
        reach: f32,
    ) -> bool {
        self.cancel(session);
        self.acts_as_select(tool)
            && matches!(handle_at(session, point, reach), Some((_, Handle::Curve)))
            && session.set_option_on_selected("curve", number_to_value(0.0))
    }

    pub fn cancel(&mut self, session: &mut EditSession) {
        if matches!(
            self.state,
            State::Moving { .. }
                | State::MovingTogether { .. }
                | State::Resizing { .. }
                | State::Rotating { .. }
        ) {
            session.cancel_change();
        }
        self.state = State::Idle;
        self.still_click = None;
        self.pending = None;
        self.still_at = None;
        self.guides.clear();
    }

    #[must_use]
    pub fn cursor(
        &self,
        session: &EditSession,
        tool: Tool,
        point: Point,
        reach: f32,
    ) -> CursorKind {
        if tool == Tool::Unsupported {
            return CursorKind::Default;
        }
        if !self.acts_as_select(tool) {
            return CursorKind::Crosshair;
        }
        if let Some((_, handle)) = handle_at(session, point, reach) {
            CursorKind::Resize(handle)
        } else if session.pick(point, reach).is_some() {
            CursorKind::Move
        } else {
            CursorKind::Default
        }
    }
}

fn gather_stroke(points: &mut Vec<Point>, point: Point, is_straight: bool, constrained: bool) {
    if !is_straight {
        if geometry::next_stroke_point(points, point) {
            points.push(point);
        }
        return;
    }
    points.truncate(1);
    if let Some(from) = points.first().copied() {
        points.push(if constrained {
            geometry::constrained_end(from, point, GeometryKind::TwoPoints)
        } else {
            point
        });
    }
}

fn farthest_side(from: Point, to: Point) -> f32 {
    (to.x - from.x).abs().max((to.y - from.y).abs())
}

fn angle_to(pivot: Point, point: Point) -> f32 {
    (point.y - pivot.y).atan2(point.x - pivot.x).to_degrees()
}

fn turned_by(original: &Shape, pivot: Point, change: f32, constrained: bool) -> (Shape, f32) {
    let stepped = |degrees: f32| {
        if constrained {
            (degrees / ROTATION_STEP).round() * ROTATION_STEP
        } else {
            degrees
        }
    };
    if geometry::turns_by_option(original) {
        let degrees = half_turn_range(stepped(geometry::rotation_of(original) + change));
        let turned = original.with_option("rotation", number_to_value(degrees));
        (turned, degrees)
    } else {
        let change = stepped(change);
        let turned = geometry::turned_points(original, pivot, change);
        (turned, half_turn_range(change))
    }
}

fn half_turn_range(degrees: f32) -> f32 {
    let mut turned = degrees % 360.0;
    if turned > 180.0 {
        turned -= 360.0;
    } else if turned <= -180.0 {
        turned += 360.0;
    }
    turned
}

fn rotating_from(session: &EditSession, original: Shape, point: Point) -> State {
    let extent = (original.kind == "text").then(|| session.text_extent(&original));
    match geometry::shape_pivot(&original, extent) {
        Some(pivot) => State::Rotating {
            grabbed: angle_to(pivot, point),
            applied: geometry::rotation_of(&original),
            original,
            pivot,
        },
        None => State::Idle,
    }
}

fn grabbed_beside(
    session: &EditSession,
    shape: &Shape,
    handle: Handle,
    point: Point,
) -> (f32, f32) {
    let extent = (shape.kind == "text").then(|| session.text_extent(shape));
    geometry::handles_with_extent(shape, extent)
        .into_iter()
        .find(|(candidate, _)| *candidate == handle)
        .map_or((0.0, 0.0), |(_, at)| (at.x - point.x, at.y - point.y))
}

fn snapped(
    session: &EditSession,
    moving: u32,
    shape: Shape,
    snapping: Option<Snapping>,
    axis: Option<Axis>,
) -> (Shape, Vec<Guide>) {
    let (Some(snapping), Some(bounds)) = (snapping, geometry::shape_bounds(&shape)) else {
        return (shape, Vec::new());
    };
    if geometry::rotation_of(&shape).abs() > f32::EPSILON {
        return (shape, Vec::new());
    }
    let ((dx, dy), guides) = shift_to_snap(session, &[moving], bounds, snapping, axis);
    (geometry::translated(&shape, dx, dy), guides)
}

fn snapped_together(
    session: &EditSession,
    bounds: Rect,
    snapping: Option<Snapping>,
    axis: Option<Axis>,
) -> ((f32, f32), Vec<Guide>) {
    let is_turned = |shape: &&Shape| geometry::rotation_of(shape).abs() > f32::EPSILON;
    let Some(snapping) = snapping.filter(|_| !session.selected_shapes().iter().any(is_turned))
    else {
        return ((0.0, 0.0), Vec::new());
    };
    shift_to_snap(session, &session.selection(), bounds, snapping, axis)
}

fn shift_to_snap(
    session: &EditSession,
    moving: &[u32],
    bounds: Rect,
    snapping: Snapping,
    axis: Option<Axis>,
) -> ((f32, f32), Vec<Guide>) {
    let others: Vec<Rect> = session
        .document()
        .objects
        .iter()
        .enumerate()
        .filter(|(_, object)| !moving.contains(&object.id) && object.is_rendered())
        .filter(|(index, object)| session.is_visible(*index, object))
        .filter_map(|(_, object)| object.shape())
        .filter(|shape| geometry::rotation_of(shape).abs() <= f32::EPSILON)
        .filter_map(geometry::shape_bounds)
        .collect();
    let mut snap = snapping::snap_move(bounds, &others, snapping);
    snap.guides.retain(|guide| match axis {
        Some(Axis::Across) => guide.vertical,
        Some(Axis::Down) => !guide.vertical,
        None => true,
    });
    (Axis::kept(axis, snap.shift.0, snap.shift.1), snap.guides)
}

fn handle_at(session: &EditSession, point: Point, reach: f32) -> Option<(u32, Handle)> {
    let id = session.selected().filter(|_| !session.is_a_group())?;
    let shape = session
        .document()
        .objects
        .iter()
        .find(|object| object.id == id && object.is_pickable())?
        .shape()?;
    let extent = (shape.kind == "text").then(|| session.text_extent(shape));
    let mut candidates = geometry::shown_handles(shape, extent, reach);
    if let Some(at) = geometry::rotation_handle(shape, extent, reach) {
        candidates.push((Handle::Rotate, at));
    }
    candidates
        .into_iter()
        .map(|(handle, at)| (handle, (at.x - point.x).hypot(at.y - point.y)))
        .filter(|(_, distance)| *distance <= reach)
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .map(|(handle, _)| (id, handle))
}
