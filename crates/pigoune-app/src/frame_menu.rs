use std::rc::Rc;

use adw::prelude::*;
use gettextrs::{gettext, pgettext};
use gtk::{gdk, glib, graphene, pango};
use pigoune_core::annotations::{Background, CaptureFrame, Dressing, FrameFamily};

use crate::capture_frame::{Placement, append_frame};
use crate::frame_pen::{Block, Pen, Tone};
use crate::zoom_view::push_outline;

const CHECKMARK_ICON: &str = "object-select-symbolic";
const COLUMNS: usize = 3;
const SPACING: i32 = 4;
const INSET: i32 = 6;
const TALLEST_MENU: i32 = 420;
const PREVIEW_WIDTH: i32 = 84;
const PREVIEW_HEIGHT: i32 = 63;
const LONGEST_NAME: i32 = 18;
const DRAWN_WIDTH: f32 = 256.0;
const DRAWN_HEIGHT: f32 = 192.0;
const WIDE_SAMPLE: (u16, u16) = (1600, 1000);
const TALL_SAMPLE: (u16, u16) = (900, 1800);
const SAMPLE_MARGIN: u32 = 6;
const SAMPLE_CORNERS: u32 = 15;
const GROUND: (Tone, Tone) = (Tone::new(141, 182, 234), Tone::new(77, 127, 196));
const SKY: Tone = Tone::new(255, 192, 143);
const HILLS: Tone = Tone::new(184, 97, 107);
const CARDS: [Tone; 3] = [
    Tone::new(156, 201, 186),
    Tone::new(238, 195, 125),
    Tone::new(165, 192, 228),
];

type Chosen = Rc<dyn Fn(CaptureFrame)>;

pub struct FrameMenu {
    row: adw::ActionRow,
    name: gtk::Label,
    tiles: Vec<(CaptureFrame, gtk::ToggleButton)>,
}

pub fn name_of(frame: CaptureFrame) -> String {
    match frame {
        CaptureFrame::None => gettext("No Frame"),
        CaptureFrame::Window => gettext("Window"),
        CaptureFrame::Browser => gettext("Browser"),
        CaptureFrame::DarkWindow => gettext("Dark Window"),
        CaptureFrame::DarkBrowser => gettext("Dark Browser"),
        CaptureFrame::GnomeWindow => gettext("GNOME Window"),
        CaptureFrame::TabbedBrowser => gettext("Browser with Tabs"),
        CaptureFrame::Terminal => gettext("Terminal"),
        CaptureFrame::Retro => pgettext("frame around a screenshot", "Retro"),
        CaptureFrame::Laptop => gettext("Laptop"),
        CaptureFrame::Desktop => gettext("Desktop Display"),
        CaptureFrame::Tablet => gettext("Tablet"),
        CaptureFrame::Phone => gettext("Phone"),
        CaptureFrame::InstantPhoto => gettext("Instant Photo"),
        CaptureFrame::TapedPaper => gettext("Taped Paper"),
        CaptureFrame::Painting => gettext("Picture Frame"),
        CaptureFrame::Notebook => gettext("Spiral Notebook"),
        CaptureFrame::Film => gettext("Film Strip"),
        CaptureFrame::Stamp => gettext("Postage Stamp"),
        CaptureFrame::Glass => pgettext("frame around a screenshot", "Glass"),
        CaptureFrame::DoubleOutline => gettext("Double Outline"),
        CaptureFrame::Stack => gettext("Stack of Cards"),
        CaptureFrame::Viewfinder => gettext("Viewfinder"),
        CaptureFrame::CodeEditor => gettext("Code Editor"),
        CaptureFrame::VideoPlayer => gettext("Video Player"),
        CaptureFrame::SketchedWindow => gettext("Sketched Window"),
        CaptureFrame::Television => gettext("Retro Television"),
        CaptureFrame::Console => gettext("Handheld Console"),
        CaptureFrame::ProjectionScreen => gettext("Projection Screen"),
        CaptureFrame::CorkBoard => gettext("Cork Board"),
        CaptureFrame::Chalkboard => gettext("Chalkboard"),
        CaptureFrame::Folder => gettext("Cardboard Folder"),
        CaptureFrame::Neon => pgettext("frame around a screenshot", "Neon"),
        CaptureFrame::Comic => pgettext("frame around a screenshot", "Comic"),
    }
}

fn name_of_family(family: FrameFamily) -> String {
    match family {
        FrameFamily::Windows => pgettext("frames around a screenshot", "Windows"),
        FrameFamily::Devices => pgettext("frames around a screenshot", "Devices"),
        FrameFamily::Paper => gettext("Paper and Objects"),
        FrameFamily::Effects => pgettext("frames around a screenshot", "Effects"),
    }
}

fn preview_of(frame: CaptureFrame) -> Option<gdk::Paintable> {
    let (width, height) = if frame == CaptureFrame::Phone {
        TALL_SAMPLE
    } else {
        WIDE_SAMPLE
    };
    let dressed = Dressing::new(Background::Transparent, SAMPLE_MARGIN, SAMPLE_CORNERS, 0)
        .with_frame(frame)
        .frame(width.into(), height.into());
    let side = |length: u32| f32::from(u16::try_from(length).unwrap_or(u16::MAX)).max(1.0);
    let scale = (DRAWN_WIDTH / side(dressed.width)).min(DRAWN_HEIGHT / side(dressed.height));
    let capture = Block::new(
        (DRAWN_WIDTH - side(dressed.width) * scale) / 2.0 + side(dressed.left) * scale,
        (DRAWN_HEIGHT - side(dressed.height) * scale) / 2.0 + side(dressed.top) * scale,
        f32::from(width) * scale,
        f32::from(height) * scale,
    );
    let placement = Placement::new(&dressed, &capture.rect(), scale);
    let snapshot = gtk::Snapshot::new();
    let ground = Block::new(0.0, 0.0, DRAWN_WIDTH, DRAWN_HEIGHT);
    let pen = Pen {
        snapshot: &snapshot,
    };
    pen.gradient(ground, GROUND);
    append_frame(&snapshot, frame, &placement, |_| {});
    push_outline(&snapshot, &placement.outline());
    draw_sample(&pen, capture);
    snapshot.pop();
    snapshot.to_paintable(Some(&graphene::Size::new(DRAWN_WIDTH, DRAWN_HEIGHT)))
}

fn draw_sample(pen: &Pen, capture: Block) {
    let Block {
        x,
        y,
        width,
        height,
    } = capture;
    let is_upright = height > width;
    let gap = width.min(height) * 0.09;
    let inner = width - gap * 2.0;
    pen.fill(capture, 0.0, Tone::WHITE);
    let sky = Block::new(x + gap, y + gap, inner, height * 0.42);
    pen.fill(sky, gap * 0.3, SKY);
    pen.fill(
        Block::new(sky.x, sky.y + sky.height * 0.6, inner, sky.height * 0.4),
        gap * 0.3,
        HILLS,
    );
    let below = sky.y + sky.height + gap * 0.7;
    let room = y + height - gap - below;
    let mut start = (sky.x, below);
    for tone in CARDS {
        let card = if is_upright {
            Block::new(start.0, start.1, inner, (room - gap) / 3.0)
        } else {
            Block::new(start.0, start.1, (inner - gap) / 3.0, room)
        };
        pen.fill(card, gap * 0.3, tone);
        if is_upright {
            start.1 += card.height + gap / 2.0;
        } else {
            start.0 += card.width + gap / 2.0;
        }
    }
}

fn show_the_check(button: &gtk::ToggleButton, overlay: &gtk::Overlay) {
    let check = gtk::Image::builder()
        .icon_name(CHECKMARK_ICON)
        .halign(gtk::Align::End)
        .valign(gtk::Align::Start)
        .can_target(false)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .css_classes(["frame-check"])
        .build();
    button
        .bind_property("active", &check, "visible")
        .sync_create()
        .build();
    overlay.add_overlay(&check);
}

fn bare_tile() -> gtk::ToggleButton {
    let name = gtk::Label::new(Some(&name_of(CaptureFrame::None)));
    let overlay = gtk::Overlay::builder().child(&name).build();
    let button = gtk::ToggleButton::builder()
        .child(&overlay)
        .css_classes(["flat", "frame-tile"])
        .build();
    show_the_check(&button, &overlay);
    button.update_relation(&[gtk::accessible::Relation::LabelledBy(&[name.upcast_ref()])]);
    button
}

fn leave_with_tab(popover: &gtk::Popover, button: &gtk::MenuButton) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        popover,
        #[weak]
        button,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, _| {
            let next = match key {
                gdk::Key::Tab => Some(gtk::DirectionType::TabForward),
                gdk::Key::ISO_Left_Tab => None,
                _ => return glib::Propagation::Proceed,
            };
            popover.popdown();
            button.grab_focus();
            if let (Some(direction), Some(root)) = (next, button.root()) {
                root.child_focus(direction);
            }
            glib::Propagation::Stop
        }
    ));
    popover.add_controller(keys);
}

fn tile(frame: CaptureFrame) -> gtk::ToggleButton {
    let picture = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Cover)
        .can_shrink(true)
        .width_request(PREVIEW_WIDTH)
        .height_request(PREVIEW_HEIGHT)
        .halign(gtk::Align::Center)
        .overflow(gtk::Overflow::Hidden)
        .css_classes(["frame-preview"])
        .build();
    picture.set_paintable(preview_of(frame).as_ref());
    let name = name_of(frame);
    let label = gtk::Label::builder()
        .label(&name)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .justify(gtk::Justification::Center)
        .max_width_chars(1)
        .hexpand(true)
        .css_classes(["caption"])
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, SPACING);
    let overlay = gtk::Overlay::builder()
        .child(&picture)
        .halign(gtk::Align::Center)
        .build();
    content.append(&overlay);
    content.append(&label);
    let button = gtk::ToggleButton::builder()
        .child(&content)
        .css_classes(["flat", "frame-tile"])
        .build();
    show_the_check(&button, &overlay);
    button.update_property(&[gtk::accessible::Property::Label(&name)]);
    button
}

fn heading(family: FrameFamily) -> gtk::Label {
    gtk::Label::builder()
        .label(name_of_family(family))
        .xalign(0.0)
        .margin_top(INSET)
        .margin_start(INSET)
        .accessible_role(gtk::AccessibleRole::Heading)
        .css_classes(["heading", "dim-label"])
        .build()
}

impl FrameMenu {
    pub fn new(chosen: &Chosen) -> Self {
        let none = bare_tile();
        let menu = gtk::Box::new(gtk::Orientation::Vertical, SPACING);
        menu.append(&none);
        let mut tiles = vec![(CaptureFrame::None, none)];
        for family in FrameFamily::ALL {
            menu.append(&heading(family));
            let grid = gtk::Box::new(gtk::Orientation::Vertical, SPACING);
            for frames in family.frames().chunks(COLUMNS) {
                let line = gtk::Box::new(gtk::Orientation::Horizontal, SPACING);
                line.set_homogeneous(true);
                for frame in frames {
                    let tile = tile(*frame);
                    tile.set_group(Some(&tiles[0].1));
                    line.append(&tile);
                    tiles.push((*frame, tile));
                }
                for _ in frames.len()..COLUMNS {
                    line.append(&gtk::Box::new(gtk::Orientation::Horizontal, 0));
                }
                grid.append(&line);
            }
            menu.append(&grid);
        }
        for (frame, tile) in &tiles {
            let (frame, chosen) = (*frame, chosen.clone());
            tile.connect_toggled(move |tile| {
                if tile.is_active() {
                    chosen(frame);
                }
            });
        }
        let name = gtk::Label::builder()
            .ellipsize(pango::EllipsizeMode::End)
            .max_width_chars(LONGEST_NAME)
            .build();
        let row = Self::row_opening(&menu, &name, &tiles);
        Self { row, name, tiles }
    }

    fn row_opening(
        menu: &gtk::Box,
        name: &gtk::Label,
        tiles: &[(CaptureFrame, gtk::ToggleButton)],
    ) -> adw::ActionRow {
        let title = pgettext("around a screenshot", "Frame");
        let viewport = gtk::Viewport::builder().child(menu).build();
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(TALLEST_MENU)
            .child(&viewport)
            .build();
        let popover = gtk::Popover::builder().child(&scroller).build();
        popover.add_css_class("frame-menu");
        popover.update_property(&[gtk::accessible::Property::Label(&title)]);
        let offered: Vec<_> = tiles.iter().map(|(_, tile)| tile.downgrade()).collect();
        popover.connect_map(move |_| {
            let shown = offered
                .iter()
                .filter_map(glib::WeakRef::upgrade)
                .find(gtk::ToggleButton::is_active);
            if let Some(shown) = shown {
                shown.grab_focus();
                glib::idle_add_local_once(glib::clone!(
                    #[weak]
                    viewport,
                    move || viewport.scroll_to(&shown, None)
                ));
            }
        });
        let button = gtk::MenuButton::builder()
            .child(name)
            .always_show_arrow(true)
            .popover(&popover)
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        leave_with_tab(&popover, &button);
        let row = adw::ActionRow::builder().title(&title).build();
        row.add_suffix(&button);
        row.set_activatable_widget(Some(&button));
        button.update_relation(&[gtk::accessible::Relation::LabelledBy(&[
            row.upcast_ref::<gtk::Widget>().upcast_ref(),
            name.upcast_ref(),
        ])]);
        row
    }

    pub fn row(&self) -> &adw::ActionRow {
        &self.row
    }

    pub fn show(&self, frame: CaptureFrame) {
        self.name.set_label(&name_of(frame));
        if let Some((_, tile)) = self.tiles.iter().find(|(offered, _)| *offered == frame) {
            tile.set_active(true);
        }
    }

    #[cfg(test)]
    pub fn tile_of(&self, frame: CaptureFrame) -> gtk::ToggleButton {
        self.tiles
            .iter()
            .find(|(offered, _)| *offered == frame)
            .map(|(_, tile)| tile.clone())
            .expect("every frame is offered")
    }

    #[cfg(test)]
    pub fn shown(&self) -> String {
        self.name.label().to_string()
    }

    #[cfg(test)]
    pub fn button(&self) -> gtk::MenuButton {
        self.name
            .ancestor(gtk::MenuButton::static_type())
            .and_downcast()
            .expect("the button that opens the menu")
    }
}
