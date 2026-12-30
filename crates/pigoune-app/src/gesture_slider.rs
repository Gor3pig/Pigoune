use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::{gdk, glib};

const SCALE_WIDTH: i32 = 130;
const FIGURE_SPACE: char = '\u{2007}';

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SliderEvent {
    Begin,
    Value(f64),
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliderUnit {
    None,
    Percent,
    Degrees,
    Pixels,
    PixelsAcross,
}

impl SliderUnit {
    pub fn written(self, value: f64) -> String {
        let number = |value: f64| format!("{:.0}", value.round() + 0.0);
        match self {
            Self::None => number(value),
            Self::Percent => gettext("{percent}%").replace("{percent}", &number(value)),
            Self::Degrees => format!("{}\u{b0}", number(value)),
            Self::Pixels => format!("{}\u{a0}px", number(value)),
            Self::PixelsAcross => format!("{}\u{a0}px", number(value * 2.0)),
        }
    }
}

fn titled(title: &str, unit: SliderUnit, value: f64, ends: (f64, f64)) -> String {
    let written = unit.written(value);
    let longest = [ends.0, ends.1]
        .map(|end| unit.written(end).chars().count())
        .into_iter()
        .max()
        .unwrap_or_default();
    let padding = longest.saturating_sub(written.chars().count());
    let steady = format!("{written}{}", String::from(FIGURE_SPACE).repeat(padding));
    format!(
        "{} <span alpha=\"65%\" font_features=\"tnum=1\">{}</span>",
        glib::markup_escape_text(title),
        glib::markup_escape_text(&steady)
    )
}

pub struct GestureSlider {
    pub row: adw::ActionRow,
    pub scale: gtk::Scale,
}

fn leave_the_wheel_to_the_panel(scale: &gtk::Scale) {
    let wheels: Vec<_> = scale
        .observe_controllers()
        .iter::<glib::Object>()
        .flatten()
        .filter_map(|controller| controller.downcast::<gtk::EventControllerScroll>().ok())
        .collect();
    for wheel in wheels {
        scale.remove_controller(&wheel);
    }
}

pub fn new(
    title: &str,
    unit: SliderUnit,
    (smallest, largest): (f64, f64),
    start: f64,
    notify: impl Fn(SliderEvent) + 'static,
) -> GestureSlider {
    let notify = Rc::new(notify);
    let row = adw::ActionRow::new();
    row.set_use_markup(true);
    row.set_title(&titled(title, unit, start, (smallest, largest)));
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, smallest, largest, 1.0);
    scale.set_width_request(SCALE_WIDTH);
    scale.set_valign(gtk::Align::Center);
    scale.set_draw_value(false);
    leave_the_wheel_to_the_panel(&scale);
    scale.update_property(&[gtk::accessible::Property::Label(title)]);
    scale.set_value(start);
    let (shown, name) = (row.downgrade(), title.to_owned());
    scale.connect_value_changed(move |scale| {
        if let Some(row) = shown.upgrade() {
            row.set_title(&titled(&name, unit, scale.value(), (smallest, largest)));
        }
    });
    let changed = notify.clone();
    scale.connect_value_changed(move |scale| changed(SliderEvent::Value(scale.value())));
    let bracket = gtk::EventControllerLegacy::new();
    bracket.set_propagation_phase(gtk::PropagationPhase::Capture);
    let is_open = Rc::new(Cell::new(false));
    let (bracketed, opened) = (notify.clone(), is_open.clone());
    bracket.connect_event(move |_, event| {
        match event.event_type() {
            gdk::EventType::ButtonPress | gdk::EventType::TouchBegin | gdk::EventType::KeyPress => {
                if !opened.replace(true) {
                    bracketed(SliderEvent::Begin);
                }
            }
            gdk::EventType::ButtonRelease
            | gdk::EventType::TouchEnd
            | gdk::EventType::TouchCancel
            | gdk::EventType::KeyRelease => {
                opened.set(false);
                bracketed(SliderEvent::End);
            }
            _ => {}
        }
        glib::Propagation::Proceed
    });
    scale.add_controller(bracket);
    let end: Rc<dyn Fn()> = Rc::new(move || {
        is_open.set(false);
        notify(SliderEvent::End);
    });
    let focus = gtk::EventControllerFocus::new();
    let left = end.clone();
    focus.connect_leave(move |_| left());
    scale.add_controller(focus);
    scale.connect_unmap(move |_| end());
    row.add_suffix(&scale);
    GestureSlider { row, scale }
}

#[cfg(test)]
mod tests {
    use super::{SliderUnit, titled};

    #[test]
    fn a_value_is_written_with_its_unit() {
        assert_eq!(SliderUnit::Percent.written(98.4), "98%");
        assert_eq!(SliderUnit::Degrees.written(-45.0), "-45\u{b0}");
        assert_eq!(SliderUnit::Degrees.written(-0.2), "0\u{b0}");
        assert_eq!(SliderUnit::Pixels.written(6.0), "6\u{a0}px");
        assert_eq!(SliderUnit::PixelsAcross.written(24.0), "48\u{a0}px");
        assert_eq!(SliderUnit::None.written(16.0), "16");
    }

    #[test]
    fn a_title_keeps_its_length_while_the_slider_moves() {
        for unit in [SliderUnit::Percent, SliderUnit::Pixels, SliderUnit::None] {
            let lengths: Vec<_> = [1.0, 9.0, 10.0, 99.0, 100.0]
                .map(|value| titled("Opacity", unit, value, (1.0, 100.0)).chars().count())
                .into();
            assert!(lengths.windows(2).all(|pair| pair[0] == pair[1]));
        }
    }
}
