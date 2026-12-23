use std::cell::Cell;
use std::collections::HashMap;
use std::io::Write;
use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use adw::subclass::prelude::*;
use pigoune_core::{AssetFilter, AssetId, AssetView, Tag, TagCommand, TextField};

use super::PigouneWindow;
use super::opening_tests::{Folder, Rig, fixture, library_with, pump, rig};
use crate::asset_details::playing_tests::is_playing;
use crate::asset_preview::redraw_tests::{
    a_redraw_waiting_for_an_image_is_forgotten_with_it, title_of,
};
use crate::editor::panel_tests::{draw_a_rectangle, options_and_whole_heights, undo_everything};
use crate::settings;
use crate::tag_editor::{PigouneTagEditor, SharedTag};

const ISOLATED_CACHE: &str = "XDG_CACHE_HOME";
const ISOLATED_DATA: &str = "XDG_DATA_HOME";
const CHILD_FLAG: &str = "PIGOUNE_BEHAVIOUR_TESTS_CHILD";
const CHOSEN_TEST: &str = "PIGOUNE_BEHAVIOUR_TEST";
const PROOF: &str = "BEHAVIOUR TEST RAN:";
const SHORT: Duration = Duration::from_millis(60);
const LONG: Duration = Duration::from_millis(600);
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
            asking.annotate_new_picture(&picture()).await;
        });
        pump(SHORT);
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

const BEHAVIOUR_TESTS: [(&str, fn()); 28] = [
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

#[test]
fn the_behaviour_tests_all_run_with_an_isolated_cache() {
    let cache = Folder::new("behaviour-cache");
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
