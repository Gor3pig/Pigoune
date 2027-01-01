use std::path::Path;

use glycin::config::MimeType;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use pigoune_core::{Dimensions, RgbaImage, fitted_within};

use crate::desktop_frame::Frame;
use crate::export_size::{self, CustomSize, Framing, ScreenSize};
use crate::icon_sides::IconSides;
use crate::thumbnails;
use crate::wallpaper_framing::{self, BLUR_BRIGHTNESS, BLUR_SHARE, Backdrop, Look};
use crate::zoom_math::Size;

const RGBA_CHANNELS: usize = 4;
const RGB_CHANNELS: usize = 3;
const OPAQUE: u16 = 255;
const DEFAULT_QUALITY: u8 = 90;
const QUICK_COMPRESSION: u8 = 20;
const WHITE: [u8; 3] = [255, 255, 255];
const BLACK: [u8; 3] = [0, 0, 0];
const BLUR_REDUCTION: u32 = 8;
const BLURRED_SIDE: u32 = 256;
const BLURRED_PARTS: u32 = 20;
pub const COPY_SIDE: u32 = 2560;
pub const SECOND_SIDE: u32 = 3840;
const COPY_QUALITY: u8 = 90;
const LARGEST_EXACT_COPY: usize = 4 * 1024 * 1024;
const LARGEST_TILE_SCREENS: u64 = 4;
const LARGEST_WALLPAPER_SOURCE: f64 = 8192.0;
const LONGEST_TILE: f64 = 1_000_000.0;
const WITH_TRANSPARENCY: [gdk::MemoryFormat; 7] = [
    gdk::MemoryFormat::B8g8r8a8Premultiplied,
    gdk::MemoryFormat::A8r8g8b8Premultiplied,
    gdk::MemoryFormat::R8g8b8a8Premultiplied,
    gdk::MemoryFormat::B8g8r8a8,
    gdk::MemoryFormat::A8r8g8b8,
    gdk::MemoryFormat::R8g8b8a8,
    gdk::MemoryFormat::A8b8g8r8,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetFormat {
    Png,
    Jpeg,
    Webp,
    Avif,
    Ico,
}

impl TargetFormat {
    pub const ALL: [Self; 5] = [Self::Png, Self::Jpeg, Self::Webp, Self::Avif, Self::Ico];

    pub fn name(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Webp => "WebP",
            Self::Avif => "AVIF",
            Self::Ico => "ICO",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Avif => "avif",
            Self::Ico => "ico",
        }
    }

    pub fn has_quality(self) -> bool {
        matches!(self, Self::Jpeg | Self::Avif)
    }

    pub fn keeps_transparency(self) -> bool {
        self != Self::Jpeg
    }

    fn mime_type(self) -> MimeType {
        match self {
            Self::Png => MimeType::PNG,
            Self::Jpeg => MimeType::JPEG,
            Self::Webp => MimeType::WEBP,
            Self::Avif => MimeType::AVIF,
            Self::Ico => MimeType::ICO,
        }
    }
}

#[derive(Clone, Copy)]
struct PixelLayout {
    downloaded: gdk::MemoryFormat,
    encoded: glycin::MemoryFormat,
    channels: usize,
}

impl PixelLayout {
    const RGBA: Self = Self {
        downloaded: gdk::MemoryFormat::R8g8b8a8,
        encoded: glycin::MemoryFormat::R8g8b8a8,
        channels: RGBA_CHANNELS,
    };
    const RGB: Self = Self {
        downloaded: gdk::MemoryFormat::R8g8b8,
        encoded: glycin::MemoryFormat::R8g8b8,
        channels: RGB_CHANNELS,
    };
    const GRAY_ALPHA: Self = Self {
        downloaded: gdk::MemoryFormat::G8a8,
        encoded: glycin::MemoryFormat::G8a8,
        channels: 2,
    };
    const GRAY: Self = Self {
        downloaded: gdk::MemoryFormat::G8,
        encoded: glycin::MemoryFormat::G8,
        channels: 1,
    };

    fn closest_to(format: gdk::MemoryFormat) -> Self {
        match format {
            gdk::MemoryFormat::R8g8b8
            | gdk::MemoryFormat::B8g8r8
            | gdk::MemoryFormat::B8g8r8x8
            | gdk::MemoryFormat::X8r8g8b8
            | gdk::MemoryFormat::R8g8b8x8
            | gdk::MemoryFormat::X8b8g8r8 => Self::RGB,
            gdk::MemoryFormat::G8a8 => Self::GRAY_ALPHA,
            gdk::MemoryFormat::G8 => Self::GRAY,
            _ => Self::RGBA,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConversionSettings {
    pub format: TargetFormat,
    pub quality: u8,
    pub background: [u8; 3],
    pub custom: CustomSize,
    pub screen: Option<ScreenSize>,
    pub keep_transparency: bool,
    pub icon_sides: IconSides,
    pub several_sizes: bool,
    pub keeps_small_ones: bool,
}

impl ConversionSettings {
    pub fn target(&self, natural: (u32, u32), is_vector: bool) -> (u32, u32) {
        let target = self.custom.target(natural);
        let is_enlarged = target.0 > natural.0 || target.1 > natural.1;
        if self.keeps_small_ones && is_enlarged && !is_vector {
            natural
        } else {
            target
        }
    }

    fn makes_several_files(&self) -> bool {
        self.several_sizes && self.format == TargetFormat::Png && self.screen.is_none()
    }

    fn is_transparent(&self) -> bool {
        self.format.keeps_transparency() && self.keep_transparency
    }
}

impl Default for ConversionSettings {
    fn default() -> Self {
        Self {
            format: TargetFormat::Png,
            quality: DEFAULT_QUALITY,
            background: WHITE,
            custom: CustomSize::default(),
            screen: None,
            keep_transparency: true,
            icon_sides: IconSides::default(),
            several_sizes: false,
            keeps_small_ones: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversionError {
    Unreadable,
    TooSmallForIcon,
    TooLarge,
    EncodingFailed,
}

pub struct Source<'a> {
    pub file: &'a Path,
    pub is_vector: bool,
    pub natural: (u32, u32),
    pub drawn_shape: Option<(u32, u32)>,
    pub still: Option<gdk::Texture>,
}

impl Source<'_> {
    fn natural_size(&self) -> (u32, u32) {
        self.still
            .as_ref()
            .and_then(|still| {
                Some((
                    u32::try_from(still.width()).ok()?,
                    u32::try_from(still.height()).ok()?,
                ))
            })
            .unwrap_or(self.natural)
    }
}

pub fn undistorted_size(recorded: (u32, u32), decoded: (u32, u32)) -> (u32, u32) {
    let across = u64::from(recorded.0) * u64::from(decoded.1);
    let down = u64::from(recorded.1) * u64::from(decoded.0);
    let rounding = u64::from(recorded.0) + u64::from(recorded.1);
    let is_turned = recorded.0 != recorded.1 && decoded == (recorded.1, recorded.0);
    if is_turned || across.abs_diff(down) > rounding {
        decoded
    } else {
        recorded
    }
}

pub struct Converted {
    pub bytes: Vec<u8>,
    pub name_suffix: Option<String>,
}

pub async fn convert_to_files(
    source: &Source<'_>,
    settings: ConversionSettings,
) -> Result<Vec<Converted>, ConversionError> {
    if !settings.makes_several_files() {
        return Ok(vec![convert(source, settings).await?]);
    }
    let mut files = Vec::new();
    for (_, image) in pictures_of_each_side(source, settings).await? {
        let name_suffix = Some(format!("{}x{}", image.width(), image.height()));
        files.push(Converted {
            bytes: encode(image, settings).await?,
            name_suffix,
        });
    }
    Ok(files)
}

pub async fn convert(
    source: &Source<'_>,
    settings: ConversionSettings,
) -> Result<Converted, ConversionError> {
    if settings.format == TargetFormat::Ico {
        return Ok(Converted {
            bytes: icon(source, settings).await?,
            name_suffix: None,
        });
    }
    let recorded = source.natural_size();
    let decoded = if source.is_vector {
        None
    } else {
        Some(load(source, recorded.0.max(recorded.1)).await?)
    };
    let natural = decoded.as_ref().map_or(recorded, |image| {
        undistorted_size(recorded, (image.width(), image.height()))
    });
    let (image, target) = if let Some(screen) = settings.screen {
        if export_size::exceeds_limit(screen.scaled(natural), natural) {
            return Err(ConversionError::TooLarge);
        }
        (
            framed_image(source, decoded, screen, natural).await?,
            (screen.width, screen.height),
        )
    } else {
        let target = settings.target(natural, source.is_vector);
        if export_size::exceeds_limit(target, natural) {
            return Err(ConversionError::TooLarge);
        }
        (sized_image(source, decoded, target).await?, target)
    };
    let name_suffix = (target != natural).then(|| format!("{}x{}", target.0, target.1));
    Ok(Converted {
        bytes: encode(image, settings).await?,
        name_suffix,
    })
}

async fn pictures_of_each_side(
    source: &Source<'_>,
    settings: ConversionSettings,
) -> Result<Vec<(u32, RgbaImage)>, ConversionError> {
    let original = if source.is_vector {
        None
    } else {
        {
            let (width, height) = source.natural_size();
            Some(load(source, width.max(height)).await?)
        }
    };
    let mut pictures = Vec::new();
    for side in settings.icon_sides.sides() {
        let image = match &original {
            Some(original) if original.width().max(original.height()) < side => continue,
            Some(original) => shrunk(original.clone(), side).await?,
            None => load(source, side).await?,
        };
        pictures.push((side, image));
    }
    if pictures.is_empty() {
        return Err(ConversionError::TooSmallForIcon);
    }
    Ok(pictures)
}

async fn icon(
    source: &Source<'_>,
    settings: ConversionSettings,
) -> Result<Vec<u8>, ConversionError> {
    let mut pictures = Vec::new();
    for (side, image) in pictures_of_each_side(source, settings).await? {
        let png = icon_png(image.centered_on_square(side), settings).await?;
        pictures.push((
            Dimensions::new(side, side).ok_or(ConversionError::EncodingFailed)?,
            png,
        ));
    }
    let parts: Vec<(Dimensions, &[u8])> = pictures
        .iter()
        .map(|(size, png)| (*size, png.as_slice()))
        .collect();
    pigoune_core::icon_from_pngs(&parts).ok_or(ConversionError::EncodingFailed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lifetime {
    Kept,
    Passing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallpaperStep {
    Loading,
    Framing,
    Saving,
}

pub async fn wallpaper(
    source: &Source<'_>,
    place: impl Fn((u32, u32)) -> Frame,
    screen: (u32, u32),
    look: Look,
    lifetime: Lifetime,
    on_step: impl Fn(WallpaperStep),
) -> Result<Vec<u8>, ConversionError> {
    on_step(WallpaperStep::Loading);
    let planned = place(source.natural);
    let vector_side = whole_side(planned.width.max(planned.height));
    let loaded = load(source, vector_side).await?;
    let image = if source.is_vector {
        planned
    } else {
        place(undistorted_size(
            source.natural,
            (loaded.width(), loaded.height()),
        ))
    };
    let backdrop = look.backdrop;
    let loaded = if look.mirrored {
        aside(move || loaded.mirrored()).await?
    } else {
        loaded
    };
    on_step(WallpaperStep::Framing);
    let canvas = match backdrop {
        Backdrop::Mosaic => mosaic(&loaded, image, screen).await?,
        Backdrop::Color(_) | Backdrop::Gradient(..) | Backdrop::Blur => {
            let behind = match backdrop {
                Backdrop::Blur => blurred_backdrop(&loaded, screen).await?,
                Backdrop::Gradient(start, end, angle) => {
                    RgbaImage::linear_gradient(screen.0, screen.1, (start, end), f64::from(angle))
                }
                Backdrop::Color(_) | Backdrop::Mosaic => blank(screen)?,
            };
            framed_over(&loaded, image, screen, &behind).await?
        }
    };
    let background = match backdrop {
        Backdrop::Color(color) => color,
        Backdrop::Gradient(..) | Backdrop::Blur | Backdrop::Mosaic => BLACK,
    };
    let solid = RgbaImage::linear_gradient(screen.0, screen.1, (background, background), 0.0);
    let darkness = look.darkness;
    let canvas = aside(move || {
        let opaque = canvas.placed_over(&solid, 0, 0);
        if darkness > 0.0 {
            opaque.dimmed(1.0 - darkness)
        } else {
            opaque
        }
    })
    .await?;
    let settings = ConversionSettings {
        format: TargetFormat::Png,
        keep_transparency: false,
        background,
        ..ConversionSettings::default()
    };
    on_step(WallpaperStep::Saving);
    match lifetime {
        Lifetime::Kept => encode(canvas, settings).await,
        Lifetime::Passing => {
            encode_with(canvas, settings, |creator| {
                let _ = creator.set_encoding_compression(QUICK_COMPRESSION);
            })
            .await
        }
    }
}

fn blank(screen: (u32, u32)) -> Result<RgbaImage, ConversionError> {
    Ok(RgbaImage::new(1, 1, vec![0; RGBA_CHANNELS])
        .ok_or(ConversionError::EncodingFailed)?
        .placed_on(screen.0, screen.1, screen.0, screen.1))
}

async fn framed_over(
    loaded: &RgbaImage,
    image: Frame,
    screen: (u32, u32),
    behind: &RgbaImage,
) -> Result<RgbaImage, ConversionError> {
    let Some(part) =
        wallpaper_framing::visible_part((loaded.width(), loaded.height()), image, screen)
    else {
        return Ok(behind.clone());
    };
    let (left, top, width, height) = part.source;
    let (target_left, target_top, target_width, target_height) = part.target;
    let cut = loaded.cropped(left, top, width, height);
    let sized = resized(cut, target_width, target_height).await?;
    Ok(sized.placed_over(behind, target_left, target_top))
}

async fn mosaic(
    loaded: &RgbaImage,
    image: Frame,
    screen: (u32, u32),
) -> Result<RgbaImage, ConversionError> {
    let image = on_whole_pixels(image);
    let (tile_width, tile_height) = (side_of_a_tile(image.width), side_of_a_tile(image.height));
    let screen_area = u64::from(screen.0) * u64::from(screen.1);
    if u64::from(tile_width) * u64::from(tile_height) > screen_area * LARGEST_TILE_SCREENS {
        return repeated(loaded, image, screen).await;
    }
    let tile = resized(loaded.clone(), tile_width, tile_height).await?;
    let (left, top) = (offset_of_a_tile(image.x), offset_of_a_tile(image.y));
    aside(move || tile.tiled(screen.0, screen.1, left, top)).await
}

fn on_whole_pixels(image: Frame) -> Frame {
    Frame {
        x: image.x.round().clamp(-LONGEST_TILE, LONGEST_TILE),
        y: image.y.round().clamp(-LONGEST_TILE, LONGEST_TILE),
        width: image.width.round().clamp(1.0, LONGEST_TILE),
        height: image.height.round().clamp(1.0, LONGEST_TILE),
    }
}

async fn repeated(
    loaded: &RgbaImage,
    image: Frame,
    screen: (u32, u32),
) -> Result<RgbaImage, ConversionError> {
    let mut canvas = blank(screen)?;
    for y in starts_on_the_screen(image.y, image.height, screen.1) {
        for x in starts_on_the_screen(image.x, image.width, screen.0) {
            canvas = framed_over(loaded, Frame { x, y, ..image }, screen, &canvas).await?;
        }
    }
    Ok(canvas)
}

fn starts_on_the_screen(origin: f64, length: f64, screen: u32) -> impl Iterator<Item = f64> {
    let first = origin.rem_euclid(length) - length;
    std::iter::successors(Some(first), move |start| Some(start + length))
        .skip_while(move |start| start + length <= 0.0)
        .take_while(move |start| *start < f64::from(screen))
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the offset is already whole and within the longest tile"
)]
fn offset_of_a_tile(value: f64) -> i64 {
    value as i64
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the side is already whole and within the longest tile"
)]
fn side_of_a_tile(value: f64) -> u32 {
    value as u32
}

async fn blurred_backdrop(
    loaded: &RgbaImage,
    screen: (u32, u32),
) -> Result<RgbaImage, ConversionError> {
    let texture = Size {
        width: f64::from(loaded.width()),
        height: f64::from(loaded.height()),
    };
    let screen_size = Size {
        width: f64::from(screen.0),
        height: f64::from(screen.1),
    };
    let cover =
        wallpaper_framing::Framing::filling(texture, screen_size).image_rect(texture, screen_size);
    let part = wallpaper_framing::visible_part((loaded.width(), loaded.height()), cover, screen)
        .ok_or(ConversionError::EncodingFailed)?;
    let (left, top, width, height) = part.source;
    let small = resized(
        loaded.cropped(left, top, width, height),
        (screen.0 / BLUR_REDUCTION).max(1),
        (screen.1 / BLUR_REDUCTION).max(1),
    )
    .await?;
    let radius = whole_side(screen_size.width * BLUR_SHARE / f64::from(BLUR_REDUCTION));
    let blurred = aside(move || small.blurred(radius).dimmed(BLUR_BRIGHTNESS)).await?;
    resized(blurred, screen.0, screen.1).await
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the side is rounded and clamped to the largest drawn side"
)]
fn whole_side(value: f64) -> u32 {
    value.round().clamp(1.0, LARGEST_WALLPAPER_SOURCE) as u32
}

async fn framed_image(
    source: &Source<'_>,
    decoded: Option<RgbaImage>,
    screen: ScreenSize,
    natural: (u32, u32),
) -> Result<RgbaImage, ConversionError> {
    let image = sized_image(source, decoded, screen.scaled(natural)).await?;
    aside(move || match screen.framing {
        Framing::Fill => image.cropped_to_center(screen.width, screen.height),
        Framing::Fit => image.centered_on(screen.width, screen.height),
    })
    .await
}

async fn sized_image(
    source: &Source<'_>,
    decoded: Option<RgbaImage>,
    (width, height): (u32, u32),
) -> Result<RgbaImage, ConversionError> {
    let image = match decoded {
        Some(image) => image,
        None => load(source, width.max(height)).await?,
    };
    if (image.width(), image.height()) == (width, height) {
        return Ok(image);
    }
    resized(image, width, height).await
}

async fn resized(image: RgbaImage, width: u32, height: u32) -> Result<RgbaImage, ConversionError> {
    aside(move || image.resized(width, height)).await
}

async fn aside<Outcome: Send + 'static>(
    work: impl FnOnce() -> Outcome + Send + 'static,
) -> Result<Outcome, ConversionError> {
    gio::spawn_blocking(work)
        .await
        .map_err(|_| ConversionError::EncodingFailed)
}

async fn shrunk(image: RgbaImage, side: u32) -> Result<RgbaImage, ConversionError> {
    let (width, height) = fitted_within(image.width(), image.height(), side);
    if (width, height) == (image.width(), image.height()) {
        return Ok(image);
    }
    resized(image, width, height).await
}

async fn load(source: &Source<'_>, vector_side: u32) -> Result<RgbaImage, ConversionError> {
    let texture = match &source.still {
        Some(still) => still.clone(),
        None => thumbnails::load_detailed(source.file, vector_side)
            .await
            .ok_or(ConversionError::Unreadable)?
            .drawing(source.drawn_shape),
    };
    aside(move || pixels_of(&texture)).await?
}

async fn encode(
    image: RgbaImage,
    settings: ConversionSettings,
) -> Result<Vec<u8>, ConversionError> {
    if settings.format == TargetFormat::Png {
        return aside(move || {
            let (width, height) = (image.width(), image.height());
            let (layout, pixels) = laid_out(image, settings);
            texture_of(width, height, layout, pixels).map(|texture| compact_png(&texture))
        })
        .await?;
    }
    encode_with(image, settings, |creator| {
        if settings.format.has_quality() {
            let _ = creator.set_encoding_quality(settings.quality);
        }
    })
    .await
}

async fn encode_with(
    image: RgbaImage,
    settings: ConversionSettings,
    adjust: impl FnOnce(&mut glycin::Creator),
) -> Result<Vec<u8>, ConversionError> {
    let size = (image.width(), image.height());
    let (layout, pixels) = aside(move || laid_out(image, settings)).await?;
    encode_frame(settings.format, size, layout.encoded, pixels, adjust).await
}

fn laid_out(image: RgbaImage, settings: ConversionSettings) -> (PixelLayout, Vec<u8>) {
    if settings.is_transparent() {
        (PixelLayout::RGBA, image.into_pixels())
    } else if settings.format.keeps_transparency() && settings.format != TargetFormat::Png {
        (
            PixelLayout::RGBA,
            opaque(image.pixels(), settings.background),
        )
    } else {
        (
            PixelLayout::RGB,
            flattened(image.pixels(), settings.background),
        )
    }
}

fn texture_of(
    width: u32,
    height: u32,
    layout: PixelLayout,
    pixels: Vec<u8>,
) -> Result<gdk::Texture, ConversionError> {
    let columns = usize::try_from(width).map_err(|_| ConversionError::TooLarge)?;
    let width = i32::try_from(width).map_err(|_| ConversionError::TooLarge)?;
    let height = i32::try_from(height).map_err(|_| ConversionError::TooLarge)?;
    Ok(gdk::MemoryTexture::new(
        width,
        height,
        layout.downloaded,
        &glib::Bytes::from_owned(pixels),
        columns * layout.channels,
    )
    .upcast())
}

fn compact_png(texture: &gdk::Texture) -> Vec<u8> {
    let compact = without_useless_transparency(texture);
    compact
        .as_ref()
        .unwrap_or(texture)
        .save_to_png_bytes()
        .to_vec()
}

fn without_useless_transparency(texture: &gdk::Texture) -> Option<gdk::Texture> {
    let is_plain = WITH_TRANSPARENCY.contains(&texture.format())
        && texture.color_state().equivalent(&gdk::ColorState::srgb());
    if !is_plain {
        return None;
    }
    let (width, height) = size_of(texture).ok()?;
    let rgba = straight_rgba(texture);
    let (pixels, _) = rgba.as_chunks::<RGBA_CHANNELS>();
    if pixels.iter().any(|[.., alpha]| *alpha != u8::MAX) {
        return None;
    }
    let mut rgb = Vec::with_capacity(pixels.len() * RGB_CHANNELS);
    for [red, green, blue, _] in pixels {
        rgb.extend_from_slice(&[*red, *green, *blue]);
    }
    texture_of(width, height, PixelLayout::RGB, rgb).ok()
}

async fn encode_frame(
    format: TargetFormat,
    (width, height): (u32, u32),
    memory_format: glycin::MemoryFormat,
    pixels: Vec<u8>,
    adjust: impl FnOnce(&mut glycin::Creator),
) -> Result<Vec<u8>, ConversionError> {
    let mut creator = glycin::Creator::new(format.mime_type())
        .await
        .map_err(|_| ConversionError::EncodingFailed)?;
    creator
        .add_frame(width, height, memory_format, pixels)
        .map_err(|_| ConversionError::EncodingFailed)?;
    adjust(&mut creator);
    let encoded = creator
        .create()
        .await
        .map_err(|_| ConversionError::EncodingFailed)?;
    Ok(encoded.data_full())
}

pub async fn png_bytes(texture: &gdk::Texture) -> Result<Vec<u8>, ConversionError> {
    let texture = texture.clone();
    aside(move || compact_png(&texture)).await
}

pub struct ReducedCopy {
    pub jpeg: Vec<u8>,
    pub average: [u8; 3],
}

pub async fn reduced_copy(texture: &gdk::Texture) -> Result<ReducedCopy, ConversionError> {
    let texture = texture.clone();
    let (small, average) = aside(move || {
        let image = pixels_of(&texture)?;
        let (width, height) = fitted_within(image.width(), image.height(), COPY_SIDE);
        let small = image.shrunk_to(width, height).over_color(WHITE);
        let average = small.average_color();
        Ok((small, average))
    })
    .await??;
    let settings = ConversionSettings {
        format: TargetFormat::Jpeg,
        quality: COPY_QUALITY,
        keep_transparency: false,
        background: WHITE,
        ..ConversionSettings::default()
    };
    Ok(ReducedCopy {
        jpeg: encode(small, settings).await?,
        average,
    })
}

pub async fn exact_copy(texture: &gdk::Texture) -> Result<(Vec<u8>, bool), ConversionError> {
    let texture = texture.clone();
    let (small, is_opaque) = aside(move || {
        let image = pixels_of(&texture)?;
        let (width, height) = fitted_within(image.width(), image.height(), SECOND_SIDE);
        let small = if (width, height) == (image.width(), image.height()) {
            image
        } else {
            image.shrunk_to(width, height)
        };
        let is_opaque = small
            .pixels()
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == u8::MAX);
        Ok((small, is_opaque))
    })
    .await??;
    let settings = |format| ConversionSettings {
        format,
        quality: COPY_QUALITY,
        keep_transparency: format == TargetFormat::Png,
        background: WHITE,
        ..ConversionSettings::default()
    };
    let png = encode(small.clone(), settings(TargetFormat::Png)).await?;
    if png.len() <= LARGEST_EXACT_COPY || !is_opaque {
        return Ok((png, true));
    }
    Ok((encode(small, settings(TargetFormat::Jpeg)).await?, false))
}

pub fn blurred(texture: &gdk::Texture) -> Option<gdk::Texture> {
    let image = pixels_of(texture).ok()?;
    let (width, height) = fitted_within(image.width(), image.height(), BLURRED_SIDE);
    let small = image.shrunk_to(width, height);
    let (width, height) = (small.width(), small.height());
    let backing = small.average_color();
    let blurred = small
        .over_color(backing)
        .blurred((width.max(height) / BLURRED_PARTS).max(1));
    texture_of(width, height, PixelLayout::RGBA, blurred.into_pixels()).ok()
}

pub async fn quick_png_bytes(texture: &gdk::Texture) -> Result<Vec<u8>, ConversionError> {
    let size = size_of(texture)?;
    let layout = PixelLayout::closest_to(texture.format());
    let texture = texture.clone();
    let pixels = aside(move || packed_pixels(&texture, layout)).await?;
    encode_frame(TargetFormat::Png, size, layout.encoded, pixels, |creator| {
        let _ = creator.set_encoding_compression(QUICK_COMPRESSION);
    })
    .await
}

fn size_of(texture: &gdk::Texture) -> Result<(u32, u32), ConversionError> {
    let width = u32::try_from(texture.width()).map_err(|_| ConversionError::Unreadable)?;
    let height = u32::try_from(texture.height()).map_err(|_| ConversionError::Unreadable)?;
    Ok((width, height))
}

fn pixels_of(texture: &gdk::Texture) -> Result<RgbaImage, ConversionError> {
    let (width, height) = size_of(texture)?;
    RgbaImage::new(width, height, straight_rgba(texture)).ok_or(ConversionError::Unreadable)
}

async fn icon_png(
    image: RgbaImage,
    settings: ConversionSettings,
) -> Result<Vec<u8>, ConversionError> {
    let size = (image.width(), image.height());
    let pixels = if settings.is_transparent() {
        image.into_pixels()
    } else {
        opaque(image.pixels(), settings.background)
    };
    let layout = PixelLayout::RGBA.encoded;
    encode_frame(TargetFormat::Png, size, layout, pixels, |_| ()).await
}

fn straight_rgba(texture: &gdk::Texture) -> Vec<u8> {
    packed_pixels(texture, PixelLayout::RGBA)
}

fn packed_pixels(texture: &gdk::Texture, layout: PixelLayout) -> Vec<u8> {
    let mut downloader = gdk::TextureDownloader::new(texture);
    downloader.set_format(layout.downloaded);
    let (bytes, stride) = downloader.download_bytes();
    let row_length = usize::try_from(texture.width()).unwrap_or(0) * layout.channels;
    let rows = usize::try_from(texture.height()).unwrap_or(0);
    let mut pixels = Vec::with_capacity(row_length * rows);
    for row in bytes.chunks(stride.max(1)) {
        pixels.extend_from_slice(&row[..row_length.min(row.len())]);
    }
    pixels
}

fn opaque(rgba: &[u8], background: [u8; 3]) -> Vec<u8> {
    flattened(rgba, background)
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|[red, green, blue]| [*red, *green, *blue, u8::MAX])
        .collect()
}

fn flattened(rgba: &[u8], background: [u8; 3]) -> Vec<u8> {
    rgba.as_chunks::<RGBA_CHANNELS>()
        .0
        .iter()
        .flat_map(|[red, green, blue, alpha]| {
            [
                blend(*red, background[0], *alpha),
                blend(*green, background[1], *alpha),
                blend(*blue, background[2], *alpha),
            ]
        })
        .collect()
}

fn blend(color: u8, background: u8, alpha: u8) -> u8 {
    let alpha = u16::from(alpha);
    let mixed = u16::from(color) * alpha + u16::from(background) * (OPAQUE - alpha);
    u8::try_from((mixed + OPAQUE / 2) / OPAQUE).unwrap_or(u8::MAX)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use gtk::prelude::*;
    use gtk::{gdk, glib};
    use pigoune_core::{Dimensions, RgbaImage};

    use super::{
        ConversionError, ConversionSettings, Converted, Lifetime, Source, TargetFormat, convert,
        convert_to_files, flattened, mosaic, png_bytes, quick_png_bytes, straight_rgba,
        undistorted_size, wallpaper,
    };
    use crate::desktop_frame::Frame;
    use crate::export_size::{CustomSize, Framing, ScreenSize, SizeUnit};
    use crate::icon_sides::IconSides;
    use crate::wallpaper_framing::{Backdrop, Look};

    const WHITE: [u8; 3] = [255, 255, 255];

    fn half_red_half_blue(width: u32, height: u32) -> RgbaImage {
        let pixels = (0..height)
            .flat_map(|_| 0..width)
            .flat_map(|x| {
                if x < width / 2 {
                    [255, 0, 0, 255]
                } else {
                    [0, 0, 255, 255]
                }
            })
            .collect();
        RgbaImage::new(width, height, pixels).expect("the image is valid")
    }

    fn mosaic_of(loaded: &RgbaImage, image: Frame) -> impl Fn(u32, u32) -> [u8; 4] {
        let context = glib::MainContext::new();
        let screen = (192, 108);
        let canvas = context
            .with_thread_default(|| context.block_on(mosaic(loaded, image, screen)))
            .expect("context available")
            .expect("the mosaic is drawn");
        move |x, y| {
            let start = ((y * 192 + x) * 4) as usize;
            canvas.pixels()[start..start + 4]
                .try_into()
                .expect("a pixel")
        }
    }

    #[test]
    fn a_mosaic_of_a_very_long_image_keeps_its_shape_and_its_place() {
        let long = half_red_half_blue(9000, 9);
        for height in [9.0, 45.0] {
            let at = mosaic_of(
                &long,
                Frame {
                    x: -4404.0,
                    y: 0.0,
                    width: 9000.0,
                    height,
                },
            );
            for y in 0..108 {
                assert_eq!(at(90, y), [255, 0, 0, 255], "left of the middle, row {y}");
                assert_eq!(at(101, y), [0, 0, 255, 255], "right of the middle, row {y}");
            }
        }
    }

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../pigoune-core/tests/fixtures")
            .join(name)
    }

    fn converted(
        name: &str,
        natural: (u32, u32),
        settings: ConversionSettings,
    ) -> Result<Converted, ConversionError> {
        let file = fixture(name);
        let source = Source {
            file: &file,
            is_vector: file.extension().is_some_and(|extension| extension == "svg"),
            natural,
            drawn_shape: file
                .extension()
                .is_some_and(|extension| extension == "svg")
                .then_some(natural),
            still: None,
        };
        let context = glib::MainContext::new();
        context
            .with_thread_default(|| context.block_on(convert(&source, settings)))
            .expect("context available")
    }

    fn settings(format: TargetFormat) -> ConversionSettings {
        ConversionSettings {
            format,
            ..ConversionSettings::default()
        }
    }

    fn sized(format: TargetFormat, custom: CustomSize) -> ConversionSettings {
        ConversionSettings {
            custom,
            ..settings(format)
        }
    }

    fn pixels(width: f64, height: f64, linked: bool) -> CustomSize {
        CustomSize {
            unit: SizeUnit::Pixels,
            width,
            height,
            linked,
        }
    }

    fn png_size(bytes: &[u8]) -> (u32, u32) {
        let number = |range: std::ops::Range<usize>| {
            u32::from_be_bytes(bytes[range].try_into().expect("four bytes"))
        };
        (number(16..20), number(20..24))
    }

    fn starts_like(bytes: &[u8], format: TargetFormat) -> bool {
        match format {
            TargetFormat::Png => bytes.starts_with(b"\x89PNG"),
            TargetFormat::Jpeg => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
            TargetFormat::Webp => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
            TargetFormat::Avif => bytes.get(4..12) == Some(b"ftypavif"),
            TargetFormat::Ico => bytes.starts_with(&[0, 0, 1, 0]),
        }
    }

    fn files_of(
        name: &str,
        natural: (u32, u32),
        settings: ConversionSettings,
    ) -> Result<Vec<Converted>, ConversionError> {
        let file = fixture(name);
        let is_vector = file.extension().is_some_and(|extension| extension == "svg");
        let source = Source {
            file: &file,
            is_vector,
            natural,
            drawn_shape: is_vector.then_some(natural),
            still: None,
        };
        let context = glib::MainContext::new();
        context
            .with_thread_default(|| context.block_on(convert_to_files(&source, settings)))
            .expect("context available")
    }

    #[test]
    fn a_png_can_be_made_in_every_chosen_size() {
        let several = ConversionSettings {
            several_sizes: true,
            ..settings(TargetFormat::Png)
        };
        let drawn = files_of("dark-circle.svg", (64, 64), several).expect("converted");
        let sizes: Vec<_> = drawn.iter().map(|file| png_size(&file.bytes)).collect();
        assert_eq!(sizes, [(16, 16), (32, 31), (48, 47), (256, 251)]);
        assert_eq!(drawn[0].name_suffix.as_deref(), Some("16x16"));
        assert!(matches!(
            files_of("red-dot.png", (1, 1), several),
            Err(ConversionError::TooSmallForIcon)
        ));
        let jpeg = ConversionSettings {
            format: TargetFormat::Jpeg,
            ..several
        };
        let single = files_of("dark-circle.svg", (64, 64), jpeg).expect("converted");
        assert_eq!(single.len(), 1, "only PNG files come in several sizes");
    }

    #[test]
    fn small_images_are_kept_as_they_are_when_asked_but_drawings_follow() {
        let asked = |keeps_small_ones| ConversionSettings {
            keeps_small_ones,
            ..sized(TargetFormat::Png, pixels(800.0, 600.0, true))
        };
        assert_eq!(asked(false).target((400, 300), false), (800, 600));
        assert_eq!(asked(true).target((400, 300), false), (400, 300));
        assert_eq!(asked(true).target((400, 300), true), (800, 600));
        assert_eq!(asked(true).target((1600, 1200), false), (800, 600));
    }

    #[test]
    fn an_image_converts_to_every_target_format() {
        for format in TargetFormat::ALL {
            let converted =
                converted("dark-circle.svg", (24, 24), settings(format)).expect("converted");
            assert!(starts_like(&converted.bytes, format), "{}", format.name());
        }
    }

    #[test]
    fn a_photoshop_image_converts_from_its_merged_image() {
        let converted =
            converted("rle-gradient.psd", (16, 8), settings(TargetFormat::Png)).expect("converted");

        assert_eq!(png_size(&converted.bytes), (16, 8));
    }

    #[test]
    fn the_original_size_keeps_the_plain_name() {
        let converted =
            converted("red-dot.png", (3, 2), settings(TargetFormat::Png)).expect("converted");
        assert_eq!(png_size(&converted.bytes), (3, 2));
        assert_eq!(converted.name_suffix, None);
    }

    #[test]
    fn an_image_recorded_lying_on_its_side_is_not_squashed() {
        let whole = converted("red-dot.png", (2, 3), settings(TargetFormat::Png));
        let whole = whole.expect("converted");
        assert_eq!(png_size(&whole.bytes), (3, 2));
        assert_eq!(whole.name_suffix, None);

        let double = CustomSize::default().with_width(200.0, (2, 3));
        let double = converted("red-dot.png", (2, 3), sized(TargetFormat::Png, double));
        assert_eq!(png_size(&double.expect("converted").bytes), (6, 4));
    }

    fn wallpaper_made(lifetime: Lifetime) -> Vec<u8> {
        let file = fixture("red-dot.png");
        let source = Source {
            file: &file,
            is_vector: false,
            natural: (256, 256),
            drawn_shape: None,
            still: Some(grained(256)),
        };
        let place = |_| Frame {
            x: 0.0,
            y: 0.0,
            width: 192.0,
            height: 192.0,
        };
        let look = Look {
            backdrop: Backdrop::Color(WHITE),
            mirrored: false,
            darkness: 0.0,
        };
        let screen = (192, 108);
        let context = glib::MainContext::new();
        context
            .with_thread_default(|| {
                context.block_on(wallpaper(&source, place, screen, look, lifetime, |_| ()))
            })
            .expect("context available")
            .expect("the wallpaper is made")
    }

    #[test]
    fn a_passing_wallpaper_shows_the_same_picture_as_one_that_is_kept() {
        let kept = wallpaper_made(Lifetime::Kept);
        let passing = wallpaper_made(Lifetime::Passing);

        assert_ne!(kept, passing, "a passing wallpaper is made the quick way");
        assert_eq!(png_size(&passing), (192, 108));
        assert!(shown_by(kept) == shown_by(passing), "a pixel has changed");
    }

    #[test]
    fn a_wallpaper_is_framed_with_the_proportions_that_are_drawn() {
        let file = fixture("red-dot.png");
        let source = Source {
            file: &file,
            is_vector: false,
            natural: (2, 3),
            drawn_shape: None,
            still: None,
        };
        let look = Look {
            backdrop: Backdrop::Color(WHITE),
            mirrored: false,
            darkness: 0.0,
        };
        let framed = std::cell::Cell::new((0, 0));
        let place = |(width, height): (u32, u32)| {
            framed.set((width, height));
            Frame {
                x: 0.0,
                y: 0.0,
                width: f64::from(width),
                height: f64::from(height),
            }
        };
        let context = glib::MainContext::new();
        context
            .with_thread_default(|| {
                context.block_on(wallpaper(
                    &source,
                    place,
                    (16, 9),
                    look,
                    Lifetime::Kept,
                    |_| (),
                ))
            })
            .expect("context available")
            .expect("the wallpaper is made");
        assert_eq!(framed.get(), (3, 2));
    }

    #[test]
    fn only_contradictory_proportions_replace_the_recorded_size() {
        for (recorded, decoded, kept) in [
            ((4032, 3024), (3024, 4032), (3024, 4032)),
            ((120, 80), (60, 60), (60, 60)),
            ((4000, 3000), (1000, 750), (4000, 3000)),
            ((4001, 3000), (1000, 750), (4001, 3000)),
            ((9000, 9), (1000, 1), (9000, 9)),
            ((500, 500), (500, 500), (500, 500)),
        ] {
            assert_eq!(undistorted_size(recorded, decoded), kept);
        }
    }

    #[test]
    fn a_vector_image_is_drawn_at_the_requested_size() {
        let converted = converted(
            "dark-circle.svg",
            (24, 24),
            sized(TargetFormat::Png, pixels(300.0, 300.0, true)),
        )
        .expect("converted");
        assert_eq!(png_size(&converted.bytes), (300, 300));
        assert_eq!(converted.name_suffix.as_deref(), Some("300x300"));
    }

    #[test]
    fn a_drawing_without_a_usable_size_keeps_its_proportions() {
        let file = std::env::temp_dir().join(format!("pigoune-wide-{}.svg", std::process::id()));
        std::fs::write(
            &file,
            r#"<svg xmlns="http://www.w3.org/2000/svg" height="1em" viewBox="0 0 300 60"><rect width="300" height="60" fill="red"/></svg>"#,
        )
        .expect("written");
        let source = Source {
            file: &file,
            is_vector: true,
            natural: (300, 60),
            drawn_shape: Some((300, 60)),
            still: None,
        };

        let image = glib::MainContext::new()
            .block_on(super::sized_image(&source, None, (300, 60)))
            .expect("drawn");

        let _ = std::fs::remove_file(&file);
        assert_eq!((image.width(), image.height()), (300, 60));
        let red = image
            .into_pixels()
            .chunks(4)
            .filter(|pixel| pixel[0] > 200 && pixel[3] > 200)
            .count();
        assert!(red > 17_500, "only {red} of 18000 pixels are drawn");
    }

    #[test]
    fn a_page_of_unknown_size_is_never_cut() {
        let file = std::env::temp_dir().join(format!("pigoune-page-{}.pdf", std::process::id()));
        std::fs::write(
            &file,
            "%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
             2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
             3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox 5 0 R /Contents 4 0 R >>\nendobj\n\
             4 0 obj\n<< /Length 33 >>\nstream\n1 0 0 rg 0 0 60 200 re f\n        \nendstream\nendobj\n\
             5 0 obj\n[0 0 600 200]\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n",
        )
        .expect("written");
        assert_eq!(
            pigoune_core::page_file(&file).expect("a page").dimensions,
            None
        );
        let source = Source {
            file: &file,
            is_vector: true,
            natural: (512, 512),
            drawn_shape: None,
            still: None,
        };

        let image = glib::MainContext::new()
            .block_on(super::sized_image(&source, None, (512, 512)))
            .expect("drawn");

        let _ = std::fs::remove_file(&file);
        let red = image
            .into_pixels()
            .chunks(4)
            .filter(|pixel| pixel[0] > 200 && pixel[1] < 60)
            .count();
        assert!(red > 20_000, "the left of the page is missing: {red}");
    }

    #[test]
    fn a_pixel_image_can_be_shrunk_enlarged_or_stretched() {
        let half = CustomSize::default().with_width(50.0, (8, 8));
        let shrunk =
            converted("navy-tile.bmp", (8, 8), sized(TargetFormat::Png, half)).expect("converted");
        assert_eq!(png_size(&shrunk.bytes), (4, 4));

        let double = CustomSize::default().with_width(200.0, (8, 8));
        let enlarged = converted("navy-tile.bmp", (8, 8), sized(TargetFormat::Png, double))
            .expect("converted");
        assert_eq!(png_size(&enlarged.bytes), (16, 16));

        let stretched = converted(
            "navy-tile.bmp",
            (8, 8),
            sized(TargetFormat::Png, pixels(12.0, 3.0, false)),
        )
        .expect("converted");
        assert_eq!(png_size(&stretched.bytes), (12, 3));
        assert_eq!(stretched.name_suffix.as_deref(), Some("12x3"));
    }

    #[test]
    fn an_icon_holds_every_chosen_size() {
        let converted =
            converted("dark-circle.svg", (24, 24), settings(TargetFormat::Ico)).expect("converted");
        let sizes: Vec<u32> = [16, 32, 48, 256]
            .into_iter()
            .filter(|side| {
                let size = Dimensions::new(*side, *side).expect("valid size");
                pigoune_core::single_size_icon(&converted.bytes, size).is_some()
            })
            .collect();
        assert_eq!(sizes, [16, 32, 48, 256]);
        assert_eq!(converted.name_suffix, None);
    }

    #[test]
    fn an_icon_skips_sizes_larger_than_a_pixel_image() {
        let settings = ConversionSettings {
            icon_sides: IconSides::default().with(64, false),
            ..settings(TargetFormat::Ico)
        };
        assert_eq!(
            converted("navy-tile.bmp", (8, 8), settings).err(),
            Some(ConversionError::TooSmallForIcon)
        );
    }

    fn first_pixel(encoded: Vec<u8>) -> [u8; 4] {
        let context = glib::MainContext::new();
        context
            .with_thread_default(|| {
                context.block_on(async {
                    let mut image = glycin::Loader::new_vec(encoded)
                        .load()
                        .await
                        .expect("encoded image loads");
                    let frame = image.next_frame().await.expect("frame decoded");
                    let pixels = straight_rgba(&frame.texture());
                    [pixels[0], pixels[1], pixels[2], pixels[3]]
                })
            })
            .expect("context available")
    }

    fn grained(side: u32) -> gdk::Texture {
        let mut grain = 1_u32;
        let pixels: Vec<u8> = (0..side * side)
            .flat_map(|at| {
                grain = grain.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let [.., noise] = grain.to_be_bytes().map(|byte| byte % 8);
                let [.., shade] = (at / side).to_be_bytes();
                [shade, shade / 2 + noise, 90 + noise, 255 - shade / 4]
            })
            .collect();
        let side = i32::try_from(side).expect("small");
        let stride = usize::try_from(side).expect("small") * 4;
        gdk::MemoryTexture::new(
            side,
            side,
            gdk::MemoryFormat::R8g8b8a8,
            &glib::Bytes::from_owned(pixels),
            stride,
        )
        .upcast()
    }

    #[test]
    fn a_quick_png_is_compressed_less_and_keeps_every_pixel() {
        let texture = grained(256);
        let context = glib::MainContext::new();
        let (compact, quick) = context
            .with_thread_default(|| {
                context.block_on(async {
                    (png_bytes(&texture).await, quick_png_bytes(&texture).await)
                })
            })
            .expect("context available");
        let (compact, quick) = (compact.expect("encoded"), quick.expect("encoded"));
        assert!(
            quick.len() > compact.len(),
            "the quick setting is not used: {} bytes against {}",
            quick.len(),
            compact.len()
        );
        for png in [compact, quick] {
            let decoded = gdk::Texture::from_bytes(&glib::Bytes::from_owned(png)).expect("a PNG");
            let intact = straight_rgba(&decoded) == straight_rgba(&texture);
            assert!(intact, "a pixel has changed");
        }
    }

    fn shown_by(png: Vec<u8>) -> Vec<u8> {
        let decoded = gdk::Texture::from_bytes(&glib::Bytes::from_owned(png)).expect("a PNG");
        straight_rgba(&decoded)
    }

    fn row_in(format: gdk::MemoryFormat, pixels: &[u8], pixel_bytes: usize) -> gdk::Texture {
        let width = i32::try_from(pixels.len() / pixel_bytes).expect("small");
        let bytes = glib::Bytes::from(pixels);
        gdk::MemoryTexture::new(width, 1, format, &bytes, pixels.len()).upcast()
    }

    fn encoded(texture: &gdk::Texture) -> Vec<u8> {
        let context = glib::MainContext::new();
        context
            .with_thread_default(|| context.block_on(png_bytes(texture)))
            .expect("context available")
            .expect("encoded")
    }

    const DEPTH_AND_KIND: std::ops::Range<usize> = 24..26;
    const RGB: u8 = 2;
    const RGB_AND_ALPHA: u8 = 6;

    #[test]
    fn only_a_transparency_that_shows_is_written_in_a_png() {
        use gdk::MemoryFormat as Format;
        for (format, solid, faded) in [
            (Format::R8g8b8a8, [9, 8, 7, 255], [9, 8, 7, 254]),
            (
                Format::R8g8b8a8Premultiplied,
                [9, 8, 7, 255],
                [9, 8, 7, 128],
            ),
            (
                Format::B8g8r8a8Premultiplied,
                [9, 8, 7, 255],
                [9, 8, 7, 128],
            ),
            (Format::A8r8g8b8, [255, 9, 8, 7], [0, 9, 8, 7]),
        ] {
            let opaque = row_in(format, &solid.repeat(3), 4);
            let mixed = row_in(format, &[solid, solid, faded].concat(), 4);
            for (texture, kind) in [(opaque, RGB), (mixed, RGB_AND_ALPHA)] {
                let png = encoded(&texture);
                assert_eq!(png[DEPTH_AND_KIND], [8, kind], "{format:?}");
                assert_eq!(shown_by(png), straight_rgba(&texture), "{format:?}");
            }
        }
    }

    #[test]
    fn a_png_keeps_the_finest_colors_of_the_picture() {
        let fine: Vec<u8> = [500_u16, 40_001, 65_535]
            .into_iter()
            .flat_map(u16::to_ne_bytes)
            .collect();

        let png = encoded(&row_in(gdk::MemoryFormat::R16g16b16, &fine, 6));

        assert_eq!(png[DEPTH_AND_KIND], [16, RGB]);
        let decoded = gdk::Texture::from_bytes(&glib::Bytes::from_owned(png)).expect("a PNG");
        let mut downloader = gdk::TextureDownloader::new(&decoded);
        downloader.set_format(gdk::MemoryFormat::R16g16b16);
        assert_eq!(downloader.download_bytes().0.as_ref(), fine);
    }

    #[test]
    fn the_pictures_of_an_icon_always_have_their_transparency() {
        let settings = without_transparency(TargetFormat::Ico);
        let icon = converted("dark-circle.svg", (24, 24), settings).expect("converted");
        let png = icon
            .bytes
            .windows(4)
            .position(|name| name == b"IHDR")
            .map(|name| name - 12)
            .expect("a PNG inside");
        assert_eq!(icon.bytes[png..][DEPTH_AND_KIND], [8, RGB_AND_ALPHA]);
    }

    fn without_transparency(format: TargetFormat) -> ConversionSettings {
        ConversionSettings {
            keep_transparency: false,
            background: [255, 255, 0],
            ..settings(format)
        }
    }

    fn on_screen(framing: Framing, format: TargetFormat) -> ConversionSettings {
        ConversionSettings {
            screen: Some(ScreenSize {
                width: 16,
                height: 9,
                framing,
            }),
            ..without_transparency(format)
        }
    }

    #[test]
    fn filling_the_screen_crops_the_overflowing_edges() {
        let converted = converted(
            "teal-column.tiff",
            (2, 6),
            on_screen(Framing::Fill, TargetFormat::Png),
        )
        .expect("converted");
        assert_eq!(png_size(&converted.bytes), (16, 9));
        assert_eq!(converted.name_suffix.as_deref(), Some("16x9"));
        assert_ne!(first_pixel(converted.bytes), [255, 255, 0, 255]);
    }

    #[test]
    fn fitting_the_screen_fills_the_bands_with_the_background() {
        let converted = converted(
            "teal-column.tiff",
            (2, 6),
            on_screen(Framing::Fit, TargetFormat::Png),
        )
        .expect("converted");
        assert_eq!(png_size(&converted.bytes), (16, 9));
        assert_eq!(first_pixel(converted.bytes), [255, 255, 0, 255]);
    }

    #[test]
    fn transparency_is_kept_by_default() {
        let converted =
            converted("dark-circle.svg", (24, 24), settings(TargetFormat::Png)).expect("converted");
        assert_eq!(first_pixel(converted.bytes)[3], 0);
    }

    #[test]
    fn transparent_areas_can_take_the_background_color() {
        for format in [TargetFormat::Png, TargetFormat::Webp] {
            let converted = converted("dark-circle.svg", (24, 24), without_transparency(format))
                .expect("converted");
            assert_eq!(
                first_pixel(converted.bytes),
                [255, 255, 0, 255],
                "{}",
                format.name()
            );
        }
    }

    #[test]
    fn an_icon_without_transparency_fills_its_margins() {
        let converted = converted(
            "dark-circle.svg",
            (24, 24),
            without_transparency(TargetFormat::Ico),
        )
        .expect("converted");
        let size = Dimensions::new(16, 16).expect("valid size");
        let single = pigoune_core::single_size_icon(&converted.bytes, size).expect("size found");
        assert_eq!(first_pixel(single), [255, 255, 0, 255]);
    }

    #[test]
    fn a_frame_already_shown_is_exported_instead_of_the_file() {
        let green = [0_u8, 255, 0, 255].repeat(6);
        let still = gtk::gdk::MemoryTexture::new(
            3,
            2,
            gtk::gdk::MemoryFormat::R8g8b8a8,
            &glib::Bytes::from_owned(green),
            12,
        );
        let file = fixture("blinking.png");
        let source = Source {
            file: &file,
            is_vector: false,
            natural: (4, 4),
            drawn_shape: None,
            still: Some(still.upcast()),
        };
        let context = glib::MainContext::new();
        let converted = context
            .with_thread_default(|| context.block_on(convert(&source, settings(TargetFormat::Png))))
            .expect("context available")
            .expect("converted");
        assert_eq!(png_size(&converted.bytes), (3, 2));
        assert_eq!(first_pixel(converted.bytes), [0, 255, 0, 255]);
    }

    #[test]
    fn an_unreadable_file_is_reported() {
        assert_eq!(
            converted("absent.png", (3, 2), settings(TargetFormat::Png)).err(),
            Some(ConversionError::Unreadable)
        );
    }

    #[test]
    fn transparent_pixels_take_the_background_color() {
        let rgba = [0, 0, 0, 0, 255, 0, 0, 255, 0, 0, 0, 128];
        assert_eq!(
            flattened(&rgba, WHITE),
            [255, 255, 255, 255, 0, 0, 127, 127, 127]
        );
    }

    #[test]
    fn a_very_large_picture_is_copied_row_by_row_fast_even_in_an_unoptimized_build() {
        let (width, height) = (6000_i32, 4000_i32);
        let row_bytes = usize::try_from(width).expect("positive") * 4;
        let pixels = vec![200_u8; row_bytes * usize::try_from(height).expect("positive")];
        let texture = gtk::gdk::MemoryTexture::new(
            width,
            height,
            gtk::gdk::MemoryFormat::R8g8b8a8Premultiplied,
            &glib::Bytes::from_owned(pixels),
            row_bytes,
        );

        let started = std::time::Instant::now();
        let straight = straight_rgba(&texture.upcast());
        let elapsed = started.elapsed();

        assert_eq!(
            straight.len(),
            row_bytes * usize::try_from(height).expect("positive")
        );
        assert!(
            elapsed < std::time::Duration::from_millis(800),
            "24 megapixels took {elapsed:?}"
        );
    }
}
