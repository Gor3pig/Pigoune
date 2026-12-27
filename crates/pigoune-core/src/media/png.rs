use std::fs::File;
use std::io::{self, BufReader, Read, Seek};
use std::path::Path;
use std::time::Duration;

use super::frame_timing::FrameTally;
use super::{AnimationTiming, InspectError};

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const SIGNATURE_LENGTH: i64 = 8;
const CHUNK_HEADER_LENGTH: usize = 8;
const CHUNK_CHECKSUM_LENGTH: i64 = 4;
const CHUNK_FRAME_LENGTH: usize = 12;
const IMAGE_HEADER: &[u8; 4] = b"IHDR";
const ANIMATION_CONTROL: &[u8; 4] = b"acTL";
const FRAME_CONTROL: &[u8; 4] = b"fcTL";
const IMAGE_DATA: &[u8; 4] = b"IDAT";
const IMAGE_END: &[u8; 4] = b"IEND";
const TRANSPARENCY: &[u8; 4] = b"tRNS";
const EIGHT_BITS: u8 = 8;
const COLOR: u8 = 2;
const PALETTE: u8 = 3;
const COLOR_WITH_ALPHA: u8 = 6;
const FRAME_DELAY_OFFSET: usize = 20;
const FRAME_DELAY_END: usize = 24;
const DEFAULT_DELAY_DENOMINATOR: u16 = 100;
const MICROSECONDS_PER_SECOND: u64 = 1_000_000;
const FRAMES_OF_AN_ANIMATION: u32 = 2;
const PICTURE_CHUNKS: [&[u8; 4]; 16] = [
    IMAGE_HEADER,
    IMAGE_DATA,
    IMAGE_END,
    b"PLTE",
    b"tRNS",
    b"cHRM",
    b"gAMA",
    b"sBIT",
    b"sRGB",
    b"cICP",
    b"mDCV",
    b"cLLI",
    b"bKGD",
    b"hIST",
    b"pHYs",
    b"sPLT",
];
const LOOSE_COLOR_CHUNKS: [&[u8; 4]; 2] = [b"cHRM", b"gAMA"];
const EXACT_COLOR_CHUNKS: [&[u8; 4]; 2] = [b"sRGB", b"cICP"];
const NOTE_CHUNKS: [&[u8; 4]; 4] = [b"tEXt", b"zTXt", b"iTXt", b"tIME"];

enum Chunk {
    AnimationControl { frames: u32 },
    FrameControl { delay: Duration },
    ImageData,
    Other,
    End,
}

pub fn is_animated(path: &Path) -> Result<bool, InspectError> {
    let file = File::open(path).map_err(|_| InspectError::Unreadable)?;
    Ok(declared_frames(&mut BufReader::new(file))
        .is_some_and(|frames| frames >= FRAMES_OF_AN_ANIMATION))
}

pub fn timing(path: &Path) -> Option<AnimationTiming> {
    let file = File::open(path).ok()?;
    tally_frames(&mut BufReader::new(file)).timing()
}

#[must_use]
pub fn png_without_notes(png: &[u8]) -> Option<Vec<u8>> {
    let mut rest = png.strip_prefix(SIGNATURE)?;
    let mut kept = Vec::with_capacity(png.len());
    kept.extend_from_slice(SIGNATURE);
    let mut is_first = true;
    let (mut has_loose_colors, mut has_exact_colors) = (false, false);
    loop {
        let (chunk, following) = split_chunk(rest)?;
        let kind = chunk
            .get(4..CHUNK_HEADER_LENGTH)?
            .first_chunk::<4>()
            .copied()?;
        if is_first && &kind != IMAGE_HEADER {
            return None;
        }
        is_first = false;
        has_loose_colors |= LOOSE_COLOR_CHUNKS.contains(&&kind);
        has_exact_colors |= EXACT_COLOR_CHUNKS.contains(&&kind);
        if PICTURE_CHUNKS.contains(&&kind) {
            kept.extend_from_slice(chunk);
        } else if !NOTE_CHUNKS.contains(&&kind) {
            return None;
        }
        if &kind == IMAGE_END {
            return (has_exact_colors || !has_loose_colors).then_some(kept);
        }
        rest = following;
    }
}

pub struct PictureHeader {
    pub width: u32,
    pub height: u32,
    pub has_eight_bit_alpha: bool,
}

pub fn picture_header(png: &[u8]) -> Option<PictureHeader> {
    let (header, mut rest) = split_chunk(png.strip_prefix(SIGNATURE)?)?;
    if header.get(4..8)? != IMAGE_HEADER {
        return None;
    }
    let side = |start: usize| {
        Some(u32::from_be_bytes(
            header.get(start..start + 4)?.try_into().ok()?,
        ))
    };
    let is_expanded_to_alpha = match header.get(16..18)? {
        [EIGHT_BITS, COLOR_WITH_ALPHA] => true,
        [EIGHT_BITS, COLOR] | [_, PALETTE] => {
            let mut has_transparency = false;
            while let Some((chunk, after)) = split_chunk(rest) {
                match chunk.get(4..8)? {
                    kind if kind == TRANSPARENCY => has_transparency = true,
                    kind if kind == IMAGE_DATA => break,
                    _ => {}
                }
                rest = after;
            }
            has_transparency
        }
        _ => false,
    };
    Some(PictureHeader {
        width: side(8)?,
        height: side(12)?,
        has_eight_bit_alpha: is_expanded_to_alpha,
    })
}

fn split_chunk(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let length = u32::from_be_bytes(*bytes.first_chunk::<4>()?);
    let whole = usize::try_from(length)
        .ok()?
        .checked_add(CHUNK_FRAME_LENGTH)?;
    bytes.split_at_checked(whole)
}

fn declared_frames(reader: &mut (impl Read + Seek)) -> Option<u32> {
    reader.seek_relative(SIGNATURE_LENGTH).ok()?;
    loop {
        match next_chunk(reader).ok()? {
            Chunk::AnimationControl { frames } => return Some(frames),
            Chunk::ImageData | Chunk::End => return None,
            Chunk::FrameControl { .. } | Chunk::Other => {}
        }
    }
}

fn tally_frames(reader: &mut (impl Read + Seek)) -> FrameTally {
    let mut tally = FrameTally::default();
    if reader.seek_relative(SIGNATURE_LENGTH).is_err() {
        return tally;
    }
    while let Ok(chunk) = next_chunk(reader) {
        match chunk {
            Chunk::FrameControl { delay } => tally.add(delay),
            Chunk::End => break,
            Chunk::AnimationControl { .. } | Chunk::ImageData | Chunk::Other => {}
        }
    }
    tally
}

fn next_chunk(reader: &mut (impl Read + Seek)) -> io::Result<Chunk> {
    let mut header = [0; 8];
    reader.read_exact(&mut header)?;
    let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
    let kind = [header[4], header[5], header[6], header[7]];
    match &kind {
        ANIMATION_CONTROL => animation_control(&read_data(reader, length)?),
        FRAME_CONTROL => frame_control(&read_data(reader, length)?),
        IMAGE_END => Ok(Chunk::End),
        IMAGE_DATA => skip_data(reader, length).map(|()| Chunk::ImageData),
        _ => skip_data(reader, length).map(|()| Chunk::Other),
    }
}

fn animation_control(data: &[u8]) -> io::Result<Chunk> {
    let frames = data.first_chunk::<4>().ok_or(io::ErrorKind::InvalidData)?;
    Ok(Chunk::AnimationControl {
        frames: u32::from_be_bytes(*frames),
    })
}

fn frame_control(data: &[u8]) -> io::Result<Chunk> {
    let delay = data
        .get(FRAME_DELAY_OFFSET..FRAME_DELAY_END)
        .ok_or(io::ErrorKind::InvalidData)?;
    Ok(Chunk::FrameControl {
        delay: frame_delay(
            u16::from_be_bytes([delay[0], delay[1]]),
            u16::from_be_bytes([delay[2], delay[3]]),
        ),
    })
}

fn skip_data(reader: &mut (impl Read + Seek), length: u32) -> io::Result<()> {
    reader.seek_relative(i64::from(length) + CHUNK_CHECKSUM_LENGTH)
}

fn read_data(reader: &mut (impl Read + Seek), length: u32) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    reader.take(u64::from(length)).read_to_end(&mut data)?;
    if data.len() != length as usize {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    reader.seek_relative(CHUNK_CHECKSUM_LENGTH)?;
    Ok(data)
}

fn frame_delay(numerator: u16, denominator: u16) -> Duration {
    let denominator = if denominator == 0 {
        DEFAULT_DELAY_DENOMINATOR
    } else {
        denominator
    };
    Duration::from_micros(u64::from(numerator) * MICROSECONDS_PER_SECOND / u64::from(denominator))
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::time::Duration;

    use super::{SIGNATURE, declared_frames, frame_delay, png_without_notes, tally_frames};

    fn chunk(kind: [u8; 4], data: &[u8]) -> Vec<u8> {
        let length = u32::try_from(data.len()).expect("small chunk");
        [&length.to_be_bytes()[..], &kind, data, &[0; 4]].concat()
    }

    fn frame_control(numerator: u16, denominator: u16) -> Vec<u8> {
        let mut data = vec![0; 20];
        data.extend(numerator.to_be_bytes());
        data.extend(denominator.to_be_bytes());
        data.extend([0, 0]);
        chunk(*b"fcTL", &data)
    }

    fn png(chunks: &[Vec<u8>]) -> Cursor<Vec<u8>> {
        Cursor::new([SIGNATURE.to_vec(), chunks.concat()].concat())
    }

    fn header() -> Vec<u8> {
        chunk(*b"IHDR", &[0; 13])
    }

    fn animation_control(frames: u32) -> Vec<u8> {
        chunk(*b"acTL", &[&frames.to_be_bytes()[..], &[0; 4]].concat())
    }

    #[test]
    fn a_still_png_declares_no_frames() {
        let mut file = png(&[header(), chunk(*b"IDAT", &[1, 2, 3]), chunk(*b"IEND", &[])]);
        assert_eq!(declared_frames(&mut file), None);
    }

    #[test]
    fn an_animated_png_declares_its_frames_before_the_image_data() {
        let mut file = png(&[
            header(),
            animation_control(3),
            frame_control(1, 10),
            chunk(*b"IDAT", &[1]),
            chunk(*b"IEND", &[]),
        ]);
        assert_eq!(declared_frames(&mut file), Some(3));
    }

    #[test]
    fn an_animation_control_after_the_image_data_is_ignored() {
        let mut file = png(&[header(), chunk(*b"IDAT", &[1]), animation_control(3)]);
        assert_eq!(declared_frames(&mut file), None);
    }

    #[test]
    fn every_frame_control_adds_its_delay() {
        let mut file = png(&[
            header(),
            animation_control(3),
            frame_control(1, 10),
            chunk(*b"IDAT", &[1]),
            frame_control(50, 1000),
            chunk(*b"fdAT", &[1]),
            frame_control(0, 0),
            chunk(*b"fdAT", &[1]),
            chunk(*b"IEND", &[]),
        ]);
        let timing = tally_frames(&mut file).timing().expect("frames found");
        assert_eq!(timing.frames, 3);
        assert_eq!(timing.duration, Duration::from_millis(100 + 50 + 100));
    }

    #[test]
    fn a_truncated_file_keeps_the_frames_read_so_far() {
        let mut bytes = png(&[header(), animation_control(2), frame_control(1, 5)]).into_inner();
        bytes.extend(&frame_control(1, 5)[..10]);
        assert_eq!(
            tally_frames(&mut Cursor::new(bytes))
                .timing()
                .map(|timing| timing.frames),
            Some(1)
        );
    }

    #[test]
    fn a_missing_denominator_means_hundredths_of_a_second() {
        assert_eq!(frame_delay(7, 0), Duration::from_millis(70));
        assert_eq!(frame_delay(1, 4), Duration::from_millis(250));
    }

    #[test]
    fn a_fast_animation_lasts_as_long_as_its_frames() {
        let ten_seconds = frame_delay(1, 60) * 600;
        assert!(ten_seconds.as_secs_f64() > 9.99, "{ten_seconds:?}");
    }

    fn bytes_of(chunks: &[Vec<u8>]) -> Vec<u8> {
        png(chunks).into_inner()
    }

    #[test]
    fn the_notes_of_a_png_are_dropped_and_the_picture_is_not_touched() {
        let picture = [
            header(),
            chunk(*b"sRGB", &[0]),
            chunk(*b"IDAT", &[1, 2]),
            chunk(*b"IDAT", &[3]),
            chunk(*b"IEND", &[]),
        ];
        let mut noted = picture.to_vec();
        noted.insert(1, chunk(*b"tEXt", b"Software\0someone"));
        noted.insert(3, chunk(*b"tIME", &[0; 7]));
        noted.insert(5, chunk(*b"iTXt", b"where"));
        noted.push(b"left after the end".to_vec());

        assert_eq!(
            png_without_notes(&bytes_of(&noted)),
            Some(bytes_of(&picture))
        );
        assert_eq!(
            png_without_notes(&bytes_of(&picture)),
            Some(bytes_of(&picture))
        );
    }

    #[test]
    fn a_png_whose_colors_are_named_exactly_can_also_describe_them_loosely() {
        for exact in [chunk(*b"sRGB", &[0]), chunk(*b"cICP", &[1, 13, 0, 1])] {
            let png = bytes_of(&[
                header(),
                chunk(*b"gAMA", &[0, 0, 0xB1, 0x8F]),
                exact,
                chunk(*b"IDAT", &[1]),
                chunk(*b"IEND", &[]),
            ]);
            assert_eq!(png_without_notes(&png), Some(png.clone()));
        }
    }

    #[test]
    fn a_png_that_holds_anything_else_is_not_taken_as_it_is() {
        for stranger in [
            animation_control(3),
            chunk(*b"eXIf", &[1]),
            chunk(*b"zzZz", &[1]),
            chunk(*b"iCCP", b"profile"),
            chunk(*b"gAMA", &[0, 0, 0xB1, 0x8F]),
        ] {
            let png = bytes_of(&[
                header(),
                stranger,
                chunk(*b"IDAT", &[1]),
                chunk(*b"IEND", &[]),
            ]);
            assert_eq!(png_without_notes(&png), None);
        }
    }

    #[test]
    fn a_png_that_is_cut_or_misplaced_is_refused_without_a_panic() {
        let whole = bytes_of(&[header(), chunk(*b"IDAT", &[1; 40]), chunk(*b"IEND", &[])]);
        for length in 0..whole.len() {
            assert_eq!(png_without_notes(&whole[..length]), None, "{length} bytes");
        }
        let headless = bytes_of(&[chunk(*b"IDAT", &[1]), chunk(*b"IEND", &[])]);
        assert_eq!(png_without_notes(&headless), None);
        let endless = [SIGNATURE, &[0xFF; 12]].concat();
        assert_eq!(png_without_notes(&endless), None);
    }
}
