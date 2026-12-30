use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::{gettext, pgettext};
use gtk::{gdk, glib};
use pigoune_core::annotations::{
    Background, CanvasFormat, CaptureFrame, CaptureLayout, Color, Companion, Dressing,
    LARGEST_CORNERS, LARGEST_MARGIN, MATCHED_GRADIENTS, STRONGEST_SHADOW, SavedStyles,
};

use crate::backdrop_styles::{BackdropStyles, StyleEvent};
use crate::backdrop_swatches::{BackdropSwatches, PictureSwatches};
use crate::frame_menu::FrameMenu;
use crate::gesture_slider::{self, GestureSlider, SliderEvent, SliderUnit};

const MATCHED: &str = "matched";
const PICTURE: &str = "picture";
const COLOR: &str = "color";
const BLUR: &str = "blur";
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
    Frame(CaptureFrame),
    Layout(CaptureLayout),
    Second {
        file: Companion,
        layout: CaptureLayout,
    },
    Format(CanvasFormat),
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
            Self::Frame(frame) => changed.frame = frame,
            Self::Layout(layout) => changed.layout = layout,
            Self::Second { file, layout } => {
                changed.second = Some(file);
                changed.layout = layout;
            }
            Self::Format(format) => changed.format = format,
        }
        changed
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackdropEvent {
    Changed(BackdropChange),
    SeriesBegin,
    SeriesEnd,
    PictureWanted,
    SecondWanted,
    SurpriseWanted,
    Style(StyleEvent),
    Removed,
}

impl BackdropEvent {
    pub fn belongs_to_a_series(&self) -> bool {
        matches!(
            self,
            Self::SeriesBegin
                | Self::SeriesEnd
                | Self::Changed(
                    BackdropChange::Margin(_)
                        | BackdropChange::Corners(_)
                        | BackdropChange::Shadow(_)
                )
        )
    }
}

pub type Notify = Rc<dyn Fn(BackdropEvent)>;

pub struct Offered<'offered> {
    pub gradients: &'offered [Background],
    pub pictures: &'offered [(Background, gdk::Texture)],
    pub takes_two: bool,
    pub styles: &'offered SavedStyles,
}

struct Captures {
    layouts: adw::ToggleGroup,
    another: gtk::Button,
    refusal: gtk::Label,
}

pub struct BackdropPanel {
    group: adw::PreferencesGroup,
    styles: BackdropStyles,
    families: adw::ToggleGroup,
    stack: gtk::Stack,
    gradients: Rc<BackdropSwatches>,
    pictures: Rc<PictureSwatches>,
    colors: Rc<BackdropSwatches>,
    frames: FrameMenu,
    captures: Captures,
    formats: adw::ToggleGroup,
    margin: GestureSlider,
    corners: GestureSlider,
    shadow: GestureSlider,
    size: adw::ActionRow,
    busy: adw::Spinner,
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
        pgettext("resource color", "White"),
        gettext("Light Gray"),
        pgettext("resource color", "Blue"),
        gettext("Light Blue"),
        pgettext("resource color", "Black"),
        gettext("Transparent"),
    ]
}

fn family_of(background: Background) -> &'static str {
    match background {
        Background::Gradient { .. } => MATCHED,
        Background::Color { .. } | Background::Transparent => COLOR,
        Background::Picture { .. } => PICTURE,
        Background::Blur => BLUR,
    }
}

fn name_of_layout(layout: CaptureLayout) -> &'static str {
    match layout {
        CaptureLayout::One => "one",
        CaptureLayout::Side => "side",
        CaptureLayout::Fan => "fan",
    }
}

fn label_of_layout(layout: CaptureLayout) -> String {
    match layout {
        CaptureLayout::One => pgettext("number of screenshots", "Single"),
        CaptureLayout::Side => gettext("Side by Side"),
        CaptureLayout::Fan => pgettext("arrangement of two screenshots", "Fan"),
    }
}

fn name_of(format: CanvasFormat) -> &'static str {
    match format {
        CanvasFormat::Auto => "auto",
        CanvasFormat::Square => "square",
        CanvasFormat::Wide => "wide",
        CanvasFormat::Banner => "banner",
    }
}

fn label_of(format: CanvasFormat) -> String {
    match format {
        CanvasFormat::Auto => gettext("Auto"),
        CanvasFormat::Square => gettext("Square"),
        CanvasFormat::Wide => "16:9".to_owned(),
        CanvasFormat::Banner => gettext("Banner"),
    }
}

fn segments(title: &str, choices: &[(&'static str, String)]) -> adw::ToggleGroup {
    let group = adw::ToggleGroup::new();
    group.add_css_class("backdrop-segments");
    for (name, label) in choices {
        group.add(
            adw::Toggle::builder()
                .name(*name)
                .label(label)
                .tooltip(glib::markup_escape_text(label))
                .build(),
        );
    }
    group
        .upcast_ref::<gtk::Widget>()
        .update_property(&[gtk::accessible::Property::Label(title)]);
    group
}

fn choice<Choice: Copy + 'static, const COUNT: usize>(
    title: &str,
    offered: [(Choice, &'static str, String); COUNT],
    notify: &Notify,
    change: fn(Choice) -> BackdropChange,
) -> adw::ToggleGroup {
    let known = offered.each_ref().map(|(choice, name, _)| (*choice, *name));
    let group = segments(title, &offered.map(|(_, name, label)| (name, label)));
    let notify = notify.clone();
    group.connect_active_name_notify(move |group| {
        let active = group.active_name();
        let chosen = known
            .iter()
            .find(|(_, name)| active.as_deref() == Some(*name));
        if let Some((chosen, _)) = chosen {
            notify(BackdropEvent::Changed(change(*chosen)));
        }
    });
    group
}

fn titled_box(title: &str, parts: &[&gtk::Widget]) -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Vertical, SPACING);
    content.set_margin_top(INSET);
    content.set_margin_bottom(INSET);
    content.set_margin_start(INSET);
    content.set_margin_end(INSET);
    let label = gtk::Label::new(Some(title));
    label.set_xalign(0.0);
    content.append(&label);
    for part in parts {
        content.append(*part);
    }
    content
}

fn explanation(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_wrap(true);
    label.set_xalign(0.0);
    label.add_css_class("dim-label");
    label.add_css_class("caption");
    label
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
    unit: SliderUnit,
    largest: u32,
    notify: &Notify,
    change: fn(u32) -> BackdropChange,
) -> GestureSlider {
    let notify = notify.clone();
    gesture_slider::new(title, unit, (0.0, f64::from(largest)), 0.0, move |event| {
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

impl Captures {
    fn new(notify: &Notify) -> Self {
        let another = gtk::Button::with_label(&gettext("Change the Second Capture…"));
        let wanted = notify.clone();
        another.connect_clicked(move |_| wanted(BackdropEvent::SecondWanted));
        Self {
            layouts: choice(
                &gettext("Captures"),
                CaptureLayout::ALL
                    .map(|layout| (layout, name_of_layout(layout), label_of_layout(layout))),
                notify,
                BackdropChange::Layout,
            ),
            another,
            refusal: explanation(&gettext(
                "This image is too large to be shown with a second capture.",
            )),
        }
    }

    fn content(&self) -> gtk::Box {
        titled_box(
            &gettext("Captures"),
            &[
                self.layouts.upcast_ref(),
                self.another.upcast_ref(),
                self.refusal.upcast_ref(),
            ],
        )
    }

    fn show(&self, dressing: &Dressing, takes_two: bool) {
        let layout = if takes_two && dressing.second.is_some() {
            dressing.layout
        } else {
            CaptureLayout::One
        };
        self.layouts.set_active_name(Some(name_of_layout(layout)));
        self.layouts.set_sensitive(takes_two);
        self.another.set_visible(layout != CaptureLayout::One);
        self.refusal.set_visible(!takes_two);
    }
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
        let pictures = Rc::new(PictureSwatches::new(&picked));
        let families = Self::families_offered();
        let stack = gtk::Stack::new();
        stack.set_vhomogeneous(false);
        stack.add_named(gradients.widget(), Some(MATCHED));
        stack.add_named(&Self::picture_page(&pictures, &guarded), Some(PICTURE));
        stack.add_named(colors.widget(), Some(COLOR));
        stack.add_named(&Self::blur_page(), Some(BLUR));
        Self::follow_families(&families, (&gradients, &pictures, &colors), &guarded);
        let group = adw::PreferencesGroup::new();
        group.set_title(&gettext("Backdrop"));
        let busy = adw::Spinner::new();
        busy.set_visible(false);
        busy.set_tooltip_text(Some(&gettext("Preparing the picture…")));
        busy.upcast_ref::<gtk::Widget>()
            .update_property(&[gtk::accessible::Property::Label(&gettext(
                "Preparing the picture…",
            ))]);
        let beside_the_title = gtk::Box::new(gtk::Orientation::Horizontal, SPACING);
        beside_the_title.append(&busy);
        beside_the_title.append(&Self::surprise_button(&guarded));
        group.set_header_suffix(Some(&beside_the_title));
        let styles = Self::styles_offered(&guarded);
        group.add(&plain_row(&titled_box(
            &gettext("Styles"),
            &[styles.widget().upcast_ref()],
        )));
        group.add(&plain_row(&titled_box(
            &gettext("Background"),
            &[families.upcast_ref(), stack.upcast_ref()],
        )));
        let frames = Self::frames_offered(&guarded);
        group.add(frames.row());
        let [margin, corners, shadow] = Self::sliders_offered(&guarded);
        for slider in [&margin, &corners, &shadow] {
            group.add(&slider.row);
        }
        let captures = Captures::new(&guarded);
        group.add(&plain_row(&captures.content()));
        let formats = Self::formats_offered(&guarded);
        group.add(&plain_row(&titled_box(
            &gettext("Format"),
            &[formats.upcast_ref()],
        )));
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
            styles,
            families,
            stack,
            gradients,
            pictures,
            colors,
            frames,
            captures,
            formats,
            margin,
            corners,
            shadow,
            size,
            busy,
            showing,
        }
    }

    fn families_offered() -> adw::ToggleGroup {
        segments(
            &gettext("Background"),
            &[
                (MATCHED, gettext("Matched")),
                (PICTURE, gettext("Image")),
                (COLOR, gettext("Color")),
                (BLUR, pgettext("background of a screenshot", "Blur")),
            ],
        )
    }

    fn styles_offered(notify: &Notify) -> BackdropStyles {
        let notify = notify.clone();
        BackdropStyles::new(&(Rc::new(move |event| notify(BackdropEvent::Style(event))) as _))
    }

    fn sliders_offered(notify: &Notify) -> [GestureSlider; 3] {
        [
            slider(
                &gettext("Margin"),
                SliderUnit::Percent,
                LARGEST_MARGIN,
                notify,
                BackdropChange::Margin,
            ),
            slider(
                &gettext("Rounded Corners"),
                SliderUnit::None,
                LARGEST_CORNERS,
                notify,
                BackdropChange::Corners,
            ),
            slider(
                &gettext("Shadow"),
                SliderUnit::Percent,
                STRONGEST_SHADOW,
                notify,
                BackdropChange::Shadow,
            ),
        ]
    }

    fn surprise_button(notify: &Notify) -> gtk::Button {
        let surprise = gtk::Button::with_label(&gettext("Surprise Me"));
        surprise.add_css_class("backdrop-style");
        surprise.add_css_class("backdrop-surprise");
        let notify = notify.clone();
        surprise.connect_clicked(move |_| notify(BackdropEvent::SurpriseWanted));
        surprise
    }

    fn formats_offered(notify: &Notify) -> adw::ToggleGroup {
        choice(
            &gettext("Format"),
            CanvasFormat::ALL.map(|format| (format, name_of(format), label_of(format))),
            notify,
            BackdropChange::Format,
        )
    }

    fn frames_offered(notify: &Notify) -> FrameMenu {
        let notify = notify.clone();
        FrameMenu::new(
            &(Rc::new(move |frame| {
                notify(BackdropEvent::Changed(BackdropChange::Frame(frame)));
            }) as _),
        )
    }

    fn picture_page(pictures: &PictureSwatches, notify: &Notify) -> gtk::Box {
        let choose = gtk::Button::with_label(&gettext("Choose from the Library…"));
        let notify = notify.clone();
        choose.connect_clicked(move |_| notify(BackdropEvent::PictureWanted));
        let page = gtk::Box::new(gtk::Orientation::Vertical, SPACING);
        page.append(pictures.widget());
        page.append(&choose);
        page
    }

    fn blur_page() -> gtk::Label {
        explanation(&gettext(
            "Your image, enlarged and blurred. What you masked stays masked.",
        ))
    }

    fn follow_families(
        families: &adw::ToggleGroup,
        (gradients, pictures, colors): (
            &Rc<BackdropSwatches>,
            &Rc<PictureSwatches>,
            &Rc<BackdropSwatches>,
        ),
        notify: &Notify,
    ) {
        let (gradients, pictures, colors) = (gradients.clone(), pictures.clone(), colors.clone());
        let notify = notify.clone();
        families.connect_active_name_notify(move |families| {
            let wanted = match families.active_name().as_deref() {
                Some(MATCHED) => gradients.first(),
                Some(PICTURE) => pictures.first(),
                Some(COLOR) => colors.first(),
                Some(BLUR) => Some(Background::Blur),
                _ => return,
            };
            notify(wanted.map_or(BackdropEvent::PictureWanted, |background| {
                BackdropEvent::Changed(BackdropChange::Background(background))
            }));
        });
    }

    pub fn show_busy(&self, is_busy: bool) {
        self.busy.set_visible(is_busy);
    }

    #[cfg(test)]
    pub fn is_busy(&self) -> bool {
        self.busy.get_visible()
    }

    pub fn widget(&self) -> &adw::PreferencesGroup {
        &self.group
    }

    pub fn forget_pictures(&self) {
        self.pictures.show(&[], Background::Transparent);
    }

    fn show_corners(&self, are_free: bool) {
        self.corners.scale.set_sensitive(are_free);
        self.corners.row.set_subtitle(&if are_free {
            String::new()
        } else {
            gettext("Set by this frame")
        });
    }

    pub fn show(&self, dressing: &Dressing, offered: &Offered, size: &str) {
        self.showing.set(true);
        self.styles.show(offered.styles);
        self.gradients.offer(offered.gradients);
        self.gradients.show(dressing.background);
        self.colors.show(dressing.background);
        self.pictures.show(offered.pictures, dressing.background);
        self.captures.show(dressing, offered.takes_two);
        self.frames.show(dressing.frame);
        self.show_corners(dressing.frame.follows_the_corners());
        self.formats.set_active_name(Some(name_of(dressing.format)));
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
    pub fn frames(&self) -> &FrameMenu {
        &self.frames
    }

    #[cfg(test)]
    pub fn styles(&self) -> &BackdropStyles {
        &self.styles
    }

    #[cfg(test)]
    pub fn layouts(&self) -> &adw::ToggleGroup {
        &self.captures.layouts
    }

    #[cfg(test)]
    pub fn change_second(&self) -> &gtk::Button {
        &self.captures.another
    }

    #[cfg(test)]
    pub fn formats(&self) -> &adw::ToggleGroup {
        &self.formats
    }

    #[cfg(test)]
    pub fn pictures(&self) -> Vec<gtk::ToggleButton> {
        self.pictures.buttons()
    }

    #[cfg(test)]
    pub fn choose_picture(&self) -> gtk::Button {
        self.stack
            .child_by_name(PICTURE)
            .and_then(|page| page.last_child())
            .and_downcast()
            .expect("the button that opens the library")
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
    use pigoune_core::annotations::{Background, CanvasFormat, Dressing};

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
                BackdropChange::Format(CanvasFormat::Wide),
                Dressing::new(COLORS[0], 4, 5, 6).with_format(CanvasFormat::Wide),
            ),
            (
                BackdropChange::Background(COLORS[2]),
                Dressing::new(COLORS[2], 4, 5, 6),
            ),
        ] {
            assert_eq!(change.applied_to(&hidden), expected);
        }
    }
}
