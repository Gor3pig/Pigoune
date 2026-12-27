use std::collections::VecDeque;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::{Context, Poll};

enum Held<Job, Outcome> {
    Running(Pin<Box<Job>>),
    Finished(Outcome),
}

pub struct InOrder<Jobs: Iterator>
where
    Jobs::Item: Future,
{
    waiting: Jobs,
    held: VecDeque<Held<Jobs::Item, <Jobs::Item as Future>::Output>>,
    limit: usize,
}

impl<Jobs: Iterator> InOrder<Jobs>
where
    Jobs::Item: Future,
{
    pub fn new(limit: usize, jobs: Jobs) -> Self {
        Self {
            waiting: jobs,
            held: VecDeque::new(),
            limit,
        }
    }

    pub async fn next(&mut self) -> Option<<Jobs::Item as Future>::Output> {
        poll_fn(|context| self.poll_next(context)).await
    }

    fn poll_next(
        &mut self,
        context: &mut Context<'_>,
    ) -> Poll<Option<<Jobs::Item as Future>::Output>> {
        while self.held.len() < self.limit
            && let Some(job) = self.waiting.next()
        {
            self.held.push_back(Held::Running(Box::pin(job)));
        }
        for held in &mut self.held {
            if let Held::Running(job) = held
                && let Poll::Ready(outcome) = job.as_mut().poll(context)
            {
                *held = Held::Finished(outcome);
            }
        }
        match self.held.pop_front() {
            None => Poll::Ready(None),
            Some(Held::Finished(outcome)) => Poll::Ready(Some(outcome)),
            Some(running) => {
                self.held.push_front(running);
                Poll::Pending
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::time::Duration;

    use gtk::glib;

    use super::InOrder;

    fn in_a_context<Outcome>(work: impl Future<Output = Outcome>) -> Outcome {
        let context = glib::MainContext::new();
        context
            .with_thread_default(|| context.block_on(work))
            .expect("context available")
    }

    #[test]
    fn several_jobs_run_at_once_and_their_outcomes_keep_their_order() {
        let (running, most) = (Cell::new(0), Cell::new(0));
        let ended = RefCell::new(Vec::new());
        let jobs = [60_u64, 5, 30, 1, 10].into_iter().map(|wait| {
            let (running, most, ended) = (&running, &most, &ended);
            async move {
                running.set(running.get() + 1);
                most.set(most.get().max(running.get()));
                glib::timeout_future(Duration::from_millis(wait)).await;
                running.set(running.get() - 1);
                ended.borrow_mut().push(wait);
                wait
            }
        });

        let outcomes = in_a_context(async {
            let mut jobs = InOrder::new(3, jobs);
            let mut outcomes = Vec::new();
            while let Some(outcome) = jobs.next().await {
                outcomes.push(outcome);
            }
            outcomes
        });

        assert_eq!(outcomes, [60, 5, 30, 1, 10]);
        assert_eq!(most.get(), 3);
        assert_eq!(
            ended.borrow()[..3],
            [5, 30, 60],
            "the first one is waited for"
        );
    }

    #[test]
    fn what_is_not_asked_for_never_starts() {
        let started = Cell::new(0);
        let jobs = (0..100).map(|number| {
            started.set(started.get() + 1);
            async move { number }
        });

        let first = in_a_context(async { InOrder::new(2, jobs).next().await });

        assert_eq!(first, Some(0));
        assert_eq!(started.get(), 2);
    }

    #[test]
    fn no_job_gives_nothing() {
        let none = std::iter::empty::<std::future::Ready<u8>>();
        assert_eq!(
            in_a_context(async { InOrder::new(2, none).next().await }),
            None
        );
    }
}
