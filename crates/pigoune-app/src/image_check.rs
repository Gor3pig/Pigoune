use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::thread;
use std::time::Duration;

use gtk::{gdk, glib};
use pigoune_core::JpegEnd;

const PROBE_PIXELS: u32 = 64;
const DECODER_RESTART: Duration = Duration::from_millis(100);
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
        let loader = match pigoune_core::icon_file_picture_to_unwrap(path) {
            Some(picture) => glycin::Loader::new_vec(picture),
            None => crate::thumbnails::loader_for(path),
        };
        match self.context.block_on(decode(loader)) {
            Ok(()) => self.has_all_its_pixels(path),
            Err(error) => error.is_out_of_memory() || error.is_timeout(),
        }
    }

    fn has_all_its_pixels(&self, path: &Path) -> bool {
        match pigoune_core::jpeg_end(path) {
            JpegEnd::Marked => true,
            JpegEnd::Cut => false,
            JpegEnd::Unsure([one_ending, another_ending]) => {
                let one = self.picture_of(one_ending);
                one.is_some() && one == self.picture_of(another_ending)
            }
        }
    }

    fn picture_of(&self, bytes: Vec<u8>) -> Option<u64> {
        self.context.block_on(async {
            let mut image = glycin::Loader::new_vec(bytes).load().await.ok()?;
            let texture = image.next_frame().await.ok()?.texture();
            let (pixels, stride) = gdk::TextureDownloader::new(&texture).download_bytes();
            let mut hasher = DefaultHasher::new();
            (pixels.as_ref(), stride).hash(&mut hasher);
            Some(hasher.finish())
        })
    }
}

pub struct ImageChecks {
    checks: Vec<ImageCheck>,
}

impl ImageChecks {
    pub fn start() -> Self {
        Self {
            checks: vec![ImageCheck::start()],
        }
    }

    pub fn are_intact(&mut self, files: &[&Path]) -> Vec<bool> {
        if let [file] = files {
            return vec![self.checks[0].is_intact(file)];
        }
        while self.checks.len() < files.len() {
            self.checks.push(ImageCheck::start());
        }
        let mut verdicts: Vec<bool> = thread::scope(|scope| {
            let running: Vec<_> = files
                .iter()
                .zip(&self.checks)
                .map(|(file, check)| scope.spawn(|| check.is_intact(file)))
                .collect();
            running
                .into_iter()
                .map(|check| check.join().unwrap_or(false))
                .collect()
        });
        let alone = &self.checks[0];
        let restart = || thread::sleep(DECODER_RESTART);
        check_refusals_alone(files, &mut verdicts, restart, |file| alone.is_intact(file));
        verdicts
    }
}

fn check_refusals_alone(
    files: &[&Path],
    verdicts: &mut [bool],
    let_the_decoder_restart: impl Fn(),
    mut is_intact: impl FnMut(&Path) -> bool,
) {
    let mut follows_a_refusal = true;
    for (file, verdict) in files.iter().zip(verdicts).filter(|(_, verdict)| !**verdict) {
        if follows_a_refusal {
            let_the_decoder_restart();
        }
        *verdict = is_intact(file);
        follows_a_refusal = !*verdict;
    }
}

pub async fn decoder_works() -> bool {
    decode(glycin::Loader::new_vec(SAMPLE_PNG.to_vec()))
        .await
        .is_ok()
}

async fn decode(loader: glycin::Loader) -> Result<(), glycin::Error> {
    let mut image = loader.load().await?;
    image.next_frame().await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::{ImageCheck, ImageChecks, check_refusals_alone};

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

    #[test]
    fn an_icon_is_intact_with_or_without_transparency() {
        let check = ImageCheck::start();
        for name in [
            "icon-without-transparency.ico",
            "icon-palette.ico",
            "icon-gray.ico",
            "icon-with-transparency.ico",
        ] {
            assert!(check.is_intact(&fixture(name)), "{name}");
        }
    }

    #[test]
    fn an_icon_whose_picture_is_cut_is_not_intact() {
        let mut icon = fs::read(fixture("icon-gray.ico")).expect("fixture exists");
        let end_of_pixels = icon.len() - 24;
        icon[end_of_pixels..].fill(0);
        let file = std::env::temp_dir().join(format!("pigoune-cut-{}.ico", std::process::id()));
        fs::write(&file, icon).expect("written");

        assert!(!ImageCheck::start().is_intact(&file));

        fs::remove_file(&file).expect("removed");
    }

    #[test]
    fn a_photo_with_unusual_camera_notes_is_intact_and_upright() {
        let photo = fixture("camera-notes.jpg");
        assert!(ImageCheck::start().is_intact(&photo));

        let size = gtk::glib::MainContext::new().block_on(async {
            let image = glycin::Loader::new(gtk::gio::File::for_path(&photo))
                .load()
                .await
                .expect("the photo is read");
            (image.details().width(), image.details().height())
        });
        assert_eq!(size, (12, 24), "the photo is turned as the camera asked");
    }

    #[test]
    fn a_photo_cut_while_it_was_downloaded_is_not_intact_wherever_it_was_cut() {
        let bytes = fs::read(fixture("woven-photo.jpg")).expect("fixture exists");
        let file = std::env::temp_dir().join(format!("pigoune-woven-{}.jpg", std::process::id()));
        let check = ImageCheck::start();
        let is_intact = |bytes: &[u8]| {
            fs::write(&file, bytes).expect("written");
            check.is_intact(&file)
        };
        let end = bytes.len() - 2;

        assert!(is_intact(&bytes));
        assert!(is_intact(&bytes[..end]), "only the end marker is missing");
        assert!(is_intact(&[&bytes[..], b"added by a site"].concat()));
        for percent in [40, 60, 80, 97] {
            let cut = &bytes[..bytes.len() * percent / 100];
            assert!(!is_intact(cut), "cut at {percent}%");
            let reserved = [cut, &vec![0; bytes.len() - cut.len()]].concat();
            assert!(!is_intact(&reserved), "never filled after {percent}%");
        }

        fs::remove_file(&file).expect("removed");
    }

    #[test]
    fn a_damaged_image_never_condemns_the_ones_checked_with_it() {
        let files = ["damaged", "one", "two", "fine"].map(Path::new);
        let mut verdicts = [false, false, false, true];
        let mut checked = Vec::new();
        let decoder_runs = Cell::new(false);

        check_refusals_alone(
            &files,
            &mut verdicts,
            || decoder_runs.set(true),
            |file| {
                checked.push(file.to_path_buf());
                decoder_runs.replace(file != Path::new("damaged")) && file != Path::new("damaged")
            },
        );

        assert_eq!(verdicts, [false, true, true, true]);
        assert_eq!(checked, ["damaged", "one", "two"].map(PathBuf::from));
    }

    #[test]
    fn images_checked_together_each_keep_their_own_verdict() {
        let files = [
            fixture("woven-photo.jpg"),
            fixture("texture-raw.dds"),
            fixture("red-dot.png"),
            fixture("gradient.kra"),
        ];
        let files: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
        let mut checks = ImageChecks::start();
        for _ in 0..5 {
            assert_eq!(checks.are_intact(&files), [true, false, true, true]);
        }
        assert_eq!(checks.are_intact(&files[1..2]), [false]);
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
