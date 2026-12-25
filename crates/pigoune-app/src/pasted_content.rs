use std::path::PathBuf;

use gettextrs::gettext;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::patience::{Unanswered, answered, handed_over};

const NAME_TIME_FORMAT: &str = "%Y-%m-%d %H.%M.%S";

pub enum Pasted {
    Files(Vec<PathBuf>),
    Image(gdk::Texture),
    Nothing,
    Unanswered,
}

pub async fn read(clipboard: &gdk::Clipboard) -> Pasted {
    read_what_is_given(clipboard)
        .await
        .unwrap_or(Pasted::Unanswered)
}

async fn read_what_is_given(clipboard: &gdk::Clipboard) -> Result<Pasted, Unanswered> {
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
    if formats.contains_type(gdk::Texture::static_type())
        && let Ok(Some(texture)) = handed_over(clipboard.read_texture_future()).await?
    {
        return Ok(Pasted::Image(texture));
    }
    Ok(Pasted::Nothing)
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
