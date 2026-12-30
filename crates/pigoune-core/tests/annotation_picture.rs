use pigoune_core::annotations::{
    AnnotationDocument, Companion, CompanionFormat, EditSession, Geometry, Handle, Interaction,
    Options, PICTURE, Point, Rect, Shape, Tool, ToolMemory, handles, number_to_value,
    place_for_a_picture,
};

const PLACE: Rect = Rect {
    x: 100.0,
    y: 50.0,
    width: 80.0,
    height: 40.0,
};

fn logo() -> Companion {
    Companion::of(b"a logo", CompanionFormat::Png)
}

fn placed() -> EditSession {
    let mut session = EditSession::new(AnnotationDocument::default());
    assert!(session.place(&Shape::of_a_picture(logo(), PLACE), " Logo ", 12.0));
    session
}

fn place_of(session: &EditSession) -> Rect {
    match session.selected_shape().expect("a picture").geometry {
        Geometry::Box(place) => place,
        _ => panic!("a box"),
    }
}

fn share(place: Rect) -> f32 {
    place.width / place.height
}

#[test]
fn a_placed_picture_is_named_selected_and_undone_in_one_step() {
    let mut session = placed();
    let object = &session.document().objects[0];
    assert_eq!(object.state.name.as_deref(), Some("Logo"));
    assert_eq!(session.selected(), Some(object.id));
    assert_eq!(session.document().companions(), [logo()]);
    assert!(session.place(&Shape::of_a_picture(logo(), PLACE), "", 12.0));
    assert!(
        (place_of(&session).x - 112.0).abs() < 0.01,
        "beside the first"
    );
    assert!(session.undo() && session.undo());
    assert_eq!(session.count(), 0);
    assert!(session.document().companions().is_empty());
}

#[test]
fn a_placed_picture_is_read_back_as_it_was() {
    let mut session = placed();
    session.set_option_on_selected("opacity", number_to_value(0.5));
    session.set_option_on_selected("rotation", number_to_value(30.0));
    let id = session.selected().expect("a picture");
    session.set_hidden(id, true);
    let text = session.document().to_json().expect("written");
    let read = AnnotationDocument::from_json(&text).expect("read");
    assert!(read.same_content_as(session.document()));
    assert_eq!(read.companions(), [logo()], "a hidden one is kept");
}

#[test]
fn a_file_name_that_leads_elsewhere_is_never_followed() {
    let shape = Shape::of_a_picture(logo(), PLACE)
        .with_option("picture", "../../library.db".to_owned().into());
    assert_eq!(shape.placed_picture(), None);
    let other = Shape::new("rectangle", Geometry::Box(PLACE), Options::new());
    assert_eq!(other.placed_picture(), None);
}

#[test]
fn a_picture_is_never_distorted() {
    let session = placed();
    let shape = session.selected_shape().expect("a picture");
    let shown: Vec<Handle> = handles(shape)
        .into_iter()
        .map(|(handle, _)| handle)
        .collect();
    assert_eq!(shown.len(), 4, "the corners alone: {shown:?}");
    for (from, to) in [
        ((180.0, 90.0), (300.0, 95.0)),
        ((100.0, 50.0), (130.0, 10.0)),
        ((180.0, 50.0), (120.0, 80.0)),
    ] {
        let mut session = placed();
        let mut interaction = Interaction::new();
        let at = |(x, y)| Point { x, y };
        interaction.press(&mut session, Tool::Select, &Options::new(), at(from), 6.0);
        interaction.release(&mut session, at(to));
        let place = place_of(&session);
        assert!((share(place) - 2.0).abs() < 0.01, "{place:?}");
        assert!((place.width - PLACE.width).abs() > 1.0, "it did change");
    }
}

#[test]
fn a_picture_starts_whole_in_the_middle_and_easy_to_grab() {
    let area = Rect {
        x: 200.0,
        y: 100.0,
        width: 1200.0,
        height: 600.0,
    };
    for (width, height) in [
        (16.0, 16.0),
        (90.0, 60.0),
        (4000.0, 200.0),
        (300.0, 5000.0),
        (0.0, 0.0),
    ] {
        let place = place_for_a_picture(width, height, area);
        assert!(place.width <= 400.1 && place.height <= 200.1, "{place:?}");
        assert!(place.width.max(place.height) >= 49.9, "{place:?}");
        assert!((place.x + place.width / 2.0 - 800.0).abs() < 0.01);
        assert!((place.y + place.height / 2.0 - 400.0).abs() < 0.01);
    }
    let usual = place_for_a_picture(90.0, 60.0, area);
    assert!((usual.width - 90.0).abs() < 0.01, "at its own size");
}

#[test]
fn every_picture_starts_opaque_and_the_file_is_not_remembered() {
    let mut memory = ToolMemory::default();
    memory.follow_annotation(&PICTURE, "opacity", &number_to_value(0.2));
    memory.follow_annotation(&PICTURE, "picture", &logo().file_name().into());
    assert!(memory.to_text().is_empty());
}
