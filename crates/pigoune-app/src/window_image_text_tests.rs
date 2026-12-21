use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use adw::subclass::prelude::*;
use gtk::glib;
use gtk::prelude::SettingsExt;
use pigoune_core::{AssetFilter, Library};

use super::PigouneWindow;
use super::opening_tests::{Folder, library_with, rig};
use crate::settings;

const ISOLATED_CACHE: &str = "XDG_CACHE_HOME";
const CHILD_FLAG: &str = "PIGOUNE_IMAGE_TEXT_TESTS_CHILD";
const PROOF: &str = "IMAGE TEXT TEST RAN:";
const READER_PRESENT: &str = "reader";
const READER_ABSENT: &str = "no-reader";
const MISSING_READER: &str = "#!/bin/sh\nexit 127\n";
const FILES: [&str; 2] = ["red-dot.png", "blue-photo.jpg"];
const LONGEST_WAIT: Duration = Duration::from_secs(60);

const FAKE_READER: &str = "#!/bin/sh
[ -s \"$1\" ] || exit 3
case \"$4\" in *eng*) ;; *) exit 4 ;; esac
printf 'level\\tp\\tb\\tpa\\tl\\tw\\tx\\ty\\tw\\th\\tconf\\ttext\\n'
printf '5\\t1\\t1\\t1\\t1\\t1\\t0\\t0\\t9\\t9\\t95\\tSortie\\n'
printf '5\\t1\\t1\\t1\\t1\\t2\\t0\\t0\\t9\\t9\\t95\\tsecours\\n'
";

fn waiting(window: &PigouneWindow, root: &Path) -> u64 {
    let library = window.imp().library.borrow();
    match library.as_ref().filter(|library| library.root() == root) {
        Some(library) => count_waiting(library),
        None => count_waiting(&Library::open(root).expect("the library opens")),
    }
}

fn count_waiting(library: &Library) -> u64 {
    let languages = crate::image_text_reading::languages_to_read(&[]);
    let recipe = pigoune_core::ocr_recipe("5.5.6", &languages);
    library
        .count_awaiting_image_text(&recipe)
        .expect("the waiting images are counted")
        .0
}

fn found(window: &PigouneWindow, query: &str) -> usize {
    window
        .imp()
        .library
        .borrow()
        .as_ref()
        .expect("a library is open")
        .find_assets_in(pigoune_core::AssetView::All, &AssetFilter::text(query))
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
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

fn pump_for(duration: Duration) {
    let context = glib::MainContext::default();
    let started = Instant::now();
    while started.elapsed() < duration {
        context.iteration(false);
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn open(window: &PigouneWindow, folder: &Folder) -> PathBuf {
    let created = library_with(folder, "Texts", "Alpha", &FILES);
    let root = created.root().to_path_buf();
    drop(created);
    window.show_library(Library::open(&root).expect("the library opens"));
    root
}

fn enable(window: &PigouneWindow) {
    window
        .imp()
        .settings
        .get()
        .expect("settings are set")
        .set_boolean(settings::READ_IMAGE_TEXT, true)
        .expect("the setting is stored");
}

pub fn enabled_reading_fills_the_texts_and_the_search_finds_them() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text");
    let root = open(window, &folder);
    assert_eq!(waiting(window, &root), 2);
    assert_eq!(found(window, "secours"), 0);

    enable(window);

    assert!(
        pump_until(|| waiting(window, &root) == 0),
        "the images were not all read"
    );
    assert_eq!(found(window, "secours"), 2);
    assert_eq!(found(window, "sortie secours"), 2);
    window
        .imp()
        .settings
        .get()
        .expect("settings are set")
        .set_boolean(settings::READ_IMAGE_TEXT, false)
        .expect("the setting is stored");
    assert_eq!(found(window, "secours"), 0);
}

pub fn disabled_reading_leaves_every_image_waiting() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-off");
    let root = open(window, &folder);

    window.read_image_texts();
    pump_for(Duration::from_secs(4));

    assert_eq!(waiting(window, &root), 2);
}

pub fn a_missing_reader_stops_without_marking_images_as_read() {
    let rig = rig();
    let window = &rig.window;
    let folder = Folder::new("image-text-missing");
    let root = open(window, &folder);

    enable(window);
    pump_for(Duration::from_secs(6));

    assert_eq!(waiting(window, &root), 2);
    assert_eq!(found(window, "secours"), 0);
    assert!(!window.imp().reading_image_text.get());
}

fn path_with(folder: &Path) -> std::ffi::OsString {
    let mut folders = vec![folder.to_path_buf()];
    folders.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    std::env::join_paths(folders).expect("the search path is built")
}

fn run_child(case: &str, reader_folder: &Path, test: &str) -> String {
    let cache = Folder::new("image-text-cache");
    let output = Command::new(std::env::current_exe().expect("the test binary is known"))
        .args([
            "--exact",
            "window::image_text_tests::the_image_text_tests_in_the_isolated_process",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(ISOLATED_CACHE, &cache.0)
        .env(CHILD_FLAG, format!("{case}:{test}"))
        .env("PATH", path_with(reader_folder))
        .output()
        .expect("the test binary starts again");
    let report = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success(), "{test} failed:\n{report}");
    report
}

fn folder_with_reader(script: &str) -> Folder {
    let folder = Folder::new("image-text-path");
    let path = folder.0.join("tesseract");
    std::fs::write(&path, script).expect("the reader is written");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .expect("the reader is executable");
    folder
}

#[test]
fn the_image_text_tests_in_the_isolated_process() {
    let Some(flag) = std::env::var_os(CHILD_FLAG) else {
        return;
    };
    let flag = flag.to_string_lossy().into_owned();
    let (_, test) = flag.split_once(':').expect("the flag names a test");
    match test {
        "fills" => enabled_reading_fills_the_texts_and_the_search_finds_them(),
        "off" => disabled_reading_leaves_every_image_waiting(),
        "missing" => a_missing_reader_stops_without_marking_images_as_read(),
        other => panic!("unknown test {other}"),
    }
    writeln!(std::io::stdout(), "{PROOF} {test}").expect("the proof is written");
}

#[test]
fn enabled_reading_fills_the_texts_in_an_isolated_process() {
    let reader = folder_with_reader(FAKE_READER);
    let report = run_child(READER_PRESENT, &reader.0, "fills");
    assert!(report.contains(&format!("{PROOF} fills")), "{report}");
}

#[test]
fn disabled_reading_does_nothing_in_an_isolated_process() {
    let reader = folder_with_reader(FAKE_READER);
    let report = run_child(READER_PRESENT, &reader.0, "off");
    assert!(report.contains(&format!("{PROOF} off")), "{report}");
}

#[test]
fn a_missing_reader_is_survived_in_an_isolated_process() {
    let reader = folder_with_reader(MISSING_READER);
    let report = run_child(READER_ABSENT, &reader.0, "missing");
    assert!(report.contains(&format!("{PROOF} missing")), "{report}");
}
