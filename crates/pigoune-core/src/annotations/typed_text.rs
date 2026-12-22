use super::{
    AnnotationDocument, AnnotationObject, CONTENT, Geometry, Point, Rect, Shape,
    estimated_text_extent, rotated_bounds,
};

const OPAQUE: u8 = 255;

impl AnnotationDocument {
    #[must_use]
    pub fn visible_typed_texts(&self) -> Vec<&str> {
        self.objects
            .iter()
            .enumerate()
            .filter(|(_, object)| object.is_rendered())
            .filter_map(|(index, object)| Some((index, object.shape()?)))
            .filter(|(index, shape)| self.shows(shape, &self.objects[index + 1..]))
            .map(|(_, shape)| shape.text(CONTENT.id).trim())
            .filter(|text| !text.is_empty())
            .collect()
    }

    fn shows(&self, shape: &Shape, above: &[AnnotationObject]) -> bool {
        let Some(area) = bounds_of(shape) else {
            return false;
        };
        let is_inside_the_crop = self.crop.is_none_or(|crop| {
            let center = Point {
                x: area.x + area.width / 2.0,
                y: area.y + area.height / 2.0,
            };
            contains(crop.x, crop.width, center.x) && contains(crop.y, crop.height, center.y)
        });
        is_inside_the_crop
            && !above
                .iter()
                .filter(|object| object.is_rendered())
                .filter_map(AnnotationObject::shape)
                .filter(|cover| covers_what_is_below(cover))
                .filter_map(bounds_of)
                .any(|cover| overlap(area, cover))
    }
}

fn bounds_of(shape: &Shape) -> Option<Rect> {
    let extent =
        matches!(shape.geometry, Geometry::Anchor(_)).then(|| estimated_text_extent(shape));
    rotated_bounds(shape, extent)
}

fn covers_what_is_below(shape: &Shape) -> bool {
    shape.hides_content() || shape.fill_color().is_some_and(|fill| fill.a == OPAQUE)
}

fn contains(start: u32, length: u32, position: f32) -> bool {
    let start = f64::from(start);
    (start..start + f64::from(length)).contains(&f64::from(position))
}

fn overlap(first: Rect, second: Rect) -> bool {
    first.x < second.x + second.width
        && second.x < first.x + first.width
        && first.y < second.y + second.height
        && second.y < first.y + first.height
}
