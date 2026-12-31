use serde_json::Value;

use super::{Edit, EditSession, Gesture, Release, Series};
use crate::annotations::geometry;
use crate::annotations::tools::STEP_NUMBER;
use crate::annotations::{AnnotationObject, Rect, SEED_OPTION, Shape, seed_for_object};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Unchanged,
    Changed,
    BackToTheStart,
}

impl EditSession {
    #[must_use]
    pub fn is_a_group(&self) -> bool {
        !self.others.is_empty()
    }

    #[must_use]
    pub fn selection(&self) -> Vec<u32> {
        self.others.iter().copied().chain(self.selected).collect()
    }

    #[must_use]
    pub fn selected_shapes(&self) -> Vec<&Shape> {
        let selection = self.selection();
        self.document
            .objects
            .iter()
            .filter(|object| selection.contains(&object.id))
            .filter_map(AnnotationObject::shape)
            .collect()
    }

    pub fn select_all(&mut self) -> bool {
        if self.gesture.is_some() {
            return false;
        }
        let ids: Vec<u32> = self
            .document
            .objects
            .iter()
            .enumerate()
            .filter(|(_, object)| object.is_pickable() && object.shape().is_some())
            .filter(|(index, object)| self.is_visible(*index, object))
            .map(|(_, object)| object.id)
            .collect();
        self.select_together(ids);
        self.selected.is_some()
    }

    pub fn toggle_in_selection(&mut self, id: u32) -> bool {
        let mut ids = self.selection();
        ids.retain(|kept| {
            self.document
                .objects
                .iter()
                .any(|object| object.id == *kept && object.is_pickable())
        });
        let joins = !ids.contains(&id);
        if joins {
            ids.push(id);
        } else {
            ids.retain(|kept| *kept != id);
        }
        self.select_together(ids);
        joins
    }

    pub(super) fn choose(&mut self, selected: Option<u32>) {
        self.selected = selected;
        self.others.clear();
    }

    pub(super) fn leave_the_group(&mut self, id: u32) {
        if self.selected == Some(id) {
            self.selected = self.others.pop();
        } else {
            self.others.retain(|other| *other != id);
        }
    }

    fn select_together(&mut self, mut ids: Vec<u32>) {
        self.option_series = None;
        self.nudging = None;
        self.selected = ids.pop();
        self.others = ids;
    }

    fn selected_with_shapes(&self) -> Vec<(u32, Shape)> {
        self.selection()
            .into_iter()
            .filter(|id| self.can_edit(*id))
            .filter_map(|id| Some((id, self.shape_of(id)?.clone())))
            .collect()
    }

    #[must_use]
    pub fn group_bounds(&self) -> Option<Rect> {
        self.bounds_of_all(self.selected_shapes())
    }

    fn bounds_of_all<'shape>(
        &self,
        shapes: impl IntoIterator<Item = &'shape Shape>,
    ) -> Option<Rect> {
        shapes
            .into_iter()
            .filter_map(|shape| self.bounds_of(shape))
            .reduce(around_both)
    }

    pub fn begin_moving_together(&mut self) -> bool {
        if self.gesture.is_some() {
            return false;
        }
        let mut shapes = self.selected_with_shapes();
        let Some((id, before)) = shapes.pop() else {
            return false;
        };
        self.option_series = None;
        self.gesture = Some(Gesture {
            id,
            before,
            others: shapes,
        });
        true
    }

    pub fn preview_moving_together(&mut self, dx: f32, dy: f32) {
        let Some(gesture) = self.gesture.clone() else {
            return;
        };
        let moved = |before: &Shape| {
            self.settled(
                geometry::translated(before, dx, dy),
                before,
                Release::OnTheSecond,
            )
        };
        let chosen = moved(&gesture.before);
        let others: Vec<(u32, Shape)> = gesture
            .others
            .iter()
            .map(|(id, before)| (*id, moved(before)))
            .collect();
        self.set_shape(gesture.id, chosen);
        for (id, shape) in others {
            self.set_shape(id, shape);
        }
    }

    pub(super) fn end_moving_together(&mut self, gesture: Gesture) -> bool {
        let mut befores = gesture.others;
        befores.push((gesture.id, gesture.before));
        let edits: Vec<Edit> = befores
            .into_iter()
            .filter_map(|(id, before)| {
                let after = self.shape_of(id)?.clone();
                (after != before).then_some(Edit::Changed { id, before, after })
            })
            .collect();
        self.record_together(edits)
    }

    fn record_together(&mut self, edits: Vec<Edit>) -> bool {
        if edits.is_empty() {
            return false;
        }
        self.record(Edit::Together(edits));
        true
    }

    fn change_together(
        &mut self,
        continues: bool,
        change: impl Fn(u32, &Shape) -> Shape,
    ) -> Outcome {
        if self.gesture.is_some() {
            return Outcome::Unchanged;
        }
        let changes: Vec<(u32, Shape, Shape)> = self
            .selected_with_shapes()
            .into_iter()
            .filter_map(|(id, before)| {
                let after = self.settled(change(id, &before), &before, Release::OnTheSecond);
                (after != before).then_some((id, before, after))
            })
            .collect();
        if changes.is_empty() {
            return Outcome::Unchanged;
        }
        for (id, _, after) in &changes {
            self.set_shape(*id, after.clone());
        }
        if continues && matches!(self.undo.last(), Some(Edit::Together(_))) {
            self.merge_together(changes)
        } else {
            let edits = changes
                .into_iter()
                .map(|(id, before, after)| Edit::Changed { id, before, after })
                .collect();
            self.record_together(edits);
            Outcome::Changed
        }
    }

    fn merge_together(&mut self, changes: Vec<(u32, Shape, Shape)>) -> Outcome {
        let Some(Edit::Together(edits)) = self.undo.last_mut() else {
            return Outcome::Unchanged;
        };
        for (id, before, after) in changes {
            let known = edits.iter_mut().find_map(|edit| match edit {
                Edit::Changed {
                    id: other,
                    after: latest,
                    ..
                } if *other == id => Some(latest),
                _ => None,
            });
            match known {
                Some(latest) => *latest = after,
                None => edits.push(Edit::Changed { id, before, after }),
            }
        }
        let is_back_to_the_start = edits.iter().all(|edit| match edit {
            Edit::Changed { before, after, .. } => before == after,
            _ => false,
        });
        if is_back_to_the_start {
            self.undo.pop();
            if self.saved_at.is_some_and(|saved| saved > self.undo.len()) {
                self.saved_at = None;
            }
        } else if self.saved_at == Some(self.undo.len()) {
            self.saved_at = None;
        }
        self.redo.clear();
        if is_back_to_the_start {
            Outcome::BackToTheStart
        } else {
            Outcome::Changed
        }
    }

    pub fn nudge_together(&mut self, dx: f32, dy: f32) -> bool {
        let continues = self.nudging.is_some() && self.nudging == self.selected;
        let outcome =
            self.change_together(continues, |_, shape| geometry::translated(shape, dx, dy));
        match outcome {
            Outcome::Unchanged => {}
            Outcome::Changed => self.nudging = self.selected,
            Outcome::BackToTheStart => self.nudging = None,
        }
        outcome != Outcome::Unchanged
    }

    pub fn set_option_together(&mut self, option: &str, value: &Value) -> bool {
        if option == STEP_NUMBER.id {
            return false;
        }
        let series = Series::Together(option.to_owned());
        let continues = self.option_series_open && self.option_series.as_ref() == Some(&series);
        let outcome = self.change_together(continues, |id, shape| {
            let is_accepted = shape
                .definition()
                .and_then(|definition| definition.spec(option))
                .is_some_and(|spec| spec.accepts(value));
            if !is_accepted || shape.options.get(option) == Some(value) {
                return shape.clone();
            }
            let after = shape
                .with_option(option, value.clone())
                .ready_for_an_older_version();
            if option == "roughness" && after.options.get(SEED_OPTION).is_none() {
                after.with_seed(seed_for_object(id))
            } else {
                after
            }
        });
        match outcome {
            Outcome::Changed if self.option_series_open => self.option_series = Some(series),
            Outcome::BackToTheStart => self.option_series = None,
            Outcome::Unchanged | Outcome::Changed => {}
        }
        outcome != Outcome::Unchanged
    }

    pub fn remove_together(&mut self) -> bool {
        if self.gesture.is_some() {
            return false;
        }
        let mut edits = Vec::new();
        for (id, _) in self.selected_with_shapes() {
            if let Some(index) = self.position_of(id) {
                let object = self.document.objects.remove(index);
                edits.push(Edit::Removed { index, object });
            }
        }
        if edits.is_empty() {
            return false;
        }
        self.choose(None);
        self.record_together(edits)
    }

    pub fn duplicate_together(&mut self, offset: f32) -> bool {
        let copies: Vec<Shape> = self
            .selected_shapes()
            .into_iter()
            .map(|shape| {
                let copy = geometry::translated(shape, offset, offset);
                self.settled(copy, shape, Release::Nowhere)
                    .waiting_like(shape)
            })
            .collect();
        self.add_copies(&copies)
    }

    pub fn paste(&mut self, copied: &[Shape], area: Rect, step: f32) -> bool {
        let (dx, dy) = self
            .bounds_of_all(copied)
            .map_or((0.0, 0.0), |bounds| shift_into(bounds, area));
        let mut shapes: Vec<Shape> = copied
            .iter()
            .map(|shape| geometry::translated(shape, dx, dy))
            .collect();
        while shapes.iter().any(|shape| self.is_already_there(shape)) {
            for shape in &mut shapes {
                *shape = geometry::translated(shape, step, step);
            }
        }
        let shapes: Vec<Shape> = shapes
            .iter()
            .map(|shape| self.freshly_placed(&shape.resting_nowhere()))
            .collect();
        self.add_copies(&shapes)
    }

    pub fn place(&mut self, shape: &Shape, name: &str, step: f32) -> bool {
        if self.gesture.is_some() {
            return false;
        }
        let mut shape = shape.clone();
        while self.is_already_there(&shape) {
            shape = geometry::translated(&shape, step, step);
        }
        let id = self.document.reserve_id();
        let mut object = AnnotationObject::new(id, self.freshly_placed(&shape.resting_nowhere()));
        object.state.name = Some(name.trim().to_owned()).filter(|name| !name.is_empty());
        let index = self.document.objects.len();
        self.document.objects.push(object.clone());
        self.record(Edit::Added { index, object });
        self.choose(Some(id));
        true
    }

    fn is_already_there(&self, shape: &Shape) -> bool {
        self.document
            .objects
            .iter()
            .filter_map(AnnotationObject::shape)
            .any(|other| other.kind == shape.kind && other.geometry == shape.geometry)
    }

    fn add_copies(&mut self, shapes: &[Shape]) -> bool {
        if self.gesture.is_some() || shapes.is_empty() {
            return false;
        }
        let mut edits = Vec::new();
        let mut ids = Vec::new();
        for shape in shapes {
            let id = self.document.reserve_id();
            let object = AnnotationObject::new(id, shape.without_a_chosen_number());
            let index = self.document.objects.len();
            self.document.objects.push(object.clone());
            edits.push(Edit::Added { index, object });
            ids.push(id);
        }
        self.record_together(edits);
        self.select_together(ids);
        true
    }

    pub(super) fn apply_together(&mut self, edits: &[Edit], backwards: bool) {
        if backwards {
            for edit in edits.iter().rev() {
                self.apply(edit, true);
            }
        } else {
            for edit in edits {
                self.apply(edit, false);
            }
        }
        let ids = edits
            .iter()
            .filter_map(|edit| match edit {
                Edit::Changed { id, .. } => Some(*id),
                Edit::Added { object, .. } | Edit::Removed { object, .. } => Some(object.id),
                _ => None,
            })
            .filter(|id| self.position_of(*id).is_some())
            .collect();
        self.select_together(ids);
    }
}

fn around_both(first: Rect, second: Rect) -> Rect {
    let x = first.x.min(second.x);
    let y = first.y.min(second.y);
    Rect {
        x,
        y,
        width: (first.x + first.width).max(second.x + second.width) - x,
        height: (first.y + first.height).max(second.y + second.height) - y,
    }
}

fn shift_into(bounds: Rect, area: Rect) -> (f32, f32) {
    let along = |start: f32, length: f32, from: f32, room: f32| {
        let middle = start + length / 2.0;
        if (from..=from + room).contains(&middle) {
            0.0
        } else if length >= room {
            from + room / 2.0 - middle
        } else {
            start.clamp(from, from + room - length) - start
        }
    };
    (
        along(bounds.x, bounds.width, area.x, area.width),
        along(bounds.y, bounds.height, area.y, area.height),
    )
}
