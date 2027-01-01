use std::fs;
use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::drag_content::{files_provider, needs_real_paths};
use crate::handed_files::HandedFiles;
use crate::picture_provider::offered_picture_of;
use crate::thumbnails;

const PAGE_PICTURE_PIXELS: u32 = 2048;
const SMALLEST_DRAWING_PICTURE: u32 = 512;
const SVG_MIME_TYPE: &str = "image/svg+xml";

pub async fn picture_for(copies: &[PathBuf]) -> Option<gdk::Texture> {
    let [single] = copies else {
        return None;
    };
    if !is_svg(single) {
        let image = thumbnails::load_detailed(single, PAGE_PICTURE_PIXELS).await?;
        return Some(image.texture);
    }
    let drawing = single.clone();
    let natural = gio::spawn_blocking(move || gdk::Texture::from_filename(drawing).ok())
        .await
        .ok()
        .flatten()?;
    if !is_small(&natural) {
        return Some(natural);
    }
    let enlarged = thumbnails::load_detailed(single, SMALLEST_DRAWING_PICTURE).await;
    Some(enlarged.map_or(natural, |image| image.texture))
}

fn is_small(picture: &gdk::Texture) -> bool {
    let longest = picture.width().max(picture.height());
    u32::try_from(longest).is_ok_and(|longest| longest < SMALLEST_DRAWING_PICTURE)
}

pub fn provider(
    copies: &[PathBuf],
    picture: Option<&gdk::Texture>,
    documents: &Path,
) -> gdk::ContentProvider {
    let files = if needs_real_paths(copies, documents) {
        HandedFiles::of(copies).with_their_paths_as_text().upcast()
    } else {
        files_provider(copies, documents)
    };
    let mut providers = vec![files];
    if let [single] = copies {
        providers.extend(image_providers(single, picture));
    }
    gdk::ContentProvider::new_union(&providers)
}

fn is_svg(copy: &Path) -> bool {
    copy.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
}

fn image_providers(copy: &Path, picture: Option<&gdk::Texture>) -> Vec<gdk::ContentProvider> {
    let mut providers = Vec::new();
    if is_svg(copy)
        && let Ok(markup) = fs::read(copy)
    {
        providers.push(gdk::ContentProvider::for_bytes(
            SVG_MIME_TYPE,
            &glib::Bytes::from_owned(markup),
        ));
    }
    if let Some(texture) = picture {
        providers.push(offered_picture_of(texture, copy));
    }
    providers
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use gtk::prelude::*;

    #[test]
    fn copies_of_a_library_chosen_in_the_sandbox_are_offered_by_their_real_paths() {
        let documents = Path::new("/run/user/1000/doc");
        let inside = |name: &str| documents.join("7eab6aad/Photos.pigoune").join(name);
        for copies in [
            vec![inside("a.png")],
            vec![inside("a.png"), inside("b.png")],
        ] {
            let formats = super::provider(&copies, None, documents).formats();

            assert!(formats.contain_mime_type("text/uri-list"));
            assert!(!formats.contains_type(gtk::gdk::FileList::static_type()));
        }
        let elsewhere = [PathBuf::from("/data/a.png")];
        let formats = super::provider(&elsewhere, None, documents).formats();
        assert!(formats.contains_type(gtk::gdk::FileList::static_type()));
    }

    fn picture_of(copy: &Path) -> Option<gtk::gdk::Texture> {
        gtk::glib::MainContext::new().block_on(super::picture_for(&[copy.to_path_buf()]))
    }

    fn fixture(name: &str) -> std::path::PathBuf {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../pigoune-core/tests/fixtures")
            .join(name);
        let directory =
            std::env::temp_dir().join(format!("pigoune-fixtures-{}", std::process::id()));
        let copy = directory.join(name);
        std::fs::create_dir_all(copy.parent().expect("a folder")).expect("a scratch folder");
        std::fs::copy(&source, &copy).expect("a copy of the fixture");
        copy
    }

    #[test]
    fn a_picture_is_offered_as_a_quick_png_and_as_a_picture() {
        let copy = fixture("red-dot.png");
        let picture = picture_of(&copy).expect("the picture is read");
        let formats = super::provider(&[copy], Some(&picture), Path::new("/run")).formats();

        assert!(formats.contain_mime_type(crate::picture_provider::PNG_MIME_TYPE));
        assert!(formats.contains_type(gtk::gdk::Texture::static_type()));
    }

    #[test]
    fn a_small_drawing_is_copied_at_a_useful_size_and_a_large_one_as_it_is() {
        let small = picture_of(&fixture("dark-circle.svg")).expect("the drawing is read");
        assert_eq!(small.width().max(small.height()), 512);

        let folder = std::env::temp_dir().join(format!("pigoune-large-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a scratch folder");
        let file = folder.join("large.svg");
        std::fs::write(
            &file,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="900" height="300"><rect width="900" height="300" fill="#f00"/></svg>"##,
        )
        .expect("a drawing");
        let large = picture_of(&file).expect("the drawing is read");
        std::fs::remove_dir_all(&folder).expect("removed");
        assert_eq!((large.width(), large.height()), (900, 300));
    }

    #[test]
    fn a_photoshop_image_is_copied_as_a_picture() {
        let picture = picture_of(&fixture("rle-gradient.psd")).expect("the picture is read");

        assert_eq!((picture.width(), picture.height()), (16, 8));
    }

    #[test]
    fn a_krita_or_openraster_image_is_copied_as_a_picture() {
        for name in ["gradient.kra", "gradient.ora"] {
            let picture = picture_of(&fixture(name)).expect(name);

            assert_eq!((picture.width(), picture.height()), (16, 8), "{name}");
        }
    }

    #[test]
    fn a_pdf_page_is_copied_as_a_large_picture() {
        let installed = std::process::Command::new("gs")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success());
        if !installed {
            return;
        }
        let picture = picture_of(&fixture("pages-cairo.pdf")).expect("the picture is drawn");

        assert_eq!((picture.width(), picture.height()), (2048, 1447));
    }

    #[test]
    fn a_gimp_image_is_copied_as_its_composed_picture() {
        let picture = picture_of(&fixture("gimp-basic.xcf")).expect("the picture is read");

        assert_eq!((picture.width(), picture.height()), (200, 150));
    }

    #[test]
    fn a_macos_icon_is_copied_as_its_largest_picture() {
        let picture = picture_of(&fixture("modern.icns")).expect("the picture is read");

        assert_eq!((picture.width(), picture.height()), (256, 256));
    }

    #[test]
    fn an_unreadable_photoshop_image_gives_no_picture() {
        assert!(picture_of(&fixture("no-preview.psd")).is_none());
    }
}
