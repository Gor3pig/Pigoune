use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use super::PigouneAssetGrid;
use super::view_tests::{asset_with_name, id, settle};
use crate::asset_object::PigouneAssetObject;
use crate::list_cell::{asset_behind, cells_in};

const ASSETS: u128 = 60;

fn grid_in_a_window(width: i32) -> (gtk::Window, PigouneAssetGrid, Vec<PigouneAssetObject>) {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.set_default_size(width, 600);
    let grid = PigouneAssetGrid::default();
    window.set_child(Some(&grid));
    let assets: Vec<PigouneAssetObject> = (1..=ASSETS)
        .map(|number| asset_with_name(number, &format!("asset-{number:03}")))
        .collect();
    grid.show_assets(&assets);
    window.present();
    (window, grid, assets)
}

fn cells(grid: &PigouneAssetGrid) -> Vec<gtk::Widget> {
    let mut found = Vec::new();
    cells_in(grid.list_view().expect("the list").upcast_ref(), &mut found);
    found
}

pub fn the_rows_follow_the_callbacks_whether_they_come_before_or_after_the_list() {
    let (window, grid, _assets) = grid_in_a_window(900);
    grid.set_view_mode("list");
    settle(300);
    let view = grid.list_view().expect("the list");
    let controllers = || view.observe_controllers().n_items();
    let before = controllers();

    let opened = Rc::new(RefCell::new(Vec::new()));
    grid.connect_preview_requested({
        let opened = opened.clone();
        move |position| opened.borrow_mut().push(position)
    });
    assert_eq!(controllers(), before + 1, "the space key");
    grid.connect_rename_requested(|| {});
    assert_eq!(controllers(), before + 2, "F2 and Escape");
    grid.connect_trash_requested(|| {});
    assert_eq!(controllers(), before + 3, "Delete");
    grid.connect_context_menu_requested(|| gio::Menu::new().upcast());
    assert_eq!(
        controllers(),
        before + 6,
        "right click, long press and the menu keys"
    );
    view.emit_by_name::<()>("activate", &[&2_u32]);
    assert_eq!(opened.borrow().as_slice(), &[Some(2)]);
    window.close();

    let (window, grid, _assets) = grid_in_a_window(900);
    let opened = Rc::new(RefCell::new(Vec::new()));
    grid.connect_preview_requested({
        let opened = opened.clone();
        move |position| opened.borrow_mut().push(position)
    });
    grid.connect_rename_requested(|| {});
    grid.connect_trash_requested(|| {});
    grid.connect_context_menu_requested(|| gio::Menu::new().upcast());
    grid.set_view_mode("list");
    settle(300);
    let view = grid.list_view().expect("the list");
    view.emit_by_name::<()>("activate", &[&4_u32]);
    assert_eq!(opened.borrow().as_slice(), &[Some(4)]);
    window.close();
}

pub fn every_cell_of_a_row_knows_its_asset_and_the_row_can_be_found() {
    let (window, grid, assets) = grid_in_a_window(900);
    let newest = assets[ASSETS as usize - 1].id();
    let bytes = glib::Bytes::from_owned(vec![255_u8; 32 * 32 * 4]);
    grid.thumbnails().remember(
        newest,
        gdk::MemoryTexture::new(32, 32, gdk::MemoryFormat::R8g8b8a8, &bytes, 128).upcast(),
    );
    grid.set_view_mode("list");
    settle(500);
    let found = cells(&grid);
    assert!(found.len() >= 20, "several rows with several cells each");
    let of_first_row: Vec<_> = found
        .iter()
        .filter(|cell| asset_behind(cell).is_some_and(|asset| asset.id() == newest))
        .collect();
    assert!(
        of_first_row.len() >= 5,
        "the thumbnail, the name, the facts and the star all belong to the newest asset"
    );
    for cell in &of_first_row {
        let row = crate::list_cell::row_of(cell).expect("a row around the cell");
        assert_eq!(row.css_name(), "row");
    }
    let bounds = grid
        .thumbnail_bounds(newest, &window)
        .expect("a visible row gives the start of the preview flight");
    assert!(bounds.width() > 0.0 && bounds.width() <= 48.0);
    assert!(
        grid.thumbnail_bounds(id(1), &window).is_none(),
        "a row that is not on screen gives none"
    );
    window.close();
}

pub fn dragging_any_cell_of_a_row_carries_that_row_or_the_whole_selection() {
    let (window, grid, assets) = grid_in_a_window(900);
    grid.set_view_mode("list");
    settle(500);
    grid.select_assets(&[id(59), id(58)]);
    let drag_sources = |widget: &gtk::Widget| -> Vec<gtk::DragSource> {
        widget
            .observe_controllers()
            .iter::<glib::Object>()
            .flatten()
            .filter_map(|controller| controller.downcast::<gtk::DragSource>().ok())
            .collect()
    };
    let draggable: Vec<gtk::Widget> = cells(&grid)
        .into_iter()
        .filter(|cell| !drag_sources(cell).is_empty())
        .collect();
    let grabbed = assets[ASSETS as usize - 1].id();
    let draggable_of_the_row = draggable
        .iter()
        .filter(|cell| asset_behind(cell).is_some_and(|asset| asset.id() == grabbed))
        .count();
    assert_eq!(
        draggable_of_the_row, 6,
        "the thumbnail, the name and the four facts can be dragged, the star cannot"
    );
    let cell = draggable
        .iter()
        .find(|cell| asset_behind(cell).is_some_and(|asset| asset.id() == grabbed))
        .expect("a draggable cell of the newest row");
    let source = drag_sources(cell).remove(0);
    let provider =
        source.emit_by_name::<Option<gdk::ContentProvider>>("prepare", &[&1.0_f64, &1.0_f64]);
    assert!(provider.is_some(), "a drag offers the asset");
    assert_eq!(
        super::view_tests::selected_ids(&grid),
        vec![grabbed],
        "grabbing a row outside the selection selects just that row"
    );

    grid.select_assets(&[id(59), id(58), grabbed]);
    let _ = source.emit_by_name::<Option<gdk::ContentProvider>>("prepare", &[&1.0_f64, &1.0_f64]);
    assert_eq!(
        super::view_tests::selected_ids(&grid).len(),
        3,
        "grabbing a selected row keeps the whole selection"
    );
    window.close();
}

pub fn a_long_name_gets_a_tooltip_and_a_short_one_does_not() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.set_default_size(420, 600);
    let grid = PigouneAssetGrid::default();
    window.set_child(Some(&grid));
    let long = "a-name-so-long-that-it-cannot-fit-in-the-name-column-of-the-list-at-all-".repeat(3);
    let assets = vec![asset_with_name(1, &long), asset_with_name(2, "short")];
    grid.show_assets(&assets);
    window.present();
    grid.set_view_mode("list");
    settle(600);

    let labels: Vec<gtk::Label> = cells(&grid)
        .iter()
        .filter_map(|cell| adw::prelude::BinExt::child(cell.downcast_ref::<adw::Bin>()?))
        .filter_map(|child| child.downcast::<gtk::Label>().ok())
        .collect();
    let tooltip_for = |text: &str| {
        let label = labels
            .iter()
            .find(|label| label.label() == text)
            .unwrap_or_else(|| panic!("a label showing {text}"));
        let tooltip = glib::Object::new::<gtk::Tooltip>();
        label.emit_by_name::<bool>("query-tooltip", &[&0_i32, &0_i32, &false, &tooltip])
    };
    assert!(tooltip_for(&long), "a truncated name shows its full text");
    assert!(!tooltip_for("short"), "a name that fits has no tooltip");
    window.close();
}
