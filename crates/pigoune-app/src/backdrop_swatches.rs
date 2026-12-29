use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gettextrs::gettext;
use gtk::prelude::*;
use gtk::{cairo, gdk};
use pigoune_core::annotations::{Background, Color};

const SWATCH_HEIGHT: i32 = 34;
const SPACING: i32 = 6;
const CHECK_SIDE: i32 = 7;
const LIGHT_CHECK: f64 = 1.0;
const DARK_CHECK: f64 = 0.82;

pub struct BackdropSwatches {
    row: gtk::Box,
    buttons: Vec<Swatch>,
    unlisted: gtk::ToggleButton,
    showing: Rc<Cell<bool>>,
}

struct Swatch {
    button: gtk::ToggleButton,
    area: gtk::DrawingArea,
    background: Rc<Cell<Background>>,
}

type Picked = Rc<dyn Fn(Background)>;

fn share(channel: u8) -> f64 {
    f64::from(channel) / f64::from(u8::MAX)
}

fn paint(context: &cairo::Context, background: Background, width: i32, height: i32) {
    let (exact_width, exact_height) = (f64::from(width), f64::from(height));
    match background {
        Background::Transparent | Background::Picture { .. } | Background::Blur => {
            paint_checks(context, width, height);
        }
        Background::Color { color } => {
            context.set_source_rgba(
                share(color.r),
                share(color.g),
                share(color.b),
                share(color.a),
            );
        }
        Background::Gradient { start, end } => {
            let reach = (exact_width + exact_height) / 4.0;
            let (middle_x, middle_y) = (exact_width / 2.0, exact_height / 2.0);
            let gradient = cairo::LinearGradient::new(
                middle_x - reach,
                middle_y - reach,
                middle_x + reach,
                middle_y + reach,
            );
            let stop = |offset: f64, color: Color| {
                gradient.add_color_stop_rgba(
                    offset,
                    share(color.r),
                    share(color.g),
                    share(color.b),
                    share(color.a),
                );
            };
            stop(0.0, start);
            stop(1.0, end);
            let _ = context.set_source(&gradient);
        }
    }
    if background != Background::Transparent {
        let _ = context.paint();
    }
}

fn paint_checks(context: &cairo::Context, width: i32, height: i32) {
    for row in 0..=height / CHECK_SIDE {
        for column in 0..=width / CHECK_SIDE {
            let tone = if (row + column) % 2 == 0 {
                LIGHT_CHECK
            } else {
                DARK_CHECK
            };
            context.set_source_rgb(tone, tone, tone);
            context.rectangle(
                f64::from(column * CHECK_SIDE),
                f64::from(row * CHECK_SIDE),
                f64::from(CHECK_SIDE),
                f64::from(CHECK_SIDE),
            );
            let _ = context.fill();
        }
    }
}

pub struct PictureSwatches {
    row: gtk::Box,
    unlisted: gtk::ToggleButton,
    buttons: RefCell<Vec<(Background, gtk::ToggleButton)>>,
    picked: Picked,
    showing: Rc<Cell<bool>>,
}

impl PictureSwatches {
    pub fn new(picked: &Picked) -> Self {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, SPACING);
        row.set_homogeneous(true);
        Self {
            row,
            unlisted: gtk::ToggleButton::new(),
            buttons: RefCell::default(),
            picked: picked.clone(),
            showing: Rc::new(Cell::new(false)),
        }
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.row
    }

    pub fn first(&self) -> Option<Background> {
        self.buttons
            .borrow()
            .first()
            .map(|(background, _)| *background)
    }

    pub fn show(&self, pictures: &[(Background, gdk::Texture)], current: Background) {
        self.showing.set(true);
        let is_offered = self
            .buttons
            .borrow()
            .iter()
            .map(|(background, _)| background)
            .eq(pictures.iter().map(|(background, _)| background));
        if !is_offered {
            self.offer(pictures);
        }
        let buttons = self.buttons.borrow();
        buttons
            .iter()
            .find(|(background, _)| *background == current)
            .map_or(&self.unlisted, |(_, button)| button)
            .set_active(true);
        self.row.set_visible(!buttons.is_empty());
        self.showing.set(false);
    }

    fn offer(&self, pictures: &[(Background, gdk::Texture)]) {
        for (_, button) in self.buttons.take() {
            self.row.remove(&button);
        }
        let buttons = pictures
            .iter()
            .enumerate()
            .map(|(index, (background, texture))| {
                let name =
                    gettext("Picture {number}").replace("{number}", &(index + 1).to_string());
                let button = self.button_of(*background, texture, &name);
                self.row.append(&button);
                (*background, button)
            })
            .collect();
        self.buttons.replace(buttons);
    }

    fn button_of(
        &self,
        background: Background,
        texture: &gdk::Texture,
        name: &str,
    ) -> gtk::ToggleButton {
        let picture = gtk::Picture::for_paintable(texture);
        picture.set_content_fit(gtk::ContentFit::Cover);
        picture.set_can_shrink(true);
        picture.set_height_request(SWATCH_HEIGHT);
        let button = swatch_button(picture.upcast_ref(), name);
        button.set_group(Some(&self.unlisted));
        let (picked, showing) = (self.picked.clone(), self.showing.clone());
        button.connect_toggled(move |button| {
            if button.is_active() && !showing.get() {
                picked(background);
            }
        });
        button
    }

    #[cfg(test)]
    pub fn buttons(&self) -> Vec<gtk::ToggleButton> {
        self.buttons
            .borrow()
            .iter()
            .map(|(_, button)| button.clone())
            .collect()
    }
}

fn swatch_button(content: &gtk::Widget, name: &str) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::new();
    button.set_child(Some(content));
    button.set_overflow(gtk::Overflow::Hidden);
    button.add_css_class("backdrop-swatch");
    button.set_tooltip_text(Some(name));
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

impl Swatch {
    fn new(name: &str) -> Self {
        let background = Rc::new(Cell::new(Background::Transparent));
        let area = gtk::DrawingArea::new();
        area.set_content_height(SWATCH_HEIGHT);
        let painted = background.clone();
        area.set_draw_func(move |_, context, width, height| {
            paint(context, painted.get(), width, height);
        });
        let button = swatch_button(area.upcast_ref(), name);
        Self {
            button,
            area,
            background,
        }
    }
}

impl BackdropSwatches {
    pub fn new(names: &[String], picked: &Picked) -> Self {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, SPACING);
        row.set_homogeneous(true);
        let unlisted = gtk::ToggleButton::new();
        let showing = Rc::new(Cell::new(false));
        let mut buttons = Vec::new();
        for name in names {
            let swatch = Swatch::new(name);
            swatch.button.set_group(Some(&unlisted));
            let (picked, showing) = (picked.clone(), showing.clone());
            let background = swatch.background.clone();
            swatch.button.connect_toggled(move |button| {
                if button.is_active() && !showing.get() {
                    picked(background.get());
                }
            });
            row.append(&swatch.button);
            buttons.push(swatch);
        }
        Self {
            row,
            buttons,
            unlisted,
            showing,
        }
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.row
    }

    pub fn offer(&self, backgrounds: &[Background]) {
        for (swatch, background) in self.buttons.iter().zip(backgrounds) {
            if swatch.background.replace(*background) != *background {
                swatch.area.queue_draw();
            }
        }
    }

    pub fn first(&self) -> Option<Background> {
        self.buttons.first().map(|swatch| swatch.background.get())
    }

    pub fn show(&self, background: Background) {
        self.showing.set(true);
        let button = self
            .buttons
            .iter()
            .find(|swatch| swatch.background.get() == background)
            .map_or(&self.unlisted, |swatch| &swatch.button);
        button.set_active(true);
        self.showing.set(false);
    }

    #[cfg(test)]
    pub fn buttons(&self) -> Vec<gtk::ToggleButton> {
        self.buttons
            .iter()
            .map(|swatch| swatch.button.clone())
            .collect()
    }
}
