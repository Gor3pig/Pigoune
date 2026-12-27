use gtk::prelude::*;
use gtk::{gdk, gio, glib};

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug, Clone)]
pub struct NewPicture {
    pub texture: gdk::Texture,
    pub png: Option<glib::Bytes>,
}

impl From<gdk::Texture> for NewPicture {
    fn from(texture: gdk::Texture) -> Self {
        Self { texture, png: None }
    }
}

impl NewPicture {
    pub async fn of_bytes(bytes: glib::Bytes) -> Option<Self> {
        gio::spawn_blocking(move || Self::decoded(&bytes))
            .await
            .ok()?
    }

    fn decoded(bytes: &glib::Bytes) -> Option<Self> {
        let texture = gdk::Texture::from_bytes(bytes).ok()?;
        let png = pigoune_core::png_without_notes(bytes).map(glib::Bytes::from_owned);
        Some(Self { texture, png })
    }
}

pub fn is_a_png(bytes: &[u8]) -> bool {
    bytes.starts_with(PNG_SIGNATURE)
}

pub fn copied_at_once(texture: &gdk::Texture) -> glib::Bytes {
    if texture.color_state().equivalent(&gdk::ColorState::srgb()) {
        texture.save_to_tiff_bytes()
    } else {
        texture.save_to_png_bytes()
    }
}
