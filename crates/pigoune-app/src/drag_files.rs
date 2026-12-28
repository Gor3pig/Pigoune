use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

use gtk::{gdk, glib};
use pigoune_core::{LibraryError, TransferPlan};

use crate::drag_content::files_provider;
use crate::drag_export;

const LONGEST_HOLD: Duration = Duration::from_millis(250);

#[cfg(test)]
thread_local! {
    pub static HOLDS_NOTHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub fn longest_hold() -> Duration {
    if HOLDS_NOTHING.get() {
        Duration::ZERO
    } else {
        LONGEST_HOLD
    }
}

#[cfg(not(test))]
pub fn longest_hold() -> Duration {
    LONGEST_HOLD
}

pub type Cleared = async_channel::Receiver<()>;
type Outcome = Result<Vec<PathBuf>, LibraryError>;
type Discard = dyn FnOnce(&[PathBuf]) + Send;
type Fail = dyn FnOnce(&LibraryError);

fn in_a_thread(work: impl FnOnce() + Send + 'static) {
    let started = std::thread::Builder::new()
        .name("drag-files".to_owned())
        .spawn(work);
    if let Err(error) = started {
        glib::g_debug!("pigoune", "no thread for the dragged files: {error}");
    }
}

pub struct Reactions {
    pub discard: Box<Discard>,
    pub fail: Box<Fail>,
}

pub struct Preparation {
    result: Receiver<Outcome>,
    done: async_channel::Receiver<()>,
    unwanted: Arc<AtomicBool>,
    reactions: Reactions,
}

impl Preparation {
    pub fn start(plan: TransferPlan, reactions: Reactions, given_up: Option<Cleared>) -> Self {
        let (give, result) = mpsc::channel();
        let (finish, done) = async_channel::bounded::<()>(1);
        let unwanted = Arc::new(AtomicBool::new(false));
        let still = Arc::clone(&unwanted);
        in_a_thread(move || {
            if let Some(given_up) = given_up {
                let _ = given_up.recv_blocking();
            }
            let is_wanted = || !still.load(Ordering::Relaxed);
            let _ = give.send(plan.run_while(&drag_export::volume_space, &is_wanted));
            drop(finish);
        });
        Self {
            result,
            done,
            unwanted,
            reactions,
        }
    }

    pub fn within(self, patience: Duration) -> DragFiles {
        let outcome = match self.result.recv_timeout(patience) {
            Ok(outcome) => outcome,
            Err(RecvTimeoutError::Timeout) => return DragFiles::Preparing(self),
            Err(RecvTimeoutError::Disconnected) => {
                Err(std::io::Error::other("the copy stopped").into())
            }
        };
        match outcome {
            Ok(copies) => DragFiles::Ready(copies),
            Err(error) => {
                (self.reactions.fail)(&error);
                DragFiles::None
            }
        }
    }

    pub fn unless_failed(self) -> Option<Self> {
        let (give, result) = mpsc::channel();
        match self.result.try_recv() {
            Ok(Err(error)) => {
                (self.reactions.fail)(&error);
                return None;
            }
            Ok(Ok(copies)) => {
                let _ = give.send(Ok(copies));
            }
            Err(_) => return Some(self),
        }
        Some(Self { result, ..self })
    }

    pub fn done(&self) -> async_channel::Receiver<()> {
        self.done.clone()
    }

    pub fn give_up(self) -> Cleared {
        self.unwanted.store(true, Ordering::Relaxed);
        let (finish, cleared) = async_channel::bounded::<()>(1);
        let Self { result, done, .. } = self;
        let discard = self.reactions.discard;
        in_a_thread(move || {
            let _ = done.recv_blocking();
            if let Ok(Ok(copies)) = result.try_recv() {
                discard(&copies);
            }
            drop(finish);
        });
        cleared
    }
}

#[derive(Default)]
pub enum DragFiles {
    #[default]
    None,
    Ready(Vec<PathBuf>),
    Preparing(Preparation),
}

impl DragFiles {
    pub fn provider(&self, documents: &Path) -> Option<gdk::ContentProvider> {
        match self {
            Self::Ready(copies) if !copies.is_empty() => Some(files_provider(copies, documents)),
            Self::Ready(_) | Self::Preparing(_) | Self::None => None,
        }
    }

    pub fn into_copies(self) -> Vec<PathBuf> {
        match self {
            Self::Ready(copies) => copies,
            Self::Preparing(_) | Self::None => Vec::new(),
        }
    }
}
