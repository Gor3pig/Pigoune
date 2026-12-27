use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib};

use crate::image_conversion::{self, ConversionError};

pub const PNG_MIME_TYPE: &str = "image/png";

const PNG_SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";
const QUICK_PATIENCE: Duration = Duration::from_secs(15);
const NEVER_BLOCKS_A_READY_PIPE: usize = 4096;
const PNG_HEADER_LENGTH: usize = 33;
const SRGB_CHUNK: [u8; 13] = *b"\0\0\0\x01sRGB\0\xae\xce\x1c\xe9";

const LOSSLESS_AS_QUICK_PNG: [gdk::MemoryFormat; 16] = [
    gdk::MemoryFormat::B8g8r8a8Premultiplied,
    gdk::MemoryFormat::A8r8g8b8Premultiplied,
    gdk::MemoryFormat::R8g8b8a8Premultiplied,
    gdk::MemoryFormat::A8b8g8r8Premultiplied,
    gdk::MemoryFormat::B8g8r8a8,
    gdk::MemoryFormat::A8r8g8b8,
    gdk::MemoryFormat::R8g8b8a8,
    gdk::MemoryFormat::A8b8g8r8,
    gdk::MemoryFormat::R8g8b8,
    gdk::MemoryFormat::B8g8r8,
    gdk::MemoryFormat::B8g8r8x8,
    gdk::MemoryFormat::X8r8g8b8,
    gdk::MemoryFormat::R8g8b8x8,
    gdk::MemoryFormat::X8b8g8r8,
    gdk::MemoryFormat::G8a8,
    gdk::MemoryFormat::G8,
];

mod imp {
    use std::cell::OnceCell;
    use std::future::Future;
    use std::path::PathBuf;
    use std::pin::Pin;

    use gtk::gdk::subclass::prelude::*;

    use super::{PNG_MIME_TYPE, gdk, gio, glib, written_png};

    #[derive(Default)]
    pub struct PictureProvider {
        pub picture: OnceCell<gdk::Texture>,
        pub file: OnceCell<PathBuf>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PictureProvider {
        const NAME: &'static str = "PigounePictureProvider";
        type Type = super::PictureProvider;
        type ParentType = gdk::ContentProvider;
    }

    impl ObjectImpl for PictureProvider {}

    impl ContentProviderImpl for PictureProvider {
        fn formats(&self) -> gdk::ContentFormats {
            gdk::ContentFormats::new(&[PNG_MIME_TYPE])
        }

        fn write_mime_type_future(
            &self,
            mime_type: &str,
            stream: &gio::OutputStream,
            io_priority: glib::Priority,
        ) -> Pin<Box<dyn Future<Output = Result<(), glib::Error>> + 'static>> {
            match self.picture.get() {
                Some(picture) if mime_type == PNG_MIME_TYPE => Box::pin(written_png(
                    picture.clone(),
                    self.file.get().cloned(),
                    stream.clone(),
                    io_priority,
                )),
                _ => self.parent_write_mime_type_future(mime_type, stream, io_priority),
            }
        }
    }
}

glib::wrapper! {
    pub struct PictureProvider(ObjectSubclass<imp::PictureProvider>)
        @extends gdk::ContentProvider;
}

impl PictureProvider {
    pub fn for_picture(picture: &gdk::Texture) -> Option<Self> {
        if !keeps_every_color(picture) {
            return None;
        }
        let provider: Self = glib::Object::new();
        provider.imp().picture.set(picture.clone()).ok()?;
        Some(provider)
    }
}

pub fn offered_picture(picture: &gdk::Texture) -> gdk::ContentProvider {
    offered(picture, None)
}

pub fn offered_picture_of(picture: &gdk::Texture, file: &Path) -> gdk::ContentProvider {
    offered(picture, Some(file))
}

fn offered(picture: &gdk::Texture, file: Option<&Path>) -> gdk::ContentProvider {
    let texture = gdk::ContentProvider::for_value(&picture.to_value());
    let Some(quick) = PictureProvider::for_picture(picture) else {
        return texture;
    };
    if let Some(file) = file {
        let _ = quick.imp().file.set(file.to_path_buf());
    }
    gdk::ContentProvider::new_union(&[quick.upcast(), texture])
}

async fn png_of_the_file(file: Option<PathBuf>) -> Option<glib::Bytes> {
    let file = file?;
    gio::spawn_blocking(move || {
        let mut file = fs::File::open(file).ok()?;
        let mut png = PNG_SIGNATURE.to_vec();
        file.read_exact(&mut png).ok()?;
        if png != PNG_SIGNATURE {
            return None;
        }
        file.read_to_end(&mut png).ok()?;
        let png = pigoune_core::png_without_notes(&png)?;
        Some(glib::Bytes::from_owned(png))
    })
    .await
    .ok()
    .flatten()
}

fn keeps_every_color(picture: &gdk::Texture) -> bool {
    LOSSLESS_AS_QUICK_PNG.contains(&picture.format())
        && picture.color_state().equivalent(&gdk::ColorState::srgb())
}

async fn written_png(
    picture: gdk::Texture,
    file: Option<PathBuf>,
    stream: gio::OutputStream,
    io_priority: glib::Priority,
) -> Result<(), glib::Error> {
    if let Some(png) = png_of_the_file(file).await {
        return write_in_pieces(&png, &stream, io_priority).await;
    }
    let encoding = image_conversion::quick_png_bytes(&picture);
    let quick = encoded_within(QUICK_PATIENCE, encoding).await;
    let png = quick_or_usual(quick, picture).await?;
    write_in_pieces(&png, &stream, io_priority).await
}

async fn encoded_within(
    patience: Duration,
    encoding: impl Future<Output = Result<Vec<u8>, ConversionError>>,
) -> Option<Vec<u8>> {
    glib::future_with_timeout(patience, encoding)
        .await
        .ok()?
        .ok()
}

async fn quick_or_usual(
    quick: Option<Vec<u8>>,
    picture: gdk::Texture,
) -> Result<glib::Bytes, glib::Error> {
    if let Some(png) = quick {
        return Ok(glib::Bytes::from_owned(labelled_as_srgb(png)));
    }
    gio::spawn_blocking(move || picture.save_to_png_bytes())
        .await
        .map_err(|_| glib::Error::new(gio::IOErrorEnum::Failed, "The picture cannot be written"))
}

fn labelled_as_srgb(mut png: Vec<u8>) -> Vec<u8> {
    if png.len() > PNG_HEADER_LENGTH {
        png.splice(PNG_HEADER_LENGTH..PNG_HEADER_LENGTH, SRGB_CHUNK);
    }
    png
}

async fn write_in_pieces(
    png: &glib::Bytes,
    stream: &gio::OutputStream,
    io_priority: glib::Priority,
) -> Result<(), glib::Error> {
    for piece in pieces_of(png) {
        stream
            .write_all_future(piece, io_priority)
            .await
            .map_err(|(_, error)| error)?;
    }
    Ok(())
}

fn pieces_of(png: &glib::Bytes) -> impl Iterator<Item = glib::Bytes> {
    (0..png.len())
        .step_by(NEVER_BLOCKS_A_READY_PIPE)
        .map(|start| {
            let end = png.len().min(start + NEVER_BLOCKS_A_READY_PIPE);
            glib::Bytes::from_bytes(png, start..end)
        })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::time::Duration;

    use gtk::prelude::*;
    use gtk::{gdk, gio, glib};

    use super::{
        LOSSLESS_AS_QUICK_PNG, PNG_MIME_TYPE, PictureProvider, SRGB_CHUNK, encoded_within,
        labelled_as_srgb, offered_picture, pieces_of, quick_or_usual, write_in_pieces, written_png,
    };
    use crate::image_conversion::{ConversionError, quick_png_bytes};

    const SIDE: i32 = 32;
    const DEPTH_AND_KIND: std::ops::Range<usize> = 24..26;

    fn picture(format: gdk::MemoryFormat, colors: &gdk::ColorState) -> gdk::Texture {
        let side = usize::try_from(SIDE).expect("small");
        let stride = side * 16;
        let mut grain = 7_u32;
        let pixels: Vec<u8> = (0..side * stride)
            .map(|_| {
                grain = grain.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                grain.to_be_bytes()[0]
            })
            .collect();
        gdk::MemoryTextureBuilder::new()
            .set_width(SIDE)
            .set_height(SIDE)
            .set_format(format)
            .set_stride(stride)
            .set_bytes(Some(&glib::Bytes::from_owned(pixels)))
            .set_color_state(colors)
            .build()
    }

    fn usual(format: gdk::MemoryFormat) -> gdk::Texture {
        picture(format, &gdk::ColorState::srgb())
    }

    fn translucent() -> gdk::Texture {
        usual(gdk::MemoryFormat::R8g8b8a8)
    }

    fn in_a_context<T>(work: impl Future<Output = T>) -> T {
        let context = glib::MainContext::new();
        context
            .with_thread_default(|| context.block_on(work))
            .expect("context available")
    }

    fn pixels_of(texture: &gdk::Texture) -> Vec<u8> {
        let mut downloader = gdk::TextureDownloader::new(texture);
        downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
        downloader.download_bytes().0.to_vec()
    }

    fn decoded(png: &glib::Bytes) -> Vec<u8> {
        pixels_of(&gdk::Texture::from_bytes(png).expect("a PNG"))
    }

    fn written(texture: &gdk::Texture) -> glib::Bytes {
        written_from(texture, None)
    }

    fn written_from(texture: &gdk::Texture, file: Option<PathBuf>) -> glib::Bytes {
        let stream = gio::MemoryOutputStream::new_resizable();
        let output = stream.clone().upcast();
        in_a_context(written_png(
            texture.clone(),
            file,
            output,
            glib::Priority::DEFAULT,
        ))
        .expect("written");
        assert!(!stream.is_closed(), "the receiver closes its own stream");
        stream.close(gio::Cancellable::NONE).expect("closed");
        stream.steal_as_bytes()
    }

    #[test]
    fn a_picture_is_written_the_quick_way() {
        let texture = translucent();
        let quick = in_a_context(quick_png_bytes(&texture)).expect("encoded");

        assert_eq!(written(&texture), labelled_as_srgb(quick));
    }

    #[test]
    fn a_png_file_is_given_as_it_is_without_its_notes() {
        let texture = translucent();
        let file = std::env::temp_dir().join(format!("pigoune-given-{}.png", std::process::id()));
        let png = texture.save_to_png_bytes();
        let note = b"\0\0\0\x03tEXtA\0B\0\0\0\0";
        fs::write(&file, [&png[..33], note, &png[33..]].concat()).expect("written");

        assert_eq!(written_from(&texture, Some(file.clone())), png);

        fs::write(&file, &png[..png.len() / 2]).expect("written");
        let encoded = written(&texture);
        assert_eq!(written_from(&texture, Some(file.clone())), encoded, "cut");
        fs::remove_file(&file).expect("removed");
        assert_eq!(written_from(&texture, Some(file)), encoded, "gone");
    }

    #[test]
    fn every_quick_picture_is_the_one_the_toolkit_would_have_written() {
        for format in LOSSLESS_AS_QUICK_PNG {
            let texture = usual(format);
            assert!(PictureProvider::for_picture(&texture).is_some());
            let (quick, usual) = (written(&texture), texture.save_to_png_bytes());

            assert!(decoded(&quick) == decoded(&usual), "pixels of {format:?}");
            assert_eq!(
                quick[DEPTH_AND_KIND], usual[DEPTH_AND_KIND],
                "depth and kind of {format:?}"
            );
            for png in [&quick, &usual] {
                assert!(
                    png.windows(SRGB_CHUNK.len()).any(|part| part == SRGB_CHUNK),
                    "label of {format:?}"
                );
            }
        }
    }

    fn receiver(orders: &str) -> gio::Subprocess {
        gio::Subprocess::newv(
            &["sh".as_ref(), "-c".as_ref(), orders.as_ref()],
            gio::SubprocessFlags::STDIN_PIPE,
        )
        .expect("a receiver")
    }

    #[test]
    fn a_picture_is_sent_whole_in_pieces_that_never_hold_the_window() {
        for length in [0, 1, 4096, 4097, 10_000] {
            let sent: Vec<u8> = (0..=u8::MAX).cycle().take(length).collect();
            let png = glib::Bytes::from(&sent);

            let pieces: Vec<glib::Bytes> = pieces_of(&png).collect();

            assert!(pieces.iter().all(|piece| piece.len() <= 4096));
            let received: Vec<u8> = pieces.iter().flat_map(|piece| piece.to_vec()).collect();
            assert_eq!(received, sent);
        }
    }

    #[test]
    fn a_receiver_that_reads_late_gets_everything() {
        let late = receiver("sleep 0.3; test $(wc -c) -eq 4194304");
        let pipe = late.stdin_pipe().expect("its input");
        let sent = glib::Bytes::from_owned(vec![7_u8; 4_194_304]);

        in_a_context(write_in_pieces(&sent, &pipe, glib::Priority::DEFAULT)).expect("written");
        pipe.close(gio::Cancellable::NONE).expect("closed");

        late.wait_check(gio::Cancellable::NONE)
            .expect("everything has arrived");
    }

    #[test]
    fn an_encoder_that_fails_or_never_answers_is_given_up() {
        let patience = Duration::from_millis(20);
        let silent = std::future::pending::<Result<Vec<u8>, ConversionError>>();
        let failing = std::future::ready(Err(ConversionError::EncodingFailed));

        assert_eq!(in_a_context(encoded_within(patience, silent)), None);
        assert_eq!(in_a_context(encoded_within(patience, failing)), None);
    }

    #[test]
    fn only_a_png_is_written_the_quick_way() {
        let provider = PictureProvider::for_picture(&translucent()).expect("a usual picture");

        assert_eq!(provider.formats().mime_types(), [PNG_MIME_TYPE]);
    }

    #[test]
    fn a_picture_stays_offered_as_a_picture() {
        let fine = usual(gdk::MemoryFormat::R16g16b16a16);
        for (texture, is_quick) in [(translucent(), true), (fine, false)] {
            let formats = offered_picture(&texture).formats();

            assert!(formats.contains_type(gdk::Texture::static_type()));
            assert_eq!(formats.contain_mime_type(PNG_MIME_TYPE), is_quick);
        }
    }

    #[test]
    fn a_picture_that_cannot_be_written_the_quick_way_is_written_the_usual_way() {
        let texture = translucent();

        let pasted = in_a_context(quick_or_usual(None, texture.clone())).expect("written");

        assert_eq!(pasted, texture.save_to_png_bytes());
    }

    #[test]
    fn finer_colors_and_other_color_spaces_are_left_to_the_toolkit() {
        for format in [
            gdk::MemoryFormat::R16g16b16a16,
            gdk::MemoryFormat::R16g16b16,
            gdk::MemoryFormat::G16,
            gdk::MemoryFormat::R32g32b32a32Float,
        ] {
            assert!(PictureProvider::for_picture(&usual(format)).is_none());
        }
        let wide = picture(gdk::MemoryFormat::R8g8b8a8, &gdk::ColorState::rec2100_pq());
        assert!(PictureProvider::for_picture(&wide).is_none());
    }
}
