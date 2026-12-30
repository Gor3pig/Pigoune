use super::{
    AnnotationDocument, AnnotationObject, BUBBLE_FILL, CONTENT, DIMMING, FONT_SIZE, Geometry,
    OPACITY, Rect, Shape, TEXT_BACKGROUND, WIDTH, estimated_text_extent, rotated_bounds,
};

const OPAQUE: u8 = 255;
const FAINTEST_OPACITY: f32 = 0.05;
const DARKEST_DIMMING: f32 = 0.95;
const FIRST_WIDE_LETTER: char = '\u{1100}';
const WIDE_LETTER: f32 = 1.15;
const CAPITAL_LETTER: f32 = 0.85;
const SMALL_LETTER: f32 = 0.7;

impl AnnotationDocument {
    #[must_use]
    pub fn visible_typed_texts(&self, picture_width: u32, picture_height: u32) -> Vec<&str> {
        let picture = Rect {
            x: 0.0,
            y: 0.0,
            width: length(picture_width),
            height: length(picture_height),
        };
        self.objects
            .iter()
            .enumerate()
            .filter(|(_, object)| object.is_rendered())
            .filter_map(|(index, object)| Some((index, object.shape()?)))
            .filter(|(_, shape)| shape.number(OPACITY.id) > FAINTEST_OPACITY)
            .filter(|(index, shape)| self.shows(shape, &self.objects[index + 1..], picture))
            .map(|(_, shape)| shape.text(CONTENT.id).trim())
            .filter(|text| !text.is_empty())
            .collect()
    }

    fn shows(&self, shape: &Shape, above: &[AnnotationObject], picture: Rect) -> bool {
        let Some(area) = bounds_of(shape, roomy_extent(shape)) else {
            return false;
        };
        let is_in_the_picture = match self.crop {
            Some(crop) => is_inside(
                area,
                Rect {
                    x: length(crop.x),
                    y: length(crop.y),
                    width: length(crop.width),
                    height: length(crop.height),
                },
            ),
            None => bounds_of(shape, estimated_text_extent(shape))
                .is_some_and(|area| overlap(area, picture)),
        };
        is_in_the_picture
            && !above
                .iter()
                .filter(|object| object.is_rendered())
                .filter_map(AnnotationObject::shape)
                .any(|cover| hides(cover, shape, area))
    }
}

fn length(pixels: u32) -> f32 {
    f32::from(u16::try_from(pixels).unwrap_or(u16::MAX))
}

fn roomy_extent(shape: &Shape) -> (f32, f32) {
    let (_, height) = estimated_text_extent(shape);
    let widest = shape
        .text(CONTENT.id)
        .lines()
        .map(|line| line.chars().map(width_of_letter).sum::<f32>())
        .fold(0.0, f32::max);
    (widest * shape.number(FONT_SIZE.id), height * 1.2)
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
        return cover.number(DIMMING.id) >= DARKEST_DIMMING && !is_inside(area, covered);
    }
    is_opaque(cover, text) && overlap(area, covered)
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
