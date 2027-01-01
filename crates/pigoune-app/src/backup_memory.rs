use std::collections::HashMap;
use std::path::Path;

use gtk::gio;
use gtk::gio::prelude::*;

use crate::settings;

const MOST_LIBRARIES: usize = 20;

type Moments = HashMap<String, i64>;

pub fn last(settings: &gio::Settings, library: &Path) -> Option<i64> {
    stored(settings).get(&key_of(library)).copied()
}

pub fn remember(settings: &gio::Settings, library: &Path, moment_unix_ms: i64) {
    let moments = with(stored(settings), key_of(library), moment_unix_ms);
    settings::store_value(settings, settings::LAST_BACKUPS, &moments.to_variant());
}

fn stored(settings: &gio::Settings) -> Moments {
    settings
        .value(settings::LAST_BACKUPS)
        .get::<Moments>()
        .unwrap_or_default()
}

fn key_of(library: &Path) -> String {
    library.to_string_lossy().into_owned()
}

fn with(mut moments: Moments, library: String, moment_unix_ms: i64) -> Moments {
    moments.insert(library, moment_unix_ms);
    while moments.len() > MOST_LIBRARIES {
        let oldest = moments
            .iter()
            .min_by_key(|(_, moment)| **moment)
            .map(|(library, _)| library.clone());
        match oldest {
            Some(oldest) => moments.remove(&oldest),
            None => break,
        };
    }
    moments
}

#[cfg(test)]
mod tests {
    use super::{MOST_LIBRARIES, Moments, with};

    #[test]
    fn the_libraries_saved_last_are_remembered() {
        let mut moments = Moments::new();
        for moment in 0..30 {
            moments = with(moments, format!("/library {moment}"), moment);
        }
        assert_eq!(moments.len(), MOST_LIBRARIES);
        assert!(!moments.contains_key("/library 0"));
        moments = with(moments, "/library 29".to_owned(), 99);
        assert_eq!(moments["/library 29"], 99);
        assert_eq!(moments.len(), MOST_LIBRARIES);
    }
}
