use adw::subclass::prelude::ObjectSubclassIsExt;
use gtk::prelude::*;

use super::PigouneAssetGrid;
use super::view_tests::{id, object, selected_ids, settle};
use crate::asset_object::PigouneAssetObject;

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

    let before: Vec<u32> = panel
        .view
        .tiles()
        .iter()
        .map(crate::mosaic_view::MosaicTile::position)
        .collect();
    let bar = panel.scrolled_window.vadjustment();
    bar.set_value(bar.upper() - bar.page_size());
    wait_until(|| panel.view.tiles().iter().any(|tile| tile.position() == 299));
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
