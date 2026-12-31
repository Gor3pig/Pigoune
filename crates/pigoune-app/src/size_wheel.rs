use gtk::gdk;

const TOUCHPAD_TRAVEL_FOR_A_STEP: f64 = 80.0;
const ROUNDING_TOLERANCE: f64 = 1e-6;

#[derive(Debug, Default)]
pub struct SizeWheel {
    turned: f64,
}

impl SizeWheel {
    pub fn steps_after(&mut self, vertical: f64, unit: gdk::ScrollUnit) -> i32 {
        let upwards = if unit == gdk::ScrollUnit::Wheel {
            -vertical
        } else {
            -vertical / TOUCHPAD_TRAVEL_FOR_A_STEP
        };
        if upwards * self.turned < 0.0 {
            self.turned = 0.0;
        }
        self.turned += upwards;
        let steps = (self.turned.abs() + ROUNDING_TOLERANCE).floor() * self.turned.signum();
        self.turned -= steps;
        whole(steps)
    }

    pub fn stopped(&mut self) {
        self.turned = 0.0;
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a single scroll event is worth a few steps at most"
)]
fn whole(steps: f64) -> i32 {
    steps as i32
}

#[cfg(test)]
mod tests {
    use gtk::gdk::ScrollUnit;

    use super::SizeWheel;

    #[test]
    fn each_notch_of_a_wheel_is_a_step_and_up_enlarges() {
        let mut wheel = SizeWheel::default();
        assert_eq!(wheel.steps_after(-1.0, ScrollUnit::Wheel), 1);
        assert_eq!(wheel.steps_after(1.0, ScrollUnit::Wheel), -1);
        assert_eq!(wheel.steps_after(-2.0, ScrollUnit::Wheel), 2);
    }

    #[test]
    fn the_small_turns_of_a_precise_wheel_add_up_to_one_step() {
        for parts in [8_i32, 10, 15] {
            let mut wheel = SizeWheel::default();
            let steps: i32 = (0..parts)
                .map(|_| wheel.steps_after(-1.0 / f64::from(parts), ScrollUnit::Wheel))
                .sum();
            assert_eq!(steps, 1, "{parts} parts");
        }
    }

    #[test]
    fn a_touchpad_needs_a_real_gesture() {
        let mut wheel = SizeWheel::default();
        assert_eq!(wheel.steps_after(-30.0, ScrollUnit::Surface), 0);
        assert_eq!(wheel.steps_after(-30.0, ScrollUnit::Surface), 0);
        assert_eq!(wheel.steps_after(-30.0, ScrollUnit::Surface), 1);
    }

    #[test]
    fn turning_back_starts_again_from_nothing() {
        let mut wheel = SizeWheel::default();
        assert_eq!(wheel.steps_after(-70.0, ScrollUnit::Surface), 0);
        assert_eq!(wheel.steps_after(20.0, ScrollUnit::Surface), 0);
        assert_eq!(wheel.steps_after(-20.0, ScrollUnit::Surface), 0);
        wheel.steps_after(-50.0, ScrollUnit::Surface);
        wheel.stopped();
        assert_eq!(wheel.steps_after(-50.0, ScrollUnit::Surface), 0);
    }
}
