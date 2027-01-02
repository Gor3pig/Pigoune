use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib, graphene, pango};

use crate::shown_path::ShownPath;

pub const COLLECTION_ICON: &str = "folder-symbolic";
pub const TAG_ICON: &str = "user-bookmarks-symbolic";

const WIDTH: i32 = 440;
const MOST_HEIGHT: i32 = 384;
const ROW_HEIGHT: i32 = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rank {
    Ahead,
    Listed,
    OnlyOnPurpose,
}

pub struct Choice<T> {
    pub path: ShownPath,
    pub icon: &'static str,
    pub rank: Rank,
    pub value: T,
}

type Find<T> = Box<dyn Fn(&str) -> Vec<Choice<T>>>;

pub struct Wording {
    pub title: String,
    pub placeholder: String,
    pub nothing_found: String,
}

struct Chooser<T> {
    dialog: adw::Dialog,
    search: gtk::SearchEntry,
    rows: gtk::ListBox,
    find: Find<T>,
    shown: RefCell<Vec<(Rank, T)>>,
    on_chosen: Box<dyn Fn(T)>,
}

pub fn present<T: Clone + 'static>(
    parent: &impl IsA<gtk::Widget>,
    wording: &Wording,
    find: impl Fn(&str) -> Vec<Choice<T>> + 'static,
    on_chosen: impl Fn(T) + 'static,
) {
    let search = gtk::SearchEntry::builder()
        .placeholder_text(&wording.placeholder)
        .build();
    let rows = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["navigation-sidebar"])
        .build();
    rows.set_placeholder(Some(
        &gtk::Label::builder()
            .label(&wording.nothing_found)
            .wrap(true)
            .justify(gtk::Justification::Center)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(6)
            .margin_end(6)
            .css_classes(["dim-label"])
            .build(),
    ));
    let chooser = Rc::new(Chooser {
        dialog: dialog_with(&wording.title, &search, &rows),
        search,
        rows,
        find: Box::new(find),
        shown: RefCell::new(Vec::new()),
        on_chosen: Box::new(on_chosen),
    });
    connect(&chooser);
    chooser.refresh();
    chooser.dialog.set_focus(Some(&chooser.search));
    chooser.dialog.present(Some(parent));
}

fn dialog_with(title: &str, search: &gtk::SearchEntry, rows: &gtk::ListBox) -> adw::Dialog {
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(MOST_HEIGHT)
        .child(rows)
        .build();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .margin_top(6)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    content.append(search);
    content.append(&scrolled);
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(&content));
    let dialog = adw::Dialog::builder()
        .title(title)
        .content_width(WIDTH)
        .child(&toolbar)
        .build();
    close_on_a_click_outside(&dialog, &toolbar);
    dialog
}

fn close_on_a_click_outside(dialog: &adw::Dialog, content: &adw::ToolbarView) {
    let click = gtk::GestureClick::new();
    let began_outside = Rc::new(Cell::new(false));
    click.connect_pressed(glib::clone!(
        #[weak]
        dialog,
        #[weak]
        content,
        #[strong]
        began_outside,
        move |click, _, x, y| {
            began_outside
                .set(is_in_the_window_of(click, &dialog) && is_outside(&content, &dialog, x, y));
        }
    ));
    click.connect_released(glib::clone!(
        #[weak]
        dialog,
        #[weak]
        content,
        move |_, _, x, y| {
            if began_outside.take() && is_outside(&content, &dialog, x, y) {
                dialog.close();
            }
        }
    ));
    dialog.add_controller(click);
}

fn is_in_the_window_of(click: &gtk::GestureClick, dialog: &adw::Dialog) -> bool {
    let clicked = click.current_event().and_then(|event| event.surface());
    let shown = dialog.native().and_then(|native| native.surface());
    clicked.is_none() || clicked == shown
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a point of a window fits in an f32"
)]
fn is_outside(content: &adw::ToolbarView, dialog: &adw::Dialog, x: f64, y: f64) -> bool {
    content
        .compute_bounds(dialog)
        .is_some_and(|bounds| !bounds.contains_point(&graphene::Point::new(x as f32, y as f32)))
}

fn connect<T: Clone + 'static>(chooser: &Rc<Chooser<T>>) {
    let weak = Rc::downgrade(chooser);
    chooser.search.connect_search_changed(glib::clone!(
        #[strong]
        weak,
        move |_| {
            if let Some(chooser) = weak.upgrade() {
                chooser.refresh();
            }
        }
    ));
    chooser.search.connect_activate(glib::clone!(
        #[strong]
        weak,
        move |_| {
            if let Some(chooser) = weak.upgrade() {
                chooser.refresh();
                chooser.choose_first();
            }
        }
    ));
    chooser.search.connect_stop_search(glib::clone!(
        #[strong]
        weak,
        move |_| {
            if let Some(chooser) = weak.upgrade() {
                chooser.dialog.close();
            }
        }
    ));
    chooser.rows.connect_row_activated(glib::clone!(
        #[strong]
        weak,
        move |_, row| {
            if let (Some(chooser), Ok(index)) = (weak.upgrade(), usize::try_from(row.index())) {
                chooser.choose(index);
            }
        }
    ));
    chooser.rows.set_header_func(glib::clone!(
        #[strong]
        weak,
        move |row, before| {
            let parted = before.is_some_and(|before| {
                weak.upgrade()
                    .is_some_and(|chooser| chooser.rank_of(before) != chooser.rank_of(row))
            });
            let line = parted.then(|| gtk::Separator::new(gtk::Orientation::Horizontal));
            row.set_header(line.as_ref());
        }
    ));
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key != gdk::Key::Down {
            return glib::Propagation::Proceed;
        }
        if let Some(chooser) = weak.upgrade() {
            chooser.refresh();
            chooser.focus_first();
        }
        glib::Propagation::Stop
    });
    chooser.search.add_controller(keys);
    let kept_while_open = RefCell::new(Some(Rc::clone(chooser)));
    chooser.dialog.connect_closed(move |_| {
        kept_while_open.borrow_mut().take();
    });
}

impl<T: Clone + 'static> Chooser<T> {
    fn refresh(&self) {
        while let Some(row) = self.rows.row_at_index(0) {
            self.rows.remove(&row);
        }
        let found = (self.find)(&self.search.text());
        let widgets: Vec<gtk::Widget> = found.iter().map(row_content).collect();
        self.shown.replace(
            found
                .into_iter()
                .map(|choice| (choice.rank, choice.value))
                .collect(),
        );
        for widget in &widgets {
            self.rows.append(widget);
        }
        self.rows.invalidate_headers();
    }

    fn rank_of(&self, row: &gtk::ListBoxRow) -> Option<Rank> {
        let index = usize::try_from(row.index()).ok()?;
        self.shown.borrow().get(index).map(|(rank, _)| *rank)
    }

    fn focus_first(&self) {
        if let Some(first) = self.rows.row_at_index(0) {
            first.grab_focus();
        }
    }

    fn choose_first(&self) {
        let rank = self.shown.borrow().first().map(|(rank, _)| *rank);
        if rank == Some(Rank::OnlyOnPurpose) {
            self.focus_first();
        } else {
            self.choose(0);
        }
    }

    fn choose(&self, index: usize) {
        let chosen = self
            .shown
            .borrow()
            .get(index)
            .map(|(_, value)| value.clone());
        let Some(chosen) = chosen else {
            return;
        };
        self.dialog.close();
        (self.on_chosen)(chosen);
    }
}

fn row_content<T>(choice: &Choice<T>) -> gtk::Widget {
    let texts = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .build();
    texts.append(&line(choice.path.name(), pango::EllipsizeMode::End));
    if let Some(parents) = choice.path.parents() {
        let parents = line(&parents, pango::EllipsizeMode::Middle);
        parents.set_css_classes(&["caption", "dim-label"]);
        texts.append(&parents);
    }
    let content = gtk::Box::builder()
        .spacing(12)
        .height_request(ROW_HEIGHT)
        .has_tooltip(true)
        .build();
    content.append(&gtk::Image::from_icon_name(choice.icon));
    content.append(&texts);
    let full_path = choice.path.full();
    content.connect_query_tooltip(move |_, _, _, _, tooltip| {
        let is_shortened = is_shortened(&texts);
        if is_shortened {
            tooltip.set_text(Some(&full_path));
        }
        is_shortened
    });
    content.upcast()
}

fn line(text: &str, shortened_at: pango::EllipsizeMode) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .ellipsize(shortened_at)
        .build()
}

fn is_shortened(texts: &gtk::Box) -> bool {
    std::iter::successors(texts.first_child(), gtk::Widget::next_sibling)
        .filter_map(|text| text.downcast::<gtk::Label>().ok())
        .any(|label| label.layout().is_ellipsized())
}
