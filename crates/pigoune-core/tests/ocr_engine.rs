use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pigoune_core::{OcrEngine, OcrError};
use tempfile::TempDir;

fn script(folder: &TempDir, body: &str) -> PathBuf {
    let path = folder.path().join("fake-reader");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("script is written");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("script is executable");
    path
}

fn read(engine: &OcrEngine) -> Result<String, OcrError> {
    engine.read_text(Path::new("image.png"), &["fra", "eng"])
}

#[test]
fn the_confident_words_of_the_reader_are_returned() {
    let folder = tempfile::tempdir().expect("folder");
    let program = script(
        &folder,
        "printf 'level\\tp\\tb\\tpa\\tl\\tw\\tx\\ty\\tw\\th\\tconf\\ttext\\n'\n\
         printf '5\\t1\\t1\\t1\\t1\\t1\\t0\\t0\\t9\\t9\\t95\\tSortie\\n'\n\
         printf '5\\t1\\t1\\t1\\t1\\t2\\t0\\t0\\t9\\t9\\t10\\tbruit\\n'\n\
         printf '5\\t1\\t1\\t1\\t1\\t3\\t0\\t0\\t9\\t9\\t88\\tsecours\\n'",
    );

    let text = read(&OcrEngine::new(program, None)).expect("text is read");

    assert_eq!(text, "Sortie secours");
}

#[test]
fn the_reader_receives_the_image_the_languages_and_the_data_folder() {
    let folder = tempfile::tempdir().expect("folder");
    let program = script(
        &folder,
        "printf '5\\t1\\t1\\t1\\t1\\t1\\t0\\t0\\t9\\t9\\t99\\t%s|%s|%s|%s|%s|%s\\n' \"$1\" \"$2\" \"$3\" \"$4\" \"$5\" \"$TESSDATA_PREFIX\"",
    );
    let engine = OcrEngine::new(program, Some(PathBuf::from("/data")));

    assert_eq!(
        read(&engine).expect("text is read"),
        "image.png|stdout|-l|fra+eng|tsv|/data"
    );
}

#[test]
fn a_reader_that_never_ends_is_stopped_at_the_timeout() {
    let folder = tempfile::tempdir().expect("folder");
    let program = script(&folder, "exec sleep 30");
    let engine = OcrEngine::new(program, None).with_timeout(Duration::from_millis(300));
    let started = Instant::now();

    let result = read(&engine);

    assert!(matches!(result, Err(OcrError::TimedOut(_))));
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_reader_that_crashes_gives_an_error_and_not_a_panic() {
    let folder = tempfile::tempdir().expect("folder");
    let program = script(&folder, "kill -SEGV $$");

    assert!(matches!(
        read(&OcrEngine::new(program, None)),
        Err(OcrError::Failed(_))
    ));
}

#[test]
fn a_missing_reader_gives_an_error() {
    let engine = OcrEngine::new("/nonexistent/reader", None);

    assert!(matches!(read(&engine), Err(OcrError::Unavailable(_))));
}

#[test]
fn an_image_without_text_gives_an_empty_text() {
    let folder = tempfile::tempdir().expect("folder");
    let program = script(&folder, "printf 'level\\ttext\\n'");

    assert_eq!(
        read(&OcrEngine::new(program, None)).expect("text is read"),
        ""
    );
}
