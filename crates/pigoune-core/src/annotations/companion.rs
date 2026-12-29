use std::fmt;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

const PREFIX: &str = "companion-";
const DIGEST_BYTES: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompanionFormat {
    Jpeg,
    Png,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Companion {
    digest: [u8; DIGEST_BYTES],
    format: CompanionFormat,
}

impl CompanionFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
        }
    }
}

impl Companion {
    #[must_use]
    pub fn of(content: &[u8], format: CompanionFormat) -> Self {
        let mut digest = [0; DIGEST_BYTES];
        digest.copy_from_slice(&blake3::hash(content).as_bytes()[..DIGEST_BYTES]);
        Self { digest, format }
    }

    #[must_use]
    pub fn parse(file_name: &str) -> Option<Self> {
        let (digits, extension) = file_name.strip_prefix(PREFIX)?.split_once('.')?;
        let format = [CompanionFormat::Jpeg, CompanionFormat::Png]
            .into_iter()
            .find(|format| format.extension() == extension)?;
        let (pairs, []) = digits.as_bytes().as_chunks::<2>() else {
            return None;
        };
        let pairs: &[[u8; 2]; DIGEST_BYTES] = pairs.try_into().ok()?;
        let mut digest = [0; DIGEST_BYTES];
        for (byte, [high, low]) in digest.iter_mut().zip(pairs) {
            *byte = half(*high)? << 4 | half(*low)?;
        }
        Some(Self { digest, format })
    }

    #[must_use]
    pub fn file_name(self) -> String {
        self.to_string()
    }

    #[must_use]
    pub fn describes(self, content: &[u8]) -> bool {
        Self::of(content, self.format) == self
    }
}

fn half(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        _ => None,
    }
}

impl fmt::Display for Companion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(PREFIX)?;
        for byte in self.digest {
            write!(formatter, "{byte:02x}")?;
        }
        write!(formatter, ".{}", self.format.extension())
    }
}

impl Serialize for Companion {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Companion {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        Self::parse(&name).ok_or_else(|| D::Error::custom("not the name of a companion picture"))
    }
}

#[cfg(test)]
mod tests {
    use super::{Companion, CompanionFormat};

    #[test]
    fn a_name_tells_the_content_and_reads_back() {
        for format in [CompanionFormat::Jpeg, CompanionFormat::Png] {
            let companion = Companion::of(b"pixels", format);
            assert_eq!(Companion::parse(&companion.file_name()), Some(companion));
            assert!(companion.describes(b"pixels"));
            assert!(!companion.describes(b"others"));
        }
    }

    #[test]
    fn a_name_that_could_lead_elsewhere_is_never_a_companion() {
        let name = Companion::of(b"pixels", CompanionFormat::Jpeg).file_name();
        for wrong in [
            "",
            "companion-.jpg",
            "companion-12.jpg",
            "../library.db",
            "companion-../../../../library.db",
            &format!("../{name}"),
            &format!("{name}/.."),
            &format!("{name}.jpg"),
            &name.replace("jpg", "svg"),
            &name.to_uppercase(),
            &name.replace("companion-", "companion-0"),
            &name.replace("companion-", "companion-00"),
            &name.replace("companion-", "companion-é"),
        ] {
            assert_eq!(Companion::parse(wrong), None, "{wrong}");
        }
    }
}
