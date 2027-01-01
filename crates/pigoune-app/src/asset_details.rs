use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::{gettext, ngettext};
use gtk::{gdk, gio, glib};
use pigoune_core::{AnimationTiming, Asset, AssetId, CollectionId, Tag, TextField};

use crate::animation;
use crate::asset_facts;
use crate::asset_object::{PigouneAssetObject, text_property};
use crate::collection_places::SharedCollection;
use crate::group_mosaic;
use crate::launch_failure;
use crate::settings;
use crate::shown_name;
use crate::tag_editor::{PigouneTagEditor, SharedTag};
use crate::thumbnails::{self, ThumbnailCache};

type RenamedCallback = Box<dyn Fn(&PigouneAssetObject, String)>;
type TextChangedCallback = Box<dyn Fn(&PigouneAssetObject, TextField, String)>;

fn watch_focus_leave(widget: &gtk::Widget, details: &PigouneAssetDetails) {
    let focus = gtk::EventControllerFocus::new();
    focus.connect_leave(glib::clone!(
        #[weak]
        details,
        move |_| details.save_texts()
    ));
    widget.add_controller(focus);
}

fn is_web_link(text: &str) -> bool {
    let text = text.trim();
    text.starts_with("https://") || text.starts_with("http://")
}

const NOTHING_PAGE: &str = "nothing";
const ASSET_PAGE: &str = "asset";
const GROUP_PAGE: &str = "group";
const TRASHED_PAGE: &str = "trashed";
const PREVIEW_PIXELS: u32 = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsavedTexts {
    assets: Vec<AssetId>,
    texts: Vec<(TextField, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnnotationAccess {
    None,
    Allowed { annotated: bool },
    Unavailable(String),
}

mod imp {
    use std::cell::{Cell, RefCell};

    use adw::subclass::prelude::*;
    use gtk::glib;
    use gtk::prelude::*;

    use super::{RenamedCallback, TextChangedCallback};
    use crate::asset_object::PigouneAssetObject;
    use crate::collection_places::PigouneCollectionPlaces;
    use crate::color_chips::PigouneColorChips;
    use crate::group_credits::PigouneGroupCredits;
    use crate::tag_summary::PigouneTagSummary;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/io/github/gor3pig/Pigoune/ui/asset-details.ui")]
    pub struct PigouneAssetDetails {
        #[template_child]
        pub stack: TemplateChild<gtk::Stack>,
        #[template_child]
        pub preview: TemplateChild<gtk::Picture>,
        #[template_child]
        pub preview_frame: TemplateChild<adw::Clamp>,
        #[template_child]
        pub action_buttons: TemplateChild<gtk::Box>,
        #[template_child]
        pub annotation_buttons: TemplateChild<gtk::Box>,
        #[template_child]
        pub annotate_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub original_button: TemplateChild<gtk::Button>,
        pub annotatable: Cell<bool>,
        pub beside_preview: Cell<bool>,
        #[template_child]
        pub name_label: TemplateChild<gtk::EditableLabel>,
        #[template_child]
        pub note_view: TemplateChild<gtk::TextView>,
        #[template_child]
        pub source_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub open_source_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub license_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub author_row: TemplateChild<adw::EntryRow>,
        pub showing: RefCell<Option<PigouneAssetObject>>,
        pub page_count: Cell<Option<u32>>,
        pub on_renamed: RefCell<Option<RenamedCallback>>,
        pub saving_texts: Cell<bool>,
        pub on_text_changed: RefCell<Option<TextChangedCallback>>,
        #[template_child]
        pub favorite_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub tag_summary: TemplateChild<PigouneTagSummary>,
        #[template_child]
        pub group_title: TemplateChild<gtk::Label>,
        #[template_child]
        pub trashed_page: TemplateChild<adw::StatusPage>,
        #[template_child]
        pub group_favorite_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub group_tag_summary: TemplateChild<PigouneTagSummary>,
        #[template_child]
        pub collection_places: TemplateChild<PigouneCollectionPlaces>,
        #[template_child]
        pub group_collection_places: TemplateChild<PigouneCollectionPlaces>,
        #[template_child]
        pub group_credits: TemplateChild<PigouneGroupCredits>,
        pub favorite_bindings: RefCell<Vec<glib::Binding>>,
        pub followed: RefCell<Option<(PigouneAssetObject, glib::SignalHandlerId)>>,
        #[template_child]
        pub original_value: TemplateChild<gtk::Label>,
        #[template_child]
        pub animation_title: TemplateChild<gtk::Label>,
        #[template_child]
        pub animation_value: TemplateChild<gtk::Label>,
        #[template_child]
        pub color_row: TemplateChild<gtk::ListBoxRow>,
        #[template_child]
        pub organization_row: TemplateChild<adw::ExpanderRow>,
        #[template_child]
        pub credits_row: TemplateChild<adw::ExpanderRow>,
        #[template_child]
        pub file_row: TemplateChild<adw::ExpanderRow>,
        #[template_child]
        pub image_text_list: TemplateChild<gtk::ListBox>,
        #[template_child]
        pub image_text_row: TemplateChild<adw::ExpanderRow>,
        #[template_child]
        pub image_text_label: TemplateChild<gtk::Label>,
        pub tag_count: std::cell::Cell<usize>,
        pub collection_count: std::cell::Cell<usize>,
        #[template_child]
        pub color_chips: TemplateChild<PigouneColorChips>,
        #[template_child]
        pub summary_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub group_mosaic: TemplateChild<gtk::Grid>,
        #[template_child]
        pub group_summary: TemplateChild<gtk::Label>,
        pub group_loading: RefCell<Vec<glib::JoinHandle<()>>>,
        #[template_child]
        pub embedded_title: TemplateChild<gtk::Label>,
        #[template_child]
        pub embedded_value: TemplateChild<gtk::Label>,
        #[template_child]
        pub created_title: TemplateChild<gtk::Label>,
        #[template_child]
        pub created_value: TemplateChild<gtk::Label>,
        #[template_child]
        pub modified_title: TemplateChild<gtk::Label>,
        #[template_child]
        pub modified_value: TemplateChild<gtk::Label>,
        pub animated: RefCell<Option<std::path::PathBuf>>,
        pub outside_clicks: RefCell<Option<gtk::GestureClick>>,
        pub ended_by_click: Cell<bool>,
        pub left_with_tab: Cell<bool>,
        pub loading: RefCell<Option<glib::JoinHandle<()>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigouneAssetDetails {
        const NAME: &'static str = "PigouneAssetDetails";
        type Type = super::PigouneAssetDetails;
        type ParentType = adw::Bin;

        fn class_init(class: &mut Self::Class) {
            PigouneTagSummary::ensure_type();
            PigouneCollectionPlaces::ensure_type();
            PigouneColorChips::ensure_type();
            PigouneGroupCredits::ensure_type();
            class.bind_template();
            class.bind_template_instance_callbacks();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for PigouneAssetDetails {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().save_edits_when_done();
            crate::shown_name::shorten(&self.name_label);
            self.obj().show_full_name_on_hover();
            self.obj().finish_renaming_on_outside_clicks();
            self.obj().watch_tab_in_the_name();
            self.obj().play_only_while_visible();
        }
    }
    impl WidgetImpl for PigouneAssetDetails {}
    impl BinImpl for PigouneAssetDetails {}
}

glib::wrapper! {
    pub struct PigouneAssetDetails(ObjectSubclass<imp::PigouneAssetDetails>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

#[gtk::template_callbacks]
impl PigouneAssetDetails {
    fn show_full_name_on_hover(&self) {
        let rename_hint = gettext("Rename");
        self.imp()
            .name_label
            .connect_query_tooltip(move |name_label, _, _, _, tooltip| {
                if name_label.is_editing() {
                    return false;
                }
                if shown_name::is_shortened(name_label) {
                    tooltip.set_text(Some(&name_label.text()));
                } else {
                    tooltip.set_text(Some(&rename_hint));
                }
                true
            });
    }

    fn finish_renaming_on_outside_clicks(&self) {
        self.connect_unrealize(|details| {
            if let Some(clicks) = details.imp().outside_clicks.take()
                && let Some(window) = clicks.widget()
            {
                window.remove_controller(&clicks);
            }
        });
        self.connect_realize(|details| {
            let Some(root) = details.root() else {
                return;
            };
            let clicks = gtk::GestureClick::builder()
                .button(0)
                .propagation_phase(gtk::PropagationPhase::Capture)
                .build();
            clicks.connect_pressed(glib::clone!(
                #[weak]
                details,
                move |clicks, _, x, y| {
                    let name_label = details.imp().name_label.get();
                    if !name_label.is_editing() {
                        return;
                    }
                    let inside = clicks
                        .widget()
                        .and_then(|window| window.pick(x, y, gtk::PickFlags::DEFAULT))
                        .is_some_and(|picked| picked.is_ancestor(&name_label));
                    if !inside {
                        details.imp().ended_by_click.set(true);
                        name_label.stop_editing(true);
                        details.imp().ended_by_click.set(false);
                    }
                }
            ));
            root.add_controller(clicks.clone());
            details.imp().outside_clicks.replace(Some(clicks));
        });
    }

    fn watch_tab_in_the_name(&self) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = details)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, _| {
                let is_tab = matches!(key, gdk::Key::Tab | gdk::Key::ISO_Left_Tab);
                details.imp().left_with_tab.set(is_tab);
                glib::Propagation::Proceed
            }
        ));
        self.imp().name_label.add_controller(keys);
    }

    pub(crate) fn is_ended_by_click(&self) -> bool {
        self.imp().ended_by_click.get()
    }

    pub(crate) fn finish_renaming(&self) {
        let name_label = &self.imp().name_label;
        if name_label.is_editing() {
            name_label.stop_editing(true);
        }
    }

    pub(crate) fn is_being_typed_in(&self) -> bool {
        self.root()
            .and_then(|root| root.focus())
            .is_some_and(|widget| {
                widget.is_ancestor(self)
                    && (widget.is::<gtk::Text>() || widget.is::<gtk::TextView>())
            })
    }

    pub(crate) fn waits_for_a_tag(&self) -> bool {
        self.tag_editors()
            .iter()
            .any(PigouneTagEditor::waits_for_a_tag)
    }

    pub(crate) fn save_edits(&self) {
        self.finish_renaming();
        self.save_texts();
    }

    pub fn connect_renamed(&self, callback: impl Fn(&PigouneAssetObject, String) + 'static) {
        self.imp().on_renamed.replace(Some(Box::new(callback)));
    }

    pub fn connect_text_changed(
        &self,
        callback: impl Fn(&PigouneAssetObject, TextField, String) + 'static,
    ) {
        self.imp().on_text_changed.replace(Some(Box::new(callback)));
    }

    pub fn connect_group_credits_changed(
        &self,
        callback: impl Fn(&[PigouneAssetObject], TextField, &str) + 'static,
    ) {
        self.imp().group_credits.connect_changed(callback);
    }

    pub fn show_group_credits(&self, group: &[PigouneAssetObject]) {
        self.imp().group_credits.show(group);
    }

    pub fn holds_settled_credits(&self) -> bool {
        self.imp().group_credits.holds_settled_focus()
    }

    pub fn start_renaming(&self) {
        let name_label = &self.imp().name_label;
        name_label.start_editing();
        name_label.grab_focus();
    }

    pub fn start_renaming_then(&self, when_finished_by_the_keyboard: impl Fn() + 'static) {
        self.start_renaming();
        let handler = Rc::new(Cell::new(None));
        let registered = Rc::clone(&handler);
        let id = self.imp().name_label.connect_editing_notify(glib::clone!(
            #[weak(rename_to = details)]
            self,
            move |name_label| {
                if name_label.is_editing() {
                    return;
                }
                if let Some(id) = registered.take() {
                    name_label.disconnect(id);
                }
                if !details.is_ended_by_click() && !details.imp().left_with_tab.get() {
                    when_finished_by_the_keyboard();
                }
            }
        ));
        handler.set(Some(id));
    }

    pub(crate) fn holds_focus(&self) -> bool {
        self.root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| focus.is_ancestor(self))
    }

    #[template_callback]
    fn on_open_source_clicked(&self) {
        let url = self.imp().source_row.text();
        let window = self.root().and_downcast::<gtk::Window>();
        gtk::UriLauncher::new(&url).launch(
            window.as_ref(),
            None::<&gtk::gio::Cancellable>,
            launch_failure::explained_over(self, gettext("Unable to Open the Link")),
        );
    }

    fn save_edits_when_done(&self) {
        let imp = self.imp();
        imp.name_label.connect_editing_notify(glib::clone!(
            #[weak(rename_to = details)]
            self,
            move |name_label| {
                if !name_label.is_editing() {
                    details.save_name();
                }
            }
        ));
        for row in [&*imp.source_row, &*imp.license_row, &*imp.author_row] {
            row.connect_entry_activated(glib::clone!(
                #[weak(rename_to = details)]
                self,
                move |_| details.save_texts()
            ));
            watch_focus_leave(row.upcast_ref(), self);
        }
        for row in imp.group_credits.rows() {
            row.connect_entry_activated(glib::clone!(
                #[weak(rename_to = details)]
                self,
                move |_| details.save_texts()
            ));
            watch_focus_leave(row.upcast_ref(), self);
        }
        watch_focus_leave(imp.note_view.upcast_ref(), self);
        imp.source_row.connect_changed(glib::clone!(
            #[weak(rename_to = details)]
            self,
            move |row| {
                details
                    .imp()
                    .open_source_button
                    .set_visible(is_web_link(&row.text()));
            }
        ));
    }

    fn save_name(&self) {
        let imp = self.imp();
        let Some(object) = imp.showing.borrow().clone() else {
            return;
        };
        let typed = imp.name_label.text().trim().to_owned();
        if typed.is_empty() {
            imp.name_label.set_text(&object.display_name());
            return;
        }
        if typed != object.display_name()
            && let Some(on_renamed) = imp.on_renamed.borrow().as_ref()
        {
            on_renamed(&object, typed);
        }
    }

    pub(crate) fn save_texts(&self) {
        let imp = self.imp();
        imp.group_credits.save();
        let Some(object) = imp.showing.borrow().clone() else {
            return;
        };
        if imp.saving_texts.replace(true) {
            return;
        }
        for (field, typed) in self.typed_texts() {
            if typed.trim() != object.text(field)
                && let Some(on_text_changed) = imp.on_text_changed.borrow().as_ref()
            {
                on_text_changed(&object, field, typed);
            }
        }
        imp.saving_texts.set(false);
        self.summarize_credits();
    }

    pub(crate) fn unsaved_texts(&self) -> Option<UnsavedTexts> {
        let imp = self.imp();
        let credits = imp.group_credits.changed_fields();
        if !credits.is_empty() {
            return Some(UnsavedTexts {
                assets: imp
                    .group_credits
                    .group()
                    .iter()
                    .map(PigouneAssetObject::id)
                    .collect(),
                texts: credits,
            });
        }
        let showing = imp.showing.borrow();
        let object = showing.as_ref()?;
        let mut texts = Vec::from(self.typed_texts());
        texts.retain(|(field, typed)| typed.trim() != object.text(*field));
        (!texts.is_empty()).then(|| UnsavedTexts {
            assets: vec![object.id()],
            texts,
        })
    }

    fn typed_texts(&self) -> [(TextField, String); 4] {
        let imp = self.imp();
        let buffer = imp.note_view.buffer();
        let (start, end) = buffer.bounds();
        [
            (
                TextField::Note,
                buffer.text(&start, &end, false).to_string(),
            ),
            (TextField::SourceUrl, imp.source_row.text().to_string()),
            (TextField::License, imp.license_row.text().to_string()),
            (TextField::Author, imp.author_row.text().to_string()),
        ]
    }

    fn show_texts(&self, object: &PigouneAssetObject) {
        for (field, _) in self.typed_texts() {
            self.show_text(field, &object.text(field));
        }
        self.summarize_credits();
    }

    fn show_text(&self, field: TextField, text: &str) {
        let imp = self.imp();
        match field {
            TextField::Note => imp.note_view.buffer().set_text(text),
            TextField::SourceUrl => imp.source_row.set_text(text),
            TextField::License => imp.license_row.set_text(text),
            TextField::Author => imp.author_row.set_text(text),
        }
    }

    fn follow_edits_of(&self, shown: Option<&PigouneAssetObject>) {
        let followed = shown.map(|object| {
            let handler = object.connect_notify_local(
                None,
                glib::clone!(
                    #[weak(rename_to = details)]
                    self,
                    move |object, changed| details.show_edit(object, changed.name())
                ),
            );
            (object.clone(), handler)
        });
        if let Some((object, handler)) = self.imp().followed.replace(followed) {
            object.disconnect(handler);
        }
    }

    fn show_edit(&self, object: &PigouneAssetObject, property: &str) {
        let imp = self.imp();
        if imp.showing.borrow().as_ref() != Some(object) {
            return;
        }
        if property == "display-name" && !imp.name_label.is_editing() {
            imp.name_label.set_text(&object.display_name());
        }
        for (field, typed) in self.typed_texts() {
            let text = object.text(field);
            if text_property(field) == property && typed.trim() != text {
                self.show_text(field, &text);
                self.summarize_credits();
            }
        }
    }

    pub fn tag_editors(&self) -> [PigouneTagEditor; 2] {
        let imp = self.imp();
        [imp.tag_summary.editor(), imp.group_tag_summary.editor()]
    }

    pub fn connect_tags_closed(&self, callback: impl Fn() + Clone + 'static) {
        let imp = self.imp();
        imp.tag_summary.connect_closed(callback.clone());
        imp.group_tag_summary.connect_closed(callback);
    }

    pub fn focus_tag_entry(&self) {
        self.finish_renaming();
        let imp = self.imp();
        if self.is_showing_group() {
            imp.group_tag_summary.open_editor();
        } else {
            imp.tag_summary.open_editor();
        }
    }

    fn is_showing_group(&self) -> bool {
        self.imp().stack.visible_child_name().as_deref() == Some(GROUP_PAGE)
    }

    pub fn show_tags(&self, current: Vec<SharedTag>, all: Vec<Tag>) {
        let imp = self.imp();
        if self.is_showing_group() {
            imp.group_tag_summary.show_tags(current, all);
        } else {
            imp.tag_count.set(current.len());
            imp.tag_summary.show_tags(current, all);
            self.summarize_organization();
        }
    }

    pub fn bind_sections(&self, settings: &gio::Settings) {
        let imp = self.imp();
        for (row, key) in [
            (
                &*imp.organization_row,
                settings::DETAILS_ORGANIZATION_EXPANDED,
            ),
            (&*imp.credits_row, settings::DETAILS_CREDITS_EXPANDED),
            (&*imp.file_row, settings::DETAILS_FILE_EXPANDED),
            (&*imp.image_text_row, settings::DETAILS_IMAGE_TEXT_EXPANDED),
        ] {
            settings.bind(key, row, "expanded").build();
        }
    }

    pub fn shown_asset(&self) -> Option<AssetId> {
        self.imp()
            .showing
            .borrow()
            .as_ref()
            .map(PigouneAssetObject::id)
    }

    pub fn show_image_text(&self, text: Option<&str>, query: &str) {
        let imp = self.imp();
        imp.image_text_list.set_visible(text.is_some());
        let text = text.unwrap_or_default();
        if imp.image_text_label.text() != text {
            imp.image_text_label.set_text(text);
        }
        let beginning = || text.split_whitespace().collect::<Vec<_>>().join(" ");
        let excerpt =
            pigoune_core::line_with_query(text, query).map_or_else(beginning, str::to_owned);
        imp.image_text_row
            .set_subtitle(&glib::markup_escape_text(&excerpt));
    }

    fn summarize_organization(&self) {
        let imp = self.imp();
        imp.organization_row.set_subtitle(&organization_summary(
            imp.tag_count.get(),
            imp.collection_count.get(),
        ));
    }

    fn summarize_credits(&self) {
        let filled: Vec<String> = self
            .typed_texts()
            .into_iter()
            .filter(|(_, text)| !text.trim().is_empty())
            .map(|(field, _)| field_name(field))
            .collect();
        let summary = if filled.is_empty() {
            gettext("Nothing filled in yet")
        } else {
            filled.join(", ")
        };
        self.imp().credits_row.set_subtitle(&summary);
    }

    pub fn connect_collection_opened(&self, callback: impl Fn(CollectionId) + 'static) {
        let imp = self.imp();
        let callback = Rc::new(callback);
        let for_group = Rc::clone(&callback);
        imp.group_collection_places
            .connect_opened(move |collection| for_group(collection));
        imp.collection_places
            .connect_opened(move |collection| callback(collection));
    }

    pub fn show_collections(&self, current: &[SharedCollection]) {
        let imp = self.imp();
        if self.is_showing_group() {
            imp.group_collection_places.show_collections(current);
        } else {
            imp.collection_count.set(current.len());
            imp.collection_places.show_collections(current);
            self.summarize_organization();
        }
    }

    pub fn show_trashed(&self, selected: &[PigouneAssetObject]) {
        let imp = self.imp();
        self.stop_loading();
        self.save_edits();
        imp.group_credits.show(&[]);
        imp.showing.replace(None);
        let title = match selected {
            [single] => single.display_name(),
            several => ngettext(
                "{count} asset selected",
                "{count} assets selected",
                u32::try_from(several.len()).unwrap_or(u32::MAX),
            )
            .replace("{count}", &several.len().to_string()),
        };
        imp.trashed_page.set_title(&title);
        imp.stack.set_visible_child_name(TRASHED_PAGE);
    }

    pub fn show_group(&self, selected: &[PigouneAssetObject], thumbnails: &Rc<ThumbnailCache>) {
        let imp = self.imp();
        self.stop_loading();
        for loading in imp.group_loading.take() {
            loading.abort();
        }
        imp.group_loading
            .replace(group_mosaic::fill(&imp.group_mosaic, selected, thumbnails));
        let assets: Vec<&Asset> = selected.iter().map(PigouneAssetObject::asset).collect();
        imp.group_summary
            .set_label(&asset_facts::group_summary_text(&assets));
        if !imp.group_credits.shows(selected) {
            self.save_edits();
        }
        imp.group_credits.show(selected);
        imp.showing.replace(None);
        imp.preview.set_paintable(None::<&gdk::Paintable>);
        let count = selected.len();
        imp.group_title.set_label(
            &ngettext(
                "{count} asset selected",
                "{count} assets selected",
                u32::try_from(count).unwrap_or(u32::MAX),
            )
            .replace("{count}", &count.to_string()),
        );
        self.describe_favorites_of(selected);
        imp.stack.set_visible_child_name(GROUP_PAGE);
    }

    pub fn describe_favorites_of(&self, group: &[PigouneAssetObject]) {
        let all_favorite = group.iter().all(PigouneAssetObject::favorite);
        self.imp()
            .group_favorite_button
            .set_label(&if all_favorite {
                gettext("Remove from Favorites")
            } else {
                gettext("Add to Favorites")
            });
    }

    pub fn set_beside_preview(&self, beside: bool) {
        let imp = self.imp();
        imp.beside_preview.set(beside);
        imp.preview_frame.set_visible(!beside);
        imp.action_buttons.set_visible(!beside);
        imp.annotation_buttons
            .set_visible(imp.annotatable.get() && !beside);
    }

    pub fn show_annotations(&self, access: AnnotationAccess) {
        let imp = self.imp();
        let (visible, annotated, hint) = match access {
            AnnotationAccess::None => (false, false, None),
            AnnotationAccess::Allowed { annotated } => (true, annotated, None),
            AnnotationAccess::Unavailable(reason) => (true, false, Some(reason)),
        };
        imp.annotatable.set(visible);
        imp.annotate_button.set_sensitive(hint.is_none());
        imp.annotate_button
            .set_tooltip_text(Some(&hint.unwrap_or_else(|| gettext("Annotate…"))));
        imp.original_button.set_visible(annotated);
        imp.annotation_buttons
            .set_visible(visible && !imp.beside_preview.get());
    }

    pub fn show(&self, selected: Option<&PigouneAssetObject>, thumbnails: &Rc<ThumbnailCache>) {
        let imp = self.imp();
        self.stop_loading();
        self.save_edits();
        imp.group_credits.show(&[]);
        imp.showing.replace(selected.cloned());
        self.follow_edits_of(selected);
        imp.page_count.set(None);
        if let Some(asset) = selected {
            self.show_texts(asset);
            self.describe(asset);
            if imp.beside_preview.get() {
                imp.preview.set_paintable(None::<&gdk::Paintable>);
            } else {
                self.show_preview(asset, thumbnails);
            }
            imp.stack.set_visible_child_name(ASSET_PAGE);
        } else {
            imp.preview.set_paintable(None::<&gdk::Paintable>);
            imp.stack.set_visible_child_name(NOTHING_PAGE);
        }
    }

    pub(crate) fn describe(&self, object: &PigouneAssetObject) {
        let imp = self.imp();
        let asset = object.asset();
        imp.name_label.set_text(&object.display_name());
        for binding in imp.favorite_bindings.take() {
            binding.unbind();
        }
        let icon = object
            .bind_property("favorite", &*imp.favorite_button, "icon-name")
            .transform_to(|_, favorite: bool| {
                Some(if favorite {
                    "starred-symbolic"
                } else {
                    "non-starred-symbolic"
                })
            })
            .sync_create()
            .build();
        let tooltip = object
            .bind_property("favorite", &*imp.favorite_button, "tooltip-text")
            .transform_to(|_, favorite: bool| {
                Some(if favorite {
                    gettext("Remove from Favorites")
                } else {
                    gettext("Add to Favorites")
                })
            })
            .sync_create()
            .build();
        imp.favorite_bindings.replace(vec![icon, tooltip]);
        let added = asset_facts::added_at_text(asset.added_at_unix_ms);
        imp.file_row
            .set_subtitle(&gettext("Added on {date}").replace("{date}", &added));
        imp.original_value.set_label(&asset.original_file_name);
        imp.animation_title.set_visible(asset.is_animated);
        imp.animation_value.set_visible(asset.is_animated);
        self.show_animation(asset, None);
        let has_embedded_sizes = !asset.embedded_sizes.is_empty();
        imp.embedded_title.set_visible(has_embedded_sizes);
        imp.embedded_value.set_visible(has_embedded_sizes);
        imp.embedded_value
            .set_label(&asset_facts::embedded_sizes_text(&asset.embedded_sizes));
        Self::show_file_date(
            &imp.created_title,
            &imp.created_value,
            asset.file_created_at_unix_ms,
        );
        Self::show_file_date(
            &imp.modified_title,
            &imp.modified_value,
            asset.file_modified_at_unix_ms,
        );
        imp.color_row
            .set_visible(imp.color_chips.show_colors(&asset.colors));
    }

    fn show_file_date(title: &gtk::Label, value: &gtk::Label, unix_ms: Option<i64>) {
        title.set_visible(unix_ms.is_some());
        value.set_visible(unix_ms.is_some());
        value.set_label(&asset_facts::file_date_text(unix_ms));
    }

    pub fn show_page_count(&self, id: AssetId, pages: Option<u32>) {
        let imp = self.imp();
        let showing = imp.showing.borrow().clone();
        if let Some(object) = showing.filter(|object| object.id() == id) {
            imp.page_count.set(pages);
            self.show_animation(object.asset(), None);
        }
    }

    pub fn show_animation_timing(&self, id: AssetId, timing: Option<AnimationTiming>) {
        let showing = self.imp().showing.borrow().clone();
        if let Some(object) = showing.filter(|object| object.id() == id) {
            self.show_animation(object.asset(), timing);
        }
    }

    fn show_animation(&self, asset: &Asset, timing: Option<AnimationTiming>) {
        let imp = self.imp();
        imp.summary_label
            .set_label(&asset_facts::summary_text_with_pages(
                asset,
                timing,
                imp.page_count.get(),
            ));
        imp.animation_value
            .set_label(&asset_facts::animation_text(asset.format, timing));
    }

    fn stop_loading(&self) {
        let imp = self.imp();
        imp.animated.replace(None);
        if let Some(loading) = imp.loading.take() {
            loading.abort();
        }
    }

    fn play_only_while_visible(&self) {
        self.connect_map(Self::play_while_visible);
        self.connect_unmap(|details| {
            let imp = details.imp();
            if imp.animated.borrow().is_some()
                && let Some(playing) = imp.loading.take()
            {
                playing.abort();
            }
        });
    }

    fn play_while_visible(&self) {
        let imp = self.imp();
        let Some(source) = imp.animated.borrow().clone().filter(|_| self.is_mapped()) else {
            return;
        };
        let preview = imp.preview.get();
        let playing = animation::play(source, move |frame| {
            preview.set_paintable(Some(frame));
        });
        if let Some(previous) = imp.loading.replace(Some(playing)) {
            previous.abort();
        }
    }

    fn show_preview(&self, object: &PigouneAssetObject, thumbnails: &Rc<ThumbnailCache>) {
        let imp = self.imp();
        imp.preview
            .set_paintable(thumbnails.remembered(object.id()).as_ref());
        if object.asset().is_animated
            && let Some(source) = object.readable_source()
        {
            imp.animated.replace(Some(source));
            self.play_while_visible();
            return;
        }
        let object = object.clone();
        let loading = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = details)]
            self,
            async move {
                let Some(file) = object.display_file(&details).await else {
                    return;
                };
                if let Some(texture) = thumbnails::render(&file, PREVIEW_PIXELS).await {
                    details.imp().preview.set_paintable(Some(&texture));
                }
            }
        ));
        imp.loading.replace(Some(loading));
    }
}

fn organization_summary(tags: usize, collections: usize) -> String {
    let tags = ngettext(
        "{count} tag",
        "{count} tags",
        u32::try_from(tags).unwrap_or(u32::MAX),
    )
    .replace("{count}", &tags.to_string());
    let collections = ngettext(
        "{count} collection",
        "{count} collections",
        u32::try_from(collections).unwrap_or(u32::MAX),
    )
    .replace("{count}", &collections.to_string());
    gettext("{tags}, {collections}")
        .replace("{tags}", &tags)
        .replace("{collections}", &collections)
}

pub(crate) fn field_name(field: TextField) -> String {
    match field {
        TextField::Note => gettext("Note"),
        TextField::SourceUrl => gettext("Source"),
        TextField::License => gettext("License"),
        TextField::Author => gettext("Author"),
    }
}

#[cfg(test)]
impl PigouneAssetDetails {
    pub(crate) fn typed_name(&self) -> String {
        self.imp().name_label.text().to_string()
    }

    pub(crate) fn type_note(&self, text: &str) {
        self.imp().note_view.buffer().set_text(text);
    }

    pub(crate) fn tags_shown(&self) -> usize {
        self.imp().tag_count.get()
    }

    pub(crate) fn group_favorite_label(&self) -> String {
        let label = self.imp().group_favorite_button.label();
        label.map_or_else(String::new, String::from)
    }
}

#[cfg(test)]
mod tests {
    use super::is_web_link;

    #[test]
    fn only_web_addresses_can_be_opened() {
        assert!(is_web_link("https://github.com/logos"));
        assert!(is_web_link("  http://example.org "));
        assert!(!is_web_link("livre X, page 12"));
        assert!(!is_web_link("ftp://example.org"));
    }
}

#[cfg(test)]
pub mod date_tests {
    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::ObjectSubclassIsExt;

    use super::PigouneAssetDetails;
    use crate::asset_grid::view_tests::asset_with_dates;

    pub fn the_file_section_shows_the_dates_that_are_known_and_hides_the_others() {
        let _ = adw::init();
        let _ = gtk::gio::resources_register_include!("pigoune.gresource");
        let details: PigouneAssetDetails = glib::Object::new();
        let imp = details.imp();
        let modified = 1_650_000_000_000;
        details.describe(&asset_with_dates(1, "one", None, Some(modified)));
        assert!(!imp.created_title.is_visible() && !imp.created_value.is_visible());
        assert!(imp.modified_title.is_visible() && imp.modified_value.is_visible());
        assert_eq!(
            imp.modified_value.label(),
            crate::asset_facts::list_date_text(modified)
        );
        details.describe(&asset_with_dates(2, "two", Some(modified), None));
        assert!(imp.created_value.is_visible());
        assert!(!imp.modified_value.is_visible());
        details.describe(&asset_with_dates(3, "three", None, None));
        assert!(!imp.created_value.is_visible() && !imp.modified_value.is_visible());
    }
}

#[cfg(test)]
pub mod playing_tests {
    use gtk::subclass::prelude::ObjectSubclassIsExt;

    use super::PigouneAssetDetails;

    pub fn is_playing(details: &PigouneAssetDetails) -> bool {
        details.imp().loading.borrow().is_some()
    }
}
