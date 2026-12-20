use std::path::PathBuf;

use adw::subclass::prelude::*;
use gtk::glib;
use gtk::prelude::*;
use pigoune_core::{Asset, AssetFormat, AssetId};

use super::PigouneAssetGrid;
use crate::asset_object::{AssetEntry, PigouneAssetObject};

const ASSETS: u128 = 60;

pub fn id(number: u128) -> AssetId {
    AssetId::parse(&format!("00000000-0000-7000-8000-{number:012}")).expect("valid id")
}

pub fn object(number: u128) -> PigouneAssetObject {
    asset_with_name(number, &format!("asset-{number:03}"))
}

pub fn asset_with_name(number: u128, name: &str) -> PigouneAssetObject {
    asset_with_dates(number, name, None, None)
}

pub fn asset_with_dates(
    number: u128,
    name: &str,
    created: Option<i64>,
    modified: Option<i64>,
) -> PigouneAssetObject {
    PigouneAssetObject::new(AssetEntry {
        asset: Asset {
            id: id(number),
            display_name: name.to_owned(),
            original_file_name: "logo.png".to_owned(),
            stored_path: PathBuf::from("logo.png"),
            format: AssetFormat::Png,
            dimensions: None,
            byte_size: 10,
            content_hash: format!("hash-{number}"),
            is_animated: false,
            embedded_sizes: Vec::new(),
            added_at_unix_ms: i64::try_from(number).expect("small"),
            file_created_at_unix_ms: created,
            file_modified_at_unix_ms: modified,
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

pub fn settle(duration_ms: u64) {
    let start = std::time::Instant::now();
    let context = glib::MainContext::default();
    while start.elapsed() < std::time::Duration::from_millis(duration_ms) {
        context.iteration(false);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

pub fn selected_ids(grid: &PigouneAssetGrid) -> Vec<AssetId> {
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
    assert_eq!(list.column_view().columns().n_items(), 11);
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

fn descendants(widget: &gtk::Widget, found: &mut Vec<gtk::Widget>) {
    let mut child = widget.first_child();
    while let Some(current) = child {
        found.push(current.clone());
        descendants(&current, found);
        child = current.next_sibling();
    }
}

fn sorted_column(grid: &PigouneAssetGrid) -> Option<(String, gtk::SortType, u32)> {
    let sorter = grid
        .imp()
        .list
        .get()?
        .column_view()
        .sorter()
        .and_downcast::<gtk::ColumnViewSorter>()?;
    let column = sorter.primary_sort_column()?;
    Some((
        column.id()?.to_string(),
        sorter.primary_sort_order(),
        sorter.n_sort_columns(),
    ))
}

fn column_with_id(grid: &PigouneAssetGrid, id: &str) -> gtk::ColumnViewColumn {
    grid.imp()
        .list
        .get()
        .expect("the list")
        .column_view()
        .columns()
        .iter::<gtk::ColumnViewColumn>()
        .flatten()
        .find(|column| column.id().as_deref() == Some(id))
        .expect("the column")
}

pub fn the_headers_and_the_sort_settings_follow_each_other() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.set_default_size(900, 600);
    let grid = PigouneAssetGrid::default();
    window.set_child(Some(&grid));
    let assets: Vec<PigouneAssetObject> = (1..=ASSETS).map(object).collect();
    grid.show_assets(&assets);
    window.present();
    grid.set_view_mode("list");
    settle(300);

    assert_eq!(
        sorted_column(&grid),
        Some(("added".to_owned(), gtk::SortType::Descending, 1)),
        "the list starts on the sort of the grid"
    );

    grid.set_sort_criterion("size".to_owned());
    assert_eq!(
        sorted_column(&grid),
        Some(("size".to_owned(), gtk::SortType::Descending, 1))
    );
    grid.set_sort_reversed(true);
    assert_eq!(
        sorted_column(&grid),
        Some(("size".to_owned(), gtk::SortType::Ascending, 1))
    );

    let column_view = grid
        .imp()
        .list
        .get()
        .expect("the list")
        .column_view()
        .clone();
    column_view.sort_by_column(
        Some(&column_with_id(&grid, "name")),
        gtk::SortType::Descending,
    );
    assert_eq!(grid.sort_criterion(), "name");
    assert!(grid.sort_reversed(), "name shown descending is reversed");
    column_view.sort_by_column(
        Some(&column_with_id(&grid, "dimensions")),
        gtk::SortType::Descending,
    );
    assert_eq!(grid.sort_criterion(), "dimensions");
    assert!(
        !grid.sort_reversed(),
        "dimensions shown largest first is the natural order"
    );
    assert_eq!(
        sorted_column(&grid),
        Some(("dimensions".to_owned(), gtk::SortType::Descending, 1))
    );

    let first_row_name = |grid: &PigouneAssetGrid| {
        grid.selection()
            .expect("selection")
            .item(0)
            .and_downcast::<PigouneAssetObject>()
            .expect("first asset")
            .asset()
            .display_name
            .clone()
    };
    column_view.sort_by_column(
        Some(&column_with_id(&grid, "name")),
        gtk::SortType::Ascending,
    );
    assert_eq!(first_row_name(&grid), "asset-001");
    column_view.sort_by_column(
        Some(&column_with_id(&grid, "name")),
        gtk::SortType::Descending,
    );
    assert_eq!(first_row_name(&grid), "asset-060");
    window.close();
}

pub fn a_click_on_a_star_reports_the_row_and_changes_nothing_else() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.set_default_size(900, 600);
    let grid = PigouneAssetGrid::default();
    window.set_child(Some(&grid));
    let assets: Vec<PigouneAssetObject> = (1..=ASSETS).map(object).collect();
    grid.show_assets(&assets);
    grid.select_assets(&[id(5)]);
    let toggled = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    grid.connect_favorite_toggled({
        let toggled = toggled.clone();
        move |asset| toggled.borrow_mut().push(asset.id())
    });
    window.present();
    grid.set_view_mode("list");
    settle(500);

    let mut found = Vec::new();
    descendants(grid.upcast_ref(), &mut found);
    let stars: Vec<gtk::Button> = found
        .iter()
        .filter_map(|widget| widget.downcast_ref::<gtk::Button>().cloned())
        .filter(|button| button.icon_name().as_deref() == Some("non-starred-symbolic"))
        .collect();
    assert!(stars.len() > 3, "the visible rows have a star each");
    stars[0].emit_clicked();
    assert_eq!(toggled.borrow().as_slice(), &[id(ASSETS)]);
    assert_eq!(selected_ids(&grid), vec![id(5)]);

    assets[ASSETS as usize - 1].set_favorite(true);
    settle(100);
    let mut found = Vec::new();
    descendants(grid.upcast_ref(), &mut found);
    assert!(
        found
            .iter()
            .filter_map(|widget| widget.downcast_ref::<gtk::Button>())
            .any(|button| button.icon_name().as_deref() == Some("starred-symbolic")),
        "a favorite shows a filled star"
    );
    window.close();
}
