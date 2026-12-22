use pigoune_core::annotations::{
    AnnotationDocument, AnnotationObject, BUBBLE, Crop, FILL, FILL_OPACITY, Geometry, Options,
    Point, RECTANGLE, Rect, Shape, TEXT, Value,
};
use pigoune_core::with_typed_texts;

fn typed(text: &str, x: f32, y: f32) -> Shape {
    Shape::new(
        "text",
        Geometry::Anchor(Point { x, y }),
        Options::defaults(TEXT.options),
    )
    .with_option("content", Value::from(text))
}

fn region(kind: &str, options: Options) -> Shape {
    let area = Rect {
        x: 90.0,
        y: 90.0,
        width: 200.0,
        height: 80.0,
    };
    Shape::new(kind, Geometry::Box(area), options)
}

fn document(crop: Option<Crop>, shapes: Vec<Shape>) -> AnnotationDocument {
    let objects = (1..)
        .zip(shapes)
        .map(|(id, shape)| AnnotationObject::new(id, shape))
        .collect();
    AnnotationDocument::new(crop, objects)
}

#[test]
fn the_texts_and_the_bubbles_give_what_was_typed() {
    let bubble = region("bubble", Options::defaults(BUBBLE.options))
        .with_option("content", Value::from("Bonjour"));
    let document = document(
        None,
        vec![
            typed(" Livraison \n lundi ", 0.0, 0.0),
            typed("", 5.0, 5.0),
            bubble,
        ],
    );

    assert_eq!(
        document.visible_typed_texts(),
        vec!["Livraison \n lundi", "Bonjour"]
    );
}

#[test]
fn a_hidden_layer_gives_no_text() {
    let mut document = document(None, vec![typed("Secret", 100.0, 100.0)]);
    document.objects[0].state.hidden = true;

    assert!(document.visible_typed_texts().is_empty());
}

#[test]
fn a_text_under_a_mask_is_not_given_but_one_above_is() {
    for kind in ["blur", "pixelate"] {
        let mask = || region(kind, Options::new());
        let under = document(None, vec![typed("Secret", 100.0, 100.0), mask()]);
        let above = document(None, vec![mask(), typed("Public", 100.0, 100.0)]);
        let elsewhere = document(None, vec![typed("Public", 500.0, 500.0), mask()]);

        assert!(under.visible_typed_texts().is_empty(), "{kind}");
        assert_eq!(above.visible_typed_texts(), vec!["Public"], "{kind}");
        assert_eq!(elsewhere.visible_typed_texts(), vec!["Public"], "{kind}");
    }
}

#[test]
fn only_an_opaque_filled_shape_hides_the_text_below() {
    let outline = region("rectangle", Options::defaults(RECTANGLE.options));
    let filled = outline
        .with_option(FILL.id, Value::Bool(true))
        .with_option(FILL_OPACITY.id, Value::from(1.0));
    let under = |cover: Shape| document(None, vec![typed("Texte", 100.0, 100.0), cover]);

    assert_eq!(under(outline).visible_typed_texts(), vec!["Texte"]);
    assert!(under(filled).visible_typed_texts().is_empty());
}

#[test]
fn a_text_outside_the_crop_is_not_given() {
    let crop = Crop {
        x: 0,
        y: 0,
        width: 300,
        height: 300,
    };
    let document = document(
        Some(crop),
        vec![typed("Dedans", 50.0, 50.0), typed("Dehors", 600.0, 50.0)],
    );

    assert_eq!(document.visible_typed_texts(), vec!["Dedans"]);
}

#[test]
fn a_typed_text_replaces_what_was_read_of_it() {
    for (read, typed, expected) in [
        (
            "Coucou comment ¢a vas",
            "Coucou comment ça vas ?",
            "Coucou comment ça vas ?",
        ),
        (
            "Coucou comment\n¢a vas",
            "Coucou comment ça vas ?",
            "Coucou comment ça vas ?",
        ),
        (
            "Coucou comment\nca vas",
            "Coucou comment ça vas ?",
            "Coucou comment ça vas ?",
        ),
        ("Grande fete", "GRANDE FÊTE", "GRANDE FÊTE"),
        (
            "Affiche\nLundi matin",
            "Lundi\nmatin",
            "Lundi\nmatin\nAffiche",
        ),
        (
            "Coucou comment ¢a vas\nart",
            "Coucou comment ça vas ?",
            "Coucou comment ça vas ?\nart",
        ),
        ("", "Lundi", "Lundi"),
    ] {
        assert_eq!(with_typed_texts(read, &[typed]), expected, "{read}");
    }
    assert_eq!(with_typed_texts("Lundi\n\nmardi", &[]), "Lundi\n\nmardi");
}

#[test]
fn the_words_of_the_image_that_look_like_a_typed_text_are_kept() {
    for (read, typed) in [
        ("Facture 2024", "Facture 2025"),
        ("art", "partir"),
        ("chat", "chats"),
        ("Bonjour Marie", "Bonjour"),
        ("art", "Coucou comment ça vas ?"),
    ] {
        assert_eq!(with_typed_texts(read, &[typed]), format!("{typed}\n{read}"));
    }
}
