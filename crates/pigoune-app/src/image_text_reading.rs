use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use adw::prelude::*;
use adw::subclass::prelude::ObjectSubclassIsExt;
use gtk::{gio, glib};
use pigoune_core::{
    AnnotationRender, Asset, AssetFormat, AssetId, AssetView, LONGEST_PAGE_SIDE, OcrEngine,
    OcrError, OcrSetup, OriginalFile, RgbaImage,
};

use pigoune_core::annotations::AnnotationDocument;

use crate::analysis_pace::{LONGEST_UNRECORDED, Work};
use crate::library_info_dialog::{AnalysisActions, ImageTextProgress};
use crate::window::PigouneWindow;
use crate::{annotated_files, asset_colors, error_messages, image_check, settings, thumbnails};

const DRAWING_PIXELS: u32 = 1600;
const LONGEST_IMAGE_READ: u64 = 30_000;
const MOST_PIXELS_READ: u64 = 48_000_000;
const BATCH: usize = 10;
const WAITING_AT_ONCE: usize = 200;
const ENGINE_PROGRAM: &str = "tesseract";
const FLATPAK_MARKER: &str = "/.flatpak-info";
const FLATPAK_DATA_FOLDER: &str = "/app/share/tessdata";
const ENGLISH: &str = "eng";
const TIME_TO_CHANGE_ONES_MIND: Duration = Duration::from_secs(10);
const BEFORE_TRYING_AGAIN: Duration = Duration::from_secs(2);
const AFTER_A_BREAKDOWN: Duration = Duration::from_secs(20);

enum Reading {
    Text(String),
    Failed,
    FileAway,
    PutOff,
    ReaderBroken,
}

struct WaitingImage {
    id: AssetId,
    file: Option<PathBuf>,
    pixels: u32,
    annotation: Option<AnnotationRender>,
    size: (u32, u32),
    work: Work,
}

#[derive(Debug)]
struct ReadImage {
    id: AssetId,
    annotation_key: Option<String>,
    text: String,
}

#[derive(Debug, Default)]
pub struct ReadTexts {
    recipe: String,
    since: Option<Instant>,
    images: Vec<ReadImage>,
}

impl ReadTexts {
    fn are_to_be_recorded(&self) -> bool {
        self.images.len() >= BATCH
            || self
                .since
                .is_some_and(|since| since.elapsed() >= LONGEST_UNRECORDED)
    }

    pub fn forget_one(&mut self, id: AssetId) {
        self.images.retain(|image| image.id != id);
    }
}

struct Batch {
    generation: u32,
    recipe: String,
    languages: Vec<&'static str>,
    images: Vec<WaitingImage>,
}

fn interface_language() -> Option<&'static str> {
    glib::language_names()
        .iter()
        .find_map(|name| pigoune_core::tesseract_language(name))
}

fn languages_to_read(chosen: &[String], interface: Option<&'static str>) -> Vec<&'static str> {
    let mut languages: Vec<&'static str> = chosen
        .iter()
        .filter_map(|code| pigoune_core::tesseract_language(code))
        .collect();
    if languages.is_empty() {
        languages = interface.into_iter().chain([ENGLISH]).collect();
    }
    languages.sort_unstable_by_key(|language| {
        (
            *language == ENGLISH,
            Some(*language) != interface,
            *language,
        )
    });
    languages.dedup();
    languages
}

pub fn chosen_languages(settings: &gio::Settings) -> Vec<&'static str> {
    let chosen: Vec<String> = settings
        .strv(settings::IMAGE_TEXT_LANGUAGES)
        .iter()
        .map(ToString::to_string)
        .collect();
    languages_to_read(&chosen, interface_language())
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
    async fn read_as(&self, text: String) -> ReadImage {
        let annotations = self
            .annotation
            .as_ref()
            .map(|render| render.document.clone());
        let (width, height) = self.size;
        let text = gio::spawn_blocking(move || {
            let document = annotations
                .and_then(|annotations| AnnotationDocument::from_json(&annotations).ok());
            match &document {
                Some(document) => pigoune_core::with_typed_texts(
                    &text,
                    &document.visible_typed_texts(width, height),
                ),
                None => text,
            }
        })
        .await
        .unwrap_or_default();
        ReadImage {
            id: self.id,
            annotation_key: annotation_key(self.annotation.as_ref()),
            text,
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
        return if !file.is_file() || thumbnails::pages_are_out_of_reach(&file).await {
            Reading::FileAway
        } else if image_check::decoder_works().await {
            Reading::PutOff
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
        Ok(Some(Err(OcrError::TooSlow(_)))) => Reading::PutOff,
        Ok(Some(Err(OcrError::Unavailable(problem)))) => {
            glib::g_warning!("pigoune", "The text of images is not read: {problem}");
            Reading::ReaderBroken
        }
        Ok(None) => Reading::Text(String::new()),
        Ok(Some(Err(OcrError::Unreadable(_)))) | Err(_) => Reading::Failed,
    }
}

async fn read_with_a_second_chance(
    image: &WaitingImage,
    languages: &[&'static str],
    window: &glib::WeakRef<PigouneWindow>,
) -> Reading {
    let reading = read_one(image, languages, window).await;
    if !matches!(reading, Reading::Failed) {
        return reading;
    }
    glib::timeout_future(BEFORE_TRYING_AGAIN).await;
    read_one(image, languages, window).await
}

async fn read_waiting_images(window: &glib::WeakRef<PigouneWindow>) -> Option<()> {
    let activity = window.upgrade()?.imp().activity.clone();
    let mut away: HashSet<AssetId> = window.upgrade()?.imp().slow_image_texts.borrow().clone();
    window.upgrade()?.count_out_of_reach(away.len());
    loop {
        activity.wait_for_a_lull().await;
        window.upgrade()?.record_read_texts()?;
        let batch = window.upgrade()?.next_batch(&away).await?;
        for image in &batch.images {
            if window.upgrade()?.has_texts_to_record() {
                activity.wait_for_a_lull().await;
                window.upgrade()?.record_read_texts()?;
            }
            let _turn = activity.wait_for_turn(image.work).await;
            if !window.upgrade()?.still_wants(&batch) {
                break;
            }
            match read_with_a_second_chance(image, &batch.languages, window).await {
                Reading::Text(text) => {
                    let read = image.read_as(text).await;
                    window.upgrade()?.keep_read_text(&batch, read);
                }
                Reading::Failed => {
                    let read = image.read_as(String::new()).await;
                    window.upgrade()?.keep_read_text(&batch, read);
                }
                reading @ (Reading::FileAway | Reading::PutOff) => {
                    if matches!(reading, Reading::PutOff) {
                        let window = window.upgrade()?;
                        window.imp().slow_image_texts.borrow_mut().insert(image.id);
                    }
                    away.insert(image.id);
                    window.upgrade()?.count_out_of_reach(away.len());
                }
                Reading::ReaderBroken => {
                    let window = window.upgrade()?;
                    window.record_read_texts()?;
                    window.imp().image_text_setup.replace(None);
                    window.read_again_after_a_breakdown();
                    return None;
                }
            }
        }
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
                move |_, _| {
                    window.forget_unread_images();
                    window.read_image_texts();
                }
            ),
        );
    }

    pub(crate) fn follow_power_saver(&self) {
        let monitor = gio::PowerProfileMonitor::get_default();
        self.save_power(monitor.is_power_saver_enabled());
        monitor.connect_power_saver_enabled_notify(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |monitor| window.save_power(monitor.is_power_saver_enabled())
        ));
        let _ = self.imp().power_monitor.set(monitor);
    }

    pub(crate) fn save_power(&self, is_saving: bool) {
        if self.imp().is_saving_power.replace(is_saving) == is_saving {
            return;
        }
        if !is_saving {
            self.read_image_texts();
        }
        self.refresh_a_search_without_results();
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
        self.erase_unwanted_image_texts_later();
    }

    fn erase_unwanted_image_texts_later(&self) {
        let imp = self.imp();
        let uses = imp.image_text_setting_uses.get().wrapping_add(1);
        imp.image_text_setting_uses.set(uses);
        if !self.has_unwanted_image_texts() {
            return;
        }
        let activity = imp.activity.clone();
        let window = self.downgrade();
        glib::spawn_future_local(async move {
            glib::timeout_future(TIME_TO_CHANGE_ONES_MIND).await;
            activity.wait_for_calm().await;
            if let Some(window) = window.upgrade()
                && window.imp().image_text_setting_uses.get() == uses
            {
                window.erase_unwanted_image_texts();
            }
        });
    }

    fn has_unwanted_image_texts(&self) -> bool {
        !self.image_text_is_wanted()
            && self
                .imp()
                .library
                .borrow()
                .as_ref()
                .is_some_and(|library| library.has_image_texts().unwrap_or(false))
    }

    fn erase_unwanted_image_texts(&self) {
        if !self.has_unwanted_image_texts() {
            return;
        }
        if let Some(library) = self.imp().library.borrow_mut().as_mut()
            && let Err(error) = library.erase_image_texts()
        {
            glib::g_warning!("pigoune", "The text of images is not erased: {error}");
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
        self.follow_analysis();
        let window = self.downgrade();
        glib::spawn_future_local(async move {
            while window
                .upgrade()
                .is_some_and(|window| window.imp().image_text_requested.replace(false))
            {
                let setup = reader_setup().await;
                if let Some(window) = window.upgrade() {
                    let is_ready = setup.is_some();
                    window.remember_reader(setup);
                    if !is_ready {
                        window.read_again_after_a_breakdown();
                    }
                }
                read_waiting_images(&window).await;
            }
            if let Some(window) = window.upgrade() {
                window.imp().reading_image_text.set(false);
                window.show_late_results();
                window.hide_a_finished_analysis();
                window.refresh_a_search_without_results();
            }
        });
    }

    fn read_again_after_a_breakdown(&self) {
        if self.imp().image_text_broke_down.replace(true) {
            return;
        }
        glib::timeout_add_local_once(
            AFTER_A_BREAKDOWN,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move || window.read_image_texts()
            ),
        );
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

    fn remember_reader(&self, setup: Option<OcrSetup>) {
        self.imp().image_text_setup.replace(setup);
        self.imp().image_text_reader_checked.set(true);
    }

    pub(crate) fn knows_what_to_read(&self) -> bool {
        !self.image_text_is_wanted() || self.imp().image_text_reader_checked.get()
    }

    pub(crate) fn check_reader(&self) {
        if self.image_text_is_wanted() {
            self.check_reader_for_search();
        }
    }

    pub(crate) fn check_reader_for_search(&self) {
        let imp = self.imp();
        if imp.image_text_reader_checked.get() || imp.checking_image_text_reader.replace(true) {
            return;
        }
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = window)]
            self,
            async move {
                let setup = reader_setup().await;
                window.imp().checking_image_text_reader.set(false);
                if !window.imp().image_text_reader_checked.get() {
                    window.remember_reader(setup);
                    window.refresh_a_search_without_results();
                }
            }
        ));
    }

    fn refresh_a_search_without_results(&self) {
        let imp = self.imp();
        if imp.asset_grid.is_empty() && !imp.search_query.borrow().trim().is_empty() {
            self.refresh_grid_after_analysis();
        }
    }

    pub(crate) fn forget_unread_images(&self) {
        self.imp().slow_image_texts.borrow_mut().clear();
        self.imp().images_not_drawn.borrow_mut().clear();
        self.count_out_of_reach(0);
    }

    fn count_out_of_reach(&self, count: usize) {
        self.imp()
            .image_texts_out_of_reach
            .set(u64::try_from(count).unwrap_or(u64::MAX));
    }

    pub(crate) fn without_images_out_of_reach(&self, (waiting, total): (u64, u64)) -> (u64, u64) {
        let not_drawn = self.imp().images_not_drawn.borrow().len();
        let not_drawn = u64::try_from(not_drawn).unwrap_or(u64::MAX);
        let out_of_reach = not_drawn.max(self.imp().image_texts_out_of_reach.get());
        (waiting.saturating_sub(out_of_reach), total)
    }

    pub(crate) fn analysis_actions(&self) -> AnalysisActions {
        self.check_reader();
        AnalysisActions {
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
            return Some(if self.imp().image_text_reader_checked.get() {
                ImageTextProgress::NoReader
            } else {
                ImageTextProgress::Checking
            });
        };
        let library = self.imp().library.borrow();
        let (waiting, total) = library.as_ref()?.count_awaiting_image_text(&recipe).ok()?;
        Some(ImageTextProgress::Read {
            done: total.saturating_sub(waiting),
            total,
            is_paused: waiting > 0 && self.imp().is_saving_power.get(),
        })
    }

    pub(crate) fn read_every_image_text_again(&self) -> Result<(), String> {
        self.forget_unread_images();
        if let Some(library) = self.imp().library.borrow_mut().as_mut() {
            library
                .read_image_texts_again()
                .map_err(|error| error_messages::describe(&error))?;
        }
        self.read_image_texts();
        self.follow_analysis();
        self.show_analysis_in_library_info();
        Ok(())
    }

    async fn next_batch(&self, away: &HashSet<AssetId>) -> Option<Batch> {
        let (mut batch, originals) = self.waiting_batch(away)?;
        let readable = gio::spawn_blocking(move || readable_among(&originals))
            .await
            .ok()?;
        for image in &mut batch.images {
            image.file = readable.get(&image.id).cloned();
        }
        Some(batch)
    }

    fn waiting_batch(&self, away: &HashSet<AssetId>) -> Option<(Batch, Vec<OriginalFile>)> {
        if !self.image_text_is_wanted() || self.imp().is_saving_power.get() {
            return None;
        }
        let (languages, recipe) = self.languages_now()?;
        let library = self.imp().library.borrow();
        let library = library.as_ref()?;
        let mut waiting = library
            .assets_awaiting_image_text(&recipe, WAITING_AT_ONCE + away.len())
            .ok()?;
        waiting.retain(|id| !away.contains(id));
        let assets = library.assets_among(&waiting).ok()?;
        let mut annotations = library.annotation_renders_among(&waiting).ok()?;
        let found = || waiting.iter().filter_map(|id| assets.get(id));
        let originals = found()
            .filter_map(|asset| library.original_of(asset).ok())
            .collect();
        let mut images: Vec<WaitingImage> = found()
            .map(|asset| waiting_image(asset, annotations.remove(&asset.id)))
            .collect();
        images.sort_by_key(|image| image.work == Work::Heavy);
        (!images.is_empty()).then(|| {
            let batch = Batch {
                generation: self.imp().library_generation.get(),
                recipe,
                languages,
                images,
            };
            (batch, originals)
        })
    }

    fn still_wants(&self, batch: &Batch) -> bool {
        self.is_library_generation(batch.generation)
            && !self.imp().is_saving_power.get()
            && self.image_text_recipe().as_deref() == Some(batch.recipe.as_str())
    }

    fn keep_read_text(&self, batch: &Batch, read: ReadImage) {
        if !self.is_library_generation(batch.generation) {
            return;
        }
        let mut finished = self.imp().finished.texts.borrow_mut();
        finished.recipe.clone_from(&batch.recipe);
        finished.since.get_or_insert_with(Instant::now);
        finished.images.push(read);
    }

    fn has_texts_to_record(&self) -> bool {
        self.imp().finished.texts.borrow().are_to_be_recorded()
    }

    #[cfg(test)]
    pub(crate) fn count_finished_texts(&self) -> usize {
        self.imp().finished.texts.borrow().images.len()
    }

    pub(crate) fn store_finished_texts(&self) -> Option<Vec<(AssetId, String)>> {
        let mut library = self.imp().library.borrow_mut();
        let library = library.as_mut()?;
        let finished = self.imp().finished.texts.take();
        if finished.images.is_empty() || !self.image_text_is_wanted() {
            return Some(Vec::new());
        }
        let current: Vec<(AssetId, String)> = finished
            .images
            .into_iter()
            .filter(|image| {
                library
                    .annotation_render(image.id)
                    .is_ok_and(|render| annotation_key(render.as_ref()) == image.annotation_key)
            })
            .map(|image| (image.id, image.text))
            .collect();
        library
            .record_image_texts(&finished.recipe, &current)
            .ok()?;
        Some(current)
    }

    fn record_read_texts(&self) -> Option<()> {
        if self.imp().finished.texts.borrow().images.is_empty() {
            return Some(());
        }
        let recorded = self.store_finished_texts()?;
        self.imp().image_text_broke_down.set(false);
        if recorded.iter().any(|(_, text)| !text.is_empty()) {
            self.imp().texts_to_show.set(true);
            self.show_new_results();
        } else {
            self.refresh_a_search_without_results();
        }
        Some(())
    }

    pub(crate) fn refresh_after_reading(&self) {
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
            self.refresh_grid_after_analysis();
        }
        self.show_text_of_selection();
    }
}

fn known_size(asset: &Asset) -> (u32, u32) {
    match asset.format {
        AssetFormat::Svg | AssetFormat::Svgz => (u32::MAX, u32::MAX),
        _ => asset
            .dimensions
            .map_or((u32::MAX, u32::MAX), |size| (size.width(), size.height())),
    }
}

fn readable_among(originals: &[OriginalFile]) -> HashMap<AssetId, PathBuf> {
    originals
        .iter()
        .filter(|original| original.check().is_ok())
        .map(|original| (original.id(), original.path().to_path_buf()))
        .collect()
}

fn waiting_image(asset: &Asset, annotation: Option<AnnotationRender>) -> WaitingImage {
    let usual = match asset.format {
        AssetFormat::Svg | AssetFormat::Svgz => DRAWING_PIXELS,
        _ => LONGEST_PAGE_SIDE,
    };
    WaitingImage {
        id: asset.id,
        file: None,
        size: known_size(asset),
        work: Work::of(asset),
        pixels: shown_shapes(asset, annotation.as_ref()).map_or(usual, |(capture, whole)| {
            pixels_to_read_inside(usual, capture, whole)
        }),
        annotation,
    }
}

fn shown_shapes(
    asset: &Asset,
    annotation: Option<&AnnotationRender>,
) -> Option<((u32, u32), (u32, u32))> {
    let natural = asset.dimensions.map(|size| (size.width(), size.height()));
    let Some(document) =
        annotation.and_then(|render| AnnotationDocument::from_json(&render.document).ok())
    else {
        return natural.map(|natural| (natural, natural));
    };
    let crop = document.crop.map(|crop| (crop.width, crop.height));
    let natural = natural.or(crop)?;
    Some((crop.unwrap_or(natural), document.final_size(natural)))
}

fn pixels_to_read_inside(usual: u32, capture: (u32, u32), whole: (u32, u32)) -> u32 {
    let plain = pixels_to_read(usual, whole);
    let longest = |(width, height): (u32, u32)| u64::from(width.max(height).max(1));
    let shortest = |(width, height): (u32, u32)| u64::from(width.min(height).max(1));
    if capture == whole || longest(capture) <= shortest(capture) * 2 {
        return plain;
    }
    let alone = u64::from(pixels_to_read(usual, capture)).min(longest(capture));
    let wanted = alone * longest(whole) / longest(capture);
    let affordable = (MOST_PIXELS_READ * longest(whole) / shortest(whole)).isqrt();
    let enough = wanted.min(affordable).min(LONGEST_IMAGE_READ);
    u32::try_from(enough).unwrap_or(plain).max(plain)
}

fn pixels_to_read(usual: u32, (width, height): (u32, u32)) -> u32 {
    let longest = u64::from(width.max(height));
    let twice_the_shortest = u64::from(width.min(height).max(1)) * 2;
    if longest <= twice_the_shortest {
        return usual;
    }
    let pixels = u64::from(usual) * longest / twice_the_shortest;
    u32::try_from(pixels.min(LONGEST_IMAGE_READ)).unwrap_or(usual)
}

#[cfg(test)]
mod tests {
    use super::{
        DRAWING_PIXELS, LONGEST_PAGE_SIDE, languages_to_read, pixels_to_read, pixels_to_read_inside,
    };

    #[test]
    fn only_a_long_image_is_read_at_a_larger_size() {
        for size in [(1920, 1080), (1080, 2160), (6000, 4000), (1, 1)] {
            assert_eq!(pixels_to_read(LONGEST_PAGE_SIDE, size), LONGEST_PAGE_SIDE);
        }
        assert_eq!(pixels_to_read(LONGEST_PAGE_SIDE, (1920, 9600)), 8000);
        assert_eq!(pixels_to_read(LONGEST_PAGE_SIDE, (12_000, 300)), 30_000);
        assert_eq!(pixels_to_read(DRAWING_PIXELS, (100, 1000)), 8000);
    }

    #[test]
    fn a_dressing_never_makes_a_long_capture_too_small_to_read() {
        let read = |capture, whole| pixels_to_read_inside(LONGEST_PAGE_SIDE, capture, whole);
        for size in [(1920, 1080), (1080, 2160), (1200, 8000), (12_000, 300)] {
            assert_eq!(read(size, size), pixels_to_read(LONGEST_PAGE_SIDE, size));
        }
        assert_eq!(read((3840, 2160), (4400, 2720)), LONGEST_PAGE_SIDE);
        assert_eq!(read((1200, 8000), (8384, 8384)), 6928);
        assert_eq!(read((1200, 8000), (14_905, 8384)), 9237);
        assert_eq!(read((300, 900), (1000, 1000)), LONGEST_PAGE_SIDE);
        assert_eq!(read((8000, 20), (8003, 23)), 30_000);
    }

    fn codes(codes: &[&str]) -> Vec<String> {
        codes.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn the_interface_language_is_read_first_and_english_last() {
        assert_eq!(
            languages_to_read(&codes(&["de", "en", "fr", "pt_BR", "fr"]), Some("fra")),
            vec!["fra", "deu", "por", "eng"]
        );
        assert_eq!(
            languages_to_read(&codes(&["en", "fr", "de"]), Some("eng")),
            vec!["deu", "fra", "eng"]
        );
    }

    #[test]
    fn unknown_chosen_languages_fall_back_to_the_interface_and_english() {
        assert_eq!(
            languages_to_read(&codes(&["ja"]), Some("fra")),
            vec!["fra", "eng"]
        );
        assert_eq!(languages_to_read(&[], Some("eng")), vec!["eng"]);
        assert_eq!(languages_to_read(&[], None), vec!["eng"]);
    }
}
