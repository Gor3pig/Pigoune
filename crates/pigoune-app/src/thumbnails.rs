use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use pigoune_core::{AssetId, Dimensions, PageFile, RgbaImage};

use crate::asset_colors;
use crate::load_slots::{LoadSlots, Slot};
use crate::page_renderer::{self, PageProblem};

pub const THUMBNAIL_PIXELS: u32 = 256;
const REMEMBERED_THUMBNAILS: usize = 600;
const MOST_CONCURRENT_LOADS: usize = 4;
const MOST_CONCURRENT_DECODES: usize = 4;
const MOST_CONCURRENT_FULL_IMAGES: usize = 2;
const MOST_CONCURRENT_DRAWINGS: usize = 2;
const MOST_CONCURRENT_HUGE_IMAGES: usize = 2;
const HUGE_IMAGE_PIXELS: u64 = 32_000_000;
const MOST_CONCURRENT_HEAVY_FILES: usize = 1;
const HEAVY_FILE_BYTES: u64 = 256 * 1024 * 1024;
const VECTOR_EXTENSIONS: [&str; 2] = ["svg", "svgz"];
const VECTOR_MIME_TYPES: [&str; 2] = ["image/svg+xml", "image/svg+xml-compressed"];
const RGBA_CHANNELS: usize = 4;
const SMALLEST_PROBE_PIXELS: u32 = 64;

thread_local! {
    static LOAD_SLOTS: LoadSlots = LoadSlots::new(MOST_CONCURRENT_LOADS);
    static DECODE_SLOTS: LoadSlots = LoadSlots::new(MOST_CONCURRENT_DECODES);
    static REDUCED_IMAGE_SLOTS: LoadSlots = LoadSlots::new(MOST_CONCURRENT_LOADS);
    static FULL_IMAGE_SLOTS: LoadSlots = LoadSlots::new(MOST_CONCURRENT_FULL_IMAGES);
    static DRAWING_SLOTS: LoadSlots = LoadSlots::new(MOST_CONCURRENT_DRAWINGS);
    static HUGE_IMAGE_SLOTS: LoadSlots = LoadSlots::new(MOST_CONCURRENT_HUGE_IMAGES);
    static HEAVY_FILE_SLOTS: LoadSlots = LoadSlots::new(MOST_CONCURRENT_HEAVY_FILES);
}

#[derive(Default)]
pub struct ThumbnailCache {
    textures: RefCell<HashMap<AssetId, gdk::Texture>>,
    use_order: RefCell<VecDeque<AssetId>>,
}

impl ThumbnailCache {
    pub fn remembered(&self, id: AssetId) -> Option<gdk::Texture> {
        let texture = self.textures.borrow().get(&id).cloned()?;
        touch(&mut self.use_order.borrow_mut(), id);
        Some(texture)
    }

    pub fn remember(&self, id: AssetId, texture: gdk::Texture) {
        let mut textures = self.textures.borrow_mut();
        let mut use_order = self.use_order.borrow_mut();
        textures.insert(id, texture);
        touch(&mut use_order, id);
        while use_order.len() > REMEMBERED_THUMBNAILS {
            if let Some(least_used) = use_order.pop_front() {
                textures.remove(&least_used);
            }
        }
    }

    pub fn forget_all(&self) {
        self.textures.borrow_mut().clear();
        self.use_order.borrow_mut().clear();
    }
}

fn touch(use_order: &mut VecDeque<AssetId>, id: AssetId) {
    if let Some(position) = use_order.iter().position(|known| *known == id) {
        use_order.remove(position);
    }
    use_order.push_back(id);
}

#[cfg(test)]
pub fn hold_every_load_slot() -> Vec<crate::load_slots::Slot> {
    let slots = LOAD_SLOTS.with(Clone::clone);
    (0..MOST_CONCURRENT_LOADS)
        .filter_map(|_| slots.try_acquire())
        .collect()
}

pub fn are_loading() -> bool {
    LOAD_SLOTS.with(LoadSlots::are_taken)
}

pub async fn thumbnail(file: &Path, thumbnail_file: &Path) -> Option<gdk::Texture> {
    thumbnail_from(async { Some(file.to_path_buf()) }, thumbnail_file).await
}

pub async fn thumbnail_of(
    original: Option<&pigoune_core::OriginalFile>,
    thumbnail_file: &Path,
) -> Option<gdk::Texture> {
    let original = original?;
    thumbnail_from(
        async {
            original.check().ok()?;
            Some(original.path().to_path_buf())
        },
        thumbnail_file,
    )
    .await
}

pub async fn thumbnail_from(
    source: impl std::future::Future<Output = Option<PathBuf>>,
    thumbnail_file: &Path,
) -> Option<gdk::Texture> {
    let slots = LOAD_SLOTS.with(Clone::clone);
    let _slot = slots.acquire().await;
    if let Some(stored) = load_stored(thumbnail_file).await {
        return Some(stored);
    }
    let file = source.await?;
    let texture = within(render(&file, THUMBNAIL_PIXELS).await?, THUMBNAIL_PIXELS).await;
    store(&texture, thumbnail_file);
    Some(texture)
}

pub async fn thumbnail_drawn(
    drawn: impl std::future::Future<Output = Option<gdk::Texture>>,
    thumbnail_file: &Path,
) -> Option<gdk::Texture> {
    let slots = LOAD_SLOTS.with(Clone::clone);
    let _slot = slots.acquire().await;
    if let Some(stored) = load_stored(thumbnail_file).await {
        return Some(stored);
    }
    let texture = drawn.await?;
    store(&texture, thumbnail_file);
    Some(texture)
}

pub fn side_of_thumbnails() -> i32 {
    i32::try_from(THUMBNAIL_PIXELS).unwrap_or(i32::MAX)
}

async fn load_stored(thumbnail_file: &Path) -> Option<gdk::Texture> {
    if pigoune_core::cache_file(thumbnail_file) != pigoune_core::CacheFile::Plain {
        return None;
    }
    let mut image = loader_for(thumbnail_file).load().await.ok()?;
    let texture = image.next_frame().await.ok()?.texture();
    fits_within(&texture, THUMBNAIL_PIXELS).then_some(texture)
}

fn store(texture: &gdk::Texture, thumbnail_file: &Path) {
    if pigoune_core::cache_file(thumbnail_file) == pigoune_core::CacheFile::Unsafe {
        return;
    }
    let texture = texture.clone();
    let thumbnail_file = thumbnail_file.to_path_buf();
    drop(gio::spawn_blocking(move || {
        let png = texture.save_to_png_bytes();
        let _ = pigoune_core::write_thumbnail_file(&thumbnail_file, &png);
    }));
}

async fn source_loader(file: &Path) -> Option<glycin::Loader> {
    if pigoune_core::is_icon_file(file) {
        return Some(icon_loader(file).await);
    }
    if pigoune_core::container_format_of(file).is_none() {
        return Some(loader_for(file));
    }
    let file = file.to_path_buf();
    let image = gio::spawn_blocking(move || pigoune_core::container_preview(&file))
        .await
        .ok()
        .flatten()?;
    Some(glycin::Loader::new_vec(image))
}

async fn icon_loader(file: &Path) -> glycin::Loader {
    let icon = file.to_path_buf();
    let picture =
        gio::spawn_blocking(move || pigoune_core::icon_file_picture_to_unwrap(&icon)).await;
    match picture {
        Ok(Some(picture)) => glycin::Loader::new_vec(picture),
        _ => loader_for(file),
    }
}

pub fn loader_for(file: &Path) -> glycin::Loader {
    let mut loader = glycin::Loader::new(gio::File::for_path(file));
    loader.use_expose_base_dir(false);
    loader
}

pub async fn render(file: &Path, pixels: u32) -> Option<gdk::Texture> {
    if pigoune_core::is_photoshop_file(file) {
        return photoshop_texture(file, Some(pixels)).await;
    }
    if pigoune_core::is_gimp_file(file) {
        return gimp_texture(file, Some(pixels))
            .await
            .map(|(texture, _)| texture);
    }
    if let Some(page) = page_file_of(file).await {
        return pages_texture(file, page, pixels).await.ok();
    }
    let slots = REDUCED_IMAGE_SLOTS.with(Clone::clone);
    let turn = turn_of_a_heavy_file(file).await;
    let file = file.to_path_buf();
    until_its_end(slots, async move {
        let _turn = turn;
        reduced_image(file, pixels).await
    })
    .await
}

async fn turn_of_a_heavy_file(file: &Path) -> Option<Slot> {
    let size = std::fs::metadata(file).ok()?.len();
    if size <= HEAVY_FILE_BYTES {
        return None;
    }
    let slots = HEAVY_FILE_SLOTS.with(Clone::clone);
    Some(slots.acquire().await)
}

pub async fn until_its_end<T: 'static>(
    slots: LoadSlots,
    load: impl Future<Output = Option<T>> + 'static,
) -> Option<T> {
    let slot = slots.acquire().await;
    glib::spawn_future_local(async move {
        let _slot = slot;
        load.await
    })
    .await
    .ok()
    .flatten()
}

async fn reduced_image(file: PathBuf, pixels: u32) -> Option<gdk::Texture> {
    let mut image = source_loader(&file).await?.load().await.ok()?;
    let details = image.details();
    let is_vector = VECTOR_MIME_TYPES.contains(&image.mime_type().as_str());
    let (width, height) = if is_vector {
        scaled_to(details.width(), details.height(), pixels)
    } else {
        fit_within(details.width(), details.height(), pixels)
    };
    let slot = if !is_vector && is_huge(details.width(), details.height()) {
        let slots = HUGE_IMAGE_SLOTS.with(Clone::clone);
        Some(slots.acquire().await)
    } else {
        None
    };
    let frame = image
        .specific_frame(glycin::FrameRequest::new().scale(width, height))
        .await
        .ok()?;
    let texture = frame.texture();
    if fits_within(&texture, pixels) {
        return Some(texture);
    }
    Some(downscaled(texture, width, height, slot).await)
}

pub fn is_huge(width: u32, height: u32) -> bool {
    u64::from(width) * u64::from(height) > HUGE_IMAGE_PIXELS
}

pub struct DetailedImage {
    pub texture: gdk::Texture,
    pub width: u32,
    pub height: u32,
    pub is_vector: bool,
    pub approximate: bool,
}

impl DetailedImage {
    pub fn drawing(&self, shape: Option<(u32, u32)>) -> gdk::Texture {
        let Some(natural) = shape else {
            return self.texture.clone();
        };
        let shown = (self.texture.width(), self.texture.height());
        if !self.is_vector || has_same_shape((self.width, self.height), natural) {
            return self.texture.clone();
        }
        without_margins(shown, natural)
            .filter(|part| is_empty_around(&self.texture, *part))
            .and_then(|part| cut_out(&self.texture, part))
            .unwrap_or_else(|| self.texture.clone())
    }
}

fn has_same_shape(one: (u32, u32), other: (u32, u32)) -> bool {
    let product = |width: u32, height: u32| u64::from(width) * u64::from(height);
    let rounding = [one.0, one.1, other.0, other.1].map(u64::from);
    product(one.0, other.1).abs_diff(product(one.1, other.0)) <= rounding.iter().sum::<u64>() / 2
}

fn without_margins(shown: (i32, i32), natural: (u32, u32)) -> Option<[usize; 4]> {
    let (width, height) = (
        usize::try_from(shown.0).ok()?,
        usize::try_from(shown.1).ok()?,
    );
    let natural = (
        usize::try_from(natural.0).ok()?,
        usize::try_from(natural.1).ok()?,
    );
    if natural.0 == 0 || natural.1 == 0 {
        return None;
    }
    let wide = width.min((height * natural.0).div_ceil(natural.1));
    let high = height.min((width * natural.1).div_ceil(natural.0));
    Some([(width - wide) / 2, (height - high) / 2, wide, high])
}

fn is_empty_around(texture: &gdk::Texture, [left, top, width, height]: [usize; 4]) -> bool {
    let mut downloader = gdk::TextureDownloader::new(texture);
    downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (bytes, stride) = downloader.download_bytes();
    let row_length = usize::try_from(texture.width()).unwrap_or(0) * RGBA_CHANNELS;
    let kept_rows = top.saturating_sub(1)..top + height + 1;
    let kept_columns = left.saturating_sub(1)..left + width + 1;
    bytes.chunks(stride).enumerate().all(|(y, row)| {
        let (pixels, _) = row[..row_length].as_chunks::<RGBA_CHANNELS>();
        pixels.iter().enumerate().all(|(x, pixel)| {
            pixel[3] == 0 || (kept_rows.contains(&y) && kept_columns.contains(&x))
        })
    })
}

fn cut_out(texture: &gdk::Texture, [left, top, width, height]: [usize; 4]) -> Option<gdk::Texture> {
    let mut downloader = gdk::TextureDownloader::new(texture);
    downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (bytes, stride) = downloader.download_bytes();
    let start = top * stride + left * RGBA_CHANNELS;
    let end = start + (height - 1) * stride + width * RGBA_CHANNELS;
    let part = glib::Bytes::from_bytes(&bytes, start..end);
    Some(
        gdk::MemoryTexture::new(
            i32::try_from(width).ok()?,
            i32::try_from(height).ok()?,
            gdk::MemoryFormat::R8g8b8a8,
            &part,
            stride,
        )
        .upcast(),
    )
}

pub async fn load_detailed(file: &Path, vector_pixels: u32) -> Option<DetailedImage> {
    if pigoune_core::is_photoshop_file(file) {
        let texture = photoshop_texture(file, None).await?;
        return Some(DetailedImage {
            width: u32::try_from(texture.width()).ok()?,
            height: u32::try_from(texture.height()).ok()?,
            texture,
            is_vector: false,
            approximate: false,
        });
    }
    if let Some(page) = page_file_of(file).await {
        let texture = pages_texture(file, page, vector_pixels).await.ok()?;
        let natural = page
            .dimensions
            .map(|size| (size.width(), size.height()))
            .or_else(|| {
                Some((
                    u32::try_from(texture.width()).ok()?,
                    u32::try_from(texture.height()).ok()?,
                ))
            })?;
        return Some(DetailedImage {
            width: natural.0,
            height: natural.1,
            texture,
            is_vector: true,
            approximate: false,
        });
    }
    if pigoune_core::is_gimp_file(file) {
        let (texture, approximate) = gimp_texture(file, None).await?;
        return Some(DetailedImage {
            width: u32::try_from(texture.width()).ok()?,
            height: u32::try_from(texture.height()).ok()?,
            texture,
            is_vector: false,
            approximate,
        });
    }
    let slots = if is_drawing(file) {
        DRAWING_SLOTS.with(Clone::clone)
    } else {
        FULL_IMAGE_SLOTS.with(Clone::clone)
    };
    let turn = turn_of_a_heavy_file(file).await;
    let file = file.to_path_buf();
    until_its_end(slots, async move {
        let _turn = turn;
        full_image(file, vector_pixels).await
    })
    .await
}

pub async fn load_shown(file: &Path, vector_pixels: u32) -> Option<DetailedImage> {
    let mut image = load_detailed(file, vector_pixels).await?;
    if is_huge(image.width, image.height) && is_needlessly_deep(&image.texture) {
        let deep = image.texture.clone();
        let light = gio::spawn_blocking(move || eight_bits(&deep)).await;
        image.texture = light.unwrap_or(image.texture);
    }
    Some(image)
}

fn is_needlessly_deep(texture: &gdk::Texture) -> bool {
    use gdk::MemoryFormat as Format;
    let sixteen_bits = [
        Format::R16g16b16,
        Format::R16g16b16a16,
        Format::R16g16b16a16Premultiplied,
    ];
    sixteen_bits.contains(&texture.format()) && texture.color_state() == gdk::ColorState::srgb()
}

fn eight_bits(texture: &gdk::Texture) -> gdk::Texture {
    let colors = texture.color_state();
    let mut downloader = gdk::TextureDownloader::new(texture);
    downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
    downloader.set_color_state(&colors);
    let (bytes, stride) = downloader.download_bytes();
    gdk::MemoryTextureBuilder::new()
        .set_width(texture.width())
        .set_height(texture.height())
        .set_format(gdk::MemoryFormat::R8g8b8a8)
        .set_color_state(&colors)
        .set_stride(stride)
        .set_bytes(Some(&bytes))
        .build()
}

fn is_drawing(file: &Path) -> bool {
    file.extension().is_some_and(|extension| {
        VECTOR_EXTENSIONS
            .iter()
            .any(|vector| extension.eq_ignore_ascii_case(vector))
    })
}

async fn full_image(file: PathBuf, vector_pixels: u32) -> Option<DetailedImage> {
    let mut image = source_loader(&file).await?.load().await.ok()?;
    let details = image.details();
    let (width, height) = (details.width(), details.height());
    let is_vector = VECTOR_MIME_TYPES.contains(&image.mime_type().as_str());
    let request = if is_vector {
        let (scaled_width, scaled_height) = scaled_to(width, height, vector_pixels);
        glycin::FrameRequest::new().scale(scaled_width, scaled_height)
    } else {
        glycin::FrameRequest::new()
    };
    let frame = image.specific_frame(request).await.ok()?;
    Some(DetailedImage {
        texture: frame.texture(),
        width,
        height,
        is_vector,
        approximate: false,
    })
}

pub async fn load_icon_size(file: &Path, size: Dimensions) -> Option<DetailedImage> {
    let (bytes, _) = gio::File::for_path(file)
        .load_contents_future()
        .await
        .ok()?;
    let icon = pigoune_core::single_size_icon(&bytes, size)?;
    let picture = pigoune_core::icon_picture_to_unwrap(&icon).map(<[u8]>::to_vec);
    let mut image = glycin::Loader::new_vec(picture.unwrap_or(icon))
        .load()
        .await
        .ok()?;
    let frame = image.next_frame().await.ok()?;
    Some(DetailedImage {
        texture: frame.texture(),
        width: size.width(),
        height: size.height(),
        is_vector: false,
        approximate: false,
    })
}

fn fits_within(texture: &gdk::Texture, pixels: u32) -> bool {
    u32::try_from(texture.width()).is_ok_and(|width| width <= pixels)
        && u32::try_from(texture.height()).is_ok_and(|height| height <= pixels)
}

async fn within(texture: gdk::Texture, pixels: u32) -> gdk::Texture {
    if fits_within(&texture, pixels) {
        return texture;
    }
    let side = |length: i32| u32::try_from(length).unwrap_or(1);
    let (width, height) = fit_within(side(texture.width()), side(texture.height()), pixels);
    downscaled(texture, width, height, None).await
}

async fn downscaled(
    texture: gdk::Texture,
    width: u32,
    height: u32,
    slot: Option<Slot>,
) -> gdk::Texture {
    let source = texture.clone();
    gio::spawn_blocking(move || {
        let _slot = slot;
        shrink(&source, width, height)
    })
    .await
    .ok()
    .flatten()
    .unwrap_or(texture)
}

fn shrink(texture: &gdk::Texture, width: u32, height: u32) -> Option<gdk::Texture> {
    let image = RgbaImage::new(
        u32::try_from(texture.width()).ok()?,
        u32::try_from(texture.height()).ok()?,
        asset_colors::rgba_pixels(texture),
    )?;
    texture_of(image.shrunk_to(width, height))
}

fn texture_of(image: RgbaImage) -> Option<gdk::Texture> {
    let stride = usize::try_from(image.width()).ok()? * RGBA_CHANNELS;
    let (width, height) = (
        i32::try_from(image.width()).ok()?,
        i32::try_from(image.height()).ok()?,
    );
    Some(
        gdk::MemoryTexture::new(
            width,
            height,
            gdk::MemoryFormat::R8g8b8a8,
            &glib::Bytes::from_owned(image.into_pixels()),
            stride,
        )
        .upcast(),
    )
}

async fn photoshop_texture(file: &Path, longest_side: Option<u32>) -> Option<gdk::Texture> {
    let file = file.to_path_buf();
    decoded(move || photoshop_picture(&file, longest_side)).await
}

async fn decoded<T: Send + 'static>(
    decode: impl FnOnce() -> Option<T> + Send + 'static,
) -> Option<T> {
    let slots = DECODE_SLOTS.with(Clone::clone);
    let slot = slots.acquire().await;
    gio::spawn_blocking(move || {
        let _slot = slot;
        decode()
    })
    .await
    .ok()
    .flatten()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewProblem {
    Photoshop(pigoune_core::PsdError),
    Gimp(pigoune_core::XcfError),
    Pages(PageProblem),
}

pub async fn preview_problem(file: &Path) -> Option<PreviewProblem> {
    let file = file.to_path_buf();
    gio::spawn_blocking(move || {
        if pigoune_core::is_photoshop_file(&file) {
            return pigoune_core::photoshop_problem(&file).map(PreviewProblem::Photoshop);
        }
        if pigoune_core::is_gimp_file(&file) {
            return pigoune_core::gimp_problem(&file).map(PreviewProblem::Gimp);
        }
        let page = pigoune_core::page_file(&file)?;
        page_renderer::render_first_page(&file, &page, SMALLEST_PROBE_PIXELS)
            .err()
            .map(PreviewProblem::Pages)
    })
    .await
    .ok()
    .flatten()
}

async fn page_file_of(file: &Path) -> Option<PageFile> {
    let file = file.to_path_buf();
    gio::spawn_blocking(move || pigoune_core::page_file(&file))
        .await
        .ok()
        .flatten()
}

pub async fn pages_are_out_of_reach(file: &Path) -> bool {
    let Some(page) = page_file_of(file).await else {
        return false;
    };
    matches!(
        pages_texture(file, page, THUMBNAIL_PIXELS).await,
        Err(PageProblem::Unavailable)
    )
}

async fn pages_texture(
    file: &Path,
    page: PageFile,
    longest_side: u32,
) -> Result<gdk::Texture, PageProblem> {
    let file = file.to_path_buf();
    gio::spawn_blocking(move || drawn_page(&file, &page, longest_side))
        .await
        .map_err(|_| PageProblem::Damaged)?
}

pub fn pages_picture(file: &Path, longest_side: u32) -> Result<gdk::Texture, PageProblem> {
    let page = pigoune_core::page_file(file).ok_or(PageProblem::Damaged)?;
    drawn_page(file, &page, longest_side)
}

fn drawn_page(
    file: &Path,
    page: &PageFile,
    longest_side: u32,
) -> Result<gdk::Texture, PageProblem> {
    let png = page_renderer::render_first_page(file, page, longest_side)?;
    gdk::Texture::from_bytes(&glib::Bytes::from_owned(png)).map_err(|_| PageProblem::Damaged)
}

async fn gimp_texture(file: &Path, longest_side: Option<u32>) -> Option<(gdk::Texture, bool)> {
    let file = file.to_path_buf();
    decoded(move || gimp_picture(&file, longest_side)).await
}

pub fn gimp_picture(file: &Path, longest_side: Option<u32>) -> Option<(gdk::Texture, bool)> {
    let render = pigoune_core::render_gimp_file(file).ok()?;
    let approximate = render.approximate;
    let image = render.image;
    let image = match longest_side {
        Some(longest) if image.width().max(image.height()) > longest => {
            let (width, height) = fit_within(image.width(), image.height(), longest);
            image.shrunk_to(width, height)
        }
        _ => image,
    };
    texture_of(image).map(|texture| (texture, approximate))
}

pub fn photoshop_picture(file: &Path, longest_side: Option<u32>) -> Option<gdk::Texture> {
    let image = pigoune_core::read_merged_image_file(file).ok()?;
    let image = match longest_side {
        Some(longest) if image.width().max(image.height()) > longest => {
            let (width, height) = fit_within(image.width(), image.height(), longest);
            image.shrunk_to(width, height)
        }
        _ => image,
    };
    texture_of(image)
}

pub fn fit_within(width: u32, height: u32, pixels: u32) -> (u32, u32) {
    if width.max(height) <= pixels {
        (width.max(1), height.max(1))
    } else {
        scaled_to(width, height, pixels)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the result is rounded and bounded by the requested side"
)]
fn scaled_to(width: u32, height: u32, pixels: u32) -> (u32, u32) {
    let longest = width.max(height).max(1);
    let ratio = f64::from(pixels) / f64::from(longest);
    let scaled = |side: u32| ((f64::from(side) * ratio).round() as u32).max(1);
    (scaled(width), scaled(height))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use gtk::prelude::*;
    use gtk::{gdk, glib};

    use pigoune_core::{AssetId, Dimensions};

    use super::{
        REMEMBERED_THUMBNAILS, ThumbnailCache, fit_within, load_detailed, load_icon_size,
        load_stored, render, scaled_to, shrink, thumbnail_of,
    };
    use crate::asset_colors;

    fn asset_id(number: usize) -> AssetId {
        AssetId::parse(&format!("00000000-0000-7000-8000-{number:012}")).expect("valid id")
    }

    fn one_pixel() -> gdk::Texture {
        gdk::MemoryTexture::new(
            1,
            1,
            gdk::MemoryFormat::R8g8b8a8,
            &glib::Bytes::from_owned(vec![0_u8; 4]),
            4,
        )
        .upcast()
    }

    #[test]
    fn the_least_recently_used_thumbnail_is_forgotten_first() {
        let cache = ThumbnailCache::default();
        for number in 1..=REMEMBERED_THUMBNAILS {
            cache.remember(asset_id(number), one_pixel());
        }
        assert!(cache.remembered(asset_id(1)).is_some());

        cache.remember(asset_id(REMEMBERED_THUMBNAILS + 1), one_pixel());

        assert!(cache.remembered(asset_id(1)).is_some());
        assert!(cache.remembered(asset_id(2)).is_none());
        assert!(
            cache
                .remembered(asset_id(REMEMBERED_THUMBNAILS + 1))
                .is_some()
        );
    }

    fn photoshop_fixture() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../pigoune-core/tests/fixtures/rle-gradient.psd")
    }

    #[test]
    fn a_drawing_without_a_usable_size_is_shown_without_added_margins() {
        let file = std::env::temp_dir().join(format!("pigoune-shape-{}.svg", std::process::id()));
        let drawn = |size: &str, natural: (u32, u32)| {
            let content = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" {size}><rect width="100%" height="100%" fill="red"/></svg>"#
            );
            std::fs::write(&file, content).expect("written");
            let detailed = glib::MainContext::new()
                .block_on(load_detailed(&file, 600))
                .expect("drawn");
            let drawing = detailed.drawing(Some(natural));
            (drawing.width(), drawing.height())
        };

        assert_eq!(
            drawn(r#"width="100" viewBox="0 0 300 60""#, (300, 60)),
            (600, 120)
        );
        assert_eq!(
            drawn(r#"height="1em" viewBox="0 0 576 512""#, (576, 512)),
            (600, 534)
        );
        assert_eq!(drawn(r#"width="10mm" height="7mm""#, (38, 26)), (600, 420));
        assert_eq!(drawn(r#"viewBox="0 0 120.4 80""#, (120, 80)), (600, 399));
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn a_drawing_that_fills_its_surface_or_a_corner_of_it_is_never_cut() {
        let file = std::env::temp_dir().join(format!("pigoune-wave-{}.svg", std::process::id()));
        for size in [
            r#"width="100%" height="150" preserveAspectRatio="none""#,
            r#"height="24" preserveAspectRatio="none""#,
            r#"height="24" preserveAspectRatio="xMinYMin meet""#,
            r#"width="600" preserveAspectRatio="xMaxYMax meet""#,
        ] {
            let content = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" {size} viewBox="0 0 1200 120"><rect width="1200" height="120" fill="red"/><rect x="60" y="12" width="1080" height="96" fill="yellow"/></svg>"#
            );
            std::fs::write(&file, content).expect("written");
            let detailed = glib::MainContext::new()
                .block_on(load_detailed(&file, 600))
                .expect("drawn");
            let drawing = detailed.drawing(Some((1200, 120)));
            let mut downloader = gdk::TextureDownloader::new(&drawing);
            downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
            let (bytes, _) = downloader.download_bytes();
            let painted = |is_frame: bool| {
                let (pixels, _) = bytes.as_chunks::<4>();
                pixels
                    .iter()
                    .filter(|pixel| pixel[3] == 255 && (pixel[1] < 128) == is_frame)
                    .count()
            };
            let (frame, middle) = (painted(true), painted(false));
            let share = frame * 100 / (frame + middle).max(1);
            assert!((22..36).contains(&share), "{size}: {share} %");
        }
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn a_photoshop_image_is_drawn_from_its_merged_image() {
        let context = glib::MainContext::new();

        let thumbnail = context.block_on(render(&photoshop_fixture(), 8));
        let detailed = context.block_on(load_detailed(&photoshop_fixture(), 2048));

        let thumbnail = thumbnail.expect("the thumbnail is drawn");
        assert_eq!((thumbnail.width(), thumbnail.height()), (8, 4));
        let detailed = detailed.expect("the full image is drawn");
        assert_eq!((detailed.width, detailed.height), (16, 8));
        assert!(!detailed.is_vector);
    }

    fn ghostscript_is_installed() -> bool {
        std::process::Command::new("gs")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
    }

    #[test]
    fn a_pdf_page_is_drawn_sharp_at_the_requested_size() {
        if !ghostscript_is_installed() {
            return;
        }
        let context = glib::MainContext::new();
        let file = layered_fixture("pages-cairo.pdf");

        let thumbnail = context.block_on(render(&file, 100));
        let detailed = context.block_on(load_detailed(&file, 2048));

        let thumbnail = thumbnail.expect("the thumbnail is drawn");
        assert_eq!((thumbnail.width(), thumbnail.height()), (100, 71));
        let detailed = detailed.expect("the page is drawn");
        assert_eq!((detailed.width, detailed.height), (842, 595));
        assert!(detailed.is_vector);
        assert_eq!(detailed.texture.width(), 2048);
    }

    #[test]
    fn a_postscript_drawing_is_drawn_with_a_transparent_background() {
        if !ghostscript_is_installed() {
            return;
        }
        let context = glib::MainContext::new();
        let file = layered_fixture("pages-old-illustrator.ai");

        let detailed = context.block_on(load_detailed(&file, 640));

        let detailed = detailed.expect("the drawing is drawn");
        assert_eq!((detailed.width, detailed.height), (320, 200));
        assert!(detailed.is_vector);
        assert_eq!(detailed.texture.width(), 640);
    }

    #[test]
    fn a_protected_or_damaged_page_file_gives_no_picture_and_its_problem() {
        if !ghostscript_is_installed() {
            return;
        }
        let context = glib::MainContext::new();
        for (name, expected) in [
            (
                "pages-locked.pdf",
                crate::page_renderer::PageProblem::Protected,
            ),
            (
                "pages-damaged.pdf",
                crate::page_renderer::PageProblem::Damaged,
            ),
        ] {
            let file = layered_fixture(name);
            assert!(context.block_on(render(&file, 64)).is_none(), "{name}");
            assert_eq!(
                context.block_on(super::preview_problem(&file)),
                Some(super::PreviewProblem::Pages(expected)),
                "{name}"
            );
        }
    }

    #[test]
    fn the_thumbnail_of_a_page_without_a_box_in_its_header_is_small_and_kept() {
        if !ghostscript_is_installed() {
            return;
        }
        let context = glib::MainContext::new();
        let folder = std::env::temp_dir().join(format!("pigoune-late-box-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let file = folder.join("late.eps");
        std::fs::write(
            &file,
            "%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: (atend)\n%%EndComments\n0 0 moveto 100 0 lineto 100 50 lineto 0 50 lineto fill\nshowpage\n%%Trailer\n%%BoundingBox: 0 0 100 50\n%%EOF\n",
        )
        .expect("written");

        let thumbnail = context.block_on(super::thumbnail_from(
            std::future::ready(Some(file.clone())),
            &folder.join("thumbnail.png"),
        ));
        let read = context.block_on(render(&file, 1600));

        let _ = std::fs::remove_dir_all(&folder);
        let thumbnail = thumbnail.expect("the thumbnail is drawn");
        assert_eq!(thumbnail.width().max(thumbnail.height()), 256);
        let read = read.expect("the page is drawn");
        assert!(read.height() > 4000, "its text must stay readable");
    }

    #[test]
    fn decodes_left_behind_never_pile_up() {
        const REQUESTS: usize = 12;
        let context = glib::MainContext::new();
        let started = Arc::new(AtomicUsize::new(0));
        let gate = Arc::new(Mutex::new(()));
        let closed = gate.lock().expect("the gate");

        context.block_on(async {
            for _ in 0..REQUESTS {
                let (started, gate) = (started.clone(), gate.clone());
                let left_behind = context.spawn_local(super::decoded(move || {
                    started.fetch_add(1, Ordering::SeqCst);
                    drop(gate.lock());
                    Some(())
                }));
                glib::timeout_future(Duration::from_millis(10)).await;
                left_behind.abort();
            }
        });
        let while_closed = started.load(Ordering::SeqCst);
        drop(closed);
        let last = context.block_on(super::decoded(|| Some("the last one")));

        assert_eq!(last, Some("the last one"));
        assert!(while_closed <= 4, "{while_closed} at once");
        assert!(started.load(Ordering::SeqCst) <= 4, "{started:?} in all");
    }

    #[test]
    fn loads_left_behind_keep_their_slot_until_their_end() {
        const REQUESTS: usize = 12;
        let context = glib::MainContext::new();
        let slots = crate::load_slots::LoadSlots::new(2);
        let started = Rc::new(Cell::new(0));
        let (open_gate, gate) = async_channel::bounded::<()>(1);

        let last = context.block_on(async {
            for _ in 0..REQUESTS {
                let (started, gate) = (started.clone(), gate.clone());
                let load = super::until_its_end(slots.clone(), async move {
                    started.set(started.get() + 1);
                    let _ = gate.recv().await;
                    Some(())
                });
                let left_behind = context.spawn_local(load);
                glib::timeout_future(Duration::from_millis(5)).await;
                left_behind.abort();
            }
            assert_eq!(started.get(), 2, "at once");
            drop(open_gate);
            super::until_its_end(slots.clone(), async { Some("the last one") }).await
        });

        assert_eq!(last, Some("the last one"));
        assert_eq!(started.get(), 2, "in all");
    }

    #[test]
    fn slow_drawings_left_behind_never_delay_a_photo() {
        let context = glib::MainContext::new();
        let folder = std::env::temp_dir().join(format!("pigoune-turns-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        let (photo, drawing) = (folder.join("photo.png"), folder.join("drawing.SVG"));
        fs::write(&photo, one_pixel().save_to_png_bytes()).expect("written");
        fs::write(
            &drawing,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>"#,
        )
        .expect("written");
        let held: Vec<_> =
            super::DRAWING_SLOTS.with(|slots| std::iter::from_fn(|| slots.try_acquire()).collect());

        let (waited, shown) = context.block_on(async {
            let patience = Duration::from_secs(1);
            let waited = glib::future_with_timeout(patience, load_detailed(&drawing, 64)).await;
            (waited.is_err(), load_detailed(&photo, 64).await)
        });
        drop(held);

        let _ = fs::remove_dir_all(&folder);
        assert!(waited, "drawings take turns");
        assert!(shown.is_some(), "the photo is shown at once");
    }

    #[test]
    fn huge_images_wait_for_their_turn() {
        let context = glib::MainContext::new();
        let folder = std::env::temp_dir().join(format!("pigoune-huge-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        let written = |name: &str, width: i32, height: i32| {
            let row = usize::try_from(width).expect("a width");
            let pixels = vec![90_u8; row * usize::try_from(height).expect("a height")];
            let picture = gdk::MemoryTexture::new(
                width,
                height,
                gdk::MemoryFormat::G8,
                &glib::Bytes::from_owned(pixels),
                row,
            );
            let file = folder.join(name);
            picture.save_to_png(&file).expect("written");
            file
        };
        let (huge, ordinary) = (
            written("huge.png", 8000, 4100),
            written("small.png", 600, 300),
        );
        let held: Vec<_> = super::HUGE_IMAGE_SLOTS
            .with(|slots| std::iter::from_fn(|| slots.try_acquire()).collect());

        let (waited, small) = context.block_on(async {
            let small = render(&ordinary, 256).await;
            let patience = Duration::from_secs(2);
            (
                glib::future_with_timeout(patience, render(&huge, 256)).await,
                small,
            )
        });
        drop(held);
        let shown = context.block_on(render(&huge, 256));

        let _ = fs::remove_dir_all(&folder);
        assert_eq!(small.map(|small| small.width()), Some(256));
        assert!(waited.is_err(), "it did not wait");
        assert_eq!(shown.map(|shown| shown.width()), Some(256));
    }

    #[test]
    fn very_heavy_files_are_read_one_at_a_time() {
        let context = glib::MainContext::new();
        let folder = std::env::temp_dir().join(format!("pigoune-heavy-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        let picture = one_pixel();
        let (heavy, ordinary) = (folder.join("heavy.png"), folder.join("ordinary.png"));
        for file in [&heavy, &ordinary] {
            picture.save_to_png(file).expect("written");
        }
        fs::File::options()
            .write(true)
            .open(&heavy)
            .and_then(|file| file.set_len(super::HEAVY_FILE_BYTES + 1))
            .expect("made longer");
        let held = super::HEAVY_FILE_SLOTS.with(super::LoadSlots::try_acquire);
        assert!(held.is_some(), "nothing heavy is being read");

        let patience = Duration::from_secs(1);
        let (small, thumbnail, full) = context.block_on(async {
            (
                load_detailed(&ordinary, 64).await,
                glib::future_with_timeout(patience, render(&heavy, 64)).await,
                glib::future_with_timeout(patience, load_detailed(&heavy, 64)).await,
            )
        });
        drop(held);
        let next = context.block_on(glib::future_with_timeout(
            Duration::from_secs(20),
            render(&heavy, 64),
        ));

        let _ = fs::remove_dir_all(&folder);
        assert!(small.is_some(), "an ordinary file does not wait");
        assert!(thumbnail.is_err(), "the thumbnail did not wait");
        assert!(full.is_err(), "the full image did not wait");
        assert!(next.is_ok(), "the turn was never given back");
    }

    #[test]
    fn a_huge_deep_image_is_shown_in_eight_bits_with_its_colors() {
        let context = glib::MainContext::new();
        let folder = std::env::temp_dir().join(format!("pigoune-deep-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        let written = |name: &str, width: i32, height: i32| {
            let row = usize::try_from(width).expect("a width") * 6;
            let rows = usize::try_from(height).expect("a height");
            let color: Vec<u8> = [0xC8C8_u16, 0x6464, 0x1414]
                .into_iter()
                .flat_map(u16::to_ne_bytes)
                .collect();
            let picture = gdk::MemoryTexture::new(
                width,
                height,
                gdk::MemoryFormat::R16g16b16,
                &glib::Bytes::from_owned(color.repeat(row / 6 * rows)),
                row,
            );
            let file = folder.join(name);
            picture.save_to_png(&file).expect("written");
            file
        };
        let (huge, ordinary) = (
            written("huge.png", 8000, 4100),
            written("small.png", 60, 30),
        );

        let (huge, ordinary) = context.block_on(async {
            (
                super::load_shown(&huge, 64).await,
                super::load_shown(&ordinary, 64).await,
            )
        });

        let _ = fs::remove_dir_all(&folder);
        let (huge, ordinary) = (huge.expect("read").texture, ordinary.expect("read").texture);
        assert!(super::is_needlessly_deep(&ordinary), "left as it was");
        let wide = gdk::MemoryTextureBuilder::new()
            .set_width(1)
            .set_height(1)
            .set_format(gdk::MemoryFormat::R16g16b16)
            .set_color_state(&gdk::ColorState::srgb_linear())
            .set_stride(6)
            .set_bytes(Some(&glib::Bytes::from_static(&[0; 6])))
            .build();
        assert!(!super::is_needlessly_deep(&wide), "its shades need them");
        let gray = gdk::MemoryTexture::new(
            1,
            1,
            gdk::MemoryFormat::G16,
            &glib::Bytes::from_static(&[0; 2]),
            2,
        );
        assert!(
            !super::is_needlessly_deep(gray.upcast_ref()),
            "two bytes are already less"
        );
        assert_eq!(huge.format(), gdk::MemoryFormat::R8g8b8a8);
        assert_eq!((huge.width(), huge.height()), (8000, 4100));
        let mut downloader = gdk::TextureDownloader::new(&huge);
        downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
        let (bytes, _) = downloader.download_bytes();
        assert_eq!(&bytes[..4], &[200, 100, 20, 255]);
    }

    #[test]
    fn a_gimp_image_is_drawn_from_its_layers() {
        let context = glib::MainContext::new();
        let file = layered_fixture("gimp-basic.xcf");

        let thumbnail = context.block_on(render(&file, 20));
        let detailed = context.block_on(load_detailed(&file, 2048));

        let thumbnail = thumbnail.expect("the thumbnail is drawn");
        assert_eq!((thumbnail.width(), thumbnail.height()), (20, 15));
        let detailed = detailed.expect("the full image is drawn");
        assert_eq!((detailed.width, detailed.height), (200, 150));
        assert!(!detailed.is_vector);
        assert!(!detailed.approximate);
    }

    #[test]
    fn a_gimp_image_using_an_unreproduced_mode_is_flagged_as_approximate() {
        let context = glib::MainContext::new();
        let file = layered_fixture("gimp-composed/mode_color_erase.xcf");

        let detailed = context.block_on(load_detailed(&file, 2048));

        assert!(detailed.expect("the image is drawn").approximate);
    }

    #[test]
    fn a_damaged_gimp_image_gives_no_picture_and_a_problem() {
        let context = glib::MainContext::new();
        let file = layered_fixture("gimp-cut.xcf");

        assert!(context.block_on(render(&file, 20)).is_none());
        assert_eq!(
            context.block_on(super::preview_problem(&file)),
            Some(super::PreviewProblem::Gimp(
                pigoune_core::XcfError::Unreadable
            ))
        );
    }

    fn layered_fixture(name: &str) -> std::path::PathBuf {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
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
    fn a_krita_or_openraster_image_is_drawn_from_its_merged_image() {
        let context = glib::MainContext::new();
        for name in ["gradient.kra", "gradient.ora"] {
            let thumbnail = context.block_on(render(&layered_fixture(name), 8));
            let detailed = context.block_on(load_detailed(&layered_fixture(name), 2048));

            let thumbnail = thumbnail.expect(name);
            assert_eq!((thumbnail.width(), thumbnail.height()), (8, 4), "{name}");
            let detailed = detailed.expect(name);
            assert_eq!((detailed.width, detailed.height), (16, 8), "{name}");
        }
    }

    #[test]
    fn files_written_by_krita_and_gimp_are_drawn() {
        let context = glib::MainContext::new();
        for name in [
            "krita-real.kra",
            "krita-real.ora",
            "gimp-real.ora",
            "gimp-real.psd",
            "gimp-real.tga",
            "gimp-real.qoi",
        ] {
            let drawn = context.block_on(render(&layered_fixture(name), 256));

            let drawn = drawn.expect(name);
            assert_eq!((drawn.width(), drawn.height()), (64, 40), "{name}");
        }
    }

    #[test]
    fn a_real_krita_file_without_a_merged_image_is_drawn_from_its_preview() {
        let drawn = glib::MainContext::new()
            .block_on(render(&layered_fixture("krita-real-no-merged.kra"), 256));

        let drawn = drawn.expect("the preview is drawn");
        assert_eq!((drawn.width(), drawn.height()), (256, 160));
    }

    #[test]
    fn a_macos_icon_is_drawn_from_its_largest_image() {
        let context = glib::MainContext::new();

        let thumbnail = context.block_on(render(&layered_fixture("modern.icns"), 128));
        let detailed = context.block_on(load_detailed(&layered_fixture("modern.icns"), 2048));

        let thumbnail = thumbnail.expect("the thumbnail is drawn");
        assert_eq!((thumbnail.width(), thumbnail.height()), (128, 128));
        let detailed = detailed.expect("the full image is drawn");
        assert_eq!((detailed.width, detailed.height), (256, 256));
        assert!(!detailed.is_vector);
    }

    #[test]
    fn an_old_macos_icon_without_a_modern_image_gives_no_picture() {
        let drawn =
            glib::MainContext::new().block_on(render(&layered_fixture("broken-legacy.icns"), 256));

        assert!(drawn.is_none());
    }

    #[test]
    fn texture_and_render_files_are_drawn() {
        let context = glib::MainContext::new();
        for name in [
            "texture-uncompressed.tga",
            "texture-rle.tga",
            "texture-gray.tga",
            "texture-dxt5.dds",
            "texture.qoi",
            "texture.exr",
        ] {
            let drawn = context.block_on(render(&layered_fixture(name), 8));

            let drawn = drawn.expect(name);
            assert_eq!((drawn.width(), drawn.height()), (8, 4), "{name}");
        }
    }

    #[test]
    fn an_old_style_macos_icon_is_decoded_and_drawn() {
        let drawn =
            glib::MainContext::new().block_on(render(&layered_fixture("legacy-rgb.icns"), 64));

        let drawn = drawn.expect("the icon is drawn");
        assert_eq!((drawn.width(), drawn.height()), (64, 64));
    }

    #[test]
    fn a_compressed_svg_is_drawn_as_a_vector() {
        let context = glib::MainContext::new();

        let thumbnail = context.block_on(render(&layered_fixture("plain.svgz"), 24));
        let detailed = context.block_on(load_detailed(&layered_fixture("plain.svgz"), 480));

        let thumbnail = thumbnail.expect("the thumbnail is drawn");
        assert_eq!((thumbnail.width(), thumbnail.height()), (24, 12));
        let detailed = detailed.expect("the full image is drawn");
        assert!(detailed.is_vector);
        assert_eq!((detailed.width, detailed.height), (48, 24));
    }

    #[test]
    fn an_icon_without_transparency_shows_its_colors_at_every_size() {
        let file = layered_fixture("icon-without-transparency.ico");
        let context = glib::MainContext::new();
        let corner = |texture: &gdk::Texture| {
            let mut downloader = gdk::TextureDownloader::new(texture);
            downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
            downloader.download_bytes().0[..4].to_vec()
        };
        let (red, blue) = ([220, 60, 20, 255], [20, 120, 220, 255]);

        let thumbnail = context.block_on(render(&file, 256)).expect("drawn");
        assert_eq!((thumbnail.width(), thumbnail.height()), (32, 32));
        assert_eq!(corner(&thumbnail), blue);

        let detailed = context.block_on(load_detailed(&file, 640)).expect("drawn");
        assert_eq!((detailed.width, detailed.height), (32, 32));
        assert_eq!(corner(&detailed.texture), blue);

        for (side, color) in [(16, red), (32, blue)] {
            let size = Dimensions::new(side, side).expect("valid");
            let icon = context.block_on(load_icon_size(&file, size));
            let icon = icon.expect("every size is drawn");
            assert_eq!((icon.width, icon.height), (side, side));
            assert_eq!(corner(&icon.texture), color, "{side}");
        }
    }

    #[test]
    fn a_krita_image_without_a_merged_image_is_drawn_from_its_preview() {
        let drawn =
            glib::MainContext::new().block_on(render(&layered_fixture("lightweight.kra"), 256));

        let drawn = drawn.expect("the preview is drawn");
        assert_eq!((drawn.width(), drawn.height()), (8, 4));
    }

    #[test]
    fn a_photoshop_image_that_cannot_be_read_gives_no_picture() {
        let zipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../pigoune-core/tests/fixtures/no-preview.psd");

        let drawn = glib::MainContext::new().block_on(render(&zipped, 256));

        assert!(drawn.is_none());
    }

    #[test]
    fn small_images_keep_their_size() {
        assert_eq!(fit_within(48, 32, 256), (48, 32));
    }

    #[test]
    fn large_images_shrink_keeping_their_proportions() {
        assert_eq!(fit_within(4000, 3000, 256), (256, 192));
        assert_eq!(fit_within(300, 1200, 256), (64, 256));
    }

    #[test]
    fn drawings_are_scaled_up_to_the_full_size() {
        assert_eq!(scaled_to(100, 100, 256), (256, 256));
        assert_eq!(scaled_to(98, 49, 256), (256, 128));
    }

    #[test]
    fn extreme_proportions_keep_at_least_one_pixel() {
        assert_eq!(fit_within(10_000, 1, 256), (256, 1));
        assert_eq!(fit_within(0, 0, 256), (1, 1));
    }

    #[test]
    fn a_thumbnail_is_written_whole_with_its_folders() {
        let workspace = std::env::temp_dir().join(format!("pigoune-cache-{}", std::process::id()));
        fs::create_dir_all(&workspace).expect("workspace");
        let destination = workspace.join("cache/thumbnails/256/asset.png");

        pigoune_core::write_thumbnail_file(&destination, b"content").expect("thumbnail written");

        assert_eq!(fs::read(&destination).expect("readable"), b"content");
        let leftovers = fs::read_dir(destination.parent().expect("folder"))
            .expect("folder readable")
            .count();
        fs::remove_dir_all(&workspace).expect("workspace removed");
        assert_eq!(leftovers, 1);
    }

    #[test]
    fn a_large_texture_is_shrunk_to_the_asked_size_keeping_its_colors() {
        let pixels = glib::Bytes::from_owned([20_u8, 80, 200, 255].repeat(600 * 400));
        let texture: gdk::Texture =
            gdk::MemoryTexture::new(600, 400, gdk::MemoryFormat::R8g8b8a8, &pixels, 600 * 4)
                .upcast();

        let shrunk = shrink(&texture, 256, 171).expect("texture shrunk");

        assert_eq!((shrunk.width(), shrunk.height()), (256, 171));
        let colors = asset_colors::rgba_pixels(&shrunk);
        assert!(colors.chunks(4).all(|pixel| pixel == [20, 80, 200, 255]));
    }

    #[test]
    fn a_stored_thumbnail_is_read_back_and_a_damaged_one_is_ignored() {
        let workspace = std::env::temp_dir().join(format!("pigoune-stored-{}", std::process::id()));
        fs::create_dir_all(&workspace).expect("workspace");
        let stored = workspace.join("cache/stored.png");
        let damaged = workspace.join("cache/damaged.png");
        let missing = workspace.join("cache/missing.png");
        let pixels = glib::Bytes::from_owned(vec![200_u8; 3 * 4 * 4]);
        let texture = gdk::MemoryTexture::new(3, 4, gdk::MemoryFormat::R8g8b8a8, &pixels, 12);
        pigoune_core::write_thumbnail_file(&stored, &texture.save_to_png_bytes()).expect("stored");
        pigoune_core::write_thumbnail_file(&damaged, b"\x89PNG\r\n\x1a\nbroken")
            .expect("damaged written");

        let context = glib::MainContext::new();
        let read_back = context.block_on(load_stored(&stored));
        let from_damaged = context.block_on(load_stored(&damaged));
        let from_missing = context.block_on(load_stored(&missing));

        fs::remove_dir_all(&workspace).expect("workspace removed");
        let read_back = read_back.expect("stored thumbnail is read back");
        assert_eq!((read_back.width(), read_back.height()), (3, 4));
        assert!(from_damaged.is_none());
        assert!(from_missing.is_none());
    }

    #[test]
    fn a_thumbnail_that_is_a_link_is_never_loaded() {
        let workspace = std::env::temp_dir().join(format!("pigoune-linked-{}", std::process::id()));
        fs::create_dir_all(workspace.join("cache")).expect("workspace");
        let outside = workspace.join("outside.png");
        let pixels = glib::Bytes::from_owned(vec![200_u8; 3 * 4 * 4]);
        let texture = gdk::MemoryTexture::new(3, 4, gdk::MemoryFormat::R8g8b8a8, &pixels, 12);
        fs::write(&outside, texture.save_to_png_bytes()).expect("outside image");
        let linked = workspace.join("cache/linked.png");
        std::os::unix::fs::symlink(&outside, &linked).expect("link");
        let broken = workspace.join("cache/broken.png");
        std::os::unix::fs::symlink(workspace.join("nothing.png"), &broken).expect("link");

        let context = glib::MainContext::new();
        let from_link = context.block_on(load_stored(&linked));
        let from_broken = context.block_on(load_stored(&broken));
        let still_a_link = fs::symlink_metadata(&linked).expect("link").is_symlink();
        let outside_kept =
            fs::read(&outside).expect("outside") == texture.save_to_png_bytes().to_vec();

        fs::remove_dir_all(&workspace).expect("workspace removed");
        assert!(from_link.is_none());
        assert!(from_broken.is_none());
        assert!(still_a_link);
        assert!(outside_kept);
    }

    struct Linked {
        workspace: std::path::PathBuf,
        original: pigoune_core::OriginalFile,
        thumbnail_file: std::path::PathBuf,
        outside: std::path::PathBuf,
    }

    fn library_whose_original_is_a_link(label: &str) -> Linked {
        let id = asset_id(1);
        let workspace =
            std::env::temp_dir().join(format!("pigoune-{label}-{}", std::process::id()));
        let folder = workspace.join(format!("files/01/{id}"));
        fs::create_dir_all(&folder).expect("original folder");
        let outside = workspace.join("outside.png");
        let pixels = glib::Bytes::from_owned(vec![90_u8; 3 * 4 * 4]);
        let texture = gdk::MemoryTexture::new(3, 4, gdk::MemoryFormat::R8g8b8a8, &pixels, 12);
        fs::write(&outside, texture.save_to_png_bytes()).expect("outside image");
        std::os::unix::fs::symlink(&outside, folder.join("logo.png")).expect("link");
        let original = pigoune_core::OriginalFile::new(
            &workspace,
            id,
            std::path::Path::new(&format!("files/01/{id}/logo.png")),
        )
        .expect("a conforming record");
        let thumbnail_file = workspace.join(format!("cache/thumbnails/256/01/{id}.png"));
        Linked {
            workspace,
            original,
            thumbnail_file,
            outside,
        }
    }

    #[test]
    fn a_stored_thumbnail_is_shown_without_looking_at_the_original() {
        let linked = library_whose_original_is_a_link("stored-first");
        let pixels = glib::Bytes::from_owned(vec![200_u8; 3 * 4 * 4]);
        let texture = gdk::MemoryTexture::new(3, 4, gdk::MemoryFormat::R8g8b8a8, &pixels, 12);
        pigoune_core::write_thumbnail_file(&linked.thumbnail_file, &texture.save_to_png_bytes())
            .expect("stored");

        let shown = glib::MainContext::new()
            .block_on(thumbnail_of(Some(&linked.original), &linked.thumbnail_file));

        fs::remove_dir_all(&linked.workspace).expect("workspace removed");
        let shown = shown.expect("the stored thumbnail is shown");
        assert_eq!((shown.width(), shown.height()), (3, 4));
    }

    #[test]
    fn without_a_stored_thumbnail_a_linked_original_is_never_decoded() {
        let linked = library_whose_original_is_a_link("linked-original");

        let shown = glib::MainContext::new()
            .block_on(thumbnail_of(Some(&linked.original), &linked.thumbnail_file));

        let stored = linked.thumbnail_file.exists();
        let outside_kept = linked.outside.is_file();
        fs::remove_dir_all(&linked.workspace).expect("workspace removed");
        assert!(shown.is_none());
        assert!(!stored);
        assert!(outside_kept);
    }

    #[test]
    fn a_record_without_an_original_of_its_own_shows_nothing() {
        let linked = library_whose_original_is_a_link("no-original");
        let pixels = glib::Bytes::from_owned(vec![200_u8; 3 * 4 * 4]);
        let texture = gdk::MemoryTexture::new(3, 4, gdk::MemoryFormat::R8g8b8a8, &pixels, 12);
        pigoune_core::write_thumbnail_file(&linked.thumbnail_file, &texture.save_to_png_bytes())
            .expect("stored");

        let shown = glib::MainContext::new().block_on(thumbnail_of(None, &linked.thumbnail_file));

        fs::remove_dir_all(&linked.workspace).expect("workspace removed");
        assert!(shown.is_none());
    }
}
