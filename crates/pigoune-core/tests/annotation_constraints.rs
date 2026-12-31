use pigoune_core::annotations::{
    ARROW, AnnotationDocument, ELLIPSE, EditSession, Geometry, GeometryKind, HIGHLIGHTER,
    Interaction, Options, PEN, Point, RECTANGLE, Rect, Shape, Snapping, Tool, constrained_end,
    rotate_point,
};

fn point(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn near(left: f32, right: f32) -> bool {
    (left - right).abs() < 1e-3
}

fn same(left: Point, right: Point) -> bool {
    near(left.x, right.x) && near(left.y, right.y)
}

#[test]
fn a_box_becomes_a_square_on_the_longest_side_in_the_direction_of_the_drag() {
    let origin = point(10.0, 10.0);

    assert!(same(
        constrained_end(origin, point(60.0, 30.0), GeometryKind::Box),
        point(60.0, 60.0)
    ));
    assert!(same(
        constrained_end(origin, point(-20.0, 40.0), GeometryKind::Box),
        point(-20.0, 40.0)
    ));
    assert!(same(
        constrained_end(origin, point(-40.0, -10.0), GeometryKind::Box),
        point(-40.0, -40.0)
    ));
}

#[test]
fn a_segment_snaps_to_the_nearest_multiple_of_forty_five_degrees_and_keeps_its_length() {
    let origin = point(0.0, 0.0);

    let nearly_flat = constrained_end(origin, point(100.0, 8.0), GeometryKind::TwoPoints);
    assert!(near(nearly_flat.y, 0.0));
    assert!(near(nearly_flat.x, 100.0_f32.hypot(8.0)));

    let diagonal = constrained_end(origin, point(50.0, 60.0), GeometryKind::TwoPoints);
    assert!(near(diagonal.x, diagonal.y));
    assert!(near(diagonal.x.hypot(diagonal.y), 50.0_f32.hypot(60.0)));

    let upward = constrained_end(origin, point(3.0, -90.0), GeometryKind::TwoPoints);
    assert!(near(upward.x, 0.0));
    assert!(near(upward.y, -(3.0_f32.hypot(90.0))));
}

#[test]
fn points_and_strokes_are_never_constrained() {
    let end = point(7.0, 3.0);

    assert!(same(
        constrained_end(point(0.0, 0.0), end, GeometryKind::Polyline),
        end
    ));
    assert!(same(
        constrained_end(point(0.0, 0.0), end, GeometryKind::Anchor),
        end
    ));
}

fn drawn_with(
    tool: &'static pigoune_core::annotations::ToolDefinition,
    constrained: bool,
    end: Point,
) -> Geometry {
    let mut session = EditSession::new(AnnotationDocument::default());
    let mut interaction = Interaction::new();
    interaction.set_constrained(constrained);
    let options = Options::defaults(tool.options);
    interaction.press(
        &mut session,
        Tool::Draw(tool),
        &options,
        point(0.0, 0.0),
        5.0,
    );
    interaction.drag(&mut session, end);
    interaction.release(&mut session, end);
    session
        .document()
        .objects
        .last()
        .and_then(|object| object.shape())
        .expect("a shape was drawn")
        .geometry
        .clone()
}

#[test]
fn a_constrained_rectangle_and_ellipse_come_out_square() {
    for tool in [&RECTANGLE, &ELLIPSE] {
        let Geometry::Box(rect) = drawn_with(tool, true, point(120.0, 40.0)) else {
            panic!("a box");
        };
        assert!(near(rect.width, rect.height));
        assert!(near(rect.width, 120.0));
    }
}

#[test]
fn a_free_rectangle_keeps_the_proportions_of_the_drag() {
    let Geometry::Box(rect) = drawn_with(&RECTANGLE, false, point(120.0, 40.0)) else {
        panic!("a box");
    };
    assert!(near(rect.width, 120.0));
    assert!(near(rect.height, 40.0));
}

#[test]
fn a_constrained_arrow_is_horizontal_when_dragged_nearly_flat() {
    let Geometry::TwoPoints { from, to } = drawn_with(&ARROW, true, point(100.0, 9.0)) else {
        panic!("two points");
    };
    assert!(near(from.y, to.y));
    assert!(to.x > from.x);
}

fn stroke_of(moves: &[(bool, Point)]) -> Vec<Point> {
    let mut session = EditSession::new(AnnotationDocument::default());
    let mut interaction = Interaction::new();
    let options = Options::defaults(HIGHLIGHTER.options);
    let (start, rest) = moves.split_first().expect("a press");
    interaction.set_constrained(start.0);
    interaction.press(
        &mut session,
        Tool::Draw(&HIGHLIGHTER),
        &options,
        start.1,
        5.0,
    );
    for (shift, at) in rest {
        interaction.set_constrained(*shift);
        interaction.drag(&mut session, *at);
    }
    let last = rest.last().expect("a move").1;
    interaction.release(&mut session, last);
    match &session.document().objects[0]
        .shape()
        .expect("drawn")
        .geometry
    {
        Geometry::Polyline(points) => points.clone(),
        other => panic!("a stroke, got {other:?}"),
    }
}

#[test]
fn shift_held_at_the_press_draws_a_straight_stroke() {
    let wave = [
        (true, point(0.0, 0.0)),
        (true, point(40.0, 9.0)),
        (true, point(80.0, -7.0)),
        (true, point(120.0, 5.0)),
    ];
    let stroke = stroke_of(&wave);
    assert_eq!(stroke.len(), 2);
    assert!(near(stroke[0].y, 0.0) && near(stroke[1].y, 0.0));
    assert!(near(stroke[1].x, 120.0_f32.hypot(5.0)));

    let mut free_at_the_end = wave;
    free_at_the_end[3].0 = false;
    let stroke = stroke_of(&free_at_the_end);
    assert_eq!(stroke.len(), 2, "letting go of Shift keeps it straight");
    assert!(same(stroke[1], point(120.0, 5.0)));
}

#[test]
fn shift_pressed_after_the_start_leaves_the_stroke_free() {
    let stroke = stroke_of(&[
        (false, point(0.0, 0.0)),
        (true, point(40.0, 30.0)),
        (true, point(80.0, -30.0)),
        (true, point(120.0, 5.0)),
    ]);
    assert!(stroke.len() > 2);
}

fn boxed(rotation: f32) -> Shape {
    Shape::new(
        "rectangle",
        Geometry::Box(Rect {
            x: 100.0,
            y: 100.0,
            width: 200.0,
            height: 50.0,
        }),
        Options::defaults(RECTANGLE.options),
    )
    .with_option("rotation", rotation.into())
}

fn dragged(shape: Shape, shift: bool, from: Point, to: Point, snapping: Option<Snapping>) -> Shape {
    let mut session = EditSession::new(AnnotationDocument::default());
    let id = session.add(shape);
    session.select(Some(id));
    let mut interaction = Interaction::new();
    interaction.set_constrained(shift);
    interaction.set_snapping(snapping);
    let options = Options::new();
    assert!(interaction.press(&mut session, Tool::Select, &options, from, 9.0));
    interaction.drag(&mut session, to);
    interaction.release(&mut session, to);
    session.shape_of(id).expect("still there").clone()
}

fn rect_of(shape: &Shape) -> Rect {
    match shape.geometry {
        Geometry::Box(rect) => rect,
        _ => panic!("a box"),
    }
}

#[test]
fn shift_keeps_the_proportions_from_every_corner() {
    for (corner, to) in [
        (point(300.0, 150.0), point(420.0, 160.0)),
        (point(100.0, 100.0), point(-20.0, 90.0)),
        (point(300.0, 100.0), point(310.0, 0.0)),
        (point(100.0, 150.0), point(150.0, 130.0)),
    ] {
        let rect = rect_of(&dragged(boxed(0.0), true, corner, to, None));
        assert!(near(rect.width / rect.height, 4.0), "{corner:?} {rect:?}");
        let free = rect_of(&dragged(boxed(0.0), false, corner, to, None));
        assert!(!near(free.width / free.height, 4.0));
    }
    let side = rect_of(&dragged(
        boxed(0.0),
        true,
        point(300.0, 125.0),
        point(400.0, 125.0),
        None,
    ));
    assert!(near(side.width, 300.0) && near(side.height, 50.0));
}

#[test]
fn shift_keeps_the_proportions_of_a_turned_shape() {
    let pivot = point(200.0, 125.0);
    let corner = rotate_point(point(300.0, 150.0), pivot, 30.0);
    let to = point(corner.x + 60.0, corner.y + 10.0);
    let turned = dragged(boxed(30.0), true, corner, to, None);
    let rect = rect_of(&turned);
    assert!((rect.width / rect.height - 4.0).abs() < 0.01, "{rect:?}");
    assert!(rect.width > 200.0);
}

#[test]
fn shift_keeps_a_stroke_in_proportion() {
    let stroke = Shape::new(
        "pen",
        Geometry::Polyline(vec![point(0.0, 0.0), point(50.0, 40.0), point(100.0, 20.0)]),
        Options::defaults(PEN.options),
    );
    let resized = dragged(stroke, true, point(100.0, 40.0), point(200.0, 45.0), None);
    let Geometry::Polyline(points) = &resized.geometry else {
        panic!("a stroke");
    };
    assert!(same(points[1], point(100.0, 80.0)));
    assert!(same(points[2], point(200.0, 40.0)));
}

#[test]
fn shift_moves_along_one_axis_even_near_a_guide() {
    let snapping = Some(Snapping {
        tolerance: 6.0,
        area: Rect {
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 256.0,
        },
        captures: [None, None],
    });
    let across = rect_of(&dragged(
        boxed(0.0),
        true,
        point(150.0, 100.0),
        point(215.0, 104.0),
        snapping,
    ));
    assert!(near(across.y, 100.0), "the guide at 128 must not pull it");
    assert!(near(across.x, 165.0) && near(across.width, 200.0));

    let down = rect_of(&dragged(
        boxed(0.0),
        true,
        point(150.0, 100.0),
        point(160.0, 140.0),
        None,
    ));
    assert!(near(down.x, 100.0) && near(down.y, 140.0));
}
