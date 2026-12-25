use std::future::Future;
use std::pin::pin;
use std::time::Duration;

use gettextrs::gettext;
use gtk::glib;

const LONGEST_SILENCE: Duration = if cfg!(test) {
    Duration::from_millis(400)
} else {
    Duration::from_secs(60)
};
const LONGEST_TRANSFER: Duration = if cfg!(test) {
    Duration::from_millis(1200)
} else {
    Duration::from_mins(5)
};
const STOP_CHECK_PERIOD: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unanswered;

pub fn unanswered_text() -> String {
    gettext("The application that offers this content does not answer")
}

pub async fn answered<Answer>(request: impl Future<Output = Answer>) -> Result<Answer, Unanswered> {
    answered_within(LONGEST_SILENCE, request).await
}

pub async fn handed_over<Answer>(
    transfer: impl Future<Output = Answer>,
) -> Result<Answer, Unanswered> {
    answered_within(LONGEST_TRANSFER, transfer).await
}

async fn answered_within<Answer>(
    limit: Duration,
    request: impl Future<Output = Answer>,
) -> Result<Answer, Unanswered> {
    glib::future_with_timeout(limit, request)
        .await
        .map_err(|_| Unanswered)
}

pub async fn until_stopped<Answer>(
    is_stopped: impl Fn() -> bool,
    work: impl Future<Output = Answer>,
) -> Option<Answer> {
    let mut work = pin!(work);
    loop {
        if let Ok(answer) = glib::future_with_timeout(STOP_CHECK_PERIOD, work.as_mut()).await {
            return Some(answer);
        }
        if is_stopped() {
            return None;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::future::{pending, ready};

    use super::*;

    #[test]
    fn a_silent_request_is_given_up_and_an_answer_is_passed_on() {
        let context = glib::MainContext::new();
        let silent = context
            .with_thread_default(|| context.block_on(answered(pending::<u8>())))
            .expect("the context is free");
        assert_eq!(silent, Err(Unanswered));
        let given = context
            .with_thread_default(|| context.block_on(answered(ready(7))))
            .expect("the context is free");
        assert_eq!(given, Ok(7));
    }

    #[test]
    fn a_work_ends_as_soon_as_it_is_stopped() {
        let context = glib::MainContext::new();
        let checks = Cell::new(0);
        let is_stopped = || {
            checks.set(checks.get() + 1);
            checks.get() == 2
        };
        let stopped = context
            .with_thread_default(|| context.block_on(until_stopped(is_stopped, pending::<u8>())))
            .expect("the context is free");
        assert_eq!(stopped, None);
        assert_eq!(checks.get(), 2);
        let finished = context
            .with_thread_default(|| context.block_on(until_stopped(|| true, ready(7))))
            .expect("the context is free");
        assert_eq!(finished, Some(7));
    }
}
