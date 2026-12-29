use std::fs;
use std::path::{Path, PathBuf};

use super::{AssetId, LibraryError, cache_guard, delivery, layout, storage_guard};
use crate::annotations::{AnnotationDocument, Companion};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanionPicture {
    pub companion: Companion,
    pub content: Vec<u8>,
}

#[must_use]
pub fn companion_path(folder: &Path, companion: Companion) -> PathBuf {
    folder.join(companion.file_name())
}

fn wanted<'a>(
    document: &AnnotationDocument,
    pictures: &'a [CompanionPicture],
) -> impl Iterator<Item = &'a CompanionPicture> {
    let named = document.companions();
    pictures.iter().filter(move |picture| {
        named.contains(&picture.companion) && picture.companion.describes(&picture.content)
    })
}

pub(super) fn keep_beside_the_original(
    root: &Path,
    id: AssetId,
    document: &AnnotationDocument,
    pictures: &[CompanionPicture],
) -> Result<(), LibraryError> {
    let folder = layout::asset_dir(root, id);
    for picture in wanted(document, pictures) {
        storage_guard::prepare_asset_folder(root, id)?;
        cache_guard::write_beside_original(
            &companion_path(&folder, picture.companion),
            &picture.content,
        )?;
    }
    Ok(())
}

pub(super) fn keep_in_staging(
    staging: &Path,
    document: &AnnotationDocument,
    pictures: &[CompanionPicture],
) -> Result<(), LibraryError> {
    for picture in wanted(document, pictures) {
        let destination = companion_path(staging, picture.companion);
        if !destination.exists() {
            delivery::write_new_file(&destination, &picture.content)?;
        }
    }
    Ok(())
}

pub(super) fn forget_unused(root: &Path, id: AssetId, stored_path: &Path, kept: &str) {
    if storage_guard::check_asset_folder(root, id).is_err() {
        return;
    }
    let Ok(entries) = fs::read_dir(layout::asset_dir(root, id)) else {
        return;
    };
    let original = root.join(stored_path);
    for entry in entries.flatten() {
        let name = entry.file_name();
        let is_unused = name
            .to_str()
            .is_some_and(|name| layout::is_companion_name(name) && !kept.contains(name));
        if is_unused && entry.path() != original {
            cache_guard::remove_plain_file(&entry.path());
        }
    }
}
