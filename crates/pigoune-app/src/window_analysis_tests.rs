use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use adw::subclass::prelude::*;
use gtk::glib;
use gtk::prelude::AdjustmentExt;
use pigoune_core::{AssetColor, DominantColor, Library, Rgb, RgbaImage, visual_analysis};

use super::PigouneWindow;
use super::opening_tests::{Folder, library_with, rig};
use crate::similar_dialog::SimilarOutcome;

const ISOLATED_CACHE: &str = "XDG_CACHE_HOME";
const CHILD_FLAG: &str = "PIGOUNE_ANALYSIS_TESTS_CHILD";
const PROOF: &str = "ANALYSIS TEST RAN:";
const WAIT_IN_THUMBNAIL: Duration = Duration::from_millis(300);
const LOAD_SLOTS: usize = 4;
const LONGEST_WAIT_FOR_SLOTS: Duration = Duration::from_secs(20);
const TWO_FILES: [&str; 2] = ["red-dot.png", "blue-photo.jpg"];
const ONE_FILE: [&str; 1] = ["blue-photo.jpg"];

#[derive(Clone, Copy)]
enum Analysis {
    Colors,
    Hashes,
}

struct Libraries {
    first: Folder,
    second: Folder,
    first_root: PathBuf,
    second_root: PathBuf,
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("folder is created");
    for entry in std::fs::read_dir(from).expect("folder is read").flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().expect("type is read").is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("file is copied");
        }
    }
}

fn digest_of(root: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    for relative in ["library.db", "cache/visual-details.db"] {
        if let Ok(bytes) = std::fs::read(root.join(relative)) {
            relative.hash(&mut hasher);
            bytes.hash(&mut hasher);
        }
    }
    hasher.finish()
}

fn read_from<T>(window: &PigouneWindow, root: &Path, read: impl Fn(&Library) -> T) -> T {
    if let Some(library) = window.imp().library.borrow().as_ref()
        && library.root() == root
    {
        return read(library);
    }
    read(&Library::open(root).expect("the library opens"))
}

fn colors_of(window: &PigouneWindow, root: &Path) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = read_from(window, root, |library| {
        library
            .visible_assets()
            .expect("assets are listed")
            .into_iter()
            .map(|asset| (asset.display_name.clone(), format!("{:?}", asset.colors)))
            .collect()
    });
    found.sort();
    found
}

fn awaiting_hash(window: &PigouneWindow, root: &Path) -> usize {
    read_from(window, root, |library| {
        library
            .assets_awaiting_visual_hash(usize::MAX)
            .expect("the waiting assets are listed")
            .len()
    })
}

fn analysis_with_a_known_hash() -> pigoune_core::VisualAnalysis {
    let pixels: Vec<u8> = (0..16 * 16 * 4)
        .map(|index| u8::try_from(index % 251).expect("a byte"))
        .collect();
    let image = RgbaImage::new(16, 16, pixels).expect("the image is valid");
    visual_analysis(&image).expect("the image is analysed")
}

fn libraries(files: &[&str]) -> Libraries {
    let first = Folder::new("analysis-first");
    let second = Folder::new("analysis-second");
    let created = library_with(&first, "First", "Alpha", files);
    let first_root = created.root().to_path_buf();
    drop(created);
    let second_root = second.0.join("Copy.pigoune");
    copy_tree(&first_root, &second_root);
    let mut copy = Library::open(&second_root).expect("the copy opens");
    let green = vec![DominantColor {
        family: AssetColor::Green,
        average: Rgb::new(0, 200, 0),
    }];
    let assets = copy.visible_assets().expect("assets are listed");
    let colors: Vec<_> = assets
        .iter()
        .map(|asset| (asset.id, green.clone()))
        .collect();
    copy.record_colors_batch(&colors).expect("known colours");
    let analysis = analysis_with_a_known_hash();
    let hashes: Vec<_> = assets
        .iter()
        .map(|asset| (asset.id, Some(analysis.clone())))
        .collect();
    copy.record_visual_analysis_batch(&hashes)
        .expect("known hashes");
    drop(copy);
    Libraries {
        first,
        second,
        first_root,
        second_root,
    }
}

fn pump(duration: Duration) {
    let context = glib::MainContext::default();
    let started = Instant::now();
    while started.elapsed() < duration {
        context.iteration(false);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn wait_until_calm(window: &PigouneWindow) {
    let context = glib::MainContext::default();
    while !window.imp().activity.is_calm() {
        context.iteration(false);
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn open_in(window: &PigouneWindow, root: &Path) {
    window.show_library(Library::open(root).expect("the library opens"));
    window.imp().analysing_colors.set(true);
}

fn hold_every_load_slot() -> Vec<crate::load_slots::Slot> {
    let mut held = Vec::new();
    let deadline = Instant::now() + LONGEST_WAIT_FOR_SLOTS;
    while held.len() < LOAD_SLOTS && Instant::now() < deadline {
        held.extend(crate::thumbnails::hold_every_load_slot());
        pump(Duration::from_millis(20));
    }
    assert_eq!(held.len(), LOAD_SLOTS, "a thumbnail never finished loading");
    held
}

fn start(window: &PigouneWindow, analysis: Analysis) -> glib::JoinHandle<bool> {
    let analysing = window.clone();
    glib::spawn_future_local(async move {
        match analysis {
            Analysis::Colors => analysing.analyse_pending_colors().await,
            Analysis::Hashes => analysing.analyse_pending_visual_hashes().await,
        }
    })
}

fn stale_results_never_reach_another_library(
    analysis: Analysis,
    files: &[&str],
    results_waiting: bool,
    reopen_the_first: bool,
) {
    let rig = rig();
    let window = &rig.window;
    let libraries = libraries(files);
    let known = colors_of(window, &libraries.second_root);
    open_in(window, &libraries.first_root);
    wait_until_calm(window);
    let held = hold_every_load_slot();
    let task = start(window, analysis);
    pump(WAIT_IN_THUMBNAIL);
    if results_waiting {
        window.imp().activity.noticed();
    }
    open_in(window, &libraries.second_root);
    let guarded = if reopen_the_first {
        open_in(window, &libraries.first_root);
        &libraries.first_root
    } else {
        &libraries.second_root
    };
    let before = digest_of(guarded);
    drop(held);
    let finished = glib::MainContext::default().block_on(task);
    assert_eq!(
        finished.ok(),
        Some(false),
        "the stale analysis is abandoned"
    );
    assert_eq!(digest_of(guarded), before, "the stale results were written");
    if !reopen_the_first {
        assert_eq!(colors_of(window, &libraries.second_root), known);
        assert_eq!(awaiting_hash(window, &libraries.second_root), 0);
    }
    drop(libraries.first);
    drop(libraries.second);
}

pub fn colors_waiting_for_a_thumbnail_are_dropped_after_a_library_change() {
    stale_results_never_reach_another_library(Analysis::Colors, &TWO_FILES, true, false);
}

pub fn colors_of_the_last_item_are_dropped_after_a_library_change() {
    stale_results_never_reach_another_library(Analysis::Colors, &ONE_FILE, false, false);
}

pub fn hashes_waiting_for_a_thumbnail_are_dropped_after_a_library_change() {
    stale_results_never_reach_another_library(Analysis::Hashes, &TWO_FILES, true, false);
}

pub fn hashes_of_the_last_item_are_dropped_after_a_library_change() {
    stale_results_never_reach_another_library(Analysis::Hashes, &ONE_FILE, false, false);
}

pub fn colors_are_dropped_when_the_first_library_is_opened_again() {
    stale_results_never_reach_another_library(Analysis::Colors, &TWO_FILES, true, true);
}

pub fn hashes_are_dropped_when_the_first_library_is_opened_again() {
    stale_results_never_reach_another_library(Analysis::Hashes, &ONE_FILE, false, true);
}

pub fn an_ordinary_analysis_still_records_colors_and_hashes() {
    let rig = rig();
    let window = &rig.window;
    let libraries = libraries(&TWO_FILES);
    open_in(window, &libraries.first_root);
    let before = colors_of(window, &libraries.first_root);
    assert!(before.iter().all(|(_, colors)| colors == "[]"));
    assert_eq!(awaiting_hash(window, &libraries.first_root), 2);
    let context = glib::MainContext::default();

    let colors = context.block_on(start(window, Analysis::Colors));
    let hashes = context.block_on(start(window, Analysis::Hashes));

    assert_eq!(colors.ok(), Some(true));
    assert_eq!(hashes.ok(), Some(true));
    let after = colors_of(window, &libraries.first_root);
    assert!(after.iter().any(|(_, colors)| colors != "[]"));
    assert_eq!(awaiting_hash(window, &libraries.first_root), 0);
    assert_eq!(colors_of(window, &libraries.second_root).len(), 2);
}

pub fn an_image_that_could_not_be_drawn_once_is_analysed_later() {
    let rig = rig();
    let window = &rig.window;
    let libraries = libraries(&TWO_FILES);
    let context = glib::MainContext::default();
    let analyse = || {
        let colors = context.block_on(start(window, Analysis::Colors));
        let hashes = context.block_on(start(window, Analysis::Hashes));
        assert_eq!((colors.ok(), hashes.ok()), (Some(true), Some(true)));
    };
    open_in(window, &libraries.first_root);
    let file = {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("open");
        let waiting = library.assets_awaiting_visual_hash(1).expect("read");
        let asset = library.asset(waiting[0]).expect("read").expect("an image");
        library.root().join(asset.stored_path)
    };
    let image = std::fs::read(&file).expect("the image is read");
    std::fs::write(&file, "out of order").expect("the image is damaged");

    analyse();

    assert_eq!(awaiting_hash(window, &libraries.first_root), 1);
    assert_eq!(window.analysis_backlog(), (0, 2));

    std::fs::write(&file, image).expect("the image is back");
    open_in(window, &libraries.second_root);
    open_in(window, &libraries.first_root);
    analyse();

    assert_eq!(awaiting_hash(window, &libraries.first_root), 0);
    let colors = colors_of(window, &libraries.first_root);
    assert!(colors.iter().all(|(_, colors)| colors != "[]"));
}

pub fn a_search_without_result_does_not_wait_for_an_image_that_cannot_be_drawn() {
    let rig = rig();
    let window = &rig.window;
    let libraries = libraries(&TWO_FILES);
    let context = glib::MainContext::default();
    open_in(window, &libraries.first_root);
    let (healthy, damaged_file) = {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("open");
        let (photos, others): (Vec<_>, Vec<_>) = library
            .visible_assets()
            .expect("read")
            .into_iter()
            .partition(|asset| asset.stored_path.ends_with("blue-photo.jpg"));
        (photos[0].id, library.root().join(&others[0].stored_path))
    };
    std::fs::write(&damaged_file, "out of order").expect("the image is damaged");

    assert_eq!(
        context.block_on(start(window, Analysis::Hashes)).ok(),
        Some(true)
    );

    window
        .imp()
        .library
        .borrow_mut()
        .as_mut()
        .expect("open")
        .record_visual_analysis_batch(&[(healthy, Some(analysis_with_a_known_hash()))])
        .expect("a picture that is not plain");

    assert!(matches!(
        window.similar_outcome(healthy).expect("an outcome").1,
        SimilarOutcome::NothingSimilar { pending: 0 }
    ));
}

pub fn an_image_that_cannot_be_drawn_is_not_announced_as_being_analysed() {
    let rig = rig();
    let window = &rig.window;
    let libraries = libraries(&ONE_FILE);
    let context = glib::MainContext::default();
    open_in(window, &libraries.first_root);
    let (id, file) = {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("open");
        let waiting = library.assets_awaiting_visual_hash(1).expect("read");
        let asset = library.asset(waiting[0]).expect("read").expect("an image");
        (asset.id, library.root().join(asset.stored_path))
    };
    let repaired = libraries.first.0.join("repaired.jpg");
    std::fs::copy(&file, &repaired).expect("the image is kept");
    std::fs::write(&file, "out of order").expect("the image is damaged");
    let outcome = || window.similar_outcome(id).expect("an outcome").1;
    let pending = || window.duplicate_plan().map(|search| search.pending);
    assert!(matches!(outcome(), SimilarOutcome::Pending));
    assert_eq!(pending(), Ok(1));

    assert_eq!(
        context.block_on(start(window, Analysis::Hashes)).ok(),
        Some(true)
    );

    assert!(matches!(outcome(), SimilarOutcome::NoFingerprint));
    assert_eq!(pending(), Ok(0));

    assert!(window.replace_stored_file(id, &repaired).is_ok());
    assert!(matches!(outcome(), SimilarOutcome::Pending));
}

const LONGEST_ANALYSIS: Duration = Duration::from_secs(30);
const BETWEEN_USES: Duration = Duration::from_millis(700);

fn pump_while_used(window: &PigouneWindow, mut done: impl FnMut() -> bool) -> bool {
    let context = glib::MainContext::default();
    let started = Instant::now();
    while started.elapsed() < LONGEST_ANALYSIS {
        if done() {
            return true;
        }
        window.imp().activity.notice_after(BETWEEN_USES);
        assert!(!window.imp().activity.is_calm(), "the app is being used");
        context.iteration(false);
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

pub fn the_analysis_goes_on_while_the_app_is_used() {
    let rig = rig();
    let window = &rig.window;
    let libraries = libraries(&TWO_FILES);
    open_in(window, &libraries.first_root);
    window.imp().activity.noticed();

    let colors = start(window, Analysis::Colors);
    let hashes = start(window, Analysis::Hashes);

    assert!(pump_while_used(window, || {
        awaiting_hash(window, &libraries.first_root) == 0
            && colors_of(window, &libraries.first_root)
                .iter()
                .all(|(_, colors)| colors != "[]")
    }));
    let context = glib::MainContext::default();
    assert_eq!(context.block_on(colors).ok(), Some(true));
    assert_eq!(context.block_on(hashes).ok(), Some(true));
}

fn finished(window: &PigouneWindow) -> (usize, usize) {
    let finished = &window.imp().finished;
    (
        finished.colors.borrow().len(),
        finished.drawings.borrow().len(),
    )
}

fn analyse_one_image(
    window: &PigouneWindow,
    root: &Path,
    analysis: Analysis,
) -> glib::JoinHandle<bool> {
    open_in(window, root);
    window.imp().activity.noticed();
    let running = start(window, analysis);
    assert!(pump_while_used(window, || {
        let (colors, drawings) = finished(window);
        colors + drawings == 1
    }));
    running
}

fn awaiting_colors(window: &PigouneWindow, root: &Path) -> usize {
    read_from(window, root, |library| {
        library
            .assets_awaiting_colors(usize::MAX)
            .expect("the waiting assets are listed")
            .len()
    })
}

fn closing_the_library_keeps(analysis: Analysis) {
    let rig = rig();
    let window = &rig.window;
    let libraries = libraries(&TWO_FILES);
    let root = &libraries.first_root;
    let running = analyse_one_image(window, root, analysis);
    let awaiting = |root: &Path| match analysis {
        Analysis::Colors => awaiting_colors(window, root),
        Analysis::Hashes => awaiting_hash(window, root),
    };
    assert_eq!(awaiting(root), 2, "nothing is recorded yet");

    window.release_library();

    assert_eq!(awaiting(root), 1, "only the other image is analysed again");
    let context = glib::MainContext::default();
    assert_eq!(context.block_on(running).ok(), Some(false));
    assert_eq!(finished(window), (0, 0), "nothing is kept for later");
}

pub fn closing_the_library_keeps_the_colors_already_found() {
    closing_the_library_keeps(Analysis::Colors);
}

pub fn closing_the_library_keeps_the_fingerprints_already_found() {
    closing_the_library_keeps(Analysis::Hashes);
}

pub fn what_was_analysed_during_an_import_is_recorded_after_it() {
    let rig = rig();
    let window = &rig.window;
    let libraries = libraries(&ONE_FILE);
    let context = glib::MainContext::default();
    open_in(window, &libraries.first_root);
    let held = hold_every_load_slot();
    wait_until_calm(window);
    let hashes = start(window, Analysis::Hashes);
    pump(WAIT_IN_THUMBNAIL);
    let importing = window.imp().library.take();
    drop(held);

    assert_eq!(context.block_on(hashes).ok(), Some(false));
    assert_eq!(finished(window), (0, 1));

    window.imp().library.replace(importing);
    window.store_finished_analyses();
    assert_eq!(finished(window), (0, 0));
    assert_eq!(awaiting_hash(window, &libraries.first_root), 0);
}

pub fn a_file_put_back_is_analysed_again() {
    let rig = rig();
    let window = &rig.window;
    let libraries = libraries(&TWO_FILES);
    let running = analyse_one_image(window, &libraries.first_root, Analysis::Hashes);
    let id = window.imp().finished.drawings.borrow()[0].0;
    let copy = {
        let library = window.imp().library.borrow();
        let library = library.as_ref().expect("open");
        let asset = library.asset(id).expect("read").expect("an image");
        let copy = libraries.first.0.join("copy");
        std::fs::copy(library.root().join(asset.stored_path), &copy).expect("copied");
        copy
    };

    assert!(window.replace_stored_file(id, &copy).is_ok());

    assert_eq!(finished(window), (0, 0));
    window.release_library();
    let context = glib::MainContext::default();
    assert_eq!(context.block_on(running).ok(), Some(false));
}

pub fn results_shown_too_early_are_shown_later() {
    let rig = rig();
    let window = &rig.window;
    let libraries = libraries(&ONE_FILE);
    open_in(window, &libraries.first_root);
    let imp = window.imp();
    imp.activity.noticed();
    assert!(imp.activity.may_refresh());
    imp.colors_to_show.set(true);

    window.show_new_results();
    assert!(imp.colors_to_show.get(), "the last refresh is too recent");

    window.follow_analysis();
    pump(Duration::from_secs(5));
    assert!(!imp.colors_to_show.get(), "the new colors stay hidden");
}

pub fn scrolling_counts_as_a_use_in_every_view() {
    let _rig = rig();
    for view in ["grid", "list", "mosaic"] {
        for built_first in [true, false] {
            let grid: crate::asset_grid::PigouneAssetGrid = glib::Object::new();
            let activity = crate::analysis_pace::Activity::default();
            if !built_first {
                grid.notice_scrolling(&activity);
            }
            grid.set_view_mode(view);
            if built_first {
                grid.notice_scrolling(&activity);
            }
            let adjustment = grid.scrolling_of_the_view();
            activity.was_used(Duration::from_secs(5));
            assert!(activity.is_calm());

            adjustment.configure(0.0, 0.0, 1000.0, 1.0, 10.0, 100.0);
            adjustment.set_value(50.0);

            assert!(!activity.is_calm(), "{view}, built first: {built_first}");
        }
    }
}

fn pump_during_a_gesture(window: &PigouneWindow, duration: Duration) {
    let started = Instant::now();
    while started.elapsed() < duration {
        window.imp().activity.noticed();
        pump(Duration::from_millis(50));
    }
}

pub fn an_import_ending_while_the_analysis_gives_up_starts_it_again() {
    let rig = rig();
    let window = &rig.window;
    let libraries = libraries(&TWO_FILES);
    let root = &libraries.first_root;
    open_in(window, root);
    pump(crate::analysis_pace::START_DELAY + WAIT_IN_THUMBNAIL);
    let imp = window.imp();
    let id = {
        let library = imp.library.borrow();
        let library = library.as_ref().expect("open");
        library.assets_awaiting_visual_hash(1).expect("read")[0]
    };
    imp.finished.colors.borrow_mut().push((id, Vec::new()));
    let analysis = Some(analysis_with_a_known_hash());
    imp.finished.drawings.borrow_mut().push((id, analysis));
    let importing = imp.library.take();
    imp.analysing_colors.set(false);

    window.analyse_colors();
    pump_during_a_gesture(window, Duration::from_millis(5500));
    assert_eq!(finished(window), (1, 1), "nothing can be recorded yet");
    imp.library.replace(importing);
    window.analyse_colors();

    let started = Instant::now();
    while imp.analysing_colors.get() && started.elapsed() < LONGEST_ANALYSIS {
        pump(Duration::from_millis(50));
    }
    assert!(!imp.analysing_colors.get(), "the analysis never ends");
    assert!(!window.analysis_is_pending(), "the analysis gave up");
    assert_eq!(awaiting_colors(window, root), 0);
}

const ANALYSIS_TESTS: [(&str, fn()); 18] = [
    (
        "an_import_ending_while_the_analysis_gives_up_starts_it_again",
        an_import_ending_while_the_analysis_gives_up_starts_it_again,
    ),
    (
        "results_shown_too_early_are_shown_later",
        results_shown_too_early_are_shown_later,
    ),
    (
        "scrolling_counts_as_a_use_in_every_view",
        scrolling_counts_as_a_use_in_every_view,
    ),
    (
        "the_analysis_goes_on_while_the_app_is_used",
        the_analysis_goes_on_while_the_app_is_used,
    ),
    (
        "closing_the_library_keeps_the_colors_already_found",
        closing_the_library_keeps_the_colors_already_found,
    ),
    (
        "closing_the_library_keeps_the_fingerprints_already_found",
        closing_the_library_keeps_the_fingerprints_already_found,
    ),
    (
        "what_was_analysed_during_an_import_is_recorded_after_it",
        what_was_analysed_during_an_import_is_recorded_after_it,
    ),
    (
        "a_file_put_back_is_analysed_again",
        a_file_put_back_is_analysed_again,
    ),
    (
        "a_search_without_result_does_not_wait_for_an_image_that_cannot_be_drawn",
        a_search_without_result_does_not_wait_for_an_image_that_cannot_be_drawn,
    ),
    (
        "colors_waiting_for_a_thumbnail_are_dropped_after_a_library_change",
        colors_waiting_for_a_thumbnail_are_dropped_after_a_library_change,
    ),
    (
        "colors_of_the_last_item_are_dropped_after_a_library_change",
        colors_of_the_last_item_are_dropped_after_a_library_change,
    ),
    (
        "hashes_waiting_for_a_thumbnail_are_dropped_after_a_library_change",
        hashes_waiting_for_a_thumbnail_are_dropped_after_a_library_change,
    ),
    (
        "hashes_of_the_last_item_are_dropped_after_a_library_change",
        hashes_of_the_last_item_are_dropped_after_a_library_change,
    ),
    (
        "colors_are_dropped_when_the_first_library_is_opened_again",
        colors_are_dropped_when_the_first_library_is_opened_again,
    ),
    (
        "hashes_are_dropped_when_the_first_library_is_opened_again",
        hashes_are_dropped_when_the_first_library_is_opened_again,
    ),
    (
        "an_ordinary_analysis_still_records_colors_and_hashes",
        an_ordinary_analysis_still_records_colors_and_hashes,
    ),
    (
        "an_image_that_could_not_be_drawn_once_is_analysed_later",
        an_image_that_could_not_be_drawn_once_is_analysed_later,
    ),
    (
        "an_image_that_cannot_be_drawn_is_not_announced_as_being_analysed",
        an_image_that_cannot_be_drawn_is_not_announced_as_being_analysed,
    ),
];

#[test]
fn the_analysis_tests_in_the_isolated_process() {
    if std::env::var_os(CHILD_FLAG).is_none() {
        return;
    }
    for (name, test) in ANALYSIS_TESTS {
        test();
        writeln!(std::io::stdout(), "{PROOF} {name}").expect("the proof is written");
    }
}

#[test]
fn the_analysis_tests_all_run_with_an_isolated_cache() {
    let cache = Folder::new("analysis-cache");
    let output = Command::new(std::env::current_exe().expect("the test binary is known"))
        .args([
            "--exact",
            "window::analysis_tests::the_analysis_tests_in_the_isolated_process",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(ISOLATED_CACHE, &cache.0)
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
        "the analysis tests failed:\n{report}"
    );
    for (name, _) in ANALYSIS_TESTS {
        assert!(
            report.contains(&format!("{PROOF} {name}")),
            "{name} did not run:\n{report}"
        );
    }
}
