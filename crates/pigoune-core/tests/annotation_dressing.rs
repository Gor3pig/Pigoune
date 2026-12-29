use pigoune_core::annotations::{
    AnnotationDocument, Background, Color, Crop, Dressing, EditSession, LARGEST_CORNERS,
    LARGEST_MARGIN, STRONGEST_SHADOW, Value,
};

const NAVY: Color = Color {
    r: 26,
    g: 63,
    b: 143,
    a: 255,
};
const SKY: Color = Color {
    r: 53,
    g: 132,
    b: 228,
    a: 255,
};

fn gradient() -> Background {
    Background::Gradient {
        start: SKY,
        end: NAVY,
    }
}

fn dressed(dressing: Dressing) -> AnnotationDocument {
    let mut document = AnnotationDocument::default();
    document.dressing = Some(dressing);
    document
}

fn json(document: &AnnotationDocument) -> Value {
    document
        .to_json()
        .expect("written")
        .parse()
        .expect("valid json")
}

#[test]
fn every_background_survives_being_written_and_read() {
    for background in [
        gradient(),
        Background::Color { color: NAVY },
        Background::Transparent,
    ] {
        let mut dressing = Dressing::new(background, 8, 16, 55);
        for hidden in [false, true] {
            dressing.hidden = hidden;
            let document = dressed(dressing.clone());
            let read = AnnotationDocument::from_json(&document.to_json().expect("written"))
                .expect("read back");
            assert_eq!(read, document);
            assert!(read.same_content_as(&document));
        }
    }
}

#[test]
fn a_document_without_a_dressing_is_written_as_before() {
    let text = AnnotationDocument::default().to_json().expect("written");
    assert_eq!(text, r#"{"objects":[],"version":1}"#);
    let read = AnnotationDocument::from_json(&text).expect("read");
    assert_eq!(read.dressing, None);
    assert!(read.is_blank());
}

#[test]
fn a_dressing_alone_makes_the_document_worth_keeping_even_hidden() {
    let mut dressing = Dressing::new(gradient(), 8, 16, 55);
    assert!(!dressed(dressing.clone()).is_blank());
    dressing.hidden = true;
    let document = dressed(dressing);
    assert!(!document.is_blank());
    assert_eq!(document.shown_dressing(), None);
    assert_eq!(document.final_size((1400, 868)), (1400, 868));
}

#[test]
fn a_dressing_from_a_later_version_is_kept_untouched_and_not_drawn() {
    let text = r#"{"dressing":{"background":{"kind":"hologram","depth":3},"margin":8,"corners":16,"shadow":55},"objects":[],"version":1}"#;
    let document = AnnotationDocument::from_json(text).expect("read");
    assert_eq!(document.dressing, None);
    assert_eq!(document.shown_dressing(), None);
    assert!(!document.is_blank());
    assert_eq!(json(&document), text.parse::<Value>().expect("json"));
}

#[test]
fn a_dressing_chosen_here_replaces_one_from_a_later_version() {
    let text = r#"{"dressing":{"background":{"kind":"hologram"}},"objects":[],"version":1}"#;
    let mut document = AnnotationDocument::from_json(text).expect("read");
    let dressing = Dressing::new(Background::Transparent, 5, 0, 0);
    document.dressing = Some(dressing.clone());
    let read = AnnotationDocument::from_json(&document.to_json().expect("written")).expect("read");
    assert_eq!(read.dressing, Some(dressing));
}

#[test]
fn unknown_details_of_a_dressing_are_kept() {
    let text = r#"{"dressing":{"background":{"kind":"transparent"},"corners":16,"frame":"window","margin":8,"shadow":55},"objects":[],"version":1}"#;
    let document = AnnotationDocument::from_json(text).expect("read");
    assert!(document.dressing.is_some());
    assert_eq!(json(&document), text.parse::<Value>().expect("json"));
}

#[test]
fn a_damaged_dressing_never_prevents_the_annotations_from_opening() {
    for dressing in [
        "null",
        "3",
        "[]",
        "{}",
        r#""text""#,
        r#"{"background":{"kind":"transparent"},"margin":-4,"corners":1,"shadow":1}"#,
        r#"{"background":{"kind":"transparent"},"margin":1e40,"corners":1,"shadow":1}"#,
        r#"{"background":{"kind":"color","color":{"r":900,"g":0,"b":0,"a":0}},"margin":1,"corners":1,"shadow":1}"#,
    ] {
        let text = format!(r#"{{"dressing":{dressing},"objects":[],"version":1}}"#);
        let document = AnnotationDocument::from_json(&text).expect("the document opens");
        assert_eq!(document.shown_dressing(), None, "{dressing}");
        assert_eq!(document.final_size((400, 300)), (400, 300), "{dressing}");
        document.to_json().expect("the document is written");
    }
}

#[test]
fn exaggerated_values_are_brought_back_within_limits() {
    let text = r#"{"dressing":{"background":{"kind":"transparent"},"margin":4000000000,"corners":4000000000,"shadow":4000000000},"objects":[],"version":1}"#;
    let document = AnnotationDocument::from_json(text).expect("read");
    let dressing = document.dressing.as_ref().expect("a dressing");
    assert_eq!(
        (dressing.margin, dressing.corners, dressing.shadow),
        (LARGEST_MARGIN, LARGEST_CORNERS, STRONGEST_SHADOW)
    );
    assert_eq!(document.final_size((1000, 1000)), (1400, 1400));
    let mut session = EditSession::new(AnnotationDocument::default());
    let mut exaggerated = dressing.clone();
    exaggerated.margin = u32::MAX;
    assert!(session.set_dressing(Some(exaggerated)));
    assert_eq!(
        session.dressing().expect("a dressing").margin,
        LARGEST_MARGIN
    );
}

#[test]
fn the_margin_follows_the_size_of_the_capture_without_swallowing_long_ones() {
    let dressing = Dressing::new(gradient(), 8, 16, 55);
    let size = |width, height| {
        let frame = dressing.frame(width, height);
        assert_eq!(frame.width, width + frame.margin * 2);
        assert_eq!(frame.height, height + frame.margin * 2);
        frame.margin
    };
    assert_eq!(size(1400, 868), 112);
    assert_eq!(size(868, 1400), 112);
    assert_eq!(size(1000, 1000), 80);
    assert_eq!(size(1920, 9600), 307);
    assert_eq!(size(9600, 300), 48);
    assert_eq!(size(1, 1), 0);
    let _ = dressing.frame(0, 0);
    let _ = dressing.frame(u32::MAX, u32::MAX);
}

#[test]
fn the_corners_never_exceed_half_of_the_shortest_side() {
    let dressing = Dressing::new(gradient(), 0, LARGEST_CORNERS, 0);
    for (width, height) in [(1400, 868), (10, 4000), (3, 3), (1, 1)] {
        let radius = dressing.frame(width, height).radius;
        assert!(radius <= f64::from(width.min(height)) / 2.0);
    }
    assert!(dressing.frame(1000, 1000).shadow.is_none());
}

#[test]
fn the_final_size_counts_the_crop_then_the_margin() {
    let mut document = dressed(Dressing::new(gradient(), 10, 0, 0));
    assert_eq!(document.final_size((1000, 800)), (1200, 1000));
    document.crop = Some(Crop {
        x: 50,
        y: 60,
        width: 400,
        height: 300,
    });
    assert_eq!(document.final_size((1000, 800)), (480, 380));
    document.dressing = None;
    assert_eq!(document.final_size((1000, 800)), (400, 300));
}

#[test]
fn the_share_of_the_margin_matches_the_frame() {
    let dressing = Dressing::new(gradient(), 10, 0, 0);
    let (across, down) = dressing.margin_shares(1000.0, 800.0);
    assert!((across - 100.0 / 1200.0).abs() < 1e-9);
    assert!((down - 0.1).abs() < 1e-9);
}

#[test]
fn a_dressing_is_undone_and_redone_like_any_other_change() {
    let mut session = EditSession::new(AnnotationDocument::default());
    let first = Dressing::new(gradient(), 8, 16, 55);
    let second = Dressing::new(Background::Transparent, 3, 0, 0);
    assert!(!session.set_dressing(None));
    assert!(!session.can_undo());
    assert!(session.set_dressing(Some(first.clone())));
    assert!(
        !session.set_dressing(Some(first.clone())),
        "nothing changed"
    );
    assert!(session.is_modified());
    session.mark_saved();
    assert!(session.set_dressing(Some(second.clone())));
    assert!(session.set_dressing(None));
    assert_eq!(session.dressing(), None);
    assert!(session.undo());
    assert_eq!(session.dressing(), Some(&second));
    assert!(session.undo());
    assert_eq!(session.dressing(), Some(&first));
    assert!(!session.is_modified());
    assert!(session.undo());
    assert_eq!(session.dressing(), None);
    assert!(!session.undo());
    for expected in [Some(&first), Some(&second), None] {
        assert!(session.redo());
        assert_eq!(session.dressing(), expected);
    }
    assert!(!session.redo());
}

#[test]
fn a_dressing_leaves_the_annotations_and_the_selection_alone() {
    let document = AnnotationDocument::from_json(
        r#"{"version":1,"objects":[{"id":4,"kind":"unknown-tool","detail":1}]}"#,
    )
    .expect("read");
    let objects = document.objects.clone();
    let mut session = EditSession::new(document);
    let selected = session.selected();
    assert!(session.set_dressing(Some(Dressing::new(gradient(), 8, 16, 55))));
    assert_eq!(session.document().objects, objects);
    assert_eq!(session.selected(), selected);
    assert!(session.undo());
    assert_eq!(session.document().objects, objects);
}

#[test]
fn a_whole_slider_gesture_on_a_dressing_is_undone_at_once() {
    let mut session = EditSession::new(AnnotationDocument::default());
    let first = Dressing::new(gradient(), 8, 16, 55);
    session.set_dressing(Some(first.clone()));
    session.mark_saved();
    session.begin_option_series();
    for margin in 9..=14 {
        assert!(session.set_dressing(Some(Dressing::new(gradient(), margin, 16, 55))));
    }
    session.end_option_series();
    assert!(session.is_modified());
    assert!(session.undo());
    assert_eq!(session.dressing(), Some(&first));
    assert!(!session.is_modified());
    assert!(session.redo());
    assert_eq!(session.dressing().map(|dressing| dressing.margin), Some(14));
}

#[test]
fn a_slider_brought_back_to_its_start_leaves_no_change() {
    let mut session = EditSession::new(AnnotationDocument::default());
    let first = Dressing::new(gradient(), 8, 16, 55);
    session.set_dressing(Some(first.clone()));
    session.mark_saved();
    session.begin_option_series();
    session.set_dressing(Some(Dressing::new(gradient(), 12, 16, 55)));
    session.set_dressing(Some(first));
    session.end_option_series();
    assert!(!session.is_modified());
    assert!(session.undo());
    assert_eq!(session.dressing(), None, "only the first change is left");
}

#[test]
fn separate_gestures_on_a_dressing_stay_separate_changes() {
    let mut session = EditSession::new(AnnotationDocument::default());
    session.set_dressing(Some(Dressing::new(gradient(), 8, 16, 55)));
    for margin in [10, 12] {
        session.begin_option_series();
        session.set_dressing(Some(Dressing::new(gradient(), margin, 16, 55)));
        session.end_option_series();
    }
    assert!(session.undo());
    assert_eq!(session.dressing().map(|dressing| dressing.margin), Some(10));
    assert!(session.undo());
    assert_eq!(session.dressing().map(|dressing| dressing.margin), Some(8));
}
