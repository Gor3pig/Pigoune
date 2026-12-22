use pigoune_core::annotations::{
    AnnotationDocument, AnnotationObject, BUBBLE, Crop, FILL, FILL_OPACITY, Geometry, Options, PEN,
    Point, RECTANGLE, Rect, SPOTLIGHT, Shape, TEXT, Value,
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
            typed(" Livraison \n lundi ", 100.0, 500.0),
            typed("", 5.0, 5.0),
            bubble,
        ],
    );

    assert_eq!(
        document.visible_typed_texts(1200, 800),
        vec!["Livraison \n lundi", "Bonjour"]
    );
}

#[test]
fn a_hidden_layer_gives_no_text() {
    let mut document = document(None, vec![typed("Secret", 100.0, 100.0)]);
    document.objects[0].state.hidden = true;

    assert!(document.visible_typed_texts(1200, 800).is_empty());
}

#[test]
fn a_text_under_a_mask_is_not_given_but_one_above_is() {
    for kind in ["blur", "pixelate"] {
        let mask = || region(kind, Options::new());
        let under = document(None, vec![typed("Secret", 100.0, 100.0), mask()]);
        let above = document(None, vec![mask(), typed("Public", 100.0, 100.0)]);
        let elsewhere = document(None, vec![typed("Public", 500.0, 500.0), mask()]);

        assert!(under.visible_typed_texts(1200, 800).is_empty(), "{kind}");
        assert_eq!(
            above.visible_typed_texts(1200, 800),
            vec!["Public"],
            "{kind}"
        );
        assert_eq!(
            elsewhere.visible_typed_texts(1200, 800),
            vec!["Public"],
            "{kind}"
        );
    }
}

#[test]
fn only_an_opaque_filled_shape_hides_the_text_below() {
    let outline = region("rectangle", Options::defaults(RECTANGLE.options));
    let filled = outline
        .with_option(FILL.id, Value::Bool(true))
        .with_option(FILL_OPACITY.id, Value::from(1.0));
    let under = |cover: Shape| document(None, vec![typed("Texte", 100.0, 100.0), cover]);

    assert_eq!(under(outline).visible_typed_texts(1200, 800), vec!["Texte"]);
    assert!(under(filled).visible_typed_texts(1200, 800).is_empty());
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

    assert_eq!(document.visible_typed_texts(1200, 800), vec!["Dedans"]);
}

#[test]
fn a_text_cut_by_the_crop_or_outside_the_image_is_not_given() {
    let crop = Crop {
        x: 0,
        y: 0,
        width: 200,
        height: 200,
    };
    let cut = document(Some(crop), vec![typed("login bob pass XK42", 10.0, 10.0)]);
    let away = document(None, vec![typed("Dehors", 1300.0, 50.0)]);

    assert!(cut.visible_typed_texts(1200, 800).is_empty());
    assert!(away.visible_typed_texts(1200, 800).is_empty());
}

#[test]
fn everything_opaque_drawn_above_hides_a_text() {
    let under = |cover: Shape| {
        document(None, vec![typed("Secret", 100.0, 100.0), cover])
            .visible_typed_texts(1200, 800)
            .contains(&"Secret")
    };
    let bubble = region("bubble", Options::defaults(BUBBLE.options));
    let glass = bubble.with_option("opacity", Value::from(0.5));
    let label = typed("Autre", 110.0, 100.0).with_option("background", Value::from("bubble"));
    let line = |width: f32| {
        Shape::new(
            "pen",
            Geometry::Polyline(vec![
                Point { x: 90.0, y: 120.0 },
                Point { x: 300.0, y: 120.0 },
            ]),
            Options::defaults(PEN.options),
        )
        .with_option("width", Value::from(width))
    };

    assert!(!under(bubble));
    assert!(under(glass));
    assert!(!under(label));
    assert!(!under(line(40.0)));
    assert!(under(line(4.0)));
}

#[test]
fn a_text_that_cannot_be_seen_is_not_given() {
    let clear = typed("Invisible", 100.0, 100.0).with_option("opacity", Value::from(0.0));
    let spotlight = Shape::new(
        "spotlight",
        Geometry::Box(Rect {
            x: 600.0,
            y: 600.0,
            width: 100.0,
            height: 100.0,
        }),
        Options::defaults(SPOTLIGHT.options),
    );
    let dark = spotlight.with_option("dimming", Value::from(1.0));
    let texts = |shapes: Vec<Shape>| document(None, shapes).visible_typed_texts(1200, 800).len();

    assert_eq!(texts(vec![clear]), 0);
    assert_eq!(texts(vec![typed("Ombre", 100.0, 100.0), dark]), 0);
    assert_eq!(texts(vec![typed("Ombre", 100.0, 100.0), spotlight]), 1);
}

#[test]
fn a_mask_on_the_end_of_a_wide_text_hides_it() {
    let wide = typed("MOT DE PASSE", 100.0, 100.0);
    let mask = Shape::new(
        "blur",
        Geometry::Box(Rect {
            x: 330.0,
            y: 90.0,
            width: 60.0,
            height: 60.0,
        }),
        Options::new(),
    );

    assert!(
        document(None, vec![wide, mask])
            .visible_typed_texts(1200, 800)
            .is_empty()
    );
}

#[test]
fn long_texts_are_compared_quickly() {
    let words = |shift: usize| {
        (0..500)
            .map(|index| format!("mot{}", (index * 7 + shift) % 90))
            .collect::<Vec<_>>()
    };
    let typed = words(0).join(" ");
    let read: Vec<String> = words(3).chunks(5).map(|line| line.join(" ")).collect();
    let started = std::time::Instant::now();

    let text = with_typed_texts(&read.join("\n"), &[&typed]);

    assert!(text.starts_with(&typed));
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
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
