use std::cell::RefCell;
use std::mem;

use adw::subclass::prelude::ObjectSubclassIsExt;
use pigoune_core::{AssetId, DominantColor, Library, VisualAnalysis};

use crate::image_text_reading::ReadTexts;
use crate::window::PigouneWindow;

type Colors = Vec<(AssetId, Vec<DominantColor>)>;
type Drawings = Vec<(AssetId, Option<VisualAnalysis>)>;

#[derive(Debug, Default)]
pub struct FinishedAnalyses {
    pub colors: RefCell<Colors>,
    pub drawings: RefCell<Drawings>,
    pub texts: RefCell<ReadTexts>,
}

impl FinishedAnalyses {
    fn forget(&self) {
        self.colors.borrow_mut().clear();
        self.drawings.borrow_mut().clear();
        self.texts.take();
    }

    pub fn forget_one(&self, id: AssetId) {
        self.colors.borrow_mut().retain(|(known, _)| *known != id);
        self.drawings.borrow_mut().retain(|(known, _)| *known != id);
        self.texts.borrow_mut().forget_one(id);
    }
}

fn is_stored<T>(
    window: &PigouneWindow,
    finished: &RefCell<Vec<T>>,
    store: impl Fn(&mut Library, &[T]) -> bool,
) -> bool {
    let mut library = window.imp().library.borrow_mut();
    let Some(library) = library.as_mut() else {
        return false;
    };
    let finished = mem::take(&mut *finished.borrow_mut());
    finished.is_empty() || store(library, &finished)
}

impl PigouneWindow {
    pub(crate) fn store_finished_colors(&self) -> bool {
        is_stored(self, &self.imp().finished.colors, |library, colors| {
            library.record_colors_batch(colors).is_ok()
        })
    }

    pub(crate) fn store_finished_drawings(&self) -> bool {
        is_stored(self, &self.imp().finished.drawings, |library, drawings| {
            library.record_visual_analysis_batch(drawings).is_ok()
        })
    }

    pub(crate) fn store_finished_analyses(&self) {
        self.store_finished_colors();
        self.store_finished_drawings();
        self.store_finished_texts();
    }

    pub(crate) fn leave_the_analyses_of_this_library(&self) {
        self.store_finished_analyses();
        self.imp().finished.forget();
    }
}
