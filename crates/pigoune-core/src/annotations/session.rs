use std::fmt;
use std::rc::Rc;

use serde_json::Value;

use super::geometry::{self, HitMode};
use super::{
    AnnotationDocument, AnnotationObject, Crop, Dressing, Geometry, ObjectContent, ObjectState,
    Overflow, Point, Rect, SEED_OPTION, Shape, seed_for_object,
};

mod group;

const HISTORY_LIMIT: usize = 500;

#[derive(Debug, Clone)]
enum Edit {
    Added {
        index: usize,
        object: AnnotationObject,
    },
    Removed {
        index: usize,
        object: AnnotationObject,
    },
    Changed {
        id: u32,
        before: Shape,
        after: Shape,
    },
    Cropped {
        before: Option<Crop>,
        after: Option<Crop>,
        shapes: Vec<(u32, Shape, Shape)>,
    },
    Dressed {
        before: Option<Dressing>,
        after: Option<Dressing>,
    },
    Reordered {
        from: usize,
        to: usize,
    },
    Flagged {
        id: u32,
        before: ObjectState,
        after: ObjectState,
    },
    Together(Vec<Self>),
}

#[derive(Debug, Clone)]
struct Gesture {
    id: u32,
    before: Shape,
    others: Vec<(u32, Shape)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerMove {
    Front,
    Forward,
    Backward,
    Back,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Locked,
}

type TextMeasure = dyn Fn(&Shape) -> (f32, f32);

#[derive(Clone)]
struct Measurer(Rc<TextMeasure>);

impl fmt::Debug for Measurer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Measurer")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Series {
    Option { object: u32, option: String },
    Dressing,
    Together(String),
}

#[derive(Debug, Clone)]
pub struct EditSession {
    document: AnnotationDocument,
    selected: Option<u32>,
    others: Vec<u32>,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    gesture: Option<Gesture>,
    saved_at: Option<usize>,
    measurer: Option<Measurer>,
    picture: Option<(u32, u32)>,
    nudging: Option<u32>,
    option_series_open: bool,
    option_series: Option<Series>,
}

impl EditSession {
    #[must_use]
    pub fn new(document: AnnotationDocument) -> Self {
        Self {
            document,
            selected: None,
            others: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            gesture: None,
            saved_at: Some(0),
            measurer: None,
            picture: None,
            nudging: None,
            option_series_open: false,
            option_series: None,
        }
    }

    #[must_use]
    pub fn restored(document: AnnotationDocument) -> Self {
        Self {
            saved_at: None,
            ..Self::new(document)
        }
    }

    pub fn set_picture_size(&mut self, width: u32, height: u32) {
        self.picture = Some((width, height));
    }

    pub fn set_text_measurer(&mut self, measurer: impl Fn(&Shape) -> (f32, f32) + 'static) {
        self.measurer = Some(Measurer(Rc::new(measurer)));
    }

    #[must_use]
    pub fn document(&self) -> &AnnotationDocument {
        &self.document
    }

    #[must_use]
    pub fn selected(&self) -> Option<u32> {
        self.selected
    }

    #[must_use]
    pub fn selected_state(&self) -> Option<&ObjectState> {
        let id = self.selected?;
        self.document
            .objects
            .iter()
            .find(|object| object.id == id)
            .map(|object| &object.state)
    }

    #[must_use]
    pub fn selected_shape(&self) -> Option<&Shape> {
        self.shape_of(self.selected?)
    }

    #[must_use]
    pub fn shape_of(&self, id: u32) -> Option<&Shape> {
        self.document
            .objects
            .iter()
            .find(|object| object.id == id)
            .and_then(AnnotationObject::shape)
    }

    #[must_use]
    pub fn count(&self) -> usize {
        self.document.objects.len()
    }

    #[must_use]
    pub fn can_undo(&self) -> bool {
        self.gesture.is_none() && !self.undo.is_empty()
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        self.gesture.is_none() && !self.redo.is_empty()
    }

    #[must_use]
    pub fn is_modified(&self) -> bool {
        self.gesture.is_some() || self.saved_at != Some(self.undo.len())
    }

    pub fn mark_saved(&mut self) {
        self.saved_at = Some(self.undo.len());
    }

    pub fn select(&mut self, id: Option<u32>) {
        if id != self.selected || self.is_a_group() {
            self.nudging = None;
            self.option_series = None;
        }
        let known = id.filter(|id| self.shape_of(*id).is_some());
        self.choose(known);
    }

    #[must_use]
    pub fn hit_test(&self, point: Point, tolerance: f32) -> Option<u32> {
        self.pick(point, tolerance)
    }

    #[must_use]
    pub fn pick(&self, point: Point, tolerance: f32) -> Option<u32> {
        self.objects_at(point, tolerance).into_iter().next()
    }

    #[must_use]
    pub fn objects_at(&self, point: Point, tolerance: f32) -> Vec<u32> {
        self.document
            .objects
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, object)| object.is_pickable())
            .filter(|(_, object)| self.is_hit(object, point, tolerance))
            .filter(|(index, object)| self.is_seen_at(*index, object, point, tolerance))
            .map(|(_, object)| object.id)
            .collect()
    }

    fn is_hit(&self, object: &AnnotationObject, point: Point, tolerance: f32) -> bool {
        let Some(shape) = object.shape() else {
            return false;
        };
        let mode = if self.is_chosen(object.id) {
            HitMode::Body
        } else {
            HitMode::Outline
        };
        let extent = self
            .measurer
            .as_ref()
            .filter(|_| shape.kind == "text")
            .map(|measurer| (measurer.0)(shape));
        geometry::hit_in_mode(shape, point, tolerance, extent, mode)
    }

    #[must_use]
    pub fn text_at(&self, point: Point, tolerance: f32) -> Option<u32> {
        self.pick(point, tolerance).filter(|id| {
            self.shape_of(*id)
                .is_some_and(|shape| matches!(shape.kind.as_str(), "text" | "bubble"))
        })
    }

    #[must_use]
    pub fn refusal(&self, id: u32) -> Option<Refusal> {
        let state = &self.document.objects.iter().find(|o| o.id == id)?.state;
        state.locked.then_some(Refusal::Locked)
    }

    fn can_edit(&self, id: u32) -> bool {
        self.document
            .objects
            .iter()
            .any(|object| object.id == id && object.is_editable())
    }

    fn is_chosen(&self, id: u32) -> bool {
        self.selected == Some(id) || self.others.contains(&id)
    }

    fn with_overflow<Answer>(&self, ask: impl FnOnce(&Overflow) -> Answer) -> Answer {
        ask(&Overflow {
            document: &self.document,
            picture: self.picture,
            measure: &|shape| self.text_extent(shape),
            being_drawn: None,
        })
    }

    fn is_seen_at(
        &self,
        index: usize,
        object: &AnnotationObject,
        point: Point,
        tolerance: f32,
    ) -> bool {
        if self.document.shown_dressing().is_none() {
            return self.is_in_the_crop(object);
        }
        if self.with_overflow(|overflow| overflow.allows(index)) {
            return true;
        }
        self.is_in_the_crop(object)
            && (self.is_chosen(object.id) || self.is_on_the_image(point, tolerance))
    }

    fn is_visible(&self, index: usize, object: &AnnotationObject) -> bool {
        self.is_in_the_crop(object) || self.with_overflow(|overflow| overflow.allows(index))
    }

    fn is_on_the_image(&self, point: Point, tolerance: f32) -> bool {
        let pixels = |value: u32| f32::from(u16::try_from(value).unwrap_or(u16::MAX));
        let whole = self.picture.map(|(width, height)| Crop {
            x: 0,
            y: 0,
            width,
            height,
        });
        self.document.crop.or(whole).is_none_or(|area| {
            point.x >= pixels(area.x) - tolerance
                && point.y >= pixels(area.y) - tolerance
                && point.x <= pixels(area.x) + pixels(area.width) + tolerance
                && point.y <= pixels(area.y) + pixels(area.height) + tolerance
        })
    }

    fn settled(&self, after: Shape, before: &Shape, is_alone: bool) -> Shape {
        let Some(crop) = self.document.crop.filter(|_| after != *before) else {
            return after;
        };
        self.with_overflow(|overflow| {
            let bare = after.placed_nowhere();
            if !overflow.is_cut_by_the_crop(&bare) {
                return bare;
            }
            let is_freed = is_alone && self.document.shown_dressing().is_some();
            if overflow.is_cut_by_the_crop(&after)
                && (is_freed || !overflow.is_cut_by_the_crop(before))
            {
                after.placed_in(crop)
            } else {
                after
            }
        })
    }

    fn freshly_placed(&self, shape: &Shape) -> Shape {
        let shape = shape.placed_nowhere();
        let is_cut = self.with_overflow(|overflow| overflow.is_cut_by_the_crop(&shape));
        match self.document.crop.filter(|_| is_cut) {
            Some(crop) => shape.placed_in(crop),
            None => shape,
        }
    }

    fn is_in_the_crop(&self, object: &AnnotationObject) -> bool {
        let (Some(crop), Some(shape)) = (self.document.crop, object.shape()) else {
            return true;
        };
        let Some(bounds) = self.bounds_of(shape) else {
            return true;
        };
        let pixels = |value: u32| f32::from(u16::try_from(value).unwrap_or(u16::MAX));
        let (left, top) = (pixels(crop.x), pixels(crop.y));
        bounds.x <= left + pixels(crop.width)
            && bounds.x + bounds.width >= left
            && bounds.y <= top + pixels(crop.height)
            && bounds.y + bounds.height >= top
    }

    #[must_use]
    pub fn text_extent(&self, shape: &Shape) -> (f32, f32) {
        self.measurer.as_ref().map_or_else(
            || geometry::estimated_text_extent(shape),
            |measurer| (measurer.0)(shape),
        )
    }

    fn bounds_of(&self, shape: &Shape) -> Option<Rect> {
        if geometry::rotation_of(shape).abs() > f32::EPSILON {
            let extent = (shape.kind == "text").then(|| self.text_extent(shape));
            if let Some(bounds) = geometry::rotated_bounds(shape, extent) {
                return Some(bounds);
            }
        }
        if let Some(bounds) = geometry::shape_bounds(shape) {
            return Some(bounds);
        }
        let Geometry::Anchor(_) = shape.geometry else {
            return None;
        };
        geometry::text_visual_bounds(shape, self.text_extent(shape))
    }

    #[must_use]
    pub fn crop(&self) -> Option<Crop> {
        self.document.crop
    }

    pub fn set_crop(&mut self, crop: Option<Crop>) -> bool {
        let before = self.document.crop;
        if before == crop {
            return false;
        }
        self.document.crop = crop;
        let shapes: Vec<(u32, Shape, Shape)> = self
            .document
            .objects
            .iter()
            .filter_map(|object| {
                let shape = object.shape()?;
                let placed = match before {
                    Some(_) => shape.placed_under(crop),
                    None => shape.placed_nowhere(),
                };
                (placed != *shape).then(|| (object.id, shape.clone(), placed))
            })
            .collect();
        for (id, _, placed) in &shapes {
            self.set_shape(*id, placed.clone());
        }
        self.record(Edit::Cropped {
            before,
            after: crop,
            shapes,
        });
        true
    }

    #[must_use]
    pub fn dressing(&self) -> Option<&Dressing> {
        self.document.dressing.as_ref()
    }

    pub fn set_dressing(&mut self, dressing: Option<Dressing>) -> bool {
        if self.gesture.is_some() {
            return false;
        }
        let dressing = dressing.map(Dressing::within_limits);
        if self.document.dressing == dressing {
            return false;
        }
        let before = std::mem::replace(&mut self.document.dressing, dressing.clone());
        if self.continues_dressing_series() {
            self.merge_dressing_into_last_change(dressing);
            return true;
        }
        self.record(Edit::Dressed {
            before,
            after: dressing,
        });
        if self.option_series_open {
            self.option_series = Some(Series::Dressing);
        }
        true
    }

    pub fn add(&mut self, shape: Shape) -> u32 {
        let id = self.document.reserve_id();
        let shape = if shape
            .definition()
            .is_some_and(|definition| definition.spec("roughness").is_some())
        {
            shape.with_seed(seed_for_object(id))
        } else {
            shape.ready_for_an_older_version()
        };
        let object = AnnotationObject::new(id, self.freshly_placed(&shape));
        let index = self.document.objects.len();
        self.document.objects.push(object.clone());
        self.record(Edit::Added { index, object });
        self.choose(Some(id));
        id
    }

    fn position_of(&self, id: u32) -> Option<usize> {
        self.document
            .objects
            .iter()
            .position(|object| object.id == id)
    }

    fn target_position(&self, id: u32, movement: LayerMove) -> Option<usize> {
        let position = self.position_of(id)?;
        let last = self.document.objects.len().checked_sub(1)?;
        let target = match movement {
            LayerMove::Front => last,
            LayerMove::Forward => (position + 1).min(last),
            LayerMove::Backward => position.saturating_sub(1),
            LayerMove::Back => 0,
        };
        (target != position).then_some(target)
    }

    #[must_use]
    pub fn can_move_object(&self, id: u32, movement: LayerMove) -> bool {
        self.gesture.is_none() && self.can_edit(id) && self.target_position(id, movement).is_some()
    }

    #[must_use]
    pub fn can_move_selected(&self, movement: LayerMove) -> bool {
        self.selected
            .is_some_and(|id| !self.is_a_group() && self.can_move_object(id, movement))
    }

    pub fn move_object(&mut self, id: u32, movement: LayerMove) -> bool {
        if !self.can_move_object(id, movement) {
            return false;
        }
        let (Some(from), Some(to)) = (self.position_of(id), self.target_position(id, movement))
        else {
            return false;
        };
        self.relocate(from, to);
        true
    }

    pub fn move_selected(&mut self, movement: LayerMove) -> bool {
        self.can_move_selected(movement)
            && self
                .selected
                .is_some_and(|id| self.move_object(id, movement))
    }

    pub fn reorder_next_to(&mut self, id: u32, target: u32, above: bool) -> bool {
        if self.gesture.is_some() || id == target || !self.can_edit(id) {
            return false;
        }
        let (Some(from), Some(target_position)) = (self.position_of(id), self.position_of(target))
        else {
            return false;
        };
        let slot = if above {
            target_position + 1
        } else {
            target_position
        };
        let to = if from < slot { slot - 1 } else { slot };
        if to == from {
            return false;
        }
        self.relocate(from, to);
        true
    }

    fn relocate(&mut self, from: usize, to: usize) {
        let object = self.document.objects.remove(from);
        self.document.objects.insert(to, object);
        self.record(Edit::Reordered { from, to });
    }

    pub fn nudge_selected(&mut self, dx: f32, dy: f32) -> bool {
        if self.gesture.is_some() {
            return false;
        }
        let Some(selected) = self.selected.filter(|id| self.can_edit(*id)) else {
            return false;
        };
        let Some(before) = self.shape_of(selected).cloned() else {
            return false;
        };
        let after = self.settled(geometry::translated(&before, dx, dy), &before, true);
        if after == before {
            return false;
        }
        self.set_shape(selected, after.clone());
        if self.nudging == Some(selected)
            && let Some(Edit::Changed {
                id,
                before: start,
                after: latest,
            }) = self.undo.last_mut()
            && *id == selected
        {
            if *start == after {
                self.undo.pop();
                self.nudging = None;
                self.redo.clear();
                if self.saved_at.is_some_and(|saved| saved > self.undo.len()) {
                    self.saved_at = None;
                }
                return true;
            }
            *latest = after;
            if self.saved_at == Some(self.undo.len()) {
                self.saved_at = None;
            }
            self.redo.clear();
        } else {
            self.record(Edit::Changed {
                id: selected,
                before,
                after,
            });
        }
        self.nudging = Some(selected);
        true
    }

    pub fn duplicate_object(&mut self, id: u32, offset: f32) -> Option<u32> {
        if self.gesture.is_some() {
            return None;
        }
        let position = self.position_of(id)?;
        let copied = self.shape_of(id)?;
        let copy = geometry::translated(copied, offset, offset).without_a_chosen_number();
        let copy = self.settled(copy, copied, false);
        let new_id = self.document.reserve_id();
        let object = AnnotationObject::new(new_id, copy);
        let index = position + 1;
        self.document.objects.insert(index, object.clone());
        self.record(Edit::Added { index, object });
        self.choose(Some(new_id));
        Some(new_id)
    }

    pub fn duplicate_selected(&mut self, offset: f32) -> Option<u32> {
        let id = self.selected?;
        self.duplicate_object(id, offset)
    }

    pub fn remove_selected(&mut self) -> bool {
        match self.selected {
            Some(id) if self.can_edit(id) => self.remove_object(id),
            _ => false,
        }
    }

    pub fn remove_object(&mut self, id: u32) -> bool {
        if self.gesture.is_some() {
            return false;
        }
        let Some(index) = self.document.objects.iter().position(|o| o.id == id) else {
            return false;
        };
        let object = self.document.objects.remove(index);
        self.leave_the_group(id);
        self.record(Edit::Removed { index, object });
        true
    }

    pub fn set_hidden(&mut self, id: u32, hidden: bool) -> bool {
        self.change_state(id, |state| state.hidden = hidden)
    }

    pub fn set_locked(&mut self, id: u32, locked: bool) -> bool {
        self.change_state(id, |state| state.locked = locked)
    }

    pub fn rename(&mut self, id: u32, name: Option<String>) -> bool {
        let name = name
            .map(|name| name.trim().to_owned())
            .filter(|n| !n.is_empty());
        self.change_state(id, |state| state.name = name)
    }

    fn change_state(&mut self, id: u32, change: impl FnOnce(&mut ObjectState)) -> bool {
        if self.gesture.is_some() {
            return false;
        }
        let Some(object) = self.document.objects.iter_mut().find(|o| o.id == id) else {
            return false;
        };
        let before = object.state.clone();
        change(&mut object.state);
        let after = object.state.clone();
        if before == after {
            return false;
        }
        let stays_in_the_group = !after.hidden && !after.locked;
        self.record(Edit::Flagged { id, before, after });
        if self.is_a_group() && !stays_in_the_group {
            self.leave_the_group(id);
        }
        true
    }

    pub fn begin_change(&mut self, id: u32) -> bool {
        if self.gesture.is_some() || !self.can_edit(id) {
            return false;
        }
        let Some(before) = self.shape_of(id).cloned() else {
            return false;
        };
        self.option_series = None;
        self.gesture = Some(Gesture {
            id,
            before,
            others: Vec::new(),
        });
        true
    }

    pub fn preview(&mut self, shape: Shape) {
        let Some(gesture) = &self.gesture else {
            return;
        };
        let id = gesture.id;
        let shape = self.settled(shape, &gesture.before, true);
        self.set_shape(id, shape);
    }

    pub fn end_change(&mut self) -> bool {
        let Some(gesture) = self.gesture.take() else {
            return false;
        };
        if !gesture.others.is_empty() {
            return self.end_moving_together(gesture);
        }
        let Some(after) = self.shape_of(gesture.id).cloned() else {
            return false;
        };
        if after == gesture.before {
            return false;
        }
        self.record(Edit::Changed {
            id: gesture.id,
            before: gesture.before,
            after,
        });
        true
    }

    pub fn cancel_change(&mut self) {
        if let Some(gesture) = self.gesture.take() {
            self.set_shape(gesture.id, gesture.before);
            for (id, before) in gesture.others {
                self.set_shape(id, before);
            }
        }
    }

    pub fn begin_option_series(&mut self) {
        self.option_series_open = true;
        self.option_series = None;
    }

    pub fn end_option_series(&mut self) {
        self.option_series_open = false;
        self.option_series = None;
    }

    pub fn settle_open_gesture(&mut self) -> bool {
        self.option_series = None;
        self.end_change()
    }

    pub fn set_option_on_selected(&mut self, id: &str, value: Value) -> bool {
        let Some(selected) = self.selected.filter(|id| self.can_edit(*id)) else {
            return false;
        };
        let Some(before) = self.shape_of(selected).cloned() else {
            return false;
        };
        let mut after = before.with_option(id, value).ready_for_an_older_version();
        if after == before {
            return false;
        }
        if id == "roughness" && after.options.get(SEED_OPTION).is_none() {
            after = after.with_seed(seed_for_object(selected));
        }
        after = self.settled(after, &before, false);
        self.set_shape(selected, after.clone());
        if self.continues_option_series(selected, id) {
            self.merge_into_last_change(after);
        } else {
            self.record(Edit::Changed {
                id: selected,
                before,
                after,
            });
            if self.option_series_open {
                self.option_series = Some(Series::Option {
                    object: selected,
                    option: id.to_owned(),
                });
            }
        }
        true
    }

    fn continues_option_series(&self, selected: u32, option: &str) -> bool {
        self.option_series_open
            && self.option_series.as_ref().is_some_and(|series| {
                matches!(series, Series::Option { object, option: key }
                        if *object == selected && key == option)
            })
            && matches!(self.undo.last(), Some(Edit::Changed { id, .. }) if *id == selected)
    }

    fn merge_into_last_change(&mut self, after: Shape) {
        let Some(Edit::Changed {
            before,
            after: latest,
            ..
        }) = self.undo.last_mut()
        else {
            return;
        };
        let back_to_start = *before == after;
        *latest = after;
        self.settle_merged_change(back_to_start);
    }

    fn continues_dressing_series(&self) -> bool {
        self.option_series_open
            && self.option_series == Some(Series::Dressing)
            && matches!(self.undo.last(), Some(Edit::Dressed { .. }))
    }

    fn merge_dressing_into_last_change(&mut self, after: Option<Dressing>) {
        let Some(Edit::Dressed {
            before,
            after: latest,
        }) = self.undo.last_mut()
        else {
            return;
        };
        let back_to_start = *before == after;
        *latest = after;
        self.settle_merged_change(back_to_start);
    }

    fn settle_merged_change(&mut self, back_to_start: bool) {
        if back_to_start {
            self.undo.pop();
            self.option_series = None;
            if self.saved_at.is_some_and(|saved| saved > self.undo.len()) {
                self.saved_at = Some(self.undo.len());
            }
        } else if self.saved_at == Some(self.undo.len()) {
            self.saved_at = None;
        }
        self.redo.clear();
    }

    pub fn undo(&mut self) -> bool {
        if self.gesture.is_some() {
            return false;
        }
        self.nudging = None;
        self.option_series = None;
        let Some(edit) = self.undo.pop() else {
            return false;
        };
        self.apply(&edit, true);
        self.redo.push(edit);
        true
    }

    pub fn redo(&mut self) -> bool {
        if self.gesture.is_some() {
            return false;
        }
        self.nudging = None;
        self.option_series = None;
        let Some(edit) = self.redo.pop() else {
            return false;
        };
        self.apply(&edit, false);
        self.undo.push(edit);
        true
    }

    fn record(&mut self, edit: Edit) {
        self.nudging = None;
        self.option_series = None;
        if self.saved_at.is_some_and(|saved| saved > self.undo.len()) {
            self.saved_at = None;
        }
        self.redo.clear();
        self.undo.push(edit);
        if self.undo.len() > HISTORY_LIMIT {
            self.undo.remove(0);
            self.saved_at = self.saved_at.and_then(|saved| saved.checked_sub(1));
        }
    }

    fn set_shape(&mut self, id: u32, shape: Shape) {
        if let Some(object) = self.document.objects.iter_mut().find(|o| o.id == id)
            && let ObjectContent::Known { shape: current, .. } = &mut object.content
        {
            *current = shape;
        }
    }

    fn apply(&mut self, edit: &Edit, backwards: bool) {
        match (edit, backwards) {
            (Edit::Added { index, object }, false) | (Edit::Removed { index, object }, true) => {
                let index = (*index).min(self.document.objects.len());
                self.document.objects.insert(index, object.clone());
                self.choose(Some(object.id));
            }
            (Edit::Added { object, .. }, true) | (Edit::Removed { object, .. }, false) => {
                self.document.objects.retain(|other| other.id != object.id);
                self.leave_the_group(object.id);
            }
            (Edit::Reordered { from, to }, backwards) => {
                let (source, target) = if backwards {
                    (*to, *from)
                } else {
                    (*from, *to)
                };
                if source < self.document.objects.len() {
                    let object = self.document.objects.remove(source);
                    let id = object.id;
                    self.document
                        .objects
                        .insert(target.min(self.document.objects.len()), object);
                    self.choose(Some(id));
                }
            }
            (
                Edit::Cropped {
                    before,
                    after,
                    shapes,
                },
                _,
            ) => {
                self.document.crop = if backwards { *before } else { *after };
                for (id, before, after) in shapes {
                    let wanted = if backwards { before } else { after };
                    self.set_shape(*id, wanted.clone());
                }
            }
            (Edit::Dressed { before, after }, _) => {
                let wanted = if backwards { before } else { after };
                self.document.dressing.clone_from(wanted);
            }
            (Edit::Flagged { id, before, after }, backwards) => {
                if let Some(object) = self.document.objects.iter_mut().find(|o| o.id == *id) {
                    object.state = if backwards { before } else { after }.clone();
                }
                self.choose(Some(*id));
            }
            (Edit::Together(edits), backwards) => self.apply_together(edits, backwards),
            (Edit::Changed { id, before, after }, _) => {
                let shape = if backwards { before } else { after };
                self.set_shape(*id, shape.clone());
                self.choose(Some(*id));
            }
        }
    }
}
