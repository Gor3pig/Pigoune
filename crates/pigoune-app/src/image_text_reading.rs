use std::collections::HashSet;
use std::mem;
use std::path::{Path, PathBuf};

use adw::prelude::*;
use adw::subclass::prelude::ObjectSubclassIsExt;
use gtk::{gio, glib};
use pigoune_core::{
    AnnotationRender, AssetFormat, AssetId, AssetView, LONGEST_PAGE_SIDE, Library, OcrEngine,
    OcrError, OcrSetup, RgbaImage,
};

use pigoune_core::annotations::AnnotationDocument;

use crate::library_info_dialog::{AnalysisActions, ImageTextProgress};
use crate::window::{PigouneWindow, readable_original};
use crate::{annotated_files, asset_colors, error_messages, image_check, settings, thumbnails};

const DRAWING_PIXELS: u32 = 1600;
const BATCH: usize = 10;
const WAITING_AT_ONCE: usize = 200;
const ENGINE_PROGRAM: &str = "tesseract";
const FLATPAK_MARKER: &str = "/.flatpak-info";
const FLATPAK_DATA_FOLDER: &str = "/app/share/tessdata";
const FALLBACK_LANGUAGE: &str = "eng";

enum Reading {
    Text(String),
    FileAway,
    ReaderBroken,
}

struct WaitingImage {
    id: AssetId,
    file: Option<PathBuf>,
    pixels: u32,
    annotation: Option<AnnotationRender>,
}

struct ReadImage {
    id: AssetId,
    annotation_key: Option<String>,
    text: String,
}

struct Batch {
    generation: u32,
    recipe: String,
    languages: Vec<&'static str>,
    images: Vec<WaitingImage>,
}

pub fn languages_to_read(chosen: &[String]) -> Vec<&'static str> {
    let mut languages: Vec<&'static str> = chosen
        .iter()
        .filter_map(|code| pigoune_core::tesseract_language(code))
        .collect();
    if languages.is_empty() {
        languages = glib::language_names()
            .iter()
            .find_map(|name| pigoune_core::tesseract_language(name))
            .into_iter()
            .collect();
        languages.push(FALLBACK_LANGUAGE);
    }
    languages.sort_unstable();
    languages.dedup();
    languages
}

pub fn chosen_languages(settings: &gio::Settings) -> Vec<&'static str> {
    let chosen: Vec<String> = settings
        .strv(settings::IMAGE_TEXT_LANGUAGES)
        .iter()
        .map(ToString::to_string)
        .collect();
    languages_to_read(&chosen)
}

fn engine() -> OcrEngine {
    let data_folder = Path::new(FLATPAK_MARKER)
        .exists()
        .then(|| PathBuf::from(FLATPAK_DATA_FOLDER));
    OcrEngine::new(ENGINE_PROGRAM, data_folder)
}

pub async fn reader_setup() -> Option<OcrSetup> {
    gio::spawn_blocking(|| engine().setup())
        .await
        .ok()?
        .ok()
        .filter(|setup| !setup.languages.is_empty())
}

impl WaitingImage {
    fn read_as(&self, text: &str) -> ReadImage {
        let document = self
            .annotation
            .as_ref()
            .and_then(|render| AnnotationDocument::from_json(&render.document).ok());
        let typed = document
            .as_ref()
            .map(AnnotationDocument::visible_typed_texts)
            .unwrap_or_default();
        ReadImage {
            id: self.id,
            annotation_key: annotation_key(self.annotation.as_ref()),
            text: pigoune_core::with_typed_texts(text, &typed),
        }
    }

    async fn file_as_shown(&self, window: &glib::WeakRef<PigouneWindow>) -> Option<PathBuf> {
        let original = self.file.as_ref()?;
        match &self.annotation {
            Some(render) => annotated_files::ensure(render, original, &window.upgrade()?).await,
            None => Some(original.clone()),
        }
    }
}

fn annotation_key(render: Option<&AnnotationRender>) -> Option<String> {
    render.map(|render| render.key.clone())
}

async fn read_one(
    image: &WaitingImage,
    languages: &[&'static str],
    window: &glib::WeakRef<PigouneWindow>,
) -> Reading {
    let Some(file) = image.file_as_shown(window).await else {
        return Reading::FileAway;
    };
    let Some(texture) = thumbnails::render(&file, image.pixels).await else {
        return if image_check::decoder_works().await {
            Reading::Text(String::new())
        } else {
            Reading::ReaderBroken
        };
    };
    let languages = languages.to_vec();
    let outcome = gio::spawn_blocking(move || {
        let width = u32::try_from(texture.width()).ok()?;
        let height = u32::try_from(texture.height()).ok()?;
        let image = RgbaImage::new(width, height, asset_colors::rgba_pixels(&texture))?;
        Some(engine().read_text(&image, &languages))
    })
    .await;
    match outcome {
        Ok(Some(Ok(text))) => Reading::Text(text),
        Ok(Some(Err(OcrError::Unavailable(problem)))) => {
            glib::g_warning!("pigoune", "The text of images is not read: {problem}");
            Reading::ReaderBroken
        }
        _ => Reading::Text(String::new()),
    }
}

async fn read_waiting_images(window: &glib::WeakRef<PigouneWindow>) -> Option<()> {
    let activity = window.upgrade()?.imp().activity.clone();
    let mut away: HashSet<AssetId> = HashSet::new();
    loop {
        let batch = window.upgrade()?.next_batch(&away)?;
        let mut read: Vec<ReadImage> = Vec::with_capacity(BATCH);
        for image in &batch.images {
            if !activity.is_calm() {
                window
                    .upgrade()?
                    .record_image_texts(&batch, &mem::take(&mut read))?;
                activity.wait_for_calm().await;
            }
            if !window.upgrade()?.still_wants(&batch) {
                break;
            }
            match read_one(image, &batch.languages, window).await {
                Reading::Text(text) => read.push(image.read_as(&text)),
                Reading::FileAway => {
                    away.insert(image.id);
                }
                Reading::ReaderBroken => {
                    let window = window.upgrade()?;
                    window.record_image_texts(&batch, &read)?;
                    window.imp().image_text_setup.replace(None);
                    return None;
                }
            }
            if read.len() >= BATCH {
                window
                    .upgrade()?
                    .record_image_texts(&batch, &mem::take(&mut read))?;
            }
        }
        window.upgrade()?.record_image_texts(&batch, &read)?;
    }
}

impl PigouneWindow {
    pub(crate) fn follow_image_text_settings(&self, settings: &gio::Settings) {
        settings.connect_changed(
            Some(settings::READ_IMAGE_TEXT),
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_, _| {
                    window.apply_image_text_setting();
                    window.refresh_after_reading();
                    window.read_image_texts();
                }
            ),
        );
        settings.connect_changed(
            Some(settings::IMAGE_TEXT_LANGUAGES),
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_, _| window.read_image_texts()
            ),
        );
    }

    fn text_settings(&self) -> Option<&gio::Settings> {
        self.imp().settings.get()
    }

    pub(crate) fn image_text_is_wanted(&self) -> bool {
        self.text_settings()
            .is_some_and(|settings| settings.boolean(settings::READ_IMAGE_TEXT))
    }

    pub(crate) fn apply_image_text_setting(&self) {
        let wanted = self.image_text_is_wanted();
        if let Some(library) = self.imp().library.borrow_mut().as_mut() {
            library.set_image_text_search(wanted);
        }
    }

    pub(crate) fn read_image_texts(&self) {
        let imp = self.imp();
        if !self.image_text_is_wanted() {
            return;
        }
        imp.image_text_requested.set(true);
        if imp.reading_image_text.replace(true) {
            return;
        }
        let window = self.downgrade();
        glib::spawn_future_local(async move {
            while window
                .upgrade()
                .is_some_and(|window| window.imp().image_text_requested.replace(false))
            {
                let setup = reader_setup().await;
                if let Some(window) = window.upgrade() {
                    window.imp().image_text_setup.replace(setup);
                }
                read_waiting_images(&window).await;
            }
            if let Some(window) = window.upgrade() {
                window.imp().reading_image_text.set(false);
            }
        });
    }

    fn languages_now(&self) -> Option<(Vec<&'static str>, String)> {
        let setup = self.imp().image_text_setup.borrow();
        let setup = setup.as_ref()?;
        let mut languages = chosen_languages(self.text_settings()?);
        languages.retain(|language| setup.languages.iter().any(|known| known == language));
        if languages.is_empty() {
            return None;
        }
        let recipe = pigoune_core::ocr_recipe(&setup.version, &languages);
        Some((languages, recipe))
    }

    pub(crate) fn image_text_recipe(&self) -> Option<String> {
        self.image_text_is_wanted()
            .then(|| self.languages_now())
            .flatten()
            .map(|(_, recipe)| recipe)
    }

    pub(crate) fn analysis_actions(&self) -> AnalysisActions {
        AnalysisActions {
            backlog: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_default]
                move || window.analysis_backlog()
            )),
            image_text: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or]
                None,
                move || window.image_text_progress()
            )),
            read_text_again: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or]
                Ok(()),
                move || window.read_every_image_text_again()
            )),
        }
    }

    pub(crate) fn image_text_progress(&self) -> Option<ImageTextProgress> {
        if !self.image_text_is_wanted() {
            return None;
        }
        let Some(recipe) = self.image_text_recipe() else {
            return Some(ImageTextProgress::NoReader);
        };
        let library = self.imp().library.borrow();
        let (waiting, total) = library.as_ref()?.count_awaiting_image_text(&recipe).ok()?;
        Some(ImageTextProgress::Read {
            done: total.saturating_sub(waiting),
            total,
        })
    }

    pub(crate) fn read_every_image_text_again(&self) -> Result<(), String> {
        if let Some(library) = self.imp().library.borrow_mut().as_mut() {
            library
                .read_image_texts_again()
                .map_err(|error| error_messages::describe(&error))?;
        }
        self.read_image_texts();
        Ok(())
    }

    fn next_batch(&self, away: &HashSet<AssetId>) -> Option<Batch> {
        if !self.image_text_is_wanted() {
            return None;
        }
        let (languages, recipe) = self.languages_now()?;
        let library = self.imp().library.borrow();
        let library = library.as_ref()?;
        let images: Vec<WaitingImage> = library
            .assets_awaiting_image_text(&recipe, WAITING_AT_ONCE + away.len())
            .ok()?
            .into_iter()
            .filter(|id| !away.contains(id))
            .filter_map(|id| waiting_image(library, id))
            .collect();
        (!images.is_empty()).then(|| Batch {
            generation: self.imp().library_generation.get(),
            recipe,
            languages,
            images,
        })
    }

    fn still_wants(&self, batch: &Batch) -> bool {
        self.is_library_generation(batch.generation)
            && self.image_text_recipe().as_deref() == Some(batch.recipe.as_str())
    }

    fn record_image_texts(&self, batch: &Batch, read: &[ReadImage]) -> Option<()> {
        if read.is_empty() || !self.is_library_generation(batch.generation) {
            return Some(());
        }
        let mut library = self.imp().library.borrow_mut();
        let library_now = library.as_mut()?;
        let current: Vec<(AssetId, String)> = read
            .iter()
            .filter(|image| {
                library_now
                    .annotation_render(image.id)
                    .is_ok_and(|render| annotation_key(render.as_ref()) == image.annotation_key)
            })
            .map(|image| (image.id, image.text.clone()))
            .collect();
        library_now
            .record_image_texts(&batch.recipe, &current)
            .ok()?;
        drop(library);
        if current.iter().any(|(_, text)| !text.is_empty()) {
            self.refresh_after_reading();
        }
        Some(())
    }

    fn refresh_after_reading(&self) {
        let imp = self.imp();
        let searching = !imp.search_query.borrow().trim().is_empty();
        let smart_collections_search = imp
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.smart_collections().ok())
            .is_some_and(|collections| {
                collections
                    .iter()
                    .any(|collection| !collection.filter.text.trim().is_empty())
            });
        if searching || smart_collections_search {
            self.refresh_sidebar();
        }
        if searching || matches!(imp.current_view.get(), AssetView::Smart(_)) {
            self.refresh_grid();
        } else {
            self.show_text_of_selection();
        }
    }
}

fn waiting_image(library: &Library, id: AssetId) -> Option<WaitingImage> {
    let asset = library.asset(id).ok().flatten()?;
    Some(WaitingImage {
        id,
        file: readable_original(library, &asset),
        annotation: library.annotation_render(id).ok()?,
        pixels: match asset.format {
            AssetFormat::Svg | AssetFormat::Svgz => DRAWING_PIXELS,
            _ => LONGEST_PAGE_SIDE,
        },
    })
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
