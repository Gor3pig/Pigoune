use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gdk, glib};

const LONGEST_WAIT_BETWEEN_REPEATS: Duration = Duration::from_millis(700);

#[derive(Default)]
struct KeyDown(Option<(u32, Instant)>);

impl KeyDown {
    fn press(&mut self, keycode: u32, now: Instant) -> bool {
        let is_repeated = self.0.is_some_and(|(down, last)| {
            down == keycode && now.duration_since(last) <= LONGEST_WAIT_BETWEEN_REPEATS
        });
        self.0 = Some((keycode, now));
        is_repeated
    }

    fn is_dealt_with(&mut self, now: Instant) {
        if let Some((_, last)) = &mut self.0 {
            *last = now;
        }
    }

    fn release(&mut self, keycode: u32) {
        self.0.take_if(|(down, _)| *down == keycode);
    }

    fn forget(&mut self) {
        self.0 = None;
    }
}

pub fn act_once_when_held(window: &gtk::Window) {
    let down = Rc::new(RefCell::new(KeyDown::default()));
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
            let is_repeated = down.borrow_mut().press(keycode, Instant::now());
            let handled = Rc::clone(&down);
            glib::idle_add_local_full(glib::Priority::HIGH, move || {
                handled.borrow_mut().is_dealt_with(Instant::now());
                glib::ControlFlow::Break
            });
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
    window.connect_is_active_notify(move |_| down.borrow_mut().forget());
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
    use std::time::{Duration, Instant};

    use super::KeyDown;

    const DELETE: u32 = 119;
    const ENTER: u32 = 36;
    const ESCAPE: u32 = 9;

    fn after(start: Instant, milliseconds: u64) -> Instant {
        start + Duration::from_millis(milliseconds)
    }

    #[test]
    fn a_key_is_held_until_it_is_released() {
        let start = Instant::now();
        let mut down = KeyDown::default();

        assert!(!down.press(DELETE, start));
        assert!(down.press(DELETE, after(start, 500)));
        assert!(down.press(DELETE, after(start, 530)));
        down.release(DELETE);
        assert!(!down.press(DELETE, after(start, 600)));
    }

    #[test]
    fn a_key_whose_release_was_missed_acts_again() {
        let start = Instant::now();
        let mut down = KeyDown::default();

        assert!(!down.press(DELETE, start));
        assert!(!down.press(DELETE, after(start, 900)));
        assert!(!down.press(ESCAPE, after(start, 1000)));
        assert!(!down.press(DELETE, after(start, 1100)));
        assert!(!down.press(ENTER, after(start, 1200)));
    }

    #[test]
    fn a_long_action_does_not_end_the_repetition() {
        let start = Instant::now();
        let mut down = KeyDown::default();

        assert!(!down.press(DELETE, start));
        down.is_dealt_with(after(start, 3000));
        assert!(down.press(DELETE, after(start, 3400)));
    }

    #[test]
    fn a_window_left_meanwhile_forgets_the_key() {
        let start = Instant::now();
        let mut down = KeyDown::default();
        down.press(DELETE, start);

        down.forget();

        assert!(!down.press(DELETE, after(start, 100)));
    }
}
