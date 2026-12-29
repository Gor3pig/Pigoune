mod archive;
mod bmp;
mod color;
mod dimensions;
mod format;
mod frame_timing;
mod gif;
mod icns;
mod ico;
mod jpeg;
mod layered;
mod orientation;
mod pages;
mod png;
mod psd;
mod rgb;
mod shape;
mod svg;
mod svgz;
mod tga;
mod visual_detail;
mod visual_hash;
mod webp;
mod xcf;
mod xcf_blend;
mod xcf_composite;

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

pub use archive::{Archive, ArchiveEntry, ArchiveError, first_stored_text};
pub use color::{
    AssetColor, DominantColor, dominant_colors, dominant_from_text, dominant_text,
    families_from_text, families_text,
};
pub use dimensions::Dimensions;
pub use format::AssetFormat;
pub use ico::{
    icon_from_pngs, is_icon_file, picture_to_unwrap as icon_picture_to_unwrap,
    picture_to_unwrap_from_file as icon_file_picture_to_unwrap, single_size_icon,
};
pub use layered::{is_layered_file, layered_format_of, layered_preview_png};
pub use pages::{PageFile, page_count, page_file};
pub use png::png_without_notes;
pub use xcf::{
    BaseType, LayerInfo, LayerKind, LayerRole, Precision, SampleFormat, SampleGrid, Samples,
    XcfDocument, XcfError, XcfReader, gimp_dimensions, is_gimp_file,
};
pub use xcf_composite::{
    GimpRender, compose_image, gimp_file_is_intact, gimp_problem, render_gimp_file,
};

#[must_use]
pub fn container_format_of(path: &Path) -> Option<AssetFormat> {
    layered::layered_format_of(path)
        .or_else(|| icns::is_icns_file(path).then_some(AssetFormat::Icns))
}

#[must_use]
pub fn icon_picture_of_size(bytes: &[u8], size: Dimensions) -> Option<Vec<u8>> {
    if icns::is_icns(bytes) {
        return icns::image_of_size(bytes, size);
    }
    let icon = ico::single_size_icon(bytes, size)?;
    let picture = ico::picture_to_unwrap(&icon).map(<[u8]>::to_vec);
    Some(picture.unwrap_or(icon))
}

#[must_use]
pub fn container_preview(path: &Path) -> Option<Vec<u8>> {
    match container_format_of(path)? {
        AssetFormat::Icns => icns::largest_image(path),
        _ => layered::layered_preview_png(path),
    }
}
pub use jpeg::{JpegEnd, jpeg_end};
pub use psd::{
    PsdError, is_photoshop_file, photoshop_file_is_intact, photoshop_problem, read_merged_image,
    read_merged_image_file, read_merged_image_from,
};
pub use rgb::Rgb;
pub use shape::{AssetShape, shapes_from_text, shapes_text};
pub use visual_detail::{VisualAnalysis, VisualDetail, visual_analysis, visual_detail};
pub use visual_hash::{VisualHash, visual_hash};

const HEADER_LENGTH: u64 = 4096;
pub const LARGEST_SIDE: u32 = 65_535;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaInfo {
    pub format: AssetFormat,
    pub dimensions: Option<Dimensions>,
    pub is_animated: bool,
    pub embedded_sizes: Vec<Dimensions>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimationTiming {
    pub frames: usize,
    pub duration: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectError {
    Unsupported,
    Unreadable,
}

pub fn inspect(path: &Path) -> Result<MediaInfo, InspectError> {
    let header = read_header(path)?;
    if let Some(format) = format::detect_binary(&header) {
        return inspect_binary(path, format);
    }
    if format::looks_like_markup(&header) {
        return svg::inspect(path);
    }
    if tga::is_tga_file(path, &header) {
        return tga::inspect(path);
    }
    Err(InspectError::Unsupported)
}

#[must_use]
pub fn animation_timing(path: &Path, format: AssetFormat) -> Option<AnimationTiming> {
    match format {
        AssetFormat::Gif => gif::timing(path),
        AssetFormat::Png => png::timing(path),
        AssetFormat::Webp => webp::timing(path),
        _ => None,
    }
}

fn read_header(path: &Path) -> Result<Vec<u8>, InspectError> {
    let file = File::open(path).map_err(|_| InspectError::Unreadable)?;
    let mut header = Vec::new();
    file.take(HEADER_LENGTH)
        .read_to_end(&mut header)
        .map_err(|_| InspectError::Unreadable)?;
    Ok(header)
}

fn inspect_binary(path: &Path, format: AssetFormat) -> Result<MediaInfo, InspectError> {
    match format {
        AssetFormat::Kra | AssetFormat::Ora => return layered::inspect(path, format),
        AssetFormat::Svgz => return svgz::inspect(path),
        AssetFormat::Pdf | AssetFormat::Eps | AssetFormat::Ai => {
            return pages::inspect(path, format);
        }
        AssetFormat::Xcf => {
            return Ok(MediaInfo {
                format,
                dimensions: Some(probe_dimensions(path, format)?),
                is_animated: false,
                embedded_sizes: Vec::new(),
            });
        }
        AssetFormat::Icns => {
            let embedded_sizes = icns::embedded_sizes(path)?;
            return Ok(MediaInfo {
                format,
                dimensions: embedded_sizes.last().copied(),
                is_animated: false,
                embedded_sizes,
            });
        }
        _ => {}
    }
    if format == AssetFormat::Ico {
        let embedded_sizes = ico::embedded_sizes(path)?;
        return Ok(MediaInfo {
            format,
            dimensions: embedded_sizes.last().copied(),
            is_animated: false,
            embedded_sizes,
        });
    }

    Ok(MediaInfo {
        format,
        dimensions: Some(probe_dimensions(path, format)?),
        is_animated: is_animated(path, format)?,
        embedded_sizes: Vec::new(),
    })
}

pub fn dimensions_of(path: &Path, format: AssetFormat) -> Option<Dimensions> {
    probe_dimensions(path, format).ok()
}

fn probe_dimensions(path: &Path, format: AssetFormat) -> Result<Dimensions, InspectError> {
    let dimensions = if format == AssetFormat::Bmp {
        bmp::size(path)?
    } else if matches!(
        format,
        AssetFormat::Pdf | AssetFormat::Eps | AssetFormat::Ai
    ) {
        pages::dimensions_of(path, format).ok_or(InspectError::Unreadable)?
    } else if format == AssetFormat::Xcf {
        xcf::gimp_file_dimensions(path).ok_or(InspectError::Unreadable)?
    } else {
        let size = imagesize::size(path).map_err(|_| InspectError::Unreadable)?;
        let width = u32::try_from(size.width).map_err(|_| InspectError::Unreadable)?;
        let height = u32::try_from(size.height).map_err(|_| InspectError::Unreadable)?;
        Dimensions::new(width, height).ok_or(InspectError::Unreadable)?
    };
    if dimensions.width().max(dimensions.height()) > LARGEST_SIDE {
        return Err(InspectError::Unreadable);
    }
    if orientation::swaps_sides(path, format) {
        return Dimensions::new(dimensions.height(), dimensions.width())
            .ok_or(InspectError::Unreadable);
    }
    Ok(dimensions)
}

pub fn is_animated(path: &Path, format: AssetFormat) -> Result<bool, InspectError> {
    match format {
        AssetFormat::Gif => gif::is_animated(path),
        AssetFormat::Png => png::is_animated(path),
        AssetFormat::Webp => webp::is_animated(path),
        _ => Ok(false),
    }
}
