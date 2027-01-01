use super::{AddedPeriod, AssetFilter, AssetState, CollectionId};

const SEPARATOR: char = ',';
const WITHIN: &str = "within:";
const EVERY_COLOR: &str = "every-color";
const STATES: [(AssetState, &str); 3] = [
    (AssetState::Annotated, "annotated"),
    (AssetState::Untagged, "untagged"),
    (AssetState::Unlicensed, "unlicensed"),
];
const PERIODS: [(AddedPeriod, &str); 3] = [
    (AddedPeriod::LastSevenDays, "added-7-days"),
    (AddedPeriod::LastThirtyDays, "added-30-days"),
    (AddedPeriod::ThisYear, "added-this-year"),
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Criteria {
    pub within: Option<CollectionId>,
    pub unknown: Vec<String>,
}

pub(super) fn written(filter: &AssetFilter, criteria: &Criteria) -> String {
    let mut words: Vec<String> = Vec::new();
    words.extend(criteria.within.map(|id| format!("{WITHIN}{id}")));
    if filter.every_color {
        words.push(EVERY_COLOR.to_owned());
    }
    for (state, code) in STATES {
        if filter.states.contains(&state) {
            words.push(code.to_owned());
        }
    }
    for (period, code) in PERIODS {
        if filter.added == Some(period) {
            words.push(code.to_owned());
        }
    }
    words.extend(criteria.unknown.iter().cloned());
    words.join(&SEPARATOR.to_string())
}

pub(super) fn read_into(filter: &mut AssetFilter, text: &str) -> Criteria {
    let mut criteria = Criteria::default();
    for word in text.split(SEPARATOR).filter(|word| !word.is_empty()) {
        let state = STATES.iter().find(|(_, code)| *code == word);
        let period = PERIODS.iter().find(|(_, code)| *code == word);
        let within = word.strip_prefix(WITHIN).and_then(CollectionId::parse);
        if let Some((state, _)) = state {
            filter.states.push(*state);
        } else if let Some((period, _)) = period {
            filter.added = Some(*period);
        } else if within.is_some() {
            criteria.within = within;
        } else if word == EVERY_COLOR {
            filter.every_color = true;
        } else {
            criteria.unknown.push(word.to_owned());
        }
    }
    criteria
}

#[cfg(test)]
mod tests {
    use super::{Criteria, read_into, written};
    use crate::library::{AddedPeriod, AssetFilter, AssetState, CollectionId};

    #[test]
    fn every_criterion_survives_a_round_trip() {
        for added in AddedPeriod::ALL.map(Some).into_iter().chain([None]) {
            let filter = AssetFilter {
                every_color: added.is_some(),
                states: AssetState::ALL.to_vec(),
                added,
                ..AssetFilter::default()
            };
            let criteria = Criteria {
                within: Some(CollectionId::generate()),
                unknown: vec!["brightness:dark".to_owned()],
            };
            let mut read = AssetFilter::default();
            assert_eq!(read_into(&mut read, &written(&filter, &criteria)), criteria);
            assert_eq!(read, filter);
        }
    }

    #[test]
    fn nothing_is_written_when_nothing_is_asked() {
        let nothing = AssetFilter::default();
        assert_eq!(written(&nothing, &Criteria::default()), "");
        let mut read = AssetFilter::default();
        assert_eq!(read_into(&mut read, ""), Criteria::default());
        assert_eq!(read, nothing);
    }
}
