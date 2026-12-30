use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};
use pigoune_core::AssetId;
use pigoune_core::annotations::{
    AnnotationDocument, Color, EditSession, Geometry, LayerMove, Options, Rect, Shape, Value,
    definition,
};

use super::PigouneEditor;
use crate::editor_options::{OptionEvent, color_value};
use crate::editor_tool::EditorTool;
use crate::layers_panel::LayerAction;
use crate::zoom_view::PointerEvent;

fn shape(kind: &str, x: f32) -> Shape {
    Shape::new(
        kind,
        Geometry::Box(Rect {
            x,
            y: 10.0,
            width: 40.0,
            height: 30.0,
        }),
        Options::defaults(definition(kind).expect("tool").options),
    )
}

fn texture() -> gdk::Texture {
    let bytes = glib::Bytes::from_owned(vec![255_u8; 100 * 60 * 4]);
    gdk::MemoryTexture::new(100, 60, gdk::MemoryFormat::R8g8b8a8, &bytes, 400).upcast()
}

fn document() -> AnnotationDocument {
    let mut session = EditSession::new(AnnotationDocument::default());
    session.add(shape("rectangle", 5.0));
    let blur = session.add(shape("blur", 50.0));
    session.add(shape("ellipse", 20.0));
    session.set_hidden(blur, true);
    session.set_locked(1, true);
    session.document().clone()
}

struct State {
    tool: EditorTool,
    document: String,
    modified: bool,
    can_undo: bool,
    selected: Option<u32>,
}

fn state(editor: &PigouneEditor) -> State {
    let imp = editor.imp();
    let drawing = imp.drawing.borrow();
    State {
        tool: imp.active_tool.get(),
        document: drawing.session.document().to_json().expect("saved"),
        modified: drawing.session.is_modified(),
        can_undo: drawing.session.can_undo(),
        selected: drawing.session.selected(),
    }
}

fn assert_same(before: &State, after: &State, what: &str) {
    assert_eq!(before.tool, after.tool, "{what}: the active tool");
    assert_eq!(before.document, after.document, "{what}: the annotations");
    assert_eq!(before.modified, after.modified, "{what}: the unsaved mark");
    assert_eq!(before.can_undo, after.can_undo, "{what}: the history");
    assert_eq!(before.selected, after.selected, "{what}: the selection");
}

pub fn the_panels_only_change_what_is_visible() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let editor: PigouneEditor = glib::Object::new();
    let asset = AssetId::parse("00000000-0000-7000-8000-000000000001").expect("id");
    editor.open_item(asset, &texture(), document());
    editor.choose_tool(EditorTool::Rectangle);
    let imp = editor.imp();
    let before = state(&editor);

    assert!(imp.tools_grid.is_visible() && !imp.tools_hint.is_visible());
    assert!(imp.layers_scroller.is_visible() && imp.properties_scroller.is_visible());
    assert!(
        !imp.tools_toggle.is_visible(),
        "no fold button in the wide layout"
    );
    assert_same(&before, &state(&editor), "everything shown");

    let header_of = |button: &gtk::Widget| {
        button
            .ancestor(adw::HeaderBar::static_type())
            .and_downcast::<adw::HeaderBar>()
    };
    assert_eq!(
        header_of(imp.save_button.upcast_ref()).as_ref(),
        Some(&*imp.right_header)
    );
    assert!(imp.split_view.shows_sidebar());
    assert!(editor.toggle_sidebar());
    assert!(!imp.split_view.shows_sidebar(), "the sidebar is hidden");
    assert!(!imp.sidebar_toggle.is_active());
    for button in [
        imp.save_button.upcast_ref::<gtk::Widget>(),
        imp.output_button.upcast_ref(),
        imp.capture_button.upcast_ref(),
    ] {
        assert_eq!(
            header_of(button).as_ref(),
            Some(&*imp.left_header),
            "save, copy and capture stay reachable"
        );
    }
    assert!(imp.left_header.shows_end_title_buttons());
    assert_same(&before, &state(&editor), "sidebar hidden");
    assert!(editor.toggle_sidebar());
    assert!(imp.split_view.shows_sidebar() && imp.sidebar_toggle.is_active());
    assert_eq!(
        header_of(imp.save_button.upcast_ref()).as_ref(),
        Some(&*imp.right_header)
    );
    assert!(!imp.left_header.shows_end_title_buttons());
    assert_same(&before, &state(&editor), "sidebar shown again");

    editor.set_compact(true);
    assert!(
        !editor.toggle_sidebar(),
        "a narrow window has no sidebar to toggle"
    );
    assert!(!imp.split_view.shows_sidebar());
    editor.set_compact(false);
    assert!(imp.split_view.shows_sidebar());
}

pub fn hiding_an_effect_shows_nothing_and_leaves_the_canvas_alone() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let editor: PigouneEditor = glib::Object::new();
    let notices = std::rc::Rc::new(std::cell::Cell::new(0_usize));
    editor.connect_notice({
        let notices = notices.clone();
        move |_| notices.set(notices.get() + 1)
    });
    let asset = AssetId::parse("00000000-0000-7000-8000-000000000002").expect("id");
    editor.open_item(asset, &texture(), document());
    let imp = editor.imp();
    let canvas = || {
        let point = imp.zoom_view.view_to_image(10.0, 10.0);
        (
            imp.zoom_view.zoom().to_bits(),
            imp.zoom_view.width(),
            imp.zoom_view.height(),
            point.x.to_bits(),
            point.y.to_bits(),
        )
    };
    let before = canvas();
    let blur = imp
        .drawing
        .borrow()
        .session
        .document()
        .exposed_masks()
        .first()
        .copied()
        .expect("the blur is hidden");
    for hidden in [false, true, false, true] {
        imp.drawing.borrow_mut().session.set_hidden(blur, hidden);
        editor.after_edit();
        assert_eq!(canvas(), before, "the canvas does not move, resize or zoom");
    }
    assert_eq!(notices.get(), 0, "hiding an effect shows no notification");
}

pub fn options_and_whole_heights(editor: &PigouneEditor) -> (i32, i32) {
    let paned = editor.imp().sections_paned.get();
    (paned.position(), paned.height())
}

pub fn draw_a_rectangle(editor: &PigouneEditor) {
    editor
        .imp()
        .drawing
        .borrow_mut()
        .session
        .add(shape("rectangle", 5.0));
    editor.after_edit();
}

pub fn undo_everything(editor: &PigouneEditor) {
    while editor.undo() {}
}

pub fn the_color_picker_stops_with_the_tool_and_with_the_editor() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let editor: PigouneEditor = glib::Object::new();
    let asset = AssetId::parse("00000000-0000-7000-8000-000000000005").expect("id");
    editor.open_item(asset, &texture(), document());
    editor.choose_tool(EditorTool::Rectangle);
    editor.start_picking("color");
    assert!(editor.imp().picking_color.get().is_some());

    editor.choose_tool(EditorTool::Ellipse);
    assert!(editor.imp().picking_color.get().is_none(), "another tool");

    editor.start_picking("color");
    editor.close();
    assert!(editor.imp().picking_color.get().is_none(), "another image");
}

fn settle(duration_ms: u64) {
    let start = std::time::Instant::now();
    let context = glib::MainContext::default();
    while start.elapsed() < std::time::Duration::from_millis(duration_ms) {
        context.iteration(false);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn settle_until(is_reached: impl Fn() -> bool) {
    let start = std::time::Instant::now();
    while !is_reached() && start.elapsed() < std::time::Duration::from_secs(5) {
        settle(20);
    }
}

pub fn the_sidebar_button_stays_where_it_is() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.set_default_size(1200, 800);
    let editor: PigouneEditor = glib::Object::new();
    window.set_child(Some(&editor));
    let asset = AssetId::parse("00000000-0000-7000-8000-000000000003").expect("id");
    editor.open_item(asset, &texture(), document());
    window.present();
    settle(600);
    let imp = editor.imp();
    let position = || {
        let bounds = imp
            .sidebar_toggle
            .compute_bounds(&window)
            .expect("the button is laid out");
        assert!(bounds.width() > 0.0, "the button has a size");
        (bounds.x().to_bits(), bounds.y().to_bits())
    };
    let shown = position();
    assert!(
        f32::from_bits(shown.0) < 400.0,
        "the button sits with the navigation controls, not at the edge of a changing area"
    );
    assert_eq!(
        imp.sidebar_toggle.tooltip_text().as_deref(),
        Some("Hide the Sidebar (F9)")
    );
    for _ in 0..3 {
        editor.set_sidebar_hidden(true);
        settle(600);
        assert_eq!(
            position(),
            shown,
            "the button does not move when the sidebar is hidden"
        );
        assert_eq!(
            imp.sidebar_toggle.tooltip_text().as_deref(),
            Some("Show the Sidebar (F9)")
        );
        editor.set_sidebar_hidden(false);
        settle(600);
        assert_eq!(
            position(),
            shown,
            "the button does not move when the sidebar is back"
        );
    }
    window.close();
}

pub fn the_tools_the_options_and_the_layers_are_all_in_view_in_a_wide_window() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.set_default_size(1200, 800);
    let editor: PigouneEditor = glib::Object::new();
    window.set_child(Some(&editor));
    let asset = AssetId::parse("00000000-0000-7000-8000-000000000004").expect("id");
    editor.open_item(asset, &texture(), document());
    editor.imp().drawing.borrow_mut().session.select(Some(1));
    editor.after_edit();
    window.present();
    settle(600);
    let imp = editor.imp();
    assert!(imp.layers_scroller.height() > 40, "the layers show");
    assert!(imp.properties_scroller.height() > 40, "the options show");
    assert!(
        imp.tools_grid.is_visible() && imp.tools_grid.height() < 140,
        "the tools are a small grid that stays in view"
    );
    for (tool, button) in imp.tool_buttons.borrow().iter() {
        let icon = button
            .child()
            .and_then(|content| content.first_child())
            .expect("icon");
        let bounds = icon.compute_bounds(button).expect("bounds");
        let off_x = (bounds.x() + bounds.width() / 2.0
            - f32::from(i16::try_from(button.width()).unwrap_or(0)) / 2.0)
            .abs();
        let off_y = (bounds.y() + bounds.height() / 2.0
            - f32::from(i16::try_from(button.height()).unwrap_or(0)) / 2.0)
            .abs();
        assert!(
            off_x < 1.0 && off_y < 1.0,
            "{tool:?}: the icon is off centre by {off_x} and {off_y} in a {}x{} button",
            button.width(),
            button.height()
        );
        assert!(
            button.tooltip_text().is_some_and(|text| text.contains('(')),
            "each tool keeps its name and shortcut as a tooltip"
        );
    }
    window.close();
}

fn press_at(editor: &PigouneEditor, x: f64, y: f64) {
    use crate::zoom_view::PointerEvent;
    let point = crate::zoom_math::Point { x, y };
    editor.handle_pointer(PointerEvent::Press(point));
    editor.handle_pointer(PointerEvent::Release(point));
}

fn type_a_text(editor: &PigouneEditor) {
    editor.choose_tool(EditorTool::Text);
    press_at(editor, 20.0, 20.0);
    editor.imp().text_view.buffer().set_text("Hello");
}

pub fn a_click_elsewhere_finishes_the_text(editor: &PigouneEditor) {
    let imp = editor.imp();
    type_a_text(editor);
    assert!(imp.text_edit.get().is_some());

    press_at(editor, 200.0, 200.0);

    assert_eq!(imp.drawing.borrow().session.count(), 1);
    assert!(imp.text_edit.get().is_none(), "an empty text was begun");
}

pub fn a_tool_chosen_while_typing_stays_chosen(editor: &PigouneEditor) {
    let imp = editor.imp();
    type_a_text(editor);

    editor.choose_tool(EditorTool::Rectangle);

    assert_eq!(imp.drawing.borrow().session.count(), 1, "the text is kept");
    assert_eq!(imp.active_tool.get(), EditorTool::Rectangle);

    type_a_text(editor);
    press_at(editor, 200.0, 200.0);

    assert_eq!(imp.active_tool.get(), EditorTool::Select);
}

fn named_swatch(row: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if row.tooltip_text().as_deref() == Some(name) {
        return Some(row.clone());
    }
    let mut child = row.first_child();
    while let Some(widget) = child {
        if let Some(found) = named_swatch(&widget, name) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

pub fn a_click_on_a_color_leaves_the_keyboard_to_the_image(editor: &PigouneEditor) {
    draw_a_rectangle(editor);
    let panel = editor.imp().panel.get();
    for name in ["Blue", "Pick a Color from the Image"] {
        let swatch = named_swatch(panel.upcast_ref(), name).expect("the swatch is offered");
        assert!(!swatch.gets_focus_on_click(), "{name}");
        assert!(swatch.is_focusable(), "{name} is still reached with Tab");
    }
}

pub fn hiding_a_layer_leaves_the_list_where_it_is() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.set_default_size(1200, 800);
    let editor: PigouneEditor = glib::Object::new();
    window.set_child(Some(&editor));
    let asset = AssetId::parse("00000000-0000-7000-8000-000000000006").expect("id");
    editor.open_item(asset, &texture(), AnnotationDocument::default());
    for _ in 0..30 {
        draw_a_rectangle(&editor);
    }
    window.present();
    settle_until(|| editor.imp().layers_scroller.vadjustment().upper() > 600.0);
    settle(300);
    let place = editor.imp().layers_scroller.vadjustment();
    let bottom = place.upper() - place.page_size();
    assert!(bottom > 200.0, "the list is long enough");
    let first = editor.imp().drawing.borrow().session.document().objects[0].id;

    for action in [
        LayerAction::SetHidden(first, true),
        LayerAction::SetLocked(first, true),
        LayerAction::SetHidden(first, false),
        LayerAction::SetLocked(first, false),
        LayerAction::Rename(first, Some("Button".to_owned())),
    ] {
        place.set_value(bottom);
        settle(100);
        let what = format!("{action:?}");
        editor.layer_action(action);
        settle(200);
        assert!((place.value() - bottom).abs() < 1.0, "{what}");
    }

    draw_a_rectangle(&editor);
    settle_until(|| place.value() < 1.0);
    assert!(place.value() < 1.0, "a new annotation is brought into view");
    editor.layer_action(LayerAction::Select(first));
    settle_until(|| place.value() > 200.0);
    assert!(place.value() > 200.0, "so is a selected one");
    for movement in [LayerMove::Front, LayerMove::Back] {
        let is_followed = || (place.value() > 200.0) == (movement == LayerMove::Back);
        editor.layer_action(LayerAction::Move(first, movement));
        let name = format!("{movement:?}");
        editor.layer_action(LayerAction::Rename(first, Some(name)));
        settle_until(is_followed);
        assert!(is_followed(), "{movement:?}: the moved one is followed");
    }
    let last = editor.imp().drawing.borrow().session.document().objects[30].id;
    place.set_value(0.0);
    settle(100);
    editor.layer_action(LayerAction::Delete(last));
    settle(200);
    assert!(place.value() < 1.0, "deleting another one moves nothing");
    window.close();
}

pub fn undoing_keeps_the_zoom(editor: &PigouneEditor) {
    draw_a_rectangle(editor);
    let zoom_view = editor.imp().zoom_view.get();
    for _ in 0..3 {
        zoom_view.zoom_in();
    }
    let zoom = zoom_view.zoom();

    assert!(editor.undo());

    assert!((zoom_view.zoom() - zoom).abs() < 0.001);
}

pub fn the_crop_tool_works_on_the_next_image(editor: &PigouneEditor) {
    editor.choose_tool(EditorTool::Crop);
    editor.close();
    editor.open_texture(&texture());

    editor.choose_tool(EditorTool::Crop);

    assert!(editor.is_cropping(), "the tool shows no frame");
}

pub fn resetting_a_crop_shows_free_proportions() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let editor: PigouneEditor = glib::Object::new();
    editor.open_texture(&texture());
    editor.choose_tool(EditorTool::Crop);
    let list = editor.imp().crop_ratio_row.get();
    list.set_selected(2);
    let square = editor.imp().crop_size_row.subtitle();

    editor.on_crop_reset_clicked();

    assert_eq!(list.selected(), 0, "the list says free");
    assert_ne!(editor.imp().crop_size_row.subtitle(), square);
}

pub fn undoing_while_cropping_shows_free_proportions() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let editor: PigouneEditor = glib::Object::new();
    editor.open_texture(&texture());
    draw_a_rectangle(&editor);
    editor.choose_tool(EditorTool::Crop);
    let list = editor.imp().crop_ratio_row.get();
    let whole = editor.imp().crop_size_row.subtitle();

    for move_back in [PigouneEditor::undo, PigouneEditor::redo] {
        list.set_selected(2);
        assert_ne!(editor.imp().crop_size_row.subtitle(), whole);
        assert!(move_back(&editor));
        assert_eq!(list.selected(), 0, "the list says free");
        assert_eq!(editor.imp().crop_size_row.subtitle(), whole);
    }
}

fn every_button(inside: &gtk::Widget, found: &mut Vec<gtk::Button>) {
    if let Some(button) = inside.downcast_ref::<gtk::Button>() {
        found.push(button.clone());
        return;
    }
    let mut child = inside.first_child();
    while let Some(widget) = child {
        every_button(&widget, found);
        child = widget.next_sibling();
    }
}

fn labelled_button(inside: &gtk::Widget, label: &str) -> gtk::Button {
    let mut buttons = Vec::new();
    every_button(inside, &mut buttons);
    buttons
        .into_iter()
        .find(|button| button.label().as_deref() == Some(label))
        .expect("the button is there")
}

pub fn enter_presses_the_button_reached_with_the_keyboard() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.set_default_size(1200, 800);
    let editor: PigouneEditor = glib::Object::new();
    window.set_child(Some(&editor));
    editor.open_texture(&texture());
    window.present();
    settle(300);
    let imp = editor.imp();
    let enter = || editor.handle_key(gdk::Key::Return, gdk::ModifierType::empty());
    let tool = |wanted: EditorTool| {
        let buttons = imp.tool_buttons.borrow();
        let found = buttons.iter().find(|(tool, _)| *tool == wanted);
        found.expect("the tool is there").1.clone()
    };

    for name in ["Cancel", "Reset"] {
        editor.choose_tool(EditorTool::Crop);
        settle(100);
        imp.crop_ratio_row.set_selected(2);
        assert!(labelled_button(imp.crop_group.upcast_ref(), name).grab_focus());
        assert_eq!(enter(), glib::Propagation::Proceed, "{name}");
        assert!(editor.is_cropping(), "{name} is left to the button");
        editor.finish_cropping(false);
    }

    for take_the_focus in [
        Box::new(|| tool(EditorTool::Crop).grab_focus()) as Box<dyn Fn() -> bool>,
        Box::new(|| imp.crop_ratio_row.grab_focus()),
        Box::new(|| imp.zoom_view.grab_focus()),
    ] {
        editor.choose_tool(EditorTool::Crop);
        settle(100);
        imp.crop_ratio_row.set_selected(2);
        take_the_focus();
        assert_eq!(enter(), glib::Propagation::Stop);
        assert!(!editor.is_cropping(), "the frame is applied");
        assert!(editor.undo(), "as one step");
    }

    type_a_text(&editor);
    editor.commit_text();
    assert!(imp.save_button.grab_focus());
    assert_eq!(enter(), glib::Propagation::Proceed);
    assert!(imp.text_edit.get().is_none(), "Save is left to its button");
    imp.zoom_view.grab_focus();
    assert_eq!(enter(), glib::Propagation::Stop);
    assert!(imp.text_edit.get().is_some(), "the text opens again");
    editor.commit_text();

    let mut buttons = vec![
        imp.save_button.get(),
        imp.undo_button.get(),
        imp.redo_button.get(),
        imp.zoom_button.get(),
        imp.sidebar_toggle.get().upcast(),
    ];
    editor.choose_tool(EditorTool::Rectangle);
    for place in [
        imp.crop_group.upcast_ref::<gtk::Widget>(),
        imp.style_group.upcast_ref(),
        imp.layers_section.upcast_ref(),
        imp.output_button.upcast_ref(),
    ] {
        let before = buttons.len();
        every_button(place, &mut buttons);
        assert!(buttons.len() > before);
    }
    for button in buttons {
        assert!(
            !button.gets_focus_on_click(),
            "a click on {:?} {:?} would change what Enter does",
            button.label(),
            button.tooltip_text()
        );
    }
    window.close();
}

pub fn a_text_being_typed_needs_saving(editor: &PigouneEditor) {
    let asset = AssetId::parse("00000000-0000-7000-8000-000000000001").expect("id");
    editor.open_item(asset, &texture(), AnnotationDocument::default());
    assert!(!editor.needs_saving());

    type_a_text(editor);

    assert!(editor.needs_saving(), "the text would be lost");
}

fn plain_texture(width: i32, height: i32) -> gdk::Texture {
    let pixels = usize::try_from(width * height).expect("a size");
    let stride = usize::try_from(width).expect("a width") * 4;
    let bytes = glib::Bytes::from_owned(vec![255_u8; pixels * 4]);
    gdk::MemoryTexture::new(width, height, gdk::MemoryFormat::R8g8b8a8, &bytes, stride).upcast()
}

pub fn a_new_mask_follows_the_size_of_the_image_until_it_is_chosen() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let editor: PigouneEditor = glib::Object::new();
    let pixelate = definition("pixelate").expect("tool");
    let cell = || {
        editor
            .target_options(pixelate)
            .get("cell")
            .and_then(pigoune_core::annotations::Value::as_f64)
            .expect("a size")
    };
    let near = |left: f64, right: f64| (left - right).abs() < 1e-6;

    editor.open_texture(&plain_texture(2000, 1600));
    editor.choose_tool(EditorTool::Pixelate);
    assert!(near(cell(), 24.0), "a large image: {}", cell());

    editor.apply_option("cell", &pigoune_core::annotations::Value::from(9.0));
    assert!(near(cell(), 9.0), "the chosen size is kept");

    editor.open_texture(&plain_texture(300, 200));
    editor.choose_tool(EditorTool::Pixelate);
    assert!(near(cell(), 12.0), "a small image: {}", cell());
}

fn chosen(editor: &PigouneEditor, tool: &str, option: &str) -> Value {
    editor
        .target_options(definition(tool).expect("tool"))
        .get(option)
        .cloned()
        .expect("a value")
}

pub fn a_tool_keeps_its_settings_on_the_next_image() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let editor: PigouneEditor = glib::Object::new();
    editor.open_texture(&texture());
    editor.choose_tool(EditorTool::Arrow);
    editor.apply_option("width", &Value::from(11.0));
    editor.apply_option("roughness", &Value::from("sketchy"));
    editor.close();

    let asset = AssetId::parse("00000000-0000-7000-8000-000000000006").expect("id");
    editor.open_item(asset, &texture(), document());
    editor.choose_tool(EditorTool::Arrow);

    assert_eq!(chosen(&editor, "arrow", "width"), Value::from(11.0));
    assert_eq!(
        chosen(&editor, "arrow", "roughness"),
        Value::from("sketchy")
    );
    assert_ne!(chosen(&editor, "line", "width"), Value::from(11.0));
    assert!(!editor.needs_saving(), "a setting is not an annotation");
}

fn titles_of_the_sliders(editor: &PigouneEditor) -> Vec<String> {
    editor
        .imp()
        .option_rows
        .borrow()
        .iter()
        .filter_map(|row| row.widget.downcast_ref::<adw::ActionRow>())
        .map(|row| row.title().replace('\u{2007}', ""))
        .filter(|title| title.contains("<span"))
        .collect()
}

pub fn the_value_of_a_slider_stands_next_to_its_name() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let editor: PigouneEditor = glib::Object::new();
    editor.open_texture(&texture());
    draw_a_rectangle(&editor);
    let shows = |name: &str, value: &str| {
        titles_of_the_sliders(&editor)
            .iter()
            .any(|title| title.starts_with(name) && title.contains(&format!(">{value}<")))
    };
    assert!(shows("Opacity", "100%") && shows("Thickness", "6\u{a0}px"));

    editor.apply_option("opacity", &Value::from(0.98));
    editor.after_edit();
    assert!(shows("Opacity", "98%"));

    assert!(editor.undo());
    assert!(shows("Opacity", "100%"), "undoing shows the former value");

    editor.choose_tool(EditorTool::Steps);
    assert!(shows("Badge Size", "48\u{a0}px"), "the width of the badge");
}

pub fn a_setting_changed_on_an_annotation_serves_the_next_one() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let editor: PigouneEditor = glib::Object::new();
    editor.open_texture(&texture());
    draw_a_rectangle(&editor);
    editor.apply_option("width", &Value::from(17.0));
    editor.apply_option("rotation", &Value::from(30.0));
    assert!(editor.undo());

    editor.choose_tool(EditorTool::Rectangle);
    assert_eq!(chosen(&editor, "rectangle", "width"), Value::from(17.0));
    assert_eq!(chosen(&editor, "rectangle", "rotation"), Value::from(0.0));

    editor.open_texture(&texture());
    editor.choose_tool(EditorTool::Rectangle);
    assert_eq!(chosen(&editor, "rectangle", "width"), Value::from(17.0));
}

fn shown_options(editor: &PigouneEditor) -> Vec<&'static str> {
    editor
        .imp()
        .option_rows
        .borrow()
        .iter()
        .filter(|row| row.widget.get_visible())
        .map(|row| row.id)
        .collect()
}

pub fn the_panel_only_offers_the_options_that_change_something() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let editor: PigouneEditor = glib::Object::new();
    editor.open_texture(&texture());
    editor.choose_tool(EditorTool::Arrow);
    let shows = |id: &str| shown_options(&editor).contains(&id);
    assert!(!shows("dash") && shows("shaft") && shows("head_size"));

    editor.apply_option("shaft", &Value::from("even"));
    assert!(shows("dash"));
    editor.apply_option("dash", &Value::from("dashed"));
    editor.apply_option("shaft", &Value::from("tapered"));
    assert!(!shows("dash"));
    editor.apply_option("head", &Value::from("double"));
    assert!(shows("dash") && !shows("shaft"));
    assert_eq!(
        chosen(&editor, "arrow", "dash"),
        Value::from("dashed"),
        "a hidden setting is not lost"
    );
    editor.apply_option("head", &Value::from("none"));
    assert!(!shows("head_size") && shows("shaft") && !shows("dash"));

    editor.choose_tool(EditorTool::Bubble);
    assert!(!shows("bumps") && !shows("shadow_style") && shows("dash"));
    editor.apply_option("form", &Value::from("cloud"));
    assert!(shows("bumps"));
}

pub fn undoing_a_setting_offers_the_right_options_again() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let editor: PigouneEditor = glib::Object::new();
    editor.open_texture(&texture());
    let shows = |id: &str| shown_options(&editor).contains(&id);
    draw_a_rectangle(&editor);
    assert!(!shows("fill_opacity"));
    editor.apply_option("fill", &Value::from(true));
    assert!(shows("fill_opacity"));
    assert!(editor.undo());
    assert!(!shows("fill_opacity"), "undone");
    assert!(editor.redo());
    assert!(shows("fill_opacity"), "done again");
}

fn palette_names(editor: &PigouneEditor) -> Vec<String> {
    editor
        .imp()
        .option_rows
        .borrow()
        .iter()
        .filter_map(|row| row.widget.downcast_ref::<gtk::ListBoxRow>()?.child())
        .filter_map(|child| child.first_child().and_downcast::<gtk::Label>())
        .map(|title| title.label().to_string())
        .collect()
}

pub fn two_palettes_are_named_and_a_single_one_is_not() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let editor: PigouneEditor = glib::Object::new();
    editor.open_texture(&texture());
    editor.choose_tool(EditorTool::Bubble);
    assert_eq!(palette_names(&editor), ["Color", "Bubble Fill"]);
    editor.choose_tool(EditorTool::Rectangle);
    assert_eq!(palette_names(&editor), Vec::<String>::new());
}

fn shown_editor() -> (gtk::Window, PigouneEditor) {
    let window = gtk::Window::new();
    window.set_default_size(1200, 800);
    let editor: PigouneEditor = glib::Object::new();
    window.set_child(Some(&editor));
    editor.open_texture(&texture());
    window.present();
    settle(600);
    (window, editor)
}

fn wait_until(condition: impl Fn() -> bool) -> bool {
    let started = Instant::now();
    while !condition() && started.elapsed() < Duration::from_secs(10) {
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(5));
    }
    condition()
}

pub fn the_keyboard_copies_the_annotated_image_once() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let (window, editor) = shown_editor();
    let notices = Rc::new(RefCell::new(Vec::new()));
    let heard = notices.clone();
    editor.connect_notice(move |notice| heard.borrow_mut().push(notice.to_owned()));
    let both = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK;

    editor.choose_tool(EditorTool::Text);
    editor.handle_pointer(PointerEvent::Press(crate::zoom_math::Point {
        x: 20.0,
        y: 20.0,
    }));
    editor.handle_pointer(PointerEvent::Release(crate::zoom_math::Point {
        x: 20.0,
        y: 20.0,
    }));
    editor.imp().text_view.buffer().set_text("Hello");
    assert!(editor.imp().text_edit.get().is_some());
    for _ in 0..4 {
        assert_eq!(
            editor.handle_key(gdk::Key::C, both),
            glib::Propagation::Stop
        );
    }

    assert!(wait_until(|| !notices.borrow().is_empty()));
    assert!(wait_until(|| !editor.imp().is_sending_the_image.get()));
    assert_eq!(notices.borrow().len(), 1, "a held key copies once");
    assert!(editor.imp().text_edit.get().is_none());
    assert_eq!(
        editor
            .imp()
            .drawing
            .borrow()
            .session
            .document()
            .objects
            .len(),
        1,
        "the text being typed is part of the copy"
    );
    window.close();
}

pub fn an_export_never_proposes_the_name_of_the_original() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let editor: PigouneEditor = glib::Object::new();
    let asset = AssetId::parse("00000000-0000-7000-8000-000000000006").expect("id");
    editor.open_item(asset, &texture(), document());
    assert_eq!(editor.proposed_export_name(), "Item (annotated).png");

    editor.open_texture(&texture());
    let proposed = editor.proposed_export_name();
    assert!(
        proposed.starts_with("Capture 2") && proposed.contains(".png"),
        "{proposed}"
    );
}

pub fn the_zoom_keys_are_those_of_the_preview() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let (window, editor) = shown_editor();
    let zoom = || editor.imp().zoom_view.zoom();
    let none = gdk::ModifierType::empty();
    let control = gdk::ModifierType::CONTROL_MASK;
    let shift = gdk::ModifierType::SHIFT_MASK;
    let press = |key, modifiers| editor.handle_key(key, modifiers) == glib::Propagation::Stop;
    let whole = zoom();
    for (bigger, smaller, held) in [
        (gdk::Key::plus, gdk::Key::minus, none),
        (gdk::Key::plus, gdk::Key::minus, control),
        (gdk::Key::plus, gdk::Key::minus, shift),
        (gdk::Key::KP_Add, gdk::Key::KP_Subtract, control),
        (gdk::Key::equal, gdk::Key::KP_Subtract, none),
    ] {
        assert!(press(bigger, held) && zoom() > whole);
        assert!(press(smaller, held) && (zoom() - whole).abs() < 1e-6);
    }
    for (actual, fit, held) in [
        (gdk::Key::_1, gdk::Key::_0, none),
        (gdk::Key::_1, gdk::Key::_0, control),
        (gdk::Key::KP_1, gdk::Key::KP_0, none),
    ] {
        assert!(press(actual, held) && (zoom() - 1.0).abs() < 1e-6);
        assert!(press(fit, held) && (zoom() - whole).abs() < 1e-6);
    }
    assert!(!press(gdk::Key::plus, gdk::ModifierType::ALT_MASK));

    editor.choose_tool(EditorTool::Text);
    let at = crate::zoom_math::Point { x: 20.0, y: 20.0 };
    editor.handle_pointer(PointerEvent::Press(at));
    editor.handle_pointer(PointerEvent::Release(at));
    assert!(!press(gdk::Key::plus, none), "a plus is typed in the text");
    assert!((zoom() - whole).abs() < 1e-6);
    window.close();
}

fn reset_button(editor: &PigouneEditor) -> gtk::Button {
    let button = editor.imp().reset_tool_button.borrow();
    button.clone().expect("a button")
}

pub fn the_settings_of_the_tools_survive_a_restart_until_they_are_reset() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let settings = crate::settings::load_in_memory();
    let opened = || {
        let editor: PigouneEditor = glib::Object::new();
        editor.bind_settings(&settings);
        editor.open_texture(&texture());
        editor
    };
    let first = opened();
    first.choose_tool(EditorTool::Rectangle);
    assert!(!reset_button(&first).is_visible());
    first.option_event(OptionEvent::SeriesBegin);
    for width in [8.0, 12.0, 11.0] {
        first.option_event(OptionEvent::Changed("width", Value::from(width)));
    }
    assert_eq!(settings.string("editor-tools"), "", "not at every step");
    first.option_event(OptionEvent::SeriesEnd);
    first.option_event(OptionEvent::Changed("fill", Value::from(true)));
    first.choose_tool(EditorTool::Blur);
    first.option_event(OptionEvent::Changed("radius", Value::from(3.0)));
    assert!(reset_button(&first).is_visible());

    let next = opened();
    next.choose_tool(EditorTool::Rectangle);
    assert_eq!(chosen(&next, "rectangle", "width"), Value::from(11.0));
    assert_eq!(chosen(&next, "rectangle", "fill"), Value::from(true));
    assert_eq!(chosen(&next, "blur", "radius"), Value::from(12.0));

    assert!(reset_button(&next).is_visible());
    reset_button(&next).emit_clicked();
    assert!(!reset_button(&next).is_visible());
    assert_eq!(chosen(&next, "rectangle", "width"), Value::from(6.0));
    assert_eq!(settings.string("editor-tools"), "");

    next.option_event(OptionEvent::Changed("width", Value::from(9.0)));
    draw_a_rectangle(&next);
    assert!(
        !reset_button(&next).is_visible(),
        "a selected annotation keeps its own settings"
    );
}

pub fn the_height_given_to_the_properties_survives_a_restart() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let settings = crate::settings::load_in_memory();
    let opened = |height: i32| {
        let window = gtk::Window::new();
        window.set_default_size(1200, height);
        let editor: PigouneEditor = glib::Object::new();
        editor.bind_settings(&settings);
        window.set_child(Some(&editor));
        editor.open_texture(&texture());
        window.present();
        settle(600);
        (window, editor)
    };
    let (window, editor) = opened(1000);
    let usual = options_and_whole_heights(&editor).0;
    let wanted = usual - 90;
    editor.imp().divider_dragged.set(true);
    editor.imp().sections_paned.set_position(wanted);
    editor.finish_dragging_the_divider();
    settle(100);
    assert_eq!(settings.int("editor-properties-height"), wanted);
    window.close();

    let (window, editor) = opened(1000);
    assert_eq!(options_and_whole_heights(&editor).0, wanted);
    window.close();

    settings
        .set_int("editor-properties-height", 5000)
        .expect("written");
    let (window, editor) = opened(700);
    let (position, height) = options_and_whole_heights(&editor);
    assert!(position < height - 100, "the layers stay within reach");
    window.close();
}

pub fn a_locked_annotation_says_why_it_does_not_move() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let (window, editor) = shown_editor();
    let notices = Rc::new(RefCell::new(Vec::new()));
    let told = notices.clone();
    editor.connect_notice(move |text| told.borrow_mut().push(text.to_owned()));
    draw_a_rectangle(&editor);
    let id = state(&editor).selected.expect("a rectangle");
    let press = |key| editor.handle_key(key, gdk::ModifierType::empty());

    press(gdk::Key::Right);
    editor.layer_action(LayerAction::SetLocked(id, true));
    let before = state(&editor).document;
    for key in [
        gdk::Key::Left,
        gdk::Key::Left,
        gdk::Key::Delete,
        gdk::Key::BackSpace,
    ] {
        assert_eq!(press(key), glib::Propagation::Stop);
    }
    assert_eq!(state(&editor).document, before);
    assert_eq!(
        *notices.borrow(),
        ["This annotation is locked. Unlock it in the layers."],
        "once, even when a key is held"
    );

    editor.layer_action(LayerAction::SetLocked(id, false));
    press(gdk::Key::Delete);
    assert_eq!(state(&editor).selected, None);
    assert_eq!(press(gdk::Key::Delete), glib::Propagation::Proceed);
    assert_eq!(notices.borrow().len(), 1);
    window.close();
}

pub fn escape_keeps_a_new_text_and_gives_up_a_correction() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let (window, editor) = shown_editor();
    let imp = editor.imp();
    let escape = || editor.handle_key(gdk::Key::Escape, gdk::ModifierType::empty());
    let type_in = |text: &str| imp.text_view.buffer().set_text(text);
    let words = || {
        let drawing = imp.drawing.borrow();
        let shape = drawing.session.selected_shape();
        shape.map(|shape| shape.text("content").to_owned())
    };
    let at = crate::zoom_math::Point { x: 20.0, y: 20.0 };
    let start = || {
        editor.choose_tool(EditorTool::Text);
        editor.handle_pointer(PointerEvent::Press(at));
        editor.handle_pointer(PointerEvent::Release(at));
        assert!(imp.text_edit.get().is_some());
    };

    start();
    type_in("  ");
    escape();
    assert!(!state(&editor).can_undo, "nothing was typed");

    start();
    type_in("Kept");
    escape();
    assert!(imp.text_edit.get().is_none());
    assert_eq!(words().as_deref(), Some("Kept"));

    editor.edit_selected_text();
    type_in("Changed");
    escape();
    assert_eq!(words().as_deref(), Some("Kept"), "a correction is given up");

    assert!(editor.undo());
    assert_eq!(imp.drawing.borrow().session.count(), 0);

    start();
    type_in("Lost with the image");
    editor.open_texture(&texture());
    assert!(!state(&editor).can_undo, "another image never receives it");
    window.close();
}

pub fn the_empty_panel_and_the_kept_tool_explain_themselves() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let (window, editor) = shown_editor();
    let hint = || editor.imp().empty_hint.is_visible();
    assert!(hint());
    for tool in EditorTool::ALL {
        editor.choose_tool(tool);
        let is_back_to_select = [EditorTool::Select, EditorTool::Picture].contains(&tool);
        assert_eq!(hint(), is_back_to_select, "{}", tool.label());
    }
    editor.choose_tool(EditorTool::Rectangle);
    draw_a_rectangle(&editor);
    assert_eq!(hint(), state(&editor).selected.is_none());

    let tooltip = |tool: EditorTool| {
        let buttons = editor.imp().tool_buttons.borrow();
        let button = buttons.iter().find(|(one, _)| *one == tool);
        let text = button.and_then(|(_, button)| button.tooltip_text());
        text.expect("a tooltip").to_string()
    };
    let usual = tooltip(EditorTool::Arrow);
    editor.choose_tool(EditorTool::Arrow);
    editor.toggle_persistent(EditorTool::Arrow);
    assert_eq!(
        tooltip(EditorTool::Arrow),
        format!("{usual}\nStays active until you choose another tool")
    );
    editor.choose_tool(EditorTool::Select);
    assert_eq!(tooltip(EditorTool::Arrow), usual);
    window.close();
}

fn is_named(widget: &impl IsA<gtk::Accessible>) -> bool {
    gtk::test_accessible_has_property(widget, gtk::AccessibleProperty::Label)
}

pub fn a_screen_reader_knows_the_canvas_and_the_layer_of_each_button() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let (window, editor) = shown_editor();
    let canvas = editor.imp().zoom_view.get();
    let described = || editor.imp().canvas_description.borrow().clone();
    assert_eq!(canvas.accessible_role(), gtk::AccessibleRole::Img);
    assert!(is_named(&canvas) && is_named(&editor.imp().text_view.get()));
    assert!(gtk::test_accessible_has_property(
        &canvas,
        gtk::AccessibleProperty::Description
    ));
    assert_eq!(described(), "No annotations");
    draw_a_rectangle(&editor);
    let id = state(&editor).selected.expect("a rectangle");
    assert_eq!(described(), "Selected: Rectangle 1. Annotations: 1");
    editor.layer_action(LayerAction::Rename(id, Some("Door".into())));
    assert_eq!(described(), "Selected: Door. Annotations: 1");

    let mut buttons = Vec::new();
    every_button(editor.imp().layers_section.upcast_ref(), &mut buttons);
    assert!(buttons.len() > 7);
    assert!(buttons.iter().all(is_named));
    window.close();
}

const ROOM_IN_THE_PANEL: i32 = 296;

fn swatches_of(editor: &PigouneEditor) -> Vec<gtk::ToggleButton> {
    let mut buttons = Vec::new();
    every_button(editor.imp().style_group.upcast_ref(), &mut buttons);
    buttons
        .into_iter()
        .filter(|button| button.has_css_class("annotation-swatch"))
        .filter_map(|button| button.downcast().ok())
        .collect()
}

pub fn a_color_outside_the_palette_is_shown_and_can_be_chosen() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let look = gtk::CssProvider::new();
    look.load_from_string(include_str!("../ui/style.css"));
    let display = gdk::Display::default().expect("a display");
    let priority = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION;
    gtk::style_context_add_provider_for_display(&display, &look, priority);
    let (window, editor) = shown_editor();
    for tool in EditorTool::ALL.into_iter().filter(|tool| tool.creates()) {
        editor.choose_tool(tool);
        settle(60);
        for swatch in swatches_of(&editor) {
            let line = swatch
                .ancestor(gtk::FlowBox::static_type())
                .expect("a line");
            let (_, wanted, _, _) = line.measure(gtk::Orientation::Horizontal, -1);
            assert!(wanted > 200, "the style is loaded");
            assert!(wanted <= ROOM_IN_THE_PANEL, "{}: {wanted}", tool.label());
        }
    }

    editor.choose_tool(EditorTool::Rectangle);
    let free = || swatches_of(&editor).pop().expect("a free color");
    let is_red = || swatches_of(&editor)[0].is_active();
    let teal = Color {
        r: 0x21,
        g: 0x90,
        b: 0xa4,
        a: 255,
    };
    assert!(is_red() && !free().has_css_class("chosen"));
    editor.apply_option("color", &color_value(teal));
    editor.update_panel();
    assert!(!is_red() && free().is_active() && free().has_css_class("chosen"));
    let tooltip = free().tooltip_text().unwrap_or_default();
    assert!(tooltip.starts_with("Custom Color #2190A4"), "{tooltip}");

    swatches_of(&editor)[4].set_active(true);
    editor.update_panel();
    assert!(!free().is_active() && !free().has_css_class("chosen"));
    let before = chosen(&editor, "rectangle", "color");
    free().emit_clicked();
    assert!(!free().is_active(), "nothing is chosen until a color is");
    assert_eq!(chosen(&editor, "rectangle", "color"), before);
    settle(300);
    for toplevel in gtk::Window::list_toplevels() {
        if let Ok(dialog) = toplevel.downcast::<gtk::Window>()
            && dialog != window
            && dialog.transient_for().as_ref() == Some(&window)
        {
            dialog.close();
        }
    }
    settle(200);
    gtk::style_context_remove_provider_for_display(&display, &look);
    assert!(swatches_of(&editor)[4].is_active(), "cancelled");
    assert_eq!(chosen(&editor, "rectangle", "color"), before);
    window.close();
}

pub fn the_number_of_a_badge_is_shown_and_can_be_chosen() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let (window, editor) = shown_editor();
    let row = || {
        let rows = editor.imp().option_rows.borrow();
        let row = rows.iter().find(|row| row.id == "start").expect("a row");
        row.widget
            .clone()
            .downcast::<adw::SpinRow>()
            .expect("a number")
    };
    let shown = || format!("{:.0}", row().value());
    let labels = || {
        let view = editor.layers_view();
        view.rows
            .iter()
            .map(|row| row.label.clone())
            .collect::<Vec<_>>()
    };
    let place = |x: f64| {
        editor.choose_tool(EditorTool::Steps);
        press_at(&editor, x, 20.0);
    };

    editor.choose_tool(EditorTool::Steps);
    assert_eq!(shown(), "1");
    assert_eq!(
        row().property::<gtk::AccessibleRole>("accessible-role"),
        gtk::AccessibleRole::ListItem,
        "a row that is a spin button is left out of what a screen reader finds"
    );
    row().set_value(4.0);
    assert_eq!(shown(), "4");
    place(10.0);
    assert_eq!(shown(), "4", "the badge is selected");
    place(40.0);
    assert_eq!(labels(), ["Step 5", "Step 4"], "the choice is used once");
    editor.choose_tool(EditorTool::Steps);
    assert_eq!(shown(), "6");

    editor.layer_action(LayerAction::Select(1));
    assert_eq!(shown(), "4");
    row().set_value(1.0);
    assert_eq!(labels(), ["Step 2", "Step 1"]);
    let kept = editor.imp().drawing.borrow();
    let first = kept.session.selected_shape().expect("a badge").clone();
    drop(kept);
    assert_eq!(
        first.number("start").to_bits(),
        0.0_f32.to_bits(),
        "back to the usual number"
    );

    editor.open_texture(&texture());
    editor.choose_tool(EditorTool::Steps);
    row().set_value(9.0);
    editor.open_texture(&texture());
    editor.choose_tool(EditorTool::Steps);
    assert_eq!(shown(), "1", "another image starts again");
    window.close();
}

pub fn an_annotation_is_copied_and_pasted_with_the_keyboard() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let (window, editor) = shown_editor();
    let notices = Rc::new(RefCell::new(Vec::new()));
    let told = notices.clone();
    editor.connect_notice(move |text| told.borrow_mut().push(text.to_owned()));
    let control = gdk::ModifierType::CONTROL_MASK;
    let press = |key| {
        editor.imp().last_output_key.set(None);
        editor.handle_key(key, control)
    };
    let count = || editor.imp().drawing.borrow().session.count();
    let ready = || editor.pastes_an_annotation(gdk::Key::v, control);

    assert!(!ready());
    assert_eq!(press(gdk::Key::v), glib::Propagation::Proceed);
    press(gdk::Key::c);
    assert!(!ready());
    draw_a_rectangle(&editor);
    press(gdk::Key::c);
    assert!(ready());
    assert_eq!(
        *notices.borrow(),
        ["Select the annotation to copy first", "Annotation copied"]
    );
    assert_eq!(press(gdk::Key::v), glib::Propagation::Stop);
    editor.handle_key(gdk::Key::v, control);
    assert_eq!(count(), 2, "once, even when the keys are held");
    assert!(!editor.pastes_an_annotation(gdk::Key::v, control | gdk::ModifierType::SHIFT_MASK));

    editor.open_texture(&texture());
    assert!(ready(), "the copy follows to another image");
    editor.choose_tool(EditorTool::Crop);
    press(gdk::Key::v);
    assert_eq!(count(), 0, "not in the middle of a crop");
    editor.choose_tool(EditorTool::Arrow);
    press(gdk::Key::v);
    assert_eq!(count(), 1);
    assert_eq!(state(&editor).tool, EditorTool::Select);
    assert!(state(&editor).selected.is_some());

    type_a_text(&editor);
    let before = count();
    for key in [gdk::Key::c, gdk::Key::v] {
        assert_eq!(press(key), glib::Propagation::Proceed, "left to the text");
    }
    assert_eq!(count(), before);
    window.close();
}

fn how_many_chosen(editor: &PigouneEditor) -> usize {
    editor.imp().drawing.borrow().session.selection().len()
}

pub fn several_annotations_are_handled_together() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let (window, editor) = shown_editor();
    let control = gdk::ModifierType::CONTROL_MASK;
    let none = gdk::ModifierType::empty();
    let count = || editor.imp().drawing.borrow().session.count();
    let title = || editor.imp().style_group.title().to_string();
    let colors = || -> Vec<Value> {
        let drawing = editor.imp().drawing.borrow();
        let shapes = drawing.session.selected_shapes();
        shapes
            .iter()
            .filter_map(|shape| shape.options.get("color").cloned())
            .collect()
    };
    for kind in ["rectangle", "ellipse", "blur"] {
        let mut drawing = editor.imp().drawing.borrow_mut();
        drawing.session.add(shape(kind, 5.0));
    }
    editor.after_edit();
    let memory = editor.imp().tool_memory.borrow().to_text();

    assert_eq!(
        editor.handle_key(gdk::Key::a, control),
        glib::Propagation::Stop
    );
    assert_eq!(how_many_chosen(&editor), 3);
    assert_eq!(title(), "Selected annotations: 3");
    assert_eq!(
        editor.imp().option_rows.borrow().len(),
        1,
        "the color alone"
    );
    assert!(editor.imp().style_group.is_visible());
    let blue = crate::editor_options::color_value(Color {
        r: 0,
        g: 0,
        b: 255,
        a: 255,
    });
    editor.apply_option("color", &blue);
    assert_eq!(colors(), [blue.clone(), blue]);
    assert_eq!(editor.imp().tool_memory.borrow().to_text(), memory);

    editor.duplicate_selection();
    assert_eq!((count(), how_many_chosen(&editor)), (6, 3));
    editor.handle_key(gdk::Key::Delete, none);
    assert_eq!((count(), how_many_chosen(&editor)), (3, 0));
    assert!(editor.undo());
    assert_eq!((count(), how_many_chosen(&editor)), (6, 3));
    let rows = || {
        editor
            .imp()
            .layers
            .borrow()
            .as_ref()
            .map_or(0, |layers| layers.marked_rows())
    };
    settle(100);
    assert_eq!(rows(), 3, "shown in the layers too");
    editor.handle_key(gdk::Key::Escape, none);
    assert_eq!(how_many_chosen(&editor), 0);
    assert_eq!(rows(), 0);

    editor.handle_key(gdk::Key::a, control);
    editor.choose_tool(EditorTool::Crop);
    assert_eq!(how_many_chosen(&editor), 0);
    editor.handle_key(gdk::Key::a, control);
    assert_eq!(how_many_chosen(&editor), 0, "not in the middle of a crop");
    window.close();
}

fn plain_picture(color: [u8; 4]) -> gdk::Texture {
    let bytes = glib::Bytes::from_owned(color.repeat(40 * 20));
    gdk::MemoryTexture::new(40, 20, gdk::MemoryFormat::R8g8b8a8, &bytes, 40 * 4).upcast()
}

pub fn an_image_of_the_library_is_placed_on_the_edited_one() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let (window, editor) = shown_editor();
    let control = gdk::ModifierType::CONTROL_MASK;
    let asked = Rc::new(RefCell::new(Vec::new()));
    let heard = asked.clone();
    editor.connect_picture_wanted(move |usage| heard.borrow_mut().push(usage));
    let place = |name: &str| {
        let expected = editor
            .expect_picture(super::PictureUse::Placed)
            .named(name.to_owned());
        let picture = plain_picture([20, 200, 40, 255]);
        let placed = glib::MainContext::default().block_on(editor.use_picture(&picture, &expected));
        editor.picture_settled();
        placed
    };
    let stored = || {
        let drawing = editor.imp().drawing.borrow();
        let companions = editor.imp().companions.borrow();
        companions.to_store(drawing.session.document()).len()
    };
    let count = || editor.imp().drawing.borrow().session.count();

    editor.handle_key(gdk::Key::i, gdk::ModifierType::empty());
    settle(100);
    assert_eq!(*asked.borrow(), [super::PictureUse::Placed]);
    assert_eq!(state(&editor).tool, EditorTool::Select);
    editor.handle_key(gdk::Key::i, gdk::ModifierType::empty());
    settle(100);
    assert_eq!(asked.borrow().len(), 2, "it can be asked for again");

    assert!(place("Logo"));
    assert_eq!((count(), stored()), (1, 1));
    assert_eq!(editor.imp().style_group.title(), "Image");
    assert_eq!(editor.layers_view().rows[0].label, "Logo");
    let rows: Vec<_> = editor
        .imp()
        .option_rows
        .borrow()
        .iter()
        .map(|row| row.id)
        .collect();
    assert_eq!(rows, ["opacity", "rotation", "shadow"]);

    editor.imp().last_output_key.set(None);
    editor.handle_key(gdk::Key::c, control);
    editor.open_texture(&texture());
    assert_eq!((count(), stored()), (0, 0));
    editor.imp().last_output_key.set(None);
    editor.handle_key(gdk::Key::v, control);
    assert_eq!((count(), stored()), (1, 1), "the copy brings its picture");
    editor.handle_key(gdk::Key::v, control);
    assert_eq!(count(), 1, "a held key pastes once");
    editor.release_key(gdk::Key::v);
    editor.handle_key(gdk::Key::v, control);
    assert_eq!(count(), 2, "two presses paste twice");
    window.close();
}

pub fn a_number_typed_in_the_panel_is_kept_and_belongs_to_the_badges() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let (window, editor) = shown_editor();
    let row = || {
        let rows = editor.imp().option_rows.borrow();
        let row = rows.iter().find(|row| row.id == "start").expect("a row");
        row.widget
            .clone()
            .downcast::<adw::SpinRow>()
            .expect("a number")
    };
    editor.choose_tool(EditorTool::Steps);
    press_at(&editor, 20.0, 20.0);
    row().grab_focus();
    settle(100);
    row().set_text("7");
    assert!(row().value() < 2.0, "it is only typed");
    editor.commit_what_is_shown();
    assert!((row().value() - 7.0).abs() < 0.01, "it is kept");
    assert_eq!(editor.layers_view().rows[0].label, "Step 7");

    editor.choose_tool(EditorTool::Steps);
    row().set_value(3.0);
    editor.choose_tool(EditorTool::Rectangle);
    draw_a_rectangle(&editor);
    editor.choose_tool(EditorTool::Steps);
    assert!(
        (row().value() - 3.0).abs() < 0.01,
        "a rectangle has no number"
    );
    window.close();
}
