use adw::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};
use pigoune_core::annotations::{
    AnnotationDocument, BLUR, Background, Dressing, EditSession, Geometry, Options, RECTANGLE,
    Rect, Shape, TEXT, ToolDefinition,
};
use pigoune_core::{Asset, AssetFormat, AssetId};

use super::{PictureUse, PigouneEditor, bracket_under_shift};
use crate::editor_tool::EditorTool;
use crate::item_draft::ItemDraft;
use crate::layers_panel::LayerAction;
use crate::zoom_math::Point;
use crate::zoom_view::PointerEvent;

const NONE: gdk::ModifierType = gdk::ModifierType::empty();

fn texture(color: [u8; 4]) -> gdk::Texture {
    let bytes = glib::Bytes::from_owned(color.repeat(200 * 120));
    gdk::MemoryTexture::new(200, 120, gdk::MemoryFormat::R8g8b8a8, &bytes, 800).upcast()
}

fn shape(tool: &ToolDefinition, x: f32) -> Shape {
    let place = Rect {
        x,
        y: 20.0,
        width: 40.0,
        height: 30.0,
    };
    Shape::new(
        tool.kind,
        Geometry::Box(place),
        Options::defaults(tool.options),
    )
}

fn document(shapes: Vec<Shape>) -> AnnotationDocument {
    let mut session = EditSession::new(AnnotationDocument::default());
    for shape in shapes {
        session.add(shape);
    }
    session.document().clone()
}

fn dressed(mut document: AnnotationDocument) -> AnnotationDocument {
    document.dressing = Some(Dressing::new(Background::Transparent, 0, 0, 0));
    document
}

fn asset() -> AssetId {
    AssetId::parse("00000000-0000-7000-8000-00000000000d").expect("id")
}

fn settle(duration_ms: u64) {
    let started = std::time::Instant::now();
    while started.elapsed() < std::time::Duration::from_millis(duration_ms) {
        glib::MainContext::default().iteration(false);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn shown(document: AnnotationDocument) -> (gtk::Window, PigouneEditor) {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.set_default_size(1200, 800);
    let editor: PigouneEditor = glib::Object::new();
    window.set_child(Some(&editor));
    editor.open_item(asset(), &texture([46, 160, 67, 255]), document);
    window.present();
    settle(300);
    (window, editor)
}

fn select(editor: &PigouneEditor, id: u32) {
    editor.layer_action(LayerAction::Select(id));
    settle(60);
}

fn selected(editor: &PigouneEditor) -> Option<u32> {
    editor.imp().drawing.borrow().session.selected()
}

fn count(editor: &PigouneEditor) -> usize {
    editor.imp().drawing.borrow().session.count()
}

fn pictures(editor: &PigouneEditor) -> usize {
    let drawing = editor.imp().drawing.borrow();
    drawing.session.document().companions().len()
}

fn settle_until(is_reached: impl Fn() -> bool) {
    let started = std::time::Instant::now();
    while !is_reached() && started.elapsed() < std::time::Duration::from_secs(10) {
        settle(20);
    }
}

fn every<Kind: IsA<gtk::Widget>>(inside: &gtk::Widget, found: &mut Vec<Kind>) {
    if let Some(wanted) = inside.downcast_ref::<Kind>() {
        found.push(wanted.clone());
    }
    let mut child = inside.first_child();
    while let Some(widget) = child {
        every(&widget, found);
        child = widget.next_sibling();
    }
}

fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

pub fn every_detail_test() {
    a_long_layer_name_is_shortened_and_leaves_the_panel_as_wide();
    a_layer_name_being_typed_is_kept_when_saving();
    enter_reaches_the_row_of_the_panel_that_has_the_focus();
    a_picture_that_arrives_during_a_move_is_placed_after_it();
    a_picture_that_arrives_while_a_crop_is_drawn_waits_for_it();
    a_bracket_typed_with_altgr_is_still_one_under_shift();
    undoing_while_a_shape_is_drawn_takes_nothing_else_away();
    nothing_is_selected_after_undoing_in_the_crop_tool();
    a_picked_color_never_reaches_an_annotation_without_a_color();
    a_picking_interrupted_by_the_system_leaves_the_next_press_alone();
    a_resumed_background_is_offered_again();
    the_row_of_the_backdrop_keeps_the_focus_once_it_is_added();
    the_focus_stays_on_the_eye_of_the_same_layer();
    the_menu_of_an_annotation_keeps_the_group_it_belongs_to();
}

fn the_menu_of_an_annotation_keeps_the_group_it_belongs_to() {
    let (window, editor) = shown(document(vec![
        shape(&RECTANGLE, 10.0),
        shape(&RECTANGLE, 30.0),
        shape(&RECTANGLE, 50.0),
    ]));
    let ids: Vec<u32> = editor
        .imp()
        .drawing
        .borrow()
        .session
        .document()
        .objects
        .iter()
        .map(|object| object.id)
        .collect();
    let chosen = || editor.imp().drawing.borrow().session.selection();
    editor.layer_action(LayerAction::Select(ids[0]));
    editor.layer_action(LayerAction::Gather(ids[1]));
    editor.aim_the_menu_at(ids[0]);
    assert_eq!(chosen().len(), 2, "the group is kept");
    editor.aim_the_menu_at(ids[2]);
    assert_eq!(chosen(), [ids[2]], "another annotation is chosen alone");
    window.destroy();
}

fn a_long_layer_name_is_shortened_and_leaves_the_panel_as_wide() {
    const LONG: &str = "The button that sends the message to every member of the team at once";
    let (window, editor) = shown(document(vec![
        shape(&RECTANGLE, 10.0),
        shape(&RECTANGLE, 30.0),
    ]));
    let widths = || {
        let imp = editor.imp();
        let list = imp.layers_list.measure(gtk::Orientation::Horizontal, -1).0;
        (list, imp.layers_scroller.width())
    };
    settle_until(|| editor.imp().layers_scroller.width() > 200);
    let before = widths();
    assert!(before.1 > 200, "the list is laid out: {before:?}");
    let id = editor.imp().drawing.borrow().session.document().objects[0].id;
    editor.layer_action(LayerAction::Rename(id, Some(LONG.to_owned())));
    let names = || {
        let mut found = Vec::<gtk::EditableLabel>::new();
        every(editor.upcast_ref(), &mut found);
        found
    };
    settle_until(|| names().iter().all(|name| name.width() > 0));
    let names = names();
    assert_eq!(widths(), before);
    let long = names
        .iter()
        .find(|name| name.text() == LONG)
        .expect("the whole name is kept");
    assert!(crate::shown_name::is_shortened(long));
    let others = names.iter().filter(|name| name.text() != LONG);
    assert!(
        others
            .clone()
            .all(|name| !crate::shown_name::is_shortened(name))
    );
    assert_eq!(others.count(), 1);
    long.start_editing();
    settle(100);
    assert_eq!(long.text(), LONG);
    assert_eq!(widths(), before, "nor while it is typed");
    long.stop_editing(false);
    window.destroy();
}

fn a_layer_name_being_typed_is_kept_when_saving() {
    let (window, editor) = shown(document(vec![shape(&RECTANGLE, 10.0)]));
    let mut labels = Vec::<gtk::EditableLabel>::new();
    every(editor.upcast_ref(), &mut labels);
    let label = labels.first().expect("the name of the layer");
    label.start_editing();
    settle(50);
    label.set_text("Address");
    editor.commit_what_is_typed();
    settle(50);
    let drawing = editor.imp().drawing.borrow();
    let object = &drawing.session.document().objects[0];
    assert_eq!(object.state.name.as_deref(), Some("Address"));
    assert!(drawing.session.is_modified());
    drop(drawing);
    window.destroy();
}

fn enter_reaches_the_row_of_the_panel_that_has_the_focus() {
    let (window, editor) = shown(document(vec![shape(&TEXT, 10.0)]));
    select(&editor, 1);
    let mut rows = Vec::<gtk::ListBoxRow>::new();
    every(editor.imp().panel.upcast_ref(), &mut rows);
    let rows: Vec<_> = rows
        .into_iter()
        .filter(|row| row.is::<adw::SwitchRow>() || row.is::<adw::ComboRow>())
        .filter(WidgetExt::is_mapped)
        .collect();
    assert!(!rows.is_empty(), "the settings of a text");
    for row in rows {
        assert!(row.grab_focus());
        let sent = editor.handle_key(gdk::Key::Return, NONE);
        assert!(
            editor.imp().text_edit.get().is_none(),
            "the text was opened"
        );
        assert_eq!(sent, glib::Propagation::Proceed);
    }
    window.destroy();
}

fn a_picture_that_arrives_during_a_move_is_placed_after_it() {
    for usage in [PictureUse::Placed, PictureUse::Background] {
        let (window, editor) = shown(dressed(document(vec![shape(&RECTANGLE, 10.0)])));
        select(&editor, 1);
        let expected = editor.expect_picture(usage);
        editor.handle_pointer(PointerEvent::Press(at(10.0, 30.0)));
        editor.handle_pointer(PointerEvent::Drag(at(30.0, 40.0)));
        let used = std::rc::Rc::new(std::cell::Cell::new(None));
        let (receiver, answer) = (editor.clone(), used.clone());
        glib::spawn_future_local(async move {
            let picture = texture([200, 10, 10, 255]);
            answer.set(Some(receiver.use_picture(&picture, &expected).await));
            receiver.picture_settled();
        });
        settle(400);
        assert_eq!(used.get(), None, "the picture waits for the gesture");
        editor.handle_pointer(PointerEvent::Release(at(30.0, 40.0)));
        settle_until(|| used.get().is_some());
        assert_eq!(used.get(), Some(true));
        assert_eq!(pictures(&editor), 1, "the chosen picture is there");
        assert!(editor.undo(), "the picture leaves first");
        assert_eq!(count(&editor), 1);
        assert!(editor.undo(), "then the move");
        assert!(!editor.imp().drawing.borrow().session.can_undo());
        window.destroy();
    }
}

fn a_picture_that_arrives_while_a_crop_is_drawn_waits_for_it() {
    let (window, editor) = shown(AnnotationDocument::default());
    let expected = editor.expect_picture(PictureUse::Placed);
    editor.choose_tool(EditorTool::Crop);
    editor.handle_pointer(PointerEvent::Press(at(20.0, 20.0)));
    editor.handle_pointer(PointerEvent::Drag(at(90.0, 70.0)));
    let receiver = editor.clone();
    glib::spawn_future_local(async move {
        let picture = texture([200, 10, 10, 255]);
        receiver.use_picture(&picture, &expected).await;
        receiver.picture_settled();
    });
    settle(400);
    assert!(editor.is_cropping(), "the frame was taken away");
    editor.handle_pointer(PointerEvent::Release(at(90.0, 70.0)));
    settle(300);
    assert!(editor.is_cropping(), "the frame waits to be applied");
    editor.finish_cropping(true);
    settle_until(|| pictures(&editor) == 1);
    assert_eq!(pictures(&editor), 1);
    assert!(editor.imp().drawing.borrow().session.crop().is_some());
    window.destroy();
}

fn a_bracket_typed_with_altgr_is_still_one_under_shift() {
    let both = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK;
    let french = [gdk::Key::bracketright, gdk::Key::notequal];
    let seen = |key, modifiers| bracket_under_shift(key, &french, modifiers);
    assert_eq!(seen(gdk::Key::notequal, both), gdk::Key::bracketright);
    assert_eq!(seen(gdk::Key::degree, both), gdk::Key::degree);
    let control = gdk::ModifierType::CONTROL_MASK;
    assert_eq!(seen(gdk::Key::notequal, control), gdk::Key::notequal);
    let bulgarian = [gdk::Key::bracketleft, gdk::Key::bracketright];
    let seen = |key| bracket_under_shift(key, &bulgarian, both);
    assert_eq!(seen(gdk::Key::bracketright), gdk::Key::bracketright);
    assert_eq!(seen(gdk::Key::bracketleft), gdk::Key::bracketleft);
}

fn undoing_while_a_shape_is_drawn_takes_nothing_else_away() {
    let (window, editor) = shown(AnnotationDocument::default());
    editor.choose_tool(EditorTool::Rectangle);
    editor.handle_pointer(PointerEvent::Press(at(10.0, 10.0)));
    editor.handle_pointer(PointerEvent::Drag(at(60.0, 60.0)));
    editor.handle_pointer(PointerEvent::Release(at(60.0, 60.0)));
    assert_eq!(count(&editor), 1);
    editor.choose_tool(EditorTool::Rectangle);
    editor.handle_pointer(PointerEvent::Press(at(100.0, 10.0)));
    editor.handle_pointer(PointerEvent::Drag(at(150.0, 60.0)));
    editor.handle_key(gdk::Key::z, gdk::ModifierType::CONTROL_MASK);
    editor.handle_pointer(PointerEvent::Release(at(150.0, 60.0)));
    assert_eq!(count(&editor), 2, "the first shape was lost");
    window.destroy();
}

fn nothing_is_selected_after_undoing_in_the_crop_tool() {
    let (window, editor) = shown(document(vec![shape(&RECTANGLE, 10.0)]));
    select(&editor, 1);
    editor.handle_key(gdk::Key::Right, NONE);
    editor.choose_tool(EditorTool::Crop);
    assert!(editor.undo());
    assert_eq!(selected(&editor), None);
    editor.handle_key(gdk::Key::Delete, NONE);
    assert_eq!(count(&editor), 1);
    window.destroy();
}

fn a_picked_color_never_reaches_an_annotation_without_a_color() {
    let (window, editor) = shown(document(vec![shape(&RECTANGLE, 10.0), shape(&BLUR, 90.0)]));
    select(&editor, 1);
    editor.start_picking("color");
    select(&editor, 2);
    editor.handle_pointer(PointerEvent::Press(at(5.0, 5.0)));
    editor.handle_pointer(PointerEvent::Release(at(5.0, 5.0)));
    let drawing = editor.imp().drawing.borrow();
    let blur = drawing.session.shape_of(2).expect("the blur");
    assert_eq!(blur.options.get("color"), None);
    assert!(!drawing.session.can_undo(), "nothing was changed");
    drop(drawing);
    window.destroy();
}

fn a_picking_interrupted_by_the_system_leaves_the_next_press_alone() {
    let (window, editor) = shown(document(vec![shape(&RECTANGLE, 10.0)]));
    select(&editor, 1);
    editor.start_picking("color");
    editor.handle_pointer(PointerEvent::Press(at(100.0, 100.0)));
    editor.handle_pointer(PointerEvent::Cancel);
    editor.handle_pointer(PointerEvent::Press(at(150.0, 100.0)));
    editor.handle_pointer(PointerEvent::Release(at(150.0, 100.0)));
    assert_eq!(selected(&editor), None, "a press on nothing deselects");
    window.destroy();
}

fn a_resumed_background_is_offered_again() {
    let (window, editor) = shown(dressed(AnnotationDocument::default()));
    let context = glib::MainContext::default();
    let expected = editor.expect_picture(PictureUse::Background);
    assert!(context.block_on(editor.use_picture(&texture([9, 9, 200, 255]), &expected)));
    editor.picture_settled();
    let resumed = editor.imp().drawing.borrow().session.document().clone();
    let companions = editor.imp().companions.borrow().clone();
    let nothing = AnnotationDocument::default();
    editor.open_item_with(
        asset(),
        &texture([46, 160, 67, 255]),
        nothing.clone(),
        companions,
        "Rocket (annotated).png".to_owned(),
    );
    let folder = std::env::temp_dir();
    let draft = ItemDraft::of(&folder, &described(), &nothing);
    editor.guard_the_item_with(draft, Some(resumed));
    let offered = editor.imp().offered_pictures.borrow().clone();
    editor.forget_the_item_draft();
    assert!(
        matches!(offered.as_slice(), [Background::Picture { .. }]),
        "{offered:?}"
    );
    let dressing = editor.imp().drawing.borrow().session.dressing().cloned();
    assert_eq!(
        dressing.map(|kept: Dressing| kept.background),
        Some(offered[0])
    );
    window.destroy();
}

fn described() -> Asset {
    Asset {
        id: asset(),
        display_name: "Rocket".to_owned(),
        original_file_name: "rocket.png".to_owned(),
        stored_path: std::path::PathBuf::from("originals/rocket.png"),
        format: AssetFormat::Png,
        dimensions: None,
        byte_size: 1,
        content_hash: "abc".to_owned(),
        is_animated: false,
        embedded_sizes: Vec::new(),
        added_at_unix_ms: 0,
        file_created_at_unix_ms: None,
        file_modified_at_unix_ms: None,
        trashed_at_unix_ms: None,
        is_favorite: false,
        note: String::new(),
        source_url: String::new(),
        license: String::new(),
        author: String::new(),
        colors: Vec::new(),
    }
}

fn the_row_of_the_backdrop_keeps_the_focus_once_it_is_added() {
    let (window, editor) = shown(document(vec![shape(&RECTANGLE, 10.0)]));
    let last_row = || {
        let mut rows = Vec::<gtk::ListBoxRow>::new();
        every(editor.imp().layers_scroller.get().upcast_ref(), &mut rows);
        rows.pop().expect("the row of the backdrop")
    };
    let row = last_row();
    assert!(row.grab_focus());
    row.emit_activate();
    settle(400);
    assert_ne!(row, last_row(), "the list is made again");
    let focus = gtk::prelude::GtkWindowExt::focus(&window);
    assert_eq!(focus, Some(last_row().upcast()), "the focus went away");
    assert_eq!(editor.imp().active_tool.get(), EditorTool::Backdrop);
    window.destroy();
}

fn the_focus_stays_on_the_eye_of_the_same_layer() {
    let shapes = vec![
        shape(&RECTANGLE, 10.0),
        shape(&RECTANGLE, 60.0),
        shape(&RECTANGLE, 110.0),
    ];
    let (window, editor) = shown(document(shapes));
    let eye_of = |place: usize| {
        let mut rows = Vec::<gtk::ListBoxRow>::new();
        let layers = editor.imp().layers_scroller.get();
        every(layers.upcast_ref(), &mut rows);
        let mut buttons = Vec::<gtk::Button>::new();
        every(rows[place].upcast_ref(), &mut buttons);
        buttons.first().expect("the eye").clone()
    };
    let eye = eye_of(1);
    assert!(eye.grab_focus());
    eye.emit_clicked();
    settle(200);
    let focus = gtk::prelude::GtkWindowExt::focus(&window);
    assert_eq!(focus, Some(eye_of(1).upcast()), "the focus went away");
    window.destroy();
}
