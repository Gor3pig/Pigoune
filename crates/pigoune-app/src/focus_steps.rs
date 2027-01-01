use gtk::gdk;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Previous,
    Next,
    Above,
    Below,
    First,
    Last,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub center_x: f32,
    pub center_y: f32,
    pub height: f32,
}

impl Step {
    pub fn of_key(key: gdk::Key, right_to_left: bool) -> Option<Self> {
        Some(match key {
            gdk::Key::Left | gdk::Key::KP_Left if right_to_left => Self::Next,
            gdk::Key::Right | gdk::Key::KP_Right if right_to_left => Self::Previous,
            gdk::Key::Left | gdk::Key::KP_Left => Self::Previous,
            gdk::Key::Right | gdk::Key::KP_Right => Self::Next,
            gdk::Key::Up | gdk::Key::KP_Up => Self::Above,
            gdk::Key::Down | gdk::Key::KP_Down => Self::Below,
            gdk::Key::Home | gdk::Key::KP_Home => Self::First,
            gdk::Key::End | gdk::Key::KP_End => Self::Last,
            _ => return None,
        })
    }
}

pub fn target_of(step: Step, places: &[Place], current: usize) -> Option<usize> {
    let last = places.len().checked_sub(1)?;
    match step {
        Step::Previous => current.checked_sub(1),
        Step::Next => (current < last).then_some(current + 1),
        Step::First => Some(0),
        Step::Last => Some(last),
        Step::Above => nearest_row(places, current, -1.0),
        Step::Below => nearest_row(places, current, 1.0),
    }
}

fn nearest_row(places: &[Place], current: usize, direction: f32) -> Option<usize> {
    let from = places.get(current)?;
    let distance = |place: &Place| (place.center_y - from.center_y) * direction;
    let beyond = |place: &Place| distance(place) > from.height.min(place.height) / 2.0;
    let row = places
        .iter()
        .filter(|place| beyond(place))
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
    places
        .iter()
        .enumerate()
        .filter(|(_, place)| {
            beyond(place) && (place.center_y - row.center_y).abs() <= row.height / 2.0
        })
        .min_by(|(_, a), (_, b)| {
            let aside = |place: &Place| (place.center_x - from.center_x).abs();
            aside(a).total_cmp(&aside(b))
        })
        .map(|(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::{Place, Step, target_of};

    fn cloud() -> Vec<Place> {
        [
            (20.0, 10.0),
            (70.0, 10.0),
            (140.0, 10.0),
            (40.0, 40.0),
            (110.0, 40.0),
            (30.0, 70.0),
        ]
        .map(|(center_x, center_y)| Place {
            center_x,
            center_y,
            height: 24.0,
        })
        .to_vec()
    }

    #[test]
    fn sideways_steps_follow_the_reading_order_and_stop_at_both_ends() {
        let cloud = cloud();
        assert_eq!(target_of(Step::Next, &cloud, 2), Some(3));
        assert_eq!(target_of(Step::Previous, &cloud, 3), Some(2));
        assert_eq!(target_of(Step::Previous, &cloud, 0), None);
        assert_eq!(target_of(Step::Next, &cloud, 5), None);
    }

    #[test]
    fn vertical_steps_reach_the_nearest_place_of_the_next_row_only() {
        let cloud = cloud();
        assert_eq!(target_of(Step::Below, &cloud, 2), Some(4));
        assert_eq!(target_of(Step::Below, &cloud, 0), Some(3));
        assert_eq!(target_of(Step::Above, &cloud, 5), Some(3));
        assert_eq!(target_of(Step::Above, &cloud, 1), None);
        assert_eq!(target_of(Step::Below, &cloud, 5), None);
    }

    #[test]
    fn the_ends_are_reached_from_anywhere_and_an_empty_cloud_has_none() {
        let cloud = cloud();
        assert_eq!(target_of(Step::First, &cloud, 4), Some(0));
        assert_eq!(target_of(Step::Last, &cloud, 1), Some(5));
        assert_eq!(target_of(Step::First, &[], 0), None);
    }

    #[test]
    fn the_sideways_keys_are_mirrored_when_the_text_runs_from_right_to_left() {
        use gtk::gdk::Key;
        assert_eq!(Step::of_key(Key::Left, false), Some(Step::Previous));
        assert_eq!(Step::of_key(Key::Left, true), Some(Step::Next));
        assert_eq!(Step::of_key(Key::Down, true), Some(Step::Below));
        assert_eq!(Step::of_key(Key::Tab, false), None);
    }
}
