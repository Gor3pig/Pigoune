use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const START: [u8; 2] = [0xFF, 0xD8];
const END: [u8; 2] = [0xFF, 0xD9];
const END_MARKER: u8 = 0xD9;
const SCAN_MARKER: u8 = 0xDA;
const FILLINGS: [u8; 2] = [0x00, 0x5A];
const FILLING_LENGTH: usize = 256;
const LONGEST_ZERO_RUN_IN_PIXELS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    Marked,
    Missing { after_pixels: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JpegEnd {
    Marked,
    Cut,
    Unsure([Vec<u8>; 2]),
}

#[must_use]
pub fn jpeg_end(path: &Path) -> JpegEnd {
    if !starts_like_a_jpeg(path) || ends_with_the_marker(path) {
        return JpegEnd::Marked;
    }
    let Ok(bytes) = fs::read(path) else {
        return JpegEnd::Marked;
    };
    match ending_of(&bytes) {
        Ending::Marked => JpegEnd::Marked,
        Ending::Missing {
            after_pixels: false,
        } => JpegEnd::Cut,
        Ending::Missing { after_pixels: true } => {
            JpegEnd::Unsure(FILLINGS.map(|filling| finished_with(&bytes, filling)))
        }
    }
}

fn starts_like_a_jpeg(path: &Path) -> bool {
    let mut start = [0; START.len()];
    File::open(path)
        .and_then(|mut file| file.read_exact(&mut start))
        .is_ok()
        && start == START
}

fn ends_with_the_marker(path: &Path) -> bool {
    let mut end = [0; END.len()];
    File::open(path)
        .and_then(|mut file| {
            file.seek(SeekFrom::End(-2))?;
            file.read_exact(&mut end)
        })
        .is_ok()
        && end == END
}

fn finished_with(bytes: &[u8], filling: u8) -> Vec<u8> {
    let written = without_empty_tail(bytes);
    let kept = written.strip_suffix(&[0xFF]).unwrap_or(written);
    let mut finished = Vec::with_capacity(kept.len() + FILLING_LENGTH + END.len());
    finished.extend_from_slice(kept);
    finished.extend_from_slice(&[filling; FILLING_LENGTH]);
    finished.extend_from_slice(&END);
    finished
}

fn without_empty_tail(bytes: &[u8]) -> &[u8] {
    let written = bytes
        .iter()
        .rposition(|byte| *byte != 0)
        .map_or(0, |last| last + 1);
    if bytes.len() - written > LONGEST_ZERO_RUN_IN_PIXELS {
        &bytes[..written]
    } else {
        bytes
    }
}

fn ending_of(bytes: &[u8]) -> Ending {
    let mut position = START.len();
    let mut after_pixels = false;
    while let Some(marker) = next_marker(bytes, position) {
        let (code, after) = marker;
        if code == END_MARKER {
            return Ending::Marked;
        }
        let Some(length) = bytes.get(after..after + 2) else {
            return Ending::Missing { after_pixels };
        };
        let next = after + usize::from(u16::from_be_bytes([length[0], length[1]]));
        if next > bytes.len() {
            return Ending::Missing {
                after_pixels: false,
            };
        }
        after_pixels = code == SCAN_MARKER;
        position = next;
    }
    Ending::Missing { after_pixels }
}

fn next_marker(bytes: &[u8], from: usize) -> Option<(u8, usize)> {
    let mut position = from;
    loop {
        position += bytes
            .get(position..)?
            .iter()
            .position(|byte| *byte == 0xFF)?;
        let code = *bytes.get(position + 1)?;
        match code {
            0xFF => position += 1,
            0x00 | 0x01 | 0xD0..=0xD8 => position += 2,
            _ => return Some((code, position + 2)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Ending, ending_of, finished_with, without_empty_tail};

    const HEADER: [u8; 8] = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0xFF, 0xD9];
    const SCAN: [u8; 5] = [0xFF, 0xDA, 0x00, 0x03, 0x01];

    fn picture(pixels: &[u8]) -> Vec<u8> {
        [&HEADER[..], &SCAN[..], pixels].concat()
    }

    #[test]
    fn an_end_inside_a_header_is_not_the_end_of_the_picture() {
        assert_eq!(
            ending_of(&picture(&[1, 2, 3])),
            Ending::Missing { after_pixels: true }
        );
    }

    #[test]
    fn escaped_bytes_and_restarts_belong_to_the_pixels() {
        let pixels = [1, 0xFF, 0x00, 2, 0xFF, 0xD3, 4, 0xFF, 0xFF, 0xD9, 9, 9];
        assert_eq!(ending_of(&picture(&pixels)), Ending::Marked);
        assert_eq!(
            ending_of(&picture(&pixels[..7])),
            Ending::Missing { after_pixels: true }
        );
    }

    #[test]
    fn a_file_cut_in_a_header_has_no_picture() {
        assert_eq!(
            ending_of(&HEADER[..7]),
            Ending::Missing {
                after_pixels: false
            }
        );
    }

    #[test]
    fn nothing_makes_the_search_read_outside_the_file() {
        let whole = picture(&[1, 0xFF, 0x00, 2, 0xFF, 0xD9]);
        for length in 0..whole.len() {
            assert_ne!(ending_of(&whole[..length]), Ending::Marked, "{length}");
        }
    }

    #[test]
    fn the_empty_tail_of_an_interrupted_download_is_not_taken_for_pixels() {
        let short = [&[7_u8][..], &[0; 16]].concat();
        assert_eq!(without_empty_tail(&short), short);
        assert_eq!(without_empty_tail(&[&[7_u8][..], &[0; 17]].concat()), [7]);
    }

    #[test]
    fn a_finished_copy_ends_with_the_marker_and_keeps_every_pixel_byte() {
        let finished = finished_with(&[0xFF, 0xD8, 7, 0xFF], 0x5A);
        assert!(finished.starts_with(&[0xFF, 0xD8, 7, 0x5A]));
        assert!(finished.ends_with(&[0x5A, 0xFF, 0xD9]));
    }
}
