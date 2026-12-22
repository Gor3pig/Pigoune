use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use thiserror::Error;

use crate::library::comparable;
use crate::ocr_page::{Page, prepare};
use crate::raster::RgbaImage;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const WAIT_STEP: Duration = Duration::from_millis(10);
const LONGEST_STOP: Duration = Duration::from_secs(2);
const LOWEST_PRIORITY: &str = "19";
const READING_METHOD: u32 = 2;
const CONFIDENCE: f32 = 70.0;
const LIGHT_LETTERS_CONFIDENCE: f32 = 80.0;
const SCATTERED_CONFIDENCE: f32 = 80.0;
const REAL_WORD_LETTERS: usize = 3;
const BLOCKS_OF_TEXT: &str = "3";
const SCATTERED_WORDS: &str = "11";
const CONTROL_PAGE_SIDE: usize = 64;
const WORD_LEVEL: &str = "5";
const LINE_COLUMNS: std::ops::Range<usize> = 2..5;
const CONFIDENCE_COLUMN: usize = 10;
const TEXT_COLUMN: usize = 11;
const COLUMNS: usize = 12;
const NOT_RUNNABLE: i32 = 126;
const NOT_FOUND: i32 = 127;
const LONGEST_OUTPUT: u64 = 8 * 1024 * 1024;

static STOPPING: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Error)]
pub enum OcrError {
    #[error("the text reader does not work: {0}")]
    Unavailable(String),
    #[error("the text reader could not read this image: {0}")]
    Unreadable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrSetup {
    pub version: String,
    pub languages: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct OcrEngine {
    program: PathBuf,
    data_folder: Option<PathBuf>,
    timeout: Duration,
}

struct Running;

impl Running {
    fn start() -> Self {
        RUNNING.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.fetch_sub(1, Ordering::SeqCst);
    }
}

pub fn stop_reading() {
    STOPPING.store(true, Ordering::SeqCst);
    let started = Instant::now();
    while RUNNING.load(Ordering::SeqCst) > 0 && started.elapsed() < LONGEST_STOP {
        thread::sleep(WAIT_STEP);
    }
}

impl OcrEngine {
    #[must_use]
    pub fn new(program: impl Into<PathBuf>, data_folder: Option<PathBuf>) -> Self {
        Self {
            program: program.into(),
            data_folder,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn setup(&self) -> Result<OcrSetup, OcrError> {
        let version = self
            .run(&["--version"], Vec::new())
            .map_err(OcrError::Unavailable)?;
        let languages = self
            .run(&["--list-langs"], Vec::new())
            .map_err(OcrError::Unavailable)?;
        Ok(OcrSetup {
            version: version
                .split_whitespace()
                .nth(1)
                .unwrap_or_default()
                .to_owned(),
            languages: languages.lines().skip(1).map(str::to_owned).collect(),
        })
    }

    pub fn read_text(&self, image: &RgbaImage, languages: &[&str]) -> Result<String, OcrError> {
        let Some(pages) = prepare(image) else {
            return Ok(String::new());
        };
        let mut lines = lines_from_tsv(
            &self.read_page(&pages.whole, languages, BLOCKS_OF_TEXT)?,
            CONFIDENCE,
        );
        if let Some(letters) = &pages.light_letters {
            let seen = lines_from_tsv(
                &self.read_page(letters, languages, BLOCKS_OF_TEXT)?,
                LIGHT_LETTERS_CONFIDENCE,
            );
            add_new_words(&mut lines, seen);
        }
        if !has_a_real_word(&lines) {
            let seen = lines_from_tsv(
                &self.read_page(&pages.whole, languages, SCATTERED_WORDS)?,
                SCATTERED_CONFIDENCE,
            );
            add_new_words(&mut lines, seen);
        }
        Ok(lines
            .iter()
            .map(|words| words.join(" "))
            .collect::<Vec<_>>()
            .join("\n"))
    }

    fn read_page(&self, page: &Page, languages: &[&str], layout: &str) -> Result<String, OcrError> {
        let languages = languages.join("+");
        let arguments = ["stdin", "stdout", "-l", &languages, "--psm", layout, "tsv"];
        self.run(&arguments, page.to_pgm()).map_err(|problem| {
            let control = Page::blank(CONTROL_PAGE_SIDE, CONTROL_PAGE_SIDE);
            match self.run(&arguments, control.to_pgm()) {
                Ok(_) => OcrError::Unreadable(problem),
                Err(problem) => OcrError::Unavailable(problem),
            }
        })
    }

    fn run(&self, arguments: &[&str], input: Vec<u8>) -> Result<String, String> {
        if STOPPING.load(Ordering::SeqCst) {
            return Err("Pigoune is closing".to_owned());
        }
        let _running = Running::start();
        let mut child = self
            .command(arguments)
            .spawn()
            .map_err(|error| error.to_string())?;
        let stdin = child.stdin.take();
        let writer = thread::spawn(move || {
            if let Some(mut stdin) = stdin {
                let _ = stdin.write_all(&input);
            }
        });
        let stdout = child.stdout.take();
        let reader = thread::spawn(move || {
            let mut output = Vec::new();
            if let Some(stdout) = stdout {
                let _ = stdout.take(LONGEST_OUTPUT).read_to_end(&mut output);
            }
            String::from_utf8_lossy(&output).into_owned()
        });
        let ended = self.wait_for(&mut child);
        if ended.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = writer.join();
        let output = reader.join().unwrap_or_default();
        ended.map(|()| output)
    }

    fn wait_for(&self, child: &mut Child) -> Result<(), String> {
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    return match status.code() {
                        Some(0) => Ok(()),
                        Some(NOT_RUNNABLE | NOT_FOUND) => Err("it is not installed".to_owned()),
                        _ => Err(status.to_string()),
                    };
                }
                Ok(None) if STOPPING.load(Ordering::SeqCst) => {
                    return Err("Pigoune is closing".to_owned());
                }
                Ok(None) if started.elapsed() >= self.timeout => {
                    return Err(format!("it took longer than {:?}", self.timeout));
                }
                Ok(None) => thread::sleep(WAIT_STEP),
                Err(error) => return Err(error.to_string()),
            }
        }
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new("nice");
        command
            .arg("-n")
            .arg(LOWEST_PRIORITY)
            .arg(&self.program)
            .args(arguments)
            .env("OMP_THREAD_LIMIT", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(folder) = &self.data_folder {
            command.env("TESSDATA_PREFIX", folder);
        }
        command
    }
}

#[must_use]
pub fn tesseract_language(locale: &str) -> Option<&'static str> {
    let language = locale
        .split(['_', '-', '.', '@'])
        .next()
        .unwrap_or_default();
    match language {
        "en" => Some("eng"),
        "fr" => Some("fra"),
        "de" => Some("deu"),
        "es" => Some("spa"),
        "it" => Some("ita"),
        "nl" => Some("nld"),
        "pl" => Some("pol"),
        "pt" => Some("por"),
        _ => None,
    }
}

#[must_use]
pub fn recipe(engine_version: &str, languages: &[&str]) -> String {
    let mut sorted = languages.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    format!(
        "tesseract-{engine_version}|{}|{READING_METHOD}",
        sorted.join("+")
    )
}

fn lines_from_tsv(tsv: &str, lowest_confidence: f32) -> Vec<Vec<String>> {
    let mut lines: Vec<Vec<String>> = Vec::new();
    let mut current = Vec::new();
    for row in tsv.lines() {
        let columns: Vec<&str> = row.splitn(COLUMNS, '\t').collect();
        if columns.len() < COLUMNS || columns[0] != WORD_LEVEL {
            continue;
        }
        let confident = columns[CONFIDENCE_COLUMN]
            .parse::<f32>()
            .is_ok_and(|confidence| confidence >= lowest_confidence);
        let word = columns[TEXT_COLUMN].trim();
        if !confident || !word.chars().any(char::is_alphanumeric) {
            continue;
        }
        if lines.is_empty() || current != columns[LINE_COLUMNS] {
            current = columns[LINE_COLUMNS].to_vec();
            lines.push(Vec::new());
        }
        if let Some(line) = lines.last_mut() {
            line.push(word.to_owned());
        }
    }
    lines
}

fn has_a_real_word(lines: &[Vec<String>]) -> bool {
    lines.iter().flatten().any(|word| {
        word.chars()
            .filter(|letter| letter.is_alphanumeric())
            .count()
            >= REAL_WORD_LETTERS
    })
}

fn add_new_words(lines: &mut Vec<Vec<String>>, seen: Vec<Vec<String>>) {
    let known: HashSet<String> = lines
        .iter()
        .flatten()
        .map(|word| comparable(word))
        .collect();
    lines.extend(
        seen.into_iter()
            .filter(|words| words.iter().any(|word| !known.contains(&comparable(word)))),
    );
}

#[cfg(test)]
mod tests {
    use super::{add_new_words, lines_from_tsv, recipe, tesseract_language};

    const HEADER: &str = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext";

    fn word(line: u32, confidence: &str, text: &str) -> String {
        format!("5\t1\t1\t1\t{line}\t1\t10\t10\t50\t20\t{confidence}\t{text}")
    }

    fn line(words: &[&str]) -> Vec<String> {
        words.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn only_confident_words_are_kept_line_by_line() {
        let tsv = [
            HEADER.to_owned(),
            "1\t1\t0\t0\t0\t0\t0\t0\t600\t300\t-1\t".to_owned(),
            word(1, "96.5", "Sortie"),
            word(1, "12.0", "xq"),
            word(1, "70.0", "de"),
            word(1, "95", "|"),
            word(2, "91", "secours"),
            word(3, "-1", "bruit"),
        ]
        .join("\n");

        assert_eq!(
            lines_from_tsv(&tsv, 70.0),
            vec![line(&["Sortie", "de"]), line(&["secours"])]
        );
    }

    #[test]
    fn empty_and_malformed_rows_are_ignored() {
        let tsv = [HEADER.to_owned(), word(1, "90", "  "), "5\t1\t2".to_owned()].join("\n");

        assert!(lines_from_tsv(&tsv, 70.0).is_empty());
        assert!(lines_from_tsv("", 70.0).is_empty());
    }

    #[test]
    fn the_second_reading_only_adds_lines_with_something_new() {
        let mut lines = vec![line(&["Grande", "Fête"])];

        add_new_words(
            &mut lines,
            vec![line(&["GRANDE", "fete"]), line(&["Grande", "brocante"])],
        );

        assert_eq!(
            lines,
            vec![line(&["Grande", "Fête"]), line(&["Grande", "brocante"])]
        );
    }

    #[test]
    fn locales_map_to_engine_languages() {
        assert_eq!(tesseract_language("pt_BR"), Some("por"));
        assert_eq!(tesseract_language("fr_FR.UTF-8"), Some("fra"));
        assert_eq!(tesseract_language("en-US"), Some("eng"));
        assert_eq!(tesseract_language("ja"), None);
    }

    #[test]
    fn the_recipe_ignores_the_order_of_languages() {
        assert_eq!(
            recipe("5.5.6", &["fra", "eng", "fra"]),
            recipe("5.5.6", &["eng", "fra"])
        );
        assert_ne!(recipe("5.5.6", &["eng"]), recipe("5.5.6", &["eng", "fra"]));
    }
}
