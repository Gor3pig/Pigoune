use unicode_normalization::UnicodeNormalization;

use crate::{AssetCommand, AssetId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Before,
    After,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameRule {
    Replace {
        find: String,
        with: String,
        match_case: bool,
    },
    Add {
        text: String,
        side: Side,
    },
    Number {
        base: String,
        start: u32,
        digits: u8,
        separator: String,
        side: Side,
        keep_names: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewName {
    Unchanged,
    Changed(String),
    Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BatchRenameError {
    #[error("a resource name cannot be empty")]
    EmptyName,
}

#[must_use]
pub fn new_names(rule: &RenameRule, names: &[&str]) -> Vec<NewName> {
    names
        .iter()
        .enumerate()
        .map(|(index, name)| classify(name, &renamed(rule, name, index)))
        .collect()
}

pub fn batch_command(
    rule: &RenameRule,
    assets: &[(AssetId, String)],
) -> Result<Option<AssetCommand>, BatchRenameError> {
    let names: Vec<&str> = assets.iter().map(|(_, name)| name.as_str()).collect();
    let mut renames = Vec::new();
    for ((asset, _), outcome) in assets.iter().zip(new_names(rule, &names)) {
        match outcome {
            NewName::Unchanged => {}
            NewName::Empty => return Err(BatchRenameError::EmptyName),
            NewName::Changed(name) => renames.push(AssetCommand::Rename {
                asset: *asset,
                name,
            }),
        }
    }
    Ok((!renames.is_empty()).then_some(AssetCommand::Batch(renames)))
}

fn classify(before: &str, after: &str) -> NewName {
    let after = after.trim();
    if after.is_empty() {
        NewName::Empty
    } else if after == before.trim() {
        NewName::Unchanged
    } else {
        NewName::Changed(after.to_owned())
    }
}

fn renamed(rule: &RenameRule, name: &str, index: usize) -> String {
    match rule {
        RenameRule::Replace {
            find,
            with,
            match_case,
        } => replace_all(name, find, with, *match_case),
        RenameRule::Add { text, side } => match side {
            Side::Before => format!("{text}{name}"),
            Side::After => format!("{name}{text}"),
        },
        RenameRule::Number {
            base,
            start,
            digits,
            separator,
            side,
            keep_names,
        } => numbered(
            if *keep_names { name } else { base },
            *start,
            *digits,
            separator,
            *side,
            index,
        ),
    }
}

fn numbered(
    base: &str,
    start: u32,
    digits: u8,
    separator: &str,
    side: Side,
    index: usize,
) -> String {
    let value = u64::from(start) + u64::try_from(index).unwrap_or(u64::MAX / 2);
    let number = format!("{value:0width$}", width = usize::from(digits));
    if base.is_empty() {
        number
    } else {
        match side {
            Side::Before => format!("{number}{separator}{base}"),
            Side::After => format!("{base}{separator}{number}"),
        }
    }
}

fn replace_all(name: &str, find: &str, with: &str, match_case: bool) -> String {
    if find.is_empty() {
        return name.to_owned();
    }
    let wanted: Vec<char> = find.nfc().collect();
    let letters: Vec<char> = name.nfc().collect();
    let mut result = String::with_capacity(name.len());
    let mut found = false;
    let mut index = 0;
    while index < letters.len() {
        let end = index + wanted.len();
        let matches = end <= letters.len()
            && letters[index..end]
                .iter()
                .zip(&wanted)
                .all(|(letter, other)| same_letter(*letter, *other, match_case));
        if matches {
            found = true;
            result.push_str(with);
            index = end;
        } else {
            result.push(letters[index]);
            index += 1;
        }
    }
    if found { result } else { name.to_owned() }
}

fn same_letter(left: char, right: char, match_case: bool) -> bool {
    left == right || (!match_case && left.to_lowercase().eq(right.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_accent_is_found_however_the_name_spells_it() {
        let rule = replace("\u{e9}t\u{e9}", "hiver", true);
        assert_eq!(renamed(&rule, "Plage e\u{301}te\u{301}", 0), "Plage hiver");
        let untouched = "Plage cafe\u{301}";
        assert_eq!(renamed(&rule, untouched, 0), untouched);
    }

    fn replace(find: &str, with: &str, match_case: bool) -> RenameRule {
        RenameRule::Replace {
            find: find.to_owned(),
            with: with.to_owned(),
            match_case,
        }
    }

    fn changed(name: &str) -> NewName {
        NewName::Changed(name.to_owned())
    }

    #[test]
    fn replacing_changes_every_occurrence_in_every_name() {
        let result = new_names(
            &replace("IMG", "Photo", true),
            &["IMG_1 IMG", "other", "IMG"],
        );
        assert_eq!(
            result,
            vec![
                changed("Photo_1 Photo"),
                NewName::Unchanged,
                changed("Photo")
            ]
        );
    }

    #[test]
    fn replacing_respects_the_case_only_when_asked() {
        let names = ["Logo", "logo", "LOGO"];
        let careful = new_names(&replace("logo", "icon", true), &names);
        assert_eq!(
            careful,
            vec![NewName::Unchanged, changed("icon"), NewName::Unchanged]
        );
        let loose = new_names(&replace("logo", "icon", false), &names);
        assert_eq!(loose, vec![changed("icon"); 3]);
    }

    #[test]
    fn replacing_works_with_accents_and_non_latin_letters() {
        let result = new_names(&replace("été", "hiver", false), &["Grand ÉTÉ", "été"]);
        assert_eq!(result, vec![changed("Grand hiver"), changed("hiver")]);
        let result = new_names(&replace("猫", "犬", true), &["猫の絵"]);
        assert_eq!(result, vec![changed("犬の絵")]);
    }

    #[test]
    fn replacing_nothing_or_with_nothing_is_handled() {
        assert_eq!(
            new_names(&replace("", "x", true), &["name"]),
            vec![NewName::Unchanged]
        );
        assert_eq!(
            new_names(&replace("draft ", "", true), &["draft logo"]),
            vec![changed("logo")]
        );
        assert_eq!(
            new_names(&replace("logo", "", true), &["logo"]),
            vec![NewName::Empty]
        );
    }

    #[test]
    fn replaced_text_is_not_searched_again() {
        assert_eq!(
            new_names(&replace("a", "aa", true), &["banana"]),
            vec![changed("baanaanaa")]
        );
    }

    #[test]
    fn adding_puts_the_text_before_or_after() {
        let before = RenameRule::Add {
            text: "2026 - ".to_owned(),
            side: Side::Before,
        };
        let after = RenameRule::Add {
            text: " (draft)".to_owned(),
            side: Side::After,
        };
        assert_eq!(
            new_names(&before, &["logo", "icon"]),
            vec![changed("2026 - logo"), changed("2026 - icon")]
        );
        assert_eq!(new_names(&after, &["logo"]), vec![changed("logo (draft)")]);
    }

    #[test]
    fn adding_nothing_changes_nothing() {
        let rule = RenameRule::Add {
            text: String::new(),
            side: Side::After,
        };
        assert_eq!(new_names(&rule, &["logo"]), vec![NewName::Unchanged]);
    }

    fn number(base: &str, start: u32, digits: u8, separator: &str) -> RenameRule {
        RenameRule::Number {
            base: base.to_owned(),
            start,
            digits,
            separator: separator.to_owned(),
            side: Side::After,
            keep_names: false,
        }
    }

    #[test]
    fn the_number_can_come_before_the_base_name() {
        let rule = RenameRule::Number {
            base: "Holiday".to_owned(),
            start: 1,
            digits: 2,
            separator: "-".to_owned(),
            side: Side::Before,
            keep_names: false,
        };
        assert_eq!(
            new_names(&rule, &["a", "b"]),
            vec![changed("01-Holiday"), changed("02-Holiday")]
        );
        let bare = RenameRule::Number {
            base: String::new(),
            start: 5,
            digits: 1,
            separator: "-".to_owned(),
            side: Side::Before,
            keep_names: false,
        };
        assert_eq!(new_names(&bare, &["a"]), vec![changed("5")]);
    }

    #[test]
    fn keeping_the_names_numbers_them_before_or_after() {
        let rule = |side, keep_names| RenameRule::Number {
            base: "ignored".to_owned(),
            start: 1,
            digits: 3,
            separator: "-".to_owned(),
            side,
            keep_names,
        };
        assert_eq!(
            new_names(&rule(Side::Before, true), &["Holiday", "Beach"]),
            vec![changed("001-Holiday"), changed("002-Beach")]
        );
        assert_eq!(
            new_names(&rule(Side::After, true), &["Holiday", "Beach"]),
            vec![changed("Holiday-001"), changed("Beach-002")]
        );
        assert_eq!(
            new_names(&rule(Side::After, false), &["Holiday"]),
            vec![changed("ignored-001")]
        );
    }

    #[test]
    fn numbering_follows_the_given_order_from_the_start_value() {
        let result = new_names(&number("Holiday", 1, 0, " "), &["c", "a", "b"]);
        assert_eq!(
            result,
            vec![
                changed("Holiday 1"),
                changed("Holiday 2"),
                changed("Holiday 3")
            ]
        );
        let result = new_names(&number("Holiday", 10, 0, "-"), &["a", "b"]);
        assert_eq!(result, vec![changed("Holiday-10"), changed("Holiday-11")]);
    }

    #[test]
    fn numbering_pads_with_zeros_up_to_the_digits_asked() {
        let result = new_names(&number("img", 8, 3, "_"), &["a", "b", "c"]);
        assert_eq!(
            result,
            vec![changed("img_008"), changed("img_009"), changed("img_010")]
        );
        let result = new_names(&number("img", 1, 2, "_"), &["a"]);
        assert_eq!(result, vec![changed("img_01")]);
        let result = new_names(&number("img", 1234, 2, "_"), &["a"]);
        assert_eq!(result, vec![changed("img_1234")], "digits are a minimum");
    }

    #[test]
    fn numbering_without_a_base_gives_the_bare_number() {
        let result = new_names(&number("", 1, 3, " "), &["a", "b"]);
        assert_eq!(result, vec![changed("001"), changed("002")]);
    }

    #[test]
    fn numbering_never_overflows() {
        let result = new_names(&number("n", u32::MAX, 0, " "), &["a", "b"]);
        assert_eq!(
            result,
            vec![changed("n 4294967295"), changed("n 4294967296")]
        );
    }

    #[test]
    fn a_name_that_stays_the_same_is_unchanged() {
        let result = new_names(&number("a", 1, 0, " "), &["a 1", "a 3"]);
        assert_eq!(result, vec![NewName::Unchanged, changed("a 2")]);
    }

    #[test]
    fn surrounding_spaces_are_trimmed_like_a_single_rename() {
        let rule = RenameRule::Add {
            text: "  ".to_owned(),
            side: Side::After,
        };
        assert_eq!(new_names(&rule, &["logo"]), vec![NewName::Unchanged]);
        let rule = RenameRule::Add {
            text: "  x ".to_owned(),
            side: Side::Before,
        };
        assert_eq!(new_names(&rule, &["logo"]), vec![changed("x logo")]);
    }

    fn id(number: usize) -> AssetId {
        AssetId::parse(&format!("00000000-0000-7000-8000-{number:012}")).expect("valid id")
    }

    fn assets(names: &[&str]) -> Vec<(AssetId, String)> {
        names
            .iter()
            .enumerate()
            .map(|(index, name)| (id(index + 1), (*name).to_owned()))
            .collect()
    }

    #[test]
    fn the_batch_holds_one_rename_for_each_changed_asset_only() {
        let command = batch_command(&replace("a", "b", true), &assets(&["a", "x", "aa"]))
            .expect("valid")
            .expect("something changes");
        let AssetCommand::Batch(renames) = command else {
            panic!("a batch is expected");
        };
        assert_eq!(
            renames,
            vec![
                AssetCommand::Rename {
                    asset: id(1),
                    name: "b".to_owned()
                },
                AssetCommand::Rename {
                    asset: id(3),
                    name: "bb".to_owned()
                },
            ]
        );
    }

    #[test]
    fn nothing_to_change_gives_no_command() {
        assert_eq!(
            batch_command(&replace("zzz", "b", true), &assets(&["a", "x"])),
            Ok(None)
        );
        assert_eq!(batch_command(&replace("a", "b", true), &[]), Ok(None));
    }

    #[test]
    fn an_empty_result_refuses_the_whole_batch() {
        assert_eq!(
            batch_command(&replace("a", "", true), &assets(&["a", "ab"])),
            Err(BatchRenameError::EmptyName)
        );
    }
}
