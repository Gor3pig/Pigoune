use pigoune_core::annotations::{
    AnnotationDocument, EditSession, Geometry, Interaction, Options, Point, Rect, Shape, Snapping,
    Tool, arrow_curve_control, definition, hit,
};
use serde_json::json;

const REACH: f32 = 8.0;

fn point(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn rectangle(x: f32) -> Shape {
    Shape::new(
        "rectangle",
        Geometry::Box(Rect {
            x,
            y: 200.0,
            width: 100.0,
            height: 60.0,
        }),
        Options::new().with("fill", json!("#ff0000ff")),
    )
}

fn left_of(session: &EditSession, id: u32) -> f32 {
    match session.shape_of(id).expect("the shape is there").geometry {
        Geometry::Box(bounds) => bounds.x,
        _ => panic!("a rectangle has a box"),
    }
}

fn snapping_interaction() -> Interaction {
    let mut interaction = Interaction::new();
    interaction.set_snapping(Some(Snapping {
        tolerance: 6.0,
        area: Rect {
            x: 0.0,
            y: 0.0,
            width: 1000.0,
            height: 800.0,
        },
        captures: [None, None],
    }));
    interaction
}

fn click(interaction: &mut Interaction, session: &mut EditSession, at: Point) {
    interaction.press(session, Tool::Select, &Options::new(), at, REACH);
    interaction.release(session, at);
}

#[test]
fn a_click_without_moving_never_moves_an_object_near_a_guide() {
    let mut session = EditSession::new(AnnotationDocument::default());
    session.add(rectangle(400.0));
    let near = session.add(rectangle(397.0));
    session.mark_saved();

    click(
        &mut snapping_interaction(),
        &mut session,
        point(450.0, 230.0),
    );

    assert_eq!(session.selected(), Some(near));
    assert!((left_of(&session, near) - 397.0).abs() < f32::EPSILON);
    assert!(!session.is_modified());
}

#[test]
fn a_click_beside_a_handle_does_not_resize() {
    let mut session = EditSession::new(AnnotationDocument::default());
    let id = session.add(rectangle(300.0));
    session.select(Some(id));
    session.mark_saved();

    click(&mut Interaction::new(), &mut session, point(296.0, 200.0));

    assert!((left_of(&session, id) - 300.0).abs() < f32::EPSILON);
    assert!(!session.is_modified());
}

#[test]
fn a_real_move_still_snaps_and_can_come_back_to_its_start() {
    let mut session = EditSession::new(AnnotationDocument::default());
    let id = session.add(rectangle(300.0));
    let mut interaction = Interaction::new();
    interaction.press(
        &mut session,
        Tool::Select,
        &Options::new(),
        point(350.0, 230.0),
        REACH,
    );
    interaction.drag(&mut session, point(390.0, 230.0));
    assert!((left_of(&session, id) - 340.0).abs() < f32::EPSILON);

    interaction.release(&mut session, point(350.0, 230.0));

    assert!((left_of(&session, id) - 300.0).abs() < f32::EPSILON);
}

#[test]
fn a_hidden_object_attracts_nothing() {
    let mut session = EditSession::new(AnnotationDocument::default());
    let hidden = session.add(rectangle(700.0));
    let moved = session.add(rectangle(300.0));
    assert!(session.set_hidden(hidden, true));
    let mut interaction = snapping_interaction();
    interaction.press(
        &mut session,
        Tool::Select,
        &Options::new(),
        point(350.0, 230.0),
        REACH,
    );

    interaction.release(&mut session, point(747.0, 230.0));

    assert!((left_of(&session, moved) - 697.0).abs() < f32::EPSILON);
}

#[test]
fn nudging_back_to_the_start_leaves_nothing_to_undo() {
    let mut session = EditSession::new(AnnotationDocument::default());
    let id = session.add(rectangle(300.0));
    session.select(Some(id));
    session.mark_saved();

    session.nudge_selected(1.0, 0.0);
    session.nudge_selected(-1.0, 0.0);

    assert!(!session.is_modified());
    session.undo();
    assert!(
        session.shape_of(id).is_none(),
        "the only step is the adding"
    );
}

#[test]
fn both_heads_of_a_curved_arrow_are_where_they_are_drawn() {
    let arrow = Shape::new(
        "arrow",
        Geometry::TwoPoints {
            from: point(0.0, 0.0),
            to: point(200.0, 0.0),
        },
        Options::new()
            .with("curve", json!(150.0))
            .with("head", json!("double"))
            .with("width", json!(12.0)),
    );
    let control = arrow_curve_control(&arrow).expect("the arrow is bent");
    for (tip, side) in [(point(200.0, 0.0), -1.0_f32), (point(0.0, 0.0), 1.0)] {
        let (dx, dy) = (tip.x - control.x, tip.y - control.y);
        let length = dx.hypot(dy);
        let (dx, dy) = (dx / length, dy / length);
        let head = pigoune_core::annotations::arrow_head(
            control,
            tip,
            12.0,
            pigoune_core::annotations::head_size_factor(arrow.choice("head_size")),
        );
        let corner = if side < 0.0 { head.left } else { head.right };
        let inside = point(
            corner.x + dx * 1.0 + (tip.x - corner.x) * 0.05,
            corner.y + dy * 1.0 + (tip.y - corner.y) * 0.05,
        );
        assert!(hit(&arrow, inside, 1.0), "the head at {tip:?} is grabbed");
    }
}

const REACH_AT_A_THIRD: f32 = 27.0;

fn gesture(interaction: &mut Interaction, session: &mut EditSession, tool: Tool, path: &[Point]) {
    let options = match tool {
        Tool::Draw(sheet) => Options::defaults(sheet.options),
        _ => Options::new(),
    };
    interaction.press(session, tool, &options, path[0], REACH_AT_A_THIRD);
    for step in &path[1..] {
        interaction.drag(session, *step);
    }
    interaction.release(session, path[path.len() - 1]);
}

fn drawing(kind: &str) -> Tool {
    Tool::Draw(definition(kind).expect("tool"))
}

#[test]
fn a_shaking_click_never_moves_an_object() {
    let mut session = EditSession::new(AnnotationDocument::default());
    session.add(rectangle(400.0));
    let near = session.add(rectangle(397.0));
    session.mark_saved();

    gesture(
        &mut snapping_interaction(),
        &mut session,
        Tool::Select,
        &[
            point(450.0, 230.0),
            point(453.0, 232.0),
            point(455.0, 228.0),
        ],
    );

    assert_eq!(session.selected(), Some(near));
    assert!((left_of(&session, near) - 397.0).abs() < f32::EPSILON);
    assert!(!session.is_modified());
}

#[test]
fn a_shaking_click_never_resizes_nor_turns_an_object() {
    let mut session = EditSession::new(AnnotationDocument::default());
    let id = session.add(rectangle(300.0));
    session.select(Some(id));
    session.mark_saved();

    for start in [point(300.0, 200.0), point(350.0, 119.0)] {
        gesture(
            &mut Interaction::new(),
            &mut session,
            Tool::Select,
            &[start, point(start.x + 6.0, start.y + 4.0)],
        );
        assert!(!session.is_modified(), "{start:?}");
    }
}

#[test]
fn a_move_starts_from_the_place_that_was_pressed() {
    let mut session = EditSession::new(AnnotationDocument::default());
    let id = session.add(rectangle(300.0));

    gesture(
        &mut Interaction::new(),
        &mut session,
        Tool::Select,
        &[
            point(350.0, 230.0),
            point(355.0, 230.0),
            point(362.0, 230.0),
            point(351.0, 230.0),
        ],
    );

    assert!((left_of(&session, id) - 301.0).abs() < f32::EPSILON);
}

#[test]
fn a_shaking_click_draws_no_shape_in_an_image_shown_small() {
    for kind in ["rectangle", "ellipse", "line", "arrow", "blur", "bubble"] {
        let mut session = EditSession::new(AnnotationDocument::default());
        let mut interaction = Interaction::new();

        gesture(
            &mut interaction,
            &mut session,
            drawing(kind),
            &[point(100.0, 100.0), point(104.0, 105.0)],
        );
        assert_eq!(session.count(), 0, "{kind}");

        gesture(
            &mut interaction,
            &mut session,
            drawing(kind),
            &[point(100.0, 100.0), point(112.0, 110.0)],
        );
        assert_eq!(session.count(), 1, "{kind}");
    }
}

#[test]
fn small_strokes_and_steps_are_still_drawn_in_an_image_shown_small() {
    for kind in ["pen", "highlighter", "step"] {
        let mut session = EditSession::new(AnnotationDocument::default());

        gesture(
            &mut Interaction::new(),
            &mut session,
            drawing(kind),
            &[point(100.0, 100.0), point(104.0, 105.0)],
        );

        assert_eq!(session.count(), 1, "{kind}");
    }
}
