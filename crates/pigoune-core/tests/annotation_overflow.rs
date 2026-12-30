use pigoune_core::annotations::{
    AnnotationDocument, AnnotationObject, Background, CaptureFrame, Color, Crop, Dressing,
    EditSession, Geometry, Interaction, Options, Overflow, Point, Rect, Shape, Tool, ToolMemory,
    definition, estimated_text_extent, number_to_value,
};
use serde_json::Value;

const PICTURE: (u32, u32) = (1000, 800);
const CROP: Crop = Crop {
    x: 0,
    y: 100,
    width: 600,
    height: 700,
};

fn backdrop() -> Dressing {
    let color = Color {
        r: 28,
        g: 113,
        b: 216,
        a: 255,
    };
    Dressing::new(Background::Color { color }, 20, 10, 50).with_frame(CaptureFrame::Browser)
}

fn at(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn badge(x: f32, y: f32) -> Shape {
    Shape::new("step", Geometry::Anchor(at(x, y)), Options::new())
        .with_option("size", number_to_value(20.0))
}

fn arrow(from: Point, to: Point) -> Shape {
    Shape::new("arrow", Geometry::TwoPoints { from, to }, Options::new())
}

fn boxed(kind: &str, x: f32, y: f32, width: f32, height: f32) -> Shape {
    let place = Rect {
        x,
        y,
        width,
        height,
    };
    Shape::new(kind, Geometry::Box(place), Options::new())
}

fn words(content: &str, x: f32, y: f32) -> Shape {
    Shape::new("text", Geometry::Anchor(at(x, y)), Options::new())
        .with_option("content", Value::from(content))
        .with_option("font_size", number_to_value(20.0))
}

fn document(crop: Option<Crop>, shapes: Vec<Shape>) -> AnnotationDocument {
    let objects = (1..)
        .zip(shapes)
        .map(|(id, shape)| AnnotationObject::new(id, shape))
        .collect();
    let mut document = AnnotationDocument::new(crop, objects);
    document.dressing = Some(backdrop());
    document
}

fn session(crop: Option<Crop>, shapes: Vec<Shape>) -> EditSession {
    let mut session = EditSession::new(document(crop, shapes));
    session.set_picture_size(PICTURE.0, PICTURE.1);
    session
}

fn overflowing(document: &AnnotationDocument) -> Vec<bool> {
    let overflow = Overflow {
        document,
        picture: Some(PICTURE),
        measure: &estimated_text_extent,
        being_drawn: None,
    };
    (0..document.objects.len())
        .map(|index| overflow.allows(index))
        .collect()
}

fn drag(session: &mut EditSession, from: Point, to: Point) {
    let mut interaction = Interaction::default();
    assert!(interaction.press(session, Tool::Select, &Options::new(), from, 6.0));
    interaction.drag(session, to);
    interaction.release(session, to);
}

#[test]
fn every_annotation_overflows_except_the_masks_and_the_spotlight() {
    let kinds = [
        ("rectangle", true),
        ("ellipse", true),
        ("bubble", true),
        ("picture", true),
        ("blur", false),
        ("pixelate", false),
        ("spotlight", false),
    ];
    for (kind, expected) in kinds {
        let drawn = document(None, vec![boxed(kind, -50.0, 200.0, 100.0, 60.0)]);
        assert_eq!(overflowing(&drawn), vec![expected], "{kind}");
    }
    let drawn = document(
        None,
        vec![badge(0.0, 0.0), arrow(at(-80.0, 40.0), at(90.0, 90.0))],
    );
    assert_eq!(overflowing(&drawn), vec![true, true]);
}

#[test]
fn nothing_overflows_without_a_backdrop() {
    let mut drawn = document(None, vec![badge(0.0, 0.0)]);
    drawn.dressing = Some(backdrop().with_hidden(true));
    assert_eq!(overflowing(&drawn), vec![false]);
    drawn.dressing = None;
    assert_eq!(overflowing(&drawn), vec![false]);
}

#[test]
fn an_annotation_that_a_mask_covers_stays_cut() {
    let secret = words("Secret code 1234", 900.0, 400.0);
    for kind in ["blur", "pixelate"] {
        let mask = boxed(kind, 880.0, 390.0, 60.0, 60.0);
        let under = document(None, vec![secret.clone(), mask.clone()]);
        assert_eq!(overflowing(&under), vec![false, false], "{kind}");
        let above = document(None, vec![mask, secret.clone()]);
        assert_eq!(overflowing(&above), vec![false, true], "{kind}");
        let mut unmasked = under;
        unmasked.objects[1].state.hidden = true;
        assert_eq!(overflowing(&unmasked), vec![true, false], "{kind}");
    }
}

#[test]
fn a_mask_counts_only_when_it_touches_the_ink() {
    let mask = boxed("blur", 100.0, 100.0, 60.0, 40.0);
    let far = arrow(at(-60.0, 40.0), at(300.0, 400.0));
    let across = arrow(at(-60.0, 120.0), at(300.0, 120.0));
    let around = boxed("rectangle", -30.0, 50.0, 400.0, 200.0);
    let filled = around.with_option("fill", Value::Bool(true));
    let tip = arrow(at(-60.0, 60.0), at(130.0, 95.0));
    for (shape, expected) in [
        (far, true),
        (across, false),
        (around, true),
        (filled, false),
        (tip, false),
        (badge(90.0, 90.0), false),
        (badge(20.0, 20.0), true),
    ] {
        let drawn = document(None, vec![shape.clone(), mask.clone()]);
        assert_eq!(overflowing(&drawn)[0], expected, "{shape:?}");
    }
}

#[test]
fn a_turned_mask_covers_what_lies_under_its_turned_place() {
    let mask =
        boxed("blur", 100.0, 100.0, 200.0, 20.0).with_option("rotation", number_to_value(90.0));
    let drawn = document(None, vec![badge(200.0, 30.0), badge(110.0, 110.0), mask]);
    assert_eq!(overflowing(&drawn), vec![false, true, false]);
}

#[test]
fn a_mask_being_drawn_cuts_at_once() {
    let drawn = document(None, vec![badge(0.0, 0.0)]);
    let mask = boxed("blur", 0.0, 0.0, 50.0, 50.0);
    let overflow = Overflow {
        document: &drawn,
        picture: Some(PICTURE),
        measure: &estimated_text_extent,
        being_drawn: Some(&mask),
    };
    assert!(!overflow.allows(0));
}

#[test]
fn what_a_crop_left_outside_does_not_come_back() {
    let shapes = vec![
        badge(600.0, 300.0),
        badge(700.0, 300.0),
        badge(300.0, 100.0),
        badge(0.0, 300.0),
        badge(300.0, 800.0),
        badge(300.0, 300.0),
    ];
    let drawn = document(Some(CROP), shapes);
    assert_eq!(
        overflowing(&drawn),
        vec![false, false, false, true, true, true]
    );
}

#[test]
fn an_old_document_is_read_as_placed_on_the_whole_image() {
    let stored = r#"{"version":1,"crop":{"x":0,"y":100,"width":600,"height":700},"objects":[
        {"id":1,"kind":"step","at":{"x":700,"y":300},"options":{}}]}"#;
    let mut old = AnnotationDocument::from_json(stored).expect("an old document");
    old.dressing = Some(backdrop());
    assert_eq!(overflowing(&old), vec![false]);
}

#[test]
fn an_annotation_dragged_into_the_margin_shows_there_and_undo_takes_it_back() {
    let mut session = session(Some(CROP), vec![badge(500.0, 300.0)]);
    drag(&mut session, at(500.0, 300.0), at(640.0, 300.0));
    assert_eq!(overflowing(session.document()), vec![true]);
    let stored = session.document().to_json().expect("stored");
    let read = AnnotationDocument::from_json(&stored).expect("read");
    assert_eq!(overflowing(&read), vec![true]);
    assert!(session.undo());
    let back = badge(500.0, 300.0);
    assert_eq!(session.document().objects[0].shape(), Some(&back));
    assert!(session.redo());
    assert_eq!(*session.document(), read);
}

#[test]
fn moving_a_cut_annotation_frees_it_and_undo_cuts_it_again() {
    let mut session = session(Some(CROP), vec![badge(600.0, 300.0)]);
    assert_eq!(overflowing(session.document()), vec![false]);
    drag(&mut session, at(590.0, 300.0), at(590.0, 340.0));
    assert_eq!(overflowing(session.document()), vec![true]);
    assert!(session.undo());
    assert_eq!(overflowing(session.document()), vec![false]);
    assert!(session.redo());
    assert_eq!(overflowing(session.document()), vec![true]);
}

#[test]
fn the_arrow_keys_free_a_cut_annotation_too() {
    let mut session = session(Some(CROP), vec![badge(600.0, 300.0)]);
    session.select(Some(1));
    assert!(session.nudge_selected(0.0, 1.0));
    assert_eq!(overflowing(session.document()), vec![true]);
    assert!(session.undo());
    assert_eq!(overflowing(session.document()), vec![false]);
}

#[test]
fn a_cut_annotation_moved_without_a_backdrop_stays_cut() {
    let mut session = session(Some(CROP), vec![badge(600.0, 300.0), badge(300.0, 300.0)]);
    session.set_dressing(None);
    drag(&mut session, at(590.0, 300.0), at(590.0, 340.0));
    drag(&mut session, at(300.0, 300.0), at(600.0, 500.0));
    session.set_dressing(Some(backdrop()));
    assert_eq!(overflowing(session.document()), vec![false, true]);
}

#[test]
fn a_group_keeps_cut_what_the_crop_had_cut() {
    let mut session = session(Some(CROP), vec![badge(600.0, 300.0), badge(500.0, 300.0)]);
    assert!(session.select_all());
    assert!(session.begin_moving_together());
    session.preview_moving_together(110.0, 0.0);
    assert!(session.end_change());
    assert_eq!(overflowing(session.document()), vec![false, true]);
    assert!(session.nudge_together(0.0, 5.0));
    assert_eq!(overflowing(session.document()), vec![false, true]);
    assert!(session.undo());
    assert!(session.undo());
    assert_eq!(
        session.document().objects[1].shape(),
        Some(&badge(500.0, 300.0))
    );
}

#[test]
fn an_annotation_made_after_the_crop_overflows() {
    let mut session = session(Some(CROP), Vec::new());
    session.add(badge(600.0, 300.0));
    session.place(&boxed("picture", 550.0, 60.0, 100.0, 100.0), "Logo", 10.0);
    assert_eq!(overflowing(session.document()), vec![true, true]);
}

#[test]
fn a_new_crop_cuts_what_was_placed_beyond_the_side_it_moves() {
    let mut session = session(Some(CROP), Vec::new());
    session.add(badge(600.0, 300.0));
    session.add(badge(0.0, 300.0));
    session.set_crop(Some(Crop { width: 500, ..CROP }));
    assert_eq!(overflowing(session.document()), vec![false, true]);
    assert!(session.undo());
    assert_eq!(overflowing(session.document()), vec![true, true]);
    session.set_crop(None);
    assert_eq!(overflowing(session.document()), vec![true, true]);
}

#[test]
fn a_larger_setting_does_not_cut_an_annotation() {
    let mut session = session(Some(CROP), vec![badge(570.0, 300.0), badge(600.0, 500.0)]);
    session.select(Some(1));
    session.set_option_on_selected("size", number_to_value(60.0));
    session.select(Some(2));
    session.set_option_on_selected("size", number_to_value(60.0));
    assert_eq!(overflowing(session.document()), vec![true, false]);
    assert!(session.undo());
    assert!(session.undo());
    assert_eq!(
        session.document().objects[0].shape(),
        Some(&badge(570.0, 300.0))
    );
}

#[test]
fn a_copy_of_a_cut_annotation_stays_cut_but_a_pasted_one_shows() {
    let mut session = session(Some(CROP), vec![badge(600.0, 300.0)]);
    let copied = session.document().objects[0]
        .shape()
        .expect("a badge")
        .clone();
    session.duplicate_object(1, 5.0).expect("a copy");
    assert_eq!(overflowing(session.document()), vec![false, false]);
    let area = Rect {
        x: 0.0,
        y: 100.0,
        width: 600.0,
        height: 700.0,
    };
    assert!(session.paste(&[copied], area, 10.0));
    assert_eq!(overflowing(session.document()), vec![false, false, true]);
}

#[test]
fn a_pasted_annotation_forgets_the_crop_of_the_image_it_comes_from() {
    let mut first = session(Some(CROP), Vec::new());
    first.add(badge(600.0, 300.0));
    let copied = first.document().objects[0]
        .shape()
        .expect("a badge")
        .clone();
    let mut second = session(None, Vec::new());
    let area = Rect {
        x: 0.0,
        y: 0.0,
        width: 1000.0,
        height: 800.0,
    };
    assert!(second.paste(std::slice::from_ref(&copied), area, 10.0));
    assert_ne!(copied, badge(600.0, 300.0));
    assert_eq!(
        second.document().objects[0].shape(),
        Some(&badge(600.0, 300.0))
    );
}

#[test]
fn a_click_in_the_margin_never_takes_what_is_not_shown() {
    let mut session = session(
        Some(CROP),
        vec![badge(600.0, 300.0), badge(0.0, 300.0), badge(-60.0, 400.0)],
    );
    assert_eq!(session.pick(at(612.0, 300.0), 6.0), None);
    assert_eq!(session.pick(at(595.0, 300.0), 6.0), Some(1));
    assert_eq!(session.pick(at(-15.0, 300.0), 6.0), Some(2));
    assert_eq!(session.pick(at(-60.0, 400.0), 6.0), Some(3));
    session.select(Some(1));
    assert_eq!(session.pick(at(612.0, 300.0), 6.0), Some(1));
    session.select(None);
    session.set_dressing(None);
    assert_eq!(session.pick(at(612.0, 300.0), 6.0), Some(1));
    assert_eq!(session.pick(at(-60.0, 400.0), 6.0), None);
}

#[test]
fn a_text_in_the_margin_is_found_by_the_search_and_a_cut_one_is_not() {
    let drawn = document(None, vec![words("Title", 100.0, -60.0)]);
    assert_eq!(drawn.visible_typed_texts(1000, 800), vec!["Title"]);
    let mut bare = drawn;
    bare.dressing = None;
    assert!(bare.visible_typed_texts(1000, 800).is_empty());
    let far = document(None, vec![words("Title", 100.0, -900.0)]);
    assert!(far.visible_typed_texts(1000, 800).is_empty());
    let cut = document(Some(CROP), vec![words("Secret", 580.0, 300.0)]);
    assert!(cut.visible_typed_texts(1000, 800).is_empty());
    let masked = document(
        None,
        vec![
            words("Secret", -60.0, 300.0),
            boxed("blur", -5.0, 290.0, 60.0, 60.0),
        ],
    );
    assert!(masked.visible_typed_texts(1000, 800).is_empty());
}

#[test]
fn the_tools_do_not_remember_where_an_annotation_was_placed() {
    let mut session = session(Some(CROP), Vec::new());
    session.add(badge(600.0, 300.0));
    let placed = session.document().objects[0]
        .shape()
        .expect("a badge")
        .clone();
    assert!(placed.options.get("placed_in").is_some());
    let step = definition("step").expect("the badge");
    let mut memory = ToolMemory::default();
    for (id, value) in placed.options.as_map() {
        memory.follow_annotation(step, id, value);
    }
    assert!(memory.options(step).get("placed_in").is_none());
}

fn crop_from(x: u32) -> Crop {
    Crop {
        x,
        y: 0,
        width: 1000 - x,
        height: 800,
    }
}

#[test]
fn a_crop_widened_then_narrowed_leaves_nothing_behind() {
    for widened in [None, Some(crop_from(100))] {
        let mut session = session(Some(crop_from(300)), Vec::new());
        session.add(badge(290.0, 300.0));
        let placed = session.document().clone();
        session.set_crop(widened);
        assert_eq!(overflowing(session.document()), vec![true]);
        session.set_crop(Some(crop_from(200)));
        assert_eq!(overflowing(session.document()), vec![true], "still inside");
        session.nudge_selected(-140.0, 0.0);
        session.set_crop(Some(crop_from(180)));
        assert_eq!(overflowing(session.document()), vec![true], "just placed");
        session.set_crop(widened);
        session.set_crop(Some(crop_from(200)));
        assert_eq!(overflowing(session.document()), vec![false], "left outside");
        for _ in 0..6 {
            assert!(session.undo());
        }
        assert_eq!(*session.document(), placed);
    }
}

#[test]
fn undoing_a_crop_keeps_the_selection() {
    let mut session = session(Some(crop_from(300)), Vec::new());
    session.add(badge(290.0, 300.0));
    session.add(badge(500.0, 300.0));
    session.set_crop(None);
    session.select(Some(2));
    assert!(session.undo());
    assert_eq!(session.selected(), Some(2));
    assert!(session.redo());
    assert_eq!(session.selected(), Some(2));
}

#[test]
fn coming_back_from_the_edge_of_the_crop_leaves_no_trace() {
    let mut document = document(Some(CROP), vec![badge(575.0, 300.0), badge(300.0, 300.0)]);
    document.dressing = None;
    let mut session = EditSession::new(document.clone());
    session.set_picture_size(PICTURE.0, PICTURE.1);
    session.select(Some(1));
    session.nudge_selected(10.0, 0.0);
    assert!(session.is_modified());
    session.nudge_selected(-10.0, 0.0);
    assert!(!session.is_modified(), "one annotation");
    session.select_all();
    session.nudge_together(10.0, 0.0);
    session.nudge_together(-10.0, 0.0);
    assert!(!session.can_undo(), "a group");
    session.select(Some(1));
    session.begin_option_series();
    session.set_option_on_selected("size", number_to_value(40.0));
    session.set_option_on_selected("size", number_to_value(20.0));
    session.end_option_series();
    assert!(!session.can_undo(), "a slider");
    assert_eq!(*session.document(), document);
}

#[test]
fn the_words_that_leave_a_bubble_count_as_its_ink() {
    let long = ["Un texte assez long"; 8].join("\n");
    let bubble = boxed("bubble", -120.0, 300.0, 200.0, 100.0)
        .with_option("content", Value::from(long.as_str()))
        .with_option("font_size", number_to_value(32.0));
    let mask = boxed("blur", 0.0, 450.0, 60.0, 60.0);
    let masked = document(None, vec![bubble.clone(), mask.clone()]);
    assert_eq!(overflowing(&masked), vec![false, false]);
    let short = bubble.with_option("content", Value::from("Oui"));
    let free = document(None, vec![short, mask]);
    assert_eq!(overflowing(&free), vec![true, false]);
    let mut inside = bubble;
    inside.geometry = Geometry::Box(Rect {
        x: 100.0,
        y: 300.0,
        width: 200.0,
        height: 100.0,
    });
    let crop = Crop {
        x: 0,
        y: 0,
        width: 1000,
        height: 460,
    };
    let cropped = document(Some(crop), vec![inside]);
    assert_eq!(overflowing(&cropped), vec![false]);
}

#[test]
fn the_ring_of_a_badge_counts_as_its_ink() {
    let outlined = badge(100.0, 300.0)
        .with_option("size", number_to_value(60.0))
        .with_option("style", Value::from("outlined"));
    let filled = outlined.with_option("style", Value::from("filled"));
    let drawn = document(Some(crop_from(38)), vec![outlined, filled]);
    assert_eq!(overflowing(&drawn), vec![false, true]);
}

fn bubble_with_a_long_text() -> Shape {
    let long = [["Un"; 7].join("\n"), "Secret".to_owned()].join("\n");
    boxed("bubble", 100.0, 300.0, 200.0, 100.0)
        .with_option("content", Value::from(long.as_str()))
        .with_option("font_size", number_to_value(32.0))
}

#[test]
fn the_hidden_words_of_a_bubble_are_not_found() {
    let found = |crop: Option<Crop>, shapes: Vec<Shape>| {
        let mut document = document(crop, shapes);
        document.dressing = None;
        let count = document.visible_typed_texts(PICTURE.0, PICTURE.1).len();
        count > 0
    };
    let bubble = bubble_with_a_long_text;
    let blur = |y: f32| boxed("blur", 150.0, y, 100.0, 40.0);
    assert!(found(None, vec![bubble()]));
    assert!(found(None, vec![bubble(), blur(740.0)]), "a blur far away");
    assert!(!found(None, vec![bubble(), blur(455.0)]), "a blurred line");
    let above = |height: u32| Crop {
        x: 0,
        y: 0,
        width: 1000,
        height,
    };
    assert!(!found(Some(above(460)), vec![bubble()]), "a cropped line");
    let short = bubble().with_option("content", Value::from("Oui"));
    assert!(found(Some(above(460)), vec![short.clone()]));
    assert!(found(None, vec![short, blur(455.0)]));
}

#[test]
fn a_letter_wider_than_its_bubble_counts_as_its_ink() {
    let bubble = boxed("bubble", 100.0, 300.0, 100.0, 100.0)
        .with_option("content", Value::from("W"))
        .with_option("font_size", number_to_value(200.0));
    let drawn = document(Some(crop_from(80)), vec![bubble]);
    let overflow = Overflow {
        document: &drawn,
        picture: Some(PICTURE),
        measure: &|_| (180.0, 240.0),
        being_drawn: None,
    };
    assert!(!overflow.allows(0));
}

#[test]
fn a_place_left_without_a_crop_is_forgotten_by_the_next_one() {
    let mut placed = session(Some(crop_from(300)), Vec::new());
    placed.add(badge(290.0, 300.0));
    let mut old = placed.document().clone();
    old.crop = None;
    let mut session = EditSession::new(old);
    session.set_picture_size(PICTURE.0, PICTURE.1);
    session.set_crop(Some(crop_from(280)));
    assert_eq!(overflowing(session.document()), vec![false]);
}

#[test]
fn the_tremor_of_a_hand_drawn_arrow_counts_as_its_ink() {
    let drawn = |roughness: &str| {
        arrow(at(300.0, 300.0), at(700.0, 300.0))
            .with_option("width", number_to_value(4.0))
            .with_option("head", Value::from("none"))
            .with_option("roughness", Value::from(roughness))
    };
    let crop = Crop {
        x: 0,
        y: 0,
        width: 1000,
        height: 306,
    };
    let rough = document(Some(crop), vec![drawn("precise"), drawn("sketchy")]);
    assert_eq!(overflowing(&rough), vec![true, false]);
}

#[test]
fn wide_letters_fill_more_rows_of_a_bubble() {
    let bubble = boxed("bubble", 100.0, 300.0, 200.0, 100.0)
        .with_option("content", Value::from("\u{5bc6}".repeat(40)))
        .with_option("font_size", number_to_value(32.0));
    let last_row = boxed("blur", 150.0, 525.0, 100.0, 60.0);
    let found = |shapes: Vec<Shape>| {
        let drawn = document(None, shapes);
        !drawn.visible_typed_texts(PICTURE.0, PICTURE.1).is_empty()
    };
    assert!(found(vec![bubble.clone()]));
    assert!(!found(vec![bubble, last_row]));
}
