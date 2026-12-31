use std::path::Path;

use gtk::prelude::*;
use gtk::{gdk, glib};
use pigoune_core::annotations::{AnnotationDocument, Color, Companion, CompanionFormat, Shape};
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
    is_unsettled: bool,
}

impl CompanionPictures {
    pub async fn load(folder: &Path, document: &AnnotationDocument) -> Self {
        let mut pictures = Self::default();
        let placed = document.placed_companions();
        for companion in document.companions() {
            let file = companion_path(folder, companion);
            if cache_file(&file) != CacheFile::Plain {
                continue;
            }
            match thumbnails::load_shown(&file, image_conversion::SECOND_SIDE).await {
                Some(image) => pictures.hold(HeldPicture {
                    companion,
                    texture: image.texture,
                    content: placed
                        .contains(&companion)
                        .then(|| whole_content(&file, companion))
                        .flatten(),
                }),
                None => pictures.is_unsettled |= may_be_read_later(&file, companion),
            }
        }
        pictures
    }

    pub fn is_settled(&self) -> bool {
        !self.is_unsettled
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

    pub fn complete_from_a_draft(&mut self, folder: &Path, document: &AnnotationDocument) {
        self.hold_what_is_missing(Self::of_a_draft(folder, document).held);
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

    pub fn proportions(&self) -> Vec<(Companion, f64)> {
        self.held
            .iter()
            .map(|picture| {
                let texture = &picture.texture;
                let proportion = f64::from(texture.width()) / f64::from(texture.height());
                (picture.companion, proportion)
            })
            .collect()
    }

    pub fn placed_by(&self, shapes: &[Shape]) -> Vec<HeldPicture> {
        let files: Vec<_> = shapes.iter().filter_map(Shape::placed_picture).collect();
        self.held
            .iter()
            .filter(|picture| files.contains(&picture.companion))
            .cloned()
            .collect()
    }

    pub fn hold_what_is_missing(&mut self, pictures: Vec<HeldPicture>) {
        for picture in pictures {
            if self.texture_of(picture.companion).is_none() {
                self.hold(picture);
            }
        }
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

fn whole_content(file: &Path, companion: Companion) -> Option<glib::Bytes> {
    let mut content = Vec::new();
    open_plain_file(file)
        .and_then(|mut file| std::io::Read::read_to_end(&mut file, &mut content))
        .ok()?;
    companion
        .describes(&content)
        .then(|| glib::Bytes::from_owned(content))
}

fn may_be_read_later(file: &Path, companion: Companion) -> bool {
    let mut content = Vec::new();
    let read = open_plain_file(file)
        .and_then(|mut file| std::io::Read::read_to_end(&mut file, &mut content));
    match read {
        Ok(_) => companion.describes(&content),
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_copy_that_could_not_be_read_is_worth_another_try() {
        let folder = std::env::temp_dir().join(format!("pigoune-companion-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("workspace");
        let companion = Companion::of(b"pixels", CompanionFormat::Png);
        let file = companion_path(&folder, companion);
        assert!(!may_be_read_later(&file, companion), "it is gone");
        std::fs::write(&file, b"damaged").expect("written");
        assert!(!may_be_read_later(&file, companion), "it is damaged");
        std::fs::write(&file, b"pixels").expect("written");
        assert!(may_be_read_later(&file, companion), "it is whole");
        std::fs::remove_dir_all(&folder).expect("cleaned");
    }
}
