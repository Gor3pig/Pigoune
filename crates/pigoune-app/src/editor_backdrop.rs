use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::gettext;
use gtk::{gdk, gio, glib, graphene, gsk};
use pigoune_core::annotations::{
    AnnotationDocument, Background, CaptureFrame, CaptureLayout, Color, Dressing, DressingMemory,
    Edges, EditSession, MATCHED_GRADIENTS, Rect, SavedStyles, Shape, Tool, matched_gradients,
    place_for_a_picture, surprising_dressing, two_captures_fit,
};
use pigoune_core::{AssetId, dominant_colors};

use super::{
    DUPLICATE_OFFSET, PigouneEditor, cursor_name, image_point, point_to_f32, visible_area,
};
use crate::annotation_export::{self, Dressed, Paint, Sight};
use crate::asset_colors;
use crate::backdrop_panel::{BackdropChange, BackdropEvent, BackdropPanel, Offered};
use crate::backdrop_styles::{self, StyleEvent};
use crate::companion_pictures::{CompanionPictures, HeldPicture};
use crate::editor_tool::EditorTool;
use crate::layers_panel::BackdropState;
use crate::settings;
use crate::zoom_view::{Area, Framing, PointerEvent};

const BLUR_DELAY: Duration = Duration::from_millis(120);
const PICTURE_CHECK: Duration = Duration::from_millis(30);
const MOST_OFFERED_PICTURES: usize = 5;
const PENDING_BLUR: Color = Color {
    r: 128,
    g: 128,
    b: 128,
    a: 255,
};
const SMALLEST_CANVAS: i32 = 80;
const SAMPLE_SIDE: f32 = 96.0;
const CHECK_SIDE: f32 = 8.0;
const LIGHT_CHECK: gdk::RGBA = gdk::RGBA::new(1.0, 1.0, 1.0, 1.0);
const DARK_CHECK: gdk::RGBA = gdk::RGBA::new(0.835, 0.835, 0.855, 1.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureUse {
    Background,
    Second(CaptureLayout),
    Placed,
}

#[derive(Debug)]
pub struct ExpectedPicture {
    usage: PictureUse,
    number: u32,
    image: (u64, Option<AssetId>),
    name: String,
}

impl ExpectedPicture {
    pub fn named(self, name: String) -> Self {
        Self { name, ..self }
    }
}

type Gradients = [Background; MATCHED_GRADIENTS];

fn centered_in(canvas: Rect, place: Rect) -> Rect {
    Rect {
        x: canvas.x + (canvas.width - place.width) / 2.0,
        y: canvas.y + (canvas.height - place.height) / 2.0,
        ..place
    }
}

fn side_of(pixels: i32) -> f32 {
    point_to_f32(f64::from(pixels))
}

fn append_checks(snapshot: &gtk::Snapshot, area: &graphene::Rect) {
    let (left, top) = (area.x(), area.y());
    snapshot.append_color(&LIGHT_CHECK, area);
    snapshot.push_repeat(
        area,
        Some(&graphene::Rect::new(
            left,
            top,
            CHECK_SIDE * 2.0,
            CHECK_SIDE * 2.0,
        )),
    );
    for (across, down) in [(CHECK_SIDE, 0.0), (0.0, CHECK_SIDE)] {
        snapshot.append_color(
            &DARK_CHECK,
            &graphene::Rect::new(left + across, top + down, CHECK_SIDE, CHECK_SIDE),
        );
    }
    snapshot.pop();
}

impl PigouneEditor {
    pub(super) fn setup_backdrop(&self) {
        let imp = self.imp();
        let editor = self.downgrade();
        let panel = BackdropPanel::new(
            &(Rc::new(move |event| {
                if let Some(editor) = editor.upgrade() {
                    editor.backdrop_event(event);
                }
            }) as Rc<dyn Fn(BackdropEvent)>),
        );
        panel.widget().set_visible(false);
        imp.properties_box.append(panel.widget());
        imp.backdrop_panel.replace(Some(panel));
        for property in ["open", "sheet-height"] {
            imp.bottom_sheet.connect_notify_local(
                Some(property),
                glib::clone!(
                    #[weak(rename_to = editor)]
                    self,
                    move |_, _| editor.keep_canvas_above_the_sheet()
                ),
            );
        }
        imp.zoom_view.connect_underlay(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move |snapshot, canvas, shown, zoom| editor
                .draw_backdrop(snapshot, canvas, shown, zoom)
        ));
    }

    pub(super) fn room_for_backdrop(&self) -> i32 {
        let imp = self.imp();
        if imp.active_tool.get() != EditorTool::Backdrop {
            return 0;
        }
        let height_of = |widget: &gtk::Widget| {
            let width = widget.width().max(1);
            widget.measure(gtk::Orientation::Vertical, width).1
        };
        let around = imp.properties_section.height() - imp.properties_scroller.height();
        height_of(imp.properties_box.upcast_ref()) + around.max(0)
    }

    pub(super) fn make_room_for_backdrop(&self) {
        let imp = self.imp();
        if self.compact() && imp.active_tool.get() == EditorTool::Backdrop {
            imp.sections_stack.set_visible_child_name("properties");
        }
        let is_open = imp.active_tool.get() == EditorTool::Backdrop;
        if imp.had_room_for_backdrop.replace(is_open) || is_open {
            self.place_divider_later();
        }
        self.keep_canvas_above_the_sheet();
    }

    pub(super) fn give_the_canvas_its_room_back(&self) {
        if self.imp().keeps_the_canvas.take() {
            self.keep_canvas_above_the_sheet();
        }
    }

    pub(super) fn keep_canvas_above_the_sheet(&self) {
        let imp = self.imp();
        if imp.keeps_the_canvas.get() {
            return;
        }
        let sheet = imp.bottom_sheet.get();
        let is_watched = self.compact() && imp.active_tool.get() == EditorTool::Backdrop;
        sheet.set_modal(!is_watched);
        let covered = if is_watched && sheet.is_open() {
            let room = (imp.canvas_overlay.height() - SMALLEST_CANVAS).max(0);
            sheet.sheet_height().min(room)
        } else {
            0
        };
        if imp.zoom_view.margin_bottom() != covered {
            imp.zoom_view.set_margin_bottom(covered);
        }
    }

    pub(super) fn remember_backdrops_in(&self, settings: &gio::Settings) {
        let imp = self.imp();
        let known = DressingMemory::from_text(&settings.string(settings::EDITOR_BACKDROP));
        imp.backdrop_memory.replace(known.unwrap_or_default());
        imp.backdrop_settings.replace(Some(settings.clone()));
    }

    fn remember_backdrop(&self, dressing: &Dressing) {
        let imp = self.imp();
        let memory = DressingMemory::of(dressing, &self.gradients());
        if let Some(settings) = imp.backdrop_settings.borrow().as_ref() {
            let _ = settings.set_string(settings::EDITOR_BACKDROP, &memory.to_text());
        }
        imp.backdrop_memory.replace(memory);
    }

    fn gradients(&self) -> Gradients {
        let imp = self.imp();
        if let Some(gradients) = *imp.matched_gradients.borrow() {
            return gradients;
        }
        let Some(colors) = self.colors_of_the_image() else {
            return matched_gradients(&[]);
        };
        let gradients = matched_gradients(&colors);
        imp.matched_gradients.replace(Some(gradients));
        gradients
    }

    fn colors_of_the_image(&self) -> Option<Vec<pigoune_core::Rgb>> {
        self.with_backdrop(|backdrop| {
            let sample = graphene::Rect::new(0.0, 0.0, SAMPLE_SIDE, SAMPLE_SIDE);
            let snapshot = gtk::Snapshot::new();
            snapshot.append_scaled_texture(
                backdrop.texture,
                gsk::ScalingFilter::Trilinear,
                &sample,
            );
            let node = snapshot.to_node()?;
            let small = backdrop.renderer.render_texture(&node, Some(&sample));
            Some(
                dominant_colors(&asset_colors::rgba_pixels(&small))
                    .into_iter()
                    .map(|color| color.average)
                    .collect(),
            )
        })
        .flatten()
    }

    pub(super) fn remember_the_restored_backdrop(&self, before: Option<&Dressing>) {
        let restored = self.imp().drawing.borrow().session.dressing().cloned();
        if let Some(restored) = restored
            && before.is_some_and(|before| *before != restored)
        {
            self.remember_backdrop(&restored);
        }
    }

    pub(super) fn open_backdrop(&self) {
        let imp = self.imp();
        let current = imp.drawing.borrow().session.dressing().cloned();
        let wanted = match current {
            Some(shown) if !shown.hidden => return,
            Some(hidden) => hidden.with_hidden(false),
            None => imp.backdrop_memory.borrow().for_image(&self.gradients()),
        };
        self.dress(Some(wanted));
    }

    fn dress(&self, dressing: Option<Dressing>) {
        if self
            .imp()
            .drawing
            .borrow_mut()
            .session
            .set_dressing(dressing)
        {
            self.after_edit();
        }
    }

    fn change_backdrop(&self, change: BackdropChange) {
        let current = self.imp().drawing.borrow().session.dressing().cloned();
        let Some(current) = current else {
            return;
        };
        self.restyle(&change.applied_to(&current).within_limits());
    }

    fn restyle(&self, changed: &Dressing) {
        let is_new = self.imp().drawing.borrow().session.dressing() != Some(changed);
        if is_new {
            self.dress(Some(changed.clone()));
            self.remember_backdrop(changed);
        }
    }

    fn style_event(&self, event: StyleEvent) {
        let Some(current) = self.imp().drawing.borrow().session.dressing().cloned() else {
            return;
        };
        let styled = match event {
            StyleEvent::Chosen(style) => {
                let pictures = self.imp().offered_pictures.borrow().clone();
                Some(style.applied_to(&current, &self.gradients(), &pictures))
            }
            StyleEvent::OwnChosen(name) => {
                self.saved_styles()
                    .applied_to(&name, &current, &self.gradients())
            }
            StyleEvent::KeepWanted => {
                self.ask_for_a_style_name();
                None
            }
            StyleEvent::ForgetWanted(name) => {
                self.ask_before_forgetting_a_style(&name);
                None
            }
        };
        if let Some(styled) = styled {
            self.restyle(&styled);
        }
    }

    fn saved_styles(&self) -> SavedStyles {
        let settings = self.imp().backdrop_settings.borrow();
        settings
            .as_ref()
            .map_or_else(SavedStyles::default, |settings| {
                SavedStyles::from_text(&settings.string(settings::EDITOR_BACKDROP_STYLES))
            })
    }

    pub(super) fn change_styles(&self, change: impl FnOnce(&mut SavedStyles)) {
        let mut styles = self.saved_styles();
        change(&mut styles);
        if let Some(settings) = self.imp().backdrop_settings.borrow().as_ref() {
            let _ = settings.set_string(settings::EDITOR_BACKDROP_STYLES, &styles.to_text());
        }
        self.show_backdrop_settings();
    }

    fn ask_for_a_style_name(&self) {
        let follows_the_image = self
            .remembered_dressing()
            .is_some_and(|memory| memory.follows_the_image());
        backdrop_styles::ask_for_a_name(
            self,
            self.saved_styles(),
            follows_the_image,
            glib::clone!(
                #[weak(rename_to = editor)]
                self,
                move |name, same_background| editor.keep_style(name, same_background)
            ),
        );
    }

    fn remembered_dressing(&self) -> Option<DressingMemory> {
        let current = self.imp().drawing.borrow().session.dressing().cloned()?;
        if current.background_companion().is_some() {
            return None;
        }
        Some(DressingMemory::of(&current, &self.gradients()))
    }

    pub(super) fn keep_style(&self, name: &str, same_background: bool) {
        let current = self.imp().drawing.borrow().session.dressing().cloned();
        if let Some(current) = current {
            let memory = DressingMemory::of(&current, &self.gradients());
            let kept = if same_background {
                memory.with_the_same_background()
            } else {
                memory
            };
            self.change_styles(|styles| {
                styles.keep(name, kept);
            });
        }
    }

    fn ask_before_forgetting_a_style(&self, name: &str) {
        let unwanted = name.to_owned();
        backdrop_styles::ask_before_forgetting(
            self,
            name,
            glib::clone!(
                #[weak(rename_to = editor)]
                self,
                move || editor.change_styles(|styles| styles.forget(&unwanted))
            ),
        );
    }

    fn surprise(&self) {
        let (current, capture) = {
            let drawing = self.imp().drawing.borrow();
            let natural = self.imp().image_size.get();
            let capture = drawing
                .session
                .crop()
                .map_or(natural, |crop| (crop.width, crop.height));
            (drawing.session.dressing().cloned(), capture)
        };
        let Some(current) = current else {
            return;
        };
        let pictures = self.imp().offered_pictures.borrow().clone();
        self.restyle(&surprising_dressing(
            &current,
            &self.gradients(),
            &pictures,
            &CaptureFrame::suited_to(capture.0, capture.1),
            |count| {
                let drawn = usize::try_from(glib::random_int()).unwrap_or(0);
                drawn % count.max(1)
            },
        ));
    }

    pub(super) fn backdrop_event(&self, event: BackdropEvent) {
        let session_of = |work: fn(&mut EditSession)| {
            work(&mut self.imp().drawing.borrow_mut().session);
        };
        if !event.belongs_to_a_series() {
            session_of(EditSession::end_option_series);
        }
        self.stop_expecting_pictures_replaced_by(&event);
        match event {
            BackdropEvent::Changed(BackdropChange::Layout(layout))
                if layout != CaptureLayout::One && !self.has_a_second_capture() =>
            {
                self.ask_for_a_picture(PictureUse::Second(layout));
            }
            BackdropEvent::Changed(change) => self.change_backdrop(change),
            BackdropEvent::SeriesBegin => session_of(EditSession::begin_option_series),
            BackdropEvent::SeriesEnd => session_of(EditSession::end_option_series),
            BackdropEvent::PictureWanted => self.ask_for_a_picture(PictureUse::Background),
            BackdropEvent::SecondWanted => {
                let layout = self
                    .imp()
                    .drawing
                    .borrow()
                    .session
                    .dressing()
                    .map_or(CaptureLayout::One, |dressing| dressing.layout);
                self.ask_for_a_picture(PictureUse::Second(layout));
            }
            BackdropEvent::SurpriseWanted => self.surprise(),
            BackdropEvent::Style(event) => self.style_event(event),
            BackdropEvent::Removed => {
                self.dress(None);
                self.choose_tool(EditorTool::Select);
            }
        }
    }

    fn stop_expecting_pictures_replaced_by(&self, event: &BackdropEvent) {
        let replaced: &[PictureUse] = match event {
            BackdropEvent::Changed(BackdropChange::Background(_))
            | BackdropEvent::SurpriseWanted
            | BackdropEvent::Style(StyleEvent::Chosen(_) | StyleEvent::OwnChosen(_)) => {
                &[PictureUse::Background]
            }
            BackdropEvent::Removed => &[
                PictureUse::Background,
                PictureUse::Second(CaptureLayout::One),
            ],
            _ => &[],
        };
        for usage in replaced {
            if let Some(last) = self.last_request(*usage) {
                last.set(last.get().wrapping_add(1));
            }
        }
    }

    fn change_as_its_own_step(&self, change: BackdropChange) {
        let settle = || {
            let imp = self.imp();
            if imp.active_tool.get() == EditorTool::Backdrop {
                imp.drawing.borrow_mut().session.settle_open_gesture();
            }
        };
        settle();
        self.change_backdrop(change);
        settle();
    }

    fn has_a_second_capture(&self) -> bool {
        self.imp()
            .drawing
            .borrow()
            .session
            .dressing()
            .is_some_and(|dressing| dressing.second.is_some())
    }

    pub(super) fn ask_for_a_picture(&self, usage: PictureUse) {
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = editor)]
            self,
            move || {
                editor.show_backdrop_settings();
                if let Some(on_wanted) = editor.imp().on_picture_wanted.borrow().as_ref() {
                    on_wanted(usage);
                }
            }
        ));
    }

    pub fn expect_picture(&self, usage: PictureUse) -> ExpectedPicture {
        let imp = self.imp();
        imp.pending_pictures.set(imp.pending_pictures.get() + 1);
        self.show_pending_pictures();
        let number = self.last_request(usage).map_or(0, |last| {
            last.set(last.get().wrapping_add(1));
            last.get()
        });
        ExpectedPicture {
            usage,
            number,
            image: self.shown_picture(),
            name: String::new(),
        }
    }

    pub fn picture_settled(&self) {
        let imp = self.imp();
        imp.pending_pictures
            .set(imp.pending_pictures.get().saturating_sub(1));
        self.show_pending_pictures();
    }

    pub(super) async fn wait_for_pictures(&self) {
        while self.imp().pending_pictures.get() > 0 {
            glib::timeout_future(PICTURE_CHECK).await;
        }
    }

    fn is_busy_with_something_unfinished(&self) -> bool {
        let imp = self.imp();
        let is_leaving = imp.saving.get() || imp.is_sending_the_image.get();
        self.is_in_a_gesture()
            || (!is_leaving && (imp.text_edit.get().is_some() || self.is_cropping()))
    }

    fn is_in_a_gesture(&self) -> bool {
        let drawing = self.imp().drawing.borrow();
        let is_framing = drawing
            .crop_editor
            .as_ref()
            .is_some_and(|crop| self.is_cropping() && crop.is_active());
        drawing.interaction.is_active() || is_framing
    }

    async fn wait_for_the_gesture(&self) {
        while self.is_busy_with_something_unfinished() {
            glib::timeout_future(PICTURE_CHECK).await;
        }
    }

    fn show_pending_pictures(&self) {
        if let Some(panel) = self.imp().backdrop_panel.borrow().as_ref() {
            panel.show_busy(self.imp().pending_pictures.get() > 0);
        }
    }

    fn last_request(&self, usage: PictureUse) -> Option<&Cell<u32>> {
        match usage {
            PictureUse::Background => Some(&self.imp().background_request),
            PictureUse::Second(_) => Some(&self.imp().second_request),
            PictureUse::Placed => None,
        }
    }

    fn is_still_expected(&self, expected: &ExpectedPicture) -> bool {
        self.shown_picture() == expected.image
            && self
                .last_request(expected.usage)
                .is_none_or(|last| last.get() == expected.number)
    }

    pub async fn use_picture(&self, texture: &gdk::Texture, expected: &ExpectedPicture) -> bool {
        match expected.usage {
            PictureUse::Background => self.use_as_background(texture, expected).await,
            PictureUse::Second(layout) => self.use_as_second(texture, layout, expected).await,
            PictureUse::Placed => self.place_on_the_image(texture, expected).await,
        }
    }

    async fn place_on_the_image(&self, texture: &gdk::Texture, expected: &ExpectedPicture) -> bool {
        let Some(picture) = HeldPicture::second_from(texture).await else {
            return false;
        };
        self.wait_for_the_gesture().await;
        if !self.is_still_expected(expected) {
            return true;
        }
        let imp = self.imp();
        self.commit_text();
        if imp.active_tool.get() != EditorTool::Select {
            self.choose_tool(EditorTool::Select);
        }
        let (width, height) = (picture.texture.width(), picture.texture.height());
        let file = picture.companion;
        self.hold_picture(picture);
        {
            let mut drawing = imp.drawing.borrow_mut();
            let area = visible_area(imp.image_size.get(), drawing.session.crop());
            let canvas = drawing.session.canvas().unwrap_or(area);
            let place = place_for_a_picture(side_of(width), side_of(height), area);
            let place = centered_in(canvas, place);
            let shape = Shape::of_a_picture(file, place);
            drawing
                .session
                .place(&shape, &expected.name, DUPLICATE_OFFSET);
        }
        self.after_edit();
        true
    }

    async fn use_as_second(
        &self,
        texture: &gdk::Texture,
        layout: CaptureLayout,
        expected: &ExpectedPicture,
    ) -> bool {
        let Some(picture) = HeldPicture::second_from(texture).await else {
            return false;
        };
        self.wait_for_the_gesture().await;
        if self.is_still_expected(expected) {
            let current = self.imp().drawing.borrow().session.dressing().cloned();
            let layout = current
                .filter(|dressing| dressing.second.is_some())
                .map_or(layout, |dressing| dressing.layout);
            let file = picture.companion;
            self.hold_picture(picture);
            self.change_as_its_own_step(BackdropChange::Second { file, layout });
        }
        true
    }

    async fn use_as_background(&self, texture: &gdk::Texture, expected: &ExpectedPicture) -> bool {
        let Some((picture, tint)) = HeldPicture::background_from(texture).await else {
            return false;
        };
        self.wait_for_the_gesture().await;
        if self.is_still_expected(expected) {
            let background = Background::Picture {
                file: picture.companion,
                tint,
            };
            self.hold_picture(picture);
            self.offer_picture(background);
            self.change_as_its_own_step(BackdropChange::Background(background));
        }
        true
    }

    fn hold_picture(&self, picture: HeldPicture) {
        self.imp().companions.borrow_mut().hold(picture);
        self.share_the_proportions();
    }

    pub(super) fn share_the_proportions(&self) {
        let imp = self.imp();
        let proportions = imp.companions.borrow().proportions();
        imp.drawing
            .borrow_mut()
            .session
            .know_proportions(proportions);
    }

    fn offer_picture(&self, background: Background) {
        let mut offered = self.imp().offered_pictures.borrow_mut();
        offered.retain(|other| *other != background);
        offered.insert(0, background);
        offered.truncate(MOST_OFFERED_PICTURES);
    }

    pub(super) fn hold_companions(&self, companions: CompanionPictures) {
        let imp = self.imp();
        self.forget_companions();
        imp.companions.replace(companions);
        self.share_the_proportions();
        self.offer_the_current_picture();
    }

    pub(super) fn offer_the_current_picture(&self) {
        let current = self.imp().drawing.borrow().session.dressing().cloned();
        if let Some(dressing) = current.filter(|current| current.background_companion().is_some()) {
            self.offer_picture(dressing.background);
        }
    }

    pub(super) fn forget_companions(&self) {
        let imp = self.imp();
        imp.companions.take();
        imp.offered_pictures.take();
        imp.blurred_capture.take();
        if let Some(panel) = imp.backdrop_panel.borrow().as_ref() {
            panel.forget_pictures();
        }
    }

    fn offered_pictures(&self) -> Vec<(Background, gdk::Texture)> {
        let companions = self.imp().companions.borrow();
        self.imp()
            .offered_pictures
            .borrow()
            .iter()
            .filter_map(|background| match background {
                Background::Picture { file, .. } => {
                    Some((*background, companions.texture_of(*file)?.clone()))
                }
                _ => None,
            })
            .collect()
    }

    fn blurred_background(&self) -> Option<gdk::Texture> {
        let imp = self.imp();
        let known = {
            let drawing = imp.drawing.borrow();
            imp.blurred_capture
                .borrow()
                .as_ref()
                .map(|(document, texture)| {
                    let is_current = document.same_masks_as(drawing.session.document());
                    (texture.clone(), is_current)
                })
        };
        match known {
            Some((texture, is_current)) => {
                if !is_current {
                    self.renew_blur_later();
                }
                Some(texture)
            }
            None => self.renew_blur(),
        }
    }

    pub(super) fn renew_blur(&self) -> Option<gdk::Texture> {
        let imp = self.imp();
        let (document, flat) = {
            let drawing = imp.drawing.borrow();
            let masks = drawing.session.document().only_masks();
            let flat = drawing.session.straightened_document();
            let flat = flat.unwrap_or_else(|| masks.clone());
            (masks, flat)
        };
        let context = self.pango_context();
        let texture = self
            .with_backdrop(|backdrop| annotation_export::blurred_capture(backdrop, &flat, &context))
            .flatten()?;
        imp.blurred_capture
            .replace(Some((document, texture.clone())));
        imp.pixel_cache.forget_the_tiles();
        Some(texture)
    }

    fn renew_blur_later(&self) {
        if self.imp().blur_pending.replace(true) {
            return;
        }
        glib::timeout_add_local_once(
            BLUR_DELAY,
            glib::clone!(
                #[weak(rename_to = editor)]
                self,
                move || {
                    editor.imp().blur_pending.set(false);
                    if editor.imp().zoom_view.texture().is_some() {
                        editor.renew_blur();
                        editor.imp().zoom_view.queue_draw();
                    }
                }
            ),
        );
    }

    pub(super) fn handle_backdrop_pointer(&self, event: PointerEvent) -> bool {
        match event {
            PointerEvent::Press(point) => {
                let touches_an_annotation = !self
                    .imp()
                    .drawing
                    .borrow()
                    .session
                    .objects_at(image_point(point), self.reach())
                    .is_empty();
                if touches_an_annotation {
                    let is_compact = self.compact();
                    self.imp().keeps_the_canvas.set(is_compact);
                    if is_compact {
                        self.imp().bottom_sheet.set_open(false);
                    }
                    self.choose_tool(EditorTool::Select);
                    let claimed = self.handle_object_pointer(event);
                    if !claimed {
                        self.give_the_canvas_its_room_back();
                    }
                    return claimed;
                }
                self.imp().bottom_sheet.set_open(false);
                false
            }
            PointerEvent::Hover(point) => {
                let imp = self.imp();
                let kind = {
                    let drawing = imp.drawing.borrow();
                    drawing.interaction.cursor(
                        &drawing.session,
                        Tool::Select,
                        image_point(point),
                        self.reach(),
                    )
                };
                imp.zoom_view.set_cursor_override(cursor_name(kind));
                false
            }
            _ => false,
        }
    }

    pub(super) fn hide_backdrop(&self, hidden: bool) {
        let current = self.imp().drawing.borrow().session.dressing().cloned();
        if let Some(current) = current {
            self.dress(Some(current.with_hidden(hidden)));
        }
    }

    pub(super) fn backdrop_state(&self) -> BackdropState {
        match self.imp().drawing.borrow().session.dressing() {
            None => BackdropState::Absent,
            Some(dressing) if dressing.hidden => BackdropState::Hidden,
            Some(_) => BackdropState::Shown,
        }
    }

    pub(super) fn show_backdrop_settings(&self) {
        let imp = self.imp();
        let is_open = imp.active_tool.get() == EditorTool::Backdrop;
        let panel = imp.backdrop_panel.borrow();
        let Some(panel) = panel.as_ref() else {
            return;
        };
        panel.widget().set_visible(is_open);
        if !is_open {
            return;
        }
        let (dressing, capture, (width, height)) = {
            let drawing = imp.drawing.borrow();
            let natural = imp.image_size.get();
            (
                drawing.session.dressing().cloned(),
                drawing
                    .session
                    .crop()
                    .map_or(natural, |crop| (crop.width, crop.height)),
                drawing.session.document().final_size(natural),
            )
        };
        if let Some(dressing) = dressing {
            let size = gettext("{width} × {height} px")
                .replace("{width}", &width.to_string())
                .replace("{height}", &height.to_string());
            panel.show(
                &dressing,
                &Offered {
                    gradients: &self.gradients(),
                    pictures: &self.offered_pictures(),
                    takes_two: two_captures_fit(capture.0, capture.1),
                    styles: &self.saved_styles(),
                },
                &size,
            );
        }
    }

    pub(super) fn framing(&self) -> Option<Framing> {
        let imp = self.imp();
        let drawing = imp.drawing.borrow();
        if drawing.crop_editor.is_some() {
            return None;
        }
        let crop = drawing.session.crop();
        let dressing = drawing.session.document().shown_dressing();
        if crop.is_none() && dressing.is_none() {
            return None;
        }
        let shown = visible_area(imp.image_size.get(), crop);
        let shown = Area {
            x: f64::from(shown.x),
            y: f64::from(shown.y),
            width: f64::from(shown.width),
            height: f64::from(shown.height),
        };
        let mut framing = Framing {
            canvas: shown,
            shown,
            around: Edges::default(),
            top_radius: 0.0,
            radius: 0.0,
            tilt: 0.0,
        };
        if let Some(dressing) = dressing {
            let (width, height) =
                crop.map_or(imp.image_size.get(), |crop| (crop.width, crop.height));
            let frame = dressing.frame(width, height);
            framing.tilt = frame.tilt;
            framing.radius = frame.radius;
            framing.top_radius = frame.top_radius;
            framing.around = frame.around;
            framing.canvas = Area {
                x: shown.x - f64::from(frame.left),
                y: shown.y - f64::from(frame.top),
                width: f64::from(frame.width),
                height: f64::from(frame.height),
            };
        }
        Some(framing)
    }

    pub(super) fn dressed(&self, document: &AnnotationDocument) -> Option<Dressed> {
        let imp = self.imp();
        let dressing = document.shown_dressing()?;
        let (width, height) = document
            .crop
            .map_or(imp.image_size.get(), |crop| (crop.width, crop.height));
        let paint = if dressing.background == Background::Blur {
            self.blurred_background().map_or(
                Paint::Plain(Background::Color {
                    color: PENDING_BLUR,
                }),
                Paint::Picture,
            )
        } else {
            annotation_export::paint_of(dressing, &imp.companions.borrow())
        };
        Some(Dressed {
            paint,
            style: dressing.frame,
            frame: dressing.frame(width, height),
            second: annotation_export::second_of(dressing, &imp.companions.borrow()),
        })
    }

    fn draw_backdrop(
        &self,
        snapshot: &gtk::Snapshot,
        canvas: &graphene::Rect,
        shown: &gsk::RoundedRect,
        zoom: f64,
    ) {
        let imp = self.imp();
        let drawing = imp.drawing.borrow();
        if drawing.crop_editor.is_some() {
            return;
        }
        let document = drawing.session.document();
        let Some(dressed) = self.dressed(document) else {
            return;
        };
        if matches!(dressed.paint, Paint::Plain(Background::Transparent)) {
            append_checks(snapshot, canvas);
        }
        let renderer = self.native().and_then(|native| native.renderer());
        annotation_export::append_backdrop(
            snapshot,
            &dressed,
            canvas,
            shown.bounds(),
            point_to_f32(zoom),
            renderer
                .as_ref()
                .and_then(|renderer| Sight::of(renderer, Some(*canvas))),
        );
    }
}
