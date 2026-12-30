use super::geometry::{Handle, handles};
use super::interaction::CursorKind;
use super::{Crop, Point, Rect};

pub const SMALLEST_SIDE: f32 = 16.0;
const HALF_HANDLE_SHARE_OF_REACH: f32 = 5.0 / 9.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CropRatio {
    Free,
    Original,
    Square,
    FourThree,
    SixteenNine,
}

impl CropRatio {
    pub const ALL: [Self; 5] = [
        Self::Free,
        Self::Original,
        Self::Square,
        Self::FourThree,
        Self::SixteenNine,
    ];

    #[must_use]
    pub fn value(self, image: (f32, f32)) -> Option<f32> {
        match self {
            Self::Free => None,
            Self::Original => Some(image.0 / image.1),
            Self::Square => Some(1.0),
            Self::FourThree => Some(4.0 / 3.0),
            Self::SixteenNine => Some(16.0 / 9.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    Idle,
    Drawing {
        from: Point,
        before: Rect,
        reach: f32,
    },
    Moving {
        origin: Point,
        frame: Rect,
    },
    Resizing {
        handle: Handle,
        frame: Rect,
        grabbed: (f32, f32),
    },
}

#[derive(Debug, Clone)]
pub struct CropEditor {
    image: (f32, f32),
    committed: Option<Crop>,
    frame: Rect,
    ratio: CropRatio,
    state: State,
}

impl CropEditor {
    #[must_use]
    pub fn new(image_width: u32, image_height: u32, current: Option<Crop>) -> Self {
        let image = (to_f32(image_width), to_f32(image_height));
        let mut editor = Self {
            image,
            committed: current,
            frame: full_frame(image),
            ratio: CropRatio::Free,
            state: State::Idle,
        };
        editor.load(current);
        editor
    }

    pub fn load(&mut self, current: Option<Crop>) {
        self.committed = current;
        self.state = State::Idle;
        self.ratio = CropRatio::Free;
        self.frame = current.map_or_else(
            || full_frame(self.image),
            |crop| {
                self.clamped(Rect {
                    x: to_f32(crop.x),
                    y: to_f32(crop.y),
                    width: to_f32(crop.width),
                    height: to_f32(crop.height),
                })
            },
        );
    }

    #[must_use]
    pub fn frame(&self) -> Rect {
        self.frame
    }

    #[must_use]
    pub fn ratio(&self) -> CropRatio {
        self.ratio
    }

    #[must_use]
    pub fn is_active(&self) -> bool {
        !matches!(self.state, State::Idle)
    }

    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        let crop = self.to_crop();
        (crop.width, crop.height)
    }

    #[must_use]
    pub fn crop(&self) -> Option<Crop> {
        (!self.covers_everything()).then(|| self.to_crop())
    }

    fn covers_everything(&self) -> bool {
        let crop = self.to_crop();
        let full = full_frame(self.image);
        crop.x == 0
            && crop.y == 0
            && to_f32(crop.width) >= full.width
            && to_f32(crop.height) >= full.height
    }

    #[must_use]
    pub fn is_changed(&self) -> bool {
        self.crop() != self.committed
    }

    fn to_crop(&self) -> Crop {
        let frame = self.clamped(self.frame);
        Crop {
            x: to_u32(frame.x.floor()),
            y: to_u32(frame.y.floor()),
            width: to_u32(frame.width.round()).max(1),
            height: to_u32(frame.height.round()).max(1),
        }
    }

    pub fn reset(&mut self) {
        self.state = State::Idle;
        self.ratio = CropRatio::Free;
        self.frame = full_frame(self.image);
    }

    pub fn discard(&mut self) {
        let committed = self.committed;
        self.load(committed);
    }

    pub fn set_ratio(&mut self, ratio: CropRatio) {
        self.ratio = ratio;
        let Some(wanted) = ratio.value(self.image) else {
            return;
        };
        let center = (
            self.frame.x + self.frame.width / 2.0,
            self.frame.y + self.frame.height / 2.0,
        );
        let (mut width, mut height) = (self.frame.width, self.frame.width / wanted);
        if height > self.frame.height {
            height = self.frame.height;
            width = height * wanted;
        }
        self.frame = self.fit_inside(center, width, height, wanted);
    }

    pub fn press(&mut self, point: Point, reach: f32) -> bool {
        if let Some(handle) = self.handle_at(point, reach) {
            let edge = self
                .handle_points()
                .into_iter()
                .find(|(candidate, _)| *candidate == handle)
                .map_or(point, |(_, at)| at);
            self.state = State::Resizing {
                handle,
                frame: self.frame,
                grabbed: (edge.x - point.x, edge.y - point.y),
            };
            return true;
        }
        if self.covers_everything() {
            self.state = State::Drawing {
                from: point,
                before: self.frame,
                reach,
            };
            return true;
        }
        if inside(self.frame, point) {
            self.state = State::Moving {
                origin: point,
                frame: self.frame,
            };
            return true;
        }
        false
    }

    pub fn drag(&mut self, point: Point) {
        match self.state {
            State::Idle => {}
            State::Drawing {
                from,
                before,
                reach,
            } => {
                let is_a_click =
                    (point.x - from.x).abs() < reach && (point.y - from.y).abs() < reach;
                self.frame = if is_a_click {
                    before
                } else {
                    self.drawn(from, point)
                };
            }
            State::Moving { origin, frame } => {
                self.frame = self.moved(frame, point.x - origin.x, point.y - origin.y);
            }
            State::Resizing {
                handle,
                frame,
                grabbed,
            } => {
                let edge = Point {
                    x: point.x + grabbed.0,
                    y: point.y + grabbed.1,
                };
                self.frame = self.resized(frame, handle, edge);
            }
        }
    }

    pub fn release(&mut self, point: Point) {
        self.drag(point);
        self.state = State::Idle;
    }

    pub fn cancel_gesture(&mut self) {
        match self.state {
            State::Drawing { before: frame, .. }
            | State::Moving { frame, .. }
            | State::Resizing { frame, .. } => self.frame = frame,
            State::Idle => {}
        }
        self.state = State::Idle;
    }

    #[must_use]
    pub fn cursor(&self, point: Point, reach: f32) -> CursorKind {
        if let Some(handle) = self.handle_at(point, reach) {
            CursorKind::Resize(handle)
        } else if self.covers_everything() || matches!(self.state, State::Drawing { .. }) {
            CursorKind::Crosshair
        } else if inside(self.frame, point) {
            CursorKind::Move
        } else {
            CursorKind::Default
        }
    }

    #[must_use]
    pub fn handle_points(&self) -> Vec<(Handle, Point)> {
        box_handles(self.frame)
    }

    #[must_use]
    pub fn shown_handles(&self, reach: f32) -> Vec<(Handle, Point)> {
        let margin = reach * HALF_HANDLE_SHARE_OF_REACH;
        self.handle_points()
            .into_iter()
            .map(|(handle, at)| {
                let whole = Point {
                    x: kept_inside(at.x, margin, self.image.0),
                    y: kept_inside(at.y, margin, self.image.1),
                };
                (handle, whole)
            })
            .collect()
    }

    fn drawn(&self, from: Point, to: Point) -> Rect {
        let wanted = self.ratio.value(self.image).unwrap_or(1.0);
        let smallest = (
            (SMALLEST_SIDE * wanted.max(1.0)).min(self.image.0),
            (SMALLEST_SIDE / wanted.min(1.0)).min(self.image.1),
        );
        let (toward_left, toward_top) = (to.x < from.x, to.y < from.y);
        let start = Point {
            x: with_room(from.x, toward_left, smallest.0, self.image.0),
            y: with_room(from.y, toward_top, smallest.1, self.image.1),
        };
        let nothing = Rect {
            x: start.x,
            y: start.y,
            width: 0.0,
            height: 0.0,
        };
        let handle = match (toward_left, toward_top) {
            (true, true) => Handle::TopLeft,
            (false, true) => Handle::TopRight,
            (true, false) => Handle::BottomLeft,
            (false, false) => Handle::BottomRight,
        };
        self.resized(nothing, handle, to)
    }

    fn handle_at(&self, point: Point, reach: f32) -> Option<Handle> {
        self.shown_handles(reach)
            .into_iter()
            .find(|(_, at)| (at.x - point.x).hypot(at.y - point.y) <= reach)
            .map(|(handle, _)| handle)
    }

    fn clamped(&self, rect: Rect) -> Rect {
        let width = rect
            .width
            .clamp(SMALLEST_SIDE.min(self.image.0), self.image.0);
        let height = rect
            .height
            .clamp(SMALLEST_SIDE.min(self.image.1), self.image.1);
        Rect {
            x: rect.x.clamp(0.0, (self.image.0 - width).max(0.0)),
            y: rect.y.clamp(0.0, (self.image.1 - height).max(0.0)),
            width,
            height,
        }
    }

    fn moved(&self, frame: Rect, dx: f32, dy: f32) -> Rect {
        Rect {
            x: (frame.x + dx).clamp(0.0, (self.image.0 - frame.width).max(0.0)),
            y: (frame.y + dy).clamp(0.0, (self.image.1 - frame.height).max(0.0)),
            ..frame
        }
    }

    fn fit_inside(&self, center: (f32, f32), width: f32, height: f32, wanted: f32) -> Rect {
        let (mut width, mut height) = (width, height);
        if width > self.image.0 {
            width = self.image.0;
            height = width / wanted;
        }
        if height > self.image.1 {
            height = self.image.1;
            width = height * wanted;
        }
        Rect {
            x: (center.0 - width / 2.0).clamp(0.0, (self.image.0 - width).max(0.0)),
            y: (center.1 - height / 2.0).clamp(0.0, (self.image.1 - height).max(0.0)),
            width,
            height,
        }
    }

    fn resized(&self, frame: Rect, handle: Handle, to: Point) -> Rect {
        let to = Point {
            x: to.x.clamp(0.0, self.image.0),
            y: to.y.clamp(0.0, self.image.1),
        };
        let smallest_width = SMALLEST_SIDE.min(self.image.0);
        let smallest_height = SMALLEST_SIDE.min(self.image.1);
        let (mut left, mut top) = (frame.x, frame.y);
        let (mut right, mut bottom) = (frame.x + frame.width, frame.y + frame.height);
        match handle {
            Handle::TopLeft => (left, top) = (to.x, to.y),
            Handle::Top => top = to.y,
            Handle::TopRight => (right, top) = (to.x, to.y),
            Handle::Right => right = to.x,
            Handle::BottomRight => (right, bottom) = (to.x, to.y),
            Handle::Bottom => bottom = to.y,
            Handle::BottomLeft => (left, bottom) = (to.x, to.y),
            Handle::Left => left = to.x,
            Handle::Start | Handle::End | Handle::Curve | Handle::Tail | Handle::Rotate => {
                return frame;
            }
        }
        if moves_left(handle) {
            left = left.min(right - smallest_width);
        } else if moves_right(handle) {
            right = right.max(left + smallest_width);
        }
        if moves_top(handle) {
            top = top.min(bottom - smallest_height);
        } else if moves_bottom(handle) {
            bottom = bottom.max(top + smallest_height);
        }
        let free = Rect {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        };
        let Some(wanted) = self.ratio.value(self.image) else {
            return free;
        };
        self.with_ratio(free, handle, frame, wanted)
    }

    fn with_ratio(&self, free: Rect, handle: Handle, before: Rect, wanted: f32) -> Rect {
        let anchor_x = if moves_left(handle) {
            before.x + before.width
        } else {
            before.x
        };
        let anchor_y = if moves_top(handle) {
            before.y + before.height
        } else {
            before.y
        };
        let edge_only = matches!(
            handle,
            Handle::Top | Handle::Bottom | Handle::Left | Handle::Right
        );
        let mut width = if matches!(handle, Handle::Top | Handle::Bottom) {
            free.height * wanted
        } else if matches!(handle, Handle::Left | Handle::Right)
            || free.width / wanted >= free.height
        {
            free.width
        } else {
            free.height * wanted
        };
        width = width.max(SMALLEST_SIDE).max(SMALLEST_SIDE * wanted);
        let mut height = width / wanted;
        if edge_only {
            let center = (
                before.x + before.width / 2.0,
                before.y + before.height / 2.0,
            );
            return self.fit_edge(center, handle, before, width, height, wanted);
        }
        let toward_left = moves_left(handle);
        let toward_top = moves_top(handle);
        let room_x = if toward_left {
            anchor_x
        } else {
            self.image.0 - anchor_x
        };
        let room_y = if toward_top {
            anchor_y
        } else {
            self.image.1 - anchor_y
        };
        if width > room_x {
            width = room_x;
            height = width / wanted;
        }
        if height > room_y {
            height = room_y;
            width = height * wanted;
        }
        Rect {
            x: if toward_left {
                anchor_x - width
            } else {
                anchor_x
            },
            y: if toward_top {
                anchor_y - height
            } else {
                anchor_y
            },
            width,
            height,
        }
    }

    fn fit_edge(
        &self,
        center: (f32, f32),
        handle: Handle,
        before: Rect,
        width: f32,
        height: f32,
        wanted: f32,
    ) -> Rect {
        let (mut width, mut height) = (width, height);
        if width > self.image.0 {
            width = self.image.0;
            height = width / wanted;
        }
        if height > self.image.1 {
            height = self.image.1;
            width = height * wanted;
        }
        let mut rect = Rect {
            x: center.0 - width / 2.0,
            y: center.1 - height / 2.0,
            width,
            height,
        };
        match handle {
            Handle::Left => rect.x = before.x + before.width - width,
            Handle::Right => rect.x = before.x,
            Handle::Top => rect.y = before.y + before.height - height,
            Handle::Bottom => rect.y = before.y,
            _ => {}
        }
        rect.x = rect.x.clamp(0.0, (self.image.0 - rect.width).max(0.0));
        rect.y = rect.y.clamp(0.0, (self.image.1 - rect.height).max(0.0));
        rect
    }
}

fn kept_inside(at: f32, margin: f32, side: f32) -> f32 {
    if side < 2.0 * margin {
        at
    } else {
        at.clamp(margin, side - margin)
    }
}

fn with_room(from: f32, goes_back: bool, smallest: f32, side: f32) -> f32 {
    if goes_back {
        from.clamp(smallest, side)
    } else {
        from.clamp(0.0, side - smallest)
    }
}

fn moves_left(handle: Handle) -> bool {
    matches!(handle, Handle::TopLeft | Handle::Left | Handle::BottomLeft)
}

fn moves_right(handle: Handle) -> bool {
    matches!(
        handle,
        Handle::TopRight | Handle::Right | Handle::BottomRight
    )
}

fn moves_bottom(handle: Handle) -> bool {
    matches!(
        handle,
        Handle::BottomLeft | Handle::Bottom | Handle::BottomRight
    )
}

fn moves_top(handle: Handle) -> bool {
    matches!(handle, Handle::TopLeft | Handle::Top | Handle::TopRight)
}

fn full_frame(image: (f32, f32)) -> Rect {
    Rect {
        x: 0.0,
        y: 0.0,
        width: image.0,
        height: image.1,
    }
}

fn inside(rect: Rect, point: Point) -> bool {
    point.x >= rect.x
        && point.x <= rect.x + rect.width
        && point.y >= rect.y
        && point.y <= rect.y + rect.height
}

fn box_handles(frame: Rect) -> Vec<(Handle, Point)> {
    let shape = super::Shape::new(
        "rectangle",
        super::Geometry::Box(frame),
        super::Options::new(),
    );
    handles(&shape)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "image sides are far below the 24 bits of an f32 mantissa"
)]
fn to_f32(value: u32) -> f32 {
    value as f32
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is a non-negative rounded pixel count inside the image"
)]
fn to_u32(value: f32) -> u32 {
    value.max(0.0) as u32
}
