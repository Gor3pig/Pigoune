use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib};

const SCALE_WIDTH: i32 = 140;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SliderEvent {
    Begin,
    Value(f64),
    End,
}

pub struct GestureSlider {
    pub row: adw::ActionRow,
    pub scale: gtk::Scale,
}

pub fn new(
    title: &str,
    (smallest, largest): (f64, f64),
    start: f64,
    notify: impl Fn(SliderEvent) + 'static,
) -> GestureSlider {
    let notify = Rc::new(notify);
    let row = adw::ActionRow::new();
    row.set_title(title);
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, smallest, largest, 1.0);
    scale.set_width_request(SCALE_WIDTH);
    scale.set_valign(gtk::Align::Center);
    scale.set_draw_value(false);
    scale.update_property(&[gtk::accessible::Property::Label(title)]);
    scale.set_value(start);
    let changed = notify.clone();
    scale.connect_value_changed(move |scale| changed(SliderEvent::Value(scale.value())));
    let bracket = gtk::EventControllerLegacy::new();
    bracket.set_propagation_phase(gtk::PropagationPhase::Capture);
    let bracketed = notify.clone();
    bracket.connect_event(move |_, event| {
        match event.event_type() {
            gdk::EventType::ButtonPress | gdk::EventType::KeyPress => {
                bracketed(SliderEvent::Begin);
            }
            gdk::EventType::ButtonRelease | gdk::EventType::KeyRelease => {
                bracketed(SliderEvent::End);
            }
            _ => {}
        }
        glib::Propagation::Proceed
    });
    scale.add_controller(bracket);
    scale.connect_unmap(move |_| notify(SliderEvent::End));
    row.add_suffix(&scale);
    GestureSlider { row, scale }
}
