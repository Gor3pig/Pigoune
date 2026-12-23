use std::path::PathBuf;

use gtk::prelude::*;
use gtk::{gdk, gio};
use pigoune_core::{AnnotationRender, Asset, Library, OriginalFile};

use crate::annotated_files;
use crate::thumbnails::{self, THUMBNAIL_PIXELS};

#[derive(Debug, Clone)]
pub struct ShownThumbnail {
    original: Option<OriginalFile>,
    annotation: Option<AnnotationRender>,
    file: PathBuf,
}

impl ShownThumbnail {
    pub fn of(library: &Library, asset: &Asset) -> Option<Self> {
        let annotation = library.annotation_render(asset.id).ok()?;
        Some(Self {
            original: library.original_of(asset).ok(),
            file: stored_file(library, asset, annotation.as_ref()),
            annotation,
        })
    }

    pub async fn texture(&self) -> Option<gdk::Texture> {
        match &self.annotation {
            Some(render) => {
                let window = gio::Application::default()
                    .and_downcast::<gtk::Application>()
                    .and_then(|application| application.active_window());
                drawn(render, self.original.as_ref(), &self.file, window.as_ref()).await
            }
            None => thumbnails::thumbnail_of(self.original.as_ref(), &self.file).await,
        }
    }
}

pub fn stored_file(
    library: &Library,
    asset: &Asset,
    annotation: Option<&AnnotationRender>,
) -> PathBuf {
    match annotation {
        Some(render) => library.drawn_thumbnail_file(asset.id, THUMBNAIL_PIXELS, render),
        None => library.thumbnail_file(asset.id, THUMBNAIL_PIXELS),
    }
}

pub async fn drawn(
    render: &AnnotationRender,
    original: Option<&OriginalFile>,
    file: &std::path::Path,
    widget: Option<&impl IsA<gtk::Widget>>,
) -> Option<gdk::Texture> {
    let drawn = async {
        if pigoune_core::cache_file(&render.file) == pigoune_core::CacheFile::Plain {
            return thumbnails::render(&render.file, THUMBNAIL_PIXELS).await;
        }
        let original = original?;
        original.check().ok()?;
        let side = thumbnails::side_of_thumbnails();
        annotated_files::reduced(render, original.path(), widget?, side).await
    };
    thumbnails::thumbnail_drawn(drawn, file).await
}
