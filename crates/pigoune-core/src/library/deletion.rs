use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

pub struct Deletion(PathBuf);

struct Underway {
    roots: Vec<PathBuf>,
    steps: u64,
}

static UNDERWAY: Mutex<Underway> = Mutex::new(Underway {
    roots: Vec::new(),
    steps: 0,
});
static ADVANCED: Condvar = Condvar::new();

impl Deletion {
    pub fn begin(root: &Path) -> Self {
        underway().roots.push(root.to_path_buf());
        Self(root.to_path_buf())
    }

    pub fn is_underway(root: &Path) -> bool {
        underway().roots.iter().any(|busy| busy == root)
    }

    pub fn advance() {
        underway().steps += 1;
        ADVANCED.notify_all();
    }
}

impl Drop for Deletion {
    fn drop(&mut self) {
        let mut underway = underway();
        if let Some(index) = underway.roots.iter().position(|busy| *busy == self.0) {
            underway.roots.swap_remove(index);
        }
        drop(underway);
        ADVANCED.notify_all();
    }
}

pub fn wait_for_deletions(longest_silence: Duration) {
    let mut state = underway();
    while !state.roots.is_empty() {
        let (steps, deletions) = (state.steps, state.roots.len());
        let (next, silence) = ADVANCED
            .wait_timeout_while(state, longest_silence, |state| {
                state.steps == steps && state.roots.len() == deletions
            })
            .unwrap_or_else(PoisonError::into_inner);
        if silence.timed_out() {
            return;
        }
        state = next;
    }
}

fn underway() -> MutexGuard<'static, Underway> {
    UNDERWAY.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::thread;
    use std::time::{Duration, Instant};

    use super::{Deletion, wait_for_deletions};

    #[test]
    fn waiting_lasts_as_long_as_a_deletion_advances_and_no_longer() {
        let silence = Duration::from_millis(400);
        let advancing = Deletion::begin(Path::new("/advancing"));
        let started = Instant::now();
        let work = thread::spawn(move || {
            let _advancing = advancing;
            for _ in 0..8 {
                thread::sleep(Duration::from_millis(100));
                Deletion::advance();
            }
        });
        wait_for_deletions(silence);
        assert!(started.elapsed() >= Duration::from_millis(800));
        assert!(!Deletion::is_underway(Path::new("/advancing")));
        work.join().expect("finished");

        let stuck = Deletion::begin(Path::new("/stuck"));
        wait_for_deletions(silence);
        assert!(Deletion::is_underway(Path::new("/stuck")));
        drop(stuck);
    }
}
