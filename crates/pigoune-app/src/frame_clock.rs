use std::time::{Duration, Instant};

pub const SHORTEST_FRAME: Duration = Duration::from_millis(20);
const SHORTEST_PAUSE: Duration = Duration::from_millis(5);

#[derive(Debug, Default)]
pub struct FrameClock {
    next_frame: Option<Instant>,
}

impl FrameClock {
    pub fn pause_after(&mut self, delay: Duration, shown: Instant) -> Duration {
        let delay = delay.max(SHORTEST_FRAME);
        let late = self.next_frame.map_or(Duration::ZERO, |expected| {
            shown.saturating_duration_since(expected)
        });
        let next = shown + delay.saturating_sub(late).max(SHORTEST_PAUSE);
        self.next_frame = Some(next);
        next - shown
    }

    pub fn restart(&mut self) {
        self.next_frame = None;
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::FrameClock;

    const FRAME: Duration = Duration::from_millis(40);

    fn duration_of(frames: u32, decoding: Duration) -> Duration {
        let start = Instant::now();
        let mut clock = FrameClock::default();
        let mut now = start;
        for _ in 0..frames {
            now += clock.pause_after(FRAME, now) + decoding;
        }
        now - start
    }

    #[test]
    fn the_time_spent_decoding_does_not_slow_an_animation_down() {
        let decoding = Duration::from_millis(15);
        assert_eq!(duration_of(100, decoding), FRAME * 100 + decoding);
        assert_eq!(duration_of(100, Duration::ZERO), FRAME * 100);
    }

    #[test]
    fn a_long_interruption_is_never_caught_up_by_rushing() {
        let mut clock = FrameClock::default();
        let start = Instant::now();
        clock.pause_after(FRAME, start);
        let late = start + FRAME * 10;

        let caught_up = late + clock.pause_after(FRAME, late);

        assert_eq!(caught_up - late, Duration::from_millis(5));
        assert_eq!(clock.pause_after(FRAME, caught_up), FRAME);
    }

    #[test]
    fn decoding_almost_as_long_as_a_frame_keeps_a_steady_pace() {
        for decoding in [30, 34, 38, 41, 60].map(Duration::from_millis) {
            let mut clock = FrameClock::default();
            let mut shown = Instant::now();
            shown += clock.pause_after(FRAME, shown) + decoding;
            for _ in 0..20 {
                let period = clock.pause_after(FRAME, shown) + decoding;
                assert_eq!(period, FRAME.max(decoding + Duration::from_millis(5)));
                shown += period;
            }
        }
    }

    #[test]
    fn slow_decoding_still_leaves_a_pause_between_two_frames() {
        let mut clock = FrameClock::default();
        let start = Instant::now();
        clock.pause_after(FRAME, start);

        let almost_late = start + Duration::from_millis(79);
        let pause = clock.pause_after(FRAME, almost_late);

        assert_eq!(pause, Duration::from_millis(5));
    }

    #[test]
    fn a_very_short_delay_is_lengthened_and_a_restart_forgets_the_past() {
        let mut clock = FrameClock::default();
        let start = Instant::now();
        assert_eq!(
            clock.pause_after(Duration::ZERO, start),
            Duration::from_millis(20)
        );
        clock.restart();
        let later = start + Duration::from_millis(25);
        assert_eq!(clock.pause_after(FRAME, later), FRAME);
    }
}
