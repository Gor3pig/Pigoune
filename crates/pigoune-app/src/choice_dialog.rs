use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib};

const WIDTH: i32 = 340;
const MOST_HEIGHT: i32 = 360;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rank {
    Ahead,
    Listed,
    OnlyOnPurpose,
}

pub struct Choice<T> {
    pub label: String,
    pub icon: Option<&'static str>,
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
    adw::Dialog::builder()
        .title(title)
        .content_width(WIDTH)
        .child(&toolbar)
        .build()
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
    let label = gtk::Label::builder()
        .label(&choice.label)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .build();
    let Some(icon) = choice.icon else {
        return label.upcast();
    };
    let content = gtk::Box::builder().spacing(12).build();
    content.append(&gtk::Image::from_icon_name(icon));
    content.append(&label);
    content.upcast()
}
