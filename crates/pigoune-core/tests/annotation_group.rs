use pigoune_core::annotations::{
    AnnotationDocument, Color, CursorKind, EditSession, Geometry, Interaction, LayerMove, Options,
    Point, Rect, Shape, Snapping, Tool, color_to_value, number_to_value,
};
use serde_json::Value;

const REACH: f32 = 6.0;

fn at(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn boxed(kind: &str, x: f32, y: f32) -> Shape {
    let place = Rect {
        x,
        y,
        width: 40.0,
        height: 40.0,
    };
    Shape::new(kind, Geometry::Box(place), Options::new())
}

fn color(r: u8, g: u8, b: u8) -> Value {
    color_to_value(Color { r, g, b, a: 255 })
}

fn three() -> (EditSession, [u32; 3]) {
    let mut session = EditSession::new(AnnotationDocument::default());
    let ids = [
        session.add(boxed("rectangle", 10.0, 10.0)),
        session.add(boxed("ellipse", 100.0, 10.0)),
        session.add(boxed("blur", 200.0, 100.0)),
    ];
    session.select(None);
    (session, ids)
}

fn corners(session: &EditSession) -> Vec<(i32, i32)> {
    let whole = |value: f32| format!("{value:.0}").parse().expect("a number");
    session
        .document()
        .objects
        .iter()
        .filter_map(|object| match object.shape()?.geometry {
            Geometry::Box(place) => Some((whole(place.x), whole(place.y))),
            _ => None,
        })
        .collect()
}

fn sorted(mut ids: Vec<u32>) -> Vec<u32> {
    ids.sort_unstable();
    ids
}

fn press(
    interaction: &mut Interaction,
    session: &mut EditSession,
    point: Point,
    with_control: bool,
) {
    interaction.set_temporary_select(with_control);
    interaction.press(session, Tool::Select, &Options::new(), point, REACH);
}

#[test]
fn control_click_adds_and_takes_away() {
    let (mut session, [first, second, _]) = three();
    let mut interaction = Interaction::new();
    for (point, expected) in [
        (at(10.0, 30.0), vec![first]),
        (at(100.0, 30.0), vec![first, second]),
        (at(400.0, 400.0), vec![first, second]),
        (at(10.0, 30.0), vec![second]),
        (at(100.0, 30.0), vec![]),
    ] {
        press(&mut interaction, &mut session, point, true);
        interaction.release(&mut session, point);
        assert_eq!(sorted(session.selection()), expected);
    }
    assert!(session.undo());
    assert_eq!(session.count(), 2, "choosing is not a change to undo");
}

#[test]
fn a_group_moves_as_one_and_comes_back_in_one_step() {
    let (mut session, _) = three();
    assert!(session.select_all());
    let start = corners(&session);
    let mut interaction = Interaction::new();
    press(&mut interaction, &mut session, at(10.0, 30.0), false);
    interaction.drag(&mut session, at(25.0, 50.0));
    interaction.release(&mut session, at(30.0, 60.0));
    assert_eq!(corners(&session), [(30, 40), (120, 40), (220, 130)]);
    assert_eq!(session.selection().len(), 3);
    assert!(session.undo());
    assert_eq!(corners(&session), start);
    assert_eq!(session.selection().len(), 3);
    assert!(session.redo());
    assert_eq!(corners(&session), [(30, 40), (120, 40), (220, 130)]);

    press(&mut interaction, &mut session, at(30.0, 60.0), false);
    interaction.drag(&mut session, at(90.0, 90.0));
    interaction.cancel(&mut session);
    assert_eq!(corners(&session), [(30, 40), (120, 40), (220, 130)]);
}

#[test]
fn a_plain_click_on_a_group_keeps_only_that_one() {
    let (mut session, [first, ..]) = three();
    session.select_all();
    let mut interaction = Interaction::new();
    press(&mut interaction, &mut session, at(10.0, 30.0), false);
    assert!(session.is_a_group(), "still a group while pressing");
    interaction.release(&mut session, at(10.0, 30.0));
    assert_eq!(session.selection(), [first]);

    session.select_all();
    press(&mut interaction, &mut session, at(400.0, 400.0), false);
    interaction.release(&mut session, at(400.0, 400.0));
    assert!(session.selection().is_empty());
}

#[test]
fn a_group_keeps_its_axis_and_follows_the_guides() {
    let (mut session, _) = three();
    let lone = session.add(boxed("rectangle", 300.0, 300.0));
    session.select_all();
    session.toggle_in_selection(lone);
    let mut interaction = Interaction::new();
    interaction.set_constrained(true);
    press(&mut interaction, &mut session, at(10.0, 30.0), false);
    interaction.release(&mut session, at(60.0, 40.0));
    assert_eq!(corners(&session)[..3], [(60, 10), (150, 10), (250, 100)]);
    session.undo();

    interaction.set_constrained(false);
    interaction.set_snapping(Some(Snapping {
        area: Rect {
            x: 0.0,
            y: 0.0,
            width: 400.0,
            height: 400.0,
        },
        tolerance: 6.0,
        captures: [None, None],
    }));
    press(&mut interaction, &mut session, at(10.0, 30.0), false);
    interaction.drag(&mut session, at(3.0, 80.0));
    assert!(!interaction.guides().is_empty());
    interaction.release(&mut session, at(3.0, 80.0));
    assert_eq!(corners(&session)[0].0, 0, "against the edge");
}

#[test]
fn a_group_is_deleted_duplicated_and_nudged_in_one_step() {
    let (mut session, _) = three();
    session.select_all();
    let start = session.document().clone();
    assert!(session.nudge_together(1.0, 0.0));
    assert!(session.nudge_together(1.0, 0.0));
    assert_eq!(corners(&session), [(12, 10), (102, 10), (202, 100)]);
    assert!(session.undo());
    assert_eq!(corners(&session), [(10, 10), (100, 10), (200, 100)]);

    assert!(session.duplicate_together(16.0));
    assert_eq!(corners(&session)[3..], [(26, 26), (116, 26), (216, 116)]);
    assert_eq!(session.selection().len(), 3, "the copies are chosen");
    assert!(session.undo());
    assert_eq!(session.count(), 3);

    session.select_all();
    assert!(session.remove_together());
    assert_eq!(session.count(), 0);
    assert!(session.undo());
    assert_eq!(session.document().objects, start.objects, "same order");
    assert!(session.redo());
    assert_eq!(session.count(), 0);
    assert!(session.selection().is_empty());
}

#[test]
fn a_setting_goes_only_where_it_makes_sense() {
    let (mut session, [first, second, mask]) = three();
    session.select_all();
    let blue = color(0x35, 0x84, 0xe4);
    let mask_before = session.shape_of(mask).cloned();
    session.begin_option_series();
    assert!(session.set_option_together("color", &color(0x33, 0xd1, 0x7a)));
    assert!(session.set_option_together("color", &blue));
    session.end_option_series();
    for id in [first, second] {
        let shape = session.shape_of(id).expect("a shape");
        assert_eq!(shape.options.get("color"), Some(&blue));
    }
    assert_eq!(session.shape_of(mask).cloned(), mask_before);
    assert!(!session.set_option_together("start", &number_to_value(3.0)));
    assert!(session.undo());
    for id in [first, second] {
        let shape = session.shape_of(id).expect("a shape");
        assert_ne!(shape.options.get("color"), Some(&blue), "in one step");
    }
}

#[test]
fn a_locked_or_hidden_annotation_stays_out_of_the_group() {
    let (mut session, [first, second, third]) = three();
    session.set_locked(first, true);
    session.select_all();
    assert_eq!(sorted(session.selection()), [second, third]);
    assert!(session.set_hidden(second, true));
    assert_eq!(session.selection(), [third]);
    assert!(session.remove_together());
    assert_eq!(session.count(), 2);
}

#[test]
fn several_annotations_are_pasted_with_their_spacing() {
    let (mut session, _) = three();
    session.select_all();
    let copied: Vec<Shape> = session.selected_shapes().into_iter().cloned().collect();
    let small = Rect {
        x: 0.0,
        y: 0.0,
        width: 400.0,
        height: 400.0,
    };
    assert!(session.paste(&copied, small, 16.0));
    assert_eq!(corners(&session)[3..], [(26, 26), (116, 26), (216, 116)]);
    assert!(session.undo());
    assert_eq!(session.count(), 3);
    assert!(!session.paste(&[], small, 16.0));
}

#[test]
fn undoing_back_to_the_saved_state_leaves_nothing_to_save() {
    let (mut session, _) = three();
    session.mark_saved();
    session.select_all();
    session.nudge_together(5.0, 0.0);
    assert!(session.is_modified());
    session.undo();
    assert!(!session.is_modified());
    session.nudge_together(5.0, 0.0);
    session.nudge_together(-5.0, 0.0);
    assert_eq!(corners(&session), [(10, 10), (100, 10), (200, 100)]);
}

#[test]
fn holding_control_still_moves_what_is_chosen() {
    let (mut session, [first, second, _]) = three();
    let mut interaction = Interaction::new();
    session.select(Some(first));
    press(&mut interaction, &mut session, at(10.0, 30.0), true);
    interaction.release(&mut session, at(30.0, 30.0));
    assert_eq!(corners(&session)[0], (30, 10));
    assert_eq!(session.selection(), [first]);

    press(&mut interaction, &mut session, at(100.0, 30.0), true);
    interaction.release(&mut session, at(110.0, 30.0));
    assert_eq!(corners(&session)[..2], [(40, 10), (110, 10)]);
    assert_eq!(sorted(session.selection()), [first, second]);

    press(&mut interaction, &mut session, at(40.0, 30.0), true);
    interaction.cancel(&mut session);
    press(&mut interaction, &mut session, at(400.0, 400.0), true);
    interaction.release(&mut session, at(400.0, 400.0));
    assert_eq!(
        session.selection().len(),
        2,
        "a cancelled click does nothing"
    );
}

#[test]
fn a_group_has_no_handles_and_no_order() {
    let (mut session, _) = three();
    session.select_all();
    let before = session.document().clone();
    let interaction = Interaction::new();
    let cursor = interaction.cursor(&session, Tool::Select, at(240.0, 140.0), REACH);
    assert_eq!(cursor, CursorKind::Move);
    for movement in [LayerMove::Front, LayerMove::Back] {
        assert!(!session.can_move_selected(movement) && !session.move_selected(movement));
    }
    assert_eq!(*session.document(), before);
}

#[test]
fn going_back_to_the_start_never_merges_the_next_change_into_an_older_one() {
    let (mut session, _) = three();
    session.select_all();
    let red = color_to_value(Color {
        r: 255,
        g: 0,
        b: 0,
        a: 255,
    });
    let blue = color_to_value(Color {
        r: 0,
        g: 0,
        b: 255,
        a: 255,
    });
    assert!(session.set_option_together("color", &red));
    assert!(session.duplicate_together(10.0));
    let copied = corners(&session);
    for dx in [4.0, -4.0, 4.0] {
        assert!(session.nudge_together(dx, 0.0));
    }
    assert!(session.undo());
    assert_eq!(corners(&session), copied, "the copies stay");

    session.begin_option_series();
    for color in [&blue, &red, &blue] {
        assert!(session.set_option_together("color", color));
    }
    session.end_option_series();
    assert!(session.undo());
    assert_eq!(corners(&session), copied, "the copies still stay");
}
