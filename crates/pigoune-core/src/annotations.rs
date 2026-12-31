mod arrangement;
mod bubble;
mod capture_frames;
mod companion;
mod crop;
mod dressing;
mod dressing_memory;
mod dressing_styles;
mod geometry;
mod ink;
mod interaction;
mod layers;
mod matched_gradients;
mod options;
mod overflow;
mod session;
mod shape;
mod sketch;
mod snapping;
mod tool_memory;
mod tools;
mod typed_text;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Map;

pub use bubble::{bubble_hit, bubble_outline, bubble_parts, bubble_tail, bubble_text_box};
pub use capture_frames::{CaptureFrame, FrameFamily};
pub use companion::{Companion, CompanionFormat};
pub use crop::{CropEditor, CropRatio, SMALLEST_SIDE};
pub use dressing::{
    Background, CanvasFormat, CaptureLayout, DressedFrame, Dressing, Edges, LARGEST_CORNERS,
    LARGEST_MARGIN, STRONGEST_SHADOW, SecondCapture, Shadow, two_captures_fit,
};
pub use dressing_memory::DressingMemory;
pub use dressing_styles::{
    DressingStyle, LONGEST_STYLE_NAME, MOST_STYLES, SavedStyles, style_name, surprising_dressing,
};
pub use geometry::{
    ArrowHead, Handle, HitMode, TEXT_BACKDROP_SHARE, TEXT_OUTLINE_SHARE, arrow_curve_control,
    arrow_head, constrained_end, curve_control, curve_point, curve_polyline, dash_pattern,
    estimated_text_extent, handles, handles_with_extent, head_size_factor, hit, hit_in_mode,
    hit_with_extent, next_stroke_point, place_for_a_picture, points_bounds, rect_between, resized,
    resized_with_extent, rotate_point, rotated_bounds, rotation_handle, rotation_of,
    rounded_spot_radius, shape_bounds, shape_from_anchor, shape_from_drag, shape_from_points,
    shape_pivot, shown_handles, simplified, text_ink_margin, text_visual_bounds, translated,
    turned_points, turns_by_option,
};
pub use ink::{Ink, Nib, ink_ellipse, ink_line, ink_outline, ink_rectangle};
pub use interaction::{CursorKind, Interaction, RigidFrame, Tool, Turning};
pub use layers::{LayerEntry, layer_entries};
pub use matched_gradients::{MATCHED_GRADIENTS, matched_gradients};
pub use options::{
    Condition, DefaultValue, OptionKind, OptionSpec, Options, color_to_value, number_to_value,
    value_to_color,
};
pub use overflow::Overflow;
pub use serde_json::Value;
pub use session::{EditSession, LayerMove, Refusal};
pub use shape::{Geometry, Shape};
pub use sketch::{
    Hand, PathStep, ROUGHNESS_CHOICES, Roughness, SEED_OPTION, Stroke, seed_for_object,
    sketch_curve, sketch_line, sketch_outline, sketched_curve,
};
pub use snapping::{Guide, Snap, Snapping, guide_extent, snap_move};
pub use tool_memory::ToolMemory;
pub use tools::{
    ARROW, BADGE_SIZE, BADGE_STYLE, BLUR, BOLD, BUBBLE, BUBBLE_BUMPS, BUBBLE_BUMPS_CHOICES,
    BUBBLE_COLOR, BUBBLE_FILL, BUBBLE_FORM, BUBBLE_FORM_CHOICES, BUBBLE_SHADOW_STYLE,
    BUBBLE_SHADOW_STYLE_CHOICES, CELL, COLOR, CONTENT, CORNER_RADIUS, CURVE, DASH, DASH_CHOICES,
    DIMMING, ELLIPSE, FILL, FILL_OPACITY, FONT_FAMILY, FONT_FAMILY_CHOICES, FONT_SIZE,
    GROUP_SETTINGS, GeometryKind, HEAD, HEAD_CHOICES, HEAD_SIZE, HEAD_SIZE_CHOICES, HIGHEST_STEP,
    HIGHLIGHT_COLOR, HIGHLIGHT_OPACITY, HIGHLIGHT_WIDTH, HIGHLIGHTER, ITALIC, LETTERING,
    LETTERING_CHOICES, LINE, OPACITY, Outline, PEN, PICTURE, PICTURE_FILE, PIXELATE, RADIUS,
    RECTANGLE, ROTATION, ROUGHNESS, SEQUENCE, SEQUENCE_CHOICES, SHADOW, SHAFT, SHAFT_CHOICES,
    SMOOTH, SPOT_SHAPE, SPOT_SHAPE_CHOICES, SPOTLIGHT, STEP, STEP_NUMBER, TAIL_X, TAIL_Y, TEXT,
    TEXT_BACKGROUND, TEXT_BACKGROUND_CHOICES, TEXT_OUTLINE, ToolDefinition, WIDTH, definition,
    definitions, is_set_by_handle,
};

pub const DOCUMENT_VERSION: u32 = 1;
pub const MAX_DOCUMENT_BYTES: usize = 16 * 1024 * 1024;
const DRESSING_FIELD: &str = "dressing";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DocumentError {
    #[error("the annotations are damaged: {0}")]
    Corrupt(String),
    #[error(
        "the annotations use document version {found}, but this version of Pigoune supports up to {supported}"
    )]
    TooNew { found: u32, supported: u32 },
    #[error("the annotations are too large")]
    TooLarge,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ObjectContent {
    Known {
        shape: Shape,
        extra: Map<String, Value>,
    },
    Unknown(Map<String, Value>),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ObjectState {
    pub name: Option<String>,
    pub hidden: bool,
    pub locked: bool,
}

impl ObjectState {
    fn write_into(&self, fields: &mut Map<String, Value>) {
        if let Some(name) = &self.name {
            fields.insert("name".to_owned(), Value::from(name.clone()));
        }
        for (key, set) in [("hidden", self.hidden), ("locked", self.locked)] {
            if set {
                fields.insert(key.to_owned(), Value::Bool(true));
            }
        }
    }

    fn take_from(fields: &mut Map<String, Value>) -> Self {
        let flag = |fields: &mut Map<String, Value>, key: &str| {
            fields.remove(key).and_then(|value| value.as_bool()) == Some(true)
        };
        let name = fields
            .remove("name")
            .and_then(|value| value.as_str().map(str::to_owned))
            .filter(|name| !name.is_empty());
        Self {
            name,
            hidden: flag(fields, "hidden"),
            locked: flag(fields, "locked"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnnotationObject {
    pub id: u32,
    pub content: ObjectContent,
    pub state: ObjectState,
}

impl AnnotationObject {
    #[must_use]
    pub fn new(id: u32, shape: Shape) -> Self {
        Self {
            id,
            content: ObjectContent::Known {
                shape,
                extra: Map::new(),
            },
            state: ObjectState::default(),
        }
    }

    #[must_use]
    pub fn is_rendered(&self) -> bool {
        !self.state.hidden
    }

    #[must_use]
    pub fn is_pickable(&self) -> bool {
        self.is_rendered() && !self.state.locked
    }

    #[must_use]
    pub fn is_editable(&self) -> bool {
        !self.state.locked
    }

    #[must_use]
    pub fn shape(&self) -> Option<&Shape> {
        match &self.content {
            ObjectContent::Known { shape, .. } => Some(shape),
            ObjectContent::Unknown(_) => None,
        }
    }

    fn to_value(&self) -> Value {
        match &self.content {
            ObjectContent::Unknown(fields) => Value::Object(fields.clone()),
            ObjectContent::Known { shape, extra } => {
                let mut fields = shape.to_map();
                for (name, value) in extra {
                    fields.entry(name.clone()).or_insert_with(|| value.clone());
                }
                self.state.write_into(&mut fields);
                fields.insert("id".to_owned(), Value::from(self.id));
                Value::Object(fields)
            }
        }
    }

    fn from_value(value: Value) -> Result<Self, String> {
        let Value::Object(mut fields) = value else {
            return Err("an annotation is not an object".to_owned());
        };
        let id = fields
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|id| u32::try_from(id).ok())
            .ok_or("an annotation has no valid id")?;
        let kind = fields
            .get("kind")
            .and_then(Value::as_str)
            .ok_or("an annotation has no kind")?;
        let Some(definition) = definition(kind) else {
            return Ok(Self {
                id,
                content: ObjectContent::Unknown(fields),
                state: ObjectState::default(),
            });
        };
        let state = ObjectState::take_from(&mut fields);
        let shape = Shape::from_map(definition, &fields)
            .map_err(|error| format!("annotation {id}: {error}"))?;
        let used = shape.to_map();
        let extra = fields
            .into_iter()
            .filter(|(name, _)| name != "id" && !used.contains_key(name))
            .collect();
        Ok(Self {
            id,
            content: ObjectContent::Known { shape, extra },
            state,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AnnotationDocument {
    pub crop: Option<Crop>,
    pub dressing: Option<Dressing>,
    pub objects: Vec<AnnotationObject>,
    next_id: u32,
    extra: Map<String, Value>,
}

#[must_use]
pub fn step_label(rank: u32, sequence: &str) -> String {
    if sequence != "letters" {
        return rank.to_string();
    }
    let mut remaining = rank.max(1);
    let mut letters = Vec::new();
    while remaining > 0 {
        remaining -= 1;
        let offset = u8::try_from(remaining % 26).unwrap_or(0);
        letters.push(char::from(b'A' + offset));
        remaining /= 26;
    }
    letters.iter().rev().collect()
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the number is clamped to 0..=HIGHEST_STEP before the conversion"
)]
fn chosen_ordinal(shape: &Shape) -> Option<u32> {
    let chosen = shape
        .number(STEP_NUMBER.id)
        .round()
        .clamp(0.0, HIGHEST_STEP) as u32;
    (chosen > 0).then_some(chosen)
}

fn last_ordinal(objects: &[AnnotationObject], kind: &str) -> u32 {
    objects
        .iter()
        .filter_map(AnnotationObject::shape)
        .filter(|shape| shape.kind == kind)
        .fold(0, |previous: u32, shape| {
            chosen_ordinal(shape).unwrap_or_else(|| previous.saturating_add(1))
        })
}

impl AnnotationDocument {
    #[must_use]
    pub fn new(crop: Option<Crop>, objects: Vec<AnnotationObject>) -> Self {
        Self {
            crop,
            dressing: None,
            objects,
            next_id: 0,
            extra: Map::new(),
        }
    }

    #[must_use]
    pub fn same_content_as(&self, other: &Self) -> bool {
        self.crop == other.crop
            && self.dressing == other.dressing
            && self.objects == other.objects
            && self.extra == other.extra
    }

    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.objects.is_empty()
            && self.crop.is_none()
            && self.dressing.is_none()
            && !self.extra.contains_key(DRESSING_FIELD)
    }

    #[must_use]
    pub fn shown_dressing(&self) -> Option<&Dressing> {
        self.dressing.as_ref().filter(|dressing| !dressing.hidden)
    }

    #[must_use]
    pub fn same_masks_as(&self, other: &Self) -> bool {
        self.crop == other.crop && self.masks().eq(other.masks())
    }

    #[must_use]
    pub fn only_masks(&self) -> Self {
        let mut document = self.undressed();
        document.objects = self.masks().cloned().collect();
        document
    }

    fn masks(&self) -> impl Iterator<Item = &AnnotationObject> {
        self.objects
            .iter()
            .filter(|object| object.shape().is_some_and(Shape::hides_content))
    }

    fn change_shapes(&mut self, change: impl Fn(&Shape) -> Shape) {
        for object in &mut self.objects {
            if let ObjectContent::Known { shape, .. } = &mut object.content {
                *shape = change(shape);
            }
        }
    }

    #[must_use]
    pub fn undressed(&self) -> Self {
        let mut document = self.clone();
        document.dressing = None;
        document
    }

    #[must_use]
    pub fn companions(&self) -> Vec<Companion> {
        self.dressing
            .iter()
            .flat_map(Dressing::companions)
            .chain(self.placed_companions())
            .collect()
    }

    #[must_use]
    pub fn placed_companions(&self) -> Vec<Companion> {
        self.objects
            .iter()
            .filter_map(AnnotationObject::shape)
            .filter_map(Shape::placed_picture)
            .collect()
    }

    #[must_use]
    pub fn final_size(&self, natural: (u32, u32)) -> (u32, u32) {
        dressing::final_size(natural, self.crop, self.shown_dressing())
    }

    pub fn reserve_id(&mut self) -> u32 {
        let id = self.next_object_id();
        self.next_id = id.saturating_add(1);
        id
    }

    #[must_use]
    pub fn next_object_id(&self) -> u32 {
        self.objects
            .iter()
            .map(|object| object.id)
            .max()
            .map_or(1, |highest| highest.saturating_add(1))
            .max(self.next_id)
    }

    #[must_use]
    pub fn ordinal(&self, id: u32) -> Option<u32> {
        let place = self.objects.iter().position(|object| object.id == id)?;
        let kind = &self.objects[place].shape()?.kind;
        Some(last_ordinal(&self.objects[..=place], kind))
    }

    #[must_use]
    pub fn next_ordinal(&self, kind: &str) -> u32 {
        last_ordinal(&self.objects, kind).saturating_add(1)
    }

    #[must_use]
    pub fn ordinal_of_a_new(&self, shape: &Shape) -> u32 {
        chosen_ordinal(shape).unwrap_or_else(|| self.next_ordinal(&shape.kind))
    }

    #[must_use]
    pub fn ordinal_without_a_choice(&self, id: Option<u32>, kind: &str) -> u32 {
        let before = id
            .and_then(|id| self.objects.iter().position(|object| object.id == id))
            .unwrap_or(self.objects.len());
        last_ordinal(&self.objects[..before], kind).saturating_add(1)
    }

    #[must_use]
    pub fn exposed_masks(&self) -> Vec<u32> {
        self.objects
            .iter()
            .filter(|object| {
                object.state.hidden && object.shape().is_some_and(Shape::hides_content)
            })
            .map(|object| object.id)
            .collect()
    }

    pub fn from_json(text: &str) -> Result<Self, DocumentError> {
        if text.len() > MAX_DOCUMENT_BYTES {
            return Err(DocumentError::TooLarge);
        }
        let value: Value = serde_json::from_str(text)
            .map_err(|error| DocumentError::Corrupt(error.to_string()))?;
        let Value::Object(mut fields) = value else {
            return Err(DocumentError::Corrupt(
                "the document is not an object".to_owned(),
            ));
        };
        let found = fields
            .remove("version")
            .and_then(|version| version.as_u64())
            .and_then(|version| u32::try_from(version).ok())
            .ok_or_else(|| DocumentError::Corrupt("the document has no version".to_owned()))?;
        if found > DOCUMENT_VERSION {
            return Err(DocumentError::TooNew {
                found,
                supported: DOCUMENT_VERSION,
            });
        }
        let stored_next_id = fields
            .remove("next_id")
            .and_then(|value| value.as_u64())
            .and_then(|value| u32::try_from(value).ok());
        let crop = match fields.remove("crop") {
            None | Some(Value::Null) => None,
            Some(crop) => Some(
                serde_json::from_value(crop)
                    .map_err(|error| DocumentError::Corrupt(format!("crop: {error}")))?,
            ),
        };
        let dressing = fields
            .get(DRESSING_FIELD)
            .and_then(|stored| Dressing::deserialize(stored).ok())
            .map(Dressing::within_limits);
        if dressing.is_some() || fields.get(DRESSING_FIELD).is_some_and(Value::is_null) {
            fields.remove(DRESSING_FIELD);
        }
        let Some(Value::Array(objects)) = fields.remove("objects") else {
            return Err(DocumentError::Corrupt(
                "the document has no objects".to_owned(),
            ));
        };
        let objects: Vec<AnnotationObject> = objects
            .into_iter()
            .map(AnnotationObject::from_value)
            .collect::<Result<_, _>>()
            .map_err(DocumentError::Corrupt)?;
        let mut seen = std::collections::HashSet::new();
        if let Some(repeated) = objects.iter().find(|object| !seen.insert(object.id)) {
            return Err(DocumentError::Corrupt(format!(
                "annotation {} appears twice",
                repeated.id
            )));
        }
        let highest = objects.iter().map(|object| object.id).max().unwrap_or(0);
        let next_id = stored_next_id.filter(|next| *next > highest).unwrap_or(0);
        Ok(Self {
            crop,
            dressing,
            objects,
            next_id,
            extra: fields,
        })
    }

    pub fn to_json(&self) -> Result<String, DocumentError> {
        if let Some(object) = self.objects.iter().find(|object| {
            object
                .shape()
                .is_some_and(|shape| !shape.numbers_are_finite())
        }) {
            return Err(DocumentError::Corrupt(format!(
                "annotation {} has a number that is not finite",
                object.id
            )));
        }
        let mut fields = self.extra.clone();
        fields.insert("version".to_owned(), Value::from(DOCUMENT_VERSION));
        if let Some(crop) = &self.crop {
            fields.insert(
                "crop".to_owned(),
                serde_json::to_value(crop).unwrap_or(Value::Null),
            );
        }
        if let Some(dressing) = &self.dressing {
            fields.insert(
                DRESSING_FIELD.to_owned(),
                serde_json::to_value(dressing).unwrap_or(Value::Null),
            );
        }
        let objects = self
            .objects
            .iter()
            .map(AnnotationObject::to_value)
            .collect();
        fields.insert("objects".to_owned(), Value::Array(objects));
        let highest = self
            .objects
            .iter()
            .map(|object| object.id)
            .max()
            .unwrap_or(0);
        if self.next_id > highest.saturating_add(1) {
            fields.insert("next_id".to_owned(), Value::from(self.next_id));
        }
        let text = Value::Object(fields).to_string();
        if text.len() > MAX_DOCUMENT_BYTES {
            return Err(DocumentError::TooLarge);
        }
        Ok(text)
    }
}

impl Serialize for AnnotationObject {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_value().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for AnnotationObject {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::from_value(Value::deserialize(deserializer)?).map_err(D::Error::custom)
    }
}
