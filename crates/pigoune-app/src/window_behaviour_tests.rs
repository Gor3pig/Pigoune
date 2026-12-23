use std::cell::Cell;
use std::collections::HashMap;
use std::io::Write;
use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use adw::subclass::prelude::*;
use pigoune_core::{AssetId, AssetView, Tag, TagCommand};

use super::PigouneWindow;
use super::opening_tests::{Folder, Rig, library_with, pump, rig};
use crate::settings;
use crate::tag_editor::{PigouneTagEditor, SharedTag};

const ISOLATED_CACHE: &str = "XDG_CACHE_HOME";
const CHILD_FLAG: &str = "PIGOUNE_BEHAVIOUR_TESTS_CHILD";
const PROOF: &str = "BEHAVIOUR TEST RAN:";
const SHORT: Duration = Duration::from_millis(60);
const PICTURES: [&str; 3] = ["red-dot.png", "blue-photo.jpg", "navy-tile.bmp"];

fn ids(window: &PigouneWindow) -> Vec<AssetId> {
    let library = window.imp().library.borrow();
    library
        .as_ref()
        .expect("a library is open")
        .visible_assets_in(AssetView::All)
        .expect("assets are listed")
        .iter()
        .map(|asset| asset.id)
        .collect()
}

fn opened(folder: &Folder) -> Rig {
    let rig = rig();
    rig.window
        .show_library(library_with(folder, "Behaviour", "Alpha", &PICTURES));
    pump(SHORT);
    rig
}

fn count_relation_requests(window: &PigouneWindow) -> Rc<Cell<u32>> {
    let requests = Rc::new(Cell::new(0));
    let counted = requests.clone();
    window
        .imp()
        .asset_grid
        .connect_relations_provider(Rc::new(move |_| {
            counted.set(counted.get() + 1);
            HashMap::new()
        }));
    requests
}

fn choosing_images_never_reads_the_tags_of_the_whole_library_again() {
    let folder = Folder::new("relations");
    let rig = opened(&folder);
    let window = &rig.window;
    settings::store_string(window.settings(), settings::SORT_CRITERION, "tags");
    pump(SHORT);
    let requests = count_relation_requests(window);

    for id in ids(window) {
        window.imp().asset_grid.select_asset(id);
        pump(SHORT);
    }

    assert_eq!(requests.get(), 0, "a selection changes no tag");
}

fn removing_a_tag_puts_the_images_sorted_by_tag_back_in_order() {
    let folder = Folder::new("untag");
    let rig = opened(&folder);
    let window = &rig.window;
    settings::store_string(window.settings(), settings::SORT_CRITERION, "tags");
    let assets = ids(window);
    window.imp().asset_grid.select_assets(&assets[..1]);
    window.add_tags_to_selected(vec!["kept".to_owned()]);
    pump(SHORT);
    let tag = {
        let library = window.imp().library.borrow();
        library.as_ref().expect("open").tags().expect("tags")[0].id
    };
    let requests = count_relation_requests(window);

    window.remove_tag_from_selected(tag);

    assert!(requests.get() > 0, "the order follows the removal at once");
}

fn the_tag_editor_stays_short_whatever_the_number_of_tags() {
    let folder = Folder::new("many-tags");
    let mut library = library_with(&folder, "Many", "Alpha", &PICTURES[..1]);
    let asset = library.visible_assets().expect("assets")[0].id;
    let _rig = rig();
    let height_with = |tags: Vec<Tag>| {
        let editor = PigouneTagEditor::default();
        let shared = tags
            .iter()
            .cloned()
            .map(|tag| SharedTag {
                tag,
                carried_by: 1,
                out_of: 2,
            })
            .collect();
        editor.show_tags(shared, tags);
        editor.measure(gtk::Orientation::Vertical, 300).1
    };
    let none = height_with(Vec::new());
    let mut names = Vec::new();
    for number in 0..80 {
        names.push(TagCommand::Add {
            assets: vec![asset],
            name: format!("label-{number}"),
        });
    }
    library
        .apply_tag_command(&TagCommand::Batch(names))
        .expect("the tags are added");
    let tags = library.tags().expect("tags");
    assert_eq!(tags.len(), 80);

    let two = height_with(tags[..2].to_vec());
    let many = height_with(tags);

    assert!(none < 50, "an empty field stays one line high: {none}");
    assert!(two < 145, "a few tags keep their usual room: {two}");
    assert!(many <= 260, "the field scrolls instead of growing: {many}");
}

const BEHAVIOUR_TESTS: [(&str, fn()); 3] = [
    (
        "choosing_images_never_reads_the_tags_of_the_whole_library_again",
        choosing_images_never_reads_the_tags_of_the_whole_library_again,
    ),
    (
        "removing_a_tag_puts_the_images_sorted_by_tag_back_in_order",
        removing_a_tag_puts_the_images_sorted_by_tag_back_in_order,
    ),
    (
        "the_tag_editor_stays_short_whatever_the_number_of_tags",
        the_tag_editor_stays_short_whatever_the_number_of_tags,
    ),
];

#[test]
fn the_behaviour_tests_in_the_isolated_process() {
    if std::env::var_os(CHILD_FLAG).is_none() {
        return;
    }
    for (name, test) in BEHAVIOUR_TESTS {
        test();
        writeln!(std::io::stdout(), "{PROOF} {name}").expect("the proof is written");
    }
}

#[test]
fn the_behaviour_tests_all_run_with_an_isolated_cache() {
    let cache = Folder::new("behaviour-cache");
    let output = Command::new(std::env::current_exe().expect("the test binary is known"))
        .args([
            "--exact",
            "window::behaviour_tests::the_behaviour_tests_in_the_isolated_process",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(ISOLATED_CACHE, &cache.0)
        .env(CHILD_FLAG, "1")
        .output()
        .expect("the test binary starts again");
    let report = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.status.success(),
        "the behaviour tests failed:\n{report}"
    );
    for (name, _) in BEHAVIOUR_TESTS {
        assert!(
            report.contains(&format!("{PROOF} {name}")),
            "the behaviour test {name} did not run:\n{report}"
        );
    }
}
