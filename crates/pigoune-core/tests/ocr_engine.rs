use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use pigoune_core::{OcrEngine, OcrError, RgbaImage};
use tempfile::TempDir;

const READER_IS_REQUIRED: &str = "PIGOUNE_REQUIRE_TEXT_READER";
const CONTROL_PAGE_BYTES: usize = "P5\n64 64\n255\n".len() + 64 * 64;

fn script(folder: &TempDir, body: &str) -> PathBuf {
    let path = folder.path().join("fake-reader");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("script is written");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("script is executable");
    path
}

fn picture() -> RgbaImage {
    RgbaImage::new(200, 100, vec![255; 200 * 100 * 4]).expect("the image is valid")
}

fn read(engine: &OcrEngine) -> Result<String, OcrError> {
    engine.read_text(&picture(), &["fra", "eng"])
}

fn failing_except_on_the_control_page(failure: &str) -> String {
    format!("size=$(wc -c)\n[ \"$size\" -eq {CONTROL_PAGE_BYTES} ] && exit 0\n{failure}")
}

#[test]
fn the_confident_words_of_the_reader_are_returned() {
    let folder = tempfile::tempdir().expect("folder");
    let program = script(
        &folder,
        "cat >/dev/null\n\
         printf '5\\t1\\t1\\t1\\t1\\t1\\t0\\t0\\t9\\t9\\t95\\tSortie\\n'\n\
         printf '5\\t1\\t1\\t1\\t1\\t2\\t0\\t0\\t9\\t9\\t10\\tbruit\\n'\n\
         printf '5\\t1\\t1\\t1\\t2\\t1\\t0\\t0\\t9\\t9\\t92\\tsecours\\n'",
    );

    let text = read(&OcrEngine::new(program, None)).expect("text is read");

    assert_eq!(text, "Sortie\nsecours");
}

#[test]
fn the_reader_receives_the_page_the_languages_and_the_data_folder() {
    let folder = tempfile::tempdir().expect("folder");
    let program = script(
        &folder,
        "start=$(head -c 10 | tr '\\n' ' ')\ncat >/dev/null\n\
         printf '5\\t1\\t1\\t1\\t1\\t1\\t0\\t0\\t9\\t9\\t99\\t%s|%s|%s\\n' \"$*\" \"$TESSDATA_PREFIX\" \"$start\"",
    );
    let engine = OcrEngine::new(program, Some(PathBuf::from("/data")));

    assert_eq!(
        read(&engine).expect("text is read"),
        "stdin stdout -l fra+eng --psm 3 tsv|/data|P5 400 200"
    );
}

fn answering_then(folder: &TempDir, first: &str, second: &str) -> PathBuf {
    let count = folder.path().join("readings");
    let count = count.display();
    script(
        folder,
        &format!(
            "cat >/dev/null\n\
             [ -e {count} ] && word='{second}' || word='{first}'\n\
             echo reading >> {count}\n\
             printf '5\\t1\\t1\\t1\\t1\\t1\\t0\\t0\\t9\\t9\\t95\\t%s\\n' \"$word\""
        ),
    )
}

fn readings(folder: &TempDir) -> usize {
    fs::read_to_string(folder.path().join("readings"))
        .expect("the readings are counted")
        .lines()
        .count()
}

#[test]
fn a_clear_image_is_read_only_once() {
    let folder = tempfile::tempdir().expect("folder");
    let engine = OcrEngine::new(answering_then(&folder, "FIRST", "SECOND"), None);

    assert_eq!(read(&engine).expect("text is read"), "FIRST");
    assert_eq!(readings(&folder), 1);
}

#[test]
fn an_image_that_is_hard_to_read_gets_one_second_look() {
    let folder = tempfile::tempdir().expect("folder");
    let engine = OcrEngine::new(answering_then(&folder, "a", "SECOND"), None);

    assert_eq!(read(&engine).expect("text is read"), "SECOND");
    assert_eq!(readings(&folder), 2);
}

#[test]
fn the_setup_lists_the_version_and_the_languages() {
    let folder = tempfile::tempdir().expect("folder");
    let program = script(
        &folder,
        "case \"$1\" in\n--version) printf 'tesseract 5.5.6\\n leptonica-1.87.0\\n' ;;\n\
         --list-langs) printf 'List of available languages in \"/data/\" (2):\\neng\\nfra\\n' ;;\nesac",
    );

    let setup = OcrEngine::new(program, None).setup().expect("the setup");

    assert_eq!(setup.version, "5.5.6");
    assert_eq!(setup.languages, vec!["eng", "fra"]);
}

#[test]
fn a_reader_that_never_ends_is_stopped_at_the_timeout() {
    let folder = tempfile::tempdir().expect("folder");
    let program = script(&folder, "exec sleep 30");
    let engine = OcrEngine::new(program, None).with_timeout(Duration::from_millis(300));
    let started = Instant::now();

    assert!(matches!(read(&engine), Err(OcrError::Unavailable(_))));
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn an_image_that_takes_too_long_is_not_called_unreadable() {
    let folder = tempfile::tempdir().expect("folder");
    let program = script(
        &folder,
        &failing_except_on_the_control_page("exec sleep 30"),
    );
    let engine = OcrEngine::new(program, None).with_timeout(Duration::from_millis(500));

    assert!(matches!(read(&engine), Err(OcrError::TooSlow(_))));
}

#[test]
fn what_was_read_first_survives_a_failure_of_the_second_look() {
    let folder = tempfile::tempdir().expect("folder");
    let count = folder.path().join("looks");
    let count = count.display();
    let program = script(
        &folder,
        &format!(
            "size=$(wc -c)\n\
             if [ $size -gt 5000 ]; then\n\
             [ -e {count} ] && exit 1\n\
             touch {count}\n\
             for word in Invoice number paris; do\n\
             printf '5\\t1\\t1\\t1\\t1\\t1\\t0\\t0\\t9\\t9\\t95\\t%s\\n' $word\ndone\n\
             for word in x y z a b c d e; do\n\
             printf '5\\t1\\t1\\t1\\t2\\t1\\t0\\t0\\t9\\t9\\t20\\t%s\\n' $word\ndone\nfi"
        ),
    );

    let text = read(&OcrEngine::new(program, None)).expect("the first look is kept");

    assert_eq!(text, "Invoice number paris");
    assert!(folder.path().join("looks").exists());
}

#[test]
fn a_crash_on_one_image_is_blamed_on_the_image() {
    let folder = tempfile::tempdir().expect("folder");
    let program = script(
        &folder,
        &failing_except_on_the_control_page("kill -SEGV $$"),
    );

    assert!(matches!(
        read(&OcrEngine::new(program, None)),
        Err(OcrError::Unreadable(_))
    ));
}

#[test]
fn a_reader_that_fails_on_everything_is_blamed_on_the_reader() {
    let folder = tempfile::tempdir().expect("folder");
    let program = script(&folder, "cat >/dev/null\nexit 1");

    assert!(matches!(
        read(&OcrEngine::new(program, None)),
        Err(OcrError::Unavailable(_))
    ));
}

#[test]
fn a_missing_reader_gives_an_error() {
    let engine = OcrEngine::new("/nonexistent/reader", None);

    assert!(matches!(engine.setup(), Err(OcrError::Unavailable(_))));
    assert!(matches!(read(&engine), Err(OcrError::Unavailable(_))));
}

fn gray_panel_with_text() -> RgbaImage {
    let file = fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/gray-panel-with-text.pgm"),
    )
    .expect("the fixture is read");
    let shades = &file[file.len() - 480 * 90..];
    let pixels = shades
        .iter()
        .flat_map(|shade| [*shade, *shade, *shade, 255])
        .collect();
    RgbaImage::new(480, 90, pixels).expect("the image is valid")
}

#[test]
fn the_real_reader_finds_the_text_of_a_window_with_a_gray_panel() {
    let engine = OcrEngine::new("tesseract", None);
    let can_read_english = engine
        .setup()
        .is_ok_and(|setup| setup.languages.iter().any(|language| language == "eng"));
    if !can_read_english {
        assert!(
            std::env::var_os(READER_IS_REQUIRED).is_none(),
            "Tesseract and its English model are missing"
        );
        return;
    }

    let text = engine
        .read_text(&gray_panel_with_text(), &["eng"])
        .expect("the text is read");

    for word in ["Settings", "Pictures", "Emergency", "Museum", "Sunday"] {
        assert!(text.contains(word), "{word} is missing from {text}");
    }
}

#[test]
fn an_image_without_text_gives_an_empty_text() {
    let folder = tempfile::tempdir().expect("folder");
    let program = script(&folder, "cat >/dev/null\nprintf 'level\\ttext\\n'");

    assert_eq!(
        read(&OcrEngine::new(program, None)).expect("text is read"),
        ""
    );
}
