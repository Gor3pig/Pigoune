use std::io;

const REFUSED_BY_PORTABLE_DRIVES: [char; 9] = ['\\', ':', '*', '?', '"', '<', '>', '|', '/'];
const REPLACEMENT: char = '-';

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
            let accepted_extension = extension.map(portable);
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

#[cfg(test)]
mod tests {
    use std::io;

    use super::{with_accepted_name, with_accepted_parts};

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
