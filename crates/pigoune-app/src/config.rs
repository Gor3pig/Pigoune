use std::env;
use std::io;
use std::path::{Path, PathBuf};

pub const APP_ID: &str = "io.github.gor3pig.Pigoune";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RESOURCE_BASE_PATH: &str = "/io/github/gor3pig/Pigoune";
pub const GETTEXT_PACKAGE: &str = "pigoune";
const BUNDLE_VARIABLE: &str = "PIGOUNE_APPDIR";
const LOCALEDIR: &str = match option_env!("PIGOUNE_LOCALEDIR") {
    Some(installed_locale_dir) => installed_locale_dir,
    None => concat!(env!("OUT_DIR"), "/locale"),
};
const FONT_DIR: &str = match option_env!("PIGOUNE_FONTDIR") {
    Some(installed_font_dir) => installed_font_dir,
    None => concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/fonts"),
};
pub const DEVELOPMENT_SCHEMAS_DIR: &str = concat!(env!("OUT_DIR"), "/schemas");

#[must_use]
pub fn locale_dir() -> PathBuf {
    bundled_locale_dir().unwrap_or_else(|| PathBuf::from(LOCALEDIR))
}

#[must_use]
pub fn bundled_locale_dir() -> Option<PathBuf> {
    bundled("share/locale")
}

#[must_use]
pub fn font_dir() -> PathBuf {
    bundled("share/fonts/comic-neue").unwrap_or_else(|| PathBuf::from(FONT_DIR))
}

fn bundled(relative: &str) -> Option<PathBuf> {
    env::var_os(BUNDLE_VARIABLE).map(|root| Path::new(&root).join("usr").join(relative))
}

pub fn this_program() -> io::Result<PathBuf> {
    match env::var_os(BUNDLE_VARIABLE) {
        Some(root) => Ok(Path::new(&root).join("AppRun")),
        None => env::current_exe(),
    }
}
