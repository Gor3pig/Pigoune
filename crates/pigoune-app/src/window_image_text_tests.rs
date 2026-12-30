use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib};
use pigoune_core::annotations::{
    AnnotationDocument, AnnotationObject, BLUR, Crop, Geometry, Options, Point, Rect, Shape, TEXT,
    Value,
};
use pigoune_core::{AssetFilter, AssetId, AssetView, Library};

use super::PigouneWindow;
use super::opening_tests::{Folder, library_with, rig};
use crate::editor::EditedCapture;
use crate::library_info_dialog::ImageTextProgress;
use crate::search_provider::with_kept_library;
use crate::settings;

const ISOLATED_CACHE: &str = "XDG_CACHE_HOME";
const CHILD_FLAG: &str = "PIGOUNE_IMAGE_TEXT_TESTS_CHILD";
const PROOF: &str = "IMAGE TEXT TEST RAN:";
const CHILD_TEST: &str = "window::image_text_tests::the_image_text_tests_in_the_isolated_process";
const SHADES: [u8; 2] = [90, 180];
const SIDE: i32 = 64;
const LONGEST_WAIT: Duration = Duration::from_secs(60);
const SETTLING: Duration = Duration::from_millis(600);
const NOTHING_HAPPENS: Duration = Duration::from_secs(4);
const BEFORE_ERASING: Duration = Duration::from_secs(5);
const AFTER_ERASING: Duration = Duration::from_secs(14);
const BETWEEN_USES: Duration = Duration::from_millis(700);
const GERMAN: usize = 2;

const SETUP: &str = "#!/bin/sh
case \"$1\" in
--version) echo 'tesseract 5.5.6'; exit 0 ;;
--list-langs) printf 'List (3):\\neng\\nfra\\ndeu\\n'; exit 0 ;;
esac
size=$(wc -c)
case \"$*\" in *'--psm 7'*) exit 0 ;; esac
";
const WORDS: &str = "printf '5\\t1\\t1\\t1\\t1\\t1\\t0\\t0\\t9\\t9\\t95\\tSortie\\n5\\t1\\t1\\t1\\t1\\t2\\t20\\t0\\t9\\t9\\t95\\tsecours\\n'\n";
const WORDS_BY_SIZE: &str = "[ \"$size\" -gt 5000 ] && word=entiere || word=recadree
printf '5\\t1\\t1\\t1\\t1\\t1\\t0\\t0\\t9\\t9\\t95\\t%s\\n' \"$word\"\n";
const TELLING: &str = ": > \"$0.reading\"\n";
const SLOWLY: &str = "sleep 1\n";
const VERY_SLOWLY: &str = "sleep 8\n";
const CLOSING_TIME: Duration = Duration::from_secs(3);
const ALWAYS_FAILING: &str = "exit 1\n";
const FAILING_ON_IMAGES: &str = "[ \"$size\" -lt 4200 ] || exit 1\n";
const FAILING_ONCE: &str =
    "[ \"$size\" -lt 4200 ] || [ -e \"$0.failed\" ] || { : > \"$0.failed\"; exit 1; }\n";
const FAILING_FOR_A_MOMENT: &str = "[ ! -e \"$0.failing\" ] || exit 1\n";
const UNREADY_FOR_A_MOMENT: &str = "#!/bin/sh\n[ ! -e \"$0.unready\" ] || exit 1\n";
const MISSING: &str = "#!/bin/sh\nexit 127\n";

fn power_monitor(window: &PigouneWindow) -> &gtk::gio::PowerProfileMonitor {
    window
        .imp()
        .power_monitor
        .get()
        .expect("the power profile is followed")
}

fn waiting(window: &PigouneWindow) -> usize {
    let recipe = window
        .image_text_recipe()
        .unwrap_or_else(|| "unknown".to_owned());
    window
        .imp()
        .library
        .borrow()
        .as_ref()
        .expect("a library is open")
        .assets_awaiting_image_text(&recipe, 100)
        .expect("the waiting images are listed")
        .len()
}

fn found(window: &PigouneWindow, query: &str) -> usize {
    window
        .imp()
        .library
        .borrow()
        .as_ref()
        .expect("a library is open")
        .find_assets_in(AssetView::All, &AssetFilter::text(query))
        .expect("the search works")
        .len()
}

fn pump_until(mut done: impl FnMut() -> bool) -> bool {
    let context = glib::MainContext::default();
    let started = Instant::now();
    while started.elapsed() < LONGEST_WAIT {
        if done() {
            return true;
        }
        context.iteration(false);
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

fn pump_for(duration: Duration) {
    let started = Instant::now();
    pump_until(|| started.elapsed() >= duration);
}

fn all_read(window: &PigouneWindow) -> bool {
    pump_until(|| {
        window.image_text_recipe().is_some()
            && waiting(window) == 0
            && !window.imp().reading_image_text.get()
    })
}

fn an_image_is_being_read() -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .next()
        .is_some_and(|folder| folder.join("tesseract.reading").exists())
}

fn picture(folder: &Folder, shade: u8) -> PathBuf {
    let path = folder.0.join(format!("picture-{shade}.png"));
    let side = usize::try_from(SIDE).expect("a side");
    let pixels = glib::Bytes::from_owned(vec![shade; side * side * 3]);
    let format = gdk::MemoryFormat::R8g8b8;
    gdk::MemoryTexture::new(SIDE, SIDE, format, &pixels, side * 3)
        .save_to_png(&path)
        .expect("the picture is saved");
    path
}

fn library(folder: &Folder, name: &str) -> PathBuf {
    let mut library = library_with(folder, name, "Alpha", &[]);
    for shade in SHADES {
        library
            .import_file(&picture(folder, shade), None)
            .expect("the picture is imported");
    }
    library.root().to_path_buf()
}

fn open(window: &PigouneWindow, root: &Path) {
    window.show_library(Library::open(root).expect("the library opens"));
}

fn turn(window: &PigouneWindow, on: bool) {
    window
        .settings()
        .set_boolean(settings::READ_IMAGE_TEXT, on)
        .expect("the setting is stored");
}

fn shown_assets(window: &PigouneWindow) -> u32 {
    window.imp().asset_grid.imp().assets.n_items()
}

fn reading_fills_the_search_and_turning_it_off_empties_it() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text");
    open(window, &library(&folder, "Texts"));
    assert_eq!(found(window, "secours"), 0);

    turn(window, true);

    assert!(all_read(window), "the images were not all read");
    assert_eq!(found(window, "sortie secours"), 2);
    turn(window, false);
    assert_eq!(found(window, "secours"), 0);
    turn(window, true);
    assert_eq!(found(window, "secours"), 2);
}

fn a_search_in_progress_shows_the_images_as_they_are_read() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-live");
    open(window, &library(&folder, "Texts"));
    window.search("secours");
    assert_eq!(shown_assets(window), 0);

    turn(window, true);

    assert!(pump_until(|| shown_assets(window) == 2));
}

fn notice_of(window: &PigouneWindow) -> [bool; 3] {
    let page = window.imp().asset_grid.nothing_page();
    let shown = |kind: glib::Type| {
        let mut part = page.child().and_then(|notice| notice.first_child());
        while let Some(widget) = part {
            if widget.type_().is_a(kind) && widget.get_visible() {
                return true;
            }
            part = widget.next_sibling();
        }
        false
    };
    let is_shown = page.child().is_some_and(|notice| notice.get_visible());
    [
        is_shown && shown(adw::Clamp::static_type()),
        is_shown && !shown(adw::Clamp::static_type()) && !shown(gtk::ProgressBar::static_type()),
        is_shown && shown(gtk::ProgressBar::static_type()),
    ]
}

fn the_first_search_without_results_offers_to_read_the_images() {
    const INVITATION: [bool; 3] = [true, false, false];
    const REMINDER: [bool; 3] = [false, true, false];
    const READING: [bool; 3] = [false, false, true];
    const NOTHING: [bool; 3] = [false; 3];
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-invitation");
    open(window, &library(&folder, "Texts"));
    let suggested = || window.settings().boolean(settings::IMAGE_TEXT_SUGGESTED);
    window.search("alpha");
    assert!(!suggested(), "a search with results offered the option");

    window.search("secou");
    assert!(pump_until(|| notice_of(window) == INVITATION));
    assert!(suggested());
    window.search("secours");
    pump_for(Duration::from_millis(300));
    assert_eq!(notice_of(window), INVITATION);

    window.search("");
    window.search("autre");
    assert!(pump_until(|| notice_of(window) == REMINDER));

    turn(window, true);
    assert!(pump_until(|| notice_of(window) == READING));
    assert!(all_read(window), "the images were not all read");
    assert!(pump_until(|| notice_of(window) == NOTHING));
    window.search("secours");
    assert_eq!(shown_assets(window), 2);
}

fn changing_the_languages_reads_every_image_again() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-languages");
    open(window, &library(&folder, "Texts"));
    let settings = window.settings().clone();
    let row = adw::ExpanderRow::new();
    let checks: Vec<gtk::CheckButton> =
        crate::preferences_dialog::follow_image_text_languages(&row, &settings)
            .into_iter()
            .map(|choice| choice.check)
            .collect();
    turn(window, true);
    assert!(all_read(window));
    let first_recipe = window.image_text_recipe();

    checks[GERMAN].set_active(true);

    assert_ne!(window.image_text_recipe(), first_recipe);
    assert_eq!(waiting(window), 2);
    assert!(all_read(window), "the images were not read again");
    assert!(row.subtitle().contains("Deutsch"));
    for check in &checks {
        check.set_active(false);
    }
    assert_eq!(checks.iter().filter(|check| check.is_active()).count(), 1);
    assert_eq!(settings.strv(settings::IMAGE_TEXT_LANGUAGES).len(), 1);
}

fn another_library_is_read_when_it_is_opened_during_a_reading() {
    let rig = rig();
    let window = &rig.window;
    let first = Folder::new("image-text-first");
    let second = Folder::new("image-text-second");
    let second_root = library(&second, "Second");
    open(window, &library(&first, "First"));
    turn(window, true);
    assert!(pump_until(|| window.image_text_recipe().is_some()));
    pump_for(Duration::from_millis(1800));
    assert!(window.imp().reading_image_text.get());

    open(window, &second_root);

    assert!(all_read(window), "the second library was not read");
    assert_eq!(found(window, "secours"), 2);
}

fn images_read_so_far(window: &PigouneWindow) -> u64 {
    match window.image_text_progress() {
        Some(ImageTextProgress::Read { done, .. }) => done,
        _ => 0,
    }
}

fn reading_again_reads_every_image_and_keeps_the_search_meanwhile() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-anew");
    open(window, &library(&folder, "Texts"));
    assert!(window.image_text_progress().is_none());
    turn(window, true);
    assert!(all_read(window));
    assert_eq!(images_read_so_far(window), 2);

    window
        .read_every_image_text_again()
        .expect("the reading starts again");

    assert_eq!(waiting(window), 2);
    assert_eq!(images_read_so_far(window), 0);
    assert_eq!(found(window, "secours"), 2);
    assert!(all_read(window), "the images were not read again");
    assert_eq!(found(window, "secours"), 2);
}

fn reading_again_during_a_reading_misses_no_image() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-anew-early");
    open(window, &library(&folder, "Texts"));
    turn(window, true);
    assert!(pump_until(|| window.image_text_recipe().is_some()));
    pump_for(Duration::from_millis(1800));
    assert!(window.imp().reading_image_text.get());

    window
        .read_every_image_text_again()
        .expect("the reading goes on");

    assert!(all_read(window));
    assert_eq!(found(window, "secours"), 2);
}

fn typed(id: u32, text: &str) -> AnnotationObject {
    let shape = Shape::new(
        "text",
        Geometry::Anchor(Point { x: 2.0, y: 2.0 }),
        Options::defaults(TEXT.options),
    )
    .with_option("content", Value::from(text));
    AnnotationObject::new(id, shape)
}

fn first_picture(window: &PigouneWindow) -> AssetId {
    window
        .imp()
        .library
        .borrow()
        .as_ref()
        .expect("a library is open")
        .find_assets_in(AssetView::All, &AssetFilter::default())
        .expect("the pictures are listed")[0]
        .id
}

fn annotate(
    window: &PigouneWindow,
    id: AssetId,
    crop: Option<Crop>,
    objects: Vec<AnnotationObject>,
) {
    assert!(window.save_item_annotations(
        id,
        &EditedCapture {
            item: Some(id),
            source_png: Vec::new(),
            document: AnnotationDocument::new(crop, objects),
            pictures: Vec::new(),
        },
    ));
}

fn annotated_text_follows_every_change() {
    let rig = rig();
    let window = &rig.window;
    WidgetExt::realize(window);
    let folder = Folder::new("image-text-annotated");
    open(window, &library(&folder, "Texts"));
    turn(window, true);
    assert!(all_read(window));
    assert_eq!(found(window, "entiere"), 2);
    let id = first_picture(window);

    annotate(window, id, None, vec![typed(1, "livraison")]);
    assert!(all_read(window), "the first annotation was not read");
    assert_eq!(found(window, "livraison"), 1);
    assert_eq!(found(window, "entiere"), 2);

    annotate(
        window,
        id,
        None,
        vec![typed(1, "facture"), typed(2, "urgent")],
    );
    assert!(all_read(window), "the changed annotation was not read");
    assert_eq!(found(window, "livraison"), 0);
    assert_eq!(found(window, "facture urgent"), 1);

    let blur = Shape::new(
        "blur",
        Geometry::Box(Rect {
            x: 0.0,
            y: 0.0,
            width: 60.0,
            height: 60.0,
        }),
        Options::defaults(BLUR.options),
    );
    annotate(
        window,
        id,
        None,
        vec![typed(1, "facture"), AnnotationObject::new(2, blur)],
    );
    assert!(all_read(window));
    assert_eq!(found(window, "facture"), 0);

    let crop = Crop {
        x: 0,
        y: 0,
        width: 32,
        height: 32,
    };
    annotate(window, id, Some(crop), Vec::new());
    assert!(all_read(window));
    assert_eq!(found(window, "recadree"), 1, "the original was read");
    assert_eq!(found(window, "entiere"), 1);

    annotate(window, id, None, Vec::new());
    assert!(all_read(window));
    assert_eq!(found(window, "entiere"), 2);
    assert_eq!(found(window, "recadree"), 0);
}

fn annotations_saved_during_a_reading_replace_what_was_being_read() {
    let rig = rig();
    let window = &rig.window;
    WidgetExt::realize(window);
    let folder = Folder::new("image-text-annotated-early");
    open(window, &library(&folder, "Texts"));
    turn(window, true);
    assert!(pump_until(|| window.image_text_recipe().is_some()));
    pump_for(Duration::from_millis(1800));
    assert!(window.imp().reading_image_text.get());

    annotate(
        window,
        first_picture(window),
        None,
        vec![typed(1, "livraison")],
    );

    assert!(all_read(window));
    assert_eq!(found(window, "livraison"), 1);
    assert_eq!(found(window, "secours"), 2);
}

fn an_image_restored_from_the_trash_is_read() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-restored");
    open(window, &library(&folder, "Texts"));
    let id = first_picture(window);
    assert!(window.set_trashed(&[id], true));
    turn(window, true);
    assert!(all_read(window));
    assert_eq!(found(window, "secours"), 1);

    assert!(window.set_trashed(&[id], false));

    assert!(all_read(window), "the restored image was not read");
    assert_eq!(found(window, "secours"), 2);
}

fn the_library_window_does_not_call_an_unchecked_reader_missing() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-unchecked");
    open(window, &library(&folder, "Texts"));
    window.imp().reading_image_text.set(true);
    turn(window, true);
    assert!(matches!(
        window.image_text_progress(),
        Some(ImageTextProgress::Checking)
    ));

    let _actions = window.analysis_actions();

    assert!(pump_until(|| matches!(
        window.image_text_progress(),
        Some(ImageTextProgress::Read {
            done: 0,
            total: 2,
            ..
        })
    )));
}

fn an_image_that_cannot_be_reached_does_not_hold_the_analysis() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-away");
    let root = library(&folder, "Texts");
    open(window, &root);
    let id = first_picture(window);
    let original = window
        .with_open_library(|library| {
            let asset = library.asset(id).expect("readable").expect("known");
            root.join(asset.stored_path)
        })
        .expect("a library is open");
    std::fs::remove_file(original).expect("the original goes away");

    turn(window, true);

    assert!(pump_until(
        || found(window, "secours") == 1 && !window.imp().reading_image_text.get()
    ));
    assert_eq!(waiting(window), 1, "a missing file was marked as read");
    assert_eq!(window.without_images_out_of_reach((1, 2)), (0, 2));
    assert!(matches!(
        window.image_text_progress(),
        Some(ImageTextProgress::Read {
            done: 1,
            total: 2,
            ..
        })
    ));
}

fn turning_the_reading_off_and_on_again_goes_on_reading() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-again");
    open(window, &library(&folder, "Texts"));
    turn(window, true);
    pump_for(Duration::from_millis(1800));
    turn(window, false);
    turn(window, true);

    assert!(all_read(window));
}

fn has_texts(window: &PigouneWindow) -> bool {
    window
        .imp()
        .library
        .borrow()
        .as_ref()
        .expect("a library is open")
        .has_image_texts()
        .expect("the texts are counted")
}

fn turning_the_reading_off_erases_the_texts_of_every_library_opened() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-erased");
    let (first, second) = (library(&folder, "First"), library(&folder, "Second"));
    open(window, &second);
    turn(window, true);
    assert!(all_read(window));
    open(window, &first);
    assert!(all_read(window));

    turn(window, false);
    pump_for(BEFORE_ERASING);
    assert!(has_texts(window), "the texts were erased at once");
    assert!(pump_until(|| !has_texts(window)), "the texts were kept");

    open(window, &second);
    assert!(has_texts(window));
    assert!(pump_until(|| !has_texts(window)), "the texts were kept");

    turn(window, true);
    assert!(all_read(window));
    assert_eq!(found(window, "secours"), 2);
}

fn turning_the_reading_on_again_in_time_keeps_the_texts() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-kept");
    open(window, &library(&folder, "Texts"));
    turn(window, true);
    assert!(all_read(window));

    turn(window, false);
    pump_for(BEFORE_ERASING);
    turn(window, true);

    let started = Instant::now();
    assert!(pump_until(
        || !has_texts(window) || started.elapsed() > AFTER_ERASING
    ));
    assert!(has_texts(window), "the texts were erased");
    assert_eq!(waiting(window), 0);
}

fn a_reading_stopped_halfway_records_nothing_more() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-halfway");
    open(window, &library(&folder, "Texts"));
    turn(window, true);
    assert!(pump_until(|| window.imp().reading_image_text.get()));
    pump_for(Duration::from_millis(1800));

    turn(window, false);

    assert!(pump_until(|| !window.imp().reading_image_text.get()));
    assert!(!has_texts(window), "a text was recorded afterwards");
}

fn the_reading_waits_while_the_computer_saves_power() {
    let rig = rig();
    let window = &rig.window;
    let _unaware_of_this_computer = power_monitor(window).freeze_notify();
    let folder = Folder::new("image-text-power");
    open(window, &library(&folder, "Texts"));
    window.save_power(true);
    window.search("secours");

    turn(window, true);
    pump_for(NOTHING_HAPPENS);

    assert_eq!(waiting(window), 2);
    assert!(matches!(
        window.image_text_progress(),
        Some(ImageTextProgress::Read {
            done: 0,
            is_paused: true,
            ..
        })
    ));
    let page = window.imp().asset_grid.nothing_page();
    assert_eq!(page.title(), "Reading Paused");

    window.save_power(false);

    assert_eq!(page.title(), "Reading Your Images…");
    assert!(all_read(window));
    assert!(pump_until(|| shown_assets(window) == 2));
    window.save_power(true);
    assert!(matches!(
        window.image_text_progress(),
        Some(ImageTextProgress::Read {
            is_paused: false,
            ..
        })
    ));
}

fn saving_power_during_a_reading_stops_it_and_loses_nothing() {
    let rig = rig();
    let window = &rig.window;
    let _unaware_of_this_computer = power_monitor(window).freeze_notify();
    let folder = Folder::new("image-text-power-early");
    open(window, &library(&folder, "Texts"));
    turn(window, true);
    assert!(pump_until(an_image_is_being_read));

    window.save_power(true);

    assert!(pump_until(|| !window.imp().reading_image_text.get()));
    assert!(waiting(window) < 2, "the image being read was lost");
    window.save_power(false);
    assert!(all_read(window));
}

fn the_desktop_search_keeps_the_library_only_for_a_moment() {
    let rig = rig();
    let folder = Folder::new("image-text-desktop");
    let root = library(&folder, "Texts");
    let count = |library: &Library| {
        library
            .find_assets_in(AssetView::All, &AssetFilter::text("picture"))
            .expect("the search works")
            .len()
    };

    assert_eq!(with_kept_library(&root, true, count), Some(2));
    assert!(Library::open(&root).is_err(), "the library was closed");
    assert_eq!(with_kept_library(&root, true, count), Some(2));

    assert!(pump_until(|| Library::open(&root).is_ok()));

    assert_eq!(with_kept_library(&root, true, count), Some(2));
    drop(rig);
    let rig = super::opening_tests::rig();
    open(&rig.window, &root);
}

fn nothing_is_read_while_the_setting_is_off() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-off");
    open(window, &library(&folder, "Texts"));

    window.read_image_texts();
    pump_for(NOTHING_HAPPENS);

    assert_eq!(waiting(window), 2);
}

fn a_reader_that_does_not_work_marks_no_image_as_read() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-broken");
    open(window, &library(&folder, "Texts"));

    turn(window, true);
    pump_for(NOTHING_HAPPENS);

    assert!(!window.imp().reading_image_text.get());
    assert!(window.image_text_recipe().is_none());
    assert!(matches!(
        window.image_text_progress(),
        Some(ImageTextProgress::NoReader)
    ));
    assert_eq!(waiting(window), 2);
    assert!(pump_until(|| window.analysis_backlog() == (0, 2)));
}

fn reading_goes_on_after_the_reader_failed_for_a_moment() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-moment");
    let path = std::env::var_os("PATH").unwrap_or_default();
    let programs = std::env::split_paths(&path).next().expect("a folder");
    let failing = programs.join("tesseract.failing");
    std::fs::write(&failing, "").expect("the reader fails");
    open(window, &library(&folder, "Texts"));

    turn(window, true);
    pump_for(NOTHING_HAPPENS);
    assert!(pump_until(
        || window.analysis_backlog() == (0, 2) && !window.imp().reading_image_text.get()
    ));
    assert_eq!(waiting(window), 2);
    std::fs::remove_file(&failing).expect("the reader works again");

    assert!(all_read(window));
    assert_eq!(found(window, "secours"), 2);
}

fn reading_starts_although_the_first_check_of_the_reader_failed() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-first-check");
    let path = std::env::var_os("PATH").unwrap_or_default();
    let programs = std::env::split_paths(&path).next().expect("a folder");
    let failing = programs.join("tesseract.unready");
    std::fs::write(&failing, "").expect("the reader is not ready");
    open(window, &library(&folder, "Texts"));
    assert!(pump_until(|| window.analysis_backlog() == (0, 2)));
    pump_for(NOTHING_HAPPENS);

    turn(window, true);
    pump_for(NOTHING_HAPPENS);
    assert!(window.image_text_recipe().is_none());
    assert_eq!(waiting(window), 2);
    std::fs::remove_file(&failing).expect("the reader is ready");

    assert!(all_read(window), "the images were not all read");
    assert_eq!(found(window, "secours"), 2);
}

fn an_image_the_reader_cannot_read_does_not_stop_the_others() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-crash");
    open(window, &library(&folder, "Texts"));

    turn(window, true);

    assert!(all_read(window));
    assert_eq!(found(window, "secours"), 0);
}

fn an_image_whose_reading_failed_once_is_read_again() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-failed-once");
    open(window, &library(&folder, "Texts"));

    turn(window, true);

    assert!(all_read(window));
    assert_eq!(found(window, "secours"), 2);
}

fn an_image_that_could_not_be_drawn_is_read_when_the_library_opens_again() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-not-drawn");
    let root = library(&folder, "Texts");
    let file = {
        let library = Library::open(&root).expect("the library opens");
        let recipe = "tesseract";
        let waiting = library
            .assets_awaiting_image_text(recipe, 1)
            .expect("the waiting images are listed");
        let asset = library.asset(waiting[0]).expect("read").expect("an image");
        root.join(asset.stored_path)
    };
    let image = std::fs::read(&file).expect("the image is read");
    std::fs::write(&file, "out of order").expect("the image is damaged");
    open(window, &root);

    turn(window, true);

    assert!(pump_until(
        || found(window, "secours") == 1 && !window.imp().reading_image_text.get()
    ));
    assert_eq!(waiting(window), 1);
    assert!(pump_until(|| window.analysis_backlog().0 == 0));

    std::fs::write(&file, image).expect("the image is back");
    window.close_library();
    open(window, &root);

    assert!(all_read(window));
    assert_eq!(found(window, "secours"), 2);
}

fn a_closed_window_is_not_kept_alive_by_the_reading() {
    let rig = rig();
    let folder = Folder::new("image-text-closed");
    open(&rig.window, &library(&folder, "Texts"));
    turn(&rig.window, true);
    pump_for(Duration::from_millis(1800));
    assert!(rig.window.imp().reading_image_text.get());
    let root = rig
        .window
        .imp()
        .library
        .borrow()
        .as_ref()
        .map(|library| library.root().to_path_buf());
    let window = rig.window.downgrade();

    drop(rig);

    let started = Instant::now();
    assert!(pump_until(|| window.upgrade().is_none()));
    assert!(
        started.elapsed() < CLOSING_TIME,
        "the reading kept the window"
    );
    assert!(Library::open(&root.expect("a root")).is_ok());
}

fn is_analysis_shown(window: &PigouneWindow) -> bool {
    window.imp().sidebar.imp().analysis_revealer.reveals_child()
}

fn height_of_the_trash(window: &PigouneWindow) -> f32 {
    window
        .imp()
        .sidebar
        .imp()
        .trash_view
        .compute_point(window, &gtk::graphene::Point::zero())
        .expect("the trash is in the window")
        .y()
}

fn the_sidebar_and_the_library_window_show_the_same_progress() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-same-progress");
    open(window, &library(&folder, "Texts"));
    window.present();
    pump_for(SETTLING);
    let trash = height_of_the_trash(window);
    assert!(!is_analysis_shown(window), "nothing is analysed yet");

    turn(window, true);
    assert!(pump_until(|| is_analysis_shown(window)));
    window.show_library_info();
    pump_for(SETTLING);

    let library_info = window
        .imp()
        .library_info
        .upgrade()
        .expect("the window about the library is open");
    let sidebar = window.imp().sidebar.imp();
    let progress = window.analysis_progress();
    assert!(progress.waiting > 0, "the reading is over too early");
    let whole = sidebar.analysis_bar.fraction();
    assert!((whole - library_info.imp().analysis_bar.fraction()).abs() < f64::EPSILON);
    assert!((whole - progress.fraction()).abs() < f64::EPSILON);
    assert_eq!(sidebar.analysis_percent.label(), progress.percent_text());
    assert!((height_of_the_trash(window) - trash).abs() < f32::EPSILON);

    assert!(all_read(window));
    assert!(!is_analysis_shown(window), "the end is shown at once");
    pump_for(SETTLING);
    assert!((height_of_the_trash(window) - trash).abs() < f32::EPSILON);
    assert!(pump_until(|| !window.imp().analysis_is_followed.get()));
    assert!(!library_info.imp().analysis_box.is_visible());
}

fn the_sidebar_hides_an_analysis_that_the_power_saver_stops() {
    let rig = rig();
    let window = &rig.window;
    let _unaware_of_this_computer = power_monitor(window).freeze_notify();
    let folder = Folder::new("image-text-hidden-by-power");
    open(window, &library(&folder, "Texts"));
    turn(window, true);
    assert!(pump_until(|| is_analysis_shown(window)));

    window.save_power(true);

    assert!(pump_until(|| !window.imp().reading_image_text.get()));
    assert!(!is_analysis_shown(window));
    assert!(waiting(window) > 0, "the reading is over too early");
    window.save_power(false);
    assert!(pump_until(|| is_analysis_shown(window)));
    window.close_library();
    assert!(!is_analysis_shown(window), "no library is open any more");
}

fn a_very_short_analysis_is_not_shown() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-short");
    let started = Instant::now();
    open(window, &library(&folder, "Texts"));
    assert!(pump_until(|| window.imp().analysing_colors.get()));
    let mut was_shown = false;
    let mut was_short = true;
    let is_over = pump_until(|| {
        let is_running =
            window.imp().analysing_colors.get() || window.imp().reading_image_text.get();
        was_short &= !is_running || started.elapsed() < crate::analysis_progress::MEASURED_EVERY;
        was_shown |= is_analysis_shown(window);
        !window.imp().analysis_is_followed.get()
    });

    assert!(is_over && !(was_short && was_shown));
}

fn closing_the_library_keeps_the_texts_already_read() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-kept");
    let root = library(&folder, "Texts");
    open(window, &root);
    turn(window, true);
    assert!(pump_until(|| window.count_finished_texts() == 1));
    assert_eq!(waiting(window), 2, "nothing is recorded yet");

    window.close_library();

    assert_eq!(window.count_finished_texts(), 0);
    open(window, &root);
    assert_eq!(
        waiting(window),
        1,
        "only the image being read is read again"
    );
    assert_eq!(found(window, "secours"), 1);
}

fn images_are_read_while_the_app_is_used() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-used");
    open(window, &library(&folder, "Texts"));
    turn(window, true);

    let is_over = pump_until(|| {
        window.imp().activity.notice_after(BETWEEN_USES);
        assert!(!window.imp().activity.is_calm(), "the app is being used");
        window.image_text_recipe().is_some()
            && waiting(window) == 0
            && !window.imp().reading_image_text.get()
    });

    assert!(is_over, "the images were not read");
    assert_eq!(found(window, "secours"), 2);
}

struct Case {
    name: &'static str,
    reader: &'static [&'static str],
    test: fn(),
}

const fn case(name: &'static str, reader: &'static [&'static str], test: fn()) -> Case {
    Case { name, reader, test }
}

const CASES: [Case; 33] = [
    case(
        "same-progress",
        &[SETUP, VERY_SLOWLY, WORDS],
        the_sidebar_and_the_library_window_show_the_same_progress,
    ),
    case(
        "hidden-by-power",
        &[SETUP, VERY_SLOWLY, WORDS],
        the_sidebar_hides_an_analysis_that_the_power_saver_stops,
    ),
    case("short", &[SETUP, WORDS], a_very_short_analysis_is_not_shown),
    case(
        "used",
        &[SETUP, WORDS],
        images_are_read_while_the_app_is_used,
    ),
    case(
        "kept",
        &[SETUP, SLOWLY, WORDS],
        closing_the_library_keeps_the_texts_already_read,
    ),
    case(
        "desktop",
        &[SETUP, WORDS],
        the_desktop_search_keeps_the_library_only_for_a_moment,
    ),
    case(
        "power",
        &[SETUP, WORDS],
        the_reading_waits_while_the_computer_saves_power,
    ),
    case(
        "power-early",
        &[SETUP, TELLING, SLOWLY, WORDS],
        saving_power_during_a_reading_stops_it_and_loses_nothing,
    ),
    case(
        "erased",
        &[SETUP, WORDS],
        turning_the_reading_off_erases_the_texts_of_every_library_opened,
    ),
    case(
        "kept",
        &[SETUP, WORDS],
        turning_the_reading_on_again_in_time_keeps_the_texts,
    ),
    case(
        "halfway",
        &[SETUP, SLOWLY, WORDS],
        a_reading_stopped_halfway_records_nothing_more,
    ),
    case(
        "restored",
        &[SETUP, WORDS],
        an_image_restored_from_the_trash_is_read,
    ),
    case(
        "unchecked",
        &[SETUP, WORDS],
        the_library_window_does_not_call_an_unchecked_reader_missing,
    ),
    case(
        "away",
        &[SETUP, WORDS],
        an_image_that_cannot_be_reached_does_not_hold_the_analysis,
    ),
    case(
        "annotated",
        &[SETUP, WORDS_BY_SIZE],
        annotated_text_follows_every_change,
    ),
    case(
        "annotated-early",
        &[SETUP, SLOWLY, WORDS],
        annotations_saved_during_a_reading_replace_what_was_being_read,
    ),
    case(
        "anew",
        &[SETUP, WORDS],
        reading_again_reads_every_image_and_keeps_the_search_meanwhile,
    ),
    case(
        "anew-early",
        &[SETUP, SLOWLY, WORDS],
        reading_again_during_a_reading_misses_no_image,
    ),
    case(
        "fills",
        &[SETUP, WORDS],
        reading_fills_the_search_and_turning_it_off_empties_it,
    ),
    case(
        "invitation",
        &[SETUP, SLOWLY, WORDS],
        the_first_search_without_results_offers_to_read_the_images,
    ),
    case(
        "live",
        &[SETUP, WORDS],
        a_search_in_progress_shows_the_images_as_they_are_read,
    ),
    case(
        "languages",
        &[SETUP, WORDS],
        changing_the_languages_reads_every_image_again,
    ),
    case(
        "switch",
        &[SETUP, SLOWLY, WORDS],
        another_library_is_read_when_it_is_opened_during_a_reading,
    ),
    case(
        "again",
        &[SETUP, SLOWLY, WORDS],
        turning_the_reading_off_and_on_again_goes_on_reading,
    ),
    case(
        "off",
        &[SETUP, WORDS],
        nothing_is_read_while_the_setting_is_off,
    ),
    case(
        "crash",
        &[SETUP, FAILING_ON_IMAGES],
        an_image_the_reader_cannot_read_does_not_stop_the_others,
    ),
    case(
        "failed-once",
        &[SETUP, FAILING_ONCE, WORDS],
        an_image_whose_reading_failed_once_is_read_again,
    ),
    case(
        "not-drawn",
        &[SETUP, WORDS],
        an_image_that_could_not_be_drawn_is_read_when_the_library_opens_again,
    ),
    case(
        "missing",
        &[MISSING],
        a_reader_that_does_not_work_marks_no_image_as_read,
    ),
    case(
        "moment",
        &[SETUP, FAILING_FOR_A_MOMENT, WORDS],
        reading_goes_on_after_the_reader_failed_for_a_moment,
    ),
    case(
        "first-check",
        &[UNREADY_FOR_A_MOMENT, SETUP, WORDS],
        reading_starts_although_the_first_check_of_the_reader_failed,
    ),
    case(
        "broken",
        &[SETUP, ALWAYS_FAILING],
        a_reader_that_does_not_work_marks_no_image_as_read,
    ),
    case(
        "closed",
        &[SETUP, VERY_SLOWLY, WORDS],
        a_closed_window_is_not_kept_alive_by_the_reading,
    ),
];

fn path_with(folder: &Path) -> std::ffi::OsString {
    let mut folders = vec![folder.to_path_buf()];
    folders.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    std::env::join_paths(folders).expect("the search path is built")
}

fn run_in_a_child(name: &str, reader: &[&str]) {
    let folder = Folder::new("image-text-path");
    let program = folder.0.join("tesseract");
    std::fs::write(&program, reader.concat()).expect("the reader is written");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))
        .expect("the reader is executable");
    let cache = Folder::new("image-text-cache");
    let output = Command::new(std::env::current_exe().expect("the test binary is known"))
        .args(["--exact", CHILD_TEST, "--nocapture", "--test-threads=1"])
        .env(ISOLATED_CACHE, &cache.0)
        .env(CHILD_FLAG, name)
        .env("PATH", path_with(&folder.0))
        .output()
        .expect("the test binary starts again");
    let report = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success(), "{name} failed:\n{report}");
    assert!(report.contains(&format!("{PROOF} {name}")), "{report}");
}

#[test]
fn the_image_text_tests_in_the_isolated_process() {
    let Some(wanted) = std::env::var_os(CHILD_FLAG) else {
        return;
    };
    let Case { name, test, .. } = CASES
        .into_iter()
        .find(|case| wanted.to_str() == Some(case.name))
        .expect("the flag names a test");
    test();
    writeln!(std::io::stdout(), "{PROOF} {name}").expect("the proof is written");
}

#[test]
fn the_image_text_tests_all_run_in_isolated_processes() {
    std::thread::scope(|scope| {
        for case in CASES {
            scope.spawn(move || run_in_a_child(case.name, case.reader));
        }
    });
}
