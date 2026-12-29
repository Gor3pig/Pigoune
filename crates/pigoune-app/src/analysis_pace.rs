use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::glib;
use gtk::prelude::*;
use pigoune_core::{Asset, AssetFormat};

use crate::thumbnails;

const CALM_AFTER: Duration = Duration::from_millis(1500);
const CHECK_EVERY: Duration = Duration::from_millis(400);
const BETWEEN_ASSETS: Duration = Duration::from_millis(5);
const LULL_AFTER: Duration = Duration::from_millis(300);
const LONGEST_WAIT_FOR_A_LULL: Duration = Duration::from_secs(5);
const SHORT_CHECK: Duration = Duration::from_millis(50);
const REST_PER_WORK: u32 = 3;
const BETWEEN_REFRESHES: Duration = Duration::from_secs(10);
pub const LONGEST_UNRECORDED: Duration = Duration::from_secs(15);
pub const START_DELAY: Duration = Duration::from_secs(2);

const HEAVY_FILE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    Light,
    Heavy,
}

impl Work {
    pub fn of(asset: &Asset) -> Self {
        let is_drawing = matches!(asset.format, AssetFormat::Svg | AssetFormat::Svgz);
        let is_huge = !is_drawing
            && asset
                .dimensions
                .is_some_and(|size| thumbnails::is_huge(size.width(), size.height()));
        if is_huge || asset.byte_size > HEAVY_FILE_BYTES {
            Self::Heavy
        } else {
            Self::Light
        }
    }
}

#[derive(Debug)]
struct Pace {
    last_use: Cell<Instant>,
    rested_at: Cell<Instant>,
    turns_taken: Cell<u32>,
    refreshed_at: Cell<Option<Instant>>,
}

#[derive(Clone, Debug)]
pub struct Activity(Rc<Pace>);

#[must_use]
pub struct Turn {
    activity: Activity,
    started: Instant,
}

impl Default for Activity {
    fn default() -> Self {
        let now = Instant::now();
        Self(Rc::new(Pace {
            last_use: Cell::new(now),
            rested_at: Cell::new(now),
            turns_taken: Cell::new(0),
            refreshed_at: Cell::new(None),
        }))
    }
}

impl Activity {
    pub fn noticed(&self) {
        self.0.last_use.set(Instant::now());
    }

    pub fn notice_scrolling(&self, scrolled: &gtk::ScrolledWindow) {
        let activity = self.clone();
        scrolled
            .vadjustment()
            .connect_value_changed(move |_| activity.noticed());
    }

    pub fn is_calm(&self) -> bool {
        self.0.last_use.get().elapsed() >= CALM_AFTER
    }

    pub async fn wait_for_calm(&self) {
        while !self.is_calm() {
            glib::timeout_future(CHECK_EVERY).await;
        }
        glib::timeout_future(BETWEEN_ASSETS).await;
    }

    pub fn is_in_a_lull(&self) -> bool {
        self.0.last_use.get().elapsed() >= LULL_AFTER && !thumbnails::are_loading()
    }

    pub async fn wait_for_a_lull(&self) {
        let asked = Instant::now();
        while !self.is_calm() && !self.is_in_a_lull() && asked.elapsed() < LONGEST_WAIT_FOR_A_LULL {
            glib::timeout_future(SHORT_CHECK).await;
        }
    }

    pub async fn wait_for_turn(&self, work: Work) -> Turn {
        glib::timeout_future(BETWEEN_ASSETS).await;
        let asked = Instant::now();
        while !self.may_start(work, asked) {
            glib::timeout_future(self.until_the_next_check()).await;
        }
        self.0.turns_taken.set(self.0.turns_taken.get() + 1);
        Turn {
            activity: self.clone(),
            started: Instant::now(),
        }
    }

    fn may_start(&self, work: Work, asked: Instant) -> bool {
        if self.is_calm() || work == Work::Heavy {
            return self.is_calm();
        }
        let rested_at = self.0.rested_at.get();
        let is_rested = self.0.turns_taken.get() == 0 && Instant::now() >= rested_at;
        is_rested
            && (self.is_in_a_lull() || rested_at.max(asked).elapsed() >= LONGEST_WAIT_FOR_A_LULL)
    }

    fn until_the_next_check(&self) -> Duration {
        let rest = self
            .0
            .rested_at
            .get()
            .saturating_duration_since(Instant::now());
        if rest.is_zero() {
            SHORT_CHECK
        } else {
            rest.clamp(BETWEEN_ASSETS, SHORT_CHECK)
        }
    }

    pub fn may_refresh(&self) -> bool {
        let is_early = self
            .0
            .refreshed_at
            .get()
            .is_some_and(|refreshed| refreshed.elapsed() < BETWEEN_REFRESHES);
        if is_early && !self.is_calm() {
            return false;
        }
        self.0.refreshed_at.set(Some(Instant::now()));
        true
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let pace = &self.activity.0;
        pace.turns_taken
            .set(pace.turns_taken.get().saturating_sub(1));
        pace.rested_at
            .set(Instant::now() + self.started.elapsed() * REST_PER_WORK);
    }
}

#[cfg(test)]
impl Activity {
    pub fn was_used(&self, ago: Duration) {
        let used = Instant::now().checked_sub(ago).expect("a recent moment");
        self.0.last_use.set(used);
    }

    pub fn notice_after(&self, pause: Duration) {
        if self.0.last_use.get().elapsed() >= pause {
            self.noticed();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::time::{Duration, Instant};

    use gtk::glib;

    use super::{Activity, BETWEEN_REFRESHES, CALM_AFTER, LULL_AFTER, Work};

    const WORK: Duration = Duration::from_millis(100);
    const SOON: Duration = Duration::from_millis(60);

    fn run<T>(future: impl Future<Output = T>) -> T {
        let context = glib::MainContext::new();
        context
            .with_thread_default(|| context.block_on(future))
            .expect("the context is free")
    }

    fn keep_using(activity: &Activity, during: Duration) {
        let activity = activity.clone();
        glib::MainContext::ref_thread_default().spawn_local(async move {
            let started = Instant::now();
            while started.elapsed() < during {
                activity.noticed();
                glib::timeout_future(Duration::from_millis(20)).await;
            }
        });
    }

    async fn time_to_a_turn(activity: &Activity) -> Duration {
        let asked = Instant::now();
        let _turn = activity.wait_for_turn(Work::Light).await;
        asked.elapsed()
    }

    #[test]
    fn work_takes_a_quarter_of_the_time_at_most_while_the_app_is_used() {
        run(async {
            let activity = Activity::default();
            activity.was_used(LULL_AFTER);

            let turn = activity.wait_for_turn(Work::Light).await;
            std::thread::sleep(WORK);
            drop(turn);

            let rest = time_to_a_turn(&activity).await;
            assert!(rest + SOON >= WORK * 3, "{rest:?}");
            assert!(!activity.is_calm());
        });
    }

    #[test]
    fn work_goes_on_without_a_rest_when_the_app_is_not_used() {
        run(async {
            let activity = Activity::default();
            activity.was_used(CALM_AFTER);

            let first = activity.wait_for_turn(Work::Light).await;
            std::thread::sleep(WORK);
            assert!(time_to_a_turn(&activity).await < SOON);
            drop(first);
            assert!(time_to_a_turn(&activity).await < SOON);
        });
    }

    #[test]
    fn a_rest_ends_as_soon_as_the_app_is_not_used_any_more() {
        run(async {
            let activity = Activity::default();
            activity.was_used(LULL_AFTER);
            let turn = activity.wait_for_turn(Work::Light).await;
            std::thread::sleep(CALM_AFTER / 2);
            drop(turn);

            assert!(time_to_a_turn(&activity).await < CALM_AFTER / 2);
        });
    }

    #[test]
    fn only_one_image_is_analysed_at_once_while_the_app_is_used() {
        run(async {
            let activity = Activity::default();
            activity.was_used(LULL_AFTER);
            let held = activity.wait_for_turn(Work::Light).await;

            let waited = time_to_a_turn(&activity).await;

            assert!(activity.is_calm(), "the second turn came after {waited:?}");
            drop(held);
        });
    }

    #[test]
    fn no_work_starts_in_the_middle_of_a_gesture() {
        run(async {
            let activity = Activity::default();
            keep_using(&activity, Duration::from_secs(1));

            let waited = time_to_a_turn(&activity).await;

            assert!(waited + SOON >= Duration::from_secs(1) + LULL_AFTER);
            assert!(!activity.is_calm(), "a lull is enough");
        });
    }

    #[test]
    fn an_endless_gesture_does_not_hold_the_work_forever() {
        run(async {
            let activity = Activity::default();
            keep_using(&activity, Duration::from_mins(1));

            let waited = time_to_a_turn(&activity).await;

            assert!(waited >= super::LONGEST_WAIT_FOR_A_LULL);
            assert!(!activity.is_in_a_lull(), "the gesture goes on");
        });
    }

    #[test]
    fn waiting_for_a_turn_hardly_wakes_the_app() {
        let activity = Activity::default();
        assert_eq!(activity.until_the_next_check(), super::SHORT_CHECK);
    }

    #[test]
    fn a_heavy_image_waits_until_the_app_is_not_used() {
        run(async {
            let activity = Activity::default();
            activity.was_used(LULL_AFTER);

            let _turn = activity.wait_for_turn(Work::Heavy).await;

            assert!(activity.is_calm());
        });
    }

    #[test]
    fn results_are_shown_less_often_while_the_app_is_used() {
        let activity = Activity::default();
        assert!(activity.may_refresh());
        assert!(!activity.may_refresh());

        activity.was_used(CALM_AFTER);
        assert!(activity.may_refresh() && activity.may_refresh());

        activity.noticed();
        assert!(!activity.may_refresh());
        let earlier = Instant::now().checked_sub(BETWEEN_REFRESHES);
        activity.0.refreshed_at.set(earlier);
        assert!(activity.may_refresh());
    }
}
