pub mod annotations;
mod batch_rename;
pub mod library;
mod media;
mod ocr;
mod ocr_bands;
mod ocr_columns;
mod ocr_light;
mod ocr_lines;
mod ocr_page;
mod ocr_pieces;
mod ocr_spots;
mod ocr_words;
mod raster;

pub use batch_rename::{BatchRenameError, NewName, RenameRule, Side, batch_command, new_names};
#[cfg(feature = "migration-stops")]
pub use library::MigrationStop;
pub use library::{
    ALMOST_IDENTICAL_DISTANCE, AddedPeriod, AdoptError, AnnotatedError, AnnotationRender,
    Annotations, Asset, AssetCommand, AssetError, AssetFilter, AssetId, AssetRelations, AssetState,
    AssetView, BACKUP_EXTENSION, BackupError, BackupPhase, BackupPlan, BackupProgress,
    BackupReport, Beside, CACHE_DIR_NAME, CURRENT_FORMAT_VERSION, CacheFile, Change, ChangeStamp,
    ClipboardInstall, Collection, CollectionCommand, CollectionError, CollectionId, CollectionLook,
    CollectionPath, CollectionRemoval, ColorShare, CompanionPicture, ConfirmedRemoval, CopyFailure,
    CopyReport, CreditsTable, DATABASE_FILE_NAME, DUPLICATE_DISTANCE, DiscardedFiles, DragOutCheck,
    DuplicateCommand, DuplicateError, DuplicateGroup, DuplicateKind, DuplicatePlan,
    DuplicateProgress, ExportFailure, ExportOutline, ExportProgress, FILES_DIR_NAME, FlatFiles,
    FormatShare, GroupMember, HISTORY_LIMIT, HealthIssue, HealthPlan, HealthProgress, HealthReport,
    HealthTarget, IDENTICAL_DETAIL_GAP, IgnoreAction, IgnoreId, IgnoreKind, IgnoreOutcome,
    IgnoredEntry, ImportControl, ImportEnding, ImportError, ImportOutcome, ImportProgress,
    ImportSummary, InterruptedWrite, LARGE_FILE_BYTES, LIBRARY_EXTENSION, LONGEST_TAG_NAME,
    Library, LibraryError, LibraryExportPlan, LibraryExportReport, LibraryOverview, LibraryRecords,
    MAX_QUERY_WORDS, MOST_CHOSEN_AT_ONCE, MOST_IN_A_GROUP, OriginalFile, PROBABLE_DETAIL_GAP,
    QueryWord, RemovalError, RemoveRecordError, ReplaceError, RestoreReport, SIMILAR_DISTANCE,
    SelectionExportPlan, SimilarAsset, SimilarSearch, SmartCollection, SmartCollectionCommand,
    SmartCollectionError, SmartCollectionId, SmartObstacle, SpaceProbe, StorageUse,
    TRASH_RETENTION, Tag, TagCommand, TagError, TagId, TextField, TransferPlan, TrashEmptied,
    UndoError, VERY_CLOSE_DISTANCE, ViewCounts, VolumeSpace, annotated_file_name,
    cache_entry_label, cache_file, companion_path, comparable, create_cache_folder,
    deletions_are_underway, discard_exports, forget_exports, free_backup_path,
    is_the_same_collection_name, library_display_name, line_with_query, oldest_compatible_version,
    open_plain_file, placed_beside, private_copies, query_groups, query_text, query_word_count,
    restore_backup, same_tag_name, storage_entry_label, thumbnail_cache_bytes_in,
    wait_for_deletions, with_typed_texts, write_new_file, write_render_file, write_thumbnail_file,
};
pub use media::{
    AnimationTiming, Archive, ArchiveEntry, ArchiveError, AssetColor, AssetFormat, AssetShape,
    BaseType, Dimensions, DominantColor, GimpRender, JpegEnd, LayerInfo, LayerKind, LayerRole,
    PageFile, Precision, PsdError, Rgb, SampleFormat, SampleGrid, Samples, VisualAnalysis,
    VisualDetail, VisualHash, XcfDocument, XcfError, XcfReader, animation_timing, compose_image,
    container_format_of, container_preview, dominant_colors, first_stored_text, gimp_dimensions,
    gimp_file_is_intact, gimp_problem, icon_file_picture_to_unwrap, icon_from_pngs,
    icon_picture_of_size, icon_picture_to_unwrap, is_gimp_file, is_icon_file, is_layered_file,
    is_photoshop_file, jpeg_end, layered_format_of, layered_preview_png, page_count, page_file,
    photoshop_file_is_intact, photoshop_problem, png_without_notes, read_merged_image,
    read_merged_image_file, read_merged_image_from, render_gimp_file, single_size_icon,
    visual_analysis, visual_detail, visual_hash,
};
pub use ocr::{
    OcrEngine, OcrError, OcrSetup, recipe as ocr_recipe, stop_reading, tesseract_language,
};
pub use ocr_page::LONGEST_PAGE_SIDE;
pub use raster::{RgbaImage, fitted_within};
