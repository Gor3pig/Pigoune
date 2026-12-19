use std::path::PathBuf;

use adw::subclass::prelude::*;
use gtk::glib;
use gtk::prelude::*;
use pigoune_core::{Asset, AssetFormat, AssetId};

use super::PigouneAssetGrid;
use crate::asset_object::{AssetEntry, PigouneAssetObject};

const ASSETS: u128 = 60;

fn id(number: u128) -> AssetId {
    AssetId::parse(&format!("00000000-0000-7000-8000-{number:012}")).expect("valid id")
}

fn object(number: u128) -> PigouneAssetObject {
    PigouneAssetObject::new(AssetEntry {
        asset: Asset {
            id: id(number),
            display_name: format!("asset-{number:03}"),
            original_file_name: "logo.png".to_owned(),
            stored_path: PathBuf::from("logo.png"),
            format: AssetFormat::Png,
            dimensions: None,
            byte_size: 10,
            content_hash: format!("hash-{number}"),
            is_animated: false,
            embedded_sizes: Vec::new(),
            added_at_unix_ms: i64::try_from(number).expect("small"),
            trashed_at_unix_ms: None,
            is_favorite: false,
            note: String::new(),
            source_url: String::new(),
            license: String::new(),
            author: String::new(),
            colors: Vec::new(),
        },
        file: None,
        thumbnail_file: PathBuf::from("thumbnail.png"),
        annotation: None,
    })
}

fn settle(duration_ms: u64) {
    let start = std::time::Instant::now();
    let context = glib::MainContext::default();
    while start.elapsed() < std::time::Duration::from_millis(duration_ms) {
        context.iteration(false);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn selected_ids(grid: &PigouneAssetGrid) -> Vec<AssetId> {
    let mut ids: Vec<AssetId> = grid
        .selected_assets()
        .iter()
        .map(PigouneAssetObject::id)
        .collect();
    ids.sort_by_key(ToString::to_string);
    ids
}

pub fn the_list_is_built_only_when_asked_for_and_shares_the_grid_model() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.set_default_size(900, 600);
    let grid = PigouneAssetGrid::default();
    window.set_child(Some(&grid));
    let assets: Vec<PigouneAssetObject> = (1..=ASSETS).map(object).collect();
    grid.show_assets(&assets);
    grid.select_assets(&[id(3), id(7), id(40)]);
    window.present();
    settle(300);

    assert!(!grid.is_listing());
    assert!(
        grid.imp().list.get().is_none(),
        "no list is built while the grid is shown"
    );

    grid.set_view_mode("list");
    settle(300);
    let list = grid.imp().list.get().expect("the list was built");
    assert!(grid.is_listing());
    assert_eq!(list.column_view().columns().n_items(), 2);
    assert_eq!(
        list.column_view().model().expect("list model"),
        grid.selection()
            .expect("grid selection")
            .upcast::<gtk::SelectionModel>(),
        "the list shows the very model of the grid"
    );
    assert_eq!(selected_ids(&grid), vec![id(3), id(7), id(40)]);

    grid.set_view_mode("grid");
    settle(300);
    assert!(!grid.is_listing());
    assert!(
        grid.imp()
            .list
            .get()
            .expect("kept")
            .column_view()
            .model()
            .is_none(),
        "the hidden list holds no model and so no row"
    );
    assert_eq!(selected_ids(&grid), vec![id(3), id(7), id(40)]);

    grid.set_view_mode("list");
    settle(300);
    grid.select_asset(id(12));
    grid.set_view_mode("grid");
    assert_eq!(selected_ids(&grid), vec![id(12)]);

    grid.set_view_mode("something else");
    assert!(!grid.is_listing(), "an unknown mode shows the grid");
    window.close();
}
