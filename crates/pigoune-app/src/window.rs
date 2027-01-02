use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::{gettext, ngettext, pgettext};
use gtk::{gdk, gio, glib, graphene};
use pigoune_core::annotations::AnnotationDocument;
use pigoune_core::{
    AdoptError, AnnotatedError, AnnotationRender, AssetCommand, AssetError, AssetFilter, AssetId,
    AssetState, AssetView, ChangeStamp, CollectionCommand, CollectionId, CollectionLook,
    CollectionPath, CollectionRemoval, ConfirmedRemoval, CreditsTable, Dimensions, DiscardedFiles,
    DuplicateError, DuplicateKind, ExportProgress, FlatFiles, HealthPlan, IgnoreId, IgnoredEntry,
    ImportError, ImportSummary, InterruptedWrite, Library, LibraryError, LibraryExportPlan,
    LibraryExportReport, OriginalFile, RemovalError, RenameRule, RgbaImage, SIMILAR_DISTANCE,
    SimilarSearch, SmartCollection, SmartCollectionCommand, SmartCollectionId, SmartObstacle,
    TRASH_RETENTION, Tag, TagCommand, TagError, TagId, TextField, TransferPlan, UndoError,
    VisualAnalysis, VisualDetail, annotated_file_name, batch_command, dominant_colors,
    library_display_name, visual_analysis,
};

use crate::analysis_pace::{self, LONGEST_UNRECORDED, Work};
use crate::annotated_files;
use crate::asset_colors;
use crate::asset_details::AnnotationAccess;
use crate::asset_facts;
use crate::asset_object::{AssetEntry, PigouneAssetObject};
use crate::background_import::{self, FinishedImport};
use crate::backup_dialog::PigouneBackupDialog;
use crate::backup_memory;
use crate::batch_rename_dialog::PigouneBatchRenameDialog;
use crate::capture_draft;
use crate::clipboard_content;
use crate::clipboard_install;
use crate::collection_choice;
use crate::collection_chooser::{self, Chosen};
use crate::collection_drop::{self, CollectionDrop};
use crate::collection_look_dialog::PigouneCollectionLookDialog;
use crate::collection_name_dialog::PigouneCollectionNameDialog;
use crate::collection_places::SharedCollection;
use crate::collection_skipping::{self, LeftOutEntry};
use crate::collection_sort::{CollectionCriterion, CollectionOrder, CollectionTree};
use crate::companion_pictures::CompanionPictures;
use crate::context_menu;
use crate::conversion_memory;
use crate::conversion_report;
use crate::conversion_turns::ConversionTurns;
use crate::displayed_view;
use crate::drag_export;
use crate::drag_files::{self, DragFiles, Preparation, Reactions};
use crate::drop_action;
use crate::drop_message;
use crate::drop_places;
use crate::dropped_content::{self, Dropped, DroppedImage};
use crate::duplicates_page::{
    Attachments, DuplicateActions, DuplicateMember, IgnoringActions, PlannedSearch, RemovalFailure,
    Removed,
};
use crate::editor::{EditedCapture, PictureUse};
use crate::error_messages;
use crate::export_as_dialog::{ExportedAssets, PigouneExportAsDialog};
use crate::export_outcome::{self, Outcome as ExportOutcome};
use crate::export_progress::ExportRun;
use crate::file_deletions;
use crate::flatpak_updates::FlatpakUpdates;
use crate::grid_header::SearchScope;
use crate::health_page::{Adopted, HealthActions, Refusal, Replaced, Trashed};
use crate::host_path::{self, known_everywhere};
use crate::image_conversion::{self, ConversionSettings, Converted, Lifetime};
use crate::import_progress_dialog::PigouneImportProgressDialog;
use crate::import_report;
use crate::in_order::InOrder;
use crate::item_draft::ItemDraft;
use crate::launch_failure;
use crate::library_info_dialog::{LibraryReport, PigouneLibraryInfoDialog};
use crate::mask_alert::{self, MaskChoice, Operation, Scope};
use crate::new_library_dialog::PigouneNewLibraryDialog;
use crate::new_picture::NewPicture;
use crate::pasted_content::{self, Pasted};
use crate::patience;
use crate::picture_picker;
use crate::place_chooser;
use crate::preferences_dialog;
use crate::preview_flight::Flight;
use crate::recent_libraries;
use crate::restore_dialog::PigouneRestoreDialog;
use crate::screen_size::{self, ScreenChoice};
use crate::screenshot::Shot;
use crate::search_provider::Reveal;
use crate::settings;
use crate::shortcuts;
use crate::shown_name;
use crate::shown_thumbnail::{self, ShownThumbnail};
use crate::sidebar::{FoldedSections, HoveredDrop, SidebarContent};
use crate::sidebar_item::SidebarEntry;
use crate::similar_dialog::{PigouneSimilarDialog, SimilarEntry, SimilarOutcome};
use crate::smart_collection_dialog::{
    PigouneSmartCollectionDialog, SmartCollectionDraft, free_name,
};
use crate::smart_collection_sort::{self, SmartCollectionCriterion, SmartCollectionOrder};
use crate::tag_chooser;
use crate::tag_editor::SharedTag;
use crate::tag_tree;
use crate::thumbnails::{self, THUMBNAIL_PIXELS};
use crate::toasts;
use crate::undo_message::{self, Outcome};
use crate::update_banner;
use crate::update_news::UpdateNews;
use crate::view_setting;
use crate::wallpaper::{self, WallpaperResponse};
use crate::wallpaper_cache;
use crate::wallpaper_dialog::{PigouneWallpaperDialog, WallpaperChoice, WallpaperSource};
use crate::wallpaper_progress_dialog::PigouneWallpaperProgressDialog;
use crate::zoom_math::Size;

const WELCOME_PAGE: &str = "welcome";
const LIBRARY_PAGE: &str = "library";
const EMPTY_PAGE: &str = "empty";
const ASSETS_PAGE: &str = "assets";
const MAIN_PAGE: &str = "main";
const PREVIEW_PAGE: &str = "preview";
const EDITOR_PAGE: &str = "editor";
const DISCARD_DRAFT_RESPONSE: &str = "discard";
const OPENING_FLIGHT_MILLISECONDS: u32 = 250;
const CLOSING_FLIGHT_MILLISECONDS: u32 = 200;
const COUNTS_REFRESH_DELAY: std::time::Duration = std::time::Duration::from_millis(350);
const CREATE_LIBRARY_ACTION: &str = "win.create-library";
const OPEN_LIBRARY_ACTION: &str = "win.open-library";
const CLOSE_LIBRARY_ACTION: &str = "win.close-library";
const IMPORT_FILES_ACTION: &str = "win.import-files";
const IMPORT_FOLDER_ACTION: &str = "win.import-folder";
const ENLARGE_THUMBNAILS_ACTION: &str = "win.enlarge-thumbnails";
const VIEW_MODE_ACTION: &str = "view-mode";
const SHOW_GRID_ACTION: &str = "win.show-grid";
const SHOW_LIST_ACTION: &str = "win.show-list";
const SHOW_MOSAIC_ACTION: &str = "win.show-mosaic";
const SORT_KEYS: [&str; 2] = [settings::SORT_CRITERION, settings::SORT_REVERSED];
const VIEW_ACTIONS: [&str; 3] = [SHOW_GRID_ACTION, SHOW_MOSAIC_ACTION, SHOW_LIST_ACTION];
const SHRINK_THUMBNAILS_ACTION: &str = "win.shrink-thumbnails";
const NEW_COLLECTION_ACTION: &str = "win.new-collection";
const NEW_SUBCOLLECTION_ACTION: &str = "win.new-subcollection";
const RENAME_COLLECTION_ACTION: &str = "win.rename-collection";
const CUSTOMIZE_COLLECTION_ACTION: &str = "win.customize-collection";
const TOGGLE_DUPLICATE_SKIPPING_ACTION: &str = "win.toggle-duplicate-skipping";
const MOVE_COLLECTION_ACTION: &str = "win.move-collection";
const TOGGLE_FAVORITE_ACTION: &str = "win.toggle-favorite";
const RENAME_TAG_ACTION: &str = "win.rename-tag";
const OPEN_PREVIEW_ACTION: &str = "win.open-preview";
const OPEN_WITH_ACTION: &str = "win.open-with";
const SHOW_IN_FILES_ACTION: &str = "win.show-in-files";
const SET_WALLPAPER_ACTION: &str = "win.set-wallpaper";
const FIND_SIMILAR_ACTION: &str = "win.find-similar";
const ADD_VERSION_ACTION: &str = "win.add-version";
const FALLBACK_SCREEN: (u32, u32) = (1920, 1080);
const RENAME_ASSET_ACTION: &str = "win.rename-asset";
const ADD_TAG_ACTION: &str = "win.add-tag";
const ADD_TO_COLLECTION_ACTION: &str = "win.add-to-collection";
const MOVE_TO_COLLECTION_ACTION: &str = "win.move-to-collection";
const GO_TO_ACTION: &str = "win.go-to";
const MOST_FRAMES_OF_A_PANEL: u32 = 120;
const NEXT_BACKGROUND_ACTION: &str = "win.next-background";
const REMOVE_FROM_COLLECTION_ACTION: &str = "win.remove-from-collection";
const REMOVE_FROM_ALL_COLLECTIONS_ACTION: &str = "win.remove-from-all-collections";
const TRASH_SELECTED_ACTION: &str = "win.trash-selected";
const RESTORE_SELECTED_ACTION: &str = "win.restore-selected";
const EMPTY_TRASH_ACTION: &str = "win.empty-trash";
const EMPTY_TRASH_RESPONSE: &str = "empty";
const SKIP_DUPLICATES_RESPONSE: &str = "skip-duplicates";
const DELETE_TAG_ACTION: &str = "win.delete-tag";
const NEW_SUB_TAG_ACTION: &str = "win.new-sub-tag";
const MOVE_TAG_ACTION: &str = "win.move-tag";
const MERGE_TAG_ACTION: &str = "win.merge-tag";
const NEW_SMART_COLLECTION_ACTION: &str = "win.new-smart-collection";
const EDIT_SMART_COLLECTION_ACTION: &str = "win.edit-smart-collection";
const DELETE_SMART_COLLECTION_ACTION: &str = "win.delete-smart-collection";
const DELETE_COLLECTION_ACTION: &str = "win.delete-collection";
const EXPORT_COLLECTION_ACTION: &str = "win.export-collection";
const UNDO_ACTION: &str = "win.undo";
const REDO_ACTION: &str = "win.redo";
const CLOSE_WINDOW_ACTION: &str = "win.close-window";
const PREFERENCES_ACTION: &str = "win.preferences";
const LIBRARY_INFO_ACTION: &str = "win.library-info";
const BACK_UP_LIBRARY_ACTION: &str = "win.back-up-library";
const RESTORE_BACKUP_ACTION: &str = "win.restore-backup";
const OPEN_RECENT_LIBRARY_ACTION: &str = "win.open-recent-library";
const CLEAR_RECENT_LIBRARIES_ACTION: &str = "win.clear-recent-libraries";
const LIBRARY_ENTRIES: i32 = 3;
const RECENT_LIBRARIES_POSITION: i32 = 2;
const WELCOME_MINIMUM_HEIGHT: i32 = 480;
const LIBRARY_MINIMUM_HEIGHT: i32 = 294;
const SEARCH_ACTION: &str = "win.search";
const COPY_SELECTED_ACTION: &str = "win.copy-selected";
const PASTE_ACTION: &str = "win.paste";
const PASTE_AND_ANNOTATE_ACTION: &str = "win.paste-and-annotate";
const CAPTURE_ACTION: &str = "win.capture";
const TYPING_CHECK_DELAY: std::time::Duration = std::time::Duration::from_millis(400);
const CAPTURE_SETTLE: std::time::Duration = std::time::Duration::from_millis(350);
const LONGEST_WALLPAPER_NAME: usize = 200;
const LARGEST_CAPTURE_SIDE: i32 = 8000;
const WARMED_RENDERINGS: usize = 8;
const EXPORT_SELECTED_ACTION: &str = "win.export-selected";
const EXPORT_SELECTED_AS_ACTION: &str = "win.export-selected-as";
const SELECT_ALL_ACTION: &str = "win.select-all";
const ANNOTATE_ACTION: &str = "win.annotate";
const SHOW_ORIGINAL_ACTION: &str = "win.show-original";
const IMPORT_ACTIONS: [&str; 3] = [IMPORT_FILES_ACTION, IMPORT_FOLDER_ACTION, PASTE_ACTION];
const SECONDS_PER_DAY: u64 = 24 * 60 * 60;
const COLOR_BATCH: usize = 50;
const ANALYSED_AT_ONCE: usize = 4;
const CONVERTED_AT_ONCE: usize = 3;
const MOST_SIMILAR_SHOWN: usize = 50;
const OPEN_LIBRARY_ACTIONS: [&str; 36] = [
    NEXT_BACKGROUND_ACTION,
    GO_TO_ACTION,
    BACK_UP_LIBRARY_ACTION,
    PASTE_AND_ANNOTATE_ACTION,
    ANNOTATE_ACTION,
    SHOW_ORIGINAL_ACTION,
    SET_WALLPAPER_ACTION,
    ADD_VERSION_ACTION,
    FIND_SIMILAR_ACTION,
    SEARCH_ACTION,
    LIBRARY_INFO_ACTION,
    UNDO_ACTION,
    REDO_ACTION,
    CLOSE_LIBRARY_ACTION,
    IMPORT_FILES_ACTION,
    IMPORT_FOLDER_ACTION,
    PASTE_ACTION,
    ENLARGE_THUMBNAILS_ACTION,
    SHRINK_THUMBNAILS_ACTION,
    NEW_COLLECTION_ACTION,
    NEW_SUBCOLLECTION_ACTION,
    RENAME_COLLECTION_ACTION,
    CUSTOMIZE_COLLECTION_ACTION,
    TOGGLE_DUPLICATE_SKIPPING_ACTION,
    MOVE_COLLECTION_ACTION,
    DELETE_COLLECTION_ACTION,
    EXPORT_COLLECTION_ACTION,
    TOGGLE_FAVORITE_ACTION,
    RENAME_TAG_ACTION,
    DELETE_TAG_ACTION,
    NEW_SUB_TAG_ACTION,
    MOVE_TAG_ACTION,
    MERGE_TAG_ACTION,
    NEW_SMART_COLLECTION_ACTION,
    EDIT_SMART_COLLECTION_ACTION,
    DELETE_SMART_COLLECTION_ACTION,
];

const ACTIONS_OUT_OF_REACH_WHILE_EDITING: [&str; 17] = [
    RESTORE_BACKUP_ACTION,
    COPY_SELECTED_ACTION,
    SELECT_ALL_ACTION,
    TRASH_SELECTED_ACTION,
    RESTORE_SELECTED_ACTION,
    EMPTY_TRASH_ACTION,
    EXPORT_SELECTED_ACTION,
    EXPORT_SELECTED_AS_ACTION,
    OPEN_WITH_ACTION,
    SHOW_IN_FILES_ACTION,
    OPEN_PREVIEW_ACTION,
    RENAME_ASSET_ACTION,
    ADD_TAG_ACTION,
    ADD_TO_COLLECTION_ACTION,
    MOVE_TO_COLLECTION_ACTION,
    REMOVE_FROM_COLLECTION_ACTION,
    REMOVE_FROM_ALL_COLLECTIONS_ACTION,
];
const LIBRARY_CHOICE_ACTIONS: [&str; 3] = [
    CREATE_LIBRARY_ACTION,
    OPEN_LIBRARY_ACTION,
    OPEN_RECENT_LIBRARY_ACTION,
];

pub(crate) const IMAGE_MIME_TYPES: [&str; 27] = [
    "image/svg+xml",
    "image/png",
    "image/jpeg",
    "image/webp",
    "image/avif",
    "image/heic",
    "image/heif",
    "image/jxl",
    "image/gif",
    "image/tiff",
    "image/bmp",
    "image/vnd.microsoft.icon",
    "image/x-icon",
    "image/vnd.adobe.photoshop",
    "application/x-krita",
    "image/openraster",
    "image/x-icns",
    "image/svg+xml-compressed",
    "image/x-tga",
    "image/vnd.ms-dds",
    "image/qoi",
    "image/x-exr",
    "image/vnd.radiance",
    "image/x-xcf",
    "application/pdf",
    "image/x-eps",
    "application/illustrator",
];

const CLOSE_RESPONSE: &str = "close";
const CAPTURE_TAG: &str = "capture";
const DEFAULT_VECTOR_EXPORT_PIXELS: u32 = 512;
const OPEN_ANOTHER_RESPONSE: &str = "open-another";
const RETRY_RESPONSE: &str = "retry";
const REPAIR_RESPONSE: &str = "repair";
const MERGE_RESPONSE: &str = "merge";
const DELETE_RESPONSE: &str = "delete";
const KEEP_SUB_TAGS_RESPONSE: &str = "keep-sub-tags";

#[derive(Debug, Clone, Copy)]
pub enum ToastOffer {
    Undo(ChangeStamp),
    Redo(ChangeStamp),
}

enum ReopeningChoice {
    Retry,
    OpenAnother,
    Dismiss,
}

#[derive(Clone, Copy)]
enum FollowSelection {
    Yes,
    No,
}

type Copying = (Vec<AssetId>, Option<gdk::ContentProvider>);

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use adw::subclass::prelude::*;
    use gtk::prelude::*;
    use gtk::{gio, glib};
    use pigoune_core::{AssetFilter, AssetView, ChangeStamp, Dimensions, Library};

    use crate::asset_details::{PigouneAssetDetails, UnsavedTexts};
    use crate::asset_grid::PigouneAssetGrid;
    use crate::hand_order::{MOVE_EARLIER_ACTION, MOVE_LATER_ACTION};
    use std::rc::Rc;

    use crate::asset_preview::PigouneAssetPreview;
    use crate::editor::PigouneEditor;
    use crate::flatpak_updates::FlatpakUpdates;
    use crate::grid_header::PigouneGridHeader;
    use crate::preview_flight::PigounePreviewFlight;
    use crate::query_pills::PigouneQueryPills;
    use crate::sidebar::PigouneSidebar;
    use crate::update_news::UpdateNews;

    use super::{
        ADD_TAG_ACTION, ADD_TO_COLLECTION_ACTION, ADD_VERSION_ACTION, ANNOTATE_ACTION,
        BACK_UP_LIBRARY_ACTION, CAPTURE_ACTION, CLEAR_RECENT_LIBRARIES_ACTION,
        CLOSE_LIBRARY_ACTION, CLOSE_WINDOW_ACTION, COPY_SELECTED_ACTION, CREATE_LIBRARY_ACTION,
        CUSTOMIZE_COLLECTION_ACTION, DELETE_COLLECTION_ACTION, DELETE_SMART_COLLECTION_ACTION,
        DELETE_TAG_ACTION, EDIT_SMART_COLLECTION_ACTION, EMPTY_TRASH_ACTION,
        ENLARGE_THUMBNAILS_ACTION, EXPORT_COLLECTION_ACTION, EXPORT_SELECTED_ACTION,
        EXPORT_SELECTED_AS_ACTION, FIND_SIMILAR_ACTION, GO_TO_ACTION, IMPORT_FILES_ACTION,
        IMPORT_FOLDER_ACTION, LIBRARY_INFO_ACTION, MERGE_TAG_ACTION, MOVE_COLLECTION_ACTION,
        MOVE_TAG_ACTION, MOVE_TO_COLLECTION_ACTION, NEW_COLLECTION_ACTION,
        NEW_SMART_COLLECTION_ACTION, NEW_SUB_TAG_ACTION, NEW_SUBCOLLECTION_ACTION,
        NEXT_BACKGROUND_ACTION, OPEN_LIBRARY_ACTION, OPEN_PREVIEW_ACTION,
        OPEN_RECENT_LIBRARY_ACTION, OPEN_WITH_ACTION, PASTE_ACTION, PASTE_AND_ANNOTATE_ACTION,
        PREFERENCES_ACTION, REDO_ACTION, REMOVE_FROM_ALL_COLLECTIONS_ACTION,
        REMOVE_FROM_COLLECTION_ACTION, RENAME_ASSET_ACTION, RENAME_COLLECTION_ACTION,
        RENAME_TAG_ACTION, RESTORE_BACKUP_ACTION, RESTORE_SELECTED_ACTION, SEARCH_ACTION,
        SELECT_ALL_ACTION, SET_WALLPAPER_ACTION, SHOW_GRID_ACTION, SHOW_IN_FILES_ACTION,
        SHOW_LIST_ACTION, SHOW_MOSAIC_ACTION, SHOW_ORIGINAL_ACTION, SHRINK_THUMBNAILS_ACTION,
        TOGGLE_DUPLICATE_SKIPPING_ACTION, TOGGLE_FAVORITE_ACTION, TRASH_SELECTED_ACTION,
        ToastOffer, UNDO_ACTION, collection_parameter, smart_collection_parameter, tag_parameter,
    };

    #[derive(Debug, Default, gtk::CompositeTemplate)]
    #[template(resource = "/io/github/gor3pig/Pigoune/ui/window.ui")]
    pub struct PigouneWindow {
        #[template_child]
        pub window_title: TemplateChild<adw::WindowTitle>,
        #[template_child]
        pub library_libraries_section: TemplateChild<gio::Menu>,
        pub recent_menu: gio::Menu,
        #[template_child]
        pub primary_menu: TemplateChild<gio::Menu>,
        #[template_child]
        pub library_menu_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub go_to_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub welcome_menu_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub welcome_recent_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub welcome_recent_list: TemplateChild<gtk::ListBox>,
        #[template_child]
        pub welcome_recent_count: TemplateChild<gtk::Label>,
        pub welcome_recent_paths: RefCell<Vec<String>>,
        #[template_child]
        pub stack: TemplateChild<gtk::Stack>,
        #[template_child]
        pub import_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub history_buttons: TemplateChild<gtk::Box>,
        #[template_child]
        pub undo_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub redo_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub toast_overlay: TemplateChild<adw::ToastOverlay>,
        #[template_child]
        pub drop_hint: TemplateChild<adw::StatusPage>,
        #[template_child]
        pub drop_area: TemplateChild<gtk::Overlay>,
        #[template_child]
        pub library_stack: TemplateChild<gtk::Stack>,
        #[template_child]
        pub trash_banner: TemplateChild<adw::Banner>,
        #[template_child]
        pub update_banner: TemplateChild<adw::Banner>,
        pub flatpak_updates: RefCell<Option<Rc<FlatpakUpdates>>>,
        pub pending_reveal: RefCell<Option<crate::search_provider::Reveal>>,
        pub reopening_given_up: Cell<bool>,
        pub pending_import: RefCell<Vec<std::path::PathBuf>>,
        pub analysing_colors: Cell<bool>,
        pub analysis_is_followed: Cell<bool>,
        pub library_info: glib::WeakRef<super::PigouneLibraryInfoDialog>,
        pub reading_image_text: Cell<bool>,
        pub refreshes_after_typing: Cell<bool>,
        pub image_text_requested: Cell<bool>,
        pub image_text_setting_uses: Cell<u32>,
        pub power_monitor: OnceCell<gio::PowerProfileMonitor>,
        pub is_saving_power: Cell<bool>,
        pub image_text_setup: RefCell<Option<pigoune_core::OcrSetup>>,
        pub image_text_reader_checked: Cell<bool>,
        pub checking_image_text_reader: Cell<bool>,
        pub is_invited_to_read_images: Cell<bool>,
        pub search_notice: OnceCell<crate::image_text_invitation::NoticeWidgets>,
        pub image_texts_out_of_reach: Cell<u64>,
        pub slow_image_texts: RefCell<std::collections::HashSet<pigoune_core::AssetId>>,
        pub image_text_broke_down: Cell<bool>,
        pub images_not_drawn: RefCell<std::collections::HashSet<pigoune_core::AssetId>>,
        pub rebuilding_thumbnails: Cell<Option<u32>>,
        pub activity: crate::analysis_pace::Activity,
        pub finished: crate::finished_analyses::FinishedAnalyses,
        pub analysis_requested: Cell<bool>,
        pub colors_to_show: Cell<bool>,
        pub texts_to_show: Cell<bool>,
        pub library_generation: Cell<u32>,
        pub library_actions_enabled: Cell<bool>,
        pub sort_actions: RefCell<Option<crate::hand_order::SortActions>>,
        pub importing: Cell<bool>,
        pub capturing: Cell<bool>,
        pub copy_requests: Cell<u32>,
        pub copying: RefCell<Option<super::Copying>>,
        pub draft_question: glib::WeakRef<adw::AlertDialog>,
        pub item_draft_question: glib::WeakRef<adw::AlertDialog>,
        pub import_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
        pub leave_confirmed: Cell<bool>,
        pub unsaved_texts_told: RefCell<Option<UnsavedTexts>>,
        pub warming: RefCell<Option<glib::JoinHandle<()>>>,
        pub update_news: RefCell<Option<UpdateNews>>,
        pub view_places: RefCell<crate::view_places::ViewPlaces>,
        pub recent_collections: RefCell<Vec<pigoune_core::CollectionId>>,
        #[template_child]
        pub asset_grid: TemplateChild<PigouneAssetGrid>,
        #[template_child]
        pub asset_details: TemplateChild<PigouneAssetDetails>,
        #[template_child]
        pub details_view: TemplateChild<adw::ToolbarView>,
        #[template_child]
        pub window_stack: TemplateChild<gtk::Stack>,
        #[template_child]
        pub asset_preview: TemplateChild<PigouneAssetPreview>,
        #[template_child]
        pub editor: TemplateChild<PigouneEditor>,
        #[template_child]
        pub preview_flight: TemplateChild<PigounePreviewFlight>,
        #[template_child]
        pub sidebar: TemplateChild<PigouneSidebar>,
        #[template_child]
        pub sidebar_split: TemplateChild<adw::OverlaySplitView>,
        #[template_child]
        pub details_split: TemplateChild<adw::OverlaySplitView>,
        #[template_child]
        pub grid_header: TemplateChild<PigouneGridHeader>,
        #[template_child]
        pub query_pills: TemplateChild<PigouneQueryPills>,
        pub current_view: Cell<AssetView>,
        pub view_chosen_by_click: Cell<bool>,
        pub browsing_selection: Cell<bool>,
        pub settings: OnceCell<gio::Settings>,
        pub library: RefCell<Option<Library>>,
        pub screen: Cell<Option<Dimensions>>,
        pub fresh_change: Cell<Option<ChangeStamp>>,
        pub view_to_restore: Cell<Option<(ChangeStamp, AssetView)>>,
        pub counts_refresh: RefCell<Option<glib::SourceId>>,
        pub search_query: RefCell<String>,
        pub filters: RefCell<AssetFilter>,
        pub hovered_drop: Cell<Option<(AssetView, bool)>>,
        pub undo_toast: RefCell<Option<(adw::Toast, ToastOffer)>>,
    }

    fn install_view_actions(class: &mut <PigouneWindow as ObjectSubclass>::Class) {
        class.install_action(SHOW_GRID_ACTION, None, |window, _, _| {
            window.choose_view_mode("grid");
        });
        class.install_action(SHOW_MOSAIC_ACTION, None, |window, _, _| {
            window.choose_view_mode("mosaic");
        });
        class.install_action(SHOW_LIST_ACTION, None, |window, _, _| {
            window.choose_view_mode("list");
        });
    }

    fn install_library_actions(class: &mut <PigouneWindow as ObjectSubclass>::Class) {
        class.install_action_async(ADD_VERSION_ACTION, None, |window, _, _| async move {
            window.choose_a_new_version().await;
        });
        class.install_action(MOVE_EARLIER_ACTION, None, |window, _, _| {
            window.move_selected_by_hand(false);
        });
        class.install_action(MOVE_LATER_ACTION, None, |window, _, _| {
            window.move_selected_by_hand(true);
        });
        class.install_action(LIBRARY_INFO_ACTION, None, |window, _, _| {
            window.show_library_info();
        });
        class.install_action(BACK_UP_LIBRARY_ACTION, None, |window, _, _| {
            window.show_backup_dialog();
        });
        class.install_action(RESTORE_BACKUP_ACTION, None, |window, _, _| {
            window.show_restore_dialog();
        });
    }

    fn install_collection_actions(class: &mut <PigouneWindow as ObjectSubclass>::Class) {
        class.install_action_async(
            EXPORT_COLLECTION_ACTION,
            Some(glib::VariantTy::STRING),
            |window, _, parameter| async move {
                if let Some(id) = collection_parameter(parameter.as_ref()) {
                    window.export_collection(id).await;
                }
            },
        );
        class.install_action(
            DELETE_COLLECTION_ACTION,
            Some(glib::VariantTy::STRING),
            |window, _, parameter| {
                if let Some(id) = collection_parameter(parameter) {
                    window.ask_collection_deletion(id);
                }
            },
        );
        class.install_action(NEW_COLLECTION_ACTION, None, |window, _, _| {
            window.ask_new_collection(None);
        });
        class.install_action(
            NEW_SUBCOLLECTION_ACTION,
            Some(glib::VariantTy::STRING),
            |window, _, parameter| {
                if let Some(parent) = collection_parameter(parameter) {
                    window.ask_new_collection(Some(parent));
                }
            },
        );
        class.install_action(
            RENAME_COLLECTION_ACTION,
            Some(glib::VariantTy::STRING),
            |window, _, parameter| {
                if let Some(id) = collection_parameter(parameter) {
                    window.ask_collection_name(id);
                }
            },
        );
        class.install_action(
            CUSTOMIZE_COLLECTION_ACTION,
            Some(glib::VariantTy::STRING),
            |window, _, parameter| {
                if let Some(id) = collection_parameter(parameter) {
                    window.ask_collection_look(id);
                }
            },
        );
        class.install_action(
            TOGGLE_DUPLICATE_SKIPPING_ACTION,
            Some(glib::VariantTy::STRING),
            |window, _, parameter| {
                if let Some(id) = collection_parameter(parameter) {
                    window.toggle_duplicate_skipping(id);
                }
            },
        );
        class.install_action(
            MOVE_COLLECTION_ACTION,
            Some(glib::VariantTy::STRING),
            |window, _, parameter| {
                if let Some(id) = collection_parameter(parameter) {
                    window.ask_collection_parent(id);
                }
            },
        );
    }

    fn install_smart_collection_actions(class: &mut <PigouneWindow as ObjectSubclass>::Class) {
        class.install_action(NEW_SMART_COLLECTION_ACTION, None, |window, _, _| {
            window.ask_new_smart_collection();
        });
        class.install_action(
            EDIT_SMART_COLLECTION_ACTION,
            Some(glib::VariantTy::STRING),
            |window, _, parameter| {
                if let Some(collection) = smart_collection_parameter(parameter) {
                    window.ask_smart_collection_changes(collection);
                }
            },
        );
        class.install_action(
            DELETE_SMART_COLLECTION_ACTION,
            Some(glib::VariantTy::STRING),
            |window, _, parameter| {
                if let Some(collection) = smart_collection_parameter(parameter) {
                    window.ask_smart_collection_deletion(collection);
                }
            },
        );
    }

    fn install_asset_actions(class: &mut <PigouneWindow as ObjectSubclass>::Class) {
        class.install_action(TOGGLE_FAVORITE_ACTION, None, |window, _, _| {
            window.toggle_favorite();
        });
        class.install_action(TRASH_SELECTED_ACTION, None, |window, _, _| {
            window.trash_selected();
        });
        class.install_action(RESTORE_SELECTED_ACTION, None, |window, _, _| {
            window.restore_selected();
        });
        class.install_action(EMPTY_TRASH_ACTION, None, |window, _, _| {
            window.ask_to_empty_trash();
        });
        class.install_action(UNDO_ACTION, None, |window, _, _| {
            window.undo();
        });
        class.install_action(REDO_ACTION, None, |window, _, _| {
            window.redo();
        });
        class.install_action(CLOSE_WINDOW_ACTION, None, |window, _, _| {
            window.close();
        });
        class.install_action_async(COPY_SELECTED_ACTION, None, |window, _, _| async move {
            window.copy_selected().await;
        });
        class.install_action_async(PASTE_ACTION, None, |window, _, _| async move {
            window.paste().await;
        });
        class.install_action_async(CAPTURE_ACTION, None, |window, _, _| async move {
            window.capture_screenshot().await;
        });
        class.install_action_async(PASTE_AND_ANNOTATE_ACTION, None, |window, _, _| async move {
            window.paste_and_annotate().await;
        });
        class.install_action(SELECT_ALL_ACTION, None, |window, _, _| {
            window.select_all();
        });
        class.install_action_async(EXPORT_SELECTED_ACTION, None, |window, _, _| async move {
            window.export_selected().await;
        });
        class.install_action(EXPORT_SELECTED_AS_ACTION, None, |window, _, _| {
            window.export_selected_as();
        });
        class.install_action_async(OPEN_WITH_ACTION, None, |window, _, _| async move {
            window.open_selected_with().await;
        });
        class.install_action_async(ANNOTATE_ACTION, None, |window, _, _| async move {
            window.annotate_selected().await;
        });
        class.install_action_async(SHOW_ORIGINAL_ACTION, None, |window, _, _| async move {
            window.show_selected_original().await;
        });
        class.install_action_async(SHOW_IN_FILES_ACTION, None, |window, _, _| async move {
            window.show_selected_in_files().await;
        });
        class.install_action_async(SET_WALLPAPER_ACTION, None, |window, _, _| async move {
            window.prepare_selected_as_wallpaper().await;
        });
        class.install_action(FIND_SIMILAR_ACTION, None, |window, _, _| {
            window.after_menu_closes(super::PigouneWindow::find_similar_to_selected);
        });
        class.install_action(OPEN_PREVIEW_ACTION, None, |window, _, _| {
            window.after_menu_closes(|window| window.open_preview(None));
        });
        class.install_action(RENAME_ASSET_ACTION, None, |window, _, _| {
            window.after_menu_closes(super::PigouneWindow::start_renaming_selected);
        });
        class.install_action(ADD_TAG_ACTION, None, |window, _, _| {
            if window.can_organize_selection() {
                window.after_menu_closes(super::PigouneWindow::start_adding_a_tag);
            }
        });
        class.install_action(ADD_TO_COLLECTION_ACTION, None, |window, _, _| {
            window.after_menu_closes(super::PigouneWindow::ask_collection_for_selected);
        });
        class.install_action(NEXT_BACKGROUND_ACTION, None, |window, _, _| {
            window.show_next_background();
        });
        class.install_action(GO_TO_ACTION, None, |window, _, _| {
            window.after_menu_closes(super::PigouneWindow::ask_where_to_go);
        });
        class.install_action(MOVE_TO_COLLECTION_ACTION, None, |window, _, _| {
            window.after_menu_closes(super::PigouneWindow::ask_collection_to_move_selected);
        });
        class.install_action(REMOVE_FROM_ALL_COLLECTIONS_ACTION, None, |window, _, _| {
            window.unclassify_selected();
        });
        class.install_action(
            REMOVE_FROM_COLLECTION_ACTION,
            Some(glib::VariantTy::STRING),
            |window, _, parameter| {
                if let Some(collection) = collection_parameter(parameter) {
                    window.remove_selected_from_collection(collection);
                }
            },
        );
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigouneWindow {
        const NAME: &'static str = "PigouneWindow";
        type Type = super::PigouneWindow;
        type ParentType = adw::ApplicationWindow;

        fn class_init(class: &mut Self::Class) {
            PigouneAssetGrid::ensure_type();
            PigouneAssetDetails::ensure_type();
            PigouneAssetPreview::ensure_type();
            PigouneEditor::ensure_type();
            PigounePreviewFlight::ensure_type();
            PigouneSidebar::ensure_type();
            PigouneGridHeader::ensure_type();
            PigouneQueryPills::ensure_type();
            class.bind_template();
            class.install_action(CREATE_LIBRARY_ACTION, None, |window, _, _| {
                window.show_new_library_dialog();
            });
            class.install_action_async(OPEN_LIBRARY_ACTION, None, |window, _, _| async move {
                window.choose_library_to_open().await;
            });
            class.install_action(SEARCH_ACTION, None, |window, _, _| {
                window.start_searching();
            });
            class.install_action(PREFERENCES_ACTION, None, |window, _, _| {
                window.show_preferences();
            });
            class.install_action(CLEAR_RECENT_LIBRARIES_ACTION, None, |window, _, _| {
                window.forget_recent_libraries(&[]);
            });
            class.install_action(
                OPEN_RECENT_LIBRARY_ACTION,
                Some(glib::VariantTy::STRING),
                |window, _, parameter| {
                    if let Some(path) = parameter.and_then(glib::Variant::get::<String>) {
                        window.open_recent_library(&path);
                    }
                },
            );
            class.install_action(CLOSE_LIBRARY_ACTION, None, |window, _, _| {
                window.close_library_if_allowed();
            });
            class.install_action_async(IMPORT_FILES_ACTION, None, |window, _, _| async move {
                window.choose_files_to_import().await;
            });
            class.install_action_async(IMPORT_FOLDER_ACTION, None, |window, _, _| async move {
                window.choose_folders_to_import().await;
            });
            class.install_action(ENLARGE_THUMBNAILS_ACTION, None, |window, _, _| {
                window.imp().asset_grid.enlarge_tiles();
            });
            class.install_action(SHRINK_THUMBNAILS_ACTION, None, |window, _, _| {
                window.imp().asset_grid.shrink_tiles();
            });
            class.install_action(
                RENAME_TAG_ACTION,
                Some(glib::VariantTy::STRING),
                |window, _, parameter| {
                    if let Some(tag) = tag_parameter(parameter) {
                        window.ask_tag_name(tag);
                    }
                },
            );
            class.install_action(
                NEW_SUB_TAG_ACTION,
                Some(glib::VariantTy::STRING),
                |window, _, parameter| {
                    if let Some(tag) = tag_parameter(parameter) {
                        window.ask_sub_tag_name(tag);
                    }
                },
            );
            class.install_action(
                MOVE_TAG_ACTION,
                Some(glib::VariantTy::STRING),
                |window, _, parameter| {
                    if let Some(tag) = tag_parameter(parameter) {
                        window.ask_tag_parent(tag);
                    }
                },
            );
            class.install_action(
                MERGE_TAG_ACTION,
                Some(glib::VariantTy::STRING),
                |window, _, parameter| {
                    if let Some(tag) = tag_parameter(parameter) {
                        window.ask_tag_to_merge_into(tag);
                    }
                },
            );
            install_smart_collection_actions(class);
            class.install_action(
                DELETE_TAG_ACTION,
                Some(glib::VariantTy::STRING),
                |window, _, parameter| {
                    if let Some(tag) = tag_parameter(parameter) {
                        window.ask_tag_deletion(tag);
                    }
                },
            );
            install_asset_actions(class);
            install_collection_actions(class);
            install_view_actions(class);
            install_library_actions(class);
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for PigouneWindow {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().set_library_actions_enabled(false);
            self.obj().accept_dropped_files();
            self.obj().explain_refused_import_shortcuts();
            self.obj().follow_welcome_recent_list();
            self.obj().follow_page_height();
            self.obj().watch_for_updates();
            self.obj().follow_screen();
            self.obj().connect_history_buttons();
            self.obj().describe_the_header_on_hover();
            self.obj().install_theme_selectors();
            crate::default_answer::hold_the_keyboard(&*self.obj());
            self.obj().take_the_keyboard_back_from_dialogs();
            crate::held_keys::act_once_when_held(self.obj().upcast_ref());
        }
    }

    impl WidgetImpl for PigouneWindow {}

    impl WindowImpl for PigouneWindow {
        fn close_request(&self) -> glib::Propagation {
            if self.obj().stays_for_unsaved_texts() && !self.leave_confirmed.get() {
                return glib::Propagation::Stop;
            }
            if !self.leave_confirmed.get()
                && (self.obj().needs_leave_confirmation() || !self.obj().keep_draft())
            {
                let window = self.obj().clone();
                glib::spawn_future_local(async move {
                    if window.confirm_leaving().await {
                        window.close_without_asking();
                    }
                });
                return glib::Propagation::Stop;
            }
            self.obj().keep_draft();
            self.obj().save_window_state();
            let decision = self.parent_close_request();
            if decision.is_proceed() {
                self.obj().release_library();
            }
            decision
        }
    }

    impl ApplicationWindowImpl for PigouneWindow {}
    impl AdwApplicationWindowImpl for PigouneWindow {}
}

#[derive(Clone, Copy)]
enum ImageOrigin {
    Pasted,
    Dropped,
}

struct ImageToImport<'a> {
    origin: ImageOrigin,
    name: &'a str,
    extension: &'a str,
    bytes: &'a [u8],
    address: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct LibraryToken {
    root: PathBuf,
    generation: u32,
}

struct CaptureGuard {
    window: PigouneWindow,
}

impl Drop for CaptureGuard {
    fn drop(&mut self) {
        self.window.imp().capturing.set(false);
    }
}

struct ImportGuard {
    window: PigouneWindow,
    token: LibraryToken,
}

impl Drop for ImportGuard {
    fn drop(&mut self) {
        self.window.imp().importing.set(false);
        self.window.set_importing(false);
        self.window.show_waiting_reveal_later();
    }
}

glib::wrapper! {
    pub struct PigouneWindow(ObjectSubclass<imp::PigouneWindow>)
        @extends adw::ApplicationWindow, gtk::ApplicationWindow, gtk::Window, gtk::Widget,
        @implements gio::ActionGroup, gio::ActionMap, gtk::Accessible, gtk::Buildable,
            gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager;
}

impl PigouneWindow {
    pub fn new(application: &adw::Application, settings: gio::Settings) -> Self {
        crate::search_provider::close_kept_library();
        let window: Self = glib::Object::builder()
            .property("application", application)
            .build();
        window.restore_window_state(&settings);
        window.bind_grid_settings(&settings);
        window.imp().asset_details.bind_sections(&settings);
        window.imp().editor.bind_settings(&settings);
        window
            .imp()
            .asset_grid
            .link_size_adjustment(&window.imp().grid_header.size_adjustment());
        window.follow_list_columns(&settings);
        window
            .imp()
            .asset_grid
            .bind_property("view-mode", &*window.imp().grid_header, "listing")
            .transform_to(|_, mode: String| Some(mode == crate::asset_grid::LIST_MODE))
            .sync_create()
            .build();
        window
            .imp()
            .asset_grid
            .bind_property("view-mode", &*window.imp().grid_header, "mosaic")
            .transform_to(|_, mode: String| Some(mode == crate::asset_grid::MOSAIC_MODE))
            .sync_create()
            .build();
        settings
            .bind(
                settings::SHOW_DETAILS,
                &window.imp().grid_header.details_button(),
                "active",
            )
            .get()
            .build();
        for (key, property) in [
            (settings::SORT_CRITERION, "sort-criterion"),
            (settings::SORT_REVERSED, "sort-reversed"),
            (settings::VIEW_MODE, "view-mode"),
            (settings::LIST_THUMBNAIL_SIZE, "list-thumbnail-size"),
            (settings::MOSAIC_SIZE, "mosaic-size"),
            (settings::MOSAIC_SPACING, "mosaic-spacing"),
            (settings::LIST_DENSITY, "list-density"),
        ] {
            settings
                .bind(key, &*window.imp().asset_grid, property)
                .build();
            if !SORT_KEYS.contains(&key) {
                window.add_action(&settings.create_action(key));
            }
        }
        settings
            .bind(
                settings::PREVIEW_BACKGROUND,
                &*window.imp().asset_preview,
                "background",
            )
            .build();
        window.add_action(&settings.create_action(settings::PREVIEW_BACKGROUND));
        for (key, property) in [
            (settings::PREVIEW_BOUNDS, "show-bounds"),
            (settings::PREVIEW_PIXEL_GRID, "show-pixel-grid"),
            (settings::PREVIEW_DETAILS, "show-details"),
            (settings::PREVIEW_STRIP, "show-strip"),
        ] {
            settings
                .bind(key, &*window.imp().asset_preview, property)
                .build();
            window.add_action(&settings.create_action(key));
        }
        window.describe_selected_asset();
        window.connect_preview();
        window.connect_editor();
        window.follow_sidebar(&settings);
        window.follow_trash_confirmation(&settings);
        window.follow_search();
        window.follow_filters();
        window.offer_export_copies();
        window.follow_details_panel();
        window.follow_sidebar_panel();
        window.type_to_search();
        window.watch_activity();
        window
            .imp()
            .settings
            .set(settings)
            .expect("settings are set only once, at construction");
        window.add_sort_actions();
        window.follow_recent_libraries_limit(window.settings());
        window.follow_image_text_settings(window.settings());
        window.follow_power_saver();
        window.refresh_recent_libraries();
        window
    }

    fn follow_list_columns(&self, settings: &gio::Settings) {
        let grid = &self.imp().asset_grid;
        grid.connect_relations_provider(Rc::new(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or_default]
            move |ids| {
                window
                    .imp()
                    .library
                    .borrow()
                    .as_ref()
                    .and_then(|library| library.relations_of(ids).ok())
                    .unwrap_or_default()
            }
        )));
        let stored: crate::list_layout::StoredLayout = settings.get(settings::LIST_COLUMNS);
        grid.set_list_layout(crate::list_layout::from_stored(&stored));
        grid.connect_list_layout_changed(glib::clone!(
            #[strong]
            settings,
            move |layout| {
                let stored = crate::list_layout::to_stored(layout);
                if let Err(error) = settings.set(settings::LIST_COLUMNS, stored) {
                    glib::g_warning!("pigoune", "the list columns were not saved: {error}");
                }
            }
        ));
    }

    fn follow_details_panel(&self) {
        let imp = self.imp();
        imp.grid_header
            .details_button()
            .connect_active_notify(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |button| {
                    window.remember_details_choice(button.is_active());
                    window.update_details_panel();
                }
            ));
        imp.details_split.connect_collapsed_notify(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |split| window.fold_details_panel(split.is_collapsed())
        ));
        imp.details_split.connect_show_sidebar_notify(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |split| {
                let button = &window.imp().grid_header.details_button();
                if button.is_visible() && button.is_active() != split.shows_sidebar() {
                    button.set_active(split.shows_sidebar());
                }
            }
        ));
    }

    fn remember_details_choice(&self, shown: bool) {
        let imp = self.imp();
        let user_toggle = imp.grid_header.details_button().is_visible();
        if user_toggle
            && !imp.details_split.is_collapsed()
            && let Some(settings) = imp.settings.get()
        {
            settings::store_bool(settings, settings::SHOW_DETAILS, shown);
        }
    }

    fn fold_details_panel(&self, collapsed: bool) {
        let shown = !collapsed
            && self
                .imp()
                .settings
                .get()
                .is_some_and(|settings| settings.boolean(settings::SHOW_DETAILS));
        self.imp().grid_header.details_button().set_active(shown);
        self.update_details_panel();
    }

    fn follow_sidebar_panel(&self) {
        let imp = self.imp();
        imp.sidebar_split
            .bind_property("show-sidebar", &imp.grid_header.sidebar_button(), "active")
            .bidirectional()
            .sync_create()
            .build();
        imp.sidebar_split
            .connect_collapsed_notify(|split| split.set_show_sidebar(!split.is_collapsed()));
    }

    fn close_folded_sidebar(&self) {
        let split = &self.imp().sidebar_split;
        if split.is_collapsed() {
            split.set_show_sidebar(false);
        }
    }

    fn update_details_panel(&self) {
        let imp = self.imp();
        let button = &imp.grid_header.details_button();
        imp.details_split
            .set_show_sidebar(button.is_visible() && button.is_active());
    }

    fn watch_activity(&self) {
        let activity = self.imp().activity.clone();
        let events = gtk::EventControllerLegacy::new();
        events.set_propagation_phase(gtk::PropagationPhase::Capture);
        events.connect_event(move |_, _| {
            activity.noticed();
            glib::Propagation::Proceed
        });
        self.add_controller(events);
        self.imp().asset_grid.notice_scrolling(&self.imp().activity);
    }

    fn type_to_search(&self) {
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, modifiers| window.start_search_with(key, modifiers)
        ));
        self.add_controller(keys);
    }

    fn start_search_with(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> glib::Propagation {
        let shortcut_modifiers = gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK;
        let typed = key
            .to_unicode()
            .filter(|character| !character.is_control() && !character.is_whitespace());
        let Some(typed) = typed else {
            return glib::Propagation::Proceed;
        };
        if modifiers.intersects(shortcut_modifiers) || !self.can_start_search() {
            return glib::Propagation::Proceed;
        }
        let entry = self.imp().grid_header.search_entry();
        let text = format!("{}{typed}", entry.text());
        self.imp().grid_header.focus_search();
        entry.set_text(&text);
        entry.set_position(-1);
        glib::Propagation::Stop
    }

    fn can_start_search(&self) -> bool {
        let imp = self.imp();
        let library_shown = imp.library.borrow().is_some()
            && imp.stack.visible_child_name().as_deref() == Some(LIBRARY_PAGE)
            && imp.window_stack.visible_child_name().as_deref() == Some(MAIN_PAGE)
            && imp.library_stack.visible_child_name().as_deref() == Some(ASSETS_PAGE);
        let typing_elsewhere = GtkWindowExt::focus(self).is_some_and(|focus| {
            focus.is::<gtk::Text>()
                || focus.is::<gtk::TextView>()
                || focus.ancestor(adw::Dialog::static_type()).is_some()
                || focus.ancestor(gtk::Popover::static_type()).is_some()
        });
        library_shown && !typing_elsewhere
    }

    fn follow_search(&self) {
        let entry = self.imp().grid_header.search_entry();
        entry.connect_search_changed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |entry| window.search(&entry.text())
        ));
        self.imp().query_pills.connect_query_changed(glib::clone!(
            #[weak]
            entry,
            move |query| {
                entry.set_text(&query);
                entry.set_position(-1);
            }
        ));
        entry.connect_activate(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |entry| window.go_to_the_first_result(&entry.text())
        ));
        entry.connect_stop_search(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |entry| {
                entry.set_text("");
                window.search("");
                window.imp().asset_grid.focus_later();
            }
        ));
    }

    fn go_to_the_first_result(&self, typed: &str) {
        self.search(typed);
        let grid = &self.imp().asset_grid;
        if let Some(first) = grid.first_asset() {
            grid.select_asset(first.id());
            grid.focus_selected_later();
        }
    }

    fn warm_annotated_renderings(&self, shown: &[PigouneAssetObject]) {
        let ids: Vec<AssetId> = shown
            .iter()
            .filter(|asset| asset.annotation().is_some())
            .map(PigouneAssetObject::id)
            .take(WARMED_RENDERINGS)
            .collect();
        self.prepare_renderings(ids);
    }

    fn prepare_renderings(&self, ids: Vec<AssetId>) {
        if let Some(previous) = self.imp().warming.take() {
            previous.abort();
        }
        if ids.is_empty() {
            return;
        }
        let window = self.clone();
        let warming = glib::spawn_future_local(async move {
            window.flat_files_for(&ids).await;
        });
        self.imp().warming.replace(Some(warming));
    }

    async fn flat_files_for(&self, ids: &[AssetId]) -> FlatFiles {
        self.flat_files_while(ids, || true).await
    }

    async fn flat_files_while(&self, ids: &[AssetId], is_wanted: impl Fn() -> bool) -> FlatFiles {
        let jobs: Vec<(AssetId, AnnotationRender, PathBuf)> = {
            let library = self.imp().library.borrow();
            let Some(library) = library.as_ref() else {
                return FlatFiles::new();
            };
            let mut renders = library.annotation_renders_among(ids).unwrap_or_default();
            let annotated: Vec<AssetId> = ids
                .iter()
                .copied()
                .filter(|id| renders.contains_key(id))
                .collect();
            let assets = library.assets_among(&annotated).unwrap_or_default();
            annotated
                .iter()
                .filter_map(|id| {
                    let source = readable_original(library, assets.get(id)?)?;
                    Some((*id, renders.remove(id)?, source))
                })
                .collect()
        };
        let mut flats = FlatFiles::new();
        for (id, render, source) in jobs {
            if !is_wanted() {
                break;
            }
            if let Some(file) = annotated_files::ensure(&render, &source, self).await {
                flats.insert(id, file);
            }
        }
        flats
    }

    fn annotations_of(&self, ids: &[AssetId]) -> Option<HashMap<AssetId, String>> {
        let library = self.imp().library.borrow();
        let renders = library.as_ref()?.annotation_renders().ok()?;
        let wanted: HashSet<AssetId> = ids.iter().copied().collect();
        Some(
            renders
                .into_iter()
                .filter(|(id, _)| wanted.contains(id))
                .map(|(id, render)| (id, render.key))
                .collect(),
        )
    }

    fn annotated_since(&self, ids: &[AssetId], before: Option<&HashMap<AssetId, String>>) -> bool {
        self.annotations_of(ids)
            .is_some_and(|now| Some(&now) != before)
    }

    async fn current_flat_files_for(&self, ids: &[AssetId]) -> FlatFiles {
        loop {
            let before = self.annotations_of(ids);
            let flats = self.flat_files_for(ids).await;
            if !self.annotated_since(ids, before.as_ref()) {
                return flats;
            }
        }
    }

    async fn allowed_flat_files_for(
        &self,
        ids: &[AssetId],
        operation: Operation,
    ) -> Option<FlatFiles> {
        let before = self.annotations_of(ids);
        let flats = self.current_flat_files_for(ids).await;
        if self.annotated_since(ids, before.as_ref())
            && !self.output_is_allowed(ids, operation).await
        {
            return None;
        }
        Some(flats)
    }

    fn as_it_is_now(&self, asset: &PigouneAssetObject) -> PigouneAssetObject {
        let library = self.imp().library.borrow();
        let current = library.as_ref().and_then(|library| {
            let annotation = library.annotation_render(asset.id()).ok()?;
            let asset = library.asset(asset.id()).ok().flatten()?;
            Some(asset_object(library, asset, annotation))
        });
        current.unwrap_or_else(|| asset.clone())
    }

    async fn output_source(
        &self,
        asset: &PigouneAssetObject,
    ) -> Result<(PathBuf, bool, (u32, u32)), String> {
        let source = asset
            .readable_source()
            .ok_or_else(|| gettext("The original image is not available"))?;
        let Some(render) = asset.annotation() else {
            let is_vector = asset.asset().format.is_vector();
            let natural = if is_vector && asset.asset().dimensions.is_none() {
                thumbnails::load_detailed(&source, DEFAULT_VECTOR_EXPORT_PIXELS)
                    .await
                    .and_then(|drawn| texture_size(&drawn.texture))
            } else {
                None
            };
            return Ok((
                source,
                is_vector,
                natural.unwrap_or_else(|| natural_size(asset)),
            ));
        };
        let unavailable = || gettext("The annotated image could not be created");
        let file = annotated_files::ensure(render, &source, self)
            .await
            .ok_or_else(unavailable)?;
        let natural = annotated_files::png_size(&file).ok_or_else(unavailable)?;
        Ok((file, false, natural))
    }

    fn exposed_mask_names(&self, ids: &[AssetId]) -> Result<Vec<String>, LibraryError> {
        let library = self.imp().library.borrow();
        let Some(library) = library.as_ref() else {
            return Ok(Vec::new());
        };
        library.names_exposing_masks(ids)
    }

    async fn output_is_allowed(&self, ids: &[AssetId], operation: Operation) -> bool {
        if self.imp().library.borrow().is_none() {
            return false;
        }
        let names = match self.exposed_mask_names(ids) {
            Ok(names) => names,
            Err(error) => {
                self.show_library_error(&error);
                return false;
            }
        };
        names.is_empty()
            || mask_alert::ask(self, &Scope::Images(names), operation, false).await
                == MaskChoice::Continue
    }

    fn offer_export_copies(&self) {
        self.imp().asset_grid.connect_export_copies(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or_default]
            move |assets| {
                let Some(check) = window
                    .imp()
                    .library
                    .borrow()
                    .as_ref()
                    .map(|library| library.check_drag_out(assets))
                else {
                    return DragFiles::None;
                };
                let flats = check.flats;
                let plan = drag_export::plan(assets, check.hidden_mask_names, check.not_ready);
                if let Some(refusal) = &plan.refusal {
                    window.show_toast(&drag_export::refusal_text(refusal));
                    if *refusal == drag_export::Refusal::NotReady {
                        window.prepare_renderings(assets.to_vec());
                    }
                    return DragFiles::None;
                }
                window.files_to_drag(&plan.files, &flats)
            }
        ));
        self.imp()
            .asset_grid
            .connect_dragged_too_early(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move || window.show_toast(&drag_export::too_early_text())
            ));
    }

    fn files_to_drag(&self, assets: &[AssetId], flats: &FlatFiles) -> DragFiles {
        let planned = self.imp().library.borrow().as_ref().map(|library| {
            let plan = library.export_plan(assets, flats)?;
            Ok::<_, LibraryError>((plan, library.root().to_path_buf()))
        });
        match planned {
            Some(Ok((Some(plan), root))) => {
                let given_up = self.imp().asset_grid.drag_given_up();
                Preparation::start(plan, self.drag_reactions(root), given_up)
                    .within(drag_files::longest_hold())
            }
            Some(Err(error)) => {
                self.tell_drag_failure(&error);
                DragFiles::None
            }
            Some(Ok((None, _))) | None => DragFiles::None,
        }
    }

    fn drag_reactions(&self, root: PathBuf) -> Reactions {
        Reactions {
            discard: Box::new(move |copies| pigoune_core::discard_exports(&root, copies)),
            fail: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |error| window.tell_drag_failure(error)
            )),
        }
    }

    fn tell_drag_failure(&self, error: &LibraryError) {
        if matches!(
            error,
            LibraryError::StorageFull | LibraryError::TooManyCopies
        ) {
            self.show_toast(&drag_export::no_room_text(error));
            return;
        }
        glib::g_debug!(
            "pigoune",
            "the files to drag out could not be prepared: {}",
            error_messages::describe(error)
        );
        self.show_toast(&drag_export::preparation_text());
    }

    fn discard_drag_copies(&self, copies: &[PathBuf]) {
        if let Some(library) = self.imp().library.borrow().as_ref() {
            library.discard_export_copies(copies);
        }
    }

    fn forget_copies_kept_inside(&self) {
        let copies = self.imp().asset_grid.take_drag_copies();
        self.discard_drag_copies(&copies);
    }

    fn follow_filters(&self) {
        self.imp()
            .grid_header
            .filter_popover()
            .connect_changed(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move || window.apply_filters()
            ));
    }

    fn apply_filters(&self) {
        let imp = self.imp();
        let filters = imp.grid_header.filter_popover().choice();
        imp.grid_header.show_filter_count(filters.chosen_filters());
        imp.filters.replace(filters);
        let before = self.selected_ids();
        self.refresh_grid();
        self.tell_lost_selection(&before);
        self.schedule_counts_refresh();
    }

    pub fn with_open_library<T>(&self, work: impl FnOnce(&Library) -> T) -> Option<T> {
        self.imp().library.borrow().as_ref().map(work)
    }

    fn search(&self, query: &str) {
        let imp = self.imp();
        if *imp.search_query.borrow() == query {
            return;
        }
        imp.search_query.replace(query.to_owned());
        if query.trim().is_empty() {
            self.forget_the_invitation();
        }
        imp.view_chosen_by_click.set(false);
        imp.query_pills.show_query(query);
        let before = self.selected_ids();
        self.refresh_grid();
        self.tell_lost_selection(&before);
        self.schedule_counts_refresh();
    }

    fn schedule_counts_refresh(&self) {
        let imp = self.imp();
        if let Some(pending) = imp.counts_refresh.take() {
            pending.remove();
        }
        let window = self.downgrade();
        let pending = glib::timeout_add_local_once(COUNTS_REFRESH_DELAY, move || {
            if let Some(window) = window.upgrade() {
                window.imp().counts_refresh.take();
                window.refresh_sidebar();
            }
        });
        imp.counts_refresh.replace(Some(pending));
    }

    fn clear_search(&self) {
        let imp = self.imp();
        imp.search_query.replace(String::new());
        imp.view_chosen_by_click.set(false);
        imp.filters.replace(AssetFilter::default());
        imp.grid_header.filter_popover().clear();
        imp.grid_header.show_filter_count(0);
        imp.grid_header.search_entry().set_text("");
        imp.query_pills.show_query("");
    }

    fn reset_search(&self) {
        self.clear_search();
        self.schedule_counts_refresh();
    }

    fn follow_trash_confirmation(&self, settings: &gio::Settings) {
        self.label_empty_trash_button(settings);
        self.describe_trash_retention(settings);
        self.explain_empty_trash_button();
        settings.connect_changed(
            Some(settings::AUTO_EMPTY_TRASH),
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |settings, _| {
                    window.describe_trash_retention(settings);
                    window.empty_expired_trash();
                }
            ),
        );
        settings.connect_changed(
            Some(settings::CONFIRM_EMPTY_TRASH),
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |settings, _| window.label_empty_trash_button(settings)
            ),
        );
    }

    fn describe_trash_retention(&self, settings: &gio::Settings) {
        let title = if settings.boolean(settings::AUTO_EMPTY_TRASH) {
            gettext("Assets in the trash are deleted for good after 30 days.")
        } else {
            gettext("Assets in the trash are deleted for good only when it is emptied.")
        };
        self.imp().trash_banner.set_title(&title);
    }

    fn explain_empty_trash_button(&self) {
        if let Some(button) = descendant_button(self.imp().trash_banner.upcast_ref()) {
            button.set_tooltip_text(Some(&gettext("Delete every asset in the trash for good")));
        }
    }

    fn label_empty_trash_button(&self, settings: &gio::Settings) {
        let label = if settings.boolean(settings::CONFIRM_EMPTY_TRASH) {
            gettext("_Empty Trash…")
        } else {
            gettext("_Empty Trash")
        };
        self.imp().trash_banner.set_button_label(Some(&label));
    }

    fn follow_sidebar(&self, settings: &gio::Settings) {
        for key in [
            settings::COLLECTION_SORT,
            settings::COLLECTION_SORT_REVERSED,
            settings::SMART_COLLECTION_SORT,
            settings::SMART_COLLECTION_SORT_REVERSED,
        ] {
            self.add_action(&settings.create_action(key));
        }
        for key in [
            settings::COLLECTION_SORT,
            settings::COLLECTION_SORT_REVERSED,
            settings::SMART_COLLECTION_SORT,
            settings::SMART_COLLECTION_SORT_REVERSED,
            settings::SHOW_SMART_COLLECTIONS,
            settings::SHOW_TAGS,
            settings::SHOW_COUNTS,
            settings::SIDEBAR_COLLECTIONS_EXPANDED,
            settings::SIDEBAR_SMART_COLLECTIONS_EXPANDED,
            settings::SIDEBAR_TAGS_EXPANDED,
        ] {
            settings.connect_changed(
                Some(key),
                glib::clone!(
                    #[weak(rename_to = window)]
                    self,
                    move |_, key| {
                        window.leave_a_section_just_hidden(key);
                        window.refresh_sidebar();
                    }
                ),
            );
        }
        self.imp().sidebar.connect_view_changed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |view| {
                window.show_view(view);
                window.close_folded_sidebar();
            }
        ));
        self.imp().sidebar.connect_tag_dropped(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |dragged, target| window.move_tag(dragged, target)
        ));
        self.imp().sidebar.connect_collection_dropped(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |dragged, drop| window.drop_collection(dragged, drop)
        ));
        self.imp()
            .sidebar
            .connect_smart_collection_dropped(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |dragged, target, after| window.drop_smart_collection(dragged, target, after)
            ));
        self.imp().sidebar.connect_section_toggled(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |entry| window.toggle_sidebar_section(entry)
        ));
        self.imp().sidebar.connect_assets_hovered(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |hovered| window.describe_hovered_drop(hovered.as_ref())
        ));
        self.imp().sidebar.connect_drop_offer(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            drop_action::DropOffer::REFUSED,
            move |target| drop_action::offer_for_assets(target, window.dragged_from_view())
        ));
        self.imp().sidebar.connect_assets_dropped(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |view, assets, keep_source| window.drop_assets_on(view, &assets, keep_source)
        ));
        self.imp().sidebar.connect_content_dropped(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |view, dropped| {
                let collection = match view {
                    AssetView::Collection(id) => Some(id),
                    AssetView::All | AssetView::Unclassified => None,
                    AssetView::Favorites
                    | AssetView::Tag(_)
                    | AssetView::Smart(_)
                    | AssetView::Trash => return,
                };
                glib::spawn_future_local(async move {
                    if let Some(guard) = window.begin_import_or_explain() {
                        window.import_content(&guard, dropped, collection).await;
                    }
                });
            }
        ));
    }

    fn toggle_sidebar_section(&self, entry: SidebarEntry) {
        let key = match entry {
            SidebarEntry::CollectionsHeader => settings::SIDEBAR_COLLECTIONS_EXPANDED,
            SidebarEntry::SmartCollectionsHeader => settings::SIDEBAR_SMART_COLLECTIONS_EXPANDED,
            SidebarEntry::TagsHeader => settings::SIDEBAR_TAGS_EXPANDED,
            SidebarEntry::View(_) | SidebarEntry::TagCloud => return,
        };
        let settings = self.settings();
        let _ = settings.set_boolean(key, !settings.boolean(key));
    }

    fn note_view_chosen_by_click(&self) -> bool {
        let imp = self.imp();
        let narrows = displayed_view::narrows_by_click(
            self.settings().boolean(settings::SEARCH_EVERYWHERE),
            self.current_filter().narrows(),
        );
        let changed = narrows && !imp.view_chosen_by_click.get();
        if changed {
            imp.view_chosen_by_click.set(true);
        }
        changed
    }

    fn leave_a_section_just_hidden(&self, key: &str) {
        let shown_from_it = matches!(
            (key, self.imp().current_view.get()),
            (settings::SHOW_TAGS, AssetView::Tag(_))
                | (settings::SHOW_SMART_COLLECTIONS, AssetView::Smart(_))
        );
        if shown_from_it && !self.settings().boolean(key) {
            self.show_view(AssetView::All);
        }
    }

    fn show_view(&self, view: AssetView) {
        let imp = self.imp();
        self.keep_place_of_the_view();
        let narrowed = self.note_view_chosen_by_click();
        if imp.current_view.replace(view) == view {
            if narrowed {
                self.refresh_grid();
            }
            return;
        }
        self.remember_view(view);
        imp.asset_preview.close();
        let before = self.selected_ids();
        self.refresh_grid();
        imp.asset_grid.start_at_the_top_without_selection();
        self.return_to_the_place_of(view);
        self.tell_lost_selection(&before);
    }

    fn keep_place_of_the_view(&self) {
        let imp = self.imp();
        if self.current_filter().narrows() || imp.asset_grid.is_returning() {
            return;
        }
        imp.view_places.borrow_mut().leave(
            imp.current_view.get(),
            imp.asset_grid.scrolled_fraction(),
            self.order_of_the_images(),
        );
    }

    fn return_to_the_place_of(&self, view: AssetView) {
        let imp = self.imp();
        if self.current_filter().narrows() || !self.selected_ids().is_empty() {
            return;
        }
        let place = imp
            .view_places
            .borrow()
            .of(view, &self.order_of_the_images());
        if let Some(fraction) = place {
            imp.asset_grid.return_to_fraction(fraction);
        }
    }

    fn order_of_the_images(&self) -> String {
        let settings = self.settings();
        format!(
            "{} {} {}",
            settings.string(settings::SORT_CRITERION),
            settings.boolean(settings::SORT_REVERSED),
            self.imp().asset_grid.is_hand_ordered()
        )
    }

    fn tell_lost_selection(&self, before: &[AssetId]) {
        let lost = crate::selection_loss::lost_count(before, &self.selected_ids());
        if lost == 0 {
            return;
        }
        self.show_toast(
            &ngettext(
                "{count} selected asset is not in this view",
                "{count} selected assets are not in this view",
                u32::try_from(lost).unwrap_or(u32::MAX),
            )
            .replace("{count}", &lost.to_string()),
        );
    }

    fn view_on_opening(&self) -> AssetView {
        let settings = self.settings();
        if settings.boolean(settings::RESTORE_LAST_VIEW) {
            view_setting::from_setting(&settings.string(settings::LAST_VIEW))
        } else {
            AssetView::All
        }
    }

    fn collection_order(&self) -> CollectionOrder {
        let settings = self.settings();
        CollectionOrder {
            criterion: CollectionCriterion::from_setting(
                &settings.string(settings::COLLECTION_SORT),
            ),
            reversed: settings.boolean(settings::COLLECTION_SORT_REVERSED),
        }
    }

    fn drop_smart_collection(
        &self,
        dragged: SmartCollectionId,
        target: SmartCollectionId,
        after: bool,
    ) {
        let order = self.smart_collection_order();
        let mut collections = match self
            .imp()
            .library
            .borrow()
            .as_ref()
            .map(Library::smart_collections)
        {
            Some(Ok(collections)) => collections,
            Some(Err(error)) => {
                self.show_library_error(&error);
                return;
            }
            None => return,
        };
        order.sort(&mut collections, |name: &str| {
            glib::FilenameCollationKey::from(name)
        });
        let shown: Vec<SmartCollectionId> =
            collections.iter().map(|collection| collection.id).collect();
        let arranged = smart_collection_sort::reordered(&shown, dragged, target, after);
        let custom_order_shown =
            order.criterion == SmartCollectionCriterion::Custom && !order.reversed;
        if arranged == shown && custom_order_shown {
            return;
        }
        if let Err(message) =
            self.change_smart_collection(&SmartCollectionCommand::Arrange { order: arranged })
        {
            self.show_smart_collection_error(&message);
            return;
        }
        if !custom_order_shown {
            let settings = self.settings();
            settings::store_bool(settings, settings::SMART_COLLECTION_SORT_REVERSED, false);
            settings::store_string(settings, settings::SMART_COLLECTION_SORT, "custom");
        }
        self.show_undoable_toast(&gettext("The order of the smart collections was changed"));
    }

    fn bind_grid_settings(&self, settings: &gio::Settings) {
        settings
            .bind(
                settings::THUMBNAIL_SIZE,
                &*self.imp().asset_grid,
                "tile-size",
            )
            .build();
        settings
            .bind(settings::SHOW_NAMES, &*self.imp().asset_grid, "show-names")
            .build();
        settings
            .bind(
                settings::NAMES_CLICKABLE,
                &*self.imp().asset_grid,
                "names-clickable",
            )
            .build();
        settings
            .bind(
                settings::ANIMATE_ON_HOVER,
                &*self.imp().asset_grid,
                "animate-on-hover",
            )
            .build();
        settings
            .bind(
                settings::SHOW_LIST_FOOTER,
                &*self.imp().asset_grid,
                "show-list-footer",
            )
            .build();
        settings
            .bind(
                settings::SHOW_FORMATS,
                &*self.imp().asset_grid,
                "show-formats",
            )
            .build();
        settings
            .bind(
                settings::TILE_BACKGROUND,
                &*self.imp().asset_grid,
                "tile-background",
            )
            .build();
        let search_scope = gio::SimpleAction::new_stateful(
            "search-scope",
            Some(glib::VariantTy::STRING),
            &"everywhere".to_variant(),
        );
        search_scope.connect_activate(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, parameter| {
                if let Some(choice) = parameter.and_then(glib::Variant::str) {
                    window.imp().view_chosen_by_click.set(false);
                    let everywhere = choice == "everywhere";
                    if window.settings().boolean(settings::SEARCH_EVERYWHERE) == everywhere {
                        window.refresh_grid();
                    } else {
                        settings::store_bool(
                            window.settings(),
                            settings::SEARCH_EVERYWHERE,
                            everywhere,
                        );
                    }
                }
            }
        ));
        self.add_action(&search_scope);
        settings.connect_changed(
            Some(settings::SEARCH_EVERYWHERE),
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_, _| window.refresh_grid()
            ),
        );
    }

    fn smart_collection_order(&self) -> SmartCollectionOrder {
        let settings = self.settings();
        SmartCollectionOrder {
            criterion: SmartCollectionCriterion::from_setting(
                &settings.string(settings::SMART_COLLECTION_SORT),
            ),
            reversed: settings.boolean(settings::SMART_COLLECTION_SORT_REVERSED),
        }
    }

    fn target_collection(&self) -> Option<CollectionId> {
        match self.imp().current_view.get() {
            AssetView::Collection(id) => Some(id),
            AssetView::All
            | AssetView::Favorites
            | AssetView::Unclassified
            | AssetView::Tag(_)
            | AssetView::Smart(_)
            | AssetView::Trash => None,
        }
    }

    fn library_to_reopen(&self) -> Option<glib::GString> {
        let last_library_path = self.settings().string(settings::LAST_LIBRARY_PATH);
        (!last_library_path.is_empty() && self.settings().boolean(settings::REOPEN_LAST_LIBRARY))
            .then_some(last_library_path)
    }

    fn last_library_is_coming(&self) -> bool {
        self.library_to_reopen().is_some() && !self.imp().reopening_given_up.get()
    }

    fn give_up_reopening(&self) {
        let imp = self.imp();
        if imp.library.borrow().is_some() {
            return;
        }
        imp.reopening_given_up.set(true);
        if !imp.pending_import.borrow().is_empty() {
            self.explain_that_images_wait_for_a_library();
        }
    }

    fn explain_that_images_wait_for_a_library(&self) {
        self.show_toast(&gettext(
            "Open or create a library, and the images will be imported",
        ));
    }

    pub fn reopen_last_library(&self) {
        let Some(last_library_path) = self.library_to_reopen() else {
            return;
        };
        let window = self.clone();
        glib::spawn_future_local(async move {
            window
                .reopen_library_at(PathBuf::from(last_library_path.as_str()))
                .await;
        });
    }

    async fn reopen_library_at(&self, root: PathBuf) {
        loop {
            if self.refuse_library_switch() {
                return;
            }
            let error = match Library::open(&root) {
                Ok(library) => {
                    self.show_library(library);
                    return;
                }
                Err(LibraryError::InterruptedWrite) => match self.repaired_library(&root).await {
                    Some(Ok(library)) => {
                        self.show_library(library);
                        return;
                    }
                    Some(Err(error)) => error,
                    None => {
                        self.give_up_reopening();
                        return;
                    }
                },
                Err(error) => error,
            };
            match self.ask_after_reopening_failure(&root, &error).await {
                ReopeningChoice::Retry => {}
                ReopeningChoice::OpenAnother => {
                    self.choose_library_to_open().await;
                    self.give_up_reopening();
                    return;
                }
                ReopeningChoice::Dismiss => {
                    self.give_up_reopening();
                    return;
                }
            }
        }
    }

    async fn ask_after_reopening_failure(
        &self,
        root: &Path,
        error: &LibraryError,
    ) -> ReopeningChoice {
        let alert = opening_error_alert(root, error);
        alert.add_responses(&[
            (OPEN_ANOTHER_RESPONSE, &gettext("_Open Another Library…")),
            (RETRY_RESPONSE, &gettext("_Try Again")),
        ]);
        alert.set_response_appearance(RETRY_RESPONSE, adw::ResponseAppearance::Suggested);
        alert.set_default_response(Some(RETRY_RESPONSE));
        alert.set_close_response(CLOSE_RESPONSE);

        match alert.choose_future(Some(self)).await.as_str() {
            RETRY_RESPONSE => ReopeningChoice::Retry,
            OPEN_ANOTHER_RESPONSE => ReopeningChoice::OpenAnother,
            _ => ReopeningChoice::Dismiss,
        }
    }

    fn clear_thumbnails(&self) -> Result<(), String> {
        let cleared = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .map_or(Ok(()), |library| {
                library
                    .clear_thumbnail_cache()
                    .map_err(|error| error_messages::describe(&error))
            });
        if cleared.is_ok() {
            glib::idle_add_local_once(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move || window.rebuild_thumbnails()
            ));
        }
        cleared
    }

    fn rebuild_thumbnails(&self) {
        let generation = self.imp().library_generation.get();
        if self.imp().rebuilding_thumbnails.get() == Some(generation) {
            return;
        }
        self.imp().rebuilding_thumbnails.set(Some(generation));
        let window = self.clone();
        glib::spawn_future_local(async move {
            window.rebuild_missing_thumbnails(generation).await;
            if window.imp().rebuilding_thumbnails.get() == Some(generation) {
                window.imp().rebuilding_thumbnails.set(None);
            }
        });
    }

    async fn rebuild_missing_thumbnails(&self, generation: u32) {
        let ids = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.asset_ids_for_thumbnails().ok())
            .unwrap_or_default();
        for id in ids {
            let Some((file, thumbnail_file)) = self.thumbnail_to_rebuild(id) else {
                continue;
            };
            if !self.wait_for_calm_in(generation).await {
                return;
            }
            thumbnails::thumbnail(&file, &thumbnail_file).await;
        }
    }

    fn thumbnail_to_rebuild(&self, id: AssetId) -> Option<(PathBuf, PathBuf)> {
        let library = self.imp().library.borrow();
        let library = library.as_ref()?;
        let thumbnail_file = library.thumbnail_file(id, THUMBNAIL_PIXELS);
        if thumbnail_file.exists() {
            return None;
        }
        let asset = library.asset(id).ok().flatten()?;
        Some((readable_original(library, &asset)?, thumbnail_file))
    }

    fn health_actions(&self) -> HealthActions {
        HealthActions {
            plan: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_else]
                || Err(String::new()),
                move || window.health_plan()
            )),
            adopt: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_else]
                || Err(Refusal::default()),
                move |file: &Path| window.adopt_unrecorded(file)
            )),
            replace: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_else]
                || Err(Refusal::default()),
                move |id: AssetId, copy: &Path| window.replace_stored_file(id, copy)
            )),
            remove: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_else]
                || Err(Refusal::default()),
                move |id: AssetId| window.remove_record(id)
            )),
            trash: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_else]
                || Err(Refusal::default()),
                move |id: AssetId| window.trash_damaged_resource(id)
            )),
            undo: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_else]
                || Err(Refusal::default()),
                move |stamp: ChangeStamp| window.undo_from_health(stamp)
            )),
            changed: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move || window.refresh_assets()
            )),
            show: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |id| window.show_in_all(id)
            )),
        }
    }

    fn duplicate_actions(&self) -> DuplicateActions {
        DuplicateActions {
            plan: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_else]
                || Err(String::new()),
                move || window.duplicate_plan()
            )),
            members: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_default]
                move |ids: &[AssetId]| window.duplicate_members(ids)
            )),
            thumbnails: self.imp().asset_grid.thumbnail_cache(),
            remove: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_else]
                || Err(RemovalFailure::Changed),
                move |removal: &ConfirmedRemoval| window.remove_duplicates(removal)
            )),
            attachments: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_default]
                move |id: AssetId| window.duplicate_attachments(id)
            )),
            undo: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_else]
                || Err(Refusal::default()),
                move |stamp: ChangeStamp| window.undo_from_health(stamp)
            )),
            changed: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move || window.refresh_assets()
            )),
            show: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |id| window.show_in_all(id)
            )),
            prepare: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_else]
                || {
                    Box::pin(async { Ok(true) })
                        as Pin<Box<dyn Future<Output = Result<bool, String>>>>
                },
                move |canceled: Arc<AtomicBool>, progress: Rc<dyn Fn(u64, u64)>| {
                    window.prepare_duplicates(canceled, progress)
                }
            )),
            ignoring: self.ignoring_actions(),
            compare: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_default]
                move |first: AssetId, second: AssetId| window.duplicate_kind_between(first, second)
            )),
            trash_expires: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_default]
                move || window.settings().boolean(settings::AUTO_EMPTY_TRASH)
            )),
            left_out: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_default]
                move || window.left_out_collection_entries()
            )),
            include_collection: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_else]
                || Err(Refusal::default()),
                move |id: CollectionId| window.include_in_duplicate_search(id)
            )),
        }
    }

    fn ignoring_actions(&self) -> IgnoringActions {
        IgnoringActions {
            ignore_group: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_else]
                || Err(Refusal::default()),
                move |group: &[AssetId]| window
                    .change_ignoring(&ignoring_failure_title(), |library| library
                        .ignore_duplicate_group(group))
            )),
            ignore_member: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_else]
                || Err(Refusal::default()),
                move |member: AssetId, others: &[AssetId]| window
                    .change_ignoring(&ignoring_failure_title(), |library| library
                        .ignore_duplicate_member(member, others))
            )),
            unignore: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_else]
                || Err(Refusal::default()),
                move |action: IgnoreId| window
                    .change_ignoring(&showing_again_failure_title(), |library| library
                        .unignore_duplicate_action(action))
            )),
            unignore_all: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_else]
                || Err(Refusal::default()),
                move || window.change_ignoring(
                    &showing_again_failure_title(),
                    Library::unignore_all_duplicates
                )
            )),
            ignored_entries: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_default]
                move || window.ignored_duplicate_entries()
            )),
            ignored_count: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_default]
                move || window.ignored_duplicate_count()
            )),
            ignored_asset_count: Box::new(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_default]
                move || window.ignored_asset_count()
            )),
        }
    }

    fn change_ignoring<T>(
        &self,
        title: &str,
        change: impl FnOnce(&mut Library) -> Result<T, DuplicateError>,
    ) -> Result<T, Refusal> {
        match self.change_library(change) {
            Some(Ok(done)) => Ok(done),
            Some(Err(error)) => Err(Refusal {
                title: title.to_string(),
                body: error_messages::describe_duplicate(&error),
                try_again: false,
            }),
            None => Err(Refusal::default()),
        }
    }

    fn ignored_duplicate_entries(&self) -> Vec<IgnoredEntry> {
        self.imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.ignored_duplicate_entries().ok())
            .unwrap_or_default()
    }

    fn ignored_duplicate_count(&self) -> usize {
        self.imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.ignored_duplicate_count().ok())
            .unwrap_or_default()
    }

    fn ignored_asset_count(&self) -> usize {
        self.imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.ignored_asset_count().ok())
            .unwrap_or_default()
    }

    fn close_library_info(&self) {
        if let Some(dialog) = self
            .visible_dialog()
            .and_downcast::<PigouneLibraryInfoDialog>()
        {
            dialog.close();
        }
    }

    fn refresh_open_library_info(&self) {
        if let Some(dialog) = self
            .visible_dialog()
            .and_downcast::<PigouneLibraryInfoDialog>()
        {
            dialog.history_changed();
        }
    }

    fn duplicate_kind_between(&self, first: AssetId, second: AssetId) -> Option<DuplicateKind> {
        let library = self.imp().library.borrow();
        library
            .as_ref()?
            .duplicate_kind_between(first, second)
            .ok()
            .flatten()
    }

    fn can_read_the_file_of(&self, id: AssetId) -> bool {
        let library = self.imp().library.borrow();
        library.as_ref().is_none_or(|library| {
            library.asset(id).ok().flatten().is_none_or(|asset| {
                library
                    .original_of(&asset)
                    .is_ok_and(|original| original.read().is_ok())
            })
        })
    }

    fn remove_duplicates(&self, removal: &ConfirmedRemoval) -> Removed {
        if !self.can_read_the_file_of(removal.kept()) {
            return Err(RemovalFailure::Refused(Refusal {
                title: gettext("Unable to Change the Asset"),
                body: gettext("This image could not be loaded: its file may be missing or damaged"),
                try_again: false,
            }));
        }
        let outcome = self.change_library(|library| library.trash_confirmed_duplicates(removal));
        match outcome {
            Some(Ok(stamp)) => Ok(stamp),
            Some(Err(RemovalError::Asset(error))) => Err(RemovalFailure::Refused(Refusal {
                title: gettext("Unable to Change the Asset"),
                body: error_messages::describe_asset(&error),
                try_again: false,
            })),
            Some(Err(RemovalError::Library(error))) => Err(RemovalFailure::Refused(Refusal {
                title: gettext("Unable to Change the Asset"),
                body: error_messages::describe(&error),
                try_again: false,
            })),
            Some(Err(_)) | None => Err(RemovalFailure::Changed),
        }
    }

    fn duplicate_attachments(&self, id: AssetId) -> Attachments {
        let library = self.imp().library.borrow();
        let Some(library) = library.as_ref() else {
            return Attachments::default();
        };
        let asset = library.asset(id).ok().flatten();
        Attachments {
            collections: library.collections_of(id).map_or(0, |found| found.len()),
            tags: library.tags_of(id).map_or(0, |found| found.len()),
            favorite: asset.as_ref().is_some_and(|asset| asset.is_favorite),
            note: asset
                .as_ref()
                .is_some_and(|asset| !asset.note.trim().is_empty()),
        }
    }

    fn duplicate_plan(&self) -> Result<PlannedSearch, String> {
        let library = self.imp().library.borrow();
        let library = library.as_ref().ok_or_else(import_in_progress)?;
        let plan = library
            .duplicate_plan()
            .map_err(|error| error_messages::describe(&error))?;
        let pending = self
            .count_still_analyzed(library)
            .map_err(|error| error_messages::describe(&error))?;
        Ok(PlannedSearch { plan, pending })
    }

    fn count_still_analyzed(&self, library: &Library) -> Result<u64, LibraryError> {
        let not_drawn = self.imp().images_not_drawn.borrow().len();
        let not_drawn = u64::try_from(not_drawn).unwrap_or(u64::MAX);
        Ok(library
            .count_awaiting_visual_hash()?
            .saturating_sub(not_drawn))
    }

    fn duplicate_members(&self, ids: &[AssetId]) -> Vec<DuplicateMember> {
        let library = self.imp().library.borrow();
        let Some(library) = library.as_ref() else {
            return Vec::new();
        };
        ids.iter()
            .filter_map(|id| library.asset(*id).ok().flatten())
            .map(|asset| DuplicateMember {
                id: asset.id,
                summary: asset_facts::summary_text(&asset, None),
                thumbnail: ShownThumbnail::of(library, &asset),
                name: asset.display_name,
            })
            .collect()
    }

    fn replace_stored_file(&self, id: AssetId, copy: &Path) -> Replaced {
        self.put_back_stored_file(id, copy)?;
        self.imp().images_not_drawn.borrow_mut().remove(&id);
        self.imp().slow_image_texts.borrow_mut().remove(&id);
        self.imp().finished.forget_one(id);
        self.imp().asset_grid.forget_thumbnails();
        self.imp().asset_grid.remove_assets(&[id]);
        self.analyse_colors();
        Ok(())
    }

    fn put_back_stored_file(&self, id: AssetId, copy: &Path) -> Replaced {
        let library = self.imp().library.borrow();
        let Some(library) = library.as_ref() else {
            return Err(Refusal::default());
        };
        let file_name = copy
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let asset_name = library
            .asset(id)
            .ok()
            .flatten()
            .map(|asset| asset.display_name)
            .unwrap_or_default();
        library
            .replace_stored_file(id, copy)
            .map_err(|error| error_messages::describe_replacement(&error, &file_name, &asset_name))
    }

    fn trash_damaged_resource(&self, id: AssetId) -> Trashed {
        self.trash_assets(vec![id])
    }

    fn trash_assets(&self, assets: Vec<AssetId>) -> Trashed {
        let trashed = self.change_library(|library| {
            library.apply_asset_command(&AssetCommand::SetTrashed {
                assets,
                trashed: true,
            })?;
            Ok::<_, AssetError>(library.latest_change())
        });
        match trashed {
            Some(Ok(Some(stamp))) => Ok(stamp),
            Some(Err(error)) => Err(Refusal {
                title: gettext("Unable to Change the Asset"),
                body: error_messages::describe_asset(&error),
                try_again: false,
            }),
            Some(Ok(None)) | None => Err(Refusal::default()),
        }
    }

    fn undo_from_health(&self, stamp: ChangeStamp) -> Replaced {
        match self.change_library(|library| library.undo_change(stamp)) {
            Some(Err(error)) => Err(Refusal {
                title: gettext("Unable to Undo"),
                body: error_messages::describe_undo(&error),
                try_again: false,
            }),
            Some(Ok(Some(_))) => Ok(()),
            None => Err(Refusal::default()),
            Some(Ok(None)) => Err(Refusal {
                title: gettext("Unable to Undo"),
                body: gettext(
                    "Something else was changed since, so this change can no longer be undone here.",
                ),
                try_again: false,
            }),
        }
    }

    fn remove_record(&self, id: AssetId) -> Replaced {
        self.change_library(|library| {
            let asset_name = library
                .asset(id)
                .ok()
                .flatten()
                .map(|asset| asset.display_name)
                .unwrap_or_default();
            library
                .remove_record_of_missing_file(id)
                .map_err(|error| error_messages::describe_removal(&error, &asset_name))
        })
        .unwrap_or_else(|| Err(Refusal::default()))
    }

    fn adopt_unrecorded(&self, file: &Path) -> Adopted {
        let mut library = self.imp().library.borrow_mut();
        let Some(library) = library.as_mut() else {
            return Err(Refusal::default());
        };
        let name = file
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        match library.adopt_unrecorded(file) {
            Ok(id) => {
                let shown = library
                    .asset(id)
                    .ok()
                    .flatten()
                    .map_or(name, |asset| asset.display_name);
                Ok((id, shown))
            }
            Err(error) => {
                let known_name = match &error {
                    AdoptError::AlreadyKnown(_, known) => library
                        .asset(*known)
                        .ok()
                        .flatten()
                        .map(|asset| asset.display_name),
                    _ => None,
                };
                Err(error_messages::describe_adoption(
                    &error,
                    &name,
                    known_name.as_deref(),
                ))
            }
        }
    }

    fn health_plan(&self) -> Result<HealthPlan, String> {
        self.imp().library.borrow().as_ref().map_or_else(
            || Err(String::new()),
            |library| {
                library
                    .health_plan()
                    .map_err(|error| error_messages::describe(&error))
            },
        )
    }

    fn show_restore_dialog(&self) {
        let window = self.downgrade();
        let dialog = PigouneRestoreDialog::new(move |restored| {
            if let Some(window) = window.upgrade() {
                window.open_library_at(restored);
            }
        });
        dialog.present(Some(self));
    }

    fn show_backup_dialog(&self) {
        let Some((name, trashed, root)) = self.imp().library.borrow().as_ref().map(|library| {
            (
                library.name(),
                library.view_count(AssetView::Trash).unwrap_or(0),
                known_everywhere(library.root()),
            )
        }) else {
            return;
        };
        let window = self.downgrade();
        let dialog = PigouneBackupDialog::new(&name, trashed, move |include_trash| {
            let window = window
                .upgrade()
                .ok_or_else(|| LibraryError::NotFound(PathBuf::new()))?;
            let library = window.imp().library.borrow();
            let library = library
                .as_ref()
                .ok_or_else(|| LibraryError::NotFound(PathBuf::new()))?;
            library.backup_plan(include_trash)
        });
        dialog.show_last_backup(backup_memory::last(self.settings(), &root));
        dialog.connect_backed_up(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                let now = glib::DateTime::now_utc().map_or(0, |now| now.to_unix() * 1000);
                backup_memory::remember(window.settings(), &root, now);
            }
        ));
        dialog.present(Some(self));
    }

    fn show_library_info(&self) {
        let shown = self.imp().library.borrow().as_ref().map(|library| {
            let records = library.records()?;
            let record_thumbnails = [
                &records.heaviest,
                &records.largest,
                &records.newest,
                &records.oldest,
            ]
            .into_iter()
            .flatten()
            .filter_map(|asset| Some((asset.id, ShownThumbnail::of(library, asset)?)))
            .collect();
            Ok::<_, LibraryError>(LibraryReport {
                name: library.name(),
                root: library.root().to_path_buf(),
                overview: library.overview()?,
                shares: library.format_shares()?,
                storage: library.storage_use_without_thumbnails()?,
                records,
                record_thumbnails,
                colors: library.color_shares()?,
                export_outline: library.export_outline(&gettext("Unclassified"))?,
            })
        });
        let shown = shown.map(|report| {
            report.map(|report| {
                PigouneLibraryInfoDialog::new(
                    report,
                    glib::clone!(
                        #[weak(rename_to = window)]
                        self,
                        move |id| window.show_in_all(id)
                    ),
                    glib::clone!(
                        #[weak(rename_to = window)]
                        self,
                        #[upgrade_or]
                        Ok(()),
                        move || window.clear_thumbnails()
                    ),
                    glib::clone!(
                        #[weak(rename_to = window)]
                        self,
                        move || {
                            let window = window.clone();
                            glib::spawn_future_local(async move {
                                window.export_library().await;
                            });
                        }
                    ),
                    self.analysis_actions(),
                    self.health_actions(),
                    self.duplicate_actions(),
                )
            })
        });
        match shown {
            Some(Ok(dialog)) => {
                self.imp().library_info.set(Some(&dialog));
                self.show_analysis_in_library_info();
                self.follow_analysis();
                dialog.present_fitting(self);
            }
            Some(Err(error)) => {
                let alert = adw::AlertDialog::new(
                    Some(&gettext("Unable to Read the Library")),
                    Some(&error_messages::describe(&error)),
                );
                alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
                alert.present(Some(self));
            }
            None => {}
        }
    }

    fn show_preferences(&self) {
        preferences_dialog::present(self, self.settings());
    }

    pub(crate) fn settings(&self) -> &gio::Settings {
        self.imp()
            .settings
            .get()
            .expect("settings are set at construction")
    }

    fn show_new_library_dialog(&self) {
        let dialog = PigouneNewLibraryDialog::new();
        dialog.connect_library_created(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |library| {
                if !window.refuse_library_switch() {
                    window.show_library(library);
                }
            }
        ));
        dialog.present(Some(self));
    }

    async fn choose_library_to_open(&self) {
        let file_dialog = gtk::FileDialog::builder()
            .title(gettext("Open a Pigoune Library"))
            .modal(true)
            .build();
        let Ok(folder) = file_dialog.select_folder_future(Some(self)).await else {
            return;
        };
        if let Some(root) = folder.path() {
            self.open_library_at(&root);
        }
    }

    fn open_library_at(&self, root: &Path) {
        if self.refuse_library_switch() || self.is_showing_library_at(root) {
            return;
        }
        self.open_or_explain(root);
    }

    fn open_or_explain(&self, root: &Path) {
        match Library::open(root) {
            Ok(library) => self.show_library(library),
            Err(LibraryError::InterruptedWrite) => {
                let window = self.clone();
                let root = root.to_path_buf();
                glib::spawn_future_local(async move {
                    match window.repaired_library(&root).await {
                        Some(Ok(library)) => window.show_library(library),
                        Some(Err(error)) => window.show_opening_error(&root, &error),
                        None => {}
                    }
                });
            }
            Err(error) => self.show_opening_error(root, &error),
        }
    }

    async fn repaired_library(&self, root: &Path) -> Option<Result<Library, LibraryError>> {
        let interrupted = InterruptedWrite::seen_in(root);
        let alert = repair_alert(root);
        if self.is_showing_an_alert_titled(&alert.heading()?) {
            return None;
        }
        glib::timeout_add_local_once(
            interrupted.time_before_repair(),
            glib::clone!(
                #[weak]
                alert,
                move || alert.set_response_enabled(REPAIR_RESPONSE, true)
            ),
        );
        if alert.choose_future(Some(self)).await != REPAIR_RESPONSE
            || self.refuse_library_switch()
            || self.is_showing_library_at(root)
        {
            return None;
        }
        Some(Library::open_after_repair(&interrupted))
    }

    fn is_showing_an_alert_titled(&self, heading: &str) -> bool {
        self.visible_dialog()
            .and_downcast::<adw::AlertDialog>()
            .is_some_and(|shown| shown.heading().as_deref() == Some(heading))
    }

    fn is_showing_an_alert_saying(&self, heading: &str, body: &str) -> bool {
        self.visible_dialog()
            .and_downcast::<adw::AlertDialog>()
            .is_some_and(|shown| {
                shown.heading().as_deref() == Some(heading) && shown.body() == body
            })
    }

    fn is_showing_library_at(&self, root: &Path) -> bool {
        self.imp()
            .library
            .borrow()
            .as_ref()
            .is_some_and(|library| known_everywhere(library.root()) == known_everywhere(root))
    }

    fn show_library(&self, library: Library) {
        self.leave_the_analyses_of_this_library();
        if self.keep_draft() {
            self.close_editor();
        }
        self.close_library_info();
        let imp = self.imp();
        imp.window_title.set_title(&library.name());
        let path = known_everywhere(library.root())
            .to_string_lossy()
            .into_owned();
        settings::store_string(self.settings(), settings::LAST_LIBRARY_PATH, &path);
        imp.asset_grid.forget_assets();
        imp.asset_grid.forget_thumbnails();
        self.forget_undo_toast();
        imp.view_to_restore.set(None);
        self.clear_search();
        let mut library = library;
        library.set_screen(imp.screen.get());
        imp.asset_grid.forget_drag_of_the_previous_library();
        imp.library.replace(Some(library));
        imp.reopening_given_up.set(false);
        self.apply_image_text_setting();
        imp.sidebar.show_analysis(None);
        imp.library_generation
            .set(imp.library_generation.get().wrapping_add(1));
        self.forget_unread_images();
        imp.view_places.borrow_mut().forget();
        imp.recent_collections.borrow_mut().clear();
        self.store_recent_libraries(&recent_libraries::with_opened(
            &self.recent_library_paths(),
            &path,
            self.recent_libraries_limit(),
        ));
        imp.current_view.set(self.view_on_opening());
        self.refresh_assets();
        imp.stack.set_visible_child_name(LIBRARY_PAGE);
        imp.import_button.set_visible(true);
        imp.history_buttons.set_visible(true);
        self.refresh_history_buttons();
        self.set_library_actions_enabled(!self.is_editing());
        self.offer_draft();
        self.show_waiting_reveal();
        let waiting = imp.pending_import.take();
        if !waiting.is_empty() {
            self.import_from_outside(waiting);
        }
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || window.empty_expired_trash()
        ));
        glib::timeout_add_local_once(
            analysis_pace::START_DELAY,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move || window.analyse_colors()
            ),
        );
    }

    fn analyse_colors(&self) {
        self.imp().analysis_requested.set(true);
        if self.imp().analysing_colors.replace(true) {
            return;
        }
        self.follow_analysis();
        self.imp().images_not_drawn.borrow_mut().clear();
        let window = self.clone();
        glib::spawn_future_local(async move {
            loop {
                window.imp().analysis_requested.set(false);
                let generation = window.imp().library_generation.get();
                let colors_recorded = window.analyse_pending_colors().await;
                let hashes_recorded = window.analyse_pending_visual_hashes().await;
                let recorded = colors_recorded && hashes_recorded;
                let library_changed = !window.is_library_generation(generation);
                let goes_on = recorded || library_changed || window.imp().analysis_requested.get();
                if !(goes_on && window.analysis_is_pending()) {
                    break;
                }
            }
            window.imp().analysing_colors.set(false);
            window.show_late_results();
            window.read_image_texts();
            window.hide_a_finished_analysis();
        });
    }

    fn analysis_is_pending(&self) -> bool {
        [
            self.files_awaiting_colors(),
            self.files_awaiting_visual_hashes(),
        ]
        .iter()
        .any(|pending| pending.as_ref().is_some_and(|files| !files.is_empty()))
    }

    async fn wait_for_calm_in(&self, generation: u32) -> bool {
        self.imp().activity.wait_for_calm().await;
        self.is_library_generation(generation)
    }

    pub(crate) fn is_library_generation(&self, generation: u32) -> bool {
        self.imp().library_generation.get() == generation
    }

    async fn record_colors(&self, generation: u32) -> bool {
        if self.imp().finished.colors.borrow().is_empty() {
            return true;
        }
        self.imp().activity.wait_for_a_lull().await;
        let done = self.is_library_generation(generation) && self.store_finished_colors();
        if done {
            self.imp().colors_to_show.set(true);
            self.show_new_results();
        }
        done
    }

    async fn record_drawings(&self, generation: u32) -> bool {
        if self.imp().finished.drawings.borrow().is_empty() {
            return true;
        }
        self.imp().activity.wait_for_a_lull().await;
        self.is_library_generation(generation) && self.store_finished_drawings()
    }

    pub(crate) fn show_new_results(&self) {
        let imp = self.imp();
        let is_late = imp.colors_to_show.get() || imp.texts_to_show.get();
        if is_late && imp.activity.may_refresh() {
            self.show_late_results();
        }
    }

    pub(crate) fn show_late_results(&self) {
        if self.imp().colors_to_show.take() {
            self.show_new_colors();
        }
        if self.imp().texts_to_show.take() {
            self.refresh_after_reading();
        }
    }

    fn work_of(&self, id: AssetId, thumbnail_file: &Path) -> Work {
        if thumbnail_file.exists() {
            return Work::Light;
        }
        self.imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.asset(id).ok().flatten())
            .map_or(Work::Light, |asset| Work::of(&asset))
    }

    async fn analyse_pending_colors(&self) -> bool {
        let imp = self.imp();
        let generation = imp.library_generation.get();
        if !self.record_colors(generation).await {
            return false;
        }
        let mut recorded_at = Instant::now();
        while let Some(pending) = self.files_awaiting_colors()
            && !pending.is_empty()
        {
            for (id, file, thumbnail_file) in pending {
                if recorded_at.elapsed() >= LONGEST_UNRECORDED {
                    if !self.record_colors(generation).await {
                        return false;
                    }
                    recorded_at = Instant::now();
                }
                let work = self.work_of(id, &thumbnail_file);
                let _turn = imp.activity.wait_for_turn(work).await;
                if !self.is_library_generation(generation) {
                    return false;
                }
                let texture = thumbnails::thumbnail(&file, &thumbnail_file).await;
                if !self.is_library_generation(generation) {
                    return false;
                }
                let Some(texture) = texture else {
                    self.imp().images_not_drawn.borrow_mut().insert(id);
                    continue;
                };
                let pixels = asset_colors::rgba_pixels(&texture);
                let colors = gio::spawn_blocking(move || dominant_colors(&pixels))
                    .await
                    .unwrap_or_default();
                if !self.is_library_generation(generation) {
                    return false;
                }
                imp.finished.colors.borrow_mut().push((id, colors));
            }
            if !self.record_colors(generation).await {
                return false;
            }
        }
        true
    }

    async fn analyse_pending_visual_hashes(&self) -> bool {
        let imp = self.imp();
        let generation = imp.library_generation.get();
        if !self.record_drawings(generation).await {
            return false;
        }
        let mut recorded_at = Instant::now();
        while let Some(pending) = self.files_awaiting_visual_hashes()
            && !pending.is_empty()
        {
            for (id, file, thumbnail_file) in pending {
                if recorded_at.elapsed() >= LONGEST_UNRECORDED {
                    if !self.record_drawings(generation).await {
                        return false;
                    }
                    recorded_at = Instant::now();
                }
                let work = self.work_of(id, &thumbnail_file);
                let _turn = imp.activity.wait_for_turn(work).await;
                if !self.is_library_generation(generation) {
                    return false;
                }
                let analysis = analyse_drawing(&file, &thumbnail_file).await;
                if !self.is_library_generation(generation) {
                    return false;
                }
                match analysis {
                    Some(analysis) => imp.finished.drawings.borrow_mut().push((id, analysis)),
                    None => {
                        imp.images_not_drawn.borrow_mut().insert(id);
                    }
                }
            }
            if !self.record_drawings(generation).await {
                return false;
            }
        }
        true
    }

    async fn analyse_for_search(
        &self,
        waiting: Vec<(AssetId, PathBuf, PathBuf)>,
        details_only: bool,
        canceled: &AtomicBool,
        progress: &dyn Fn(u64, u64),
    ) -> Result<bool, String> {
        let total = u64::try_from(waiting.len()).unwrap_or(u64::MAX);
        let mut done = 0_u64;
        progress(done, total);
        for chunk in waiting.chunks(COLOR_BATCH) {
            let mut analysed = Vec::with_capacity(chunk.len());
            let drawings = chunk.iter().map(|(id, file, thumbnail_file)| async move {
                if canceled.load(Ordering::Relaxed) {
                    return None;
                }
                Some((*id, analyse_drawing(file, thumbnail_file).await?))
            });
            let mut drawings = InOrder::new(ANALYSED_AT_ONCE, drawings);
            while let Some(drawing) = drawings.next().await {
                analysed.extend(drawing);
            }
            self.record_for_search(&analysed, details_only)?;
            if canceled.load(Ordering::Relaxed) {
                return Ok(false);
            }
            done += u64::try_from(chunk.len()).unwrap_or(0);
            progress(done, total);
        }
        Ok(true)
    }

    fn record_for_search(
        &self,
        analysed: &[(AssetId, Option<VisualAnalysis>)],
        details_only: bool,
    ) -> Result<(), String> {
        let mut library = self.imp().library.borrow_mut();
        let library = library.as_mut().ok_or_else(String::new)?;
        let recorded = if details_only {
            let details: Vec<(AssetId, Option<VisualDetail>)> = analysed
                .iter()
                .map(|(id, analysis)| {
                    (
                        *id,
                        analysis.as_ref().map(|analysis| analysis.detail.clone()),
                    )
                })
                .collect();
            library.record_visual_details_batch(&details)
        } else {
            library.record_visual_analysis_batch(analysed)
        };
        recorded.map_err(|error| error_messages::describe(&error))
    }

    async fn analyse_duplicate_candidates(
        &self,
        canceled: &AtomicBool,
        progress: &dyn Fn(u64, u64),
    ) -> Result<bool, String> {
        self.store_finished_drawings();
        let unhashed = self
            .every_file_awaiting(|library| library.assets_awaiting_visual_hash(usize::MAX))
            .await;
        if !unhashed.is_empty()
            && !self
                .analyse_for_search(unhashed, false, canceled, progress)
                .await?
        {
            return Ok(false);
        }
        let candidates = self
            .every_file_awaiting(Library::duplicate_candidates_awaiting_detail)
            .await;
        if candidates.is_empty() {
            return Ok(true);
        }
        self.analyse_for_search(candidates, true, canceled, progress)
            .await
    }

    fn prepare_duplicates(
        &self,
        canceled: Arc<AtomicBool>,
        progress: Rc<dyn Fn(u64, u64)>,
    ) -> Pin<Box<dyn Future<Output = Result<bool, String>>>> {
        let window = self.clone();
        Box::pin(async move {
            window
                .analyse_duplicate_candidates(&canceled, progress.as_ref())
                .await
        })
    }

    pub(crate) fn analysis_backlog(&self) -> (u64, u64) {
        self.imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| match self.image_text_recipe() {
                Some(recipe) => library
                    .analysis_backlog_with_text(&recipe)
                    .ok()
                    .map(|backlog| self.without_images_out_of_reach(backlog)),
                None => library
                    .analysis_backlog()
                    .ok()
                    .map(|backlog| self.without_images_out_of_reach(backlog)),
            })
            .unwrap_or_default()
    }

    fn could_not_be_drawn(&self, id: AssetId) -> bool {
        self.imp().images_not_drawn.borrow().contains(&id)
    }

    fn files_awaiting_colors(&self) -> Option<Vec<(AssetId, PathBuf, PathBuf)>> {
        self.drawable_files_awaiting(Library::assets_awaiting_colors)
    }

    fn files_awaiting_visual_hashes(&self) -> Option<Vec<(AssetId, PathBuf, PathBuf)>> {
        self.drawable_files_awaiting(Library::assets_awaiting_visual_hash)
    }

    fn drawable_files_awaiting(
        &self,
        awaiting: impl Fn(&Library, usize) -> Result<Vec<AssetId>, LibraryError>,
    ) -> Option<Vec<(AssetId, PathBuf, PathBuf)>> {
        let not_drawn = self.imp().images_not_drawn.borrow();
        self.files_awaiting(|library| {
            let mut ids = awaiting(library, COLOR_BATCH + not_drawn.len())?;
            ids.retain(|id| !not_drawn.contains(id));
            Ok(ids)
        })
    }

    fn files_awaiting(
        &self,
        awaiting: impl Fn(&Library) -> Result<Vec<AssetId>, LibraryError>,
    ) -> Option<Vec<(AssetId, PathBuf, PathBuf)>> {
        Some(readable_files(self.originals_awaiting(awaiting)?))
    }

    async fn every_file_awaiting(
        &self,
        awaiting: impl Fn(&Library) -> Result<Vec<AssetId>, LibraryError>,
    ) -> Vec<(AssetId, PathBuf, PathBuf)> {
        let originals = self.originals_awaiting(awaiting).unwrap_or_default();
        gio::spawn_blocking(move || readable_files(originals))
            .await
            .unwrap_or_default()
    }

    fn originals_awaiting(
        &self,
        awaiting: impl Fn(&Library) -> Result<Vec<AssetId>, LibraryError>,
    ) -> Option<Vec<(OriginalFile, PathBuf)>> {
        let library = self.imp().library.borrow();
        let library = library.as_ref()?;
        let ids = awaiting(library).ok()?;
        let assets = library.assets_among(&ids).ok()?;
        Some(
            ids.iter()
                .filter_map(|id| assets.get(id))
                .filter_map(|asset| {
                    Some((
                        library.original_of(asset).ok()?,
                        library.thumbnail_file(asset.id, THUMBNAIL_PIXELS),
                    ))
                })
                .collect(),
        )
    }

    fn show_new_colors(&self) {
        let imp = self.imp();
        let smart_collections_use_colors = imp
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.smart_collections().ok())
            .is_some_and(|collections| {
                collections.iter().any(|collection| {
                    !collection.filter.colors.is_empty() || collection.filter.custom_color.is_some()
                })
            });
        let colors_shown = !imp.filters.borrow().colors.is_empty()
            || imp.filters.borrow().custom_color.is_some()
            || matches!(imp.current_view.get(), AssetView::Smart(_));
        if smart_collections_use_colors || colors_shown {
            self.refresh_sidebar();
        }
        if colors_shown {
            self.refresh_grid_after_analysis();
        }
    }

    fn recent_libraries_limit(&self) -> usize {
        usize::try_from(self.settings().int(settings::RECENT_LIBRARIES_LIMIT)).unwrap_or(0)
    }

    fn follow_recent_libraries_limit(&self, settings: &gio::Settings) {
        settings.connect_changed(
            Some(settings::RECENT_LIBRARIES_LIMIT),
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_, _| {
                    window.store_recent_libraries(&recent_libraries::limited(
                        &window.recent_library_paths(),
                        window.recent_libraries_limit(),
                    ));
                }
            ),
        );
    }

    fn recent_library_paths(&self) -> Vec<String> {
        let stored = self.settings().strv(settings::RECENT_LIBRARIES);
        recent_libraries::each_once(stored.iter().map(|path| {
            known_everywhere(Path::new(path.as_str()))
                .to_string_lossy()
                .into_owned()
        }))
    }

    fn open_library_address(&self) -> Option<String> {
        let library = self.imp().library.borrow();
        Some(
            known_everywhere(library.as_ref()?.root())
                .to_string_lossy()
                .into_owned(),
        )
    }

    fn store_recent_libraries(&self, paths: &[String]) {
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        if let Err(error) = self.settings().set_strv(settings::RECENT_LIBRARIES, paths) {
            glib::g_warning!("pigoune", "Unable to save the recent libraries: {error}");
        }
        self.refresh_recent_libraries();
    }

    fn refresh_recent_libraries(&self) {
        let imp = self.imp();
        let open = self.open_library_address();
        let paths: Vec<String> =
            recent_libraries::limited(&self.recent_library_paths(), self.recent_libraries_limit())
                .into_iter()
                .filter(|path| Some(path) != open.as_ref())
                .collect();
        imp.recent_menu.remove_all();
        let libraries = gio::Menu::new();
        for (path, label) in paths
            .iter()
            .zip(recent_libraries::labels(&host_path::shown_paths(&paths)))
        {
            let item = gio::MenuItem::new(Some(&context_menu::shown_as_typed(&label)), None);
            item.set_action_and_target_value(
                Some(OPEN_RECENT_LIBRARY_ACTION),
                Some(&path.to_variant()),
            );
            libraries.append_item(&item);
        }
        let clearing = gio::Menu::new();
        clearing.append(
            Some(&gettext("Clear the List")),
            Some(CLEAR_RECENT_LIBRARIES_ACTION),
        );
        imp.recent_menu.append_section(None, &libraries);
        imp.recent_menu.append_section(None, &clearing);
        self.show_welcome_recent_libraries(&paths);
        let section = &imp.library_libraries_section;
        if section.n_items() > LIBRARY_ENTRIES {
            section.remove(RECENT_LIBRARIES_POSITION);
        }
        if !paths.is_empty() {
            section.insert_submenu(
                RECENT_LIBRARIES_POSITION,
                Some(&gettext("Recent _Libraries")),
                &imp.recent_menu,
            );
        }
    }

    fn follow_page_height(&self) {
        self.imp()
            .stack
            .connect_visible_child_name_notify(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |stack| {
                    let height = if stack.visible_child_name().as_deref() == Some(WELCOME_PAGE) {
                        WELCOME_MINIMUM_HEIGHT
                    } else {
                        LIBRARY_MINIMUM_HEIGHT
                    };
                    window.set_height_request(height);
                }
            ));
        self.set_height_request(WELCOME_MINIMUM_HEIGHT);
    }

    fn forget_recent_libraries(&self, kept: &[String]) {
        let before = self.recent_library_paths();
        let open = self.open_library_address();
        let after: Vec<String> = before
            .iter()
            .filter(|path| kept.contains(path) || Some(*path) == open.as_ref())
            .cloned()
            .collect();
        let removed = before.len() - after.len();
        if removed == 0 {
            return;
        }
        self.store_recent_libraries(&after);
        self.offer_to_restore_recent_libraries(&recent_removal_text(removed), before);
    }

    fn forget_recent_library(&self, path: &str) {
        let before = self.recent_library_paths();
        self.store_recent_libraries(&recent_libraries::without(&before, path));
        let name = library_display_name(Path::new(path));
        self.offer_to_restore_recent_libraries(
            &gettext("“{name}” removed from the recent libraries").replace("{name}", &name),
            before,
        );
    }

    fn offer_to_restore_recent_libraries(&self, message: &str, before: Vec<String>) {
        let toast = adw::Toast::new(message);
        toast.set_button_label(Some(&gettext("_Undo")));
        toast.connect_button_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| {
                window.store_recent_libraries(&recent_libraries::with_restored(
                    &window.recent_library_paths(),
                    &before,
                    window.recent_libraries_limit(),
                ));
            }
        ));
        toasts::announce(&self.imp().toast_overlay, &toast);
    }

    fn follow_welcome_recent_list(&self) {
        self.imp()
            .welcome_recent_list
            .connect_row_activated(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_, row| {
                    let path = usize::try_from(row.index()).ok().and_then(|index| {
                        window
                            .imp()
                            .welcome_recent_paths
                            .borrow()
                            .get(index)
                            .cloned()
                    });
                    if let Some(path) = path {
                        window.open_recent_library(&path);
                    }
                }
            ));
    }

    fn show_welcome_recent_libraries(&self, paths: &[String]) {
        let imp = self.imp();
        imp.welcome_recent_list.remove_all();
        for (path, label) in paths
            .iter()
            .zip(recent_libraries::labels(&host_path::shown_paths(paths)))
        {
            let row = welcome_recent_row(&label, Path::new(path));
            row.add_suffix(&self.forget_button(path));
            row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
            imp.welcome_recent_list.append(&row);
        }
        imp.welcome_recent_paths.replace(paths.to_vec());
        imp.welcome_recent_count.set_label(&paths.len().to_string());
        imp.welcome_recent_box.set_visible(!paths.is_empty());
    }

    fn forget_button(&self, path: &str) -> gtk::Button {
        let button = gtk::Button::builder()
            .icon_name("window-close-symbolic")
            .tooltip_text(gettext("Remove From the List, the Library Is Kept"))
            .valign(gtk::Align::Center)
            .css_classes(["flat", "circular"])
            .build();
        let path = path.to_owned();
        button.connect_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.forget_recent_library(&path)
        ));
        button
    }

    fn open_recent_library(&self, path: &str) {
        if self.refuse_library_switch() {
            return;
        }
        let root = PathBuf::from(path);
        if self.is_showing_library_at(&root) {
            return;
        }
        self.open_or_explain(&root);
    }

    fn close_library_if_allowed(&self) {
        if !self.refuse_library_switch() {
            self.close_library();
        }
    }

    fn release_library(&self) {
        self.leave_the_analyses_of_this_library();
        let imp = self.imp();
        imp.sidebar.show_analysis(None);
        imp.library.replace(None);
        imp.library_generation
            .set(imp.library_generation.get().wrapping_add(1));
    }

    fn close_library(&self) {
        let imp = self.imp();
        self.forget_undo_toast();
        self.reset_search();
        self.release_library();
        self.forget_unread_images();
        imp.asset_grid.forget_assets();
        imp.asset_grid.forget_thumbnails();
        settings::store_string(self.settings(), settings::LAST_LIBRARY_PATH, "");
        self.refresh_recent_libraries();
        imp.window_title.set_title("Pigoune");
        imp.stack.set_visible_child_name(WELCOME_PAGE);
        imp.import_button.set_visible(false);
        imp.history_buttons.set_visible(false);
        imp.grid_header.details_button().set_visible(false);
        self.set_library_actions_enabled(false);
    }

    fn describe_selected_asset(&self) {
        let imp = self.imp();
        imp.asset_details.show(None, &imp.asset_grid.thumbnails());
        imp.asset_grid.connect_selection_changed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |selected| {
                if !window.is_previewing() {
                    window.show_selection(&selected);
                }
            }
        ));
        imp.asset_details.connect_renamed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |asset, name| window.rename_asset(asset, &name)
        ));
        imp.asset_details.connect_text_changed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |asset, field, value| window.change_asset_text(asset, field, &value)
        ));
        imp.asset_details
            .connect_group_credits_changed(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |group, field, value| window.change_group_text(group, field, value)
            ));
        imp.asset_grid.connect_context_menu_requested(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or_else]
            || gio::Menu::new().upcast(),
            move || window.asset_menu()
        ));
        imp.asset_grid.connect_favorite_toggled(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |asset| window.toggle_favorite_of(std::slice::from_ref(asset))
        ));
        imp.asset_grid.connect_trash_requested(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || window.trash_selected()
        ));
        imp.asset_grid.connect_rename_requested(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || window.start_renaming_selected()
        ));
        for editor in imp.asset_details.tag_editors() {
            editor.connect_added(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |names| window.add_tags_to_selected(names)
            ));
            editor.connect_removed(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |tag| window.remove_tag_from_selected(tag)
            ));
            editor.connect_opened(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |tag| window.open_tag_from_details(tag)
            ));
            editor.connect_applied(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |name| window.add_tags_to_selected(vec![name])
            ));
        }
        imp.asset_details.connect_tags_closed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                glib::idle_add_local_once(glib::clone!(
                    #[weak]
                    window,
                    move || {
                        window.imp().asset_preview.leave_details_after_the_tags();
                        window.drop_assets_just_tagged();
                    }
                ));
            }
        ));
        imp.asset_details.connect_collection_opened(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |collection| window.go_to_collection(collection)
        ));
    }

    fn follow_screen(&self) {
        self.connect_realize(|window| {
            let Some(surface) = window.surface() else {
                return;
            };
            surface.connect_enter_monitor(glib::clone!(
                #[weak]
                window,
                move |_, _| window.update_screen()
            ));
        });
    }

    fn update_screen(&self) {
        let imp = self.imp();
        let screen = screen_size::screen_of(self);
        if imp.screen.replace(screen) == screen {
            return;
        }
        let smart_collections_fit_screen = match imp.library.borrow_mut().as_mut() {
            Some(library) => {
                library.set_screen(screen);
                library.smart_collections().is_ok_and(|collections| {
                    collections
                        .iter()
                        .any(|collection| collection.filter.fits_screen)
                })
            }
            None => return,
        };
        let filters_fit_screen = imp.filters.borrow().fits_screen
            || matches!(imp.current_view.get(), AssetView::Smart(_));
        if smart_collections_fit_screen {
            self.refresh_sidebar();
        }
        if filters_fit_screen {
            self.refresh_grid();
        }
    }

    fn watch_for_updates(&self) {
        self.imp()
            .update_banner
            .connect_button_clicked(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_| window.follow_update_button()
            ));
        let watching = self.downgrade();
        glib::spawn_future_local(async move {
            let showing = watching.clone();
            let updates = FlatpakUpdates::watch(move |news| {
                if let Some(window) = showing.upgrade() {
                    window.show_update_news(news);
                }
            })
            .await;
            if let Some(window) = watching.upgrade() {
                window.imp().flatpak_updates.replace(updates.map(Rc::new));
            }
        });
    }

    fn show_update_news(&self, news: UpdateNews) {
        self.show_update_wording(&update_banner::wording(&news));
        self.imp().update_news.replace(Some(news));
    }

    fn show_update_wording(&self, wording: &update_banner::BannerWording) {
        let banner = &self.imp().update_banner;
        banner.set_title(&wording.title);
        banner.set_button_label(wording.button.as_deref());
        banner.set_revealed(true);
    }

    fn follow_update_button(&self) {
        let imp = self.imp();
        let Some(updates) = imp.flatpak_updates.borrow().clone() else {
            return;
        };
        let news = imp.update_news.borrow().clone();
        match news {
            Some(UpdateNews::Available) => {
                self.show_update_news(UpdateNews::Installing(0));
                glib::spawn_future_local(glib::clone!(
                    #[weak(rename_to = window)]
                    self,
                    async move {
                        if updates.install().await.is_err() {
                            window.show_update_news(UpdateNews::Failed);
                        }
                    }
                ));
            }
            Some(UpdateNews::Installed) => {
                let restart_by_hand = update_banner::restart_by_hand();
                glib::spawn_future_local(glib::clone!(
                    #[weak(rename_to = window)]
                    self,
                    async move {
                        if updates.launch_latest_version().await.is_ok() {
                            window.close();
                        } else {
                            window.show_update_wording(&restart_by_hand);
                        }
                    }
                ));
            }
            _ => {}
        }
    }

    fn start_searching(&self) {
        if !self.is_previewing() {
            self.imp().asset_details.finish_renaming();
            self.imp().grid_header.focus_search();
        }
    }

    fn start_renaming_selected(&self) {
        let imp = self.imp();
        let selected = self.selected_ids().len();
        if self.is_showing_trash() {
            if selected > 0 {
                self.show_toast(&gettext("Restore this asset to rename it"));
            }
        } else if selected > 1 {
            self.open_batch_rename();
        } else if imp.asset_grid.selected_asset().is_some() {
            let was_in_the_images = imp.asset_grid.holds_focus();
            self.reveal_details_panel();
            if was_in_the_images && !imp.details_split.is_collapsed() {
                self.rename_and_come_back_to_the_images();
            } else {
                imp.asset_details.start_renaming();
            }
        }
    }

    fn start_adding_a_tag(&self) {
        if self.is_previewing() {
            self.imp().asset_preview.come_back_after_the_tags();
        }
        self.reveal_details_panel();
        self.once_the_details_show(|window| window.imp().asset_details.focus_tag_entry());
    }

    fn reveal_details_panel(&self) {
        let imp = self.imp();
        if self.is_previewing() {
            imp.asset_preview.reveal_details_panel();
        } else {
            imp.grid_header.details_button().set_active(true);
        }
    }

    fn once_the_details_show(&self, action: impl FnOnce(&Self) + 'static) {
        let details = self.imp().asset_details.get();
        if details.is_mapped() {
            self.once_the_details_are_in_place(action);
            return;
        }
        let waiting = Rc::new(RefCell::new(None::<glib::SignalHandlerId>));
        let action = RefCell::new(Some(action));
        let asked_in_the_preview = self.is_previewing();
        let shown = details.connect_map(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[strong]
            waiting,
            move |details| {
                if let Some(handler) = waiting.take() {
                    details.disconnect(handler);
                }
                if let Some(action) = action.take()
                    && window.is_previewing() == asked_in_the_preview
                {
                    window.once_the_details_are_in_place(action);
                }
            }
        ));
        waiting.replace(Some(shown));
    }

    fn once_the_details_are_in_place(&self, action: impl FnOnce(&Self) + 'static) {
        if self.details_are_in_place() {
            action(self);
            return;
        }
        let action = RefCell::new(Some(action));
        let frames = Cell::new(0);
        self.imp().asset_details.add_tick_callback(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move |details, _| {
                frames.set(frames.get() + 1);
                if !details.is_mapped() {
                    return glib::ControlFlow::Break;
                }
                if !window.details_are_in_place() && frames.get() < MOST_FRAMES_OF_A_PANEL {
                    return glib::ControlFlow::Continue;
                }
                if let Some(action) = action.take() {
                    window.after_menu_closes(action);
                }
                glib::ControlFlow::Break
            }
        ));
    }

    fn details_are_in_place(&self) -> bool {
        self.imp()
            .asset_details
            .compute_bounds(self)
            .is_some_and(|bounds| {
                bounds.width() > 0.0
                    && bounds.x() >= 0.0
                    && f64::from(bounds.x() + bounds.width()) <= f64::from(self.width()) + 0.5
            })
    }

    fn rename_and_come_back_to_the_images(&self) {
        self.imp().asset_details.start_renaming_then(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                glib::idle_add_local_once(glib::clone!(
                    #[weak]
                    window,
                    move || {
                        let imp = window.imp();
                        let is_left_there = imp.asset_details.holds_focus()
                            || GtkWindowExt::focus(&window).is_none();
                        if is_left_there && !window.is_previewing() && !window.is_editing() {
                            imp.asset_grid.focus_selected_later();
                        }
                    }
                ));
            }
        ));
    }

    fn open_batch_rename(&self) {
        let assets = self.imp().asset_grid.selected_assets();
        let names: Vec<String> = assets
            .iter()
            .map(PigouneAssetObject::display_name)
            .collect();
        let dialog = PigouneBatchRenameDialog::new(
            names,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |rule| window.rename_in_batch(&assets, &rule)
            ),
        );
        dialog.present(Some(self));
    }

    fn rename_in_batch(&self, assets: &[PigouneAssetObject], rule: &RenameRule) {
        let pairs: Vec<(AssetId, String)> = assets
            .iter()
            .map(|asset| (asset.id(), asset.display_name()))
            .collect();
        let Ok(Some(command)) = batch_command(rule, &pairs) else {
            return;
        };
        if !self.apply_asset_command(&command) {
            return;
        }
        let AssetCommand::Batch(renames) = &command else {
            return;
        };
        for rename in renames {
            if let AssetCommand::Rename { asset, name } = rename
                && let Some(object) = assets.iter().find(|object| object.id() == *asset)
            {
                object.set_display_name(name.as_str());
            }
        }
        self.imp().asset_grid.resort();
        self.refresh_smart_collection_counts();
    }

    fn after_menu_closes(&self, action: impl FnOnce(&Self) + 'static) {
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || action(&window)
        ));
    }

    fn asset_menu(&self) -> gio::MenuModel {
        let imp = self.imp();
        let selected = imp.asset_grid.selected_assets();
        let viewing = gio::Menu::new();
        viewing.append_item(&menu_item(
            &gettext("Open Preview"),
            OPEN_PREVIEW_ACTION,
            Some("space"),
        ));
        let in_trash = self.is_showing_trash();
        if selected.len() == 1 {
            viewing.append_item(&shortcuts::menu_item(
                &gettext("Open With…"),
                OPEN_WITH_ACTION,
            ));
            viewing.append_item(&shortcuts::menu_item(
                &gettext("Show in Files"),
                SHOW_IN_FILES_ACTION,
            ));
        }
        let sharing = gio::Menu::new();
        sharing.append_item(&menu_item(
            &gettext("Copy"),
            COPY_SELECTED_ACTION,
            shortcuts::current(COPY_SELECTED_ACTION).as_deref(),
        ));
        sharing.append_item(&shortcuts::menu_item(
            &gettext("Export To…"),
            EXPORT_SELECTED_ACTION,
        ));
        sharing.append_item(&shortcuts::menu_item(
            &gettext("Convert and Export…"),
            EXPORT_SELECTED_AS_ACTION,
        ));
        if selected.len() == 1 && !in_trash {
            sharing.append_item(&shortcuts::menu_item(
                &gettext("Frame and Set as Wallpaper…"),
                SET_WALLPAPER_ACTION,
            ));
        }
        if in_trash {
            let restoring = gio::Menu::new();
            restoring.append_item(&shortcuts::menu_item(
                &gettext("_Restore"),
                RESTORE_SELECTED_ACTION,
            ));
            let menu = gio::Menu::new();
            menu.append_section(None, &viewing);
            menu.append_section(None, &sharing);
            menu.append_section(None, &restoring);
            return menu.upcast();
        }
        let organizing = gio::Menu::new();
        if let Some(item) = rename_menu_item(selected.len()) {
            organizing.append_item(&item);
        }
        let favorite_label = if selected.iter().all(PigouneAssetObject::favorite) {
            gettext("Remove from Favorites")
        } else {
            gettext("Add to Favorites")
        };
        organizing.append_item(&menu_item(
            &favorite_label,
            TOGGLE_FAVORITE_ACTION,
            shortcuts::current(TOGGLE_FAVORITE_ACTION).as_deref(),
        ));
        organizing.append_item(&menu_item(
            &gettext("Add a Tag…"),
            ADD_TAG_ACTION,
            shortcuts::current(ADD_TAG_ACTION).as_deref(),
        ));
        organizing.append_item(&menu_item(
            &gettext("Add to a Collection…"),
            ADD_TO_COLLECTION_ACTION,
            shortcuts::current(ADD_TO_COLLECTION_ACTION).as_deref(),
        ));
        let collections = self.collections_menu(&selected);
        if collections.n_items() > 0 {
            organizing.append_submenu(Some(&gettext("Collections")), &collections);
        }
        let discarding = gio::Menu::new();
        discarding.append_item(&menu_item(
            &gettext("Move to Trash"),
            TRASH_SELECTED_ACTION,
            Some("Delete"),
        ));
        let menu = gio::Menu::new();
        menu.append_section(None, &viewing);
        if selected.len() == 1 {
            menu.append_section(None, &self.creating_menu());
        }
        menu.append_section(None, &sharing);
        menu.append_section(None, &organizing);
        menu.append_section(None, &discarding);
        menu.upcast()
    }

    fn creating_menu(&self) -> gio::Menu {
        let menu = gio::Menu::new();
        self.append_annotation_items(&menu);
        menu.append_item(&menu_item(
            &gettext("Add a New Version…"),
            ADD_VERSION_ACTION,
            None,
        ));
        menu.append_item(&menu_item(
            &gettext("Find Similar…"),
            FIND_SIMILAR_ACTION,
            None,
        ));
        menu
    }

    fn collections_menu(&self, selected: &[PigouneAssetObject]) -> gio::Menu {
        let classifying = gio::Menu::new();
        if self.offers_to_move_the_selected() {
            classifying.append_item(&menu_item(
                &gettext("Move to a Collection…"),
                MOVE_TO_COLLECTION_ACTION,
                shortcuts::current(MOVE_TO_COLLECTION_ACTION).as_deref(),
            ));
        }
        let held = self.collections_holding(selected);
        let shown = match self.displayed_view() {
            AssetView::Collection(id) if held.contains(&id) => Some(id),
            _ => None,
        };
        if let Some(id) = shown {
            let name = self.collection_name(id).unwrap_or_default();
            let item = gio::MenuItem::new(
                Some(
                    &gettext("Remove from the Collection “{name}”")
                        .replace("{name}", &context_menu::shown_as_typed(&name)),
                ),
                None,
            );
            item.set_action_and_target_value(
                Some(REMOVE_FROM_COLLECTION_ACTION),
                Some(&id.to_string().to_variant()),
            );
            classifying.append_item(&item);
        }
        if held.iter().any(|id| Some(*id) != shown) {
            classifying.append_item(&shortcuts::menu_item(
                &gettext("Remove from All Collections"),
                REMOVE_FROM_ALL_COLLECTIONS_ACTION,
            ));
        }
        let menu = gio::Menu::new();
        if classifying.n_items() > 0 {
            menu.append_section(None, &classifying);
        }
        self.append_hand_moves(&menu);
        menu
    }

    fn show_selection(&self, selected: &[PigouneAssetObject]) {
        let imp = self.imp();
        let thumbnails = imp.asset_grid.thumbnails();
        match selected {
            [] => imp.asset_details.show(None, &thumbnails),
            trashed if self.is_showing_trash() => imp.asset_details.show_trashed(trashed),
            [single] => {
                imp.asset_details.show(Some(single), &thumbnails);
                self.show_animation_timing_of(single);
                let file = imp
                    .library
                    .borrow()
                    .as_ref()
                    .and_then(|library| library.page_count_file(single.asset()));
                if let Some(file) = file {
                    let window = self.clone();
                    let id = single.id();
                    glib::spawn_future_local(async move {
                        let pages = gio::spawn_blocking(move || pigoune_core::page_count(&file))
                            .await
                            .ok()
                            .flatten();
                        window.imp().asset_details.show_page_count(id, pages);
                    });
                }
            }
            several => imp.asset_details.show_group(several, &thumbnails),
        }
        self.warm_annotated_renderings(selected);
        let access = match selected {
            [single] => self.annotation_access(single),
            _ => AnnotationAccess::None,
        };
        imp.asset_details.show_annotations(access);
        self.show_text_of_selection();
        self.refresh_selected_tags();
        self.refresh_selected_collections();
    }

    fn show_animation_timing_of(&self, asset: &PigouneAssetObject) {
        let details = self.imp().asset_details.get();
        let id = asset.id();
        let format = asset.asset().format;
        let animated = asset
            .asset()
            .is_animated
            .then(|| asset.readable_source())
            .flatten();
        details.show_animation_timing(id, None);
        let Some(source) = animated else {
            return;
        };
        glib::spawn_future_local(async move {
            let timing =
                gio::spawn_blocking(move || pigoune_core::animation_timing(&source, format)).await;
            details.show_animation_timing(id, timing.ok().flatten());
        });
    }

    pub(crate) fn show_text_of_selection(&self) {
        let imp = self.imp();
        let shown = imp.asset_details.shown_asset();
        let text = shown
            .filter(|_| self.image_text_is_wanted())
            .and_then(|id| {
                let library = imp.library.borrow();
                library.as_ref()?.image_text(id).ok().flatten()
            });
        let query = imp.search_query.borrow().clone();
        imp.asset_details.show_image_text(text.as_deref(), &query);
    }

    fn append_annotation_items(&self, menu: &gio::Menu) {
        let Some(asset) = self.annotation_target() else {
            return;
        };
        menu.append_item(&shortcuts::menu_item(
            &gettext("Annotate…"),
            ANNOTATE_ACTION,
        ));
        if self.is_annotated(&asset) {
            menu.append_item(&shortcuts::menu_item(
                &gettext("Show Original"),
                SHOW_ORIGINAL_ACTION,
            ));
        }
    }

    fn is_annotated(&self, asset: &PigouneAssetObject) -> bool {
        match self.imp().library.borrow().as_ref() {
            Some(library) => library
                .annotations(asset.id())
                .map_or_else(|_| asset.annotation().is_some(), |found| found.is_some()),
            None => asset.annotation().is_some(),
        }
    }

    fn annotation_target(&self) -> Option<PigouneAssetObject> {
        if self.is_showing_trash() {
            return None;
        }
        let [single] = &self.targeted_assets()[..] else {
            return None;
        };
        Some(single.clone())
    }

    fn annotation_access(&self, asset: &PigouneAssetObject) -> AnnotationAccess {
        if self.is_showing_trash() {
            AnnotationAccess::None
        } else if asset.asset().is_animated {
            AnnotationAccess::Unavailable(gettext("Animated images cannot be annotated yet"))
        } else {
            AnnotationAccess::Allowed {
                annotated: self.is_annotated(asset),
            }
        }
    }

    async fn annotate_selected(&self) {
        let Some(asset) = self.annotation_target() else {
            return;
        };
        if self.is_editing() {
            return;
        }
        match self.annotation_access(&asset) {
            AnnotationAccess::Unavailable(reason) => {
                self.show_toast(&reason);
                return;
            }
            AnnotationAccess::None => return,
            AnnotationAccess::Allowed { .. } => {}
        }
        let id = asset.id();
        self.open_for_annotating(&asset, |window| {
            window
                .annotation_target()
                .is_some_and(|target| target.id() == id)
        })
        .await;
    }

    async fn open_for_annotating(
        &self,
        asset: &PigouneAssetObject,
        is_still_wanted: impl Fn(&Self) -> bool,
    ) {
        let id = asset.id();
        let export_name = annotated_file_name(asset.asset(), &gettext("(annotated)"));
        let generation = self.imp().library_generation.get();
        let stored = self.imp().library.borrow().as_ref().map(|library| {
            library
                .annotation_document(id)
                .map(|document| (known_everywhere(library.root()), document))
        });
        let Some(Ok((root, document))) = stored else {
            self.show_annotation_failure();
            return;
        };
        let document = document.unwrap_or_default();
        let Some(source) = asset.readable_source() else {
            self.show_annotation_failure();
            return;
        };
        let draft = ItemDraft::of(&root, asset.asset(), &document);
        let resumed = match draft.kept() {
            Some(kept) => match self.choose_what_to_do_with(asset, kept).await {
                DraftChoice::Resume(kept) => Some(kept),
                DraftChoice::Discard => {
                    draft.forget();
                    None
                }
                DraftChoice::Later => return,
            },
            None => None,
        };
        let shown = resumed.as_ref().unwrap_or(&document);
        let loaded = annotated_files::load_source(&source).await;
        let mut companions = match source.parent() {
            Some(folder) => CompanionPictures::load(folder, shown).await,
            None => CompanionPictures::default(),
        };
        companions.complete_from_a_draft(draft.folder(), shown);
        if self.is_editing() || !is_still_wanted(self) || !self.still_holds(id, generation) {
            return;
        }
        let Some(image) = loaded else {
            self.show_annotation_failure();
            return;
        };
        if image.width() > LARGEST_CAPTURE_SIDE || image.height() > LARGEST_CAPTURE_SIDE {
            self.show_image_too_large();
            return;
        }
        self.imp().asset_preview.close();
        let editor = &self.imp().editor;
        editor.open_item_with(id, &image, document, companions, export_name);
        editor.guard_the_item_with(draft, resumed);
        self.show_editor();
    }

    async fn choose_what_to_do_with(
        &self,
        asset: &PigouneAssetObject,
        kept: AnnotationDocument,
    ) -> DraftChoice {
        let alert = adw::AlertDialog::new(
            Some(&gettext("Resume the Unsaved Annotations?")),
            Some(
                &gettext(
                    "Pigoune stopped before the annotations of “{name}” were saved. You can resume where you left off.",
                )
                .replace("{name}", &asset.display_name()),
            ),
        );
        alert.add_response(DISCARD_DRAFT_RESPONSE, &gettext("_Discard"));
        alert.add_response("resume", &gettext("_Resume"));
        alert.set_response_appearance("resume", adw::ResponseAppearance::Suggested);
        alert.set_default_response(Some("resume"));
        alert.set_close_response("later");
        self.imp().item_draft_question.set(Some(&alert));
        let response = alert.choose_future(Some(self)).await;
        self.imp().item_draft_question.set(None);
        match response.as_str() {
            "resume" => DraftChoice::Resume(kept),
            DISCARD_DRAFT_RESPONSE => DraftChoice::Discard,
            _ => DraftChoice::Later,
        }
    }

    fn offer_item_draft(&self) {
        let Some(asset) = self.asset_with_a_draft() else {
            return;
        };
        let window = self.clone();
        glib::spawn_future_local(async move {
            window.open_for_annotating(&asset, |_| true).await;
        });
    }

    fn asset_with_a_draft(&self) -> Option<PigouneAssetObject> {
        let guard = self.imp().library.borrow();
        let library = guard.as_ref()?;
        let root = known_everywhere(library.root());
        ItemDraft::waiting().into_iter().find_map(|draft| {
            let Some(asset) = library.asset(draft.asset()).ok()? else {
                if draft.was_made_in(&root) {
                    draft.forget();
                }
                return None;
            };
            let saved = library
                .annotation_document(asset.id)
                .ok()?
                .unwrap_or_default();
            if asset.trashed_at_unix_ms.is_some() || !draft.is_still_about(&asset, &saved) {
                return None;
            }
            let annotation = library.annotation_render(asset.id).ok()?;
            let found = asset_object(library, asset, annotation);
            found.readable_source().is_some().then_some(found)
        })
    }

    fn still_holds(&self, id: AssetId, generation: u32) -> bool {
        self.is_library_generation(generation)
            && self
                .imp()
                .library
                .borrow()
                .as_ref()
                .and_then(|library| library.asset(id).ok().flatten())
                .is_some_and(|asset| asset.trashed_at_unix_ms.is_none())
    }

    fn show_annotation_failure(&self) {
        let alert = adw::AlertDialog::new(
            Some(&gettext("Unable to Open the Annotations")),
            Some(&gettext(
                "The image or its annotations could not be read. They may come from a newer version of Pigoune.",
            )),
        );
        alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
        alert.present(Some(self));
    }

    async fn show_selected_original(&self) {
        let Some(asset) = self.annotation_target() else {
            return;
        };
        let failure = gettext("The original could not be shown in Files");
        match asset.readable_source() {
            Some(source) => self.show_in_files(source, &failure).await,
            None => self.show_toast(&failure),
        }
    }

    fn is_showing_trash(&self) -> bool {
        self.imp().current_view.get() == AssetView::Trash
    }

    fn trash_selected(&self) {
        if self.is_showing_trash() {
            if !self.targeted_ids().is_empty() {
                self.show_toast(&gettext(
                    "These assets are already in the trash. Restore them or empty the trash.",
                ));
            }
            return;
        }
        let imp = self.imp();
        if self.is_previewing() {
            if let Some(shown) = imp.asset_preview.shown_asset()
                && self.set_trashed(&[shown.id()], true)
            {
                imp.asset_preview.drop_shown();
            }
            return;
        }
        self.set_trashed(&self.selected_ids(), true);
    }

    fn restore_selected(&self) {
        if !self.is_showing_trash() {
            return;
        }
        let preview = &self.imp().asset_preview;
        if !self.is_previewing() {
            self.set_trashed(&self.selected_ids(), false);
        } else if let Some(shown) = preview.shown_asset()
            && self.set_trashed(&[shown.id()], false)
        {
            preview.drop_shown();
        }
    }

    pub(crate) fn set_trashed(&self, assets: &[AssetId], trashed: bool) -> bool {
        if assets.is_empty()
            || !self.apply_asset_command(&AssetCommand::SetTrashed {
                assets: assets.to_vec(),
                trashed,
            })
        {
            return false;
        }
        self.schedule_counts_refresh();
        self.drop_assets_leaving_view(assets);
        if !trashed {
            self.read_image_texts();
        }
        let count = assets.len();
        let message = if trashed {
            ngettext(
                "{count} asset moved to the trash",
                "{count} assets moved to the trash",
                u32::try_from(count).unwrap_or(u32::MAX),
            )
        } else {
            ngettext(
                "{count} asset restored",
                "{count} assets restored",
                u32::try_from(count).unwrap_or(u32::MAX),
            )
        };
        self.show_undoable_toast(&message.replace("{count}", &count.to_string()));
        true
    }

    fn ask_to_empty_trash(&self) {
        let count = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.view_count(AssetView::Trash).ok())
            .unwrap_or(0);
        if count == 0 {
            self.show_toast(&gettext("The trash is already empty"));
            return;
        }
        if !self.settings().boolean(settings::CONFIRM_EMPTY_TRASH) {
            self.empty_trash();
            return;
        }
        let alert = adw::AlertDialog::new(
            Some(&gettext("Empty the Trash?")),
            Some(
                &ngettext(
                    "{count} asset will be deleted for good. This cannot be undone.",
                    "{count} assets will be deleted for good. This cannot be undone.",
                    u32::try_from(count).unwrap_or(u32::MAX),
                )
                .replace("{count}", &count.to_string()),
            ),
        );
        alert.add_responses(&[
            (CLOSE_RESPONSE, &gettext("_Cancel")),
            (EMPTY_TRASH_RESPONSE, &gettext("_Empty Trash")),
        ]);
        alert.set_response_appearance(EMPTY_TRASH_RESPONSE, adw::ResponseAppearance::Destructive);
        alert.set_default_response(Some(CLOSE_RESPONSE));
        alert.set_close_response(CLOSE_RESPONSE);
        let generation = self.imp().library_generation.get();
        alert.connect_response(
            Some(EMPTY_TRASH_RESPONSE),
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_, _| {
                    if window.is_library_generation(generation) {
                        window.empty_trash();
                    }
                }
            ),
        );
        alert.present(Some(self));
    }

    fn empty_trash(&self) {
        match self.change_library(Library::take_trash_out) {
            Some(Err(error)) => self.show_library_error(&error),
            Some(Ok(discarded)) => self.delete_discarded_files(discarded),
            None => {}
        }
        self.refresh_assets();
    }

    fn delete_discarded_files(&self, discarded: DiscardedFiles) {
        let hold = GtkWindowExt::application(self).map(|application| application.hold());
        let generation = self.imp().library_generation.get();
        let name = discarded.library_name();
        let window = self.downgrade();
        let work = gio::spawn_blocking(move || discarded.delete());
        glib::spawn_future_local(async move {
            file_deletions::finished().await;
            drop(hold);
        });
        glib::spawn_future_local(async move {
            let emptied = work.await;
            if let Ok(emptied) = emptied
                && emptied.left_behind > 0
                && let Some(window) = window.upgrade()
            {
                let warning = files_left_behind(emptied.left_behind);
                if window.is_library_generation(generation) {
                    window.show_toast(&warning);
                } else {
                    window.show_toast(&format!("{name} - {warning}"));
                }
            }
        });
    }

    pub(crate) fn change_library<R>(&self, change: impl FnOnce(&mut Library) -> R) -> Option<R> {
        let imp = self.imp();
        if imp.importing.get() && imp.library.borrow().is_none() {
            self.show_toast(&import_in_progress());
            return None;
        }
        let (result, before, after, redoable) = {
            let mut library = imp.library.borrow_mut();
            let library = library.as_mut()?;
            let before = library.latest_change();
            let result = change(library);
            (
                result,
                before,
                library.latest_change(),
                library.latest_redoable(),
            )
        };
        imp.fresh_change.set(after.filter(|_| after != before));
        self.dismiss_stale_undo_toast(after, redoable);
        self.refresh_history_buttons();
        Some(result)
    }

    fn dismiss_stale_undo_toast(&self, latest: Option<ChangeStamp>, redoable: Option<ChangeStamp>) {
        let imp = self.imp();
        let stale = imp
            .undo_toast
            .borrow()
            .as_ref()
            .is_some_and(|(_, offer)| match offer {
                ToastOffer::Undo(stamp) => latest != Some(*stamp),
                ToastOffer::Redo(stamp) => redoable != Some(*stamp),
            });
        if stale && let Some((toast, _)) = imp.undo_toast.take() {
            toast.dismiss();
        }
    }

    fn show_undoable_toast(&self, text: &str) {
        let Some(stamp) = self.imp().fresh_change.get() else {
            self.show_toast(text);
            return;
        };
        let toast = adw::Toast::new(text);
        toast.set_button_label(Some(&gettext("_Undo")));
        toast.connect_button_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.undo_change(stamp)
        ));
        self.offer_toast(&toast, ToastOffer::Undo(stamp));
    }

    fn show_redoable_toast(&self, text: &str) {
        let redoable = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .and_then(Library::latest_redoable);
        let Some(stamp) = redoable else {
            self.show_toast(text);
            return;
        };
        let toast = adw::Toast::new(text);
        toast.set_button_label(Some(&gettext("_Redo")));
        toast.connect_button_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.redo_change(stamp)
        ));
        self.offer_toast(&toast, ToastOffer::Redo(stamp));
    }

    fn offer_toast(&self, toast: &adw::Toast, offer: ToastOffer) {
        let imp = self.imp();
        toast.connect_dismissed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |dismissed| {
                let imp = window.imp();
                let is_current = imp
                    .undo_toast
                    .borrow()
                    .as_ref()
                    .is_some_and(|(current, _)| current == dismissed);
                if is_current {
                    imp.undo_toast.take();
                }
            }
        ));
        if let Some((previous, _)) = imp.undo_toast.replace(Some((toast.clone(), offer))) {
            previous.dismiss();
        }
        toasts::announce(&imp.toast_overlay, toast);
    }

    fn forget_undo_toast(&self) {
        if let Some((toast, _)) = self.imp().undo_toast.take() {
            toast.dismiss();
        }
    }

    fn connect_history_buttons(&self) {
        let imp = self.imp();
        imp.undo_button.connect_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.undo()
        ));
        imp.redo_button.connect_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.redo()
        ));
    }

    fn describe_the_header_on_hover(&self) {
        let imp = self.imp();
        imp.go_to_button
            .connect_query_tooltip(|_, _, _, _, tooltip| {
                tooltip.set_text(Some(&shortcut_tooltip(&gettext("Go To"), GO_TO_ACTION)));
                true
            });
        imp.window_title.set_has_tooltip(true);
        imp.window_title
            .connect_query_tooltip(|title, _, _, _, tooltip| {
                let shortened = shown_name::is_cut_in_the_header(title);
                if shortened {
                    tooltip.set_text(Some(&title.title()));
                }
                shortened
            });
    }

    fn refresh_history_buttons(&self) {
        let imp = self.imp();
        let (can_undo, can_redo) = imp
            .library
            .borrow()
            .as_ref()
            .map_or((false, false), |library| {
                (library.can_undo(), library.can_redo())
            });
        imp.undo_button.set_sensitive(can_undo);
        imp.redo_button.set_sensitive(can_redo);
        imp.undo_button
            .set_tooltip_text(Some(&shortcut_tooltip(&gettext("Undo"), UNDO_ACTION)));
        imp.redo_button
            .set_tooltip_text(Some(&shortcut_tooltip(&gettext("Redo"), REDO_ACTION)));
    }

    fn empty_expired_trash(&self) {
        if !self.settings().boolean(settings::AUTO_EMPTY_TRASH)
            || self.imp().library.borrow().is_none()
        {
            return;
        }
        match self.change_library(Library::take_expired_trash_out) {
            Some(Ok(discarded)) if discarded.assets() == 0 => {}
            None => {}
            Some(Ok(discarded)) => {
                let removed = discarded.assets();
                self.delete_discarded_files(discarded);
                self.refresh_assets();
                let days = TRASH_RETENTION.as_secs() / SECONDS_PER_DAY;
                self.show_toast(
                    &ngettext(
                        "{count} asset older than {days} days deleted from the trash for good",
                        "{count} assets older than {days} days deleted from the trash for good",
                        u32::try_from(removed).unwrap_or(u32::MAX),
                    )
                    .replace("{count}", &removed.to_string())
                    .replace("{days}", &days.to_string()),
                );
            }
            Some(Err(error)) => self.show_library_error(&error),
        }
    }

    fn restore_view_after_undo(&self, undone: Option<ChangeStamp>) {
        let imp = self.imp();
        let Some((saved, view)) = imp.view_to_restore.get() else {
            return;
        };
        if undone != Some(saved) {
            return;
        }
        imp.view_to_restore.set(None);
        self.go_to_view(view, Vec::new());
    }

    fn latest_change_stamp(&self) -> Option<ChangeStamp> {
        self.imp()
            .library
            .borrow()
            .as_ref()
            .and_then(Library::latest_change)
    }

    fn undo(&self) {
        if self.undo_typing() {
            return;
        }
        let stamp = self.latest_change_stamp();
        let undone = self.change_library(|library| {
            library.undo().map(|change| {
                change.map(|change| undo_message::describe(&change, library, Outcome::Undone))
            })
        });
        let succeeded = matches!(undone, Some(Ok(Some(_))));
        self.show_undo_outcome(undone, true);
        if succeeded {
            self.restore_view_after_undo(stamp);
        }
    }

    fn redo(&self) {
        if self.redo_typing() {
            return;
        }
        let redone = self.change_library(|library| {
            library.redo().map(|change| {
                change.map(|change| undo_message::describe(&change, library, Outcome::Redone))
            })
        });
        self.show_redo_outcome(redone, true);
    }

    fn redo_change(&self, stamp: ChangeStamp) {
        let redone = self.change_library(|library| {
            library.redo_change(stamp).map(|change| {
                change.map(|change| undo_message::describe(&change, library, Outcome::Redone))
            })
        });
        self.show_redo_outcome(redone, false);
    }

    fn show_redo_outcome(
        &self,
        redone: Option<Result<Option<String>, UndoError>>,
        tell_when_nothing: bool,
    ) {
        match redone {
            Some(Ok(Some(message))) => {
                self.refresh_after_history_move();
                self.refresh_open_library_info();
                self.read_image_texts();
                self.show_undoable_toast(&message);
            }
            Some(Ok(None)) if tell_when_nothing => self.show_toast(&gettext("Nothing to redo")),
            Some(Ok(None)) | None => {}
            Some(Err(error)) => {
                self.refresh_after_history_move();
                let alert = adw::AlertDialog::new(
                    Some(&gettext("Unable to Redo")),
                    Some(&error_messages::describe_undo(&error)),
                );
                alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
                alert.present(Some(self));
            }
        }
    }

    fn undo_change(&self, stamp: ChangeStamp) {
        let undone = self.change_library(|library| {
            library.undo_change(stamp).map(|change| {
                change.map(|change| undo_message::describe(&change, library, Outcome::Undone))
            })
        });
        let succeeded = matches!(undone, Some(Ok(Some(_))));
        self.show_undo_outcome(undone, false);
        if succeeded {
            self.restore_view_after_undo(Some(stamp));
        }
    }

    fn refresh_after_history_move(&self) {
        self.refresh_sidebar();
        self.refresh_grid();
        self.refresh_selected_tags();
        self.settle_preview();
        self.refresh_previewed_asset();
    }

    fn settle_preview(&self) {
        if !self.is_previewing() {
            return;
        }
        let place = if self.is_showing_trash() {
            AssetView::Trash
        } else {
            AssetView::All
        };
        let belonging = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.ids_in_view(place).ok());
        if let Some(belonging) = belonging {
            self.imp().asset_preview.keep_only(&belonging);
        }
    }

    fn refresh_previewed_asset(&self) {
        let targeted = self.targeted_assets();
        if self.is_previewing()
            && let [asset] = &targeted[..]
        {
            let stored = self
                .imp()
                .library
                .borrow()
                .as_ref()
                .and_then(|library| library.asset(asset.id()).ok().flatten());
            if let Some(stored) = stored {
                asset.set_favorite(stored.is_favorite);
                if asset.display_name() != stored.display_name {
                    asset.set_display_name(stored.display_name);
                }
                for (field, value) in [
                    (TextField::Note, &stored.note),
                    (TextField::SourceUrl, &stored.source_url),
                    (TextField::License, &stored.license),
                    (TextField::Author, &stored.author),
                ] {
                    if asset.text(field) != *value {
                        asset.set_text(field, value);
                    }
                }
            }
        }
        if targeted.len() > 1 {
            let details = &self.imp().asset_details;
            details.describe_favorites_of(&targeted);
            details.show_group_credits(&targeted);
        }
    }

    fn show_undo_outcome(
        &self,
        undone: Option<Result<Option<String>, UndoError>>,
        tell_when_nothing: bool,
    ) {
        match undone {
            Some(Ok(Some(message))) => {
                self.refresh_after_history_move();
                self.refresh_open_library_info();
                self.read_image_texts();
                self.show_redoable_toast(&message);
            }
            Some(Ok(None)) if tell_when_nothing => self.show_toast(&gettext("Nothing to undo")),
            Some(Ok(None)) | None => {}
            Some(Err(error)) => {
                self.refresh_after_history_move();
                let alert = adw::AlertDialog::new(
                    Some(&gettext("Unable to Undo")),
                    Some(&undo_message::describe_failure(
                        &error,
                        &shortcuts::current_label(UNDO_ACTION),
                    )),
                );
                alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
                alert.present(Some(self));
            }
        }
    }

    async fn copy_selected(&self) {
        if self.copy_typed_text() {
            return;
        }
        let selected = self.targeted_ids();
        if selected.is_empty() {
            return;
        }
        let before = self.clipboard().content();
        let copying = (selected, before);
        if self.imp().copying.borrow().as_ref() == Some(&copying) {
            return;
        }
        self.imp().copying.replace(Some(copying.clone()));
        self.copy_assets(&copying.0, copying.1.as_ref()).await;
        self.imp()
            .copying
            .replace_with(|latest| latest.take().filter(|latest| *latest != copying));
    }

    async fn copy_assets(&self, selected: &[AssetId], before: Option<&gdk::ContentProvider>) {
        let clipboard = self.clipboard();
        if !self.output_is_allowed(selected, Operation::Copy).await {
            return;
        }
        let request = self.imp().copy_requests.get().wrapping_add(1);
        self.imp().copy_requests.set(request);
        let replaced =
            || self.imp().copy_requests.get() != request || clipboard.content().as_ref() != before;
        loop {
            let Some(flats) = self.allowed_flat_files_for(selected, Operation::Copy).await else {
                return;
            };
            let given = self.annotations_of(selected);
            let planned = self.imp().library.borrow().as_ref().map(|library| {
                let first_name = library.asset(selected[0])?.map(|asset| asset.display_name);
                let plan = library.clipboard_plan(selected, &flats)?;
                Ok::<_, LibraryError>((plan, first_name, library.root().to_path_buf()))
            });
            let prepared = match planned {
                Some(Ok((Some(plan), first_name, root))) => {
                    let copies = copied_aside(plan).await;
                    if replaced() {
                        clipboard_install::forget(&root, &copies.unwrap_or_default());
                        return;
                    }
                    copies.map(|copies| (copies, first_name, root))
                }
                Some(Err(error)) => Err(error),
                Some(Ok((None, ..))) | None => return,
            };
            match prepared {
                Ok((copies, first_name, root)) => {
                    let sink = clipboard_install::PictureClipboard {
                        clipboard: clipboard.clone(),
                        picture: clipboard_content::picture_for(&copies).await,
                    };
                    if replaced() {
                        clipboard_install::forget(&root, &copies);
                        return;
                    }
                    if self.annotated_since(selected, given.as_ref()) {
                        clipboard_install::forget(&root, &copies);
                        if self.output_is_allowed(selected, Operation::Copy).await {
                            continue;
                        }
                        return;
                    }
                    if clipboard_install::install(&root, &sink, &copies).is_err() {
                        self.show_toast(&clipboard_install::failure_text());
                        return;
                    }
                    let message = match (copies.len(), first_name) {
                        (1, Some(name)) => gettext("“{name}” copied").replace("{name}", &name),
                        (count, _) => ngettext(
                            "{count} asset copied",
                            "{count} assets copied",
                            u32::try_from(count).unwrap_or(u32::MAX),
                        )
                        .replace("{count}", &count.to_string()),
                    };
                    self.show_toast(&message);
                }
                Err(LibraryError::StorageFull) => {
                    self.show_toast(&clipboard_install::storage_text());
                }
                Err(LibraryError::TooManyCopies) => {
                    self.show_toast(&error_messages::too_many_copies());
                }
                Err(_) => self.show_toast(&clipboard_install::failure_text()),
            }
            return;
        }
    }

    async fn paste(&self) {
        if self.paste_typed_text() {
            return;
        }
        let Some(guard) = self.begin_import_or_explain() else {
            return;
        };
        let collection = self.target_collection();
        let clipboard = self.clipboard();
        let reading = pasted_content::read(&clipboard);
        let Some(pasted) = patience::until_stopped(|| self.import_is_stopped(), reading).await
        else {
            return;
        };
        match pasted {
            Pasted::Files(paths) => self.import_paths_into(&guard, paths, collection).await,
            Pasted::Image(picture) => {
                self.import_pasted_image(&guard, picture, collection).await;
            }
            Pasted::Nothing => self.show_toast(&gettext("Nothing to paste")),
            Pasted::Unanswered => self.show_toast(&patience::unanswered_text()),
        }
    }

    pub async fn capture_screenshot(&self) {
        if self.imp().capturing.replace(true) {
            return;
        }
        let _capture = CaptureGuard {
            window: self.clone(),
        };
        if self.refuse_library_switch() {
            return;
        }
        let imp = self.imp();
        if self.is_editing()
            && imp.editor.needs_saving()
            && !self.settle_editing_before_capture().await
        {
            return;
        }
        if imp.library.borrow().is_none() {
            let last = self.settings().string(settings::LAST_LIBRARY_PATH);
            if !last.is_empty() {
                self.reopen_library_at(PathBuf::from(last.as_str())).await;
            }
        }
        if imp.library.borrow().is_none() {
            let alert = adw::AlertDialog::new(
                Some(&gettext("Open a Library First")),
                Some(&gettext(
                    "A screenshot to annotate needs a library to be kept in. Open or create a library, then try again.",
                )),
            );
            alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
            alert.present(Some(self));
            return;
        }
        if !self.settle_waiting_capture().await {
            return;
        }
        let hold = GtkWindowExt::application(self).map(|application| application.hold());
        self.set_visible(false);
        glib::timeout_future(CAPTURE_SETTLE).await;
        let shot = Shot::taken_now().await;
        if self.is_closed() {
            return;
        }
        let was_back_during_the_capture = self.is_visible();
        self.set_visible(true);
        self.present();
        drop(hold);
        if was_back_during_the_capture {
            self.receive_late_screenshot(shot).await;
        } else {
            self.annotate_screenshot(shot);
        }
    }

    fn is_closed(&self) -> bool {
        !gtk::Window::list_toplevels().contains(self.upcast_ref::<gtk::Widget>())
    }

    async fn receive_late_screenshot(&self, shot: Shot) {
        if matches!(shot, Shot::Taken(..)) && !self.settle_annotations().await {
            return;
        }
        self.annotate_screenshot(shot);
    }

    async fn settle_annotations(&self) -> bool {
        if self.is_editing()
            && self.imp().editor.needs_saving()
            && !self.settle_editing_before_capture().await
        {
            return false;
        }
        self.settle_waiting_capture().await
    }

    async fn settle_editing_before_capture(&self) -> bool {
        let dialog = adw::AlertDialog::new(
            Some(&gettext("Take a Screenshot?")),
            Some(&gettext(
                "The image being annotated is not saved. Save it first, or let the screenshot replace it.",
            )),
        );
        dialog.add_response("cancel", &gettext("_Cancel"));
        dialog.add_response("discard", &gettext("_Discard and Capture"));
        dialog.add_response("save", &gettext("_Save and Capture"));
        dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("save"));
        dialog.set_close_response("cancel");
        match dialog.choose_future(Some(self)).await.as_str() {
            "save" => self.imp().editor.request_save().await,
            "discard" => true,
            _ => false,
        }
    }

    fn annotate_screenshot(&self, shot: Shot) {
        match shot {
            Shot::Cancelled => {}
            Shot::Taken(taken, picture) => {
                let is_annotated = self.annotate_picture(&picture);
                if is_annotated
                    && self
                        .settings()
                        .boolean(settings::ONLY_KEEP_SCREENSHOTS_HERE)
                {
                    self.imp().editor.remove_once_kept(taken, self.settings());
                }
            }
            Shot::Failed => self.show_screenshot_failure(),
        }
    }

    fn show_screenshot_failure(&self) {
        let alert = adw::AlertDialog::new(
            Some(&gettext("Unable to Take the Screenshot")),
            Some(&gettext(
                "The screenshot service did not give an image. Check that your desktop can take screenshots, then try again.",
            )),
        );
        alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
        alert.present(Some(self));
    }

    async fn paste_and_annotate(&self) {
        if self.paste_typed_text() {
            return;
        }
        let picture = match pasted_content::read(&self.clipboard()).await {
            Pasted::Image(picture) => Some(picture),
            Pasted::Files(paths) => match paths.as_slice() {
                [only] => annotated_files::load_source(only)
                    .await
                    .map(NewPicture::from),
                _ => None,
            },
            Pasted::Nothing => None,
            Pasted::Unanswered => {
                self.show_toast(&patience::unanswered_text());
                return;
            }
        };
        match picture {
            Some(picture) => self.annotate_new_picture(&picture).await,
            None => self.show_toast(&gettext("No image to annotate in the clipboard")),
        }
    }

    async fn annotate_new_picture(&self, picture: &NewPicture) {
        if !self.is_editing() && self.settle_waiting_capture().await {
            self.annotate_picture(picture);
        }
    }

    fn show_image_too_large(&self) {
        let body = gettext("Images can be annotated up to {side} pixels on a side.")
            .replace("{side}", &LARGEST_CAPTURE_SIDE.to_string());
        let alert =
            adw::AlertDialog::new(Some(&gettext("Image Too Large to Annotate")), Some(&body));
        alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
        alert.present(Some(self));
    }

    #[cfg(test)]
    fn annotate_texture(&self, texture: &gdk::Texture) -> bool {
        self.annotate_picture(&NewPicture::from(texture.clone()))
    }

    fn annotate_picture(&self, picture: &NewPicture) -> bool {
        let texture = &picture.texture;
        if texture.width() > LARGEST_CAPTURE_SIDE || texture.height() > LARGEST_CAPTURE_SIDE {
            self.show_image_too_large();
            return false;
        }
        self.imp().asset_preview.close();
        self.imp().editor.forget_the_item_draft();
        self.imp().editor.open_picture(picture);
        self.show_editor();
        true
    }

    async fn import_pasted_image(
        &self,
        guard: &ImportGuard,
        picture: NewPicture,
        collection: Option<CollectionId>,
    ) {
        let name = pasted_content::image_name();
        let png = match picture.png {
            Some(png) => png,
            None => match image_conversion::png_bytes(&picture.texture).await {
                Ok(png) => glib::Bytes::from_owned(png),
                Err(_) => return,
            },
        };
        let image = ImageToImport {
            origin: ImageOrigin::Pasted,
            name: &name,
            extension: "png",
            bytes: &png,
            address: None,
        };
        self.import_image_bytes(guard, image, collection).await;
    }

    async fn import_image_bytes(
        &self,
        guard: &ImportGuard,
        image: ImageToImport<'_>,
        collection: Option<CollectionId>,
    ) {
        if !self.is_current(&guard.token) {
            self.show_toast(&gettext(
                "The library was changed, so the image was not imported",
            ));
            return;
        }
        let saved = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .map(|library| library.save_pasted_image(image.name, image.extension, image.bytes));
        match saved {
            Some(Ok(path)) => {
                self.import_paths_found_at(guard, vec![path], collection, image.address)
                    .await;
            }
            Some(Err(error)) => self.show_image_save_error(image.origin, &error),
            None => self.show_toast(&gettext(
                "The library was changed, so the image was not imported",
            )),
        }
    }

    fn paste_typed_text(&self) -> bool {
        self.activate_on_focused_text("clipboard.paste")
    }

    fn copy_typed_text(&self) -> bool {
        self.activate_on_focused_text("clipboard.copy")
    }

    fn activate_on_focused_text(&self, action: &str) -> bool {
        GtkWindowExt::focus(self).is_some_and(|focus| {
            (focus.is::<gtk::Text>() || focus.is::<gtk::TextView>() || focus.is::<gtk::Label>())
                && focus.activate_action(action, None).is_ok()
        })
    }

    fn select_all(&self) {
        if self.select_all_typed_text() {
            return;
        }
        if let Some(selection) = self.imp().asset_grid.selection() {
            selection.select_all();
        }
    }

    fn select_all_typed_text(&self) -> bool {
        self.activate_on_focused_text("selection.select-all")
    }

    async fn export_selected(&self) {
        let selected = self.targeted_ids();
        if selected.is_empty() {
            return;
        }
        let dialog = gtk::FileDialog::builder()
            .title(gettext("Export To"))
            .accept_label(gettext("_Export"))
            .modal(true)
            .build();
        let Ok(folder) = dialog.select_folder_future(Some(self)).await else {
            return;
        };
        let Some(path) = folder.path() else {
            return;
        };
        if !self.output_is_allowed(&selected, Operation::Export).await {
            return;
        }
        self.export_into(&selected, &path).await;
    }

    async fn export_into(&self, selected: &[AssetId], path: &Path) {
        let folder = gio::File::for_path(path);
        let title = ngettext(
            "Exporting {count} Asset…",
            "Exporting {count} Assets…",
            u32::try_from(selected.len()).unwrap_or(u32::MAX),
        )
        .replace("{count}", &selected.len().to_string());
        let run = ExportRun::start(self, &title);
        let flats = self.flat_files_while(selected, || !run.is_canceled()).await;
        if run.is_canceled() {
            run.finish();
            return;
        }
        let plan = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .map(|library| library.selection_export_plan(selected, path, &flats));
        let exported = match plan {
            Some(Ok(plan)) => {
                let reporter = run.reporter();
                gio::spawn_blocking(move || plan.run(reporter)).await.ok()
            }
            None => None,
            Some(Err(error)) => Some(Err(error)),
        };
        run.finish();
        match exported {
            Some(Ok(report)) => {
                if report.canceled {
                    self.show_canceled_export_toast(report.copies.len(), &folder);
                } else if !report.copies.is_empty() {
                    self.show_export_toast(report.copies.len(), &folder);
                }
                if !report.failures.is_empty() {
                    let failures: Vec<_> = report
                        .failures
                        .iter()
                        .map(|failure| conversion_report::Failure {
                            name: failure.display_name.clone(),
                            reason: conversion_report::copy_failure_reason(&failure.error),
                        })
                        .collect();
                    self.show_export_failures(&failures);
                }
            }
            Some(Err(error)) => self.show_export_error(&error),
            None => {}
        }
    }

    fn show_export_error(&self, error: &LibraryError) {
        let alert = adw::AlertDialog::new(
            Some(&gettext("Unable to Export")),
            Some(&error_messages::describe(error)),
        );
        alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
        alert.present(Some(self));
    }

    fn show_export_failures(&self, failures: &[conversion_report::Failure]) {
        let alert = adw::AlertDialog::new(
            Some(&conversion_report::failures_heading(failures.len())),
            Some(&conversion_report::failures_body(failures)),
        );
        alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
        alert.present(Some(self));
    }

    async fn export_library(&self) {
        let prepared = self.imp().library.borrow().as_ref().map(|library| {
            let plan =
                library.library_export_plan(&gettext("Unclassified"), &gettext("(annotated)"));
            (library_display_name(library.root()), plan)
        });
        match prepared {
            Some((name, Ok(plan))) => self.export_as_folders(&name, plan).await,
            Some((_, Err(error))) => self.show_export_error(&error),
            None => {}
        }
    }

    async fn export_collection(&self, id: CollectionId) {
        let prepared = self.imp().library.borrow().as_ref().map(|library| {
            let plan = library.collection_export_plan(id, &gettext("(annotated)"))?;
            let collection = library.collection(id)?;
            Ok::<_, LibraryError>(collection.map(|found| found.name).zip(plan))
        });
        match prepared {
            Some(Ok(Some((name, plan)))) => self.export_as_folders(&name, plan).await,
            Some(Ok(None)) => {}
            Some(Err(error)) => self.show_export_error(&error),
            None => self.show_toast(&import_in_progress()),
        }
    }

    async fn export_as_folders(&self, name: &str, plan: LibraryExportPlan) {
        if plan.total() == 0 {
            let message = gettext("“{name}” has no assets to export").replace("{name}", name);
            self.show_toast(&message);
            return;
        }
        let Some(expected) = self.library_token() else {
            self.show_toast(&import_in_progress());
            return;
        };
        let dialog = gtk::FileDialog::builder()
            .title(gettext("Export To"))
            .accept_label(gettext("_Export"))
            .modal(true)
            .build();
        let Ok(folder) = dialog.select_folder_future(Some(self)).await else {
            return;
        };
        let Some(destination) = folder.path() else {
            return;
        };
        let Some(agreement) = self.confirm_folder_export(name, &plan).await else {
            return;
        };
        if !self.is_current(&expected) {
            self.show_toast(&gettext("The library was changed, so nothing was exported"));
            return;
        }
        let plan = if agreement.with_credits {
            plan.with_credits(credits_table())
        } else {
            plan
        };
        let run = ExportRun::start(
            self,
            &gettext("Exporting “{name}”…").replace("{name}", name),
        );
        let flats = self
            .flat_files_while(&plan.annotated(), || !run.is_canceled())
            .await;
        if run.is_canceled() {
            run.finish();
            return;
        }
        let reporter = run.reporter();
        let outcome =
            gio::spawn_blocking(move || plan.run_with_progress(&destination, &flats, reporter))
                .await;
        run.finish();
        match outcome {
            Ok(Ok(report)) => self.finish_library_export(&report),
            Ok(Err(error)) => self.show_export_error(&error),
            Err(_) => {}
        }
    }

    async fn confirm_folder_export(
        &self,
        name: &str,
        plan: &LibraryExportPlan,
    ) -> Option<ExportAgreement> {
        let annotated = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .map(pigoune_core::Library::annotated_ids);
        let shows_what_is_hidden = match annotated {
            Some(Ok(ids)) => plan.holds_any_of(&ids),
            Some(Err(error)) => {
                self.show_export_error(&error);
                return None;
            }
            None => {
                self.show_toast(&import_in_progress());
                return None;
            }
        };
        if !shows_what_is_hidden && !plan.has_credits() {
            return Some(ExportAgreement::default());
        }
        let body = shows_what_is_hidden.then(|| {
            gettext(
                "The export contains every original image, which may still show what the annotations hide, and a copy of each annotated image with its annotations included.",
            )
        });
        let dialog = adw::AlertDialog::new(
            Some(&gettext("Export “{name}”?").replace("{name}", name)),
            body.as_deref(),
        );
        let credits = adw::SwitchRow::builder()
            .title(gettext("Add a Credits Table"))
            .subtitle(gettext(
                "A file that lists the name, author, license and source of each image, without the notes",
            ))
            .build();
        if plan.has_credits() {
            let list = gtk::ListBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .css_classes(["boxed-list"])
                .build();
            list.append(&credits);
            dialog.set_extra_child(Some(&list));
        }
        dialog.add_response("cancel", &gettext("_Cancel"));
        dialog.add_response("export", &gettext("_Export"));
        dialog.set_response_appearance("export", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some(if shows_what_is_hidden {
            "cancel"
        } else {
            "export"
        }));
        dialog.set_close_response("cancel");
        (dialog.choose_future(Some(self)).await == "export").then(|| ExportAgreement {
            with_credits: credits.is_active(),
        })
    }

    fn finish_library_export(&self, report: &LibraryExportReport) {
        let folder = gio::File::for_path(&report.folder);
        if report.canceled {
            self.show_canceled_export_toast(report.exported, &folder);
            return;
        }
        match export_outcome::outcome_of(report) {
            ExportOutcome::Complete(count) => {
                if count > 0 {
                    self.show_export_toast(count, &folder);
                }
            }
            ExportOutcome::Partial { exported, missing } => {
                let alert = adw::AlertDialog::new(
                    Some(&export_outcome::partial_heading()),
                    Some(&export_outcome::partial_body(
                        exported,
                        &folder_name(&folder),
                        &missing,
                    )),
                );
                alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
                alert.present(Some(self));
            }
        }
    }

    fn export_selected_as(&self) {
        let assets = self.targeted_assets();
        if assets.is_empty() {
            return;
        }
        let paused_frame = self.paused_preview_frame();
        let natural = output_natural_size(&assets[0]);
        let dialog = PigouneExportAsDialog::new(
            conversion_memory::load(self.settings(), natural),
            natural,
            ExportedAssets::among(&assets),
            screen_size::screen_of(self),
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |settings| {
                    conversion_memory::store(window.settings(), &settings);
                    let assets = assets.clone();
                    let paused_frame = paused_frame.clone();
                    glib::spawn_future_local(async move {
                        window
                            .convert_into_folder(&assets, paused_frame, settings)
                            .await;
                    });
                }
            ),
        );
        dialog.present(Some(self));
    }

    fn paused_preview_frame(&self) -> Option<(gdk::Texture, usize)> {
        let imp = self.imp();
        (imp.window_stack.visible_child_name().as_deref() == Some(PREVIEW_PAGE))
            .then(|| imp.asset_preview.paused_frame())
            .flatten()
    }

    async fn convert_into_folder(
        &self,
        assets: &[PigouneAssetObject],
        paused_frame: Option<(gdk::Texture, usize)>,
        settings: ConversionSettings,
    ) {
        let ids: Vec<AssetId> = assets.iter().map(PigouneAssetObject::id).collect();
        if !self.output_is_allowed(&ids, Operation::Export).await {
            return;
        }
        let dialog = gtk::FileDialog::builder()
            .title(gettext("Convert and Export"))
            .accept_label(gettext("_Export"))
            .modal(true)
            .build();
        let Ok(folder) = dialog.select_folder_future(Some(self)).await else {
            return;
        };
        self.convert_all(assets, &folder, paused_frame, settings)
            .await;
    }

    async fn convert_all(
        &self,
        assets: &[PigouneAssetObject],
        folder: &gio::File,
        paused_frame: Option<(gdk::Texture, usize)>,
        settings: ConversionSettings,
    ) {
        let Some(path) = folder.path() else {
            return;
        };
        let run = ExportRun::start(
            self,
            &conversion_report::progress_text(assets.len(), settings.format),
        );
        let mut exported = 0;
        let mut canceled = false;
        let mut failures = Vec::new();
        let frame_number = paused_frame.as_ref().map(|(_, index)| index + 1);
        let still = paused_frame.map(|(texture, _)| texture);
        let turns = ConversionTurns::default();
        let conversions = assets
            .iter()
            .map(|asset| self.converted(asset, still.clone(), settings, &turns));
        let mut conversions = InOrder::new(CONVERTED_AT_ONCE, conversions);
        for (index, asset) in assets.iter().enumerate() {
            let Some(converted) = conversions.next().await else {
                break;
            };
            let saved = match converted {
                Ok(files) => {
                    save_converted_copies(asset, &path, frame_number, settings, files).await
                }
                Err(reason) => Err(reason),
            };
            match saved {
                Ok(()) => exported += 1,
                Err(reason) => failures.push(conversion_report::Failure {
                    name: asset.display_name(),
                    reason,
                }),
            }
            let progress = ExportProgress {
                done: index + 1,
                total: assets.len(),
            };
            if run.advance(progress).is_break() {
                canceled = index + 1 < assets.len();
                break;
            }
        }
        run.finish();
        if canceled {
            self.show_canceled_export_toast(exported, folder);
        } else if exported > 0 {
            self.show_folder_toast(
                &conversion_report::success_text(exported, settings.format, &folder_name(folder)),
                folder,
            );
        }
        if !failures.is_empty() {
            self.show_export_failures(&failures);
        }
    }

    async fn converted(
        &self,
        asset: &PigouneAssetObject,
        still: Option<gdk::Texture>,
        settings: ConversionSettings,
        turns: &ConversionTurns,
    ) -> Result<Vec<Converted>, String> {
        let (file, is_vector, natural) = self.output_source(asset).await?;
        let _turn = turns
            .wait(natural, settings.target(natural, is_vector))
            .await;
        let source = image_conversion::Source {
            file: &file,
            is_vector,
            natural,
            drawn_shape: drawn_shape(asset),
            still,
        };
        image_conversion::convert_to_files(&source, settings)
            .await
            .map_err(conversion_report::reason)
    }

    async fn open_selected_with(&self) {
        let selected = self.targeted_ids();
        let [asset] = selected[..] else {
            return;
        };
        self.open_asset(asset, true).await;
    }

    async fn show_selected_in_files(&self) {
        let targeted = self.targeted_assets();
        let [asset] = targeted.as_slice() else {
            return;
        };
        let failure = gettext("The file could not be shown in Files");
        let path = if self.is_annotated(asset) {
            self.annotated_copy_to_show(asset.id()).await
        } else {
            asset.readable_source().ok_or_else(|| failure.clone())
        };
        match path {
            Ok(path) => self.show_in_files(path, &failure).await,
            Err(message) => self.show_toast(&message),
        }
    }

    async fn annotated_copy_to_show(&self, id: AssetId) -> Result<PathBuf, String> {
        let flats = self.current_flat_files_for(&[id]).await;
        match self.opening_copy(id, &flats).await {
            Ok(Some(copy)) => Ok(copy),
            Err(error) => Err(error_messages::describe(&error)),
            Ok(None) => Err(gettext("The file could not be shown in Files")),
        }
    }

    async fn opening_copy(
        &self,
        id: AssetId,
        flats: &FlatFiles,
    ) -> Result<Option<PathBuf>, LibraryError> {
        let planned = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .map(|library| library.opening_plan(id, flats));
        match planned.transpose()?.flatten() {
            Some(plan) => Ok(copied_aside(plan).await?.into_iter().next()),
            None => Ok(None),
        }
    }

    async fn show_in_files(&self, path: PathBuf, failure: &str) {
        let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(path)));
        if let Err(error) = launcher.open_containing_folder_future(Some(self)).await
            && !launch_failure::is_dismissed(&error)
        {
            self.show_toast(failure);
        }
    }

    async fn open_asset(&self, asset: AssetId, choose_application: bool) {
        if !self.output_is_allowed(&[asset], Operation::Open).await {
            return;
        }
        let Some(flats) = self.allowed_flat_files_for(&[asset], Operation::Open).await else {
            return;
        };
        let copy = match self.opening_copy(asset, &flats).await {
            Ok(Some(copy)) => copy,
            Err(error) => {
                self.show_open_with_error(&error_messages::describe(&error));
                return;
            }
            Ok(None) => return,
        };
        let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(copy)));
        launcher.set_always_ask(choose_application);
        if let Err(error) = launcher.launch_future(Some(self)).await
            && !launch_failure::is_dismissed(&error)
        {
            self.show_open_with_error(error.message());
        }
    }

    async fn prepare_selected_as_wallpaper(&self) {
        let targeted = self.targeted_assets();
        let [asset] = targeted.as_slice() else {
            return;
        };
        if self.is_showing_trash()
            || !self
                .output_is_allowed(&[asset.id()], Operation::Wallpaper)
                .await
        {
            return;
        }
        let ids = [asset.id()];
        let (asset, (file, is_vector, natural)) = loop {
            let before = self.annotations_of(&ids);
            let current = self.as_it_is_now(asset);
            let source = match self.output_source(&current).await {
                Ok(source) => source,
                Err(reason) => {
                    self.show_toast(&reason);
                    return;
                }
            };
            if self.imp().library.borrow().is_none() {
                self.show_toast(&gettext(
                    "An import is already in progress. Wait for it to finish, then try again.",
                ));
                return;
            }
            if !self.annotated_since(&ids, before.as_ref()) {
                break (current, source);
            }
            if !self.output_is_allowed(&ids, Operation::Wallpaper).await {
                return;
            }
        };
        let asset = &asset;
        let (mut screens, current) = screen_size::screens_of(self);
        if screens.is_empty() {
            let Some(size) = Dimensions::new(FALLBACK_SCREEN.0, FALLBACK_SCREEN.1) else {
                return;
            };
            screens.push(ScreenChoice {
                name: String::new(),
                size,
                scale: 1.0,
            });
        }
        let source = WallpaperSource {
            file,
            natural,
            drawn_shape: drawn_shape(asset),
            name: asset.display_name(),
            is_vector,
            colors: asset
                .asset()
                .colors
                .iter()
                .map(|color| (color.average, asset_colors::color_name(color.family)))
                .collect(),
        };
        let asset = asset.clone();
        let dialog = PigouneWallpaperDialog::new(
            source,
            (screens, current),
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |choice| {
                    let asset = asset.clone();
                    glib::spawn_future_local(async move {
                        window
                            .set_prepared_wallpaper(&asset, choice, choice.screen)
                            .await;
                    });
                }
            ),
        );
        dialog.present(Some(self));
    }

    async fn set_prepared_wallpaper(
        &self,
        asset: &PigouneAssetObject,
        choice: WallpaperChoice,
        screen: Dimensions,
    ) {
        let progress = PigouneWallpaperProgressDialog::new();
        progress.present(Some(self));
        let prepared = self
            .prepared_wallpaper(asset, choice, screen, &progress)
            .await;
        self.apply_wallpaper(prepared, &asset.display_name(), choice.adds_to_library)
            .await;
        progress.force_close();
    }

    async fn prepared_wallpaper(
        &self,
        asset: &PigouneAssetObject,
        choice: WallpaperChoice,
        screen: Dimensions,
        progress: &PigouneWallpaperProgressDialog,
    ) -> Result<PathBuf, String> {
        let (file, is_vector, natural) = self.output_source(asset).await?;
        let source = image_conversion::Source {
            file: &file,
            is_vector,
            natural,
            drawn_shape: drawn_shape(asset),
            still: None,
        };
        let place = |(width, height): (u32, u32)| {
            choice.framing.image_rect(
                Size {
                    width: f64::from(width),
                    height: f64::from(height),
                },
                Size {
                    width: f64::from(screen.width()),
                    height: f64::from(screen.height()),
                },
            )
        };
        let bytes = image_conversion::wallpaper(
            &source,
            place,
            (screen.width(), screen.height()),
            choice.look,
            if choice.adds_to_library {
                Lifetime::Kept
            } else {
                Lifetime::Passing
            },
            |step| progress.show_step(step),
        )
        .await
        .map_err(|error| format!("{error:?}"))?;
        let folder = wallpaper_cache::folder()?.join(asset.id().to_string());
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        let file = folder.join(format!(
            "{}-{}x{}.png",
            wallpaper_name(&asset.display_name()),
            screen.width(),
            screen.height()
        ));
        std::fs::write(&file, bytes).map_err(|error| error.to_string())?;
        Ok(file)
    }

    async fn apply_wallpaper(
        &self,
        prepared: Result<PathBuf, String>,
        name: &str,
        adds_to_library: bool,
    ) {
        let failure = gettext("Unable to set “{name}” as wallpaper").replace("{name}", name);
        let expected = self.library_token();
        let collection = self.target_collection();
        let result = match prepared {
            Ok(file) => {
                let window = self.downgrade();
                let later_failure = failure.clone();
                let kept = adds_to_library.then(|| file.clone());
                wallpaper::set_wallpaper(&file, move |response| {
                    let Some(window) = window.upgrade() else {
                        return;
                    };
                    match response {
                        WallpaperResponse::Applied => {
                            if let Some(kept) = kept.clone() {
                                let expected = expected.clone();
                                glib::spawn_future_local(async move {
                                    if let Some(guard) =
                                        window.begin_import_expecting(expected.as_ref())
                                    {
                                        let collection =
                                            collection.filter(|id| window.has_collection(*id));
                                        window
                                            .import_paths_into(&guard, vec![kept], collection)
                                            .await;
                                    }
                                });
                            }
                        }
                        WallpaperResponse::Failed => window.show_toast(&later_failure),
                        WallpaperResponse::Cancelled => {}
                    }
                })
                .await
            }
            Err(reason) => Err(reason),
        };
        if let Err(reason) = result {
            glib::g_warning!("pigoune", "Unable to set the wallpaper: {reason}");
            self.show_toast(&failure);
        }
    }

    fn show_open_with_error(&self, details: &str) {
        let alert =
            adw::AlertDialog::new(Some(&gettext("Unable to Open the Asset")), Some(details));
        alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
        alert.present(Some(self));
    }

    fn show_canceled_export_toast(&self, count: usize, folder: &gio::File) {
        let message = ngettext(
            "Export canceled: {count} asset was copied to “{name}”",
            "Export canceled: {count} assets were copied to “{name}”",
            u32::try_from(count).unwrap_or(u32::MAX),
        )
        .replace("{count}", &count.to_string())
        .replace("{name}", &folder_name(folder));
        self.show_folder_toast(&message, folder);
    }

    fn show_export_toast(&self, count: usize, folder: &gio::File) {
        let message = ngettext(
            "{count} asset exported to “{name}”",
            "{count} assets exported to “{name}”",
            u32::try_from(count).unwrap_or(u32::MAX),
        )
        .replace("{count}", &count.to_string())
        .replace("{name}", &folder_name(folder));
        self.show_folder_toast(&message, folder);
    }

    fn show_folder_toast(&self, message: &str, folder: &gio::File) {
        let toast = adw::Toast::new(message);
        toast.set_button_label(Some(&gettext("_Open Folder")));
        toast.connect_button_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[strong]
            folder,
            move |_| {
                gtk::FileLauncher::new(Some(&folder)).launch(
                    Some(&window),
                    gio::Cancellable::NONE,
                    launch_failure::explained_over(&window, gettext("Unable to Open the Folder")),
                );
            }
        ));
        toasts::announce(&self.imp().toast_overlay, &toast);
    }

    fn redo_typing(&self) -> bool {
        if self.imp().asset_details.holds_settled_credits() {
            return false;
        }
        GtkWindowExt::focus(self).is_some_and(|focus| {
            (focus.is::<gtk::Text>() || focus.is::<gtk::TextView>())
                && focus.activate_action("text.redo", None).is_ok()
        })
    }

    fn undo_typing(&self) -> bool {
        if self.imp().asset_details.holds_settled_credits() {
            return false;
        }
        GtkWindowExt::focus(self).is_some_and(|focus| {
            (focus.is::<gtk::Text>() || focus.is::<gtk::TextView>())
                && focus.activate_action("text.undo", None).is_ok()
        })
    }

    fn targeted_assets(&self) -> Vec<PigouneAssetObject> {
        let imp = self.imp();
        if self.is_previewing() {
            return imp.asset_preview.shown_asset().into_iter().collect();
        }
        imp.asset_grid.selected_assets()
    }

    pub(crate) fn is_previewing(&self) -> bool {
        self.imp().window_stack.visible_child_name().as_deref() == Some(PREVIEW_PAGE)
    }

    fn describe_targets(&self) {
        self.show_selection(&self.targeted_assets());
    }

    fn targeted_ids(&self) -> Vec<AssetId> {
        self.targeted_assets()
            .iter()
            .map(PigouneAssetObject::id)
            .collect()
    }

    pub(crate) fn selected_ids(&self) -> Vec<AssetId> {
        self.imp()
            .asset_grid
            .selected_assets()
            .iter()
            .map(PigouneAssetObject::id)
            .collect()
    }

    fn rename_asset(&self, asset: &PigouneAssetObject, name: &str) {
        let command = AssetCommand::Rename {
            asset: asset.id(),
            name: name.to_owned(),
        };
        if self.apply_asset_command(&command) {
            asset.set_display_name(name.trim());
            if self.imp().asset_details.is_ended_by_click() {
                self.imp().asset_grid.resort_once_released();
            } else {
                self.imp().asset_grid.resort();
            }
            self.refresh_smart_collection_counts();
        } else {
            asset.notify_display_name();
        }
    }

    fn change_asset_text(&self, asset: &PigouneAssetObject, field: TextField, value: &str) {
        if self.imp().library.borrow().is_none() {
            return;
        }
        let command = AssetCommand::SetText {
            asset: asset.id(),
            field,
            value: value.to_owned(),
        };
        if self.apply_asset_command(&command) {
            asset.set_text(field, value.trim());
            self.refresh_smart_collection_counts();
        }
    }

    fn change_group_text(&self, group: &[PigouneAssetObject], field: TextField, value: &str) {
        if self.imp().library.borrow().is_none() {
            return;
        }
        let changed: Vec<&PigouneAssetObject> = group
            .iter()
            .filter(|asset| asset.text(field) != value)
            .collect();
        let command = AssetCommand::Batch(
            changed
                .iter()
                .map(|asset| AssetCommand::SetText {
                    asset: asset.id(),
                    field,
                    value: value.to_owned(),
                })
                .collect(),
        );
        if self.apply_asset_command(&command) {
            for asset in &changed {
                asset.set_text(field, value);
            }
            self.imp().asset_details.show_group_credits(group);
            self.refresh_smart_collection_counts();
            self.show_undoable_toast(&credits_changed_text(field, changed.len()));
        }
    }

    fn refresh_smart_collection_counts(&self) {
        let has_smart_collections = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.smart_collections().ok())
            .is_some_and(|collections| !collections.is_empty());
        if has_smart_collections {
            self.schedule_counts_refresh();
        }
    }

    fn apply_asset_command(&self, command: &AssetCommand) -> bool {
        let applied = self.change_library(|library| library.apply_asset_command(command));
        match applied {
            Some(Ok(_)) => true,
            Some(Err(error)) => {
                let title = gettext("Unable to Change the Asset");
                let reason = error_messages::describe_asset(&error);
                if !self.is_showing_an_alert_saying(&title, &reason) {
                    let alert = adw::AlertDialog::new(Some(&title), Some(&reason));
                    alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
                    alert.present(Some(self));
                }
                false
            }
            None => false,
        }
    }

    fn refresh_selected_tags(&self) {
        let imp = self.imp();
        let selected = self.targeted_ids();
        if selected.is_empty() {
            return;
        }
        let read = imp.library.borrow().as_ref().map(|library| {
            let held = library.tags_held_by(&selected)?;
            let mut carried: Vec<(Tag, usize)> = Vec::new();
            for asset in &selected {
                for tag in held.get(asset).into_iter().flatten() {
                    match carried.iter_mut().find(|(known, _)| known.id == tag.id) {
                        Some((_, count)) => *count += 1,
                        None => carried.push((tag.clone(), 1)),
                    }
                }
            }
            Ok::<_, LibraryError>((carried, library.tags()?))
        });
        if let Some(Ok((mut carried, all))) = read {
            carried.sort_by_key(|(tag, _)| tag.name.to_lowercase());
            let shared = carried
                .into_iter()
                .map(|(tag, carried_by)| SharedTag {
                    tag,
                    carried_by,
                    out_of: selected.len(),
                })
                .collect();
            imp.asset_details.show_tags(shared, all);
        }
    }

    fn add_tags_to_selected(&self, names: Vec<String>) {
        let selected = self.targeted_ids();
        if selected.is_empty() {
            return;
        }
        let single_name = match names.as_slice() {
            [name] => Some(name.clone()),
            _ => None,
        };
        let commands = names
            .into_iter()
            .map(|name| TagCommand::Add {
                assets: selected.clone(),
                name,
            })
            .collect();
        let tag_counts_before = self.tag_counts_of(&selected);
        if self.apply_tag_command(&TagCommand::Batch(commands)) {
            self.refresh_selected_tags();
            self.refresh_sidebar();
            let gained = self
                .tag_counts_of(&selected)
                .iter()
                .zip(&tag_counts_before)
                .filter(|(after, before)| after > before)
                .count();
            if gained > 0 {
                self.show_undoable_toast(&tags_added_text(single_name.as_deref(), gained));
            }
        }
    }

    fn tag_counts_of(&self, assets: &[AssetId]) -> Vec<usize> {
        let library = self.imp().library.borrow();
        let Some(library) = library.as_ref() else {
            return vec![0; assets.len()];
        };
        let held = library.tags_held_by(assets).unwrap_or_default();
        assets
            .iter()
            .map(|asset| held.get(asset).map_or(0, Vec::len))
            .collect()
    }

    fn do_the_details_cover_the_images(&self) -> bool {
        let split = &self.imp().details_split;
        split.is_collapsed() && split.shows_sidebar()
    }

    fn remove_tag_from_selected(&self, tag: TagId) {
        let selected = self.targeted_ids();
        if selected.is_empty() {
            return;
        }
        let had_the_keyboard_in_details = self.imp().asset_details.holds_focus();
        let linked = selected.len() - self.assets_without_tag(tag, &selected).len();
        let command = TagCommand::Unlink {
            tag,
            assets: selected.clone(),
        };
        if !self.apply_tag_command(&command) {
            return;
        }
        self.imp().asset_grid.refresh_relations();
        self.refresh_selected_tags();
        self.schedule_counts_refresh();
        self.drop_assets_leaving_view(&selected);
        if had_the_keyboard_in_details
            && !self.is_previewing()
            && !self.do_the_details_cover_the_images()
            && self.targeted_ids().is_empty()
        {
            self.give_the_keyboard_to_the_images();
        }
        if linked > 0 {
            self.show_undoable_toast(
                &ngettext(
                    "Tag “{name}” removed from {count} asset",
                    "Tag “{name}” removed from {count} assets",
                    u32::try_from(linked).unwrap_or(u32::MAX),
                )
                .replace("{count}", &linked.to_string())
                .replace("{name}", &self.tag_name(tag).unwrap_or_default()),
            );
        }
    }

    fn refresh_selected_collections(&self) {
        if let Some((shared, _)) = self.selected_collections() {
            self.imp().asset_details.show_collections(&shared);
        }
    }

    fn can_organize_selection(&self) -> bool {
        !self.is_showing_trash() && !self.targeted_ids().is_empty()
    }

    fn ask_collection_for_selected(&self) {
        if !self.can_organize_selection() {
            return;
        }
        let Some((shared, all)) = self.selected_collections() else {
            return;
        };
        let assets = self.targeted_ids();
        let held_by_all = shared
            .iter()
            .filter(|shared| shared.held_by == shared.out_of)
            .map(|shared| shared.path.id)
            .collect();
        let offer = collection_chooser::Offer {
            title: gettext("Add to a Collection"),
            all,
            left_out: held_by_all,
            recent: self.imp().recent_collections.borrow().clone(),
            can_create: true,
            ..collection_chooser::Offer::default()
        };
        collection_chooser::present(
            self,
            offer,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |chosen| match chosen {
                    Chosen::Existing(collection) => {
                        window.drop_assets_on_collection(collection, &assets, true);
                    }
                    Chosen::New(name) => window.create_collection_with(&name, &assets),
                    Chosen::TopLevel => {}
                }
            ),
        );
    }

    fn create_collection_with(&self, name: &str, assets: &[AssetId]) {
        let prepared = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .map(|library| library.collection_to_create(name, None));
        let collection = match prepared {
            Some(Ok(collection)) => collection,
            Some(Err(error)) => {
                self.show_collection_error(&error.into());
                return;
            }
            None => {
                self.show_toast(&import_in_progress());
                return;
            }
        };
        let id = collection.id;
        let command = CollectionCommand::Batch(vec![
            CollectionCommand::Create { collection },
            CollectionCommand::AddAssets {
                collection: id,
                assets: assets.to_vec(),
            },
        ]);
        if self.apply_collection_change(&command, assets) {
            self.remember_collection(id);
            self.show_undoable_toast(
                &ngettext(
                    "Collection “{name}” created with {count} asset",
                    "Collection “{name}” created with {count} assets",
                    u32::try_from(assets.len()).unwrap_or(u32::MAX),
                )
                .replace("{count}", &assets.len().to_string())
                .replace("{name}", name),
            );
        }
    }

    fn remember_collection(&self, used: CollectionId) {
        collection_choice::remember(&mut self.imp().recent_collections.borrow_mut(), used);
    }

    fn offers_to_move_the_selected(&self) -> bool {
        matches!(
            self.dragged_from_view(),
            AssetView::All | AssetView::Unclassified | AssetView::Collection(_)
        )
    }

    fn ask_collection_to_move_selected(&self) {
        if !self.offers_to_move_the_selected() {
            return;
        }
        let source = self.dragged_from_view();
        let assets = self.targeted_ids();
        let Some((_, all)) = self.selected_collections() else {
            return;
        };
        if assets.is_empty() {
            return;
        }
        let left_out = match source {
            AssetView::Collection(source) => vec![source],
            _ => Vec::new(),
        };
        let offer = collection_chooser::Offer {
            title: gettext("Move to a Collection"),
            all,
            left_out,
            recent: self.imp().recent_collections.borrow().clone(),
            ..collection_chooser::Offer::default()
        };
        collection_chooser::present(
            self,
            offer,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |chosen| {
                    if let Chosen::Existing(collection) = chosen {
                        window.place_in_collection(source, collection, &assets, false);
                    }
                }
            ),
        );
    }

    fn ask_where_to_go(&self) {
        let settings = self.settings();
        let shows_smart_collections = settings.boolean(settings::SHOW_SMART_COLLECTIONS);
        let shows_tags = settings.boolean(settings::SHOW_TAGS);
        let read = self.imp().library.borrow().as_ref().map(|library| {
            let smart_collections = if shows_smart_collections {
                library.smart_collections()?
            } else {
                Vec::new()
            };
            let tags = if shows_tags {
                library.tags()?
            } else {
                Vec::new()
            };
            Ok::<_, LibraryError>(place_chooser::places(
                &library.collection_paths()?,
                &smart_collections,
                &tags,
            ))
        });
        let places = match read {
            Some(Ok(places)) => places,
            Some(Err(error)) => {
                self.show_library_error(&error);
                return;
            }
            None => return,
        };
        place_chooser::present(
            self,
            places,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |view| {
                    window.close_folded_sidebar();
                    window.go_to_place(view);
                }
            ),
        );
    }

    fn show_next_background(&self) {
        let key = if self.is_previewing() {
            settings::PREVIEW_BACKGROUND
        } else {
            settings::TILE_BACKGROUND
        };
        let settings = self.settings();
        let next = crate::asset_preview::background_after(&settings.string(key));
        settings::store_string(settings, key, next);
    }

    fn go_to_place(&self, view: AssetView) {
        let before = self.selected_ids();
        match view {
            AssetView::Collection(id) => self.go_to_collection(id),
            AssetView::Tag(tag) => {
                self.open_tag_from_details(tag);
                return;
            }
            _ => self.go_to_view(view, Vec::new()),
        }
        self.tell_lost_selection(&before);
    }

    fn go_to_collection(&self, id: CollectionId) {
        let imp = self.imp();
        let reveal = imp.library.borrow().as_ref().map(|library| {
            let parent = library.collection(id).ok().flatten().and_then(|c| c.parent);
            ancestors(library, parent)
        });
        if let Some(reveal) = reveal {
            self.go_to_view(AssetView::Collection(id), reveal);
        }
    }

    fn find_similar_to_selected(&self) {
        let selected = self.imp().asset_grid.selected_assets();
        let [only] = selected.as_slice() else {
            return;
        };
        let Some((name, outcome)) = self.similar_outcome(only.id()) else {
            return;
        };
        let dialog = PigouneSimilarDialog::new();
        dialog.connect_show_in_all(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |id| window.show_in_all(id)
        ));
        dialog.show_outcome(&name, outcome);
        dialog.present(Some(self));
    }

    fn similar_outcome(&self, id: AssetId) -> Option<(String, SimilarOutcome)> {
        let library = self.imp().library.borrow();
        let library = library.as_ref()?;
        let asset = library.asset(id).ok().flatten()?;
        let outcome = match library.similar_assets(id, SIMILAR_DISTANCE).ok()? {
            SimilarSearch::Pending if self.could_not_be_drawn(id) => SimilarOutcome::NoFingerprint,
            SimilarSearch::Pending => SimilarOutcome::Pending,
            SimilarSearch::NoFingerprint => SimilarOutcome::NoFingerprint,
            SimilarSearch::Found(similar) if similar.is_empty() => SimilarOutcome::NothingSimilar {
                pending: self.count_still_analyzed(library).unwrap_or(0),
            },
            SimilarSearch::Found(similar) => SimilarOutcome::Found(
                similar
                    .into_iter()
                    .take(MOST_SIMILAR_SHOWN)
                    .filter_map(|similar| {
                        let other = library.asset(similar.asset).ok().flatten()?;
                        Some(SimilarEntry {
                            id: other.id,
                            summary: asset_facts::summary_text(&other, None),
                            distance: similar.distance,
                            thumbnail: ShownThumbnail::of(library, &other),
                            name: other.display_name,
                        })
                    })
                    .collect(),
            ),
        };
        Some((asset.display_name, outcome))
    }

    pub fn import_from_outside(&self, paths: Vec<PathBuf>) {
        let imp = self.imp();
        if paths.is_empty() {
            return;
        }
        if imp.importing.get() {
            self.show_toast(&import_in_progress());
            return;
        }
        if imp.library.borrow().is_none() {
            imp.pending_import.borrow_mut().extend(paths);
            if !self.last_library_is_coming() {
                self.explain_that_images_wait_for_a_library();
            }
            return;
        }
        if self.is_editing() {
            self.show_toast(&gettext("Close the editor to import"));
            return;
        }
        imp.asset_preview.close();
        if !drop_places::accepts_files(imp.current_view.get()) {
            self.go_to_view(AssetView::All, Vec::new());
        }
        let Some(guard) = self.begin_import_or_explain() else {
            return;
        };
        let window = self.clone();
        glib::spawn_future_local(async move {
            window.import_paths_into(&guard, paths, None).await;
        });
    }

    pub fn reveal(&self, reveal: Reveal) {
        if self.is_editing() {
            self.show_toast(&gettext("Close the editor to see this result"));
            return;
        }
        if self.imp().library.borrow().is_some() {
            self.apply_reveal(reveal);
        } else {
            self.imp().pending_reveal.replace(Some(reveal));
            self.open_last_library_when_it_stays_closed();
        }
    }

    fn show_waiting_reveal(&self) {
        if self.imp().library.borrow().is_none() {
            return;
        }
        if let Some(reveal) = self.imp().pending_reveal.take() {
            self.apply_reveal(reveal);
        }
    }

    fn show_waiting_reveal_later(&self) {
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || window.show_waiting_reveal()
        ));
    }

    fn open_last_library_when_it_stays_closed(&self) {
        let last = self.settings().string(settings::LAST_LIBRARY_PATH);
        if last.is_empty() || self.last_library_is_coming() {
            return;
        }
        self.imp().reopening_given_up.set(false);
        let window = self.clone();
        glib::spawn_future_local(async move {
            window.reopen_library_at(PathBuf::from(last.as_str())).await;
        });
    }

    fn apply_reveal(&self, reveal: Reveal) {
        match reveal {
            Reveal::Asset(id) => self.show_in_all(id),
            Reveal::Search(text) => {
                let imp = self.imp();
                self.reset_search();
                imp.current_view.set(AssetView::All);
                self.remember_view(AssetView::All);
                imp.asset_preview.close();
                self.refresh_grid();
                imp.sidebar.point_out(AssetView::All);
                imp.grid_header.focus_search();
                imp.grid_header.search_entry().set_text(&text);
                imp.grid_header.search_entry().set_position(-1);
            }
        }
    }

    fn show_in_all(&self, id: AssetId) {
        let imp = self.imp();
        self.reset_search();
        imp.current_view.set(AssetView::All);
        self.remember_view(AssetView::All);
        imp.asset_preview.close();
        self.refresh_sidebar_revealing(Vec::new());
        self.refresh_grid();
        imp.sidebar.point_out(AssetView::All);
        imp.asset_grid.select_asset(id);
        imp.asset_grid.point_out_selected_next();
    }

    fn open_tag_from_details(&self, tag: TagId) {
        let before = self.selected_ids();
        settings::store_bool(self.settings(), settings::SIDEBAR_TAGS_EXPANDED, true);
        self.go_to_view(AssetView::Tag(tag), Vec::new());
        self.tell_lost_selection(&before);
    }

    fn go_to_view(&self, view: AssetView, reveal: Vec<CollectionId>) {
        let imp = self.imp();
        self.keep_place_of_the_view();
        self.note_view_chosen_by_click();
        imp.current_view.set(view);
        self.remember_view(view);
        imp.asset_preview.close();
        self.refresh_sidebar_revealing(reveal);
        self.refresh_grid();
        imp.asset_grid.start_at_the_top_without_selection();
        self.return_to_the_place_of(view);
        imp.sidebar.point_out(view);
        imp.asset_grid.point_out_selected_next();
    }

    fn selected_collections(&self) -> Option<(Vec<SharedCollection>, Vec<CollectionPath>)> {
        let imp = self.imp();
        let selected = self.targeted_ids();
        if selected.is_empty() {
            return None;
        }
        let read = imp.library.borrow().as_ref().map(|library| {
            let by_asset = library.collections_held_by(&selected)?;
            let mut held: Vec<(CollectionId, usize)> = Vec::new();
            for asset in &selected {
                for &collection in by_asset.get(asset).into_iter().flatten() {
                    match held.iter_mut().find(|(known, _)| *known == collection) {
                        Some((_, count)) => *count += 1,
                        None => held.push((collection, 1)),
                    }
                }
            }
            Ok::<_, LibraryError>((
                held,
                library.collection_paths()?,
                library.visible_collections()?,
            ))
        });
        if let Some(Ok((held, mut all, collections))) = read {
            all.sort_by_cached_key(|path| {
                path.names
                    .iter()
                    .map(|name| glib::FilenameCollationKey::from(name.as_str()))
                    .collect::<Vec<_>>()
            });
            let shared: Vec<SharedCollection> = all
                .iter()
                .filter_map(|path| {
                    let (_, held_by) = held.iter().find(|(id, _)| *id == path.id)?;
                    let look = collections
                        .iter()
                        .find(|collection| collection.id == path.id)
                        .map(|collection| collection.look.clone())
                        .unwrap_or_default();
                    Some(SharedCollection {
                        path: path.clone(),
                        look,
                        held_by: *held_by,
                        out_of: selected.len(),
                    })
                })
                .collect();
            Some((shared, all))
        } else {
            None
        }
    }

    fn unclassify_selected(&self) {
        if self.can_organize_selection() {
            self.drop_assets_on_unclassified(&self.targeted_ids());
        }
    }

    fn remove_selected_from_collection(&self, collection: CollectionId) {
        let holders: Vec<AssetId> = {
            let library = self.imp().library.borrow();
            let Some(library) = library.as_ref() else {
                return;
            };
            let targeted = self.targeted_ids();
            let held = library.collections_held_by(&targeted).unwrap_or_default();
            targeted
                .into_iter()
                .filter(|asset| {
                    held.get(asset)
                        .is_some_and(|held| held.contains(&collection))
                })
                .collect()
        };
        if holders.is_empty() {
            return;
        }
        let command = CollectionCommand::RemoveAssets {
            collection,
            assets: holders.clone(),
        };
        if self.apply_collection_change(&command, &holders) {
            self.show_undoable_toast(
                &ngettext(
                    "{count} asset removed from “{name}”",
                    "{count} assets removed from “{name}”",
                    u32::try_from(holders.len()).unwrap_or(u32::MAX),
                )
                .replace("{count}", &holders.len().to_string())
                .replace(
                    "{name}",
                    &self.collection_name(collection).unwrap_or_default(),
                ),
            );
        }
    }

    fn collections_holding(&self, selected: &[PigouneAssetObject]) -> HashSet<CollectionId> {
        let ids: Vec<AssetId> = selected.iter().map(PigouneAssetObject::id).collect();
        self.imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.collections_held_by(&ids).ok())
            .map(|held| held.into_values().flatten().collect())
            .unwrap_or_default()
    }

    fn apply_collection_change(&self, command: &CollectionCommand, assets: &[AssetId]) -> bool {
        let applied = self.change_library(|library| library.apply_collection_command(command));
        match applied {
            Some(Ok(_)) => {}
            Some(Err(error)) => {
                self.show_collection_error(&error);
                return false;
            }
            None => return false,
        }
        self.refresh_sidebar();
        self.drop_assets_leaving_view(assets);
        true
    }

    fn describe_hovered_drop(&self, hovered: Option<&HoveredDrop>) {
        let imp = self.imp();
        let key = hovered.map(|hovered| (hovered.view, hovered.keep_source));
        if imp.hovered_drop.replace(key) == key {
            return;
        }
        let text = hovered.and_then(|hovered| {
            let library = imp.library.borrow();
            drop_message::describe(hovered, self.dragged_from_view(), library.as_ref()?)
        });
        imp.asset_grid.show_drag_caption(text.as_deref());
    }

    fn drop_assets_on(&self, target: AssetView, assets: &[AssetId], keep_source: bool) {
        self.forget_copies_kept_inside();
        if self.is_showing_trash() {
            return;
        }
        match target {
            AssetView::Trash => {
                self.set_trashed(assets, true);
            }
            AssetView::Collection(to) => self.drop_assets_on_collection(to, assets, keep_source),
            AssetView::Tag(tag) => self.drop_assets_on_tag(tag, assets),
            AssetView::Favorites => self.drop_assets_on_favorites(assets),
            AssetView::Unclassified => self.drop_assets_on_unclassified(assets),
            AssetView::All | AssetView::Smart(_) => {}
        }
    }

    fn drop_assets_on_unclassified(&self, assets: &[AssetId]) {
        if self.dragged_from_view() == AssetView::Unclassified {
            return;
        }
        let command = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.unclassify_command(assets).ok().flatten());
        let Some(command) = command else {
            let count = assets.len();
            self.show_toast(
                &ngettext(
                    "{count} asset is already unclassified",
                    "{count} assets are already unclassified",
                    u32::try_from(count).unwrap_or(u32::MAX),
                )
                .replace("{count}", &count.to_string()),
            );
            return;
        };
        let count = command.affected_assets();
        if self.apply_collection_change(&command, assets) {
            self.show_undoable_toast(
                &ngettext(
                    "{count} asset removed from all its collections",
                    "{count} assets removed from all their collections",
                    u32::try_from(count).unwrap_or(u32::MAX),
                )
                .replace("{count}", &count.to_string()),
            );
        }
    }

    fn drop_assets_on_collection(&self, to: CollectionId, assets: &[AssetId], keep_source: bool) {
        self.place_in_collection(self.dragged_from_view(), to, assets, keep_source);
    }

    fn place_in_collection(
        &self,
        source: AssetView,
        to: CollectionId,
        assets: &[AssetId],
        keep_source: bool,
    ) {
        let name = self.collection_name(to).unwrap_or_default();
        let (command, message, count) = match source {
            AssetView::Collection(from) if from == to && !keep_source => return,
            AssetView::Collection(from) if !keep_source => {
                let moved = self.assets_changed_by_moving(from, to, assets);
                if moved.is_empty() {
                    self.show_already_in_toast(&name, assets.len());
                    return;
                }
                let count = moved.len();
                (
                    CollectionCommand::MoveAssets {
                        from,
                        to,
                        assets: moved,
                    },
                    ngettext(
                        "{count} asset moved to “{name}”",
                        "{count} assets moved to “{name}”",
                        u32::try_from(count).unwrap_or(u32::MAX),
                    ),
                    count,
                )
            }
            AssetView::All | AssetView::Unclassified if !keep_source => {
                let Some(command) = self.move_to_collection_command(to, assets) else {
                    self.show_already_in_toast(&name, assets.len());
                    return;
                };
                let moved = command.affected_assets();
                let plural = u32::try_from(moved).unwrap_or(u32::MAX);
                let message = if command.removes_assets() {
                    ngettext(
                        "{count} asset moved to “{name}” and removed from its other collections",
                        "{count} assets moved to “{name}” and removed from their other collections",
                        plural,
                    )
                } else {
                    ngettext(
                        "{count} asset moved to “{name}”",
                        "{count} assets moved to “{name}”",
                        plural,
                    )
                };
                (command, message, moved)
            }
            _ => {
                let fresh = self.assets_outside_collection(to, assets);
                if fresh.is_empty() {
                    self.show_already_in_toast(&name, assets.len());
                    return;
                }
                let count = fresh.len();
                (
                    CollectionCommand::AddAssets {
                        collection: to,
                        assets: fresh,
                    },
                    ngettext(
                        "{count} asset added to “{name}”",
                        "{count} assets added to “{name}”",
                        u32::try_from(count).unwrap_or(u32::MAX),
                    ),
                    count,
                )
            }
        };
        if self.apply_collection_change(&command, assets) {
            self.remember_collection(to);
            self.show_undoable_toast(
                &message
                    .replace("{count}", &count.to_string())
                    .replace("{name}", &name),
            );
        }
    }

    fn move_to_collection_command(
        &self,
        target: CollectionId,
        assets: &[AssetId],
    ) -> Option<CollectionCommand> {
        self.imp().library.borrow().as_ref().and_then(|library| {
            library
                .move_to_collection_command(assets, target)
                .ok()
                .flatten()
        })
    }

    fn show_already_in_toast(&self, name: &str, count: usize) {
        self.show_toast(
            &ngettext(
                "{count} asset is already in “{name}”",
                "{count} assets are already in “{name}”",
                u32::try_from(count).unwrap_or(u32::MAX),
            )
            .replace("{count}", &count.to_string())
            .replace("{name}", name),
        );
    }

    fn assets_changed_by_moving(
        &self,
        from: CollectionId,
        to: CollectionId,
        assets: &[AssetId],
    ) -> Vec<AssetId> {
        let library = self.imp().library.borrow();
        let Some(library) = library.as_ref() else {
            return assets.to_vec();
        };
        let Ok(held) = library.collections_held_by(assets) else {
            return Vec::new();
        };
        assets
            .iter()
            .copied()
            .filter(|asset| {
                held.get(asset)
                    .is_none_or(|held| held.contains(&from) || !held.contains(&to))
            })
            .collect()
    }

    fn assets_outside_collection(
        &self,
        collection: CollectionId,
        assets: &[AssetId],
    ) -> Vec<AssetId> {
        let library = self.imp().library.borrow();
        let Some(library) = library.as_ref() else {
            return Vec::new();
        };
        let Ok(held) = library.collections_held_by(assets) else {
            return Vec::new();
        };
        assets
            .iter()
            .copied()
            .filter(|asset| {
                held.get(asset)
                    .is_none_or(|held| !held.contains(&collection))
            })
            .collect()
    }

    fn assets_without_tag(&self, tag: TagId, assets: &[AssetId]) -> Vec<AssetId> {
        let library = self.imp().library.borrow();
        let Some(library) = library.as_ref() else {
            return Vec::new();
        };
        let Ok(held) = library.tags_held_by(assets) else {
            return Vec::new();
        };
        assets
            .iter()
            .copied()
            .filter(|asset| {
                held.get(asset)
                    .is_none_or(|carried| carried.iter().all(|found| found.id != tag))
            })
            .collect()
    }

    fn drop_assets_on_favorites(&self, assets: &[AssetId]) {
        let imp = self.imp();
        let names: Vec<(AssetId, bool, String)> = imp
            .library
            .borrow()
            .as_ref()
            .map(|library| {
                let mut found = library.assets_among(assets).unwrap_or_default();
                assets
                    .iter()
                    .filter_map(|id| found.remove(id))
                    .map(|asset| (asset.id, asset.is_favorite, asset.display_name))
                    .collect()
            })
            .unwrap_or_default();
        let fresh: Vec<&(AssetId, bool, String)> =
            names.iter().filter(|(_, favorite, _)| !favorite).collect();
        let Some((_, _, first_name)) = fresh.first().copied().or(names.first()) else {
            return;
        };
        if fresh.is_empty() {
            let text = if names.len() == 1 {
                gettext("“{name}” is already in the favorites").replace("{name}", first_name)
            } else {
                ngettext(
                    "{count} asset is already in the favorites",
                    "{count} assets are already in the favorites",
                    u32::try_from(names.len()).unwrap_or(u32::MAX),
                )
                .replace("{count}", &names.len().to_string())
            };
            self.show_toast(&text);
            return;
        }
        let fresh_ids: Vec<AssetId> = fresh.iter().map(|(id, _, _)| *id).collect();
        let applied = self.change_library(|library| {
            library.apply_asset_command(&AssetCommand::SetFavorite {
                assets: fresh_ids.clone(),
                favorite: true,
            })
        });
        match applied {
            Some(Ok(_)) => {
                for asset in imp.asset_grid.visible_assets() {
                    if fresh_ids.contains(&asset.id()) {
                        asset.set_favorite(true);
                    }
                }
                imp.asset_grid.resort_after_favorites_changed();
                self.refresh_previewed_asset();
                self.schedule_counts_refresh();
                self.show_favorite_toast(true, &fresh_ids);
            }
            Some(Err(error)) => self.show_favorite_error(&error),
            None => {}
        }
    }

    fn show_favorite_toast(&self, favorite: bool, assets: &[AssetId]) {
        let first_name = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.asset(*assets.first()?).ok().flatten())
            .map(|asset| asset.display_name)
            .unwrap_or_default();
        let count = assets.len();
        let plural = u32::try_from(count).unwrap_or(u32::MAX);
        let text = match (favorite, count) {
            (true, 1) => gettext("“{name}” added to the favorites"),
            (false, 1) => gettext("“{name}” removed from the favorites"),
            (true, _) => ngettext(
                "{count} asset added to the favorites",
                "{count} assets added to the favorites",
                plural,
            ),
            (false, _) => ngettext(
                "{count} asset removed from the favorites",
                "{count} assets removed from the favorites",
                plural,
            ),
        };
        self.show_undoable_toast(
            &text
                .replace("{count}", &count.to_string())
                .replace("{name}", &first_name),
        );
    }

    fn show_favorite_error(&self, error: &AssetError) {
        let alert = adw::AlertDialog::new(
            Some(&gettext("Unable to Change the Favorites")),
            Some(&error_messages::describe_asset(error)),
        );
        alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
        alert.present(Some(self));
    }

    fn drop_assets_on_tag(&self, tag: TagId, assets: &[AssetId]) {
        let name = self.tag_name(tag).unwrap_or_default();
        let fresh = self.assets_without_tag(tag, assets);
        if fresh.is_empty() {
            self.show_toast(
                &ngettext(
                    "{count} asset already has the tag “{name}”",
                    "{count} assets already have the tag “{name}”",
                    u32::try_from(assets.len()).unwrap_or(u32::MAX),
                )
                .replace("{count}", &assets.len().to_string())
                .replace("{name}", &name),
            );
            return;
        }
        let count = fresh.len();
        if !self.apply_tag_command(&TagCommand::Link { tag, assets: fresh }) {
            return;
        }
        self.imp().asset_grid.refresh_relations();
        self.refresh_selected_tags();
        self.schedule_counts_refresh();
        self.drop_assets_leaving_view(assets);
        self.show_undoable_toast(&tags_added_text(Some(&name), count));
    }

    fn drop_collection(&self, dragged: CollectionId, drop: CollectionDrop) {
        let imp = self.imp();
        let order = self.collection_order();
        let custom_order_shown = order.criterion == CollectionCriterion::Custom && !order.reversed;
        let collections = match imp
            .library
            .borrow()
            .as_ref()
            .map(Library::visible_collections)
        {
            Some(Ok(collections)) => collections,
            Some(Err(error)) => {
                self.show_library_error(&error);
                return;
            }
            None => return,
        };
        let tree = CollectionTree::new(collections, order, |name: &str| {
            glib::FilenameCollationKey::from(name)
        });
        let Some(plan) = collection_drop::plan(&tree, dragged, drop, custom_order_shown) else {
            return;
        };
        let changes_parent = plan
            .commands
            .iter()
            .any(|command| matches!(command, CollectionCommand::Move { .. }));
        let applied = self.change_library(|library| {
            library.apply_collection_command(&CollectionCommand::Batch(plan.commands))?;
            let parent = library.collection(dragged)?.and_then(|moved| moved.parent);
            Ok::<_, pigoune_core::CollectionError>((ancestors(library, parent), parent))
        });
        let (reveal, parent) = match applied {
            Some(Ok(placed)) => placed,
            Some(Err(error)) => {
                let alert = adw::AlertDialog::new(
                    Some(&gettext("Unable to Move the Collection")),
                    Some(&error_messages::describe_collection(&error)),
                );
                alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
                alert.present(Some(self));
                return;
            }
            None => return,
        };
        if plan.switches_to_custom_order {
            settings::store_bool(self.settings(), settings::COLLECTION_SORT_REVERSED, false);
            settings::store_string(self.settings(), settings::COLLECTION_SORT, "custom");
        }
        self.refresh_sidebar_revealing(reveal);
        self.refresh_grid();
        if changes_parent {
            let name = self.collection_name(dragged).unwrap_or_default();
            let parent_name = parent.and_then(|parent| self.collection_name(parent));
            self.show_collection_moved_toast(&name, parent_name.as_deref());
        } else if self.imp().fresh_change.get().is_some() {
            self.show_undoable_toast(&gettext("The order of the collections was changed"));
        }
    }

    fn collection_name(&self, id: CollectionId) -> Option<String> {
        self.imp()
            .library
            .borrow()
            .as_ref()?
            .collection(id)
            .ok()?
            .map(|collection| collection.name)
    }

    pub(crate) fn show_toast(&self, text: &str) {
        #[cfg(test)]
        import_tests::TOASTS.with(|shown| shown.borrow_mut().push(text.to_owned()));
        toasts::announce(&self.imp().toast_overlay, &adw::Toast::new(text));
    }

    fn drop_assets_leaving_view(&self, assets: &[AssetId]) {
        let imp = self.imp();
        let view = self.displayed_view();
        let filter = self.current_filter();
        let leaving: Vec<AssetId> = imp
            .library
            .borrow()
            .as_ref()
            .map(|library| {
                library
                    .assets_left_out(view, &filter, assets)
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        if leaving.is_empty() {
            return;
        }
        self.remove_from_grid(&leaving);
    }

    fn smart_filter_on_screen(&self) -> Option<AssetFilter> {
        let AssetView::Smart(id) = self.displayed_view() else {
            return None;
        };
        let library = self.imp().library.borrow();
        let collection = library.as_ref()?.smart_collection(id).ok()??;
        Some(collection.filter)
    }

    fn drop_assets_just_tagged(&self) {
        let asks = |filter: &AssetFilter| filter.states.contains(&AssetState::Untagged);
        let wants_untagged = asks(&self.imp().filters.borrow())
            || self.smart_filter_on_screen().is_some_and(|f| asks(&f));
        if !wants_untagged || self.is_previewing() {
            return;
        }
        let targeted = self.targeted_ids();
        let counts = self.tag_counts_of(&targeted);
        let tagged: Vec<AssetId> = targeted
            .into_iter()
            .zip(counts)
            .filter(|(_, count)| *count > 0)
            .map(|(id, _)| id)
            .collect();
        if tagged.is_empty() {
            return;
        }
        let had_the_keyboard_in_details = self.imp().asset_details.holds_focus();
        self.remove_from_grid(&tagged);
        if had_the_keyboard_in_details
            && !self.do_the_details_cover_the_images()
            && self.targeted_ids().is_empty()
        {
            self.give_the_keyboard_to_the_images();
        }
    }

    fn remove_from_grid(&self, leaving: &[AssetId]) {
        let imp = self.imp();
        imp.asset_grid.remove_assets(leaving);
        if imp.asset_grid.is_empty() {
            self.refresh_grid();
        } else if self.current_filter().narrows() {
            imp.query_pills.show_result_count(
                Some(imp.asset_grid.count()),
                &self.search_place(self.displayed_view()),
            );
        }
    }

    fn apply_tag_command(&self, command: &TagCommand) -> bool {
        let applied = self.change_library(|library| library.apply_tag_command(command));
        match applied {
            Some(Ok(_)) => true,
            Some(Err(error)) => {
                self.show_tag_error(&error);
                false
            }
            None => false,
        }
    }

    fn show_tag_error(&self, error: &TagError) {
        let alert = adw::AlertDialog::new(
            Some(&gettext("Unable to Change the Tags")),
            Some(&self.describe_tag_error(error)),
        );
        alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
        alert.present(Some(self));
    }

    fn describe_tag_error(&self, error: &TagError) -> String {
        if let TagError::NameTaken(existing) = error
            && let Some(text) = self.describe_taken_name(*existing)
        {
            return text;
        }
        error_messages::describe_tag(error)
    }

    fn describe_taken_name(&self, existing: TagId) -> Option<String> {
        let path = self
            .imp()
            .library
            .borrow()
            .as_ref()?
            .tag_path(existing)
            .ok()?;
        let (tag, parents) = path.split_last()?;
        Some(match parents.last() {
            Some(parent) => gettext("A tag named “{name}” already exists in “{parent}”.")
                .replace("{name}", &tag.name)
                .replace("{parent}", &parent.name),
            None => gettext("A tag named “{name}” already exists at the top level.")
                .replace("{name}", &tag.name),
        })
    }

    fn tag_is_already_in(&self, tag: TagId, parent: Option<TagId>) -> bool {
        self.imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.tag(tag).ok().flatten())
            .is_some_and(|found| found.parent == parent)
    }

    fn tag_name(&self, tag: TagId) -> Option<String> {
        self.imp()
            .library
            .borrow()
            .as_ref()?
            .tag(tag)
            .ok()?
            .map(|found| found.name)
    }

    fn ask_tag_name(&self, tag: TagId) {
        let Some(current_name) = self.tag_name(tag) else {
            return;
        };
        let dialog = PigouneCollectionNameDialog::new(
            &gettext("Rename Tag"),
            &gettext("_Rename"),
            &current_name,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or]
                Ok(()),
                move |name| window.rename_tag(tag, name)
            ),
        );
        dialog.present(Some(self));
    }

    fn rename_tag(&self, tag: TagId, name: &str) -> Result<(), String> {
        let renamed = self.change_library(|library| {
            library.apply_tag_command(&TagCommand::Rename {
                tag,
                name: name.to_owned(),
            })
        });
        match renamed {
            Some(Ok(_)) => {
                self.refresh_assets();
                self.refresh_selected_tags();
                Ok(())
            }
            Some(Err(TagError::NameTaken(existing))) => {
                self.offer_merge(tag, existing);
                Ok(())
            }
            Some(Err(error)) => Err(self.describe_tag_error(&error)),
            None => Ok(()),
        }
    }

    fn offer_merge(&self, from: TagId, into: TagId) {
        let (Some(from_name), Some(into_name)) = (self.tag_name(from), self.tag_name(into)) else {
            return;
        };
        let alert = adw::AlertDialog::new(
            Some(&gettext("Merge the Tags?")),
            Some(
                &gettext("The tag “{into}” already exists. Merge “{from}” into “{into}”?")
                    .replace("{into}", &into_name)
                    .replace("{from}", &from_name),
            ),
        );
        alert.add_responses(&[
            (CLOSE_RESPONSE, &gettext("_Cancel")),
            (MERGE_RESPONSE, &gettext("_Merge")),
        ]);
        alert.set_response_appearance(MERGE_RESPONSE, adw::ResponseAppearance::Suggested);
        alert.set_default_response(Some(MERGE_RESPONSE));
        alert.set_close_response(CLOSE_RESPONSE);
        alert.connect_response(
            Some(MERGE_RESPONSE),
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_, _| window.merge_tag(from, into)
            ),
        );
        alert.present(Some(self));
    }

    fn current_filter(&self) -> AssetFilter {
        let imp = self.imp();
        AssetFilter {
            text: imp.search_query.borrow().clone(),
            ..imp.filters.borrow().clone()
        }
    }

    fn ask_new_smart_collection(&self) {
        let filter = self.current_filter();
        let within = match self.displayed_view() {
            AssetView::Collection(id) => Some(id),
            _ => None,
        };
        let filter = match self.imp().current_view.get() {
            AssetView::Trash | AssetView::Smart(_) => AssetFilter::default(),
            AssetView::Favorites => AssetFilter {
                favorites_only: true,
                ..filter
            },
            AssetView::All
            | AssetView::Unclassified
            | AssetView::Collection(_)
            | AssetView::Tag(_) => filter,
        };
        let wanted = gettext("Smart Collection");
        let taken: Vec<String> = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.smart_collections().ok())
            .unwrap_or_default()
            .into_iter()
            .map(|collection| collection.name)
            .collect();
        let name = free_name(&wanted, &taken);
        let dialog = PigouneSmartCollectionDialog::new(
            &SmartCollectionDraft {
                title: &gettext("New Smart Collection"),
                confirm_label: &gettext("_Create"),
                name: &name,
                filter: &filter,
                within,
                collections: &self.collection_paths(),
                has_unknown_criteria: false,
            },
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or]
                Ok(()),
                move |name, filter, within| window.create_smart_collection(name, filter, within)
            ),
        );
        dialog.present(Some(self));
    }

    fn scope_name(&self, scope: AssetView) -> String {
        match scope {
            AssetView::All => gettext("All"),
            AssetView::Favorites => gettext("Favorites"),
            AssetView::Unclassified => gettext("Unclassified"),
            AssetView::Collection(_)
            | AssetView::Tag(_)
            | AssetView::Smart(_)
            | AssetView::Trash => self
                .imp()
                .library
                .borrow()
                .as_ref()
                .map(|library| view_name(library, scope))
                .unwrap_or_default(),
        }
    }

    fn collection_paths(&self) -> Vec<CollectionPath> {
        let library = self.imp().library.borrow();
        let paths = library.as_ref().map(Library::collection_paths);
        paths.and_then(Result::ok).unwrap_or_default()
    }

    fn create_smart_collection(
        &self,
        name: &str,
        filter: &AssetFilter,
        within: Option<CollectionId>,
    ) -> Result<(), String> {
        let created = self
            .change_library(|library| library.create_smart_collection_within(name, filter, within));
        match created {
            Some(Ok(id)) => {
                self.reset_search();
                let view = AssetView::Smart(id);
                self.imp().current_view.set(view);
                self.remember_view(view);
                self.refresh_assets();
                Ok(())
            }
            Some(Err(error)) => Err(error_messages::describe_smart_collection(&error)),
            None => Ok(()),
        }
    }

    fn ask_smart_collection_changes(&self, id: SmartCollectionId) {
        let Some(collection) = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.smart_collection(id).ok().flatten())
        else {
            return;
        };
        let edited = collection.clone();
        let dialog = PigouneSmartCollectionDialog::new(
            &SmartCollectionDraft {
                title: &gettext("Edit Smart Collection"),
                confirm_label: &gettext("_Save"),
                name: &collection.name,
                filter: &collection.filter,
                within: collection.within,
                collections: &self.collection_paths(),
                has_unknown_criteria: !collection.unknown_criteria.is_empty(),
            },
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or]
                Ok(()),
                move |name, filter, within| {
                    window.change_smart_collection(&SmartCollectionCommand::Update {
                        collection: SmartCollection {
                            name: name.to_owned(),
                            filter: filter.clone(),
                            within,
                            ..edited.clone()
                        },
                    })
                }
            ),
        );
        dialog.present(Some(self));
    }

    fn smart_collection_name(&self, collection: SmartCollectionId) -> Option<String> {
        Some(
            self.imp()
                .library
                .borrow()
                .as_ref()?
                .smart_collection(collection)
                .ok()??
                .name,
        )
    }

    fn change_smart_collection(&self, command: &SmartCollectionCommand) -> Result<(), String> {
        let changed =
            self.change_library(|library| library.apply_smart_collection_command(command));
        match changed {
            Some(Ok(_)) => {
                self.refresh_assets();
                Ok(())
            }
            Some(Err(error)) => Err(error_messages::describe_smart_collection(&error)),
            None => Ok(()),
        }
    }

    fn ask_smart_collection_deletion(&self, collection: SmartCollectionId) {
        let Some(name) = self.smart_collection_name(collection) else {
            return;
        };
        let alert = adw::AlertDialog::new(
            Some(&gettext("Delete the Smart Collection “{name}”?").replace("{name}", &name)),
            Some(&gettext(
                "Only the saved search is deleted. The assets it shows stay in the library.",
            )),
        );
        alert.add_responses(&[
            (CLOSE_RESPONSE, &gettext("_Cancel")),
            (DELETE_RESPONSE, &gettext("_Delete")),
        ]);
        alert.set_response_appearance(DELETE_RESPONSE, adw::ResponseAppearance::Destructive);
        alert.set_default_response(Some(CLOSE_RESPONSE));
        alert.set_close_response(CLOSE_RESPONSE);
        alert.connect_response(
            Some(DELETE_RESPONSE),
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_, _| window.delete_smart_collection(collection)
            ),
        );
        alert.present(Some(self));
    }

    fn delete_smart_collection(&self, collection: SmartCollectionId) {
        let name = self.smart_collection_name(collection).unwrap_or_default();
        let deleted =
            self.change_smart_collection(&SmartCollectionCommand::Delete { id: collection });
        match deleted {
            Ok(()) => self.show_undoable_toast(
                &gettext("The smart collection “{name}” was deleted").replace("{name}", &name),
            ),
            Err(message) => self.show_smart_collection_error(&message),
        }
    }

    fn show_smart_collection_error(&self, message: &str) {
        let alert = adw::AlertDialog::new(
            Some(&gettext("Unable to Change the Smart Collection")),
            Some(message),
        );
        alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
        alert.present(Some(self));
    }

    fn ask_tag_deletion(&self, tag: TagId) {
        let Some(name) = self.tag_name(tag) else {
            return;
        };
        let (used_by, sub_tags) = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .map(|library| {
                let used_by = library.view_count(AssetView::Tag(tag)).unwrap_or(0);
                let sub_tags = library
                    .tags()
                    .map_or(0, |all| tag_tree::sub_tag_count(&all, tag));
                (used_by, sub_tags)
            })
            .unwrap_or_default();
        let body = if sub_tags == 0 {
            ngettext(
                "It will be removed from {count} asset. The assets stay in the library.",
                "It will be removed from {count} assets. The assets stay in the library.",
                u32::try_from(used_by).unwrap_or(u32::MAX),
            )
            .replace("{count}", &used_by.to_string())
        } else {
            ngettext(
                "It contains {count} sub-tag. The assets stay in the library.",
                "It contains {count} sub-tags. The assets stay in the library.",
                u32::try_from(sub_tags).unwrap_or(u32::MAX),
            )
            .replace("{count}", &sub_tags.to_string())
        };
        let alert = adw::AlertDialog::new(
            Some(&gettext("Delete the Tag “{name}”?").replace("{name}", &name)),
            Some(&body),
        );
        alert.add_response(CLOSE_RESPONSE, &gettext("_Cancel"));
        if sub_tags > 0 {
            alert.add_response(
                KEEP_SUB_TAGS_RESPONSE,
                &gettext("Delete and _Move Sub-tags Up"),
            );
        }
        alert.add_response(
            DELETE_RESPONSE,
            &if sub_tags > 0 {
                gettext("_Delete with Sub-tags")
            } else {
                gettext("_Delete")
            },
        );
        alert.set_response_appearance(DELETE_RESPONSE, adw::ResponseAppearance::Destructive);
        alert.set_default_response(Some(CLOSE_RESPONSE));
        alert.set_close_response(CLOSE_RESPONSE);
        for (response, dissolve) in [(DELETE_RESPONSE, false), (KEEP_SUB_TAGS_RESPONSE, true)] {
            alert.connect_response(
                Some(response),
                glib::clone!(
                    #[weak(rename_to = window)]
                    self,
                    move |_, _| {
                        window.delete_tag(tag, dissolve);
                    }
                ),
            );
        }
        alert.present(Some(self));
    }

    fn delete_tag(&self, tag: TagId, dissolve: bool) {
        let Some(name) = self.tag_name(tag) else {
            return;
        };
        let has_sub_tags = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.sub_tags(tag).ok())
            .is_some_and(|below| !below.is_empty());
        let command = if dissolve {
            TagCommand::Dissolve { tag }
        } else {
            TagCommand::Delete { tag }
        };
        let previous_view = self.imp().current_view.get();
        let landing = self.view_after_deleting(tag, dissolve, previous_view);
        let landing_name = landing.and_then(|view| match view {
            AssetView::Tag(parent) => self.tag_name(parent),
            _ => None,
        });
        if !self.apply_tag_command(&command) {
            return;
        }
        if let Some(landing) = landing {
            self.imp().current_view.set(landing);
            self.remember_view(landing);
            self.imp().view_to_restore.set(
                self.imp()
                    .fresh_change
                    .get()
                    .map(|stamp| (stamp, previous_view)),
            );
        }
        self.refresh_assets();
        self.refresh_selected_tags();
        let text = match (dissolve, has_sub_tags) {
            (true, _) => gettext("The tag “{name}” was deleted and its sub-tags moved up"),
            (false, true) => gettext("The tag “{name}” and its sub-tags were deleted"),
            (false, false) => gettext("The tag “{name}” was deleted"),
        }
        .replace("{name}", &name);
        let text = match (landing, landing_name) {
            (_, Some(parent)) => {
                format!(
                    "{text}. {}",
                    gettext("Showing “{name}”").replace("{name}", &parent)
                )
            }
            (Some(_), None) => format!("{text}. {}", gettext("Showing the whole library")),
            (None, _) => text,
        };
        self.show_undoable_toast(&text);
    }

    fn view_after_deleting(
        &self,
        tag: TagId,
        dissolve: bool,
        current: AssetView,
    ) -> Option<AssetView> {
        let library = self.imp().library.borrow();
        let library = library.as_ref()?;
        let tags = library.tags().ok()?;
        let parent = tags.iter().find(|known| known.id == tag)?.parent;
        let removed = if dissolve {
            vec![tag]
        } else {
            tag_tree::descendants(&tags, tag)
        };
        displayed_view::view_after_tag_removal(current, &removed, parent)
    }

    fn ask_sub_tag_name(&self, parent: TagId) {
        let dialog = PigouneCollectionNameDialog::new(
            &gettext("New Sub-tag"),
            &gettext("_Create"),
            "",
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or]
                Ok(()),
                move |name| window.create_sub_tag(parent, name)
            ),
        );
        dialog.present(Some(self));
    }

    fn create_sub_tag(&self, parent: TagId, name: &str) -> Result<(), String> {
        let path = {
            let library = self.imp().library.borrow();
            let Some(library) = library.as_ref() else {
                return Ok(());
            };
            let mut names: Vec<String> = library
                .tag_path(parent)
                .map_err(|error| error_messages::describe(&error))?
                .into_iter()
                .map(|step| step.name)
                .collect();
            names.push(name.trim().to_owned());
            names.join("/")
        };
        if name.contains('/') {
            return Err(gettext("A tag name cannot contain a slash."));
        }
        let taken = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.tag_named_in(parent, name).ok().flatten());
        if let Some(existing) = taken {
            return Err(self.describe_tag_error(&TagError::NameTaken(existing.id)));
        }
        let created = self.change_library(|library| {
            library.apply_tag_command(&TagCommand::Add {
                assets: Vec::new(),
                name: path,
            })
        });
        match created {
            Some(Ok(_)) => {
                self.go_to_view(AssetView::Tag(parent), Vec::new());
                Ok(())
            }
            Some(Err(error)) => Err(self.describe_tag_error(&error)),
            None => Ok(()),
        }
    }

    fn ask_tag_parent(&self, tag: TagId) {
        self.ask_tag_destination(
            tag,
            &gettext("Move the Tag “{name}”"),
            Some(&gettext("Top Level")),
            true,
            move |window, destination| window.move_tag(tag, destination),
        );
    }

    fn ask_tag_to_merge_into(&self, tag: TagId) {
        self.ask_tag_destination(
            tag,
            &gettext("Merge the Tag “{name}” Into"),
            None,
            false,
            move |window, destination| {
                if let Some(into) = destination {
                    window.merge_tag(tag, into);
                }
            },
        );
    }

    fn ask_tag_destination(
        &self,
        tag: TagId,
        title: &str,
        top_level_label: Option<&str>,
        leave_current_parent: bool,
        on_chosen: impl Fn(&Self, Option<TagId>) + 'static,
    ) {
        let Some(name) = self.tag_name(tag) else {
            return;
        };
        let Some(tags) = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.tags().ok())
        else {
            return;
        };
        let choices = tag_chooser::destinations(&tags, tag, top_level_label, leave_current_parent);
        tag_chooser::present(
            self,
            &title.replace("{name}", &name),
            choices,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |destination| on_chosen(&window, destination)
            ),
        );
    }

    fn move_tag(&self, tag: TagId, parent: Option<TagId>) {
        if self.tag_is_already_in(tag, parent) {
            return;
        }
        if self.apply_tag_command(&TagCommand::Move { tag, parent }) {
            self.refresh_sidebar();
            self.refresh_grid();
            self.refresh_selected_tags();
            let name = self.tag_name(tag).unwrap_or_default();
            let text = match parent.and_then(|parent| self.tag_name(parent)) {
                Some(parent_name) => gettext("The tag “{name}” was moved into “{parent}”")
                    .replace("{name}", &name)
                    .replace("{parent}", &parent_name),
                None => {
                    gettext("The tag “{name}” was moved to the top level").replace("{name}", &name)
                }
            };
            self.show_undoable_toast(&text);
        }
    }

    fn merge_tag(&self, from: TagId, into: TagId) {
        let from_name = self.tag_name(from).unwrap_or_default();
        let into_name = self.tag_name(into).unwrap_or_default();
        let previous_view = self.imp().current_view.get();
        if self.apply_tag_command(&TagCommand::Merge { from, into }) {
            if previous_view == AssetView::Tag(from) {
                self.imp().current_view.set(AssetView::Tag(into));
                self.remember_view(AssetView::Tag(into));
                self.imp().view_to_restore.set(
                    self.imp()
                        .fresh_change
                        .get()
                        .map(|stamp| (stamp, previous_view)),
                );
            }
            self.refresh_assets();
            self.refresh_selected_tags();
            self.show_undoable_toast(
                &gettext("The tag “{from}” was merged into “{into}”")
                    .replace("{from}", &from_name)
                    .replace("{into}", &into_name),
            );
        }
    }

    fn connect_preview(&self) {
        let imp = self.imp();
        imp.asset_grid.connect_preview_requested(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |position| window.activate_asset(position)
        ));
        imp.asset_preview.connect_closed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |last| window.leave_preview(last.as_ref())
        ));
        imp.asset_preview.connect_shown(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.describe_targets()
        ));
    }

    fn connect_editor(&self) {
        self.imp().editor.connect_closed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || window.abandon_what_is_edited()
        ));
        self.imp().editor.connect_save(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            false,
            move |capture| window.save_capture(capture)
        ));
        self.imp().editor.connect_notice(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |text| window.show_toast(text)
        ));
        self.imp().editor.connect_picture_wanted(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |usage| window.choose_backdrop_picture(usage)
        ));
    }

    fn still_images_found(&self, text: &str) -> Vec<PigouneAssetObject> {
        let filter = AssetFilter {
            text: text.to_owned(),
            ..AssetFilter::default()
        };
        self.imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| asset_objects(library, AssetView::All, &filter).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|asset| !asset.asset().is_animated)
            .collect()
    }

    fn choose_backdrop_picture(&self, usage: PictureUse) {
        if !self.is_editing() {
            return;
        }
        let search: picture_picker::Search = Rc::new(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or_default]
            move |text| window.still_images_found(text)
        ));
        let request = picture_picker::Request {
            title: match usage {
                PictureUse::Background => gettext("Choose a Background Image"),
                PictureUse::Second(_) => gettext("Choose the Second Capture"),
                PictureUse::Placed => gettext("Choose an Image to Place"),
            },
            search,
            thumbnails: self.imp().asset_grid.thumbnails(),
        };
        let window = self.downgrade();
        picture_picker::present(self, request, move |asset| {
            let Some(window) = window.upgrade() else {
                return;
            };
            glib::spawn_future_local(async move {
                window.use_backdrop_picture(&asset, usage).await;
            });
        });
    }

    async fn use_backdrop_picture(&self, asset: &PigouneAssetObject, usage: PictureUse) {
        let editor = self.imp().editor.get();
        let asked_for = editor.shown_picture();
        if !self
            .output_is_allowed(&[asset.id()], Operation::Backdrop)
            .await
            || !self.is_editing()
            || editor.shown_picture() != asked_for
        {
            return;
        }
        let expected = editor.expect_picture(usage).named(asset.display_name());
        let loaded = match asset.display_file(self).await {
            Some(file) => thumbnails::load_shown(&file, image_conversion::SECOND_SIDE).await,
            None => None,
        };
        let is_used = match loaded {
            Some(image) => editor.use_picture(&image.texture, &expected).await,
            None => false,
        };
        editor.picture_settled();
        if !self.is_editing() || editor.shown_picture() != asked_for {
            return;
        }
        if !is_used {
            self.show_toast(
                &gettext("“{name}” could not be read").replace("{name}", &asset.display_name()),
            );
        }
    }

    pub(crate) fn save_item_annotations(&self, id: AssetId, capture: &EditedCapture) -> bool {
        let stored =
            self.imp().library.borrow_mut().as_mut().map(|library| {
                library.save_annotations_with(id, &capture.document, &capture.pictures)
            });
        match stored {
            Some(Ok(())) => {
                self.imp().asset_grid.forget_thumbnails();
                self.refresh_assets();
                self.leave_editor();
                let grid = &self.imp().asset_grid;
                grid.select_asset(id);
                grid.reveal_asset(id);
                self.show_toast(&gettext("Annotations saved"));
                self.read_image_texts();
                true
            }
            Some(Err(_)) => {
                self.show_capture_not_saved();
                false
            }
            None => {
                self.tell_that_no_library_can_save();
                false
            }
        }
    }

    fn tell_that_no_library_can_save(&self) {
        if self.imp().importing.get() {
            self.show_toast(&import_in_progress());
        } else {
            self.show_capture_not_saved();
        }
    }

    fn show_capture_not_saved(&self) {
        let alert = adw::AlertDialog::new(
            Some(&gettext("Unable to Save the Image")),
            Some(&gettext("The image could not be saved to the library.")),
        );
        alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
        alert.present(Some(self));
    }

    fn save_capture(&self, capture: &EditedCapture) -> bool {
        if let Some(id) = capture.item {
            return self.save_item_annotations(id, capture);
        }
        let folder = std::env::temp_dir().join(format!("pigoune-capture-{}", std::process::id()));
        let image = folder.join(format!("{}.png", pasted_content::capture_name()));
        let written = fs::remove_dir_all(&folder)
            .or_else(|error| match error.kind() {
                std::io::ErrorKind::NotFound => Ok(()),
                _ => Err(error),
            })
            .and_then(|()| capture_draft::create_private_folder(&folder))
            .and_then(|()| fs::write(&image, &capture.source_png));
        let collection = self.target_collection();
        let stored = match written {
            Ok(()) => self.imp().library.borrow_mut().as_mut().map(|library| {
                library.import_with_annotations_and(
                    &image,
                    &capture.document,
                    &capture.pictures,
                    collection,
                )
            }),
            Err(_) => Some(Err(AnnotatedError::Unreadable(image.clone()))),
        };
        let _ = fs::remove_dir_all(&folder);
        match stored {
            Some(Ok(id)) => {
                if self.imp().editor.has_a_taken_file()
                    && self.holds_exactly(id, &capture.source_png)
                {
                    self.imp().editor.remove_taken_file();
                }
                self.capture_saved(id);
                true
            }
            Some(Err(AnnotatedError::AlreadyPresent(existing))) => {
                self.show_capture_already_present(existing);
                false
            }
            Some(Err(_)) => {
                self.show_capture_not_saved();
                false
            }
            None => {
                self.tell_that_no_library_can_save();
                false
            }
        }
    }

    fn capture_saved(&self, id: AssetId) {
        self.apply_tag_command(&TagCommand::Add {
            assets: vec![id],
            name: CAPTURE_TAG.to_owned(),
        });
        self.refresh_assets();
        self.analyse_colors();
        self.leave_editor();
        let grid = &self.imp().asset_grid;
        grid.select_asset(id);
        grid.reveal_asset(id);
        self.show_toast(&self.capture_saved_text(id));
    }

    fn capture_saved_text(&self, id: AssetId) -> String {
        let holding = self.imp().library.borrow().as_ref().and_then(|library| {
            let held = library.collections_held_by(&[id]).ok()?;
            held.get(&id)?.first().copied()
        });
        holding
            .and_then(|collection| self.collection_name(collection))
            .map_or_else(
                || gettext("Capture saved to the library"),
                |name| gettext("Capture saved to “{name}”").replace("{name}", &name),
            )
    }

    fn show_capture_already_present(&self, existing: AssetId) {
        let name = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.asset(existing).ok().flatten())
            .map_or_else(String::new, |asset| asset.display_name);
        let alert = adw::AlertDialog::new(
            Some(&gettext("Image Already in the Library")),
            Some(&gettext("This image is already stored as “{name}”.").replace("{name}", &name)),
        );
        alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
        alert.present(Some(self));
    }

    fn show_editor(&self) {
        let imp = self.imp();
        self.withdraw_draft_question();
        self.set_library_actions_enabled(false);
        imp.window_stack.set_visible_child_name(EDITOR_PAGE);
        self.refresh_actions_behind_the_editor();
        self.refresh_import_availability();
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                if window.is_editing() && window.visible_dialog().is_none() {
                    window.imp().editor.take_the_keyboard();
                }
            }
        ));
    }

    async fn settle_waiting_capture(&self) -> bool {
        let imp = self.imp();
        if self.is_editing() && !imp.editor.is_editing_an_item() {
            return true;
        }
        let asked = imp.draft_question.upgrade();
        let Some(question) = asked.or_else(|| self.ask_about_draft()) else {
            return true;
        };
        let (sender, answer) = async_channel::bounded(1);
        question.connect_response(None, move |_, response| {
            let _ = sender.try_send(response == DISCARD_DRAFT_RESPONSE);
        });
        drop(question);
        answer.recv().await.unwrap_or(false)
    }

    fn offer_draft(&self) {
        if !self.is_editing()
            && self.imp().draft_question.upgrade().is_none()
            && self.ask_about_draft().is_none()
        {
            self.offer_item_draft();
        }
    }

    fn withdraw_draft_question(&self) {
        let imp = self.imp();
        let questions = [&imp.draft_question, &imp.item_draft_question].map(|question| {
            let shown = question.upgrade();
            question.set(None);
            shown
        });
        for question in questions.into_iter().flatten() {
            question.force_close();
        }
    }

    fn ask_about_draft(&self) -> Option<adw::AlertDialog> {
        capture_draft::Draft::previous_location().clear();
        let draft = capture_draft::Draft::standard();
        let Some((original, document)) = draft.load().or_else(|| draft.original_alone()) else {
            if draft.has_content() {
                self.show_toast(&gettext("An unsaved capture could not be recovered"));
            }
            if !draft.is_out_of_reach() {
                draft.clear();
            }
            return None;
        };
        let alert = adw::AlertDialog::new(
            Some(&gettext("Resume the Unsaved Capture?")),
            Some(&gettext(
                "A capture was being edited when Pigoune was closed. You can resume where you left off.",
            )),
        );
        alert.add_response(DISCARD_DRAFT_RESPONSE, &gettext("_Discard"));
        alert.add_response("resume", &gettext("_Resume"));
        alert.set_response_appearance("resume", adw::ResponseAppearance::Suggested);
        alert.set_default_response(Some("resume"));
        alert.set_close_response("later");
        alert.connect_response(
            None,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_, response| {
                    window.imp().draft_question.set(None);
                    if response == "later" {
                        return;
                    }
                    if response != "resume" {
                        capture_draft::Draft::standard().clear();
                        return;
                    }
                    let resumed = window.imp().editor.resume(&original, document.clone());
                    match resumed {
                        Ok(()) => window.show_editor(),
                        Err(_) => {
                            window
                                .show_toast(&gettext("An unsaved capture could not be recovered"));
                        }
                    }
                }
            ),
        );
        alert.present(Some(self));
        self.imp().draft_question.set(Some(&alert));
        Some(alert)
    }

    fn abandon_what_is_edited(&self) {
        self.imp().editor.remove_taken_file();
        self.leave_editor();
    }

    fn holds_exactly(&self, id: AssetId, picture: &[u8]) -> bool {
        self.imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| {
                let asset = library.asset(id).ok().flatten()?;
                library.original_of(&asset).ok()
            })
            .filter(|original| original.check().is_ok())
            .is_some_and(|original| fs::read(original.path()).is_ok_and(|kept| kept == picture))
    }

    fn leave_editor(&self) {
        let was_editing_a_capture = self.is_editing() && !self.imp().editor.is_editing_an_item();
        self.imp().editor.forget_the_item_draft();
        self.close_editor();
        if was_editing_a_capture {
            capture_draft::Draft::standard().clear();
        }
    }

    fn close_editor(&self) {
        let imp = self.imp();
        if !self.is_editing() {
            return;
        }
        imp.editor.close();
        imp.window_stack.set_visible_child_name(MAIN_PAGE);
        self.refresh_actions_behind_the_editor();
        self.set_library_actions_enabled(imp.library.borrow().is_some());
        self.refresh_import_availability();
        imp.asset_grid.focus_selected_later();
    }

    fn needs_leave_confirmation(&self) -> bool {
        self.imp().importing.get()
            || self.has_unsaved_item_changes()
            || self.backup_or_restore_is_running()
            || self.running_export().is_some()
    }

    fn running_export(&self) -> Option<PigouneImportProgressDialog> {
        if self.imp().importing.get() {
            return None;
        }
        self.dialogs()
            .iter::<glib::Object>()
            .flatten()
            .find_map(|dialog| dialog.downcast().ok())
    }

    async fn confirm_stopping_export(&self, export: &PigouneImportProgressDialog) -> bool {
        let dialog = adw::AlertDialog::new(
            Some(&gettext("Stop the Export and Quit?")),
            Some(&gettext(
                "An export is still running. The files not yet exported will not be in the folder.",
            )),
        );
        dialog.add_response("keep", &gettext("_Keep Exporting"));
        dialog.add_response("stop", &gettext("_Stop Export and Quit"));
        dialog.set_response_appearance("stop", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("keep"));
        dialog.set_close_response("keep");
        if dialog.choose_future(Some(self)).await != "stop" {
            return false;
        }
        export.request_cancel();
        while export.root().is_some() {
            glib::timeout_future(std::time::Duration::from_millis(100)).await;
        }
        true
    }

    fn backup_or_restore_is_running(&self) -> bool {
        self.dialogs()
            .iter::<glib::Object>()
            .flatten()
            .any(|dialog| {
                dialog
                    .downcast_ref::<PigouneBackupDialog>()
                    .is_some_and(PigouneBackupDialog::is_running)
                    || dialog
                        .downcast_ref::<PigouneRestoreDialog>()
                        .is_some_and(PigouneRestoreDialog::is_running)
            })
    }

    fn has_unsaved_item_changes(&self) -> bool {
        self.is_editing() && self.imp().editor.has_unsaved_item_changes()
    }

    pub fn confirm_then_quit(&self) {
        let window = self.clone();
        glib::spawn_future_local(async move {
            if window.confirm_leaving().await
                && let Some(application) = window.application()
            {
                if pigoune_core::deletions_are_underway() {
                    window.close_until_files_are_deleted(&application).await;
                    if !application.windows().is_empty() {
                        return;
                    }
                }
                application.quit();
            }
        });
    }

    pub async fn close_until_files_are_deleted(self, application: &impl IsA<gio::Application>) {
        let _hold = application.hold();
        self.close_without_asking();
        drop(self);
        file_deletions::finished().await;
    }

    fn close_without_asking(&self) {
        self.close_dialogs();
        self.imp().leave_confirmed.set(true);
        self.close();
        self.imp().leave_confirmed.set(false);
    }

    fn stays_for_unsaved_texts(&self) -> bool {
        let imp = self.imp();
        imp.asset_details.save_edits();
        let unsaved = imp
            .library
            .borrow()
            .as_ref()
            .and_then(|_| imp.asset_details.unsaved_texts());
        let told = imp.unsaved_texts_told.replace(unsaved.clone());
        unsaved.is_some() && unsaved != told
    }

    pub async fn confirm_leaving(&self) -> bool {
        if self.stays_for_unsaved_texts() {
            return false;
        }
        if self.backup_or_restore_is_running() {
            self.explain_that_a_backup_is_running().await;
            return false;
        }
        if self.imp().importing.get() && !self.confirm_stopping_import().await {
            return false;
        }
        if let Some(export) = self.running_export()
            && !self.confirm_stopping_export(&export).await
        {
            return false;
        }
        if self.has_unsaved_item_changes() {
            let unsaved = gettext("The annotations changed on this image have not been saved.");
            if !self.confirm_leaving_editor(&unsaved).await {
                return false;
            }
        }
        if !self.keep_draft() {
            let unsaved = gettext("This capture is not saved in the library and will be lost.");
            if !self.confirm_leaving_editor(&unsaved).await {
                return false;
            }
            self.abandon_what_is_edited();
        }
        self.save_window_state();
        self.store_finished_analyses();
        true
    }

    fn close_dialogs(&self) {
        let dialogs: Vec<adw::Dialog> = self
            .dialogs()
            .iter::<adw::Dialog>()
            .filter_map(Result::ok)
            .collect();
        for dialog in dialogs {
            dialog.force_close();
        }
    }

    fn keep_draft(&self) -> bool {
        !self.is_editing() || self.imp().editor.finish_draft()
    }

    async fn explain_that_a_backup_is_running(&self) {
        let dialog = adw::AlertDialog::new(
            Some(&gettext("A Backup or Restoration Is Running")),
            Some(&gettext(
                "Wait for it to finish, or cancel it in its window, before quitting.",
            )),
        );
        dialog.add_response("close", &gettext("_Close"));
        dialog.set_default_response(Some("close"));
        dialog.set_close_response("close");
        dialog.choose_future(Some(self)).await;
    }

    async fn confirm_stopping_import(&self) -> bool {
        let dialog = adw::AlertDialog::new(
            Some(&gettext("Stop the Import and Quit?")),
            Some(&gettext(
                "An import is still running. The files not yet imported will not be added to the library.",
            )),
        );
        dialog.add_response("keep", &gettext("_Keep Importing"));
        dialog.add_response("stop", &gettext("_Stop Import and Quit"));
        dialog.set_response_appearance("stop", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("keep"));
        dialog.set_close_response("keep");
        if dialog.choose_future(Some(self)).await != "stop" {
            return false;
        }
        self.imp().import_cancel.store(true, Ordering::Relaxed);
        while self.imp().importing.get() {
            glib::timeout_future(std::time::Duration::from_millis(100)).await;
        }
        true
    }

    async fn confirm_leaving_editor(&self, unsaved: &str) -> bool {
        let dialog = adw::AlertDialog::new(Some(&gettext("Save the Annotations?")), Some(unsaved));
        dialog.add_response("cancel", &gettext("_Cancel"));
        dialog.add_response("discard", &gettext("_Discard"));
        dialog.add_response("save", &gettext("_Save"));
        dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("save"));
        dialog.set_close_response("cancel");
        let editor = &self.imp().editor;
        let asked_about = editor.shown_picture();
        match dialog.choose_future(Some(self)).await.as_str() {
            "save" => editor.request_save().await,
            "discard" if editor.shown_picture() == asked_about => {
                editor.forget_the_item_draft();
                true
            }
            _ => false,
        }
    }

    pub(crate) fn is_editing(&self) -> bool {
        self.imp().window_stack.visible_child_name().as_deref() == Some(EDITOR_PAGE)
    }

    fn lend_details_to_preview(&self, lent: bool) {
        let imp = self.imp();
        let details = imp.asset_details.get().upcast::<gtk::Widget>();
        imp.asset_details.set_beside_preview(lent);
        if lent {
            imp.details_view.set_content(None::<&gtk::Widget>);
            imp.asset_preview.hold_details(Some(&details));
        } else {
            imp.asset_preview.hold_details(None);
            imp.details_view.set_content(Some(&details));
        }
    }

    fn activate_asset(&self, activated: Option<u32>) {
        let opens_in_application = self.settings().boolean(settings::DOUBLE_CLICK_OPENS);
        let asset = activated
            .filter(|_| opens_in_application && !self.is_showing_trash())
            .and_then(|position| usize::try_from(position).ok())
            .and_then(|index| self.imp().asset_grid.visible_assets().get(index).cloned());
        match asset {
            Some(asset) => {
                let window = self.clone();
                glib::spawn_future_local(async move {
                    window.open_asset(asset.id(), false).await;
                });
            }
            None => self.open_preview(activated),
        }
    }

    fn open_preview(&self, activated: Option<u32>) {
        let imp = self.imp();
        let selected = imp.asset_grid.selected_assets();
        let visible = imp.asset_grid.visible_assets();
        let activated = activated
            .and_then(|position| usize::try_from(position).ok())
            .and_then(|index| visible.get(index))
            .cloned();
        let browsing_selection = selected.len() > 1;
        let items = if browsing_selection {
            selected
        } else {
            visible
        };
        let start = activated.or_else(|| imp.asset_grid.selected_assets().first().cloned());
        let Some(start) = start else {
            return;
        };
        let position = items
            .iter()
            .position(|asset| asset.id() == start.id())
            .and_then(|index| u32::try_from(index).ok())
            .unwrap_or(0);
        imp.browsing_selection.set(browsing_selection);
        let flight_start = imp
            .asset_grid
            .thumbnail_bounds(start.id(), &*imp.preview_flight);
        let thumbnail = imp.asset_grid.thumbnails().remembered(start.id());
        self.lend_details_to_preview(true);
        imp.window_stack.set_visible_child_name(PREVIEW_PAGE);
        self.refresh_import_availability();
        imp.asset_preview.set_actionable(!self.is_showing_trash());
        imp.asset_preview.set_keeps_zoom(browsing_selection);
        imp.asset_preview
            .open(items, position, imp.asset_grid.thumbnails());
        self.give_the_keyboard_to_the_preview();
        if let (Some(start), Some(texture)) = (flight_start, thumbnail) {
            self.fly_into_preview(start, texture);
        }
    }

    fn take_the_keyboard_back_from_dialogs(&self) {
        self.connect_visible_dialog_notify(|window| {
            let Some(dialog) = window.visible_dialog() else {
                return;
            };
            dialog.connect_unmap(glib::clone!(
                #[weak]
                window,
                move |_| {
                    glib::idle_add_local_once(glib::clone!(
                        #[weak]
                        window,
                        move || window.recover_a_lost_keyboard()
                    ));
                }
            ));
        });
    }

    fn recover_a_lost_keyboard(&self) {
        let imp = self.imp();
        if self.visible_dialog().is_some() || self.is_editing() {
            return;
        }
        let focus = GtkWindowExt::focus(self);
        if self.is_previewing() {
            let is_typing =
                focus.is_some_and(|focus| focus.is::<gtk::Text>() || focus.is::<gtk::TextView>());
            if !is_typing {
                imp.asset_preview.grab_focus();
            }
            return;
        }
        let first_buttons: [gtk::Widget; 3] = [
            imp.history_buttons.get().upcast(),
            imp.import_button.get().upcast(),
            imp.grid_header.sidebar_button().upcast(),
        ];
        let is_under_the_sidebar =
            imp.sidebar_split.is_collapsed() && imp.sidebar_split.shows_sidebar();
        if is_under_the_sidebar {
            if focus.is_none_or(|focus| !focus.is_mapped()) {
                imp.sidebar.focus_later();
            }
            return;
        }
        let is_lost = focus.is_none_or(|focus| {
            !focus.is_mapped()
                || focus.ancestor(adw::Dialog::static_type()).is_some()
                || first_buttons
                    .iter()
                    .any(|button| focus == *button || focus.is_ancestor(button))
        });
        if is_lost && imp.asset_grid.is_mapped() {
            self.give_the_keyboard_to_the_images();
        }
    }

    fn give_the_keyboard_to_the_images(&self) {
        GtkWindowExt::set_focus(self, None::<&gtk::Widget>);
        self.imp().asset_grid.focus_later();
    }

    fn give_the_keyboard_to_the_preview(&self) {
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                if window.is_previewing() {
                    window.imp().asset_preview.grab_focus();
                }
            }
        ));
    }

    fn fly_into_preview(&self, start: graphene::Rect, texture: gdk::Texture) {
        let imp = self.imp();
        let preview = imp.asset_preview.get();
        let flight = imp.preview_flight.get();
        preview.hide_image(true);
        let landing = glib::clone!(
            #[weak]
            preview,
            #[weak]
            flight,
            #[upgrade_or]
            None,
            move || preview.image_bounds(&flight)
        );
        imp.preview_flight.fly(
            Flight {
                texture,
                from: Box::new(move || Some(start)),
                to: Box::new(landing),
                milliseconds: OPENING_FLIGHT_MILLISECONDS,
            },
            glib::clone!(
                #[weak]
                preview,
                move || preview.hide_image(false)
            ),
        );
    }

    fn fly_back_to_grid(&self, last: &PigouneAssetObject) {
        let imp = self.imp();
        let preview = imp.asset_preview.get();
        let flight = imp.preview_flight.get();
        let (Some(start), Some(texture)) = (preview.image_bounds(&flight), preview.shown_texture())
        else {
            return;
        };
        preview.hide_image(true);
        let grid = imp.asset_grid.get();
        let id = last.id();
        let landing = glib::clone!(
            #[weak]
            grid,
            #[weak]
            flight,
            #[upgrade_or]
            None,
            move || grid.thumbnail_bounds(id, &flight)
        );
        imp.preview_flight.fly(
            Flight {
                texture,
                from: Box::new(move || Some(start)),
                to: Box::new(landing),
                milliseconds: CLOSING_FLIGHT_MILLISECONDS,
            },
            glib::clone!(
                #[weak]
                preview,
                move || preview.hide_image(false)
            ),
        );
    }

    fn leave_preview(&self, last: Option<&PigouneAssetObject>) {
        let imp = self.imp();
        if imp.window_stack.visible_child_name().as_deref() != Some(PREVIEW_PAGE) {
            return;
        }
        if let Some(last) = last {
            self.fly_back_to_grid(last);
        }
        imp.window_stack.set_visible_child_name(MAIN_PAGE);
        self.refresh_import_availability();
        self.lend_details_to_preview(false);
        match last {
            Some(last) if imp.browsing_selection.get() => imp.asset_grid.reveal_asset(last.id()),
            Some(last) => imp.asset_grid.select_asset(last.id()),
            None => imp.asset_grid.reveal_selected(),
        }
        self.describe_targets();
        imp.asset_grid.focus_selected_later();
    }

    fn refresh_assets(&self) {
        self.imp().asset_preview.close();
        self.refresh_sidebar();
        self.refresh_grid();
    }

    fn refresh_after_import(&self) {
        let details = self.imp().asset_details.get();
        details.save_texts();
        if details.is_being_typed_in() && !details.waits_for_a_tag() {
            self.refresh_sidebar();
            self.refresh_grid_after_analysis();
        } else {
            self.refresh_assets();
        }
    }

    pub(crate) fn refresh_sidebar(&self) {
        self.refresh_sidebar_revealing(Vec::new());
    }

    fn refresh_sidebar_revealing(&self, reveal: Vec<CollectionId>) {
        self.imp().asset_grid.refresh_relations();
        #[cfg(test)]
        SIDEBAR_REFRESHES.with(|count| count.set(count.get() + 1));
        let imp = self.imp();
        let order = self.collection_order();
        let show_counts = self.settings().boolean(settings::SHOW_COUNTS);
        let filter = self.current_filter();
        let read = imp.library.borrow().as_ref().map(|library| {
            Ok::<_, LibraryError>((
                library.visible_collections()?,
                library.view_counts_matching(&filter)?,
                library.tags()?,
                library.smart_collections()?,
            ))
        });
        let (collections, counts, mut tags, mut smart_collections) = match read {
            Some(Ok(read)) => read,
            Some(Err(error)) => {
                self.show_library_error(&error);
                return;
            }
            None => return,
        };
        let still_exists = displayed_view::still_exists(
            imp.current_view.get(),
            &collections
                .iter()
                .map(|collection| collection.id)
                .collect::<Vec<_>>(),
            &tags.iter().map(|tag| tag.id).collect::<Vec<_>>(),
            &smart_collections
                .iter()
                .map(|collection| collection.id)
                .collect::<Vec<_>>(),
        );
        if !self.settings().boolean(settings::SHOW_TAGS) {
            tags.clear();
        }
        let show_smart_collections = self.settings().boolean(settings::SHOW_SMART_COLLECTIONS);
        if !show_smart_collections {
            smart_collections.clear();
        }
        self.smart_collection_order()
            .sort(&mut smart_collections, |name: &str| {
                glib::FilenameCollationKey::from(name)
            });
        if !still_exists {
            imp.current_view.set(AssetView::All);
        }
        let tree = CollectionTree::new(collections, order, |name: &str| {
            glib::FilenameCollationKey::from(name)
        });
        imp.sidebar.show_content(&SidebarContent {
            tree,
            counts,
            show_counts,
            selected: imp.current_view.get(),
            reveal,
            tags,
            smart_collections,
            show_smart_collections,
            folded: FoldedSections {
                collections: !self
                    .settings()
                    .boolean(settings::SIDEBAR_COLLECTIONS_EXPANDED),
                smart_collections: !self
                    .settings()
                    .boolean(settings::SIDEBAR_SMART_COLLECTIONS_EXPANDED),
                tags: !self.settings().boolean(settings::SIDEBAR_TAGS_EXPANDED),
            },
        });
        self.refresh_selected_collections();
        if !still_exists {
            self.refresh_grid();
        }
    }

    fn ask_new_collection(&self, parent: Option<CollectionId>) {
        let title = if parent.is_some() {
            gettext("New Sub-collection")
        } else {
            gettext("New Collection")
        };
        let dialog = PigouneCollectionNameDialog::new(
            &title,
            &gettext("C_reate"),
            &gettext("New Collection"),
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or]
                Ok(()),
                move |name| window.create_collection(name, parent)
            ),
        );
        dialog.present(Some(self));
    }

    fn create_collection(&self, name: &str, parent: Option<CollectionId>) -> Result<(), String> {
        let created = self.change_library(|library| {
            let id = library.create_collection(name, parent)?;
            Ok((id, ancestors(library, parent)))
        });
        match created {
            Some(Ok((id, ancestors))) => {
                self.note_view_chosen_by_click();
                self.imp().current_view.set(AssetView::Collection(id));
                self.remember_view(AssetView::Collection(id));
                self.imp().asset_preview.close();
                self.refresh_sidebar_revealing(ancestors);
                self.refresh_grid();
                Ok(())
            }
            Some(Err(error)) => Err(error_messages::describe_collection(&error)),
            None => Ok(()),
        }
    }

    fn ask_collection_deletion(&self, id: CollectionId) {
        let read = self.imp().library.borrow().as_ref().map(|library| {
            Ok::<_, pigoune_core::CollectionError>((
                library.removal_of(id)?,
                library.view_count(AssetView::Collection(id))?,
            ))
        });
        let (removal, contained) = match read {
            Some(Ok(read)) => read,
            Some(Err(error)) => {
                self.show_collection_error(&error);
                return;
            }
            None => return,
        };
        let name = self.collection_name(id).unwrap_or_default();
        let alert = adw::AlertDialog::new(
            Some(&gettext("Delete the Collection “{name}”?").replace("{name}", &name)),
            Some(&deletion_consequences(removal, contained)),
        );
        alert.add_responses(&[
            (CLOSE_RESPONSE, &gettext("_Cancel")),
            (DELETE_RESPONSE, &gettext("_Delete")),
        ]);
        alert.set_response_appearance(DELETE_RESPONSE, adw::ResponseAppearance::Destructive);
        alert.set_default_response(Some(CLOSE_RESPONSE));
        alert.set_close_response(CLOSE_RESPONSE);
        alert.connect_response(
            Some(DELETE_RESPONSE),
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_, _| window.delete_collection(id, &name)
            ),
        );
        alert.present(Some(self));
    }

    fn delete_collection(&self, id: CollectionId, name: &str) {
        let trashed = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.removal_of(id).ok())
            .map_or(0, |removal| removal.trashed_assets);
        let deleted = self.change_library(|library| {
            library.apply_collection_command(&CollectionCommand::Trash { id })
        });
        match deleted {
            Some(Ok(_)) => {
                self.refresh_assets();
                let text = if trashed == 0 {
                    gettext("Collection “{name}” deleted")
                } else {
                    ngettext(
                        "Collection “{name}” deleted, {count} asset moved to the trash",
                        "Collection “{name}” deleted, {count} assets moved to the trash",
                        u32::try_from(trashed).unwrap_or(u32::MAX),
                    )
                    .replace("{count}", &trashed.to_string())
                };
                self.show_undoable_toast(&text.replace("{name}", name));
            }
            Some(Err(error)) => self.show_collection_error(&error),
            None => {}
        }
    }

    pub(crate) fn show_collection_error(&self, error: &pigoune_core::CollectionError) {
        let alert = adw::AlertDialog::new(
            Some(&gettext("Unable to Change the Collections")),
            Some(&error_messages::describe_collection(error)),
        );
        alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
        alert.present(Some(self));
    }

    fn ask_collection_parent(&self, id: CollectionId) {
        let Some(name) = self.collection_name(id) else {
            return;
        };
        let read = self.imp().library.borrow().as_ref().map(|library| {
            Ok::<_, LibraryError>((library.visible_collections()?, library.collection_paths()?))
        });
        let Some(Ok((collections, paths))) = read else {
            return;
        };
        let has_parent = collections
            .iter()
            .any(|collection| collection.id == id && collection.parent.is_some());
        let unavailable = collection_choice::unavailable_destinations(&collections, id);
        let top_level = has_parent.then(|| gettext("Top Level"));
        let offer = collection_chooser::Offer {
            title: gettext("Move the Collection “{name}”").replace("{name}", &name),
            all: paths,
            left_out: unavailable,
            top_level,
            ..collection_chooser::Offer::default()
        };
        collection_chooser::present(
            self,
            offer,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |chosen| match chosen {
                    Chosen::TopLevel => window.move_collection(id, None),
                    Chosen::Existing(parent) => window.move_collection(id, Some(parent)),
                    Chosen::New(_) => {}
                }
            ),
        );
    }

    fn move_collection(&self, id: CollectionId, parent: Option<CollectionId>) {
        let name = self.collection_name(id).unwrap_or_default();
        let parent_name = parent.and_then(|parent| self.collection_name(parent));
        let applied = self.change_library(|library| {
            library.apply_collection_command(&CollectionCommand::Move { id, parent })?;
            Ok::<_, pigoune_core::CollectionError>(ancestors(library, parent))
        });
        match applied {
            Some(Ok(reveal)) => {
                self.refresh_sidebar_revealing(reveal);
                self.refresh_grid();
                self.show_collection_moved_toast(&name, parent_name.as_deref());
            }
            Some(Err(error)) => {
                let alert = adw::AlertDialog::new(
                    Some(&gettext("Unable to Move the Collection")),
                    Some(&error_messages::describe_collection(&error)),
                );
                alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
                alert.present(Some(self));
            }
            None => {}
        }
    }

    fn show_collection_moved_toast(&self, name: &str, parent_name: Option<&str>) {
        let text = match parent_name {
            Some(parent_name) => gettext("The collection “{name}” was moved into “{parent}”")
                .replace("{name}", name)
                .replace("{parent}", parent_name),
            None => gettext("The collection “{name}” was moved to the top level")
                .replace("{name}", name),
        };
        self.show_undoable_toast(&text);
    }

    fn ask_collection_name(&self, id: CollectionId) {
        let current_name = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.collection(id).ok().flatten())
            .map(|collection| collection.name);
        let Some(current_name) = current_name else {
            return;
        };
        let dialog = PigouneCollectionNameDialog::new(
            &gettext("Rename Collection"),
            &gettext("_Rename"),
            &current_name,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or]
                Ok(()),
                move |name| window.rename_collection(id, name)
            ),
        );
        dialog.present(Some(self));
    }

    fn ask_collection_look(&self, id: CollectionId) {
        let collection = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.collection(id).ok().flatten());
        let Some(collection) = collection else {
            return;
        };
        let dialog = PigouneCollectionLookDialog::new(
            &collection.name,
            &collection.look,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or]
                Ok(()),
                move |look| window.restyle_collection(id, look)
            ),
        );
        dialog.present(Some(self));
    }

    fn left_out_collection_entries(&self) -> Vec<LeftOutEntry> {
        self.imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.visible_collections().ok())
            .map_or_else(Vec::new, |collections| {
                collection_skipping::left_out_entries(&collections)
            })
    }

    fn include_in_duplicate_search(&self, id: CollectionId) -> Result<ChangeStamp, Refusal> {
        let changed = self.change_library(|library| {
            library.apply_collection_command(&CollectionCommand::SkipDuplicates { id, skip: false })
        });
        match changed {
            Some(Ok(_)) => {
                self.refresh_sidebar();
                self.imp().fresh_change.get().ok_or_else(Refusal::default)
            }
            Some(Err(error)) => Err(Refusal {
                title: gettext("Unable to Include the Collection"),
                body: error_messages::describe_collection(&error),
                try_again: false,
            }),
            None => Err(Refusal::default()),
        }
    }

    fn toggle_duplicate_skipping(&self, id: CollectionId) {
        let Some((name, skipped)) = self
            .imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.collection(id).ok().flatten())
            .map(|collection| (collection.name, collection.skip_duplicates))
        else {
            return;
        };
        let leaving_out = !skipped;
        let alert = adw::AlertDialog::new(
            Some(&collection_skipping::confirmation_title(&name, leaving_out)),
            Some(&collection_skipping::confirmation_body(leaving_out)),
        );
        alert.add_responses(&[
            (CLOSE_RESPONSE, &gettext("_Cancel")),
            (
                SKIP_DUPLICATES_RESPONSE,
                &collection_skipping::confirmation_button(leaving_out),
            ),
        ]);
        alert.set_response_appearance(SKIP_DUPLICATES_RESPONSE, adw::ResponseAppearance::Suggested);
        alert.set_default_response(Some(CLOSE_RESPONSE));
        alert.set_close_response(CLOSE_RESPONSE);
        alert.connect_response(
            Some(SKIP_DUPLICATES_RESPONSE),
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_, _| window.set_duplicate_skipping(id, leaving_out)
            ),
        );
        alert.present(Some(self));
    }

    fn set_duplicate_skipping(&self, id: CollectionId, skip: bool) {
        let changed = self.change_library(|library| {
            library.apply_collection_command(&CollectionCommand::SkipDuplicates { id, skip })
        });
        match changed {
            Some(Ok(_)) => self.refresh_sidebar(),
            Some(Err(error)) => self.show_toast(&error_messages::describe_collection(&error)),
            None => {}
        }
    }

    fn restyle_collection(&self, id: CollectionId, look: &CollectionLook) -> Result<(), String> {
        let restyled = self.change_library(|library| {
            library.apply_collection_command(&CollectionCommand::Restyle {
                id,
                look: look.clone(),
            })
        });
        match restyled {
            Some(Ok(_)) => {
                self.refresh_sidebar();
                Ok(())
            }
            Some(Err(error)) => Err(error_messages::describe_collection(&error)),
            None => Ok(()),
        }
    }

    fn rename_collection(&self, id: CollectionId, name: &str) -> Result<(), String> {
        let renamed = self.change_library(|library| {
            library.apply_collection_command(&CollectionCommand::Rename {
                id,
                name: name.to_owned(),
            })
        });
        match renamed {
            Some(Ok(_)) => {
                self.refresh_assets();
                Ok(())
            }
            Some(Err(error)) => Err(error_messages::describe_collection(&error)),
            None => Ok(()),
        }
    }

    fn remember_view(&self, view: AssetView) {
        settings::store_string(
            self.settings(),
            settings::LAST_VIEW,
            &view_setting::to_setting(view),
        );
    }

    fn search_place(&self, view: AssetView) -> String {
        match view {
            AssetView::All => gettext("the whole library"),
            AssetView::Trash => gettext("the trash"),
            AssetView::Favorites
            | AssetView::Unclassified
            | AssetView::Collection(_)
            | AssetView::Tag(_)
            | AssetView::Smart(_) => gettext("“{name}”").replace("{name}", &self.scope_name(view)),
        }
    }

    fn view_has_sub_tags(&self, view: AssetView) -> bool {
        let AssetView::Tag(id) = view else {
            return false;
        };
        self.imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.sub_tags(id).ok())
            .is_some_and(|children| !children.is_empty())
    }

    fn announce_search_place(&self) {
        let imp = self.imp();
        let current = imp.current_view.get();
        let everywhere = displayed_view::everywhere(
            self.settings().boolean(settings::SEARCH_EVERYWHERE),
            imp.view_chosen_by_click.get(),
        );
        let name = self.scope_name(current);
        let choosable = current != AssetView::All && displayed_view::can_widen(current);
        self.show_search_scope_choice(everywhere);
        let scope = if choosable {
            let detail = (!everywhere && self.view_has_sub_tags(current))
                .then(|| gettext("“{name}”, with its sub-tags").replace("{name}", &name));
            SearchScope {
                label: if everywhere {
                    gettext("Everywhere")
                } else {
                    name.clone()
                },
                wide: everywhere,
                menu_name: Some(name),
                detail,
            }
        } else if current == AssetView::All {
            SearchScope {
                label: gettext("Everywhere"),
                wide: true,
                menu_name: None,
                detail: None,
            }
        } else {
            SearchScope {
                label: if current == AssetView::Trash {
                    gettext("Trash")
                } else {
                    name
                },
                wide: false,
                menu_name: None,
                detail: None,
            }
        };
        imp.grid_header.show_search_scope(&scope);
        imp.grid_header
            .search_entry()
            .set_placeholder_text(Some(&gettext("Search…")));
    }

    fn show_search_scope_choice(&self, everywhere: bool) {
        if let Some(action) = self
            .lookup_action("search-scope")
            .and_downcast::<gio::SimpleAction>()
        {
            action.set_state(&(if everywhere { "everywhere" } else { "here" }).to_variant());
        }
    }

    fn searched_view(&self, view: AssetView, filter: &AssetFilter) -> AssetView {
        let everywhere = displayed_view::everywhere(
            self.settings().boolean(settings::SEARCH_EVERYWHERE),
            self.imp().view_chosen_by_click.get(),
        );
        displayed_view::shown(view, everywhere, filter.narrows())
    }

    fn dragged_from_view(&self) -> AssetView {
        displayed_view::drop_source(self.imp().current_view.get(), self.displayed_view())
    }

    pub(crate) fn displayed_view(&self) -> AssetView {
        self.searched_view(self.imp().current_view.get(), &self.current_filter())
    }

    pub(crate) fn refresh_grid(&self) {
        self.refresh_grid_following(FollowSelection::Yes);
    }

    pub(crate) fn refresh_grid_in_place(&self) {
        self.refresh_grid_following(FollowSelection::No);
    }

    pub(crate) fn refresh_grid_after_analysis(&self) {
        if !self.imp().asset_details.is_being_typed_in() {
            self.refresh_grid_in_place();
            return;
        }
        if self.imp().refreshes_after_typing.replace(true) {
            return;
        }
        glib::timeout_add_local_once(
            TYPING_CHECK_DELAY,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move || {
                    window.imp().refreshes_after_typing.set(false);
                    window.refresh_grid_after_analysis();
                }
            ),
        );
    }

    fn refresh_grid_following(&self, follow: FollowSelection) {
        self.refresh_import_availability();
        let imp = self.imp();
        let filter = self.current_filter();
        let view = self.searched_view(imp.current_view.get(), &filter);
        let previously_selected = self.selected_ids();
        let read = imp.library.borrow().as_ref().map(|library| {
            Ok::<_, LibraryError>((
                asset_objects(library, view, &filter)?,
                library.view_count(AssetView::All)?,
                view_name(library, view),
                hand_order_of(library, view)?,
            ))
        });
        match read {
            Some(Ok((assets, library_total, view_name, hand_order))) => {
                let page = if library_total == 0 && view != AssetView::Trash {
                    EMPTY_PAGE
                } else {
                    ASSETS_PAGE
                };
                let searching = filter.narrows();
                if assets.is_empty() && searching {
                    self.describe_missing_results(view, &view_name, &filter);
                } else if assets.is_empty() {
                    self.describe_empty_view(view, &view_name);
                }
                imp.asset_grid.show_nothing(assets.is_empty());
                let place = self.search_place(view);
                imp.query_pills
                    .show_result_count(searching.then_some(assets.len()), &place);
                self.announce_search_place();
                let reordered = imp.asset_grid.follow_hand_order(hand_order.as_deref());
                imp.asset_grid.show_assets(&assets);
                if reordered {
                    imp.asset_grid.resort_as_arranged();
                }
                self.show_sort_state();
                if !previously_selected.is_empty() {
                    match follow {
                        FollowSelection::Yes => {
                            imp.asset_grid.select_assets(&previously_selected);
                        }
                        FollowSelection::No => {
                            imp.asset_grid.select_assets_in_place(&previously_selected);
                        }
                    }
                }
                imp.library_stack.set_visible_child_name(page);
                imp.grid_header.details_button().set_visible(true);
                self.update_details_panel();
                imp.trash_banner.set_revealed(view == AssetView::Trash);
            }
            Some(Err(error)) => {
                imp.asset_grid.show_assets(&[]);
                imp.library_stack.set_visible_child_name(EMPTY_PAGE);
                imp.grid_header.details_button().set_visible(false);
                self.show_library_error(&error);
            }
            None => {}
        }
    }

    fn toggle_favorite(&self) {
        self.toggle_favorite_of(&self.targeted_assets());
    }

    fn toggle_favorite_of(&self, selected: &[PigouneAssetObject]) {
        let imp = self.imp();
        if selected.is_empty() {
            return;
        }
        if self.is_showing_trash() {
            self.show_toast(&gettext(
                "Restore these assets to add them to the favorites",
            ));
            return;
        }
        let favorite = !selected.iter().all(PigouneAssetObject::favorite);
        let changed: Vec<AssetId> = selected
            .iter()
            .filter(|asset| asset.favorite() != favorite)
            .map(PigouneAssetObject::id)
            .collect();
        let applied = self.change_library(|library| {
            library.apply_asset_command(&AssetCommand::SetFavorite {
                assets: selected.iter().map(PigouneAssetObject::id).collect(),
                favorite,
            })
        });
        match applied {
            Some(Ok(_)) => {
                for asset in selected {
                    asset.set_favorite(favorite);
                }
                imp.asset_grid.resort_after_favorites_changed();
                self.schedule_counts_refresh();
                let showing_favorites = self.displayed_view() == AssetView::Favorites
                    || self.current_filter().favorites_only;
                if showing_favorites && !favorite {
                    let leaving: Vec<AssetId> =
                        selected.iter().map(PigouneAssetObject::id).collect();
                    self.remove_from_grid(&leaving);
                } else {
                    self.refresh_previewed_asset();
                    self.drop_assets_leaving_view(&changed);
                    if showing_favorites && !changed.is_empty() {
                        self.refresh_grid_in_place();
                    }
                }
                if !changed.is_empty() {
                    self.show_favorite_toast(favorite, &changed);
                }
            }
            Some(Err(error)) => self.show_favorite_error(&error),
            None => {}
        }
    }

    fn describe_missing_results(&self, view: AssetView, view_name: &str, filter: &AssetFilter) {
        let scope = match view {
            AssetView::All => None,
            AssetView::Favorites => Some(gettext("Favorites")),
            AssetView::Unclassified => Some(gettext("Unclassified")),
            AssetView::Trash => Some(gettext("Trash")),
            AssetView::Collection(_) | AssetView::Tag(_) | AssetView::Smart(_) => {
                Some(view_name.to_owned())
            }
        };
        let obstacle = match view {
            AssetView::Smart(id) => self.what_stops_a_smart_collection(id),
            _ => None,
        };
        let description = match scope {
            _ if obstacle.is_some() => obstacle.unwrap_or_default(),
            _ if filter.chosen_filters() > 0 => {
                gettext("No asset matches the chosen filters. Clear them to see more assets.")
            }
            Some(scope) => gettext(
                "No asset in “{name}” matches this search. Select “All” to search everywhere.",
            )
            .replace("{name}", &scope),
            None => gettext("No asset in the library matches this search."),
        };
        let page = self.imp().asset_grid.nothing_page();
        page.set_icon_name(Some("system-search-symbolic"));
        let query = filter.text.trim();
        if query.is_empty() {
            page.set_title(&gettext("No Results"));
        } else {
            page.set_title(&gettext("No Results for “{query}”").replace("{query}", query));
        }
        page.set_description(Some(&glib::markup_escape_text(&description)));
        self.show_search_notice(view, filter);
    }

    fn describe_empty_view(&self, view: AssetView, view_name: &str) {
        self.hide_search_notice();
        let page = self.imp().asset_grid.nothing_page();
        page.set_icon_name(Some(if view == AssetView::Trash {
            "user-trash-symbolic"
        } else {
            "folder-symbolic"
        }));
        if view == AssetView::Trash {
            page.set_title(&gettext("The Trash Is Empty"));
            page.set_description(Some(&gettext(
                "Assets moved to the trash can be restored from here.",
            )));
        } else if let AssetView::Tag(_) = view {
            if self.view_has_sub_tags(view) {
                page.set_title(
                    &gettext("Nothing Tagged “{name}” or Its Sub-tags")
                        .replace("{name}", view_name),
                );
                page.set_description(Some(&gettext(
                    "Add this tag or one of its sub-tags to assets from the details panel, or drag assets onto it.",
                )));
            } else {
                page.set_title(&gettext("No Asset Tagged “{name}”").replace("{name}", view_name));
                page.set_description(Some(&gettext(
                    "Add this tag to assets from the details panel, or drag assets onto it.",
                )));
            }
        } else if let AssetView::Smart(id) = view {
            page.set_icon_name(Some("media-playlist-shuffle-symbolic"));
            page.set_title(&gettext("No Asset in “{name}”").replace("{name}", view_name));
            page.set_description(Some(&self.why_a_smart_collection_is_empty(id)));
        } else if view == AssetView::Favorites {
            page.set_title(&gettext("No Favorites"));
            page.set_description(Some(
                &gettext(
                    "Add an asset to Favorites with the star in the details panel or with {shortcut}.",
                )
                .replace("{shortcut}", &shortcuts::current_label(TOGGLE_FAVORITE_ACTION)),
            ));
        } else if view == AssetView::Unclassified {
            page.set_title(&gettext("No Unclassified Assets"));
            page.set_description(Some(&gettext("Every asset is in at least one collection.")));
        } else {
            page.set_title(&gettext("“{name}” Is Empty").replace("{name}", view_name));
            page.set_description(Some(&gettext(
                "Assets imported while this collection is selected are placed in it.",
            )));
        }
    }

    fn why_a_smart_collection_is_empty(&self, id: SmartCollectionId) -> String {
        self.what_stops_a_smart_collection(id).unwrap_or_else(|| {
            gettext(
                "No asset matches this smart collection yet. Matching assets appear here by themselves.",
            )
        })
    }

    fn what_stops_a_smart_collection(&self, id: SmartCollectionId) -> Option<String> {
        let library = self.imp().library.borrow();
        let library = library.as_ref()?;
        let collection = library.smart_collection(id).ok()??;
        Some(match library.smart_obstacle(&collection).ok()?? {
            SmartObstacle::UnknownCriterion => gettext(
                "This smart collection uses a filter that this version of Pigoune does not know. Update Pigoune to see its assets.",
            ),
            SmartObstacle::CollectionGone => gettext(
                "The collection it searches in no longer exists. Right-click this smart collection in the sidebar, then choose “Edit…” to search somewhere else.",
            ),
        })
    }

    fn show_image_save_error(&self, origin: ImageOrigin, error: &LibraryError) {
        glib::g_warning!("pigoune", "Unable to save the image to import: {error}");
        let title = match origin {
            ImageOrigin::Pasted => gettext("Unable to Paste the Image"),
            ImageOrigin::Dropped => gettext("Unable to Import the Dropped Image"),
        };
        let body = error_messages::describe_image_save(error);
        #[cfg(test)]
        import_tests::ALERTS.with(|shown| shown.borrow_mut().push((title.clone(), body.clone())));
        let alert = adw::AlertDialog::new(Some(&title), Some(&body));
        alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
        alert.present(Some(self));
    }

    pub(crate) fn show_library_error(&self, error: &LibraryError) {
        #[cfg(test)]
        import_tests::ALERTS.with(|shown| {
            shown.borrow_mut().push((
                gettext("Unable to Show the Library"),
                error_messages::describe(error),
            ));
        });
        let alert = adw::AlertDialog::new(
            Some(&gettext("Unable to Show the Library")),
            Some(&error_messages::describe(error)),
        );
        alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
        alert.present(Some(self));
    }

    fn choose_view_mode(&self, mode: &str) {
        gio::prelude::ActionGroupExt::activate_action(
            self,
            VIEW_MODE_ACTION,
            Some(&mode.to_variant()),
        );
    }

    fn set_library_actions_enabled(&self, enabled: bool) {
        let enabled = enabled && !self.imp().importing.get();
        for action in OPEN_LIBRARY_ACTIONS {
            self.action_set_enabled(action, enabled);
        }
        self.imp().library_actions_enabled.set(enabled);
        self.refresh_import_availability();
    }

    fn import_is_possible_here(&self) -> bool {
        !self.imp().importing.get()
            && drop_places::accepts_files(self.imp().current_view.get())
            && !self.is_previewing()
            && !self.is_editing()
    }

    fn refresh_import_availability(&self) {
        let imp = self.imp();
        let available = imp.library_actions_enabled.get() && self.import_is_possible_here();
        for action in IMPORT_ACTIONS {
            self.action_set_enabled(action, available);
        }
        let views_available =
            imp.library_actions_enabled.get() && !self.is_previewing() && !self.is_editing();
        for action in VIEW_ACTIONS {
            self.action_set_enabled(action, views_available);
        }
        self.offer_hand_moves();
        imp.import_button.set_sensitive(available);
        imp.import_button
            .set_tooltip_text(Some(&if self.import_is_possible_here() {
                gettext("Import")
            } else {
                self.why_import_is_refused()
            }));
    }

    fn why_import_is_refused(&self) -> String {
        if self.imp().importing.get() {
            gettext("An import is already in progress. Wait for it to finish, then try again.")
        } else if self.is_previewing() {
            gettext("Close the preview to import")
        } else if self.is_editing() {
            gettext("Close the editor to import")
        } else {
            gettext("Open All, Unclassified or a collection to import")
        }
    }

    fn explain_refused_import_shortcuts(&self) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, modifiers| {
                let pressed = shortcuts::from_key_press(key, modifiers);
                let is_shortcut_of = |action: &str| {
                    pressed.is_some()
                        && shortcuts::current(action)
                            .and_then(|accelerator| shortcuts::canonical(&accelerator))
                            == pressed
                };
                let imports = is_shortcut_of(IMPORT_FILES_ACTION)
                    || is_shortcut_of(IMPORT_FOLDER_ACTION)
                    || (is_shortcut_of(PASTE_ACTION)
                        && !window.text_has_focus()
                        && !window.imp().editor.pastes_an_annotation(key, modifiers));
                let refused = (window.imp().library.borrow().is_some()
                    || window.imp().importing.get())
                    && !window.import_is_possible_here();
                if imports && refused {
                    window.show_toast(&window.why_import_is_refused());
                }
                glib::Propagation::Proceed
            }
        ));
        self.add_controller(keys);
    }

    fn text_has_focus(&self) -> bool {
        GtkWindowExt::focus(self)
            .is_some_and(|focus| focus.is::<gtk::Text>() || focus.is::<gtk::TextView>())
    }

    fn refresh_actions_behind_the_editor(&self) {
        let editing = self.is_editing();
        for action in ACTIONS_OUT_OF_REACH_WHILE_EDITING {
            self.action_set_enabled(action, !editing);
        }
        let importing = self.imp().importing.get();
        for action in LIBRARY_CHOICE_ACTIONS {
            self.action_set_enabled(action, !editing && !importing);
        }
    }

    fn set_importing(&self, importing: bool) {
        for action in LIBRARY_CHOICE_ACTIONS {
            self.action_set_enabled(action, !importing && !self.is_editing());
        }
        let ready = !importing && self.imp().library.borrow().is_some() && !self.is_editing();
        self.set_library_actions_enabled(ready);
    }

    fn library_token(&self) -> Option<LibraryToken> {
        let imp = self.imp();
        imp.library.borrow().as_ref().map(|library| LibraryToken {
            root: library.root().to_path_buf(),
            generation: imp.library_generation.get(),
        })
    }

    fn begin_import(&self) -> Option<ImportGuard> {
        let imp = self.imp();
        if imp.importing.get() {
            return None;
        }
        let token = self.library_token()?;
        imp.importing.set(true);
        imp.import_cancel.store(false, Ordering::Relaxed);
        self.set_importing(true);
        Some(ImportGuard {
            window: self.clone(),
            token,
        })
    }

    fn begin_import_expecting(&self, expected: Option<&LibraryToken>) -> Option<ImportGuard> {
        if self.imp().importing.get() {
            self.show_toast(&import_in_progress());
            return None;
        }
        let Some(guard) = self.begin_import() else {
            if expected.is_some() {
                self.show_toast(&gettext(
                    "The library was changed, so the image was not imported",
                ));
            }
            return None;
        };
        if expected.is_some_and(|token| *token != guard.token) {
            self.show_toast(&gettext(
                "The library was changed, so the image was not imported",
            ));
            return None;
        }
        Some(guard)
    }

    fn begin_import_or_explain(&self) -> Option<ImportGuard> {
        self.begin_import_expecting(None)
    }

    fn import_is_stopped(&self) -> bool {
        self.imp().import_cancel.load(Ordering::Relaxed)
    }

    fn is_current(&self, token: &LibraryToken) -> bool {
        self.imp().library_generation.get() == token.generation
    }

    fn restore_after_import(&self, guard: &ImportGuard, library: Library) -> bool {
        let imp = self.imp();
        let unchanged = self.is_current(&guard.token)
            && imp.library.borrow().is_none()
            && library.root() == guard.token.root;
        if unchanged {
            imp.library.replace(Some(library));
            self.apply_image_text_setting();
        }
        unchanged
    }

    fn refuse_library_switch(&self) -> bool {
        let refused = self.imp().importing.get();
        if refused {
            self.show_toast(&gettext(
                "Wait for the import to finish before changing the library",
            ));
        }
        refused
    }

    fn accept_dropped_files(&self) {
        let drop_target =
            gtk::DropTargetAsync::new(Some(dropped_content::formats()), gdk::DragAction::COPY);
        drop_target.connect_accept(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            false,
            move |_, drop| {
                window.imp().library.borrow().is_some()
                    && window.import_is_possible_here()
                    && drop.drag().is_none()
                    && dropped_content::may_hold_an_image(&drop.formats())
            }
        ));
        drop_target.connect_drag_enter(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            gdk::DragAction::empty(),
            move |_, _, _, _| {
                window.show_drop_hint();
                gdk::DragAction::COPY
            }
        ));
        drop_target.connect_drag_leave(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, _| window.imp().drop_hint.set_visible(false)
        ));
        drop_target.connect_drop(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            false,
            move |_, drop, _, _| {
                window.imp().drop_hint.set_visible(false);
                let drop = drop.clone();
                glib::spawn_future_local(async move { window.import_dropped(&drop).await });
                true
            }
        ));
        self.imp().drop_area.add_controller(drop_target);
    }

    async fn import_dropped(&self, drop: &gdk::Drop) {
        let Some(guard) = self.begin_import_or_explain() else {
            drop.finish(gdk::DragAction::empty());
            return;
        };
        let collection = self.target_collection();
        let reading = dropped_content::read(drop);
        let dropped = patience::until_stopped(|| self.import_is_stopped(), reading).await;
        drop.finish(gdk::DragAction::COPY);
        if let Some(dropped) = dropped {
            self.import_content(&guard, dropped, collection).await;
        }
    }

    async fn import_content(
        &self,
        guard: &ImportGuard,
        dropped: Dropped,
        collection: Option<CollectionId>,
    ) {
        match dropped {
            Dropped::Files(paths) => self.import_paths_into(guard, paths, collection).await,
            Dropped::Image(DroppedImage {
                bytes,
                name,
                extension,
                address,
            }) => {
                let name = name.unwrap_or_else(pasted_content::image_name);
                let image = ImageToImport {
                    origin: ImageOrigin::Dropped,
                    name: &name,
                    extension: &extension,
                    bytes: &bytes,
                    address: address.as_deref(),
                };
                self.import_image_bytes(guard, image, collection).await;
            }
            Dropped::Nothing => self.show_toast(&nothing_to_import_text()),
            Dropped::Unanswered => self.show_toast(&patience::unanswered_text()),
        }
    }

    fn show_drop_hint(&self) {
        let imp = self.imp();
        let view = imp.current_view.get();
        let library_name = imp
            .library
            .borrow()
            .as_ref()
            .map(|library| view_name(library, view))
            .unwrap_or_default();
        imp.drop_hint
            .set_title(&gettext("Drop to Import Into “{name}”").replace("{name}", &library_name));
        imp.drop_hint.set_visible(true);
    }

    async fn choose_files_to_import(&self) {
        let collection = self.target_collection();
        let file_dialog = gtk::FileDialog::builder()
            .title(gettext("Import Files"))
            .accept_label(gettext("_Import"))
            .modal(true)
            .filters(&image_filters())
            .build();
        if let Ok(files) = file_dialog.open_multiple_future(Some(self)).await {
            self.import_chosen(paths_of(&files), collection).await;
        }
    }

    async fn choose_folders_to_import(&self) {
        let collection = self.target_collection();
        let file_dialog = gtk::FileDialog::builder()
            .title(gettext("Import Folders"))
            .accept_label(gettext("_Import"))
            .modal(true)
            .build();
        if let Ok(folders) = file_dialog.select_multiple_folders_future(Some(self)).await {
            self.import_chosen(paths_of(&folders), collection).await;
        }
    }

    async fn import_chosen(&self, paths: Vec<PathBuf>, collection: Option<CollectionId>) {
        let Some(guard) = self.begin_import_or_explain() else {
            return;
        };
        let collection = collection.filter(|id| self.has_collection(*id));
        self.import_paths_into(&guard, paths, collection).await;
    }

    fn has_collection(&self, id: CollectionId) -> bool {
        self.imp()
            .library
            .borrow()
            .as_ref()
            .and_then(|library| library.visible_collections().ok())
            .is_some_and(|collections| collections.iter().any(|known| known.id == id))
    }

    async fn import_paths_into(
        &self,
        guard: &ImportGuard,
        paths: Vec<PathBuf>,
        collection: Option<CollectionId>,
    ) {
        self.import_paths_found_at(guard, paths, collection, None)
            .await;
    }

    async fn import_paths_found_at(
        &self,
        guard: &ImportGuard,
        paths: Vec<PathBuf>,
        collection: Option<CollectionId>,
        address: Option<&str>,
    ) {
        if paths.is_empty() {
            return;
        }
        let destination_name = collection.and_then(|id| {
            self.imp()
                .library
                .borrow()
                .as_ref()
                .and_then(|library| library.collection(id).ok().flatten())
                .map(|collection| collection.name)
        });
        let complete = |library: &mut Library, summary: &ImportSummary| {
            let Some(address) = address else {
                return;
            };
            for id in summary.imported.iter().chain(&summary.already_known) {
                let _ = library.fill_empty_source(*id, address);
            }
        };
        let result = self
            .run_import(guard, paths.clone(), collection, complete)
            .await;
        if let Some(result) = result {
            self.report_import(result, &paths, destination_name.as_deref());
        }
    }

    async fn run_import(
        &self,
        guard: &ImportGuard,
        paths: Vec<PathBuf>,
        collection: Option<CollectionId>,
        complete: impl FnOnce(&mut Library, &ImportSummary),
    ) -> Option<Result<ImportSummary, ImportError>> {
        self.imp().asset_details.save_texts();
        let Some(library) = self.imp().library.take() else {
            self.show_toast(&gettext(
                "The library was changed, so the image was not imported",
            ));
            return None;
        };

        let cancel = Arc::clone(&self.imp().import_cancel);
        let finished = background_import::run(self, library, paths, collection, cancel).await;

        let Some(FinishedImport {
            mut library,
            result,
        }) = finished
        else {
            if self.is_current(&guard.token) {
                self.close_library();
            }
            import_report::unexpected_stop_dialog().present(Some(self));
            return None;
        };
        if let Ok(summary) = &result {
            complete(&mut library, summary);
        }
        if self.restore_after_import(guard, library) {
            self.refresh_after_import();
            self.analyse_colors();
        }
        Some(result)
    }

    async fn choose_a_new_version(&self) {
        let selected = self.imp().asset_grid.selected_assets();
        let [older] = selected.as_slice() else {
            return;
        };
        if self.is_showing_trash() {
            return;
        }
        let (older, name) = (older.id(), older.display_name());
        let expected = self.library_token();
        let file_dialog = gtk::FileDialog::builder()
            .title(gettext("New Version of “{name}”").replace("{name}", &name))
            .accept_label(gettext("_Add"))
            .modal(true)
            .filters(&image_filters())
            .build();
        let chosen = file_dialog.open_future(Some(self)).await;
        let Some(path) = chosen.ok().and_then(|file| file.path()) else {
            return;
        };
        let Some(guard) = self.begin_import_expecting(expected.as_ref()) else {
            return;
        };
        self.add_version(&guard, older, path).await;
    }

    async fn add_version(&self, guard: &ImportGuard, older: AssetId, path: PathBuf) {
        let chosen = vec![path];
        let mut followed = Ok(());
        let complete = |library: &mut Library, summary: &ImportSummary| {
            if let [newer] = summary.imported[..] {
                followed = library.take_after_version(newer, older);
            }
        };
        let result = self.run_import(guard, chosen.clone(), None, complete).await;
        let Some(result) = result else {
            return;
        };
        let Some((newer, origin)) = result.as_ref().ok().and_then(version_found) else {
            self.report_import(result, &chosen, None);
            return;
        };
        if let Err(error) = followed {
            self.show_toast(&error_messages::describe_asset(&error));
            return;
        }
        let names = self.imp().library.borrow().as_ref().map(|library| {
            [newer, older].map(|id| {
                let asset = library.asset(id).ok().flatten();
                asset.map(|asset| asset.display_name).unwrap_or_default()
            })
        });
        let [new_name, old_name] = names.unwrap_or_default();
        let grid = self.imp().asset_grid.get();
        if grid
            .visible_assets()
            .iter()
            .any(|asset| asset.id() == newer)
        {
            grid.select_asset(newer);
        }
        self.show_toast(&version_text(&new_name, &old_name, origin));
    }

    fn report_import(
        &self,
        result: Result<ImportSummary, ImportError>,
        chosen: &[PathBuf],
        destination: Option<&str>,
    ) {
        match result {
            Ok(summary) if import_report::needs_attention(&summary) => {
                import_report::summary_dialog(&summary, chosen, destination).present(Some(self));
            }
            Ok(summary) => {
                toasts::announce(
                    &self.imp().toast_overlay,
                    &adw::Toast::new(&import_report::toast_text(&summary, destination)),
                );
            }
            Err(error) => import_report::failure_dialog(&error).present(Some(self)),
        }
    }

    fn show_opening_error(&self, root: &Path, error: &LibraryError) {
        let alert = opening_error_alert(root, error);
        let is_shown_already = alert
            .heading()
            .is_some_and(|heading| self.is_showing_an_alert_titled(&heading));
        if !is_shown_already {
            alert.present(Some(self));
        }
    }

    fn restore_window_state(&self, settings: &gio::Settings) {
        self.set_default_size(
            settings.int(settings::WINDOW_WIDTH),
            settings.int(settings::WINDOW_HEIGHT),
        );
        if settings.boolean(settings::WINDOW_MAXIMIZED) {
            self.maximize();
        }
    }

    fn save_window_state(&self) {
        let settings = self.settings();
        let (width, height) = self.default_size();
        settings::store_int(settings, settings::WINDOW_WIDTH, width);
        settings::store_int(settings, settings::WINDOW_HEIGHT, height);
        settings::store_bool(settings, settings::WINDOW_MAXIMIZED, self.is_maximized());
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct ExportAgreement {
    with_credits: bool,
}

fn credits_table() -> CreditsTable {
    CreditsTable {
        file_name: pgettext("file name", "Credits"),
        headings: [
            pgettext("column of the credits table", "File"),
            pgettext("column of the credits table", "Name"),
            pgettext("column of the credits table", "Author"),
            pgettext("column of the credits table", "License"),
            pgettext("column of the credits table", "Source"),
        ],
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VersionOrigin {
    Imported,
    AlreadyKnown,
    TakenOutOfTheTrash,
}

fn version_found(summary: &ImportSummary) -> Option<(AssetId, VersionOrigin)> {
    if let Some(imported) = summary.imported.first() {
        return Some((*imported, VersionOrigin::Imported));
    }
    if import_report::needs_attention(summary) {
        return None;
    }
    let origin = if summary.restored_from_trash > 0 {
        VersionOrigin::TakenOutOfTheTrash
    } else {
        VersionOrigin::AlreadyKnown
    };
    summary.already_known.first().map(|known| (*known, origin))
}

fn version_text(new_name: &str, old_name: &str, origin: VersionOrigin) -> String {
    match origin {
        VersionOrigin::Imported => {
            gettext("“{name}” added with the tags, collections and credits of “{old}”")
                .replace("{old}", old_name)
        }
        VersionOrigin::AlreadyKnown => gettext("This file is already in the library: “{name}”"),
        VersionOrigin::TakenOutOfTheTrash => {
            gettext("This file was in the trash and is back in the library: “{name}”")
        }
    }
    .replace("{name}", new_name)
}

fn files_left_behind(count: usize) -> String {
    ngettext(
        "{count} file could not be deleted and was left in the library folder. Check the “Unregistered Files” section in the Health tab of the library information.",
        "{count} files could not be deleted and were left in the library folder. Check the “Unregistered Files” section in the Health tab of the library information.",
        u32::try_from(count).unwrap_or(u32::MAX),
    )
    .replace("{count}", &count.to_string())
}

fn readable_files(originals: Vec<(OriginalFile, PathBuf)>) -> Vec<(AssetId, PathBuf, PathBuf)> {
    originals
        .into_iter()
        .filter(|(original, _)| original.check().is_ok())
        .map(|(original, thumbnail)| (original.id(), original.path().to_path_buf(), thumbnail))
        .collect()
}

pub(crate) fn readable_original(library: &Library, asset: &pigoune_core::Asset) -> Option<PathBuf> {
    let original = library.original_of(asset).ok()?;
    original.check().ok()?;
    Some(original.path().to_path_buf())
}

fn descendant_button(widget: &gtk::Widget) -> Option<gtk::Button> {
    if let Ok(button) = widget.clone().downcast::<gtk::Button>() {
        return Some(button);
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(button) = descendant_button(&current) {
            return Some(button);
        }
        child = current.next_sibling();
    }
    None
}

fn tags_added_text(single_name: Option<&str>, count: usize) -> String {
    let plural = u32::try_from(count).unwrap_or(u32::MAX);
    match single_name {
        Some(name) => ngettext(
            "Tag “{name}” added to {count} asset",
            "Tag “{name}” added to {count} assets",
            plural,
        )
        .replace("{count}", &count.to_string())
        .replace("{name}", name),
        None => ngettext(
            "Tags added to {count} asset",
            "Tags added to {count} assets",
            plural,
        )
        .replace("{count}", &count.to_string()),
    }
}

fn credits_changed_text(field: TextField, count: usize) -> String {
    let plural = u32::try_from(count).unwrap_or(u32::MAX);
    match field {
        TextField::Note => ngettext(
            "Note changed on {count} asset",
            "Note changed on {count} assets",
            plural,
        ),
        TextField::SourceUrl => ngettext(
            "Source changed on {count} asset",
            "Source changed on {count} assets",
            plural,
        ),
        TextField::License => ngettext(
            "License changed on {count} asset",
            "License changed on {count} assets",
            plural,
        ),
        TextField::Author => ngettext(
            "Author changed on {count} asset",
            "Author changed on {count} assets",
            plural,
        ),
    }
    .replace("{count}", &count.to_string())
}

fn recent_removal_text(count: usize) -> String {
    ngettext(
        "{count} library removed from the recent libraries",
        "{count} libraries removed from the recent libraries",
        u32::try_from(count).unwrap_or(u32::MAX),
    )
    .replace("{count}", &count.to_string())
}

fn short_folder(folder: &Path) -> String {
    let home = glib::home_dir();
    match folder.strip_prefix(&home) {
        Ok(inside) if inside.as_os_str().is_empty() => "~".to_owned(),
        Ok(inside) => format!("~/{}", inside.to_string_lossy()),
        Err(_) => folder.to_string_lossy().into_owned(),
    }
}

fn welcome_recent_row(label: &str, root: &Path) -> adw::ActionRow {
    let found = root.is_dir();
    let location = host_path::shown_path(root)
        .parent()
        .map(short_folder)
        .unwrap_or_default();
    let subtitle = if found {
        location
    } else {
        gettext("Not found in {folder}").replace("{folder}", &location)
    };
    let row = adw::ActionRow::builder()
        .use_markup(false)
        .title(label)
        .subtitle(subtitle)
        .activatable(true)
        .build();
    if !found {
        row.add_css_class("dim-label");
    }
    row.add_prefix(&gtk::Image::from_icon_name("folder-pictures-symbolic"));
    row
}

fn output_natural_size(asset: &PigouneAssetObject) -> (u32, u32) {
    let natural = natural_size(asset);
    asset.annotation().map_or(natural, |render| {
        annotated_files::final_size(&render.document, natural)
    })
}

pub fn texture_size(texture: &gdk::Texture) -> Option<(u32, u32)> {
    Some((
        u32::try_from(texture.width()).ok()?,
        u32::try_from(texture.height()).ok()?,
    ))
}

fn drawn_shape(asset: &PigouneAssetObject) -> Option<(u32, u32)> {
    matches!(
        asset.asset().format,
        pigoune_core::AssetFormat::Svg | pigoune_core::AssetFormat::Svgz
    )
    .then_some(asset.asset().dimensions)
    .flatten()
    .map(|size| (size.width(), size.height()))
}

fn natural_size(asset: &PigouneAssetObject) -> (u32, u32) {
    asset.asset().dimensions.map_or(
        (DEFAULT_VECTOR_EXPORT_PIXELS, DEFAULT_VECTOR_EXPORT_PIXELS),
        |size| (size.width(), size.height()),
    )
}

fn folder_name(folder: &gio::File) -> String {
    folder
        .basename()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub(crate) fn import_in_progress() -> String {
    gettext("An import is already in progress. Wait for it to finish, then try again.")
}

fn opening_error_alert(root: &Path, error: &LibraryError) -> adw::AlertDialog {
    let heading = gettext("Unable to Open “{name}”").replace("{name}", &library_display_name(root));
    let alert = adw::AlertDialog::new(Some(&heading), Some(&error_messages::describe(error)));
    alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
    alert
}

fn repair_alert(root: &Path) -> adw::AlertDialog {
    let heading = gettext("Repair “{name}”?").replace("{name}", &library_display_name(root));
    let alert = adw::AlertDialog::new(
        Some(&heading),
        Some(&error_messages::describe(&LibraryError::InterruptedWrite)),
    );
    alert.add_responses(&[
        (CLOSE_RESPONSE, &gettext("_Cancel")),
        (REPAIR_RESPONSE, &gettext("_Repair and Open")),
    ]);
    alert.set_response_appearance(REPAIR_RESPONSE, adw::ResponseAppearance::Suggested);
    alert.set_response_enabled(REPAIR_RESPONSE, false);
    alert.set_close_response(CLOSE_RESPONSE);
    alert
}

fn image_filters() -> gio::ListStore {
    let images = gtk::FileFilter::new();
    images.set_name(Some(&gettext("Images")));
    for mime_type in IMAGE_MIME_TYPES {
        images.add_mime_type(mime_type);
    }
    let everything = gtk::FileFilter::new();
    everything.set_name(Some(&gettext("All Files")));
    everything.add_pattern("*");

    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&images);
    filters.append(&everything);
    filters
}

fn paths_of(files: &gio::ListModel) -> Vec<PathBuf> {
    (0..files.n_items())
        .filter_map(|position| files.item(position).and_downcast::<gio::File>())
        .filter_map(|file| file.path())
        .collect()
}

fn tag_parameter(parameter: Option<&glib::Variant>) -> Option<TagId> {
    TagId::parse(&parameter?.get::<String>()?)
}

fn smart_collection_parameter(parameter: Option<&glib::Variant>) -> Option<SmartCollectionId> {
    SmartCollectionId::parse(&parameter?.get::<String>()?)
}

fn rename_menu_item(selected: usize) -> Option<gio::MenuItem> {
    let label = match selected {
        0 => return None,
        1 => gettext("Rename…"),
        several => ngettext(
            "Rename {} Asset…",
            "Rename {} Assets…",
            u32::try_from(several).unwrap_or(u32::MAX),
        )
        .replace("{}", &several.to_string()),
    };
    Some(menu_item(&label, RENAME_ASSET_ACTION, Some("F2")))
}

fn collection_parameter(parameter: Option<&glib::Variant>) -> Option<CollectionId> {
    CollectionId::parse(&parameter?.get::<String>()?)
}

fn deletion_consequences(removal: CollectionRemoval, contained: usize) -> String {
    let count = |number: usize| u32::try_from(number).unwrap_or(u32::MAX);
    let mut sentences = Vec::new();
    if removal.sub_collections > 0 {
        sentences.push(
            ngettext(
                "Its {count} sub-collection will be deleted too.",
                "Its {count} sub-collections will be deleted too.",
                count(removal.sub_collections),
            )
            .replace("{count}", &removal.sub_collections.to_string()),
        );
    }
    if removal.trashed_assets > 0 {
        sentences.push(
            ngettext(
                "{count} asset found only here will go to the trash.",
                "{count} assets found only here will go to the trash.",
                count(removal.trashed_assets),
            )
            .replace("{count}", &removal.trashed_assets.to_string()),
        );
    }
    if contained > removal.trashed_assets {
        sentences.push(gettext("Assets also kept in other collections stay there."));
    }
    if sentences.is_empty() {
        sentences.push(gettext("This collection is empty."));
    }
    sentences.join(" ")
}

fn shortcut_tooltip(label: &str, action: &str) -> String {
    let shortcut = shortcuts::current_label(action);
    if shortcut.is_empty() {
        label.to_owned()
    } else {
        format!("{label} ({shortcut})")
    }
}

fn menu_item(label: &str, action: &str, accel: Option<&str>) -> gio::MenuItem {
    match accel {
        Some(accel) => {
            let item = gio::MenuItem::new(Some(label), Some(action));
            item.set_attribute_value("accel", Some(&accel.to_variant()));
            item
        }
        None => shortcuts::menu_item(label, action),
    }
}

fn ancestors(library: &Library, parent: Option<CollectionId>) -> Vec<CollectionId> {
    std::iter::successors(parent, |id| library.collection(*id).ok().flatten()?.parent).collect()
}

fn view_name(library: &Library, view: AssetView) -> String {
    match view {
        AssetView::Collection(id) => library
            .collection(id)
            .ok()
            .flatten()
            .map_or_else(|| library.name(), |collection| collection.name),
        AssetView::Tag(id) => library
            .tag_path(id)
            .ok()
            .map(|path| tag_tree::path_text(&path, id))
            .filter(|path| !path.is_empty())
            .unwrap_or_else(|| library.name()),
        AssetView::Smart(id) => library
            .smart_collection(id)
            .ok()
            .flatten()
            .map_or_else(|| library.name(), |collection| collection.name),
        AssetView::All | AssetView::Favorites | AssetView::Unclassified | AssetView::Trash => {
            library.name()
        }
    }
}

fn hand_order_of(library: &Library, view: AssetView) -> Result<Option<Vec<AssetId>>, LibraryError> {
    match view {
        AssetView::Collection(id) => library.hand_order(id),
        _ => Ok(None),
    }
}

pub(crate) fn asset_objects(
    library: &Library,
    view: AssetView,
    filter: &AssetFilter,
) -> Result<Vec<PigouneAssetObject>, LibraryError> {
    let mut renders = library.annotation_renders()?;
    Ok(library
        .find_assets_in(view, filter)?
        .into_iter()
        .map(|asset| {
            let annotation = renders.remove(&asset.id);
            asset_object(library, asset, annotation)
        })
        .collect())
}

enum DraftChoice {
    Resume(AnnotationDocument),
    Discard,
    Later,
}

fn asset_object(
    library: &Library,
    asset: pigoune_core::Asset,
    annotation: Option<AnnotationRender>,
) -> PigouneAssetObject {
    PigouneAssetObject::new(AssetEntry {
        file: library.original_of(&asset).ok(),
        thumbnail_file: shown_thumbnail::stored_file(library, &asset, annotation.as_ref()),
        annotation,
        asset,
    })
}

fn nothing_to_import_text() -> String {
    gettext("This drop holds no image. In the browser, use “Copy Image”, then press {shortcut}")
        .replace("{shortcut}", &shortcuts::current_label(PASTE_ACTION))
}

async fn copied_aside(plan: TransferPlan) -> Result<Vec<PathBuf>, LibraryError> {
    gio::spawn_blocking(move || plan.run(&drag_export::volume_space))
        .await
        .unwrap_or_else(|_| Err(std::io::Error::other("the copy stopped").into()))
}

async fn save_converted_copies(
    asset: &PigouneAssetObject,
    folder: &Path,
    frame_number: Option<usize>,
    settings: ConversionSettings,
    files: Vec<Converted>,
) -> Result<(), String> {
    for converted in files {
        save_converted_copy(asset, folder, frame_number, settings, converted).await?;
    }
    Ok(())
}

async fn save_converted_copy(
    asset: &PigouneAssetObject,
    folder: &Path,
    frame_number: Option<usize>,
    settings: ConversionSettings,
    converted: Converted,
) -> Result<(), String> {
    let named_as_shown = pigoune_core::Asset {
        display_name: asset.display_name(),
        ..asset.asset().clone()
    };
    let folder = folder.to_path_buf();
    let suffix = conversion_report::name_suffix(frame_number, converted.name_suffix.as_deref());
    let extension = settings.format.extension();
    gio::spawn_blocking(move || {
        Library::save_converted(
            &named_as_shown,
            &folder,
            suffix.as_deref(),
            extension,
            &converted.bytes,
        )
    })
    .await
    .map_err(|_| gettext("the conversion failed"))?
    .map(|_| ())
    .map_err(|error| error_messages::describe(&error))
}

async fn analyse_drawing(file: &Path, thumbnail_file: &Path) -> Option<Option<VisualAnalysis>> {
    let texture = thumbnails::thumbnail(file, thumbnail_file).await?;
    let size = u32::try_from(texture.width())
        .ok()
        .zip(u32::try_from(texture.height()).ok());
    let pixels = asset_colors::rgba_pixels(&texture);
    Some(
        gio::spawn_blocking(move || visual_analysis_of(size, pixels))
            .await
            .unwrap_or_default(),
    )
}

fn visual_analysis_of(size: Option<(u32, u32)>, pixels: Vec<u8>) -> Option<VisualAnalysis> {
    let (width, height) = size?;
    visual_analysis(&RgbaImage::new(width, height, pixels)?)
}

fn ignoring_failure_title() -> String {
    gettext("Unable to Ignore")
}

fn showing_again_failure_title() -> String {
    gettext("Unable to Show Again")
}

#[cfg(test)]
thread_local! {
    static SIDEBAR_REFRESHES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

fn wallpaper_name(name: &str) -> String {
    name[..name.floor_char_boundary(LONGEST_WALLPAPER_NAME)].replace('/', "-")
}

#[cfg(test)]
#[path = "window_opening_tests.rs"]
pub mod opening_tests;

#[cfg(test)]
#[path = "window_behaviour_tests.rs"]
pub mod behaviour_tests;

#[cfg(test)]
#[path = "window_import_tests.rs"]
pub mod import_tests;

#[cfg(test)]
#[path = "window_analysis_tests.rs"]
pub mod analysis_tests;

#[cfg(test)]
#[path = "window_image_text_tests.rs"]
pub mod image_text_tests;

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use pigoune_core::annotations::{
        AnnotationDocument, AnnotationObject, BLUR, Geometry, Options, Rect, Shape,
    };
    use pigoune_core::{
        AssetCommand, AssetFilter, AssetView, CollectionCommand, ImportOutcome, Library, TagCommand,
    };

    use super::{AssetEntry, PigouneAssetObject, THUMBNAIL_PIXELS, asset_objects, wallpaper_name};

    const FILES: [&str; 5] = [
        "red-dot.png",
        "dark-circle.svg",
        "blue-photo.jpg",
        "navy-tile.bmp",
        "green-square.webp",
    ];

    #[test]
    fn a_wallpaper_never_has_a_name_too_long_for_a_file() {
        assert_eq!(wallpaper_name("Summer / beach"), "Summer - beach");
        let long = wallpaper_name(&"日本".repeat(60));
        assert!(long.len() == 198 && long.ends_with('本'), "{long}");
    }

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "pigoune-grid-test-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |elapsed| elapsed.as_nanos())
            ));
            std::fs::create_dir_all(&path).expect("temporary folder is created");
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../pigoune-core/tests/fixtures")
            .join(name)
    }

    fn reference(
        library: &Library,
        view: AssetView,
        filter: &AssetFilter,
    ) -> Vec<PigouneAssetObject> {
        let mut renders = library.annotation_renders().expect("renders are read");
        library
            .find_assets_in(view, filter)
            .expect("assets are listed")
            .iter()
            .map(|asset| {
                let annotation = renders.remove(&asset.id);
                let thumbnail_file = match &annotation {
                    Some(render) => {
                        library.drawn_thumbnail_file(asset.id, THUMBNAIL_PIXELS, render)
                    }
                    None => library.thumbnail_file(asset.id, THUMBNAIL_PIXELS),
                };
                PigouneAssetObject::new(AssetEntry {
                    file: library.original_of(asset).ok(),
                    thumbnail_file,
                    annotation,
                    asset: asset.clone(),
                })
            })
            .collect()
    }

    fn same_objects(left: &[PigouneAssetObject], right: &[PigouneAssetObject]) {
        assert_eq!(left.len(), right.len());
        for (first, second) in left.iter().zip(right) {
            assert_eq!(first.asset(), second.asset());
            assert_eq!(first.source_file(), second.source_file());
            assert_eq!(first.thumbnail_file(), second.thumbnail_file());
            assert_eq!(first.annotation_key(), second.annotation_key());
            assert_eq!(first.favorite(), second.favorite());
            assert_eq!(first.display_name(), second.display_name());
            assert_eq!(first.note(), second.note());
        }
    }

    #[test]
    fn the_grid_objects_follow_the_listing_in_order_with_every_view_and_filter() {
        let folder = Folder::new();
        let mut library = Library::create(&folder.0, "Essai").expect("library is created");
        let collection = library
            .create_collection("Tech", None)
            .expect("collection is created");
        let mut ids = Vec::new();
        for name in FILES {
            match library
                .import_file(&fixture(name), Some(collection))
                .expect("import succeeds")
            {
                ImportOutcome::Imported(id) => ids.push(id),
                outcome => panic!("unexpected outcome {outcome:?}"),
            }
        }
        library
            .apply_asset_command(&AssetCommand::SetFavorite {
                assets: vec![ids[0], ids[2]],
                favorite: true,
            })
            .expect("favorites are set");
        library
            .apply_asset_command(&AssetCommand::SetTrashed {
                assets: vec![ids[4]],
                trashed: true,
            })
            .expect("an asset is trashed");
        library
            .apply_tag_command(&TagCommand::Add {
                assets: vec![ids[1], ids[2]],
                name: "Brands/Logo".to_owned(),
            })
            .expect("assets are tagged");
        library
            .apply_collection_command(&CollectionCommand::RemoveAssets {
                collection,
                assets: vec![ids[3]],
            })
            .expect("an asset leaves the collection");
        let blur = Shape::new(
            "blur",
            Geometry::Box(Rect {
                x: 1.0,
                y: 2.0,
                width: 30.0,
                height: 40.0,
            }),
            Options::defaults(BLUR.options),
        );
        library
            .save_annotations(
                ids[1],
                &AnnotationDocument::new(None, vec![AnnotationObject::new(1, blur)]),
            )
            .expect("an annotation is saved");
        let tag = library.tags().expect("tags are listed")[0].id;
        let views = [
            AssetView::All,
            AssetView::Favorites,
            AssetView::Unclassified,
            AssetView::Collection(collection),
            AssetView::Tag(tag),
            AssetView::Trash,
        ];
        let filters = [
            AssetFilter::default(),
            AssetFilter::text("blue"),
            AssetFilter::text("zzz"),
            AssetFilter {
                favorites_only: true,
                ..AssetFilter::default()
            },
        ];
        let mut annotated_seen = false;
        for view in views {
            for filter in &filters {
                let built = asset_objects(&library, view, filter).expect("objects are built");
                let expected = reference(&library, view, filter);
                same_objects(&built, &expected);
                annotated_seen |= built.iter().any(|object| object.annotation_key().is_some());
            }
        }
        assert!(annotated_seen, "the annotated asset must appear in a view");
    }
}
