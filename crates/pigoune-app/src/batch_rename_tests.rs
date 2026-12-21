use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::ObjectSubclassIsExt;
use pigoune_core::{RenameRule, Side};

use crate::asset_grid::view_tests::settle;
use crate::batch_rename_dialog::PigouneBatchRenameDialog;

fn names() -> Vec<String> {
    ["Logo A", "logo b", "Banner", "Icon 1"]
        .iter()
        .map(|name| (*name).to_owned())
        .collect()
}

fn open(applied: &Rc<RefCell<Vec<RenameRule>>>) -> (gtk::Window, PigouneBatchRenameDialog) {
    open_with(names(), applied)
}

fn open_with(
    names: Vec<String>,
    applied: &Rc<RefCell<Vec<RenameRule>>>,
) -> (gtk::Window, PigouneBatchRenameDialog) {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.set_default_size(800, 700);
    window.present();
    let sink = Rc::clone(applied);
    let dialog = PigouneBatchRenameDialog::new(names, move |rule| sink.borrow_mut().push(rule));
    dialog.present(Some(&window));
    settle(300);
    (window, dialog)
}

fn preview_texts(dialog: &PigouneBatchRenameDialog) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut child = dialog.imp().preview_list.first_child();
    while let Some(row) = child {
        let mut labels = Vec::new();
        collect_labels(&row, &mut labels);
        rows.push(labels);
        child = row.next_sibling();
    }
    rows
}

fn collect_labels(widget: &gtk::Widget, found: &mut Vec<String>) {
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        found.push(label.label().to_string());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        collect_labels(&current, found);
        child = current.next_sibling();
    }
}

pub fn the_dialog_opens_on_replace_with_nothing_to_apply() {
    let applied = Rc::new(RefCell::new(Vec::new()));
    let (window, dialog) = open(&applied);
    let imp = dialog.imp();
    assert_eq!(
        dialog.rule(),
        RenameRule::Replace {
            find: String::new(),
            with: String::new(),
            match_case: false
        }
    );
    assert!(!imp.confirm_button.is_sensitive());
    assert_eq!(imp.status_label.label(), "No asset would be renamed.");
    assert_eq!(preview_texts(&dialog).len(), 4);
    assert_eq!(preview_texts(&dialog)[0], vec!["Logo A", "Logo A"]);
    dialog.close();
    window.close();
}

pub fn typing_in_the_replace_fields_shows_the_new_names_and_enables_the_button() {
    let applied = Rc::new(RefCell::new(Vec::new()));
    let (window, dialog) = open(&applied);
    let imp = dialog.imp();
    imp.find_row.set_text("logo");
    imp.replacement_row.set_text("Brand");
    settle(100);
    assert_eq!(
        dialog.rule(),
        RenameRule::Replace {
            find: "logo".to_owned(),
            with: "Brand".to_owned(),
            match_case: false
        }
    );
    assert_eq!(imp.status_label.label(), "2 assets will be renamed.");
    assert!(imp.confirm_button.is_sensitive());
    let rows = preview_texts(&dialog);
    assert_eq!(rows[0], vec!["Logo A", "Brand A"]);
    assert_eq!(rows[1], vec!["logo b", "Brand b"]);
    assert_eq!(rows[2], vec!["Banner", "Banner"]);

    imp.match_case_row.set_active(true);
    settle(100);
    assert_eq!(imp.status_label.label(), "1 asset will be renamed.");
    assert_eq!(preview_texts(&dialog)[0], vec!["Logo A", "Logo A"]);
    dialog.close();
    window.close();
}

pub fn the_add_and_number_modes_build_their_rules() {
    let applied = Rc::new(RefCell::new(Vec::new()));
    let (window, dialog) = open(&applied);
    let imp = dialog.imp();
    imp.mode_toggles.set_active_name(Some("add"));
    imp.added_text_row.set_text("2026 - ");
    imp.side_toggles.set_active_name(Some("before"));
    settle(100);
    assert_eq!(
        dialog.rule(),
        RenameRule::Add {
            text: "2026 - ".to_owned(),
            side: Side::Before
        }
    );
    assert_eq!(preview_texts(&dialog)[2], vec!["Banner", "2026 - Banner"]);

    imp.mode_toggles.set_active_name(Some("number"));
    imp.base_row.set_text("Holiday");
    imp.start_row.set_value(8.0);
    imp.digits_row.set_value(3.0);
    settle(100);
    assert_eq!(
        dialog.rule(),
        RenameRule::Number {
            base: "Holiday".to_owned(),
            start: 8,
            digits: 3,
            separator: " ".to_owned(),
            side: Side::After,
            keep_names: false
        }
    );
    let rows = preview_texts(&dialog);
    assert_eq!(rows[0], vec!["Logo A", "Holiday 008"]);
    assert_eq!(rows[3], vec!["Icon 1", "Holiday 011"]);
    assert_eq!(imp.status_label.label(), "4 assets will be renamed.");

    imp.number_side_toggles.set_active_name(Some("before"));
    settle(100);
    assert_eq!(rows_first(&dialog), vec!["Logo A", "008 Holiday"]);
    imp.number_side_toggles.set_active_name(Some("after"));
    settle(100);
    assert_eq!(rows_first(&dialog), vec!["Logo A", "Holiday 008"]);

    assert!(imp.base_row.is_sensitive());
    imp.keep_names_row.set_active(true);
    settle(100);
    assert!(!imp.base_row.is_sensitive());
    assert_eq!(rows_first(&dialog), vec!["Logo A", "Logo A 008"]);
    imp.number_side_toggles.set_active_name(Some("before"));
    settle(100);
    assert_eq!(rows_first(&dialog), vec!["Logo A", "008 Logo A"]);
    imp.keep_names_row.set_active(false);
    imp.number_side_toggles.set_active_name(Some("after"));
    settle(100);
    assert!(imp.base_row.is_sensitive());
    assert_eq!(rows_first(&dialog), vec!["Logo A", "Holiday 008"]);
    dialog.close();
    window.close();
}

fn rows_first(dialog: &PigouneBatchRenameDialog) -> Vec<String> {
    preview_texts(dialog).remove(0)
}

pub fn a_name_that_would_be_empty_blocks_the_button_and_says_so() {
    let applied = Rc::new(RefCell::new(Vec::new()));
    let (window, dialog) = open(&applied);
    let imp = dialog.imp();
    imp.find_row.set_text("Banner");
    settle(100);
    assert_eq!(imp.status_label.label(), "1 name would be empty.");
    assert!(imp.status_label.has_css_class("error"));
    assert!(!imp.confirm_button.is_sensitive());
    assert_eq!(preview_texts(&dialog)[2], vec!["Banner", "(empty name)"]);
    dialog.close();
    window.close();
}

pub fn the_button_hands_the_rule_over_once_and_closes_the_dialog() {
    let applied = Rc::new(RefCell::new(Vec::new()));
    let (window, dialog) = open(&applied);
    let imp = dialog.imp();
    imp.find_row.set_text("Icon");
    imp.replacement_row.set_text("Symbol");
    settle(100);
    imp.confirm_button.emit_clicked();
    settle(300);
    assert_eq!(
        *applied.borrow(),
        vec![RenameRule::Replace {
            find: "Icon".to_owned(),
            with: "Symbol".to_owned(),
            match_case: false
        }]
    );
    window.close();
}

pub fn a_long_selection_previews_only_the_first_rows_and_says_how_many_are_left() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.present();
    let many: Vec<String> = (0..350).map(|number| format!("asset {number}")).collect();
    let dialog = PigouneBatchRenameDialog::new(many, |_| {});
    dialog.present(Some(&window));
    settle(300);
    let rows = preview_texts(&dialog);
    assert_eq!(rows.len(), 201);
    assert_eq!(rows[200], vec!["And 150 more assets"]);
    dialog.close();
    window.close();
}

pub fn one_empty_name_blocks_the_button_even_when_other_names_would_change() {
    let applied = Rc::new(RefCell::new(Vec::new()));
    let (window, dialog) = open_with(
        vec!["n".to_owned(), "Banner".to_owned(), "Icon".to_owned()],
        &applied,
    );
    let imp = dialog.imp();
    imp.find_row.set_text("n");
    settle(100);
    assert_eq!(imp.status_label.label(), "1 name would be empty.");
    assert!(!imp.confirm_button.is_sensitive());
    imp.confirm_button.emit_clicked();
    settle(100);
    assert!(applied.borrow().is_empty(), "nothing is handed over");
    imp.find_row.set_text("ne");
    settle(100);
    assert!(imp.confirm_button.is_sensitive());
    dialog.close();
    window.close();
}
