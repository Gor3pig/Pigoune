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
    let when_checking = "case \"$*\" in *'--psm 7'*) cat >/dev/null; exit 0 ;; esac";
    fs::write(&path, format!("#!/bin/sh\n{when_checking}\n{body}\n")).expect("script is written");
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
         printf '5\\t1\\t1\\t1\\t1\\t1\\t0\\t0\\t90\\t20\\t95\\tSortie\\n'\n\
         printf '5\\t1\\t1\\t1\\t1\\t2\\t100\\t0\\t90\\t20\\t10\\tbruit\\n'\n\
         printf '5\\t1\\t1\\t1\\t2\\t1\\t0\\t60\\t90\\t20\\t92\\tsecours\\n'",
    );

    let text = read(&OcrEngine::new(program, None)).expect("text is read");

    assert_eq!(text, "Sortie\nsecours");
}

#[test]
fn a_reader_killed_by_the_system_is_only_put_off() {
    let folder = tempfile::tempdir().expect("folder");
    let program = script(&folder, &failing_except_on_the_control_page("kill -9 $$"));

    let outcome = read(&OcrEngine::new(program, None));

    assert!(matches!(outcome, Err(OcrError::TooSlow(_))), "{outcome:?}");
}

#[test]
fn a_long_image_is_read_piece_by_piece() {
    let folder = tempfile::tempdir().expect("folder");
    let program = script(
        &folder,
        "cat >/dev/null\n\
         printf '5\\t1\\t1\\t1\\t1\\t1\\t0\\t0\\t90\\t20\\t95\\tSortie\\n'\n\
         printf '5\\t1\\t1\\t1\\t2\\t1\\t0\\t1000\\t90\\t20\\t92\\tsecours\\n'",
    );
    let image = RgbaImage::new(100, 9000, vec![255; 100 * 9000 * 4]).expect("the image is valid");

    let text = OcrEngine::new(program, None)
        .read_text(&image, &["eng"])
        .expect("text is read");

    assert_eq!(text, "Sortie\nsecours\nsecours\nsecours\nsecours");
}

#[test]
fn a_word_too_wide_for_a_piece_is_read_on_the_whole_image() {
    let folder = tempfile::tempdir().expect("folder");
    let program = script(
        &folder,
        "size=$(head -c 14 | sed -n 2p)\ncat >/dev/null\n\
         case \"$size\" in\n\
         '3200 35') printf '5\\t1\\t1\\t1\\t1\\t1\\t100\\t0\\t1400\\t30\\t95\\tgigantic\\n' ;;\n\
         *) printf '5\\t1\\t1\\t1\\t1\\t1\\t1000\\t40\\t50\\t20\\t95\\tletters\\n' ;;\n\
         esac",
    );
    let image = RgbaImage::new(9000, 100, vec![255; 9000 * 100 * 4]).expect("the image is valid");

    let text = OcrEngine::new(program, None)
        .read_text(&image, &["eng"])
        .expect("text is read");

    assert_eq!(text, "gigantic\nletters\nletters");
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
fn a_clear_image_gets_a_single_look() {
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
             left=0\n\
             for word in Invoice number paris; do\n\
             printf '5\\t1\\t1\\t1\\t1\\t1\\t%s\\t0\\t60\\t20\\t95\\t%s\\n' $left $word\n\
             left=$((left + 80))\ndone\n\
             left=0\n\
             for word in x y z a b c d e; do\n\
             printf '5\\t1\\t1\\t1\\t2\\t1\\t%s\\t60\\t9\\t20\\t20\\t%s\\n' $left $word\n\
             left=$((left + 20))\ndone\nfi"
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

#[test]
fn every_line_is_checked_in_one_more_reading_without_english() {
    let folder = tempfile::tempdir().expect("folder");
    let program = folder.path().join("fake-reader");
    let checks = folder.path().join("checks");
    let body = format!(
        "#!/bin/sh\ncat >/dev/null\n\
         case \"$*\" in\n\
         *'--psm 7'*) echo \"$*\" >> {}\n\
         printf '5\\t1\\t1\\t1\\t1\\t1\\t38\\t28\\t200\\t44\\t96\\t\u{c9}COLE\\n'\n\
         printf '5\\t2\\t1\\t1\\t1\\t1\\t38\\t28\\t200\\t44\\t96\\tmusique\\n' ;;\n\
         *) printf '5\\t1\\t1\\t1\\t1\\t1\\t40\\t20\\t100\\t22\\t90\\tECOLE\\n'\n\
         printf '5\\t1\\t1\\t1\\t2\\t1\\t40\\t120\\t100\\t22\\t90\\tmusique\\n' ;;\nesac\n",
        checks.display()
    );
    fs::write(&program, body).expect("script is written");
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).expect("it is executable");

    let text = read(&OcrEngine::new(program, None)).expect("text is read");

    assert_eq!(text, "\u{c9}COLE\nmusique");
    assert_eq!(
        fs::read_to_string(checks).expect("the checks are counted"),
        "stdin stdout -l fra --psm 7 tsv\n"
    );
}

fn gray_picture(name: &str) -> RgbaImage {
    let file = fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .expect("the fixture is read");
    let mut parts = file.splitn(4, |byte| *byte == b'\n').skip(1);
    let size = String::from_utf8(parts.next().expect("a size").to_vec()).expect("a size");
    let (width, height) = size.split_once(' ').expect("a width and a height");
    let pixels = parts
        .nth(1)
        .expect("the pixels")
        .iter()
        .flat_map(|shade| [*shade, *shade, *shade, 255])
        .collect();
    RgbaImage::new(
        width.parse().expect("a width"),
        height.parse().expect("a height"),
        pixels,
    )
    .expect("the image is valid")
}

fn text_read_by_the_real_reader(picture: &str, languages: &[&str]) -> Option<String> {
    let engine = OcrEngine::new("tesseract", None);
    let can_read = engine.setup().is_ok_and(|setup| {
        languages
            .iter()
            .all(|language| setup.languages.iter().any(|known| known == language))
    });
    if !can_read {
        assert!(
            std::env::var_os(READER_IS_REQUIRED).is_none(),
            "Tesseract or one of its models is missing: {languages:?}"
        );
        return None;
    }
    Some(
        engine
            .read_text(&gray_picture(picture), languages)
            .expect("the text is read"),
    )
}

#[test]
fn the_real_reader_finds_the_text_of_a_window_with_a_gray_panel() {
    let Some(text) = text_read_by_the_real_reader("gray-panel-with-text.pgm", &["eng"]) else {
        return;
    };

    for word in ["Settings", "Pictures", "Emergency", "Museum", "Sunday"] {
        assert!(text.contains(word), "{word} is missing from {text}");
    }
}

#[test]
fn the_real_reader_keeps_the_first_letter_next_to_a_shape() {
    if let Some(text) = text_read_by_the_real_reader("letter-next-to-a-shape.pgm", &["fra", "eng"])
    {
        assert_eq!(text, "\u{c9}DITION");
    }
}

#[test]
fn the_real_reader_gives_each_word_once_with_its_accents() {
    if let Some(text) = text_read_by_the_real_reader("light-capitals-on-dark.pgm", &["fra", "eng"])
    {
        assert_eq!(text, "GAR\u{c7}ON DE CAF\u{c9}");
    }
}

#[test]
fn the_real_reader_keeps_a_word_that_is_really_repeated() {
    if let Some(text) = text_read_by_the_real_reader("repeated-words.pgm", &["fra", "eng"]) {
        assert_eq!(text, "Ouvert lundi\nOuvert mardi\nOuvert jeudi");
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
