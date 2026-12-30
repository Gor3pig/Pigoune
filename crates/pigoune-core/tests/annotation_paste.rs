use pigoune_core::annotations::{
    AnnotationDocument, EditSession, Geometry, Options, Point, Rect, Shape, number_to_value,
};

const WHOLE: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: 400.0,
    height: 300.0,
};

fn boxed(kind: &str, x: f32, y: f32, width: f32, height: f32) -> Shape {
    let place = Rect {
        x,
        y,
        width,
        height,
    };
    Shape::new(kind, Geometry::Box(place), Options::new())
}

fn place(session: &EditSession, id: u32) -> Rect {
    match session.shape_of(id).expect("a shape").geometry {
        Geometry::Box(place) => place,
        _ => panic!("a box"),
    }
}

fn corner(session: &EditSession, id: u32) -> (i32, i32) {
    let at = place(session, id);
    let whole = |value: f32| format!("{value:.0}").parse().expect("a number");
    (whole(at.x), whole(at.y))
}

fn pasted(session: &mut EditSession, shape: &Shape, area: Rect) -> u32 {
    assert!(session.paste(std::slice::from_ref(shape), area, 16.0));
    session.selected().expect("pasted")
}

#[test]
fn a_pasted_annotation_keeps_its_place_on_another_image() {
    let mut session = EditSession::new(AnnotationDocument::default());
    let shape = boxed("rectangle", 120.0, 80.0, 60.0, 40.0);
    let id = pasted(&mut session, &shape, WHOLE);
    assert_eq!(corner(&session, id), (120, 80));
    assert_eq!(session.selected(), Some(id));
    assert!(session.undo());
    assert_eq!(session.count(), 0, "in one step");
}

#[test]
fn every_paste_on_the_same_image_can_be_seen() {
    let mut session = EditSession::new(AnnotationDocument::default());
    let first = session.add(boxed("rectangle", 120.0, 80.0, 60.0, 40.0));
    let copied = session.shape_of(first).expect("a shape").clone();
    let corners: Vec<_> = (0..3)
        .map(|_| {
            let id = pasted(&mut session, &copied, WHOLE);
            corner(&session, id)
        })
        .collect();
    assert_eq!(corners, [(136, 96), (152, 112), (168, 128)]);
}

#[test]
fn an_annotation_from_a_larger_image_is_brought_back_inside() {
    let mut session = EditSession::new(AnnotationDocument::default());
    for (shape, expected) in [
        (boxed("rectangle", 900.0, 80.0, 60.0, 40.0), (340, 80)),
        (boxed("ellipse", 900.0, 700.0, 60.0, 40.0), (340, 260)),
        (boxed("rectangle", 380.0, 10.0, 30.0, 30.0), (380, 10)),
        (boxed("rectangle", 900.0, 10.0, 600.0, 30.0), (-100, 10)),
    ] {
        let id = pasted(&mut session, &shape, WHOLE);
        assert_eq!(corner(&session, id), expected);
    }
    let cropped = Rect {
        x: 200.0,
        y: 100.0,
        width: 100.0,
        height: 100.0,
    };
    let shape = boxed("rectangle", 10.0, 10.0, 20.0, 20.0);
    let id = pasted(&mut session, &shape, cropped);
    assert_eq!(corner(&session, id), (200, 100), "inside the crop");

    let line = Shape::new(
        "line",
        Geometry::TwoPoints {
            from: Point { x: 800.0, y: 20.0 },
            to: Point { x: 860.0, y: 20.0 },
        },
        Options::new(),
    );
    let id = pasted(&mut session, &line, WHOLE);
    let Geometry::TwoPoints { from, to } = session.shape_of(id).expect("a line").geometry else {
        panic!("a line");
    };
    assert!(from.x >= 0.0 && to.x <= 400.0 && (to.x - from.x - 60.0).abs() < 0.01);
}

#[test]
fn a_mask_never_hides_less_on_a_larger_image() {
    let blur = boxed("blur", 0.0, 0.0, 50.0, 50.0).with_option("radius", number_to_value(5.0));
    let strength = |shape: &Shape, option: &str| format!("{:.0}", shape.number(option));
    assert_eq!(
        strength(&blur.hiding_as_much_as_a_new_one(400), "radius"),
        "12"
    );
    assert_eq!(
        strength(&blur.hiding_as_much_as_a_new_one(2400), "radius"),
        "36"
    );
    let strong = blur.with_option("radius", number_to_value(90.0));
    assert_eq!(
        strength(&strong.hiding_as_much_as_a_new_one(2400), "radius"),
        "90"
    );
    let cells = boxed("pixelate", 0.0, 0.0, 50.0, 50.0);
    assert_eq!(
        strength(&cells.hiding_as_much_as_a_new_one(2400), "cell"),
        "36"
    );
    let other = boxed("rectangle", 0.0, 0.0, 50.0, 50.0);
    assert_eq!(other.hiding_as_much_as_a_new_one(2400), other);
}

#[test]
fn a_pasted_badge_takes_the_next_number() {
    let mut session = EditSession::new(AnnotationDocument::default());
    let at = |x: f32| Geometry::Anchor(Point { x, y: 50.0 });
    let badge = Shape::new("step", at(50.0), Options::new());
    let first = session.add(badge.with_option("start", number_to_value(4.0)));
    let copied = session.shape_of(first).expect("a badge").clone();
    let pasted = pasted(&mut session, &copied, WHOLE);
    assert_eq!(session.document().ordinal(pasted), Some(5));
}
