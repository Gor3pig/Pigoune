use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use thiserror::Error;

pub const MIN_WORD_CONFIDENCE: f32 = 60.0;
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const WAIT_STEP: Duration = Duration::from_millis(20);
const LOWEST_PRIORITY: &str = "19";
const WORD_LEVEL: &str = "5";
const CONFIDENCE_COLUMN: usize = 10;
const TEXT_COLUMN: usize = 11;
const COLUMNS: usize = 12;
const NOT_RUNNABLE: i32 = 126;
const NOT_FOUND: i32 = 127;
const LONGEST_OUTPUT: u64 = 8 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum OcrError {
    #[error("the text reader could not be started: {0}")]
    Unavailable(#[source] std::io::Error),
    #[error("the text reader took longer than {0:?}")]
    TimedOut(Duration),
    #[error("the text reader stopped with {0}")]
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct OcrEngine {
    program: PathBuf,
    data_folder: Option<PathBuf>,
    timeout: Duration,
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

    pub fn read_text(&self, image: &Path, languages: &[&str]) -> Result<String, OcrError> {
        let output = self.run(image, languages)?;
        Ok(words_from_tsv(&output))
    }

    fn run(&self, image: &Path, languages: &[&str]) -> Result<String, OcrError> {
        let mut child = self
            .command(image, languages)
            .spawn()
            .map_err(OcrError::Unavailable)?;
        let stdout = child.stdout.take();
        let reader = thread::spawn(move || {
            let mut text = String::new();
            if let Some(stdout) = stdout {
                let _ = stdout.take(LONGEST_OUTPUT).read_to_string(&mut text);
            }
            text
        });
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() >= self.timeout => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = reader.join();
                    return Err(OcrError::TimedOut(self.timeout));
                }
                Ok(None) => thread::sleep(WAIT_STEP),
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = reader.join();
                    return Err(OcrError::Unavailable(error));
                }
            }
        };
        let output = reader.join().unwrap_or_default();
        match status.code() {
            Some(0) => Ok(output),
            Some(NOT_RUNNABLE | NOT_FOUND) => Err(OcrError::Unavailable(std::io::Error::other(
                status.to_string(),
            ))),
            _ => Err(OcrError::Failed(status.to_string())),
        }
    }

    fn command(&self, image: &Path, languages: &[&str]) -> Command {
        let mut command = Command::new("nice");
        command
            .arg("-n")
            .arg(LOWEST_PRIORITY)
            .arg(&self.program)
            .arg(image)
            .arg("stdout")
            .arg("-l")
            .arg(languages.join("+"))
            .arg("tsv")
            .env("OMP_THREAD_LIMIT", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(folder) = &self.data_folder {
            command.env("TESSDATA_PREFIX", OsString::from(folder));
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
    format!("tesseract-{engine_version}|{}|1", sorted.join("+"))
}

fn words_from_tsv(tsv: &str) -> String {
    let mut text = String::new();
    for row in tsv.lines() {
        let columns: Vec<&str> = row.splitn(COLUMNS, '\t').collect();
        if columns.len() < COLUMNS || columns[0] != WORD_LEVEL {
            continue;
        }
        let confident = columns[CONFIDENCE_COLUMN]
            .parse::<f32>()
            .is_ok_and(|confidence| confidence >= MIN_WORD_CONFIDENCE);
        let word = columns[TEXT_COLUMN].trim();
        if confident && !word.is_empty() {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(word);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{recipe, tesseract_language, words_from_tsv};

    const HEADER: &str = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext";

    fn word(confidence: &str, text: &str) -> String {
        format!("5\t1\t1\t1\t1\t1\t10\t10\t50\t20\t{confidence}\t{text}")
    }

    #[test]
    fn only_confident_words_are_kept() {
        let tsv = [
            HEADER.to_owned(),
            "1\t1\t0\t0\t0\t0\t0\t0\t600\t300\t-1\t".to_owned(),
            word("96.5", "Sortie"),
            word("12.0", "xq"),
            word("60.0", "secours"),
            word("-1", "bruit"),
        ]
        .join("\n");

        assert_eq!(words_from_tsv(&tsv), "Sortie secours");
    }

    #[test]
    fn empty_and_malformed_rows_are_ignored() {
        let tsv = [HEADER.to_owned(), word("90", "  "), "5\t1\t2".to_owned()].join("\n");

        assert_eq!(words_from_tsv(&tsv), "");
        assert_eq!(words_from_tsv(""), "");
    }

    #[test]
    fn a_word_with_a_tab_inside_its_text_is_not_cut() {
        assert_eq!(words_from_tsv(&word("90", "a\tb")), "a\tb");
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
