use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use super::PigouneAssetGrid;
use super::view_tests::{asset_with_name, id, settle};
use crate::asset_object::PigouneAssetObject;
use crate::list_cell::{asset_behind, cells_in};
use crate::list_thumbnail::PigouneListThumbnail;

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

fn thumbnails_of(grid: &PigouneAssetGrid) -> Vec<PigouneListThumbnail> {
    cells(grid)
        .iter()
        .filter_map(|cell| cell.downcast_ref::<PigouneListThumbnail>().cloned())
        .collect()
}

fn thumbnail_column_width(grid: &PigouneAssetGrid) -> i32 {
    grid.list_view()
        .expect("the list")
        .columns()
        .item(0)
        .and_downcast::<gtk::ColumnViewColumn>()
        .expect("the thumbnail column")
        .fixed_width()
}

pub fn the_list_thumbnail_size_changes_the_pictures_the_column_and_the_rows() {
    let (window, grid, _assets) = grid_in_a_window(900);
    grid.set_view_mode("list");
    settle(400);
    let sides = |grid: &PigouneAssetGrid| -> Vec<i32> {
        let mut found: Vec<i32> = thumbnails_of(grid)
            .iter()
            .map(|thumbnail| thumbnail.picture().size_request().0)
            .collect();
        found.dedup();
        found
    };
    let row_height = |grid: &PigouneAssetGrid| -> i32 {
        let mut found = Vec::new();
        cells_in(grid.list_view().expect("the list").upcast_ref(), &mut found);
        crate::list_cell::row_of(&found[0])
            .expect("a row")
            .measure(gtk::Orientation::Vertical, -1)
            .0
    };
    assert_eq!(sides(&grid), vec![48], "medium is the default");
    let medium_row = row_height(&grid);
    let medium_column = thumbnail_column_width(&grid);

    grid.set_list_thumbnail_size("large".to_owned());
    settle(400);
    assert_eq!(sides(&grid), vec![64]);
    assert!(thumbnail_column_width(&grid) > medium_column);
    assert!(
        row_height(&grid) > medium_row,
        "taller rows for larger pictures: {} against {}",
        row_height(&grid),
        medium_row
    );

    grid.set_list_thumbnail_size("small".to_owned());
    settle(400);
    assert_eq!(sides(&grid), vec![32]);
    assert!(thumbnail_column_width(&grid) < medium_column);
    assert!(row_height(&grid) < medium_row);
    window.close();
}

pub fn the_enlarge_and_shrink_actions_step_the_list_size_and_leave_the_grid_alone() {
    let (window, grid, _assets) = grid_in_a_window(900);
    let tile_size = grid.tile_size();
    grid.set_list_thumbnail_size("medium".to_owned());
    grid.set_view_mode("list");
    settle(300);
    grid.enlarge_tiles();
    assert_eq!(grid.list_thumbnail_size(), "large");
    grid.enlarge_tiles();
    assert_eq!(grid.list_thumbnail_size(), "large", "no larger than large");
    grid.shrink_tiles();
    grid.shrink_tiles();
    grid.shrink_tiles();
    assert_eq!(grid.list_thumbnail_size(), "small", "no smaller than small");
    assert_eq!(grid.tile_size(), tile_size, "the grid zoom is untouched");
    grid.set_view_mode("grid");
    grid.enlarge_tiles();
    assert_ne!(
        grid.tile_size(),
        tile_size,
        "in the grid the zoom still works"
    );
    assert_eq!(grid.list_thumbnail_size(), "small");
    window.close();
}

pub fn a_list_built_after_the_size_was_chosen_starts_with_it() {
    let (window, grid, _assets) = grid_in_a_window(900);
    grid.set_list_thumbnail_size("large".to_owned());
    grid.set_view_mode("list");
    settle(400);
    assert_eq!(thumbnails_of(&grid)[0].picture().size_request().0, 64);
    assert_eq!(thumbnail_column_width(&grid), 88);
    window.close();
}

pub fn every_visible_row_watches_the_pointer_once() {
    let (window, grid, _assets) = grid_in_a_window(900);
    grid.set_view_mode("list");
    settle(600);
    let visible_rows = |grid: &PigouneAssetGrid| -> Vec<gtk::Widget> {
        let mut rows: Vec<gtk::Widget> = Vec::new();
        for cell in cells(grid) {
            if let Some(row) = crate::list_cell::row_of(&cell)
                && !rows.contains(&row)
            {
                rows.push(row);
            }
        }
        rows
    };
    let motion_controllers = |row: &gtk::Widget| -> usize {
        row.observe_controllers()
            .iter::<glib::Object>()
            .flatten()
            .filter(ObjectExt::is::<gtk::EventControllerMotion>)
            .count()
    };
    let rows = visible_rows(&grid);
    assert!(rows.len() >= 8);
    let before: Vec<usize> = rows.iter().map(motion_controllers).collect();
    for row in &rows {
        assert!(row.has_css_class("hover-watched"));
    }
    assert!(before.windows(2).all(|pair| pair[0] == pair[1]));

    let look = std::rc::Rc::new(crate::list_look::ListLook::default());
    for thumbnail in thumbnails_of(&grid) {
        crate::list_columns::animate_row_on_hover(thumbnail.upcast_ref(), &look);
        crate::list_columns::animate_row_on_hover(thumbnail.upcast_ref(), &look);
    }
    let after: Vec<usize> = rows.iter().map(motion_controllers).collect();
    assert_eq!(
        before, after,
        "watching a row again does not stack controllers"
    );
    window.close();
}

pub fn the_header_swaps_the_zoom_controls_for_the_size_menu_in_list_mode() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    let header = glib::Object::new::<crate::grid_header::PigouneGridHeader>();
    window.set_child(Some(&header));
    window.present();
    settle(200);
    assert!(header.shows_zoom_buttons() && header.shows_zoom_scale());
    assert!(!header.list_size_button().is_visible());

    header.set_listing(true);
    settle(100);
    assert!(!header.shows_zoom_buttons() && !header.shows_zoom_scale());
    assert!(header.list_size_button().is_visible());

    header.set_narrow(true);
    header.set_listing(false);
    settle(100);
    assert!(
        !header.shows_zoom_buttons(),
        "narrow still hides the buttons"
    );
    assert!(header.shows_zoom_scale());
    header.set_compact(true);
    assert!(!header.shows_zoom_scale(), "compact still hides the scale");
    assert!(!header.list_size_button().is_visible());
    window.close();
}
