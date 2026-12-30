use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::glib;
use pigoune_core::Rgb;
use pigoune_core::annotations::{
    Color, DefaultValue, OptionKind, OptionSpec, Options, STEP_NUMBER, ToolDefinition, Value,
    color_to_value, is_set_by_handle, number_to_value, value_to_color,
};

use crate::custom_color_swatch::code_of;
use crate::editor_palette;
use crate::gesture_slider::{self, GestureSlider, SliderEvent, SliderUnit};

#[derive(Debug, Clone)]
pub enum OptionEvent {
    Changed(&'static str, Value),
    SeriesBegin,
    SeriesEnd,
    PickColor(&'static str),
    ChooseColor(&'static str),
}

pub fn color_value(color: Color) -> Value {
    color_to_value(color)
}

const BUTTONS_IN_A_PALETTE: u32 = 10;

pub type Notify = Rc<dyn Fn(OptionEvent)>;
type Setter = Box<dyn Fn(&Value)>;
type BuiltRow = (gtk::Widget, Setter);

pub struct OptionRow {
    pub id: &'static str,
    pub widget: gtk::Widget,
    spec: &'static OptionSpec,
    setter: Setter,
}

impl OptionRow {
    pub fn show(&self, value: &Value) {
        (self.setter)(value);
    }
}

pub fn option_label(id: &str) -> Option<String> {
    Some(match id {
        "color" => gettext("Color"),
        "opacity" => gettext("Opacity"),
        "width" => gettext("Thickness"),
        "dash" => gettext("Line Type"),
        "roughness" => gettext("Hand-Drawn Look"),
        "curve" => gettext("Curve"),
        "sequence" => gettext("Badge Content"),
        "start" => gettext("Badge Number"),
        "outline" => gettext("Text Outline"),
        "shadow" => gettext("Shadow"),
        "shaft" => gettext("Shaft"),
        "spot" => gettext("Spotlight Shape"),
        "dimming" => gettext("Dimming"),
        "head" => gettext("Arrowhead"),
        "head_size" => gettext("Arrowhead Size"),
        "corner_radius" => gettext("Rounded Corners"),
        "fill" => gettext("Fill Shape"),
        "fill_opacity" => gettext("Fill Opacity"),
        "smooth" => gettext("Smooth Line"),
        "size" => gettext("Badge Size"),
        "rotation" => gettext("Rotation"),
        "style" => gettext("Badge Style"),
        "font_size" => gettext("Font Size"),
        "bold" => gettext("Bold Text"),
        "italic" => gettext("Italic Text"),
        "family" => gettext("Font"),
        "background" => gettext("Text Background"),
        "radius" => gettext("Blur Strength"),
        "cell" => gettext("Cell Size"),
        "cover" => gettext("Cover With"),
        "form" => gettext("Bubble Shape"),
        "lettering" => gettext("Bubble Lettering"),
        "bumps" => gettext("Cloud Bumps"),
        "shadow_style" => gettext("Shadow Style"),
        "fill_color" => gettext("Bubble Fill"),
        _ => return None,
    })
}

pub fn choice_label(id: &str, choice: &str) -> Option<String> {
    Some(match (id, choice) {
        ("shadow_style", "soft") => gettext("Soft Shadow"),
        ("shadow_style", "hard") => gettext("Hard Shadow"),
        ("bumps", "small") => gettext("Small Bumps"),
        ("bumps", "medium") => gettext("Medium Bumps"),
        ("lettering", "cartoon") => gettext("Cartoon Lettering"),
        ("lettering", "normal") => gettext("Normal Lettering"),
        ("form", "oval") => gettext("Oval Bubble"),
        ("form", "rounded") => gettext("Rounded Bubble"),
        ("form", "cloud") => gettext("Cloud Bubble"),
        ("sequence", "numbers") => gettext("Numbers"),
        ("sequence", "letters") => gettext("Letters"),
        ("background", "bubble") => gettext("Bubble Background"),
        ("shaft", "even") => gettext("Even Shaft"),
        ("shaft", "tapered") => gettext("Tapered Shaft"),
        ("spot", "rectangle") => gettext("Rectangular"),
        ("spot", "ellipse") => gettext("Oval"),
        ("spot", "rounded") => gettext("Rounded"),
        ("roughness", "precise") => gettext("Precise"),
        ("roughness", "sketchy") => gettext("Sketchy"),
        ("roughness", "very_sketchy") => gettext("Very Sketchy"),
        ("dash", "solid") => gettext("Solid Line"),
        ("dash", "dashed") => gettext("Dashed Line"),
        ("dash", "dotted") => gettext("Dotted Line"),
        ("head", "triangle") => gettext("Filled Triangle"),
        ("head", "open") => gettext("Open Head"),
        ("head", "double") => gettext("Both Ends"),
        ("head", "none") => gettext("No Head"),
        ("cover", "blocks") => gettext("Blocks"),
        ("cover", "solid") => gettext("Plain Color"),
        ("family", "sans") => gettext("Sans-serif Font"),
        ("family", "serif") => gettext("Serif Font"),
        ("family", "mono") => gettext("Typewriter Font"),
        ("background", "none") => gettext("No Background"),
        ("background", "light") => gettext("Light Background"),
        ("background", "dark") => gettext("Dark Background"),
        ("style", "filled") => gettext("Filled Badge"),
        ("style", "outlined") => gettext("Outlined Badge"),
        ("head_size", "small") => gettext("Small Head"),
        ("head_size", "medium") => gettext("Medium Head"),
        ("head_size", "large") => gettext("Large Head"),
        _ => return None,
    })
}

pub fn build_rows(definition: &ToolDefinition, notify: &Notify) -> Vec<OptionRow> {
    let palettes = definition
        .options
        .iter()
        .filter(|spec| spec.kind == OptionKind::Color)
        .count();
    definition
        .options
        .iter()
        .filter(|spec| spec.kind != OptionKind::Text && !is_set_by_handle(spec.id))
        .map(|spec| build_row(spec, palettes > 1, notify))
        .collect()
}

pub fn show_values(definition: &ToolDefinition, rows: &[OptionRow], options: &Options) {
    for row in rows {
        let value = options
            .get(row.id)
            .filter(|value| row.spec.accepts(value))
            .cloned()
            .unwrap_or_else(|| row.spec.default_value());
        row.show(&value);
    }
    update_visibility(definition, rows, options);
}

pub fn update_visibility(definition: &ToolDefinition, rows: &[OptionRow], options: &Options) {
    for row in rows {
        row.widget.set_visible(definition.shows(row.spec, options));
    }
}

fn build_row(spec: &'static OptionSpec, names_its_palette: bool, notify: &Notify) -> OptionRow {
    let (widget, setter): BuiltRow = match spec.kind {
        OptionKind::Color => color_row(spec, names_its_palette, notify),
        OptionKind::Opacity => slider_row(spec, 5.0, 100.0, 100.0, notify),
        OptionKind::Number { max, .. } if spec.id == STEP_NUMBER.id => {
            number_row(spec, max, notify)
        }
        OptionKind::Number { min, max, .. } => slider_row(spec, min, max, 1.0, notify),
        OptionKind::Choice(choices) => choice_row(spec, choices, notify),
        OptionKind::Toggle => toggle_row(spec, notify),
        OptionKind::Text => unreachable!("a text option has no row"),
    };
    OptionRow {
        id: spec.id,
        widget,
        spec,
        setter,
    }
}

fn unit_of(spec: &OptionSpec) -> SliderUnit {
    match (spec.id, spec.kind) {
        (_, OptionKind::Opacity) => SliderUnit::Percent,
        ("rotation", _) => SliderUnit::Degrees,
        ("curve", _) => SliderUnit::None,
        ("size", _) => SliderUnit::PixelsAcross,
        _ => SliderUnit::Pixels,
    }
}

fn title_of(spec: &OptionSpec) -> String {
    option_label(spec.id).unwrap_or_else(|| spec.id.to_owned())
}

fn color_row(spec: &'static OptionSpec, is_named: bool, notify: &Notify) -> BuiltRow {
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    row.set_selectable(false);
    let swatches = gtk::FlowBox::new();
    swatches.set_selection_mode(gtk::SelectionMode::None);
    swatches.set_homogeneous(false);
    swatches.add_css_class("annotation-swatches");
    swatches.set_column_spacing(4);
    swatches.set_row_spacing(6);
    swatches.set_max_children_per_line(BUTTONS_IN_A_PALETTE);
    swatches.set_margin_top(12);
    swatches.set_margin_bottom(12);
    swatches.set_margin_start(8);
    swatches.set_margin_end(8);
    swatches.set_halign(gtk::Align::Start);
    let mut first: Option<gtk::ToggleButton> = None;
    let mut buttons = Vec::new();
    for (index, color) in editor_palette::COLORS.iter().enumerate() {
        let button = gtk::ToggleButton::new();
        button.add_css_class("annotation-swatch");
        button.add_css_class(&format!("swatch-{index}"));
        button.set_focus_on_click(false);
        let name = editor_palette::color_name(index);
        button.set_tooltip_text(Some(&name));
        button.update_property(&[gtk::accessible::Property::Label(&name)]);
        match &first {
            Some(first) => button.set_group(Some(first)),
            None => first = Some(button.clone()),
        }
        let color: Color = *color;
        let notify = notify.clone();
        button.connect_toggled(move |button| {
            if button.is_active() {
                notify(OptionEvent::Changed(spec.id, color_to_value(color)));
            }
        });
        swatches.append(&button);
        buttons.push(button);
    }
    let unlisted = FreeColorSwatch::new(spec.id, notify);
    unlisted.button.set_group(first.as_ref());
    swatches.append(&unlisted.button);
    let picker = gtk::Button::from_icon_name("eyedropper-symbolic");
    picker.add_css_class("flat");
    picker.add_css_class("circular");
    picker.add_css_class("annotation-picker");
    picker.set_focus_on_click(false);
    picker.set_valign(gtk::Align::Center);
    let tooltip = gettext("Pick a Color from the Image");
    picker.set_tooltip_text(Some(&tooltip));
    picker.update_property(&[gtk::accessible::Property::Label(&tooltip)]);
    let asking = notify.clone();
    picker.connect_clicked(move |_| asking(OptionEvent::PickColor(spec.id)));
    swatches.append(&picker);
    if is_named {
        row.set_child(Some(&named_palette(&title_of(spec), &swatches)));
    } else {
        row.set_child(Some(&swatches));
    }
    let setter = move |value: &Value| {
        if let Some(color) = value_to_color(value)
            && let Some(index) = editor_palette::index_of(color)
            && let Some(button) = buttons.get(index)
        {
            button.set_active(true);
            unlisted.show(None);
        } else {
            unlisted.button.set_active(true);
            unlisted.show(value_to_color(value));
        }
    };
    (row.upcast(), Box::new(setter))
}

struct FreeColorSwatch {
    button: gtk::ToggleButton,
    area: gtk::DrawingArea,
    color: Rc<Cell<Option<Color>>>,
}

impl FreeColorSwatch {
    fn new(id: &'static str, notify: &Notify) -> Self {
        let color: Rc<Cell<Option<Color>>> = Rc::default();
        let area = gtk::DrawingArea::new();
        let drawn = color.clone();
        area.set_draw_func(move |_, context, width, height| {
            if let Some(color) = drawn.get() {
                let (width, height) = (f64::from(width), f64::from(height));
                let channel = |value: u8| f64::from(value) / 255.0;
                context.set_source_rgb(channel(color.r), channel(color.g), channel(color.b));
                context.arc(
                    width / 2.0,
                    height / 2.0,
                    width.min(height) / 2.0,
                    0.0,
                    std::f64::consts::TAU,
                );
                let _ = context.fill();
            }
        });
        let button = gtk::ToggleButton::builder()
            .child(&area)
            .focus_on_click(false)
            .css_classes(["annotation-swatch", "annotation-free-color"])
            .build();
        let notify = notify.clone();
        button.connect_clicked(move |_| notify(OptionEvent::ChooseColor(id)));
        let swatch = Self {
            button,
            area,
            color,
        };
        swatch.show(None);
        swatch
    }

    fn show(&self, color: Option<Color>) {
        self.color.set(color);
        self.area.queue_draw();
        let invitation = gettext("Choose a Custom Color…");
        let name = color.map(|color| {
            let code = code_of(Rgb::new(color.r, color.g, color.b));
            gettext("Custom Color {code}").replace("{code}", &code)
        });
        if name.is_some() {
            self.button.add_css_class("chosen");
        } else {
            self.button.remove_css_class("chosen");
        }
        let tooltip = name.as_ref().map_or_else(
            || invitation.clone(),
            |name| format!("{name}\n{invitation}"),
        );
        self.button.set_tooltip_text(Some(&tooltip));
        self.button
            .update_property(&[gtk::accessible::Property::Label(
                name.as_ref().unwrap_or(&invitation),
            )]);
    }
}

fn named_palette(name: &str, swatches: &gtk::FlowBox) -> gtk::Box {
    let title = gtk::Label::new(Some(name));
    title.set_xalign(0.0);
    title.set_wrap(true);
    title.set_margin_top(12);
    title.set_margin_start(12);
    title.set_margin_end(12);
    swatches.set_margin_top(6);
    swatches.update_property(&[gtk::accessible::Property::Label(name)]);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&title);
    content.append(swatches);
    content
}

fn slider_row(
    spec: &'static OptionSpec,
    min: f32,
    max: f32,
    factor: f32,
    notify: &Notify,
) -> BuiltRow {
    let default = match spec.default {
        DefaultValue::Number(number) => number * factor,
        _ => min,
    };
    let sender = notify.clone();
    let slider = gesture_slider::new(
        &title_of(spec),
        unit_of(spec),
        (f64::from(min), f64::from(max)),
        f64::from(default),
        move |event| {
            sender(match event {
                SliderEvent::Begin => OptionEvent::SeriesBegin,
                SliderEvent::End => OptionEvent::SeriesEnd,
                SliderEvent::Value(value) => {
                    OptionEvent::Changed(spec.id, number_to_value(narrow(value) / factor))
                }
            });
        },
    );
    let GestureSlider { row, scale } = slider;
    let setter = move |value: &Value| {
        if let Some(number) = value.as_f64() {
            scale.set_value(number * f64::from(factor));
        }
    };
    (row.upcast(), Box::new(setter))
}

fn number_row(spec: &'static OptionSpec, highest: f32, notify: &Notify) -> BuiltRow {
    let row = glib::Object::builder::<adw::SpinRow>()
        .property("accessible-role", gtk::AccessibleRole::ListItem)
        .property("title", title_of(spec))
        .property(
            "adjustment",
            gtk::Adjustment::new(1.0, 1.0, f64::from(highest), 1.0, 10.0, 0.0),
        )
        .build();
    row.set_numeric(true);
    leave_the_wheel_to_the_panel(row.upcast_ref());
    let sender = notify.clone();
    row.connect_value_notify(move |row| {
        sender(OptionEvent::Changed(
            spec.id,
            number_to_value(narrow(row.value())),
        ));
    });
    let shown = row.clone();
    let setter = move |value: &Value| {
        if let Some(number) = value.as_f64() {
            shown.set_value(number);
        }
    };
    (row.upcast(), Box::new(setter))
}

fn leave_the_wheel_to_the_panel(widget: &gtk::Widget) {
    let mut waiting = vec![widget.clone()];
    while let Some(widget) = waiting.pop() {
        let wheels: Vec<_> = widget
            .observe_controllers()
            .iter::<glib::Object>()
            .flatten()
            .filter_map(|controller| controller.downcast::<gtk::EventControllerScroll>().ok())
            .collect();
        for wheel in wheels {
            widget.remove_controller(&wheel);
        }
        let mut child = widget.first_child();
        while let Some(current) = child {
            child = current.next_sibling();
            waiting.push(current);
        }
    }
}

fn choice_row(
    spec: &'static OptionSpec,
    choices: &'static [&'static str],
    notify: &Notify,
) -> BuiltRow {
    let labels: Vec<String> = choices
        .iter()
        .map(|choice| choice_label(spec.id, choice).unwrap_or_else(|| (*choice).to_owned()))
        .collect();
    let names: Vec<&str> = labels.iter().map(String::as_str).collect();
    let row = adw::ComboRow::new();
    row.set_title(&title_of(spec));
    row.set_model(Some(&gtk::StringList::new(&names)));
    let sender = notify.clone();
    row.connect_selected_notify(move |row| {
        if let Some(choice) = choices.get(row.selected() as usize) {
            sender(OptionEvent::Changed(spec.id, Value::from(*choice)));
        }
    });
    let shown = row.clone();
    let setter = move |value: &Value| {
        if let Some(index) = value
            .as_str()
            .and_then(|choice| choices.iter().position(|candidate| *candidate == choice))
            && let Ok(index) = u32::try_from(index)
        {
            shown.set_selected(index);
        }
    };
    (row.upcast(), Box::new(setter))
}

fn toggle_row(spec: &'static OptionSpec, notify: &Notify) -> BuiltRow {
    let row = adw::SwitchRow::new();
    row.set_title(&title_of(spec));
    let sender = notify.clone();
    row.connect_active_notify(move |row| {
        sender(OptionEvent::Changed(spec.id, Value::from(row.is_active())));
    });
    let shown = row.clone();
    let setter = move |value: &Value| {
        if let Some(active) = value.as_bool() {
            shown.set_active(active);
        }
    };
    (row.upcast(), Box::new(setter))
}

fn narrow(value: f64) -> f32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "slider values are small numbers that fit in f32"
    )]
    let narrowed = value as f32;
    narrowed
}

#[cfg(test)]
mod tests {
    use pigoune_core::annotations::{OptionKind, definitions, is_set_by_handle};

    use super::{choice_label, option_label};

    #[test]
    fn every_option_of_every_tool_has_a_label() {
        for definition in definitions() {
            for spec in definition.options {
                if spec.kind == OptionKind::Text || is_set_by_handle(spec.id) {
                    continue;
                }
                assert!(
                    option_label(spec.id).is_some(),
                    "{} / {} has no label",
                    definition.kind,
                    spec.id
                );
            }
        }
    }

    #[test]
    fn every_choice_of_every_option_has_a_label() {
        for definition in definitions() {
            for spec in definition.options {
                if let OptionKind::Choice(choices) = spec.kind {
                    for choice in choices {
                        assert!(
                            choice_label(spec.id, choice).is_some(),
                            "{} / {} / {choice} has no label",
                            definition.kind,
                            spec.id
                        );
                    }
                }
            }
        }
    }
}
