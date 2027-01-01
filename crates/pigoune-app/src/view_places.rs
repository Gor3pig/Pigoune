use std::collections::HashMap;

use pigoune_core::AssetView;

const TOP: f64 = 0.0;

#[derive(Debug, Clone, PartialEq)]
struct Place {
    fraction: f64,
    order: String,
}

#[derive(Debug, Default)]
pub struct ViewPlaces(HashMap<AssetView, Place>);

impl ViewPlaces {
    pub fn leave(&mut self, view: AssetView, fraction: f64, order: String) {
        if fraction > TOP {
            self.0.insert(view, Place { fraction, order });
        } else {
            self.0.remove(&view);
        }
    }

    pub fn of(&self, view: AssetView, order: &str) -> Option<f64> {
        self.0
            .get(&view)
            .filter(|place| place.order == order)
            .map(|place| place.fraction)
    }

    pub fn forget(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use pigoune_core::AssetView;

    use super::ViewPlaces;

    #[test]
    fn a_place_is_found_again_only_in_the_same_order() {
        let mut places = ViewPlaces::default();
        places.leave(AssetView::All, 0.5, "name".to_owned());
        assert_eq!(places.of(AssetView::All, "name"), Some(0.5));
        assert_eq!(places.of(AssetView::All, "date"), None);
        assert_eq!(places.of(AssetView::Favorites, "name"), None);

        places.leave(AssetView::All, 0.0, "name".to_owned());
        assert_eq!(places.of(AssetView::All, "name"), None);
        places.leave(AssetView::All, 0.5, "name".to_owned());
        places.forget();
        assert_eq!(places.of(AssetView::All, "name"), None);
    }
}
