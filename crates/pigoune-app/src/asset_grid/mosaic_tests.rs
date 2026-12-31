use adw::subclass::prelude::ObjectSubclassIsExt;
use gtk::prelude::*;
use gtk::{gdk, glib};

use super::PigouneAssetGrid;
use super::view_tests::{id, object, selected_ids, settle};
use crate::asset_object::PigouneAssetObject;
use crate::mosaic_view::LAYOUTS;

const ASSETS: u128 = 300;

fn wait_until(condition: impl Fn() -> bool) {
    for _ in 0..100 {
        if condition() {
            return;
        }
        settle(50);
    }
}

fn show_mosaic(grid: &PigouneAssetGrid) {
    grid.set_view_mode("mosaic");
    wait_until(|| {
        grid.mosaic_view()
            .is_some_and(|view| !view.tiles().is_empty())
    });
}

fn shown_grid() -> (gtk::Window, PigouneAssetGrid) {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.set_default_size(900, 400);
    let grid = PigouneAssetGrid::default();
    window.set_child(Some(&grid));
    let assets: Vec<PigouneAssetObject> = (1..=ASSETS).map(object).collect();
    grid.show_assets(&assets);
    window.present();
    settle(300);
    (window, grid)
}

pub fn the_mosaic_is_built_only_when_asked_for_and_shares_the_grid_model() {
    let (window, grid) = shown_grid();
    assert!(grid.imp().mosaic.get().is_none());
    grid.select_assets(&[id(ASSETS), id(ASSETS - 4)]);

    show_mosaic(&grid);
    let panel = grid.imp().mosaic.get().expect("the mosaic was built");
    assert!(grid.is_mosaic());
    assert!(!grid.is_listing());
    assert_eq!(
        panel.view.selection().expect("model"),
        grid.selection().expect("grid selection")
    );
    assert_eq!(selected_ids(&grid), vec![id(ASSETS - 4), id(ASSETS)]);

    let tiles = panel.view.tiles();
    assert!(!tiles.is_empty());
    assert!(
        u128::try_from(tiles.len()).expect("small") < ASSETS,
        "only the tiles near the window exist, not one per asset"
    );
    let selected_tiles: Vec<u32> = tiles
        .iter()
        .filter(|tile| tile.has_css_class("selected"))
        .map(crate::mosaic_view::MosaicTile::position)
        .collect();
    assert_eq!(selected_tiles.len(), 2);

    grid.set_view_mode("grid");
    settle(200);
    assert!(!grid.is_mosaic());
    assert!(panel.view.selection().is_none());
    assert!(panel.view.tiles().is_empty());
    assert_eq!(selected_ids(&grid), vec![id(ASSETS - 4), id(ASSETS)]);

    grid.set_view_mode("list");
    settle(200);
    show_mosaic(&grid);
    assert!(grid.is_mosaic());
    assert!(!panel.view.tiles().is_empty());
    window.close();
}

pub fn the_mosaic_rows_fill_the_width_and_scrolling_brings_other_tiles() {
    let (window, grid) = shown_grid();
    show_mosaic(&grid);
    let panel = grid.imp().mosaic.get().expect("the mosaic was built");
    let layout = panel.view.layout();
    assert!(layout.rows.len() > 2);
    let first = &layout.rows[0];
    let gaps = crate::mosaic_view::GAP * (i32::try_from(first.widths.len()).expect("small") - 1);
    assert_eq!(first.widths.iter().sum::<i32>() + gaps, layout.width);

    let shows = |position: u32| {
        let tiles = panel.view.tiles();
        tiles.iter().any(|tile| tile.position() == position)
    };
    let bar = panel.scrolled_window.vadjustment();
    wait_until(|| bar.page_size() > 0.0 && bar.upper() > bar.page_size());
    wait_until(|| shows(0) && !shows(299));
    let before: Vec<u32> = panel
        .view
        .tiles()
        .iter()
        .map(crate::mosaic_view::MosaicTile::position)
        .collect();
    wait_until(|| {
        bar.set_value(bar.upper() - bar.page_size());
        shows(299)
    });
    let after: Vec<u32> = panel
        .view
        .tiles()
        .iter()
        .map(crate::mosaic_view::MosaicTile::position)
        .collect();
    assert!(after.iter().max() > before.iter().max());
    assert!(after.contains(&299));
    assert!(!after.contains(&0));
    window.close();
}

pub fn a_tile_waiting_for_its_drag_stays_when_an_image_arrives() {
    let (window, grid) = shown_grid();
    show_mosaic(&grid);
    let view = grid.mosaic_view().expect("built");
    wait_until(|| view.tiles().len() > 3);
    let tiles = view.tiles();
    let tile = tiles.iter().find(|tile| tile.position() == 2);
    let tile = tile.expect("near the top").clone();
    let grabbed = tile.thumbnail().asset().expect("an image").id();
    let hidden = std::rc::Rc::new(std::cell::Cell::new(0));
    tile.connect_unmap(glib::clone!(
        #[strong]
        hidden,
        move |_| hidden.set(hidden.get() + 1)
    ));
    let with_an_arrival: Vec<PigouneAssetObject> = std::iter::once(ASSETS + 1)
        .chain(1..=ASSETS)
        .map(object)
        .collect();
    let places_shown = || -> Vec<bool> {
        let tiles = view.tiles();
        (0..3)
            .map(|place| tiles.iter().any(|tile| tile.position() == place))
            .collect()
    };

    view.keep_tile_of(Some(tile.thumbnail().upcast_ref()));
    grid.show_assets(&with_an_arrival);
    wait_until(|| places_shown() == [true; 3]);
    assert_eq!(hidden.get(), 0, "the gesture goes on");
    assert!(view.tiles().contains(&tile));
    assert_eq!(
        tile.thumbnail().asset().map(|asset| asset.id()),
        Some(grabbed)
    );

    let without: Vec<PigouneAssetObject> = with_an_arrival
        .into_iter()
        .filter(|asset| asset.id() != grabbed)
        .collect();
    grid.show_assets(&without);
    wait_until(|| hidden.get() == 1);
    assert_eq!(hidden.get(), 1, "an image that left takes its tile away");
    window.close();
}

pub fn a_click_selects_and_the_keys_move_the_cursor() {
    let (window, grid) = shown_grid();
    show_mosaic(&grid);
    let view = grid.mosaic_view().expect("built");
    view.grab_focus();
    settle(100);
    let key = |key: gtk::gdk::Key, modifiers: gtk::gdk::ModifierType| {
        view.activate_key_for_tests(key, modifiers);
        settle(50);
    };
    key(gtk::gdk::Key::Right, gtk::gdk::ModifierType::empty());
    key(gtk::gdk::Key::Right, gtk::gdk::ModifierType::empty());
    let at = |position: u32| view.asset_at(position).expect("an asset").id();
    assert_eq!(selected_ids(&grid), vec![at(2)]);
    key(gtk::gdk::Key::Right, gtk::gdk::ModifierType::SHIFT_MASK);
    key(gtk::gdk::Key::Right, gtk::gdk::ModifierType::SHIFT_MASK);
    assert_eq!(selected_ids(&grid).len(), 3);
    key(gtk::gdk::Key::Down, gtk::gdk::ModifierType::empty());
    assert_eq!(selected_ids(&grid).len(), 1);
    assert!(view.cursor().expect("a cursor") > 4);
    key(gtk::gdk::Key::End, gtk::gdk::ModifierType::empty());
    assert_eq!(
        selected_ids(&grid),
        vec![at(u32::try_from(ASSETS).expect("small") - 1)]
    );
    key(gtk::gdk::Key::Home, gtk::gdk::ModifierType::empty());
    assert_eq!(selected_ids(&grid), vec![at(0)]);
    key(gtk::gdk::Key::Left, gtk::gdk::ModifierType::empty());
    assert_eq!(selected_ids(&grid), vec![at(0)]);
    window.close();
}

pub fn the_three_sizes_set_the_row_height_and_the_zoom_actions_step_them() {
    let (window, grid) = shown_grid();
    show_mosaic(&grid);
    let view = grid.mosaic_view().expect("built");
    grid.set_mosaic_size("medium".to_owned());
    assert_eq!(view.row_height(), 112);
    grid.set_mosaic_size("large".to_owned());
    wait_until(|| view.layout().rows[0].height > 140);
    let large = view.layout().rows[0].height;
    assert!((140..=215).contains(&large), "{large}");
    grid.set_mosaic_size("small".to_owned());
    wait_until(|| view.layout().rows[0].height < 85);
    let small = view.layout().rows[0].height;
    assert!((50..=80).contains(&small), "{small}");

    let tiles_before = grid.tile_size();
    let list_before = grid.list_thumbnail_size();
    grid.enlarge_tiles();
    assert_eq!(grid.mosaic_size(), "medium");
    grid.enlarge_tiles();
    grid.enlarge_tiles();
    assert_eq!(grid.mosaic_size(), "large");
    grid.shrink_tiles();
    assert_eq!(grid.mosaic_size(), "medium");
    assert_eq!(
        grid.tile_size(),
        tiles_before,
        "the grid size is left alone"
    );
    assert_eq!(grid.list_thumbnail_size(), list_before);
    window.close();
}

pub fn the_wheel_with_ctrl_steps_the_mosaic_rows_and_leaves_the_others_alone() {
    let (window, grid) = shown_grid();
    show_mosaic(&grid);
    let (tile_size, list_size) = (grid.tile_size(), grid.list_thumbnail_size());
    grid.set_mosaic_size("medium".to_owned());
    grid.resize_by_scrolling(-1.0, gdk::ScrollUnit::Wheel);
    assert_eq!(grid.mosaic_size(), "large");
    grid.resize_by_scrolling(2.0, gdk::ScrollUnit::Wheel);
    assert_eq!(grid.mosaic_size(), "small");
    grid.resize_by_scrolling(1.0, gdk::ScrollUnit::Wheel);
    assert_eq!(grid.mosaic_size(), "small", "no smaller than small");
    assert_eq!(grid.tile_size(), tile_size);
    assert_eq!(grid.list_thumbnail_size(), list_size);
    window.close();
}

pub fn a_mosaic_built_after_the_size_was_chosen_starts_with_it() {
    let (window, grid) = shown_grid();
    grid.set_mosaic_size("large".to_owned());
    show_mosaic(&grid);
    assert_eq!(grid.mosaic_view().expect("built").row_height(), 176);
    window.close();
}

pub fn the_lasso_chooses_what_it_covers() {
    the_lasso_selects_the_tiles_it_touches_and_ctrl_keeps_the_others();
    a_lasso_made_smaller_gives_back_what_it_leaves();
    a_lasso_never_moves_to_other_images_when_the_list_changes();
}

fn the_lasso_selects_the_tiles_it_touches_and_ctrl_keeps_the_others() {
    let (window, grid) = shown_grid();
    show_mosaic(&grid);
    let view = grid.mosaic_view().expect("built");
    let layout = view.layout();
    let second = layout.rows[1].clone();
    view.lasso_for_tests((0, 0, 5, second.top + 2), false);
    assert_eq!(selected_ids(&grid).len(), 2);
    view.lasso_for_tests((0, second.top + 2, 5, second.top + 4), false);
    assert_eq!(
        selected_ids(&grid).len(),
        1,
        "a new lasso replaces the selection"
    );
    view.lasso_for_tests((0, 0, 5, 5), true);
    assert_eq!(
        selected_ids(&grid).len(),
        2,
        "with Ctrl the selection is kept"
    );
    window.close();
}

fn a_lasso_made_smaller_gives_back_what_it_leaves() {
    let (window, grid) = shown_grid();
    show_mosaic(&grid);
    let view = grid.mosaic_view().expect("built");
    let rows = view.layout().rows.clone();
    let small = (0, rows[1].top + 2, 5, rows[1].top + 4);
    let wide = (0, 0, 5, rows[1].top + 4);
    let last = grid.visible_assets().pop().expect("an image").id();
    grid.select_asset(last);
    view.start_lasso_for_tests(small, true);
    let first_choice = selected_ids(&grid);
    assert_eq!(first_choice.len(), 2);
    view.stretch_lasso_for_tests(wide);
    assert_eq!(selected_ids(&grid).len(), 3);
    view.stretch_lasso_for_tests(small);
    assert_eq!(selected_ids(&grid), first_choice);
    window.close();
}

fn a_lasso_never_moves_to_other_images_when_the_list_changes() {
    let (window, grid) = shown_grid();
    show_mosaic(&grid);
    let view = grid.mosaic_view().expect("built");
    let rows = view.layout().rows.clone();
    let shown = grid.visible_assets();
    let last = shown.last().expect("an image").id();
    grid.select_asset(last);
    view.start_lasso_for_tests((0, rows[1].top + 2, 5, rows[1].top + 4), true);
    let chosen = selected_ids(&grid);
    let gone = shown[0].id();
    assert!(!chosen.contains(&gone));
    grid.remove_assets(&[gone]);
    settle(100);
    view.stretch_lasso_for_tests((0, rows[1].top + 2, 5, rows[1].top + 4));
    assert!(selected_ids(&grid).contains(&last));
    window.close();
}

pub fn the_header_hides_the_zoom_controls_in_mosaic_mode() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    let header = glib::Object::new::<crate::grid_header::PigouneGridHeader>();
    window.set_child(Some(&header));
    window.present();
    settle(200);
    assert!(header.shows_zoom_buttons() && header.shows_zoom_scale());
    header.set_mosaic(true);
    settle(100);
    assert!(!header.shows_zoom_buttons() && !header.shows_zoom_scale());
    header.set_mosaic(false);
    settle(100);
    assert!(header.shows_zoom_buttons() && header.shows_zoom_scale());
    window.close();
}

pub fn the_spacing_setting_changes_the_gap_between_the_thumbnails_at_once() {
    let (window, grid) = shown_grid();
    show_mosaic(&grid);
    let panel = grid.imp().mosaic.get().expect("the mosaic was built");
    for (choice, gap) in [("tight", 2), ("spacious", 10), ("normal", 4)] {
        grid.set_mosaic_spacing(choice.to_owned());
        settle(200);
        let layout = panel.view.layout();
        assert_eq!(layout.gap, gap, "{choice}");
        let first = &layout.rows[0];
        let gaps = gap * (i32::try_from(first.widths.len()).expect("small") - 1);
        assert_eq!(first.widths.iter().sum::<i32>() + gaps, layout.width);
        wait_until(|| !panel.view.tiles().is_empty());
    }
    window.close();
}

pub fn removing_scattered_assets_leaves_a_mosaic_that_matches_what_is_left() {
    let (window, grid) = shown_grid();
    show_mosaic(&grid);
    let leaving: Vec<_> = (1..=ASSETS / 2).map(|number| id(number * 2)).collect();

    let before = LAYOUTS.get();
    grid.remove_assets(&leaving);
    settle(200);
    assert_eq!(LAYOUTS.get() - before, 1, "laid out once for all of them");

    let view = grid.mosaic_view().expect("the mosaic is shown");
    let laid_out: usize = view.layout().rows.iter().map(|row| row.widths.len()).sum();
    assert_eq!(laid_out, usize::try_from(ASSETS / 2).expect("small"));
    for tile in view.tiles() {
        let shown = tile.thumbnail().asset().expect("the tile shows an asset");
        assert!(!leaving.contains(&shown.id()), "a removed asset is gone");
    }
    window.close();
}

pub fn a_range_still_starts_from_the_same_image_once_the_order_has_changed() {
    let (window, grid) = shown_grid();
    show_mosaic(&grid);
    let view = grid.mosaic_view().expect("the mosaic is shown");
    let marked = |position: Option<u32>| position.and_then(|place| view.asset_at(place));
    view.move_cursor(3);
    view.set_anchor(Some(3));
    let chosen = marked(view.anchor()).expect("an image").id();

    grid.set_sort_reversed(!grid.sort_reversed());
    settle(100);

    assert_ne!(view.anchor(), Some(3), "the image has moved");
    for place in [view.anchor(), view.cursor()] {
        assert_eq!(marked(place).expect("an image").id(), chosen);
    }

    let place = view.cursor().expect("a cursor");
    grid.remove_assets(&[chosen]);
    settle(100);
    assert_eq!(view.cursor(), Some(place.min(view.count() - 1)));
    window.close();
}
