use std::path::Path;

use gtk::{gdk, glib};
use pigoune_core::annotations::{AnnotationDocument, Color, Companion, CompanionFormat};
use pigoune_core::{CacheFile, CompanionPicture, cache_file, companion_path, open_plain_file};

use crate::image_conversion;
use crate::thumbnails;

#[derive(Debug, Clone)]
pub struct HeldPicture {
    pub companion: Companion,
    pub texture: gdk::Texture,
    content: Option<glib::Bytes>,
}

#[derive(Debug, Clone, Default)]
pub struct CompanionPictures {
    held: Vec<HeldPicture>,
}

impl CompanionPictures {
    pub async fn load(folder: &Path, document: &AnnotationDocument) -> Self {
        let mut pictures = Self::default();
        for companion in document.companions() {
            let file = companion_path(folder, companion);
            if cache_file(&file) != CacheFile::Plain {
                continue;
            }
            if let Some(image) = thumbnails::load_shown(&file, image_conversion::SECOND_SIDE).await
            {
                pictures.hold(HeldPicture {
                    companion,
                    texture: image.texture,
                    content: None,
                });
            }
        }
        pictures
    }

    pub fn of_a_draft(folder: &Path, document: &AnnotationDocument) -> Self {
        let mut pictures = Self::default();
        for companion in document.companions() {
            let mut content = Vec::new();
            let is_read = open_plain_file(&companion_path(folder, companion))
                .and_then(|mut file| std::io::Read::read_to_end(&mut file, &mut content))
                .is_ok();
            if is_read
                && companion.describes(&content)
                && let Some(picture) = HeldPicture::decoded(companion, content)
            {
                pictures.hold(picture);
            }
        }
        pictures
    }

    pub fn hold(&mut self, picture: HeldPicture) {
        self.held
            .retain(|other| other.companion != picture.companion);
        self.held.insert(0, picture);
    }

    pub fn texture_of(&self, companion: Companion) -> Option<&gdk::Texture> {
        self.held
            .iter()
            .find(|picture| picture.companion == companion)
            .map(|picture| &picture.texture)
    }

    pub fn to_store(&self, document: &AnnotationDocument) -> Vec<CompanionPicture> {
        let named = document.companions();
        self.held
            .iter()
            .filter(|picture| named.contains(&picture.companion))
            .filter_map(|picture| {
                Some(CompanionPicture {
                    companion: picture.companion,
                    content: picture.content.as_ref()?.to_vec(),
                })
            })
            .collect()
    }
}

impl HeldPicture {
    fn decoded(companion: Companion, content: Vec<u8>) -> Option<Self> {
        let content = glib::Bytes::from_owned(content);
        Some(Self {
            companion,
            texture: gdk::Texture::from_bytes(&content).ok()?,
            content: Some(content),
        })
    }

    pub async fn background_from(texture: &gdk::Texture) -> Option<(Self, Color)> {
        let copy = image_conversion::reduced_copy(texture).await.ok()?;
        let [r, g, b] = copy.average;
        let companion = Companion::of(&copy.jpeg, CompanionFormat::Jpeg);
        let picture = Self::decoded(companion, copy.jpeg)?;
        Some((picture, Color { r, g, b, a: 255 }))
    }

    pub async fn second_from(texture: &gdk::Texture) -> Option<Self> {
        let (content, is_png) = image_conversion::exact_copy(texture).await.ok()?;
        let format = if is_png {
            CompanionFormat::Png
        } else {
            CompanionFormat::Jpeg
        };
        Self::decoded(Companion::of(&content, format), content)
    }
}
