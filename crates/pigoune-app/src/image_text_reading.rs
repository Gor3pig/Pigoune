use std::mem;
use std::path::{Path, PathBuf};

use adw::prelude::*;
use adw::subclass::prelude::ObjectSubclassIsExt;
use gtk::{gio, glib};
use pigoune_core::{AssetId, Library, OcrEngine, OcrError};

use crate::settings;
use crate::thumbnails;
use crate::window::{PigouneWindow, readable_original};

const READING_PIXELS: u32 = 1600;
const BATCH: usize = 10;
const ENGINE_PROGRAM: &str = "tesseract";
const ENGINE_VERSION: &str = "5.5.6";
const FLATPAK_MARKER: &str = "/.flatpak-info";
const FLATPAK_DATA_FOLDER: &str = "/app/share/tessdata";
const SCRATCH_FILE: &str = "pigoune-reading.png";
const FALLBACK_LANGUAGE: &str = "eng";

enum Reading {
    Text(String),
    Nothing,
    EngineMissing,
}

pub fn languages_to_read(chosen: &[String]) -> Vec<&'static str> {
    let mut languages: Vec<&'static str> = chosen
        .iter()
        .filter_map(|code| pigoune_core::tesseract_language(code))
        .collect();
    if languages.is_empty() {
        languages = glib::language_names()
            .iter()
            .filter_map(|name| pigoune_core::tesseract_language(name))
            .take(1)
            .collect();
        languages.push(FALLBACK_LANGUAGE);
    }
    languages.sort_unstable();
    languages.dedup();
    languages
}

fn engine() -> OcrEngine {
    let data_folder = Path::new(FLATPAK_MARKER)
        .exists()
        .then(|| PathBuf::from(FLATPAK_DATA_FOLDER));
    OcrEngine::new(ENGINE_PROGRAM, data_folder)
}

async fn read_one(
    engine: &OcrEngine,
    languages: &[&'static str],
    file: &Path,
    scratch: &Path,
) -> Reading {
    let Some(texture) = thumbnails::render(file, READING_PIXELS).await else {
        return Reading::Nothing;
    };
    let engine = engine.clone();
    let languages = languages.to_vec();
    let scratch = scratch.to_path_buf();
    let outcome = gio::spawn_blocking(move || {
        std::fs::write(&scratch, texture.save_to_png_bytes()).ok()?;
        Some(engine.read_text(&scratch, &languages))
    })
    .await;
    match outcome {
        Ok(Some(Ok(text))) => Reading::Text(text),
        Ok(Some(Err(OcrError::Unavailable(_)))) => Reading::EngineMissing,
        _ => Reading::Nothing,
    }
}

impl PigouneWindow {
    pub(crate) fn follow_image_text_setting(&self) {
        let window = self.clone();
        self.imp()
            .settings
            .get()
            .expect("settings are set at construction")
            .connect_changed(Some(settings::READ_IMAGE_TEXT), move |_, _| {
                window.apply_image_text_setting();
                window.refresh_assets();
                window.read_image_texts();
            });
        let window = self.clone();
        self.imp()
            .settings
            .get()
            .expect("settings are set at construction")
            .connect_changed(Some(settings::IMAGE_TEXT_LANGUAGES), move |_, _| {
                window.read_image_texts();
            });
    }

    pub(crate) fn apply_image_text_setting(&self) {
        let enabled = self
            .imp()
            .settings
            .get()
            .is_some_and(|settings| settings.boolean(settings::READ_IMAGE_TEXT));
        if let Some(library) = self.imp().library.borrow_mut().as_mut() {
            library.set_image_text_search(enabled);
        }
    }

    pub(crate) fn read_image_texts(&self) {
        let imp = self.imp();
        let enabled = imp
            .settings
            .get()
            .is_some_and(|settings| settings.boolean(settings::READ_IMAGE_TEXT));
        if !enabled || imp.reading_image_text.replace(true) {
            return;
        }
        let window = self.clone();
        glib::spawn_future_local(async move {
            while window.read_pending_image_texts().await {}
            window.imp().reading_image_text.set(false);
        });
    }

    pub(crate) fn image_text_is_wanted(&self) -> bool {
        self.imp()
            .settings
            .get()
            .is_some_and(|settings| settings.boolean(settings::READ_IMAGE_TEXT))
    }

    fn chosen_languages(&self) -> Vec<&'static str> {
        let chosen: Vec<String> = self
            .imp()
            .settings
            .get()
            .map(|settings| settings.strv(settings::IMAGE_TEXT_LANGUAGES))
            .unwrap_or_default()
            .iter()
            .map(ToString::to_string)
            .collect();
        languages_to_read(&chosen)
    }

    pub(crate) fn image_text_recipe(&self) -> String {
        pigoune_core::ocr_recipe(ENGINE_VERSION, &self.chosen_languages())
    }

    async fn read_pending_image_texts(&self) -> bool {
        let generation = self.imp().library_generation.get();
        let languages = self.chosen_languages();
        let recipe = pigoune_core::ocr_recipe(ENGINE_VERSION, &languages);
        let engine = engine();
        let scratch = glib::tmp_dir().join(SCRATCH_FILE);
        'batches: while let Some(pending) = self.files_awaiting_text(&recipe)
            && !pending.is_empty()
        {
            let mut read: Vec<(AssetId, String)> = Vec::with_capacity(BATCH);
            for (id, file) in pending {
                if !self.image_text_is_wanted() || !self.wait_for_calm_in(generation).await {
                    self.record_image_texts(generation, &recipe, &read);
                    break 'batches;
                }
                if self.chosen_languages() != languages {
                    self.record_image_texts(generation, &recipe, &read);
                    return true;
                }
                let reading = match file {
                    Some(file) => read_one(&engine, &languages, &file, &scratch).await,
                    None => Reading::Nothing,
                };
                match reading {
                    Reading::Text(text) => read.push((id, text)),
                    Reading::Nothing => read.push((id, String::new())),
                    Reading::EngineMissing => {
                        self.record_image_texts(generation, &recipe, &read);
                        break 'batches;
                    }
                }
                if read.len() >= BATCH
                    && !self.record_image_texts(generation, &recipe, &mem::take(&mut read))
                {
                    break 'batches;
                }
            }
            if !self.record_image_texts(generation, &recipe, &read) {
                break;
            }
        }
        let _ = std::fs::remove_file(&scratch);
        false
    }

    fn files_awaiting_text(&self, recipe: &str) -> Option<Vec<(AssetId, Option<PathBuf>)>> {
        let library = self.imp().library.borrow();
        let library = library.as_ref()?;
        let ids = library.assets_awaiting_image_text(recipe, BATCH * 2).ok()?;
        Some(
            ids.into_iter()
                .map(|id| (id, original_file(library, id)))
                .collect(),
        )
    }

    fn record_image_texts(
        &self,
        generation: u32,
        recipe: &str,
        read: &[(AssetId, String)],
    ) -> bool {
        if read.is_empty() {
            return self.is_library_generation(generation);
        }
        if !self.is_library_generation(generation) {
            return false;
        }
        let recorded = self
            .imp()
            .library
            .borrow_mut()
            .as_mut()
            .map(|library| library.record_image_texts(recipe, read));
        matches!(recorded, Some(Ok(())))
    }
}

fn original_file(library: &Library, id: AssetId) -> Option<PathBuf> {
    let asset = library.asset(id).ok().flatten()?;
    readable_original(library, &asset)
}

#[cfg(test)]
mod tests {
    use super::languages_to_read;

    fn codes(codes: &[&str]) -> Vec<String> {
        codes.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn chosen_languages_become_sorted_engine_languages_without_duplicates() {
        assert_eq!(
            languages_to_read(&codes(&["fr", "en", "pt_BR", "fr"])),
            vec!["eng", "fra", "por"]
        );
    }

    #[test]
    fn unknown_chosen_languages_fall_back_to_the_interface_and_english() {
        let languages = languages_to_read(&codes(&["ja"]));

        assert!(languages.contains(&"eng"));
    }
}
