use super::arrangement::{Pose, carried};
use super::bubble::bubble_words_box;
use super::dressing::final_canvas;
use super::{
    AnnotationDocument, AnnotationObject, BUBBLE_FILL, CONTENT, Crop, DIMMING, FONT_SIZE, Geometry,
    OPACITY, Overflow, Rect, Shape, TEXT_BACKGROUND, WIDTH, estimated_text_extent, rotated_bounds,
    shape_bounds,
};

const OPAQUE: u8 = 255;
const FAINTEST_OPACITY: f32 = 0.05;
const DARKEST_DIMMING: f32 = 0.95;
const FIRST_WIDE_LETTER: char = '\u{1100}';
const WIDE_LETTER: f32 = 1.15;
const CAPITAL_LETTER: f32 = 0.85;
const SMALL_LETTER: f32 = 0.7;
const ROW_HEIGHT: f32 = 1.25;
const ROOMY_ROW: f32 = 1.2;

impl AnnotationDocument {
    #[must_use]
    pub fn visible_typed_texts(&self, picture_width: u32, picture_height: u32) -> Vec<&str> {
        let picture = Crop {
            x: 0,
            y: 0,
            width: picture_width,
            height: picture_height,
        };
        self.objects
            .iter()
            .enumerate()
            .filter(|(_, object)| object.is_rendered())
            .filter_map(|(index, object)| Some((index, object.shape()?)))
            .filter(|(_, shape)| shape.number(OPACITY.id) > FAINTEST_OPACITY)
            .filter(|(index, shape)| self.shows(*index, shape, picture))
            .map(|(_, shape)| shape.text(CONTENT.id).trim())
            .filter(|text| !text.is_empty())
            .collect()
    }

    fn shows(&self, index: usize, shape: &Shape, picture: Crop) -> bool {
        let Some(area) = area_of_the_words(shape) else {
            return false;
        };
        let pose = self.pose_of_the_first(Some((picture.width, picture.height)));
        let flat = pose.map(|pose| carried(shape, pose, Pose::FLAT, &roomy_extent));
        let flat = flat.as_ref().unwrap_or(shape);
        let is_in_the_picture = match self.crop {
            Some(crop) => {
                area_of_the_words(flat).is_some_and(|area| is_inside(area, place_of(crop)))
            }
            None => bounds_of(flat, estimated_text_extent(flat))
                .is_some_and(|area| overlap(area, place_of(picture))),
        };
        (is_in_the_picture || self.shows_on_the_backdrop(index, area, picture))
            && !self.objects[index + 1..]
                .iter()
                .filter(|object| object.is_rendered())
                .filter_map(AnnotationObject::shape)
                .any(|cover| {
                    hides(cover, shape, area) || self.leaves_in_the_dark(cover, area, picture)
                })
    }

    fn leaves_in_the_dark(&self, cover: &Shape, area: Rect, picture: Crop) -> bool {
        is_a_dark_spotlight(cover)
            && self.crop.is_some_and(|crop| {
                !is_inside(area, place_of(crop)) && self.overflow(picture).is_cut_by_the_crop(cover)
            })
    }

    const fn overflow(&self, picture: Crop) -> Overflow<'_> {
        Overflow {
            document: self,
            picture: Some((picture.width, picture.height)),
            measure: &roomy_extent,
        }
    }

    fn shows_on_the_backdrop(&self, index: usize, area: Rect, picture: Crop) -> bool {
        let Some(dressing) = self.shown_dressing() else {
            return false;
        };
        let canvas = final_canvas(self.crop.unwrap_or(picture), Some(dressing));
        is_inside(area, canvas) && self.overflow(picture).allows(index)
    }
}

fn place_of(area: Crop) -> Rect {
    Rect {
        x: length(area.x),
        y: length(area.y),
        width: length(area.width),
        height: length(area.height),
    }
}

fn length(pixels: u32) -> f32 {
    f32::from(u16::try_from(pixels).unwrap_or(u16::MAX))
}

fn roomy_extent(shape: &Shape) -> (f32, f32) {
    if shape.kind == "bubble" {
        return roomy_extent_in_a_bubble(shape);
    }
    let (_, height) = estimated_text_extent(shape);
    let widest = shape
        .text(CONTENT.id)
        .lines()
        .map(|line| line.chars().map(width_of_letter).sum::<f32>())
        .fold(0.0, f32::max);
    (widest * shape.number(FONT_SIZE.id), height * ROOMY_ROW)
}

fn roomy_extent_in_a_bubble(shape: &Shape) -> (f32, f32) {
    let size = shape.number(FONT_SIZE.id);
    let (place, height) = estimated_text_extent(shape);
    let content = shape.text(CONTENT.id);
    let widest = content.chars().map(width_of_letter).fold(0.0, f32::max);
    let room = (place / size.max(1.0)).max(widest).max(1.0);
    let rows: f32 = content.split('\n').map(|line| rows_of(line, room)).sum();
    (
        widest * size,
        height.max(rows * size * ROW_HEIGHT) * ROOMY_ROW,
    )
}

fn rows_of(line: &str, room: f32) -> f32 {
    let mut rows = 1.0;
    let mut filled = 0.0;
    for width in line.chars().map(width_of_letter) {
        if filled + width > room {
            rows += 1.0;
            filled = 0.0;
        }
        filled += width;
    }
    rows
}

fn width_of_letter(letter: char) -> f32 {
    if letter >= FIRST_WIDE_LETTER {
        WIDE_LETTER
    } else if letter.is_uppercase() {
        CAPITAL_LETTER
    } else {
        SMALL_LETTER
    }
}

fn area_of_the_words(shape: &Shape) -> Option<Rect> {
    let extent = roomy_extent(shape);
    let mut whole = shape.clone();
    if let Some(words) = bubble_words_box(shape, extent)
        && let Some(bounds) = shape_bounds(shape)
    {
        whole.geometry = Geometry::Box(around(bounds, words));
    }
    bounds_of(&whole, extent)
}

fn around(first: Rect, second: Rect) -> Rect {
    let (x, y) = (first.x.min(second.x), first.y.min(second.y));
    let right = (first.x + first.width).max(second.x + second.width);
    let bottom = (first.y + first.height).max(second.y + second.height);
    Rect {
        x,
        y,
        width: right - x,
        height: bottom - y,
    }
}

fn bounds_of(shape: &Shape, extent: (f32, f32)) -> Option<Rect> {
    rotated_bounds(
        shape,
        matches!(shape.geometry, Geometry::Anchor(_)).then_some(extent),
    )
}

fn hides(cover: &Shape, text: &Shape, area: Rect) -> bool {
    let Some(covered) = bounds_of(cover, roomy_extent(cover)) else {
        return false;
    };
    if cover.kind == "spotlight" {
        return is_a_dark_spotlight(cover) && !is_inside(area, covered);
    }
    is_opaque(cover, text) && overlap(area, covered)
}

fn is_a_dark_spotlight(shape: &Shape) -> bool {
    shape.kind == "spotlight" && shape.number(DIMMING.id) >= DARKEST_DIMMING
}

fn is_opaque(cover: &Shape, text: &Shape) -> bool {
    match cover.kind.as_str() {
        "bubble" => cover.paint(BUBBLE_FILL.id).a == OPAQUE,
        "text" => cover.choice(TEXT_BACKGROUND.id) == "bubble" && cover.stroke_color().a == OPAQUE,
        "pen" | "highlighter" | "line" => {
            cover.stroke_color().a == OPAQUE
                && cover.number(WIDTH.id) * 2.0 >= text.number(FONT_SIZE.id)
        }
        "picture" => cover.number(OPACITY.id) >= 1.0,
        _ => cover.hides_content() || cover.fill_color().is_some_and(|fill| fill.a == OPAQUE),
    }
}

fn is_inside(inner: Rect, outer: Rect) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.width <= outer.x + outer.width
        && inner.y + inner.height <= outer.y + outer.height
}

fn overlap(first: Rect, second: Rect) -> bool {
    first.x < second.x + second.width
        && second.x < first.x + first.width
        && first.y < second.y + second.height
        && second.y < first.y + first.height
}
