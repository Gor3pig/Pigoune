use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use thiserror::Error;

use crate::ocr_page::{Page, prepare};
use crate::ocr_words::{FoundText, words_from_tsv};
use crate::raster::RgbaImage;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const WAIT_STEP: Duration = Duration::from_millis(10);
const LONGEST_STOP: Duration = Duration::from_secs(2);
const LOWEST_PRIORITY: &str = "19";
const READING_METHOD: u32 = 3;
const CONFIDENCE: f32 = 70.0;
const LIGHT_LETTERS_CONFIDENCE: f32 = 80.0;
const SMOOTH_CONFIDENCE: f32 = 75.0;
const SECOND_LOOK_CONFIDENCE: f32 = 80.0;
const BLOCKS_OF_TEXT: &str = "3";
const CONTROL_PAGE_SIDE: usize = 64;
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
    #[error("the text reader took too long: {0}")]
    TooSlow(String),
}

enum RunProblem {
    TooSlow(String),
    Failed(String),
}

impl RunProblem {
    fn into_message(self) -> String {
        match self {
            Self::TooSlow(message) | Self::Failed(message) => message,
        }
    }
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
            .map_err(|problem| OcrError::Unavailable(problem.into_message()))?;
        let languages = self
            .run(&["--list-langs"], Vec::new())
            .map_err(|problem| OcrError::Unavailable(problem.into_message()))?;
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
        let first_look = words_from_tsv(&self.read_page(&pages.whole, languages)?);
        let mut text = FoundText::default();
        text.add(&first_look, CONFIDENCE);
        if let Some(letters) = &pages.light_letters {
            self.look_again(letters, languages, &mut text, LIGHT_LETTERS_CONFIDENCE)?;
        }
        let is_hard_to_read = first_look.are_hard_to_read(CONFIDENCE);
        let second_look = if is_hard_to_read && pages.is_grainy {
            Some((pages.smooth(), SMOOTH_CONFIDENCE))
        } else if is_hard_to_read || pages.is_unevenly_lit {
            let page = if first_look.are_tall() {
                pages.sharp()
            } else {
                pages.evenly_lit()
            };
            Some((page, SECOND_LOOK_CONFIDENCE))
        } else {
            None
        };
        if let Some((page, confidence)) = second_look {
            self.look_again(&page, languages, &mut text, confidence)?;
        }
        Ok(text.into_trusted_text())
    }

    fn look_again(
        &self,
        page: &Page,
        languages: &[&str],
        text: &mut FoundText,
        confidence: f32,
    ) -> Result<(), OcrError> {
        match self.read_page(page, languages) {
            Ok(tsv) => text.add(&words_from_tsv(&tsv), confidence),
            Err(OcrError::Unavailable(problem)) => return Err(OcrError::Unavailable(problem)),
            Err(OcrError::Unreadable(_) | OcrError::TooSlow(_)) => {}
        }
        Ok(())
    }

    fn read_page(&self, page: &Page, languages: &[&str]) -> Result<String, OcrError> {
        let languages = languages.join("+");
        let arguments = [
            "stdin",
            "stdout",
            "-l",
            &languages,
            "--psm",
            BLOCKS_OF_TEXT,
            "tsv",
        ];
        self.run(&arguments, page.to_pgm()).map_err(|problem| {
            let control = Page::blank(CONTROL_PAGE_SIDE, CONTROL_PAGE_SIDE);
            match self.run(&arguments, control.to_pgm()) {
                Ok(_) => match problem {
                    RunProblem::TooSlow(message) => OcrError::TooSlow(message),
                    RunProblem::Failed(message) => OcrError::Unreadable(message),
                },
                Err(problem) => OcrError::Unavailable(problem.into_message()),
            }
        })
    }

    fn run(&self, arguments: &[&str], input: Vec<u8>) -> Result<String, RunProblem> {
        if STOPPING.load(Ordering::SeqCst) {
            return Err(RunProblem::Failed("Pigoune is closing".to_owned()));
        }
        let _running = Running::start();
        let mut child = self
            .command(arguments)
            .spawn()
            .map_err(|error| RunProblem::Failed(error.to_string()))?;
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

    fn wait_for(&self, child: &mut Child) -> Result<(), RunProblem> {
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    return match status.code() {
                        Some(0) => Ok(()),
                        Some(NOT_RUNNABLE | NOT_FOUND) => {
                            Err(RunProblem::Failed("it is not installed".to_owned()))
                        }
                        _ => Err(RunProblem::Failed(status.to_string())),
                    };
                }
                Ok(None) if STOPPING.load(Ordering::SeqCst) => {
                    return Err(RunProblem::Failed("Pigoune is closing".to_owned()));
                }
                Ok(None) if started.elapsed() >= self.timeout => {
                    return Err(RunProblem::TooSlow(format!(
                        "it took longer than {:?}",
                        self.timeout
                    )));
                }
                Ok(None) => thread::sleep(WAIT_STEP),
                Err(error) => return Err(RunProblem::Failed(error.to_string())),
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

#[cfg(test)]
mod tests {
    use super::{recipe, tesseract_language};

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
