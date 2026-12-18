use gtk::glib;
use gtk::prelude::*;

use crate::config::font_dir;

pub const CARTOON_FAMILY: &str = "Comic Neue";

const FILES: [&str; 4] = [
    "ComicNeue-Regular.ttf",
    "ComicNeue-Bold.ttf",
    "ComicNeue-Italic.ttf",
    "ComicNeue-BoldItalic.ttf",
];

pub fn register() {
    let Some(map) = gtk::Label::new(None).pango_context().font_map() else {
        return;
    };
    let directory = font_dir();
    for file in FILES {
        if let Err(error) = map.add_font_file(directory.join(file)) {
            glib::g_warning!("pigoune", "The cartoon font {file} is unavailable: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FILES, font_dir};

    #[test]
    fn every_font_file_of_the_cartoon_family_is_shipped_with_its_license() {
        let directory = font_dir();
        for file in FILES {
            let path = directory.join(file);
            assert!(path.is_file(), "{file} is missing");
        }
        assert!(directory.join("LICENSE-comic-neue").is_file());
    }
}
