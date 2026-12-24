use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};

#[derive(Default)]
struct KeysDown(HashSet<u32>);

impl KeysDown {
    fn press(&mut self, keycode: u32) -> bool {
        !self.0.insert(keycode)
    }

    fn release(&mut self, keycode: u32) {
        self.0.remove(&keycode);
    }

    fn forget_all(&mut self) {
        self.0.clear();
    }
}

pub fn act_once_when_held(window: &gtk::Window) {
    let down = Rc::new(RefCell::new(KeysDown::default()));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        window,
        #[strong]
        down,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, keycode, _| {
            let is_repeated = down.borrow_mut().press(keycode);
            if is_repeated && acts_once(key) && !is_typing_in(&window) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        }
    ));
    keys.connect_key_released(glib::clone!(
        #[strong]
        down,
        move |_, _, keycode, _| down.borrow_mut().release(keycode)
    ));
    window.add_controller(keys);
    window.connect_is_active_notify(move |_| down.borrow_mut().forget_all());
}

fn acts_once(key: gdk::Key) -> bool {
    matches!(
        key,
        gdk::Key::Delete | gdk::Key::KP_Delete | gdk::Key::Return | gdk::Key::KP_Enter
    )
}

fn is_typing_in(window: &gtk::Window) -> bool {
    GtkWindowExt::focus(window)
        .is_some_and(|focus| focus.is::<gtk::Text>() || focus.is::<gtk::TextView>())
}

#[cfg(test)]
mod tests {
    use super::KeysDown;

    const DELETE: u32 = 119;
    const ENTER: u32 = 36;

    #[test]
    fn a_key_is_held_until_it_is_released() {
        let mut down = KeysDown::default();

        assert!(!down.press(DELETE));
        assert!(down.press(DELETE));
        assert!(!down.press(ENTER));
        down.release(DELETE);
        assert!(!down.press(DELETE));
        assert!(down.press(ENTER));
    }

    #[test]
    fn a_window_left_meanwhile_forgets_the_keys() {
        let mut down = KeysDown::default();
        down.press(DELETE);

        down.forget_all();

        assert!(!down.press(DELETE));
    }
}
