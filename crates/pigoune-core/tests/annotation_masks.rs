use pigoune_core::annotations::{
    AnnotationDocument, AnnotationObject, Crop, EditSession, Geometry, Options, RECTANGLE, Rect,
    Shape,
};

fn region(kind: &str) -> Shape {
    Shape::new(
        kind,
        Geometry::Box(Rect {
            x: 10.0,
            y: 20.0,
            width: 100.0,
            height: 40.0,
        }),
        Options::new(),
    )
}

fn drawn() -> Shape {
    Shape::new(
        "rectangle",
        Geometry::Box(Rect {
            x: 0.0,
            y: 0.0,
            width: 5.0,
            height: 5.0,
        }),
        Options::defaults(RECTANGLE.options),
    )
}

#[test]
fn a_document_without_masks_hides_nothing() {
    let document = AnnotationDocument::new(None, vec![AnnotationObject::new(1, drawn())]);

    assert!(document.exposed_masks().is_empty());
}

#[test]
fn the_blur_and_the_pixelation_are_the_privacy_masks() {
    let document = AnnotationDocument::new(
        None,
        vec![
            AnnotationObject::new(1, region("blur")),
            AnnotationObject::new(2, drawn()),
            AnnotationObject::new(5, region("pixelate")),
        ],
    );

    assert_eq!(document.exposed_masks(), Vec::<u32>::new());
}

#[test]
fn only_a_hidden_privacy_mask_is_exposed() {
    let mut document = AnnotationDocument::new(
        None,
        vec![
            AnnotationObject::new(1, region("blur")),
            AnnotationObject::new(2, drawn()),
            AnnotationObject::new(5, region("pixelate")),
        ],
    );
    assert!(document.exposed_masks().is_empty());
    document.objects[0].state.hidden = true;
    document.objects[1].state.hidden = true;
    assert_eq!(document.exposed_masks(), vec![1]);
}

#[test]
fn only_the_masks_and_the_crop_are_kept_for_a_blurred_backdrop() {
    let mut document = AnnotationDocument::new(
        Some(Crop {
            x: 1,
            y: 2,
            width: 30,
            height: 40,
        }),
        vec![
            AnnotationObject::new(1, region("blur")),
            AnnotationObject::new(2, drawn()),
            AnnotationObject::new(5, region("pixelate")),
        ],
    );
    let masks = document.only_masks();
    let kept: Vec<u32> = masks.objects.iter().map(|object| object.id).collect();

    assert_eq!(kept, [1, 5]);
    assert_eq!(masks.crop, document.crop);
    assert!(masks.same_masks_as(&document));

    document.objects.remove(1);
    assert!(masks.same_masks_as(&document));
    document.objects[1].state.hidden = true;
    assert!(!masks.same_masks_as(&document));
}

fn solid() -> Shape {
    region("pixelate")
        .with_option("cover", "solid".into())
        .with_option("cell", 6.into())
}

#[test]
fn a_solid_cover_is_a_privacy_mask_like_the_others() {
    let mut object = AnnotationObject::new(1, solid());
    let shown = AnnotationDocument::new(None, vec![object.clone()]);
    assert!(shown.exposed_masks().is_empty());
    object.state.hidden = true;
    let hidden = AnnotationDocument::new(None, vec![object]);
    assert_eq!(hidden.exposed_masks(), [1]);
}

#[test]
fn an_older_version_that_draws_blocks_gets_the_largest_ones() {
    let cell = |session: &EditSession| {
        let shape = session.selected_shape().expect("a shape");
        assert_eq!(shape.covers_with_one_color(), shape.number("cell") > 79.0);
        shape.number("cell").round().to_string()
    };
    let mut session = EditSession::new(AnnotationDocument::default());
    session.add(solid());
    assert_eq!(cell(&session), "80", "drawn with a plain color");

    session.add(region("pixelate").with_option("cell", 6.into()));
    assert_eq!(cell(&session), "6");
    assert!(session.set_option_on_selected("cover", "solid".into()));
    assert_eq!(cell(&session), "80", "covered later");
    assert!(session.undo());
    assert_eq!(cell(&session), "6", "in one step");

    session.redo();
    let saved = session.document().to_json().expect("saved");
    let back = AnnotationDocument::from_json(&saved).expect("read");
    assert!(back.same_content_as(session.document()));
}
