use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use adw::subclass::prelude::*;
use pigoune_core::annotations::CaptureLayout;
use pigoune_core::{
    AddedPeriod, AssetFilter, AssetId, AssetState, AssetView, Beside, CollectionCommand,
    CollectionId, Dimensions, Library, Tag, TagCommand, TextField,
};

use super::PigouneWindow;
use super::opening_tests::{Folder, Rig, fixture, library_with, pump, rig};
use crate::asset_details::playing_tests::is_playing;
use crate::asset_object::PigouneAssetObject;
use crate::asset_preview::redraw_tests::{
    a_redraw_waiting_for_an_image_is_forgotten_with_it, title_of,
};
use crate::drag_content::DraggedAssets;
use crate::editor::PictureUse;
use crate::editor::panel_tests::{draw_a_rectangle, options_and_whole_heights, undo_everything};
use crate::export_as_dialog::ExportedAssets;
use crate::new_picture::NewPicture;
use crate::screenshot::{ScreenshotOutcome, Shot};
use crate::settings;
use crate::tag_editor::{PigouneTagEditor, SharedTag};

const ISOLATED_CACHE: &str = "XDG_CACHE_HOME";
const ISOLATED_DATA: &str = "XDG_DATA_HOME";
const SHARED_DISPLAY: &str = "BROADWAY_DISPLAY";
const FIRST_DISPLAY_PORT: u16 = 8080;
const CHILD_FLAG: &str = "PIGOUNE_BEHAVIOUR_TESTS_CHILD";
const CHOSEN_TEST: &str = "PIGOUNE_BEHAVIOUR_TEST";
const PROOF: &str = "BEHAVIOUR TEST RAN:";
const SHORT: Duration = Duration::from_millis(60);
const LONG: Duration = Duration::from_millis(600);
const LONGEST_WAIT: Duration = Duration::from_secs(20);
const PICTURES: [&str; 3] = ["red-dot.png", "blue-photo.jpg", "navy-tile.bmp"];

fn ids(window: &PigouneWindow) -> Vec<AssetId> {
    let library = window.imp().library.borrow();
    library
        .as_ref()
        .expect("a library is open")
        .visible_assets_in(AssetView::All)
        .expect("assets are listed")
        .iter()
        .map(|asset| asset.id)
        .collect()
}

fn opened(folder: &Folder) -> Rig {
    opened_with(folder, &PICTURES)
}

fn opened_with(folder: &Folder, pictures: &[&str]) -> Rig {
    let rig = rig();
    rig.window
        .show_library(library_with(folder, "Behaviour", "Alpha", pictures));
    pump(SHORT);
    rig
}

fn count_relation_requests(window: &PigouneWindow) -> Rc<Cell<u32>> {
    let requests = Rc::new(Cell::new(0));
    let counted = requests.clone();
    window
        .imp()
        .asset_grid
        .connect_relations_provider(Rc::new(move |_| {
            counted.set(counted.get() + 1);
            HashMap::new()
        }));
    requests
}

fn choosing_images_never_reads_the_tags_of_the_whole_library_again() {
    let folder = Folder::new("relations");
    let rig = opened(&folder);
    let window = &rig.window;
    settings::store_string(window.settings(), settings::SORT_CRITERION, "tags");
    pump(SHORT);
    let requests = count_relation_requests(window);

    for id in ids(window) {
        window.imp().asset_grid.select_asset(id);
        pump(SHORT);
    }

    assert_eq!(requests.get(), 0, "a selection changes no tag");
}

fn removing_a_tag_puts_the_images_sorted_by_tag_back_in_order() {
    let folder = Folder::new("untag");
    let rig = opened(&folder);
    let window = &rig.window;
    settings::store_string(window.settings(), settings::SORT_CRITERION, "tags");
    let assets = ids(window);
    window.imp().asset_grid.select_assets(&assets[..1]);
    window.add_tags_to_selected(vec!["kept".to_owned()]);
    pump(SHORT);
    let tag = {
        let library = window.imp().library.borrow();
        library.as_ref().expect("open").tags().expect("tags")[0].id
    };
    let requests = count_relation_requests(window);

    window.remove_tag_from_selected(tag);

    assert!(requests.get() > 0, "the order follows the removal at once");
}

fn the_tag_editor_stays_short_whatever_the_number_of_tags() {
    let folder = Folder::new("many-tags");
    let mut library = library_with(&folder, "Many", "Alpha", &PICTURES[..1]);
    let asset = library.visible_assets().expect("assets")[0].id;
    let _rig = rig();
    let height_with = |tags: Vec<Tag>| {
        let editor = PigouneTagEditor::default();
        let shared = tags
            .iter()
            .cloned()
            .map(|tag| SharedTag {
                tag,
                carried_by: 1,
                out_of: 2,
            })
            .collect();
        editor.show_tags(shared, tags);
        editor.measure(gtk::Orientation::Vertical, 300).1
    };
    let none = height_with(Vec::new());
    let mut names = Vec::new();
    for number in 0..80 {
        names.push(TagCommand::Add {
            assets: vec![asset],
            name: format!("label-{number}"),
        });
    }
    library
        .apply_tag_command(&TagCommand::Batch(names))
        .expect("the tags are added");
    let tags = library.tags().expect("tags");
    assert_eq!(tags.len(), 80);

    let two = height_with(tags[..2].to_vec());
    let many = height_with(tags);

    assert!(none < 50, "an empty field stays one line high: {none}");
    assert!(two < 145, "a few tags keep their usual room: {two}");
    assert!(many <= 260, "the field scrolls instead of growing: {many}");
}

fn a_typed_tag_reuses_the_one_that_exists_in_a_branch() {
    let folder = Folder::new("typed-tags");
    let mut library = library_with(&folder, "Typed", "Alpha", &PICTURES[..1]);
    let asset = library.visible_assets().expect("assets")[0].id;
    let _rig = rig();
    for name in ["animals/cat", "animals/birds", "games/birds"] {
        library
            .apply_tag_command(&TagCommand::Add {
                assets: vec![asset],
                name: name.to_owned(),
            })
            .expect("the tag is added");
    }
    let tags = library.tags().expect("tags");
    let editor = PigouneTagEditor::default();
    editor.show_tags(Vec::new(), tags);
    let window = gtk::Window::builder().child(&editor).build();
    window.present();
    editor.focus_entry();
    pump(LONG);
    let added = Rc::new(RefCell::new(Vec::new()));
    editor.connect_added({
        let added = added.clone();
        move |names| added.borrow_mut().extend(names)
    });
    let entry = editor.imp().entry.get().expect("an entry").clone();
    let typed = |text: &str| {
        entry.set_text(text);
        pump(SHORT);
        (added.take(), entry.text().to_string())
    };
    let done = |name: &str| (vec![name.to_owned()], String::new());

    assert_eq!(typed("cat "), done("animals/cat"));
    assert_eq!(typed("cat,"), done("animals/cat"));
    assert_eq!(typed("animals "), done("animals"));
    assert_eq!(typed("dog "), done("dog"));
    assert_eq!(typed("birds,"), (Vec::new(), "birds ".to_owned()));
    assert_eq!(
        *editor.imp().offers.borrow(),
        ["animals/birds", "games/birds"]
    );
    let popover = editor.imp().popover.get().expect("a list").clone();
    assert!(popover.is_visible(), "the branches are offered at once");
    assert_eq!(
        typed("birds dog ca"),
        (vec!["dog".to_owned()], "birds ca".to_owned())
    );

    let row = editor
        .imp()
        .suggestions
        .get()
        .and_then(|list| list.row_at_index(1))
        .expect("the second branch is offered");
    row.emit_activate();
    pump(SHORT);

    assert_eq!(added.take(), ["games/birds"]);
    assert_eq!(entry.text(), "ca", "what was typed next is kept");
    window.destroy();
}

fn picture() -> gtk::gdk::Texture {
    gtk::gdk::Texture::from_filename(fixture("blue-photo.jpg")).expect("the picture is decoded")
}

fn trashed(window: &PigouneWindow) -> usize {
    let library = window.imp().library.borrow();
    library
        .as_ref()
        .expect("a library is open")
        .view_count(AssetView::Trash)
        .expect("the trash is counted")
}

fn open_root(window: &PigouneWindow) -> std::path::PathBuf {
    let library = window.imp().library.borrow();
    library
        .as_ref()
        .expect("a library is open")
        .root()
        .to_path_buf()
}

fn the_editor_keeps_its_drawing_and_leaves_the_hidden_images_alone() {
    let folder = Folder::new("editor-actions");
    let other_folder = Folder::new("editor-other");
    let other = library_with(&other_folder, "Other", "Beta", &PICTURES[..1]);
    let other_root = other.root().to_string_lossy().into_owned();
    drop(other);
    let rig = opened(&folder);
    let window = &rig.window;
    let root = open_root(window);
    window.imp().asset_grid.select_asset(ids(window)[0]);
    window.annotate_texture(&picture());
    assert!(window.is_editing());

    let _ = WidgetExt::activate_action(window, "win.trash-selected", None);
    let _ = WidgetExt::activate_action(
        window,
        "win.open-recent-library",
        Some(&other_root.to_variant()),
    );
    pump(SHORT);

    assert_eq!(trashed(window), 0, "the hidden image is left alone");
    assert_eq!(open_root(window), root, "the library stays open");
    assert!(window.is_editing(), "the drawing is still there");

    window.leave_editor();
    WidgetExt::activate_action(window, "win.trash-selected", None).expect("back in reach");
    pump(SHORT);
    assert_eq!(trashed(window), 1, "the actions come back with the grid");
    WidgetExt::activate_action(
        window,
        "win.open-recent-library",
        Some(&other_root.to_variant()),
    )
    .expect("back in reach");
    assert_ne!(open_root(window), root);
}

fn saving_twice_at_once_stores_the_capture_once_and_shows_no_error() {
    let folder = Folder::new("double-save");
    let rig = opened(&folder);
    let window = &rig.window;
    let before = ids(window).len();
    let blank = gtk::gdk::MemoryTexture::new(
        8,
        8,
        gtk::gdk::MemoryFormat::R8g8b8a8,
        &gtk::glib::Bytes::from_owned(vec![90_u8; 256]),
        32,
    );
    window.annotate_texture(blank.upcast_ref());
    let editor = window.imp().editor.get();
    let saves: Vec<_> = (0..2)
        .map(|_| {
            let editor = editor.clone();
            gtk::glib::spawn_future_local(async move { editor.request_save().await })
        })
        .collect();
    let context = gtk::glib::MainContext::default();
    let outcomes: Vec<bool> = saves
        .into_iter()
        .map(|save| context.block_on(save).expect("the save ends"))
        .collect();
    pump(SHORT);

    assert_eq!(outcomes, [true, false]);
    assert_eq!(ids(window).len(), before + 1);
    assert!(window.visible_dialog().is_none(), "no false error is shown");
}

fn closing_the_question_about_an_unsaved_capture_keeps_the_capture() {
    let folder = Folder::new("draft-kept");
    let draft = crate::capture_draft::Draft::standard();
    draft
        .store_original(&picture().save_to_png_bytes())
        .expect("the image is stored");
    draft
        .store_document(&pigoune_core::annotations::AnnotationDocument::default())
        .expect("the annotations are stored");
    let rig = opened(&folder);
    let window = &rig.window;
    let question = window.visible_dialog().expect("the capture is offered");

    question.close();
    pump(SHORT);
    assert!(draft.load().is_some(), "closing decides nothing");

    window.offer_draft();
    let question = window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>()
        .expect("the capture is offered again");
    question.emit_by_name::<()>("response", &[&"discard"]);
    assert!(!draft.has_content(), "discarding is explicit");
    question.force_close();
}

fn undoing_everything_is_kept_in_the_draft_too() {
    let folder = Folder::new("draft-undone");
    let rig = opened(&folder);
    let editor = rig.window.imp().editor.get();
    let draft = crate::capture_draft::Draft::standard();
    rig.window.annotate_texture(&picture());
    draw_a_rectangle(&editor);
    editor.finish_draft();
    let kept = || draft.load().expect("a draft is kept").1.objects.len();
    assert_eq!(kept(), 1);

    undo_everything(&editor);
    editor.finish_draft();

    assert_eq!(kept(), 0, "the drawing that was undone does not come back");
    rig.window.leave_editor();
}

fn the_options_of_the_editor_get_their_share_of_the_panel() {
    let folder = Folder::new("editor-panel");
    let rig = opened(&folder);
    rig.window.set_default_size(1500, 900);
    rig.window.present();
    rig.window.annotate_texture(&picture());
    pump(LONG);

    let (options, whole) = options_and_whole_heights(&rig.window.imp().editor);

    assert!(whole > 300, "the panel is laid out: {whole}");
    assert!(
        options * 2 >= whole,
        "the options get about half of the panel: {options} of {whole}"
    );

    let editor = rig.window.imp().editor.get();
    let moved = options + 40;
    editor.imp().sections_paned.set_position(moved);
    pump(SHORT);
    for key in [gtk::gdk::Key::r, gtk::gdk::Key::t] {
        editor.handle_key(key, gtk::gdk::ModifierType::empty());
        pump(SHORT);
        assert_eq!(options_and_whole_heights(&editor).0, moved, "{key:?}");
    }
    rig.window.leave_editor();
}

fn another_image_never_gets_the_redraw_of_the_previous_one() {
    let folder = Folder::new("redraw");
    let rig = opened_with(&folder, &["dark-circle.svg", "red-dot.png"]);
    let window = &rig.window;
    let drawing = ids(window)
        .into_iter()
        .find(|id| {
            let library = window.imp().library.borrow();
            let asset = library.as_ref().expect("open").asset(*id).expect("read");
            asset.is_some_and(|asset| asset.format.is_vector())
        })
        .expect("the drawing is there");
    window.imp().asset_grid.select_asset(drawing);
    window.open_preview(None);

    a_redraw_waiting_for_an_image_is_forgotten_with_it(&window.imp().asset_preview);

    window.imp().asset_preview.close();
}

fn a_library_opened_during_an_analysis_is_analysed_too() {
    let first_folder = Folder::new("analysis-one");
    let second_folder = Folder::new("analysis-two");
    let rig = rig();
    let window = &rig.window;
    window.show_library(library_with(&first_folder, "One", "Alpha", &PICTURES));
    window.analyse_colors();
    pump(SHORT);
    window.show_library(library_with(&second_folder, "Two", "Beta", &PICTURES));

    let busy_beyond_the_usual_start = crate::analysis_pace::START_DELAY + LONG;
    let opened_at = std::time::Instant::now();
    while opened_at.elapsed() < busy_beyond_the_usual_start {
        window.imp().activity.noticed();
        pump(SHORT);
    }
    assert!(window.analysis_is_pending(), "the analysis waits for calm");
    for _ in 0..50 {
        if !window.analysis_is_pending() {
            break;
        }
        pump(Duration::from_millis(100));
    }

    assert!(!window.analysis_is_pending(), "nothing is left waiting");
}

fn a_tag_opens_from_the_details_while_the_sidebar_hides_the_tags() {
    let folder = Folder::new("hidden-tags");
    let rig = opened(&folder);
    let window = &rig.window;
    window.imp().asset_grid.select_assets(&ids(window)[..1]);
    window.add_tags_to_selected(vec!["hidden".to_owned()]);
    settings::store_bool(window.settings(), settings::SHOW_TAGS, false);
    pump(SHORT);
    let tag = {
        let library = window.imp().library.borrow();
        library.as_ref().expect("open").tags().expect("tags")[0].id
    };

    window.open_tag_from_details(tag);
    pump(SHORT);

    assert_eq!(window.imp().current_view.get(), AssetView::Tag(tag));

    settings::store_bool(window.settings(), settings::SHOW_TAGS, true);
    settings::store_bool(window.settings(), settings::SHOW_TAGS, false);
    assert_eq!(
        window.imp().current_view.get(),
        AssetView::All,
        "hiding the tags leaves the one that was open"
    );
}

fn the_details_leave_one_click_watcher_on_the_window() {
    let folder = Folder::new("watchers");
    let rig = opened(&folder);
    let window = &rig.window;
    window.set_default_size(1500, 900);
    window.present();
    settings::store_bool(window.settings(), settings::PREVIEW_DETAILS, true);
    window.imp().asset_grid.select_assets(&ids(window)[..1]);
    let watchers = || window.observe_controllers().n_items();
    window.open_preview(None);
    pump(SHORT);
    window.imp().asset_preview.close();
    pump(SHORT);
    let before = watchers();

    for _ in 0..3 {
        window.open_preview(None);
        pump(SHORT);
        window.imp().asset_preview.close();
        pump(SHORT);
    }

    assert_eq!(watchers(), before, "nothing piles up on the window");
}

fn an_animation_plays_only_in_details_that_are_shown() {
    let folder = Folder::new("animation");
    let rig = opened_with(&folder, &["spinner.gif"]);
    let window = &rig.window;
    let details = window.imp().asset_details.get();
    window.set_default_size(1500, 900);
    window.present();
    window.imp().grid_header.details_button().set_active(false);
    pump(LONG);
    window.imp().asset_grid.select_assets(&ids(window));
    pump(SHORT);
    assert!(!is_playing(&details), "nobody sees it");

    window.imp().grid_header.details_button().set_active(true);
    pump(LONG);
    assert!(is_playing(&details), "it plays once shown");

    window.imp().grid_header.details_button().set_active(false);
    for _ in 0..30 {
        if !is_playing(&details) {
            break;
        }
        pump(Duration::from_millis(100));
    }
    assert!(!is_playing(&details), "it stops once hidden");
}

fn the_number_of_results_follows_what_leaves_the_grid() {
    let folder = Folder::new("result-count");
    let rig = opened(&folder);
    let window = &rig.window;
    window.imp().search_query.replace("e".to_owned());
    window.refresh_grid();
    assert_eq!(window.imp().query_pills.result_count(), Some(3));

    window.set_trashed(&ids(window)[..1], true);

    assert_eq!(window.imp().query_pills.result_count(), Some(2));
}

fn an_image_that_is_no_longer_a_favorite_leaves_a_smart_collection_of_favorites() {
    let folder = Folder::new("smart-favorites");
    let rig = opened(&folder);
    let window = &rig.window;
    let filter = AssetFilter {
        favorites_only: true,
        ..AssetFilter::default()
    };
    let smart = window
        .change_library(|library| library.create_smart_collection("Loved", &filter))
        .expect("a library is open")
        .expect("the smart collection is created");
    window.imp().asset_grid.select_assets(&ids(window)[..2]);
    window.toggle_favorite();
    window.show_view(AssetView::Smart(smart));
    let shown = || window.imp().asset_grid.count();
    assert_eq!(shown(), 2);
    window.imp().asset_grid.select_assets(&ids(window)[..1]);

    window.toggle_favorite();

    assert_eq!(shown(), 1);
}

fn a_search_from_the_desktop_closes_the_preview() {
    let folder = Folder::new("desktop-search");
    let rig = opened(&folder);
    let window = &rig.window;
    window.imp().asset_grid.select_assets(&ids(window)[..1]);
    window.open_preview(None);
    assert!(window.is_previewing());

    window.apply_reveal(super::Reveal::Search("red".to_owned()));

    assert!(!window.is_previewing(), "the results are in sight");
}

fn quitting_from_the_menu_remembers_the_size_of_the_window() {
    let folder = Folder::new("window-size");
    let rig = opened(&folder);
    let window = &rig.window;
    window.set_default_size(1234, 777);

    let leaves = gtk::glib::MainContext::default().block_on(window.confirm_leaving());

    assert!(leaves);
    assert_eq!(window.settings().int(settings::WINDOW_WIDTH), 1234);
    assert_eq!(window.settings().int(settings::WINDOW_HEIGHT), 777);
}

fn a_name_with_an_ampersand_is_shown_as_it_is() {
    let _rig = rig();
    let row = super::welcome_recent_row("Photos & Co", std::path::Path::new("/nowhere/A & B/x"));

    assert!(!row.uses_markup(), "a name is not markup");
}

fn the_title_of_the_preview_follows_a_new_name() {
    let folder = Folder::new("preview-title");
    let rig = opened(&folder);
    let window = &rig.window;
    window.imp().asset_grid.select_assets(&ids(window)[..1]);
    window.open_preview(None);
    let shown = window.imp().asset_preview.shown_asset().expect("shown");

    window.rename_asset(&shown, "A new name");

    assert_eq!(title_of(&window.imp().asset_preview), "A new name");
}

fn stored_text(window: &PigouneWindow, id: AssetId, field: TextField) -> String {
    let library = window.imp().library.borrow();
    let asset = library.as_ref().expect("open").asset(id).expect("read");
    let asset = asset.expect("the image is there");
    match field {
        TextField::Note => asset.note,
        TextField::SourceUrl => asset.source_url,
        TextField::License => asset.license,
        TextField::Author => asset.author,
    }
}

fn change_text(window: &PigouneWindow, id: AssetId, field: TextField, value: &str) {
    let asset = window
        .imp()
        .asset_grid
        .visible_assets()
        .into_iter()
        .find(|asset| asset.id() == id)
        .expect("the image is shown");
    window.change_asset_text(&asset, field, value);
}

fn undoing_a_note_is_not_cancelled_by_choosing_another_image() {
    let folder = Folder::new("undone-note");
    let rig = opened(&folder);
    let window = &rig.window;
    let assets = ids(window);
    let grid = window.imp().asset_grid.get();
    for field in [
        TextField::Note,
        TextField::SourceUrl,
        TextField::License,
        TextField::Author,
    ] {
        grid.select_asset(assets[0]);
        change_text(window, assets[0], field, "typed");
        grid.select_asset(assets[1]);
        grid.select_asset(assets[0]);

        window.undo();
        grid.select_asset(assets[1]);
        assert_eq!(stored_text(window, assets[0], field), "", "still undone");

        grid.select_asset(assets[0]);
        window.redo();
        grid.select_asset(assets[1]);
        assert_eq!(stored_text(window, assets[0], field), "typed", "redone");
    }
}

fn undoing_a_name_or_a_tag_shows_in_the_details() {
    let folder = Folder::new("undone-details");
    let rig = opened(&folder);
    let window = &rig.window;
    let assets = ids(window);
    let grid = window.imp().asset_grid.get();
    let details = window.imp().asset_details.get();
    grid.select_asset(assets[0]);
    let before = details.typed_name();
    let asset = grid.selected_assets()[0].clone();
    window.rename_asset(&asset, "Another name");
    assert_eq!(details.typed_name(), "Another name");
    window.undo();
    assert_eq!(details.typed_name(), before);

    window.add_tags_to_selected(vec!["passing".to_owned()]);
    assert_eq!(details.tags_shown(), 1);
    window.undo();
    assert_eq!(details.tags_shown(), 0);
    window.redo();
    assert_eq!(details.tags_shown(), 1);
}

fn the_favorite_button_of_a_selection_says_what_it_does() {
    let folder = Folder::new("group-favorite");
    let rig = opened(&folder);
    let window = &rig.window;
    let grid = window.imp().asset_grid.get();
    let details = window.imp().asset_details.get();
    grid.select_assets(&ids(window));
    let adding = details.group_favorite_label();

    window.toggle_favorite();
    let removing = details.group_favorite_label();
    assert_ne!(adding, removing);

    window.undo();
    assert_eq!(details.group_favorite_label(), adding, "after an undo");

    window.drop_assets_on_favorites(&ids(window));
    assert_eq!(details.group_favorite_label(), removing, "after a drop");

    let star = grid.visible_assets()[0].clone();
    window.toggle_favorite_of(&[star]);
    assert_eq!(details.group_favorite_label(), adding, "after a star");
}

fn a_note_being_typed_is_kept_when_the_window_is_left() {
    let folder = Folder::new("typed-note");
    let rig = opened(&folder);
    let window = &rig.window;
    let first = ids(window)[0];
    window.imp().asset_grid.select_asset(first);
    window.imp().asset_details.type_note("half a thought");

    let leaves = gtk::glib::MainContext::default().block_on(window.confirm_leaving());

    assert!(leaves);
    assert_eq!(
        stored_text(window, first, TextField::Note),
        "half a thought"
    );
}

fn closing_the_window_keeps_the_note_being_typed() {
    let folder = Folder::new("closed-note");
    let rig = opened(&folder);
    let window = &rig.window;
    let root = open_root(window);
    let first = ids(window)[0];
    window.present();
    pump(SHORT);
    window.imp().asset_grid.select_asset(first);
    window.imp().asset_details.type_note("last words");

    window.close();
    pump(SHORT);

    window.imp().library.replace(None);
    let library = pigoune_core::Library::open(&root).expect("the library opens again");
    let asset = library.asset(first).expect("read").expect("there");
    assert_eq!(asset.note, "last words");
}

fn a_waiting_capture() -> crate::capture_draft::Draft {
    let draft = crate::capture_draft::Draft::standard();
    draft
        .store_original(&picture().save_to_png_bytes())
        .expect("the image is stored");
    draft
        .store_document(&pigoune_core::annotations::AnnotationDocument::default())
        .expect("the annotations are stored");
    draft
}

fn a_new_capture_never_erases_the_one_that_waits() {
    let folder = Folder::new("draft-waiting");
    let draft = a_waiting_capture();
    let rig = opened(&folder);
    let window = &rig.window;
    let ask = || {
        let asking = window.clone();
        let asked = gtk::glib::spawn_future_local(async move {
            asking
                .annotate_new_picture(&NewPicture::from(picture()))
                .await;
        });
        pump(SHORT);
        pump_until(|| window.visible_dialog().is_some());
        let question = window
            .visible_dialog()
            .and_downcast::<adw::AlertDialog>()
            .expect("the waiting capture is asked about");
        (question, asked)
    };

    let (question, asked) = ask();
    assert!(!window.is_editing(), "nothing opens before the answer");
    question.close();
    let answered = gtk::glib::MainContext::default().block_on(asked);
    answered.expect("the answer is heard");
    assert!(!window.is_editing(), "the new picture gives way");
    assert!(draft.load().is_some(), "the waiting capture is kept");

    let (question, _) = ask();
    question.emit_by_name::<()>("response", &[&"discard"]);
    question.force_close();
    pump(LONG);
    assert!(
        window.is_editing(),
        "the new picture opens after the answer"
    );
    window.leave_editor();
}

fn annotating_twice_keeps_the_first_strokes() {
    let folder = Folder::new("annotate-twice");
    let rig = opened(&folder);
    let window = &rig.window;
    let first = ids(window)[0];
    window.imp().asset_grid.select_asset(first);
    let mut late = Box::pin(window.annotate_selected());
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(std::future::Future::poll(late.as_mut(), &mut context).is_pending());

    let main = gtk::glib::MainContext::default();
    main.block_on(window.annotate_selected());
    draw_a_rectangle(&window.imp().editor);
    main.block_on(late);

    let editor = window.imp().editor.get();
    assert!(window.is_editing());
    assert!(editor.has_unsaved_item_changes(), "the stroke is there");
    window.leave_editor();
}

fn annotating_gives_way_to_another_library() {
    let folder = Folder::new("annotate-one");
    let other_folder = Folder::new("annotate-two");
    let rig = opened(&folder);
    let window = &rig.window;
    window.imp().asset_grid.select_asset(ids(window)[0]);
    let mut waiting = Box::pin(window.annotate_selected());
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(std::future::Future::poll(waiting.as_mut(), &mut context).is_pending());

    window.show_library(library_with(&other_folder, "Two", "Beta", &PICTURES[..1]));
    gtk::glib::MainContext::default().block_on(waiting);

    assert!(
        !window.is_editing(),
        "the image belongs to the other library"
    );
}

fn quitting_during_an_export_asks_first() {
    let folder = Folder::new("quit-export");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let run = crate::export_progress::ExportRun::start(window, "Export");
    pump(SHORT);
    let left = Rc::new(Cell::new(None));
    let leaving = {
        let (window, left) = (window.clone(), left.clone());
        gtk::glib::spawn_future_local(async move {
            left.set(Some(window.confirm_leaving().await));
        })
    };
    pump(SHORT);
    pump_until(|| window.visible_dialog().is_some());
    let question = window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>()
        .expect("the export is mentioned");
    assert!(window.needs_leave_confirmation());

    question.emit_by_name::<()>("response", &[&"stop"]);
    question.force_close();
    pump(LONG);
    assert!(run.is_canceled(), "the export is asked to stop");
    assert_eq!(left.get(), None, "the end of the export is awaited");

    run.finish();
    let ended = gtk::glib::MainContext::default().block_on(leaving);
    ended.expect("the question is answered");
    assert_eq!(left.get(), Some(true));
}

fn first_of<T: IsA<gtk::Widget>>(inside: &impl IsA<gtk::Widget>) -> Option<T> {
    let mut child = inside.as_ref().first_child();
    while let Some(widget) = child {
        if let Some(found) = widget.downcast_ref::<T>() {
            return Some(found.clone());
        }
        if let Some(found) = first_of::<T>(&widget) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

fn a_name_typed_quickly_chooses_the_place_it_names() {
    let folder = Folder::new("quick-choice");
    let rig = opened(&folder);
    let window = &rig.window;
    let (_, logos) = {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        (
            library.create_collection("Abbeys", None).expect("created"),
            library.create_collection("Logos", None).expect("created"),
        )
    };
    window.present();
    let first = ids(window)[0];
    window.imp().asset_grid.select_asset(first);
    window.ask_collection_for_selected();
    pump(SHORT);
    pump_until(|| window.visible_dialog().is_some());
    let dialog = window.visible_dialog().expect("the places are offered");
    let search = first_of::<gtk::SearchEntry>(&dialog).expect("a search");
    search.set_text("logos");
    search.emit_activate();
    pump(LONG);
    let held = {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("open");
        library.collections_of(first).expect("read")
    };
    assert!(held.contains(&logos), "the image goes where the name says");

    for name in ["alpha", "omega"] {
        window.add_tags_to_selected(vec![name.to_owned()]);
    }
    let chosen = Rc::new(std::cell::RefCell::new(None));
    let all = {
        let library = window.imp().library.borrow();
        library.as_ref().expect("open").tags().expect("tags")
    };
    let omega = all
        .iter()
        .find(|tag| tag.name == "omega")
        .expect("omega")
        .id;
    let choices = all
        .iter()
        .map(|tag| crate::tag_chooser::TagChoice {
            id: Some(tag.id),
            path: crate::shown_path::ShownPath::alone(&tag.name),
        })
        .collect();
    let answer = chosen.clone();
    crate::tag_chooser::present(window, "Tags", choices, move |tag| {
        answer.replace(tag);
    });
    pump(SHORT);
    pump_until(|| window.visible_dialog().is_some());
    let dialog = window.visible_dialog().expect("the tags are offered");
    let search = first_of::<gtk::SearchEntry>(&dialog).expect("a search");
    search.set_text("omega");
    search.emit_activate();
    assert_eq!(*chosen.borrow(), Some(omega));
}

fn an_undo_in_another_library_leaves_the_view_alone() {
    let folder = Folder::new("view-one");
    let other_folder = Folder::new("view-two");
    let rig = opened(&folder);
    let window = &rig.window;
    window.imp().asset_grid.select_assets(&ids(window)[..1]);
    window.add_tags_to_selected(vec!["passing".to_owned()]);
    let tag = {
        let library = window.imp().library.borrow();
        library.as_ref().expect("open").tags().expect("tags")[0].id
    };
    window.go_to_view(AssetView::Tag(tag), Vec::new());
    window.delete_tag(tag, false);
    assert_ne!(window.imp().current_view.get(), AssetView::Tag(tag));

    window.show_library(library_with(&other_folder, "Two", "Beta", &PICTURES));
    window.go_to_view(AssetView::Favorites, Vec::new());
    window.imp().asset_grid.select_assets(&[]);
    let first = ids(window)[0];
    for name in ["one", "two"] {
        window.change_library(|library| {
            library.apply_tag_command(&TagCommand::Add {
                assets: vec![first],
                name: name.to_owned(),
            })
        });
    }
    window.undo();

    assert_eq!(window.imp().current_view.get(), AssetView::Favorites);
}

fn restoring_from_the_preview_restores_the_image_that_is_shown() {
    let folder = Folder::new("restore-shown");
    let rig = opened(&folder);
    let window = &rig.window;
    let assets = ids(window);
    window.set_trashed(&assets, true);
    window.go_to_view(AssetView::Trash, Vec::new());
    window.imp().asset_grid.select_assets(&assets);
    window.open_preview(None);
    let shown = window
        .imp()
        .asset_preview
        .shown_asset()
        .expect("shown")
        .id();

    window.restore_selected();

    assert_eq!(ids(window), [shown], "only the image in sight comes back");
    window.imp().asset_preview.close();
}

fn the_keys_of_the_sidebar_ignore_an_entry_that_has_no_focus() {
    let folder = Folder::new("sidebar-keys");
    let rig = opened(&folder);
    let window = &rig.window;
    window.set_default_size(1500, 900);
    window.present();
    pump(SHORT);
    let logos = {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library.create_collection("Logos", None).expect("created")
    };
    window.go_to_view(AssetView::Collection(logos), Vec::new());
    window.refresh_sidebar();
    pump(SHORT);
    let sidebar = window.imp().sidebar.get();
    let press = |key: gtk::gdk::Key| {
        let list = sidebar.main_list();
        for controller in list.observe_controllers().iter::<gtk::glib::Object>() {
            if let Ok(keys) = controller
                .expect("controllers stay")
                .downcast::<gtk::EventControllerKey>()
            {
                keys.emit_by_name::<bool>(
                    "key-pressed",
                    &[
                        &gtk::glib::translate::IntoGlib::into_glib(key),
                        &0_u32,
                        &gtk::gdk::ModifierType::empty(),
                    ],
                );
            }
        }
        pump(SHORT);
    };
    let focus = |position: u32| {
        for _ in 0..50 {
            sidebar.main_list().grab_focus();
            sidebar.focus_position(position);
            pump(SHORT);
            if sidebar.has_focus_at(position) {
                return;
            }
        }
        panic!("the entry {position} never gets the focus");
    };
    let selected = sidebar.focus_selected();
    focus(selected - 1);
    press(gtk::gdk::Key::Delete);
    assert!(window.visible_dialog().is_none(), "a title deletes nothing");

    focus(selected);
    press(gtk::gdk::Key::Delete);
    assert!(
        window.visible_dialog().is_some(),
        "the entry in focus answers"
    );
}

fn no_shortcut_answers_while_another_one_is_recorded() {
    let _rig = rig();
    let application = gtk::gio::Application::default()
        .and_downcast::<gtk::Application>()
        .expect("the application runs");
    let list = || application.accels_for_action("app.shortcuts").len();
    application.set_accels_for_action("app.shortcuts", &["<Control>question"]);

    crate::shortcuts::suspend(&application);
    assert_eq!(list(), 0);

    crate::shortcuts::apply(&application, &crate::shortcuts::Overrides::default());
    assert_eq!(list(), 1);
}

fn a_wallpaper_follows_the_screen_chosen_while_it_loads() {
    let folder = Folder::new("wallpaper-screen");
    let rig = opened(&folder);
    let screen = |name: &str, width: u32, height: u32| crate::screen_size::ScreenChoice {
        name: name.to_owned(),
        size: pigoune_core::Dimensions::new(width, height).expect("a size"),
        scale: 1.0,
    };
    let source = crate::wallpaper_dialog::WallpaperSource {
        file: fixture("blue-photo.jpg"),
        natural: (64, 64),
        drawn_shape: None,
        name: "photo".to_owned(),
        is_vector: false,
        colors: Vec::new(),
    };
    let screens = vec![screen("wide", 1920, 1080), screen("tall", 1080, 1920)];
    let dialog = crate::wallpaper_dialog::PigouneWallpaperDialog::new(source, (screens, 0), |_| {});
    dialog.present(Some(&rig.window));
    dialog.choose_screen(1);
    pump(LONG);

    let shown = dialog.framed_screen();
    assert!(shown.height > shown.width, "framed for the screen chosen");
    dialog.force_close();
}

fn new_colors_leave_the_preview_open() {
    let folder = Folder::new("colors-preview");
    let rig = opened(&folder);
    let window = &rig.window;
    let first = ids(window)[0];
    let smart = {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library
            .create_smart_collection("Every image", &AssetFilter::default())
            .expect("created")
    };
    window.refresh_sidebar();
    window.go_to_view(AssetView::Smart(smart), Vec::new());
    window.imp().asset_grid.select_asset(first);
    window.open_preview(None);
    assert!(window.is_previewing());

    window.show_new_colors();

    assert!(window.is_previewing(), "looking at an image goes on");
    window.imp().asset_preview.close();
}

fn a_backup_says_everything_whatever_its_name() {
    let _rig = rig();
    let dialog: crate::backup_dialog::PigouneBackupDialog = gtk::glib::Object::new();
    dialog.show_done(&pigoune_core::BackupReport {
        archive: "/nowhere/Photos & <Co>.pigounebackup".into(),
        files: 3,
        bytes: 9,
        unavailable: 1,
        verified: true,
    });

    let shown = dialog.end_description();
    let (_, text, _) = gtk::pango::parse_markup(&shown, '\0').expect("valid markup");
    assert!(text.contains("Photos & <Co>"), "{text}");
}

fn a_result_of_the_desktop_opens_the_last_library() {
    let folder = Folder::new("desktop-closed");
    let library = library_with(&folder, "Closed", "Alpha", &PICTURES);
    let root = library.root().to_path_buf();
    drop(library);
    let rig = rig();
    let window = &rig.window;
    settings::store_bool(window.settings(), settings::REOPEN_LAST_LIBRARY, false);
    settings::store_string(
        window.settings(),
        settings::LAST_LIBRARY_PATH,
        &root.to_string_lossy(),
    );

    window.reveal(super::Reveal::Search("red".to_owned()));
    pump(LONG);

    assert_eq!(open_root(window), root);
    assert_eq!(window.imp().search_query.borrow().as_str(), "red");
}

fn searching_everywhere_can_be_asked_for_again() {
    let folder = Folder::new("search-again");
    let rig = opened(&folder);
    let window = &rig.window;
    let empty = {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library.create_collection("Empty", None).expect("created")
    };
    settings::store_bool(window.settings(), settings::SEARCH_EVERYWHERE, true);
    window.apply_reveal(super::Reveal::Search("red-dot".to_owned()));
    pump(LONG);
    let shown = || window.imp().asset_grid.visible_assets().len();
    assert_eq!(shown(), 1);
    window.show_view(AssetView::Collection(empty));
    pump(SHORT);
    assert_eq!(shown(), 0, "a click looks inside the collection");

    let _ =
        WidgetExt::activate_action(window, "win.search-scope", Some(&"everywhere".to_variant()));
    pump(SHORT);

    assert_eq!(shown(), 1, "everywhere is searched again");
}

fn turned_photo() -> Vec<u8> {
    let photo = std::fs::read(fixture("blue-photo.jpg")).expect("the photo is read");
    let turned = b"\xFF\xE1\x00\x22Exif\0\0II\x2A\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
    [&photo[..2], turned, &photo[2..]].concat()
}

fn a_turned_photo_is_copied_upright_and_the_last_copy_wins() {
    let folder = Folder::new("copy-photo");
    let rig = opened(&folder);
    let window = &rig.window;
    let photo = folder.0.join("phone.jpg");
    let upright = picture();
    let seen = (upright.height(), upright.width());
    assert_ne!(upright.width(), upright.height());
    std::fs::write(&photo, turned_photo()).expect("written");
    let turned = {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        match library.import_file(&photo, None).expect("imported") {
            pigoune_core::ImportOutcome::Imported(id) => id,
            other => panic!("{other:?}"),
        }
    };
    window.refresh_grid();
    let others = ids(window);
    let context = gtk::glib::MainContext::default();
    let copied = || {
        let clipboard = window.clipboard();
        let texture = context
            .block_on(clipboard.read_texture_future())
            .expect("read")
            .expect("a picture");
        (texture.width(), texture.height())
    };
    window.imp().asset_grid.select_asset(turned);
    context.block_on(window.copy_selected());
    assert_eq!(copied(), seen, "as it is seen, not as it is stored");

    let dot = others
        .into_iter()
        .find(|id| *id != turned)
        .expect("another");
    window.imp().asset_grid.select_asset(dot);
    let mut late = Box::pin(window.copy_selected());
    let mut waker = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(std::future::Future::poll(late.as_mut(), &mut waker).is_pending());
    window.imp().asset_grid.select_asset(turned);
    context.block_on(window.copy_selected());
    context.block_on(late);
    assert_eq!(copied(), seen, "the last request is the one kept");
}

fn a_closed_window_gives_its_library_back_even_during_the_analysis() {
    let folder = Folder::new("closed-analysis");
    let rig = opened(&folder);
    let window = &rig.window;
    let root = open_root(window);
    window.present();
    window.analyse_colors();
    pump(SHORT);
    assert!(window.imp().analysing_colors.get(), "the analysis runs");

    window.close();
    pump(SHORT);

    let reopened = Library::open(&root);
    assert!(reopened.is_ok(), "got {:?}", reopened.err());
}

fn a_capture_left_without_any_drawing_is_offered_again() {
    let folder = Folder::new("draft-untouched");
    let rig = opened(&folder);
    let window = &rig.window;
    let draft = crate::capture_draft::Draft::standard();
    window.annotate_texture(&picture());

    window.keep_draft();

    assert!(draft.load().is_some(), "the capture can be resumed");
    window.leave_editor();
    assert!(!draft.has_content(), "leaving the editor forgets it");
}

fn shot_in(path: &std::path::Path) -> Shot {
    let taken = ScreenshotOutcome::Taken(path.to_path_buf());
    gtk::glib::MainContext::default().block_on(Shot::opened(taken, std::time::SystemTime::now()))
}

fn block_the_drafts() -> PathBuf {
    let folder = crate::capture_draft::Draft::standard()
        .folder()
        .to_path_buf();
    crate::capture_draft::Draft::standard().clear();
    std::fs::create_dir_all(folder.parent().expect("a parent folder")).expect("parent");
    std::fs::write(&folder, "in the way").expect("drafts cannot be written");
    folder
}

fn a_capture_that_cannot_be_kept_asks_before_the_window_closes() {
    let folder = Folder::new("draft-refused");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    window.annotate_texture(&picture());
    let blocked = block_the_drafts();

    window.close();
    pump(SHORT);
    pump_until(|| window.visible_dialog().is_some());

    let asked = window.visible_dialog();
    let still_there = window.is_editing() && window.imp().library.borrow().is_some();
    std::fs::remove_file(blocked).expect("drafts can be written again");
    assert!(still_there, "the capture is still on screen");
    let question = asked
        .and_downcast::<adw::AlertDialog>()
        .expect("a question is asked");
    question.force_close();
    pump(SHORT);
    assert!(window.is_editing(), "cancelling keeps the capture");
    window.leave_editor();
}

fn a_capture_that_cannot_be_kept_stays_on_screen_when_the_library_changes() {
    let folder = Folder::new("draft-refused-library");
    let rig = opened(&folder);
    let window = &rig.window;
    window.annotate_texture(&picture());
    let blocked = block_the_drafts();

    window.show_library(library_with(&folder, "Other", "Beta", &PICTURES));

    std::fs::remove_file(blocked).expect("drafts can be written again");
    assert!(window.is_editing(), "the capture is not lost");
    assert!(!window.imp().library_actions_enabled.get());
    window.leave_editor();
    assert!(window.imp().library_actions_enabled.get());
}

fn images_dropped_on_a_collection_leave_no_copy_for_other_applications() {
    let folder = Folder::new("drag-inside");
    let rig = opened(&folder);
    let window = &rig.window;
    let exports = open_root(window).join("cache/export");
    let operations = || {
        std::fs::read_dir(&exports).map_or(0, |entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().is_dir())
                .count()
        })
    };
    let dragged = vec![ids(window)[0]];

    let outside = window.imp().asset_grid.drag_content(dragged.clone());
    assert_eq!(operations(), 1, "a drag outside finds its files");
    drop(outside);
    let inside = window.imp().asset_grid.drag_content(dragged.clone());
    assert_eq!(operations(), 2);
    window.drop_assets_on(AssetView::Favorites, &dragged, false);
    drop(inside);

    assert_eq!(operations(), 1, "only the files dragged outside are kept");
}

fn drag_files_are_ready(grid: &crate::asset_grid::PigouneAssetGrid) -> bool {
    let waiting = grid.imp().drag_preparation.borrow();
    waiting
        .as_ref()
        .is_some_and(|(_, preparation)| preparation.done().is_closed())
}

fn wait_for_the_removal(grid: &crate::asset_grid::PigouneAssetGrid) {
    pump_until(|| {
        grid.drag_given_up()
            .is_some_and(|cleared| cleared.is_closed())
    });
}

fn many_dragged_files_are_prepared_without_holding_the_window() {
    let folder = Folder::new("drag-many");
    crate::drag_files::HOLDS_NOTHING.set(true);
    let rig = rig();
    let window = &rig.window;
    window.show_library(library_of_many(&folder));
    let exports = open_root(window).join("cache/export");
    let kept = || {
        std::fs::read_dir(&exports).map_or(0, |entries| {
            let folders = entries.flatten().filter(|entry| entry.path().is_dir());
            folders.count()
        })
    };
    let dragged = ids(window);
    assert_eq!(dragged.len(), 240);
    let files_of = |content: &gtk::gdk::ContentProvider| -> Vec<std::path::PathBuf> {
        let files = content.value(gtk::gdk::FileList::static_type());
        let files = files.expect("the files are given at once");
        let files = files.get::<gtk::gdk::FileList>().expect("a list of files");
        files.files().iter().filter_map(FileExt::path).collect()
    };

    let grid = &window.imp().asset_grid;
    let once_ready = |assets: &[AssetId]| {
        let start = std::time::Instant::now();
        loop {
            if let Some(content) = grid.drag_content(assets.to_vec()) {
                return content;
            }
            assert!(start.elapsed() < std::time::Duration::from_secs(20));
            pump(std::time::Duration::from_millis(5));
        }
    };

    assert!(
        grid.drag_content(dragged.clone()).is_none(),
        "not ready yet"
    );
    let outside = once_ready(&dragged);
    let formats = outside.formats().union_serialize_mime_types();
    assert!(formats.contain_mime_type("text/uri-list"));
    assert!(formats.contains_type(crate::drag_content::DraggedAssets::static_type()));
    let files = files_of(&outside);
    assert_eq!(files.len(), 240);
    assert!(
        files.iter().all(|file| file.is_file()),
        "every copy is there"
    );
    assert_eq!(kept(), 1);

    let _inside = once_ready(&dragged);
    assert_eq!(kept(), 2);
    window.drop_assets_on(AssetView::Favorites, &dragged[..1], false);
    assert_eq!(kept(), 1, "only the files dragged outside are kept");

    assert!(grid.drag_content(dragged.clone()).is_none());
    grid.give_up_drag_files();
    wait_for_the_removal(grid);
    assert_eq!(kept(), 1, "a button released too early leaves nothing");

    assert!(grid.drag_content(dragged.clone()).is_none());
    pump_until(|| drag_files_are_ready(grid));
    assert_eq!(kept(), 2, "the files are ready");
    grid.give_up_drag_files();
    wait_for_the_removal(grid);
    assert_eq!(kept(), 1, "even when the files were ready");

    grid.select_assets(&dragged[..2]);
    assert!(grid.drag_content(dragged.clone()).is_none());
    grid.escape();
    wait_for_the_removal(grid);
    assert_eq!(kept(), 1, "a drag given up with Escape leaves nothing");
    assert_eq!(
        grid.selected_assets().len(),
        2,
        "and keeps what was selected"
    );
    grid.escape();
    assert!(
        grid.selected_assets().is_empty(),
        "Escape clears the selection when nothing is being dragged"
    );

    let (clearing, given_up) = async_channel::bounded::<()>(1);
    grid.imp().drag_given_up.replace(Some(given_up));
    assert!(grid.drag_content(dragged[..1].to_vec()).is_none());
    pump(SHORT);
    assert!(
        grid.drag_content(dragged[..1].to_vec()).is_none(),
        "the copies given up are removed before new ones are made"
    );
    drop(clearing);
    let _next = once_ready(&dragged[..1]);
    assert_eq!(kept(), 2);

    assert!(grid.drag_content(dragged.clone()).is_none());
    let other = once_ready(&dragged[..120]);
    assert_eq!(files_of(&other).len(), 120, "the last selection is dragged");
    pump(SHORT);
    assert_eq!(kept(), 3, "the copies nobody waits for are removed");
    crate::drag_files::HOLDS_NOTHING.set(false);
}

fn annotated_images(window: &PigouneWindow, folder: &Folder, count: u8) -> Vec<AssetId> {
    let annotated = (0..count)
        .map(|number| {
            let file = folder.0.join(format!("annotated-{number}.png"));
            let shade = [number, 90, 160, 255].repeat(32 * 32);
            let picture = gtk::gdk::MemoryTexture::new(
                32,
                32,
                gtk::gdk::MemoryFormat::R8g8b8a8,
                &gtk::glib::Bytes::from_owned(shade),
                32 * 4,
            );
            std::fs::write(&file, picture.save_to_png_bytes()).expect("written");
            let mut library = window.imp().library.borrow_mut();
            let library = library.as_mut().expect("open");
            library
                .import_with_annotations(&file, &blurred(8.0, 2))
                .expect("imported")
        })
        .collect();
    window.refresh_grid();
    annotated
}

fn renderings_missing(window: &PigouneWindow, images: &[AssetId]) -> usize {
    let library = window.imp().library.borrow();
    library
        .as_ref()
        .expect("open")
        .check_drag_out(images)
        .not_ready
}

fn told() -> Vec<String> {
    super::import_tests::TOASTS.with(|shown| shown.borrow().clone())
}

fn a_refused_drag_prepares_every_annotated_image_for_the_next_one() {
    let folder = Folder::new("drag-annotated");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let images = annotated_images(window, &folder, 12);
    assert_eq!(renderings_missing(window, &images), 12);
    super::import_tests::TOASTS.with(|shown| shown.borrow_mut().clear());

    let grid = &window.imp().asset_grid;
    let refused = grid
        .drag_content(images.clone())
        .expect("still dragged inside Pigoune");
    let formats = refused.formats().union_serialize_mime_types();
    assert!(!formats.contain_mime_type("text/uri-list"));
    assert!(told()[0].contains("still being prepared"), "{:?}", told());

    pump_until(|| renderings_missing(window, &images) == 0);
    assert_eq!(renderings_missing(window, &images), 0, "all are prepared");
    let given = grid.drag_content(images).expect("dragged");
    let formats = given.formats().union_serialize_mime_types();
    assert!(formats.contain_mime_type("text/uri-list"));
}

fn a_drag_released_before_its_files_are_ready_is_explained() {
    let folder = Folder::new("drag-early");
    crate::drag_files::HOLDS_NOTHING.set(true);
    let rig = rig();
    let window = &rig.window;
    window.show_library(library_of_many(&folder));
    let grid = &window.imp().asset_grid;
    super::import_tests::TOASTS.with(|shown| shown.borrow_mut().clear());

    grid.release_the_drag();
    assert!(told().is_empty(), "a plain click says nothing");

    assert!(grid.drag_content(ids(window)).is_none(), "not ready yet");
    grid.release_the_drag();
    assert_eq!(told(), [crate::drag_export::too_early_text()]);
    assert!(grid.imp().drag_preparation.borrow().is_none());
    grid.release_the_drag();
    assert_eq!(told().len(), 1, "said once");

    assert!(grid.drag_content(ids(window)).is_none());
    grid.escape();
    grid.release_the_drag();
    assert_eq!(told().len(), 1, "giving up on purpose needs no explanation");
    wait_for_the_removal(grid);

    assert!(grid.drag_content(ids(window)).is_none());
    pump_until(|| drag_files_are_ready(grid));
    grid.release_the_drag();
    assert_eq!(told().len(), 2, "nothing was dropped although all is ready");
    wait_for_the_removal(grid);
    let exports = open_root(window).join("cache/export");
    let left = std::fs::read_dir(exports).map_or(0, |entries| {
        let folders = entries.flatten().filter(|entry| entry.path().is_dir());
        folders.count()
    });
    assert_eq!(left, 0, "the copies nobody received are removed");

    let (clearing, given_up) = async_channel::bounded::<()>(1);
    grid.imp().drag_given_up.replace(Some(given_up));
    assert!(grid.drag_content(ids(window)).is_none());
    std::fs::remove_dir_all(open_root(window).join("files")).expect("removed");
    drop(clearing);
    pump_until(|| drag_files_are_ready(grid));
    grid.release_the_drag();
    assert_eq!(
        told().last(),
        Some(&crate::drag_export::preparation_text()),
        "the real reason is given"
    );
    assert_eq!(told().len(), 3);
    crate::drag_files::HOLDS_NOTHING.set(false);
}

fn canceling_an_export_stops_the_preparation_of_the_annotated_images() {
    let folder = Folder::new("export-canceled");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let images = annotated_images(window, &folder, 6);
    let destination = folder.0.join("exported");
    std::fs::create_dir_all(&destination).expect("a folder");
    let slot = crate::annotated_files::hold_the_flattening_slot();
    assert!(slot.is_some(), "nothing is being flattened");
    let done = Rc::new(Cell::new(false));
    gtk::glib::spawn_future_local({
        let (window, images) = (window.clone(), images.clone());
        let (destination, done) = (destination.clone(), Rc::clone(&done));
        async move {
            window.export_into(&images, &destination).await;
            done.set(true);
        }
    });
    pump(SHORT);
    pump_until(|| window.visible_dialog().is_some());
    window
        .visible_dialog()
        .and_downcast::<crate::import_progress_dialog::PigouneImportProgressDialog>()
        .expect("the export is shown")
        .request_cancel();
    drop(slot);
    pump_until(|| done.get());

    assert_eq!(renderings_missing(window, &images), 5, "one had begun");
    assert_eq!(std::fs::read_dir(&destination).expect("read").count(), 0);
}

fn copying_the_same_images_again_leaves_the_copy_in_progress_alone() {
    let folder = Folder::new("copy-twice");
    let rig = opened(&folder);
    let window = &rig.window;
    let chosen = ids(window)[..2].to_vec();
    window.imp().asset_grid.select_assets(&chosen);
    let mut waker = std::task::Context::from_waker(std::task::Waker::noop());
    let mut first = Box::pin(window.copy_selected());
    assert!(std::future::Future::poll(first.as_mut(), &mut waker).is_pending());

    let mut again = Box::pin(window.copy_selected());
    assert!(
        std::future::Future::poll(again.as_mut(), &mut waker).is_ready(),
        "the same copy is already on its way"
    );
    let context = gtk::glib::MainContext::default();
    context.block_on(first);
    let files_copied = || {
        let files = context
            .block_on(window.clipboard().read_value_future(
                gtk::gdk::FileList::static_type(),
                gtk::glib::Priority::DEFAULT,
            ))
            .expect("read");
        files.get::<gtk::gdk::FileList>().expect("files").files()
    };
    let before = files_copied();
    assert_eq!(before.len(), 2);

    context.block_on(window.copy_selected());
    let after = files_copied();
    assert_eq!(after.len(), 2);
    assert_ne!(
        before[0].path(),
        after[0].path(),
        "a later copy is a new one"
    );
}

fn what_is_copied_after_images_is_never_replaced_by_them() {
    let folder = Folder::new("copied-after");
    let rig = opened(&folder);
    let window = &rig.window;
    let copies = open_root(window).join("cache/clipboard");
    window.imp().asset_grid.select_assets(&ids(window)[..2]);
    let mut slow = Box::pin(window.copy_selected());
    let mut waker = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(std::future::Future::poll(slow.as_mut(), &mut waker).is_pending());

    window.clipboard().set_text("copied afterwards");
    let context = gtk::glib::MainContext::default();
    context.block_on(slow);

    let text = context.block_on(window.clipboard().read_text_future());
    assert_eq!(text.expect("read").as_deref(), Some("copied afterwards"));
    let left = std::fs::read_dir(&copies).map_or(0, |entries| {
        let folders = entries.flatten().filter(|entry| entry.path().is_dir());
        folders.count()
    });
    assert_eq!(left, 0, "copies nobody received are removed");
}

fn going_back_while_a_capture_is_being_saved_never_loses_it() {
    let folder = Folder::new("save-then-back");
    let rig = opened(&folder);
    let window = &rig.window;
    let before = ids(window).len();
    window.annotate_texture(&large_picture());
    let editor = window.imp().editor.get();
    let saving = editor.clone();
    let mut save = Box::pin(async move { saving.request_save().await });
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(std::future::Future::poll(save.as_mut(), &mut context).is_pending());

    editor.go_back();
    let saved = gtk::glib::MainContext::default().block_on(save);

    assert!(saved, "the capture is saved");
    assert_eq!(ids(window).len(), before + 1);
    assert!(!window.is_editing(), "the editor closes once it is saved");
}

struct ScreenshotRig {
    folder: Folder,
    rig: Rig,
}

impl ScreenshotRig {
    fn new(name: &str) -> Self {
        let folder = Folder::new(name);
        let rig = opened(&folder);
        let it = Self { folder, rig };
        it.only_keep_here(true);
        it
    }

    fn only_keep_here(&self, wanted: bool) {
        crate::settings::store_bool(
            self.rig.window.settings(),
            crate::settings::ONLY_KEEP_SCREENSHOTS_HERE,
            wanted,
        );
    }

    fn shot(&self, name: &str, width: i32, shade: u8) -> PathBuf {
        let bytes = usize::try_from(width).expect("a width") * 4;
        let texture = gtk::gdk::MemoryTexture::new(
            width,
            1,
            gtk::gdk::MemoryFormat::R8g8b8a8,
            &gtk::glib::Bytes::from_owned(vec![shade; bytes]),
            bytes,
        );
        let path = self.folder.0.join(name);
        texture
            .save_to_png(&path)
            .expect("the screenshot is written");
        path
    }
}

fn was_told_that_a_copy_stayed() -> bool {
    last_toast().contains("could not be identified for certain")
}

fn forget_toasts() {
    super::import_tests::TOASTS.with(|shown| shown.borrow_mut().clear());
}

fn a_screenshot_that_cannot_be_opened_stays_on_the_disk() {
    let it = ScreenshotRig::new("screenshot-kept");
    let window = &it.rig.window;
    let draft = crate::capture_draft::Draft::standard();

    it.only_keep_here(false);
    let left_alone = it.shot("left-alone.png", 40, 90);
    window.annotate_screenshot(shot_in(&left_alone));
    pump_until(|| draft.load().is_some());
    window.abandon_what_is_edited();
    pump(SHORT);
    assert!(left_alone.exists(), "the desktop keeps its copy by default");

    it.only_keep_here(true);
    let too_wide = it.shot("wide.png", 8001, 90);
    window.annotate_screenshot(shot_in(&too_wide));
    assert!(!window.is_editing());
    assert!(too_wide.exists(), "the only copy is kept");

    let accepted = it.shot("fine.png", 40, 90);
    window.annotate_screenshot(shot_in(&accepted));
    assert!(window.is_editing());
    assert!(
        accepted.exists(),
        "it is the only copy until a draft exists"
    );
    pump_until(|| !accepted.exists());
    assert!(!accepted.exists(), "nothing is left behind");
    assert!(draft.load().is_some(), "the draft took over");
    window.leave_editor();

    let left_at_once = it.shot("quick.png", 40, 90);
    window.annotate_screenshot(shot_in(&left_at_once));
    window.abandon_what_is_edited();
    pump_until(|| !left_at_once.exists());
    assert!(!left_at_once.exists(), "nothing is left behind either");

    let replaced = it.shot("replaced.png", 40, 90);
    let taken = shot_in(&replaced);
    std::fs::write(&replaced, "something else").expect("written");
    forget_toasts();
    window.annotate_screenshot(taken);
    pump_until(was_told_that_a_copy_stayed);
    assert!(replaced.exists(), "another file is never deleted");
    assert!(was_told_that_a_copy_stayed(), "{}", last_toast());
    window.leave_editor();
    assert!(left_alone.exists() && too_wide.exists());
}

fn a_screenshot_is_kept_when_the_setting_is_turned_off_in_time() {
    let it = ScreenshotRig::new("screenshot-turned-off");
    let window = &it.rig.window;
    let draft = crate::capture_draft::Draft::standard();
    let taken = it.shot("taken.png", 40, 90);
    window.annotate_screenshot(shot_in(&taken));
    it.only_keep_here(false);
    pump_until(|| draft.load().is_some());
    pump(SHORT);
    assert!(draft.load().is_some());
    assert!(taken.exists(), "the setting is read again before deleting");
    window.leave_editor();
}

fn saving_another_picture_never_deletes_an_earlier_screenshot() {
    let it = ScreenshotRig::new("screenshot-replaced");
    let window = &it.rig.window;
    let draft = crate::capture_draft::Draft::standard();
    let blocked = block_the_drafts();
    let first = it.shot("first.png", 40, 90);
    let second = it.shot("second.png", 40, 60);
    window.annotate_screenshot(shot_in(&first));
    pump(SHORT);
    assert!(first.exists(), "no draft holds it");
    std::fs::remove_file(&blocked).expect("drafts can be written again");

    forget_toasts();
    window.annotate_screenshot(shot_in(&second));
    assert!(last_toast().contains("not stored yet"), "{}", last_toast());
    pump_until(|| !second.exists());
    assert!(!second.exists());
    assert!(first.exists(), "nothing holds the first one");
    window.leave_editor();

    let blocked = block_the_drafts();
    window.annotate_screenshot(shot_in(&first));
    pump(SHORT);
    std::fs::remove_file(&blocked).expect("drafts can be written again");
    window.annotate_texture(&picture());
    pump_until(|| draft.load().is_some());
    window.abandon_what_is_edited();
    pump(SHORT);
    assert!(
        first.exists(),
        "a pasted picture does not replace it either"
    );
}

fn an_old_question_never_discards_a_newer_screenshot() {
    let it = ScreenshotRig::new("screenshot-old-question");
    let window = &it.rig.window;
    let draft = crate::capture_draft::Draft::standard();
    let editor = window.imp().editor.get();
    let first = it.shot("first.png", 40, 90);
    let second = it.shot("second.png", 40, 60);
    window.annotate_screenshot(shot_in(&first));
    pump_until(|| !first.exists());
    editor.go_back();
    pump(SHORT);
    pump_until(|| window.visible_dialog().is_some());
    let question = window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>()
        .expect("a question about the first one");

    window.annotate_screenshot(shot_in(&second));
    pump_until(|| !second.exists());
    answer(&question, "discard");
    pump(SHORT);

    assert!(window.is_editing(), "the second one is still on screen");
    assert!(draft.load().is_some(), "and still kept");
    pump(SHORT);
    window.leave_editor();
}

fn a_draft_written_only_when_leaving_still_removes_the_copy() {
    let it = ScreenshotRig::new("screenshot-late-draft");
    let window = &it.rig.window;
    let blocked = block_the_drafts();
    let taken = it.shot("taken.png", 40, 90);
    window.annotate_screenshot(shot_in(&taken));
    pump(SHORT);
    assert!(taken.exists(), "no draft holds it");
    std::fs::remove_file(&blocked).expect("drafts can be written again");
    assert!(window.keep_draft());
    pump_until(|| !taken.exists());
    assert!(!taken.exists(), "the draft took over");
    window.leave_editor();
}

fn a_draft_that_disappeared_is_written_again_before_leaving() {
    let it = ScreenshotRig::new("screenshot-draft-lost");
    let window = &it.rig.window;
    let draft = crate::capture_draft::Draft::standard();
    let taken = it.shot("taken.png", 40, 90);
    window.annotate_screenshot(shot_in(&taken));
    pump_until(|| !taken.exists());
    draft.clear();
    assert!(window.keep_draft());
    assert!(draft.load().is_some(), "the only copy is safe again");
    window.leave_editor();
}

fn a_screenshot_without_a_draft_is_deleted_once_the_library_holds_it() {
    let it = ScreenshotRig::new("screenshot-saved");
    let window = &it.rig.window;
    let before = ids(window).len();
    let blocked = block_the_drafts();
    let taken = it.shot("taken.png", 40, 90);
    window.annotate_screenshot(shot_in(&taken));
    pump(SHORT);
    assert!(taken.exists(), "no draft holds it");

    let editor = window.imp().editor.get();
    let saved = gtk::glib::MainContext::default().block_on(editor.request_save());

    assert!(saved);
    assert_eq!(ids(window).len(), before + 1);
    pump_until(|| !taken.exists());
    std::fs::remove_file(&blocked).expect("drafts can be written again");
    assert!(!taken.exists(), "the library holds it now");
}

fn a_copied_picture_is_given_to_other_applications_the_quick_way() {
    let shown = stripes_of(64);
    let offered = |name: &str| {
        let copy = fixture(name).canonicalize().expect("a real path");
        crate::clipboard_content::provider(
            std::slice::from_ref(&copy),
            Some(&shown),
            std::path::Path::new("/run"),
        )
    };
    let main_loop = gtk::glib::MainContext::default();
    let given = |content: &gtk::gdk::ContentProvider, mime_type: &str| {
        let stream = gtk::gio::MemoryOutputStream::new_resizable();
        main_loop.block_on(content.write_mime_type_future(
            mime_type,
            &stream,
            gtk::glib::Priority::DEFAULT,
        ))?;
        stream.close(gtk::gio::Cancellable::NONE)?;
        Ok::<_, gtk::glib::Error>(stream.steal_as_bytes())
    };

    let pasted = given(&offered("blue-photo.jpg"), "image/png").expect("a PNG is offered");
    let quick = main_loop
        .block_on(crate::image_conversion::quick_png_bytes(&shown))
        .expect("encoded");
    let unlabelled = [&pasted[..33], &pasted[46..]].concat();
    assert!(unlabelled == quick, "it was not given the quick way");
    let as_it_is = given(&offered("red-dot.png"), "image/png").expect("a PNG is offered");
    let file = std::fs::read(fixture("red-dot.png")).expect("read");
    let expected = pigoune_core::png_without_notes(&file).expect("a plain PNG");
    assert!(as_it_is == expected, "a PNG was encoded again");
    let alone = crate::picture_provider::PictureProvider::for_picture(&shown).expect("a picture");
    assert!(given(alone.upcast_ref(), "image/tiff").is_err());
}

fn a_copy_offered_by_its_real_path_is_pasted_as_a_file_not_as_a_picture() {
    let folder = Folder::new("real-paths");
    let rig = opened(&folder);
    let clipboard = rig.window.clipboard();
    let copy = fixture("red-dot.png").canonicalize().expect("a real path");
    let shown = gtk::gdk::Texture::from_filename(&copy).expect("a picture");
    let everything_is_a_document = std::path::Path::new("/");
    let content = crate::clipboard_content::provider(
        std::slice::from_ref(&copy),
        Some(&shown),
        everything_is_a_document,
    );
    clipboard.set_content(Some(&content)).expect("offered");

    let pasted =
        gtk::glib::MainContext::default().block_on(crate::pasted_content::read(&clipboard));

    assert!(
        matches!(&pasted, crate::pasted_content::Pasted::Files(files) if *files == [copy.clone()]),
        "the file itself is pasted"
    );
    let text = gtk::gio::MemoryOutputStream::new_resizable();
    gtk::glib::MainContext::default()
        .block_on(content.write_mime_type_future(
            "text/plain;charset=utf-8",
            &text,
            gtk::glib::Priority::DEFAULT,
        ))
        .expect("a text is offered");
    text.close(gtk::gio::Cancellable::NONE).expect("closed");
    let text = text.steal_as_bytes();
    assert_eq!(
        Some(text.as_ref()),
        copy.to_str().map(str::as_bytes),
        "its path can be pasted in a text"
    );
}

fn unnamed_fields(root: &gtk::Widget) -> Vec<String> {
    let mut unnamed = Vec::new();
    let mut waiting = vec![root.clone()];
    while let Some(widget) = waiting.pop() {
        let is_field = widget.is::<gtk::Scale>()
            || widget.is::<gtk::TextView>()
            || widget.is::<gtk::SpinButton>()
                && widget
                    .ancestor(adw::PreferencesRow::static_type())
                    .is_none();
        let is_named = gtk::test_accessible_has_property(&widget, gtk::AccessibleProperty::Label)
            || gtk::test_accessible_has_relation(&widget, gtk::AccessibleRelation::LabelledBy);
        if is_field && !is_named {
            unnamed.push(format!("{} {}", widget.type_(), widget.widget_name()));
        }
        let mut child = widget.first_child();
        while let Some(current) = child {
            child = current.next_sibling();
            waiting.push(current);
        }
    }
    unnamed
}

fn every_field_has_a_name_for_screen_readers() {
    let folder = Folder::new("named-fields");
    let rig = opened(&folder);
    let window = &rig.window;
    let dialog = crate::export_as_dialog::PigouneExportAsDialog::new(
        crate::image_conversion::ConversionSettings::default(),
        (100, 100),
        ExportedAssets::default(),
        None,
        |_| {},
    );
    window.annotate_texture(&picture());
    draw_a_rectangle(&window.imp().editor);
    pump(SHORT);

    dialog.present(Some(window));
    pump(SHORT);
    let mut unnamed = unnamed_fields(window.upcast_ref());
    unnamed.extend(unnamed_fields(dialog.upcast_ref()));

    assert!(unnamed.is_empty(), "fields without a name: {unnamed:?}");
    window.leave_editor();
}

fn large_picture() -> gtk::gdk::Texture {
    let (width, height) = (3000_i32, 2000_i32);
    let row = usize::try_from(width).expect("a width") * 4;
    let pixels = vec![120_u8; row * usize::try_from(height).expect("a height")];
    gtk::gdk::MemoryTexture::new(
        width,
        height,
        gtk::gdk::MemoryFormat::R8g8b8a8,
        &gtk::glib::Bytes::from_owned(pixels),
        row,
    )
    .upcast()
}

fn saving_once_the_editor_is_closed_shows_no_error() {
    let folder = Folder::new("save-after-close");
    let rig = opened(&folder);
    let window = &rig.window;
    window.annotate_texture(&picture());
    let editor = window.imp().editor.get();
    window.leave_editor();

    let saved = gtk::glib::MainContext::default()
        .block_on(gtk::glib::spawn_future_local(async move {
            editor.request_save().await
        }))
        .expect("the save ends");
    pump(SHORT);

    assert!(!saved);
    assert!(window.visible_dialog().is_none(), "no false error is shown");
}

fn a_note_the_disk_refused_keeps_the_window_open_once() {
    use std::os::unix::fs::PermissionsExt;

    let folder = Folder::new("refused-note");
    let rig = opened(&folder);
    let window = &rig.window;
    let root = open_root(window);
    let first = ids(window)[0];
    window.present();
    pump(SHORT);
    window.imp().asset_grid.select_asset(first);
    let allow = |mode: u32| {
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(mode))
            .expect("the access changes");
    };
    allow(0o555);
    if std::fs::write(root.join("probe"), "x").is_ok() {
        allow(0o755);
        return;
    }
    let details = window.imp().asset_details.get();
    details.type_note("last words");
    details.imp().author_row.set_text("someone");
    details.imp().note_view.grab_focus();
    pump(SHORT);

    window.close();
    pump(SHORT);
    pump_until(|| window.visible_dialog().is_some());
    let stays = window.is_visible();
    let explanations = window.dialogs().n_items();
    let explanation = window.visible_dialog();
    let explained = explanation.is_some();
    let note_buffer = window.imp().asset_details.imp().note_view.buffer();
    let (start, end) = note_buffer.bounds();
    let typed = note_buffer.text(&start, &end, false);
    if let Some(explanation) = explanation {
        explanation.close();
        pump(SHORT);
    }
    details.type_note("other words");
    window.close();
    pump(SHORT);
    let stays_for_others = window.is_visible();
    if let Some(explanation) = window.visible_dialog() {
        explanation.close();
        pump(SHORT);
    }
    window.close();
    pump(SHORT);
    let leaves = !window.is_visible();
    allow(0o755);

    assert!(stays, "the note can still be copied");
    assert!(explained, "the reason is told");
    assert_eq!(explanations, 1, "the reason is told once");
    assert_eq!(typed, "last words");
    assert!(stays_for_others, "words typed since then count too");
    assert!(leaves, "a broken disk never prevents from leaving");
}

fn a_note_the_disk_refused_can_be_written_later() {
    use std::os::unix::fs::PermissionsExt;

    let folder = Folder::new("later-note");
    let rig = opened(&folder);
    let window = &rig.window;
    let root = open_root(window);
    let first = ids(window)[0];
    window.imp().asset_grid.select_asset(first);
    let allow = |mode: u32| {
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(mode))
            .expect("the access changes");
    };
    allow(0o555);
    if std::fs::write(root.join("probe"), "x").is_ok() {
        allow(0o755);
        return;
    }
    window.imp().asset_details.type_note("last words");
    let context = gtk::glib::MainContext::default();

    let first_try = context.block_on(window.confirm_leaving());
    allow(0o755);
    let second_try = context.block_on(window.confirm_leaving());

    assert!(!first_try, "the note would have been lost");
    assert!(second_try);
    assert_eq!(stored_text(window, first, TextField::Note), "last words");
}

fn a_running_backup_is_noticed_behind_another_dialog() {
    let folder = Folder::new("busy-backup");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let backup = crate::backup_dialog::PigouneBackupDialog::new("Behaviour", 0, |_| {
        Err(pigoune_core::LibraryError::StorageFull)
    });
    backup.present(Some(window));
    backup.imp().running.set(true);
    adw::AlertDialog::new(Some("On top"), None).present(Some(window));
    pump(SHORT);

    assert!(window.backup_or_restore_is_running());

    backup.imp().running.set(false);
    assert!(!window.backup_or_restore_is_running());
}

fn a_pasted_picture_goes_where_the_user_was_when_pasting() {
    let folder = Folder::new("paste-target");
    let rig = opened(&folder);
    let window = &rig.window;
    let shown = {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("a library is open");
        library.collection_paths().expect("listed")[0].id
    };
    let count = |window: &PigouneWindow| {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("a library is open");
        library
            .view_count(AssetView::Collection(shown))
            .expect("counted")
    };
    window.go_to_view(AssetView::Collection(shown), Vec::new());
    gtk::prelude::GtkWindowExt::set_focus(window, gtk::Widget::NONE);
    let before = count(window);
    let pixels = gtk::glib::Bytes::from_owned(vec![90_u8; 3 * 4 * 4]);
    let format = gtk::gdk::MemoryFormat::R8g8b8a8;
    let texture = gtk::gdk::MemoryTexture::new(3, 4, format, &pixels, 12);
    window.clipboard().set_texture(&texture);
    let pasting = window.clone();
    let mut paste = Box::pin(async move { pasting.paste().await });
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(std::future::Future::poll(paste.as_mut(), &mut context).is_pending());

    window.go_to_view(AssetView::All, Vec::new());
    gtk::glib::MainContext::default().block_on(paste);

    assert_eq!(count(window), before + 1);
}

fn images_opened_after_a_failed_reopening_are_announced() {
    let folder = Folder::new("failed-reopening");
    let rig = opened(&folder);
    let window = &rig.window;
    window.close_library();
    let missing = std::env::temp_dir().join("unplugged/Missing.pigoune");
    crate::settings::store_string(
        window.settings(),
        crate::settings::LAST_LIBRARY_PATH,
        &missing.to_string_lossy(),
    );
    window.reopen_last_library();
    assert!(window.last_library_is_coming(), "nothing failed yet");
    pump(SHORT);
    pump_until(|| window.visible_dialog().is_some());
    let error = window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>()
        .expect("the failure is explained");

    error.emit_by_name::<()>("response", &[&"close"]);
    error.force_close();
    pump(SHORT);

    assert!(!window.last_library_is_coming(), "the user must be told");
}

fn a_capture_is_offered_again_when_another_library_opens() {
    let folder = Folder::new("capture-switch");
    let rig = opened(&folder);
    let window = &rig.window;
    let draft = crate::capture_draft::Draft::standard();
    window.annotate_texture(&picture());
    draw_a_rectangle(&window.imp().editor);

    window.show_library(library_with(&folder, "Other", "Beta", &PICTURES));

    assert!(draft.load().is_some(), "the capture is not lost");
    let question = window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>()
        .expect("the capture is offered");
    question.emit_by_name::<()>("response", &[&"discard"]);
    question.force_close();
    assert!(!draft.has_content());
}

fn press_with_caps_lock(widget: &gtk::Widget, key: gtk::gdk::Key) -> bool {
    use gtk::glib::translate::IntoGlib;
    widget
        .observe_controllers()
        .iter::<gtk::glib::Object>()
        .flatten()
        .filter_map(|controller| controller.downcast::<gtk::EventControllerKey>().ok())
        .any(|keys| {
            let caps_lock = gtk::gdk::ModifierType::LOCK_MASK;
            keys.emit_by_name::<bool>("key-pressed", &[&key.into_glib(), &0_u32, &caps_lock])
        })
}

fn press_plain(widget: &gtk::Widget, key: gtk::gdk::Key) -> bool {
    use gtk::glib::translate::IntoGlib;
    widget
        .observe_controllers()
        .iter::<gtk::glib::Object>()
        .flatten()
        .filter_map(|controller| controller.downcast::<gtk::EventControllerKey>().ok())
        .any(|keys| {
            let nothing_held = gtk::gdk::ModifierType::empty();
            keys.emit_by_name::<bool>("key-pressed", &[&key.into_glib(), &0_u32, &nothing_held])
        })
}

fn the_arrows_reach_every_tag_of_the_sidebar() {
    use gtk::gdk::Key;
    let folder = Folder::new("tag-arrows");
    let rig = opened(&folder);
    let window = &rig.window;
    window.set_default_size(1500, 900);
    window.present();
    window.imp().asset_grid.select_assets(&ids(window)[..1]);
    let mut tags: Vec<String> = (1..=14).map(|rank| format!("t{rank:02}")).collect();
    tags.push("t03/inside".to_owned());
    window.add_tags_to_selected(tags);
    pump(LONG);
    let sidebar = window.imp().sidebar.get();
    let cloud = first_of::<crate::sidebar_tag_cloud::PigouneSidebarTagCloud>(&sidebar)
        .expect("the tags are shown");
    let pill = |rank: usize| {
        let pill = cloud.imp().pills.borrow()[rank].1.clone();
        pill.upcast::<gtk::Widget>()
    };
    let focus = || gtk::prelude::GtkWindowExt::focus(window);
    let more = cloud.imp().more.get().expect("built").clone();

    assert!(cloud.enter(crate::focus_steps::Step::First));
    assert_eq!(focus(), Some(pill(0)));
    for rank in 1..12 {
        assert!(press_plain(cloud.upcast_ref(), Key::Right));
        assert_eq!(focus(), Some(pill(rank)), "the tag {rank} is skipped");
    }
    press_plain(cloud.upcast_ref(), Key::Right);
    assert_eq!(focus(), Some(more.clone().upcast()));
    press_plain(cloud.upcast_ref(), Key::Right);
    assert_eq!(
        focus(),
        Some(more.clone().upcast()),
        "the end stays the end"
    );

    more.emit_clicked();
    pump(SHORT);
    assert_eq!(cloud.imp().pills.borrow().len(), 14);
    assert_eq!(focus(), Some(more.upcast()), "the keyboard is lost");

    press_plain(cloud.upcast_ref(), Key::Home);
    press_plain(cloud.upcast_ref(), Key::Down);
    let below = focus().expect("a tag");
    let top = |widget: &gtk::Widget| widget.compute_bounds(&cloud).expect("placed").y();
    assert!(top(&below) > top(&pill(0)), "the row below is not reached");

    press_plain(cloud.upcast_ref(), Key::Home);
    press_plain(cloud.upcast_ref(), Key::Up);
    pump(SHORT);
    let left = focus().expect("the entry above");
    assert!(!left.is_ancestor(&cloud), "the keyboard cannot leave");
    assert!(left.is_ancestor(&sidebar));

    let (with_children, button) = cloud.imp().pills.borrow()[2].clone();
    button.grab_focus();
    button.emit_clicked();
    pump(LONG);
    assert_eq!(cloud.imp().level.get(), Some(with_children));
    assert!(
        focus().is_some_and(|focus| focus.is_ancestor(&cloud)),
        "opening a tag with sub-tags loses the keyboard"
    );
    let root = cloud.imp().crumbs.get().expect("built").first_child();
    let root = root.and_downcast::<gtk::Button>().expect("the way back");
    root.grab_focus();
    root.emit_clicked();
    pump(LONG);
    assert_eq!(cloud.imp().level.get(), None);
    assert_eq!(focus(), Some(pill(0)), "the keyboard jumps elsewhere");
}

fn the_plain_keys_still_work_with_caps_lock() {
    let folder = Folder::new("caps-lock");
    let rig = opened(&folder);
    let window = &rig.window;
    let grid = &window.imp().asset_grid;
    for (mode, already) in [("grid", 0), ("list", 1), ("mosaic", 2)] {
        grid.set_view_mode(mode);
        pump(SHORT);
        grid.select_asset(ids(window)[0]);
        let view: gtk::Widget = match mode {
            "list" => first_of::<gtk::ColumnView>(&grid.get())
                .expect("the list")
                .upcast(),
            "mosaic" => first_of::<crate::mosaic_view::PigouneMosaicView>(&grid.get())
                .expect("the mosaic")
                .upcast(),
            _ => grid.imp().grid_view.get().upcast(),
        };

        assert!(press_with_caps_lock(&view, gtk::gdk::Key::Delete), "{mode}");
        pump(SHORT);

        assert_eq!(trashed(window), already + 1, "{mode}");
    }
}

fn a_search_from_the_desktop_is_refused_aloud_while_annotating() {
    let folder = Folder::new("reveal-editing");
    let rig = opened(&folder);
    let window = &rig.window;
    window.annotate_texture(&picture());

    window.reveal(super::Reveal::Search("red".to_owned()));
    pump(LONG);

    assert!(window.is_editing());
    assert_eq!(window.imp().search_query.borrow().as_str(), "");
    window.leave_editor();
}

fn an_unsaved_capture_is_offered_only_once_at_a_time() {
    let folder = Folder::new("capture-asked-once");
    let rig = opened(&folder);
    let window = &rig.window;
    window.annotate_texture(&picture());
    window.show_library(library_with(&folder, "Other", "Beta", &PICTURES));

    window.show_library(library_with(&folder, "Third", "Gamma", &PICTURES));

    assert_eq!(window.dialogs().n_items(), 1);
    window
        .visible_dialog()
        .expect("the capture is offered")
        .force_close();
    crate::capture_draft::Draft::standard().clear();
}

fn a_new_capture_withdraws_the_question_about_the_previous_one() {
    let folder = Folder::new("capture-asked-late");
    let rig = opened(&folder);
    let window = &rig.window;
    let draft = crate::capture_draft::Draft::standard();
    window.annotate_texture(&picture());
    window.show_library(library_with(&folder, "Other", "Beta", &PICTURES));
    assert!(window.visible_dialog().is_some(), "the capture is offered");

    window.annotate_texture(&picture());
    pump(SHORT);

    assert!(window.is_editing());
    assert!(window.visible_dialog().is_none(), "nothing left to answer");
    window.keep_draft();
    assert!(draft.load().is_some(), "the new capture is kept");
    window.leave_editor();
}

fn a_second_result_from_the_desktop_waits_for_the_first_failure() {
    let folder = Folder::new("failed-reveals");
    let rig = opened(&folder);
    let window = &rig.window;
    window.close_library();
    let missing = std::env::temp_dir().join("unplugged/Missing.pigoune");
    crate::settings::store_string(
        window.settings(),
        crate::settings::LAST_LIBRARY_PATH,
        &missing.to_string_lossy(),
    );
    window.imp().reopening_given_up.set(true);

    window.reveal(super::Reveal::Search("red".to_owned()));
    pump(SHORT);
    window.reveal(super::Reveal::Search("red".to_owned()));
    pump(SHORT);

    assert_eq!(window.dialogs().n_items(), 1);
    window
        .visible_dialog()
        .expect("the failure is explained")
        .force_close();
}

fn stripes() -> gtk::gdk::Texture {
    stripes_of(256)
}

fn stripes_of(side: i32) -> gtk::gdk::Texture {
    let stride = usize::try_from(side).expect("a side") * 4;
    let bytes = (0..side * side)
        .flat_map(|index| {
            let level = if (index % side) / 8 % 2 == 0 { 0 } else { 255 };
            [level, level, level, 255]
        })
        .collect::<Vec<u8>>();
    gtk::gdk::MemoryTexture::new(
        side,
        side,
        gtk::gdk::MemoryFormat::R8g8b8a8,
        &gtk::glib::Bytes::from_owned(bytes),
        stride,
    )
    .upcast()
}

fn blurred_everywhere() -> pigoune_core::annotations::AnnotationDocument {
    blurred(256.0, 40)
}

fn blurred(side: f32, radius: i32) -> pigoune_core::annotations::AnnotationDocument {
    use pigoune_core::annotations::{
        AnnotationDocument, AnnotationObject, Geometry, Options, Rect, Shape, Value,
    };
    let whole = Geometry::Box(Rect {
        x: 0.0,
        y: 0.0,
        width: side,
        height: side,
    });
    let blur = Shape::new("blur", whole, Options::new()).with_option("radius", Value::from(radius));
    AnnotationDocument::new(None, vec![AnnotationObject::new(1, blur)])
}

fn hides_the_stripes(texture: &gtk::gdk::Texture) -> bool {
    let pixels = crate::asset_colors::rgba_pixels(texture);
    let width = usize::try_from(texture.width()).expect("a width");
    let middle = usize::try_from(texture.height()).expect("a height") / 2 * width;
    let levels = (width / 4..3 * width / 4).map(|x| pixels[(middle + x) * 4]);
    levels.clone().max().expect("a pixel") - levels.min().expect("a pixel") < 60
}

fn shown_thumbnail_of(window: &PigouneWindow, id: AssetId) -> gtk::gdk::Texture {
    window.imp().asset_grid.select_asset(id);
    let object = window.targeted_assets().remove(0);
    gtk::glib::MainContext::default()
        .block_on(object.thumbnail(window))
        .expect("a thumbnail")
}

fn a_masked_capture_never_shows_its_original_in_the_grid() {
    let folder = Folder::new("masked-thumbnail");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let before = ids(window);
    assert!(window.save_capture(&crate::editor::EditedCapture {
        item: None,
        source_png: stripes().save_to_png_bytes().to_vec(),
        document: blurred_everywhere(),
        pictures: Vec::new(),
    }));
    let id = ids(window)
        .into_iter()
        .find(|id| !before.contains(id))
        .expect("the capture is stored");
    let (original, thumbnail_file) = {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("open");
        let asset = library.asset(id).expect("read").expect("present");
        (
            library.original_of(&asset).expect("an original"),
            library.thumbnail_file(id, crate::thumbnails::THUMBNAIL_PIXELS),
        )
    };
    let analysed = gtk::glib::MainContext::default()
        .block_on(crate::thumbnails::thumbnail_of(
            Some(&original),
            &thumbnail_file,
        ))
        .expect("the analysis reads the original");
    assert!(!hides_the_stripes(&analysed), "the stripes are visible");
    pump(LONG);

    assert!(hides_the_stripes(&shown_thumbnail_of(window, id)));

    window.clear_thumbnails().expect("cleared");
    pump(LONG);
    assert!(hides_the_stripes(&shown_thumbnail_of(window, id)));
}

fn the_lists_and_the_desktop_search_show_the_masked_image() {
    let folder = Folder::new("masked-lists");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let id = {
        let file = folder.0.join("secret.png");
        std::fs::write(&file, stripes().save_to_png_bytes()).expect("written");
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library
            .import_with_annotations(&file, &blurred_everywhere())
            .expect("imported")
    };
    let thumbnail = {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("open");
        let asset = library.asset(id).expect("read").expect("present");
        crate::shown_thumbnail::ShownThumbnail::of(library, &asset).expect("a thumbnail")
    };
    let context = gtk::glib::MainContext::default();

    let without_window = context.block_on(thumbnail.texture());
    assert!(without_window.as_ref().is_none_or(hides_the_stripes));

    window.refresh_grid();
    assert!(hides_the_stripes(&shown_thumbnail_of(window, id)));
    pump(LONG);
    let listed = context.block_on(thumbnail.texture()).expect("listed");
    assert!(hides_the_stripes(&listed));
}

fn frame_a_corner(editor: &crate::editor::PigouneEditor) {
    use pigoune_core::annotations::{Crop, CropEditor};
    let corner = Crop {
        x: 0,
        y: 0,
        width: 100,
        height: 80,
    };
    editor.imp().drawing.borrow_mut().crop_editor = Some(CropEditor::new(256, 256, Some(corner)));
}

fn a_frame_not_applied_yet_still_crops_what_leaves_the_editor() {
    let folder = Folder::new("pending-crop");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let editor = window.imp().editor.get();
    let context = gtk::glib::MainContext::default();
    let before = ids(window);
    window.annotate_texture(&stripes());

    frame_a_corner(&editor);
    WidgetExt::activate_action(&editor, "editor.copy", None).expect("the copy is offered");
    pump(LONG);
    let copied = context
        .block_on(window.clipboard().read_texture_future())
        .expect("read")
        .expect("a picture");
    assert_eq!((copied.width(), copied.height()), (100, 80));
    let offered = window.clipboard().content().expect("still offered");
    assert!(offered.formats().contain_mime_type("image/png"), "quickly");

    let saving = editor.clone();
    assert!(context.block_on(async move { saving.request_save().await }));
    let id = ids(window)
        .into_iter()
        .find(|id| !before.contains(id))
        .expect("the capture is stored");
    let crop = {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("open");
        let document = library.annotation_document(id).expect("read");
        document.expect("annotated").crop.expect("cropped")
    };
    assert_eq!((crop.width, crop.height), (100, 80));

    window.imp().asset_grid.select_asset(id);
    editor.open_item(
        id,
        &stripes(),
        pigoune_core::annotations::AnnotationDocument::default(),
    );
    assert!(!editor.has_unsaved_item_changes());
    frame_a_corner(&editor);
    assert!(editor.has_unsaved_item_changes(), "the frame would be lost");
    editor.go_back();
    pump(SHORT);
    pump_until(|| window.visible_dialog().is_some());
    let question = window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>()
        .expect("the frame is not dropped without a question");
    question.force_close();
    editor.close();
}

fn icon_of_stripes() -> Vec<u8> {
    let images = [64, 256].map(|side| stripes_of(side).save_to_png_bytes());
    let mut file = vec![0, 0, 1, 0, 2, 0];
    let mut offset = 38;
    for (side, image) in [64_u8, 0].into_iter().zip(&images) {
        let length = u32::try_from(image.len()).expect("a length");
        file.extend_from_slice(&[side, side, 0, 0, 1, 0, 32, 0]);
        file.extend_from_slice(&length.to_le_bytes());
        file.extend_from_slice(&u32::to_le_bytes(offset));
        offset += length;
    }
    for image in images {
        file.extend_from_slice(&image);
    }
    file
}

fn the_other_sizes_of_a_masked_icon_are_not_offered() {
    let folder = Folder::new("masked-icon");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let file = folder.0.join("secret.ico");
    std::fs::write(&file, icon_of_stripes()).expect("written");
    let id = {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        match library.import_file(&file, None).expect("imported") {
            pigoune_core::ImportOutcome::Imported(id) => id,
            other => panic!("{other:?}"),
        }
    };
    let offered = || {
        window.refresh_grid();
        window.imp().asset_grid.select_asset(id);
        window.open_preview(None);
        pump(LONG);
        let offered = window.imp().asset_preview.imp().icon_sizes.is_visible();
        window.imp().asset_preview.close();
        offered
    };
    assert!(offered());

    window
        .imp()
        .library
        .borrow_mut()
        .as_mut()
        .expect("open")
        .save_annotations(id, &blurred_everywhere())
        .expect("saved");

    assert!(!offered(), "each size shows the original");
}

fn each_size_of_a_macos_icon_is_shown_when_it_is_chosen() {
    let folder = Folder::new("macos-icon");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    for (name, sides) in [
        ("modern.icns", vec![16, 32, 128, 256]),
        ("legacy-rgb.icns", vec![16, 32, 128]),
    ] {
        let outcome = {
            let mut library = window.imp().library.borrow_mut();
            let library = library.as_mut().expect("open");
            library.import_file(&fixture(name), None).expect("imported")
        };
        let pigoune_core::ImportOutcome::Imported(id) = outcome else {
            panic!("{outcome:?}");
        };
        window.refresh_grid();
        window.imp().asset_grid.select_asset(id);
        window.open_preview(None);
        pump(LONG);
        let preview = window.imp().asset_preview.get();
        let shown_side = || preview.imp().zoom_view.texture().map(|shown| shown.width());
        assert_eq!(shown_side(), sides.last().copied(), "{name}");

        let mut button = preview.imp().icon_sizes.first_child();
        for side in &sides {
            let toggle = button
                .and_downcast::<gtk::ToggleButton>()
                .expect("a button for each size");
            toggle.set_active(true);
            let started = std::time::Instant::now();
            while shown_side() != Some(*side) && started.elapsed() < Duration::from_secs(10) {
                pump(SHORT);
            }
            assert_eq!(shown_side(), Some(*side), "{name}");
            button = toggle.next_sibling();
        }
        preview.close();
        pump(SHORT);
    }
}

fn a_late_thumbnail_of_older_annotations_is_never_shown_again() {
    use pigoune_core::annotations::{AnnotationDocument, Crop};
    let folder = Folder::new("late-thumbnail");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let only_cropped = Crop {
        x: 0,
        y: 0,
        width: 250,
        height: 250,
    };
    let file = folder.0.join("secret.png");
    std::fs::write(&file, stripes().save_to_png_bytes()).expect("written");
    let id = {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library
            .import_with_annotations(&file, &AnnotationDocument::new(Some(only_cropped), vec![]))
            .expect("imported")
    };
    let slots = crate::thumbnails::hold_every_load_slot();
    window.refresh_grid();
    window.imp().asset_grid.select_asset(id);
    let older = window.targeted_assets().remove(0);
    window
        .imp()
        .library
        .borrow_mut()
        .as_mut()
        .expect("open")
        .save_annotations(id, &blurred_everywhere())
        .expect("saved");
    drop(slots);
    let late = gtk::glib::MainContext::default()
        .block_on(older.thumbnail(window))
        .expect("the older drawing");
    assert!(!hides_the_stripes(&late));
    pump(LONG);

    window.refresh_grid();
    assert!(hides_the_stripes(&shown_thumbnail_of(window, id)));
}

fn a_converted_image_takes_the_name_given_just_before() {
    let folder = Folder::new("converted-name");
    let rig = opened(&folder);
    let window = &rig.window;
    window.imp().asset_grid.select_asset(ids(window)[0]);
    let asset = window.targeted_assets().remove(0);
    window.rename_asset(&asset, "Second name");
    let out = folder.0.join("out");
    std::fs::create_dir_all(&out).expect("a folder");

    gtk::glib::MainContext::default().block_on(window.convert_all(
        &[asset],
        &gtk::gio::File::for_path(&out),
        None,
        crate::image_conversion::ConversionSettings::default(),
    ));

    let written = std::fs::read_dir(&out)
        .expect("read")
        .next()
        .expect("a file")
        .expect("read");
    let name = written.file_name().to_string_lossy().into_owned();
    assert!(name.starts_with("Second name"), "{name}");
}

fn images_converted_together_keep_their_order_and_their_numbers() {
    let folder = Folder::new("converted-together");
    let rig = rig();
    let window = &rig.window;
    let source = folder.0.join("source");
    std::fs::create_dir_all(&source).expect("a folder");
    for side in [900, 40, 60, 300, 20] {
        let file = source.join(format!("{side}.png"));
        stripes_of(side).save_to_png(&file).expect("written");
    }
    let mut library = Library::create(&folder.0, "Sizes").expect("library");
    library
        .import_paths(
            &[source],
            None,
            |_| true,
            |_| pigoune_core::ImportControl::Continue,
        )
        .expect("imported");
    window.show_library(library);
    window.imp().asset_grid.select_assets(&ids(window));
    let mut assets = window.targeted_assets();
    assert_eq!(assets.len(), 5);
    assets.sort_by_key(|asset| std::cmp::Reverse(asset.asset().dimensions.map(Dimensions::width)));
    for asset in &assets {
        window.rename_asset(asset, "Same name");
    }
    let out = folder.0.join("out");
    std::fs::create_dir_all(&out).expect("a folder");

    gtk::glib::MainContext::default().block_on(window.convert_all(
        &assets,
        &gtk::gio::File::for_path(&out),
        None,
        crate::image_conversion::ConversionSettings::default(),
    ));

    let mut written: Vec<(String, i32)> = std::fs::read_dir(&out)
        .expect("read")
        .map(|entry| entry.expect("read").path())
        .map(|path| {
            let side = gtk::gdk::Texture::from_filename(&path).expect("a picture");
            let name = path.file_stem().expect("a name");
            (name.to_string_lossy().into_owned(), side.width())
        })
        .collect();
    written.sort_by_key(|(name, _)| (name.len(), name.clone()));
    let sides: Vec<i32> = written.iter().map(|(_, side)| *side).collect();
    assert_eq!(sides, [900, 300, 60, 40, 20], "{written:?}");
}

fn a_favorite_given_back_in_the_preview_returns_to_the_favorites() {
    let folder = Folder::new("favorite-again");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    window.imp().asset_grid.select_assets(&ids(window)[..2]);
    window.toggle_favorite();
    window.show_view(AssetView::Favorites);
    pump(SHORT);
    let one = window.imp().asset_grid.visible_assets()[0].id();
    window.imp().asset_grid.select_asset(one);
    window.open_preview(None);
    pump(SHORT);

    window.toggle_favorite();
    pump(SHORT);
    assert_eq!(window.imp().asset_grid.count(), 1);
    window.toggle_favorite();
    pump(SHORT);

    assert_eq!(window.imp().asset_grid.count(), 2);
}

fn pump_until(is_reached: impl Fn() -> bool) {
    let started = std::time::Instant::now();
    while !is_reached() && started.elapsed() < LONGEST_WAIT {
        pump(SHORT);
    }
}

fn grid_names(window: &PigouneWindow) -> Vec<String> {
    let shown = window.imp().asset_grid.visible_assets();
    shown
        .iter()
        .map(crate::asset_object::PigouneAssetObject::display_name)
        .collect()
}

fn a_collection_created_during_a_wide_search_shows_its_own_content() {
    let folder = Folder::new("created-in-search");
    let rig = opened(&folder);
    let window = &rig.window;
    settings::store_bool(window.settings(), settings::SEARCH_EVERYWHERE, true);
    window.imp().grid_header.search_entry().set_text("a");
    pump(LONG);
    assert!(!grid_names(window).is_empty());

    window.create_collection("Fresh", None).expect("created");
    pump(SHORT);

    assert_eq!(grid_names(window), Vec::<String>::new());
}

fn every<T: IsA<gtk::Widget>>(root: &gtk::Widget, found: &mut Vec<T>) {
    if let Some(widget) = root.downcast_ref::<T>() {
        found.push(widget.clone());
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        every(&widget, found);
        child = widget.next_sibling();
    }
}

fn info_dialog(window: &PigouneWindow) -> crate::library_info_dialog::PigouneLibraryInfoDialog {
    window.show_library_info();
    pump(LONG);
    window
        .visible_dialog()
        .and_downcast()
        .expect("the information dialog")
}

fn blocks(side: i32) -> gtk::gdk::Texture {
    let stride = usize::try_from(side).expect("a side") * 4;
    let bytes = (0..side * side)
        .flat_map(|index| {
            let cell = (index / side * 8 / side) * 8 + index % side * 8 / side;
            let mixed = (cell + 1).wrapping_mul(1_640_531_527);
            let [red, green, blue, _] = (mixed ^ (mixed >> 13)).to_le_bytes();
            [red, green, blue, 255]
        })
        .collect::<Vec<u8>>();
    gtk::gdk::MemoryTexture::new(
        side,
        side,
        gtk::gdk::MemoryFormat::R8g8b8a8,
        &gtk::glib::Bytes::from_owned(bytes),
        stride,
    )
    .upcast()
}

fn show_page(dialog: &impl IsA<gtk::Widget>, page: &impl IsA<gtk::Widget>) {
    let mut stacks = Vec::<adw::ViewStack>::new();
    every(dialog.upcast_ref(), &mut stacks);
    for stack in stacks {
        let mut child = stack.first_child();
        while let Some(shown) = child {
            if &shown == page.as_ref() || page.is_ancestor(&shown) {
                stack.set_visible_child(&shown);
            }
            child = shown.next_sibling();
        }
    }
    pump(SHORT);
}

fn the_copies_ticked_stay_ticked_after_a_look_at_what_was_left_out() {
    let folder = Folder::new("ticked-copies");
    let mut library = Library::create(&folder.0, "Copies").expect("library");
    let kept = library.create_collection("Kept", None).expect("collection");
    let skipped = library
        .create_collection("Skipped", None)
        .expect("collection");
    for side in [200, 104] {
        let file = folder.0.join(format!("blocks-{side}.png"));
        blocks(side).save_to_png(&file).expect("written");
        library.import_file(&file, Some(kept)).expect("imported");
    }
    library
        .import_file(&fixture("red-dot.png"), Some(kept))
        .expect("imported");
    library
        .import_file(&fixture("red-dot.png"), Some(skipped))
        .expect("imported");
    library
        .apply_collection_command(&pigoune_core::CollectionCommand::SkipDuplicates {
            id: skipped,
            skip: true,
        })
        .expect("skipped");
    let rig = rig();
    let window = &rig.window;
    window.present();
    window.show_library(library);
    pump(LONG);
    let dialog = info_dialog(window);
    let page = dialog.imp().duplicates_page.get();
    show_page(&dialog, &page);
    page.on_search_clicked();
    while page.imp().cancel_requested.borrow().is_some() {
        pump(SHORT);
    }
    pump(SHORT);
    let ticks = || {
        let mut found = Vec::new();
        every(page.upcast_ref(), &mut found);
        found.retain(|tick: &gtk::CheckButton| {
            tick.get_visible() && tick.tooltip_text().as_deref() == Some("Move to Trash")
        });
        found
    };
    let first = ticks().remove(0);
    first.set_active(!first.is_active());
    let chosen: Vec<bool> = ticks().iter().map(CheckButtonExt::is_active).collect();
    assert!(chosen.contains(&true));

    page.show_left_out();
    assert!(page.imp().viewing_left_out.get());
    page.leave_left_out_view();

    let after: Vec<bool> = ticks().iter().map(CheckButtonExt::is_active).collect();
    assert_eq!(after, chosen);
    dialog.force_close();
}

fn a_check_under_way_never_forgets_the_damaged_image_just_brought_back() {
    let folder = Folder::new("undo-in-check");
    let library = library_with(&folder, "Health", "Alpha", &PICTURES);
    let asset = library.visible_assets().expect("read").remove(0);
    std::fs::write(library.root().join(&asset.stored_path), b"garbage").expect("damaged");
    let rig = rig();
    let window = &rig.window;
    window.present();
    window.show_library(library);
    pump(LONG);
    let dialog = info_dialog(window);
    let page = dialog.imp().health_page.get();
    show_page(&dialog, &page);
    let press = |label: &str| {
        let mut buttons = Vec::<gtk::Button>::new();
        every(dialog.upcast_ref(), &mut buttons);
        buttons
            .iter()
            .find(|button| {
                button
                    .label()
                    .is_some_and(|text| text.replace('_', "") == label)
            })
            .unwrap_or_else(|| panic!("{label} is offered"))
            .emit_clicked();
    };
    page.imp().action_button.emit_clicked();
    pump(LONG);
    press("Move to Trash");
    pump(SHORT);

    page.imp().action_button.emit_clicked();
    press("Undo");
    pump(LONG);

    assert_eq!(ids(window).len(), PICTURES.len());
    assert_ne!(page.imp().status.title(), "Everything Is in Order");
    dialog.force_close();
}

fn a_repaired_image_shows_its_own_thumbnail_again() {
    let folder = Folder::new("repaired-thumbnail");
    let library = library_with(&folder, "Repaired", "Alpha", &PICTURES);
    let asset = library
        .visible_assets()
        .expect("read")
        .into_iter()
        .find(|asset| asset.original_file_name == "blue-photo.jpg")
        .expect("the photo");
    stripes()
        .save_to_png(library.root().join(&asset.stored_path))
        .expect("overwritten");
    let rig = rig();
    let window = &rig.window;
    window.present();
    window.show_library(library);
    let in_memory = || {
        let cache = window.imp().asset_grid.thumbnail_cache();
        for _ in 0..20 {
            pump(LONG);
            if let Some(texture) = cache.remembered(asset.id) {
                return texture;
            }
        }
        panic!("the image is never shown in the grid");
    };
    assert!(!hides_the_stripes(&in_memory()));

    let replaced = window.replace_stored_file(asset.id, &fixture("blue-photo.jpg"));
    assert!(replaced.is_ok());
    window.refresh_assets();

    assert!(hides_the_stripes(&in_memory()));
}

fn a_click_elsewhere_finishes_a_text_without_beginning_another() {
    let folder = Folder::new("a-click-elsewhere-");
    let rig = opened(&folder);
    rig.window.annotate_texture(&stripes());
    pump(SHORT);
    crate::editor::panel_tests::a_click_elsewhere_finishes_the_text(&rig.window.imp().editor.get());
}

fn a_tool_chosen_while_a_text_is_typed_is_kept() {
    let folder = Folder::new("a-tool-while-typing");
    let rig = opened(&folder);
    rig.window.annotate_texture(&stripes());
    pump(SHORT);
    crate::editor::panel_tests::a_tool_chosen_while_typing_stays_chosen(
        &rig.window.imp().editor.get(),
    );
}

fn a_color_never_takes_the_keyboard_from_the_image() {
    let folder = Folder::new("a-color-and-the-keyboard");
    let rig = opened(&folder);
    rig.window.annotate_texture(&stripes());
    pump(SHORT);
    crate::editor::panel_tests::a_click_on_a_color_leaves_the_keyboard_to_the_image(
        &rig.window.imp().editor.get(),
    );
}

fn answer(question: &adw::AlertDialog, response: &str) {
    question.emit_by_name_with_details::<()>(
        "response",
        gtk::glib::Quark::from_str(response),
        &[&response],
    );
    question.force_close();
}

fn question_when_going_back(window: &PigouneWindow) -> adw::AlertDialog {
    window.imp().editor.go_back();
    pump(SHORT);
    pump_until(|| window.visible_dialog().is_some());
    window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>()
        .expect("leaving unsaved work asks first")
}

fn going_back_offers_to_save() {
    let folder = Folder::new("going-back-saves");
    let rig = opened(&folder);
    let window = &rig.window;
    let count = window.imp().asset_grid.count();

    window.annotate_texture(&picture());
    draw_a_rectangle(&window.imp().editor);
    answer(&question_when_going_back(window), "cancel");
    pump(SHORT);
    assert!(window.is_editing(), "cancelling stays in the editor");
    answer(&question_when_going_back(window), "save");
    pump_until(|| !window.is_editing());
    assert!(!window.is_editing(), "saving goes back to the library");
    pump_until(|| window.imp().asset_grid.count() == count + 1);
    assert_eq!(window.imp().asset_grid.count(), count + 1, "it is saved");

    window.annotate_texture(&stripes());
    answer(&question_when_going_back(window), "discard");
    pump(SHORT);
    assert!(!window.is_editing());
    assert_eq!(window.imp().asset_grid.count(), count + 1);
}

fn an_old_question_never_saves_a_newer_picture() {
    let folder = Folder::new("going-back-too-late");
    let rig = opened(&folder);
    let window = &rig.window;
    let count = window.imp().asset_grid.count();
    window.annotate_texture(&picture());
    let question = question_when_going_back(window);

    window.annotate_texture(&stripes());
    answer(&question, "save");
    pump(SHORT);

    assert!(window.is_editing(), "the newer one is still on screen");
    assert_eq!(window.imp().asset_grid.count(), count, "nothing is saved");
    window.leave_editor();
}

fn undoing_in_the_editor_keeps_the_zoom() {
    let folder = Folder::new("undoing-in-the-edi");
    let rig = opened(&folder);
    rig.window.annotate_texture(&stripes());
    pump(SHORT);
    crate::editor::panel_tests::undoing_keeps_the_zoom(&rig.window.imp().editor.get());
}

fn the_crop_tool_left_on_works_on_the_next_image() {
    let folder = Folder::new("the-crop-tool-left");
    let rig = opened(&folder);
    rig.window.annotate_texture(&stripes());
    pump(SHORT);
    crate::editor::panel_tests::the_crop_tool_works_on_the_next_image(
        &rig.window.imp().editor.get(),
    );
}

fn a_text_being_typed_is_not_lost_to_a_capture() {
    let folder = Folder::new("a-text-being-typed");
    let rig = opened(&folder);
    rig.window.annotate_texture(&stripes());
    pump(SHORT);
    crate::editor::panel_tests::a_text_being_typed_needs_saving(&rig.window.imp().editor.get());
}

fn sorting_by_tags_holds_from_one_view_to_another() {
    let folder = Folder::new("sorted-by-tags");
    let rig = opened(&folder);
    let window = &rig.window;
    for (position, id) in ids(window).into_iter().enumerate() {
        window.imp().asset_grid.select_asset(id);
        window.add_tags_to_selected(vec![format!("{}", 9 - position)]);
    }
    settings::store_string(window.settings(), settings::SORT_CRITERION, "tags");
    pump(SHORT);
    let sorted = grid_names(window);

    for elsewhere in [AssetView::Favorites, AssetView::Trash] {
        window.show_view(elsewhere);
        pump(SHORT);
        window.show_view(AssetView::All);
        pump(SHORT);
        assert_eq!(grid_names(window), sorted, "after {elsewhere:?}");
    }
}

fn an_undone_favorite_goes_back_to_its_place() {
    let folder = Folder::new("undone-favorite");
    let rig = opened(&folder);
    let window = &rig.window;
    settings::store_string(window.settings(), settings::SORT_CRITERION, "favorite");
    pump(SHORT);
    let before = grid_names(window);
    let last = window.imp().asset_grid.visible_assets().pop();
    window
        .imp()
        .asset_grid
        .select_asset(last.expect("an image").id());
    window.toggle_favorite();
    pump(SHORT);
    assert_ne!(grid_names(window), before);

    window.undo();
    pump(SHORT);

    assert_eq!(grid_names(window), before);
}

fn library_of_many(folder: &Folder) -> Library {
    let source = folder.0.join("source");
    std::fs::create_dir_all(&source).expect("folder");
    for number in 0..240_u8 {
        let bytes = gtk::glib::Bytes::from_owned(vec![number, 90, 120, 255]);
        gtk::gdk::MemoryTexture::new(1, 1, gtk::gdk::MemoryFormat::R8g8b8a8, &bytes, 4)
            .save_to_png(source.join(format!("{number}.png")))
            .expect("written");
    }
    let mut library = Library::create(&folder.0, "Many").expect("library");
    library
        .import_paths(
            &[source],
            None,
            |_| true,
            |_| pigoune_core::ImportControl::Continue,
        )
        .expect("imported");
    library
}

fn scroll_bar(window: &PigouneWindow) -> gtk::Adjustment {
    let mut scrollers = Vec::<gtk::ScrolledWindow>::new();
    every(window.imp().asset_grid.upcast_ref(), &mut scrollers);
    scrollers
        .iter()
        .filter(|scroller| scroller.is_mapped())
        .map(gtk::ScrolledWindow::vadjustment)
        .max_by(|one, other| one.upper().total_cmp(&other.upper()))
        .expect("a scroll bar")
}

fn scrolled_to_the_middle(window: &PigouneWindow) -> gtk::Adjustment {
    for _ in 0..50 {
        let bar = scroll_bar(window);
        if bar.page_size() > 0.0 && bar.upper() > 2.0 * bar.page_size() {
            bar.set_value(bar.upper() / 2.0);
            pump(LONG);
            let settled = (bar.value(), bar.upper());
            pump(LONG);
            if bar.value() > 0.0 && settled == (bar.value(), bar.upper()) {
                return bar;
            }
        }
        pump(SHORT);
    }
    panic!("the images never became longer than the window");
}

fn a_favorite_leaves_the_view_where_it_is_when_sorted_by_tags() {
    let folder = Folder::new("still-view");
    let library = library_of_many(&folder);
    let rig = rig();
    let window = &rig.window;
    window.present();
    settings::store_string(window.settings(), settings::SORT_CRITERION, "tags");
    settings::store_string(window.settings(), settings::VIEW_MODE, "list");
    window.show_library(library);
    pump(LONG);
    let bar = scrolled_to_the_middle(window);
    let before = bar.value();
    assert!(before > 0.0);

    let asset = window.imp().asset_grid.visible_assets()[120].clone();
    window.toggle_favorite_of(std::slice::from_ref(&asset));
    pump(LONG);
    pump(LONG);

    let after = bar.value();
    assert!((after - before).abs() < 1.0, "from {before} to {after}");
}

fn a_search_from_the_desktop_waits_for_the_end_of_the_import() {
    let folder = Folder::new("waiting-search");
    let rig = opened(&folder);
    let window = &rig.window;
    let guard = window.begin_import().expect("an import");
    let library = window.imp().library.take().expect("library");
    window.reveal(crate::search_provider::Reveal::Search("red".to_owned()));
    pump(SHORT);

    assert!(window.restore_after_import(&guard, library));
    drop(guard);
    pump(SHORT);

    assert_eq!(window.imp().grid_header.search_entry().text(), "red");
    assert!(window.imp().pending_reveal.borrow().is_none());
}

fn an_analysis_never_interrupts_a_name_being_typed() {
    let folder = Folder::new("typed-name");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let shown = ids(window);
    window.imp().asset_grid.select_asset(shown[1]);
    pump(LONG);
    window.start_renaming_selected();
    pump(SHORT);
    let mut names = Vec::<gtk::EditableLabel>::new();
    every(window.imp().asset_details.upcast_ref(), &mut names);
    let name = names
        .into_iter()
        .find(gtk::EditableLabel::is_editing)
        .expect("a name being typed");
    name.set_text("sun");
    if let Some(library) = window.imp().library.borrow_mut().as_mut() {
        library
            .apply_asset_command(&pigoune_core::AssetCommand::SetTrashed {
                assets: vec![shown[0], shown[2]],
                trashed: true,
            })
            .expect("trashed");
    }

    window.refresh_grid_after_analysis();
    pump(LONG);

    assert_eq!(name.text(), "sun", "the older name came back");

    name.stop_editing(true);
    window.imp().asset_grid.focus_selected_later();
    pump(LONG);
    pump(LONG);
    assert_eq!(grid_names(window), ["sun"]);
}

fn nothing_leaves_while_the_masks_cannot_be_checked() {
    let folder = Folder::new("unknown-masks");
    let rig = opened(&folder);
    let window = &rig.window;
    let shown = ids(window);
    let allowed = |window: &PigouneWindow| {
        gtk::glib::MainContext::default()
            .block_on(window.output_is_allowed(&shown, super::Operation::Export))
    };
    assert!(allowed(window));

    let library = window.imp().library.take();
    assert!(!allowed(window));
    window.imp().library.replace(library);
}

fn an_edit_in_the_preview_reaches_the_image_listed_since() {
    let folder = Folder::new("preview-edit");
    let rig = opened(&folder);
    let window = &rig.window;
    let shown = ids(window);
    window.imp().asset_grid.select_asset(shown[1]);
    window.open_preview(None);
    pump(SHORT);
    if let Some(library) = window.imp().library.borrow_mut().as_mut() {
        library
            .record_colors_batch(&[(shown[1], pigoune_core::dominant_colors(&[255, 0, 0, 255]))])
            .expect("recorded");
    }
    window.refresh_grid_in_place();
    pump(SHORT);
    let preview = &window.imp().asset_preview;
    let previewed = preview.shown_asset().expect("still previewed");
    let listed = window
        .imp()
        .asset_grid
        .visible_assets()
        .into_iter()
        .find(|asset| asset.id() == shown[1])
        .expect("still listed");
    assert!(previewed != listed, "nothing was replaced");

    window.change_asset_text(&previewed, TextField::Note, "bought from Anna");
    assert_eq!(listed.note(), "bought from Anna");

    window.toggle_favorite();
    assert!(previewed.favorite() && listed.favorite());
    window.undo();
    pump(SHORT);
    assert!(!previewed.favorite(), "the star stays lit");
}

fn the_end_of_an_import_never_interrupts_a_name_being_typed() {
    let folder = Folder::new("typed-import");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let shown = ids(window);
    window.imp().asset_grid.select_asset(shown[1]);
    pump(LONG);
    window.start_renaming_selected();
    pump(SHORT);
    let mut names = Vec::<gtk::EditableLabel>::new();
    every(window.imp().asset_details.upcast_ref(), &mut names);
    let name = names
        .into_iter()
        .find(gtk::EditableLabel::is_editing)
        .expect("a name being typed");
    name.set_text("sun");
    if let Some(library) = window.imp().library.borrow_mut().as_mut() {
        library
            .record_colors_batch(&[(shown[1], pigoune_core::dominant_colors(&[255, 0, 0, 255]))])
            .expect("recorded");
    }

    window.refresh_after_import();
    pump(LONG);

    assert_eq!(name.text(), "sun", "the older name came back");
}

fn the_keyboard_comes_back_to_the_images_after_a_menu_or_a_search() {
    let folder = Folder::new("back-to-images");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let grid = window.imp().asset_grid.get();
    grid.select_asset(ids(window)[1]);
    grid.focus_selected_later();
    pump(LONG);
    let in_grid =
        || gtk::prelude::RootExt::focus(window).is_some_and(|widget| widget.is_ancestor(&grid));
    assert!(in_grid());

    let menu = grid.imp().context_menu.get();
    menu.popup();
    pump(LONG);
    menu.popdown();
    pump(LONG);
    assert!(in_grid(), "after the menu");

    let entry = window.imp().grid_header.search_entry();
    entry.grab_focus();
    assert!(!in_grid());
    entry.emit_by_name::<()>("stop-search", &[]);
    pump(LONG);
    assert!(in_grid(), "after the search");

    window.open_preview(None);
    pump(LONG);
    gtk::prelude::WidgetExt::activate_action(window, "win.search", None).expect("action");
    pump(SHORT);
    let focus = gtk::prelude::RootExt::focus(window);
    assert!(
        !focus.is_some_and(|widget| widget.is_ancestor(&entry)),
        "the hidden search field took the keyboard"
    );
}

fn a_note_typed_while_an_import_holds_the_library_is_saved_at_its_end() {
    let folder = Folder::new("held-note");
    let rig = opened(&folder);
    let window = &rig.window;
    let shown = ids(window);
    window.imp().asset_grid.select_asset(shown[1]);
    pump(SHORT);
    let details = window.imp().asset_details.get();
    let library = window.imp().library.take();
    let note = details.imp().note_view.buffer();
    note.set_text("bought from Anna");
    details.save_texts();
    window.imp().library.replace(library);

    window.refresh_after_import();
    pump(SHORT);

    let selected = window
        .imp()
        .asset_grid
        .selected_asset()
        .expect("still selected");
    assert_eq!(selected.note(), "bought from Anna");
}

fn an_edit_in_the_preview_survives_any_number_of_refreshes() {
    let folder = Folder::new("many-refreshes");
    let rig = opened(&folder);
    let window = &rig.window;
    let shown = ids(window);
    window.imp().asset_grid.select_asset(shown[1]);
    window.open_preview(None);
    pump(SHORT);
    let previewed = window.imp().asset_preview.shown_asset().expect("previewed");
    let listed = || {
        window
            .imp()
            .asset_grid
            .visible_assets()
            .into_iter()
            .find(|asset| asset.id() == shown[1])
            .expect("still listed")
    };
    let recolored = |color: [u8; 4]| {
        if let Some(library) = window.imp().library.borrow_mut().as_mut() {
            library
                .record_colors_batch(&[(shown[1], pigoune_core::dominant_colors(&color))])
                .expect("recorded");
        }
        window.refresh_grid_in_place();
        pump(SHORT);
    };
    for color in [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]] {
        let before = listed();
        recolored(color);
        assert!(before != listed(), "nothing was replaced");
    }
    window.change_asset_text(&previewed, TextField::Note, "from Anna");
    assert_eq!(listed().note(), "from Anna");

    window.imp().asset_grid.show_assets(&[]);
    recolored([255, 255, 0, 255]);
    window.change_asset_text(&previewed, TextField::Note, "from Paul");
    assert_eq!(listed().note(), "from Paul");
}

fn closing_a_menu_or_the_search_leaves_the_view_where_it_is() {
    let folder = Folder::new("still-menu");
    let library = library_of_many(&folder);
    let rig = rig();
    let window = &rig.window;
    window.present();
    window.show_library(library);
    let grid = window.imp().asset_grid.get();
    for mode in ["grid", "mosaic", "list"] {
        settings::store_string(window.settings(), settings::VIEW_MODE, mode);
        pump(LONG);
        let shown = ids(window);
        grid.select_assets(&[shown[0], shown[120]]);
        pump(LONG);
        let bar = scrolled_to_the_middle(window);
        let before = bar.value();
        assert!(before > 0.0, "{mode}");

        let menu = grid.imp().context_menu.get();
        menu.popup();
        pump(SHORT);
        menu.popdown();
        pump(LONG);
        assert!((bar.value() - before).abs() < 1.0, "{mode}: after a menu");

        let entry = window.imp().grid_header.search_entry();
        entry.grab_focus();
        entry.emit_by_name::<()>("stop-search", &[]);
        pump(LONG);
        assert!(
            (bar.value() - before).abs() < 1.0,
            "{mode}: after the search"
        );

        window.imp().import_button.grab_focus();
        open_and_close_a_dialog(window);
        assert!((bar.value() - before).abs() < 1.0, "{mode}: after a dialog");
    }
}

fn an_undo_refused_during_an_import_is_never_called_done() {
    let folder = Folder::new("held-undo");
    let rig = opened(&folder);
    let window = &rig.window;
    let shown = ids(window);
    let stamp = window
        .trash_assets(vec![shown[0]])
        .unwrap_or_else(|_| panic!("not trashed"));
    let library = window.imp().library.take();

    assert!(window.undo_from_health(stamp).is_err());

    window.imp().library.replace(library);
    assert!(window.undo_from_health(stamp).is_ok());
}

fn a_number_still_being_typed_counts_when_the_shortcut_is_used() {
    let folder = Folder::new("typed-number");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let exported = Rc::new(Cell::new(None));
    let received = Rc::clone(&exported);
    let export = crate::export_as_dialog::PigouneExportAsDialog::new(
        crate::image_conversion::ConversionSettings {
            custom: crate::export_size::CustomSize::original(
                crate::export_size::SizeUnit::Pixels,
                (1920, 1080),
            ),
            ..Default::default()
        },
        (1920, 1080),
        ExportedAssets::default(),
        None,
        move |settings| received.set(Some(settings.custom.target((1920, 1080)))),
    );
    export.present(Some(window));
    pump(LONG);
    let width = export.imp().width_spin.get();
    width.grab_focus();
    width.set_text("800");
    export.imp().export_button.emit_clicked();
    assert_eq!(exported.get(), Some((800, 450)));
    pump(LONG);

    let rules = Rc::new(std::cell::RefCell::new(Vec::new()));
    let applied = Rc::clone(&rules);
    let rename = crate::batch_rename_dialog::PigouneBatchRenameDialog::new(
        vec!["one".to_owned(), "two".to_owned()],
        move |rule| applied.borrow_mut().push(rule),
    );
    rename.present(Some(window));
    rename.imp().mode_toggles.set_active_name(Some("number"));
    pump(LONG);
    let start = rename.imp().start_row.get();
    start.grab_focus();
    start.set_text("25");
    rename.imp().confirm_button.emit_clicked();
    let names: Vec<String> = rules
        .borrow()
        .iter()
        .map(|rule| format!("{rule:?}"))
        .collect();
    assert!(names.concat().contains("start: 25"), "{names:?}");
}

fn the_filters_can_be_scrolled_on_a_small_screen() {
    let folder = Folder::new("small-screen");
    let rig = opened(&folder);
    let popover = rig.window.imp().grid_header.filter_popover();
    let content = popover.child().expect("content");

    let (least, natural, _, _) = content.measure(gtk::Orientation::Vertical, -1);

    assert!(least < 400, "never less than {least} pixels high");
    assert!(natural > least, "{natural} pixels wanted");
}

fn duplicating_nothing_never_reaches_the_inspector_of_gtk() {
    let folder = Folder::new("duplicate-nothing");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    window.annotate_texture(&picture());
    pump(LONG);
    let editor = window.imp().editor.get();

    let handled = editor.handle_key(
        gtk::gdk::Key::D,
        gtk::gdk::ModifierType::CONTROL_MASK | gtk::gdk::ModifierType::SHIFT_MASK,
    );

    assert_eq!(handled, gtk::glib::Propagation::Stop);
    window.leave_editor();
}

fn an_edit_in_the_preview_reaches_an_image_that_left_the_list_and_came_back() {
    let folder = Folder::new("left-and-back");
    let rig = opened(&folder);
    let window = &rig.window;
    let id = ids(window)[1];
    window.imp().asset_grid.select_asset(id);
    window.open_preview(None);
    pump(SHORT);
    let previewed = window.imp().asset_preview.shown_asset().expect("previewed");

    window.imp().asset_grid.remove_assets(&[id]);
    window.refresh_grid_in_place();
    pump(SHORT);
    window.change_asset_text(&previewed, TextField::Note, "from Anna");

    let listed = window
        .imp()
        .asset_grid
        .visible_assets()
        .into_iter()
        .find(|asset| asset.id() == id)
        .expect("back in the list");
    assert!(listed != previewed, "nothing was replaced");
    assert_eq!(listed.note(), "from Anna");
}

fn a_click_that_ends_a_renaming_moves_no_image_before_the_button_is_released() {
    let folder = Folder::new("rename-click");
    let rig = opened(&folder);
    let window = &rig.window;
    settings::store_string(window.settings(), settings::SORT_CRITERION, "name");
    window.present();
    pump(LONG);
    let names = grid_names(window);
    let first = window.imp().asset_grid.visible_assets()[0].id();
    window.imp().asset_grid.select_asset(first);
    pump(SHORT);
    window.start_renaming_selected();
    pump(SHORT);
    let details = window.imp().asset_details.get();
    details.imp().name_label.set_text("zzz");

    let clicks = details.imp().outside_clicks.borrow().clone();
    clicks
        .expect("a gesture")
        .emit_by_name::<()>("pressed", &[&1_i32, &0.0_f64, &0.0_f64]);
    pump(SHORT);
    assert!(!details.imp().name_label.is_editing());
    assert_eq!(
        grid_names(window),
        ["zzz", names[1].as_str(), names[2].as_str()],
        "the images moved under the pointer"
    );

    let grid = window.imp().asset_grid.get();
    let settings = grid.settings();
    let usual_time = settings.gtk_double_click_time();
    settings.set_gtk_double_click_time(60_000);
    grid.resort_after_clicks();
    pump(LONG);
    assert_eq!(
        grid_names(window),
        ["zzz", names[1].as_str(), names[2].as_str()],
        "the images moved before the second click of a double click"
    );

    settings.set_gtk_double_click_time(1);
    grid.resort_after_clicks();
    grid.keep_order_while_pressed();
    pump(LONG);
    assert_eq!(
        grid_names(window),
        ["zzz", names[1].as_str(), names[2].as_str()],
        "the images moved while the button was held"
    );

    grid.resort_after_clicks();
    pump_until(|| grid_names(window)[2] == "zzz");
    settings.set_gtk_double_click_time(usual_time);
    assert_eq!(
        grid_names(window),
        [names[1].as_str(), names[2].as_str(), "zzz"]
    );
}

fn a_page_of_unknown_size_is_exported_with_its_own_proportions() {
    let folder = Folder::new("unknown-page");
    let source = folder.0.join("wide.pdf");
    std::fs::write(
        &source,
        "%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
         2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
         3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox 5 0 R >>\nendobj\n\
         5 0 obj\n[0 0 600 200]\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n",
    )
    .expect("written");
    let mut library = Library::create(&folder.0, "Pages").expect("library");
    library
        .import_paths(
            &[source],
            None,
            |_| true,
            |_| pigoune_core::ImportControl::Continue,
        )
        .expect("imported");
    let rig = rig();
    let window = &rig.window;
    window.show_library(library);
    pump(SHORT);
    let page = window.imp().asset_grid.visible_assets()[0].clone();
    assert_eq!(page.asset().dimensions, None);

    let exported = gtk::glib::MainContext::default()
        .block_on(window.output_source(&page))
        .expect("a source");

    assert_eq!(exported.2, (512, 171));
}

fn the_tag_shortcut_gives_the_keyboard_to_the_tags_during_a_renaming() {
    let folder = Folder::new("rename-then-tag");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    pump(LONG);
    window.imp().asset_grid.select_asset(ids(window)[1]);
    pump(SHORT);
    window.start_renaming_selected();
    pump(SHORT);
    let details = window.imp().asset_details.get();
    details.imp().name_label.set_text("holiday");

    details.focus_tag_entry();
    pump(LONG);

    assert!(!details.imp().name_label.is_editing());
    let [editor, _] = details.tag_editors();
    let focus = gtk::prelude::RootExt::focus(window).expect("something has the keyboard");
    assert!(focus.is_ancestor(&editor), "{focus:?}");
}

fn a_collection_receives_the_images_it_was_asked_for() {
    let folder = Folder::new("asked-for");
    let rig = opened(&folder);
    let window = &rig.window;
    let logos = {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library.create_collection("Logos", None).expect("created")
    };
    window.present();
    let [asked, other] = [ids(window)[0], ids(window)[1]];
    window.imp().asset_grid.select_asset(asked);
    window.ask_collection_for_selected();
    pump(SHORT);
    window.imp().asset_grid.select_asset(other);
    pump(SHORT);
    pump_until(|| window.visible_dialog().is_some());
    let dialog = window.visible_dialog().expect("the places are offered");
    let search = first_of::<gtk::SearchEntry>(&dialog).expect("a search");
    search.set_text("logos");
    search.emit_activate();
    pump(LONG);

    let library = window.imp().library.borrow();
    let library = library.as_ref().expect("open");
    let held = |id| library.collections_of(id).expect("read").contains(&logos);
    assert!(held(asked) && !held(other));
}

fn the_down_key_goes_to_the_first_place_that_was_typed() {
    let folder = Folder::new("quick-down");
    let rig = opened(&folder);
    let window = &rig.window;
    {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library.create_collection("Abbeys", None).expect("created");
        library.create_collection("Logos", None).expect("created");
    }
    window.present();
    window.imp().asset_grid.select_asset(ids(window)[0]);
    window.ask_collection_for_selected();
    pump(SHORT);
    pump_until(|| window.visible_dialog().is_some());
    let dialog = window.visible_dialog().expect("the places are offered");
    let search = first_of::<gtk::SearchEntry>(&dialog).expect("a search");
    search.set_text("logos");
    let controllers = search.observe_controllers();
    for position in 0..controllers.n_items() {
        if let Some(keys) = controllers
            .item(position)
            .and_downcast::<gtk::EventControllerKey>()
        {
            keys.emit_by_name::<bool>(
                "key-pressed",
                &[&0xff54_u32, &0_u32, &gtk::gdk::ModifierType::empty()],
            );
        }
    }
    let choices = first_of::<gtk::ListBox>(&dialog).expect("the places");
    let first = choices
        .row_at_index(0)
        .and_then(|row| first_of::<gtk::Label>(&row))
        .expect("a place");
    assert_eq!(first.label(), "Logos");
}

fn the_next_name_is_not_interrupted_when_a_click_ended_the_previous_one() {
    let folder = Folder::new("rename-series");
    let rig = opened(&folder);
    let window = &rig.window;
    settings::store_string(window.settings(), settings::SORT_CRITERION, "name");
    window.present();
    pump(LONG);
    let grid = window.imp().asset_grid.get();
    let shown = grid.visible_assets();
    window.rename_asset(&shown[0], "middle");
    pump(SHORT);
    let details = window.imp().asset_details.get();
    details.imp().ended_by_click.set(true);
    window.rename_asset(&grid.visible_assets()[0], "zzz");
    details.imp().ended_by_click.set(false);
    grid.select_asset(shown[1].id());
    pump(SHORT);

    grid.resort_after_clicks();
    window.start_renaming_selected();
    pump(SHORT);
    details.imp().name_label.set_text("bea");
    pump(LONG);
    pump(LONG);
    assert!(
        details.imp().name_label.is_editing(),
        "the typing was interrupted"
    );
    details.imp().name_label.set_text("beach");
    details.imp().name_label.stop_editing(true);
    gtk::prelude::GtkWindowExt::set_focus(window, gtk::Widget::NONE);
    pump_until(|| grid_names(window).is_sorted());

    let names = grid_names(window);
    assert!(names.contains(&"beach".to_owned()), "{names:?}");
    assert!(names.is_sorted(), "{names:?}");
}

fn a_question_in_a_small_window_starts_on_its_default_answer() {
    let folder = Folder::new("small-question");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let id = ids(window)[0];
    let editor = window.imp().editor.get();
    let default_is_focused = |width: i32| {
        window.set_default_size(width, 700);
        pump(LONG);
        window.imp().asset_grid.select_asset(id);
        window
            .imp()
            .window_stack
            .set_visible_child_name(super::EDITOR_PAGE);
        editor.open_item(
            id,
            &stripes(),
            pigoune_core::annotations::AnnotationDocument::default(),
        );
        frame_a_corner(&editor);
        editor.go_back();
        pump(LONG);
        pump_until(|| gtk::prelude::RootExt::focus(window).is_some());
        pump(LONG);
        let question = window
            .visible_dialog()
            .and_downcast::<adw::AlertDialog>()
            .expect("a question");
        let focus = gtk::prelude::RootExt::focus(window);
        let default = adw::prelude::AdwDialogExt::default_widget(&question);
        question.force_close();
        editor.close();
        pump(SHORT);
        default.is_some() && focus == default
    };

    assert!(default_is_focused(1200));
    assert!(default_is_focused(440), "Enter would discard the drawing");
}

fn deleting_a_tag_or_a_saved_search_starts_on_cancel_in_a_small_window() {
    let folder = Folder::new("small-deletions");
    let rig = opened(&folder);
    let window = &rig.window;
    window.set_default_size(440, 700);
    window.present();
    pump(LONG);
    let asset = ids(window)[0];
    let (tag, search) = {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library
            .apply_tag_command(&TagCommand::Add {
                assets: vec![asset],
                name: "Logos".to_owned(),
            })
            .expect("tagged");
        let tag = library.tags().expect("read")[0].id;
        let search = library
            .create_smart_collection("Red", &AssetFilter::text("red"))
            .expect("created");
        (tag, search)
    };
    let focused_answer = || {
        pump_until(|| gtk::prelude::RootExt::focus(window).is_some());
        pump(LONG);
        let question = window
            .visible_dialog()
            .and_downcast::<adw::AlertDialog>()
            .expect("a question");
        let answer = gtk::prelude::RootExt::focus(window)
            .and_downcast::<gtk::Button>()
            .and_then(|button| button.label());
        question.force_close();
        pump(LONG);
        answer
    };

    window.ask_tag_deletion(tag);
    assert_eq!(focused_answer().as_deref(), Some("_Cancel"));
    window.ask_smart_collection_deletion(search);
    assert_eq!(focused_answer().as_deref(), Some("_Cancel"));
}

fn tag_field_opened(window: &PigouneWindow) -> gtk::Text {
    let started = std::time::Instant::now();
    while started.elapsed() < LONGEST_WAIT {
        gtk::prelude::WidgetExt::activate_action(window, "win.add-tag", None).expect("action");
        pump(LONG);
        if let Some(field) = gtk::prelude::RootExt::focus(window).and_downcast::<gtk::Text>() {
            return field;
        }
    }
    panic!("the tag field never had the keyboard");
}

fn tags_closed_in_the_preview_give_it_the_keyboard_back() {
    let folder = Folder::new("preview-tags");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    window.imp().asset_grid.select_asset(ids(window)[1]);
    pump(SHORT);
    window.open_preview(None);
    pump(LONG);
    let preview = window.imp().asset_preview.get();
    assert!(!preview.imp().details_split.shows_sidebar());
    let field = tag_field_opened(window);

    field
        .ancestor(gtk::Popover::static_type())
        .and_downcast::<gtk::Popover>()
        .expect("the tags are in a popover")
        .popdown();
    pump(LONG);

    let focus = gtk::prelude::RootExt::focus(window).expect("something has the keyboard");
    assert_eq!(focus, preview.clone().upcast::<gtk::Widget>());
    preview.close();
}

fn an_import_is_shown_while_the_tag_field_waits_for_a_tag() {
    let folder = Folder::new("import-tagging");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let grid = window.imp().asset_grid.get();
    let shown = ids(window);
    let change = |id, trashed| {
        if let Some(library) = window.imp().library.borrow_mut().as_mut() {
            library
                .apply_asset_command(&pigoune_core::AssetCommand::SetTrashed {
                    assets: vec![id],
                    trashed,
                })
                .expect("changed");
        }
    };
    change(shown[0], true);
    window.refresh_assets();
    grid.select_asset(shown[1]);
    pump(LONG);
    let field = tag_field_opened(window);
    let hidden = grid.visible_assets().len();

    change(shown[0], false);
    window.refresh_after_import();
    pump(LONG);

    assert_eq!(grid.visible_assets().len(), hidden + 1);
    assert!(field.has_focus(), "the tag field lost the keyboard");

    field.set_text("zo");
    change(shown[0], true);
    window.refresh_after_import();
    pump(LONG);

    assert_eq!(field.text(), "zo");
    assert_eq!(grid.visible_assets().len(), hidden + 1);
}

fn the_library_is_not_exported_while_the_masks_cannot_be_checked() {
    let folder = Folder::new("unknown-library-masks");
    let rig = opened(&folder);
    let window = &rig.window;
    let plan = window
        .imp()
        .library
        .borrow()
        .as_ref()
        .expect("open")
        .library_export_plan("Unclassified", "(annotated)")
        .expect("a plan");
    let allowed = |window: &PigouneWindow| {
        gtk::glib::MainContext::default()
            .block_on(window.confirm_folder_export("Essai", &plan))
            .is_some()
    };
    assert!(allowed(window));

    let library = window.imp().library.take();
    assert!(!allowed(window));
    window.imp().library.replace(library);
}

fn an_annotated_image_stays_annotated_while_an_import_holds_the_library() {
    let folder = Folder::new("annotated-held");
    let rig = opened(&folder);
    let window = &rig.window;
    let shown = ids(window);
    window
        .imp()
        .library
        .borrow_mut()
        .as_mut()
        .expect("open")
        .save_annotations(shown[1], &blurred_everywhere())
        .expect("saved");
    window.refresh_assets();
    pump(SHORT);
    let grid = window.imp().asset_grid.get();
    let held = window.imp().library.take();
    let annotated = |id| {
        let asset = grid
            .visible_assets()
            .into_iter()
            .find(|asset| asset.id() == id)
            .expect("shown");
        window.is_annotated(&asset)
    };

    assert!(
        annotated(shown[1]),
        "Files would open on the original image"
    );
    assert!(!annotated(shown[0]));
    window.imp().library.replace(held);
}

fn an_annotated_image_stays_annotated_when_the_library_cannot_be_read() {
    let folder = Folder::new("annotated-unread");
    let rig = opened(&folder);
    let window = &rig.window;
    let id = ids(window)[1];
    let annotated = || {
        let asset = window
            .imp()
            .asset_grid
            .visible_assets()
            .into_iter()
            .find(|asset| asset.id() == id)
            .expect("shown");
        window.is_annotated(&asset)
    };
    let root = {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library
            .save_annotations(id, &blurred_everywhere())
            .expect("saved");
        library.root().to_path_buf()
    };
    window.refresh_assets();
    pump(SHORT);
    assert!(annotated());

    lose_the_database(&root);
    let library = window.imp().library.borrow();
    assert!(library.as_ref().expect("open").annotations(id).is_err());
    drop(library);

    assert!(annotated(), "Files would open on the original image");
}

fn lose_the_database(library: &std::path::Path) {
    for entry in std::fs::read_dir(library).expect("listed").flatten() {
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with("library.db")
        {
            std::fs::write(entry.path(), []).expect("emptied");
        }
    }
}

fn nothing_leaves_when_the_masks_cannot_be_read() {
    let folder = Folder::new("unread-masks");
    let rig = opened(&folder);
    let window = &rig.window;
    let shown = ids(window);
    let root = window
        .imp()
        .library
        .borrow()
        .as_ref()
        .map(|library| library.root().to_path_buf())
        .expect("open");
    let allowed = || {
        gtk::glib::MainContext::default()
            .block_on(window.output_is_allowed(&shown, super::Operation::Copy))
    };
    assert!(allowed());

    lose_the_database(&root);

    assert!(!allowed());
}

fn stopping_the_import_to_quit_closes_the_window_despite_its_summary() {
    let folder = Folder::new("stop-and-quit");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    pump(SHORT);
    let guard = window.begin_import().expect("an import");
    let library = window.imp().library.take().expect("library");
    window.close();
    pump(SHORT);
    pump_until(|| window.visible_dialog().is_some());
    let question = window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>()
        .expect("the question");
    question.emit_by_name::<()>("response", &[&"stop"]);
    question.force_close();

    assert!(window.restore_after_import(&guard, library));
    drop(guard);
    let summary = adw::AlertDialog::new(Some("Import Canceled"), None);
    summary.present(Some(window));
    pump(LONG);

    assert!(!window.is_visible(), "the window is still open");
}

fn a_closed_preview_no_longer_remembers_the_thumbnails_it_was_loading() {
    let folder = Folder::new("strip-late-thumbnail");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    window
        .settings()
        .set_boolean(crate::settings::PREVIEW_STRIP, true)
        .expect("the strip is shown");
    pump(LONG);
    let assets = window.imp().asset_grid.visible_assets();
    let first = assets[0].id();
    let preview = window.imp().asset_preview.get();
    window.open_preview(None);
    pump(SHORT);
    let cache = Rc::new(crate::thumbnails::ThumbnailCache::default());
    let slots = crate::thumbnails::hold_every_load_slot();
    preview.open(assets.clone(), 0, Rc::clone(&cache));
    pump(LONG);
    let strip = preview.imp().strip.get();
    let loading = strip.imp().loading.count();
    assert!(loading > 0, "the strip is loading its thumbnails");

    preview.close();
    drop(slots);
    pump(LONG);

    assert!(
        cache.remembered(first).is_none(),
        "an old thumbnail came back"
    );
    preview.open(assets, 0, Rc::clone(&cache));
    pump(LONG);
    assert!(
        cache.remembered(first).is_some(),
        "the strip stays empty when it is opened again"
    );
}

fn an_annotated_image_is_flattened_once_whatever_is_selected_meanwhile() {
    let folder = Folder::new("flattened-once");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let file = folder.0.join("secret.png");
    std::fs::write(&file, stripes().save_to_png_bytes()).expect("written");
    let (id, flat) = {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        let id = library
            .import_with_annotations(&file, &blurred_everywhere())
            .expect("imported");
        let render = library.annotation_render(id).expect("read");
        (id, render.expect("annotated").file)
    };
    let slot = crate::annotated_files::hold_the_flattening_slot();
    assert!(slot.is_some(), "nothing is being flattened");
    window.refresh_grid();
    let other = ids(window)
        .into_iter()
        .find(|other| *other != id)
        .expect("another image");
    let grid = &window.imp().asset_grid;
    for _ in 0..4 {
        grid.select_asset(id);
        pump(SHORT);
        grid.select_asset(other);
        pump(SHORT);
    }
    grid.select_asset(id);
    pump(LONG);
    assert!(!flat.exists(), "it did not wait for its turn");

    drop(slot);
    pump(LONG);
    assert!(flat.exists(), "the selected image is ready");
    let prepared = std::fs::read(&flat).expect("read");
    let shown = gtk::gdk::Texture::from_filename(&flat).expect("a picture");
    let quick = gtk::glib::MainContext::default()
        .block_on(crate::image_conversion::quick_png_bytes(&shown))
        .expect("encoded");
    assert!(prepared == quick, "it was not prepared the quick way");
}

fn the_keyboard_reaches_the_preview_even_when_the_clicked_row_takes_it_back() {
    let folder = Folder::new("keyboard-in-preview");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    pump(LONG);
    let preview = window.imp().asset_preview.get();

    let row = window
        .imp()
        .asset_grid
        .imp()
        .grid_view
        .first_child()
        .expect("a thumbnail");

    window.activate_asset(Some(1));
    assert!(row.grab_focus(), "the clicked row takes the keyboard");
    assert!(!preview.is_focus());
    pump(LONG);

    assert!(window.is_previewing());
    assert!(preview.is_focus(), "the keyboard is elsewhere");
}

fn open_and_close_a_dialog(window: &PigouneWindow) {
    let dialog = adw::PreferencesDialog::new();
    dialog.present(Some(window));
    pump(LONG);
    dialog.close();
    pump(LONG);
    pump(LONG);
}

fn a_note_being_typed_in_the_preview_keeps_the_keyboard_after_a_dialog() {
    let folder = Folder::new("note-after-dialog");
    let rig = opened(&folder);
    let window = &rig.window;
    window.set_default_size(1500, 900);
    window.present();
    pump(LONG);
    window.imp().asset_grid.select_assets(&ids(window)[..1]);
    window.activate_asset(Some(0));
    window.imp().asset_preview.set_show_details(true);
    let details = window.imp().asset_details.get();
    details.imp().credits_row.set_expanded(true);
    let note = details.imp().note_view.get();
    for _ in 0..10 {
        pump(LONG);
        if note.is_mapped() {
            break;
        }
    }
    assert!(note.is_mapped() && note.grab_focus(), "the note is shown");

    open_and_close_a_dialog(window);

    assert!(window.is_previewing());
    assert!(note.is_focus(), "the note lost the keyboard");
}

fn a_closed_dialog_gives_the_keyboard_back_to_the_images() {
    let folder = Folder::new("keyboard-after-dialog");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    pump(LONG);
    let grid = &window.imp().asset_grid;
    grid.select_assets(&ids(window)[..1]);
    let ask = || {
        open_and_close_a_dialog(window);
        gtk::prelude::GtkWindowExt::focus(window)
    };

    window.imp().import_button.grab_focus();
    let after_a_menu = ask();
    window.imp().grid_header.search_entry().grab_focus();
    let after_a_search = ask();

    assert!(
        after_a_menu.is_some_and(|focus| focus.is_ancestor(&grid.get())),
        "the keyboard is on a button"
    );
    assert!(
        after_a_search.is_some_and(|focus| focus.is::<gtk::Text>()),
        "the search lost the keyboard"
    );
}

fn dropping_on_a_tag_at_once_leaves_the_sidebar_where_it_was() {
    let folder = Folder::new("quick-drop");
    let rig = opened(&folder);
    let window = &rig.window;
    window.set_default_size(1500, 900);
    window.present();
    window.imp().asset_grid.select_assets(&ids(window)[..1]);
    window.add_tags_to_selected(vec!["animals/cat".to_owned()]);
    pump(LONG);
    let cloud =
        first_of::<crate::sidebar_tag_cloud::PigouneSidebarTagCloud>(&window.imp().sidebar.get())
            .expect("the tags are shown");
    assert_eq!(cloud.imp().level.get(), None);
    let (animals, pill) = cloud.imp().pills.borrow()[0].clone();
    let dragged = crate::drag_content::DraggedAssets(ids(window)[1..2].to_vec());
    let dropped = gtk::glib::BoxedValue(dragged.to_value());

    cloud.schedule_peek(Some(animals));
    let targets = pill.observe_controllers();
    let target = (0..targets.n_items())
        .filter_map(|position| targets.item(position).and_downcast::<gtk::DropTarget>())
        .find(|target| target.emit_by_name::<bool>("drop", &[&dropped, &1.0_f64, &1.0_f64]));
    assert!(target.is_some(), "the images are received");
    pump(Duration::from_millis(1400));

    assert_eq!(cloud.imp().level.get(), None, "the sub-tags stay open");
}

fn chosen_files_go_to_the_collection_where_the_import_was_asked() {
    let folder = Folder::new("import-place");
    let rig = opened(&folder);
    let window = &rig.window;
    let [wanted, gone] = {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        ["Wanted", "Gone"].map(|name| library.create_collection(name, None).expect("created"))
    };
    let held = || {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("open");
        let count = |view| library.visible_assets_in(view).expect("read").len();
        (count(AssetView::Collection(wanted)), count(AssetView::All))
    };
    let (_, before) = held();
    window.show_view(AssetView::Collection(wanted));
    let place = window.target_collection();
    window.show_view(AssetView::All);
    let context = gtk::glib::MainContext::default();

    context.block_on(window.import_chosen(vec![fixture("green-square.webp")], place));
    assert_eq!(held(), (1, before + 1));

    {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library
            .apply_collection_command(&pigoune_core::CollectionCommand::Delete { id: gone })
            .expect("removed");
    }
    let other = folder.0.join("other.png");
    std::fs::write(&other, stripes().save_to_png_bytes()).expect("written");
    context.block_on(window.import_chosen(vec![other], Some(gone)));
    assert_eq!(held(), (1, before + 2), "the image is kept all the same");
}

fn the_place_of_an_import_is_read_before_the_files_are_chosen() {
    let window = include_str!("window.rs");
    let choosers = [
        ("async fn choose_files_to_import(", "open_multiple_future"),
        (
            "async fn choose_folders_to_import(",
            "select_multiple_folders_future",
        ),
        ("async fn apply_wallpaper(", "wallpaper::set_wallpaper("),
    ];
    for (function, waiting) in choosers {
        let start = window.find(function).expect("the function is there");
        let body = &window[start..];
        let place = body.find("self.target_collection()").expect("a place");
        let wait = body.find(waiting).expect("a wait");
        assert!(place < wait, "{function}");
    }
}

fn barely_blurred() -> pigoune_core::annotations::AnnotationDocument {
    blurred(8.0, 2)
}

fn striped_with(
    window: &PigouneWindow,
    folder: &Folder,
    document: &pigoune_core::annotations::AnnotationDocument,
) -> AssetId {
    let file = folder.0.join("secret.png");
    std::fs::write(&file, stripes().save_to_png_bytes()).expect("written");
    let id = window
        .imp()
        .library
        .borrow_mut()
        .as_mut()
        .expect("open")
        .import_with_annotations(&file, document)
        .expect("imported");
    window.refresh_grid();
    id
}

fn annotate_again(
    window: &PigouneWindow,
    id: AssetId,
    document: &pigoune_core::annotations::AnnotationDocument,
) {
    window
        .imp()
        .library
        .borrow_mut()
        .as_mut()
        .expect("open")
        .save_annotations(id, document)
        .expect("saved");
}

fn a_copy_that_waits_carries_the_mask_saved_meanwhile() {
    let folder = Folder::new("copy-late-mask");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let slot = crate::annotated_files::hold_the_flattening_slot();
    assert!(slot.is_some(), "nothing is being flattened");
    let id = striped_with(window, &folder, &barely_blurred());
    window.imp().asset_grid.select_asset(id);
    let copying = window.clone();
    let done = Rc::new(std::cell::Cell::new(false));
    let finished = Rc::clone(&done);
    gtk::glib::spawn_future_local(async move {
        copying.copy_selected().await;
        finished.set(true);
    });
    pump(LONG);
    assert!(!done.get(), "the copy waits for its turn");

    annotate_again(window, id, &blurred_everywhere());
    drop(slot);
    pump_until(|| done.get());

    let copied = gtk::glib::MainContext::default()
        .block_on(window.clipboard().read_texture_future())
        .expect("read")
        .expect("a picture");
    assert!(hides_the_stripes(&copied), "the new mask is missing");
}

fn a_copy_that_waits_asks_about_the_mask_hidden_meanwhile() {
    let folder = Folder::new("copy-late-hidden-mask");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let slot = crate::annotated_files::hold_the_flattening_slot();
    let id = striped_with(window, &folder, &blurred_everywhere());
    window.imp().asset_grid.select_asset(id);
    let copying = window.clone();
    gtk::glib::spawn_future_local(async move { copying.copy_selected().await });
    pump(LONG);

    let mut hidden = blurred_everywhere();
    hidden.objects[0].state.hidden = true;
    annotate_again(window, id, &hidden);
    drop(slot);

    let asked = || {
        window
            .visible_dialog()
            .is_some_and(|dialog| dialog.is::<adw::AlertDialog>())
    };
    pump_until(asked);
    assert!(asked(), "the hidden mask is shown without a question");
}

fn a_wallpaper_that_waits_carries_the_mask_saved_meanwhile() {
    let folder = Folder::new("wallpaper-late-mask");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let slot = crate::annotated_files::hold_the_flattening_slot();
    let id = striped_with(window, &folder, &barely_blurred());
    window.imp().asset_grid.select_asset(id);
    let asking = window.clone();
    gtk::glib::spawn_future_local(async move { asking.prepare_selected_as_wallpaper().await });
    pump(LONG);
    assert!(window.visible_dialog().is_none(), "it waits for its turn");

    annotate_again(window, id, &blurred_everywhere());
    drop(slot);
    pump_until(|| window.visible_dialog().is_some());

    let dialog = window
        .visible_dialog()
        .and_downcast::<crate::wallpaper_dialog::PigouneWallpaperDialog>()
        .expect("the wallpaper is prepared");
    let stage = dialog.imp().stage.get();
    pump_until(|| stage.imp().texture.borrow().is_some());
    let shown = stage.imp().texture.borrow().clone().expect("a picture");
    assert!(hides_the_stripes(&shown), "the new mask is missing");
}

fn a_wallpaper_asks_before_showing_what_a_hidden_mask_covered() {
    let folder = Folder::new("wallpaper-masks");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let mut masked = blurred_everywhere();
    masked.objects[0].state.hidden = true;
    let id = {
        let file = folder.0.join("secret.png");
        std::fs::write(&file, stripes().save_to_png_bytes()).expect("written");
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library
            .import_with_annotations(&file, &masked)
            .expect("imported")
    };
    window.refresh_grid();
    window.imp().asset_grid.select_asset(id);
    pump(LONG);
    let ask = || {
        let asking = window.clone();
        gtk::glib::spawn_future_local(async move {
            asking.prepare_selected_as_wallpaper().await;
        });
        pump(LONG);
        window.visible_dialog().expect("something is shown")
    };

    let question = ask()
        .downcast::<adw::AlertDialog>()
        .expect("the hidden mask is asked about first");
    question.close();
    pump(LONG);
    pump(LONG);
    assert!(window.visible_dialog().is_none(), "nothing is prepared");

    window
        .imp()
        .library
        .borrow_mut()
        .as_mut()
        .expect("open")
        .save_annotations(id, &blurred_everywhere())
        .expect("shown again");
    assert!(
        !ask().is::<adw::AlertDialog>(),
        "a shown mask needs no question"
    );
}

fn escape_closes_the_choosers_while_searching() {
    let folder = Folder::new("chooser-escape");
    let rig = opened(&folder);
    let window = &rig.window;
    let closes = || {
        pump(SHORT);
        pump_until(|| window.visible_dialog().is_some());
        let dialog = window.visible_dialog().expect("the choices are offered");
        let search = first_of::<gtk::SearchEntry>(&dialog).expect("a search");
        search.emit_by_name::<()>("stop-search", &[]);
        pump_until(|| window.visible_dialog().is_none());
        assert!(window.visible_dialog().is_none(), "still open");
    };

    crate::tag_chooser::present(window, "Tags", Vec::new(), |_| panic!("nothing is chosen"));
    closes();
    crate::collection_chooser::present(window, crate::collection_chooser::Offer::default(), |_| {
        panic!("nothing is chosen")
    });
    closes();
}

fn the_tag_shortcut_opens_the_panel_of_the_preview() {
    let folder = Folder::new("tag-shortcut-preview");
    let rig = opened(&folder);
    let window = &rig.window;
    window.set_default_size(1500, 900);
    window.present();
    pump(LONG);
    window.imp().grid_header.details_button().set_active(false);
    window.imp().asset_grid.select_assets(&ids(window)[..1]);
    window.activate_asset(Some(0));
    let preview = window.imp().asset_preview.get();
    preview.set_show_details(false);
    pump(LONG);
    let details = window.imp().asset_details.get();

    gtk::prelude::WidgetExt::activate_action(window, "win.add-tag", None).expect("offered");
    pump_until(|| details.is_mapped() && focus_is_in(window, &details));

    assert!(preview.show_details(), "the panel beside the image opens");
    assert!(!window.imp().grid_header.details_button().is_active());
    assert!(focus_is_in(window, &details), "the tag can be typed");
    preview.set_show_details(false);
    preview.close();
    pump(SHORT);
}

fn labels_of(menu: &gtk::gio::MenuModel) -> Vec<Vec<String>> {
    (0..menu.n_items())
        .filter_map(|position| menu.item_link(position, "section"))
        .map(|section| {
            (0..section.n_items())
                .filter_map(|item| section.item_attribute_value(item, "label", None))
                .filter_map(|label| label.get::<String>())
                .collect()
        })
        .collect()
}

fn collections_submenu(menu: &gtk::gio::MenuModel) -> Option<gtk::gio::MenuModel> {
    (0..menu.n_items())
        .filter_map(|position| menu.item_link(position, "section"))
        .find_map(|section| {
            (0..section.n_items()).find_map(|item| section.item_link(item, "submenu"))
        })
}

fn the_menu_of_an_image_keeps_its_places_in_a_submenu() {
    const FROM_ALL: &str = "Remove from All Collections";
    let folder = Folder::new("image-menu");
    let rig = rig();
    let window = &rig.window;
    window.show_library(library_with(&folder, "Menu", "logos_2026", &PICTURES));
    window.present();
    pump(SHORT);
    let image = ids(window)[0];
    let (logos, other) = {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        let logos = library.visible_collections().expect("collections")[0].id;
        let other = library.create_collection("Other", None).expect("created");
        (logos, other)
    };
    window.go_to_view(AssetView::Collection(logos), Vec::new());
    window.imp().asset_grid.select_assets(&[image]);
    pump(LONG);

    let menu = window.asset_menu();
    let groups = labels_of(&menu);
    assert_eq!(groups[0].len(), 3, "{groups:?}");
    assert_eq!(
        groups[1],
        ["Annotate…", "Add a New Version…", "Find Similar…"]
    );
    assert_eq!(groups[3].last().map(String::as_str), Some("Collections"));
    assert_eq!(groups[4], ["Move to Trash"]);
    let places = collections_submenu(&menu).expect("a submenu");
    assert_eq!(
        labels_of(&places),
        [[
            "Move to a Collection…",
            "Remove from the Collection “logos__2026”"
        ]],
        "removing from everywhere would do the same"
    );

    {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library
            .apply_collection_command(&pigoune_core::CollectionCommand::AddAssets {
                collection: other,
                assets: vec![image],
            })
            .expect("added");
    }
    let places = collections_submenu(&window.asset_menu()).expect("a submenu");
    assert_eq!(
        labels_of(&places)[0].last().map(String::as_str),
        Some(FROM_ALL)
    );
}

fn clicks_at(dialog: &adw::Dialog, pressed: (f64, f64), released: (f64, f64)) {
    let click = controllers_of(dialog)
        .into_iter()
        .find_map(|controller| controller.downcast::<gtk::GestureClick>().ok())
        .expect("the clicks around the choices are followed");
    click.emit_by_name::<()>("pressed", &[&1_i32, &pressed.0, &pressed.1]);
    click.emit_by_name::<()>("released", &[&1_i32, &released.0, &released.1]);
}

fn controllers_of(widget: &impl IsA<gtk::Widget>) -> Vec<gtk::EventController> {
    let controllers = widget.observe_controllers();
    (0..controllers.n_items())
        .filter_map(|position| controllers.item(position).and_downcast())
        .collect()
}

fn a_click_outside_closes_the_choosers() {
    let folder = Folder::new("chooser-outside");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    pump(SHORT);
    crate::tag_chooser::present(window, "Tags", Vec::new(), |_| panic!("nothing is chosen"));
    pump_until(|| window.visible_dialog().is_some());
    let dialog = window.visible_dialog().expect("the choices are offered");
    let content = dialog.child().expect("a content");
    pump_until(|| content.width() > 0);
    pump(LONG);
    let bounds = content.compute_bounds(&dialog).expect("a place");
    let inside = (
        f64::from(bounds.x() + bounds.width() / 2.0),
        f64::from(bounds.y() + bounds.height() / 2.0),
    );
    let outside = (2.0, f64::from(dialog.height()) - 2.0);

    for (pressed, released) in [(inside, inside), (inside, outside), (outside, inside)] {
        clicks_at(&dialog, pressed, released);
        pump(SHORT);
        assert!(window.visible_dialog().is_some(), "only a click around");
    }
    clicks_at(&dialog, outside, outside);
    pump_until(|| window.visible_dialog().is_none());
    assert!(window.visible_dialog().is_none(), "still open");
}

fn the_choosers_show_a_name_above_its_parents() {
    let folder = Folder::new("chooser-paths");
    let rig = opened(&folder);
    let window = &rig.window;
    {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        let clients = library.create_collection("Clients", None).expect("created");
        library
            .create_collection("A rather long name of collection", Some(clients))
            .expect("created");
    }
    window.present();
    pump(SHORT);
    window.ask_where_to_go();
    pump_until(|| window.visible_dialog().is_some());
    let dialog = window.visible_dialog().expect("the places are offered");
    let search = first_of::<gtk::SearchEntry>(&dialog).expect("a search");
    search.set_text("rather long");
    let list = first_of::<gtk::ListBox>(&dialog).expect("a list");
    let shown = || {
        list.row_at_index(0)
            .map(|row| all_of::<gtk::Label>(&row))
            .unwrap_or_default()
    };
    let texts = || {
        shown()
            .iter()
            .map(|label| label.label().to_string())
            .collect::<Vec<_>>()
    };
    let expected = ["A rather long name of collection", "Clients"];
    pump_until(|| texts() == expected && shown()[0].width() > 0);
    assert_eq!(texts(), expected);
    assert!(!shown()[0].layout().is_ellipsized(), "the name has room");
    dialog.close();
}

fn asset_with_the_keyboard(window: &PigouneWindow) -> Option<AssetId> {
    let focus = gtk::prelude::GtkWindowExt::focus(window)?;
    if let Some(mosaic) = focus.downcast_ref::<crate::mosaic_view::PigouneMosaicView>() {
        let shown = window.imp().asset_grid.visible_assets();
        return shown
            .get(mosaic.cursor()? as usize)
            .map(crate::asset_object::PigouneAssetObject::id);
    }
    let shown = first_of::<crate::asset_tile::PigouneAssetTile>(&focus)
        .and_then(|tile| tile.asset())
        .or_else(|| {
            first_of::<crate::list_thumbnail::PigouneListThumbnail>(&focus)
                .and_then(|thumbnail| thumbnail.asset())
        });
    shown.map(|asset| asset.id())
}

fn another_view_keeps_the_keyboard_on_the_selected_image() {
    let folder = Folder::new("view-focus");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    pump(LONG);
    let grid = window.imp().asset_grid.get();
    let last = *grid
        .visible_assets()
        .iter()
        .map(crate::asset_object::PigouneAssetObject::id)
        .collect::<Vec<_>>()
        .last()
        .expect("an image");
    grid.select_asset(last);
    grid.focus_selected_later();
    pump_until(|| grid.holds_focus());

    for mode in ["list", "grid", "mosaic", "grid"] {
        window.choose_view_mode(mode);
        pump(LONG);
        pump_until(|| grid.holds_focus());
        assert_eq!(asset_with_the_keyboard(window), Some(last), "{mode}");
    }
}

fn put_the_details_beside_the_images(window: &PigouneWindow) {
    window.present();
    pump(LONG);
    window.imp().details_split.set_collapsed(false);
    window.imp().grid_header.details_button().set_active(true);
    pump(LONG);
}

fn a_renaming_ended_by_the_keyboard_comes_back_to_the_images() {
    let folder = Folder::new("rename-back");
    let rig = opened(&folder);
    let window = &rig.window;
    put_the_details_beside_the_images(window);
    let grid = window.imp().asset_grid.get();
    let details = window.imp().asset_details.get();
    let rename = |name: &str| {
        pump(LONG);
        window.start_renaming_selected();
        pump(SHORT);
        details.imp().name_label.set_text(name);
        details.imp().name_label.stop_editing(true);
        pump(LONG);
    };
    grid.select_asset(ids(window)[1]);
    grid.focus_selected_later();
    pump_until(|| grid.holds_focus());

    rename("holiday");
    pump_until(|| grid.holds_focus());
    assert!(grid.holds_focus(), "the keyboard stays beside the name");

    details.focus_tag_entry();
    pump_until(|| details.holds_focus());
    rename("winter");
    assert!(!grid.holds_focus(), "it was not in the images before");
}

fn focus_is_in(window: &PigouneWindow, place: &impl gtk::prelude::IsA<gtk::Widget>) -> bool {
    gtk::prelude::GtkWindowExt::focus(window).is_some_and(|focus| focus.is_ancestor(place))
}

fn removing_the_shown_tag_gives_the_keyboard_to_the_images() {
    let folder = Folder::new("remove-shown-tag");
    let rig = opened(&folder);
    let window = &rig.window;
    put_the_details_beside_the_images(window);
    let all = ids(window);
    window.imp().asset_grid.select_assets(&all);
    window.add_tags_to_selected(vec!["shown".to_owned()]);
    let tag = {
        let library = window.imp().library.borrow();
        library.as_ref().expect("open").tags().expect("tags")[0].id
    };
    window.go_to_view(AssetView::Tag(tag), Vec::new());
    window.imp().asset_grid.select_assets(&all[..1]);
    pump(LONG);
    let details = window.imp().asset_details.get();
    details.focus_tag_entry();
    pump(LONG);
    pump_until(|| focus_is_in(window, &details));
    assert!(focus_is_in(window, &details));

    window.remove_tag_from_selected(tag);

    let grid = window.imp().asset_grid.get();
    pump_until(|| focus_is_in(window, &grid));
    pump(LONG);
    assert!(
        focus_is_in(window, &grid),
        "{:?}",
        gtk::prelude::GtkWindowExt::focus(window)
    );
}

fn the_editor_has_the_keyboard_as_soon_as_it_opens() {
    let folder = Folder::new("editor-keyboard");
    let rig = opened(&folder);
    let window = &rig.window;
    put_the_details_beside_the_images(window);
    window.imp().asset_grid.select_asset(ids(window)[1]);
    pump(LONG);
    let details = window.imp().asset_details.get();
    let button = first_of::<gtk::Button>(&details).expect("a button beside the image");
    button.grab_focus();
    assert!(details.holds_focus());

    let asking = window.clone();
    gtk::glib::spawn_future_local(async move { asking.annotate_selected().await });
    pump_until(|| window.is_editing());
    pump(LONG);

    let editor = window.imp().editor.get();
    assert!(
        focus_is_in(window, &editor),
        "{:?}",
        gtk::prelude::GtkWindowExt::focus(window)
    );
}

fn a_dialog_closed_over_the_open_sidebar_leaves_the_keyboard_there() {
    let folder = Folder::new("sidebar-keyboard");
    let rig = opened(&folder);
    let window = &rig.window;
    window.set_default_size(440, 700);
    window.present();
    pump(LONG);
    let split = window.imp().sidebar_split.get();
    split.set_collapsed(true);
    split.set_show_sidebar(true);
    pump(LONG);
    gtk::prelude::GtkWindowExt::set_focus(window, None::<&gtk::Widget>);

    open_and_close_a_dialog(window);

    let sidebar = window.imp().sidebar.get();
    pump_until(|| focus_is_in(window, &sidebar));
    assert!(
        focus_is_in(window, &sidebar),
        "{:?}",
        gtk::prelude::GtkWindowExt::focus(window)
    );
}

fn a_held_key_acts_only_once_on_the_window() {
    let folder = Folder::new("held-key");
    let rig = opened(&folder);
    let window = &rig.window;
    put_the_details_beside_the_images(window);
    let delete_keycode = 119_u32;
    let stops = |key: gtk::gdk::Key| {
        window
            .observe_controllers()
            .iter::<gtk::glib::Object>()
            .filter_map(|found| found.ok().and_downcast::<gtk::EventControllerKey>())
            .filter(|keys| keys.propagation_phase() == gtk::PropagationPhase::Capture)
            .any(|keys| {
                keys.emit_by_name::<bool>(
                    "key-pressed",
                    &[
                        &gtk::glib::translate::IntoGlib::into_glib(key),
                        &delete_keycode,
                        &gtk::gdk::ModifierType::empty(),
                    ],
                )
            })
    };

    assert!(!stops(gtk::gdk::Key::Delete), "the first press acts");
    assert!(stops(gtk::gdk::Key::Delete), "the repeated one does not");
    assert!(!stops(gtk::gdk::Key::Right), "a held arrow goes on");

    window.imp().grid_header.focus_search();
    pump_until(|| {
        gtk::prelude::GtkWindowExt::focus(window).is_some_and(|focus| focus.is::<gtk::Text>())
    });
    assert!(
        !stops(gtk::gdk::Key::Delete),
        "a held key goes on in a text"
    );
}

fn the_search_keeps_the_keyboard_it_took_during_a_renaming() {
    let folder = Folder::new("rename-then-search");
    let rig = opened(&folder);
    let window = &rig.window;
    put_the_details_beside_the_images(window);
    let grid = window.imp().asset_grid.get();
    grid.select_asset(ids(window)[1]);
    grid.focus_selected_later();
    pump_until(|| grid.holds_focus());
    window.start_renaming_selected();
    pump(SHORT);
    let name = window.imp().asset_details.imp().name_label.get();
    name.set_text("holiday");

    gtk::prelude::WidgetExt::activate_action(window, super::SEARCH_ACTION, None)
        .expect("the search answers");
    pump(LONG);
    pump(LONG);

    assert!(focus_is_in(
        window,
        &window.imp().grid_header.search_entry()
    ));
    assert!(!name.is_editing(), "the name is still being typed");
    assert!(grid_names(window).contains(&"holiday".to_owned()));
}

fn a_recent_library_that_is_away_stays_in_the_list() {
    let folder = Folder::new("recent-away");
    let rig = opened(&folder);
    let window = &rig.window;
    let away = folder.0.join("Away.pigoune").to_string_lossy().into_owned();
    window.store_recent_libraries(std::slice::from_ref(&away));

    window.open_recent_library(&away);

    assert!(
        window.visible_dialog().is_some(),
        "the failure is explained"
    );
    assert_eq!(window.recent_library_paths(), [away]);
}

fn a_repair_can_only_be_accepted_after_a_pause() {
    let alert = super::repair_alert(std::path::Path::new("/nowhere/Photos.pigoune"));

    assert_eq!(alert.heading().as_deref(), Some("Repair “Photos”?"));
    assert!(!alert.is_response_enabled(super::REPAIR_RESPONSE));
    assert!(alert.is_response_enabled(super::CLOSE_RESPONSE));
    assert_eq!(alert.close_response(), super::CLOSE_RESPONSE);
    assert_eq!(alert.default_response(), None);
}

fn the_same_opening_failure_is_explained_once() {
    let folder = Folder::new("explained-once");
    let rig = opened(&folder);
    let window = &rig.window;
    let away = folder.0.join("Away.pigoune").to_string_lossy().into_owned();

    window.open_recent_library(&away);
    let shown = window.visible_dialog().expect("the failure is explained");
    window.open_recent_library(&away);

    assert_eq!(window.visible_dialog(), Some(shown.clone()));
    shown.close();
    pump_until(|| window.visible_dialog().is_none());
    assert!(
        window.visible_dialog().is_none(),
        "one explanation is enough"
    );
}

fn the_details_of_a_library_close_with_it() {
    let folder = Folder::new("info-one");
    let other_folder = Folder::new("info-two");
    let rig = opened(&folder);
    let window = &rig.window;
    window.show_library_info();
    pump(SHORT);
    assert!(window.visible_dialog().is_some());

    window.show_library(library_with(&other_folder, "Two", "Beta", &PICTURES));

    pump_until(|| window.visible_dialog().is_none());
    assert!(
        window.visible_dialog().is_none(),
        "the figures of the other library stay"
    );
}

fn undoable_toast(window: &PigouneWindow) -> String {
    let offered = window.imp().undo_toast.borrow();
    offered
        .as_ref()
        .and_then(|(toast, _)| toast.title())
        .map(|title| title.to_string())
        .unwrap_or_default()
}

fn last_toast() -> String {
    super::import_tests::TOASTS.with(|shown| shown.borrow().last().cloned().unwrap_or_default())
}

mod silent_source {
    use gtk::subclass::prelude::*;
    use gtk::{gdk, gio, glib};

    mod imp {
        use std::pin::Pin;

        use gtk::gio::prelude::OutputStreamExtManual;

        use super::*;

        #[derive(Default)]
        pub struct SilentSource {
            pub late_answer: std::cell::RefCell<Option<glib::Bytes>>,
        }

        #[glib::object_subclass]
        impl ObjectSubclass for SilentSource {
            const NAME: &'static str = "PigouneSilentSource";
            type Type = super::SilentSource;
            type ParentType = gdk::ContentProvider;
        }

        impl ObjectImpl for SilentSource {}

        impl ContentProviderImpl for SilentSource {
            fn formats(&self) -> gdk::ContentFormats {
                gdk::ContentFormats::new(&["image/png"])
            }

            fn write_mime_type_future(
                &self,
                _mime_type: &str,
                stream: &gio::OutputStream,
                priority: glib::Priority,
            ) -> Pin<Box<dyn Future<Output = Result<(), glib::Error>> + 'static>> {
                let Some(answer) = self.late_answer.borrow().clone() else {
                    return Box::pin(std::future::pending());
                };
                let stream = stream.clone();
                Box::pin(async move {
                    glib::timeout_future(super::super::LONG).await;
                    stream
                        .write_all_future(answer, priority)
                        .await
                        .map(|_| ())
                        .map_err(|(_, error)| error)
                })
            }
        }
    }

    glib::wrapper! {
        pub struct SilentSource(ObjectSubclass<imp::SilentSource>)
            @extends gdk::ContentProvider;
    }
}

fn paste_from_a_silent_application(window: &PigouneWindow) {
    paste_from(window, None);
}

fn paste_from(window: &PigouneWindow, late_answer: Option<gtk::glib::Bytes>) {
    let source: silent_source::SilentSource = gtk::glib::Object::new();
    source.imp().late_answer.replace(late_answer);
    window
        .clipboard()
        .set_content(Some(&source))
        .expect("offered");
    let pasting = window.clone();
    gtk::glib::spawn_future_local(async move { pasting.paste().await });
    pump(SHORT);
    assert!(window.imp().importing.get(), "the paste waits");
}

fn a_paste_from_an_application_that_does_not_answer_is_given_up() {
    let folder = Folder::new("silent-paste");
    let rig = opened(&folder);
    let window = &rig.window;
    paste_from_a_silent_application(window);

    pump_until(|| !window.imp().importing.get());

    assert!(!window.imp().importing.get(), "the window is free again");
    assert!(last_toast().contains("does not answer"), "{}", last_toast());
}

fn a_slow_paste_is_not_given_up_like_a_silent_one() {
    let folder = Folder::new("slow-paste");
    let rig = opened(&folder);
    let window = &rig.window;
    let before = ids(window).len();

    paste_from(window, Some(large_picture().save_to_png_bytes()));
    pump_until(|| !window.imp().importing.get());

    assert_eq!(ids(window).len(), before + 1, "{}", last_toast());
}

fn stopping_an_import_ends_a_paste_that_still_waits() {
    let folder = Folder::new("silent-paste-stopped");
    let rig = opened(&folder);
    let window = &rig.window;
    paste_from_a_silent_application(window);

    window
        .imp()
        .import_cancel
        .store(true, std::sync::atomic::Ordering::Relaxed);
    pump(Duration::from_millis(200));

    assert!(!window.imp().importing.get(), "the window can close");
}

fn saving_annotations_without_a_library_is_never_silent() {
    let folder = Folder::new("save-nowhere");
    let rig = opened(&folder);
    let window = &rig.window;
    let id = ids(window)[0];
    let capture_of = |item| crate::editor::EditedCapture {
        item,
        source_png: picture().save_to_png_bytes().to_vec(),
        document: blurred_everywhere(),
        pictures: Vec::new(),
    };
    let library = window.imp().library.take();

    for item in [None, Some(id)] {
        assert!(!window.save_capture(&capture_of(item)));
        pump(SHORT);
        pump_until(|| window.visible_dialog().is_some());
        window
            .visible_dialog()
            .expect("the failure is told")
            .force_close();
        pump(SHORT);
    }
    window.imp().importing.set(true);
    super::import_tests::TOASTS.with(|toasts| toasts.borrow_mut().clear());
    assert!(!window.save_capture(&capture_of(None)));
    let told = super::import_tests::TOASTS.with(|toasts| toasts.borrow().len());
    assert_eq!(told, 1, "the import is named");
    window.imp().importing.set(false);
    window.imp().library.replace(library);
}

fn with_a_note(png: &[u8]) -> Vec<u8> {
    let note = b"\0\0\0\x0dtEXtTaken\0by me\0\0\0\0\0\0";
    [&png[..33], &note[..], &png[33..]].concat()
}

fn stored_original_of(window: &PigouneWindow, id: AssetId) -> Vec<u8> {
    let library = window.imp().library.borrow();
    let library = library.as_ref().expect("open");
    let asset = library.asset(id).expect("read").expect("present");
    std::fs::read(library.root().join(&asset.stored_path)).expect("read")
}

fn saved_capture(window: &PigouneWindow) -> Vec<u8> {
    let before = ids(window);
    let editor = window.imp().editor.get();
    let saved = gtk::glib::MainContext::default().block_on(editor.request_save());
    assert!(saved, "the capture is saved");
    let id = ids(window)
        .into_iter()
        .find(|id| !before.contains(id))
        .expect("the capture is in the library");
    stored_original_of(window, id)
}

fn pixels_of(png: &[u8]) -> Vec<u8> {
    let bytes = gtk::glib::Bytes::from(png);
    let texture = gtk::gdk::Texture::from_bytes(&bytes).expect("a picture");
    let mut downloader = gtk::gdk::TextureDownloader::new(&texture);
    downloader.set_format(gtk::gdk::MemoryFormat::R8g8b8a8);
    downloader.download_bytes().0.to_vec()
}

fn a_screenshot_is_saved_as_it_was_taken_without_its_notes() {
    let folder = Folder::new("screenshot-as-taken");
    let rig = opened(&folder);
    let window = &rig.window;
    let picture = stripes_of(200).save_to_png_bytes().to_vec();
    let shot = folder.0.join("shot.png");
    std::fs::write(&shot, with_a_note(&picture)).expect("written");

    window.annotate_screenshot(shot_in(&shot));
    let draft = crate::capture_draft::Draft::standard();
    pump_until(|| draft.load().is_some());

    let (kept, _) = draft.load().expect("a draft");
    assert_eq!(std::fs::read(kept).expect("read"), picture);
    assert_eq!(saved_capture(window), picture);
}

fn a_picture_left_before_it_is_encoded_comes_back_whole() {
    let folder = Folder::new("left-at-once");
    let rig = opened(&folder);
    let window = &rig.window;
    let shown = stripes_of(300);
    let pixels = pixels_of(&shown.save_to_png_bytes());
    let draft = crate::capture_draft::Draft::standard();
    window.annotate_texture(&shown);

    assert!(window.keep_draft(), "the picture is kept at once");
    let (kept, document) = draft.load().expect("a draft");
    let kept_at_once = std::fs::read(&kept).expect("read");
    assert_eq!(pixels_of(&kept_at_once), pixels);

    window.close_editor();
    let editor = window.imp().editor.get();
    editor.resume(&kept, document).expect("resumed");
    window.show_editor();
    let saved = saved_capture(window);
    assert!(
        crate::new_picture::is_a_png(&saved),
        "the library gets a PNG"
    );
    assert_eq!(pixels_of(&saved), pixels);
    assert!(!draft.has_content());
}

fn saving_uses_the_encoding_that_already_runs() {
    let folder = Folder::new("one-encoding");
    let rig = opened(&folder);
    let window = &rig.window;
    window.annotate_texture(&stripes_of(300));
    let imp = window.imp().editor.get();
    assert!(imp.imp().original_png.borrow().is_none(), "not encoded yet");

    let saved = saved_capture(window);

    assert_eq!(
        pixels_of(&saved),
        pixels_of(&stripes_of(300).save_to_png_bytes())
    );
    assert!(
        imp.imp().original_png.borrow().is_none(),
        "nothing is kept in memory once the editor is closed"
    );
}

fn given_by_another_application(window: &PigouneWindow, png: Vec<u8>) -> NewPicture {
    let clipboard = window.clipboard();
    let content =
        gtk::gdk::ContentProvider::for_bytes("image/png", &gtk::glib::Bytes::from_owned(png));
    clipboard.set_content(Some(&content)).expect("offered");
    let reading = crate::pasted_content::read_from(
        &clipboard,
        crate::pasted_content::Giver::AnotherApplication,
    );
    match gtk::glib::MainContext::default().block_on(reading) {
        crate::pasted_content::Pasted::Image(picture) => picture,
        _ => panic!("a picture is given"),
    }
}

fn a_pasted_png_is_imported_as_it_was_given() {
    let folder = Folder::new("paste-as-given");
    let rig = opened(&folder);
    let window = &rig.window;
    let before = ids(window);
    let png = stripes_of(200).save_to_png_bytes().to_vec();
    let picture = given_by_another_application(window, with_a_note(&png));
    assert_eq!(picture.png.as_deref(), Some(png.as_slice()));

    let guard = window.begin_import().expect("the paste starts");
    let main_loop = gtk::glib::MainContext::default();
    main_loop.block_on(window.import_pasted_image(&guard, picture, None));
    drop(guard);

    let id = ids(window)
        .into_iter()
        .find(|id| !before.contains(id))
        .expect("imported");
    assert_eq!(stored_original_of(window, id), png);
}

fn a_late_screenshot_asks_before_it_replaces_annotations() {
    let folder = Folder::new("late-screenshot");
    let rig = opened(&folder);
    let window = &rig.window;
    window.annotate_texture(&picture());
    draw_a_rectangle(&window.imp().editor.get());
    let shot = folder.0.join("late.png");
    picture()
        .save_to_png(&shot)
        .expect("the screenshot is written");
    let drawn = window.imp().editor.imp().draft_generation.get();

    let receiving = window.clone();
    let taken = shot.clone();
    gtk::glib::spawn_future_local(async move {
        receiving
            .receive_late_screenshot(
                Shot::opened(
                    ScreenshotOutcome::Taken(taken),
                    std::time::SystemTime::now(),
                )
                .await,
            )
            .await;
    });
    pump(SHORT);
    pump_until(|| window.visible_dialog().is_some());
    window
        .visible_dialog()
        .expect("a question is asked")
        .force_close();
    pump(SHORT);

    let editor = window.imp().editor.get();
    assert_eq!(
        editor.imp().draft_generation.get(),
        drawn,
        "nothing is lost"
    );
    assert!(shot.exists(), "the screenshot is still on the disk");
    window.leave_editor();
}

fn a_late_screenshot_never_erases_annotations_kept_aside() {
    let folder = Folder::new("late-screenshot-kept");
    let rig = opened(&folder);
    let window = &rig.window;
    let draft = crate::capture_draft::Draft::standard();
    window.annotate_texture(&picture());
    draw_a_rectangle(&window.imp().editor.get());
    window.show_library(library_with(&folder, "Other", "Beta", &PICTURES));
    let shot = folder.0.join("late.png");
    picture()
        .save_to_png(&shot)
        .expect("the screenshot is written");

    let receiving = window.clone();
    let taken = shot.clone();
    gtk::glib::spawn_future_local(async move {
        receiving
            .receive_late_screenshot(
                Shot::opened(
                    ScreenshotOutcome::Taken(taken),
                    std::time::SystemTime::now(),
                )
                .await,
            )
            .await;
    });
    pump(SHORT);

    assert!(!window.is_editing(), "the question comes first");
    let (_, kept) = draft.load().expect("the annotations are still there");
    assert!(!kept.objects.is_empty(), "nothing is lost");
    window
        .visible_dialog()
        .expect("the annotations are offered")
        .force_close();
    pump(SHORT);
    assert!(draft.load().is_some());
    assert!(shot.exists(), "the screenshot is still on the disk");
    draft.clear();
}

fn a_closed_window_is_told_from_a_hidden_one() {
    let folder = Folder::new("closed-window");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    pump(SHORT);

    window.set_visible(false);
    pump(SHORT);
    assert!(!window.is_closed(), "it only hides during a screenshot");

    window.set_visible(true);
    window.close();
    pump_until(|| window.is_closed());
}

fn a_move_starts_from_the_collection_where_it_was_asked() {
    let folder = Folder::new("move-asked-in");
    let rig = opened(&folder);
    let window = &rig.window;
    let asset = ids(window)[0];
    let [first, second, third] = {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        ["First", "Second", "Third"].map(|name| {
            let collection = library.create_collection(name, None).expect("created");
            if name != "Third" {
                library
                    .apply_collection_command(&pigoune_core::CollectionCommand::AddAssets {
                        collection,
                        assets: vec![asset],
                    })
                    .expect("added");
            }
            collection
        })
    };
    window.go_to_view(AssetView::Collection(first), Vec::new());
    window.imp().asset_grid.select_asset(asset);
    window.ask_collection_to_move_selected();
    pump(SHORT);
    pump_until(|| window.visible_dialog().is_some());
    let dialog = window
        .visible_dialog()
        .expect("the collections are offered");

    window.go_to_view(AssetView::All, Vec::new());
    let search = first_of::<gtk::SearchEntry>(&dialog).expect("a search");
    search.set_text("Third");
    search.emit_activate();
    pump(SHORT);

    let library = window.imp().library.borrow();
    let held = library
        .as_ref()
        .expect("open")
        .collections_of(asset)
        .expect("collections");
    assert!(held.contains(&third) && held.contains(&second));
    assert!(!held.contains(&first));
}

fn an_image_already_in_the_sub_collection_is_not_said_to_move() {
    let folder = Folder::new("already-there");
    let rig = opened(&folder);
    let window = &rig.window;
    let all = ids(window);
    let (parent, child) = {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        let parent = library.create_collection("Parent", None).expect("created");
        let child = library
            .create_collection("Child", Some(parent))
            .expect("created");
        for (collection, asset) in [(child, all[0]), (parent, all[1])] {
            library
                .apply_collection_command(&pigoune_core::CollectionCommand::AddAssets {
                    collection,
                    assets: vec![asset],
                })
                .expect("added");
        }
        (parent, child)
    };
    window.go_to_view(AssetView::Collection(parent), Vec::new());

    window.drop_assets_on_collection(child, &all[..1], false);
    assert!(last_toast().contains("already"), "{}", last_toast());

    window.drop_assets_on_collection(child, &all[..2], false);
    let library = window.imp().library.borrow();
    let held = library
        .as_ref()
        .expect("open")
        .collections_of(all[1])
        .expect("collections");
    assert!(
        held.contains(&child) && !held.contains(&parent),
        "the other one still moves"
    );
}

fn the_choosers_say_when_nothing_is_found() {
    let folder = Folder::new("nothing-found");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let says_so = |text: &str| {
        pump(SHORT);
        pump_until(|| window.visible_dialog().is_some());
        let dialog = window.visible_dialog().expect("the choices are offered");
        let search = first_of::<gtk::SearchEntry>(&dialog).expect("a search");
        search.set_text("nowhere");
        pump(LONG);
        let list = first_of::<gtk::ListBox>(&dialog).expect("a list");
        let label = first_of::<gtk::Label>(&list).expect("an explanation");
        assert_eq!(label.label(), text);
        assert!(label.is_child_visible());
        dialog.close();
        pump(LONG);
    };

    crate::tag_chooser::present(window, "Tags", Vec::new(), |_| {});
    says_so("No tag found");
    crate::collection_chooser::present(
        window,
        crate::collection_chooser::Offer {
            top_level: Some("Top".to_owned()),
            ..crate::collection_chooser::Offer::default()
        },
        |_| {},
    );
    says_so("No collection found");
}

fn an_undone_favorite_darkens_the_star_of_the_preview() {
    let folder = Folder::new("preview-star");
    let rig = opened(&folder);
    let window = &rig.window;
    let first = ids(window)[0];
    window.imp().asset_grid.select_asset(first);
    window.toggle_favorite();
    window.go_to_view(AssetView::Favorites, Vec::new());
    window.imp().asset_grid.select_asset(first);
    window.open_preview(None);
    pump(SHORT);
    let shown = window.imp().asset_preview.shown_asset().expect("previewed");
    assert!(shown.favorite());

    window.undo();
    pump(SHORT);

    if let Some(shown) = window.imp().asset_preview.shown_asset() {
        assert!(!shown.favorite(), "the star stays lit");
    }
}

fn a_change_refused_by_an_import_is_said() {
    let folder = Folder::new("refused-change");
    let rig = opened(&folder);
    let window = &rig.window;
    window.imp().asset_grid.select_asset(ids(window)[0]);
    pump(SHORT);
    let asset = window.imp().asset_grid.selected_asset().expect("selected");
    let library = window.imp().library.take();
    window.imp().importing.set(true);
    super::import_tests::TOASTS.with(|shown| shown.borrow_mut().clear());

    window.change_asset_text(&asset, TextField::Note, "kept for the end");
    assert_eq!(last_toast(), "", "a text is kept and saved at the end");
    window.rename_asset(&asset, "holiday");
    assert!(last_toast().contains("import"), "{}", last_toast());

    window.imp().importing.set(false);
    window.imp().library.replace(library);
}

fn leaving_a_capture_asks_before_losing_it() {
    let folder = Folder::new("lost-capture");
    let rig = opened(&folder);
    let window = &rig.window;
    let editor = window.imp().editor.get();
    window.annotate_texture(&stripes());
    pump(SHORT);

    editor.go_back();
    pump(SHORT);
    pump_until(|| window.visible_dialog().is_some());

    let question = window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>()
        .expect("a question is asked");
    assert!(window.is_editing(), "the capture is still there");
    question.emit_by_name_with_details::<()>(
        "response",
        gtk::glib::Quark::from_str("discard"),
        &[&"discard"],
    );
    question.force_close();
    pump_until(|| !window.is_editing());
    assert!(!window.is_editing());

    let first = ids(window)[0];
    window.imp().editor.open_item(
        first,
        &stripes(),
        pigoune_core::annotations::AnnotationDocument::default(),
    );
    window.show_editor();
    editor.go_back();
    assert!(
        !window.is_editing(),
        "an untouched image is still in the library"
    );
}

fn a_cropped_drawing_is_compared_with_the_right_place() {
    let folder = Folder::new("cropped-drawing");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let drawing = folder.0.join("halves.svg");
    std::fs::write(
        &drawing,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"50\">\
         <rect width=\"50\" height=\"50\" fill=\"red\"/>\
         <rect x=\"50\" width=\"50\" height=\"50\" fill=\"blue\"/></svg>",
    )
    .expect("written");
    let mut document = pigoune_core::annotations::AnnotationDocument::default();
    document.crop = Some(pigoune_core::annotations::Crop {
        x: 1024,
        y: 0,
        width: 1024,
        height: 1024,
    });
    let id = window
        .imp()
        .library
        .borrow_mut()
        .as_mut()
        .expect("open")
        .import_with_annotations(&drawing, &document)
        .expect("imported");
    window.refresh_grid();
    window.imp().asset_grid.select_asset(id);
    window.open_preview(None);
    let preview = window.imp().asset_preview.get();
    pump_until(|| preview.imp().zoom_view.comparison_region().is_some());

    let region = preview
        .imp()
        .zoom_view
        .comparison_region()
        .expect("the original can be seen");
    assert_eq!(
        (region.x, region.y, region.width, region.height),
        (0.5, 0.0, 0.5, 1.0)
    );
}

fn a_dressed_image_is_shown_larger_and_compared_inside_its_margin() {
    let folder = Folder::new("dressed-drawing");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let drawing = folder.0.join("wide.svg");
    std::fs::write(
        &drawing,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"50\">\
         <rect width=\"100\" height=\"50\" fill=\"red\"/></svg>",
    )
    .expect("written");
    let mut document = pigoune_core::annotations::AnnotationDocument::default();
    document.dressing = Some(pigoune_core::annotations::Dressing::new(
        pigoune_core::annotations::Background::Transparent,
        10,
        16,
        55,
    ));
    let id = window
        .imp()
        .library
        .borrow_mut()
        .as_mut()
        .expect("open")
        .import_with_annotations(&drawing, &document)
        .expect("imported");
    window.refresh_grid();
    window.imp().asset_grid.select_asset(id);
    window.open_preview(None);
    let view = window.imp().asset_preview.imp().zoom_view.get();
    pump_until(|| view.comparison_inset().is_some());

    let inset = view.comparison_inset().expect("the original can be seen");
    assert!((inset.left - 10.0 / 120.0).abs() < 0.001, "{inset:?}");
    assert!((inset.top - 10.0 / 70.0).abs() < 0.001, "{inset:?}");
    assert_eq!(
        view.comparison_region(),
        Some(crate::compare_hold::WHOLE),
        "nothing was cropped"
    );
    let render = window
        .imp()
        .library
        .borrow()
        .as_ref()
        .expect("open")
        .annotation_render(id)
        .expect("read")
        .expect("a rendering");
    pump_until(|| crate::annotated_files::png_size(&render.file).is_some());
    assert_eq!(
        crate::annotated_files::png_size(&render.file),
        Some(document.final_size((2048, 1024)))
    );
}

fn annotate_the_selected_image(window: &PigouneWindow) {
    let window = window.clone();
    gtk::glib::spawn_future_local(async move { window.annotate_selected().await });
}

fn a_background_from_the_library_outlives_the_image_it_came_from() {
    let folder = Folder::new("picture-background");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let (edited, chosen) = (ids(window)[0], ids(window)[1]);
    window.imp().asset_grid.select_asset(edited);
    annotate_the_selected_image(window);
    let editor = window.imp().editor.get();
    pump_until(|| window.is_editing());
    editor.handle_key(gtk::gdk::Key::d, gtk::gdk::ModifierType::empty());
    window.choose_backdrop_picture(PictureUse::Background);
    pump(SHORT);
    pump_until(|| window.visible_dialog().is_some());
    let dialog = window.visible_dialog().expect("the library is offered");
    let name = {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("open");
        library
            .asset(chosen)
            .expect("read")
            .expect("asset")
            .display_name
    };
    let search = first_of::<gtk::SearchEntry>(&dialog).expect("a search");
    search.set_text(&name);
    search.emit_activate();
    let has_picture = || {
        let drawing = editor.imp().drawing.borrow();
        !drawing.session.document().companions().is_empty()
    };
    pump_until(has_picture);
    assert!(has_picture(), "the picture is used");
    let left = dialog.downgrade();
    drop((dialog, search));
    pump_until(|| left.upgrade().is_none());
    assert!(left.upgrade().is_none(), "the list is not kept in memory");
    {
        let editor = editor.clone();
        gtk::glib::spawn_future_local(async move { editor.request_save().await });
    }
    pump_until(|| !window.is_editing());
    assert!(!window.is_editing(), "the image is saved");

    let kept = {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("open");
        let document = library
            .annotation_document(edited)
            .expect("read")
            .expect("annotated");
        let render = library
            .annotation_render(edited)
            .expect("read")
            .expect("a rendering");
        pigoune_core::companion_path(&render.folder, document.companions()[0])
    };
    assert!(kept.is_file(), "a reduced copy stays with the image");
    window.imp().asset_grid.select_asset(chosen);
    window.trash_selected();
    window
        .imp()
        .library
        .borrow_mut()
        .as_mut()
        .expect("open")
        .empty_trash()
        .expect("emptied");
    assert!(kept.is_file());
    window.refresh_grid();
    window.imp().asset_grid.select_asset(edited);
    annotate_the_selected_image(window);
    pump_until(|| window.is_editing());
    let companion = editor
        .imp()
        .drawing
        .borrow()
        .session
        .document()
        .companions()[0];
    assert!(
        editor
            .imp()
            .companions
            .borrow()
            .texture_of(companion)
            .is_some(),
        "the background is drawn again"
    );
}

fn a_placed_image_outlives_a_crash_and_the_image_it_came_from() {
    let folder = Folder::new("placed-image");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let editor = window.imp().editor.get();
    let edited = edit_the_first_image(window);
    let chosen = ids(window)[1];
    let asset = window
        .still_images_found("")
        .into_iter()
        .find(|asset| asset.id() == chosen)
        .expect("offered");
    let main_loop = gtk::glib::MainContext::default();
    main_loop.block_on(window.use_backdrop_picture(&asset, PictureUse::Placed));
    let placed = || {
        let drawing = editor.imp().drawing.borrow();
        drawing.session.document().placed_companions()
    };
    pump_until(|| placed().len() == 1);
    let file = placed()[0];
    let is_drawn = || {
        let companions = editor.imp().companions.borrow();
        companions.texture_of(file).is_some()
    };
    let name = editor.imp().drawing.borrow().session.document().objects[0]
        .state
        .name
        .clone();
    assert_eq!(name, Some(asset.display_name()));
    editor.picture_settled();
    editor.flush_draft();
    window.close_editor();
    window.offer_draft();
    answer_about_the_annotations(window, "resume");
    pump_until(|| window.is_editing());
    assert_eq!(placed(), [file]);
    assert!(is_drawn(), "it is back after a crash");

    {
        let editor = editor.clone();
        gtk::glib::spawn_future_local(async move { editor.request_save().await });
    }
    pump_until(|| !window.is_editing());
    window.imp().asset_grid.select_asset(chosen);
    window.trash_selected();
    {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library.empty_trash().expect("emptied");
    }
    window.refresh_grid();
    window.imp().asset_grid.select_asset(edited);
    annotate_the_selected_image(window);
    pump_until(|| window.is_editing());
    assert_eq!(placed(), [file]);
    assert!(is_drawn(), "it no longer needs the image it came from");
}

fn a_picture_with_a_hidden_blur_is_used_only_after_a_question() {
    let folder = Folder::new("hidden-blur-background");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let (edited, chosen) = (ids(window)[0], ids(window)[1]);
    let kind = pigoune_core::annotations::definition("blur").expect("a tool");
    let mut session = pigoune_core::annotations::EditSession::new(
        pigoune_core::annotations::AnnotationDocument::default(),
    );
    session.add(pigoune_core::annotations::Shape::new(
        "blur",
        pigoune_core::annotations::Geometry::Box(pigoune_core::annotations::Rect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        }),
        pigoune_core::annotations::Options::defaults(kind.options),
    ));
    let mut document = session.document().clone();
    document.objects[0].state.hidden = true;
    window
        .imp()
        .library
        .borrow_mut()
        .as_mut()
        .expect("open")
        .save_annotations(chosen, &document)
        .expect("saved");
    window.refresh_grid();
    window.imp().asset_grid.select_asset(edited);
    annotate_the_selected_image(window);
    let editor = window.imp().editor.get();
    pump_until(|| window.is_editing());
    editor.handle_key(gtk::gdk::Key::d, gtk::gdk::ModifierType::empty());
    let asset = window
        .still_images_found("")
        .into_iter()
        .find(|asset| asset.id() == chosen)
        .expect("offered");
    let used = || {
        let drawing = editor.imp().drawing.borrow();
        drawing.session.document().companions().len()
    };
    for (usage, answer, expected) in [
        (PictureUse::Background, "cancel", 0),
        (PictureUse::Background, "anyway", 1),
        (PictureUse::Placed, "cancel", 1),
        (PictureUse::Placed, "anyway", 2),
    ] {
        let before = used();
        let (asker, asset) = (window.clone(), asset.clone());
        gtk::glib::spawn_future_local(async move {
            asker.use_backdrop_picture(&asset, usage).await;
        });
        pump_until(|| window.visible_dialog().is_some());
        let question = window
            .visible_dialog()
            .and_downcast::<adw::AlertDialog>()
            .expect("a question");
        assert_eq!(used(), before, "nothing is used before the answer");
        question.emit_by_name::<()>("response", &[&answer]);
        question.force_close();
        pump_until(|| window.visible_dialog().is_none());
        pump_until(|| used() == expected);
        pump(SHORT);
        assert_eq!(used(), expected, "{usage:?} {answer}");
    }
}

fn a_second_capture_is_saved_and_comes_back_with_its_image() {
    let folder = Folder::new("second-capture");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let edited = ids(window)[0];
    let open = || {
        window.imp().asset_grid.select_asset(edited);
        annotate_the_selected_image(window);
        pump_until(|| window.is_editing());
    };
    open();
    let editor = window.imp().editor.get();
    editor.handle_key(gtk::gdk::Key::d, gtk::gdk::ModifierType::empty());
    let expected = editor.expect_picture(PictureUse::Second(CaptureLayout::Fan));
    assert!(gtk::glib::MainContext::default().block_on(editor.use_picture(&picture(), &expected)));
    editor.picture_settled();
    let dressing = || editor.imp().drawing.borrow().session.dressing().cloned();
    let chosen = dressing();
    {
        let editor = editor.clone();
        gtk::glib::spawn_future_local(async move { editor.request_save().await });
    }
    pump_until(|| !window.is_editing());
    assert!(!window.is_editing(), "the image is saved");

    open();
    assert_eq!(dressing(), chosen);
    let second = chosen.and_then(|dressing| dressing.second).expect("kept");
    let companions = editor.imp().companions.borrow();
    assert!(companions.texture_of(second).is_some(), "it is drawn again");
}

fn a_draft_comes_back_with_its_background_picture() {
    let folder = Folder::new("draft-picture");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let editor = window.imp().editor.get();
    let draft = crate::capture_draft::Draft::standard();
    editor.open_texture(&stripes());
    window.show_editor();
    editor.handle_key(gtk::gdk::Key::d, gtk::gdk::ModifierType::empty());
    let expected = editor.expect_picture(PictureUse::Background);
    assert!(gtk::glib::MainContext::default().block_on(editor.use_picture(&picture(), &expected)));
    editor.picture_settled();
    assert!(editor.finish_draft());
    let (original, document) = draft.load().expect("a draft");
    let companion = document.companions()[0];

    editor.close();
    editor.resume(&original, document).expect("resumed");

    let companions = editor.imp().companions.borrow();
    assert!(companions.texture_of(companion).is_some());
    let kept = companions.to_store(editor.imp().drawing.borrow().session.document());
    assert_eq!(kept.len(), 1, "it can still be saved in the library");
}

fn a_picture_that_cannot_be_kept_never_stops_the_draft() {
    let folder = Folder::new("draft-full");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let editor = window.imp().editor.get();
    let draft = crate::capture_draft::Draft::standard();
    editor.open_texture(&stripes());
    window.show_editor();
    pump_until(|| draft.has_original());
    assert!(editor.flush_draft());
    let obstacle = draft.folder().join("companion.unfinished");
    std::fs::create_dir(&obstacle).expect("an obstacle");
    editor.handle_key(gtk::gdk::Key::d, gtk::gdk::ModifierType::empty());
    let expected = editor.expect_picture(PictureUse::Background);
    assert!(gtk::glib::MainContext::default().block_on(editor.use_picture(&picture(), &expected)));
    editor.picture_settled();

    assert!(!editor.flush_draft(), "the picture is not kept");
    let (_, document) = draft.load().expect("a draft");
    assert_eq!(document.companions().len(), 1, "but the work is");

    std::fs::remove_dir(&obstacle).expect("removed");
    assert!(editor.flush_draft());
    draft.clear();
}

fn another_image_chosen_meanwhile_is_not_annotated_in_its_place() {
    let folder = Folder::new("annotate-then-move");
    let rig = opened(&folder);
    let window = &rig.window;
    let all = ids(window);
    let grid = window.imp().asset_grid.get();
    grid.select_asset(all[0]);
    let asking = window.clone();
    let done = Rc::new(Cell::new(false));
    let finished = Rc::clone(&done);
    gtk::glib::spawn_future_local(async move {
        let asked = asking.annotate_selected();
        let mut asked = std::pin::pin!(asked);
        let started = std::future::poll_fn(|context| {
            std::task::Poll::Ready(asked.as_mut().poll(context).is_pending())
        });
        assert!(started.await, "the image is being read");
        asking.imp().asset_grid.select_asset(ids(&asking)[1]);
        asked.await;
        finished.set(true);
    });
    pump_until(|| done.get());

    assert!(done.get());
    assert!(!window.is_editing(), "the image left behind is edited");
}

fn edit_the_first_image(window: &PigouneWindow) -> AssetId {
    let first = ids(window)[0];
    window.imp().asset_grid.select_asset(first);
    annotate_the_selected_image(window);
    pump_until(|| window.is_editing() || window.visible_dialog().is_some());
    first
}

fn answer_about_the_annotations(window: &PigouneWindow, response: &str) {
    pump_until(|| window.visible_dialog().is_some());
    let question = window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>()
        .expect("a question");
    assert_eq!(
        question.heading().as_deref(),
        Some("Resume the Unsaved Annotations?")
    );
    if response == "later" {
        question.close();
    } else {
        question.emit_by_name::<()>("response", &[&response]);
        question.force_close();
    }
    pump_until(|| window.visible_dialog().is_none());
    pump(SHORT);
}

fn saved_annotations(window: &PigouneWindow, id: AssetId) -> usize {
    let library = window.imp().library.borrow();
    let library = library.as_ref().expect("open");
    let document = library.annotation_document(id).expect("read");
    document.map_or(0, |document| document.objects.len())
}

fn waiting_drafts() -> usize {
    crate::item_draft::ItemDraft::waiting().len()
}

fn the_unsaved_annotations_of_an_image_survive_a_crash() {
    let folder = Folder::new("item-draft");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let editor = window.imp().editor.get();
    let count = || editor.imp().drawing.borrow().session.count();
    let captures = crate::capture_draft::Draft::standard();
    let edited = edit_the_first_image(window);
    editor.flush_draft();
    assert_eq!(waiting_drafts(), 0, "nothing was changed");
    draw_a_rectangle(&editor);
    pump_until(|| waiting_drafts() == 1);
    assert_eq!(waiting_drafts(), 1);
    assert!(
        !captures.has_content(),
        "the draft of the captures is apart"
    );
    assert_eq!(saved_annotations(window, edited), 0);

    window.close_editor();
    window.offer_draft();
    answer_about_the_annotations(window, "later");
    assert!(!window.is_editing());
    assert_eq!(waiting_drafts(), 1, "closing decides nothing");

    edit_the_first_image(window);
    answer_about_the_annotations(window, "resume");
    pump_until(|| window.is_editing());
    assert_eq!(count(), 1);
    assert!(editor.has_unsaved_item_changes(), "it is still to be saved");
    draw_a_rectangle(&editor);
    editor.flush_draft();
    {
        let editor = editor.clone();
        gtk::glib::spawn_future_local(async move { editor.request_save().await });
    }
    pump_until(|| !window.is_editing());
    assert_eq!(saved_annotations(window, edited), 2);
    assert_eq!(waiting_drafts(), 0);
    pump(LONG);
    window.offer_draft();
    pump(SHORT);
    assert!(
        window.visible_dialog().is_none(),
        "nothing is left to offer"
    );
}

fn annotations_replaced_by_a_screenshot_are_not_offered_again() {
    let folder = Folder::new("item-draft-screenshot");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let editor = window.imp().editor.get();
    edit_the_first_image(window);
    draw_a_rectangle(&editor);
    editor.flush_draft();
    assert_eq!(waiting_drafts(), 1);
    assert!(window.annotate_texture(&stripes()));
    assert_eq!(waiting_drafts(), 0, "they were given up");
    window.leave_editor();
}

fn annotations_given_up_on_purpose_are_not_offered_again() {
    let folder = Folder::new("item-draft-given-up");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let editor = window.imp().editor.get();
    let edited = edit_the_first_image(window);
    draw_a_rectangle(&editor);
    editor.flush_draft();
    assert_eq!(waiting_drafts(), 1);
    undo_everything(&editor);
    editor.flush_draft();
    assert_eq!(waiting_drafts(), 0, "back to what is saved");

    draw_a_rectangle(&editor);
    editor.flush_draft();
    window.abandon_what_is_edited();
    assert_eq!(waiting_drafts(), 0);

    edit_the_first_image(window);
    draw_a_rectangle(&editor);
    editor.flush_draft();
    window.close_editor();
    window.offer_draft();
    answer_about_the_annotations(window, "discard");
    pump_until(|| window.is_editing());
    assert_eq!(waiting_drafts(), 0);
    assert_eq!(editor.imp().drawing.borrow().session.count(), 0);
    assert_eq!(saved_annotations(window, edited), 0);
    window.abandon_what_is_edited();
}

fn unsaved_annotations_are_not_mixed_with_a_later_work() {
    let folder = Folder::new("item-draft-later-work");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let editor = window.imp().editor.get();
    let edited = edit_the_first_image(window);
    draw_a_rectangle(&editor);
    editor.flush_draft();
    let document = editor.imp().drawing.borrow().session.document().clone();
    window.close_editor();
    window
        .imp()
        .library
        .borrow_mut()
        .as_mut()
        .expect("open")
        .save_annotations(edited, &document)
        .expect("saved meanwhile");
    window.refresh_assets();

    window.offer_draft();
    pump(LONG);
    assert!(window.visible_dialog().is_none() && !window.is_editing());
    edit_the_first_image(window);
    assert!(window.is_editing(), "the saved annotations are opened");
    editor.flush_draft();
    assert_eq!(waiting_drafts(), 0);
    window.abandon_what_is_edited();
}

fn the_picture_of_a_backdrop_comes_back_with_unsaved_annotations() {
    let folder = Folder::new("item-draft-picture");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let editor = window.imp().editor.get();
    edit_the_first_image(window);
    editor.handle_key(gtk::gdk::Key::d, gtk::gdk::ModifierType::empty());
    let expected = editor.expect_picture(PictureUse::Background);
    assert!(gtk::glib::MainContext::default().block_on(editor.use_picture(&picture(), &expected)));
    editor.picture_settled();
    editor.flush_draft();
    let companion = editor
        .imp()
        .drawing
        .borrow()
        .session
        .document()
        .companions()[0];
    window.close_editor();

    window.offer_draft();
    answer_about_the_annotations(window, "resume");
    pump_until(|| window.is_editing());
    {
        let companions = editor.imp().companions.borrow();
        assert!(companions.texture_of(companion).is_some(), "it is drawn");
        let kept = companions.to_store(editor.imp().drawing.borrow().session.document());
        assert_eq!(kept.len(), 1, "and it can still be saved");
    }
    window.abandon_what_is_edited();
}

fn an_image_is_never_trashed_for_one_whose_file_is_missing() {
    let folder = Folder::new("duplicate-missing");
    let rig = opened(&folder);
    let window = &rig.window;
    let all = ids(window);
    let (kept, other) = (all[0], all[1]);
    let file = {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("a library is open");
        let asset = library.asset(kept).expect("read").expect("there");
        let original = library.original_of(&asset).expect("a place");
        original.path().to_path_buf()
    };
    let removal = pigoune_core::ConfirmedRemoval::new(kept, vec![other]).expect("a valid choice");
    std::fs::remove_file(&file).expect("the file disappears");

    let refused = window.remove_duplicates(&removal);

    let Err(crate::duplicates_page::RemovalFailure::Refused(refusal)) = refused else {
        panic!("the good copy stays");
    };
    assert!(refusal.body.contains("file"), "{}", refusal.body);
    assert_eq!(trashed(window), 0);
}

fn a_draft_out_of_reach_for_a_moment_is_kept() {
    use std::os::unix::fs::PermissionsExt;

    let folder = Folder::new("draft-unreachable");
    let draft = a_waiting_capture();
    let document = draft.folder().join("document.json");
    let allow = |mode: u32| {
        std::fs::set_permissions(&document, std::fs::Permissions::from_mode(mode))
            .expect("the access changes");
    };
    allow(0o000);
    let rig = opened(&folder);
    assert!(
        rig.window.visible_dialog().is_none(),
        "nothing to offer yet"
    );

    allow(0o600);
    assert!(draft.load().is_some(), "the capture is still there");

    std::fs::write(&document, "not json").expect("damaged for good");
    rig.window.offer_draft();
    let question = rig
        .window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>()
        .expect("the picture is offered without its annotations");
    assert!(draft.has_original());
    question.emit_by_name::<()>("response", &[&"discard"]);
    assert!(
        !draft.has_content(),
        "a damaged draft is not offered for ever"
    );
    question.force_close();
}

fn a_draft_whose_image_cannot_be_drawn_is_kept_until_it_is_discarded() {
    let folder = Folder::new("draft-undrawable");
    let draft = a_waiting_capture();
    draft
        .store_original(b"not an image")
        .expect("the image is stored");
    let rig = opened(&folder);
    let question = rig
        .window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>()
        .expect("the capture is offered");

    question.emit_by_name::<()>("response", &[&"resume"]);
    question.force_close();

    assert!(!rig.window.is_editing());
    assert!(draft.load().is_some(), "only discarding erases a capture");
    draft.clear();
}

fn the_automatic_cleaning_says_nothing_during_an_import() {
    let folder = Folder::new("quiet-cleaning");
    let rig = opened(&folder);
    let window = &rig.window;
    settings::store_bool(window.settings(), settings::AUTO_EMPTY_TRASH, true);
    let library = window.imp().library.take();
    window.imp().importing.set(true);
    super::import_tests::TOASTS.with(|toasts| toasts.borrow_mut().clear());

    window.empty_expired_trash();

    let told = super::import_tests::TOASTS.with(|toasts| toasts.borrow().clone());
    assert!(told.is_empty(), "nobody asked for anything: {told:?}");
    window.imp().importing.set(false);
    window.imp().library.replace(library);
}

fn tab_after_a_new_name_goes_where_it_should() {
    let folder = Folder::new("renamed-then-tab");
    let rig = opened(&folder);
    let window = &rig.window;
    put_the_details_beside_the_images(window);
    let grid = window.imp().asset_grid.get();
    grid.select_asset(ids(window)[1]);
    grid.focus_selected_later();
    pump_until(|| grid.holds_focus());
    pump(LONG);
    window.start_renaming_selected();
    let details = window.imp().asset_details.get();
    pump_until(|| details.holds_focus());
    pump(SHORT);
    let name = details.imp().name_label.get();
    name.set_text("holiday");
    press_with_caps_lock(name.upcast_ref(), gtk::gdk::Key::Tab);

    window.emit_by_name::<()>("move-focus", &[&gtk::DirectionType::TabForward]);
    pump(LONG);
    pump(LONG);

    assert!(!name.is_editing());
    assert!(details.holds_focus(), "the images were not asked for");
}

fn the_preview_follows_a_redone_name_and_note() {
    let folder = Folder::new("preview-redone");
    let rig = opened(&folder);
    let window = &rig.window;
    let chosen = ids(window)[0];
    let first_name = stored_name(window, chosen);
    window.search(&first_name);
    pump(SHORT);
    window.imp().asset_grid.select_asset(chosen);
    window.open_preview(None);
    pump(SHORT);
    let shown = window.imp().asset_preview.shown_asset().expect("previewed");

    window.rename_asset(&shown, "holiday");
    window.undo();
    pump(SHORT);
    assert_eq!(shown_name_and_note(window).0, first_name);
    window.redo();
    pump(SHORT);
    assert_eq!(shown_name_and_note(window).0, "holiday");

    let shown = window.imp().asset_preview.shown_asset().expect("previewed");
    window.change_asset_text(&shown, TextField::Note, "lion");
    window.undo();
    pump(SHORT);
    assert_eq!(shown_name_and_note(window).1, "");
    window.redo();
    pump(SHORT);
    assert_eq!(shown_name_and_note(window).1, "lion");
}

fn stored_name(window: &PigouneWindow, id: AssetId) -> String {
    let library = window.imp().library.borrow();
    let library = library.as_ref().expect("a library is open");
    let asset = library.asset(id).expect("read").expect("there");
    asset.display_name
}

fn shown_name_and_note(window: &PigouneWindow) -> (String, String) {
    let shown = window.imp().asset_preview.shown_asset().expect("previewed");
    (shown.display_name(), shown.note())
}

fn the_keyboard_stays_in_details_that_cover_the_images() {
    let folder = Folder::new("covering-details");
    let rig = opened(&folder);
    let window = &rig.window;
    window.set_default_size(440, 700);
    window.present();
    pump(LONG);
    window.imp().details_split.set_collapsed(true);
    window.imp().sidebar_split.set_collapsed(true);
    let all = ids(window);
    window.imp().asset_grid.select_assets(&all);
    window.add_tags_to_selected(vec!["shown".to_owned()]);
    let tag = {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("a library is open");
        library.tags().expect("tags are read")[0].id
    };
    window.go_to_view(AssetView::Tag(tag), Vec::new());
    window.imp().asset_grid.select_assets(&all[..1]);
    window.imp().grid_header.details_button().set_active(true);
    let details = window.imp().asset_details.get();
    pump_until(|| details.is_mapped());
    details.focus_tag_entry();
    pump_until(|| details.holds_focus());

    window.remove_tag_from_selected(tag);
    pump(LONG);
    pump(LONG);

    assert!(window.do_the_details_cover_the_images());
    assert!(details.holds_focus(), "the keyboard went nowhere");
}

fn a_question_about_the_trash_only_concerns_its_own_library() {
    let folder = Folder::new("trash-one");
    let second = Folder::new("trash-two");
    let rig = opened(&folder);
    let window = &rig.window;
    window.set_trashed(&ids(window)[..1], true);
    window.ask_to_empty_trash();
    let question = window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>()
        .expect("the question is asked");
    let answer = || {
        question.emit_by_name_with_details::<()>(
            "response",
            gtk::glib::Quark::from_str(super::EMPTY_TRASH_RESPONSE),
            &[&super::EMPTY_TRASH_RESPONSE],
        );
    };

    window.show_library(library_with(&second, "Other", "Beta", &PICTURES));
    pump(SHORT);
    window.set_trashed(&ids(window)[..1], true);
    answer();
    assert_eq!(trashed(window), 1, "the other trash is left alone");
    question.force_close();
}

fn the_files_of_an_emptied_trash_are_deleted_in_the_background() {
    let folder = Folder::new("trash-files");
    let rig = opened(&folder);
    let window = &rig.window;
    let gone = ids(window)[0];
    let file = {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("a library");
        let asset = library.asset(gone).expect("read").expect("recorded");
        library.original_of(&asset).expect("safe").path().to_owned()
    };
    window.set_trashed(&[gone], true);

    window.empty_trash();

    assert_eq!(trashed(window), 0);
    pump_until(|| !file.exists());
}

fn quitting_while_files_are_deleted_closes_the_window_at_once() {
    let folder = Folder::new("quit-deletion");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    pump(SHORT);
    let root = open_root(window);
    let gone = ids(window)[0];
    window.set_trashed(&[gone], true);
    let discarded = window
        .change_library(Library::take_trash_out)
        .expect("a library")
        .expect("taken out");

    window.confirm_then_quit();
    pump_until(|| !window.is_visible());

    assert!(pigoune_core::deletions_are_underway());
    let reopened = Library::open(&root).expect("the library can be opened again");
    drop(reopened);
    assert_eq!(discarded.delete().left_behind, 0);
}

fn restarting_while_files_are_deleted_closes_the_window_and_waits() {
    let folder = Folder::new("restart-deletion");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    pump(SHORT);
    let gone = ids(window)[0];
    window.set_trashed(&[gone], true);
    let discarded = window
        .change_library(Library::take_trash_out)
        .expect("a library")
        .expect("taken out");
    let application = GtkWindowExt::application(window)
        .and_downcast::<adw::Application>()
        .expect("an application");
    let context = gtk::glib::MainContext::default();
    let answer = Rc::new(Cell::new(None));
    context.spawn_local({
        let answer = Rc::clone(&answer);
        async move { answer.set(Some(crate::relaunch::may_leave(&application).await)) }
    });

    pump_until(|| !window.is_visible());
    pump(SHORT);

    assert_eq!(answer.get(), None, "the files are still being deleted");
    assert_eq!(discarded.delete().left_behind, 0);
    pump_until(|| answer.get().is_some());
    assert_eq!(answer.get(), Some(true));
}

fn files_that_cannot_be_deleted_are_told_even_in_another_library() {
    use std::os::unix::fs::PermissionsExt;

    let folder = Folder::new("left-behind");
    let rig = opened(&folder);
    let window = &rig.window;
    let name = window
        .imp()
        .library
        .borrow()
        .as_ref()
        .expect("a library")
        .name();
    let gone = ids(window)[0];
    let kept = {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("a library");
        let asset = library.asset(gone).expect("read").expect("recorded");
        let file = library.original_of(&asset).expect("safe").path().to_owned();
        file.parent().expect("a folder").to_owned()
    };
    window.set_trashed(&[gone], true);
    std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o555)).expect("read only");
    if std::fs::write(kept.join("probe"), "x").is_ok() {
        return;
    }

    forget_toasts();
    window.empty_trash();
    window.close_library();
    pump_until(|| !pigoune_core::deletions_are_underway());
    pump(SHORT);

    std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o755)).expect("writable");
    assert!(last_toast().starts_with(&name), "{}", last_toast());
}

fn undoing_a_removal_in_the_preview_brings_the_image_back_in_its_place() {
    let folder = Folder::new("undo-in-preview");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    pump(SHORT);
    let second = window.imp().asset_grid.visible_assets()[1].id();
    window.imp().asset_grid.select_asset(second);
    window.open_preview(None);
    let preview = window.imp().asset_preview.get();
    let listed = || -> Vec<AssetId> {
        let items = preview.imp().items.borrow();
        items
            .iter()
            .map(crate::asset_object::PigouneAssetObject::id)
            .collect()
    };
    let shown = || preview.shown_asset().expect("shown").id();
    let before = listed();
    assert_eq!(before.len(), 3);
    assert_eq!(shown(), before[1]);

    window.trash_selected();
    assert_eq!(listed(), [before[0], before[2]]);
    window.undo();
    assert_eq!(
        listed(),
        before,
        "the image does not come back in its place"
    );
    assert_eq!(shown(), before[1]);

    window.redo();
    assert_eq!(listed(), [before[0], before[2]], "the image stays shown");
    window.undo();
    assert_eq!(listed(), before);

    window.trash_selected();
    window.trash_selected();
    assert_eq!(listed(), [before[0]]);
    window.undo();
    window.undo();
    assert_eq!(listed(), before);
    assert_eq!(shown(), before[1]);

    window.trash_selected();
    window.undo();
    preview.show_position(2);
    assert_eq!(shown(), before[2]);
    window.redo();
    assert_eq!(
        listed(),
        [before[0], before[2]],
        "a hidden one stays listed"
    );
    assert_eq!(shown(), before[2], "the image shown is another one");
    window.undo();

    window.imp().asset_preview.close();
    window.set_trashed(&before, true);
    window.undo();
    window.imp().asset_grid.select_asset(before[0]);
    window.open_preview(None);
    window.redo();
    assert!(!window.is_previewing(), "nothing is left to show");
    window.undo();

    window.set_trashed(&[before[0], before[1]], true);
    window.go_to_view(AssetView::Trash, Vec::new());
    window.open_preview(Some(0));
    let trashed = listed();
    window.restore_selected();
    assert_eq!(listed().len(), 1);
    window.undo();
    assert_eq!(listed(), trashed, "the trash behaves the same way");
    window.imp().asset_preview.close();
}

fn the_credits_of_several_assets_are_written_together_and_undone_at_once() {
    let folder = Folder::new("shared-credits");
    let rig = opened(&folder);
    let window = &rig.window;
    let chosen = [ids(window)[0], ids(window)[1]];
    let stored = |id: AssetId| {
        let library = window.imp().library.borrow();
        let asset = library.as_ref().and_then(|open| open.asset(id).ok());
        let asset = asset.flatten().expect("the asset is stored");
        (asset.license, asset.author, asset.source_url)
    };
    window.imp().asset_grid.select_asset(chosen[0]);
    let first = window.imp().asset_grid.selected_asset().expect("selected");
    window.change_asset_text(&first, TextField::License, "CC0");
    let before = chosen.map(stored);
    window.imp().asset_grid.select_assets(&chosen);
    pump(SHORT);
    let details = window.imp().asset_details.get();
    let credits = details.imp().group_credits.get();
    let [source, license, author] = credits.rows();
    assert_ne!(license.title(), source.title());
    assert_eq!(license.text(), "", "different values are not shown");

    details.save_texts();
    assert_eq!(chosen.map(stored), before, "nothing typed, nothing written");

    author.set_text("Ada");
    details.save_texts();
    for id in chosen {
        assert_eq!(stored(id).1, "Ada");
    }
    assert_eq!(
        chosen.map(|id| stored(id).0),
        before.clone().map(|asset| asset.0),
        "the differing licenses are kept"
    );
    license.set_text("MIT");
    window.imp().asset_grid.select_asset(chosen[0]);
    pump(SHORT);
    assert_eq!(chosen.map(|id| stored(id).0), ["MIT", "MIT"]);

    window.undo();
    assert_eq!(
        chosen.map(|id| stored(id).0),
        before.clone().map(|asset| asset.0)
    );
    window.undo();
    assert_eq!(chosen.map(stored), before);
}

fn the_credits_shown_follow_undo_and_never_bring_an_old_text_back() {
    let folder = Folder::new("undone-credits");
    let rig = opened(&folder);
    let window = &rig.window;
    let chosen = [ids(window)[0], ids(window)[1]];
    let licenses = || {
        chosen.map(|id| {
            let library = window.imp().library.borrow();
            let asset = library.as_ref().and_then(|open| open.asset(id).ok());
            asset.flatten().expect("the asset is stored").license
        })
    };
    window.imp().asset_grid.select_asset(chosen[0]);
    let first = window.imp().asset_grid.selected_asset().expect("selected");
    window.change_asset_text(&first, TextField::License, "CC0");
    put_the_details_beside_the_images(window);
    window.imp().asset_grid.select_assets(&chosen);
    pump(SHORT);
    let details = window.imp().asset_details.get();
    let license = details.imp().group_credits.rows()[1].clone();
    let mixed = license.title();
    license.grab_focus();
    pump_until(|| details.holds_focus());
    let text = gtk::prelude::GtkWindowExt::focus(window)
        .and_downcast::<gtk::Text>()
        .expect("the keyboard is in the field");

    text.emit_by_name::<()>("insert-at-cursor", &[&"GPL"]);
    window.undo();
    assert_eq!(license.text(), "", "only the typing is undone");
    text.emit_by_name::<()>("insert-at-cursor", &[&"GPL"]);
    license.emit_by_name::<()>("entry-activated", &[]);
    details.save_texts();
    assert_eq!(licenses(), ["GPL", "GPL"]);
    assert_ne!(license.title(), mixed);

    window.undo();
    pump(SHORT);
    assert_eq!(licenses(), ["CC0", ""]);
    assert_eq!(license.text(), "");
    assert_eq!(license.title(), mixed);
    details.save_texts();
    assert_eq!(licenses(), ["CC0", ""], "leaving the field writes nothing");

    window.redo();
    pump(SHORT);
    assert_eq!(licenses(), ["GPL", "GPL"]);
    assert_eq!(license.text(), "GPL");
    window.undo();
    pump(SHORT);
    license.set_text("GPL");
    details.save_texts();
    assert_eq!(
        licenses(),
        ["GPL", "GPL"],
        "the same text can be typed again"
    );
}

fn what_no_longer_matches_the_search_leaves_the_images() {
    let folder = Folder::new("leaves-the-search");
    let rig = opened(&folder);
    let window = &rig.window;
    let chosen = ids(window)[0];
    let client = {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library.create_collection("Client", None).expect("created")
    };
    let shown = || -> Vec<AssetId> {
        let assets = window.imp().asset_grid.visible_assets();
        assets.iter().map(PigouneAssetObject::id).collect()
    };
    window.imp().grid_header.search_entry().set_text("-client");
    pump(LONG);
    assert!(shown().contains(&chosen));

    window.drop_assets_on_collection(client, &[chosen], true);
    pump(SHORT);

    assert!(!shown().contains(&chosen), "it is now in that collection");
    assert!(!shown().is_empty());
}

fn the_filters_list_what_is_still_missing() {
    let folder = Folder::new("missing-filters");
    let rig = opened(&folder);
    let window = &rig.window;
    let shown = || -> Vec<AssetId> {
        let assets = window.imp().asset_grid.visible_assets();
        assets.iter().map(PigouneAssetObject::id).collect()
    };
    let all = shown();
    let popover = window.imp().grid_header.filter_popover();
    let choices = popover.imp().choices.get();
    let state = |wanted| {
        let checks = choices.imp().state_checks.borrow();
        let check = checks.iter().find(|(state, _)| *state == wanted);
        check.expect("the filter offers this state").1.clone()
    };
    window.imp().asset_grid.select_assets(&all[..1]);
    pump(SHORT);
    window.add_tags_to_selected(vec!["logo".to_owned()]);

    state(AssetState::Untagged).set_active(true);
    pump(SHORT);
    assert_eq!(shown(), all[1..]);
    window.imp().asset_grid.select_assets(&all[1..2]);
    pump(SHORT);
    window.add_tags_to_selected(vec!["logo".to_owned()]);
    window.drop_assets_just_tagged();
    assert_eq!(shown(), all[2..]);

    state(AssetState::Untagged).set_active(false);
    state(AssetState::Annotated).set_active(true);
    pump(SHORT);
    assert!(shown().is_empty());
    popover.clear();

    let periods: Vec<gtk::ToggleButton> = choices
        .imp()
        .added_buttons
        .borrow()
        .iter()
        .map(|(_, button)| button.clone())
        .collect();
    periods[0].set_active(true);
    periods[2].set_active(true);
    assert_eq!(popover.choice().added, Some(AddedPeriod::ThisYear));
    periods[2].set_active(false);
    assert_eq!(popover.choice().added, None);

    let every = choices
        .imp()
        .every_color_check
        .get()
        .expect("built")
        .clone();
    assert!(!every.get_visible());
    for (_, button) in choices.imp().color_buttons.borrow().iter().take(2) {
        button.set_active(true);
    }
    assert!(every.get_visible());
}

fn a_word_left_out_shows_in_the_search() {
    let folder = Folder::new("word-left-out");
    let rig = opened(&folder);
    let pills = rig.window.imp().query_pills.get();
    let first_label = || {
        let wrap = &pills.imp().wrap;
        let pill = wrap.first_child().and_then(|pill| pill.first_child());
        pill.and_downcast::<gtk::Label>().map(|label| label.label())
    };

    rig.window.search("logo");
    assert_eq!(first_label(), None);
    rig.window.search("-logo");
    assert!(pills.get_visible());
    assert_eq!(first_label().as_deref(), Some("without logo"));
}

fn a_capture_goes_into_the_open_collection_and_names_it() {
    let folder = Folder::new("capture-collection");
    let rig = opened(&folder);
    let window = &rig.window;
    window.create_collection("Notes", None).expect("created");
    pump(SHORT);
    window.annotate_texture(&stripes());
    pump(SHORT);
    let editor = window.imp().editor.get();
    let context = gtk::glib::MainContext::default();

    assert!(context.block_on(async { editor.request_save().await }));
    pump(SHORT);

    assert_eq!(last_toast(), "Capture saved to “Notes”");
    let shown = window.imp().asset_grid.visible_assets();
    assert_eq!(shown.len(), 1, "it is seen where it was made");
}

fn a_collection_is_created_while_sorting_but_never_by_mistake() {
    let folder = Folder::new("create-while-sorting");
    let rig = opened(&folder);
    let window = &rig.window;
    let chosen = [ids(window)[0], ids(window)[1]];
    let collections = || {
        let library = window.imp().library.borrow();
        let paths = library.as_ref().map(Library::collection_paths);
        paths
            .expect("open")
            .expect("read")
            .into_iter()
            .map(|path| path.names.join("/"))
            .collect::<Vec<_>>()
    };
    let dialog_of = || {
        pump_until(|| window.visible_dialog().is_some());
        window.visible_dialog().expect("the choices are offered")
    };
    window.imp().asset_grid.select_assets(&chosen);
    pump(SHORT);
    window.ask_collection_for_selected();
    let dialog = dialog_of();
    let search = first_of::<gtk::SearchEntry>(&dialog).expect("a search");
    let rows = first_of::<gtk::ListBox>(&dialog).expect("a list");
    search.set_text("Voyages");
    search.emit_by_name::<()>("activate", &[]);
    pump(SHORT);
    assert_eq!(collections(), ["Alpha"], "nothing is created by mistake");
    assert!(window.visible_dialog().is_some());

    rows.row_at_index(0).expect("the offer").activate();
    pump_until(|| window.visible_dialog().is_none());
    assert_eq!(collections(), ["Alpha", "Voyages"]);
    assert_eq!(
        undoable_toast(window),
        "Collection “Voyages” created with 2 assets"
    );

    window.undo();
    assert_eq!(collections(), ["Alpha"], "a single undo takes it all back");
    assert!(
        undoable_toast(window).contains("Voyages"),
        "{}",
        undoable_toast(window)
    );
    window.redo();
    assert_eq!(collections(), ["Alpha", "Voyages"]);
}

fn the_collections_used_last_come_first() {
    let folder = Folder::new("recent-collections");
    let rig = opened(&folder);
    let window = &rig.window;
    let chosen = ids(window)[0];
    let made = ["Beta", "Gamma", "Zeta"].map(|name| {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library.create_collection(name, None).expect("created")
    });
    window.drop_assets_on_collection(made[2], &[chosen], true);
    window.imp().asset_grid.select_asset(ids(window)[1]);
    pump(SHORT);

    window.ask_collection_for_selected();
    pump_until(|| window.visible_dialog().is_some());
    let dialog = window.visible_dialog().expect("the choices are offered");
    let rows = first_of::<gtk::ListBox>(&dialog).expect("a list");
    let first = rows.row_at_index(0).expect("a collection");
    let label = first_of::<gtk::Label>(&first).expect("a name");
    assert_eq!(label.label(), "Zeta");
    dialog.close();
    pump(SHORT);
}

fn assets_move_to_a_collection_from_the_whole_library() {
    let folder = Folder::new("move-from-all");
    let rig = opened(&folder);
    let window = &rig.window;
    let chosen = ids(window)[0];
    let [old, new] = ["Old", "New"].map(|name| {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library.create_collection(name, None).expect("created")
    });
    window.drop_assets_on_collection(old, &[chosen], true);
    window.imp().asset_grid.select_asset(chosen);
    pump(SHORT);

    window.ask_collection_to_move_selected();
    pump_until(|| window.visible_dialog().is_some());
    let dialog = window.visible_dialog().expect("the choices are offered");
    let search = first_of::<gtk::SearchEntry>(&dialog).expect("a search");
    search.set_text("new");
    search.emit_by_name::<()>("activate", &[]);
    pump_until(|| window.visible_dialog().is_none());

    let library = window.imp().library.borrow();
    let held = library
        .as_ref()
        .expect("open")
        .collections_held_by(&[chosen])
        .expect("read");
    assert_eq!(held.get(&chosen), Some(&vec![new]));
    drop(library);

    window.go_to_view(AssetView::Favorites, Vec::new());
    assert!(!window.offers_to_move_the_selected());
}

fn a_collection_or_a_tag_is_reached_by_its_name() {
    let folder = Folder::new("go-to");
    let rig = opened(&folder);
    let window = &rig.window;
    window.imp().asset_grid.select_asset(ids(window)[0]);
    pump(SHORT);
    window.add_tags_to_selected(vec!["voyage".to_owned()]);
    let collection = {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library.create_collection("Voyages", None).expect("created")
    };
    let go_to = |typed: &str| {
        gtk::prelude::WidgetExt::activate_action(window, "win.go-to", None).expect("the action");
        pump_until(|| window.visible_dialog().is_some());
        let dialog = window.visible_dialog().expect("the choices are offered");
        let search = first_of::<gtk::SearchEntry>(&dialog).expect("a search");
        search.set_text(typed);
        search.emit_by_name::<()>("activate", &[]);
        pump_until(|| window.visible_dialog().is_none());
        window.imp().current_view.get()
    };

    assert_eq!(go_to("voyages"), AssetView::Collection(collection));
    assert!(matches!(go_to("#voyage"), AssetView::Tag(_)));
}

fn the_button_of_the_header_offers_the_places() {
    let folder = Folder::new("go-to-button");
    let rig = opened(&folder);
    let window = &rig.window;
    window.set_default_size(700, 700);
    window.present();
    let split = window.imp().sidebar_split.get();
    pump_until(|| split.is_collapsed());
    {
        let mut library = window.imp().library.borrow_mut();
        let library = library.as_mut().expect("open");
        library.create_collection("Voyages", None).expect("created");
    }
    split.set_show_sidebar(true);
    let button = window.imp().go_to_button.get();
    pump_until(|| button.is_mapped());
    button.emit_clicked();
    pump_until(|| window.visible_dialog().is_some());
    let dialog = window.visible_dialog().expect("the places are offered");
    let search = first_of::<gtk::SearchEntry>(&dialog).expect("a search");
    search.set_text("voyages");
    search.emit_by_name::<()>("activate", &[]);
    pump_until(|| window.visible_dialog().is_none() && !split.shows_sidebar());
    assert!(matches!(
        window.imp().current_view.get(),
        AssetView::Collection(_)
    ));
    assert!(!split.shows_sidebar(), "the sidebar still hides the images");
}

fn a_long_name_of_library_is_told_on_hover() {
    let folder = Folder::new("long-library-name");
    let rig = opened(&folder);
    let window = &rig.window;
    window.set_default_size(1500, 900);
    window.present();
    let title = window.imp().window_title.get();
    title.set_title("Art");
    pump_until(|| title.width() > 0);
    pump(SHORT);
    assert!(
        !crate::shown_name::is_cut_in_the_header(&title),
        "a short name is whole"
    );
    title.set_title("A library whose name is far too long for the sidebar");
    pump_until(|| crate::shown_name::is_cut_in_the_header(&title));
    assert!(crate::shown_name::is_cut_in_the_header(&title));
}

fn enter_goes_from_the_search_to_the_first_result() {
    let folder = Folder::new("search-enter");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    pump(LONG);
    let header = window.imp().grid_header.get();
    header.focus_search();
    let entry = header.search_entry();
    entry.set_text("blue");
    entry.emit_by_name::<()>("activate", &[]);
    let grid = window.imp().asset_grid.get();
    pump_until(|| grid.holds_focus());

    let shown = grid.visible_assets();
    assert_eq!(shown.len(), 1);
    assert_eq!(window.targeted_ids(), [shown[0].id()]);
    assert!(grid.holds_focus());

    header.focus_search();
    entry.set_text("nothing like this");
    entry.emit_by_name::<()>("activate", &[]);
    pump(SHORT);
    assert!(!grid.holds_focus(), "the search keeps the keyboard");
}

fn the_next_background_follows_what_is_shown() {
    let folder = Folder::new("next-background");
    let rig = opened(&folder);
    let window = &rig.window;
    let read = |key: &str| window.settings().string(key).to_string();
    let press = || {
        gtk::prelude::WidgetExt::activate_action(window, "win.next-background", None)
            .expect("the action");
    };
    settings::store_string(window.settings(), settings::TILE_BACKGROUND, "transparent");
    settings::store_string(
        window.settings(),
        settings::PREVIEW_BACKGROUND,
        "checkerboard",
    );
    press();
    assert_eq!(read(settings::TILE_BACKGROUND), "white");
    window.imp().asset_grid.select_asset(ids(window)[0]);
    window.open_preview(None);
    pump(SHORT);
    press();
    assert_eq!(read(settings::PREVIEW_BACKGROUND), "transparent");
    assert_eq!(read(settings::TILE_BACKGROUND), "white");
}

fn the_zoom_is_kept_between_chosen_images_of_the_same_size() {
    let folder = Folder::new("kept-zoom");
    let rig = rig();
    let window = &rig.window;
    let source = folder.0.join("source");
    std::fs::create_dir_all(&source).expect("a folder");
    for (name, side) in [("a", 300), ("b", 300), ("c", 500)] {
        let file = source.join(format!("{name}.png"));
        let picture = stripes_of(side);
        picture.save_to_png(&file).expect("written");
        if name == "b" {
            let mut content = std::fs::read(&file).expect("read");
            content.extend_from_slice(b"another file");
            std::fs::write(&file, content).expect("written");
        }
    }
    let mut library = Library::create(&folder.0, "Zoom").expect("library");
    library
        .import_paths(
            &[source],
            None,
            |_| true,
            |_| pigoune_core::ImportControl::Continue,
        )
        .expect("imported");
    window.show_library(library);
    window.present();
    pump(LONG);
    settings::store_string(window.settings(), settings::SORT_CRITERION, "name");
    let preview = window.imp().asset_preview.get();
    let zoom_view = preview.imp().zoom_view.get();
    let step = || {
        preview.imp().next_button.emit_clicked();
        pump(LONG);
    };
    let all: Vec<AssetId> = window
        .imp()
        .asset_grid
        .visible_assets()
        .iter()
        .map(PigouneAssetObject::id)
        .collect();
    assert_eq!(all.len(), 3);

    window.imp().asset_grid.select_assets(&all);
    pump(SHORT);
    window.open_preview(None);
    pump(LONG);
    zoom_view.show_actual_size();
    zoom_view.zoom_in();
    zoom_view.zoom_in();
    let chosen = zoom_view.zoom();
    step();
    assert!(
        (zoom_view.zoom() - chosen).abs() < 1e-6,
        "same size, same zoom"
    );
    step();
    assert!(
        (zoom_view.zoom() - chosen).abs() > 1e-6,
        "another size is fitted"
    );
    preview.close();
    pump(SHORT);

    window.imp().asset_grid.select_asset(all[0]);
    pump(SHORT);
    window.open_preview(None);
    pump(LONG);
    zoom_view.show_actual_size();
    zoom_view.zoom_in();
    zoom_view.zoom_in();
    step();
    assert!(
        (zoom_view.zoom() - chosen).abs() > 1e-6,
        "ordinary browsing starts afresh"
    );

    zoom_view.show_image(None, 300, 300, false);
    zoom_view.show_actual_size();
    zoom_view.zoom_in();
    zoom_view.zoom_in();
    zoom_view.show_next_image(None, (500, 400), false, true);
    zoom_view.show_loaded_image(&stripes_of(300), (300, 300), false, true);
    assert!(
        (zoom_view.zoom() - chosen).abs() < 1e-6,
        "an edited image only tells its size once it is drawn"
    );
}

fn the_place_in_a_view_is_found_again() {
    let folder = Folder::new("kept-place");
    let rig = rig();
    let window = &rig.window;
    window.show_library(library_of_many(&folder));
    window.present();
    pump(LONG);
    let grid = window.imp().asset_grid.get();
    let scrolling = || grid.scrolling_of_the_view();
    pump_until(|| (1.0..20_000.0).contains(&scrolling().upper()));
    assert!(scrolling().upper() > scrolling().page_size() * 2.0);
    let middle = (scrolling().upper() - scrolling().page_size()) / 2.0;
    scrolling().set_value(middle);
    pump(SHORT);

    window.show_view(AssetView::Favorites);
    pump(LONG);
    window.show_view(AssetView::All);
    pump_until(|| (scrolling().value() - middle).abs() < 2.0);
    pump(LONG);
    assert!(
        (scrolling().value() - middle).abs() < 2.0,
        "{}",
        scrolling().value()
    );
    assert!(
        window.targeted_ids().is_empty(),
        "nothing is selected again"
    );

    settings::store_string(window.settings(), settings::SORT_CRITERION, "size");
    window.show_view(AssetView::Favorites);
    pump(SHORT);
    settings::store_string(window.settings(), settings::SORT_CRITERION, "name");
    window.show_view(AssetView::All);
    pump(LONG);
    assert!(
        scrolling().value() < middle / 10.0,
        "another order starts at the top"
    );
}

fn the_last_backup_is_told_for_its_own_library() {
    let folder = Folder::new("last-backup");
    let rig = opened(&folder);
    let window = &rig.window;
    let root = open_root(window);
    let subtitle = || {
        window.show_backup_dialog();
        pump_until(|| window.visible_dialog().is_some());
        let dialog = window
            .visible_dialog()
            .and_downcast::<crate::backup_dialog::PigouneBackupDialog>()
            .expect("the backup window");
        let text = dialog.imp().last_backup_row.subtitle();
        dialog.close();
        pump_until(|| window.visible_dialog().is_none());
        text.map(|text| text.to_string()).unwrap_or_default()
    };
    assert_eq!(subtitle(), "None recorded on this computer");
    let moment = 1_750_000_000_000;
    crate::backup_memory::remember(window.settings(), &root, moment);
    assert_eq!(subtitle(), crate::asset_facts::file_date_text(Some(moment)));
}

fn the_place_is_found_again_in_every_kind_of_view() {
    let folder = Folder::new("kept-place-kinds");
    let rig = rig();
    let window = &rig.window;
    let mut library = library_of_many(&folder);
    let few = library
        .create_collection("Few", None)
        .expect("a collection");
    let kept: Vec<AssetId> = library
        .visible_assets_in(AssetView::All)
        .expect("read")
        .iter()
        .take(3)
        .map(|asset| asset.id)
        .collect();
    library
        .apply_collection_command(&pigoune_core::CollectionCommand::AddAssets {
            collection: few,
            assets: kept,
        })
        .expect("filed");
    window.show_library(library);
    window.present();
    pump(LONG);
    let grid = window.imp().asset_grid.get();
    for mode in ["grid", "mosaic", "list"] {
        settings::store_string(window.settings(), settings::VIEW_MODE, mode);
        pump(LONG);
        let scrolling = || grid.scrolling_of_the_view();
        pump_until(|| (1.0..20_000.0).contains(&scrolling().upper()));
        let middle = (scrolling().upper() - scrolling().page_size()) / 2.0;
        assert!(middle > 100.0, "{mode} scrolls");
        scrolling().set_value(middle);
        pump(SHORT);
        window.show_view(AssetView::Collection(few));
        pump(LONG);
        window.show_view(AssetView::All);
        pump_until(|| (scrolling().value() - middle).abs() < 5.0);
        pump(LONG);
        assert!(
            (scrolling().value() - middle).abs() < 5.0,
            "{mode}: {} instead of {middle}",
            scrolling().value()
        );
        scrolling().set_value(0.0);
        pump(SHORT);
    }
}

fn a_new_version_is_added_next_to_the_older_one() {
    let folder = Folder::new("new-version");
    let rig = opened(&folder);
    let window = &rig.window;
    let older = ids(window)[0];
    window
        .imp()
        .library
        .borrow_mut()
        .as_mut()
        .expect("a library")
        .apply_tag_command(&TagCommand::Add {
            assets: vec![older],
            name: "brand".to_owned(),
        })
        .expect("tagged");
    let before = ids(window).len();
    let add = |path: PathBuf| {
        let guard = window.begin_import().expect("an import");
        gtk::glib::MainContext::default().block_on(window.add_version(&guard, older, path));
        drop(guard);
        pump(SHORT);
    };
    add(fixture("green-square.webp"));
    assert_eq!(ids(window).len(), before + 1);
    let chosen = window.targeted_ids();
    assert_eq!(chosen.len(), 1, "the new version is selected");
    assert_ne!(chosen[0], older);
    assert!(last_toast().contains("green-square"), "{}", last_toast());
    let tags = {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("a library");
        library.tags_of(chosen[0]).expect("read")
    };
    assert_eq!(tags.len(), 1);

    add(fixture("green-square.webp"));
    assert_eq!(ids(window).len(), before + 1);
    assert_eq!(
        last_toast(),
        "This file is already in the library: “green-square”"
    );

    let newer = chosen[0];
    window
        .imp()
        .library
        .borrow_mut()
        .as_mut()
        .expect("a library")
        .apply_asset_command(&pigoune_core::AssetCommand::SetTrashed {
            assets: vec![newer],
            trashed: true,
        })
        .expect("in the trash");
    window.refresh_assets();
    add(fixture("green-square.webp"));
    assert!(ids(window).contains(&newer));
    assert_eq!(
        last_toast(),
        "This file was in the trash and is back in the library: “green-square”"
    );
}

fn the_export_window_only_offers_what_applies() {
    use crate::export_size::{CustomSize, SizeUnit};
    use crate::image_conversion::{ConversionSettings, TargetFormat};

    let folder = Folder::new("export-offers");
    let rig = opened(&folder);
    let window = &rig.window;
    let chosen = Rc::new(Cell::new(None));
    let dialog = |format, unit, count, made_of_pixels| {
        let received = Rc::clone(&chosen);
        let settings = ConversionSettings {
            format,
            custom: CustomSize::original(unit, (100, 50)),
            keeps_small_ones: true,
            ..ConversionSettings::default()
        };
        let exported = ExportedAssets {
            count,
            made_of_pixels,
        };
        let dialog = crate::export_as_dialog::PigouneExportAsDialog::new(
            settings,
            (100, 50),
            exported,
            None,
            move |settings| received.set(Some(settings)),
        );
        dialog.present(Some(window));
        pump(SHORT);
        dialog
    };
    let pixels = SizeUnit::Pixels;
    for (format, unit, count, made_of_pixels, offered) in [
        (TargetFormat::Png, pixels, 3, 2, true),
        (TargetFormat::Jpeg, pixels, 3, 2, true),
        (TargetFormat::Png, pixels, 1, 1, false),
        (TargetFormat::Png, pixels, 3, 0, false),
        (TargetFormat::Png, SizeUnit::Percent, 3, 2, false),
        (TargetFormat::Ico, pixels, 3, 2, false),
    ] {
        let shown = dialog(format, unit, count, made_of_pixels);
        let imp = shown.imp();
        assert_eq!(
            (
                imp.small_ones_row.get_visible(),
                imp.several_sizes_row.get_visible()
            ),
            (offered, format == TargetFormat::Png),
            "{format:?} {unit:?} {count} {made_of_pixels} {:?}",
            imp.custom.get()
        );
        shown.close();
        pump(SHORT);
    }

    let shown = dialog(TargetFormat::Png, pixels, 3, 2);
    shown.imp().several_sizes_row.set_active(true);
    assert!(shown.imp().icon_sides_row.get_visible());
    assert!(!shown.imp().dimensions_row.get_visible());
    assert!(!shown.imp().small_ones_row.get_visible());
    shown.imp().export_button.emit_clicked();
    let settings = chosen.take().expect("exported");
    assert!(settings.several_sizes && !settings.keeps_small_ones);
}

fn the_credits_table_is_offered_only_when_it_would_say_something() {
    use adw::prelude::*;

    let folder = Folder::new("credits-offer");
    let rig = opened(&folder);
    let window = &rig.window;
    window.present();
    let credited = ids(window)[0];
    let context = gtk::glib::MainContext::default();
    let plan = || {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("open");
        library
            .library_export_plan("Unclassified", "(annotated)")
            .expect("a plan")
    };
    let silent = context.block_on(window.confirm_folder_export("Logos", &plan()));
    assert_eq!(silent, Some(super::ExportAgreement::default()));

    window
        .imp()
        .library
        .borrow_mut()
        .as_mut()
        .expect("open")
        .apply_asset_command(&pigoune_core::AssetCommand::SetText {
            asset: credited,
            field: pigoune_core::TextField::Author,
            value: "Ada".to_owned(),
        })
        .expect("credited");
    let credited_plan = plan();
    for (wanted, response) in [(true, "export"), (false, "export"), (false, "cancel")] {
        let asked = window.clone();
        let plan = credited_plan.clone();
        let answer = gtk::glib::spawn_future_local(async move {
            asked.confirm_folder_export("Logos", &plan).await
        });
        pump_until(|| window.visible_dialog().is_some());
        let dialog = window
            .visible_dialog()
            .and_downcast::<adw::AlertDialog>()
            .expect("a question");
        assert_eq!(dialog.heading().as_deref(), Some("Export “Logos”?"));
        let row = dialog
            .extra_child()
            .and_then(|list| list.first_child())
            .and_downcast::<adw::SwitchRow>()
            .expect("the credits");
        assert!(!row.is_active(), "nothing is added without being asked");
        row.set_active(wanted);
        dialog.emit_by_name::<()>("response", &[&response]);
        dialog.force_close();
        let agreement = context.block_on(answer).expect("answered");
        let expected = super::ExportAgreement {
            with_credits: wanted,
        };
        assert_eq!(agreement, (response == "export").then_some(expected));
        pump(SHORT);
    }
}

fn arranged_album(folder: &Folder) -> (Rig, CollectionId) {
    let rig = opened(folder);
    let album = {
        let window = &rig.window;
        let all = ids(window);
        let album = {
            let mut library = window.imp().library.borrow_mut();
            let library = library.as_mut().expect("open");
            let album = library.create_collection("Album", None).expect("created");
            library
                .apply_collection_command(&CollectionCommand::AddAssets {
                    collection: album,
                    assets: all,
                })
                .expect("filed");
            album
        };
        window.present();
        pump(SHORT);
        window.refresh_assets();
        album
    };
    (rig, album)
}

fn sorting(window: &PigouneWindow, action: &str, target: &str) {
    gtk::prelude::WidgetExt::activate_action(window, action, Some(&target.to_variant()))
        .expect("the action");
    pump(SHORT);
}

fn sort_state(window: &PigouneWindow, action: &str) -> (bool, Option<String>) {
    let action = window.lookup_action(action).expect("the action");
    let state = action.state();
    (
        action.is_enabled(),
        state.and_then(|state| state.str().map(ToOwned::to_owned)),
    )
}

fn shown_ids(window: &PigouneWindow) -> Vec<AssetId> {
    let shown = window.imp().asset_grid.visible_assets();
    shown.iter().map(PigouneAssetObject::id).collect()
}

fn all_of<T: IsA<gtk::Widget>>(root: &impl IsA<gtk::Widget>) -> Vec<T> {
    let mut found = Vec::new();
    let mut child = root.as_ref().first_child();
    while let Some(widget) = child {
        found.extend(widget.downcast_ref::<T>().cloned());
        found.extend(all_of::<T>(&widget));
        child = widget.next_sibling();
    }
    found
}

fn a_collection_is_put_in_the_order_one_wants() {
    let folder = Folder::new("hand-order");
    let (rig, album) = arranged_album(&folder);
    let window = &rig.window;
    let grid = window.imp().asset_grid.get();
    settings::store_string(window.settings(), settings::SORT_CRITERION, "name");
    let by_name = grid_names(window);
    assert!(by_name.len() >= 3);
    assert!(
        !sort_state(window, "sort-by-hand").0,
        "only in a collection"
    );

    window.go_to_view(AssetView::Collection(album), Vec::new());
    pump(SHORT);
    assert!(sort_state(window, "sort-by-hand").0);
    assert!(!window.arrange_assets(&[shown_ids(window)[0]], Beside::After(shown_ids(window)[1])));

    sorting(window, "win.sort-by-hand", "by-hand");
    assert!(grid.is_hand_ordered());
    assert_eq!(grid_names(window), by_name, "it starts from what was shown");
    assert_eq!(sort_state(window, "sort-criterion").1.as_deref(), Some(""));
    assert!(!sort_state(window, "sort-reversed").0);

    let shown = shown_ids(window);
    grid.select_asset(shown[0]);
    pump(SHORT);
    gtk::prelude::WidgetExt::activate_action(window, "win.move-later", None).expect("moved");
    pump(SHORT);
    assert_eq!(shown_ids(window)[..2], [shown[1], shown[0]]);
    assert_eq!(window.selected_ids(), [shown[0]]);
    gtk::prelude::WidgetExt::activate_action(window, "win.move-later", None).expect("moved");
    pump(SHORT);
    assert_eq!(shown_ids(window)[..3], [shown[1], shown[2], shown[0]]);
    gtk::prelude::WidgetExt::activate_action(window, "win.move-earlier", None).expect("moved");
    pump(SHORT);
    assert_eq!(shown_ids(window)[..3], [shown[1], shown[0], shown[2]]);
    for _ in 0..3 {
        gtk::prelude::WidgetExt::activate_action(window, "win.undo", None).expect("undone");
        pump(SHORT);
    }
    assert_eq!(shown_ids(window), shown);
    gtk::prelude::WidgetExt::activate_action(window, "win.redo", None).expect("redone");
    pump(SHORT);
    let arranged = shown_ids(window);
    assert_eq!(arranged[..2], [shown[1], shown[0]]);

    window.go_to_view(AssetView::All, Vec::new());
    pump(SHORT);
    assert!(!grid.is_hand_ordered());
    assert_eq!(
        grid_names(window),
        by_name,
        "the library keeps its own order"
    );
    assert_eq!(
        sort_state(window, "sort-criterion").1.as_deref(),
        Some("name")
    );

    window.go_to_view(AssetView::Collection(album), Vec::new());
    pump(SHORT);
    assert_eq!(shown_ids(window), arranged);
    sorting(window, "win.sort-criterion", "name");
    assert_eq!(grid_names(window), by_name);
    assert!(!grid.is_hand_ordered());
    sorting(window, "win.sort-by-hand", "by-hand");
    assert_eq!(shown_ids(window), arranged, "the order was kept aside");
}

fn a_search_keeps_the_order_given_by_hand() {
    let folder = Folder::new("hand-order-search");
    let (rig, album) = arranged_album(&folder);
    let window = &rig.window;
    settings::store_string(window.settings(), settings::SORT_CRITERION, "name");
    window.go_to_view(AssetView::Collection(album), Vec::new());
    pump(SHORT);
    sorting(window, "win.sort-by-hand", "by-hand");
    let shown = shown_ids(window);
    let last = *shown.last().expect("assets");
    assert!(window.arrange_assets(&[last], Beside::Before(shown[0])));
    window.refresh_grid();
    let grid = window.imp().asset_grid.get();
    let name = grid.visible_assets()[0].display_name();
    window.imp().grid_header.search_entry().set_text(&name);
    pump_until(|| shown_ids(window).len() < shown.len());
    assert!(grid.is_hand_ordered());
    assert_eq!(shown_ids(window)[0], last);
    window.imp().grid_header.search_entry().set_text("");
    pump_until(|| shown_ids(window).len() == shown.len());
    assert_eq!(shown_ids(window)[0], last);
}

fn a_list_header_leaves_the_order_given_by_hand() {
    let folder = Folder::new("hand-order-list");
    let (rig, album) = arranged_album(&folder);
    let window = &rig.window;
    settings::store_string(window.settings(), settings::SORT_CRITERION, "size");
    window.go_to_view(AssetView::Collection(album), Vec::new());
    let grid = window.imp().asset_grid.get();
    grid.set_view_mode("list");
    pump(SHORT);
    let view = first_of::<gtk::ColumnView>(&grid).expect("a list");
    let sorter = view
        .sorter()
        .and_downcast::<gtk::ColumnViewSorter>()
        .expect("headers");
    assert!(sorter.primary_sort_column().is_some());
    sorting(window, "win.sort-by-hand", "by-hand");
    assert!(sorter.primary_sort_column().is_none(), "no arrow is shown");

    let name = view
        .columns()
        .iter::<gtk::ColumnViewColumn>()
        .flatten()
        .find(|column| column.id().as_deref() == Some("name"))
        .expect("the names");
    view.sort_by_column(Some(&name), gtk::SortType::Ascending);
    pump(SHORT);
    assert!(!grid.is_hand_ordered());
    assert_eq!(
        window.settings().string(settings::SORT_CRITERION),
        "name",
        "the header decides again"
    );
    assert_eq!(sorter.primary_sort_column(), Some(name));
}

fn an_asset_is_dropped_between_two_others() {
    let folder = Folder::new("hand-order-drop");
    let (rig, album) = arranged_album(&folder);
    let window = &rig.window;
    let grid = window.imp().asset_grid.get();
    window.go_to_view(AssetView::Collection(album), Vec::new());
    sorting(window, "win.sort-by-hand", "by-hand");
    for (mode, marked) in [
        ("grid", "arrange-before"),
        ("mosaic", "arrange-before"),
        ("list", "arrange-above"),
    ] {
        grid.set_view_mode(mode);
        pump(LONG);
        let shown = shown_ids(window);
        let (first, last) = (shown[0], shown[shown.len() - 1]);
        let area = all_of::<gtk::ScrolledWindow>(&grid)
            .into_iter()
            .find(WidgetExt::is_mapped)
            .expect("an area");
        let place_at = |x, y| {
            let gap = grid.gap_at(area.upcast_ref(), x, y);
            gap.map(|gap| gap.place())
        };
        let target = arranging_target(area.upcast_ref());
        let drop = |asset: AssetId, x: f64, y: f64| {
            let value = gtk::glib::BoxedValue(DraggedAssets(vec![asset]).to_value());
            assert!(target.emit_by_name::<bool>("drop", &[&value, &x, &y]));
            pump(SHORT);
        };

        pump_until(|| place_at(1.0, 1.0) == Some(Beside::Before(first)));
        target.emit_by_name::<gtk::gdk::DragAction>("motion", &[&1.0_f64, &1.0_f64]);
        assert_eq!(with_class(&grid, marked), 1, "{mode}");
        drop(last, 1.0, 1.0);
        assert_eq!(with_class(&grid, marked), 0, "{mode}");
        assert_eq!(shown_ids(window)[0], last, "{mode}");
        assert_eq!(shown_ids(window)[1..], shown[..shown.len() - 1], "{mode}");

        let at_the_end = shown[shown.len() - 2];
        let below = f64::from(area.height()) + 2000.0;
        if mode != "grid" {
            pump_until(|| place_at(1.0, below) == Some(Beside::After(at_the_end)));
            drop(last, 1.0, below);
            assert_eq!(shown_ids(window), shown, "{mode}: back to the end");
        }
    }
}

fn arranging_target(area: &gtk::Widget) -> gtk::DropTarget {
    let controllers = area.observe_controllers();
    (0..controllers.n_items())
        .find_map(|position| controllers.item(position).and_downcast::<gtk::DropTarget>())
        .expect("a place to drop")
}

fn with_class(root: &impl IsA<gtk::Widget>, class: &str) -> usize {
    all_of::<gtk::Widget>(root)
        .iter()
        .filter(|widget| widget.has_css_class(class))
        .count()
}

fn a_smart_collection_says_where_it_looks_and_why_it_is_empty() {
    let folder = Folder::new("smart-within");
    let (rig, album) = arranged_album(&folder);
    let window = &rig.window;
    window.go_to_view(AssetView::Collection(album), Vec::new());
    pump(SHORT);
    window.ask_new_smart_collection();
    pump_until(|| window.visible_dialog().is_some());
    let dialog = window
        .visible_dialog()
        .expect("the window of smart collections");
    let places = first_of::<adw::ComboRow>(&dialog).expect("a place");
    let chosen = |places: &adw::ComboRow| {
        let item = places.selected_item().and_downcast::<gtk::StringObject>();
        item.expect("a place").string().to_string()
    };
    assert_eq!(chosen(&places), "Album");
    dialog.force_close();
    pump_until(|| window.visible_dialog().is_none());

    let filter = AssetFilter {
        states: vec![AssetState::Untagged],
        ..AssetFilter::default()
    };
    window
        .create_smart_collection("Untagged", &filter, Some(album))
        .expect("created");
    pump(SHORT);
    assert!(!shown_ids(window).is_empty());
    let AssetView::Smart(smart) = window.imp().current_view.get() else {
        panic!("the new smart collection is shown");
    };
    window.ask_smart_collection_changes(smart);
    pump_until(|| window.visible_dialog().is_some());
    let dialog = window
        .visible_dialog()
        .expect("the window of smart collections");
    let places = first_of::<adw::ComboRow>(&dialog).expect("a place");
    assert_eq!(chosen(&places), "Album");
    dialog.force_close();
    pump_until(|| window.visible_dialog().is_none());

    window.delete_collection(album, "Album");
    pump(SHORT);
    assert!(shown_ids(window).is_empty());
    let page = window.imp().asset_grid.nothing_page();
    let said = page.description().expect("an explanation");
    assert!(said.contains("no longer exists"), "{said}");
}

fn the_order_given_by_hand_is_safe_during_an_import_and_while_typing() {
    let folder = Folder::new("hand-order-import");
    let (rig, album) = arranged_album(&folder);
    let window = &rig.window;
    let grid = window.imp().asset_grid.get();
    settings::store_string(window.settings(), settings::SORT_CRITERION, "name");
    window.go_to_view(AssetView::Collection(album), Vec::new());
    pump(SHORT);
    sorting(window, "win.sort-by-hand", "by-hand");
    let shown = shown_ids(window);

    let library = window.imp().library.take();
    sorting(window, "win.sort-criterion", "size");
    assert!(!window.arrange_assets(&[shown[0]], Beside::After(shown[1])));
    window.imp().library.replace(library);
    assert!(grid.is_hand_ordered());
    assert_eq!(window.settings().string(settings::SORT_CRITERION), "name");
    assert_eq!(shown_ids(window), shown);

    grid.select_asset(shown[0]);
    pump(SHORT);
    window.imp().grid_header.focus_search();
    pump(SHORT);
    window.move_selected_by_hand(true);
    assert_eq!(shown_ids(window), shown, "the keyboard belongs to the text");
}

fn an_asset_just_tagged_leaves_a_smart_collection_of_untagged_ones() {
    let folder = Folder::new("smart-untagged");
    let rig = opened(&folder);
    let window = &rig.window;
    let filter = AssetFilter {
        states: vec![AssetState::Untagged],
        ..AssetFilter::default()
    };
    window
        .create_smart_collection("To tag", &filter, None)
        .expect("created");
    pump(SHORT);
    let first = shown_ids(window)[0];
    window.imp().asset_grid.select_asset(first);
    pump(SHORT);
    window.add_tags_to_selected(vec!["voyage".to_owned()]);
    window.drop_assets_just_tagged();
    pump(SHORT);
    assert!(!shown_ids(window).contains(&first));
}

const BEHAVIOUR_TESTS: [(&str, fn()); 228] = [
    (
        "the_unsaved_annotations_of_an_image_survive_a_crash",
        the_unsaved_annotations_of_an_image_survive_a_crash,
    ),
    (
        "annotations_given_up_on_purpose_are_not_offered_again",
        annotations_given_up_on_purpose_are_not_offered_again,
    ),
    (
        "unsaved_annotations_are_not_mixed_with_a_later_work",
        unsaved_annotations_are_not_mixed_with_a_later_work,
    ),
    (
        "the_picture_of_a_backdrop_comes_back_with_unsaved_annotations",
        the_picture_of_a_backdrop_comes_back_with_unsaved_annotations,
    ),
    (
        "a_background_from_the_library_outlives_the_image_it_came_from",
        a_background_from_the_library_outlives_the_image_it_came_from,
    ),
    (
        "a_picture_with_a_hidden_blur_is_used_only_after_a_question",
        a_picture_with_a_hidden_blur_is_used_only_after_a_question,
    ),
    (
        "annotations_replaced_by_a_screenshot_are_not_offered_again",
        annotations_replaced_by_a_screenshot_are_not_offered_again,
    ),
    (
        "a_placed_image_outlives_a_crash_and_the_image_it_came_from",
        a_placed_image_outlives_a_crash_and_the_image_it_came_from,
    ),
    (
        "a_second_capture_is_saved_and_comes_back_with_its_image",
        a_second_capture_is_saved_and_comes_back_with_its_image,
    ),
    (
        "a_draft_comes_back_with_its_background_picture",
        a_draft_comes_back_with_its_background_picture,
    ),
    (
        "a_picture_that_cannot_be_kept_never_stops_the_draft",
        a_picture_that_cannot_be_kept_never_stops_the_draft,
    ),
    (
        "what_is_copied_after_images_is_never_replaced_by_them",
        what_is_copied_after_images_is_never_replaced_by_them,
    ),
    (
        "a_refused_drag_prepares_every_annotated_image_for_the_next_one",
        a_refused_drag_prepares_every_annotated_image_for_the_next_one,
    ),
    (
        "a_drag_released_before_its_files_are_ready_is_explained",
        a_drag_released_before_its_files_are_ready_is_explained,
    ),
    (
        "canceling_an_export_stops_the_preparation_of_the_annotated_images",
        canceling_an_export_stops_the_preparation_of_the_annotated_images,
    ),
    (
        "copying_the_same_images_again_leaves_the_copy_in_progress_alone",
        copying_the_same_images_again_leaves_the_copy_in_progress_alone,
    ),
    (
        "many_dragged_files_are_prepared_without_holding_the_window",
        many_dragged_files_are_prepared_without_holding_the_window,
    ),
    (
        "images_converted_together_keep_their_order_and_their_numbers",
        images_converted_together_keep_their_order_and_their_numbers,
    ),
    (
        "a_screenshot_is_saved_as_it_was_taken_without_its_notes",
        a_screenshot_is_saved_as_it_was_taken_without_its_notes,
    ),
    (
        "a_picture_left_before_it_is_encoded_comes_back_whole",
        a_picture_left_before_it_is_encoded_comes_back_whole,
    ),
    (
        "saving_uses_the_encoding_that_already_runs",
        saving_uses_the_encoding_that_already_runs,
    ),
    (
        "a_pasted_png_is_imported_as_it_was_given",
        a_pasted_png_is_imported_as_it_was_given,
    ),
    (
        "chosen_files_go_to_the_collection_where_the_import_was_asked",
        chosen_files_go_to_the_collection_where_the_import_was_asked,
    ),
    (
        "the_place_of_an_import_is_read_before_the_files_are_chosen",
        the_place_of_an_import_is_read_before_the_files_are_chosen,
    ),
    (
        "dropping_on_a_tag_at_once_leaves_the_sidebar_where_it_was",
        dropping_on_a_tag_at_once_leaves_the_sidebar_where_it_was,
    ),
    (
        "a_copy_that_waits_carries_the_mask_saved_meanwhile",
        a_copy_that_waits_carries_the_mask_saved_meanwhile,
    ),
    (
        "a_copy_that_waits_asks_about_the_mask_hidden_meanwhile",
        a_copy_that_waits_asks_about_the_mask_hidden_meanwhile,
    ),
    (
        "a_wallpaper_that_waits_carries_the_mask_saved_meanwhile",
        a_wallpaper_that_waits_carries_the_mask_saved_meanwhile,
    ),
    (
        "a_late_screenshot_never_erases_annotations_kept_aside",
        a_late_screenshot_never_erases_annotations_kept_aside,
    ),
    (
        "a_closed_window_is_told_from_a_hidden_one",
        a_closed_window_is_told_from_a_hidden_one,
    ),
    (
        "saving_annotations_without_a_library_is_never_silent",
        saving_annotations_without_a_library_is_never_silent,
    ),
    (
        "a_slow_paste_is_not_given_up_like_a_silent_one",
        a_slow_paste_is_not_given_up_like_a_silent_one,
    ),
    (
        "a_paste_from_an_application_that_does_not_answer_is_given_up",
        a_paste_from_an_application_that_does_not_answer_is_given_up,
    ),
    (
        "stopping_an_import_ends_a_paste_that_still_waits",
        stopping_an_import_ends_a_paste_that_still_waits,
    ),
    (
        "a_late_screenshot_asks_before_it_replaces_annotations",
        a_late_screenshot_asks_before_it_replaces_annotations,
    ),
    (
        "a_move_starts_from_the_collection_where_it_was_asked",
        a_move_starts_from_the_collection_where_it_was_asked,
    ),
    (
        "a_capture_that_cannot_be_kept_asks_before_the_window_closes",
        a_capture_that_cannot_be_kept_asks_before_the_window_closes,
    ),
    (
        "a_capture_that_cannot_be_kept_stays_on_screen_when_the_library_changes",
        a_capture_that_cannot_be_kept_stays_on_screen_when_the_library_changes,
    ),
    (
        "images_dropped_on_a_collection_leave_no_copy_for_other_applications",
        images_dropped_on_a_collection_leave_no_copy_for_other_applications,
    ),
    (
        "a_wallpaper_asks_before_showing_what_a_hidden_mask_covered",
        a_wallpaper_asks_before_showing_what_a_hidden_mask_covered,
    ),
    (
        "a_note_being_typed_in_the_preview_keeps_the_keyboard_after_a_dialog",
        a_note_being_typed_in_the_preview_keeps_the_keyboard_after_a_dialog,
    ),
    (
        "a_closed_dialog_gives_the_keyboard_back_to_the_images",
        a_closed_dialog_gives_the_keyboard_back_to_the_images,
    ),
    (
        "the_keyboard_reaches_the_preview_even_when_the_clicked_row_takes_it_back",
        the_keyboard_reaches_the_preview_even_when_the_clicked_row_takes_it_back,
    ),
    (
        "an_annotated_image_is_flattened_once_whatever_is_selected_meanwhile",
        an_annotated_image_is_flattened_once_whatever_is_selected_meanwhile,
    ),
    (
        "a_closed_preview_no_longer_remembers_the_thumbnails_it_was_loading",
        a_closed_preview_no_longer_remembers_the_thumbnails_it_was_loading,
    ),
    (
        "stopping_the_import_to_quit_closes_the_window_despite_its_summary",
        stopping_the_import_to_quit_closes_the_window_despite_its_summary,
    ),
    (
        "nothing_leaves_when_the_masks_cannot_be_read",
        nothing_leaves_when_the_masks_cannot_be_read,
    ),
    (
        "an_annotated_image_stays_annotated_when_the_library_cannot_be_read",
        an_annotated_image_stays_annotated_when_the_library_cannot_be_read,
    ),
    (
        "an_annotated_image_stays_annotated_while_an_import_holds_the_library",
        an_annotated_image_stays_annotated_while_an_import_holds_the_library,
    ),
    (
        "the_library_is_not_exported_while_the_masks_cannot_be_checked",
        the_library_is_not_exported_while_the_masks_cannot_be_checked,
    ),
    (
        "an_import_is_shown_while_the_tag_field_waits_for_a_tag",
        an_import_is_shown_while_the_tag_field_waits_for_a_tag,
    ),
    (
        "deleting_a_tag_or_a_saved_search_starts_on_cancel_in_a_small_window",
        deleting_a_tag_or_a_saved_search_starts_on_cancel_in_a_small_window,
    ),
    (
        "a_question_in_a_small_window_starts_on_its_default_answer",
        a_question_in_a_small_window_starts_on_its_default_answer,
    ),
    (
        "the_next_name_is_not_interrupted_when_a_click_ended_the_previous_one",
        the_next_name_is_not_interrupted_when_a_click_ended_the_previous_one,
    ),
    (
        "the_down_key_goes_to_the_first_place_that_was_typed",
        the_down_key_goes_to_the_first_place_that_was_typed,
    ),
    (
        "a_collection_receives_the_images_it_was_asked_for",
        a_collection_receives_the_images_it_was_asked_for,
    ),
    (
        "tags_closed_in_the_preview_give_it_the_keyboard_back",
        tags_closed_in_the_preview_give_it_the_keyboard_back,
    ),
    (
        "the_tag_shortcut_gives_the_keyboard_to_the_tags_during_a_renaming",
        the_tag_shortcut_gives_the_keyboard_to_the_tags_during_a_renaming,
    ),
    (
        "a_page_of_unknown_size_is_exported_with_its_own_proportions",
        a_page_of_unknown_size_is_exported_with_its_own_proportions,
    ),
    (
        "a_click_that_ends_a_renaming_moves_no_image_before_the_button_is_released",
        a_click_that_ends_a_renaming_moves_no_image_before_the_button_is_released,
    ),
    (
        "an_edit_in_the_preview_reaches_an_image_that_left_the_list_and_came_back",
        an_edit_in_the_preview_reaches_an_image_that_left_the_list_and_came_back,
    ),
    (
        "duplicating_nothing_never_reaches_the_inspector_of_gtk",
        duplicating_nothing_never_reaches_the_inspector_of_gtk,
    ),
    (
        "the_filters_can_be_scrolled_on_a_small_screen",
        the_filters_can_be_scrolled_on_a_small_screen,
    ),
    (
        "a_number_still_being_typed_counts_when_the_shortcut_is_used",
        a_number_still_being_typed_counts_when_the_shortcut_is_used,
    ),
    (
        "an_undo_refused_during_an_import_is_never_called_done",
        an_undo_refused_during_an_import_is_never_called_done,
    ),
    (
        "closing_a_menu_or_the_search_leaves_the_view_where_it_is",
        closing_a_menu_or_the_search_leaves_the_view_where_it_is,
    ),
    (
        "an_edit_in_the_preview_survives_any_number_of_refreshes",
        an_edit_in_the_preview_survives_any_number_of_refreshes,
    ),
    (
        "a_note_typed_while_an_import_holds_the_library_is_saved_at_its_end",
        a_note_typed_while_an_import_holds_the_library_is_saved_at_its_end,
    ),
    (
        "the_keyboard_comes_back_to_the_images_after_a_menu_or_a_search",
        the_keyboard_comes_back_to_the_images_after_a_menu_or_a_search,
    ),
    (
        "the_end_of_an_import_never_interrupts_a_name_being_typed",
        the_end_of_an_import_never_interrupts_a_name_being_typed,
    ),
    (
        "an_edit_in_the_preview_reaches_the_image_listed_since",
        an_edit_in_the_preview_reaches_the_image_listed_since,
    ),
    (
        "nothing_leaves_while_the_masks_cannot_be_checked",
        nothing_leaves_while_the_masks_cannot_be_checked,
    ),
    (
        "an_analysis_never_interrupts_a_name_being_typed",
        an_analysis_never_interrupts_a_name_being_typed,
    ),
    (
        "a_search_from_the_desktop_waits_for_the_end_of_the_import",
        a_search_from_the_desktop_waits_for_the_end_of_the_import,
    ),
    (
        "a_favorite_leaves_the_view_where_it_is_when_sorted_by_tags",
        a_favorite_leaves_the_view_where_it_is_when_sorted_by_tags,
    ),
    (
        "an_undone_favorite_goes_back_to_its_place",
        an_undone_favorite_goes_back_to_its_place,
    ),
    (
        "sorting_by_tags_holds_from_one_view_to_another",
        sorting_by_tags_holds_from_one_view_to_another,
    ),
    (
        "a_text_being_typed_is_not_lost_to_a_capture",
        a_text_being_typed_is_not_lost_to_a_capture,
    ),
    (
        "the_crop_tool_left_on_works_on_the_next_image",
        the_crop_tool_left_on_works_on_the_next_image,
    ),
    (
        "undoing_in_the_editor_keeps_the_zoom",
        undoing_in_the_editor_keeps_the_zoom,
    ),
    (
        "a_click_elsewhere_finishes_a_text_without_beginning_another",
        a_click_elsewhere_finishes_a_text_without_beginning_another,
    ),
    (
        "a_tool_chosen_while_a_text_is_typed_is_kept",
        a_tool_chosen_while_a_text_is_typed_is_kept,
    ),
    (
        "a_color_never_takes_the_keyboard_from_the_image",
        a_color_never_takes_the_keyboard_from_the_image,
    ),
    ("going_back_offers_to_save", going_back_offers_to_save),
    (
        "an_old_question_never_saves_a_newer_picture",
        an_old_question_never_saves_a_newer_picture,
    ),
    (
        "a_repaired_image_shows_its_own_thumbnail_again",
        a_repaired_image_shows_its_own_thumbnail_again,
    ),
    (
        "a_check_under_way_never_forgets_the_damaged_image_just_brought_back",
        a_check_under_way_never_forgets_the_damaged_image_just_brought_back,
    ),
    (
        "the_copies_ticked_stay_ticked_after_a_look_at_what_was_left_out",
        the_copies_ticked_stay_ticked_after_a_look_at_what_was_left_out,
    ),
    (
        "a_collection_created_during_a_wide_search_shows_its_own_content",
        a_collection_created_during_a_wide_search_shows_its_own_content,
    ),
    (
        "a_favorite_given_back_in_the_preview_returns_to_the_favorites",
        a_favorite_given_back_in_the_preview_returns_to_the_favorites,
    ),
    (
        "a_converted_image_takes_the_name_given_just_before",
        a_converted_image_takes_the_name_given_just_before,
    ),
    (
        "a_late_thumbnail_of_older_annotations_is_never_shown_again",
        a_late_thumbnail_of_older_annotations_is_never_shown_again,
    ),
    (
        "the_other_sizes_of_a_masked_icon_are_not_offered",
        the_other_sizes_of_a_masked_icon_are_not_offered,
    ),
    (
        "a_frame_not_applied_yet_still_crops_what_leaves_the_editor",
        a_frame_not_applied_yet_still_crops_what_leaves_the_editor,
    ),
    (
        "a_masked_capture_never_shows_its_original_in_the_grid",
        a_masked_capture_never_shows_its_original_in_the_grid,
    ),
    (
        "the_lists_and_the_desktop_search_show_the_masked_image",
        the_lists_and_the_desktop_search_show_the_masked_image,
    ),
    (
        "a_second_result_from_the_desktop_waits_for_the_first_failure",
        a_second_result_from_the_desktop_waits_for_the_first_failure,
    ),
    (
        "an_unsaved_capture_is_offered_only_once_at_a_time",
        an_unsaved_capture_is_offered_only_once_at_a_time,
    ),
    (
        "a_new_capture_withdraws_the_question_about_the_previous_one",
        a_new_capture_withdraws_the_question_about_the_previous_one,
    ),
    (
        "a_search_from_the_desktop_is_refused_aloud_while_annotating",
        a_search_from_the_desktop_is_refused_aloud_while_annotating,
    ),
    (
        "the_plain_keys_still_work_with_caps_lock",
        the_plain_keys_still_work_with_caps_lock,
    ),
    (
        "a_capture_is_offered_again_when_another_library_opens",
        a_capture_is_offered_again_when_another_library_opens,
    ),
    (
        "images_opened_after_a_failed_reopening_are_announced",
        images_opened_after_a_failed_reopening_are_announced,
    ),
    (
        "a_pasted_picture_goes_where_the_user_was_when_pasting",
        a_pasted_picture_goes_where_the_user_was_when_pasting,
    ),
    (
        "a_note_the_disk_refused_keeps_the_window_open_once",
        a_note_the_disk_refused_keeps_the_window_open_once,
    ),
    (
        "a_note_the_disk_refused_can_be_written_later",
        a_note_the_disk_refused_can_be_written_later,
    ),
    (
        "a_running_backup_is_noticed_behind_another_dialog",
        a_running_backup_is_noticed_behind_another_dialog,
    ),
    (
        "saving_once_the_editor_is_closed_shows_no_error",
        saving_once_the_editor_is_closed_shows_no_error,
    ),
    (
        "every_field_has_a_name_for_screen_readers",
        every_field_has_a_name_for_screen_readers,
    ),
    (
        "a_copied_picture_is_given_to_other_applications_the_quick_way",
        a_copied_picture_is_given_to_other_applications_the_quick_way,
    ),
    (
        "a_copy_offered_by_its_real_path_is_pasted_as_a_file_not_as_a_picture",
        a_copy_offered_by_its_real_path_is_pasted_as_a_file_not_as_a_picture,
    ),
    (
        "a_screenshot_that_cannot_be_opened_stays_on_the_disk",
        a_screenshot_that_cannot_be_opened_stays_on_the_disk,
    ),
    (
        "a_screenshot_is_kept_when_the_setting_is_turned_off_in_time",
        a_screenshot_is_kept_when_the_setting_is_turned_off_in_time,
    ),
    (
        "saving_another_picture_never_deletes_an_earlier_screenshot",
        saving_another_picture_never_deletes_an_earlier_screenshot,
    ),
    (
        "a_screenshot_without_a_draft_is_deleted_once_the_library_holds_it",
        a_screenshot_without_a_draft_is_deleted_once_the_library_holds_it,
    ),
    (
        "an_old_question_never_discards_a_newer_screenshot",
        an_old_question_never_discards_a_newer_screenshot,
    ),
    (
        "a_draft_written_only_when_leaving_still_removes_the_copy",
        a_draft_written_only_when_leaving_still_removes_the_copy,
    ),
    (
        "a_draft_that_disappeared_is_written_again_before_leaving",
        a_draft_that_disappeared_is_written_again_before_leaving,
    ),
    (
        "going_back_while_a_capture_is_being_saved_never_loses_it",
        going_back_while_a_capture_is_being_saved_never_loses_it,
    ),
    (
        "a_capture_left_without_any_drawing_is_offered_again",
        a_capture_left_without_any_drawing_is_offered_again,
    ),
    (
        "a_closed_window_gives_its_library_back_even_during_the_analysis",
        a_closed_window_gives_its_library_back_even_during_the_analysis,
    ),
    (
        "the_number_of_results_follows_what_leaves_the_grid",
        the_number_of_results_follows_what_leaves_the_grid,
    ),
    (
        "an_image_that_is_no_longer_a_favorite_leaves_a_smart_collection_of_favorites",
        an_image_that_is_no_longer_a_favorite_leaves_a_smart_collection_of_favorites,
    ),
    (
        "a_search_from_the_desktop_closes_the_preview",
        a_search_from_the_desktop_closes_the_preview,
    ),
    (
        "quitting_from_the_menu_remembers_the_size_of_the_window",
        quitting_from_the_menu_remembers_the_size_of_the_window,
    ),
    (
        "a_name_with_an_ampersand_is_shown_as_it_is",
        a_name_with_an_ampersand_is_shown_as_it_is,
    ),
    (
        "the_title_of_the_preview_follows_a_new_name",
        the_title_of_the_preview_follows_a_new_name,
    ),
    (
        "another_image_never_gets_the_redraw_of_the_previous_one",
        another_image_never_gets_the_redraw_of_the_previous_one,
    ),
    (
        "a_library_opened_during_an_analysis_is_analysed_too",
        a_library_opened_during_an_analysis_is_analysed_too,
    ),
    (
        "a_tag_opens_from_the_details_while_the_sidebar_hides_the_tags",
        a_tag_opens_from_the_details_while_the_sidebar_hides_the_tags,
    ),
    (
        "the_details_leave_one_click_watcher_on_the_window",
        the_details_leave_one_click_watcher_on_the_window,
    ),
    (
        "an_animation_plays_only_in_details_that_are_shown",
        an_animation_plays_only_in_details_that_are_shown,
    ),
    (
        "undoing_everything_is_kept_in_the_draft_too",
        undoing_everything_is_kept_in_the_draft_too,
    ),
    (
        "the_options_of_the_editor_get_their_share_of_the_panel",
        the_options_of_the_editor_get_their_share_of_the_panel,
    ),
    (
        "the_editor_keeps_its_drawing_and_leaves_the_hidden_images_alone",
        the_editor_keeps_its_drawing_and_leaves_the_hidden_images_alone,
    ),
    (
        "saving_twice_at_once_stores_the_capture_once_and_shows_no_error",
        saving_twice_at_once_stores_the_capture_once_and_shows_no_error,
    ),
    (
        "closing_the_question_about_an_unsaved_capture_keeps_the_capture",
        closing_the_question_about_an_unsaved_capture_keeps_the_capture,
    ),
    (
        "choosing_images_never_reads_the_tags_of_the_whole_library_again",
        choosing_images_never_reads_the_tags_of_the_whole_library_again,
    ),
    (
        "removing_a_tag_puts_the_images_sorted_by_tag_back_in_order",
        removing_a_tag_puts_the_images_sorted_by_tag_back_in_order,
    ),
    (
        "a_typed_tag_reuses_the_one_that_exists_in_a_branch",
        a_typed_tag_reuses_the_one_that_exists_in_a_branch,
    ),
    (
        "each_size_of_a_macos_icon_is_shown_when_it_is_chosen",
        each_size_of_a_macos_icon_is_shown_when_it_is_chosen,
    ),
    (
        "the_tag_editor_stays_short_whatever_the_number_of_tags",
        the_tag_editor_stays_short_whatever_the_number_of_tags,
    ),
    (
        "undoing_a_note_is_not_cancelled_by_choosing_another_image",
        undoing_a_note_is_not_cancelled_by_choosing_another_image,
    ),
    (
        "undoing_a_name_or_a_tag_shows_in_the_details",
        undoing_a_name_or_a_tag_shows_in_the_details,
    ),
    (
        "the_favorite_button_of_a_selection_says_what_it_does",
        the_favorite_button_of_a_selection_says_what_it_does,
    ),
    (
        "a_note_being_typed_is_kept_when_the_window_is_left",
        a_note_being_typed_is_kept_when_the_window_is_left,
    ),
    (
        "closing_the_window_keeps_the_note_being_typed",
        closing_the_window_keeps_the_note_being_typed,
    ),
    (
        "a_new_capture_never_erases_the_one_that_waits",
        a_new_capture_never_erases_the_one_that_waits,
    ),
    (
        "annotating_twice_keeps_the_first_strokes",
        annotating_twice_keeps_the_first_strokes,
    ),
    (
        "annotating_gives_way_to_another_library",
        annotating_gives_way_to_another_library,
    ),
    (
        "quitting_during_an_export_asks_first",
        quitting_during_an_export_asks_first,
    ),
    (
        "a_name_typed_quickly_chooses_the_place_it_names",
        a_name_typed_quickly_chooses_the_place_it_names,
    ),
    (
        "an_undo_in_another_library_leaves_the_view_alone",
        an_undo_in_another_library_leaves_the_view_alone,
    ),
    (
        "restoring_from_the_preview_restores_the_image_that_is_shown",
        restoring_from_the_preview_restores_the_image_that_is_shown,
    ),
    (
        "the_keys_of_the_sidebar_ignore_an_entry_that_has_no_focus",
        the_keys_of_the_sidebar_ignore_an_entry_that_has_no_focus,
    ),
    (
        "no_shortcut_answers_while_another_one_is_recorded",
        no_shortcut_answers_while_another_one_is_recorded,
    ),
    (
        "a_wallpaper_follows_the_screen_chosen_while_it_loads",
        a_wallpaper_follows_the_screen_chosen_while_it_loads,
    ),
    (
        "new_colors_leave_the_preview_open",
        new_colors_leave_the_preview_open,
    ),
    (
        "a_backup_says_everything_whatever_its_name",
        a_backup_says_everything_whatever_its_name,
    ),
    (
        "a_result_of_the_desktop_opens_the_last_library",
        a_result_of_the_desktop_opens_the_last_library,
    ),
    (
        "searching_everywhere_can_be_asked_for_again",
        searching_everywhere_can_be_asked_for_again,
    ),
    (
        "a_turned_photo_is_copied_upright_and_the_last_copy_wins",
        a_turned_photo_is_copied_upright_and_the_last_copy_wins,
    ),
    (
        "escape_closes_the_choosers_while_searching",
        escape_closes_the_choosers_while_searching,
    ),
    (
        "the_tag_shortcut_opens_the_panel_of_the_preview",
        the_tag_shortcut_opens_the_panel_of_the_preview,
    ),
    (
        "the_menu_of_an_image_keeps_its_places_in_a_submenu",
        the_menu_of_an_image_keeps_its_places_in_a_submenu,
    ),
    (
        "a_click_outside_closes_the_choosers",
        a_click_outside_closes_the_choosers,
    ),
    (
        "the_choosers_show_a_name_above_its_parents",
        the_choosers_show_a_name_above_its_parents,
    ),
    (
        "another_view_keeps_the_keyboard_on_the_selected_image",
        another_view_keeps_the_keyboard_on_the_selected_image,
    ),
    (
        "a_renaming_ended_by_the_keyboard_comes_back_to_the_images",
        a_renaming_ended_by_the_keyboard_comes_back_to_the_images,
    ),
    (
        "removing_the_shown_tag_gives_the_keyboard_to_the_images",
        removing_the_shown_tag_gives_the_keyboard_to_the_images,
    ),
    (
        "the_editor_has_the_keyboard_as_soon_as_it_opens",
        the_editor_has_the_keyboard_as_soon_as_it_opens,
    ),
    (
        "a_dialog_closed_over_the_open_sidebar_leaves_the_keyboard_there",
        a_dialog_closed_over_the_open_sidebar_leaves_the_keyboard_there,
    ),
    (
        "a_held_key_acts_only_once_on_the_window",
        a_held_key_acts_only_once_on_the_window,
    ),
    (
        "the_search_keeps_the_keyboard_it_took_during_a_renaming",
        the_search_keeps_the_keyboard_it_took_during_a_renaming,
    ),
    (
        "a_recent_library_that_is_away_stays_in_the_list",
        a_recent_library_that_is_away_stays_in_the_list,
    ),
    (
        "a_repair_can_only_be_accepted_after_a_pause",
        a_repair_can_only_be_accepted_after_a_pause,
    ),
    (
        "the_same_opening_failure_is_explained_once",
        the_same_opening_failure_is_explained_once,
    ),
    (
        "the_details_of_a_library_close_with_it",
        the_details_of_a_library_close_with_it,
    ),
    (
        "an_image_already_in_the_sub_collection_is_not_said_to_move",
        an_image_already_in_the_sub_collection_is_not_said_to_move,
    ),
    (
        "the_choosers_say_when_nothing_is_found",
        the_choosers_say_when_nothing_is_found,
    ),
    (
        "an_undone_favorite_darkens_the_star_of_the_preview",
        an_undone_favorite_darkens_the_star_of_the_preview,
    ),
    (
        "a_change_refused_by_an_import_is_said",
        a_change_refused_by_an_import_is_said,
    ),
    (
        "leaving_a_capture_asks_before_losing_it",
        leaving_a_capture_asks_before_losing_it,
    ),
    (
        "a_cropped_drawing_is_compared_with_the_right_place",
        a_cropped_drawing_is_compared_with_the_right_place,
    ),
    (
        "a_dressed_image_is_shown_larger_and_compared_inside_its_margin",
        a_dressed_image_is_shown_larger_and_compared_inside_its_margin,
    ),
    (
        "another_image_chosen_meanwhile_is_not_annotated_in_its_place",
        another_image_chosen_meanwhile_is_not_annotated_in_its_place,
    ),
    (
        "an_image_is_never_trashed_for_one_whose_file_is_missing",
        an_image_is_never_trashed_for_one_whose_file_is_missing,
    ),
    (
        "a_draft_out_of_reach_for_a_moment_is_kept",
        a_draft_out_of_reach_for_a_moment_is_kept,
    ),
    (
        "a_draft_whose_image_cannot_be_drawn_is_kept_until_it_is_discarded",
        a_draft_whose_image_cannot_be_drawn_is_kept_until_it_is_discarded,
    ),
    (
        "the_automatic_cleaning_says_nothing_during_an_import",
        the_automatic_cleaning_says_nothing_during_an_import,
    ),
    (
        "tab_after_a_new_name_goes_where_it_should",
        tab_after_a_new_name_goes_where_it_should,
    ),
    (
        "the_preview_follows_a_redone_name_and_note",
        the_preview_follows_a_redone_name_and_note,
    ),
    (
        "the_keyboard_stays_in_details_that_cover_the_images",
        the_keyboard_stays_in_details_that_cover_the_images,
    ),
    (
        "a_question_about_the_trash_only_concerns_its_own_library",
        a_question_about_the_trash_only_concerns_its_own_library,
    ),
    (
        "quitting_while_files_are_deleted_closes_the_window_at_once",
        quitting_while_files_are_deleted_closes_the_window_at_once,
    ),
    (
        "restarting_while_files_are_deleted_closes_the_window_and_waits",
        restarting_while_files_are_deleted_closes_the_window_and_waits,
    ),
    (
        "files_that_cannot_be_deleted_are_told_even_in_another_library",
        files_that_cannot_be_deleted_are_told_even_in_another_library,
    ),
    (
        "the_arrows_reach_every_tag_of_the_sidebar",
        the_arrows_reach_every_tag_of_the_sidebar,
    ),
    (
        "the_files_of_an_emptied_trash_are_deleted_in_the_background",
        the_files_of_an_emptied_trash_are_deleted_in_the_background,
    ),
    (
        "undoing_a_removal_in_the_preview_brings_the_image_back_in_its_place",
        undoing_a_removal_in_the_preview_brings_the_image_back_in_its_place,
    ),
    (
        "the_credits_of_several_assets_are_written_together_and_undone_at_once",
        the_credits_of_several_assets_are_written_together_and_undone_at_once,
    ),
    (
        "the_filters_list_what_is_still_missing",
        the_filters_list_what_is_still_missing,
    ),
    (
        "a_word_left_out_shows_in_the_search",
        a_word_left_out_shows_in_the_search,
    ),
    (
        "the_credits_shown_follow_undo_and_never_bring_an_old_text_back",
        the_credits_shown_follow_undo_and_never_bring_an_old_text_back,
    ),
    (
        "what_no_longer_matches_the_search_leaves_the_images",
        what_no_longer_matches_the_search_leaves_the_images,
    ),
    (
        "a_capture_goes_into_the_open_collection_and_names_it",
        a_capture_goes_into_the_open_collection_and_names_it,
    ),
    (
        "a_collection_is_created_while_sorting_but_never_by_mistake",
        a_collection_is_created_while_sorting_but_never_by_mistake,
    ),
    (
        "the_collections_used_last_come_first",
        the_collections_used_last_come_first,
    ),
    (
        "assets_move_to_a_collection_from_the_whole_library",
        assets_move_to_a_collection_from_the_whole_library,
    ),
    (
        "a_collection_or_a_tag_is_reached_by_its_name",
        a_collection_or_a_tag_is_reached_by_its_name,
    ),
    (
        "the_button_of_the_header_offers_the_places",
        the_button_of_the_header_offers_the_places,
    ),
    (
        "a_long_name_of_library_is_told_on_hover",
        a_long_name_of_library_is_told_on_hover,
    ),
    (
        "enter_goes_from_the_search_to_the_first_result",
        enter_goes_from_the_search_to_the_first_result,
    ),
    (
        "the_next_background_follows_what_is_shown",
        the_next_background_follows_what_is_shown,
    ),
    (
        "the_zoom_is_kept_between_chosen_images_of_the_same_size",
        the_zoom_is_kept_between_chosen_images_of_the_same_size,
    ),
    (
        "the_place_in_a_view_is_found_again",
        the_place_in_a_view_is_found_again,
    ),
    (
        "the_last_backup_is_told_for_its_own_library",
        the_last_backup_is_told_for_its_own_library,
    ),
    (
        "the_place_is_found_again_in_every_kind_of_view",
        the_place_is_found_again_in_every_kind_of_view,
    ),
    (
        "a_new_version_is_added_next_to_the_older_one",
        a_new_version_is_added_next_to_the_older_one,
    ),
    (
        "the_export_window_only_offers_what_applies",
        the_export_window_only_offers_what_applies,
    ),
    (
        "the_credits_table_is_offered_only_when_it_would_say_something",
        the_credits_table_is_offered_only_when_it_would_say_something,
    ),
    (
        "a_collection_is_put_in_the_order_one_wants",
        a_collection_is_put_in_the_order_one_wants,
    ),
    (
        "a_search_keeps_the_order_given_by_hand",
        a_search_keeps_the_order_given_by_hand,
    ),
    (
        "a_list_header_leaves_the_order_given_by_hand",
        a_list_header_leaves_the_order_given_by_hand,
    ),
    (
        "an_asset_is_dropped_between_two_others",
        an_asset_is_dropped_between_two_others,
    ),
    (
        "a_smart_collection_says_where_it_looks_and_why_it_is_empty",
        a_smart_collection_says_where_it_looks_and_why_it_is_empty,
    ),
    (
        "the_order_given_by_hand_is_safe_during_an_import_and_while_typing",
        the_order_given_by_hand_is_safe_during_an_import_and_while_typing,
    ),
    (
        "an_asset_just_tagged_leaves_a_smart_collection_of_untagged_ones",
        an_asset_just_tagged_leaves_a_smart_collection_of_untagged_ones,
    ),
];

#[test]
fn the_behaviour_tests_in_the_isolated_process() {
    if std::env::var_os(CHILD_FLAG).is_none() {
        return;
    }
    for (name, test) in BEHAVIOUR_TESTS {
        if std::env::var(CHOSEN_TEST).is_ok_and(|chosen| !name.contains(&chosen)) {
            continue;
        }
        test();
        writeln!(std::io::stdout(), "{PROOF} {name}").expect("the proof is written");
    }
}

struct PrivateDisplay {
    name: String,
    server: Child,
}

impl PrivateDisplay {
    fn start() -> Option<Self> {
        std::env::var_os(SHARED_DISPLAY)?;
        let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
        let free_port = TcpListener::bind(("127.0.0.1", 0))
            .and_then(|listener| listener.local_addr())
            .expect("a free port")
            .port();
        let number = free_port.checked_sub(FIRST_DISPLAY_PORT)?;
        let name = format!(":{number}");
        let server = Command::new("gtk4-broadwayd")
            .arg(&name)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("a display of its own");
        let display = Self { name, server };
        let socket = runtime.join(format!("broadway{}.socket", number + 1));
        let started = std::time::Instant::now();
        while !socket.exists() {
            assert!(started.elapsed() < LONGEST_WAIT, "the display is not ready");
            std::thread::sleep(Duration::from_millis(20));
        }
        Some(display)
    }
}

impl Drop for PrivateDisplay {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

#[test]
fn the_behaviour_tests_all_run_with_an_isolated_cache() {
    let cache = Folder::new("behaviour-cache");
    let display = PrivateDisplay::start();
    let output = Command::new(std::env::current_exe().expect("the test binary is known"))
        .args([
            "--exact",
            "window::behaviour_tests::the_behaviour_tests_in_the_isolated_process",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(ISOLATED_CACHE, &cache.0)
        .env(ISOLATED_DATA, cache.0.join("data"))
        .env(CHILD_FLAG, "1")
        .envs(
            display
                .iter()
                .map(|display| (SHARED_DISPLAY, &display.name)),
        )
        .output()
        .expect("the test binary starts again");
    let report = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.status.success(),
        "the behaviour tests failed:\n{report}"
    );
    for (name, _) in BEHAVIOUR_TESTS {
        assert!(
            report.contains(&format!("{PROOF} {name}")),
            "the behaviour test {name} did not run:\n{report}"
        );
    }
}
