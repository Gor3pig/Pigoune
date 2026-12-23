use std::io;

const REFUSED_BY_PORTABLE_DRIVES: [char; 9] = ['\\', ':', '*', '?', '"', '<', '>', '|', '/'];
const REPLACEMENT: char = '-';

pub fn with_accepted_name<T>(
    name: &str,
    mut create: impl FnMut(&str) -> io::Result<T>,
) -> io::Result<T> {
    match create(name) {
        Err(error) if error.kind() == io::ErrorKind::InvalidInput => {
            let accepted = portable(name);
            if accepted == name {
                Err(error)
            } else {
                create(&accepted)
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

    use super::with_accepted_name;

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
