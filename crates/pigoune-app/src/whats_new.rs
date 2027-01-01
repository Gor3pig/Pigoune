use adw::prelude::*;
use gettextrs::gettext;
use gtk::{gio, glib};

use crate::config::{APP_ID, VERSION};
use crate::image_text_reading;
use crate::settings;

const DIALOG_WIDTH: i32 = 560;
const APP_ICON_PIXELS: i32 = 96;
const POSTER_HEIGHT: i32 = 180;
const VERSION_OF_THE_TEXT_IN_IMAGES: &str = "4.1.0";

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Nothing,
    RememberOnly,
    Show,
}

struct Point {
    icon: &'static str,
    title: String,
    text: String,
}

pub fn decide(
    last_seen: &str,
    running: &str,
    used_before: bool,
    enabled: bool,
    has_points: bool,
) -> Decision {
    if last_seen == running {
        Decision::Nothing
    } else if (last_seen.is_empty() && !used_before) || !enabled || !has_points {
        Decision::RememberOnly
    } else {
        Decision::Show
    }
}

pub fn short_version(version: &str) -> String {
    version.split('.').take(2).collect::<Vec<_>>().join(".")
}

pub fn show_after_update(parent: &impl IsA<gtk::Widget>, settings: &gio::Settings) {
    let points = points_of(VERSION);
    let used_before = !settings.string(settings::LAST_LIBRARY_PATH).is_empty()
        || !settings.strv(settings::RECENT_LIBRARIES).is_empty();
    let decision = decide(
        &settings.string(settings::LAST_SEEN_VERSION),
        VERSION,
        used_before,
        settings.boolean(settings::SHOW_WHATS_NEW),
        !points.is_empty(),
    );
    if decision == Decision::Nothing {
        return;
    }
    settings::store_string(settings, settings::LAST_SEEN_VERSION, VERSION);
    if decision == Decision::Show {
        present(parent, &points, settings);
    }
}

fn points_of_version_3() -> Vec<Point> {
    vec![
        Point {
            icon: "document-edit-symbolic",
            title: gettext("Annotate Without Touching the Original"),
            text: gettext(
                "Draw on screenshots and on any image of your library: the original file is never changed, and your annotations stay editable.",
            ),
        },
        Point {
            icon: "view-list-symbolic",
            title: gettext("Layers You Control"),
            text: gettext(
                "Reorder, hide, lock, rename and duplicate annotations from the Layers panel, and hide a blur or pixelation without losing it.",
            ),
        },
        Point {
            icon: "color-select-symbolic",
            title: gettext("More Ways to Draw"),
            text: gettext(
                "Dashed or dotted strokes, a precise, sketchy or very sketchy look, curved arrows, numbered steps, a spotlight, a blur and a pixelation.",
            ),
        },
        Point {
            icon: "sidebar-show-right-symbolic",
            title: gettext("Your Workspace, Your Way"),
            text: gettext(
                "Fold Tools, Properties and Layers, or hide the whole panel with F9. Pigoune remembers your choice.",
            ),
        },
        Point {
            icon: "view-reveal-symbolic",
            title: gettext("Compare With the Original"),
            text: gettext(
                "Hold the eye button in the preview to see the original image, and release it to see your annotations again.",
            ),
        },
    ]
}

fn points_of_version_3_1() -> Vec<Point> {
    vec![
        Point {
            icon: "object-rotate-right-symbolic",
            title: gettext("Turn Your Annotations"),
            text: gettext(
                "Turn rectangles, ellipses, texts, lines, arrows, strokes, blurs and pixelations with the round handle above them, or set an exact angle in the panel.",
            ),
        },
        Point {
            icon: "font-select-symbolic",
            title: gettext("Resize a Text With Its Handles"),
            text: gettext(
                "Drag a handle of a selected text to make the letters bigger or smaller, like any other annotation.",
            ),
        },
        Point {
            icon: "view-conceal-symbolic",
            title: gettext("Leave a Collection Out of Duplicates"),
            text: gettext(
                "Right-click a collection and choose Leave Out of Duplicate Search, for archives you do not want compared. Undo brings it back.",
            ),
        },
        Point {
            icon: "color-select-symbolic",
            title: gettext("A Few More Choices"),
            text: gettext(
                "A rounded spotlight, bigger steps, a blur that goes up to a radius of 150, and layers renamed with a double click.",
            ),
        },
        Point {
            icon: "security-high-symbolic",
            title: gettext("Safer and Quicker"),
            text: gettext(
                "A blur now hides everything up to the edge of the image, and files shared with other applications are cleaned up after a while. Big libraries open faster, the grid and the sidebar refresh only where something changed, and stored thumbnails appear sooner.",
            ),
        },
    ]
}

fn points_of_version_3_2() -> Vec<Point> {
    vec![
        Point {
            icon: "weather-clear-night-symbolic",
            title: gettext("Choose Your Theme"),
            text: gettext(
                "Three round buttons at the top of the main menu follow the system, or always use the light or the dark theme.",
            ),
        },
        Point {
            icon: "view-list-symbolic",
            title: gettext("See What Is Left Out of Duplicates"),
            text: gettext(
                "The Left Out button of the Duplicates tab lists the collections left out of the search, and Include brings one back. The sidebar no longer shows a mark.",
            ),
        },
        Point {
            icon: "image-x-generic-symbolic",
            title: gettext("Thumbnails Come Back by Themselves"),
            text: gettext(
                "After Clear in Manage Library, Pigoune makes the thumbnails again in the background, while you are not using it.",
            ),
        },
    ]
}

fn points_of_version_4_5() -> Vec<Point> {
    vec![
        Point {
            icon: "view-sort-ascending-symbolic",
            title: gettext("Your Own Order"),
            text: gettext(
                "Choose Custom Order in the sort menu, then drag the assets of a collection where you want them.",
            ),
        },
        Point {
            icon: "document-edit-symbolic",
            title: gettext("Credits for Many Assets"),
            text: gettext(
                "Write the source, license and author of several assets at once, and export a collection as folders with a table of its credits.",
            ),
        },
        Point {
            icon: "find-location-symbolic",
            title: gettext("Go Anywhere by Name"),
            text: gettext(
                "Press Ctrl+G and type a few letters to open a collection, a smart collection or a tag.",
            ),
        },
        Point {
            icon: "edit-find-symbolic",
            title: gettext("Sharper Searches"),
            text: gettext(
                "Put a hyphen before a word to leave it out, or # before a tag to find exactly that one. New filters show what has no tag or no license yet.",
            ),
        },
        Point {
            icon: "dialog-information-symbolic",
            title: gettext("A New Library Format"),
            text: gettext(
                "This version converts your libraries when it opens them, and older versions cannot open them afterwards. Update Pigoune on all your computers.",
            ),
        },
    ]
}

fn points_of_version_4_4() -> Vec<Point> {
    vec![
        Point {
            icon: "selection-background-symbolic",
            title: gettext("Dress Up Your Screenshots"),
            text: gettext(
                "The new Backdrop tool of the annotation editor adds a background, a margin, a shadow and one of 33 frames, from a window to an instant photo.",
            ),
        },
        Point {
            icon: "view-dual-symbolic",
            title: gettext("Two Images as One"),
            text: gettext(
                "Show a second image beside yours or fanned out behind it. Arrows, texts and blurs go over both, and over the margin too.",
            ),
        },
        Point {
            icon: "edit-copy-symbolic",
            title: gettext("Annotate Faster"),
            text: gettext(
                "Select several annotations together, copy them to another image, and place an image of your library on top. Each tool keeps its settings.",
            ),
        },
        Point {
            icon: "view-conceal-symbolic",
            title: gettext("Hide What Is Private"),
            text: gettext(
                "Cover private information with a plain color, the surest choice: nothing of what is under it stays in the exported image.",
            ),
        },
        Point {
            icon: "document-revert-symbolic",
            title: gettext("Nothing Lost After a Crash"),
            text: gettext(
                "If Pigoune stops unexpectedly, it offers to resume the annotations you had not saved.",
            ),
        },
    ]
}

fn points_of_version_4_3() -> Vec<Point> {
    vec![
        Point {
            icon: "camera-photo-symbolic",
            title: gettext("No More Duplicate Screenshots"),
            text: gettext(
                "When you take a screenshot with Pigoune, a new setting in Preferences can delete the extra copy your desktop saves. Your other screenshots are never touched. The setting is off by default.",
            ),
        },
        Point {
            icon: "image-x-generic-symbolic",
            title: gettext("Large Photos Without the Wait"),
            text: gettext(
                "Copying, pasting, importing and converting large photos take much less time, and everything stays smooth meanwhile.",
            ),
        },
        Point {
            icon: "document-open-symbolic",
            title: gettext("Fewer Images Refused"),
            text: gettext(
                "Valid photos from some cameras and icons without transparency are no longer refused as damaged.",
            ),
        },
    ]
}

fn points_of_version_4_2() -> Vec<Point> {
    vec![
        Point {
            icon: "view-refresh-symbolic",
            title: gettext("Analysis While You Work"),
            text: gettext(
                "Pigoune analyzes your images while you use it, more slowly so that everything stays smooth. A small bar above the Trash shows the progress.",
            ),
        },
        Point {
            icon: "document-edit-symbolic",
            title: gettext("A Real Hand-Drawn Look"),
            text: gettext(
                "Sketchy shapes are drawn as if with a felt-tip pen, even on images already annotated. Arrows keep their look.",
            ),
        },
        Point {
            icon: "applications-graphics-symbolic",
            title: gettext("Tools That Remember"),
            text: gettext(
                "Each annotation tool keeps its settings from one image to the next, until you close Pigoune.",
            ),
        },
        Point {
            icon: "view-list-symbolic",
            title: gettext("Only Useful Settings"),
            text: gettext(
                "The annotation editor hides the settings that would change nothing, and brings them back when they are useful.",
            ),
        },
    ]
}

fn points_of_version_4_1() -> Vec<Point> {
    vec![
        Point {
            icon: "document-edit-symbolic",
            title: gettext("Text of Your Annotations"),
            text: gettext(
                "The text you type on an image is found too, and Pigoune reads the image again when you change it.",
            ),
        },
        Point {
            icon: "view-refresh-symbolic",
            title: gettext("Read the Images Again"),
            text: gettext("A button in Manage Library reads the text of all your images again."),
        },
        Point {
            icon: "sidebar-show-symbolic",
            title: gettext("A Tidier Header"),
            text: gettext("The buttons at the top stay visible at every window width."),
        },
    ]
}

fn points_of_version_4() -> Vec<Point> {
    vec![
        Point {
            icon: "view-grid-symbolic",
            title: gettext("A Mosaic View"),
            text: gettext(
                "See every image with its real proportions, packed in rows that fill the window. Switch between grid, mosaic and list with Ctrl+1, 2 and 3.",
            ),
        },
        Point {
            icon: "document-edit-symbolic",
            title: gettext("Rename Many Assets at Once"),
            text: gettext(
                "Select several assets and press F2 to replace, add or number names, with a preview. One undo brings every name back.",
            ),
        },
        Point {
            icon: "document-save-symbolic",
            title: gettext("Back Up and Restore"),
            text: gettext(
                "Save a whole library in one ZIP file from the main menu, and restore it later as a new library.",
            ),
        },
        Point {
            icon: "view-list-symbolic",
            title: gettext("A Richer List"),
            text: gettext(
                "Sort by any column, see tags as small pills, show when each file was created and modified, and choose the size and spacing of the views in Preferences.",
            ),
        },
        Point {
            icon: "dialog-information-symbolic",
            title: gettext("Before You Go Back to Pigoune 3"),
            text: gettext(
                "Pigoune 4 upgrades your libraries when it opens them, and Pigoune 3 cannot open them afterwards. Back up first if you may go back.",
            ),
        },
    ]
}

fn points_of_version_3_6() -> Vec<Point> {
    vec![
        Point {
            icon: "applications-graphics-symbolic",
            title: gettext("GIMP Files"),
            text: gettext(
                "GIMP files now join your library: Pigoune draws them from their layers, the way GIMP does.",
            ),
        },
        Point {
            icon: "x-office-document-symbolic",
            title: gettext("PDF, EPS and Illustrator"),
            text: gettext(
                "PDF, EPS and Adobe Illustrator files now join your library, with their first page drawn sharp at every zoom.",
            ),
        },
    ]
}

fn points_of_version_3_5() -> Vec<Point> {
    vec![
        Point {
            icon: "folder-pictures-symbolic",
            title: gettext("More File Formats"),
            text: gettext(
                "Krita, OpenRaster, macOS icons, compressed SVG and texture files such as TGA, DDS, QOI, EXR and HDR now join your library.",
            ),
        },
        Point {
            icon: "applications-graphics-symbolic",
            title: gettext("A Better Photoshop Preview"),
            text: gettext(
                "Photoshop files load faster, keep their transparency, and the preview tells you why when one cannot be shown.",
            ),
        },
    ]
}

fn points_of_version_3_4() -> Vec<Point> {
    vec![
        Point {
            icon: "system-search-symbolic",
            title: gettext("Search from GNOME"),
            text: gettext(
                "Type in the GNOME search to find your assets, with a preview of each. Turn Pigoune on in the Search settings.",
            ),
        },
        Point {
            icon: "image-x-generic-symbolic",
            title: gettext("Photoshop Files"),
            text: gettext(
                "PSD files can now join your library, with previews, and be copied, exported or used as a wallpaper.",
            ),
        },
        Point {
            icon: "document-open-symbolic",
            title: gettext("Open With Pigoune"),
            text: gettext(
                "In Files, right-click images and choose Open With Pigoune to add them to your library.",
            ),
        },
    ]
}

fn points_of_version_3_3() -> Vec<Point> {
    vec![
        Point {
            icon: "chat-message-new-symbolic",
            title: gettext("Comic Speech Bubbles"),
            text: gettext(
                "Add an oval, rounded or cloud bubble to an image, aim its tail anywhere and type centered text.",
            ),
        },
        Point {
            icon: "font-select-symbolic",
            title: gettext("Comic Lettering"),
            text: gettext(
                "Choose a comic font or the normal font for a bubble, with a soft or a hard shadow, a hand-drawn look or a dashed outline.",
            ),
        },
        Point {
            icon: "object-rotate-right-symbolic",
            title: gettext("A Steadier Turn"),
            text: gettext(
                "When you turn an arrow, a line or a pen stroke, its frame no longer changes shape, and the angle shows next to the handle.",
            ),
        },
        Point {
            icon: "sidebar-show-right-symbolic",
            title: gettext("Everything in View"),
            text: gettext(
                "Tools, Properties and Layers are always shown in the panel, with no folding. Hover a tool to see its name and shortcut.",
            ),
        },
    ]
}

fn points_of_version_2_12() -> Vec<Point> {
    vec![
        Point {
            icon: "view-conceal-symbolic",
            title: gettext("Ignore What Is Not a Duplicate"),
            text: gettext(
                "Ignore a whole group, or a single asset, when look-alikes are not duplicates. The Ignored button lists them and brings them back, and Undo works too.",
            ),
        },
        Point {
            icon: "view-list-symbolic",
            title: gettext("A Lighter Duplicates Tab"),
            text: gettext(
                "The trash button only appears once you tick something, and the detailed analysis is kept in its own file so the library stays small.",
            ),
        },
    ]
}

fn points_of(version: &str) -> Vec<Point> {
    match version {
        "4.5.0" => points_of_version_4_5(),
        "4.4.0" => points_of_version_4_4(),
        "4.3.0" => points_of_version_4_3(),
        "4.2.0" => points_of_version_4_2(),
        VERSION_OF_THE_TEXT_IN_IMAGES => points_of_version_4_1(),
        "4.0.0" => points_of_version_4(),
        "3.6.0" => points_of_version_3_6(),
        "3.5.0" => points_of_version_3_5(),
        "3.4.0" => points_of_version_3_4(),
        "3.3.0" => points_of_version_3_3(),
        "3.2.0" => points_of_version_3_2(),
        "3.1.0" => points_of_version_3_1(),
        "3.0.0" => points_of_version_3(),
        "2.12.0" => points_of_version_2_12(),
        "2.11.0" => vec![
            Point {
                icon: "user-trash-symbolic",
                title: gettext("Safer Duplicates"),
                text: gettext(
                    "Nothing goes to the trash unless you tick it yourself, and Pigoune checks every asset again just before moving it.",
                ),
            },
            Point {
                icon: "color-select-symbolic",
                title: gettext("Finer Comparison"),
                text: gettext(
                    "Pigoune now compares colors and details, so assets that only share an outline are no longer grouped. It analyzes your library again in the background.",
                ),
            },
        ],
        "2.10.0" => vec![
            Point {
                icon: "edit-find-symbolic",
                title: gettext("Find Look-Alikes"),
                text: gettext(
                    "Right-click an asset and choose Find Similar to see the assets that look like it, closest first.",
                ),
            },
            Point {
                icon: "edit-copy-symbolic",
                title: gettext("Duplicates"),
                text: gettext(
                    "The new Duplicates tab of Manage Library groups assets that look alike, such as the same logo in two formats. Keep one, and the others go to the trash.",
                ),
            },
        ],
        "2.9.0" => vec![
            Point {
                icon: "input-mouse-symbolic",
                title: gettext("Precise Clicks"),
                text: gettext(
                    "Clicking next to a thumbnail no longer selects it: the clickable area is exactly the thumbnail and its name.",
                ),
            },
            Point {
                icon: "font-select-symbolic",
                title: gettext("Names as Plain Text"),
                text: gettext(
                    "A new option in Preferences, under Display, makes asset names plain text, so a selection rectangle can start from them.",
                ),
            },
        ],
        "2.8.0" => vec![
            Point {
                icon: "edit-undo-symbolic",
                title: gettext("Undo and Redo"),
                text: gettext(
                    "Two buttons at the top of the sidebar undo and redo your changes, and the message after an undo offers to redo it.",
                ),
            },
            Point {
                icon: "input-keyboard-symbolic",
                title: gettext("Your Own Shortcuts"),
                text: gettext(
                    "Change the keyboard shortcuts in Preferences, on the new Shortcuts page, and give a key to actions that had none.",
                ),
            },
            Point {
                icon: "folder-symbolic",
                title: gettext("Clearer Moves"),
                text: gettext(
                    "Dragging assets from All into a collection now moves them and Ctrl adds them, and every action tells you what changed with an Undo button.",
                ),
            },
            Point {
                icon: "drive-harddisk-symbolic",
                title: gettext("Manage Library, Instantly"),
                text: gettext(
                    "The Manage Library window opens at once, even for a library on a slow disk.",
                ),
            },
        ],
        _ => Vec::new(),
    }
}

fn app_icon() -> gtk::Image {
    gtk::Image::builder()
        .icon_name(APP_ID)
        .pixel_size(APP_ICON_PIXELS)
        .halign(gtk::Align::Center)
        .build()
}

fn paint_poster(_: &gtk::DrawingArea, context: &gtk::cairo::Context, width: i32, height: i32) {
    let (width, height) = (f64::from(width), f64::from(height));
    context.set_source_rgb(0.96, 0.85, 0.66);
    let _ = context.paint();
    context.set_source_rgb(0.91, 0.40, 0.29);
    context.arc(
        width * 0.8,
        height * 0.34,
        height * 0.36,
        0.0,
        std::f64::consts::TAU,
    );
    let _ = context.fill();
    context.set_source_rgb(0.17, 0.37, 0.44);
    context.move_to(0.0, height);
    context.line_to(0.0, height * 0.78);
    context.curve_to(
        width * 0.3,
        height * 0.55,
        width * 0.6,
        height * 0.98,
        width,
        height * 0.68,
    );
    context.line_to(width, height);
    let _ = context.fill();
}

fn poster() -> gtk::Overlay {
    let drawing = gtk::DrawingArea::builder()
        .content_height(POSTER_HEIGHT)
        .hexpand(true)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    drawing.set_draw_func(paint_poster);
    let place = gtk::Label::builder()
        .label(gettext("Corner Garage"))
        .css_classes(["title-3"])
        .halign(gtk::Align::Start)
        .build();
    let word = gtk::Label::builder()
        .label(gettext("Invoice"))
        .css_classes(["title-1", "found-word"])
        .halign(gtk::Align::Start)
        .build();
    let writing = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Start)
        .margin_top(24)
        .margin_start(24)
        .build();
    writing.append(&place);
    writing.append(&word);
    let poster = gtk::Overlay::builder()
        .child(&drawing)
        .css_classes(["text-poster"])
        .overflow(gtk::Overflow::Hidden)
        .build();
    poster.add_overlay(&writing);
    poster
}

fn text_in_images_switch(settings: &gio::Settings) -> adw::SwitchRow {
    let switch = adw::SwitchRow::builder()
        .title(gettext("Search the Text in Images"))
        .build();
    switch.connect_active_notify(describe_switch);
    describe_switch(&switch);
    settings
        .bind(settings::READ_IMAGE_TEXT, &switch, "active")
        .build();
    glib::spawn_future_local(glib::clone!(
        #[weak]
        switch,
        async move {
            if image_text_reading::reader_setup().await.is_none() {
                switch.set_sensitive(switch.is_active());
                switch.set_subtitle(&gettext(
                    "Install Tesseract and its languages to use this option",
                ));
            }
        }
    ));
    switch
}

fn describe_switch(switch: &adw::SwitchRow) {
    switch.set_subtitle(&if switch.is_active() {
        gettext("Turned on: your images are read quietly in the background")
    } else {
        gettext("You can change this at any time in Preferences")
    });
}

fn text_in_images_card(settings: &gio::Settings) -> gtk::ListBox {
    let title = gtk::Label::builder()
        .label(gettext("Find the Text in Your Images"))
        .css_classes(["title-3"])
        .xalign(0.0)
        .wrap(true)
        .build();
    let text = gtk::Label::builder()
        .label(gettext(
            "Type a word, and Pigoune finds the images where it is written. Everything is read on this computer only.",
        ))
        .xalign(0.0)
        .wrap(true)
        .build();
    let presentation = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    presentation.append(&poster());
    presentation.append(&title);
    presentation.append(&text);
    let presentation_row = gtk::ListBoxRow::builder()
        .child(&presentation)
        .activatable(false)
        .focusable(false)
        .build();
    let card = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    card.append(&presentation_row);
    card.append(&text_in_images_switch(settings));
    card
}

fn present(parent: &impl IsA<gtk::Widget>, points: &[Point], settings: &gio::Settings) {
    let picture = if VERSION == VERSION_OF_THE_TEXT_IN_IMAGES {
        text_in_images_card(settings).upcast::<gtk::Widget>()
    } else {
        app_icon().upcast()
    };
    let heading =
        gettext("What’s New in Pigoune {version}").replace("{version}", &short_version(VERSION));
    let title = gtk::Label::builder()
        .label(&heading)
        .css_classes(["title-1"])
        .wrap(true)
        .justify(gtk::Justification::Center)
        .build();
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    for point in points {
        let row = adw::ActionRow::builder()
            .title(&point.title)
            .subtitle(&point.text)
            .build();
        let icon = gtk::Image::builder()
            .icon_name(point.icon)
            .css_classes(["accent"])
            .build();
        row.add_prefix(&icon);
        list.append(&row);
    }
    let button = gtk::Button::builder()
        .label(gettext("_Continue"))
        .use_underline(true)
        .halign(gtk::Align::Center)
        .css_classes(["pill", "suggested-action"])
        .build();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .build();
    for child in [
        title.upcast_ref::<gtk::Widget>(),
        &picture,
        list.upcast_ref(),
        button.upcast_ref(),
    ] {
        content.append(child);
    }
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&content)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .build();
    let dialog = adw::Dialog::builder()
        .title(heading)
        .child(&scrolled)
        .content_width(DIALOG_WIDTH)
        .build();
    button.connect_clicked(glib::clone!(
        #[weak]
        dialog,
        move |_| {
            dialog.close();
        }
    ));
    dialog.present(Some(parent));
}

#[cfg(test)]
mod tests {
    use super::{Decision, decide, points_of, short_version};

    #[test]
    fn the_news_of_the_current_major_version_are_between_three_and_five_complete_points() {
        let points = points_of("3.2.0");
        assert!((3..=5).contains(&points.len()), "{} points", points.len());
        for point in &points {
            assert!(!point.icon.is_empty() && !point.title.is_empty() && !point.text.is_empty());
        }
    }

    #[test]
    fn the_news_of_version_four_are_between_three_and_five_complete_points() {
        let points = points_of("4.0.0");
        assert!((3..=5).contains(&points.len()), "{} points", points.len());
        for point in &points {
            assert!(!point.icon.is_empty() && !point.title.is_empty() && !point.text.is_empty());
        }
    }

    #[test]
    fn the_news_of_version_four_two_are_four_complete_points() {
        let points = points_of("4.2.0");
        assert_eq!(points.len(), 4);
        for point in &points {
            assert!(!point.icon.is_empty() && !point.title.is_empty() && !point.text.is_empty());
        }
    }

    #[test]
    fn the_news_of_version_four_five_are_five_complete_points() {
        let points = points_of("4.5.0");
        assert_eq!(points.len(), 5);
        for point in &points {
            assert!(!point.icon.is_empty() && !point.title.is_empty() && !point.text.is_empty());
        }
    }

    #[test]
    fn the_news_of_version_four_four_are_five_complete_points() {
        let points = points_of("4.4.0");
        assert_eq!(points.len(), 5);
        for point in &points {
            assert!(!point.icon.is_empty() && !point.title.is_empty() && !point.text.is_empty());
        }
    }

    #[test]
    fn the_news_of_version_four_three_are_three_complete_points() {
        let points = points_of("4.3.0");
        assert_eq!(points.len(), 3);
        for point in &points {
            assert!(!point.icon.is_empty() && !point.title.is_empty() && !point.text.is_empty());
        }
    }

    #[test]
    fn the_news_of_the_text_in_images_are_complete() {
        let points = points_of(super::VERSION_OF_THE_TEXT_IN_IMAGES);
        assert_eq!(points.len(), 3);
        for point in &points {
            assert!(!point.icon.is_empty() && !point.title.is_empty() && !point.text.is_empty());
        }
    }

    #[test]
    fn a_first_installation_only_remembers_the_version() {
        assert_eq!(
            decide("", "2.4.0", false, true, true),
            Decision::RememberOnly
        );
    }

    #[test]
    fn an_existing_user_without_a_remembered_version_sees_the_news_once() {
        assert_eq!(decide("", "2.4.0", true, true, true), Decision::Show);
    }

    #[test]
    fn a_new_version_shows_the_news() {
        assert_eq!(decide("2.3.0", "2.4.0", true, true, true), Decision::Show);
    }

    #[test]
    fn the_same_version_shows_nothing_again() {
        assert_eq!(
            decide("2.4.0", "2.4.0", true, true, true),
            Decision::Nothing
        );
    }

    #[test]
    fn a_disabled_preference_remembers_the_version_without_showing() {
        assert_eq!(
            decide("2.3.0", "2.4.0", true, false, true),
            Decision::RememberOnly
        );
    }

    #[test]
    fn a_version_without_news_is_remembered_without_showing() {
        assert_eq!(
            decide("2.3.0", "2.3.1", true, true, false),
            Decision::RememberOnly
        );
    }

    #[test]
    fn only_the_major_and_minor_numbers_are_shown() {
        assert_eq!(short_version("2.4.0"), "2.4");
        assert_eq!(short_version("2.4"), "2.4");
        assert_eq!(short_version("3"), "3");
    }
}
