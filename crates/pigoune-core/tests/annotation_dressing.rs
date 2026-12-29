use pigoune_core::annotations::{
    AnnotationDocument, Background, CanvasFormat, CaptureFrame, Color, Companion, CompanionFormat,
    Crop, DressedFrame, Dressing, EditSession, LARGEST_CORNERS, LARGEST_MARGIN, STRONGEST_SHADOW,
    Value,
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
    let text = r#"{"dressing":{"background":{"kind":"transparent"},"corners":16,"margin":8,"mirror":"below","shadow":55},"objects":[],"version":1}"#;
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
        assert_eq!(frame.width, width + frame.left * 2);
        assert_eq!(frame.height, height + frame.top * 2);
        assert_eq!(frame.left, frame.top);
        frame.left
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
    let edges = dressing.edge_shares(1000.0, 800.0);
    assert!((edges.left - 100.0 / 1200.0).abs() < 1e-9);
    assert!((edges.right - 100.0 / 1200.0).abs() < 1e-9);
    assert!((edges.top - 0.1).abs() < 1e-9);
    assert!((edges.bottom - 0.1).abs() < 1e-9);
}

#[test]
fn a_format_only_adds_room_around_the_capture_and_keeps_it_centered() {
    let sizes = |format, width, height| {
        let frame = Dressing::new(gradient(), 10, 0, 0)
            .with_format(format)
            .frame(width, height);
        assert!(frame.left * 2 + width <= frame.width);
        assert!(frame.top * 2 + height <= frame.height);
        assert!(frame.width - frame.left * 2 - width <= 1);
        assert!(frame.height - frame.top * 2 - height <= 1);
        (frame.width, frame.height)
    };
    assert_eq!(sizes(CanvasFormat::Auto, 1000, 800), (1200, 1000));
    assert_eq!(sizes(CanvasFormat::Square, 1000, 800), (1200, 1200));
    assert_eq!(sizes(CanvasFormat::Square, 800, 1000), (1200, 1200));
    assert_eq!(sizes(CanvasFormat::Wide, 1000, 800), (1778, 1000));
    assert_eq!(sizes(CanvasFormat::Banner, 1000, 800), (2500, 1000));
    assert_eq!(sizes(CanvasFormat::Banner, 5000, 300), (5120, 2048));
}

#[test]
fn a_format_never_asks_for_a_picture_too_large_to_be_drawn() {
    for format in CanvasFormat::ALL {
        for (width, height) in [(8000, 8000), (300, 8000), (8000, 300), (4000, 8000)] {
            let dressing = Dressing::new(gradient(), LARGEST_MARGIN, 0, 0);
            let alone = dressing.frame(width, height);
            let frame = dressing.with_format(format).frame(width, height);
            let area = |frame: DressedFrame| u64::from(frame.width) * u64::from(frame.height);
            assert!(area(frame) <= area(alone).max(128_100_000), "{format:?}");
            assert!(frame.width <= 30_000 && frame.height <= 30_000);
        }
        let _ = Dressing::new(gradient(), 5, 5, 5)
            .with_format(format)
            .frame(0, 0);
        let _ = Dressing::new(gradient(), 5, 5, 5)
            .with_format(format)
            .frame(u32::MAX, u32::MAX);
    }
}

#[test]
fn a_frame_adds_its_bar_above_the_capture_and_both_stay_centered() {
    for frame in [CaptureFrame::Window, CaptureFrame::Browser] {
        let framed = Dressing::new(gradient(), 10, 16, 0).with_frame(frame);
        let placed = framed.frame(1000, 800);
        assert_eq!((placed.width, placed.height), (1200, 1050));
        assert_eq!((placed.left, placed.top, placed.bar), (100, 150, 50));
        let edges = framed.edge_shares(1000.0, 800.0);
        assert!((edges.top - 150.0 / 1050.0).abs() < 1e-9);
        assert!((edges.bottom - 100.0 / 1050.0).abs() < 1e-9);
        let square = framed.with_format(CanvasFormat::Square).frame(1000, 800);
        assert_eq!((square.width, square.height, square.top), (1200, 1200, 225));
    }
    let alone = Dressing::new(gradient(), 10, 16, 0).frame(1000, 800);
    assert_eq!((alone.top, alone.bar), (100, 0));
}

#[test]
fn the_corners_of_a_frame_never_reach_the_capture() {
    for (width, height) in [(1000, 800), (300, 8000), (8000, 300), (3, 3)] {
        let placed = Dressing::new(gradient(), 8, LARGEST_CORNERS, 0)
            .with_frame(CaptureFrame::Window)
            .frame(width, height);
        assert!(placed.radius <= f64::from(placed.bar.max(1)) || placed.bar == 0);
        assert!(placed.radius <= f64::from(width) / 2.0);
    }
}

#[test]
fn the_frame_is_written_only_when_it_was_chosen() {
    let document = dressed(Dressing::new(gradient(), 8, 16, 55));
    assert!(!document.to_json().expect("written").contains("frame"));
    for frame in CaptureFrame::ALL {
        let document = dressed(Dressing::new(gradient(), 8, 16, 55).with_frame(frame));
        let text = document.to_json().expect("written");
        assert_eq!(AnnotationDocument::from_json(&text), Ok(document));
    }
}

#[test]
fn the_format_is_written_only_when_it_was_chosen() {
    let document = dressed(Dressing::new(gradient(), 8, 16, 55));
    assert!(!document.to_json().expect("written").contains("format"));
    for format in CanvasFormat::ALL {
        let document = dressed(Dressing::new(gradient(), 8, 16, 55).with_format(format));
        let text = document.to_json().expect("written");
        assert_eq!(AnnotationDocument::from_json(&text), Ok(document));
    }
}

#[test]
fn a_picture_background_names_its_reduced_copy_even_when_hidden() {
    let file = Companion::of(b"pixels", CompanionFormat::Jpeg);
    let tint = Color {
        r: 10,
        g: 20,
        b: 30,
        a: 255,
    };
    let dressing = Dressing::new(Background::Picture { file, tint }, 8, 16, 55);
    let document = dressed(dressing.with_hidden(true));
    assert_eq!(document.companions(), [file]);
    let text = document.to_json().expect("written");
    assert!(text.contains(&file.file_name()));
    assert_eq!(AnnotationDocument::from_json(&text), Ok(document));
    let blurred = dressed(Dressing::new(Background::Blur, 8, 16, 55));
    assert!(blurred.companions().is_empty());
    let text = blurred.to_json().expect("written");
    assert_eq!(AnnotationDocument::from_json(&text), Ok(blurred));
}

#[test]
fn a_background_that_points_outside_the_folder_of_the_image_is_never_followed() {
    let text = r#"{"dressing":{"background":{"kind":"picture","file":"../../library.db","tint":{"r":0,"g":0,"b":0,"a":255}},"margin":8,"corners":16,"shadow":55},"objects":[],"version":1}"#;
    let document = AnnotationDocument::from_json(text).expect("read");
    assert_eq!(document.dressing, None);
    assert!(document.companions().is_empty());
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
