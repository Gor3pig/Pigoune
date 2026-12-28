use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

const MOST_CHECKERS: usize = 16;
const REMEMBERED_SIZE_LIFETIME: Duration = Duration::from_millis(1500);

pub(super) struct Delivery<Tag> {
    pub file: File,
    pub path: PathBuf,
    pub bytes: u64,
    pub tag: Tag,
}

pub(super) struct Refused<Tag> {
    pub path: PathBuf,
    pub tag: Tag,
    pub error: io::Error,
}

pub fn write_new_file(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut file = File::create_new(path)?;
    if let Err(error) = file.write_all(contents) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(error);
    }
    deliver(file, path, contents.len() as u64)
}

pub fn deliver(file: File, path: &Path, bytes: u64) -> io::Result<()> {
    match settle(file, path, bytes) {
        Ok(()) => {}
        Err(error) => {
            let _ = fs::remove_file(path);
            return Err(error);
        }
    }
    let landed = Landed {
        path: path.to_path_buf(),
        bytes,
        tag: (),
    };
    match vanished(vec![landed]).pop() {
        Some(refused) => Err(refused.error),
        None => Ok(()),
    }
}

struct Landed<Tag> {
    path: PathBuf,
    bytes: u64,
    tag: Tag,
}

fn vanished<Tag>(landed: Vec<Landed<Tag>>) -> Vec<Refused<Tag>> {
    let mut listings: HashMap<PathBuf, HashSet<OsString>> = HashMap::new();
    let mut unlisted = Vec::new();
    for file in landed {
        let folder = file.path.parent().unwrap_or(Path::new("")).to_path_buf();
        let names = listings
            .entry(folder)
            .or_insert_with_key(|folder| names_in(folder));
        if !file
            .path
            .file_name()
            .is_some_and(|name| names.contains(name))
        {
            unlisted.push(file);
        }
    }
    if unlisted.is_empty() {
        return Vec::new();
    }
    thread::sleep(REMEMBERED_SIZE_LIFETIME);
    unlisted
        .into_iter()
        .filter_map(|file| {
            let error = check_size(&file.path, file.bytes).err()?;
            let _ = fs::remove_file(&file.path);
            Some(Refused {
                path: file.path,
                tag: file.tag,
                error,
            })
        })
        .collect()
}

fn names_in(folder: &Path) -> HashSet<OsString> {
    fs::read_dir(folder).map_or_else(
        |_| HashSet::new(),
        |entries| entries.flatten().map(|entry| entry.file_name()).collect(),
    )
}

fn settle(file: File, path: &Path, bytes: u64) -> io::Result<()> {
    if let Err(error) = file.sync_all()
        && !is_not_offered(&error)
    {
        return Err(error);
    }
    drop(file);
    check_size(path, bytes)
}

pub(super) fn settle_folder(folder: &Path) {
    if let Ok(folder) = File::open(folder) {
        let _ = folder.sync_all();
    }
}

fn check_size(path: &Path, bytes: u64) -> io::Result<()> {
    let kept = fs::metadata(path).map_err(at_destination)?.len();
    if kept < bytes {
        return Err(io::Error::other(
            "the destination did not keep the whole file",
        ));
    }
    Ok(())
}

fn is_not_offered(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput
    )
}

pub(super) fn at_destination(error: io::Error) -> io::Error {
    if error.kind() == io::ErrorKind::NotFound {
        io::Error::other(error)
    } else {
        error
    }
}

pub(super) fn delivering<Tag: Send, Outcome>(
    expected: usize,
    write: impl FnOnce(&dyn Fn(Delivery<Tag>)) -> Outcome,
) -> (Outcome, Vec<Refused<Tag>>) {
    let refused = Mutex::new(Vec::new());
    let landed = Mutex::new(Vec::new());
    let check = |delivery: Delivery<Tag>| {
        let Delivery {
            file,
            path,
            bytes,
            tag,
        } = delivery;
        match settle(file, &path, bytes) {
            Ok(()) => landed
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(Landed { path, bytes, tag }),
            Err(error) => {
                let _ = fs::remove_file(&path);
                refused
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(Refused { path, tag, error });
            }
        }
    };
    let (sender, receiver) = mpsc::sync_channel(MOST_CHECKERS);
    let receiver = Mutex::new(receiver);
    let outcome = thread::scope(|scope| {
        let sender = sender;
        let checkers = (0..expected.clamp(1, MOST_CHECKERS))
            .filter(|_| {
                thread::Builder::new()
                    .spawn_scoped(scope, || {
                        while let Some(delivery) = next(&receiver) {
                            check(delivery);
                        }
                    })
                    .is_ok()
            })
            .count();
        write(&|delivery| {
            if checkers == 0 {
                check(delivery);
            } else if let Err(mpsc::SendError(delivery)) = sender.send(delivery) {
                check(delivery);
            }
        })
    });
    let landed = landed.into_inner().unwrap_or_else(PoisonError::into_inner);
    let mut refused = refused.into_inner().unwrap_or_else(PoisonError::into_inner);
    refused.extend(vanished(landed));
    refused.sort_by(|one, other| one.path.cmp(&other.path));
    (outcome, refused)
}

fn next<Tag>(receiver: &Mutex<mpsc::Receiver<Delivery<Tag>>>) -> Option<Delivery<Tag>> {
    receiver
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .recv()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(folder: &Path, name: &str, contents: &[u8]) -> (File, PathBuf) {
        let path = folder.join(name);
        let mut file = File::create_new(&path).expect("file is created");
        file.write_all(contents).expect("file is written");
        (file, path)
    }

    #[test]
    fn a_new_file_never_takes_the_place_of_another() {
        let folder = tempfile::tempdir().expect("folder");
        let path = folder.path().join("new.png");
        write_new_file(&path, b"first").expect("the file is written");
        let again = write_new_file(&path, b"second").expect_err("the name is taken");
        assert_eq!(again.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).expect("file"), b"first");
    }

    #[test]
    fn a_file_missing_from_the_folder_at_the_end_is_refused() {
        let folder = tempfile::tempdir().expect("folder");
        let landed = |name: &str| Landed {
            path: folder.path().join(name),
            bytes: 5,
            tag: name.to_owned(),
        };
        fs::write(folder.path().join("kept.png"), "whole").expect("file");
        fs::write(folder.path().join("short.png"), "cut").expect("file");

        let refused = vanished(vec![landed("kept.png"), landed("lost.png")]);

        assert_eq!(refused.len(), 1);
        assert_eq!(refused[0].tag, "lost.png");
        assert_ne!(refused[0].error.kind(), io::ErrorKind::NotFound);
        assert!(folder.path().join("kept.png").exists());
        assert!(check_size(&folder.path().join("short.png"), 5).is_err());
    }

    #[test]
    fn a_whole_file_is_delivered() {
        let folder = tempfile::tempdir().expect("temporary folder");
        let (file, path) = written(folder.path(), "a.png", b"image");

        assert!(deliver(file, &path, 5).is_ok());
        assert_eq!(fs::read(&path).expect("file is there"), b"image");
    }

    #[test]
    fn a_file_the_destination_did_not_keep_whole_is_refused_and_removed() {
        let folder = tempfile::tempdir().expect("temporary folder");
        let (file, path) = written(folder.path(), "a.png", b"image");
        file.set_len(0).expect("file is cut");

        assert!(deliver(file, &path, 5).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn a_file_that_vanished_is_not_said_missing_from_the_library() {
        let folder = tempfile::tempdir().expect("temporary folder");
        let (file, path) = written(folder.path(), "a.png", b"image");
        fs::remove_file(&path).expect("file is removed");

        let error = deliver(file, &path, 5).expect_err("nothing is there");

        assert_ne!(error.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn only_the_files_that_were_not_kept_are_refused_among_many() {
        let folder = tempfile::tempdir().expect("temporary folder");

        let (count, refused) = delivering(100, |deliver| {
            for number in 0..100_u32 {
                let (file, path) = written(folder.path(), &format!("{number:03}"), b"image");
                if number % 10 == 3 {
                    file.set_len(2).expect("file is cut");
                }
                deliver(Delivery {
                    file,
                    path,
                    bytes: 5,
                    tag: number,
                });
            }
            100
        });

        assert_eq!(count, 100);
        let tags: Vec<u32> = refused.iter().map(|refused| refused.tag).collect();
        assert_eq!(tags, [3, 13, 23, 33, 43, 53, 63, 73, 83, 93]);
        assert_eq!(fs::read_dir(folder.path()).expect("folder").count(), 90);
    }
}
