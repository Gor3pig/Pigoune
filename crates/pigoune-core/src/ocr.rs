use std::io::{Read, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use thiserror::Error;

use crate::ocr_bands::rows_of_letters;
use crate::ocr_lines::{LinePicture, to_tiff};
use crate::ocr_page::{LONGEST_PAGE_SIDE, Page, PreparedPages, prepare, to_index};
use crate::ocr_pieces::pieces;
use crate::ocr_spots::{FoundText, written_out};
use crate::ocr_words::{ReadLine, Word, are_hard_to_read, are_tall, lines_from_tsv};
use crate::raster::RgbaImage;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);
const WAIT_STEP: Duration = Duration::from_millis(10);
const LONGEST_STOP: Duration = Duration::from_secs(2);
const LOWEST_PRIORITY: &str = "19";
const READING_METHOD: u32 = 5;
const WIDEST_WORD_IN_A_PIECE: i64 = 700;

type ReadPage = (PreparedPages, Vec<Vec<Word>>);
const CONFIDENCE: f32 = 70.0;
const POSSIBLE_CONFIDENCE: f32 = 45.0;
const SECOND_LOOK_CONFIDENCE: f32 = 55.0;
const CHECK_CONFIDENCE: f32 = 30.0;
const BLOCKS_OF_TEXT: &str = "3";
const ONE_LINE: &str = "7";
const ENGLISH: &str = "eng";
const CONTROL_PAGE_SIDE: usize = 64;
const NOT_RUNNABLE: i32 = 126;
const NOT_FOUND: i32 = 127;
const KILLED: i32 = 9;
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
        if image.width().max(image.height()) <= LONGEST_PAGE_SIDE {
            let read = self.read_page(image, languages)?;
            return Ok(read.map_or_else(String::new, |(_, lines)| written_out(lines)));
        }
        let mut texts = Vec::new();
        let large = self.words_too_wide_for_a_piece(image, languages)?;
        texts.extend(large.iter().map(|word| word.text.clone()));
        for piece in pieces(image) {
            let Some((pages, mut lines)) = self.read_page(&piece.image, languages)? else {
                continue;
            };
            for line in &mut lines {
                line.retain(|word| {
                    let area = pages.place_in_image(&word.area);
                    let in_the_whole = area.moved(piece.start.0, piece.start.1);
                    area.is_centered_in(&piece.own_part)
                        && !large
                            .iter()
                            .any(|word| in_the_whole.is_centered_in(&word.area))
                });
            }
            lines.retain(|line| !line.is_empty());
            texts.push(written_out(lines));
        }
        texts.retain(|text| !text.is_empty());
        Ok(texts.join("\n"))
    }

    fn words_too_wide_for_a_piece(
        &self,
        image: &RgbaImage,
        languages: &[&str],
    ) -> Result<Vec<Word>, OcrError> {
        if image.height() >= image.width() {
            return Ok(Vec::new());
        }
        let height = u64::from(image.height()) * u64::from(LONGEST_PAGE_SIDE);
        let height = u32::try_from(height / u64::from(image.width())).unwrap_or(1);
        let reduced = image.shrunk_to(LONGEST_PAGE_SIDE, height);
        let Some((pages, lines)) = self.read_page(&reduced, languages)? else {
            return Ok(Vec::new());
        };
        let place = |word: Word| Word {
            area: pages
                .place_in_image(&word.area)
                .resized(to_index(LONGEST_PAGE_SIDE), to_index(image.width())),
            ..word
        };
        Ok(lines
            .into_iter()
            .flatten()
            .map(place)
            .filter(|word| word.area.width() > WIDEST_WORD_IN_A_PIECE)
            .collect())
    }

    fn read_page(
        &self,
        image: &RgbaImage,
        languages: &[&str],
    ) -> Result<Option<ReadPage>, OcrError> {
        let Some(pages) = prepare(image) else {
            return Ok(None);
        };
        let first_look = self.look_at(&pages.whole, languages)?;
        let is_hard_to_read = are_hard_to_read(&first_look, CONFIDENCE);
        let repaired = if is_hard_to_read && pages.is_grainy {
            Some(pages.smooth())
        } else if is_hard_to_read || pages.is_unevenly_lit {
            Some(if are_tall(&first_look) {
                pages.sharp()
            } else {
                pages.evenly_lit()
            })
        } else {
            None
        };
        let mut text = FoundText::default();
        text.add(&first_look, POSSIBLE_CONFIDENCE);
        let mut looks = vec![&pages.whole];
        for page in pages.light_letters.iter().chain(&repaired) {
            looks.push(page);
            if text.has_many_words() {
                continue;
            }
            let seen = self.look_again(page, languages, pages.whole.width)?;
            text.add(&seen, SECOND_LOOK_CONFIDENCE);
        }
        text.forget_unlikely_lines();
        for letters in rows_of_letters(&pages.whole) {
            text.suspect(letters);
        }
        text.join_pieces_of_lines();
        self.check_lines(&looks, languages, &mut text)?;
        Ok(Some((pages, text.into_trusted_lines())))
    }

    fn look_at(&self, page: &Page, languages: &[&str]) -> Result<Vec<ReadLine>, OcrError> {
        let tsv = self.read_picture(page.to_pgm(), languages, BLOCKS_OF_TEXT)?;
        Ok(lines_from_tsv(&tsv))
    }

    fn look_again(
        &self,
        page: &Page,
        languages: &[&str],
        width: usize,
    ) -> Result<Vec<ReadLine>, OcrError> {
        let mut lines = nothing_when_unreadable(self.look_at(page, languages))?;
        for word in lines.iter_mut().flat_map(|line| &mut line.words) {
            word.area = word.area.resized(page.width, width);
        }
        Ok(lines)
    }

    fn check_lines(
        &self,
        looks: &[&Page],
        languages: &[&str],
        text: &mut FoundText,
    ) -> Result<(), OcrError> {
        let pictures: Vec<(usize, LinePicture)> = text
            .lines_to_check()
            .iter()
            .enumerate()
            .filter_map(|(index, line)| {
                let page = looks.get(line.look)?;
                Some((index, LinePicture::of(page, looks[0].width, line)?))
            })
            .collect();
        if pictures.is_empty() {
            return Ok(());
        }
        let pages: Vec<&Page> = pictures.iter().map(|(_, picture)| &picture.page).collect();
        let tsv = self.read_picture(to_tiff(&pages), &with_accents(languages), ONE_LINE);
        let Some(tsv) = nothing_when_unreadable(tsv.map(Some))? else {
            return Ok(());
        };
        let read = lines_from_tsv(&tsv);
        for (index, (line, picture)) in pictures.iter().enumerate() {
            let words: Vec<Word> = read
                .iter()
                .filter(|line| line.page == index + 1)
                .flat_map(|line| &line.words)
                .filter(|word| word.confidence >= CHECK_CONFIDENCE && word.letters() > 0)
                .map(|word| Word {
                    area: picture.place_on_the_page(&word.area),
                    ..word.clone()
                })
                .collect();
            text.check(*line, words);
        }
        Ok(())
    }

    fn read_picture(
        &self,
        picture: Vec<u8>,
        languages: &[&str],
        layout: &str,
    ) -> Result<String, OcrError> {
        let languages = languages.join("+");
        let arguments = ["stdin", "stdout", "-l", &languages, "--psm", layout, "tsv"];
        self.run(&arguments, picture).map_err(|problem| {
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
                        _ if status.signal() == Some(KILLED) => {
                            Err(RunProblem::TooSlow("it was stopped".to_owned()))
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

fn nothing_when_unreadable<T: Default>(outcome: Result<T, OcrError>) -> Result<T, OcrError> {
    match outcome {
        Err(OcrError::Unreadable(_) | OcrError::TooSlow(_)) => Ok(T::default()),
        outcome => outcome,
    }
}

fn with_accents<'a>(languages: &[&'a str]) -> Vec<&'a str> {
    let accented: Vec<&str> = languages
        .iter()
        .copied()
        .filter(|language| *language != ENGLISH)
        .collect();
    if accented.is_empty() {
        languages.to_vec()
    } else {
        accented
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
