use adw::prelude::*;
use gtk::glib::translate::IntoGlib;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene};
use pigoune_core::AssetId;
use pigoune_core::annotations::{
    AnnotationDocument, Background, CaptureFrame, CaptureLayout, Color, DressingMemory, Geometry,
    Options, RECTANGLE, Rect, Shape, estimated_text_extent, rotated_bounds, rotation_of,
    shape_bounds,
};

use super::{PictureUse, PigouneEditor};
use crate::backdrop_panel::{BackdropChange, BackdropEvent};
use crate::editor_tool::EditorTool;
use crate::zoom_math::Point;
use crate::zoom_view::PointerEvent;

const WIDTH: i32 = 400;
const HEIGHT: i32 = 300;
const GREEN: [u8; 4] = [46, 160, 67, 255];
const RED: [u8; 4] = [200, 30, 30, 255];
const NAVY: Color = Color {
    r: 20,
    g: 40,
    b: 160,
    a: 255,
};
const NONE: gdk::ModifierType = gdk::ModifierType::empty();
const LAYOUTS: [CaptureLayout; 3] = CaptureLayout::ALL;

pub fn every_final_image_test() {
    every_tool_works_everywhere_on_the_final_image();
    the_editor_shows_what_is_exported();
    a_blurred_background_is_the_same_in_the_editor();
    guides_cross_the_whole_final_image();
    the_crop_tool_shows_the_first_capture_alone();
    the_picker_reads_the_margin_and_the_second_capture();
    a_copy_is_pasted_beside_its_original_over_the_second_capture();
    a_placed_picture_arrives_in_the_middle_of_the_final_image();
    a_picture_that_arrives_leaves_the_typed_text_and_the_crop_alone();
    an_undone_look_is_not_offered_to_the_next_image();
    the_pointer_shows_that_an_annotation_can_be_moved();
    a_menu_keeps_its_keys_for_itself();
    the_canvas_never_moves_under_a_pressed_annotation();
    copying_waits_for_a_picture_being_prepared();
    copying_keeps_the_crop_being_drawn();
    the_picker_never_gives_an_invisible_color();
}

fn picture(color: [u8; 4]) -> gdk::Texture {
    let count = usize::try_from(WIDTH * HEIGHT).expect("small");
    gdk::MemoryTexture::new(
        WIDTH,
        HEIGHT,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from_owned(color.repeat(count)),
        usize::try_from(WIDTH * 4).expect("small"),
    )
    .upcast()
}

fn settle(duration_ms: u64) {
    let started = std::time::Instant::now();
    while started.elapsed() < std::time::Duration::from_millis(duration_ms) {
        glib::MainContext::default().iteration(false);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn shown() -> (gtk::Window, PigouneEditor) {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let editor: PigouneEditor = glib::Object::new();
    let window = gtk::Window::builder()
        .default_width(1200)
        .default_height(800)
        .child(&editor)
        .build();
    let id = AssetId::parse("00000000-0000-7000-8000-00000000000e").expect("id");
    editor.open_item(id, &picture(GREEN), AnnotationDocument::default());
    window.present();
    settle(200);
    (window, editor)
}

fn give(editor: &PigouneEditor, color: [u8; 4], usage: PictureUse) {
    let expected = editor.expect_picture(usage);
    let picture = picture(color);
    let used = editor.use_picture(&picture, &expected);
    assert!(glib::MainContext::default().block_on(used));
    editor.picture_settled();
}

fn change(editor: &PigouneEditor, change: BackdropChange) {
    editor.backdrop_event(BackdropEvent::Changed(change));
}

fn dressed_in(layout: CaptureLayout) -> (gtk::Window, PigouneEditor) {
    let (window, editor) = shown();
    editor.choose_tool(EditorTool::Backdrop);
    give(&editor, RED, PictureUse::Second(CaptureLayout::Side));
    let color = Background::Color { color: NAVY };
    change(&editor, BackdropChange::Background(color));
    change(&editor, BackdropChange::Margin(20));
    change(&editor, BackdropChange::Layout(layout));
    editor.choose_tool(EditorTool::Select);
    (window, editor)
}

fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn drag(editor: &PigouneEditor, from: Point, to: Point) {
    let middle = at(f64::midpoint(from.x, to.x), f64::midpoint(from.y, to.y));
    editor.handle_pointer(PointerEvent::Press(from));
    editor.handle_pointer(PointerEvent::Drag(middle));
    editor.handle_pointer(PointerEvent::Drag(to));
    editor.handle_pointer(PointerEvent::Release(to));
}

fn document(editor: &PigouneEditor) -> AnnotationDocument {
    editor.imp().drawing.borrow().session.document().clone()
}

fn last_shape(editor: &PigouneEditor) -> Shape {
    let document = document(editor);
    let last = document.objects.last().expect("an annotation");
    last.shape().expect("a known one").clone()
}

fn bounds(shape: &Shape) -> Rect {
    rotated_bounds(shape, Some(estimated_text_extent(shape)))
        .or_else(|| shape_bounds(shape))
        .expect("a place")
}

fn middle(shape: &Shape) -> (f32, f32) {
    let bounds = bounds(shape);
    (
        bounds.x + bounds.width / 2.0,
        bounds.y + bounds.height / 2.0,
    )
}

fn canvas(editor: &PigouneEditor) -> Rect {
    let canvas = editor.imp().drawing.borrow().session.canvas();
    canvas.expect("a canvas")
}

fn zones(editor: &PigouneEditor, layout: CaptureLayout) -> Vec<(&'static str, Point)> {
    let canvas = canvas(editor);
    let (left, top) = (f64::from(canvas.x), f64::from(canvas.y));
    let (right, bottom) = (
        left + f64::from(canvas.width),
        top + f64::from(canvas.height),
    );
    let mut zones = vec![
        ("first", at(80.0, 120.0)),
        ("margin", at(100.0, top + 4.0)),
        ("edge", at(-20.0, 200.0)),
    ];
    if layout != CaptureLayout::One {
        let across = right - (right - left) * 0.25;
        zones.push(("second", at(across, f64::midpoint(top, bottom) + 40.0)));
    }
    zones
}

fn create(editor: &PigouneEditor, tool: EditorTool, from: Point, to: Point) {
    editor.choose_tool(tool);
    if tool == EditorTool::Text {
        editor.handle_pointer(PointerEvent::Press(from));
        editor.handle_pointer(PointerEvent::Release(from));
        editor.imp().text_view.buffer().set_text("Words");
        editor.commit_text();
        return;
    }
    drag(editor, from, to);
    if editor.imp().text_edit.get().is_some() {
        editor.imp().text_view.buffer().set_text("Words");
        editor.commit_text();
    }
}

fn every_tool_works_everywhere_on_the_final_image() {
    for layout in LAYOUTS {
        let (window, editor) = dressed_in(layout);
        for tool in EditorTool::ALL.into_iter().filter(|tool| tool.creates()) {
            for (zone, from) in zones(&editor, layout) {
                let story = format!("{layout:?}, {tool:?}, {zone}");
                let to = at(from.x + 60.0, from.y + 36.0);
                a_tool_works_there(&editor, tool, (from, to), &story);
            }
        }
        window.destroy();
    }
}

fn a_tool_works_there(
    editor: &PigouneEditor,
    tool: EditorTool,
    (from, to): (Point, Point),
    story: &str,
) {
    let before = document(editor);
    create(editor, tool, from, to);
    assert_eq!(document(editor).objects.len(), 1, "{story}: one annotation");
    let drawn = last_shape(editor);
    assert!(rotation_of(&drawn).abs() < f32::EPSILON, "{story}: leans");
    let place = bounds(&drawn);
    let slack = 14.0;
    let is_here = f64::from(place.x) < to.x + slack
        && f64::from(place.x + place.width) > from.x - slack
        && f64::from(place.y) < to.y + slack
        && f64::from(place.y + place.height) > from.y - slack;
    assert!(
        is_here,
        "{story}: drawn from {from:?} but seen in {place:?}"
    );

    editor.choose_tool(EditorTool::Select);
    editor.imp().zoom_view.grab_focus();
    editor.handle_key(gdk::Key::a, gdk::ModifierType::CONTROL_MASK);
    let selected = editor.imp().drawing.borrow().session.selected();
    assert!(selected.is_some(), "{story}: cannot be selected");
    editor.handle_key(gdk::Key::Right, NONE);
    let nudged = middle(&last_shape(editor));
    let start = middle(&drawn);
    assert!(
        nudged.0 > start.0 + 0.5 && (nudged.1 - start.1).abs() < 0.01,
        "{story}: an arrow key moves it from {start:?} to {nudged:?}"
    );

    let placed = document(editor);
    let shown = placed.dressing.clone().expect("a backdrop");
    editor.choose_tool(EditorTool::Backdrop);
    for next in LAYOUTS.into_iter().chain([shown.layout]) {
        change(editor, BackdropChange::Layout(next));
        change(editor, BackdropChange::Frame(CaptureFrame::Browser));
        change(editor, BackdropChange::Frame(shown.frame));
    }
    let (now, then) = (last_shape(editor), placed.objects[0].shape().expect("one"));
    let (seen, expected) = (middle(&now), middle(then));
    assert!(
        (seen.0 - expected.0).abs() < 0.1 && (seen.1 - expected.1).abs() < 0.1,
        "{story}: {expected:?} became {seen:?}"
    );
    assert!((rotation_of(&now) - rotation_of(then)).abs() < 0.01);
    while editor.undo() && !document(editor).same_content_as(&placed) {}
    assert!(document(editor).same_content_as(&placed), "{story}: undone");

    editor.choose_tool(EditorTool::Select);
    editor.handle_key(gdk::Key::a, gdk::ModifierType::CONTROL_MASK);
    editor.handle_key(gdk::Key::Delete, NONE);
    assert!(
        document(editor).same_content_as(&before),
        "{story}: deleted"
    );
}

fn pixels_of(texture: &gdk::Texture) -> Vec<[u8; 4]> {
    let mut downloader = gdk::TextureDownloader::new(texture);
    downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (bytes, stride) = downloader.download_bytes();
    let width = usize::try_from(texture.width()).expect("small");
    let lines = bytes.chunks(stride);
    lines
        .flat_map(|line| line[..width * 4].as_chunks::<4>().0.to_vec())
        .collect()
}

fn seen_in_the_editor(editor: &PigouneEditor, size: (i32, i32)) -> gdk::Texture {
    let view = editor.imp().zoom_view.get();
    let canvas = canvas(editor);
    let start = view.view_to_image(0.0, 0.0);
    let zoom = view.zoom();
    assert!((zoom - 1.0).abs() < 0.001, "at its actual size: {zoom}");
    let (left, top) = (f64::from(canvas.x) - start.x, f64::from(canvas.y) - start.y);
    assert!(left >= 0.0 && top >= 0.0, "the whole image is in sight");
    let snapshot = gtk::Snapshot::new();
    let overlay = editor.imp().canvas_overlay.get();
    overlay.snapshot_child(&view, &snapshot);
    let place = graphene::Rect::new(
        super::point_to_f32(left),
        super::point_to_f32(top),
        super::point_to_f32(f64::from(size.0)),
        super::point_to_f32(f64::from(size.1)),
    );
    let renderer = view.native().and_then(|native| native.renderer());
    let node = snapshot.to_node().expect("a drawing");
    renderer
        .expect("a renderer")
        .render_texture(&node, Some(&place))
}

fn the_editor_shows_what_is_exported() {
    for layout in LAYOUTS {
        let (window, editor) = dressed_in(layout);
        let tools = EditorTool::ALL.into_iter().filter(|tool| tool.creates());
        for (n, tool) in (0_u8..).zip(tools) {
            for (_, from) in zones(&editor, layout) {
                let from = at(from.x + f64::from(n) * 6.0, from.y + f64::from(n % 5) * 9.0);
                create(&editor, tool, from, at(from.x + 60.0, from.y + 36.0));
            }
        }
        editor.choose_tool(EditorTool::Select);
        editor.imp().drawing.borrow_mut().session.select(None);
        editor.after_edit();
        show_at_its_size(&editor);
        let (far, count) = pixels_apart(&editor, 40);
        assert!(far * 1000 < count, "{layout:?}: {far} pixels differ");
        window.destroy();
    }
}

fn show_at_its_size(editor: &PigouneEditor) {
    let view = editor.imp().zoom_view.get();
    view.allocate(1400, 900, -1, None);
    view.show_actual_size();
}

fn pixels_apart(editor: &PigouneEditor, gap: u8) -> (usize, usize) {
    let exported = editor.final_texture().expect("an image");
    let size = (exported.width(), exported.height());
    let seen = pixels_of(&seen_in_the_editor(editor, size));
    let exported = pixels_of(&exported);
    assert_eq!(seen.len(), exported.len());
    let differs = |(one, other): &(&[u8; 4], &[u8; 4])| {
        one.iter().zip(*other).any(|(a, b)| a.abs_diff(*b) > gap)
    };
    let far = seen.iter().zip(&exported).filter(differs).count();
    (far, seen.len())
}

fn boxed(kind: &str, x: f32, y: f32, options: &[(&str, &str)]) -> Shape {
    let place = Rect {
        x,
        y,
        width: 80.0,
        height: 60.0,
    };
    let definition = pigoune_core::annotations::definition(kind).expect("known");
    let mut chosen = Options::defaults(definition.options);
    for (id, value) in options {
        chosen.set(id, (*value).into());
    }
    Shape::new(kind, Geometry::Box(place), chosen)
}

fn add(editor: &PigouneEditor, shape: Shape) {
    let mut drawing = editor.imp().drawing.borrow_mut();
    drawing.session.add(shape);
    drawing.session.select(None);
}

fn a_blurred_background_is_the_same_in_the_editor() {
    let (window, editor) = dressed_in(CaptureLayout::Fan);
    change(&editor, BackdropChange::Background(Background::Blur));
    let solid = [("cover", "solid")];
    add(&editor, boxed("pixelate", 300.0, 10.0, &solid));
    editor.after_edit();
    show_at_its_size(&editor);
    editor.renew_blur();
    let (far, count) = pixels_apart(&editor, 8);
    assert!(far * 100 < count, "{far} pixels differ");
    window.destroy();
}

fn pixel_at(editor: &PigouneEditor, x: f32, y: f32) -> [u8; 4] {
    let canvas = canvas(editor);
    let exported = editor.final_texture().expect("an image");
    let size = (exported.width(), exported.height());
    let steps = u16::try_from(size.0).expect("small");
    let place = |along: f32| {
        let step = (0..steps).find(|step| f32::from(*step) >= along);
        usize::from(step.expect("inside"))
    };
    let at = place(y - canvas.y) * usize::from(steps) + place(x - canvas.x);
    pixels_of(&seen_in_the_editor(editor, size))[at]
}

fn guides_cross_the_whole_final_image() {
    let (window, editor) = dressed_in(CaptureLayout::Side);
    let zones = zones(&editor, CaptureLayout::Side);
    let (_, second) = zones.last().expect("the second capture");
    let x = super::point_to_f32(second.x);
    add(&editor, boxed("rectangle", x, 40.0, &[]));
    add(&editor, boxed("rectangle", x + 100.0, 48.0, &[]));
    show_at_its_size(&editor);
    editor.choose_tool(EditorTool::Select);
    let edge = at(second.x + 140.0, 48.0);
    editor.handle_pointer(PointerEvent::Press(edge));
    editor.handle_pointer(PointerEvent::Drag(at(edge.x + 10.0, edge.y - 6.0)));
    let seen = pixel_at(&editor, x + 90.0, 40.0);
    let away = pixel_at(&editor, x + 90.0, 60.0);
    editor.handle_pointer(PointerEvent::Release(edge));
    assert_ne!(seen, away, "the guide is drawn over the second capture");
    window.destroy();
}

fn the_crop_tool_shows_the_first_capture_alone() {
    let (window, editor) = dressed_in(CaptureLayout::Side);
    let zones = zones(&editor, CaptureLayout::Side);
    let (_, second) = zones.last().expect("the second capture");
    add(&editor, boxed("rectangle", 20.0, 20.0, &[]));
    let x = super::point_to_f32(second.x);
    add(&editor, boxed("rectangle", x, 40.0, &[]));
    editor.choose_tool(EditorTool::Crop);
    let drawing = editor.imp().drawing.borrow();
    let shown = drawing.session.document_while_cropping();
    assert_eq!(shown.expect("a flat image").objects.len(), 1);
    drop(drawing);
    window.destroy();
}

fn color_at(editor: &PigouneEditor, place: Point) -> Option<[u8; 3]> {
    let color = editor.color_at(super::image_point(place))?;
    Some([color.r, color.g, color.b])
}

fn is_near(seen: Option<[u8; 3]>, [red, green, blue, _]: [u8; 4]) -> bool {
    seen.is_some_and(|seen| {
        let gaps = seen.iter().zip([red, green, blue]);
        gaps.into_iter().all(|(one, other)| one.abs_diff(other) < 3)
    })
}

fn the_picker_reads_the_margin_and_the_second_capture() {
    for layout in [CaptureLayout::Side, CaptureLayout::Fan] {
        let (window, editor) = dressed_in(layout);
        let zones = zones(&editor, layout);
        assert!(is_near(color_at(&editor, zones[0].1), GREEN), "{layout:?}");
        let navy = [NAVY.r, NAVY.g, NAVY.b, 255];
        assert!(is_near(color_at(&editor, zones[1].1), navy), "{layout:?}");
        assert!(is_near(color_at(&editor, zones[3].1), RED), "{layout:?}");
        assert_eq!(color_at(&editor, at(-4000.0, 10.0)), None);
        window.destroy();
    }
    let (window, editor) = shown();
    assert!(is_near(color_at(&editor, at(20.0, 20.0)), GREEN));
    assert_eq!(color_at(&editor, at(-5.0, 20.0)), None);
    window.destroy();
}

fn the_picker_never_gives_an_invisible_color() {
    let (window, editor) = dressed_in(CaptureLayout::Side);
    change(&editor, BackdropChange::Background(Background::Transparent));
    let canvas = canvas(&editor);
    let corner = at(f64::from(canvas.x) + 1.0, f64::from(canvas.y) + 1.0);
    assert_eq!(color_at(&editor, corner), None, "nothing to pick there");
    let image = editor.color_at(super::image_point(at(80.0, 120.0)));
    assert_eq!(image.map(|color| color.a), Some(255));
    window.destroy();
}

fn copying_keeps_the_crop_being_drawn() {
    let (window, editor) = shown();
    let expected = editor.expect_picture(PictureUse::Placed);
    editor.choose_tool(EditorTool::Crop);
    drag(&editor, at(100.0, 80.0), at(300.0, 220.0));
    editor
        .activate_action("editor.copy", None)
        .expect("an action");
    settle(200);
    let logo = picture(RED);
    let used = editor.use_picture(&logo, &expected);
    glib::MainContext::default().block_on(used);
    editor.picture_settled();
    settle(200);
    assert!(document(&editor).crop.is_some(), "the crop is kept");
    window.destroy();
}

fn a_copy_is_pasted_beside_its_original_over_the_second_capture() {
    let (window, editor) = dressed_in(CaptureLayout::Side);
    let from = zones(&editor, CaptureLayout::Side)[3].1;
    create(
        &editor,
        EditorTool::Rectangle,
        from,
        at(from.x + 60.0, from.y + 36.0),
    );
    editor.choose_tool(EditorTool::Select);
    editor.handle_key(gdk::Key::a, gdk::ModifierType::CONTROL_MASK);
    let original = middle(&last_shape(&editor));
    editor.handle_key(gdk::Key::c, gdk::ModifierType::CONTROL_MASK);
    editor.handle_key(gdk::Key::v, gdk::ModifierType::CONTROL_MASK);
    assert_eq!(document(&editor).objects.len(), 2);
    let copy = middle(&last_shape(&editor));
    assert!(
        (copy.0 - original.0).abs() < 60.0 && (copy.1 - original.1).abs() < 60.0,
        "{original:?} is copied at {copy:?}"
    );
    window.destroy();
}

fn a_placed_picture_arrives_in_the_middle_of_the_final_image() {
    let (window, editor) = dressed_in(CaptureLayout::Side);
    give(&editor, RED, PictureUse::Placed);
    let canvas = canvas(&editor);
    let seen = middle(&last_shape(&editor));
    assert!((seen.0 - (canvas.x + canvas.width / 2.0)).abs() < 1.0);
    assert!((seen.1 - (canvas.y + canvas.height / 2.0)).abs() < 1.0);
    window.destroy();
}

fn arrives_later(editor: &PigouneEditor, usage: PictureUse) -> std::rc::Rc<std::cell::Cell<bool>> {
    let arrived = std::rc::Rc::new(std::cell::Cell::new(false));
    let expected = editor.expect_picture(usage);
    glib::spawn_future_local(glib::clone!(
        #[strong]
        editor,
        #[strong]
        arrived,
        async move {
            editor.use_picture(&picture(RED), &expected).await;
            editor.picture_settled();
            arrived.set(true);
        }
    ));
    arrived
}

fn wait_until(is_done: impl Fn() -> bool, what: &str) {
    let started = std::time::Instant::now();
    while !is_done() {
        assert!(started.elapsed().as_secs() < 20, "{what}");
        settle(10);
    }
}

fn a_picture_that_arrives_leaves_the_typed_text_and_the_crop_alone() {
    let (window, editor) = shown();
    editor.choose_tool(EditorTool::Text);
    editor.handle_pointer(PointerEvent::Press(at(50.0, 50.0)));
    editor.handle_pointer(PointerEvent::Release(at(50.0, 50.0)));
    editor.imp().text_view.buffer().set_text("Half a sen");
    let arrived = arrives_later(&editor, PictureUse::Placed);
    settle(500);
    assert!(editor.imp().text_edit.get().is_some(), "still being typed");
    assert!(!arrived.get());
    editor.commit_text();
    wait_until(|| arrived.get(), "the picture comes once the text is done");
    assert_eq!(document(&editor).objects.len(), 2);

    editor.choose_tool(EditorTool::Crop);
    let arrived = arrives_later(&editor, PictureUse::Placed);
    settle(500);
    assert!(editor.is_cropping(), "the frame is still there");
    assert!(!arrived.get());
    editor.finish_cropping(false);
    wait_until(|| arrived.get(), "the picture comes once the crop is done");
    assert_eq!(document(&editor).objects.len(), 3);
    window.destroy();
}

fn an_undone_look_is_not_offered_to_the_next_image() {
    let settings = crate::settings::load_in_memory();
    let (window, editor) = shown();
    editor.bind_settings(&settings);
    editor.choose_tool(EditorTool::Backdrop);
    change(&editor, BackdropChange::Frame(CaptureFrame::Window));
    change(&editor, BackdropChange::Margin(37));
    let stored = || DressingMemory::from_text(&settings.string(crate::settings::EDITOR_BACKDROP));
    let tried = stored();
    assert!(editor.undo());
    let kept = stored();
    assert_ne!(kept, tried, "the undone margin is forgotten");
    assert!(editor.redo());
    assert_eq!(stored(), tried, "and known again once redone");
    window.destroy();
}

fn cursor(editor: &PigouneEditor) -> Option<String> {
    let view = editor.imp().zoom_view.get();
    view.imp().cursor_override.borrow().clone()
}

fn the_pointer_shows_that_an_annotation_can_be_moved() {
    let (window, editor) = shown();
    let place = Rect {
        x: 50.0,
        y: 50.0,
        width: 80.0,
        height: 60.0,
    };
    let mut options = Options::defaults(RECTANGLE.options);
    options.set("fill", true.into());
    let shape = Shape::new("rectangle", Geometry::Box(place), options);
    editor.imp().drawing.borrow_mut().session.add(shape);
    editor.choose_tool(EditorTool::Backdrop);
    editor.handle_pointer(PointerEvent::Hover(at(90.0, 80.0)));
    assert_eq!(cursor(&editor).as_deref(), Some("move"));
    editor.handle_pointer(PointerEvent::Hover(at(300.0, 200.0)));
    assert_eq!(cursor(&editor), None);
    window.destroy();
}

fn a_menu_keeps_its_keys_for_itself() {
    let (window, editor) = shown();
    editor.choose_tool(EditorTool::Backdrop);
    let button = {
        let panel = editor.imp().backdrop_panel.borrow();
        panel.as_ref().expect("a panel").frames().button()
    };
    button.popup();
    settle(100);
    for key in [gdk::Key::Escape, gdk::Key::r, gdk::Key::Delete] {
        assert_eq!(
            editor.handle_key(key, NONE).into_glib(),
            glib::Propagation::Proceed.into_glib(),
            "{key:?} is for the menu"
        );
        assert_eq!(editor.imp().active_tool.get(), EditorTool::Backdrop);
    }
    button.popdown();
    settle(100);
    editor.imp().zoom_view.grab_focus();
    editor.handle_key(gdk::Key::Escape, NONE);
    assert_eq!(editor.imp().active_tool.get(), EditorTool::Select);
    window.destroy();
}

fn the_canvas_never_moves_under_a_pressed_annotation() {
    let (window, editor) = shown();
    create(&editor, EditorTool::Blur, at(100.0, 80.0), at(200.0, 160.0));
    editor.set_compact(true);
    editor.choose_tool(EditorTool::Backdrop);
    editor.imp().bottom_sheet.set_open(true);
    settle(300);
    let imp = editor.imp();
    let room = 180;
    imp.zoom_view.set_margin_bottom(room);
    editor.handle_pointer(PointerEvent::Press(at(150.0, 120.0)));
    assert_eq!(imp.active_tool.get(), EditorTool::Select);
    assert_eq!(imp.zoom_view.margin_bottom(), room, "still the same canvas");
    settle(100);
    editor.handle_pointer(PointerEvent::Drag(at(170.0, 120.0)));
    assert_eq!(imp.zoom_view.margin_bottom(), room, "during the whole drag");
    editor.handle_pointer(PointerEvent::Release(at(170.0, 120.0)));
    assert_eq!(imp.zoom_view.margin_bottom(), 0, "then it takes the room");
    assert!(!imp.bottom_sheet.is_open(), "the sheet is out of the way");
    editor.choose_tool(EditorTool::Backdrop);
    editor.imp().bottom_sheet.set_open(true);
    settle(300);
    imp.zoom_view.set_margin_bottom(room);
    editor.handle_pointer(PointerEvent::Press(at(170.0, 120.0)));
    editor.choose_tool(EditorTool::Text);
    editor.handle_pointer(PointerEvent::Release(at(170.0, 120.0)));
    assert_eq!(imp.zoom_view.margin_bottom(), 0, "whatever the tool");
    window.destroy();
}

fn copying_waits_for_a_picture_being_prepared() {
    let (window, editor) = shown();
    editor.choose_tool(EditorTool::Backdrop);
    let told = std::rc::Rc::new(std::cell::Cell::new(false));
    editor.connect_notice(glib::clone!(
        #[strong]
        told,
        move |_| told.set(true)
    ));
    let expected = editor.expect_picture(PictureUse::Second(CaptureLayout::Side));
    editor
        .activate_action("editor.copy", None)
        .expect("an action");
    settle(300);
    assert!(!told.get(), "the second capture is not there yet");
    let picture = picture(RED);
    let used = editor.use_picture(&picture, &expected);
    assert!(glib::MainContext::default().block_on(used));
    editor.picture_settled();
    wait_until(|| told.get(), "copied once the capture is there");
    assert!(
        document(&editor)
            .dressing
            .is_some_and(|it| it.second.is_some())
    );
    window.destroy();
}
