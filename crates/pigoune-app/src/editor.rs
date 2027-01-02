use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::gettext;
use gtk::{gdk, gio, glib, graphene, gsk, pango};
use pigoune_core::annotations::{
    AnnotationDocument, COLOR, Color, Crop, CropEditor, CropRatio, CursorKind, EditSession,
    GROUP_SETTINGS, Geometry, Handle, LayerMove, Options, Point, Rect, STEP, STEP_NUMBER, Shape,
    Tool, ToolDefinition, ToolMemory, Value, bubble_text_box, layer_entries, value_to_color,
};
use pigoune_core::{AssetId, CompanionPicture, Rgb, write_new_file};

use crate::annotation_export;
use crate::annotation_render::{self, HANDLE_REACH_PIXELS};
use crate::asset_preview::zoom_text;
use crate::capture_draft;
use crate::capture_frame::capture_outline;
use crate::color_sampler;
use crate::companion_pictures::{CompanionPictures, HeldPicture};
use crate::context_menu;
use crate::custom_color_swatch::ask_for_a_color;
use crate::editor_options::{self, Notify, OptionEvent, OptionRow};
use crate::editor_tool::EditorTool;
use crate::held_modifiers::held;
use crate::image_conversion;
use crate::item_draft::ItemDraft;
use crate::layers_model;
use crate::layers_panel::{
    self, BackdropState, LayerAction, LayerRow, LayersPanel, LayersView, MenuPlace,
};
use crate::mask_alert::{self, MaskChoice, Operation, Scope};
use crate::new_picture::{self, NewPicture};
use crate::pasted_content;
use crate::picture_provider;
use crate::settings;
use crate::taken_screenshot::{Fate, TakenScreenshot};
use crate::tool_flow;
use crate::zoom_view::{PointerEvent, push_outline};

type ClosedCallback = Box<dyn Fn()>;
type PictureCallback = Box<dyn Fn(PictureUse)>;
type NoticeCallback = Box<dyn Fn(&str)>;
type SaveCallback = Box<dyn Fn(&EditedCapture) -> bool>;
type LayerMaker = fn(u32) -> LayerAction;

pub struct EditedCapture {
    pub item: Option<AssetId>,
    pub source_png: Vec<u8>,
    pub document: AnnotationDocument,
    pub pictures: Vec<CompanionPicture>,
}

const TOOLS_PER_ROW: usize = 6;
const COMPACT_TOOLS_PER_ROW: usize = 5;
const COMPACT_SECTION_HEIGHT: i32 = 200;
const LAYERS_MINIMUM_HEIGHT: i32 = 150;
const SNAP_PIXELS: f64 = 6.0;
const NUDGE_SMALL: f32 = 1.0;
const NUDGE_LARGE: f32 = 10.0;
const DUPLICATE_OFFSET: f32 = 12.0;
const TEXT_VIEW_OFFSET: (f32, f32) = (4.0, 2.0);
const TEXT_PROVIDER_PRIORITY: u32 = 800;
const DRAFT_DELAY: Duration = Duration::from_millis(1500);
const KEY_REPEAT_DELAY: Duration = Duration::from_millis(700);
const REFUSAL_PAUSE: Duration = Duration::from_secs(4);
const COPY_ACCELERATOR: &str = "<Control><Shift>c";
const EXPORT_ACCELERATOR: &str = "<Control><Shift>e";

#[derive(Clone, Copy)]
pub struct TextEdit {
    pub id: Option<u32>,
    pub anchor: Point,
}

type CopyToRemove = (TakenScreenshot, gio::Settings);

mod imp {
    use super::{
        AssetId, Cell, ClosedCallback, Instant, LayerMove, LayersPanel, NoticeCallback, OptionRow,
        PictureCallback, Rc, RefCell, SaveCallback, TextEdit,
    };
    use adw::subclass::prelude::*;
    use gtk::prelude::*;
    use gtk::{gio, glib};

    use pigoune_core::annotations::{
        AnnotationDocument, Background, CropEditor, DressingMemory, EditSession, Interaction,
        MATCHED_GRADIENTS, ToolMemory,
    };

    use crate::backdrop_panel::BackdropPanel;
    use crate::companion_pictures::CompanionPictures;
    use crate::editor_tool::EditorTool;
    use crate::zoom_view::PigouneZoomView;

    pub struct Drawing {
        pub session: EditSession,
        pub interaction: Interaction,
        pub crop_editor: Option<CropEditor>,
    }

    impl Default for Drawing {
        fn default() -> Self {
            Self {
                session: EditSession::new(AnnotationDocument::default()),
                interaction: Interaction::new(),
                crop_editor: None,
            }
        }
    }

    #[derive(Default, gtk::CompositeTemplate, glib::Properties)]
    #[properties(wrapper_type = super::PigouneEditor)]
    #[template(resource = "/io/github/gor3pig/Pigoune/ui/editor.ui")]
    pub struct PigouneEditor {
        #[template_child]
        pub tools_grid: TemplateChild<gtk::Grid>,
        #[template_child]
        pub panel_view: TemplateChild<adw::ToolbarView>,
        #[template_child]
        pub left_header: TemplateChild<adw::HeaderBar>,
        #[template_child]
        pub split_view: TemplateChild<adw::OverlaySplitView>,
        #[template_child]
        pub right_header: TemplateChild<adw::HeaderBar>,
        #[template_child]
        pub save_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub output_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub capture_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub sheet_bin: TemplateChild<adw::Bin>,
        #[template_child]
        pub panel: TemplateChild<gtk::Box>,
        #[template_child]
        pub layers_list: TemplateChild<gtk::ListBox>,
        #[template_child]
        pub layers_scroller: TemplateChild<gtk::ScrolledWindow>,
        #[template_child]
        pub layers_section: TemplateChild<gtk::Box>,
        #[template_child]
        pub layers_heading: TemplateChild<gtk::Label>,
        #[template_child]
        pub tools_toggle: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        pub sidebar_toggle: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        pub tools_arrow: TemplateChild<gtk::Image>,
        #[template_child]
        pub tools_hint: TemplateChild<gtk::Label>,
        #[template_child]
        pub properties_section: TemplateChild<gtk::Box>,
        #[template_child]
        pub properties_scroller: TemplateChild<gtk::ScrolledWindow>,
        #[template_child]
        pub properties_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub sections_paned: TemplateChild<gtk::Paned>,
        #[template_child]
        pub sections_stack: TemplateChild<adw::ViewStack>,
        pub layers: RefCell<Option<Rc<LayersPanel>>>,
        pub canvas_menu: std::cell::OnceCell<gtk::PopoverMenu>,
        pub chosen_position: Cell<Option<i32>>,
        pub divider_to_restore: Cell<bool>,
        pub last_refusal: Cell<Option<Instant>>,
        pub canvas_description: RefCell<String>,
        pub copied_annotation: RefCell<Option<super::CopiedAnnotations>>,
        pub reset_tool_button: RefCell<Option<gtk::Button>>,
        pub divider_dragged: Cell<bool>,
        pub had_room_for_backdrop: Cell<bool>,
        pub layer_edit_buttons: RefCell<Vec<gtk::Button>>,
        #[template_child]
        pub bottom_sheet: TemplateChild<adw::BottomSheet>,
        #[template_child]
        pub bar_icon: TemplateChild<gtk::Image>,
        #[template_child]
        pub bar_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub canvas_overlay: TemplateChild<gtk::Overlay>,
        #[template_child]
        pub zoom_view: TemplateChild<PigouneZoomView>,
        #[template_child]
        pub empty_hint: TemplateChild<gtk::Label>,
        #[template_child]
        pub style_group: TemplateChild<adw::PreferencesGroup>,
        #[template_child]
        pub zoom_out_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub zoom_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub zoom_in_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub undo_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub redo_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub annotations_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub crop_group: TemplateChild<adw::PreferencesGroup>,
        #[template_child]
        pub crop_ratio_row: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub crop_size_row: TemplateChild<adw::ActionRow>,
        pub image_size: Cell<(u32, u32)>,
        pub drawing: RefCell<Drawing>,
        pub option_rows: RefCell<Vec<OptionRow>>,
        pub panel_kind: Cell<Option<&'static str>>,
        pub updating_controls: Cell<bool>,
        pub option_interaction: Cell<bool>,
        #[property(get, set)]
        pub compact: Cell<bool>,
        #[property(get, set)]
        pub sidebar_hidden: Cell<bool>,
        pub active_tool: Cell<EditorTool>,
        pub pending_text_edit: Cell<Option<u32>>,
        pub persistent_tool: Cell<Option<EditorTool>>,
        pub output_in_left_header: Cell<bool>,
        pub tool_buttons: RefCell<Vec<(EditorTool, gtk::ToggleButton)>>,
        pub on_closed: RefCell<Option<ClosedCallback>>,
        pub on_notice: RefCell<Option<NoticeCallback>>,
        pub on_save: RefCell<Option<SaveCallback>>,
        pub draft_pending: Cell<bool>,
        pub draft_generation: Cell<u64>,
        pub original_in_draft: Cell<bool>,
        pub original_png: RefCell<Option<glib::Bytes>>,
        pub encoding: RefCell<Option<async_channel::Receiver<std::convert::Infallible>>>,
        pub taken_file: RefCell<Option<super::CopyToRemove>>,
        pub replaced_asset: Cell<Option<AssetId>>,
        pub item_draft: RefCell<Option<crate::item_draft::ItemDraft>>,
        pub export_name: RefCell<Option<String>>,
        pub is_sending_the_image: Cell<bool>,
        pub keeps_the_canvas: Cell<bool>,
        pub last_output_key: Cell<Option<(gtk::gdk::Key, Instant)>>,
        pub saving: Cell<bool>,
        pub tool_memory: RefCell<ToolMemory>,
        pub picking_color: Cell<Option<&'static str>>,
        pub picking_pressed: Cell<bool>,
        #[template_child]
        pub text_view: TemplateChild<gtk::TextView>,
        #[template_child]
        pub layer_buttons: TemplateChild<gtk::Box>,
        pub layer_move_buttons: RefCell<Vec<(LayerMove, gtk::Button)>>,
        pub text_edit: Cell<Option<TextEdit>>,
        pub text_provider: gtk::CssProvider,
        pub text_view_origin: Cell<[u32; 3]>,
        pub pixel_cache: crate::annotation_render::PixelCache,
        pub backdrop_panel: RefCell<Option<BackdropPanel>>,
        pub backdrop_memory: RefCell<DressingMemory>,
        pub backdrop_settings: RefCell<Option<gio::Settings>>,
        pub matched_gradients: RefCell<Option<[Background; MATCHED_GRADIENTS]>>,
        pub companions: RefCell<CompanionPictures>,
        pub offered_pictures: RefCell<Vec<Background>>,
        pub blurred_capture: RefCell<Option<(AnnotationDocument, gtk::gdk::Texture)>>,
        pub blur_pending: Cell<bool>,
        pub pending_pictures: Cell<u32>,
        pub background_request: Cell<u32>,
        pub second_request: Cell<u32>,
        pub on_picture_wanted: RefCell<Option<PictureCallback>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigouneEditor {
        const NAME: &'static str = "PigouneEditor";
        type Type = super::PigouneEditor;
        type ParentType = adw::Bin;

        fn class_init(class: &mut Self::Class) {
            PigouneZoomView::ensure_type();
            class.bind_template();
            super::PigouneEditor::bind_template_callbacks(class);
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    #[glib::derived_properties]
    impl ObjectImpl for PigouneEditor {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().prepare();
        }
    }

    impl WidgetImpl for PigouneEditor {}
    impl BinImpl for PigouneEditor {}
}

fn copy_notice(fate: &Fate) -> Option<String> {
    let about = |text: String, folder: &Path| {
        let name = folder.file_name().unwrap_or(folder.as_os_str());
        text.replace("{folder}", &name.to_string_lossy())
    };
    let text = match fate {
        Fate::Gone | Fate::LeftToTheSystem => return None,
        Fate::Kept => {
            gettext("Your desktop’s copy could not be identified for certain: it was kept")
        }
        Fate::KeptIn(folder) => about(
            gettext("Your desktop’s copy stayed in “{folder}”: choose this folder in Preferences"),
            folder,
        ),
        Fate::KeptReadOnly(folder) => about(
            gettext("“{folder}” is read-only for Pigoune: choose it again in Preferences"),
            folder,
        ),
        Fate::KeptOnThisDisk => {
            gettext("This disk does not allow a safe deletion: your desktop’s copy was kept")
        }
        Fate::NotLocated => {
            gettext("This system does not say where your desktop’s copy is: it was kept")
        }
        Fate::NotStoredYet => gettext("Screenshot not stored yet: your desktop’s copy was kept"),
    };
    Some(text)
}

async fn encoded_original(texture: &gdk::Texture) -> Option<glib::Bytes> {
    let png = image_conversion::png_bytes(texture).await.ok()?;
    Some(glib::Bytes::from_owned(png))
}

async fn write_export(file: &gio::File, bytes: Vec<u8>) -> bool {
    match file.path().filter(|path| !path.exists()) {
        Some(path) => gio::spawn_blocking(move || write_new_file(&path, &bytes).is_ok())
            .await
            .unwrap_or(false),
        None => file
            .replace_contents_future(bytes, None, false, gio::FileCreateFlags::NONE)
            .await
            .is_ok(),
    }
}

glib::wrapper! {
    pub struct PigouneEditor(ObjectSubclass<imp::PigouneEditor>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

#[gtk::template_callbacks]
impl PigouneEditor {
    pub fn bind_settings(&self, settings: &gio::Settings) {
        let imp = self.imp();
        settings
            .bind("editor-sidebar-hidden", self, "sidebar-hidden")
            .build();
        settings
            .bind("editor-tools-expanded", &*imp.tools_toggle, "active")
            .build();
        self.remember_backdrops_in(settings);
        let known = ToolMemory::from_text(&settings.string(settings::EDITOR_TOOLS));
        imp.tool_memory.replace(known);
        let height = settings.int(settings::EDITOR_PROPERTIES_HEIGHT);
        if height > 0 {
            imp.chosen_position.set(Some(height));
            imp.divider_to_restore.set(true);
        }
    }

    fn keep_tool_settings(&self) {
        let imp = self.imp();
        if let Some(settings) = imp.backdrop_settings.borrow().as_ref() {
            let text = imp.tool_memory.borrow().to_text();
            if settings.string(settings::EDITOR_TOOLS) != text {
                settings::store_string(settings, settings::EDITOR_TOOLS, &text);
            }
        }
    }

    fn keep_divider(&self) {
        let imp = self.imp();
        if let Some(settings) = imp.backdrop_settings.borrow().as_ref()
            && let Some(position) = imp.chosen_position.get()
            && settings.int(settings::EDITOR_PROPERTIES_HEIGHT) != position
        {
            settings::store_int(settings, settings::EDITOR_PROPERTIES_HEIGHT, position);
        }
    }

    pub fn connect_closed(&self, callback: impl Fn() + 'static) {
        self.imp().on_closed.replace(Some(Box::new(callback)));
    }

    pub fn connect_save(&self, callback: impl Fn(&EditedCapture) -> bool + 'static) {
        self.imp().on_save.replace(Some(Box::new(callback)));
    }

    pub fn connect_picture_wanted(&self, callback: impl Fn(PictureUse) + 'static) {
        self.imp()
            .on_picture_wanted
            .replace(Some(Box::new(callback)));
    }

    pub fn connect_notice(&self, callback: impl Fn(&str) + 'static) {
        self.imp().on_notice.replace(Some(Box::new(callback)));
    }

    pub fn resume(&self, image: &Path, document: AnnotationDocument) -> Result<(), glib::Error> {
        let file = gio::File::for_path(image);
        let (kept, _) = file.load_bytes(gio::Cancellable::NONE)?;
        let texture = gdk::Texture::from_bytes(&kept)?;
        let imp = self.imp();
        imp.draft_generation.set(imp.draft_generation.get() + 1);
        imp.original_in_draft.set(true);
        let pictures = image
            .parent()
            .map_or_else(CompanionPictures::default, |folder| {
                CompanionPictures::of_a_draft(folder, &document)
            });
        self.show_texture(&texture, Some(EditSession::restored(document)), None);
        self.hold_companions(pictures);
        if new_picture::is_a_png(&kept) {
            imp.original_png.replace(Some(kept));
        } else {
            self.keep_original_in_draft();
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn open_item(&self, asset: AssetId, texture: &gdk::Texture, document: AnnotationDocument) {
        self.open_item_with(
            asset,
            texture,
            document,
            CompanionPictures::default(),
            "Item (annotated).png".to_owned(),
        );
    }

    pub fn open_item_with(
        &self,
        asset: AssetId,
        texture: &gdk::Texture,
        document: AnnotationDocument,
        companions: CompanionPictures,
        export_name: String,
    ) {
        self.show_texture(texture, Some(EditSession::new(document)), Some(asset));
        self.imp().export_name.replace(Some(export_name));
        self.hold_companions(companions);
    }

    pub fn guard_the_item_with(&self, draft: ItemDraft, resumed: Option<AnnotationDocument>) {
        if let Some(document) = resumed {
            let context = self.pango_context();
            let mut session = EditSession::restored(document);
            session
                .set_text_measurer(move |shape| annotation_render::measure_text(&context, shape));
            let (width, height) = self.imp().image_size.get();
            session.set_picture_size(width, height);
            self.imp().drawing.borrow_mut().session = session;
            self.share_the_proportions();
            self.offer_the_current_picture();
            self.show_session_crop();
            self.after_edit();
        }
        self.imp().item_draft.replace(Some(draft));
    }

    fn keep_the_item_draft(&self) {
        let imp = self.imp();
        let guard = imp.item_draft.borrow();
        let Some(draft) = guard.as_ref() else {
            return;
        };
        let drawing = imp.drawing.borrow();
        if drawing.session.is_modified() {
            let document = drawing.session.document();
            draft.keep(document, &imp.companions.borrow().to_store(document));
        } else {
            draft.forget();
        }
    }

    pub fn forget_the_item_draft(&self) {
        if let Some(draft) = self.imp().item_draft.take() {
            draft.forget();
        }
    }

    pub fn flush_draft(&self) -> bool {
        let imp = self.imp();
        if imp.zoom_view.texture().is_none() {
            return true;
        }
        if imp.replaced_asset.get().is_some() {
            self.keep_the_item_draft();
            return true;
        }
        let drawing = imp.drawing.borrow();
        let document = drawing.session.document();
        let draft = capture_draft::Draft::standard();
        let is_current = draft.load().is_some_and(|(_, stored)| stored == *document);
        let mut are_pictures_kept = true;
        for picture in imp.companions.borrow().to_store(document) {
            are_pictures_kept &= draft.store_companion(&picture).is_ok();
        }
        let is_document_kept = is_current || draft.store_document(document).is_ok();
        are_pictures_kept && is_document_kept
    }

    pub fn finish_draft(&self) -> bool {
        let imp = self.imp();
        if imp.replaced_asset.get().is_none()
            && !self.is_original_in_draft()
            && let Some(texture) = imp.zoom_view.texture()
        {
            let known = imp.original_png.borrow().clone();
            self.store_original(&known.unwrap_or_else(|| new_picture::copied_at_once(&texture)));
        }
        let is_original_kept = imp.replaced_asset.get().is_some() || self.is_original_in_draft();
        let is_kept = self.flush_draft() && is_original_kept;
        if is_kept && self.has_a_taken_file() {
            self.remove_the_taken_file_of_a_whole_draft();
        }
        is_kept
    }

    fn is_original_in_draft(&self) -> bool {
        self.imp().original_in_draft.get() && capture_draft::Draft::standard().has_original()
    }

    fn store_original(&self, picture: &glib::Bytes) {
        let draft = capture_draft::Draft::standard();
        if draft.store_original(picture).is_err() {
            return;
        }
        self.imp().original_in_draft.set(true);
        if self.has_a_taken_file() && self.flush_draft() && draft.can_be_resumed_with(picture) {
            self.remove_taken_file();
        }
    }

    fn remove_the_taken_file_of_a_whole_draft(&self) {
        let picture = self.imp().original_png.borrow().clone();
        let draft = capture_draft::Draft::standard();
        if picture.is_some_and(|picture| draft.can_be_resumed_with(&picture)) {
            self.remove_taken_file();
        }
    }

    pub fn remove_once_kept(&self, taken: TakenScreenshot, settings: &gio::Settings) {
        self.imp()
            .taken_file
            .replace(Some((taken, settings.clone())));
    }

    pub fn has_a_taken_file(&self) -> bool {
        self.imp().taken_file.borrow().is_some()
    }

    pub fn remove_taken_file(&self) {
        let Some((taken, settings)) = self.imp().taken_file.take() else {
            return;
        };
        if !settings.boolean(settings::ONLY_KEEP_SCREENSHOTS_HERE) {
            return;
        }
        let chosen = settings::screenshots_folder(&settings);
        let deletion = taken.deletion(chosen);
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            async move {
                editor.tell_what_became_of_the_copy(&deletion.await);
            }
        ));
    }

    fn leave_the_taken_file(&self) {
        let left = self.imp().taken_file.take();
        if left.is_some_and(|(_, settings)| settings.boolean(settings::ONLY_KEEP_SCREENSHOTS_HERE))
        {
            self.tell_what_became_of_the_copy(&Fate::NotStoredYet);
        }
    }

    fn tell_what_became_of_the_copy(&self, fate: &Fate) {
        if let Some(text) = copy_notice(fate) {
            self.notice(&text);
        }
    }

    fn keep_original_in_draft(&self) {
        let imp = self.imp();
        if imp.replaced_asset.get().is_some() {
            return;
        }
        let Some(texture) = imp.zoom_view.texture() else {
            return;
        };
        let generation = imp.draft_generation.get();
        let known = imp.original_png.borrow().clone();
        let (working, finished) = async_channel::bounded(1);
        imp.encoding.replace(Some(finished));
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            async move {
                let _working = working;
                let encoded = match known {
                    Some(png) => Some(png),
                    None => encoded_original(&texture).await,
                };
                let Some(png) = encoded else {
                    return;
                };
                if editor.imp().draft_generation.get() != generation {
                    return;
                }
                editor.imp().original_png.replace(Some(png.clone()));
                editor.store_original(&png);
                editor.flush_draft();
            }
        ));
    }

    async fn original_png(&self, texture: &gdk::Texture) -> Option<glib::Bytes> {
        let encoding = self.imp().encoding.borrow().clone();
        if let Some(finished) = encoding {
            let _ = finished.recv().await;
        }
        let known = self.imp().original_png.borrow().clone();
        match known {
            Some(png) => Some(png),
            None => encoded_original(texture).await,
        }
    }

    fn schedule_draft(&self) {
        let imp = self.imp();
        if imp.draft_pending.replace(true) {
            return;
        }
        glib::timeout_add_local_once(
            DRAFT_DELAY,
            glib::clone!(
                #[weak(rename_to = editor)]
                self,
                move || {
                    editor.imp().draft_pending.set(false);
                    editor.flush_draft();
                }
            ),
        );
    }

    #[cfg(test)]
    pub fn open_texture(&self, texture: &gdk::Texture) {
        self.open_picture(&NewPicture::from(texture.clone()));
    }

    pub fn open_picture(&self, picture: &NewPicture) {
        let imp = self.imp();
        imp.draft_generation.set(imp.draft_generation.get() + 1);
        imp.original_in_draft.set(false);
        capture_draft::Draft::standard().clear();
        self.show_texture(&picture.texture, None, None);
        imp.original_png.replace(picture.png.clone());
        self.keep_original_in_draft();
    }

    fn show_texture(
        &self,
        texture: &gdk::Texture,
        session: Option<EditSession>,
        replaced: Option<AssetId>,
    ) {
        let width = u32::try_from(texture.width()).unwrap_or(1);
        let height = u32::try_from(texture.height()).unwrap_or(1);
        let imp = self.imp();
        self.leave_the_taken_file();
        self.cancel_text();
        if matches!(
            imp.active_tool.get(),
            EditorTool::Crop | EditorTool::Backdrop
        ) {
            self.choose_tool(EditorTool::Select);
        }
        imp.matched_gradients.replace(None);
        self.forget_companions();
        imp.pixel_cache.clear();
        self.forget_original();
        imp.tool_memory
            .borrow_mut()
            .start_an_image(width.min(height));
        let mut drawing = imp::Drawing::default();
        if let Some(session) = session {
            drawing.session = session;
        }
        imp.replaced_asset.set(replaced);
        imp.item_draft.replace(None);
        imp.export_name.replace(None);
        let context = self.pango_context();
        drawing
            .session
            .set_text_measurer(move |shape| annotation_render::measure_text(&context, shape));
        drawing.session.set_picture_size(width, height);
        imp.drawing.replace(drawing);
        imp.image_size.set((width, height));
        imp.zoom_view
            .show_image(Some(texture), width, height, false);
        self.show_session_crop();
        self.update_panel();
        self.refresh();
    }

    pub fn close(&self) {
        let imp = self.imp();
        imp.draft_generation.set(imp.draft_generation.get() + 1);
        self.leave_the_taken_file();
        self.cancel_text();
        self.stop_picking();
        imp.drawing.borrow_mut().crop_editor = None;
        imp.zoom_view.show_image(None, 1, 1, false);
        imp.pixel_cache.clear();
        self.forget_companions();
        self.forget_original();
        imp.item_draft.replace(None);
    }

    fn forget_original(&self) {
        self.imp().original_png.take();
        self.imp().encoding.take();
    }

    #[template_callback]
    fn on_back_clicked(&self) {
        self.go_back();
    }

    pub fn go_back(&self) {
        if self.imp().saving.get() {
            return;
        }
        self.commit_what_is_typed();
        let is_modified =
            self.imp().drawing.borrow().session.is_modified() || self.has_a_pending_crop();
        if !is_modified && self.is_editing_an_item() {
            self.leave();
            return;
        }
        let (heading, body) = if is_modified {
            (
                gettext("Discard the Changes?"),
                gettext("The annotations and changes made to this image will be lost."),
            )
        } else {
            (
                gettext("Discard the Capture?"),
                gettext("This capture is not saved in the library and will be lost."),
            )
        };
        let dialog = adw::AlertDialog::new(Some(&heading), Some(&body));
        dialog.add_response("cancel", &gettext("_Cancel"));
        dialog.add_response("discard", &gettext("_Discard"));
        dialog.add_response("save", &gettext("_Save"));
        dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("save"));
        dialog.set_close_response("cancel");
        let asked_about = self.shown_picture();
        dialog.connect_response(
            Some("save"),
            glib::clone!(
                #[weak(rename_to = editor)]
                self,
                move |_, _| {
                    if editor.shown_picture() == asked_about {
                        glib::spawn_future_local(async move {
                            editor.request_save().await;
                        });
                    }
                }
            ),
        );
        dialog.connect_response(
            Some("discard"),
            glib::clone!(
                #[weak(rename_to = editor)]
                self,
                move |_, _| {
                    if editor.shown_picture() == asked_about {
                        editor.leave();
                    }
                }
            ),
        );
        dialog.present(Some(self));
    }

    pub fn shown_picture(&self) -> (u64, Option<AssetId>) {
        let imp = self.imp();
        (imp.draft_generation.get(), imp.replaced_asset.get())
    }

    fn leave(&self) {
        if let Some(on_closed) = self.imp().on_closed.borrow().as_ref() {
            on_closed();
        }
    }

    #[template_callback]
    fn on_undo_clicked(&self) {
        self.commit_text();
        self.undo();
    }

    #[template_callback]
    fn on_redo_clicked(&self) {
        self.commit_text();
        self.redo();
    }

    fn prepare(&self) {
        let imp = self.imp();
        self.fill_tools_grid();
        self.name_the_canvas();
        self.connect_drawing();
        imp.crop_ratio_row.connect_selected_notify(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_| editor.change_crop_ratio()
        ));
        self.listen_to_keys();
        self.install_outputs();
        self.fill_layer_buttons();
        self.setup_layers();
        self.setup_sections();
        self.offer_to_reset_the_tool();
        self.setup_backdrop();
        imp.text_view.buffer().connect_changed(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_| editor.sync_text_view()
        ));
        if let Some(display) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &imp.text_provider,
                TEXT_PROVIDER_PRIORITY,
            );
        }
        self.show_active_tool();
        self.update_panel();
        self.follow_zoom();
        self.connect_compact_notify(Self::place_panel);
        self.connect_sidebar_hidden_notify(Self::place_panel);
        imp.sidebar_toggle.connect_toggled(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |toggle| editor.set_sidebar_hidden(!toggle.is_active())
        ));
        self.sync_sidebar();
        imp.bar_icon
            .set_icon_name(Some(EditorTool::Select.icon_name()));
    }

    fn fill_tools_grid(&self) {
        let imp = self.imp();
        let mut first: Option<gtk::ToggleButton> = None;
        let mut buttons = Vec::new();
        for (index, tool) in EditorTool::ALL.into_iter().enumerate() {
            let button = gtk::ToggleButton::new();
            let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
            content.set_halign(gtk::Align::Center);
            content.set_valign(gtk::Align::Center);
            content.append(&gtk::Image::from_icon_name(tool.icon_name()));
            let label = gtk::Label::new(Some(&tool.label()));
            label.set_ellipsize(pango::EllipsizeMode::End);
            label.add_css_class("caption");
            label.set_visible(self.compact());
            content.append(&label);
            button.set_child(Some(&content));
            button.set_tooltip_text(Some(&tool_tooltip(tool, false)));
            match &first {
                Some(first) => button.set_group(Some(first)),
                None => first = Some(button.clone()),
            }
            button.set_active(tool == EditorTool::default());
            button.connect_toggled(glib::clone!(
                #[weak(rename_to = editor)]
                self,
                move |button| {
                    if button.is_active() && tool == EditorTool::Picture {
                        editor.choose_tool(EditorTool::Select);
                        editor.ask_for_a_picture(PictureUse::Placed);
                    } else if button.is_active() {
                        editor.imp().active_tool.set(tool);
                        editor.tool_changed();
                    }
                }
            ));
            if tool.creates() {
                let double_click = gtk::GestureClick::new();
                double_click.set_propagation_phase(gtk::PropagationPhase::Capture);
                double_click.connect_pressed(glib::clone!(
                    #[weak(rename_to = editor)]
                    self,
                    move |_, presses, _, _| {
                        if presses == 2 {
                            editor.toggle_persistent(tool);
                        }
                    }
                ));
                button.add_controller(double_click);
            }
            let column = i32::try_from(index % TOOLS_PER_ROW).unwrap_or(0);
            let row = i32::try_from(index / TOOLS_PER_ROW).unwrap_or(0);
            imp.tools_grid.attach(&button, column, row, 1, 1);
            buttons.push((tool, button));
        }
        imp.tool_buttons.replace(buttons);
    }

    fn fill_layer_buttons(&self) {
        let imp = self.imp();
        let layers = [
            (
                LayerMove::Front,
                "go-top-symbolic",
                gettext("Bring to Front"),
            ),
            (
                LayerMove::Forward,
                "go-up-symbolic",
                gettext("Bring Forward"),
            ),
            (
                LayerMove::Backward,
                "go-down-symbolic",
                gettext("Send Backward"),
            ),
            (
                LayerMove::Back,
                "go-bottom-symbolic",
                gettext("Send to Back"),
            ),
        ];
        let mut buttons = Vec::new();
        for (movement, icon, label) in layers {
            let button = gtk::Button::from_icon_name(icon);
            button.add_css_class("flat");
            button.set_focus_on_click(false);
            button.set_tooltip_text(Some(&label));
            button.update_property(&[gtk::accessible::Property::Label(&label)]);
            button.set_sensitive(false);
            button.connect_clicked(glib::clone!(
                #[weak(rename_to = editor)]
                self,
                move |_| {
                    editor.move_layer(movement);
                }
            ));
            imp.layer_buttons.append(&button);
            buttons.push((movement, button));
        }
        imp.layer_move_buttons.replace(buttons);
        let mut edit_buttons = Vec::new();
        for (icon, label, duplicate) in [
            ("edit-copy-symbolic", gettext("Duplicate"), true),
            ("user-trash-symbolic", gettext("Delete"), false),
        ] {
            let button = gtk::Button::from_icon_name(icon);
            button.add_css_class("flat");
            button.set_focus_on_click(false);
            button.set_tooltip_text(Some(&label));
            button.update_property(&[gtk::accessible::Property::Label(&label)]);
            button.set_sensitive(false);
            button.connect_clicked(glib::clone!(
                #[weak(rename_to = editor)]
                self,
                move |_| {
                    let chosen = editor.imp().drawing.borrow().session.selection();
                    match chosen.as_slice() {
                        [] => {}
                        [id] => editor.layer_action(if duplicate {
                            LayerAction::Duplicate(*id)
                        } else {
                            LayerAction::Delete(*id)
                        }),
                        _ if duplicate => {
                            editor.duplicate_selection();
                        }
                        _ => {
                            editor.delete_selection();
                        }
                    }
                }
            ));
            imp.layer_buttons.append(&button);
            edit_buttons.push(button);
        }
        imp.layer_edit_buttons.replace(edit_buttons);
    }

    fn setup_layers(&self) {
        let imp = self.imp();
        let editor = self.downgrade();
        let dispatch: layers_panel::Dispatch = Rc::new(move |action| {
            if let Some(editor) = editor.upgrade() {
                editor.layer_action(action);
            }
        });
        imp.layers.replace(Some(LayersPanel::new(
            imp.layers_list.get(),
            imp.layers_scroller.get(),
            dispatch,
        )));
        self.install_layer_actions();
        let menu = gtk::GestureClick::new();
        menu.set_button(gdk::BUTTON_SECONDARY);
        menu.connect_pressed(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_, _, x, y| editor.show_canvas_menu(x, y)
        ));
        imp.zoom_view.add_controller(menu);
        let popover = imp
            .canvas_menu
            .get_or_init(|| gtk::PopoverMenu::builder().build());
        popover.set_parent(&*imp.canvas_overlay);
        imp.canvas_overlay.connect_destroy(glib::clone!(
            #[weak]
            popover,
            move |_| popover.unparent()
        ));
    }

    fn install_layer_actions(&self) {
        let group = gio::SimpleActionGroup::new();
        let table: [(&str, LayerMaker); 12] = [
            ("select", LayerAction::Select),
            ("rename", |id| LayerAction::Rename(id, None)),
            ("duplicate", LayerAction::Duplicate),
            ("delete", LayerAction::Delete),
            ("front", |id| LayerAction::Move(id, LayerMove::Front)),
            ("forward", |id| LayerAction::Move(id, LayerMove::Forward)),
            ("backward", |id| LayerAction::Move(id, LayerMove::Backward)),
            ("back", |id| LayerAction::Move(id, LayerMove::Back)),
            ("hide", |id| LayerAction::SetHidden(id, true)),
            ("show", |id| LayerAction::SetHidden(id, false)),
            ("lock", |id| LayerAction::SetLocked(id, true)),
            ("unlock", |id| LayerAction::SetLocked(id, false)),
        ];
        for (name, make) in table {
            let action = gio::SimpleAction::new(name, Some(&u32::static_variant_type()));
            action.connect_activate(glib::clone!(
                #[weak(rename_to = editor)]
                self,
                move |_, parameter| {
                    let Some(id) = parameter.and_then(glib::Variant::get::<u32>) else {
                        return;
                    };
                    if name == "rename" {
                        editor.start_renaming(id);
                    } else {
                        editor.layer_action(make(id));
                    }
                }
            ));
            group.add_action(&action);
        }
        self.insert_action_group("layer", Some(&group));
    }

    fn start_renaming(&self, id: u32) {
        if let Some(layers) = self.imp().layers.borrow().clone() {
            layers.start_renaming(id);
        }
    }

    fn layer_action(&self, action: LayerAction) {
        self.commit_text();
        let imp = self.imp();
        match action {
            LayerAction::Select(id) => {
                if imp.active_tool.get() != EditorTool::Select {
                    self.choose_tool(EditorTool::Select);
                }
                imp.drawing.borrow_mut().session.select(Some(id));
            }
            LayerAction::Gather(id) => {
                if imp.active_tool.get() != EditorTool::Select {
                    self.choose_tool(EditorTool::Select);
                }
                imp.drawing.borrow_mut().session.toggle_in_selection(id);
            }
            LayerAction::Rename(id, name) => {
                imp.drawing.borrow_mut().session.rename(id, name);
            }
            LayerAction::Duplicate(id) => {
                if imp.active_tool.get() == EditorTool::Backdrop {
                    self.choose_tool(EditorTool::Select);
                }
                imp.drawing
                    .borrow_mut()
                    .session
                    .duplicate_object(id, DUPLICATE_OFFSET);
            }
            LayerAction::Delete(id) => {
                imp.drawing.borrow_mut().session.remove_object(id);
            }
            LayerAction::Move(id, movement) => {
                imp.drawing.borrow_mut().session.move_object(id, movement);
            }
            LayerAction::SetHidden(id, hidden) => {
                imp.drawing.borrow_mut().session.set_hidden(id, hidden);
            }
            LayerAction::SetLocked(id, locked) => {
                imp.drawing.borrow_mut().session.set_locked(id, locked);
            }
            LayerAction::Drop { id, target, above } => {
                imp.drawing
                    .borrow_mut()
                    .session
                    .reorder_next_to(id, target, above);
            }
            LayerAction::OpenCrop => self.choose_tool(EditorTool::Crop),
            LayerAction::OpenBackdrop => self.choose_tool(EditorTool::Backdrop),
            LayerAction::SetBackdropHidden(hidden) => self.hide_backdrop(hidden),
        }
        self.after_edit();
    }

    fn layers_view(&self) -> LayersView {
        let imp = self.imp();
        let drawing = imp.drawing.borrow();
        let rows = layer_entries(drawing.session.document())
            .iter()
            .map(|entry| {
                let tool = EditorTool::from_kind(&entry.kind);
                let kind_label = tool.map_or_else(|| entry.kind.clone(), EditorTool::object_label);
                LayerRow {
                    id: entry.id,
                    icon: tool.map_or("image-missing-symbolic", EditorTool::icon_name),
                    label: layers_model::row_label(entry, &kind_label, |tool, text| {
                        gettext("{tool}: {text}")
                            .replace("{tool}", tool)
                            .replace("{text}", text)
                    }),
                    hidden: entry.hidden,
                    locked: entry.locked,
                }
            })
            .collect();
        let (width, height) = imp.image_size.get();
        let crop = drawing.session.crop().map_or_else(
            || gettext("Not cropped"),
            |crop| format!("{} × {}", crop.width, crop.height),
        );
        LayersView {
            rows,
            selected: drawing.session.selected(),
            gathered: drawing.session.selection(),
            image: format!("{width} × {height}"),
            crop,
            backdrop: self.backdrop_state(),
            backdrop_is_open: self.imp().active_tool.get() == EditorTool::Backdrop,
        }
    }

    fn describe_the_canvas(&self, counted: &str) {
        let view = self.layers_view();
        let selected = if view.gathered.len() > 1 {
            Some(selected_together(view.gathered.len()))
        } else {
            view.rows
                .iter()
                .find(|row| Some(row.id) == view.selected)
                .map(|row| gettext("Selected: {name}").replace("{name}", &row.label))
        };
        let description = selected.map_or_else(
            || counted.to_owned(),
            |selected| format!("{selected}. {counted}"),
        );
        let imp = self.imp();
        if *imp.canvas_description.borrow() != description {
            imp.zoom_view
                .update_property(&[gtk::accessible::Property::Description(&description)]);
            imp.canvas_description.replace(description);
        }
    }

    fn name_the_canvas(&self) {
        let imp = self.imp();
        imp.zoom_view.set_accessible_role(gtk::AccessibleRole::Img);
        imp.zoom_view
            .update_property(&[gtk::accessible::Property::Label(&gettext(
                "Image to Annotate",
            ))]);
        imp.text_view
            .update_property(&[gtk::accessible::Property::Label(&gettext("Text"))]);
    }

    fn sync_layers(&self) {
        let layers = self.imp().layers.borrow().clone();
        if let Some(layers) = layers {
            layers.show(self.layers_view());
        }
    }

    fn aim_the_menu_at(&self, id: u32) {
        let gathered = self.imp().drawing.borrow().session.selection();
        if !gathered.contains(&id) {
            self.layer_action(LayerAction::Select(id));
        }
    }

    fn show_canvas_menu(&self, x: f64, y: f64) {
        let imp = self.imp();
        if imp.text_edit.get().is_some() || self.is_cropping() {
            return;
        }
        let point = image_point(imp.zoom_view.view_to_image(x, y));
        let found = imp.drawing.borrow().session.objects_at(point, self.reach());
        let Some(top) = found.first().copied() else {
            return;
        };
        self.aim_the_menu_at(top);
        let view = self.layers_view();
        let choices = gio::Menu::new();
        for id in &found {
            let Some(row) = view.rows.iter().find(|row| row.id == *id) else {
                continue;
            };
            let item = gio::MenuItem::new(Some(&context_menu::shown_as_typed(&row.label)), None);
            item.set_action_and_target_value(Some("layer.select"), Some(&id.to_variant()));
            choices.append_item(&item);
        }
        let top_state = view
            .rows
            .iter()
            .find(|row| row.id == top)
            .map(LayerRow::state)
            .unwrap_or_default();
        let top_state = layers_panel::RowState {
            grouped: view.gathered.len() > 1,
            ..top_state
        };
        let menu = layers_panel::menu_for(top, top_state, MenuPlace::Image);
        if found.len() > 1 {
            menu.insert_section(0, Some(&gettext("Select")), &choices);
        }
        let Some(popover) = imp.canvas_menu.get() else {
            return;
        };
        popover.set_menu_model(Some(&menu));
        context_menu::open_beside(
            popover,
            rounded_margin(point_to_f32(x)),
            rounded_margin(point_to_f32(y)),
        );
    }

    fn setup_sections(&self) {
        let imp = self.imp();
        imp.tools_toggle.connect_toggled(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_| editor.show_tools()
        ));
        imp.sections_paned.connect_map(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_| editor.place_divider_later()
        ));
        imp.sections_paned.connect_max_position_notify(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_| editor.place_divider_later()
        ));
        let press = gtk::GestureClick::new();
        press.set_propagation_phase(gtk::PropagationPhase::Capture);
        press.connect_pressed(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_, _, _, _| editor.imp().divider_dragged.set(true)
        ));
        press.connect_released(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_, _, _, _| editor.finish_dragging_the_divider()
        ));
        press.connect_cancel(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_, _| editor.finish_dragging_the_divider()
        ));
        imp.sections_paned.add_controller(press);
        imp.sections_paned.connect_position_notify(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |paned| {
                let imp = editor.imp();
                if imp.divider_dragged.get() {
                    imp.chosen_position.set(Some(paned.position()));
                }
            }
        ));
    }

    fn place_divider_later(&self) {
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move || {
                let imp = editor.imp();
                if imp.chosen_position.get().is_none() || imp.divider_to_restore.get() {
                    editor.place_paned();
                }
                if imp.sections_paned.height() > 0 && imp.sections_paned.end_child().is_some() {
                    imp.divider_to_restore.set(false);
                }
            }
        ));
    }

    fn finish_dragging_the_divider(&self) {
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move || {
                editor.imp().divider_dragged.set(false);
                editor.keep_divider();
            }
        ));
    }

    fn place_paned(&self) {
        let imp = self.imp();
        let paned = imp.sections_paned.get();
        if paned.height() <= 0 {
            return;
        }
        let lowest = imp
            .properties_section
            .measure(gtk::Orientation::Vertical, -1)
            .0;
        let highest = (paned.height() - LAYERS_MINIMUM_HEIGHT).max(lowest);
        let usual = paned.height() * 11 / 20;
        let position = imp
            .chosen_position
            .get()
            .unwrap_or_else(|| usual.max(self.room_for_backdrop()));
        paned.set_position(position.clamp(lowest, highest));
    }

    fn show_tools(&self) {
        let imp = self.imp();
        let folded = self.compact() && !imp.tools_toggle.is_active();
        set_section_arrow(&imp.tools_arrow, !folded);
        imp.tools_grid.set_visible(!folded);
        imp.tools_hint.set_visible(folded);
    }

    fn place_sections(&self, compact: bool) {
        let imp = self.imp();
        let scroller = imp.properties_scroller.get();
        let layers = imp.layers_section.get();
        let in_stack = scroller.parent().is_some_and(|parent| {
            parent.is::<adw::ViewStack>()
                || parent.parent().is_some_and(|p| p.is::<adw::ViewStack>())
        });
        imp.layer_buttons.set_halign(if compact {
            gtk::Align::End
        } else {
            gtk::Align::Fill
        });
        if compact == in_stack {
            return;
        }
        if compact {
            imp.properties_section.remove(&scroller);
            imp.sections_paned.set_end_child(gtk::Widget::NONE);
            scroller.set_visible(true);
            scroller.set_min_content_height(COMPACT_SECTION_HEIGHT);
            imp.layers_scroller
                .set_min_content_height(COMPACT_SECTION_HEIGHT);
            imp.layers_scroller.set_visible(true);
            imp.layer_buttons.set_visible(true);
            imp.sections_stack
                .add_titled(&scroller, Some("properties"), &gettext("Properties"));
            imp.sections_stack
                .add_titled(&layers, Some("layers"), &gettext("Layers"));
        } else {
            imp.sections_stack.remove(&scroller);
            imp.sections_stack.remove(&layers);
            imp.properties_section.append(&scroller);
            imp.sections_paned.set_end_child(Some(&layers));
            scroller.set_min_content_height(60);
            imp.layers_scroller.set_min_content_height(90);
            self.place_paned();
            glib::idle_add_local_once(glib::clone!(
                #[weak(rename_to = editor)]
                self,
                move || editor.place_paned()
            ));
        }
    }

    fn arrange_tools(&self, compact: bool) {
        let imp = self.imp();
        let columns = if compact {
            COMPACT_TOOLS_PER_ROW
        } else {
            TOOLS_PER_ROW
        };
        for (index, (_, button)) in imp.tool_buttons.borrow().iter().enumerate() {
            imp.tools_grid.remove(button);
            let column = i32::try_from(index % columns).unwrap_or(0);
            let row = i32::try_from(index / columns).unwrap_or(0);
            imp.tools_grid.attach(button, column, row, 1, 1);
            if let Some(label) = button.child().and_then(|content| content.last_child()) {
                label.set_visible(compact);
            }
        }
    }

    fn move_layer(&self, movement: LayerMove) -> bool {
        self.commit_text();
        let moved = self
            .imp()
            .drawing
            .borrow_mut()
            .session
            .move_selected(movement);
        if moved {
            self.after_edit();
        }
        moved
    }

    fn place_panel(&self) {
        let imp = self.imp();
        self.sync_sidebar();
        let panel = imp.panel.get();
        let compact = self.compact();
        self.place_sections(compact);
        self.show_tools();
        self.arrange_tools(compact);
        if compact {
            imp.panel_view.set_content(gtk::Widget::NONE);
            imp.sheet_bin.set_child(Some(&panel));
        } else {
            imp.sheet_bin.set_child(gtk::Widget::NONE);
            imp.panel_view.set_content(Some(&panel));
            imp.bottom_sheet.set_open(false);
        }
        self.place_output_buttons();
        self.keep_canvas_above_the_sheet();
    }

    fn sync_sidebar(&self) {
        let imp = self.imp();
        let compact = self.compact();
        let hidden = self.sidebar_hidden();
        imp.split_view.set_show_sidebar(!compact && !hidden);
        imp.left_header
            .set_show_end_title_buttons(compact || hidden);
        if imp.sidebar_toggle.is_active() == hidden {
            imp.sidebar_toggle.set_active(!hidden);
        }
        imp.sidebar_toggle.set_tooltip_text(Some(&if hidden {
            gettext("Show the Sidebar (F9)")
        } else {
            gettext("Hide the Sidebar (F9)")
        }));
    }

    fn toggle_sidebar(&self) -> bool {
        if self.compact() {
            return false;
        }
        self.set_sidebar_hidden(!self.sidebar_hidden());
        true
    }

    fn place_output_buttons(&self) {
        let imp = self.imp();
        let save = imp.save_button.get();
        let output = imp.output_button.get();
        let capture = imp.capture_button.get();
        let in_left_header = self.compact() || self.sidebar_hidden();
        if imp.output_in_left_header.replace(in_left_header) == in_left_header {
            return;
        }
        let (from, to) = if in_left_header {
            (&*imp.right_header, &*imp.left_header)
        } else {
            (&*imp.left_header, &*imp.right_header)
        };
        from.remove(&save);
        from.remove(&output);
        from.remove(&capture);
        to.pack_end(&save);
        to.pack_end(&output);
        to.pack_end(&capture);
    }

    fn current_tool(&self) -> Tool {
        let tool = self.imp().active_tool.get();
        match (tool, tool.definition()) {
            (EditorTool::Select, _) => Tool::Select,
            (EditorTool::Text, _) => Tool::Place,
            (_, Some(definition)) => Tool::Draw(definition),
            _ => Tool::Unsupported,
        }
    }

    fn reach(&self) -> f32 {
        let zoom = self.imp().zoom_view.zoom().max(0.01);
        point_to_f32(f64::from(HANDLE_REACH_PIXELS) / zoom)
    }

    fn connect_drawing(&self) {
        let imp = self.imp();
        imp.zoom_view.connect_overlay(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |snapshot, shown, whole, zoom| editor.draw_overlay(snapshot, shown, whole, zoom)
        ));
        imp.zoom_view.connect_pointer(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            #[upgrade_or]
            false,
            move |event| editor.handle_pointer(event)
        ));
    }

    fn draw_overlay(
        &self,
        snapshot: &gtk::Snapshot,
        shown: &gsk::RoundedRect,
        whole: &graphene::Rect,
        zoom: f64,
    ) {
        let imp = self.imp();
        imp.pixel_cache.start_a_frame();
        let drawing = imp.drawing.borrow();
        let scale = point_to_f32(zoom);
        let editing = imp.text_edit.get();
        if editing.is_some() {
            self.follow_text_origin([whole.x(), whole.y(), scale]);
        }
        let context = self.pango_context();
        let texture = imp.zoom_view.texture();
        let renderer = self.native().and_then(|native| native.renderer());
        let companions = imp.companions.borrow();
        let backdrop = texture
            .as_ref()
            .zip(renderer.as_ref())
            .map(|(texture, renderer)| annotation_render::Backdrop {
                texture,
                renderer,
                cache: &imp.pixel_cache,
                companions: &companions,
            });
        let flat = drawing
            .crop_editor
            .is_some()
            .then(|| drawing.session.document_while_cropping())
            .flatten();
        let page = annotation_render::Page {
            document: flat.as_ref().unwrap_or(drawing.session.document()),
            context: &context,
            backdrop: backdrop.as_ref(),
            skipped: editing.and_then(|edit| edit.id),
            being_drawn: drawing.interaction.pending(),
        };
        self.draw_page(snapshot, &page, shown, whole, scale);
        annotation_render::append_guides(
            snapshot,
            drawing.interaction.guides(),
            whole,
            scale,
            drawing
                .session
                .canvas()
                .unwrap_or_else(|| visible_area(imp.image_size.get(), drawing.session.crop())),
        );
        if let Some(crop) = &drawing.crop_editor {
            annotation_render::append_crop(snapshot, crop, whole, scale);
        } else if drawing.interaction.pending().is_none()
            && editing.is_none()
            && drawing
                .session
                .selected_state()
                .is_some_and(|state| !state.hidden)
        {
            let editable = drawing
                .session
                .selected_state()
                .is_some_and(|state| !state.locked);
            let with_handles = editable
                && !drawing.session.is_a_group()
                && drawing.interaction.acts_as_select(self.current_tool());
            let turning = drawing
                .interaction
                .turning(annotation_render::HANDLE_REACH_PIXELS / scale);
            for shape in drawing.session.selected_shapes() {
                annotation_render::append_selection(
                    snapshot,
                    shape,
                    whole,
                    scale,
                    &context,
                    with_handles,
                    turning.as_ref(),
                );
            }
        }
    }

    fn draw_page(
        &self,
        snapshot: &gtk::Snapshot,
        page: &annotation_render::Page,
        shown: &gsk::RoundedRect,
        whole: &graphene::Rect,
        scale: f32,
    ) {
        let imp = self.imp();
        let enter = |snapshot: &gtk::Snapshot| {
            snapshot.translate(&graphene::Point::new(whole.x(), whole.y()));
            snapshot.scale(scale, scale);
        };
        let is_dressed =
            imp.zoom_view.framing().is_some() && page.document.shown_dressing().is_some();
        if !is_dressed {
            snapshot.save();
            push_outline(snapshot, shown);
            enter(snapshot);
            page.append(snapshot);
            snapshot.pop();
            snapshot.restore();
            return;
        }
        let area = visible_area(imp.image_size.get(), page.document.crop);
        let capture = graphene::Rect::new(area.x, area.y, area.width, area.height);
        let (Some(dressed), Some(backdrop)) = (self.dressed(page.document), page.backdrop) else {
            return;
        };
        let behind = annotation_export::what_lies_behind(&dressed, capture, backdrop.renderer);
        let edge = annotation_render::Edge {
            shown,
            on_the_image: seen_on_the_image(shown, whole, scale),
            leaning: annotation_export::leaning_of(&dressed.frame, &capture),
            picture: imp.image_size.get(),
            enter: &enter,
            scale,
            behind: &behind,
        };
        snapshot.save();
        imp.zoom_view.push_canvas(snapshot);
        page.append_around(snapshot, &edge, |_| {});
        snapshot.pop();
        snapshot.restore();
    }

    fn start_picking(&self, id: &'static str) {
        self.commit_text();
        let imp = self.imp();
        imp.picking_color.set(Some(id));
        imp.zoom_view.set_cursor_override(Some("crosshair"));
    }

    async fn choose_a_free_color(&self, id: &'static str) {
        self.stop_picking();
        let target = self.painted_target();
        let Some(definition) = target.0.and_then(definition_of_the_panel) else {
            return;
        };
        let current = self
            .target_options(definition)
            .get(id)
            .and_then(value_to_color)
            .map(|color| Rgb::new(color.r, color.g, color.b));
        let parent = self.root().and_downcast::<gtk::Window>();
        let chosen = ask_for_a_color(parent, current).await;
        if let Some(color) = chosen
            && self.painted_target() == target
        {
            let color = Color {
                r: color.red,
                g: color.green,
                b: color.blue,
                a: u8::MAX,
            };
            self.apply_option(id, &editor_options::color_value(color));
            self.update_panel();
        }
    }

    fn shown_step_number(&self, options: &Options) -> u32 {
        let drawing = self.imp().drawing.borrow();
        let document = drawing.session.document();
        let selected = drawing.session.selected();
        selected
            .and_then(|id| document.ordinal(id))
            .unwrap_or_else(|| {
                let next = Shape::new(
                    STEP.kind,
                    Geometry::Anchor(Point { x: 0.0, y: 0.0 }),
                    options.clone(),
                );
                document.ordinal_of_a_new(&next)
            })
    }

    fn step_number_to_keep(&self, value: &Value) -> Value {
        let drawing = self.imp().drawing.borrow();
        let usual = drawing
            .session
            .document()
            .ordinal_without_a_choice(drawing.session.selected(), STEP.kind);
        if value.as_f64() == Some(f64::from(usual)) {
            STEP_NUMBER.default_value()
        } else {
            value.clone()
        }
    }

    fn painted_target(&self) -> (Option<&'static str>, Vec<u32>, u64) {
        let imp = self.imp();
        let selected = imp.drawing.borrow().session.selection();
        (imp.panel_kind.get(), selected, imp.draft_generation.get())
    }

    fn stop_picking(&self) {
        let imp = self.imp();
        imp.picking_color.set(None);
        imp.zoom_view.set_cursor_override(None);
    }

    fn color_at(&self, at: Point) -> Option<Color> {
        let dressed = {
            let drawing = self.imp().drawing.borrow();
            let document = drawing.session.document();
            let area = visible_area(self.imp().image_size.get(), document.crop);
            self.dressed(document).map(|dressed| (dressed, area))
        };
        self.with_backdrop(|backdrop| match &dressed {
            Some((dressed, area)) => {
                let capture = graphene::Rect::new(area.x, area.y, area.width, area.height);
                annotation_export::color_under(
                    backdrop,
                    dressed,
                    capture,
                    graphene::Point::new(at.x, at.y),
                )
            }
            None => color_sampler::pixel_color(backdrop.renderer, backdrop.texture, at.x, at.y),
        })
        .flatten()
    }

    fn handle_picking_pointer(&self, event: PointerEvent) -> bool {
        let imp = self.imp();
        match event {
            PointerEvent::Press(point) => {
                imp.picking_pressed.set(true);
                if let Some(id) = imp.picking_color.take() {
                    imp.zoom_view.set_cursor_override(None);
                    if let Some(color) = self.color_at(image_point(point)) {
                        self.apply_option(id, &editor_options::color_value(color));
                        self.update_panel();
                    }
                }
                true
            }
            PointerEvent::Release(_) | PointerEvent::Cancel => {
                imp.picking_pressed.set(false);
                true
            }
            PointerEvent::Drag(_) | PointerEvent::DoublePress(_) => true,
            PointerEvent::Hover(_) => {
                imp.zoom_view.set_cursor_override(Some("crosshair"));
                false
            }
        }
    }

    fn handle_pointer(&self, event: PointerEvent) -> bool {
        let imp = self.imp();
        if imp.picking_color.get().is_some() || imp.picking_pressed.get() {
            return self.handle_picking_pointer(event);
        }
        let claimed = match imp.active_tool.get() {
            EditorTool::Crop => self.handle_crop_pointer(event),
            EditorTool::Text => self.handle_text_pointer(event),
            EditorTool::Backdrop => self.handle_backdrop_pointer(event),
            _ => self.handle_object_pointer(event),
        };
        if matches!(event, PointerEvent::Release(_) | PointerEvent::Cancel) {
            self.give_the_canvas_its_room_back();
        }
        claimed
    }

    fn handle_object_pointer(&self, event: PointerEvent) -> bool {
        let imp = self.imp();
        let tool = self.current_tool();
        let reach = self.reach();
        if matches!(event, PointerEvent::Press(_)) {
            self.commit_text();
        }
        self.sync_pointer_modifiers();
        if matches!(event, PointerEvent::Press(_)) && imp.text_edit.get().is_none() {
            imp.zoom_view.grab_focus();
        }
        let mut created = false;
        let claimed = {
            let mut guard = imp.drawing.borrow_mut();
            let drawing = &mut *guard;
            match event {
                PointerEvent::Press(point) => {
                    self.press_objects(drawing, tool, image_point(point), reach)
                }
                PointerEvent::Drag(point) => {
                    drawing
                        .interaction
                        .drag(&mut drawing.session, image_point(point));
                    true
                }
                PointerEvent::Release(point) => {
                    created = drawing
                        .interaction
                        .release(&mut drawing.session, image_point(point))
                        .is_some();
                    true
                }
                PointerEvent::Cancel => {
                    imp.pending_text_edit.set(None);
                    drawing.interaction.cancel(&mut drawing.session);
                    true
                }
                PointerEvent::DoublePress(point) => {
                    let straightened = drawing.interaction.straighten(
                        &mut drawing.session,
                        tool,
                        image_point(point),
                        reach,
                    );
                    if !straightened && drawing.interaction.acts_as_select(tool) {
                        imp.pending_text_edit
                            .set(drawing.session.text_at(image_point(point), reach));
                    }
                    straightened
                }
                PointerEvent::Hover(point) => {
                    let kind = drawing.interaction.cursor(
                        &drawing.session,
                        tool,
                        image_point(point),
                        reach,
                    );
                    drop(guard);
                    let name = if tool == Tool::Place && kind == CursorKind::Crosshair {
                        Some("text")
                    } else {
                        cursor_name(kind)
                    };
                    imp.zoom_view.set_cursor_override(name);
                    return false;
                }
            }
        };
        match event {
            PointerEvent::Drag(_) => imp.zoom_view.queue_draw(),
            _ => self.after_edit(),
        }
        if matches!(event, PointerEvent::Release(_))
            && let Some(id) = imp.pending_text_edit.take()
        {
            self.edit_text(id);
        }
        if created {
            self.finish_creation();
            self.edit_new_bubble();
        }
        claimed
    }

    fn finish_creation(&self) {
        let imp = self.imp();
        if imp.active_tool.get() == EditorTool::Steps {
            imp.tool_memory.borrow_mut().use_the_chosen_number(&STEP);
        }
        let next = tool_flow::tool_after_creation(imp.active_tool.get(), imp.persistent_tool.get());
        if next != imp.active_tool.get() {
            self.choose_tool(next);
        }
    }

    fn choose_tool(&self, tool: EditorTool) {
        if tool == EditorTool::Backdrop && self.imp().active_tool.get() == tool {
            self.open_backdrop();
        }
        let buttons = self.imp().tool_buttons.borrow().clone();
        if let Some((_, button)) = buttons.iter().find(|(candidate, _)| *candidate == tool) {
            button.set_active(true);
        }
    }

    fn toggle_persistent(&self, tool: EditorTool) {
        let imp = self.imp();
        if !tool.creates() {
            return;
        }
        if imp.active_tool.get() != tool {
            self.choose_tool(tool);
        }
        imp.persistent_tool.set(tool_flow::persistence_after_toggle(
            imp.persistent_tool.get(),
            tool,
        ));
        self.show_persistence();
    }

    fn show_persistence(&self) {
        let imp = self.imp();
        let persistent = imp.persistent_tool.get();
        for (tool, button) in imp.tool_buttons.borrow().iter() {
            let stays = persistent == Some(*tool);
            button.set_tooltip_text(Some(&tool_tooltip(*tool, stays)));
            if stays {
                button.add_css_class("suggested-action");
            } else {
                button.remove_css_class("suggested-action");
            }
        }
        self.show_active_tool();
    }

    fn sync_pointer_modifiers(&self) {
        let imp = self.imp();
        let mut drawing = imp.drawing.borrow_mut();
        drawing
            .interaction
            .set_constrained(imp.zoom_view.shift_held());
        drawing
            .interaction
            .set_temporary_select(imp.zoom_view.ctrl_held());
        let tolerance = point_to_f32(SNAP_PIXELS / imp.zoom_view.zoom().max(0.01));
        let snapping = if imp.zoom_view.alt_held() {
            None
        } else {
            drawing.session.snapping(tolerance)
        };
        drawing.interaction.set_snapping(snapping);
    }

    fn handle_text_pointer(&self, event: PointerEvent) -> bool {
        let imp = self.imp();
        match event {
            PointerEvent::Press(point) => {
                if !self.handle_object_pointer(event)
                    && !imp.zoom_view.ctrl_held()
                    && imp.active_tool.get() == EditorTool::Text
                {
                    imp.drawing.borrow_mut().session.select(None);
                    self.begin_text_edit(None, image_point(point));
                }
                true
            }
            PointerEvent::Hover(_) => self.handle_object_pointer(event),
            _ => {
                if imp.drawing.borrow().interaction.is_active() {
                    return self.handle_object_pointer(event);
                }
                true
            }
        }
    }

    fn edit_text(&self, id: u32) {
        if self.imp().drawing.borrow().session.refusal(id).is_some() {
            self.notice(&gettext("This text is locked"));
            return;
        }
        let anchor = {
            let drawing = self.imp().drawing.borrow();
            drawing
                .session
                .shape_of(id)
                .and_then(|shape| match shape.geometry {
                    Geometry::Anchor(at) => Some(at),
                    Geometry::Box(_) => bubble_text_box(shape).map(|frame| Point {
                        x: frame.x,
                        y: frame.y,
                    }),
                    _ => None,
                })
        };
        if let Some(anchor) = anchor {
            self.begin_text_edit(Some(id), anchor);
        }
    }

    fn begin_text_edit(&self, id: Option<u32>, anchor: Point) {
        let imp = self.imp();
        self.commit_text();
        let content = {
            let mut drawing = imp.drawing.borrow_mut();
            drawing.session.select(id);
            id.and_then(|id| drawing.session.shape_of(id))
                .map(|shape| shape.text("content").to_owned())
                .unwrap_or_default()
        };
        let in_bubble = self.is_bubble(id);
        imp.text_view.set_wrap_mode(if in_bubble {
            gtk::WrapMode::WordChar
        } else {
            gtk::WrapMode::None
        });
        imp.text_view.set_justification(if in_bubble {
            gtk::Justification::Center
        } else {
            gtk::Justification::Left
        });
        let buffer = imp.text_view.buffer();
        buffer.set_text(&content);
        imp.text_edit.set(Some(TextEdit { id, anchor }));
        imp.text_view_origin.set([0; 3]);
        imp.text_view.set_visible(true);
        self.sync_text_view();
        imp.text_view.grab_focus();
        buffer.select_range(&buffer.start_iter(), &buffer.end_iter());
        self.after_edit();
    }

    fn is_bubble(&self, id: Option<u32>) -> bool {
        id.is_some_and(|id| {
            self.imp()
                .drawing
                .borrow()
                .session
                .shape_of(id)
                .is_some_and(|shape| shape.kind == "bubble")
        })
    }

    fn edit_new_bubble(&self) {
        let id = {
            let drawing = self.imp().drawing.borrow();
            drawing.session.selected().filter(|id| {
                drawing
                    .session
                    .shape_of(*id)
                    .is_some_and(|shape| shape.kind == "bubble")
            })
        };
        if let Some(id) = id {
            self.edit_text(id);
        }
    }

    fn typed_text(&self) -> String {
        let buffer = self.imp().text_view.buffer();
        buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), false)
            .to_string()
    }

    fn commit_text(&self) {
        let imp = self.imp();
        let Some(edit) = imp.text_edit.take() else {
            return;
        };
        let text = self.typed_text();
        imp.text_view.set_visible(false);
        let in_bubble = self.is_bubble(edit.id);
        let mut created = false;
        {
            let mut guard = imp.drawing.borrow_mut();
            let drawing = &mut *guard;
            let empty = text.trim().is_empty();
            match edit.id {
                Some(id) => {
                    drawing.session.select(Some(id));
                    if empty && !in_bubble {
                        drawing.session.remove_selected();
                    } else if drawing
                        .session
                        .shape_of(id)
                        .is_some_and(|shape| shape.text("content") != text)
                    {
                        drawing
                            .session
                            .set_option_on_selected("content", Value::from(text));
                    }
                }
                None if !empty => {
                    if let Some(definition) = pigoune_core::annotations::definition("text") {
                        let options = imp.tool_memory.borrow().options(definition);
                        let shape = Shape::new("text", Geometry::Anchor(edit.anchor), options)
                            .with_option("content", Value::from(text));
                        let id = drawing.session.add(shape);
                        drawing.session.select(Some(id));
                        created = true;
                    }
                }
                None => {}
            }
        }
        self.after_edit();
        if created && imp.active_tool.get() == EditorTool::Text {
            self.finish_creation();
        }
    }

    fn cancel_text(&self) {
        let imp = self.imp();
        if imp.text_edit.take().is_some() {
            imp.text_view.set_visible(false);
            self.after_edit();
        }
    }

    fn edited_shape(&self) -> Option<Shape> {
        let imp = self.imp();
        let edit = imp.text_edit.get()?;
        let mut guard = imp.drawing.borrow_mut();
        let drawing = &mut *guard;
        if let Some(id) = edit.id {
            return drawing.session.shape_of(id).cloned();
        }
        let definition = pigoune_core::annotations::definition("text")?;
        Some(Shape::new(
            "text",
            Geometry::Anchor(edit.anchor),
            imp.tool_memory.borrow().options(definition),
        ))
    }

    fn follow_text_origin(&self, origin: [f32; 3]) {
        let imp = self.imp();
        let bits = origin.map(f32::to_bits);
        if imp.text_view_origin.get() == bits {
            return;
        }
        imp.text_view_origin.set(bits);
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move || editor.sync_text_view()
        ));
    }

    fn sync_text_view(&self) {
        let imp = self.imp();
        let (Some(edit), Some(shape)) = (imp.text_edit.get(), self.edited_shape()) else {
            return;
        };
        let [left, top, zoom] = imp.text_view_origin.get().map(f32::from_bits);
        if shape.kind == "bubble" {
            self.sync_bubble_text_view(&shape, [left, top, zoom]);
            return;
        }
        let x = left + edit.anchor.x * zoom - TEXT_VIEW_OFFSET.0;
        let y = top + edit.anchor.y * zoom - TEXT_VIEW_OFFSET.1;
        imp.text_view.set_margin_start(rounded_margin(x));
        imp.text_view.set_margin_top(rounded_margin(y));
        imp.text_provider
            .load_from_string(&annotation_render::text_view_css(&shape, zoom));
        let typed = shape.with_option("content", Value::from(self.typed_text()));
        let (width, height) = annotation_render::measure_text(&self.pango_context(), &typed);
        imp.text_view.set_width_request(rounded_margin(
            width * zoom + 2.0 * TEXT_VIEW_OFFSET.0 + 4.0,
        ));
        imp.text_view
            .set_height_request(rounded_margin(height * zoom + 2.0 * TEXT_VIEW_OFFSET.1));
    }

    fn sync_bubble_text_view(&self, shape: &Shape, [left, top, zoom]: [f32; 3]) {
        let imp = self.imp();
        let Some(frame) = bubble_text_box(shape) else {
            return;
        };
        imp.text_provider
            .load_from_string(&annotation_render::text_view_css(shape, zoom));
        let height =
            annotation_render::bubble_text_height(&self.pango_context(), shape, &self.typed_text());
        let x = left + frame.x * zoom - TEXT_VIEW_OFFSET.0;
        let y = top + (frame.y + (frame.height - height) / 2.0) * zoom - TEXT_VIEW_OFFSET.1;
        imp.text_view.set_margin_start(rounded_margin(x));
        imp.text_view.set_margin_top(rounded_margin(y));
        imp.text_view.set_width_request(rounded_margin(
            frame.width * zoom + 2.0 * TEXT_VIEW_OFFSET.0,
        ));
        imp.text_view
            .set_height_request(rounded_margin(height * zoom + 2.0 * TEXT_VIEW_OFFSET.1));
    }

    fn edit_selected_text(&self) -> bool {
        let id = {
            let drawing = self.imp().drawing.borrow();
            let chosen = drawing.session.selected();
            chosen
                .filter(|_| !drawing.session.is_a_group())
                .filter(|id| {
                    drawing
                        .session
                        .shape_of(*id)
                        .is_some_and(|s| matches!(s.kind.as_str(), "text" | "bubble"))
                })
        };
        id.is_some_and(|id| {
            self.edit_text(id);
            true
        })
    }

    fn handle_crop_pointer(&self, event: PointerEvent) -> bool {
        let imp = self.imp();
        let reach = self.reach();
        let claimed = {
            let mut drawing = imp.drawing.borrow_mut();
            let Some(crop) = drawing.crop_editor.as_mut() else {
                return false;
            };
            match event {
                PointerEvent::Press(point) => crop.press(image_point(point), reach),
                PointerEvent::DoublePress(_) => true,
                PointerEvent::Cancel => {
                    crop.cancel_gesture();
                    true
                }
                PointerEvent::Drag(point) => {
                    crop.drag(image_point(point));
                    true
                }
                PointerEvent::Release(point) => {
                    crop.release(image_point(point));
                    true
                }
                PointerEvent::Hover(point) => {
                    let kind = crop.cursor(image_point(point), reach);
                    drop(drawing);
                    imp.zoom_view.set_cursor_override(cursor_name(kind));
                    return false;
                }
            }
        };
        self.sync_crop_panel();
        imp.zoom_view.queue_draw();
        claimed
    }

    fn start_cropping(&self) {
        let imp = self.imp();
        let (width, height) = imp.image_size.get();
        {
            let mut drawing = imp.drawing.borrow_mut();
            drawing.session.select(None);
            let current = drawing.session.crop();
            drawing.crop_editor = Some(CropEditor::new(width, height, current));
        }
        imp.zoom_view.set_framing(None);
    }

    fn stop_cropping(&self) {
        let imp = self.imp();
        imp.drawing.borrow_mut().crop_editor = None;
        self.show_session_crop();
    }

    fn show_session_crop(&self) {
        self.imp().zoom_view.set_framing(self.framing());
    }

    fn sync_crop_panel(&self) {
        let imp = self.imp();
        let drawing = imp.drawing.borrow();
        let Some(crop) = &drawing.crop_editor else {
            return;
        };
        let (width, height) = crop.size();
        let text = gettext("{width} × {height} px")
            .replace("{width}", &width.to_string())
            .replace("{height}", &height.to_string());
        let index = CropRatio::ALL
            .iter()
            .position(|ratio| *ratio == crop.ratio())
            .and_then(|index| u32::try_from(index).ok())
            .unwrap_or(0);
        drop(drawing);
        imp.crop_size_row.set_subtitle(&text);
        imp.updating_controls.set(true);
        imp.crop_ratio_row.set_selected(index);
        imp.updating_controls.set(false);
    }

    fn reload_crop_editor(&self) {
        let imp = self.imp();
        let mut guard = imp.drawing.borrow_mut();
        let drawing = &mut *guard;
        let current = drawing.session.crop();
        if let Some(crop) = drawing.crop_editor.as_mut() {
            crop.load(current);
        }
    }

    fn finish_cropping(&self, apply: bool) {
        let imp = self.imp();
        {
            let mut guard = imp.drawing.borrow_mut();
            let drawing = &mut *guard;
            if let Some(crop) = drawing.crop_editor.as_mut() {
                if apply {
                    drawing.session.set_crop(crop.crop());
                } else {
                    crop.discard();
                }
            }
        }
        self.select_tool(EditorTool::Select);
        self.after_edit();
    }

    fn commit_what_is_typed(&self) {
        let focus = self
            .root()
            .and_then(|root| root.focus())
            .filter(|focus| focus.is_ancestor(self));
        let around = |kind| focus.as_ref().and_then(|focus| focus.ancestor(kind));
        if let Some(row) = around(adw::SpinRow::static_type()).and_downcast::<adw::SpinRow>() {
            row.update();
        }
        if let Some(label) =
            around(gtk::EditableLabel::static_type()).and_downcast::<gtk::EditableLabel>()
        {
            label.stop_editing(true);
        }
        self.commit_text();
    }

    fn commit_what_is_shown(&self) {
        self.commit_what_is_typed();
        if self.is_cropping() {
            self.finish_cropping(true);
        }
    }

    fn has_a_pending_crop(&self) -> bool {
        let drawing = self.imp().drawing.borrow();
        drawing
            .crop_editor
            .as_ref()
            .is_some_and(|crop| crop.crop() != drawing.session.crop())
    }

    fn select_tool(&self, tool: EditorTool) {
        let imp = self.imp();
        if let Some((_, button)) = imp
            .tool_buttons
            .borrow()
            .iter()
            .find(|(candidate, _)| *candidate == tool)
        {
            button.set_active(true);
        }
    }

    fn change_crop_ratio(&self) {
        let imp = self.imp();
        if imp.updating_controls.get() {
            return;
        }
        let Some(ratio) = usize::try_from(imp.crop_ratio_row.selected())
            .ok()
            .and_then(|index| CropRatio::ALL.get(index).copied())
        else {
            return;
        };
        if let Some(crop) = imp.drawing.borrow_mut().crop_editor.as_mut() {
            crop.set_ratio(ratio);
        }
        self.sync_crop_panel();
        imp.zoom_view.queue_draw();
    }

    #[template_callback]
    fn on_crop_apply_clicked(&self) {
        self.finish_cropping(true);
    }

    #[template_callback]
    fn on_crop_cancel_clicked(&self) {
        self.finish_cropping(false);
    }

    #[template_callback]
    fn on_crop_reset_clicked(&self) {
        if let Some(crop) = self.imp().drawing.borrow_mut().crop_editor.as_mut() {
            crop.reset();
        }
        self.sync_crop_panel();
        self.imp().zoom_view.queue_draw();
    }

    fn after_edit(&self) {
        self.update_panel();
        self.refresh();
    }

    fn refresh(&self) {
        let imp = self.imp();
        let drawing = imp.drawing.borrow();
        imp.undo_button.set_sensitive(drawing.session.can_undo());
        imp.redo_button.set_sensitive(drawing.session.can_redo());
        let count = drawing.session.count();
        let counted = if count == 0 {
            gettext("No annotations")
        } else {
            gettext("Annotations: {count}").replace("{count}", &count.to_string())
        };
        imp.annotations_label.set_label(&counted);
        for (movement, button) in imp.layer_move_buttons.borrow().iter() {
            button.set_sensitive(drawing.session.can_move_selected(*movement));
        }
        let has_selection = drawing.session.selected().is_some();
        drop(drawing);
        for button in imp.layer_edit_buttons.borrow().iter() {
            button.set_sensitive(has_selection);
        }
        imp.zoom_view.follow_framing(self.framing());
        imp.zoom_view.queue_draw();
        self.describe_the_canvas(&counted);
        self.sync_layers();
        self.keep_keyboard_focus();
        self.schedule_draft();
    }

    fn notice(&self, text: &str) {
        if let Some(on_notice) = self.imp().on_notice.borrow().as_ref() {
            on_notice(text);
        }
    }

    fn with_backdrop<R>(&self, work: impl FnOnce(&annotation_render::Backdrop) -> R) -> Option<R> {
        let imp = self.imp();
        let texture = imp.zoom_view.texture()?;
        let renderer = self.native()?.renderer()?;
        let companions = imp.companions.borrow();
        let backdrop = annotation_render::Backdrop {
            texture: &texture,
            renderer: &renderer,
            cache: &imp.pixel_cache,
            companions: &companions,
        };
        Some(work(&backdrop))
    }

    fn final_texture(&self) -> Option<gdk::Texture> {
        self.commit_what_is_shown();
        let drawing = self.imp().drawing.borrow();
        let context = self.pango_context();
        self.with_backdrop(|backdrop| {
            annotation_export::final_texture(backdrop, drawing.session.document(), &context)
        })
        .flatten()
    }

    fn install_outputs(&self) {
        let imp = self.imp();
        let group = gio::SimpleActionGroup::new();
        let copy = gio::SimpleAction::new("copy", None);
        copy.connect_activate(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_, _| {
                glib::spawn_future_local(glib::clone!(
                    #[weak]
                    editor,
                    async move { editor.send_the_image(Operation::Copy).await }
                ));
            }
        ));
        group.add_action(&copy);
        let export = gio::SimpleAction::new("export", None);
        export.connect_activate(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_, _| {
                glib::spawn_future_local(glib::clone!(
                    #[weak]
                    editor,
                    async move { editor.send_the_image(Operation::Export).await }
                ));
            }
        ));
        group.add_action(&export);
        self.insert_action_group("editor", Some(&group));
        let menu = gio::Menu::new();
        for (label, action, accelerator) in [
            (
                gettext("Copy to Clipboard"),
                "editor.copy",
                COPY_ACCELERATOR,
            ),
            (
                gettext("Export as PNG…"),
                "editor.export",
                EXPORT_ACCELERATOR,
            ),
        ] {
            let item = gio::MenuItem::new(Some(&label), Some(action));
            item.set_attribute_value("accel", Some(&accelerator.to_variant()));
            menu.append_item(&item);
        }
        imp.output_button.set_menu_model(Some(&menu));
        imp.output_button.set_sensitive(true);
        imp.save_button.set_sensitive(true);
        imp.save_button.connect_clicked(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_| {
                glib::spawn_future_local(glib::clone!(
                    #[weak]
                    editor,
                    async move {
                        editor.request_save().await;
                    }
                ));
            }
        ));
    }

    fn show_output_failure(&self, heading: &str) {
        let dialog = adw::AlertDialog::new(
            Some(heading),
            Some(&gettext("The image could not be created or saved.")),
        );
        dialog.add_response("close", &gettext("_Close"));
        dialog.present(Some(self));
    }

    fn exposed_mask_names(&self) -> Vec<String> {
        let exposed = self
            .imp()
            .drawing
            .borrow()
            .session
            .document()
            .exposed_masks();
        self.layers_view()
            .rows
            .into_iter()
            .filter(|row| exposed.contains(&row.id))
            .map(|row| row.label)
            .collect()
    }

    async fn output_is_allowed(&self, operation: Operation) -> bool {
        self.commit_text();
        let names = self.exposed_mask_names();
        if names.is_empty() {
            return true;
        }
        match mask_alert::ask(self, &Scope::Effects(names.len()), operation, true).await {
            MaskChoice::Continue => true,
            MaskChoice::ShowMasks => {
                self.show_exposed_masks();
                false
            }
            MaskChoice::Cancel => false,
        }
    }

    fn show_exposed_masks(&self) {
        let ids = self
            .imp()
            .drawing
            .borrow()
            .session
            .document()
            .exposed_masks();
        for id in ids {
            self.imp()
                .drawing
                .borrow_mut()
                .session
                .set_hidden(id, false);
        }
        self.after_edit();
    }

    async fn send_the_image(&self, operation: Operation) {
        let imp = self.imp();
        if imp.is_sending_the_image.replace(true) {
            return;
        }
        let generation = imp.draft_generation.get();
        if self.output_is_allowed(operation).await {
            if self.imp().pending_pictures.get() > 0 {
                self.commit_what_is_shown();
            }
            self.wait_for_pictures().await;
            if imp.draft_generation.get() != generation {
                imp.is_sending_the_image.set(false);
                return;
            }
            match operation {
                Operation::Export => self.export_image().await,
                _ => self.copy_image(),
            }
        }
        imp.is_sending_the_image.set(false);
    }

    fn copy_image(&self) {
        let Some(texture) = self.final_texture() else {
            self.show_output_failure(&gettext("Unable to Copy the Image"));
            return;
        };
        let content = picture_provider::offered_picture(&texture);
        if self.clipboard().set_content(Some(&content)).is_err() {
            self.show_output_failure(&gettext("Unable to Copy the Image"));
            return;
        }
        self.notice(&gettext("Image copied to the clipboard"));
    }

    pub fn has_unsaved_item_changes(&self) -> bool {
        self.commit_what_is_typed();
        let imp = self.imp();
        imp.replaced_asset.get().is_some()
            && (imp.drawing.borrow().session.is_modified() || self.has_a_pending_crop())
    }

    pub fn needs_saving(&self) -> bool {
        self.commit_what_is_typed();
        let imp = self.imp();
        imp.zoom_view.texture().is_some()
            && (imp.replaced_asset.get().is_none()
                || imp.drawing.borrow().session.is_modified()
                || self.has_a_pending_crop())
    }

    pub fn is_editing_an_item(&self) -> bool {
        self.imp().replaced_asset.get().is_some()
    }

    pub async fn request_save(&self) -> bool {
        let imp = self.imp();
        if imp.saving.replace(true) {
            return false;
        }
        let saved = self.save_what_is_shown().await;
        imp.saving.set(false);
        saved
    }

    async fn save_what_is_shown(&self) -> bool {
        let imp = self.imp();
        self.commit_what_is_shown();
        let failure = gettext("Unable to Save the Image");
        let item = imp.replaced_asset.get();
        let generation = imp.draft_generation.get();
        self.wait_for_pictures().await;
        if imp.draft_generation.get() != generation {
            return false;
        }
        let source_png = match (item, imp.zoom_view.texture()) {
            (Some(_), _) => Some(Vec::new()),
            (None, Some(texture)) => self.original_png(&texture).await.map(|png| png.to_vec()),
            (None, None) => return false,
        };
        let Some(source_png) = source_png else {
            self.show_output_failure(&failure);
            return false;
        };
        if imp.zoom_view.texture().is_none() || imp.draft_generation.get() != generation {
            return false;
        }
        self.commit_what_is_shown();
        let document = imp.drawing.borrow().session.document().clone();
        let pictures = imp.companions.borrow().to_store(&document);
        imp.on_save.borrow().as_ref().is_some_and(|on_save| {
            on_save(&EditedCapture {
                item,
                source_png,
                document,
                pictures,
            })
        })
    }

    fn proposed_export_name(&self) -> String {
        self.imp()
            .export_name
            .borrow()
            .clone()
            .unwrap_or_else(|| format!("{}.png", pasted_content::capture_name()))
    }

    async fn export_image(&self) {
        let dialog = gtk::FileDialog::builder()
            .title(gettext("Export Image As"))
            .accept_label(gettext("_Export"))
            .initial_name(self.proposed_export_name())
            .modal(true)
            .build();
        let window = self.root().and_downcast::<gtk::Window>();
        let Ok(file) = dialog.save_future(window.as_ref()).await else {
            return;
        };
        self.wait_for_pictures().await;
        let Some(texture) = self.final_texture() else {
            self.show_output_failure(&gettext("Unable to Export the Image"));
            return;
        };
        let written = match image_conversion::png_bytes(&texture).await {
            Ok(bytes) => write_export(&file, bytes).await,
            Err(_) => false,
        };
        if written {
            self.notice(&gettext("Image exported"));
        } else {
            self.show_output_failure(&gettext("Unable to Export the Image"));
        }
    }

    fn listen_to_keys(&self) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |keys, key, code, modifiers| {
                let group = keys.group();
                let symbols = editor.display().map_keycode(code).unwrap_or_default();
                let reached_with_altgr: Vec<_> = symbols
                    .into_iter()
                    .filter(|(place, _)| {
                        place.group().cast_unsigned() == group && place.level() > 1
                    })
                    .map(|(_, symbol)| symbol)
                    .collect();
                editor.handle_key(
                    bracket_under_shift(key, &reached_with_altgr, modifiers),
                    modifiers,
                )
            }
        ));
        keys.connect_key_released(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_, key, _, _| editor.release_key(key)
        ));
        self.add_controller(keys);
    }

    pub(crate) fn handle_key(
        &self,
        key: gdk::Key,
        modifiers: gdk::ModifierType,
    ) -> glib::Propagation {
        if !self.is_mapped() {
            return glib::Propagation::Proceed;
        }
        if self.a_menu_has_the_keyboard()
            && (held(modifiers) - gdk::ModifierType::SHIFT_MASK).is_empty()
        {
            return glib::Propagation::Proceed;
        }
        if key == gdk::Key::F9 && held(modifiers).is_empty() && self.toggle_sidebar() {
            return glib::Propagation::Stop;
        }
        if self.sends_the_image(key, modifiers) {
            return glib::Propagation::Stop;
        }
        let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
        if self.imp().text_edit.get().is_some() {
            return self.handle_text_key(key, control);
        }
        if self.focus_is_editable() {
            return glib::Propagation::Proceed;
        }
        let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
        let handled = match key {
            gdk::Key::z | gdk::Key::Z if control && shift => self.redo(),
            gdk::Key::z | gdk::Key::Z if control => self.undo(),
            gdk::Key::y | gdk::Key::Y if control => self.redo(),
            gdk::Key::bracketright | gdk::Key::braceright if control && shift => {
                self.move_layer(LayerMove::Front)
            }
            gdk::Key::bracketleft | gdk::Key::braceleft if control && shift => {
                self.move_layer(LayerMove::Back)
            }
            gdk::Key::bracketright if control => self.move_layer(LayerMove::Forward),
            gdk::Key::bracketleft if control => self.move_layer(LayerMove::Backward),
            gdk::Key::d | gdk::Key::D if control && shift => {
                self.duplicate_selection();
                true
            }
            gdk::Key::c | gdk::Key::C if held(modifiers) == gdk::ModifierType::CONTROL_MASK => {
                self.copy_the_selected_annotation();
                true
            }
            gdk::Key::a | gdk::Key::A if held(modifiers) == gdk::ModifierType::CONTROL_MASK => {
                self.select_every_annotation();
                true
            }
            gdk::Key::v | gdk::Key::V if self.pastes_an_annotation(key, modifiers) => {
                if !self.is_repeated(key) {
                    self.paste_the_annotation();
                }
                true
            }
            gdk::Key::Left | gdk::Key::Right | gdk::Key::Up | gdk::Key::Down
                if !self.is_cropping() && !self.panel_has_focus() =>
            {
                self.nudge_selection(key, shift)
            }
            _ if self.zoom_by_key(key, modifiers) => true,
            gdk::Key::Delete | gdk::Key::KP_Delete | gdk::Key::BackSpace => self.delete_selection(),
            gdk::Key::Return | gdk::Key::KP_Enter if self.a_button_has_focus() => false,
            gdk::Key::Return | gdk::Key::KP_Enter if self.is_cropping() => {
                self.finish_cropping(true);
                true
            }
            gdk::Key::Escape if self.is_cropping() => {
                self.finish_cropping(false);
                true
            }
            gdk::Key::Escape if self.imp().active_tool.get() == EditorTool::Backdrop => {
                self.choose_tool(EditorTool::Select);
                true
            }
            gdk::Key::F2 if self.layers_have_focus() => self.rename_selected_layer(),
            gdk::Key::Return | gdk::Key::KP_Enter if self.a_row_answers_to_enter() => false,
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::F2 => self.edit_selected_text(),
            gdk::Key::Escape => self.escape(),
            _ => self.choose_tool_by_letter(key, modifiers),
        };
        if handled {
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    }

    fn a_menu_has_the_keyboard(&self) -> bool {
        self.root()
            .and_then(|root| root.focus())
            .and_then(|focus| focus.ancestor(gtk::Popover::static_type()))
            .is_some_and(|menu| menu.is_visible() && menu.is_ancestor(self))
    }

    fn zoom_by_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        let usual = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK;
        if !(held(modifiers) - usual).is_empty() {
            return false;
        }
        let view = &self.imp().zoom_view;
        match key {
            gdk::Key::plus | gdk::Key::equal | gdk::Key::KP_Add => view.zoom_in(),
            gdk::Key::minus | gdk::Key::KP_Subtract => view.zoom_out(),
            gdk::Key::_0 | gdk::Key::KP_0 => view.fit_to_view(),
            gdk::Key::_1 | gdk::Key::KP_1 => view.show_actual_size(),
            _ => return false,
        }
        true
    }

    fn sends_the_image(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        if held(modifiers) != gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK {
            return false;
        }
        let key = key.to_lower();
        let action = match key {
            gdk::Key::c => "editor.copy",
            gdk::Key::e => "editor.export",
            _ => return false,
        };
        let is_typing_elsewhere = self.imp().text_edit.get().is_none() && self.focus_is_editable();
        if is_typing_elsewhere {
            return false;
        }
        if !self.is_repeated(key) {
            let _ = self.activate_action(action, None);
        }
        true
    }

    pub(crate) fn release_key(&self, key: gdk::Key) {
        if key.to_lower() == gdk::Key::v {
            self.imp().last_output_key.set(None);
        }
    }

    fn is_repeated(&self, key: gdk::Key) -> bool {
        let now = Instant::now();
        self.imp()
            .last_output_key
            .replace(Some((key, now)))
            .is_some_and(|(last, at)| last == key && now.duration_since(at) < KEY_REPEAT_DELAY)
    }

    fn select_every_annotation(&self) {
        let imp = self.imp();
        if self.is_cropping() {
            return;
        }
        if imp.active_tool.get() != EditorTool::Select {
            self.choose_tool(EditorTool::Select);
        }
        imp.drawing.borrow_mut().session.select_all();
        self.after_edit();
    }

    pub fn pastes_an_annotation(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        self.is_mapped()
            && key.to_lower() == gdk::Key::v
            && held(modifiers) == gdk::ModifierType::CONTROL_MASK
            && self.imp().copied_annotation.borrow().is_some()
    }

    fn copy_the_selected_annotation(&self) {
        let imp = self.imp();
        let selected: Vec<Shape> = imp
            .drawing
            .borrow()
            .session
            .selected_shapes()
            .into_iter()
            .cloned()
            .collect();
        if selected.is_empty() {
            self.notice(&gettext("Select the annotation to copy first"));
            return;
        }
        let copied = if selected.len() == 1 {
            gettext("Annotation copied")
        } else {
            gettext("Annotations copied: {count}").replace("{count}", &selected.len().to_string())
        };
        let image = imp.draft_generation.get();
        let pictures = imp.companions.borrow().placed_by(&selected);
        imp.copied_annotation.replace(Some(CopiedAnnotations {
            shapes: selected,
            image,
            pictures,
        }));
        self.notice(&copied);
    }

    fn paste_the_annotation(&self) {
        let imp = self.imp();
        let Some(copied) = imp.copied_annotation.borrow().clone() else {
            return;
        };
        let CopiedAnnotations {
            mut shapes,
            image,
            pictures,
        } = copied;
        if self.is_cropping() {
            return;
        }
        if imp.active_tool.get() != EditorTool::Select {
            self.choose_tool(EditorTool::Select);
        }
        let (width, height) = imp.image_size.get();
        if image != imp.draft_generation.get() {
            for shape in &mut shapes {
                *shape = shape.hiding_as_much_as_a_new_one(width.min(height));
            }
        }
        imp.companions.borrow_mut().hold_what_is_missing(pictures);
        self.share_the_proportions();
        {
            let mut drawing = imp.drawing.borrow_mut();
            let canvas = drawing.session.canvas();
            let area = canvas.unwrap_or_else(|| visible_area((width, height), None));
            drawing.session.paste(&shapes, area, DUPLICATE_OFFSET);
        }
        self.after_edit();
    }

    fn choose_tool_by_letter(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        let other_modifiers = gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK
            | gdk::ModifierType::META_MASK;
        if modifiers.intersects(other_modifiers) {
            return false;
        }
        let Some(tool) = key.to_unicode().and_then(EditorTool::for_shortcut) else {
            return false;
        };
        if self.imp().active_tool.get() == tool && tool.creates() {
            self.toggle_persistent(tool);
            return true;
        }
        self.choose_tool(tool);
        true
    }

    fn handle_text_key(&self, key: gdk::Key, control: bool) -> glib::Propagation {
        match key {
            gdk::Key::Escape if self.typed_something_new() => self.commit_text(),
            gdk::Key::Escape => self.cancel_text(),
            gdk::Key::Return | gdk::Key::KP_Enter if control => self.commit_text(),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }

    fn typed_something_new(&self) -> bool {
        let was_empty = self
            .edited_shape()
            .is_some_and(|shape| shape.text("content").trim().is_empty());
        was_empty && !self.typed_text().trim().is_empty()
    }

    fn explain_a_locked_selection(&self) -> bool {
        let is_locked = self
            .imp()
            .drawing
            .borrow()
            .session
            .selected_state()
            .is_some_and(|state| state.locked);
        if is_locked {
            let now = Instant::now();
            let last = self.imp().last_refusal.get();
            if last.is_none_or(|at| now.duration_since(at) > REFUSAL_PAUSE) {
                self.imp().last_refusal.set(Some(now));
                self.notice(&gettext(
                    "This annotation is locked. Unlock it in the layers.",
                ));
            }
        }
        is_locked
    }

    fn is_cropping(&self) -> bool {
        self.imp().drawing.borrow().crop_editor.is_some()
    }

    fn undo(&self) -> bool {
        self.move_in_history(EditSession::undo)
    }

    fn redo(&self) -> bool {
        self.move_in_history(EditSession::redo)
    }

    fn move_in_history(&self, step: fn(&mut EditSession) -> bool) -> bool {
        let (done, crop_changed, dressing) = {
            let mut drawing = self.imp().drawing.borrow_mut();
            if drawing.interaction.is_active() {
                return false;
            }
            let before = drawing.session.crop();
            let dressing = drawing.session.dressing().cloned();
            let done = step(&mut drawing.session);
            (done, drawing.session.crop() != before, dressing)
        };
        if !done {
            return false;
        }
        self.remember_the_restored_backdrop(dressing.as_ref());
        if self.is_cropping() {
            self.reload_crop_editor();
        } else if crop_changed {
            self.show_session_crop();
        }
        if self.imp().active_tool.get() == EditorTool::Backdrop || self.is_cropping() {
            self.imp().drawing.borrow_mut().session.select(None);
        }
        self.after_edit();
        if self.imp().active_tool.get() == EditorTool::Backdrop
            && self.backdrop_state() == BackdropState::Absent
        {
            self.choose_tool(EditorTool::Select);
        }
        true
    }

    pub fn take_the_keyboard(&self) {
        let is_inside = self
            .root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| focus.is_ancestor(self) && focus.is_mapped());
        if self.is_mapped() && !is_inside {
            self.imp().zoom_view.grab_focus();
        }
    }

    fn keep_keyboard_focus(&self) {
        if !self.is_mapped() {
            return;
        }
        let lost = self
            .root()
            .is_some_and(|root| root.focus().is_none_or(|widget| !widget.is_sensitive()));
        if lost {
            self.imp().zoom_view.grab_focus();
        }
    }

    fn layers_have_focus(&self) -> bool {
        self.imp()
            .layers
            .borrow()
            .as_ref()
            .is_some_and(|layers| layers.focus_inside())
    }

    fn rename_selected_layer(&self) -> bool {
        let chosen = self.imp().drawing.borrow().session.selection();
        <[u32; 1]>::try_from(chosen).is_ok_and(|[id]| {
            self.start_renaming(id);
            true
        })
    }

    fn focus_is_editable(&self) -> bool {
        let Some(focus) = self.root().and_then(|root| root.focus()) else {
            return false;
        };
        if let Some(label) = focus.downcast_ref::<gtk::EditableLabel>() {
            return label.is_editing();
        }
        focus.is::<gtk::Editable>() || focus.is::<gtk::TextView>()
    }

    fn a_button_has_focus(&self) -> bool {
        let Some(focus) = self.root().and_then(|root| root.focus()) else {
            return false;
        };
        let is_a_tool = self
            .imp()
            .tool_buttons
            .borrow()
            .iter()
            .any(|(_, button)| *button == focus);
        focus.is::<gtk::Button>() && !is_a_tool
    }

    fn a_row_answers_to_enter(&self) -> bool {
        let is_a_setting = self
            .root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| focus.is::<adw::ActionRow>());
        let layers = self.imp().layers.borrow();
        is_a_setting || layers.as_ref().is_some_and(|layers| layers.is_on_a_tool())
    }

    fn panel_has_focus(&self) -> bool {
        self.root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| focus.is_ancestor(&*self.imp().panel))
    }

    fn nudge_selection(&self, key: gdk::Key, large: bool) -> bool {
        let step = if large { NUDGE_LARGE } else { NUDGE_SMALL };
        let (dx, dy) = match key {
            gdk::Key::Left => (-step, 0.0),
            gdk::Key::Right => (step, 0.0),
            gdk::Key::Up => (0.0, -step),
            _ => (0.0, step),
        };
        let done = {
            let session = &mut self.imp().drawing.borrow_mut().session;
            if session.is_a_group() {
                session.nudge_together(dx, dy)
            } else {
                session.nudge_selected(dx, dy)
            }
        };
        if done {
            self.after_edit();
        }
        done || self.explain_a_locked_selection()
    }

    fn duplicate_selection(&self) -> bool {
        let done = {
            let session = &mut self.imp().drawing.borrow_mut().session;
            if session.is_a_group() {
                session.duplicate_together(DUPLICATE_OFFSET)
            } else {
                session.duplicate_selected(DUPLICATE_OFFSET).is_some()
            }
        };
        if done {
            self.after_edit();
        }
        done
    }

    fn delete_selection(&self) -> bool {
        let done = {
            let session = &mut self.imp().drawing.borrow_mut().session;
            if session.is_a_group() {
                session.remove_together()
            } else {
                session.remove_selected()
            }
        };
        if done {
            self.after_edit();
        }
        done || self.explain_a_locked_selection()
    }

    fn escape(&self) -> bool {
        let imp = self.imp();
        if imp.picking_color.take().is_some() {
            imp.zoom_view.set_cursor_override(None);
            return true;
        }
        let handled = {
            let mut guard = imp.drawing.borrow_mut();
            let drawing = &mut *guard;
            let active = drawing.interaction.is_active();
            drawing.interaction.cancel(&mut drawing.session);
            let selected = drawing.session.selected().is_some();
            drawing.session.select(None);
            active || selected
        };
        if handled {
            self.after_edit();
        }
        if tool_flow::leaves_persistence_on_escape(imp.persistent_tool.get()) {
            imp.persistent_tool.set(None);
            self.choose_tool(EditorTool::Select);
            self.show_persistence();
            return true;
        }
        handled
    }

    fn notifier(&self) -> Notify {
        let editor = self.downgrade();
        std::rc::Rc::new(move |event| {
            if let Some(editor) = editor.upgrade() {
                editor.option_event(event);
            }
        })
    }

    fn target_kind(&self) -> Option<&'static str> {
        if matches!(
            self.imp().active_tool.get(),
            EditorTool::Crop | EditorTool::Backdrop
        ) {
            return None;
        }
        let drawing = self.imp().drawing.borrow();
        if drawing.session.is_a_group() {
            let has_a_color = |shape: &&Shape| {
                shape
                    .definition()
                    .is_some_and(|definition| definition.spec(COLOR.id).is_some())
            };
            return drawing
                .session
                .selected_shapes()
                .iter()
                .any(has_a_color)
                .then_some(GROUP_SETTINGS.kind);
        }
        if let Some(shape) = drawing.session.selected_shape() {
            return shape.definition().map(|definition| definition.kind);
        }
        if self.imp().active_tool.get() == EditorTool::Text {
            return Some("text");
        }
        match self.current_tool() {
            Tool::Draw(definition) => Some(definition.kind),
            _ => None,
        }
    }

    fn press_objects(
        &self,
        drawing: &mut imp::Drawing,
        tool: Tool,
        point: Point,
        reach: f32,
    ) -> bool {
        let options = match tool {
            Tool::Draw(definition) => self.imp().tool_memory.borrow().options(definition),
            _ => Options::new(),
        };
        drawing
            .interaction
            .press(&mut drawing.session, tool, &options, point, reach)
    }

    fn target_options(&self, definition: &'static ToolDefinition) -> Options {
        let imp = self.imp();
        let drawing = imp.drawing.borrow();
        if definition.kind == GROUP_SETTINGS.kind {
            let mut options = Options::new();
            let shown = drawing
                .session
                .selected_shapes()
                .into_iter()
                .rev()
                .find_map(|shape| {
                    let definition = shape.definition()?;
                    definition.spec(COLOR.id)?;
                    complete_options(definition, shape).get(COLOR.id).cloned()
                });
            if let Some(color) = shown {
                options.set(COLOR.id, color);
            }
            return options;
        }
        match drawing.session.selected_shape() {
            Some(shape) if shape.kind == definition.kind => complete_options(definition, shape),
            _ => imp.tool_memory.borrow().options(definition),
        }
    }

    fn update_panel(&self) {
        let imp = self.imp();
        let kind = self.target_kind();
        let definition = kind.and_then(definition_of_the_panel);
        if imp.panel_kind.get() != kind {
            for row in imp.option_rows.take() {
                imp.style_group.remove(&row.widget);
            }
            imp.panel_kind.set(kind);
            if let Some(definition) = definition {
                let rows = editor_options::build_rows(definition, &self.notifier());
                for row in &rows {
                    imp.style_group.add(&row.widget);
                }
                imp.option_rows.replace(rows);
            }
        }
        self.show_backdrop_settings();
        let cropping = imp.active_tool.get() == EditorTool::Crop;
        imp.crop_group.set_visible(cropping);
        imp.empty_hint.set_visible(
            definition.is_none() && !cropping && imp.active_tool.get() != EditorTool::Backdrop,
        );
        imp.style_group
            .set_visible(definition.is_some() && !cropping);
        let frozen = imp
            .drawing
            .borrow()
            .session
            .selected_state()
            .is_some_and(|state| state.locked);
        imp.style_group.set_sensitive(!frozen);
        if cropping {
            self.sync_crop_panel();
        }
        let Some(definition) = definition else {
            return;
        };
        let gathered = imp.drawing.borrow().session.selection().len();
        if gathered > 1 {
            imp.style_group.set_title(&selected_together(gathered));
        } else if let Some(tool) = kind.and_then(EditorTool::from_kind) {
            let for_selection = imp.drawing.borrow().session.selected().is_some();
            imp.style_group.set_title(&if for_selection {
                tool.label()
            } else {
                gettext("{tool}: Settings").replace("{tool}", &tool.label())
            });
        }
        let mut options = self.target_options(definition);
        if definition.spec(STEP_NUMBER.id).is_some() {
            options.set(
                STEP_NUMBER.id,
                Value::from(self.shown_step_number(&options)),
            );
        }
        imp.updating_controls.set(true);
        editor_options::show_values(definition, &imp.option_rows.borrow(), &options);
        imp.updating_controls.set(false);
        self.show_reset_button(definition);
    }

    fn offer_to_reset_the_tool(&self) {
        let button = gtk::Button::with_label(&gettext("Reset"));
        button.add_css_class("flat");
        button.set_valign(gtk::Align::Center);
        button.set_focus_on_click(false);
        button.set_visible(false);
        button.set_tooltip_text(Some(&gettext("Restore the Original Settings of This Tool")));
        button.connect_clicked(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_| editor.reset_the_tool()
        ));
        self.imp().style_group.set_header_suffix(Some(&button));
        self.imp().reset_tool_button.replace(Some(button));
    }

    fn show_reset_button(&self, definition: &ToolDefinition) {
        let imp = self.imp();
        if let Some(button) = imp.reset_tool_button.borrow().as_ref() {
            let is_offered = imp.drawing.borrow().session.selected().is_none()
                && imp.tool_memory.borrow().differs_from_the_start(definition);
            button.set_visible(is_offered);
        }
    }

    fn reset_the_tool(&self) {
        let imp = self.imp();
        let Some(definition) = imp.panel_kind.get().and_then(definition_of_the_panel) else {
            return;
        };
        imp.tool_memory.borrow_mut().forget(definition);
        self.keep_tool_settings();
        self.update_panel();
        if imp.text_edit.get().is_some() {
            self.sync_text_view();
            imp.text_view.grab_focus();
        }
        self.keep_keyboard_focus();
        imp.zoom_view.queue_draw();
    }

    fn option_event(&self, event: OptionEvent) {
        let imp = self.imp();
        if imp.updating_controls.get() {
            return;
        }
        match event {
            OptionEvent::SeriesBegin => {
                imp.option_interaction.set(true);
                imp.drawing.borrow_mut().session.begin_option_series();
            }
            OptionEvent::SeriesEnd => {
                imp.option_interaction.set(false);
                imp.drawing.borrow_mut().session.end_option_series();
                self.keep_tool_settings();
            }
            OptionEvent::Changed(id, value) => {
                self.apply_option(id, &value);
            }
            OptionEvent::PickColor(id) => self.start_picking(id),
            OptionEvent::ChooseColor(id) => {
                self.update_panel();
                glib::spawn_future_local(glib::clone!(
                    #[weak(rename_to = editor)]
                    self,
                    async move { editor.choose_a_free_color(id).await }
                ));
            }
        }
    }

    fn apply_option(&self, id: &str, value: &Value) {
        let imp = self.imp();
        let Some(kind) = imp.panel_kind.get() else {
            return;
        };
        let Some(definition) =
            definition_of_the_panel(kind).filter(|definition| definition.spec(id).is_some())
        else {
            return;
        };
        let kept = (id == STEP_NUMBER.id).then(|| self.step_number_to_keep(value));
        let value = kept.as_ref().unwrap_or(value);
        {
            let mut guard = imp.drawing.borrow_mut();
            let drawing = &mut *guard;
            let selected_kind = drawing
                .session
                .selected_shape()
                .map(|shape| shape.kind.clone());
            let mut memory = imp.tool_memory.borrow_mut();
            if kind == GROUP_SETTINGS.kind {
                drawing.session.set_option_together(id, value);
            } else if selected_kind.as_deref() != Some(kind) {
                memory.choose(definition, id, value);
            } else if drawing.session.set_option_on_selected(id, value.clone()) {
                memory.follow_annotation(definition, id, value);
            }
        }
        let options = self.target_options(definition);
        editor_options::update_visibility(definition, &imp.option_rows.borrow(), &options);
        self.show_reset_button(definition);
        if !imp.option_interaction.get() {
            self.keep_tool_settings();
        }
        self.refresh();
        if imp.text_edit.get().is_some() {
            self.sync_text_view();
            if !imp.option_interaction.get() {
                imp.text_view.grab_focus();
            }
        }
    }

    fn tool_changed(&self) {
        let imp = self.imp();
        self.commit_text();
        imp.drawing.borrow_mut().session.end_option_series();
        let cropping = imp.active_tool.get() == EditorTool::Crop;
        let was_cropping = imp.drawing.borrow().crop_editor.is_some();
        {
            let mut guard = imp.drawing.borrow_mut();
            let drawing = &mut *guard;
            drawing.interaction.cancel(&mut drawing.session);
            if !matches!(self.current_tool(), Tool::Select) {
                drawing.session.select(None);
            }
        }
        let kept =
            tool_flow::persistence_after_switch(imp.persistent_tool.get(), imp.active_tool.get());
        if kept != imp.persistent_tool.get() {
            imp.persistent_tool.set(kept);
            self.show_persistence();
        }
        if cropping && !was_cropping {
            self.start_cropping();
        } else if !cropping && was_cropping {
            self.stop_cropping();
        }
        if imp.active_tool.get() == EditorTool::Backdrop {
            self.open_backdrop();
        }
        self.stop_picking();
        self.show_active_tool();
        self.update_panel();
        imp.zoom_view.follow_framing(self.framing());
        self.make_room_for_backdrop();
        self.sync_layers();
        imp.zoom_view.queue_draw();
    }

    fn show_active_tool(&self) {
        let imp = self.imp();
        let tool = imp.active_tool.get();
        imp.bar_icon.set_icon_name(Some(tool.icon_name()));
        imp.tools_hint.set_label(&tool.label());
        imp.bar_label
            .set_label(&if imp.persistent_tool.get() == Some(tool) {
                gettext("{tool} (stays active)").replace("{tool}", &tool.label())
            } else {
                tool.label()
            });
    }

    fn follow_zoom(&self) {
        let imp = self.imp();
        imp.zoom_button.set_label(&zoom_text(1.0));
        imp.zoom_view.connect_zoom_changed(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |zoom| editor.imp().zoom_button.set_label(&zoom_text(zoom))
        ));
        imp.zoom_out_button.connect_clicked(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_| editor.imp().zoom_view.zoom_out()
        ));
        imp.zoom_in_button.connect_clicked(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_| editor.imp().zoom_view.zoom_in()
        ));
        imp.zoom_button.connect_clicked(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |_| editor.imp().zoom_view.fit_to_view()
        ));
    }
}

fn image_point(point: crate::zoom_math::Point) -> Point {
    Point {
        x: point_to_f32(point.x),
        y: point_to_f32(point.y),
    }
}

fn seen_on_the_image(
    shown: &gsk::RoundedRect,
    whole: &graphene::Rect,
    scale: f32,
) -> gsk::RoundedRect {
    let area = shown.bounds();
    let radius = |corner: &graphene::Size| corner.width() / scale;
    let area = graphene::Rect::new(
        (area.x() - whole.x()) / scale,
        (area.y() - whole.y()) / scale,
        area.width() / scale,
        area.height() / scale,
    );
    capture_outline(area, radius(&shown.corner()[0]), radius(&shown.corner()[2]))
}

fn visible_area(image: (u32, u32), crop: Option<Crop>) -> Rect {
    let (x, y, width, height) = crop.map_or((0, 0, image.0, image.1), |crop| {
        (crop.x, crop.y, crop.width, crop.height)
    });
    Rect {
        x: pixels_to_f32(x),
        y: pixels_to_f32(y),
        width: pixels_to_f32(width),
        height: pixels_to_f32(height),
    }
}

fn pixels_to_f32(value: u32) -> f32 {
    f32::from(u16::try_from(value).unwrap_or(u16::MAX))
}

fn rounded_margin(value: f32) -> i32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "view coordinates fit easily in i32"
    )]
    let margin = value.round().max(0.0) as i32;
    margin
}

fn point_to_f32(value: f64) -> f32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "drawing coordinates fit easily in f32"
    )]
    let narrowed = value as f32;
    narrowed
}

fn tool_tooltip(tool: EditorTool, stays: bool) -> String {
    let name = format!(
        "{} ({})",
        tool.label(),
        tool.shortcut().to_ascii_uppercase()
    );
    if stays {
        let explained = gettext("Stays active until you choose another tool");
        format!("{name}\n{explained}")
    } else {
        name
    }
}

fn cursor_name(kind: CursorKind) -> Option<&'static str> {
    match kind {
        CursorKind::Default => None,
        CursorKind::Crosshair => Some("crosshair"),
        CursorKind::Move => Some("move"),
        CursorKind::Resize(handle) => Some(match handle {
            Handle::TopLeft | Handle::BottomRight => "nwse-resize",
            Handle::TopRight | Handle::BottomLeft => "nesw-resize",
            Handle::Top | Handle::Bottom => "ns-resize",
            Handle::Left | Handle::Right => "ew-resize",
            Handle::Start | Handle::End => "crosshair",
            Handle::Curve | Handle::Tail | Handle::Rotate => "grab",
        }),
    }
}

fn complete_options(definition: &ToolDefinition, shape: &Shape) -> Options {
    let mut options = Options::defaults(definition.options);
    for (id, value) in shape.options.as_map() {
        options.set(id, value.clone());
    }
    options
}

fn set_section_arrow(arrow: &gtk::Image, shown: bool) {
    arrow.set_icon_name(Some(if shown {
        "pan-down-symbolic"
    } else {
        "pan-end-symbolic"
    }));
}

#[path = "editor_backdrop.rs"]
mod backdrop;
pub use backdrop::PictureUse;

fn bracket_under_shift(
    key: gdk::Key,
    reached_with_altgr: &[gdk::Key],
    modifiers: gdk::ModifierType,
) -> gdk::Key {
    let both = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK;
    let brackets = [gdk::Key::bracketleft, gdk::Key::bracketright];
    if !modifiers.contains(both)
        || !reached_with_altgr.contains(&key)
        || brackets.contains(&key)
        || [gdk::Key::braceleft, gdk::Key::braceright].contains(&key)
    {
        return key;
    }
    brackets
        .into_iter()
        .find(|bracket| reached_with_altgr.contains(bracket))
        .unwrap_or(key)
}

#[cfg(test)]
#[path = "editor_panel_tests.rs"]
pub mod panel_tests;

#[cfg(test)]
#[path = "editor_details_tests.rs"]
pub mod details_tests;

#[cfg(test)]
#[path = "editor_overflow_tests.rs"]
pub mod overflow_tests;

#[cfg(test)]
#[path = "editor_backdrop_tests.rs"]
pub mod backdrop_tests;

#[cfg(test)]
#[path = "editor_final_image_tests.rs"]
pub mod final_image_tests;

#[derive(Debug, Clone)]
pub struct CopiedAnnotations {
    shapes: Vec<Shape>,
    image: u64,
    pictures: Vec<HeldPicture>,
}

fn selected_together(count: usize) -> String {
    gettext("Selected annotations: {count}").replace("{count}", &count.to_string())
}

fn definition_of_the_panel(kind: &str) -> Option<&'static ToolDefinition> {
    if kind == GROUP_SETTINGS.kind {
        Some(&GROUP_SETTINGS)
    } else {
        pigoune_core::annotations::definition(kind)
    }
}
