use std::cell::Cell;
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
    leave_the_wheel_to_the_panel(&scale);
    scale.update_property(&[gtk::accessible::Property::Label(title)]);
    scale.set_value(start);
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
