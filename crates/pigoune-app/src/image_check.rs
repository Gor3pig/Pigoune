use std::path::Path;

use gtk::{gio, glib};

const PROBE_PIXELS: u32 = 64;
const DRAWING_TYPE: &str = "image/svg+xml";
const SAMPLE_PNG: [u8; 70] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x60, 0x60, 0x60, 0x60,
    0x00, 0x00, 0x00, 0x05, 0x00, 0x01, 0xA5, 0xF6, 0x45, 0x40, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

pub struct ImageCheck {
    context: glib::MainContext,
    decoder_works: bool,
}

impl ImageCheck {
    pub fn start() -> Self {
        let context = glib::MainContext::new();
        let decoder_works = context
            .block_on(decode(glycin::Loader::new_vec(SAMPLE_PNG.to_vec())))
            .is_ok();
        if !decoder_works {
            glib::g_warning!(
                "pigoune",
                "Image decoding is unavailable; imported images are only checked by their header"
            );
        }
        Self {
            context,
            decoder_works,
        }
    }

    fn preview_is_intact(&self, path: &Path) -> bool {
        match pigoune_core::container_preview(path) {
            Some(png) if self.decoder_works => {
                match self.context.block_on(decode(glycin::Loader::new_vec(png))) {
                    Ok(()) => true,
                    Err(error) => error.is_out_of_memory() || error.is_timeout(),
                }
            }
            _ => true,
        }
    }

    pub fn is_intact(&self, path: &Path) -> bool {
        if pigoune_core::is_photoshop_file(path) {
            return pigoune_core::photoshop_file_is_intact(path);
        }
        if pigoune_core::page_file(path).is_some() {
            return !matches!(
                crate::thumbnails::pages_picture(path, PROBE_PIXELS),
                Err(crate::page_renderer::PageProblem::Damaged)
            );
        }
        if pigoune_core::is_gimp_file(path) {
            return pigoune_core::gimp_file_is_intact(path);
        }
        if pigoune_core::container_format_of(path).is_some() {
            return self.preview_is_intact(path);
        }
        if !self.decoder_works {
            return true;
        }
        let mut loader = glycin::Loader::new(gio::File::for_path(path));
        loader.use_expose_base_dir(false);
        match self.context.block_on(decode(loader)) {
            Ok(()) => true,
            Err(error) => error.is_out_of_memory() || error.is_timeout(),
        }
    }
}

pub async fn decoder_works() -> bool {
    decode(glycin::Loader::new_vec(SAMPLE_PNG.to_vec()))
        .await
        .is_ok()
}

async fn decode(loader: glycin::Loader) -> Result<(), glycin::Error> {
    let mut image = loader.load().await?;
    if image.mime_type().as_str().starts_with(DRAWING_TYPE) {
        let small = glycin::FrameRequest::new().scale(PROBE_PIXELS, PROBE_PIXELS);
        return image.specific_frame(small).await.map(|_| ());
    }
    image.next_frame().await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::ImageCheck;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../pigoune-core/tests/fixtures")
            .join(name)
    }

    #[test]
    fn container_and_compressed_files_are_intact() {
        let check = ImageCheck::start();
        for name in [
            "gradient.kra",
            "gradient.ora",
            "lightweight.kra",
            "old-without-merged.ora",
            "modern.icns",
            "broken-legacy.icns",
            "legacy-rgb.icns",
        ] {
            assert!(check.is_intact(&fixture(name)), "{name}");
        }
    }

    #[test]
    fn texture_and_render_files_are_intact() {
        let check = ImageCheck::start();
        for name in [
            "texture-uncompressed.tga",
            "texture-rle.tga",
            "texture-gray.tga",
            "texture-dxt5.dds",
            "texture.qoi",
            "texture.exr",
        ] {
            assert!(check.is_intact(&fixture(name)), "{name}");
        }
    }

    #[test]
    fn a_texture_the_decoder_cannot_read_is_refused_like_any_image_that_cannot_be_shown() {
        let check = ImageCheck::start();

        assert!(!check.is_intact(&fixture("texture-raw.dds")));
    }

    #[test]
    fn complete_images_are_intact() {
        let check = ImageCheck::start();
        for name in [
            "dark-circle.svg",
            "red-dot.png",
            "blue-photo.jpg",
            "spinner.gif",
        ] {
            assert!(check.is_intact(&fixture(name)), "{name}");
        }
    }

    fn is_drawing_intact(name: &str, text: &str) -> bool {
        let drawing =
            std::env::temp_dir().join(format!("pigoune-{name}-{}.svg", std::process::id()));
        fs::write(&drawing, text).expect("drawing written");
        let intact = ImageCheck::start().is_intact(&drawing);
        fs::remove_file(&drawing).expect("drawing removed");
        intact
    }

    #[test]
    fn a_drawing_that_declares_a_huge_size_is_checked_at_a_small_one() {
        let started = std::time::Instant::now();

        assert!(is_drawing_intact(
            "huge",
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 65535 65535"><rect width="9" height="9"/></svg>"#
        ));
        assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
        assert!(!is_drawing_intact(
            "cut",
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 50 50"><rect width="9" "#
        ));
    }

    #[test]
    fn an_image_cut_in_half_is_not_intact() {
        let bytes = fs::read(fixture("blue-photo.jpg")).expect("fixture exists");
        let cut = std::env::temp_dir().join(format!("pigoune-cut-{}.jpg", std::process::id()));
        fs::write(&cut, &bytes[..bytes.len() / 2]).expect("cut image written");

        let intact = ImageCheck::start().is_intact(&cut);

        fs::remove_file(&cut).expect("cut image removed");
        assert!(!intact);
    }
}
