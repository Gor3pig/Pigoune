use std::path::{Path, PathBuf};

use adw::prelude::*;
use gettextrs::{gettext, ngettext};
use pigoune_core::{ImportEnding, ImportError, ImportSummary};

use crate::error_messages;

const CLOSE_RESPONSE: &str = "close";
const FILE_LIST_HEIGHT: i32 = 160;

pub fn needs_attention(summary: &ImportSummary) -> bool {
    summary.unsupported > 0
        || summary.large_imported > 0
        || !summary.unreadable.is_empty()
        || summary.known_without_file > 0
        || summary.ignored_links > 0
        || summary.ignored_libraries > 0
        || summary.ignored_eagle_libraries > 0
        || !matches!(summary.ending, ImportEnding::Completed)
}

pub fn toast_text(summary: &ImportSummary, collection: Option<&str>) -> String {
    let lines = outcome_lines(summary, collection);
    if lines.is_empty() {
        gettext("No images to import were found")
    } else {
        let outcome = lines.join(", ");
        match left_behind_text(summary) {
            Some(left_behind) => format!("{outcome}. {left_behind}"),
            None => outcome,
        }
    }
}

pub fn summary_dialog(
    summary: &ImportSummary,
    chosen: &[PathBuf],
    collection: Option<&str>,
) -> adw::AlertDialog {
    let mut lines = outcome_lines(summary, collection);
    lines.extend(left_behind_text(summary));
    lines.extend(problem_lines(summary));
    if lines.is_empty() {
        lines.push(gettext("Nothing was imported."));
    }
    if summary.unreadable.iter().any(|path| is_heic_path(path)) {
        lines.push(gettext(
            "HEIC photos can only be imported when your system can decode them: the Flatpak package can.",
        ));
    }
    if let ImportEnding::Interrupted(error) = &summary.ending {
        lines.push(String::new());
        lines.push(describe_interruption(error));
    }

    let alert = adw::AlertDialog::new(Some(&heading(&summary.ending)), Some(&lines.join("\n")));
    alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
    alert.set_extra_child(file_lists(summary, chosen).as_ref());
    alert
}

pub fn failure_dialog(error: &ImportError) -> adw::AlertDialog {
    let alert = adw::AlertDialog::new(
        Some(&gettext("Unable to Import")),
        Some(&describe_interruption(error)),
    );
    alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
    alert
}

pub fn unexpected_stop_dialog() -> adw::AlertDialog {
    let alert = adw::AlertDialog::new(
        Some(&gettext("Import Stopped Unexpectedly")),
        Some(&gettext(
            "The library was closed as a precaution. Open it again: everything imported so far is safe.",
        )),
    );
    alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
    alert
}

fn heading(ending: &ImportEnding) -> String {
    match ending {
        ImportEnding::Completed => gettext("Import Finished"),
        ImportEnding::Cancelled => gettext("Import Canceled"),
        ImportEnding::Interrupted(_) => gettext("Import Interrupted"),
    }
}

fn outcome_lines(summary: &ImportSummary, collection: Option<&str>) -> Vec<String> {
    let imported = count_for_plural(summary.imported.len());
    let imported_text = match collection {
        Some(collection) => ngettext(
            "{count} asset imported into “{collection}”",
            "{count} assets imported into “{collection}”",
            imported,
        )
        .replace("{collection}", collection),
        None => ngettext(
            "{count} asset imported",
            "{count} assets imported",
            imported,
        ),
    };
    [
        (summary.imported.len(), imported_text),
        (
            summary.already_present,
            ngettext(
                "{count} asset already in the library",
                "{count} assets already in the library",
                count_for_plural(summary.already_present),
            ),
        ),
        (
            summary.added_to_collection,
            ngettext(
                "{count} asset already in the library, added to its collection",
                "{count} assets already in the library, added to their collections",
                count_for_plural(summary.added_to_collection),
            ),
        ),
        (
            summary.restored_from_trash,
            ngettext(
                "{count} asset restored from the trash",
                "{count} assets restored from the trash",
                count_for_plural(summary.restored_from_trash),
            ),
        ),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, text)| text.replace("{count}", &count.to_string()))
    .collect()
}

fn left_behind_text(summary: &ImportSummary) -> Option<String> {
    (summary.from_other_libraries > 0)
        .then(|| gettext("Tags, credits and favorites do not follow from one library to another."))
}

fn problem_lines(summary: &ImportSummary) -> Vec<String> {
    let unreadable = summary
        .unreadable
        .len()
        .saturating_sub(summary.unreadable_folders);
    [
        (
            summary.known_without_file,
            ngettext(
                "{count} of them has lost its file: use “Replace…” in the Health tab of Manage Library to put it back",
                "{count} of them have lost their files: use “Replace…” in the Health tab of Manage Library to put them back",
                count_for_plural(summary.known_without_file),
            ),
        ),
        (
            summary.large_imported,
            ngettext(
                "{count} large asset imported (over 50 MB): it takes up more disk space and its preview may take longer to appear",
                "{count} large assets imported (over 50 MB): they take up more disk space and their previews may take longer to appear",
                count_for_plural(summary.large_imported),
            ),
        ),
        (
            summary.unsupported,
            ngettext(
                "{count} file ignored: not a supported image format",
                "{count} files ignored: not a supported image format",
                count_for_plural(summary.unsupported),
            ),
        ),
        (
            summary.ignored_links,
            ngettext(
                "{count} link ignored: links to other files or folders are not followed",
                "{count} links ignored: links to other files or folders are not followed",
                count_for_plural(summary.ignored_links),
            ),
        ),
        (
            summary.ignored_libraries,
            ngettext(
                "{count} Pigoune library ignored: open it to see its assets",
                "{count} Pigoune libraries ignored: open them to see their assets",
                count_for_plural(summary.ignored_libraries),
            ),
        ),
        (
            summary.ignored_eagle_libraries,
            ngettext(
                "{count} Eagle library ignored: export its images from Eagle, then import the exported folder",
                "{count} Eagle libraries ignored: export their images from Eagle, then import the exported folders",
                count_for_plural(summary.ignored_eagle_libraries),
            ),
        ),
        (
            summary.unreadable_folders,
            ngettext(
                "{count} folder could not be read completely: some of its files were not imported",
                "{count} folders could not be read completely: some of their files were not imported",
                count_for_plural(summary.unreadable_folders),
            ),
        ),
        (
            unreadable,
            ngettext(
                "{count} file ignored: damaged or unreadable image",
                "{count} files ignored: damaged or unreadable images",
                count_for_plural(unreadable),
            ),
        ),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, text)| text.replace("{count}", &count.to_string()))
    .collect()
}

fn is_heic_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("heic") || extension.eq_ignore_ascii_case("heif")
        })
}

fn describe_interruption(error: &ImportError) -> String {
    match error {
        ImportError::Library(error) => error_messages::describe(error),
        ImportError::CollectionNotFound(_) => {
            gettext("The destination collection no longer exists.")
        }
        ImportError::UnsupportedFormat(_) | ImportError::Unreadable(_) => {
            gettext("An unexpected error occurred: {error}").replace("{error}", &error.to_string())
        }
    }
}

fn file_lists(summary: &ImportSummary, chosen: &[PathBuf]) -> Option<gtk::Box> {
    let lists = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .build();
    if !summary.unsupported_named.is_empty() {
        lists.append(&file_list(
            &gettext("Show Files in Other Formats"),
            &listed_names(&summary.unsupported_named, summary.unsupported, chosen),
        ));
    }
    if !summary.unreadable.is_empty() {
        lists.append(&file_list(
            &gettext("Show Unreadable Files"),
            &listed_names(&summary.unreadable, summary.unreadable.len(), chosen),
        ));
    }
    lists.first_child().is_some().then_some(lists)
}

fn listed_names(named: &[PathBuf], total: usize, chosen: &[PathBuf]) -> String {
    let mut lines: Vec<String> = named
        .iter()
        .map(|path| display_path(path, chosen))
        .collect();
    let unnamed = total.saturating_sub(named.len());
    if unnamed > 0 {
        lines.push(
            ngettext(
                "and {count} other file",
                "and {count} other files",
                count_for_plural(unnamed),
            )
            .replace("{count}", &unnamed.to_string()),
        );
    }
    lines.join("\n")
}

fn file_list(title: &str, names: &str) -> gtk::Expander {
    let list = gtk::Label::builder()
        .label(names)
        .selectable(true)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .valign(gtk::Align::Start)
        .build();
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&list)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(FILE_LIST_HEIGHT)
        .build();
    gtk::Expander::builder()
        .label(title)
        .child(&scrolled)
        .build()
}

fn display_path(path: &Path, chosen: &[PathBuf]) -> String {
    chosen
        .iter()
        .find_map(|root| {
            let inside = path.strip_prefix(root).ok()?;
            let root_name = Path::new(root.file_name()?);
            Some(if inside.as_os_str().is_empty() {
                root_name.to_path_buf()
            } else {
                root_name.join(inside)
            })
        })
        .unwrap_or_else(|| {
            path.file_name()
                .map_or_else(|| path.to_path_buf(), PathBuf::from)
        })
        .display()
        .to_string()
}

fn count_for_plural(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use pigoune_core::ImportSummary;

    use super::{
        display_path, is_heic_path, listed_names, needs_attention, problem_lines, toast_text,
    };

    #[test]
    fn an_image_already_there_without_its_file_is_told_with_the_way_to_repair_it() {
        let mut summary = ImportSummary {
            already_present: 3,
            ..ImportSummary::default()
        };
        assert!(!needs_attention(&summary));
        summary.known_without_file = 1;
        assert!(needs_attention(&summary));
        let lines = problem_lines(&summary);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].starts_with("1 of them") && lines[0].contains("Health"));
    }

    #[test]
    fn a_folder_read_in_part_is_not_called_a_damaged_image() {
        let summary = ImportSummary {
            unreadable: vec![
                PathBuf::from("/photos/Trip"),
                PathBuf::from("/photos/a.png"),
            ],
            unreadable_folders: 1,
            ..ImportSummary::default()
        };
        assert!(needs_attention(&summary));
        let lines = problem_lines(&summary);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("1 folder"));
        assert!(lines[1].starts_with("1 file"));
    }

    #[test]
    fn an_ignored_pigoune_library_is_told() {
        let summary = ImportSummary {
            ignored_libraries: 1,
            ..ImportSummary::default()
        };
        assert!(needs_attention(&summary));
        assert!(problem_lines(&summary)[0].contains("Pigoune library"));
    }

    #[test]
    fn what_stays_in_the_other_library_is_told() {
        let mut summary = ImportSummary {
            already_present: 2,
            ..ImportSummary::default()
        };
        assert!(!toast_text(&summary, None).contains("Tags"));
        summary.from_other_libraries = 1;
        assert!(toast_text(&summary, None).contains(". Tags, credits"));
        assert!(!needs_attention(&summary));
        summary.ignored_eagle_libraries = 1;
        assert!(needs_attention(&summary));
        assert!(problem_lines(&summary)[0].contains("Eagle"));
    }

    #[test]
    fn files_in_other_formats_are_named_and_the_rest_is_counted() {
        let chosen = [PathBuf::from("/photos/Trip")];
        let named = [
            PathBuf::from("/photos/Trip/film.mp4"),
            PathBuf::from("/photos/Trip/notes.odt"),
        ];
        assert_eq!(
            listed_names(&named, 2, &chosen),
            "Trip/film.mp4\nTrip/notes.odt"
        );
        assert!(listed_names(&named, 5, &chosen).ends_with("\nand 3 other files"));
    }

    #[test]
    fn heic_files_are_recognized_by_their_extension() {
        assert!(is_heic_path(&PathBuf::from("/photos/IMG_0001.HEIC")));
        assert!(is_heic_path(&PathBuf::from("beach.heif")));
        assert!(!is_heic_path(&PathBuf::from("beach.jpg")));
        assert!(!is_heic_path(&PathBuf::from("heic")));
    }

    #[test]
    fn a_file_inside_a_chosen_folder_is_shown_from_that_folder() {
        let chosen = [PathBuf::from("/run/user/1000/doc/ab12/Marques")];
        let path = PathBuf::from("/run/user/1000/doc/ab12/Marques/Tech/bad.png");
        assert_eq!(display_path(&path, &chosen), "Marques/Tech/bad.png");
    }

    #[test]
    fn a_chosen_file_is_shown_by_its_name() {
        let path = PathBuf::from("/media/usb-key/Images/bad.png");
        assert_eq!(display_path(&path, std::slice::from_ref(&path)), "bad.png");
        assert_eq!(display_path(&path, &[]), "bad.png");
    }
}
