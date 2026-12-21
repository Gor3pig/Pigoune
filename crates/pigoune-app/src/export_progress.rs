use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk::glib;
use pigoune_core::ExportProgress;

use crate::import_progress_dialog::PigouneImportProgressDialog;

pub struct ExportRun {
    dialog: PigouneImportProgressDialog,
    cancel_requested: Arc<AtomicBool>,
    sender: async_channel::Sender<ExportProgress>,
}

impl ExportRun {
    pub fn start(parent: &impl IsA<gtk::Widget>, title: &str) -> Self {
        let (sender, receiver) = async_channel::unbounded();
        let cancel_requested = Arc::new(AtomicBool::new(false));
        let dialog = PigouneImportProgressDialog::new();
        dialog.set_title(title);
        dialog.connect_cancel_requested(glib::clone!(
            #[strong]
            cancel_requested,
            move || cancel_requested.store(true, Ordering::Relaxed)
        ));
        dialog.present(Some(parent));
        glib::spawn_future_local(glib::clone!(
            #[weak]
            dialog,
            async move {
                while let Ok(progress) = receiver.recv().await {
                    dialog.show_export_progress(progress);
                }
            }
        ));
        Self {
            dialog,
            cancel_requested,
            sender,
        }
    }

    pub fn is_canceled(&self) -> bool {
        self.cancel_requested.load(Ordering::Relaxed)
    }

    pub fn advance(&self, progress: ExportProgress) -> ControlFlow<()> {
        self.dialog.show_export_progress(progress);
        if self.is_canceled() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }

    pub fn reporter(&self) -> impl FnMut(ExportProgress) -> ControlFlow<()> + Send + use<> {
        let sender = self.sender.clone();
        let cancel_requested = Arc::clone(&self.cancel_requested);
        move |progress| {
            let _ = sender.send_blocking(progress);
            if cancel_requested.load(Ordering::Relaxed) {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        }
    }

    pub fn finish(&self) {
        self.dialog.force_close();
    }
}
