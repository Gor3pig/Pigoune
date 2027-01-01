use adw::prelude::*;
use gtk::glib::translate::IntoGlib;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};
use pigoune_core::annotations::{
    AnnotationDocument, Background, CanvasFormat, CaptureFrame, CaptureLayout, Crop, Dressing,
    DressingStyle, Geometry, Options, Rect, Shape, definition, matched_gradients,
};
use pigoune_core::{AssetId, Rgb};

use super::{PictureUse, PigouneEditor};
use crate::backdrop_panel::{BackdropChange, BackdropEvent, BackdropPanel, COLORS};
use crate::backdrop_styles::StyleEvent;
use crate::editor_tool::EditorTool;
use crate::layers_panel::{BackdropState, LayerAction};
use crate::zoom_view::PointerEvent;

const WIDTH: i32 = 200;
const HEIGHT: i32 = 120;

fn picture([red, green, blue]: [u8; 3]) -> gdk::Texture {
    let pixels = [red, green, blue, 255].repeat(usize::try_from(WIDTH * HEIGHT).expect("small"));
    gdk::MemoryTexture::new(
        WIDTH,
        HEIGHT,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from_owned(pixels),
        usize::try_from(WIDTH * 4).expect("small"),
    )
    .upcast()
}

fn asset() -> AssetId {
    AssetId::parse("00000000-0000-7000-8000-00000000000b").expect("id")
}

fn editor_with(document: AnnotationDocument) -> PigouneEditor {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let editor: PigouneEditor = glib::Object::new();
    editor.open_item(asset(), &picture([46, 160, 67]), document);
    editor
}

fn editor() -> PigouneEditor {
    editor_with(AnnotationDocument::default())
}

fn dressing(editor: &PigouneEditor) -> Option<Dressing> {
    editor.imp().drawing.borrow().session.dressing().cloned()
}

fn tool(editor: &PigouneEditor) -> EditorTool {
    editor.imp().active_tool.get()
}

fn sliders(editor: &PigouneEditor) -> [gtk::Scale; 3] {
    let panel = editor.imp().backdrop_panel.borrow();
    panel.as_ref().expect("a panel").sliders()
}

fn swatches(editor: &PigouneEditor) -> (Vec<gtk::ToggleButton>, Vec<gtk::ToggleButton>) {
    let panel = editor.imp().backdrop_panel.borrow();
    panel.as_ref().expect("a panel").swatches()
}

fn choose_family(editor: &PigouneEditor, name: &str) {
    let families = {
        let panel = editor.imp().backdrop_panel.borrow();
        panel.as_ref().expect("a panel").families().clone()
    };
    families.set_active_name(Some(name));
}

pub fn every_backdrop_test() {
    the_wheel_never_changes_a_slider();
    only_the_chosen_frame_has_a_check();
    tab_leaves_the_menu_of_frames();
    an_image_opens_without_a_backdrop_and_the_tool_adds_one();
    a_slider_changes_the_backdrop_and_one_undo_takes_the_gesture_back();
    a_background_is_chosen_by_family_then_by_swatch();
    the_last_settings_serve_the_next_image();
    looking_at_the_settings_never_changes_the_image();
    the_layer_opens_hides_and_shows_the_backdrop();
    the_backdrop_surrounds_the_crop_and_leaves_it_while_cropping();
    a_point_of_the_view_stays_on_the_same_pixel();
    a_click_on_an_annotation_leaves_the_backdrop_settings();
    removing_undoing_and_escaping_leave_the_tool();
    a_format_and_the_blur_are_chosen_in_the_panel();
    a_frame_chosen_in_the_panel_makes_room_for_its_bar();
    a_layout_asks_for_a_second_capture_then_shows_it();
    a_style_or_a_surprise_changes_everything_at_once_and_one_undo_takes_it_back();
    a_kept_style_is_offered_again_until_it_is_deleted();
    a_style_can_keep_its_background_whatever_the_image();
    a_fan_stays_open_while_annotating_and_lies_flat_to_crop();
    a_text_is_typed_straight_over_a_fan();
    every_frame_is_offered_and_can_be_undone();
    the_last_chosen_picture_wins_even_when_an_earlier_one_is_slower();
    saving_waits_for_a_picture_being_prepared();
    a_slider_left_without_a_word_does_not_swallow_the_next_change();
    nothing_is_selected_after_undoing_in_the_backdrop_tool();
    the_tool_shows_a_hidden_backdrop_again_even_when_it_is_already_open();
    an_annotation_is_dragged_over_the_second_capture_of_a_fan();
    the_image_family_asks_for_a_picture_then_offers_it_again();
    a_picture_leaves_with_its_image_and_is_handed_over_to_be_saved();
    a_background_chosen_during_a_preparation_stays();
    a_picture_that_arrives_during_a_slider_gesture_is_its_own_step();
    no_picture_stays_in_memory_once_the_editor_is_closed();
    a_copy_made_from_the_backdrop_tool_leaves_it();
}

fn panel_does<Outcome>(
    editor: &PigouneEditor,
    work: impl FnOnce(&BackdropPanel) -> Outcome,
) -> Outcome {
    let panel = editor.imp().backdrop_panel.borrow();
    work(panel.as_ref().expect("a panel"))
}

fn choose_frame(editor: &PigouneEditor, frame: CaptureFrame) {
    let tile = panel_does(editor, |panel| panel.frames().tile_of(frame));
    tile.set_active(true);
}

fn settle() {
    let context = glib::MainContext::default();
    while context.pending() {
        context.iteration(false);
    }
}

fn settle_for(duration_ms: u64) {
    let started = std::time::Instant::now();
    while started.elapsed() < std::time::Duration::from_millis(duration_ms) {
        settle();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

async fn use_a_picture(editor: &PigouneEditor, color: [u8; 3], usage: PictureUse) -> bool {
    let expected = editor.expect_picture(usage);
    let is_used = editor.use_picture(&picture(color), &expected).await;
    editor.picture_settled();
    is_used
}

fn give_a_picture(editor: &PigouneEditor, color: [u8; 3]) -> Background {
    let given =
        glib::MainContext::default().block_on(use_a_picture(editor, color, PictureUse::Background));
    assert!(given, "the picture is readable");
    dressing(editor).expect("a backdrop").background
}

fn a_format_and_the_blur_are_chosen_in_the_panel() {
    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    let formats = panel_does(&editor, |panel| panel.formats().clone());
    formats.set_active_name(Some("square"));
    assert_eq!(
        dressing(&editor).map(|dressing| dressing.format),
        Some(CanvasFormat::Square)
    );
    assert!(panel_does(&editor, BackdropPanel::final_size).contains("232 × 232"));
    let framing = editor.imp().zoom_view.framing().expect("a frame");
    assert!((framing.canvas.y + 56.0).abs() < 0.01, "{framing:?}");
    choose_family(&editor, "blur");
    assert_eq!(
        dressing(&editor).map(|dressing| dressing.background),
        Some(Background::Blur)
    );
    assert!(editor.undo());
    assert!(editor.undo());
    assert_eq!(formats.active_name().as_deref(), Some("auto"));
}

fn a_frame_chosen_in_the_panel_makes_room_for_its_bar() {
    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    let before = editor.imp().zoom_view.framing().expect("a frame");
    choose_frame(&editor, CaptureFrame::Browser);
    assert_eq!(
        dressing(&editor).map(|dressing| dressing.frame),
        Some(CaptureFrame::Browser)
    );
    let after = editor.imp().zoom_view.framing().expect("a frame");
    assert!(after.around.top > 1.0, "{after:?}");
    assert_eq!(after.shown, before.shown, "the capture itself stays put");
    assert!((after.canvas.height - before.canvas.height - after.around.top).abs() < 0.01);
    assert!((before.canvas.y - after.canvas.y - after.around.top).abs() < 0.01);
    assert!(editor.undo());
    assert_eq!(
        panel_does(&editor, |panel| panel.frames().shown()),
        crate::frame_menu::name_of(CaptureFrame::None)
    );
    assert_eq!(editor.imp().zoom_view.framing(), Some(before));
}

fn give_a_second_capture(editor: &PigouneEditor, layout: CaptureLayout) {
    let given = glib::MainContext::default().block_on(use_a_picture(
        editor,
        [200, 30, 30],
        PictureUse::Second(layout),
    ));
    assert!(given, "the second capture is readable");
}

fn a_layout_asks_for_a_second_capture_then_shows_it() {
    let editor = editor();
    let asked = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let heard = asked.clone();
    editor.connect_picture_wanted(move |usage| heard.borrow_mut().push(usage));
    editor.choose_tool(EditorTool::Backdrop);
    let layouts = panel_does(&editor, |panel| panel.layouts().clone());
    let change = panel_does(&editor, |panel| panel.change_second().clone());
    assert!(!change.get_visible());
    layouts.set_active_name(Some("side"));
    settle();
    let side = PictureUse::Second(CaptureLayout::Side);
    assert_eq!(*asked.borrow(), [side]);
    assert_eq!(layouts.active_name().as_deref(), Some("one"));
    give_a_second_capture(&editor, CaptureLayout::Side);
    assert_eq!(layouts.active_name().as_deref(), Some("side"));
    assert!(change.get_visible());
    assert!(panel_does(&editor, BackdropPanel::final_size).contains("444 × 152"));
    change.emit_clicked();
    settle();
    assert_eq!(*asked.borrow(), [side, side]);
    layouts.set_active_name(Some("one"));
    assert!(panel_does(&editor, BackdropPanel::final_size).contains("232 × 152"));
    layouts.set_active_name(Some("fan"));
    settle();
    assert_eq!(asked.borrow().len(), 2, "the second capture is still known");
    let stored = {
        let imp = editor.imp();
        let drawing = imp.drawing.borrow();
        imp.companions
            .borrow()
            .to_store(drawing.session.document())
            .len()
    };
    assert_eq!(stored, 1, "the copy is handed over to be saved");
    assert!(editor.undo() && editor.undo() && editor.undo());
    assert_eq!(dressing(&editor).and_then(|dressing| dressing.second), None);
}

fn a_style_or_a_surprise_changes_everything_at_once_and_one_undo_takes_it_back() {
    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    let before = dressing(&editor);
    let styles = panel_does(&editor, |panel| panel.styles().buttons());
    assert_eq!(styles.len(), 4, "three styles and a way to keep one");
    styles[1].emit_clicked();
    let tutorial = dressing(&editor).expect("a backdrop");
    assert_eq!(tutorial.frame, CaptureFrame::Browser);
    assert_eq!(tutorial.format, CanvasFormat::Wide);
    assert_eq!(
        panel_does(&editor, |panel| panel.frames().shown()),
        crate::frame_menu::name_of(CaptureFrame::Browser)
    );
    assert!(editor.undo());
    assert_eq!(dressing(&editor), before);
    for _ in 0..20 {
        let before = dressing(&editor);
        editor.backdrop_event(BackdropEvent::SurpriseWanted);
        let surprised = dressing(&editor);
        assert_ne!(surprised, before);
        assert!(editor.undo());
        assert_eq!(dressing(&editor), before);
        assert!(editor.redo());
    }
}

fn a_kept_style_is_offered_again_until_it_is_deleted() {
    let settings = crate::settings::load_in_memory();
    let editor = editor();
    editor.bind_settings(&settings);
    editor.choose_tool(EditorTool::Backdrop);
    choose_frame(&editor, CaptureFrame::Window);
    let kept = dressing(&editor);
    editor.keep_style("My blog", false);
    let offered = || panel_does(&editor, |panel| panel.styles().buttons());
    assert_eq!(offered().len(), 5);
    offered()[0].emit_clicked();
    assert_ne!(dressing(&editor), kept);
    let next = self::editor();
    next.bind_settings(&settings);
    next.choose_tool(EditorTool::Backdrop);
    let mine = panel_does(&next, |panel| panel.styles().buttons());
    assert_eq!(mine.len(), 5, "the style is offered for every image");
    mine[3].emit_clicked();
    assert_eq!(dressing(&next), kept);
    assert_eq!(
        panel_does(&next, |panel| panel.styles().removals()).len(),
        1
    );
    next.change_styles(|styles| styles.forget("My blog"));
    assert_eq!(panel_does(&next, |panel| panel.styles().buttons()).len(), 4);
}

fn a_style_can_keep_its_background_whatever_the_image() {
    let settings = crate::settings::load_in_memory();
    let colored = |editor: &PigouneEditor, color| {
        let gradients = matched_gradients(&[color]);
        editor.imp().matched_gradients.replace(Some(gradients));
    };
    let editor = editor();
    colored(&editor, Rgb::new(46, 160, 67));
    editor.bind_settings(&settings);
    editor.choose_tool(EditorTool::Backdrop);
    let green = dressing(&editor).expect("a backdrop").background;
    editor.keep_style("Follows", false);
    editor.keep_style("Stays", true);
    let next: PigouneEditor = glib::Object::new();
    next.open_item(
        asset(),
        &picture([224, 27, 36]),
        AnnotationDocument::default(),
    );
    colored(&next, Rgb::new(224, 27, 36));
    next.bind_settings(&settings);
    next.choose_tool(EditorTool::Backdrop);
    let mine = panel_does(&next, |panel| panel.styles().buttons());
    assert_eq!(mine.len(), 6);
    let chosen: Vec<bool> = mine[3..5]
        .iter()
        .map(|style| {
            style.emit_clicked();
            dressing(&next).expect("a backdrop").background == green
        })
        .collect();
    assert_eq!(chosen.iter().filter(|stays| **stays).count(), 1);
}

fn a_fan_stays_open_while_annotating_and_lies_flat_to_crop() {
    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    give_a_second_capture(&editor, CaptureLayout::Fan);
    let fanned = editor.imp().zoom_view.framing().expect("a frame");
    assert!(fanned.tilt < -1.0);
    for tool in EditorTool::ALL {
        if matches!(tool, EditorTool::Picture | EditorTool::Crop) {
            continue;
        }
        editor.choose_tool(tool);
        assert_eq!(
            editor.imp().zoom_view.framing(),
            Some(fanned),
            "{tool:?} closes the fan"
        );
    }
    editor.choose_tool(EditorTool::Crop);
    assert_eq!(editor.imp().zoom_view.framing(), None, "flat to crop");
    editor.choose_tool(EditorTool::Select);
    assert_eq!(editor.imp().zoom_view.framing(), Some(fanned));
}

fn a_text_is_typed_straight_over_a_fan() {
    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    give_a_second_capture(&editor, CaptureLayout::Fan);
    let window = gtk::Window::builder()
        .default_width(1200)
        .default_height(800)
        .child(&editor)
        .build();
    window.present();
    settle_for(300);
    editor.choose_tool(EditorTool::Text);
    let at = crate::zoom_math::Point { x: 160.0, y: 40.0 };
    editor.handle_pointer(PointerEvent::Press(at));
    editor.handle_pointer(PointerEvent::Release(at));
    let imp = editor.imp();
    let canvas = imp.canvas_overlay.get();
    canvas.snapshot_child(&imp.zoom_view.get(), &gtk::Snapshot::new());
    settle();
    canvas.allocate(canvas.width(), canvas.height(), -1, None);
    let field = imp.text_view.get();
    assert!(field.is_visible());
    let view = &imp.zoom_view;
    let seen = |x: f32, y: f32| {
        let point = field
            .compute_point(&view.get(), &gtk::graphene::Point::new(x, y))
            .expect("the same window");
        view.view_to_image(f64::from(point.x()), f64::from(point.y()))
    };
    let (start, end) = (seen(4.0, 2.0), seen(104.0, 2.0));
    assert!(
        (start.x - at.x).hypot(start.y - at.y) * view.zoom() < 1.5,
        "the text starts at {start:?} instead of {at:?}"
    );
    assert!(
        (end.y - start.y).abs() * view.zoom() < 0.5,
        "the line of the text leans: {start:?} {end:?}"
    );
    window.destroy();
}

fn the_wheel_never_changes_a_slider() {
    for slider in sliders(&editor()) {
        let wheels = slider
            .observe_controllers()
            .iter::<glib::Object>()
            .flatten()
            .filter(|controller| {
                controller
                    .downcast_ref::<gtk::EventControllerScroll>()
                    .is_some()
            })
            .count();
        assert_eq!(wheels, 0);
    }
}

fn has_a_check(widget: &gtk::Widget) -> bool {
    if widget.has_css_class("frame-check") {
        return widget.get_visible();
    }
    std::iter::successors(widget.first_child(), gtk::prelude::WidgetExt::next_sibling)
        .any(|child| has_a_check(&child))
}

fn only_the_chosen_frame_has_a_check() {
    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    for chosen in [
        CaptureFrame::Phone,
        CaptureFrame::None,
        CaptureFrame::Window,
    ] {
        choose_frame(&editor, chosen);
        for frame in CaptureFrame::ALL {
            let tile = panel_does(&editor, |panel| panel.frames().tile_of(frame));
            assert_eq!(has_a_check(tile.upcast_ref()), frame == chosen, "{frame:?}");
        }
    }
}

fn tab_leaves_the_menu_of_frames() {
    let editor = editor();
    let window = gtk::Window::builder().child(&editor).build();
    window.present();
    editor.choose_tool(EditorTool::Backdrop);
    let button = panel_does(&editor, |panel| panel.frames().button());
    let popover = button.popover().expect("a menu");
    for (key, stays) in [(gdk::Key::ISO_Left_Tab, true), (gdk::Key::Tab, false)] {
        button.popup();
        assert!(popover.get_visible());
        let keys = popover
            .observe_controllers()
            .iter::<glib::Object>()
            .flatten()
            .find_map(|controller| controller.downcast::<gtk::EventControllerKey>().ok())
            .expect("the keys of the menu");
        let nothing = gdk::ModifierType::empty();
        let is_taken =
            keys.emit_by_name::<bool>("key-pressed", &[&key.into_glib(), &0_u32, &nothing]);
        assert!(is_taken);
        assert!(!popover.get_visible(), "{key:?} closes the menu");
        let focus = gtk::prelude::GtkWindowExt::focus(&window).expect("a focus");
        assert_eq!(focus.is_ancestor(&button), stays, "{key:?}: {focus:?}");
    }
    window.destroy();
}

fn every_frame_is_offered_and_can_be_undone() {
    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    let mut names = std::collections::HashSet::new();
    for frame in CaptureFrame::ALL {
        let before = dressing(&editor);
        choose_frame(&editor, frame);
        assert_eq!(
            dressing(&editor).map(|dressing| dressing.frame),
            Some(frame)
        );
        assert!(names.insert(panel_does(&editor, |panel| panel.frames().shown())));
        let corners = panel_does(&editor, |panel| panel.sliders()[1].is_sensitive());
        assert_eq!(corners, frame.follows_the_corners(), "{frame:?}");
        if frame != CaptureFrame::None {
            assert!(editor.undo());
            assert_eq!(dressing(&editor), before);
            assert!(editor.redo());
        }
    }
}

fn the_last_chosen_picture_wins_even_when_an_earlier_one_is_slower() {
    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    let context = glib::MainContext::default();
    let slow = editor.expect_picture(PictureUse::Background);
    let quick = editor.expect_picture(PictureUse::Background);
    assert!(context.block_on(editor.use_picture(&picture([10, 200, 10]), &quick)));
    editor.picture_settled();
    let wanted = dressing(&editor);
    assert!(context.block_on(editor.use_picture(&picture([200, 10, 10]), &slow)));
    editor.picture_settled();
    assert_eq!(dressing(&editor), wanted);

    give_a_second_capture(&editor, CaptureLayout::Side);
    let another = editor.expect_picture(PictureUse::Second(CaptureLayout::Side));
    editor.backdrop_event(BackdropEvent::Changed(BackdropChange::Layout(
        CaptureLayout::Fan,
    )));
    assert!(context.block_on(editor.use_picture(&picture([1, 2, 200]), &another)));
    editor.picture_settled();
    assert_eq!(
        dressing(&editor).map(|dressing| dressing.layout),
        Some(CaptureLayout::Fan),
        "the layout chosen meanwhile stays"
    );
}

fn saving_waits_for_a_picture_being_prepared() {
    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    let saved = std::rc::Rc::new(std::cell::RefCell::new(None));
    let kept = saved.clone();
    editor.connect_save(move |capture| {
        kept.replace(Some((capture.document.clone(), capture.pictures.len())));
        true
    });
    let expected = editor.expect_picture(PictureUse::Background);
    assert!(panel_does(&editor, BackdropPanel::is_busy));
    let saving = editor.clone();
    glib::spawn_future_local(async move { saving.request_save().await });
    let context = glib::MainContext::default();
    let started = std::time::Instant::now();
    while started.elapsed() < std::time::Duration::from_millis(120) {
        context.iteration(false);
    }
    assert!(saved.borrow().is_none(), "the picture is not there yet");
    assert!(context.block_on(editor.use_picture(&picture([10, 200, 10]), &expected)));
    editor.picture_settled();
    assert!(!panel_does(&editor, BackdropPanel::is_busy));
    while saved.borrow().is_none() && started.elapsed() < std::time::Duration::from_secs(10) {
        context.iteration(false);
    }
    let (document, pictures) = saved.take().expect("saved");
    assert_eq!(pictures, 1);
    assert_eq!(document.companions().len(), 1);
}

fn a_slider_left_without_a_word_does_not_swallow_the_next_change() {
    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    editor.backdrop_event(BackdropEvent::SeriesBegin);
    editor.backdrop_event(BackdropEvent::Changed(BackdropChange::Shadow(10)));
    editor.backdrop_event(BackdropEvent::Changed(BackdropChange::Shadow(20)));
    let after_the_slider = dressing(&editor);
    editor.backdrop_event(BackdropEvent::Changed(BackdropChange::Frame(
        CaptureFrame::Window,
    )));
    editor.backdrop_event(BackdropEvent::Changed(BackdropChange::Format(
        CanvasFormat::Square,
    )));
    assert!(editor.undo() && editor.undo());
    assert_eq!(dressing(&editor), after_the_slider);
    assert!(editor.undo());
    assert_eq!(dressing(&editor).map(|dressing| dressing.shadow), Some(55));
}

fn a_background_chosen_during_a_preparation_stays() {
    let context = glib::MainContext::default();
    let choices = [
        BackdropEvent::Changed(BackdropChange::Background(Background::Blur)),
        BackdropEvent::SurpriseWanted,
        BackdropEvent::Style(StyleEvent::Chosen(DressingStyle::Tutorial)),
    ];
    for choice in choices {
        let editor = editor();
        editor.choose_tool(EditorTool::Backdrop);
        let slow = editor.expect_picture(PictureUse::Background);
        editor.backdrop_event(choice);
        let wanted = dressing(&editor);
        assert!(context.block_on(editor.use_picture(&picture([200, 10, 10]), &slow)));
        editor.picture_settled();
        assert_eq!(dressing(&editor), wanted);
    }

    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    let background = editor.expect_picture(PictureUse::Background);
    let second = editor.expect_picture(PictureUse::Second(CaptureLayout::Side));
    editor.backdrop_event(BackdropEvent::Removed);
    editor.choose_tool(EditorTool::Backdrop);
    let wanted = dressing(&editor);
    for late in [&background, &second] {
        assert!(context.block_on(editor.use_picture(&picture([200, 10, 10]), late)));
        editor.picture_settled();
    }
    assert_eq!(dressing(&editor), wanted);

    let background = editor.expect_picture(PictureUse::Background);
    editor.backdrop_event(BackdropEvent::Changed(BackdropChange::Margin(3)));
    editor.backdrop_event(BackdropEvent::Changed(BackdropChange::Frame(
        CaptureFrame::Phone,
    )));
    assert!(context.block_on(editor.use_picture(&picture([200, 10, 10]), &background)));
    editor.picture_settled();
    let shown = dressing(&editor).expect("a backdrop");
    assert!(shown.background_companion().is_some(), "still expected");
    assert_eq!((shown.margin, shown.frame), (3, CaptureFrame::Phone));
}

fn a_picture_that_arrives_during_a_slider_gesture_is_its_own_step() {
    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    let expected = editor.expect_picture(PictureUse::Background);
    editor.backdrop_event(BackdropEvent::SeriesBegin);
    for margin in [12, 14] {
        editor.backdrop_event(BackdropEvent::Changed(BackdropChange::Margin(margin)));
    }
    let context = glib::MainContext::default();
    assert!(context.block_on(editor.use_picture(&picture([200, 10, 10]), &expected)));
    editor.picture_settled();
    let arrived = dressing(&editor);
    for margin in [16, 18, 20] {
        editor.backdrop_event(BackdropEvent::Changed(BackdropChange::Margin(margin)));
    }
    editor.backdrop_event(BackdropEvent::SeriesEnd);
    assert!(editor.undo());
    assert_eq!(dressing(&editor), arrived, "the rest of the gesture");
    assert!(editor.undo());
    let before = dressing(&editor).expect("a backdrop");
    assert_eq!(before.margin, 14, "the picture alone");
    assert_eq!(before.background_companion(), None);
    assert!(editor.undo());
    assert_eq!(dressing(&editor).map(|dressing| dressing.margin), Some(8));
}

fn no_picture_stays_in_memory_once_the_editor_is_closed() {
    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    give_a_picture(&editor, [10, 20, 200]);
    assert_eq!(panel_does(&editor, BackdropPanel::pictures).len(), 1);
    editor.close();
    assert_eq!(panel_does(&editor, BackdropPanel::pictures).len(), 0);
}

fn a_copy_made_from_the_backdrop_tool_leaves_it() {
    let editor = editor();
    let area = Rect {
        x: 50.0,
        y: 30.0,
        width: 60.0,
        height: 40.0,
    };
    let kind = definition("rectangle").expect("a tool");
    let shape = Shape::new(
        "rectangle",
        Geometry::Box(area),
        Options::defaults(kind.options),
    );
    editor.imp().drawing.borrow_mut().session.add(shape);
    editor.after_edit();
    let original = editor.imp().drawing.borrow().session.document().objects[0].id;
    editor.choose_tool(EditorTool::Backdrop);
    editor.layer_action(LayerAction::Duplicate(original));
    assert_eq!(tool(&editor), EditorTool::Select);
    assert!(editor.imp().drawing.borrow().session.selected().is_some());
}

fn nothing_is_selected_after_undoing_in_the_backdrop_tool() {
    let mut document = AnnotationDocument::default();
    document.dressing = Some(Dressing::new(Background::Transparent, 5, 5, 5));
    let editor = editor_with(document);
    let area = Rect {
        x: 50.0,
        y: 30.0,
        width: 60.0,
        height: 40.0,
    };
    let kind = definition("rectangle").expect("a tool");
    let shape = Shape::new(
        "rectangle",
        Geometry::Box(area),
        Options::defaults(kind.options),
    );
    editor.imp().drawing.borrow_mut().session.add(shape);
    editor.after_edit();
    editor.choose_tool(EditorTool::Backdrop);
    assert!(editor.undo() && editor.redo());
    assert_eq!(tool(&editor), EditorTool::Backdrop);
    assert_eq!(editor.imp().drawing.borrow().session.selected(), None);
}

fn the_tool_shows_a_hidden_backdrop_again_even_when_it_is_already_open() {
    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    editor.hide_backdrop(true);
    assert_eq!(editor.backdrop_state(), BackdropState::Hidden);
    editor.choose_tool(EditorTool::Backdrop);
    assert_eq!(editor.backdrop_state(), BackdropState::Shown);
}

fn an_annotation_is_dragged_over_the_second_capture_of_a_fan() {
    let editor = editor();
    let area = Rect {
        x: 150.0,
        y: 80.0,
        width: 40.0,
        height: 30.0,
    };
    let kind = definition("spotlight").expect("a tool");
    let shape = Shape::new(
        "spotlight",
        Geometry::Box(area),
        Options::defaults(kind.options),
    );
    let id = editor.imp().drawing.borrow_mut().session.add(shape);
    editor.after_edit();
    editor.choose_tool(EditorTool::Backdrop);
    give_a_second_capture(&editor, CaptureLayout::Fan);
    let fanned = editor.imp().zoom_view.framing();
    let area = {
        let drawing = editor.imp().drawing.borrow();
        let shape = drawing.session.shape_of(id).expect("kept");
        pigoune_core::annotations::shape_bounds(shape).expect("a place")
    };
    let inside = crate::zoom_math::Point {
        x: f64::from(area.x + 20.0),
        y: f64::from(area.y + 15.0),
    };
    let away = crate::zoom_math::Point { x: 260.0, y: 40.0 };
    assert!(editor.handle_pointer(PointerEvent::Press(inside)));
    editor.handle_pointer(PointerEvent::Drag(away));
    editor.handle_pointer(PointerEvent::Release(away));
    assert_eq!(tool(&editor), EditorTool::Select);
    assert_eq!(editor.imp().zoom_view.framing(), fanned);
    let drawing = editor.imp().drawing.borrow();
    assert_eq!(drawing.session.selected(), Some(id));
    let moved = drawing.session.shape_of(id).expect("kept").geometry.clone();
    let Geometry::Box(moved) = moved else {
        panic!("another kind of place: {moved:?}");
    };
    assert!((moved.x - 240.0).abs() < 8.0, "{moved:?}");
    assert!((moved.y - 25.0).abs() < 8.0, "{moved:?}");
}

fn the_image_family_asks_for_a_picture_then_offers_it_again() {
    let editor = editor();
    let asked = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = asked.clone();
    editor.connect_picture_wanted(move |_| counted.set(counted.get() + 1));
    editor.choose_tool(EditorTool::Backdrop);
    let before = dressing(&editor);
    choose_family(&editor, "picture");
    settle();
    assert_eq!(asked.get(), 1);
    assert_eq!(
        dressing(&editor),
        before,
        "nothing changes without a picture"
    );
    let families = panel_does(&editor, |panel| panel.families().clone());
    assert_eq!(families.active_name().as_deref(), Some("matched"));

    let first = give_a_picture(&editor, [200, 30, 30]);
    assert_eq!(families.active_name().as_deref(), Some("picture"));
    let second = give_a_picture(&editor, [30, 30, 200]);
    assert_ne!(first, second);
    let offered = panel_does(&editor, BackdropPanel::pictures);
    assert_eq!(offered.len(), 2);
    assert!(offered[0].is_active(), "the last one comes first");
    offered[1].set_active(true);
    assert_eq!(dressing(&editor).map(|now| now.background), Some(first));
    choose_family(&editor, "color");
    choose_family(&editor, "picture");
    settle();
    assert_eq!(asked.get(), 1, "a known picture is used at once");
    assert!(matches!(
        dressing(&editor).expect("a backdrop").background,
        Background::Picture { .. }
    ));
    panel_does(&editor, BackdropPanel::choose_picture).emit_clicked();
    settle();
    assert_eq!(asked.get(), 2);
}

fn a_picture_leaves_with_its_image_and_is_handed_over_to_be_saved() {
    let editor = editor();
    let settings = crate::settings::load_in_memory();
    editor.bind_settings(&settings);
    editor.choose_tool(EditorTool::Backdrop);
    let unused = give_a_picture(&editor, [200, 30, 30]);
    let used = give_a_picture(&editor, [30, 30, 200]);
    let to_store = {
        let imp = editor.imp();
        let drawing = imp.drawing.borrow();
        imp.companions.borrow().to_store(drawing.session.document())
    };
    assert_eq!(to_store.len(), 1, "only the picture in use is kept");
    assert!(to_store[0].companion.describes(&to_store[0].content));
    assert!(matches!(used, Background::Picture { file, .. } if file == to_store[0].companion));
    assert!(matches!(unused, Background::Picture { file, .. } if file != to_store[0].companion));

    editor.open_item(
        asset(),
        &picture([224, 27, 36]),
        AnnotationDocument::default(),
    );
    editor.choose_tool(EditorTool::Backdrop);
    assert!(matches!(
        dressing(&editor).expect("a backdrop").background,
        Background::Gradient { .. }
    ));
    assert!(panel_does(&editor, BackdropPanel::pictures).is_empty());
}

fn an_image_opens_without_a_backdrop_and_the_tool_adds_one() {
    let editor = editor();
    assert_eq!(dressing(&editor), None);
    assert!(editor.imp().zoom_view.framing().is_none());
    assert!(!editor.needs_saving());

    editor.choose_tool(EditorTool::Backdrop);

    let added = dressing(&editor).expect("a backdrop");
    assert_eq!((added.margin, added.corners, added.shadow), (8, 16, 55));
    assert!(matches!(added.background, Background::Gradient { .. }));
    assert!(editor.needs_saving());
    let framing = editor.imp().zoom_view.framing().expect("a frame");
    assert!((framing.canvas.x + 16.0).abs() < 0.01, "{framing:?}");
    assert!((framing.canvas.width - 232.0).abs() < 0.01, "{framing:?}");
    let panel = editor.imp().backdrop_panel.borrow();
    let panel = panel.as_ref().expect("a panel");
    assert!(panel.widget().is_visible());
    assert!(panel.final_size().contains("232 × 152"));
    assert!(!editor.imp().style_group.is_visible());
}

fn a_slider_changes_the_backdrop_and_one_undo_takes_the_gesture_back() {
    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    let before = dressing(&editor);
    let [margin, corners, shadow] = sliders(&editor);

    editor.backdrop_event(BackdropEvent::SeriesBegin);
    for value in 9..=15 {
        margin.set_value(f64::from(value));
    }
    editor.backdrop_event(BackdropEvent::SeriesEnd);
    assert_eq!(dressing(&editor).map(|dressing| dressing.margin), Some(15));
    assert!(editor.undo());
    assert_eq!(dressing(&editor), before);
    assert!((margin.value() - 8.0).abs() < 0.01, "the slider follows");

    corners.set_value(40.0);
    shadow.set_value(0.0);
    let changed = dressing(&editor).expect("a backdrop");
    assert_eq!(
        (changed.margin, changed.corners, changed.shadow),
        (8, 40, 0)
    );
}

fn a_background_is_chosen_by_family_then_by_swatch() {
    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    let gradient = dressing(&editor).expect("a backdrop").background;
    let (gradients, colors) = swatches(&editor);
    assert!(gradients[0].is_active());

    choose_family(&editor, "color");
    assert_eq!(dressing(&editor).expect("one").background, COLORS[0]);
    assert!(colors[0].is_active() && !gradients[0].is_active());
    colors[5].set_active(true);
    assert_eq!(
        dressing(&editor).expect("one").background,
        Background::Transparent
    );
    assert!(editor.undo() && editor.undo());
    assert_eq!(dressing(&editor).expect("one").background, gradient);
    assert!(gradients[0].is_active(), "the swatch follows the history");
    gradients[3].set_active(true);
    assert_ne!(dressing(&editor).expect("one").background, gradient);
}

fn the_last_settings_serve_the_next_image() {
    let editor = editor();
    let settings = crate::settings::load_in_memory();
    editor.bind_settings(&settings);
    editor.choose_tool(EditorTool::Backdrop);
    sliders(&editor)[0].set_value(13.0);
    choose_family(&editor, "color");
    swatches(&editor).1[2].set_active(true);
    let last = dressing(&editor);
    editor.close();
    assert_eq!(tool(&editor), EditorTool::Backdrop);

    editor.open_item(
        asset(),
        &picture([224, 27, 36]),
        AnnotationDocument::default(),
    );
    assert_eq!(tool(&editor), EditorTool::Select);
    assert_eq!(dressing(&editor), None, "an image opens without a backdrop");
    editor.choose_tool(EditorTool::Backdrop);
    assert_eq!(dressing(&editor), last);

    let another = self::editor();
    another.bind_settings(&settings);
    another.choose_tool(EditorTool::Backdrop);
    assert_eq!(
        dressing(&another),
        last,
        "the settings outlive the application"
    );
    settings
        .set_string(crate::settings::EDITOR_BACKDROP, "damaged")
        .expect("written");
    let damaged = self::editor();
    damaged.bind_settings(&settings);
    damaged.choose_tool(EditorTool::Backdrop);
    assert_eq!(dressing(&damaged).map(|dressing| dressing.margin), Some(8));
}

fn looking_at_the_settings_never_changes_the_image() {
    let mut document = AnnotationDocument::default();
    document.dressing = Some(Dressing::new(
        Background::Color {
            color: pigoune_core::annotations::Color {
                r: 1,
                g: 2,
                b: 3,
                a: 255,
            },
        },
        3,
        7,
        11,
    ));
    let editor = editor_with(document.clone());
    for _ in 0..3 {
        editor.choose_tool(EditorTool::Backdrop);
        editor.choose_tool(EditorTool::Select);
    }
    assert_eq!(dressing(&editor), document.dressing);
    assert!(!editor.needs_saving());
    let (gradients, colors) = swatches(&editor);
    assert!(
        gradients
            .iter()
            .chain(&colors)
            .all(|swatch| !swatch.is_active()),
        "a color that is not offered selects no swatch"
    );
}

fn the_layer_opens_hides_and_shows_the_backdrop() {
    let editor = editor();
    assert_eq!(editor.layers_view().backdrop, BackdropState::Absent);
    editor.layer_action(LayerAction::SetBackdropHidden(true));
    assert!(!editor.needs_saving(), "there is nothing to hide");

    editor.layer_action(LayerAction::OpenBackdrop);
    assert_eq!(tool(&editor), EditorTool::Backdrop);
    assert_eq!(editor.layers_view().backdrop, BackdropState::Shown);
    editor.layer_action(LayerAction::SetBackdropHidden(true));
    assert_eq!(editor.layers_view().backdrop, BackdropState::Hidden);
    assert!(editor.imp().zoom_view.framing().is_none());
    sliders(&editor)[1].set_value(33.0);
    assert_eq!(
        editor.layers_view().backdrop,
        BackdropState::Shown,
        "a changed setting is seen at once"
    );
    editor.layer_action(LayerAction::SetBackdropHidden(true));
    editor.choose_tool(EditorTool::Select);
    editor.choose_tool(EditorTool::Backdrop);
    assert_eq!(editor.layers_view().backdrop, BackdropState::Shown);
    assert_eq!(dressing(&editor).map(|dressing| dressing.corners), Some(33));
}

fn the_backdrop_surrounds_the_crop_and_leaves_it_while_cropping() {
    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    let view = editor.imp().zoom_view.get();
    editor
        .imp()
        .drawing
        .borrow_mut()
        .session
        .set_crop(Some(Crop {
            x: 20,
            y: 10,
            width: 100,
            height: 100,
        }));
    editor.after_edit();
    let framing = view.framing().expect("a frame");
    assert!((framing.shown.x - 20.0).abs() < 0.01 && (framing.shown.width - 100.0).abs() < 0.01);
    assert!((framing.canvas.x - 12.0).abs() < 0.01 && (framing.canvas.width - 116.0).abs() < 0.01);

    editor.choose_tool(EditorTool::Crop);
    assert!(
        view.framing().is_none(),
        "the whole image is shown to crop it"
    );
    editor.choose_tool(EditorTool::Select);
    assert_eq!(view.framing(), Some(framing));
}

fn a_point_of_the_view_stays_on_the_same_pixel() {
    let editor = editor();
    let view = editor.imp().zoom_view.get();
    editor.choose_tool(EditorTool::Backdrop);
    for _ in 0..4 {
        view.zoom_in();
    }
    let (zoom, pixel) = (view.zoom(), view.view_to_image(0.0, 0.0));
    sliders(&editor)[0].set_value(20.0);
    let after = view.view_to_image(0.0, 0.0);
    assert!((view.zoom() - zoom).abs() < 0.001, "the zoom is kept");
    assert!(
        (after.x - pixel.x).abs() < 0.01 && (after.y - pixel.y).abs() < 0.01,
        "{pixel:?} became {after:?}"
    );
}

fn a_click_on_an_annotation_leaves_the_backdrop_settings() {
    let editor = editor();
    let shape = Shape::new(
        "rectangle",
        Geometry::Box(Rect {
            x: 50.0,
            y: 30.0,
            width: 60.0,
            height: 40.0,
        }),
        Options::defaults(definition("rectangle").expect("tool").options),
    );
    let id = editor.imp().drawing.borrow_mut().session.add(shape);
    editor.choose_tool(EditorTool::Backdrop);
    let at = |x: f64, y: f64| PointerEvent::Press(crate::zoom_math::Point { x, y });

    assert!(
        !editor.handle_pointer(at(-5.0, -5.0)),
        "the margin only pans"
    );
    assert_eq!(tool(&editor), EditorTool::Backdrop);
    assert!(editor.handle_pointer(at(50.0, 50.0)));
    assert_eq!(tool(&editor), EditorTool::Select);
    assert_eq!(editor.imp().drawing.borrow().session.selected(), Some(id));
}

fn removing_undoing_and_escaping_leave_the_tool() {
    let editor = editor();
    editor.choose_tool(EditorTool::Backdrop);
    editor.backdrop_event(BackdropEvent::Removed);
    assert_eq!(
        (dressing(&editor), tool(&editor)),
        (None, EditorTool::Select)
    );
    assert!(editor.undo());
    assert!(dressing(&editor).is_some(), "a removal can be undone");

    editor.choose_tool(EditorTool::Backdrop);
    assert!(editor.undo());
    assert_eq!(
        (dressing(&editor), tool(&editor)),
        (None, EditorTool::Select)
    );
    assert!(editor.redo());
    assert!(dressing(&editor).is_some());
    let (icon, letter) = (
        EditorTool::Backdrop.icon_name(),
        EditorTool::Backdrop.shortcut(),
    );
    assert_eq!((icon, letter), ("selection-background-symbolic", 'd'));
}
