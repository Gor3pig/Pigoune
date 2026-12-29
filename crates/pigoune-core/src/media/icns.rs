use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;

use super::archive::crc32;
use super::{Dimensions, InspectError};

const SIGNATURE: &[u8; 4] = b"icns";
const HEADER_LENGTH: u64 = 8;
const HEADER_BYTES: usize = 8;
const MOST_ENTRIES: usize = 512;
const MOST_IMAGE_BYTES: u64 = 64 * 1024 * 1024;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_2000_SIGNATURES: [&[u8]; 2] = [b"\0\0\0\x0cjP  \r\n\x87\n", b"\xFF\x4F\xFF\x51"];
const SIGNATURE_LENGTH: usize = 12;
const KNOWN_SIDES: [([u8; 4], u32); 17] = [
    (*b"icp4", 16),
    (*b"icp5", 32),
    (*b"icp6", 64),
    (*b"ic07", 128),
    (*b"ic08", 256),
    (*b"ic09", 512),
    (*b"ic10", 1024),
    (*b"ic11", 32),
    (*b"ic12", 64),
    (*b"ic13", 256),
    (*b"ic14", 512),
    (*b"ic04", 16),
    (*b"ic05", 32),
    (*b"is32", 16),
    (*b"il32", 32),
    (*b"ih32", 48),
    (*b"it32", 128),
];

const LEGACY_IMAGES: [([u8; 4], [u8; 4], u32); 4] = [
    (*b"is32", *b"s8mk", 16),
    (*b"il32", *b"l8mk", 32),
    (*b"ih32", *b"h8mk", 48),
    (*b"it32", *b"t8mk", 128),
];
const PACKED_WITH_ALPHA: &[u8] = b"ARGB";
const LEGACY_LARGE_HEADER: usize = 4;
const LEGACY_LARGEST_SIDE: u32 = 128;
const MOST_LEGACY_BYTES: u64 = 4 * 1024 * 1024;
const RUN_FLAG: u8 = 0x80;
const RUN_OFFSET: usize = 125;
const PNG_SIGNATURE_BYTES: &[u8] = b"\x89PNG\r\n\x1a\n";
const PNG_RGBA_HEADER: [u8; 5] = [8, 6, 0, 0, 0];

struct Entry {
    kind: [u8; 4],
    side: u32,
    data_offset: u64,
    data_length: u64,
    is_modern_image: bool,
}

#[must_use]
pub fn is_icns_file(path: &Path) -> bool {
    let mut signature = [0_u8; SIGNATURE.len()];
    File::open(path)
        .and_then(|mut file| file.read_exact(&mut signature))
        .is_ok()
        && signature == *SIGNATURE
}

pub fn embedded_sizes(path: &Path) -> Result<Vec<Dimensions>, InspectError> {
    let mut file = File::open(path).map_err(|_| InspectError::Unreadable)?;
    let entries = read_entries(&mut file)?;
    let mut sides: Vec<u32> = entries.iter().map(|entry| entry.side).collect();
    sides.sort_unstable();
    sides.dedup();
    if sides.is_empty() {
        return Err(InspectError::Unreadable);
    }
    Ok(sides
        .into_iter()
        .filter_map(|side| Dimensions::new(side, side))
        .collect())
}

#[must_use]
pub fn largest_image(path: &Path) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    let entries = read_entries(&mut file).ok()?;
    let modern = entries
        .iter()
        .filter(|entry| entry.is_modern_image && entry.data_length <= MOST_IMAGE_BYTES)
        .max_by_key(|entry| entry.side);
    let legacy = LEGACY_IMAGES
        .iter()
        .filter(|legacy| entries.iter().any(|entry| entry.kind == legacy.0))
        .max_by_key(|legacy| legacy.2);
    match (modern, legacy) {
        (Some(modern), Some(legacy)) if modern.side < legacy.2 => {
            legacy_png(&mut file, &entries, legacy).or_else(|| bytes_of(&mut file, modern))
        }
        (Some(modern), _) => bytes_of(&mut file, modern),
        (None, Some(legacy)) => legacy_png(&mut file, &entries, legacy),
        (None, None) => None,
    }
}

#[must_use]
pub fn is_icns(bytes: &[u8]) -> bool {
    bytes.starts_with(SIGNATURE)
}

#[must_use]
pub fn image_of_size(bytes: &[u8], size: Dimensions) -> Option<Vec<u8>> {
    let wanted = size.width();
    if size.height() != wanted {
        return None;
    }
    let mut file = Cursor::new(bytes);
    let entries = read_entries(&mut file).ok()?;
    let (modern, older): (Vec<&Entry>, Vec<&Entry>) = entries
        .iter()
        .filter(|entry| entry.side == wanted)
        .partition(|entry| entry.is_modern_image);
    let images: Vec<Vec<u8>> = modern
        .into_iter()
        .rev()
        .filter(|entry| entry.data_length <= MOST_IMAGE_BYTES)
        .filter_map(|entry| bytes_of(&mut file, entry))
        .collect();
    if let Some(png) = images.iter().find(|image| image.starts_with(PNG_SIGNATURE)) {
        return Some(png.clone());
    }
    older
        .into_iter()
        .find_map(|entry| packed_png(&mut file, entry))
        .or_else(|| {
            let legacy = LEGACY_IMAGES.iter().find(|legacy| legacy.2 == wanted)?;
            legacy_png(&mut file, &entries, legacy)
        })
        .or_else(|| images.into_iter().next())
}

fn packed_png<R: Read + Seek>(file: &mut R, entry: &Entry) -> Option<Vec<u8>> {
    if entry.data_length > MOST_LEGACY_BYTES {
        return None;
    }
    let data = bytes_of(file, entry)?;
    let packed = data.strip_prefix(PACKED_WITH_ALPHA)?;
    let side = usize::try_from(entry.side).ok()?;
    let [alpha, red, green, blue] = unpack_planes(packed, side * side)?;
    let rgba = interleaved([&red, &green, &blue, &alpha]);
    Some(encode_png(entry.side, entry.side, &rgba))
}

fn interleaved(planes: [&[u8]; 4]) -> Vec<u8> {
    let [red, green, blue, alpha] = planes;
    red.iter()
        .zip(green)
        .zip(blue)
        .zip(alpha)
        .flat_map(|(((red, green), blue), alpha)| [*red, *green, *blue, *alpha])
        .collect()
}

fn bytes_of<R: Read + Seek>(file: &mut R, entry: &Entry) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(entry.data_offset)).ok()?;
    let mut data = Vec::new();
    file.by_ref()
        .take(entry.data_length)
        .read_to_end(&mut data)
        .ok()?;
    (u64::try_from(data.len()).ok()? == entry.data_length).then_some(data)
}

fn legacy_png<R: Read + Seek>(
    file: &mut R,
    entries: &[Entry],
    legacy: &([u8; 4], [u8; 4], u32),
) -> Option<Vec<u8>> {
    let rgba = legacy_rgba(file, entries, legacy)?;
    Some(encode_png(legacy.2, legacy.2, &rgba))
}

fn legacy_rgba<R: Read + Seek>(
    file: &mut R,
    entries: &[Entry],
    legacy: &([u8; 4], [u8; 4], u32),
) -> Option<Vec<u8>> {
    let colors = entries.iter().find(|entry| entry.kind == legacy.0)?;
    if colors.data_length > MOST_LEGACY_BYTES {
        return None;
    }
    let packed = bytes_of(file, colors)?;
    let side = usize::try_from(legacy.2).ok()?;
    let pixels = side * side;
    let skipped = if legacy.2 == LEGACY_LARGEST_SIDE {
        LEGACY_LARGE_HEADER
    } else {
        0
    };
    let [red, green, blue] = unpack_planes(packed.get(skipped..)?, pixels)?;
    let alpha = match entries.iter().find(|entry| entry.kind == legacy.1) {
        Some(mask) if mask.data_length == u64::try_from(pixels).ok()? => bytes_of(file, mask)?,
        _ => vec![255; pixels],
    };
    Some(interleaved([&red, &green, &blue, &alpha]))
}

fn unpack_planes<const PLANES: usize>(data: &[u8], pixels: usize) -> Option<[Vec<u8>; PLANES]> {
    let mut planes = [const { Vec::new() }; PLANES];
    let mut position = 0;
    for plane in &mut planes {
        while plane.len() < pixels {
            let marker = *data.get(position)?;
            position += 1;
            if marker & RUN_FLAG != 0 {
                let count = usize::from(marker) - RUN_OFFSET;
                let value = *data.get(position)?;
                position += 1;
                plane.extend(std::iter::repeat_n(value, count));
            } else {
                let count = usize::from(marker) + 1;
                plane.extend_from_slice(data.get(position..position + count)?);
                position += count;
            }
        }
        if plane.len() != pixels {
            return None;
        }
    }
    Some(planes)
}

fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let row_bytes = usize::try_from(width).unwrap_or(0) * 4;
    let mut filtered = Vec::with_capacity(rgba.len() + usize::try_from(height).unwrap_or(0));
    for row in rgba.chunks_exact(row_bytes) {
        filtered.push(0);
        filtered.extend_from_slice(row);
    }
    let mut header = width.to_be_bytes().to_vec();
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&PNG_RGBA_HEADER);
    let mut png = PNG_SIGNATURE_BYTES.to_vec();
    png_chunk(&mut png, *b"IHDR", &header);
    png_chunk(
        &mut png,
        *b"IDAT",
        &miniz_oxide::deflate::compress_to_vec_zlib(&filtered, 6),
    );
    png_chunk(&mut png, *b"IEND", &[]);
    png
}

fn png_chunk(png: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
    png.extend_from_slice(&u32::try_from(data.len()).unwrap_or(0).to_be_bytes());
    let start = png.len();
    png.extend_from_slice(&kind);
    png.extend_from_slice(data);
    let checksum = crc32(&png[start..]);
    png.extend_from_slice(&checksum.to_be_bytes());
}

fn read_entries<R: Read + Seek>(reader: &mut R) -> Result<Vec<Entry>, InspectError> {
    let length = reader
        .seek(SeekFrom::End(0))
        .map_err(|_| InspectError::Unreadable)?;
    reader
        .seek(SeekFrom::Start(0))
        .map_err(|_| InspectError::Unreadable)?;
    let mut header = [0_u8; HEADER_BYTES];
    reader
        .read_exact(&mut header)
        .map_err(|_| InspectError::Unreadable)?;
    if header[..4] != *SIGNATURE {
        return Err(InspectError::Unsupported);
    }
    let declared = u64::from(u32::from_be_bytes([
        header[4], header[5], header[6], header[7],
    ]));
    let end = declared.clamp(HEADER_LENGTH, length);
    let mut entries = Vec::new();
    let mut offset = HEADER_LENGTH;
    while offset + HEADER_LENGTH <= end && entries.len() < MOST_ENTRIES {
        reader
            .seek(SeekFrom::Start(offset))
            .map_err(|_| InspectError::Unreadable)?;
        let mut entry_header = [0_u8; HEADER_BYTES];
        reader
            .read_exact(&mut entry_header)
            .map_err(|_| InspectError::Unreadable)?;
        let kind = [
            entry_header[0],
            entry_header[1],
            entry_header[2],
            entry_header[3],
        ];
        let size = u64::from(u32::from_be_bytes([
            entry_header[4],
            entry_header[5],
            entry_header[6],
            entry_header[7],
        ]));
        if size < HEADER_LENGTH || offset + size > end {
            break;
        }
        let known_side = KNOWN_SIDES
            .iter()
            .find(|known| known.0 == kind)
            .map(|known| known.1)
            .or_else(|| {
                LEGACY_IMAGES
                    .iter()
                    .find(|legacy| legacy.1 == kind)
                    .map(|legacy| legacy.2)
            });
        if let Some(side) = known_side {
            let data_offset = offset + HEADER_LENGTH;
            let data_length = size - HEADER_LENGTH;
            entries.push(Entry {
                kind,
                side,
                data_offset,
                data_length,
                is_modern_image: starts_like_an_image(reader, data_length)?,
            });
        }
        offset += size;
    }
    Ok(entries)
}

fn starts_like_an_image<R: Read>(reader: &mut R, data_length: u64) -> Result<bool, InspectError> {
    let wanted = usize::try_from(data_length.min(SIGNATURE_LENGTH as u64))
        .map_err(|_| InspectError::Unreadable)?;
    let mut start = vec![0_u8; wanted];
    reader
        .read_exact(&mut start)
        .map_err(|_| InspectError::Unreadable)?;
    Ok(start.starts_with(PNG_SIGNATURE)
        || JPEG_2000_SIGNATURES
            .iter()
            .any(|signature| start.starts_with(signature)))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{embedded_sizes, image_of_size, is_icns_file, largest_image};
    use crate::media::{Dimensions, InspectError};

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    fn sides(path: &Path) -> Vec<u32> {
        embedded_sizes(path)
            .expect("the sizes are read")
            .into_iter()
            .map(crate::media::Dimensions::width)
            .collect()
    }

    #[test]
    fn lists_the_sizes_of_a_modern_icon_file() {
        assert_eq!(sides(&fixture("modern.icns")), [16, 32, 128, 256]);
    }

    #[test]
    fn an_old_icon_file_still_lists_its_sizes_but_has_no_image_to_draw() {
        assert_eq!(sides(&fixture("broken-legacy.icns")), [16, 32]);
        assert_eq!(largest_image(&fixture("broken-legacy.icns")), None);
    }

    #[test]
    fn an_old_style_icon_is_decoded_with_its_mask() {
        let path = fixture("legacy-rgb.icns");
        let mut file = std::fs::File::open(&path).expect("the fixture exists");
        let entries = super::read_entries(&mut file).expect("the entries are read");
        let largest = super::LEGACY_IMAGES[3];

        let rgba = super::legacy_rgba(&mut file, &entries, &largest).expect("the pixels");

        let at = |x: usize, y: usize| {
            let start = (y * 128 + x) * 4;
            [
                rgba[start],
                rgba[start + 1],
                rgba[start + 2],
                rgba[start + 3],
            ]
        };
        assert_eq!(rgba.len(), 128 * 128 * 4);
        assert_eq!(at(100, 20), [200, 40, 128, 255]);
        assert_eq!(at(5, 60), [10, 120, 128, 128]);
    }

    #[test]
    fn an_old_style_icon_gives_a_png_of_its_largest_size() {
        let image = largest_image(&fixture("legacy-rgb.icns")).expect("an image");

        let size = imagesize::blob_size(&image).expect("a png");
        assert_eq!((size.width, size.height), (128, 128));
    }

    #[test]
    fn the_largest_image_is_extracted() {
        let image = largest_image(&fixture("modern.icns")).expect("an image");

        let size = imagesize::blob_size(&image).expect("a png");
        assert_eq!((size.width, size.height), (256, 256));
    }

    fn square(side: u32) -> Dimensions {
        Dimensions::new(side, side).expect("valid dimensions")
    }

    fn drawn_side(bytes: &[u8], side: u32) -> Option<usize> {
        let image = image_of_size(bytes, square(side))?;
        let drawn = imagesize::blob_size(&image).expect("a png");
        assert_eq!(drawn.width, drawn.height);
        Some(drawn.width)
    }

    fn icon_file(entries: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
        let length = 8 + entries
            .iter()
            .map(|(_, data)| 8 + data.len())
            .sum::<usize>();
        let mut bytes = b"icns".to_vec();
        bytes.extend(u32::try_from(length).expect("small").to_be_bytes());
        for (kind, data) in entries {
            bytes.extend(kind);
            bytes.extend(u32::try_from(8 + data.len()).expect("small").to_be_bytes());
            bytes.extend(data);
        }
        bytes
    }

    fn plain_planes(values: &[u8], pixels: usize) -> Vec<u8> {
        let mut packed = Vec::new();
        for value in values {
            let mut left = pixels;
            while left > 0 {
                let count = left.min(130);
                packed.extend([u8::try_from(count + 125).expect("a run"), *value]);
                left -= count;
            }
        }
        packed
    }

    #[test]
    fn every_listed_size_has_its_own_image() {
        for name in ["modern.icns", "legacy-rgb.icns"] {
            let bytes = std::fs::read(fixture(name)).expect("fixture");
            for side in sides(&fixture(name)) {
                let expected = usize::try_from(side).expect("small");
                assert_eq!(drawn_side(&bytes, side), Some(expected), "{name} {side}");
            }
        }
    }

    #[test]
    fn the_largest_size_is_the_image_shown_first() {
        for name in ["modern.icns", "legacy-rgb.icns"] {
            let path = fixture(name);
            let bytes = std::fs::read(&path).expect("fixture");
            let largest = sides(&path).last().copied().expect("a size");
            assert_eq!(image_of_size(&bytes, square(largest)), largest_image(&path));
        }
    }

    #[test]
    fn a_small_image_packed_with_its_transparency_is_drawn() {
        let mut data = b"ARGB".to_vec();
        data.extend(plain_planes(&[128, 200, 40, 10], 16 * 16));
        let bytes = icon_file(&[(*b"ic04", data)]);

        let image = image_of_size(&bytes, square(16)).expect("an image");

        let expected = super::encode_png(16, 16, &[200, 40, 10, 128].repeat(16 * 16));
        assert_eq!(image, expected);
    }

    #[test]
    fn an_old_style_image_is_preferred_to_one_that_no_loader_reads() {
        let legacy = std::fs::read(fixture("legacy-rgb.icns")).expect("fixture");
        let mut jpeg_2000 = super::JPEG_2000_SIGNATURES[0].to_vec();
        jpeg_2000.extend([0; 20]);
        let mut bytes = legacy.clone();
        bytes.extend(b"ic07");
        bytes.extend(40_u32.to_be_bytes());
        bytes.extend(&jpeg_2000);
        let length = u32::try_from(bytes.len()).expect("small");
        bytes[4..8].copy_from_slice(&length.to_be_bytes());

        assert_eq!(
            image_of_size(&bytes, square(128)),
            image_of_size(&legacy, square(128))
        );
        let alone = icon_file(&[(*b"ic07", jpeg_2000.clone())]);
        assert_eq!(image_of_size(&alone, square(128)), Some(jpeg_2000));
    }

    #[test]
    fn a_size_that_is_absent_or_cannot_be_read_gives_no_image() {
        let modern = std::fs::read(fixture("modern.icns")).expect("fixture");
        let broken = std::fs::read(fixture("broken-legacy.icns")).expect("fixture");

        assert_eq!(drawn_side(&modern, 512), None);
        assert_eq!(drawn_side(&broken, 16), None);
        assert_eq!(
            image_of_size(&modern, Dimensions::new(16, 32).expect("valid")),
            None
        );
        assert_eq!(drawn_side(b"not an icon", 16), None);
    }

    #[test]
    fn other_files_are_not_icon_files() {
        assert!(is_icns_file(&fixture("modern.icns")));
        assert!(!is_icns_file(&fixture("red-dot.png")));
        assert!(!is_icns_file(&fixture("missing.icns")));
        assert_eq!(
            embedded_sizes(&fixture("red-dot.png")),
            Err(InspectError::Unsupported)
        );
    }

    #[test]
    fn never_panics_on_truncated_or_damaged_files() {
        let folder = std::env::temp_dir().join(format!("pigoune-icns-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        let path = folder.join("damaged.icns");
        for name in ["modern.icns", "legacy-rgb.icns"] {
            let valid = std::fs::read(fixture(name)).expect("fixture");
            for length in (0..valid.len()).step_by(37) {
                std::fs::write(&path, &valid[..length]).expect("file");
                let _ = embedded_sizes(&path);
                let _ = largest_image(&path);
            }
            for position in (0..400).step_by(3) {
                for value in [0, 1, 0x7f, 0xff] {
                    let mut damaged = valid.clone();
                    damaged[position] = value;
                    std::fs::write(&path, &damaged).expect("file");
                    let _ = embedded_sizes(&path);
                    let _ = largest_image(&path);
                    let _ = image_of_size(&damaged, square(16));
                    let _ = image_of_size(&damaged, square(128));
                }
            }
        }
        std::fs::remove_dir_all(&folder).expect("folder removed");
    }
}
