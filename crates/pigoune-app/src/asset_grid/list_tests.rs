use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use super::PigouneAssetGrid;
use super::view_tests::{asset_with_dates, asset_with_name, id, settle};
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

pub fn the_cells_of_the_list_are_freed_when_another_view_is_shown() {
    let (window, grid, _assets) = grid_in_a_window(900);
    grid.set_view_mode("list");
    settle(400);
    let left_behind: Vec<glib::WeakRef<gtk::Widget>> =
        cells(&grid).iter().map(ObjectExt::downgrade).collect();
    assert!(left_behind.len() >= 8);

    grid.set_view_mode("grid");
    settle(400);

    let still_alive = left_behind
        .iter()
        .filter(|cell| cell.upgrade().is_some())
        .count();
    assert_eq!(still_alive, 0, "out of {} cells", left_behind.len());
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

pub fn the_wheel_with_ctrl_steps_the_list_size_and_leaves_the_others_alone() {
    let (window, grid, _assets) = grid_in_a_window(900);
    let (tile_size, mosaic_size) = (grid.tile_size(), grid.mosaic_size());
    grid.set_list_thumbnail_size("small".to_owned());
    grid.set_view_mode("list");
    settle(300);
    grid.resize_by_scrolling(-1.0, gdk::ScrollUnit::Wheel);
    assert_eq!(grid.list_thumbnail_size(), "medium");
    grid.resize_by_scrolling(-3.0, gdk::ScrollUnit::Wheel);
    assert_eq!(grid.list_thumbnail_size(), "large", "no larger than large");
    grid.resize_by_scrolling(30.0, gdk::ScrollUnit::Surface);
    assert_eq!(grid.list_thumbnail_size(), "large", "a small gesture");
    grid.resize_by_scrolling(1.0, gdk::ScrollUnit::Wheel);
    assert_eq!(grid.list_thumbnail_size(), "medium");
    assert_eq!(grid.tile_size(), tile_size);
    assert_eq!(grid.mosaic_size(), mosaic_size);
    grid.set_view_mode("grid");
    grid.resize_by_scrolling(-1.0, gdk::ScrollUnit::Wheel);
    assert_eq!(grid.tile_size(), tile_size + 16, "the grid keeps its steps");
    assert_eq!(grid.list_thumbnail_size(), "medium");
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

pub fn the_header_hides_the_zoom_controls_in_list_mode() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    let header = glib::Object::new::<crate::grid_header::PigouneGridHeader>();
    window.set_child(Some(&header));
    window.present();
    settle(200);
    assert!(header.shows_zoom_buttons() && header.shows_zoom_scale());

    header.set_listing(true);
    settle(100);
    assert!(!header.shows_zoom_buttons() && !header.shows_zoom_scale());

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
    window.close();
}

fn find_widget(root: &gtk::Widget, matches: &dyn Fn(&gtk::Widget) -> bool) -> Option<gtk::Widget> {
    if matches(root) {
        return Some(root.clone());
    }
    let mut child = root.first_child();
    while let Some(current) = child {
        if let Some(found) = find_widget(&current, matches) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

fn visible_column_ids(grid: &PigouneAssetGrid) -> Vec<String> {
    grid.list_view()
        .expect("the list")
        .columns()
        .iter::<gtk::ColumnViewColumn>()
        .flatten()
        .filter(gtk::ColumnViewColumn::is_visible)
        .filter_map(|column| column.id().map(|id| id.to_string()))
        .collect()
}

pub fn a_stored_layout_is_applied_when_the_list_is_built_and_when_it_changes() {
    let (window, grid, _assets) = grid_in_a_window(900);
    let mut layout = crate::list_layout::defaults();
    layout[2].visible = false;
    layout[3].width = 150;
    grid.set_list_layout(layout);
    grid.set_view_mode("list");
    settle(300);
    assert_eq!(
        visible_column_ids(&grid),
        [
            "thumbnail",
            "name",
            "dimensions",
            "size",
            "added",
            "favorite"
        ]
    );
    let dimensions = grid
        .list_view()
        .expect("the list")
        .columns()
        .item(3)
        .and_downcast::<gtk::ColumnViewColumn>()
        .expect("column");
    assert_eq!(dimensions.fixed_width(), 150);

    grid.set_list_layout(crate::list_layout::defaults());
    assert_eq!(visible_column_ids(&grid).len(), 7);
    assert_eq!(dimensions.fixed_width(), 110);
    window.close();
}

pub fn the_header_menu_actions_hide_columns_reset_them_and_report_once_settled() {
    let (window, grid, _assets) = grid_in_a_window(900);
    grid.set_view_mode("list");
    settle(300);
    let reports = Rc::new(RefCell::new(Vec::new()));
    grid.connect_list_layout_changed({
        let reports = reports.clone();
        move |layout| reports.borrow_mut().push(layout.to_vec())
    });
    let view = grid.list_view().expect("the list");
    let activate = |action: &str| {
        view.activate_action(&format!("columns.{action}"), None)
            .expect("the column action exists");
    };
    activate("show-name");
    assert!(
        visible_column_ids(&grid).contains(&"name".to_owned()),
        "the name stays"
    );

    activate("show-size");
    activate("show-type");
    settle(900);
    assert_eq!(
        reports.borrow().len(),
        1,
        "two quick changes make one report"
    );
    let reported = reports.borrow()[0].clone();
    assert_eq!(
        reported.iter().filter(|column| !column.visible).count(),
        6,
        "type and size, plus the dates, tags and collections that start hidden"
    );
    assert_eq!(
        visible_column_ids(&grid),
        ["thumbnail", "name", "dimensions", "added", "favorite"]
    );

    activate("show-size");
    settle(900);
    assert_eq!(reports.borrow().len(), 2);
    assert!(visible_column_ids(&grid).contains(&"size".to_owned()));

    let name = view
        .columns()
        .item(1)
        .and_downcast::<gtk::ColumnViewColumn>()
        .expect("name");
    name.set_fixed_width(300);
    name.set_fixed_width(310);
    settle(900);
    assert_eq!(reports.borrow().len(), 3, "resizing reports too, once");
    assert_eq!(
        reports.borrow()[2]
            .iter()
            .find(|column| column.id == "name")
            .map(|column| column.width),
        Some(310)
    );

    activate("reset");
    settle(900);
    assert_eq!(visible_column_ids(&grid).len(), 7);
    assert_eq!(name.fixed_width(), 220);
    let last = reports.borrow().last().cloned().expect("a report");
    assert!(
        crate::list_layout::to_stored(&last).is_empty(),
        "back to defaults"
    );
    window.close();
}

pub fn a_right_click_is_recognised_on_the_header_and_not_on_the_rows() {
    let (window, grid, _assets) = grid_in_a_window(900);
    grid.set_view_mode("list");
    settle(500);
    let view = grid.list_view().expect("the list");
    let header = find_widget(view.upcast_ref(), &|widget| widget.css_name() == "header")
        .expect("the header of the list");
    let inside = header
        .compute_point(&view, &gtk::graphene::Point::new(20.0, 5.0))
        .expect("a point in the header");
    assert!(crate::list_columns_menu::is_on_header(
        &view,
        f64::from(inside.x()),
        f64::from(inside.y())
    ));
    let below = f64::from(inside.y()) + f64::from(header.height()) + 80.0;
    assert!(!crate::list_columns_menu::is_on_header(
        &view,
        f64::from(inside.x()),
        below
    ));
    window.close();
}

fn pills_of(grid: &PigouneAssetGrid) -> Vec<crate::list_pills::PigouneListPills> {
    cells(grid)
        .iter()
        .filter_map(|cell| {
            find_widget(cell, &|widget| {
                widget.is::<crate::list_pills::PigouneListPills>()
            })
        })
        .filter_map(|widget| {
            widget
                .downcast::<crate::list_pills::PigouneListPills>()
                .ok()
        })
        .collect()
}

fn label_texts(grid: &PigouneAssetGrid) -> Vec<String> {
    cells(grid)
        .iter()
        .filter_map(|cell| adw::prelude::BinExt::child(cell.downcast_ref::<adw::Bin>()?))
        .filter_map(|child| child.downcast::<gtk::Label>().ok())
        .map(|label| label.label().to_string())
        .collect()
}

type Asked = Rc<RefCell<Vec<usize>>>;

fn answer_with(grid: &PigouneAssetGrid, prefix: &'static str) -> Asked {
    let asked: Asked = Rc::default();
    grid.connect_relations_provider(Rc::new({
        let asked = asked.clone();
        move |ids: &[pigoune_core::AssetId]| {
            asked.borrow_mut().push(ids.len());
            ids.iter()
                .map(|id| {
                    (
                        *id,
                        pigoune_core::AssetRelations {
                            tags: vec![vec![
                                format!("{prefix}-tag"),
                                format!("{id}")[30..].to_owned(),
                            ]],
                            collections: vec![format!("{prefix}-collection")],
                        },
                    )
                })
                .collect()
        }
    }));
    asked
}

pub fn the_tags_and_collections_columns_cost_nothing_while_hidden() {
    let (window, grid, _assets) = grid_in_a_window(900);
    let asked = answer_with(&grid, "first");
    grid.set_view_mode("list");
    settle(600);
    assert!(asked.borrow().is_empty(), "hidden columns ask nothing");
    assert!(
        visible_column_ids(&grid)
            .iter()
            .all(|id| id != "tags" && id != "collections")
    );
    window.close();
}

pub fn showing_the_tags_column_asks_in_batches_and_fills_the_cells() {
    let (window, grid, assets) = grid_in_a_window(900);
    let asked = answer_with(&grid, "first");
    grid.set_view_mode("list");
    settle(300);
    let mut layout = crate::list_layout::defaults();
    layout[8].visible = true;
    grid.set_list_layout(layout);
    settle(700);
    let calls = asked.borrow().clone();
    assert!(!calls.is_empty(), "showing the column asks");
    assert!(calls.iter().all(|count| *count <= 200 && *count > 0));
    let labels: Vec<String> = pills_of(&grid)
        .iter()
        .flat_map(crate::list_pills::PigouneListPills::labels)
        .collect();
    assert!(
        labels
            .iter()
            .any(|text| text.starts_with("first-tag \u{203a} ")),
        "the tag path is shown with its separator: {labels:?}"
    );
    assert!(
        assets.iter().filter(|asset| asset.has_relations()).count() >= 8,
        "the visible assets know their relations"
    );
    let total: usize = calls.iter().sum();
    settle(500);
    assert_eq!(
        asked.borrow().iter().sum::<usize>(),
        total,
        "nothing is asked twice"
    );
    window.close();
}

pub fn a_refresh_forgets_the_relations_and_asks_again_for_the_rows_on_screen() {
    let (window, grid, _assets) = grid_in_a_window(900);
    let _asked = answer_with(&grid, "first");
    grid.set_view_mode("list");
    let mut layout = crate::list_layout::defaults();
    layout[9].visible = true;
    grid.set_list_layout(layout);
    settle(700);
    assert!(label_texts(&grid).contains(&"first-collection".to_owned()));
    let after = answer_with(&grid, "second");
    grid.refresh_relations();
    settle(700);
    let texts = label_texts(&grid);
    assert!(texts.contains(&"second-collection".to_owned()), "{texts:?}");
    assert!(!texts.contains(&"first-collection".to_owned()));
    assert!(!after.borrow().is_empty());
    window.close();
}

pub fn the_footer_exists_only_in_the_list_and_counts_the_shown_and_selected_assets() {
    let (window, grid, _assets) = grid_in_a_window(900);
    settle(300);
    assert_eq!(grid.footer_text(), None);
    grid.set_view_mode("list");
    settle(300);
    let text = grid.footer_text().expect("a footer in list mode");
    assert!(text.starts_with("60 assets ("), "{text}");
    assert!(!text.contains("selected"), "{text}");
    grid.selection()
        .expect("selection")
        .select_range(0, 3, true);
    settle(300);
    let text = grid.footer_text().expect("a footer");
    assert!(text.contains(" · 3 selected ("), "{text}");
    grid.set_view_mode("grid");
    settle(200);
    assert_eq!(grid.footer_text(), None);
    window.close();
}

pub fn the_footer_follows_the_assets_that_come_and_go() {
    let (window, grid, assets) = grid_in_a_window(900);
    grid.set_view_mode("list");
    settle(300);
    grid.show_assets(&[]);
    settle(300);
    assert_eq!(grid.footer_text(), None);
    grid.show_assets(&assets);
    settle(300);
    assert!(grid.footer_text().expect("back").starts_with("60 assets ("));
    window.close();
}

pub fn every_column_title_can_take_the_keyboard_focus() {
    let (window, grid, _assets) = grid_in_a_window(900);
    grid.set_view_mode("list");
    settle(300);
    let view = grid.list_view().expect("the list");
    let header = find_widget(view.upcast_ref(), &|widget| widget.css_name() == "header")
        .expect("the header of the list");
    let mut titles = 0;
    let mut child = header.first_child();
    while let Some(title) = child {
        assert!(title.is_focusable(), "{}", title.type_().name());
        titles += 1;
        child = title.next_sibling();
    }
    assert_eq!(titles, 11);
    window.close();
}

pub fn the_footer_can_be_turned_off_and_back_on() {
    let (window, grid, _assets) = grid_in_a_window(900);
    grid.set_view_mode("list");
    settle(300);
    assert!(grid.footer_text().is_some());
    grid.set_show_list_footer(false);
    settle(200);
    assert_eq!(grid.footer_text(), None);
    grid.selection()
        .expect("selection")
        .select_range(0, 1, true);
    settle(300);
    assert_eq!(grid.footer_text(), None);
    grid.set_show_list_footer(true);
    settle(200);
    assert!(grid.footer_text().expect("back").contains("selected"));
    window.close();
}

const CREATED_MS: i64 = 1_700_000_000_000;
const MODIFIED_MS: i64 = 1_650_000_000_000;

pub fn the_file_date_columns_start_hidden_show_days_and_leave_unknown_dates_empty() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.set_default_size(1100, 600);
    let grid = PigouneAssetGrid::default();
    window.set_child(Some(&grid));
    let dated = asset_with_dates(1, "dated", Some(CREATED_MS), Some(MODIFIED_MS));
    let undated = asset_with_name(2, "undated");
    grid.show_assets(&[dated, undated]);
    window.present();
    grid.set_view_mode("list");
    settle(300);
    let shown = visible_column_ids(&grid);
    assert!(!shown.contains(&"created".to_owned()));
    assert!(!shown.contains(&"modified".to_owned()));

    let mut layout = crate::list_layout::defaults();
    for column in &mut layout {
        if column.id == "created" || column.id == "modified" {
            column.visible = true;
        }
    }
    grid.set_list_layout(layout);
    settle(300);
    let texts = label_texts(&grid);
    let created = crate::asset_facts::list_date_text(CREATED_MS);
    let modified = crate::asset_facts::list_date_text(MODIFIED_MS);
    assert!(texts.contains(&created), "{texts:?}");
    assert!(texts.contains(&modified), "{texts:?}");
    assert_ne!(created, modified);
    assert!(!created.contains(':'), "a day, not a time: {created}");
    assert_eq!(
        texts
            .iter()
            .filter(|text| text.as_str() == "\u{2014}")
            .count(),
        2,
        "the asset without dates shows two empty cells: {texts:?}"
    );
    for id in ["created", "modified"] {
        let column = grid
            .list_view()
            .expect("the list")
            .columns()
            .iter::<gtk::ColumnViewColumn>()
            .flatten()
            .find(|column| column.id().as_deref() == Some(id))
            .expect("column");
        assert!(column.sorter().is_some(), "{id} is a sort key");
    }
    window.close();
}

pub fn every_column_but_the_thumbnail_can_be_sorted_from_its_header() {
    let (window, grid, _assets) = grid_in_a_window(900);
    grid.set_view_mode("list");
    settle(300);
    for column in grid
        .list_view()
        .expect("the list")
        .columns()
        .iter::<gtk::ColumnViewColumn>()
        .flatten()
    {
        let id = column.id().expect("id");
        assert_eq!(column.sorter().is_some(), id != "thumbnail", "{id}");
    }
    window.close();
}

pub fn sorting_by_tags_loads_the_tags_of_every_asset_and_orders_the_rows_by_them() {
    let (window, grid, assets) = grid_in_a_window(900);
    let asked = answer_with(&grid, "first");
    grid.set_view_mode("list");
    settle(300);
    assert!(
        asked.borrow().is_empty(),
        "nothing is asked before the sort"
    );
    grid.set_sort_criterion("tags".to_owned());
    settle(500);
    let total: usize = asked.borrow().iter().sum();
    assert_eq!(
        total,
        assets.len(),
        "every asset, not only the visible ones"
    );
    let selection = grid.selection().expect("selection");
    let texts: Vec<String> = (0..selection.n_items())
        .filter_map(|position| {
            selection
                .item(position)
                .and_downcast::<PigouneAssetObject>()
        })
        .map(|asset| asset.tags_text())
        .collect();
    let mut expected = texts.clone();
    expected.sort();
    assert_eq!(texts, expected, "the rows follow the tags, ascending");
    grid.set_sort_reversed(true);
    settle(300);
    let first = selection
        .item(0)
        .and_downcast::<PigouneAssetObject>()
        .expect("first row")
        .tags_text();
    assert_eq!(&first, expected.last().expect("a last text"));
    window.close();
}

pub fn sorting_by_favorite_puts_the_favorites_first_and_follows_a_new_favorite() {
    let (window, grid, assets) = grid_in_a_window(900);
    grid.set_view_mode("list");
    settle(300);
    assets[10].set_favorite(true);
    grid.set_sort_criterion("favorite".to_owned());
    settle(300);
    let selection = grid.selection().expect("selection");
    let first = |selection: &gtk::MultiSelection| {
        selection
            .item(0)
            .and_downcast::<PigouneAssetObject>()
            .expect("first row")
    };
    assert_eq!(first(&selection), assets[10]);
    assets[20].set_favorite(true);
    grid.resort_after_favorites_changed();
    settle(300);
    let top: Vec<PigouneAssetObject> = (0..2)
        .filter_map(|position| {
            selection
                .item(position)
                .and_downcast::<PigouneAssetObject>()
        })
        .collect();
    assert!(top.contains(&assets[10]) && top.contains(&assets[20]));
    window.close();
}

fn answer_with_three_tags(grid: &PigouneAssetGrid) {
    grid.connect_relations_provider(Rc::new(|ids: &[pigoune_core::AssetId]| {
        ids.iter()
            .map(|id| {
                (
                    *id,
                    pigoune_core::AssetRelations {
                        tags: vec![
                            vec!["aa".to_owned()],
                            vec!["bb".to_owned()],
                            vec!["cc".to_owned()],
                        ],
                        collections: Vec::new(),
                    },
                )
            })
            .collect()
    }));
}

pub fn tags_are_pills_that_fit_the_column_and_end_with_a_count_when_they_do_not() {
    let (window, grid, _assets) = grid_in_a_window(1100);
    answer_with_three_tags(&grid);
    grid.set_view_mode("list");
    settle(300);
    let mut layout = crate::list_layout::defaults();
    layout[8].visible = true;
    layout[8].width = 400;
    grid.set_list_layout(layout.clone());
    settle(700);
    let wide = pills_of(&grid);
    assert!(!wide.is_empty(), "the tags column shows pills");
    assert_eq!(
        wide[0].shown_count(380),
        3,
        "all three fit in a wide column"
    );
    assert!(
        wide[0].tooltip_text().is_none(),
        "nothing hidden, no tooltip"
    );
    layout[8].width = 40;
    grid.set_list_layout(layout);
    settle(700);
    let mut narrow = pills_of(&grid);
    for _ in 0..30 {
        if narrow
            .first()
            .is_some_and(|pills| pills.tooltip_text().is_some())
        {
            break;
        }
        settle(100);
        narrow = pills_of(&grid);
    }
    let first = &narrow[0];
    assert!(first.shown_count(40) < 3, "fewer pills in a narrow column");
    let overflow = first
        .first_child()
        .and_downcast::<gtk::Label>()
        .expect("count");
    assert!(overflow.label().starts_with('+'), "{}", overflow.label());
    assert_eq!(first.tooltip_text().as_deref(), Some("aa, bb, cc"));
    window.close();
}

pub fn the_row_density_marks_the_list_and_a_list_built_later_starts_with_it() {
    let (window, grid, _assets) = grid_in_a_window(900);
    grid.set_list_density("comfortable".to_owned());
    grid.set_view_mode("list");
    settle(400);
    let list = grid.list_view().expect("the list");
    assert!(list.has_css_class("density-comfortable"));
    assert!(!list.has_css_class("density-compact"));
    grid.set_list_density("compact".to_owned());
    assert!(list.has_css_class("density-compact"));
    assert!(!list.has_css_class("density-comfortable"));
    grid.set_list_density("standard".to_owned());
    assert!(!list.has_css_class("density-compact") && !list.has_css_class("density-comfortable"));
    window.close();
}
