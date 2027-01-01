use std::ffi::OsStr;
use std::fs::{self, DirEntry};
use std::io;
use std::path::{Path, PathBuf};

use super::layout::{CACHE_DIR_NAME, DATABASE_FILE_NAME, FILES_DIR_NAME};

const EAGLE_EXTENSION: &str = "library";
const EAGLE_DESCRIPTION: &str = "metadata.json";
const EAGLE_IMAGES: &str = "images";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedFile {
    pub source: PathBuf,
    pub folders: Vec<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ImportPlan {
    pub files: Vec<PlannedFile>,
    pub unreadable: Vec<PathBuf>,
    pub unreadable_folders: usize,
    pub ignored_links: usize,
    pub ignored_libraries: usize,
    pub ignored_eagle_libraries: usize,
}

impl ImportPlan {
    pub fn of(paths: &[PathBuf]) -> Self {
        let mut plan = Self::default();
        for path in paths {
            match fs::metadata(path) {
                Ok(metadata) if metadata.is_dir() && is_library_folder(path) => {
                    plan.ignored_libraries += 1;
                }
                Ok(metadata) if metadata.is_dir() && is_eagle_library(path) => {
                    plan.ignored_eagle_libraries += 1;
                }
                Ok(metadata) if metadata.is_dir() => {
                    plan.add_folder(path, &folder_chain(&[], root_folder_name(path)));
                }
                Ok(_) => plan.files.push(PlannedFile {
                    source: path.clone(),
                    folders: Vec::new(),
                }),
                Err(_) => plan.unreadable.push(path.clone()),
            }
        }
        plan
    }

    fn add_folder(&mut self, folder: &Path, folders: &[String]) {
        let Ok(entries) = fs::read_dir(folder) else {
            self.add_unreadable_folder(folder);
            return;
        };
        self.add_entries(folder, folders, entries);
    }

    fn add_unreadable_folder(&mut self, folder: &Path) {
        self.unreadable.push(folder.to_path_buf());
        self.unreadable_folders += 1;
    }

    fn add_entries(
        &mut self,
        folder: &Path,
        folders: &[String],
        listing: impl Iterator<Item = io::Result<DirEntry>>,
    ) {
        let mut entries = Vec::new();
        for entry in listing {
            match entry {
                Ok(entry) => entries.push(entry),
                Err(_) => self.add_unreadable_folder(folder),
            }
        }
        entries.sort_by_key(DirEntry::file_name);

        for entry in entries {
            let name = lossy(&entry.file_name());
            if is_hidden(&name) {
                continue;
            }
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && is_library_folder(&entry.path()) => {
                    self.ignored_libraries += 1;
                }
                Ok(kind) if kind.is_dir() && is_eagle_library(&entry.path()) => {
                    self.ignored_eagle_libraries += 1;
                }
                Ok(kind) if kind.is_dir() => {
                    self.add_folder(&entry.path(), &folder_chain(folders, Some(name)));
                }
                Ok(kind) if kind.is_file() => self.files.push(PlannedFile {
                    source: entry.path(),
                    folders: folders.to_vec(),
                }),
                Ok(kind) if kind.is_symlink() => self.ignored_links += 1,
                Ok(_) => {}
                Err(_) => self.unreadable.push(entry.path()),
            }
        }
    }
}

fn root_folder_name(folder: &Path) -> Option<String> {
    folder
        .file_name()
        .map(lossy)
        .or_else(|| fs::canonicalize(folder).ok()?.file_name().map(lossy))
}

fn lossy(name: &OsStr) -> String {
    name.to_string_lossy().into_owned()
}

fn folder_chain(parents: &[String], name: Option<String>) -> Vec<String> {
    let mut chain = parents.to_vec();
    chain.extend(name.filter(|name| !name.trim().is_empty()));
    chain
}

fn is_library_folder(folder: &Path) -> bool {
    folder.join(DATABASE_FILE_NAME).is_file()
        && [FILES_DIR_NAME, CACHE_DIR_NAME]
            .iter()
            .any(|name| folder.join(name).is_dir())
}

fn is_eagle_library(folder: &Path) -> bool {
    folder.extension() == Some(OsStr::new(EAGLE_EXTENSION))
        && folder.join(EAGLE_DESCRIPTION).is_file()
        && folder.join(EAGLE_IMAGES).is_dir()
}

pub fn comes_from_a_library(file: &Path) -> bool {
    file.ancestors().skip(1).any(is_library_folder)
}

fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_whose_listing_stops_halfway_is_told() {
        let folder = tempfile::tempdir().expect("temporary folder is created");
        for name in ["one.png", "two.png"] {
            fs::write(folder.path().join(name), b"image").expect("file is written");
        }
        let listing = fs::read_dir(folder.path())
            .expect("folder is listed")
            .chain([Err(io::Error::other("the drive is gone"))]);
        let mut plan = ImportPlan::default();

        plan.add_entries(folder.path(), &[], listing);

        assert_eq!(plan.files.len(), 2);
        assert_eq!(plan.unreadable, [folder.path()]);
        assert_eq!(plan.unreadable_folders, 1);
    }
}
