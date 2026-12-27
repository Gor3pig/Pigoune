use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::Path;

use super::{Dimensions, InspectError, png};

const HEADER_LENGTH: usize = 6;
const ENTRY_LENGTH: usize = 16;
const FULL_SIDE: u32 = 256;
const SINGLE_IMAGE_OFFSET: usize = HEADER_LENGTH + ENTRY_LENGTH;
const PLANES: u16 = 1;
const BITS_PER_PIXEL: u16 = 32;
const SIGNATURE: [u8; 4] = [0, 0, 1, 0];
const MOST_FILE_BYTES: u64 = 64 * 1024 * 1024;
const LARGEST_DECODED_DETAIL: u16 = 256;

struct Entry {
    size: Option<Dimensions>,
    length: u64,
    offset: u64,
}

impl Entry {
    fn fits_in(&self, file_length: u64) -> bool {
        self.length > 0
            && self
                .offset
                .checked_add(self.length)
                .is_some_and(|end| end <= file_length)
    }
}

pub fn embedded_sizes(path: &Path) -> Result<Vec<Dimensions>, InspectError> {
    let file = File::open(path).map_err(|_| InspectError::Unreadable)?;
    let file_length = file.metadata().map_err(|_| InspectError::Unreadable)?.len();
    let entries = read_entries(&mut BufReader::new(file)).map_err(|_| InspectError::Unreadable)?;
    let sizes: BTreeSet<Dimensions> = entries
        .iter()
        .filter(|entry| entry.fits_in(file_length))
        .filter_map(|entry| entry.size)
        .collect();
    if sizes.is_empty() {
        return Err(InspectError::Unreadable);
    }
    Ok(sizes.into_iter().collect())
}

fn read_entries(reader: &mut impl Read) -> io::Result<Vec<Entry>> {
    let mut header = [0; HEADER_LENGTH];
    reader.read_exact(&mut header)?;
    let count = u16::from_le_bytes([header[4], header[5]]);

    let mut entries = Vec::new();
    for _ in 0..count {
        let mut entry = [0; ENTRY_LENGTH];
        reader.read_exact(&mut entry)?;
        entries.push(Entry {
            size: Dimensions::new(side(entry[0]), side(entry[1])),
            length: u64::from(u32::from_le_bytes([
                entry[8], entry[9], entry[10], entry[11],
            ])),
            offset: u64::from(u32::from_le_bytes([
                entry[12], entry[13], entry[14], entry[15],
            ])),
        });
    }
    Ok(entries)
}

#[cfg(test)]
fn read_sizes(reader: &mut impl Read) -> io::Result<Vec<Dimensions>> {
    let sizes: BTreeSet<Dimensions> = read_entries(reader)?
        .into_iter()
        .filter_map(|entry| entry.size)
        .collect();
    Ok(sizes.into_iter().collect())
}

#[must_use]
pub fn single_size_icon(bytes: &[u8], size: Dimensions) -> Option<Vec<u8>> {
    let header = bytes.get(..HEADER_LENGTH)?;
    let count = usize::from(u16::from_le_bytes([header[4], header[5]]));
    let entries = bytes.get(HEADER_LENGTH..HEADER_LENGTH + count * ENTRY_LENGTH)?;
    let (entry, image) = entries
        .as_chunks::<ENTRY_LENGTH>()
        .0
        .iter()
        .filter(|entry| Dimensions::new(side(entry[0]), side(entry[1])) == Some(size))
        .filter_map(|entry| Some((entry, image_of(bytes, entry)?)))
        .max_by_key(|(entry, image)| (u16::from_le_bytes([entry[6], entry[7]]), image.len()))?;
    let mut icon = Vec::with_capacity(SINGLE_IMAGE_OFFSET + image.len());
    icon.extend([0, 0, 1, 0, 1, 0]);
    icon.extend(&entry[..12]);
    icon.extend(u32::try_from(SINGLE_IMAGE_OFFSET).ok()?.to_le_bytes());
    icon.extend(image);
    Some(icon)
}

#[must_use]
pub fn is_icon_file(path: &Path) -> bool {
    let mut signature = [0; 4];
    File::open(path)
        .and_then(|mut file| file.read_exact(&mut signature))
        .is_ok()
        && signature == SIGNATURE
}

#[must_use]
pub fn picture_to_unwrap_from_file(path: &Path) -> Option<Vec<u8>> {
    if !is_icon_file(path) || fs::metadata(path).ok()?.len() > MOST_FILE_BYTES {
        return None;
    }
    picture_to_unwrap(&fs::read(path).ok()?).map(<[u8]>::to_vec)
}

#[must_use]
pub fn picture_to_unwrap(icon: &[u8]) -> Option<&[u8]> {
    let header = icon.get(..HEADER_LENGTH)?;
    if !header.starts_with(&SIGNATURE) {
        return None;
    }
    let count = usize::from(u16::from_le_bytes([header[4], header[5]]));
    let entries = icon.get(HEADER_LENGTH..HEADER_LENGTH + count * ENTRY_LENGTH)?;
    let entry = entry_chosen_by_the_decoder(entries.as_chunks::<ENTRY_LENGTH>().0)?;
    let picture = image_of(icon, entry)?;
    let png::PictureHeader {
        width,
        height,
        has_eight_bit_alpha,
    } = png::picture_header(picture)?;
    let fits_its_entry =
        width.min(FULL_SIDE) == side(entry[0]) && height.min(FULL_SIDE) == side(entry[1]);
    (fits_its_entry && !has_eight_bit_alpha).then_some(picture)
}

fn entry_chosen_by_the_decoder(entries: &[[u8; ENTRY_LENGTH]]) -> Option<&[u8; ENTRY_LENGTH]> {
    let planes = |entry: &[u8; ENTRY_LENGTH]| u16::from_le_bytes([entry[4], entry[5]]);
    let depth = |entry: &[u8; ENTRY_LENGTH]| u16::from_le_bytes([entry[6], entry[7]]);
    if entries
        .iter()
        .any(|entry| planes(entry).max(depth(entry)) > LARGEST_DECODED_DETAIL)
    {
        return None;
    }
    let score = |entry: &[u8; ENTRY_LENGTH]| (depth(entry), side(entry[0]) * side(entry[1]));
    let (last, others) = entries.split_last()?;
    Some(others.iter().fold(last, |best, entry| {
        if score(entry) > score(best) {
            entry
        } else {
            best
        }
    }))
}

#[must_use]
pub fn icon_from_pngs(images: &[(Dimensions, &[u8])]) -> Option<Vec<u8>> {
    let count = u16::try_from(images.len()).ok()?;
    let mut icon = vec![0, 0, 1, 0];
    icon.extend(count.to_le_bytes());
    let mut offset = HEADER_LENGTH + ENTRY_LENGTH * images.len();
    for (size, png) in images {
        icon.extend([
            stored_side(size.width())?,
            stored_side(size.height())?,
            0,
            0,
        ]);
        icon.extend(PLANES.to_le_bytes());
        icon.extend(BITS_PER_PIXEL.to_le_bytes());
        icon.extend(u32::try_from(png.len()).ok()?.to_le_bytes());
        icon.extend(u32::try_from(offset).ok()?.to_le_bytes());
        offset += png.len();
    }
    for (_, png) in images {
        icon.extend(*png);
    }
    Some(icon)
}

fn stored_side(side: u32) -> Option<u8> {
    if side == FULL_SIDE {
        Some(0)
    } else {
        u8::try_from(side).ok().filter(|stored| *stored > 0)
    }
}

fn image_of<'a>(bytes: &'a [u8], entry: &[u8; ENTRY_LENGTH]) -> Option<&'a [u8]> {
    let length = usize::try_from(u32::from_le_bytes(entry[8..12].try_into().ok()?)).ok()?;
    let offset = usize::try_from(u32::from_le_bytes(entry[12..16].try_into().ok()?)).ok()?;
    bytes.get(offset..offset.checked_add(length)?)
}

fn side(stored: u8) -> u32 {
    if stored == 0 {
        FULL_SIDE
    } else {
        u32::from(stored)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        icon_from_pngs, is_icon_file, picture_to_unwrap, picture_to_unwrap_from_file, read_entries,
        read_sizes, single_size_icon,
    };
    use crate::media::Dimensions;

    struct Image {
        side: u8,
        bit_count: u16,
        data: Vec<u8>,
    }

    fn icon_with(images: &[Image]) -> Vec<u8> {
        let count = u16::try_from(images.len()).expect("few entries");
        let mut bytes = vec![0, 0, 1, 0];
        bytes.extend(count.to_le_bytes());
        let mut offset = 6 + 16 * images.len();
        for image in images {
            bytes.extend([image.side, image.side, 0, 0, 1, 0]);
            bytes.extend(image.bit_count.to_le_bytes());
            bytes.extend(
                u32::try_from(image.data.len())
                    .expect("small")
                    .to_le_bytes(),
            );
            bytes.extend(u32::try_from(offset).expect("small").to_le_bytes());
            offset += image.data.len();
        }
        for image in images {
            bytes.extend(&image.data);
        }
        bytes
    }

    fn image(side: u8, bit_count: u16, data: &[u8]) -> Image {
        Image {
            side,
            bit_count,
            data: data.to_vec(),
        }
    }

    fn ico(sides: &[(u8, u8)]) -> Vec<u8> {
        let count = u16::try_from(sides.len()).expect("few entries");
        let mut bytes = vec![0, 0, 1, 0];
        bytes.extend(count.to_le_bytes());
        for &(width, height) in sides {
            bytes.extend([width, height]);
            bytes.extend([0; 14]);
        }
        bytes
    }

    fn dimensions(width: u32, height: u32) -> Dimensions {
        Dimensions::new(width, height).expect("valid dimensions")
    }

    #[test]
    fn sizes_are_listed_from_smallest_to_largest_without_repetition() {
        let bytes = ico(&[(48, 48), (16, 16), (32, 32), (16, 16)]);
        assert_eq!(
            read_sizes(&mut bytes.as_slice()).expect("readable"),
            [dimensions(16, 16), dimensions(32, 32), dimensions(48, 48)]
        );
    }

    #[test]
    fn a_zero_side_means_256_pixels() {
        let bytes = ico(&[(0, 0)]);
        assert_eq!(
            read_sizes(&mut bytes.as_slice()).expect("readable"),
            [dimensions(256, 256)]
        );
    }

    fn sizes_present_in(bytes: &[u8]) -> Vec<Dimensions> {
        let entries = read_entries(&mut &bytes[..]).expect("readable");
        let file_length = u64::try_from(bytes.len()).expect("small");
        entries
            .iter()
            .filter(|entry| entry.fits_in(file_length))
            .filter_map(|entry| entry.size)
            .collect()
    }

    #[test]
    fn an_entry_whose_image_is_missing_is_not_counted() {
        let bytes = ico(&[(0, 0)]);
        assert!(sizes_present_in(&bytes).is_empty());
    }

    #[test]
    fn an_entry_whose_image_is_inside_the_file_is_counted() {
        let bytes = icon_with(&[image(16, 32, b"small"), image(32, 32, b"medium")]);
        assert_eq!(
            sizes_present_in(&bytes),
            [dimensions(16, 16), dimensions(32, 32)]
        );
    }

    #[test]
    fn an_image_running_past_the_end_of_the_file_is_not_counted() {
        let bytes = icon_with(&[image(16, 32, b"small"), image(32, 32, b"medium")]);
        assert_eq!(
            sizes_present_in(&bytes[..bytes.len() - 1]),
            [dimensions(16, 16)]
        );
    }

    #[test]
    fn a_truncated_directory_is_unreadable() {
        let bytes = ico(&[(16, 16), (32, 32)]);
        assert!(read_sizes(&mut &bytes[..30]).is_err());
    }

    #[test]
    fn the_chosen_size_becomes_an_icon_of_its_own() {
        let bytes = icon_with(&[image(16, 32, b"small"), image(32, 32, b"medium")]);

        let icon = single_size_icon(&bytes, dimensions(32, 32)).expect("size exists");

        assert_eq!(&icon[..6], [0, 0, 1, 0, 1, 0]);
        assert_eq!(&icon[6..8], [32, 32]);
        assert_eq!(&icon[14..18], 6_u32.to_le_bytes());
        assert_eq!(&icon[18..22], 22_u32.to_le_bytes());
        assert_eq!(&icon[22..], b"medium");
        assert_eq!(
            read_sizes(&mut icon.as_slice()).expect("readable"),
            [dimensions(32, 32)]
        );
    }

    #[test]
    fn the_richest_copy_of_a_size_is_chosen() {
        let bytes = icon_with(&[
            image(16, 4, b"poor"),
            image(16, 32, b"rich"),
            image(16, 8, b"middle"),
        ]);

        let icon = single_size_icon(&bytes, dimensions(16, 16)).expect("size exists");

        assert_eq!(&icon[22..], b"rich");
    }

    #[test]
    fn a_full_side_size_is_found() {
        let bytes = icon_with(&[image(0, 32, b"large")]);

        let icon = single_size_icon(&bytes, dimensions(256, 256)).expect("size exists");

        assert_eq!(&icon[22..], b"large");
    }

    #[test]
    fn a_missing_size_or_a_truncated_image_gives_nothing() {
        let bytes = icon_with(&[image(16, 32, b"small")]);

        assert_eq!(single_size_icon(&bytes, dimensions(48, 48)), None);
        assert_eq!(
            single_size_icon(&bytes[..bytes.len() - 2], dimensions(16, 16)),
            None
        );
        assert_eq!(single_size_icon(&bytes[..10], dimensions(16, 16)), None);
    }

    #[test]
    fn an_icon_is_assembled_from_several_pictures() {
        let small = b"small picture".as_slice();
        let large = b"large picture".as_slice();
        let icon = icon_from_pngs(&[(dimensions(16, 16), small), (dimensions(256, 256), large)])
            .expect("icon assembled");

        assert_eq!(
            read_sizes(&mut icon.as_slice()).expect("readable"),
            [dimensions(16, 16), dimensions(256, 256)]
        );
        let single = single_size_icon(&icon, dimensions(256, 256)).expect("size found");
        assert!(single.ends_with(large));
    }

    #[test]
    fn an_icon_side_cannot_exceed_256_pixels() {
        assert_eq!(icon_from_pngs(&[(dimensions(300, 300), b"picture")]), None);
    }

    fn png(side: u32, depth: u8, color: u8, has_transparency: bool) -> Vec<u8> {
        let chunk = |kind: &[u8; 4], data: &[u8]| {
            let length = u32::try_from(data.len()).expect("small").to_be_bytes();
            [&length[..], kind, data, &[0; 4]].concat()
        };
        let side = side.to_be_bytes();
        let header = [&side[..], &side, &[depth, color, 0, 0, 0]].concat();
        let transparency = if has_transparency {
            chunk(b"tRNS", &[0; 6])
        } else {
            Vec::new()
        };
        [
            b"\x89PNG\r\n\x1a\n".to_vec(),
            chunk(b"IHDR", &header),
            transparency,
            chunk(b"IDAT", &[1; 9]),
            chunk(b"IEND", &[]),
        ]
        .concat()
    }

    fn is_unwrapped(picture: &[u8]) -> bool {
        picture_to_unwrap(&icon_with(&[image(16, 32, picture)])) == Some(picture)
    }

    #[test]
    fn a_picture_without_transparency_is_taken_out_of_its_icon() {
        for (depth, color) in [(8, 0), (8, 2), (8, 3), (4, 3), (8, 4), (16, 2), (16, 6)] {
            assert!(
                is_unwrapped(&png(16, depth, color, false)),
                "{depth} {color}"
            );
        }
        assert!(is_unwrapped(&png(16, 8, 0, true)));
        assert!(is_unwrapped(&png(16, 16, 2, true)));
    }

    #[test]
    fn a_picture_the_decoder_reads_stays_in_its_icon() {
        for (depth, color, has_transparency) in
            [(8, 6, false), (8, 2, true), (8, 3, true), (4, 3, true)]
        {
            assert!(!is_unwrapped(&png(16, depth, color, has_transparency)));
        }
        assert!(!is_unwrapped(b"a bitmap of an old icon"));
    }

    #[test]
    fn only_the_picture_the_decoder_would_choose_counts() {
        let opaque = png(32, 8, 2, false);
        let transparent = png(16, 8, 6, false);

        let large_opaque = icon_with(&[image(32, 32, &opaque), image(16, 32, &transparent)]);
        assert_eq!(picture_to_unwrap(&large_opaque), Some(&opaque[..]));

        let deep_transparent = icon_with(&[image(32, 24, &opaque), image(16, 32, &transparent)]);
        assert_eq!(picture_to_unwrap(&deep_transparent), None);

        let other = png(32, 8, 0, false);
        let twins = icon_with(&[image(32, 32, &opaque), image(32, 32, &other)]);
        assert_eq!(picture_to_unwrap(&twins), Some(&other[..]));
    }

    #[test]
    fn a_picture_that_lies_about_its_size_stays_in_its_icon() {
        assert!(!is_unwrapped(&png(48, 8, 2, false)));
        let largest = png(512, 8, 2, false);
        let icon = icon_with(&[image(0, 32, &largest)]);
        assert_eq!(picture_to_unwrap(&icon), Some(&largest[..]));
    }

    #[test]
    fn a_damaged_icon_gives_no_picture() {
        let icon = icon_with(&[image(16, 32, &png(16, 8, 2, false))]);
        for length in 0..icon.len() {
            assert_eq!(picture_to_unwrap(&icon[..length]), None, "{length}");
        }
        for position in 0..icon.len() {
            for value in [0, 1, 127, 255] {
                let mut damaged = icon.clone();
                damaged[position] = value;
                let _ = picture_to_unwrap(&damaged);
            }
        }
    }

    #[test]
    fn only_icon_files_are_opened_to_take_a_picture_out() {
        let fixture = |name: &str| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(name)
        };
        assert!(is_icon_file(&fixture("icon-gray.ico")));
        assert!(picture_to_unwrap_from_file(&fixture("icon-gray.ico")).is_some());
        assert!(is_icon_file(&fixture("icon-with-transparency.ico")));
        assert!(picture_to_unwrap_from_file(&fixture("icon-with-transparency.ico")).is_none());
        assert!(!is_icon_file(&fixture("red-dot.png")));
        assert!(picture_to_unwrap_from_file(&fixture("red-dot.png")).is_none());
        assert!(!is_icon_file(&fixture("missing.ico")));
    }
}
