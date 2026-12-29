use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;
use pigoune_core::annotations::{
    Background, Color, Dressing, LARGEST_CORNERS, LARGEST_MARGIN, MATCHED_GRADIENTS,
    STRONGEST_SHADOW,
};

use crate::backdrop_swatches::BackdropSwatches;
use crate::gesture_slider::{self, GestureSlider, SliderEvent};

const MATCHED: &str = "matched";
const COLOR: &str = "color";
const INSET: i32 = 12;
const SPACING: i32 = 8;

const fn plain(r: u8, g: u8, b: u8) -> Background {
    Background::Color {
        color: Color { r, g, b, a: 255 },
    }
}

pub const COLORS: [Background; 6] = [
    plain(0xff, 0xff, 0xff),
    plain(0xde, 0xdd, 0xda),
    plain(0x35, 0x84, 0xe4),
    plain(0xcf, 0xe0, 0xf7),
    plain(0x24, 0x1f, 0x31),
    Background::Transparent,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackdropChange {
    Background(Background),
    Margin(u32),
    Corners(u32),
    Shadow(u32),
}

impl BackdropChange {
    #[must_use]
    pub fn applied_to(self, dressing: &Dressing) -> Dressing {
        let mut changed = dressing.clone().with_hidden(false);
        match self {
            Self::Background(background) => changed.background = background,
            Self::Margin(margin) => changed.margin = margin,
            Self::Corners(corners) => changed.corners = corners,
            Self::Shadow(shadow) => changed.shadow = shadow,
        }
        changed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackdropEvent {
    Changed(BackdropChange),
    SeriesBegin,
    SeriesEnd,
    Removed,
}

pub type Notify = Rc<dyn Fn(BackdropEvent)>;

pub struct BackdropPanel {
    group: adw::PreferencesGroup,
    families: adw::ToggleGroup,
    stack: gtk::Stack,
    gradients: Rc<BackdropSwatches>,
    colors: Rc<BackdropSwatches>,
    margin: GestureSlider,
    corners: GestureSlider,
    shadow: GestureSlider,
    size: adw::ActionRow,
    showing: Rc<Cell<bool>>,
}

fn gradient_names() -> [String; MATCHED_GRADIENTS] {
    [
        gettext("Dark Gradient"),
        gettext("Light Gradient"),
        gettext("First Two-Color Gradient"),
        gettext("Second Two-Color Gradient"),
        gettext("Contrasting Gradient"),
        gettext("Soft Gray Gradient"),
    ]
}

fn color_names() -> [String; COLORS.len()] {
    [
        gettext("White"),
        gettext("Light Gray"),
        gettext("Blue"),
        gettext("Light Blue"),
        gettext("Black"),
        gettext("Transparent"),
    ]
}

fn family_of(background: Background) -> &'static str {
    match background {
        Background::Gradient { .. } => MATCHED,
        Background::Color { .. } | Background::Transparent => COLOR,
    }
}

fn plain_row(child: &impl IsA<gtk::Widget>) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    row.set_selectable(false);
    row.set_focusable(false);
    row.set_child(Some(child));
    row
}

fn slider(
    title: &str,
    largest: u32,
    notify: &Notify,
    change: fn(u32) -> BackdropChange,
) -> GestureSlider {
    let notify = notify.clone();
    gesture_slider::new(title, (0.0, f64::from(largest)), 0.0, move |event| {
        notify(match event {
            SliderEvent::Begin => BackdropEvent::SeriesBegin,
            SliderEvent::End => BackdropEvent::SeriesEnd,
            SliderEvent::Value(value) => BackdropEvent::Changed(change(whole(value))),
        });
    })
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the sliders of the backdrop only give small positive values"
)]
fn whole(value: f64) -> u32 {
    value.round().max(0.0) as u32
}

impl BackdropPanel {
    pub fn new(notify: &Notify) -> Self {
        let showing = Rc::new(Cell::new(false));
        let guarded: Notify = {
            let (notify, showing) = (notify.clone(), showing.clone());
            Rc::new(move |event| {
                if !showing.get() {
                    notify(event);
                }
            })
        };
        let picked = {
            let notify = guarded.clone();
            Rc::new(move |background| {
                notify(BackdropEvent::Changed(BackdropChange::Background(
                    background,
                )));
            }) as Rc<dyn Fn(Background)>
        };
        let gradients = Rc::new(BackdropSwatches::new(&gradient_names(), &picked));
        let colors = Rc::new(BackdropSwatches::new(&color_names(), &picked));
        colors.offer(&COLORS);
        let families = adw::ToggleGroup::new();
        families.set_homogeneous(true);
        for (name, label) in [(MATCHED, gettext("Matched")), (COLOR, gettext("Color"))] {
            families.add(adw::Toggle::builder().name(name).label(label).build());
        }
        families
            .upcast_ref::<gtk::Widget>()
            .update_property(&[gtk::accessible::Property::Label(&gettext("Background"))]);
        let stack = gtk::Stack::new();
        stack.set_vhomogeneous(false);
        stack.add_named(gradients.widget(), Some(MATCHED));
        stack.add_named(colors.widget(), Some(COLOR));
        Self::follow_families(&families, &gradients, &colors, &picked);
        let group = adw::PreferencesGroup::new();
        group.set_title(&gettext("Backdrop"));
        group.add(&plain_row(&Self::background_box(&families, &stack)));
        let margin = slider(
            &gettext("Margin"),
            LARGEST_MARGIN,
            &guarded,
            BackdropChange::Margin,
        );
        let corners = slider(
            &gettext("Rounded Corners"),
            LARGEST_CORNERS,
            &guarded,
            BackdropChange::Corners,
        );
        let shadow = slider(
            &gettext("Shadow"),
            STRONGEST_SHADOW,
            &guarded,
            BackdropChange::Shadow,
        );
        for slider in [&margin, &corners, &shadow] {
            group.add(&slider.row);
        }
        let size = adw::ActionRow::new();
        size.set_title(&gettext("Final Size"));
        size.add_css_class("property");
        group.add(&size);
        let remove = adw::ButtonRow::new();
        remove.set_title(&gettext("Remove the Backdrop"));
        remove.connect_activated(move |_| guarded(BackdropEvent::Removed));
        group.add(&remove);
        Self {
            group,
            families,
            stack,
            gradients,
            colors,
            margin,
            corners,
            shadow,
            size,
            showing,
        }
    }

    fn background_box(families: &adw::ToggleGroup, stack: &gtk::Stack) -> gtk::Box {
        let content = gtk::Box::new(gtk::Orientation::Vertical, SPACING);
        content.set_margin_top(INSET);
        content.set_margin_bottom(INSET);
        content.set_margin_start(INSET);
        content.set_margin_end(INSET);
        let title = gtk::Label::new(Some(&gettext("Background")));
        title.set_xalign(0.0);
        content.append(&title);
        content.append(families);
        content.append(stack);
        content
    }

    fn follow_families(
        families: &adw::ToggleGroup,
        gradients: &Rc<BackdropSwatches>,
        colors: &Rc<BackdropSwatches>,
        picked: &Rc<dyn Fn(Background)>,
    ) {
        let (gradients, colors, picked) = (gradients.clone(), colors.clone(), picked.clone());
        families.connect_active_name_notify(move |families| {
            let swatches = match families.active_name().as_deref() {
                Some(MATCHED) => &gradients,
                Some(COLOR) => &colors,
                _ => return,
            };
            if let Some(first) = swatches.first() {
                picked(first);
            }
        });
    }

    pub fn widget(&self) -> &adw::PreferencesGroup {
        &self.group
    }

    pub fn show(&self, dressing: &Dressing, gradients: &[Background], size: &str) {
        self.showing.set(true);
        self.gradients.offer(gradients);
        self.gradients.show(dressing.background);
        self.colors.show(dressing.background);
        let family = family_of(dressing.background);
        self.families.set_active_name(Some(family));
        self.stack.set_visible_child_name(family);
        for (slider, value) in [
            (&self.margin, dressing.margin),
            (&self.corners, dressing.corners),
            (&self.shadow, dressing.shadow),
        ] {
            slider.scale.set_value(f64::from(value));
        }
        self.size.set_subtitle(size);
        self.showing.set(false);
    }

    #[cfg(test)]
    pub fn sliders(&self) -> [gtk::Scale; 3] {
        [&self.margin, &self.corners, &self.shadow].map(|slider| slider.scale.clone())
    }

    #[cfg(test)]
    pub fn families(&self) -> &adw::ToggleGroup {
        &self.families
    }

    #[cfg(test)]
    pub fn swatches(&self) -> (Vec<gtk::ToggleButton>, Vec<gtk::ToggleButton>) {
        (self.gradients.buttons(), self.colors.buttons())
    }

    #[cfg(test)]
    pub fn final_size(&self) -> String {
        self.size.subtitle().unwrap_or_default().to_string()
    }
}

#[cfg(test)]
mod tests {
    use pigoune_core::annotations::{Background, Dressing};

    use super::{BackdropChange, COLORS};

    #[test]
    fn the_offered_colors_are_all_different_and_one_is_transparent() {
        for (index, color) in COLORS.iter().enumerate() {
            assert!(!COLORS[..index].contains(color));
        }
        assert!(COLORS.contains(&Background::Transparent));
    }

    #[test]
    fn a_change_touches_one_setting_and_shows_a_hidden_backdrop() {
        let hidden = Dressing::new(COLORS[0], 4, 5, 6).with_hidden(true);
        for (change, expected) in [
            (BackdropChange::Margin(9), Dressing::new(COLORS[0], 9, 5, 6)),
            (
                BackdropChange::Corners(9),
                Dressing::new(COLORS[0], 4, 9, 6),
            ),
            (BackdropChange::Shadow(9), Dressing::new(COLORS[0], 4, 5, 9)),
            (
                BackdropChange::Background(COLORS[2]),
                Dressing::new(COLORS[2], 4, 5, 6),
            ),
        ] {
            assert_eq!(change.applied_to(&hidden), expected);
        }
    }
}
