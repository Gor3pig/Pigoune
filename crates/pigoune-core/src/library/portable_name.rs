use std::io;

const REFUSED_BY_PORTABLE_DRIVES: [char; 9] = ['\\', ':', '*', '?', '"', '<', '>', '|', '/'];
const REPLACEMENT: char = '-';
const RESERVED_BY_PORTABLE_DRIVES: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];
const NUMBERED_AND_RESERVED: [&str; 2] = ["COM", "LPT"];

pub fn with_accepted_name<T>(
    name: &str,
    mut create: impl FnMut(&str) -> io::Result<T>,
) -> io::Result<T> {
    with_accepted_parts(name, None, |name, _| create(name))
}

pub fn with_accepted_parts<T>(
    base: &str,
    extension: Option<&str>,
    mut create: impl FnMut(&str, Option<&str>) -> io::Result<T>,
) -> io::Result<T> {
    match create(base, extension) {
        Err(error) if error.kind() == io::ErrorKind::InvalidInput => {
            let accepted_base = portable(base);
            let accepted_extension = extension.map(portable_characters);
            if accepted_base == base && accepted_extension.as_deref() == extension {
                Err(error)
            } else {
                create(&accepted_base, accepted_extension.as_deref())
            }
        }
        outcome => outcome,
    }
}

fn portable(name: &str) -> String {
    let mut accepted = portable_characters(name);
    if accepted.ends_with(['.', ' ']) {
        accepted.pop();
        accepted.push(REPLACEMENT);
    }
    let stem = accepted.find('.').unwrap_or(accepted.len());
    if is_reserved(accepted[..stem].trim_end()) {
        accepted.insert(stem, REPLACEMENT);
    }
    accepted
}

fn portable_characters(name: &str) -> String {
    name.chars()
        .map(|character| {
            if REFUSED_BY_PORTABLE_DRIVES.contains(&character) || character.is_control() {
                REPLACEMENT
            } else {
                character
            }
        })
        .collect()
}

fn is_reserved(stem: &str) -> bool {
    let stem = stem.to_ascii_uppercase();
    RESERVED_BY_PORTABLE_DRIVES.contains(&stem.as_str())
        || NUMBERED_AND_RESERVED.iter().any(|device| {
            stem.strip_prefix(device)
                .is_some_and(|number| matches!(number.as_bytes(), [b'1'..=b'9']))
        })
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::{portable, with_accepted_name, with_accepted_parts};

    fn like_a_portable_drive(name: &str) -> io::Result<String> {
        if name.contains([':', '?', '"', '\n']) {
            Err(io::ErrorKind::InvalidInput.into())
        } else {
            Ok(name.to_owned())
        }
    }

    #[test]
    fn a_name_refused_by_a_portable_drive_is_made_acceptable() {
        assert_eq!(
            with_accepted_name("Logo: \"why?\"\n.png", like_a_portable_drive).expect("accepted"),
            "Logo- -why---.png"
        );
    }

    #[test]
    fn an_extension_refused_by_a_portable_drive_is_made_acceptable_too() {
        let create = |base: &str, extension: Option<&str>| {
            like_a_portable_drive(&format!("{base}.{}", extension.unwrap_or_default()))
        };
        assert_eq!(
            with_accepted_parts("photo", Some("jpg:large"), create).expect("accepted"),
            "photo.jpg-large"
        );
        assert_eq!(
            with_accepted_parts("a:b", Some("png?v=2"), create).expect("accepted"),
            "a-b.png-v=2"
        );
    }

    fn like_a_windows_drive(name: &str) -> io::Result<String> {
        let stem = name.split('.').next().unwrap_or_default().trim_end();
        let is_device = ["aux", "con", "com1", "lpt9"].contains(&stem.to_lowercase().as_str());
        if is_device || name.ends_with(['.', ' ']) {
            Err(io::ErrorKind::InvalidInput.into())
        } else {
            Ok(name.to_owned())
        }
    }

    #[test]
    fn a_name_kept_by_windows_for_its_devices_is_made_acceptable() {
        for (refused, accepted) in [
            ("aux.png", "aux-.png"),
            ("Con", "Con-"),
            ("com1.tar.gz", "com1-.tar.gz"),
            ("LPT9 .jpg", "LPT9 -.jpg"),
            ("Logos etc.", "Logos etc-"),
            ("Summer ", "Summer-"),
        ] {
            assert_eq!(
                with_accepted_name(refused, like_a_windows_drive).expect("accepted"),
                accepted
            );
        }
        assert_eq!(
            with_accepted_parts("aux", Some("png"), |base, extension| {
                like_a_windows_drive(&format!("{base}.{}", extension.unwrap_or_default()))
            })
            .expect("accepted"),
            "aux-.png"
        );
        for kept in ["auxiliary.png", "com10.png", "console", "COM0.jpg"] {
            assert_eq!(portable(kept), kept);
        }
    }

    #[test]
    fn a_name_the_drive_accepts_is_kept_as_it_is() {
        assert_eq!(
            with_accepted_name("a:b?.png", |name| Ok(name.to_owned())).expect("accepted"),
            "a:b?.png"
        );
        assert_eq!(
            with_accepted_name("été <1>.png", like_a_portable_drive).expect("accepted"),
            "été <1>.png"
        );
    }

    #[test]
    fn other_failures_are_reported_without_a_second_attempt() {
        let mut attempts = 0;
        let outcome: io::Result<()> = with_accepted_name("a:b.png", |_| {
            attempts += 1;
            Err(io::ErrorKind::StorageFull.into())
        });
        assert_eq!(
            outcome.expect_err("reported").kind(),
            io::ErrorKind::StorageFull
        );
        assert_eq!(attempts, 1);
    }
}
