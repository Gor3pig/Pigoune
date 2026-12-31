use pigoune_core::annotations::{
    AnnotationDocument, AnnotationObject, Background, CanvasFormat, CaptureFrame, CaptureLayout,
    Color, Companion, CompanionFormat, Crop, Dressing, EditSession, Geometry, Interaction, Options,
    Overflow, Point, Rect, Shape, Tool, definition, estimated_text_extent, rotated_bounds,
    rotation_of, shape_bounds, translated,
};

const PICTURE: (u32, u32) = (1000, 800);

fn shape(kind: &str, geometry: Geometry) -> Shape {
    let definition = definition(kind).expect("known");
    Shape::new(kind, geometry, Options::defaults(definition.options))
}

fn boxed(kind: &str, x: f32, y: f32, width: f32, height: f32) -> Shape {
    let bounds = Rect {
        x,
        y,
        width,
        height,
    };
    shape(kind, Geometry::Box(bounds))
}

fn badge(x: f32, y: f32) -> Shape {
    shape("step", Geometry::Anchor(Point { x, y }))
}

fn arrow(from: (f32, f32), to: (f32, f32)) -> Shape {
    let point = |(x, y): (f32, f32)| Point { x, y };
    let geometry = Geometry::TwoPoints {
        from: point(from),
        to: point(to),
    };
    shape("arrow", geometry)
}

fn second(name: &str) -> Companion {
    Companion::of(name.as_bytes(), CompanionFormat::Png)
}

fn plain() -> Dressing {
    let color = Color {
        r: 20,
        g: 30,
        b: 40,
        a: 255,
    };
    Dressing::new(Background::Color { color }, 10, 0, 0)
}

fn with_two(layout: CaptureLayout) -> Dressing {
    plain()
        .with_layout(layout)
        .with_second(Some(second("second")))
}

fn session(dressing: Option<Dressing>, shapes: Vec<Shape>) -> EditSession {
    let objects = (1..).zip(shapes);
    let objects = objects
        .map(|(id, shape)| AnnotationObject::new(id, shape))
        .collect();
    let mut document = AnnotationDocument::new(None, objects);
    document.dressing = dressing;
    let mut session = EditSession::new(document);
    session.set_picture_size(PICTURE.0, PICTURE.1);
    session.know_proportions(vec![
        (second("second"), 1.25),
        (second("tall"), 0.5),
        (second("wide"), 3.0),
    ]);
    session
}

fn the_shape(session: &EditSession) -> Shape {
    session.document().objects[0]
        .shape()
        .expect("a shape")
        .clone()
}

fn middle_of(shape: &Shape) -> (f32, f32) {
    let bounds = shape_bounds(shape).expect("bounds");
    (
        bounds.x + bounds.width / 2.0,
        bounds.y + bounds.height / 2.0,
    )
}

fn is_near(seen: (f32, f32), wanted: (f32, f32)) -> bool {
    (seen.0 - wanted.0).abs() < 0.02 && (seen.1 - wanted.1).abs() < 0.02
}

fn turned(point: (f32, f32), middle: (f32, f32), degrees: f32) -> (f32, f32) {
    let (sine, cosine) = degrees.to_radians().sin_cos();
    let (across, down) = (point.0 - middle.0, point.1 - middle.1);
    (
        middle.0 + across * cosine - down * sine,
        middle.1 + across * sine + down * cosine,
    )
}

fn crop(x: u32, y: u32, width: u32, height: u32) -> Crop {
    Crop {
        x,
        y,
        width,
        height,
    }
}

fn origin_of_the_second(session: &EditSession) -> (f32, f32, f32) {
    let document = session.document();
    let area = document
        .crop
        .unwrap_or_else(|| crop(0, 0, PICTURE.0, PICTURE.1));
    let dressing = document.shown_dressing().expect("a backdrop");
    let frame = dressing.frame(area.width, area.height);
    let placed = frame.second.expect("a second capture");
    let place = |start: u32, to: u32, from: u32| {
        f32::from(u16::try_from(start + to).expect("small"))
            - f32::from(u16::try_from(from).expect("small"))
    };
    #[expect(clippy::cast_possible_truncation, reason = "a small angle")]
    let tilt = placed.tilt as f32;
    (
        place(area.x, placed.left, frame.left),
        place(area.y, placed.top, frame.top),
        tilt,
    )
}

fn is_shown(session: &mut EditSession) -> bool {
    session.select(None);
    session.select_all() && session.selection().contains(&1)
}

#[test]
fn a_blur_over_the_second_capture_stays_on_what_it_hides_when_the_first_is_cropped() {
    for cropped in [
        crop(0, 0, 900, 800),
        crop(100, 0, 900, 800),
        crop(0, 60, 1000, 740),
        crop(0, 0, 1000, 700),
        crop(40, 30, 700, 600),
    ] {
        let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
        let (left, top, _) = origin_of_the_second(&session);
        session.add(boxed("blur", left + 100.0, top + 200.0, 200.0, 40.0));
        let before = the_shape(&session);
        assert!(session.set_crop(Some(cropped)));
        let (left, top, _) = origin_of_the_second(&session);
        let across = |width: u32, height: u32| {
            f32::from(u16::try_from(width.max(height * 5 / 4)).expect("small"))
        };
        let ratio = across(cropped.width, cropped.height) / 1000.0;
        let after = shape_bounds(&the_shape(&session)).expect("bounds");
        assert!(
            is_near(
                (after.x, after.y),
                (left + 100.0 * ratio, top + 200.0 * ratio)
            ),
            "{cropped:?}: {after:?}"
        );
        assert!(
            is_near((after.width, after.height), (200.0 * ratio, 40.0 * ratio)),
            "{cropped:?}: {after:?}"
        );
        assert!(is_shown(&mut session), "{cropped:?}: it still hides");
        assert!(session.undo());
        assert_eq!(the_shape(&session), before);
        assert!(session.redo());
        assert_eq!(shape_bounds(&the_shape(&session)), Some(after));
    }
}

#[test]
fn the_same_crop_twice_gives_the_same_result() {
    let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
    let (left, top, _) = origin_of_the_second(&session);
    session.add(boxed("pixelate", left + 300.0, top + 200.0, 200.0, 40.0));
    let narrow = Some(crop(0, 0, 900, 800));
    session.set_crop(narrow);
    let first = shape_bounds(&the_shape(&session)).expect("bounds");
    session.set_crop(None);
    session.set_crop(narrow);
    let again = shape_bounds(&the_shape(&session)).expect("bounds");
    assert!(is_near((first.x, first.y), (again.x, again.y)));
    assert!(is_shown(&mut session));
}

#[test]
fn annotations_lean_with_their_capture_when_a_fan_opens() {
    let side = with_two(CaptureLayout::Side);
    let mut session = session(Some(side), Vec::new());
    let (left, top, _) = origin_of_the_second(&session);
    session.add(boxed("rectangle", 300.0, 100.0, 100.0, 60.0));
    session.add(boxed("blur", left + 700.0, top + 100.0, 100.0, 60.0));
    session.add(badge(200.0, 700.0));
    let before = session.document().clone();
    assert!(session.set_dressing(Some(with_two(CaptureLayout::Fan))));
    let shapes: Vec<Shape> = session
        .document()
        .objects
        .iter()
        .filter_map(|object| object.shape().cloned())
        .collect();
    assert!((rotation_of(&shapes[0]) + 5.0).abs() < 0.001);
    assert!((rotation_of(&shapes[1]) - 6.0).abs() < 0.001);
    assert!(is_near(
        middle_of(&shapes[0]),
        turned((350.0, 130.0), (500.0, 400.0), -5.0)
    ));
    let (left, top, tilt) = origin_of_the_second(&session);
    let middle = (left + 500.0, top + 400.0);
    assert!(is_near(
        middle_of(&shapes[1]),
        turned((left + 750.0, top + 130.0), middle, tilt)
    ));
    assert!(is_near(
        middle_of(&shapes[2]),
        turned((200.0, 700.0), (500.0, 400.0), -5.0)
    ));
    assert!(session.undo());
    assert!(session.document().same_content_as(&before), "one undo");
    assert!(session.redo());
    assert!(session.set_dressing(Some(with_two(CaptureLayout::Side))));
    for (object, start) in session.document().objects.iter().zip(&before.objects) {
        let (now, start) = (object.shape().expect("one"), start.shape().expect("one"));
        assert!(is_near(middle_of(now), middle_of(start)));
        assert!((rotation_of(now) - rotation_of(start)).abs() < 0.001);
    }
}

#[test]
fn a_new_annotation_in_a_fan_is_straight_and_crossing_captures_changes_nothing_else() {
    let mut session = session(Some(with_two(CaptureLayout::Fan)), Vec::new());
    let (left, top, _) = origin_of_the_second(&session);
    let drawn = boxed("rectangle", 200.0, 300.0, 100.0, 60.0);
    session.add(drawn.clone());
    assert_eq!(the_shape(&session).geometry, drawn.geometry);
    assert!(rotation_of(&the_shape(&session)).abs() < f32::EPSILON);
    let mut interaction = Interaction::default();
    let press = Point { x: 230.0, y: 300.0 };
    interaction.press(&mut session, Tool::Select, &Options::default(), press, 4.0);
    let over = Point {
        x: left + 830.0,
        y: top + 300.0,
    };
    interaction.drag(&mut session, over);
    interaction.release(&mut session, over);
    let moved = shape_bounds(&the_shape(&session)).expect("bounds");
    assert!(is_near((moved.x, moved.y), (left + 800.0, top + 300.0)));
    assert!(is_near((moved.width, moved.height), (100.0, 60.0)));
    assert!(rotation_of(&the_shape(&session)).abs() < f32::EPSILON);
}

#[test]
fn what_the_user_changed_is_what_follows() {
    let mut session = session(Some(with_two(CaptureLayout::Fan)), Vec::new());
    let (left, top, _) = origin_of_the_second(&session);
    session.add(boxed("rectangle", left + 800.0, top + 300.0, 100.0, 60.0));
    session.set_option_on_selected("rotation", 30.0.into());
    session.nudge_selected(10.0, 0.0);
    assert!(session.set_dressing(Some(with_two(CaptureLayout::Side))));
    assert!((rotation_of(&the_shape(&session)) - 24.0).abs() < 0.001);
    assert!(session.set_option_on_selected("rotation", 0.0.into()));
    assert!(session.nudge_selected(3.0, 0.0));
    assert!(session.set_dressing(Some(
        with_two(CaptureLayout::Side).with_format(CanvasFormat::Square)
    )));
    assert!(rotation_of(&the_shape(&session)).abs() < 0.001);
}

#[test]
fn an_arrow_between_the_captures_keeps_both_its_ends() {
    let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
    let (left, top, _) = origin_of_the_second(&session);
    session.add(arrow((400.0, 300.0), (left + 200.0, top + 500.0)));
    let framed = with_two(CaptureLayout::Side).with_frame(CaptureFrame::Console);
    assert!(session.set_dressing(Some(framed)));
    let (new_left, new_top, _) = origin_of_the_second(&session);
    assert!(new_left > left + 1.0, "the frame moves the second capture");
    let Geometry::TwoPoints { from, to } = the_shape(&session).geometry else {
        panic!("an arrow");
    };
    assert!(is_near((from.x, from.y), (400.0, 300.0)));
    assert!(is_near((to.x, to.y), (new_left + 200.0, new_top + 500.0)));
    session.set_crop(Some(crop(0, 0, 900, 800)));
    assert!(is_shown(&mut session));
}

#[test]
fn an_annotation_waits_for_its_capture_unless_it_is_moved() {
    let fan = with_two(CaptureLayout::Fan);
    let ways_out = [
        Some(fan.clone().with_layout(CaptureLayout::One)),
        Some(fan.clone().with_hidden(true)),
        None,
    ];
    for without in ways_out {
        let mut session = session(Some(fan.clone()), Vec::new());
        let (left, top, _) = origin_of_the_second(&session);
        session.add(boxed("rectangle", left + 800.0, top + 300.0, 100.0, 60.0));
        let before = the_shape(&session);
        assert!(session.set_dressing(without.clone()));
        assert_eq!(the_shape(&session).geometry, before.geometry);
        assert!(session.set_dressing(Some(fan.clone())));
        assert_eq!(the_shape(&session), before, "it is back");

        assert!(session.set_dressing(without));
        session.select(Some(1));
        assert!(session.set_option_on_selected("width", 9.0.into()));
        assert!(session.set_dressing(Some(with_two(CaptureLayout::Side))));
        assert!((rotation_of(&the_shape(&session)) + 6.0).abs() < 0.001);

        assert!(session.set_dressing(Some(fan.clone().with_layout(CaptureLayout::One))));
        session.select(Some(1));
        assert!(session.nudge_selected(-1400.0, 0.0));
        let chosen = the_shape(&session);
        assert!(session.set_dressing(Some(with_two(CaptureLayout::Side))));
        assert_eq!(the_shape(&session).geometry, chosen.geometry);
    }
}

#[test]
fn a_title_in_the_margin_stays_at_the_edge_it_was_near() {
    let mut session = session(Some(plain()), Vec::new());
    session.add(badge(500.0, -40.0));
    session.add(badge(1040.0, 400.0));
    session.add(badge(-40.0, 400.0));
    let places = |session: &EditSession| -> Vec<(f32, f32)> {
        let shapes = session.document().objects.iter();
        shapes
            .filter_map(|object| Some(middle_of(object.shape()?)))
            .collect()
    };
    assert!(session.set_crop(Some(crop(100, 50, 800, 700))));
    let seen = places(&session);
    assert!(is_near(seen[0], (500.0, 10.0)));
    assert!(is_near(seen[1], (940.0, 400.0)));
    assert!(is_near(seen[2], (60.0, 400.0)));
    session.select(None);
    assert!(session.select_all());
    assert_eq!(session.selection().len(), 3, "nothing was cut");
    assert!(session.undo());
    assert!(session.set_dressing(Some(with_two(CaptureLayout::Side))));
    let (left, _, _) = origin_of_the_second(&session);
    let seen = places(&session);
    assert!(is_near(seen[0], (500.0, -40.0)));
    assert!(
        is_near(seen[1], (left + 1040.0, 400.0)),
        "still in the margin"
    );
    assert!(is_near(seen[2], (-40.0, 400.0)));
    assert!(session.set_dressing(Some(with_two(CaptureLayout::Side).with_hidden(true))));
    assert!(session.set_dressing(Some(with_two(CaptureLayout::Side))));
    assert_eq!(places(&session), seen);
}

#[test]
fn locked_and_hidden_layers_follow_too() {
    let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
    let (left, top, _) = origin_of_the_second(&session);
    session.add(boxed("blur", left + 100.0, top + 200.0, 200.0, 40.0));
    session.add(boxed("blur", left + 100.0, top + 200.0, 200.0, 40.0));
    session.set_locked(1, true);
    session.set_hidden(2, true);
    session.set_crop(Some(crop(0, 0, 1000, 700)));
    let (left, top, _) = origin_of_the_second(&session);
    for object in &session.document().objects {
        let bounds = shape_bounds(object.shape().expect("one")).expect("bounds");
        assert!(is_near((bounds.x, bounds.y), (left + 100.0, top + 200.0)));
    }
}

#[test]
fn another_second_capture_leaves_the_annotations_in_place() {
    let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
    let (left, top, _) = origin_of_the_second(&session);
    session.add(boxed("rectangle", left + 100.0, top + 200.0, 200.0, 40.0));
    let before = the_shape(&session);
    let other = with_two(CaptureLayout::Side).with_second(Some(second("tall")));
    assert!(session.set_dressing(Some(other)));
    assert_eq!(the_shape(&session).geometry, before.geometry);
}

#[test]
fn a_series_of_settings_is_followed_from_its_start() {
    let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
    let (left, top, _) = origin_of_the_second(&session);
    session.add(boxed("rectangle", left + 100.0, top + 200.0, 200.0, 40.0));
    let before = session.document().clone();
    session.begin_option_series();
    for frame in [CaptureFrame::Console, CaptureFrame::Browser] {
        session.set_dressing(Some(with_two(CaptureLayout::Side).with_frame(frame)));
    }
    let (left, top, _) = origin_of_the_second(&session);
    let bounds = shape_bounds(&the_shape(&session)).expect("bounds");
    assert!(is_near((bounds.x, bounds.y), (left + 100.0, top + 200.0)));
    session.set_dressing(Some(with_two(CaptureLayout::Side)));
    session.end_option_series();
    assert!(session.document().same_content_as(&before));
    assert!(session.undo(), "only the drawing is left to undo");
    assert_eq!(session.count(), 0);
}

#[test]
fn only_what_is_seen_is_selected_at_once() {
    let mut session = session(
        Some(plain()),
        vec![badge(500.0, 400.0), badge(1050.0, 400.0)],
    );
    assert!(session.select_all());
    assert_eq!(session.selection().len(), 2);
    session.set_dressing(Some(plain().with_hidden(true)));
    session.select(None);
    assert!(session.select_all());
    assert_eq!(session.selection(), [1]);
    session.select(None);
    let margin = Point {
        x: 1050.0,
        y: 400.0,
    };
    assert_eq!(session.pick(margin, 4.0), None);
    session.select(Some(2));
    assert_eq!(session.pick(margin, 4.0), Some(2), "it can be brought back");
}

#[test]
fn the_flat_image_shows_the_annotations_where_they_were_drawn() {
    let mut session = session(None, Vec::new());
    session.add(boxed("blur", 300.0, 100.0, 100.0, 60.0));
    session.add(shape(
        "text",
        Geometry::Anchor(Point { x: 200.0, y: 500.0 }),
    ));
    let before = session.document().clone();
    session.set_dressing(Some(with_two(CaptureLayout::Fan)));
    let flat = session.straightened_document().expect("a leaning capture");
    assert_eq!(flat.dressing, None);
    for (object, start) in flat.objects.iter().zip(&before.objects) {
        let (now, start) = (object.shape().expect("one"), start.shape().expect("one"));
        assert!((rotation_of(now) - rotation_of(start)).abs() < 0.001);
        match (&now.geometry, &start.geometry) {
            (Geometry::Anchor(now), Geometry::Anchor(start)) => {
                assert!(is_near((now.x, now.y), (start.x, start.y)));
            }
            _ => assert!(is_near(middle_of(now), middle_of(start))),
        }
    }
}

#[test]
fn a_pasted_annotation_does_not_remember_where_it_waited() {
    let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
    let (left, top, _) = origin_of_the_second(&session);
    session.add(badge(left + 100.0, top + 200.0));
    session.set_dressing(None);
    let waiting = the_shape(&session);
    let mut other = EditSession::new(AnnotationDocument::default());
    other.set_picture_size(PICTURE.0, PICTURE.1);
    let area = other.canvas().expect("a canvas");
    assert!(other.paste(&[waiting], area, 12.0));
    other.set_dressing(Some(with_two(CaptureLayout::Side)));
    let seen = middle_of(&the_shape(&other));
    assert!(seen.0 <= 1000.0 && seen.1 <= 800.0, "{seen:?}");
}

#[test]
fn an_annotation_hidden_by_the_first_capture_of_a_fan_still_belongs_to_the_second() {
    for kind in ["rectangle", "blur"] {
        let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
        let (left, top, _) = origin_of_the_second(&session);
        session.add(boxed(kind, left + 20.0, top + 300.0, 100.0, 60.0));
        session.add(arrow((300.0, 300.0), (left + 60.0, top + 330.0)));
        let before = session.document().clone();
        let ways = [
            with_two(CaptureLayout::Fan),
            with_two(CaptureLayout::Fan).with_frame(CaptureFrame::Browser),
            with_two(CaptureLayout::Side).with_format(CanvasFormat::Banner),
            with_two(CaptureLayout::One),
            with_two(CaptureLayout::Fan).with_format(CanvasFormat::Square),
        ];
        for way in ways {
            assert!(session.set_dressing(Some(way)));
        }
        assert!(session.set_dressing(Some(with_two(CaptureLayout::Side))));
        for (object, start) in session.document().objects.iter().zip(&before.objects) {
            let (now, start) = (object.shape().expect("one"), start.shape().expect("one"));
            assert!(is_near(middle_of(now), middle_of(start)), "{kind}: {now:?}");
            assert!(rotation_of(now).abs() < 0.001);
        }
    }
}

#[test]
fn a_blur_centered_in_the_margin_stays_on_what_it_hides() {
    for kind in ["blur", "pixelate"] {
        let mut session = session(Some(plain()), vec![boxed(kind, 300.0, 750.0, 200.0, 110.0)]);
        for frame in [CaptureFrame::InstantPhoto, CaptureFrame::Laptop] {
            session.set_dressing(Some(plain().with_frame(frame)));
            let seen = shape_bounds(&the_shape(&session)).expect("bounds");
            assert!((seen.y - 750.0).abs() < 0.02, "{kind} {frame:?}: {seen:?}");
        }
        session.set_dressing(Some(with_two(CaptureLayout::Side)));
        let seen = shape_bounds(&the_shape(&session)).expect("bounds");
        assert!((seen.x - 300.0).abs() < 0.02 && (seen.y - 750.0).abs() < 0.02);
    }
}

#[test]
fn a_blur_past_the_edge_of_a_crop_stays_when_the_crop_widens() {
    let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
    session.set_crop(Some(crop(0, 0, 500, 800)));
    let (left, top, _) = origin_of_the_second(&session);
    session.add(boxed("blur", 440.0, 300.0, 140.0, 40.0));
    session.add(boxed("blur", left + 440.0, top + 300.0, 140.0, 40.0));
    session.set_crop(Some(crop(0, 0, 700, 800)));
    let (left, _, _) = origin_of_the_second(&session);
    let start = |index: usize| {
        let shape = session.document().objects[index].shape().expect("one");
        shape_bounds(shape).expect("bounds").x
    };
    assert!((start(0) - 440.0).abs() < 0.02, "{}", start(0));
    assert!(
        (start(1) - left - 440.0).abs() < 0.02,
        "{}",
        start(1) - left
    );
}

#[test]
fn a_caption_on_a_frame_keeps_its_distance_to_the_image() {
    let photo = |layout| with_two(layout).with_frame(CaptureFrame::InstantPhoto);
    for (layout, is_second) in [
        (CaptureLayout::One, false),
        (CaptureLayout::Side, false),
        (CaptureLayout::Side, true),
    ] {
        let mut session = session(Some(photo(layout)), Vec::new());
        let left = if is_second {
            origin_of_the_second(&session).0
        } else {
            0.0
        };
        session.add(badge(left + 500.0, 850.0));
        let before = session.document().clone();
        session.set_crop(Some(crop(0, 0, 1000, 600)));
        let seen = middle_of(&the_shape(&session));
        assert!((seen.1 - 650.0).abs() < 0.02, "{layout:?}: {seen:?}");
        assert!(is_shown(&mut session), "{layout:?}");
        session.set_crop(None);
        assert!(session.document().same_content_as(&before), "{layout:?}");
    }
}

#[test]
fn an_annotation_grows_with_its_capture_in_every_way() {
    let settings = [
        ("blur", "radius"),
        ("pixelate", "cell"),
        ("rectangle", "width"),
        ("bubble", "font_size"),
    ];
    for (kind, setting) in settings {
        let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
        session.set_crop(Some(crop(0, 0, 500, 400)));
        let (left, top, _) = origin_of_the_second(&session);
        session.add(boxed(kind, left + 20.0, top + 40.0, 60.0, 30.0));
        session.set_option_on_selected(setting, 16.into());
        let before = session.document().clone();
        session.set_crop(None);
        let grown = the_shape(&session);
        assert!(
            (grown.number(setting) - 32.0).abs() < 0.01,
            "{kind}: {grown:?}"
        );
        session.set_option_on_selected(setting, 40.into());
        session.set_crop(Some(crop(0, 0, 500, 400)));
        assert!((the_shape(&session).number(setting) - 20.0).abs() < 0.01);
        while !session.document().same_content_as(&before) {
            assert!(session.undo(), "{kind}");
        }
    }
}

#[test]
fn a_strength_at_its_limit_comes_back() {
    let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
    session.set_crop(Some(crop(0, 0, 200, 160)));
    let (left, top, _) = origin_of_the_second(&session);
    session.add(boxed("blur", left + 20.0, top + 40.0, 60.0, 30.0));
    session.set_option_on_selected("radius", 60.into());
    let mut words = shape(
        "text",
        Geometry::Anchor(Point {
            x: left + 30.0,
            y: top + 100.0,
        }),
    );
    words.options.set("content", "Bonjour".into());
    session.add(words);
    let before = session.document().clone();
    session.set_crop(None);
    assert!((the_shape(&session).number("radius") - 150.0).abs() < 0.01);
    session.set_dressing(Some(with_two(CaptureLayout::Fan)));
    session.set_crop(Some(crop(0, 0, 200, 160)));
    session.set_dressing(Some(with_two(CaptureLayout::Side)));
    for (now, start) in session.document().objects.iter().zip(&before.objects) {
        let (now, start) = (now.shape().expect("one"), start.shape().expect("one"));
        assert_eq!(now.options.get("radius"), start.options.get("radius"));
        assert_eq!(now.options.get("font_size"), start.options.get("font_size"));
    }
}

#[test]
fn an_annotation_cut_by_a_crop_is_whole_again_on_the_second_capture() {
    for is_alone in [true, false] {
        let shapes = vec![
            boxed("blur", 450.0, 300.0, 100.0, 40.0),
            boxed("blur", 100.0, 300.0, 100.0, 40.0),
        ];
        let mut session = session(None, shapes);
        session.set_crop(Some(crop(0, 0, 500, 800)));
        session.set_dressing(Some(with_two(CaptureLayout::Side)));
        session.select(Some(1));
        if is_alone {
            session.begin_change(1);
            let moved = translated(&the_shape(&session), 300.0, 0.0);
            session.preview(moved);
        } else {
            session.select_all();
            session.begin_moving_together();
            session.preview_moving_together(300.0, 0.0);
        }
        session.end_change();
        let overflow = Overflow {
            document: session.document(),
            picture: Some(PICTURE),
            measure: &estimated_text_extent,
        };
        assert!(overflow.allows(0), "alone: {is_alone}");
    }
}

#[test]
fn a_damaged_place_never_prevents_from_saving() {
    let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
    let (left, top, _) = origin_of_the_second(&session);
    session.add(boxed("blur", left + 100.0, top + 100.0, 50.0, 50.0));
    session.set_crop(Some(crop(0, 0, 900, 700)));
    let json = session.document().to_json().expect("saved");
    let place = json.find("\"at\":[{").expect("a place");
    let start = place + json[place..].find("\"x\":").expect("a side") + 4;
    let end = start + json[start..].find(',').expect("a number");
    let damaged = format!("{}1e300{}", &json[..start], &json[end..]);
    let document = AnnotationDocument::from_json(&damaged).expect("read");
    let mut session = EditSession::new(document);
    session.set_picture_size(PICTURE.0, PICTURE.1);
    session.set_dressing(Some(with_two(CaptureLayout::Fan)));
    session.set_crop(None);
    assert!(session.document().to_json().is_ok());
}

#[test]
fn the_crop_tool_only_shows_what_is_on_the_first_capture() {
    for layout in [CaptureLayout::Side, CaptureLayout::Fan] {
        let mut session = session(
            Some(with_two(layout)),
            vec![boxed("blur", 700.0, 300.0, 100.0, 40.0)],
        );
        session.set_crop(Some(crop(0, 0, 400, 800)));
        let (left, top, _) = origin_of_the_second(&session);
        session.add(boxed("rectangle", 100.0, 100.0, 50.0, 40.0));
        session.add(boxed("rectangle", left + 340.0, top + 300.0, 50.0, 40.0));
        session.add(badge(200.0, 830.0));
        session.add(boxed("blur", 380.0, 300.0, 300.0, 40.0));
        let shown = session.document_while_cropping().expect("a flat image");
        let shown: Vec<u32> = shown.objects.iter().map(|object| object.id).collect();
        assert_eq!(shown, [1, 2, 5], "{layout:?}");
    }
}

#[test]
fn a_longer_text_follows_the_capture_it_reaches() {
    let words = |content: &str| {
        let mut words = shape("text", Geometry::Anchor(Point { x: 960.0, y: 300.0 }));
        words.options.set("content", content.into());
        words
    };
    let mut session = session(Some(with_two(CaptureLayout::Side)), vec![words("a")]);
    session.set_dressing(Some(
        with_two(CaptureLayout::Side).with_format(CanvasFormat::Square),
    ));
    session.select(Some(1));
    session.set_option_on_selected("content", "un texte vraiment beaucoup plus long".into());
    session.set_dressing(Some(with_two(CaptureLayout::Fan)));
    assert!(rotation_of(&the_shape(&session)) > 0.0);
}

#[test]
fn a_blur_stays_on_the_capture_that_replaced_another() {
    let side = |name: &str| with_two(CaptureLayout::Side).with_second(Some(second(name)));
    let mut session = session(Some(side("second")), Vec::new());
    let (left, top, _) = origin_of_the_second(&session);
    session.add(boxed("blur", left + 200.0, top + 100.0, 200.0, 40.0));
    let start = session.document().clone();
    session.set_dressing(Some(side("tall")));
    let whole = shape_bounds(&the_shape(&session)).expect("bounds");
    assert!((whole.x - left - 200.0).abs() < 0.02, "{whole:?}");
    session.set_crop(Some(crop(0, 0, 500, 800)));
    let (left, top, _) = origin_of_the_second(&session);
    let cut = shape_bounds(&the_shape(&session)).expect("bounds");
    let scale = 500.0 / 1000.0;
    assert!((cut.x - left - 200.0 * scale).abs() < 0.02, "{cut:?}");
    assert!((cut.y - top - 100.0 * scale).abs() < 0.02, "{cut:?}");
    assert!((cut.width - 200.0 * scale).abs() < 0.02, "{cut:?}");
    session.set_dressing(Some(side("second")));
    session.set_crop(None);
    let back = shape_bounds(&the_shape(&session)).expect("bounds");
    let first = start.objects[0].shape().and_then(shape_bounds);
    let first = first.expect("bounds");
    assert!(is_near((back.x, back.y), (first.x, first.y)), "{back:?}");
    assert!((back.width - first.width).abs() < 0.02, "{back:?}");
    let known = back.width;
    session.set_dressing(Some(side("tall")));
    session.set_option_on_selected("radius", 77.into());
    session.set_dressing(Some(side("second")));
    assert!((the_shape(&session).number("radius") - 77.0).abs() < 0.01);
    assert!((shape_bounds(&the_shape(&session)).expect("bounds").width - known).abs() < 0.02);
}

#[test]
fn a_blur_over_both_captures_is_whole_after_the_same_crop() {
    let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
    session.set_crop(Some(crop(0, 0, 500, 800)));
    session.add(boxed("blur", 200.0, 300.0, 520.0, 40.0));
    let is_whole = |session: &EditSession| {
        Overflow {
            document: session.document(),
            picture: Some(PICTURE),
            measure: &estimated_text_extent,
        }
        .allows(0)
    };
    assert!(is_whole(&session));
    session.set_crop(None);
    session.set_crop(Some(crop(0, 0, 500, 800)));
    assert!(is_whole(&session));
}

#[test]
fn a_larger_text_follows_what_is_below_it_now() {
    let mut words = shape(
        "text",
        Geometry::Anchor(Point {
            x: -120.0,
            y: 300.0,
        }),
    );
    words.options.set("content", "Une legende".into());
    words.options.set("font_size", 8.into());
    let wide = |margin| Dressing::new(plain().background, margin, 0, 0);
    let mut session = session(Some(wide(20)), vec![words]);
    session.set_dressing(Some(wide(20).with_frame(CaptureFrame::InstantPhoto)));
    session.select(Some(1));
    session.set_option_on_selected("font_size", 150.into());
    let before = the_shape(&session).geometry;
    session.set_crop(Some(crop(150, 0, 850, 800)));
    assert_eq!(the_shape(&session).geometry, before);
}

#[test]
fn a_caption_beside_the_second_capture_stays_when_it_is_replaced() {
    for layout in [CaptureLayout::Side, CaptureLayout::Fan] {
        for frame in [CaptureFrame::None, CaptureFrame::Browser] {
            for at in [(500.0, -90.0), (300.0, 870.0)] {
                let look = with_two(layout).with_frame(frame);
                let mut session = session(Some(look.clone()), Vec::new());
                let (left, top, _) = origin_of_the_second(&session);
                session.add(badge(left + at.0, top + at.1));
                let start = middle_of(&the_shape(&session));
                for name in ["wide", "tall", "second"] {
                    let look = look.clone().with_second(Some(second(name)));
                    session.set_dressing(Some(look));
                    let now = middle_of(&the_shape(&session));
                    assert!(is_near(now, start), "{layout:?} {frame:?} {name}: {now:?}");
                }
            }
        }
    }
}

fn a_picture(x: f32, y: f32, width: f32, height: f32) -> Shape {
    let place = Rect {
        x,
        y,
        width,
        height,
    };
    Shape::of_a_picture(second("logo"), place)
}

fn words(x: f32, y: f32) -> Shape {
    shape("text", Geometry::Anchor(Point { x, y })).with_option("content", "a password".into())
}

fn shape_at(session: &EditSession, index: usize) -> Shape {
    let object = &session.document().objects[index];
    object.shape().expect("a shape").clone()
}

fn share_of(picture: &Shape, mask: &Shape) -> [f32; 4] {
    let (around, bounds) = (shape_bounds(picture), shape_bounds(mask));
    let (around, bounds) = (around.expect("bounds"), bounds.expect("bounds"));
    let turn = -rotation_of(picture);
    let middle = turned(middle_of(mask), middle_of(picture), turn);
    [
        (middle.0 - around.x) / around.width,
        (middle.1 - around.y) / around.height,
        bounds.width / around.width,
        bounds.height / around.height,
    ]
}

fn is_the_same_share(one: [f32; 4], other: [f32; 4]) -> bool {
    one.iter()
        .zip(other)
        .all(|(one, other)| (one - other).abs() < 0.001)
}

type Change = Box<dyn Fn(&mut EditSession)>;

fn every_change() -> Vec<Change> {
    let looks = [
        with_two(CaptureLayout::Fan),
        with_two(CaptureLayout::Side).with_frame(CaptureFrame::Browser),
        with_two(CaptureLayout::Side).with_frame(CaptureFrame::InstantPhoto),
        with_two(CaptureLayout::Fan).with_format(CanvasFormat::Banner),
        with_two(CaptureLayout::Fan).with_second(Some(second("wide"))),
        plain(),
    ];
    let crops = [crop(0, 0, 880, 800), crop(200, 100, 800, 500)];
    let looks = looks.into_iter().map(|look| {
        let change = move |session: &mut EditSession| {
            session.set_dressing(Some(look.clone()));
        };
        Box::new(change) as Change
    });
    let crops = crops.into_iter().map(|area| {
        let change = move |session: &mut EditSession| {
            session.set_crop(Some(area));
        };
        Box::new(change) as Change
    });
    looks.chain(crops).collect()
}

#[test]
fn a_blur_over_a_placed_picture_stays_on_it() {
    for start in [with_two(CaptureLayout::Side), plain()] {
        for (across, wide) in [(5.0, 100.0), (290.0, 100.0), (0.0, 400.0)] {
            for change in every_change() {
                let mut session = session(Some(start.clone()), Vec::new());
                session.add(a_picture(850.0, 200.0, 400.0, 300.0));
                session.add(boxed("blur", 850.0 + across, 280.0, wide, 60.0));
                let before = session.document().clone();
                let held =
                    |session: &EditSession| share_of(&shape_at(session, 0), &shape_at(session, 1));
                let share = held(&session);
                change(&mut session);
                let now = held(&session);
                assert!(is_the_same_share(now, share), "{share:?} became {now:?}");
                for change in every_change() {
                    change(&mut session);
                    let now = held(&session);
                    assert!(is_the_same_share(now, share), "{share:?} ended at {now:?}");
                }
                while session.document() != &before {
                    assert!(session.undo());
                }
            }
        }
    }
}

#[test]
fn words_under_a_blur_are_never_found_again() {
    for start in [with_two(CaptureLayout::Side), plain()] {
        for x in [820.0, 900.0, 950.0, 985.0, 1010.0] {
            for (cut, more) in [(0.0, 0.0), (60.0, -60.0), (0.0, -60.0)] {
                for change in every_change() {
                    let mut session = session(Some(start.clone()), Vec::new());
                    let text = words(x, 300.0);
                    let (width, height) = estimated_text_extent(&text);
                    session.add(text);
                    let blur = boxed(
                        "blur",
                        x + cut - 5.0,
                        295.0,
                        width + more + 10.0,
                        height + 10.0,
                    );
                    session.add(blur);
                    let found = |session: &EditSession| {
                        let document = session.document();
                        document.visible_typed_texts(PICTURE.0, PICTURE.1).len()
                    };
                    if found(&session) > 0 {
                        continue;
                    }
                    change(&mut session);
                    assert_eq!(found(&session), 0, "words at {x} hidden from {cut}");
                }
            }
        }
    }
}

#[test]
fn a_blur_goes_back_to_the_capture_when_the_picture_under_it_leaves() {
    let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
    session.add(a_picture(850.0, 200.0, 400.0, 300.0));
    session.add(boxed("blur", 860.0, 280.0, 100.0, 60.0));
    session.set_dressing(Some(
        with_two(CaptureLayout::Side).with_frame(CaptureFrame::Browser),
    ));
    let place = shape_bounds(&shape_at(&session, 1)).expect("bounds");
    let inside = (place.x - 860.0).abs() < 60.0;
    assert!(
        inside,
        "the blur is still over the first capture: {place:?}"
    );
    session.select(Some(1));
    session.remove_selected();
    let before = middle_of(&the_shape(&session));
    session.set_crop(Some(crop(0, 0, 700, 800)));
    session.set_crop(None);
    let after = middle_of(&the_shape(&session));
    assert!(is_near(after, before), "{before:?} became {after:?}");
    session.set_dressing(Some(with_two(CaptureLayout::Fan)));
    let pose = turned(
        before,
        middle_of_the_first(),
        rotation_of(&the_shape(&session)),
    );
    let now = middle_of(&the_shape(&session));
    assert!(
        rotation_of(&the_shape(&session)) < 0.0,
        "it leans with the capture"
    );
    assert!(
        (now.0 - pose.0).abs() < 60.0,
        "{now:?} is far from {pose:?}"
    );
}

fn middle_of_the_first() -> (f32, f32) {
    (500.0, 400.0)
}

#[test]
fn annotations_that_meet_by_chance_keep_their_own_place() {
    let side = with_two(CaptureLayout::Side);
    let fan = with_two(CaptureLayout::Fan);
    let mut meetings = 0;
    for step in 0_u8..120 {
        let (across, down) = (f32::from(step % 12) * 60.0, f32::from(step / 12) * 60.0);
        let mut session = session(Some(side.clone()), Vec::new());
        let (left, top, _) = origin_of_the_second(&session);
        session.add(a_picture(left + across, top + down, 260.0, 200.0));
        session.add(boxed("blur", 860.0, 250.0, 100.0, 60.0));
        let before = [0, 1].map(|index| middle_of(&shape_at(&session, index)));
        session.set_dressing(Some(fan.clone()));
        let (picture, blur) = (shape_at(&session, 0), shape_at(&session, 1));
        let gap = (middle_of(&picture), middle_of(&blur));
        if (gap.0.0 - gap.1.0).abs() < 100.0 && (gap.0.1 - gap.1.1).abs() < 70.0 {
            meetings += 1;
        }
        session.set_crop(Some(crop(0, 0, 900, 800)));
        session.set_crop(None);
        session.set_dressing(Some(side.clone()));
        let after = [0, 1].map(|index| middle_of(&shape_at(&session, index)));
        for (before, after) in before.into_iter().zip(after) {
            assert!(is_near(after, before), "{before:?} came back at {after:?}");
        }
    }
    assert!(meetings > 0, "nothing ever meets");
}

struct Dice(u32);

impl Dice {
    fn below(&mut self, count: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 12) % count
    }

    fn length(&mut self, from: f32, to: f32) -> f32 {
        let share = u16::try_from(self.below(1000)).expect("small");
        from + (to - from) * f32::from(share) / 1000.0
    }

    fn change(&mut self, session: &mut EditSession) {
        if self.below(3) == 0 {
            let start = (self.below(500), self.below(400));
            let size = (100 + self.below(400), 100 + self.below(300));
            let area = crop(start.0, start.1, size.0, size.1);
            session.set_crop((self.below(3) > 0).then_some(area));
            return;
        }
        let layouts = [CaptureLayout::Side, CaptureLayout::Fan, CaptureLayout::One];
        let frames = [
            CaptureFrame::None,
            CaptureFrame::Browser,
            CaptureFrame::InstantPhoto,
        ];
        let formats = [CanvasFormat::Auto, CanvasFormat::Square, CanvasFormat::Wide];
        let names = ["second", "second", "tall", "wide"];
        let look = plain()
            .with_layout(layouts[self.below(3) as usize])
            .with_frame(frames[self.below(3) as usize])
            .with_format(formats[self.below(3) as usize])
            .with_second(Some(second(names[self.below(4) as usize])));
        session.set_dressing(Some(look));
    }
}

fn corners_in(shape: &Shape, mask: &Shape, slack: f32) -> bool {
    let extent = (shape.kind == "text").then(|| estimated_text_extent(shape));
    let straight = shape.with_option("rotation", 0.into());
    let bounds = rotated_bounds(&straight, extent).or_else(|| shape_bounds(&straight));
    let (inner, around) = (bounds.expect("bounds"), shape_bounds(mask).expect("bounds"));
    let middle = (inner.x + inner.width / 2.0, inner.y + inner.height / 2.0);
    let corners = [
        (inner.x, inner.y),
        (inner.x + inner.width, inner.y),
        (inner.x + inner.width, inner.y + inner.height),
        (inner.x, inner.y + inner.height),
    ];
    corners.into_iter().all(|corner| {
        let seen = turned(corner, middle, rotation_of(shape));
        let straight = turned(seen, middle_of(mask), -rotation_of(mask));
        straight.0 > around.x - slack
            && straight.0 < around.x + around.width + slack
            && straight.1 > around.y - slack
            && straight.1 < around.y + around.height + slack
    })
}

fn really_covers(session: &EditSession) -> bool {
    let overflow = Overflow {
        document: session.document(),
        picture: Some(PICTURE),
        measure: &estimated_text_extent,
    };
    let (secret, mask) = (shape_at(session, 0), shape_at(session, 1));
    let is_cut = [&secret, &mask]
        .into_iter()
        .any(|shape| overflow.is_cut_by_the_crop(shape));
    let resting = mask.options.get("rests_on");
    let is_waiting = resting.is_some_and(|resting| resting.get("shown_in").is_some());
    !is_cut && !is_waiting && corners_in(&secret, &mask, 0.0)
}

#[test]
fn what_a_blur_covers_entirely_stays_covered() {
    for seed in 0..3000 {
        let mut dice = Dice(seed * 7919 + 1);
        let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
        for _ in 0..dice.below(3) {
            dice.change(&mut session);
        }
        let place = (dice.length(-150.0, 1500.0), dice.length(-100.0, 700.0));
        let is_a_text = dice.below(2) == 0;
        let secret = if is_a_text {
            words(place.0, place.1)
        } else {
            a_picture(place.0, place.1, 160.0, 120.0)
        };
        let extent = is_a_text.then(|| estimated_text_extent(&secret));
        let bounds = rotated_bounds(&secret, extent).expect("bounds");
        session.add(secret);
        let more = dice.length(4.0, 40.0);
        let mask = boxed(
            "blur",
            bounds.x - more,
            bounds.y - more,
            bounds.width + 2.0 * more,
            bounds.height + 2.0 * more,
        );
        session.add(mask);
        let before = session.document().clone();
        for step in 0..6 {
            if dice.below(3) == 0 {
                session.select(Some(2 - dice.below(2)));
                session.nudge_selected(1.0, 0.0);
            }
            if !really_covers(&session) {
                break;
            }
            dice.change(&mut session);
            let (secret, mask) = (shape_at(&session, 0), shape_at(&session, 1));
            assert!(corners_in(&secret, &mask, 0.5), "seed {seed}, step {step}");
        }
        while session.document() != &before {
            assert!(session.undo(), "seed {seed}: never back");
        }
    }
}

#[test]
fn small_words_shrink_with_their_capture_and_grow_back() {
    let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
    let (left, top, _) = origin_of_the_second(&session);
    session.add(words(left + 300.0, top + 200.0).with_option("font_size", 16.into()));
    let start = the_shape(&session);
    session.set_crop(Some(crop(0, 0, 250, 200)));
    let shrunk = the_shape(&session).number("font_size");
    assert!((shrunk - 4.0).abs() < 0.01, "{shrunk}");
    let mut moved = session.clone();
    moved.select(Some(1));
    moved.nudge_selected(5.0, 0.0);
    let readable = the_shape(&moved).number("font_size");
    assert!((readable - 8.0).abs() < 0.01, "{readable}");
    session.set_crop(None);
    assert_eq!(the_shape(&session), start);
}

#[test]
fn a_pasted_annotation_starts_from_its_own_place() {
    let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
    let (left, top, _) = origin_of_the_second(&session);
    session.add(words(left + 300.0, top + 200.0));
    session.set_dressing(Some(with_two(CaptureLayout::Fan)));
    session.select(Some(1));
    let copied: Vec<Shape> = session.selected_shapes().into_iter().cloned().collect();
    assert!(copied[0].options.get("rests_on").is_some());
    let whole = Rect {
        x: 0.0,
        y: 0.0,
        width: 1000.0,
        height: 800.0,
    };
    session.paste(&copied, whole, 20.0);
    session.add(copied[0].clone());
    for index in [1, 2] {
        let shape = shape_at(&session, index);
        assert!(shape.options.get("rests_on").is_none(), "copy {index}");
    }
}

#[test]
fn a_picture_under_two_blurs_is_never_uncovered() {
    for across in [780.0, 850.0, 900.0, 960.0, 1010.0] {
        for beside in [-160.0, -60.0, 60.0, 160.0] {
            for change in every_change() {
                let start = with_two(CaptureLayout::Side);
                let mut session = session(Some(start), Vec::new());
                session.add(a_picture(across, 300.0, 120.0, 90.0));
                session.add(boxed("blur", across + 40.0, 325.0, 40.0, 40.0));
                session.add(boxed("blur", across - 170.0 + beside, 200.0, 460.0, 290.0));
                let (picture, large) = (shape_at(&session, 0), shape_at(&session, 2));
                assert!(corners_in(&picture, &large, 0.5));
                change(&mut session);
                let (picture, large) = (shape_at(&session, 0), shape_at(&session, 2));
                assert!(corners_in(&picture, &large, 0.5), "{across} {beside}");
            }
        }
    }
}

fn object(session: &EditSession, id: u32) -> Option<Shape> {
    let mut objects = session.document().objects.iter();
    let object = objects.find(|object| object.id == id)?;
    object.shape().filter(|_| !object.state.hidden).cloned()
}

fn is_waiting(shape: &Shape) -> bool {
    let resting = shape.options.get("rests_on");
    resting.is_some_and(|resting| resting.get("shown_in").is_some())
}

fn is_seen(session: &EditSession, shape: &Shape) -> bool {
    let overflow = Overflow {
        document: session.document(),
        picture: Some(PICTURE),
        measure: &estimated_text_extent,
    };
    !is_waiting(shape) && !overflow.is_cut_by_the_crop(shape)
}

fn is_covered(session: &EditSession, secret: &Shape) -> bool {
    let masks = [3, 4].into_iter().filter_map(|id| object(session, id));
    masks
        .filter(|mask| !is_waiting(mask))
        .any(|mask| corners_in(secret, &mask, 0.5))
}

fn retouched(dice: &mut Dice, session: &mut EditSession) {
    let id = 1 + dice.below(4);
    let is_out_of_reach = object(session, id).is_some_and(|shape| !is_seen(session, &shape));
    if is_out_of_reach {
        return;
    }
    session.select(Some(id));
    match dice.below(7) {
        0 | 1 => {
            session.nudge_selected(1.0, 0.0);
        }
        2 if id == 1 => {
            session.nudge_selected(dice.length(-300.0, 300.0), 0.0);
        }
        3 if id == 1 => {
            session.remove_selected();
        }
        4 if id == 1 => {
            session.set_hidden(1, true);
        }
        5 if id == 1 => {
            session.duplicate_selected(20.0);
        }
        _ => {}
    }
}

#[test]
fn words_on_a_placed_picture_stay_under_their_blur() {
    let mut checked = 0;
    for seed in 0..4000 {
        let mut dice = Dice(seed * 6007 + 5);
        let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
        for _ in 0..dice.below(3) {
            dice.change(&mut session);
        }
        let place = (dice.length(-150.0, 1500.0), dice.length(-100.0, 600.0));
        session.add(a_picture(place.0, place.1, 420.0, 300.0));
        let across = (dice.length(0.0, 240.0), dice.length(0.0, 260.0));
        let secret = words(place.0 + across.0, place.1 + across.1);
        let extent = Some(estimated_text_extent(&secret));
        let bounds = rotated_bounds(&secret, extent).expect("bounds");
        session.add(secret);
        for more in [dice.length(4.0, 40.0), dice.length(4.0, 120.0)] {
            session.add(boxed(
                "blur",
                bounds.x - more,
                bounds.y - more,
                bounds.width + 2.0 * more,
                bounds.height + 2.0 * more,
            ));
            if dice.below(2) == 0 {
                break;
            }
        }
        for step in 0..8 {
            retouched(&mut dice, &mut session);
            let secret = object(&session, 2).expect("the words");
            let was_kept = is_seen(&session, &secret) && is_covered(&session, &secret);
            dice.change(&mut session);
            let secret = object(&session, 2).expect("the words");
            if !was_kept || !is_seen(&session, &secret) {
                continue;
            }
            assert!(is_covered(&session, &secret), "seed {seed}, step {step}");
            checked += 1;
        }
    }
    assert!(checked > 10_000, "only {checked} changes were checked");
}

#[test]
fn words_keep_their_first_blur_when_the_second_one_leaves() {
    let two = with_two(CaptureLayout::Side);
    let painted = two.clone().with_frame(CaptureFrame::Browser);
    let looks = [
        (painted.clone(), with_two(CaptureLayout::Fan)),
        (
            painted.clone(),
            painted.clone().with_frame(CaptureFrame::InstantPhoto),
        ),
        (two.clone().with_layout(CaptureLayout::One), two.clone()),
    ];
    let leaves: [fn(&mut EditSession); 3] = [
        |session| assert!(session.remove_selected()),
        |session| assert!(session.set_hidden(3, true)),
        |session| assert!(session.nudge_selected(0.0, 350.0)),
    ];
    for leave in leaves {
        for (through, next) in &looks {
            for step in 0_u16..60 {
                let mut session = session(Some(two.clone()), Vec::new());
                session.add(words(850.0 + 8.0 * f32::from(step), 300.0));
                let secret = shape_at(&session, 0);
                let extent = Some(estimated_text_extent(&secret));
                let around = rotated_bounds(&secret, extent).expect("bounds");
                for (more, taller) in [(15.0, 15.0), (80.0, 20.0)] {
                    session.add(boxed(
                        "blur",
                        around.x - 15.0,
                        around.y - taller,
                        around.width + 15.0 + more,
                        around.height + 2.0 * taller,
                    ));
                }
                session.set_dressing(Some(through.clone()));
                session.select(Some(3));
                leave(&mut session);
                session.set_dressing(Some(next.clone()));
                let (secret, mask) = (shape_at(&session, 0), shape_at(&session, 1));
                assert!(corners_in(&secret, &mask, 0.5), "step {step}");
            }
        }
    }
}

#[test]
fn a_step_under_a_blur_stays_under_it() {
    for step in 0_u16..60 {
        for more in [40.0, 80.0, 150.0] {
            for next in [
                with_two(CaptureLayout::Fan),
                with_two(CaptureLayout::Side).with_frame(CaptureFrame::InstantPhoto),
            ] {
                let two = with_two(CaptureLayout::Side);
                let mut session = session(Some(two), Vec::new());
                session.add(badge(850.0 + 8.0 * f32::from(step), 300.0));
                let around = shape_bounds(&shape_at(&session, 0)).expect("bounds");
                session.add(boxed(
                    "blur",
                    around.x - more,
                    around.y - 15.0,
                    around.width + 15.0 + more,
                    around.height + 30.0,
                ));
                session.set_dressing(Some(next));
                let (secret, mask) = (shape_at(&session, 0), shape_at(&session, 1));
                assert!(corners_in(&secret, &mask, 0.5), "step {step}, {more}");
            }
        }
    }
}

#[test]
fn a_blur_kept_in_reserve_is_remembered_after_a_round_trip() {
    let looks = [CaptureLayout::Side, CaptureLayout::Fan].map(with_two);
    for (shown, other) in [(&looks[0], &looks[1]), (&looks[1], &looks[0])] {
        for step in 0_u16..180 {
            let mut session = session(Some(shown.clone()), Vec::new());
            session.add(words(700.0 + 3.0 * f32::from(step), 300.0));
            let secret = shape_at(&session, 0);
            let extent = Some(estimated_text_extent(&secret));
            let around = rotated_bounds(&secret, extent).expect("bounds");
            for (left, right, taller) in [(15.0, 160.0, 20.0), (20.0, 15.0, 15.0)] {
                session.add(boxed(
                    "blur",
                    around.x - left,
                    around.y - taller,
                    around.width + left + right,
                    around.height + 2.0 * taller,
                ));
            }
            session.set_dressing(Some(other.clone()));
            session.set_dressing(Some(shown.clone()));
            for (gone, stays) in [(2, 2), (3, 1)] {
                let mut session = session.clone();
                session.select(Some(gone));
                assert!(session.set_hidden(gone, true));
                session.set_dressing(Some(other.clone()));
                let (secret, mask) = (shape_at(&session, 0), shape_at(&session, stays));
                assert!(corners_in(&secret, &mask, 0.5), "step {step}, {gone} left");
            }
        }
    }
}

#[test]
fn a_picture_with_its_own_blur_still_follows_the_one_that_hides_it() {
    for wide in [80.0, 120.0, 200.0] {
        for is_over_the_lower in [true, false] {
            let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
            let lower = a_picture(1000.0 - wide * 0.7, 300.0, wide, 80.0);
            let upper = a_picture(1000.0 + wide * 0.3, 300.0, wide * 1.5, 80.0);
            let (lower, upper) = if is_over_the_lower {
                (upper, lower)
            } else {
                (lower, upper)
            };
            session.add(lower);
            session.add(upper);
            session.add(boxed("blur", 1000.0 - wide * 0.6, 320.0, wide * 0.5, 30.0));
            session.add(boxed(
                "blur",
                990.0 - wide * 0.7,
                290.0,
                wide * 2.5 + 20.0,
                100.0,
            ));
            session.set_dressing(Some(with_two(CaptureLayout::Fan)));
            for index in [0, 1] {
                let (hidden, mask) = (shape_at(&session, index), shape_at(&session, 3));
                assert!(corners_in(&hidden, &mask, 0.5), "{wide}, picture {index}");
            }
        }
    }
}

#[test]
fn words_under_two_blurs_stay_with_the_one_on_their_capture() {
    let mut met = 0;
    for across in 0_u16..30 {
        for down in 0_u16..10 {
            let side = with_two(CaptureLayout::Side);
            let mut session = session(Some(side.clone()), Vec::new());
            session.add(words(
                1080.0 + 20.0 * f32::from(across),
                40.0 + 40.0 * f32::from(down),
            ));
            let cover = |session: &mut EditSession, left: f32, right: f32| {
                let secret = shape_at(session, 0);
                let extent = Some(estimated_text_extent(&secret));
                let around = rotated_bounds(&secret, extent).expect("bounds");
                session.add(boxed(
                    "blur",
                    around.x - left,
                    around.y - 15.0,
                    around.width + left + right,
                    around.height + 30.0,
                ));
            };
            cover(&mut session, 15.0, 15.0);
            session.set_dressing(Some(with_two(CaptureLayout::Fan)));
            cover(&mut session, 700.0, 15.0);
            session.set_dressing(Some(side));
            let (secret, first) = (shape_at(&session, 0), shape_at(&session, 1));
            assert!(corners_in(&secret, &first, 0.5), "{across}, {down}");
            met += u16::from(!corners_in(&secret, &shape_at(&session, 2), 0.5));
        }
    }
    assert!(met > 20, "only {met} blurs went apart");
}

#[test]
fn a_blur_stopped_by_the_crop_stays_stopped_when_the_look_changes() {
    let side = with_two(CaptureLayout::Side);
    let is_stopped = |session: &EditSession| {
        let overflow = Overflow {
            document: session.document(),
            picture: Some(PICTURE),
            measure: &estimated_text_extent,
        };
        overflow.is_cut_by_the_crop(&shape_at(session, 0))
    };
    let changes: [fn(&mut EditSession, Dressing); 4] = [
        |session, look| {
            let mut wider = look;
            wider.margin = 20;
            assert!(session.set_dressing(Some(wider)));
        },
        |session, look| assert!(session.set_dressing(Some(look.with_frame(CaptureFrame::Browser)))),
        |session, look| assert!(session.set_dressing(Some(look.with_layout(CaptureLayout::Fan)))),
        |session, _| assert!(session.set_crop(Some(crop(0, 0, 690, 800)))),
    ];
    for change in changes {
        for step in 0_u16..12 {
            let place = 420.0 + 20.0 * f32::from(step);
            let mut session = session(Some(side.clone()), Vec::new());
            session.add(boxed("blur", place, 300.0, 300.0, 90.0));
            session.set_crop(Some(crop(0, 0, 700, 800)));
            assert!(is_stopped(&session));
            change(&mut session, side.clone());
            assert!(is_stopped(&session), "blur at {place}");
        }
    }
}

fn is_cut(session: &EditSession, index: usize) -> bool {
    let overflow = Overflow {
        document: session.document(),
        picture: Some(PICTURE),
        measure: &estimated_text_extent,
    };
    overflow.is_cut_by_the_crop(&shape_at(session, index))
}

#[test]
fn a_blur_on_the_front_capture_is_stopped_by_the_crop_in_a_fan() {
    for kind in ["blur", "pixelate"] {
        for (across, down) in [(560.0, 180.0), (700.0, 120.0), (780.0, 420.0)] {
            let mut session = session(Some(with_two(CaptureLayout::Fan)), Vec::new());
            session.add(boxed(kind, across, down, 80.0, 40.0));
            session.set_crop(Some(crop(0, 0, 400, 800)));
            assert!(is_cut(&session, 0), "{kind} at {across}, {down}");
            for look in [CaptureLayout::Side, CaptureLayout::One, CaptureLayout::Fan] {
                session.set_dressing(Some(with_two(look)));
                assert!(is_cut(&session, 0), "{kind} at {across}, {down}");
            }
            session.set_crop(None);
            assert!(!is_cut(&session, 0));
        }
    }
}

#[test]
fn an_annotation_hidden_by_the_crop_stays_hidden_when_a_setting_changes() {
    for look in [CaptureLayout::Side, CaptureLayout::Fan] {
        let mut session = session(Some(with_two(CaptureLayout::Side)), Vec::new());
        session.add(boxed("rectangle", 620.0, 260.0, 120.0, 80.0));
        session.set_dressing(Some(with_two(look)));
        session.set_crop(Some(crop(0, 0, 500, 800)));
        session.select(Some(1));
        assert!(is_cut(&session, 0));
        assert!(session.set_option_on_selected("width", 9.into()));
        assert!(is_cut(&session, 0), "the same place, a thicker line");
        assert!(session.duplicate_object(1, 20.0).is_some());
        assert!(is_cut(&session, 1), "its copy is not shown either");
        session.set_dressing(Some(with_two(look).with_frame(CaptureFrame::Browser)));
        assert!(is_cut(&session, 0) && is_cut(&session, 1));
        session.select(Some(1));
        assert!(session.nudge_selected(5.0, 0.0));
        assert!(!is_cut(&session, 0), "moving it brings it back");
    }
}

fn after_the_change(shape: Shape, look: &Dressing, area: Option<Crop>, change: &Change) -> Shape {
    let mut session = session(Some(look.clone()), Vec::new());
    session.set_crop(area);
    session.add(shape);
    change(&mut session);
    the_shape(&session)
}

fn image_below(shape: &Shape) -> Option<String> {
    let Some(place) = shape.options.get("rests_on") else {
        return Some("first".to_owned());
    };
    let on = place.get("at")?.get(0)?.get("on")?;
    Some(on.get("image")?.as_str()?.to_owned())
}

#[test]
fn a_blur_centered_on_a_frame_of_a_fan_stays_on_the_capture_it_hides() {
    let mut checked = 0;
    for frame in [
        CaptureFrame::Browser,
        CaptureFrame::InstantPhoto,
        CaptureFrame::Laptop,
    ] {
        let look = with_two(CaptureLayout::Fan).with_frame(frame);
        let side = with_two(CaptureLayout::Side).with_frame(frame);
        let to_the_side: Change = Box::new(move |session| {
            session.set_dressing(Some(side.clone()));
        });
        let uncropped: Change = Box::new(|session| {
            session.set_crop(None);
        });
        for (area, change) in [
            (None, &to_the_side),
            (Some(crop(0, 300, 1000, 500)), &uncropped),
            (Some(crop(0, 0, 700, 800)), &uncropped),
        ] {
            for step in 0..96_u16 {
                let left = 330.0 + f32::from(step % 12) * 62.0;
                let top = -140.0 + f32::from(step / 12) * 58.0;
                let blur = boxed("blur", left, top, 120.0, 50.0);
                let marks: Vec<(Shape, String)> = (0..15_u16)
                    .filter_map(|at| {
                        let x = left + 4.0 + f32::from(at % 5) * 28.0;
                        let y = top + 4.0 + f32::from(at / 5) * 21.0;
                        let mark = boxed("rectangle", x - 0.5, y - 0.5, 1.0, 1.0);
                        let mark = after_the_change(mark, &look, area, change);
                        let below = image_below(&mark)?;
                        Some((mark, below))
                    })
                    .collect();
                let Some((_, below)) = marks.first() else {
                    continue;
                };
                if marks.len() < 4 || marks.iter().any(|(_, other)| other != below) {
                    continue;
                }
                checked += 1;
                let blur = after_the_change(blur, &look, area, change);
                let bounds = shape_bounds(&blur).expect("bounds");
                for (mark, _) in &marks {
                    let at = turned(middle_of(mark), middle_of(&blur), -blur.number("rotation"));
                    assert!(
                        at.0 >= bounds.x - 1.0
                            && at.0 <= bounds.x + bounds.width + 1.0
                            && at.1 >= bounds.y - 1.0
                            && at.1 <= bounds.y + bounds.height + 1.0,
                        "{frame:?}, crop {area:?}, blur at {left}, {top}"
                    );
                }
            }
        }
    }
    assert!(checked > 200, "{checked}");
}
