use std::path::PathBuf;

use gettextrs::gettext;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::handed_files::FilesKeptInside;
use crate::new_picture::NewPicture;
use crate::patience::{Unanswered, answered, handed_over};

const PNG_MIME_TYPE: &str = "image/png";
const NAME_TIME_FORMAT: &str = "%Y-%m-%d %H.%M.%S";

pub enum Pasted {
    Files(Vec<PathBuf>),
    Image(NewPicture),
    Nothing,
    Unanswered,
}

pub async fn read(clipboard: &gdk::Clipboard) -> Pasted {
    read_from(clipboard, Giver::of(clipboard)).await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Giver {
    Pigoune,
    AnotherApplication,
}

impl Giver {
    fn of(clipboard: &gdk::Clipboard) -> Self {
        if clipboard.is_local() {
            Self::Pigoune
        } else {
            Self::AnotherApplication
        }
    }
}

pub async fn read_from(clipboard: &gdk::Clipboard, giver: Giver) -> Pasted {
    read_what_is_given(clipboard, giver)
        .await
        .unwrap_or(Pasted::Unanswered)
}

async fn read_what_is_given(
    clipboard: &gdk::Clipboard,
    giver: Giver,
) -> Result<Pasted, Unanswered> {
    if giver == Giver::Pigoune
        && let Some(files) = files_kept_inside(clipboard)
    {
        return Ok(Pasted::Files(files));
    }
    let formats = clipboard.formats();
    if formats.contains_type(gdk::FileList::static_type())
        && let Ok(value) = answered(
            clipboard.read_value_future(gdk::FileList::static_type(), glib::Priority::DEFAULT),
        )
        .await?
        && let Ok(list) = value.get::<gdk::FileList>()
    {
        let paths: Vec<PathBuf> = list.files().iter().filter_map(gio::File::path).collect();
        if !paths.is_empty() {
            return Ok(Pasted::Files(paths));
        }
    }
    if giver == Giver::AnotherApplication
        && formats.contain_mime_type(PNG_MIME_TYPE)
        && let Some(png) = handed_over(whole_png(clipboard)).await?
        && let Some(picture) = NewPicture::of_bytes(png).await
    {
        return Ok(Pasted::Image(picture));
    }
    if formats.contains_type(gdk::Texture::static_type())
        && let Ok(Some(texture)) = handed_over(clipboard.read_texture_future()).await?
    {
        return Ok(Pasted::Image(NewPicture::from(texture)));
    }
    Ok(Pasted::Nothing)
}

fn files_kept_inside(clipboard: &gdk::Clipboard) -> Option<Vec<PathBuf>> {
    let value = clipboard
        .content()?
        .value(FilesKeptInside::static_type())
        .ok()?;
    let FilesKeptInside(files) = value.get().ok()?;
    (!files.is_empty()).then_some(files)
}

async fn whole_png(clipboard: &gdk::Clipboard) -> Option<glib::Bytes> {
    let priority = glib::Priority::DEFAULT;
    let (given, _) = clipboard
        .read_future(&[PNG_MIME_TYPE], priority)
        .await
        .ok()?;
    let received = gio::MemoryOutputStream::new_resizable();
    let closing =
        gio::OutputStreamSpliceFlags::CLOSE_SOURCE | gio::OutputStreamSpliceFlags::CLOSE_TARGET;
    received
        .splice_future(&given, closing, priority)
        .await
        .ok()?;
    Some(received.steal_as_bytes())
}

pub fn capture_name() -> String {
    stamped_name(&gettext("Capture"))
}

fn stamped_name(label: &str) -> String {
    let stamp = glib::DateTime::now_local()
        .ok()
        .and_then(|now| now.format(NAME_TIME_FORMAT).ok());
    match stamp {
        Some(stamp) => format!("{label} {stamp}"),
        None => label.to_owned(),
    }
}

pub fn image_name() -> String {
    let stamp = glib::DateTime::now_local()
        .ok()
        .and_then(|now| now.format(NAME_TIME_FORMAT).ok());
    match stamp {
        Some(stamp) => format!("{} {stamp}", gettext("Pasted image")),
        None => gettext("Pasted image"),
    }
}
