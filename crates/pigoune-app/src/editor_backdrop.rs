use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::gettext;
use gtk::{gdk, gio, glib, graphene, gsk};
use pigoune_core::annotations::{
    Background, Dressing, DressingMemory, EditSession, MATCHED_GRADIENTS, matched_gradients,
};
use pigoune_core::dominant_colors;

use super::{PigouneEditor, image_point, point_to_f32, visible_area};
use crate::annotation_export;
use crate::asset_colors;
use crate::backdrop_panel::{BackdropChange, BackdropEvent, BackdropPanel};
use crate::editor_tool::EditorTool;
use crate::layers_panel::BackdropState;
use crate::settings;
use crate::zoom_view::{Area, Framing, PointerEvent};

const SMALLEST_CANVAS: i32 = 80;
const SAMPLE_SIDE: f32 = 96.0;
const CHECK_SIDE: f32 = 8.0;
const LIGHT_CHECK: gdk::RGBA = gdk::RGBA::new(1.0, 1.0, 1.0, 1.0);
const DARK_CHECK: gdk::RGBA = gdk::RGBA::new(0.835, 0.835, 0.855, 1.0);

type Gradients = [Background; MATCHED_GRADIENTS];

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
        self.place_divider_later();
        self.keep_canvas_above_the_sheet();
    }

    pub(super) fn keep_canvas_above_the_sheet(&self) {
        let imp = self.imp();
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
        let changed = change.applied_to(&current).within_limits();
        if changed != current {
            self.dress(Some(changed.clone()));
            self.remember_backdrop(&changed);
        }
    }

    pub(super) fn backdrop_event(&self, event: BackdropEvent) {
        let session_of = |work: fn(&mut EditSession)| {
            work(&mut self.imp().drawing.borrow_mut().session);
        };
        match event {
            BackdropEvent::Changed(change) => self.change_backdrop(change),
            BackdropEvent::SeriesBegin => session_of(EditSession::begin_option_series),
            BackdropEvent::SeriesEnd => session_of(EditSession::end_option_series),
            BackdropEvent::Removed => {
                self.dress(None);
                self.choose_tool(EditorTool::Select);
            }
        }
    }

    pub(super) fn handle_backdrop_pointer(&self, event: PointerEvent) -> bool {
        match event {
            PointerEvent::Press(point) => {
                let touched = !self
                    .imp()
                    .drawing
                    .borrow()
                    .session
                    .objects_at(image_point(point), self.reach())
                    .is_empty();
                if touched {
                    self.choose_tool(EditorTool::Select);
                    return self.handle_object_pointer(event);
                }
                self.imp().bottom_sheet.set_open(false);
                false
            }
            PointerEvent::Hover(_) => {
                self.imp().zoom_view.set_cursor_override(None);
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
        let (dressing, (width, height)) = {
            let drawing = imp.drawing.borrow();
            (
                drawing.session.dressing().cloned(),
                drawing.session.document().final_size(imp.image_size.get()),
            )
        };
        if let Some(dressing) = dressing {
            let size = gettext("{width} × {height} px")
                .replace("{width}", &width.to_string())
                .replace("{height}", &height.to_string());
            panel.show(&dressing, &self.gradients(), &size);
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
        let (margin, radius) = dressing.map_or((0.0, 0.0), |dressing| {
            let (width, height) =
                crop.map_or(imp.image_size.get(), |crop| (crop.width, crop.height));
            let frame = dressing.frame(width, height);
            (f64::from(frame.margin), frame.radius)
        });
        Some(Framing {
            canvas: Area {
                x: shown.x - margin,
                y: shown.y - margin,
                width: shown.width + margin * 2.0,
                height: shown.height + margin * 2.0,
            },
            shown,
            radius,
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
        let Some(dressing) = drawing.session.document().shown_dressing() else {
            return;
        };
        let crop = drawing.session.crop();
        let (width, height) = crop.map_or(imp.image_size.get(), |crop| (crop.width, crop.height));
        if dressing.background == Background::Transparent {
            append_checks(snapshot, canvas);
        }
        annotation_export::append_backdrop(
            snapshot,
            dressing.background,
            dressing.frame(width, height).shadow,
            canvas,
            shown,
            point_to_f32(zoom),
        );
    }
}
