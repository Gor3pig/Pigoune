use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gtk::glib;
use pigoune_core::{AssetId, AssetRelations};

use crate::asset_object::PigouneAssetObject;

const MOST_ASKED_AT_ONCE: usize = 200;
const TAG_PATH_SEPARATOR: &str = " \u{203a} ";
const LIST_SEPARATOR: &str = ", ";

pub type RelationsProvider = Rc<dyn Fn(&[AssetId]) -> HashMap<AssetId, AssetRelations>>;

pub fn tag_labels(relations: &AssetRelations) -> Vec<String> {
    relations
        .tags
        .iter()
        .map(|path| path.join(TAG_PATH_SEPARATOR))
        .collect()
}

fn show(asset: &PigouneAssetObject, relations: &AssetRelations) {
    let (tags, collections) = relations_text(relations);
    asset.show_relations(&tags, &collections, tag_labels(relations));
}

pub fn relations_text(relations: &AssetRelations) -> (String, String) {
    let tags: Vec<String> = relations
        .tags
        .iter()
        .map(|path| path.join(TAG_PATH_SEPARATOR))
        .collect();
    (
        tags.join(LIST_SEPARATOR),
        relations.collections.join(LIST_SEPARATOR),
    )
}

#[derive(Default)]
pub struct RelationsLoader {
    provider: RefCell<Option<RelationsProvider>>,
    pending: RefCell<Vec<PigouneAssetObject>>,
    scheduled: Cell<bool>,
}

impl RelationsLoader {
    pub fn set_provider(&self, provider: RelationsProvider) {
        self.provider.replace(Some(provider));
    }

    pub fn request(self: &Rc<Self>, asset: &PigouneAssetObject) {
        if asset.has_relations() {
            return;
        }
        self.pending.borrow_mut().push(asset.clone());
        if self.scheduled.replace(true) {
            return;
        }
        let loader = Rc::clone(self);
        glib::idle_add_local_once(move || loader.answer_pending());
    }

    pub fn withdraw(&self, asset: &PigouneAssetObject) {
        self.pending.borrow_mut().retain(|waiting| waiting != asset);
    }

    pub fn load_now(&self, assets: &[PigouneAssetObject]) {
        let Some(provider) = self.provider.borrow().clone() else {
            return;
        };
        let missing: Vec<&PigouneAssetObject> = assets
            .iter()
            .filter(|asset| !asset.has_relations())
            .collect();
        for batch in missing.chunks(MOST_ASKED_AT_ONCE) {
            let ids: Vec<AssetId> = batch.iter().map(|asset| asset.id()).collect();
            let answers = provider(&ids);
            for asset in batch {
                if let Some(relations) = answers.get(&asset.id()) {
                    show(asset, relations);
                }
            }
        }
    }

    fn answer_pending(self: &Rc<Self>) {
        let batch: Vec<PigouneAssetObject> = {
            let mut pending = self.pending.borrow_mut();
            let count = pending.len().min(MOST_ASKED_AT_ONCE);
            pending.drain(..count).collect()
        };
        let provider = self.provider.borrow().clone();
        if let Some(provider) = provider {
            let ids: Vec<AssetId> = batch.iter().map(PigouneAssetObject::id).collect();
            let answers = provider(&ids);
            for asset in &batch {
                if let Some(relations) = answers.get(&asset.id()) {
                    show(asset, relations);
                }
            }
        }
        if self.pending.borrow().is_empty() {
            self.scheduled.set(false);
            return;
        }
        let loader = Rc::clone(self);
        glib::idle_add_local_once(move || loader.answer_pending());
    }
}

#[cfg(test)]
mod tests {
    use pigoune_core::AssetRelations;

    use super::{relations_text, tag_labels};

    #[test]
    fn tags_show_their_whole_path_and_everything_is_comma_separated() {
        let relations = AssetRelations {
            tags: vec![
                vec!["Work".to_owned(), "Clients".to_owned()],
                vec!["Animals".to_owned()],
            ],
            collections: vec!["Brands".to_owned(), "Tech".to_owned()],
        };
        let (tags, collections) = relations_text(&relations);
        assert_eq!(tags, "Work \u{203a} Clients, Animals");
        assert_eq!(collections, "Brands, Tech");
    }

    #[test]
    fn every_tag_becomes_one_pill_label_with_its_whole_path() {
        let relations = AssetRelations {
            tags: vec![
                vec!["Work".to_owned(), "Clients, Big".to_owned()],
                vec!["Animals".to_owned()],
            ],
            collections: Vec::new(),
        };
        assert_eq!(
            tag_labels(&relations),
            ["Work \u{203a} Clients, Big", "Animals"]
        );
    }

    #[test]
    fn nothing_related_gives_two_empty_texts() {
        assert_eq!(
            relations_text(&AssetRelations::default()),
            (String::new(), String::new())
        );
    }
}
