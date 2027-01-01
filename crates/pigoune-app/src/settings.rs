use std::path::PathBuf;

use gtk::gio;
use gtk::prelude::*;

use crate::config::{APP_ID, DEVELOPMENT_SCHEMAS_DIR};

pub const LAST_LIBRARY_PATH: &str = "last-library-path";
pub const RECENT_LIBRARIES: &str = "recent-libraries";
pub const RECENT_LIBRARIES_LIMIT: &str = "recent-libraries-limit";
pub const WINDOW_WIDTH: &str = "window-width";
pub const WINDOW_HEIGHT: &str = "window-height";
pub const WINDOW_MAXIMIZED: &str = "window-maximized";
pub const THUMBNAIL_SIZE: &str = "thumbnail-size";
pub const SHOW_DETAILS: &str = "show-details";
pub const LAST_BACKUPS: &str = "last-backups";
pub const SORT_CRITERION: &str = "sort-criterion";
pub const SORT_REVERSED: &str = "sort-reversed";
pub const VIEW_MODE: &str = "view-mode";
pub const LIST_THUMBNAIL_SIZE: &str = "list-thumbnail-size";
pub const MOSAIC_SIZE: &str = "mosaic-size";
pub const LIST_DENSITY: &str = "list-density";
pub const MOSAIC_SPACING: &str = "mosaic-spacing";
pub const SHOW_LIST_FOOTER: &str = "show-list-footer";
pub const LIST_COLUMNS: &str = "list-columns";
pub const EDITOR_TOOLS: &str = "editor-tools";
pub const EDITOR_PROPERTIES_HEIGHT: &str = "editor-properties-height";
pub const EDITOR_BACKDROP: &str = "editor-backdrop";
pub const EDITOR_BACKDROP_STYLES: &str = "editor-backdrop-styles";
pub const COLOR_SCHEME: &str = "color-scheme";
pub const LANGUAGE: &str = "language";
pub const SHORTCUTS: &str = "shortcuts";
pub const LAST_SEEN_VERSION: &str = "last-seen-version";
pub const SHOW_WHATS_NEW: &str = "show-whats-new";
pub const PREVIEW_BACKGROUND: &str = "preview-background";
pub const PREVIEW_BOUNDS: &str = "preview-bounds";
pub const PREVIEW_PIXEL_GRID: &str = "preview-pixel-grid";
pub const PREVIEW_DETAILS: &str = "preview-details";
pub const PREVIEW_STRIP: &str = "preview-strip";
pub const SIDEBAR_COLLECTIONS_EXPANDED: &str = "sidebar-collections-expanded";
pub const SIDEBAR_SMART_COLLECTIONS_EXPANDED: &str = "sidebar-smart-collections-expanded";
pub const SIDEBAR_TAGS_EXPANDED: &str = "sidebar-tags-expanded";
pub const DETAILS_ORGANIZATION_EXPANDED: &str = "details-organization-expanded";
pub const DETAILS_CREDITS_EXPANDED: &str = "details-credits-expanded";
pub const DETAILS_FILE_EXPANDED: &str = "details-file-expanded";
pub const DETAILS_IMAGE_TEXT_EXPANDED: &str = "details-image-text-expanded";
pub const COLLECTION_SORT: &str = "collection-sort";
pub const COLLECTION_SORT_REVERSED: &str = "collection-sort-reversed";
pub const SMART_COLLECTION_SORT: &str = "smart-collection-sort";
pub const SMART_COLLECTION_SORT_REVERSED: &str = "smart-collection-sort-reversed";
pub const SHOW_SMART_COLLECTIONS: &str = "show-smart-collections";
pub const SHOW_TAGS: &str = "show-tags";
pub const TILE_BACKGROUND: &str = "tile-background";
pub const SHOW_FORMATS: &str = "show-formats";
pub const DOUBLE_CLICK_OPENS: &str = "double-click-opens";
pub const SEARCH_EVERYWHERE: &str = "search-everywhere";
pub const READ_IMAGE_TEXT: &str = "read-image-text";
pub const IMAGE_TEXT_LANGUAGES: &str = "image-text-languages";
pub const IMAGE_TEXT_SUGGESTED: &str = "image-text-suggested";
pub const SHOW_COUNTS: &str = "show-counts";
pub const SHOW_NAMES: &str = "show-names";
pub const NAMES_CLICKABLE: &str = "names-clickable";
pub const RESTORE_LAST_VIEW: &str = "restore-last-view";
pub const REOPEN_LAST_LIBRARY: &str = "reopen-last-library";
pub const ANIMATE_ON_HOVER: &str = "animate-on-hover";
pub const LAST_VIEW: &str = "last-view";
pub const CONFIRM_EMPTY_TRASH: &str = "confirm-empty-trash";
pub const AUTO_EMPTY_TRASH: &str = "auto-empty-trash";
pub const ONLY_KEEP_SCREENSHOTS_HERE: &str = "only-keep-screenshots-here";
pub const SCREENSHOTS_FOLDER: &str = "screenshots-folder";
pub const EXPORT_FORMAT: &str = "export-format";
pub const EXPORT_QUALITY: &str = "export-quality";
pub const EXPORT_BACKGROUND: &str = "export-background";
pub const EXPORT_KEEP_TRANSPARENCY: &str = "export-keep-transparency";
pub const EXPORT_SIZE_UNIT: &str = "export-size-unit";
pub const EXPORT_ICON_SIZES: &str = "export-icon-sizes";

pub fn screenshots_folder(settings: &gio::Settings) -> Option<PathBuf> {
    let folder = settings.string(SCREENSHOTS_FOLDER);
    (!folder.is_empty()).then(|| PathBuf::from(folder.as_str()))
}

pub fn load() -> gio::Settings {
    open(None)
}

#[cfg(test)]
pub fn load_in_memory() -> gio::Settings {
    open(Some(&gio::memory_settings_backend_new()))
}

fn open(backend: Option<&gio::SettingsBackend>) -> gio::Settings {
    let schema = installed_schema()
        .or_else(development_schema)
        .expect("the settings schema is installed or compiled at build time");
    gio::Settings::new_full(&schema, backend, None)
}

pub fn store_string(settings: &gio::Settings, key: &str, value: &str) {
    if let Err(error) = settings.set_string(key, value) {
        glib_warning(key, &error);
    }
}

pub fn store_int(settings: &gio::Settings, key: &str, value: i32) {
    if let Err(error) = settings.set_int(key, value) {
        glib_warning(key, &error);
    }
}

pub fn store_bool(settings: &gio::Settings, key: &str, value: bool) {
    if let Err(error) = settings.set_boolean(key, value) {
        glib_warning(key, &error);
    }
}

pub fn store_value(settings: &gio::Settings, key: &str, value: &gtk::glib::Variant) {
    if let Err(error) = settings.set_value(key, value) {
        glib_warning(key, &error);
    }
}

fn glib_warning(key: &str, error: &gtk::glib::BoolError) {
    gtk::glib::g_warning!("pigoune", "Unable to save the setting {key}: {error}");
}

fn installed_schema() -> Option<gio::SettingsSchema> {
    gio::SettingsSchemaSource::default()?.lookup(APP_ID, true)
}

fn development_schema() -> Option<gio::SettingsSchema> {
    gio::SettingsSchemaSource::from_directory(
        DEVELOPMENT_SCHEMAS_DIR,
        gio::SettingsSchemaSource::default().as_ref(),
        false,
    )
    .ok()?
    .lookup(APP_ID, false)
}
