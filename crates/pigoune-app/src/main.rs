mod analysis_pace;
mod analysis_progress;
mod animation;
mod animation_player;
mod annotated_files;
mod annotation_export;
mod annotation_render;
mod application;
mod asset_colors;
mod asset_details;
mod asset_facts;
mod asset_grid;
mod asset_list;
mod asset_object;
mod asset_preview;
mod asset_sort;
mod asset_tile;
mod backdrop_panel;
mod backdrop_styles;
mod backdrop_swatches;
mod background_import;
mod backup_dialog;
mod backup_memory;
mod backup_progress;
#[cfg(test)]
mod backup_tests;
mod batch_rename_dialog;
#[cfg(test)]
mod batch_rename_tests;
mod capture_draft;
mod capture_frame;
mod chart_slices;
mod choice_dialog;
mod clipboard_content;
mod clipboard_install;
mod collection_choice;
mod collection_chooser;
mod collection_drop;
mod collection_look_dialog;
mod collection_looks;
mod collection_name_dialog;
mod collection_places;
mod collection_skipping;
mod collection_sort;
mod color_chips;
mod color_sampler;
mod companion_pictures;
mod compare_hold;
mod config;
mod context_menu;
mod conversion_memory;
mod conversion_report;
mod conversion_turns;
mod custom_color_swatch;
mod default_answer;
mod desktop_bars;
mod desktop_frame;
mod desktop_panels;
mod displayed_view;
mod drag_content;
mod drag_export;
mod drag_files;
mod drag_icon;
mod drop_action;
mod drop_message;
#[cfg(test)]
mod drop_message_reference;
mod drop_places;
mod dropped_content;
mod duplicates_ignored;
mod duplicates_left_out;
mod duplicates_page;
mod editor;
#[cfg(test)]
mod editor_layout_tests;
mod editor_options;
mod editor_palette;
mod editor_tool;
mod error_messages;
mod export_as_dialog;
mod export_outcome;
mod export_progress;
#[cfg(test)]
mod export_progress_tests;
mod export_size;
mod file_deletions;
mod filter_choices;
mod filter_popover;
mod finished_analyses;
mod first_launch;
mod flatpak_updates;
mod focus_steps;
mod fonts;
mod found_flash;
mod frame_apps;
mod frame_boards;
mod frame_cache;
mod frame_clock;
mod frame_devices;
mod frame_effects;
mod frame_hand;
mod frame_menu;
mod frame_paper;
mod frame_pen;
mod frame_screens;
mod frame_windows;
mod gesture_slider;
mod grid_columns;
mod grid_header;
mod group_credits;
mod group_mosaic;
mod group_name;
mod hand_order;
mod handed_files;
mod health_page;
mod held_keys;
mod held_modifiers;
mod help_url;
mod host_path;
mod icon_sides;
mod icon_theme;
mod image_check;
mod image_conversion;
mod image_text_invitation;
mod image_text_reading;
mod import_progress_dialog;
mod import_report;
mod in_order;
mod item_draft;
mod item_thumbnails;
mod languages;
mod launch_failure;
mod layers_model;
mod layers_panel;
mod library_info_dialog;
mod list_cell;
mod list_columns;
mod list_columns_menu;
mod list_diff;
mod list_footer;
mod list_layout;
mod list_look;
mod list_pills;
mod list_relations;
mod list_thumbnail;
mod load_slots;
mod mask_alert;
mod mosaic_layout;
mod mosaic_view;
mod new_library_dialog;
mod new_picture;
mod page_renderer;
mod pasted_content;
mod patience;
mod picture_picker;
mod picture_provider;
mod place_chooser;
mod portal_request;
mod preferences_dialog;
#[cfg(test)]
mod preferences_tests;
mod preview_flight;
mod preview_strip;
mod query_pills;
mod recent_libraries;
mod relaunch;
mod release_notes;
mod removable_pill;
mod rename_click;
#[cfg(test)]
mod render_tests;
mod restore_dialog;
mod ring_chart;
mod row_thumbnail;
mod screen_size;
mod screenshot;
mod screenshot_preferences;
mod search_provider;
mod search_space;
mod search_width;
mod selection_loss;
mod settings;
mod shortcuts;
mod shortcuts_page;
mod shortened_label;
mod shown_name;
mod shown_path;
mod shown_thumbnail;
mod sidebar;
mod sidebar_item;
mod sidebar_row;
mod sidebar_tag_cloud;
mod similar_dialog;
mod size_wheel;
mod smart_collection_dialog;
mod smart_collection_sort;
mod square_space;
mod stacked_bar;
mod swipe_steps;
mod tag_chooser;
mod tag_cloud;
mod tag_editor;
mod tag_input;
mod tag_summary;
mod tag_tree;
mod taken_screenshot;
mod theme_selector;
mod thumbnails;
mod tiled_render;
mod toasts;
mod tool_flow;
mod undo_message;
mod update_banner;
mod update_news;
mod view_places;
mod view_setting;
mod wallpaper;
mod wallpaper_cache;
mod wallpaper_dialog;
mod wallpaper_framing;
mod wallpaper_progress_dialog;
mod wallpaper_stage;
mod wallpaper_swatches;
mod web_address;
mod whats_new;
mod window;
#[cfg(test)]
mod wording_tests;
#[cfg(test)]
mod zoom_comparison_tests;
mod zoom_math;
mod zoom_view;

use gettextrs::{bind_textdomain_codeset, bindtextdomain, textdomain};
use gtk::prelude::*;
use gtk::{gio, glib};

use crate::config::{GETTEXT_PACKAGE, locale_dir};

fn main() -> glib::ExitCode {
    languages::apply_chosen_language();
    setup_translations();

    gio::resources_register_include!("pigoune.gresource")
        .expect("compiled resources are embedded in the binary");

    let application = application::build();
    application.connect_shutdown(|_| {
        page_renderer::stop_all();
        pigoune_core::stop_reading();
    });
    let code = application.run();
    taken_screenshot::wait_for_the_deletions();
    file_deletions::wait();
    code
}

fn setup_translations() {
    let result = bindtextdomain(GETTEXT_PACKAGE, locale_dir())
        .and_then(|_| bind_textdomain_codeset(GETTEXT_PACKAGE, "UTF-8"))
        .and_then(|_| textdomain(GETTEXT_PACKAGE));
    if let Err(error) = result {
        glib::g_warning!("pigoune", "Translations are unavailable: {error}");
    }
}
