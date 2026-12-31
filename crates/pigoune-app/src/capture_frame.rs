use gtk::prelude::*;
use gtk::{gdk, graphene, gsk};
use pigoune_core::annotations::{CaptureFrame, DressedFrame, Edges};

use crate::frame_pen::{Block, Pen};
use crate::{
    frame_apps, frame_boards, frame_devices, frame_effects, frame_paper, frame_screens,
    frame_windows,
};

const MISSING_CAPTURE: gdk::RGBA = gdk::RGBA::new(0.871, 0.871, 0.875, 1.0);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thickness {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Thickness {
    pub fn scaled(edges: Edges, scale: f32) -> Self {
        Self {
            left: length(edges.left) * scale,
            top: length(edges.top) * scale,
            right: length(edges.right) * scale,
            bottom: length(edges.bottom) * scale,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub capture: Block,
    pub around: Thickness,
    pub unit: f32,
    pub top_radius: f32,
    pub radius: f32,
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "lengths inside an image fit easily in f32"
)]
fn length(value: f64) -> f32 {
    value as f32
}

impl Placement {
    pub fn new(frame: &DressedFrame, capture: &graphene::Rect, scale: f32) -> Self {
        Self {
            capture: Block::new(capture.x(), capture.y(), capture.width(), capture.height()),
            around: Thickness::scaled(frame.around, scale),
            unit: length(frame.unit) * scale,
            top_radius: length(frame.top_radius) * scale,
            radius: length(frame.radius) * scale,
        }
    }

    pub fn card(&self) -> Block {
        let (capture, around) = (self.capture, self.around);
        Block::new(
            capture.x - around.left,
            capture.y - around.top,
            capture.width + around.left + around.right,
            capture.height + around.top + around.bottom,
        )
    }

    pub fn outline(&self) -> gsk::RoundedRect {
        capture_outline(self.capture.rect(), self.top_radius, self.radius)
    }
}

pub fn capture_outline(capture: graphene::Rect, top_radius: f32, radius: f32) -> gsk::RoundedRect {
    let above = graphene::Size::new(top_radius, top_radius);
    let below = graphene::Size::new(radius, radius);
    gsk::RoundedRect::new(capture, above, above, below, below)
}

fn casting_shadow(frame: CaptureFrame, placement: &Placement) -> Vec<gsk::RoundedRect> {
    let unit = placement.unit;
    let card = placement.card();
    match frame {
        CaptureFrame::None
        | CaptureFrame::Glass
        | CaptureFrame::Stack
        | CaptureFrame::Viewfinder => vec![placement.capture.rounded(placement.radius)],
        CaptureFrame::DoubleOutline => vec![
            placement
                .capture
                .enlarged(unit * 0.8)
                .rounded(placement.radius + unit * 0.8),
        ],
        CaptureFrame::Window
        | CaptureFrame::Browser
        | CaptureFrame::DarkWindow
        | CaptureFrame::DarkBrowser
        | CaptureFrame::GnomeWindow
        | CaptureFrame::TabbedBrowser => vec![card.rounded(placement.radius)],
        CaptureFrame::Laptop => vec![
            frame_devices::lid(placement).rounded(unit * 1.9),
            frame_devices::keyboard_outline(placement),
        ],
        CaptureFrame::Desktop => vec![
            frame_devices::display(placement).rounded(unit * 1.4),
            frame_devices::foot(placement).rounded(unit * 0.8),
        ],
        CaptureFrame::Tablet => vec![card.rounded(unit * 4.0)],
        CaptureFrame::Phone => vec![frame_devices::phone_body(placement).rounded(unit * 5.4)],
        CaptureFrame::TapedPaper => vec![frame_paper::sheet(placement).rounded(unit * 0.2)],
        CaptureFrame::Notebook => vec![frame_paper::page(placement).rounded(unit * 0.9)],
        CaptureFrame::Stamp => vec![card.enlarged(-unit).rounded(0.0)],
        CaptureFrame::Terminal => vec![card.rounded(unit * 1.2)],
        CaptureFrame::InstantPhoto => vec![card.rounded(unit * 0.6)],
        CaptureFrame::Retro | CaptureFrame::Painting | CaptureFrame::Film => {
            vec![card.rounded(unit * 0.4)]
        }
        CaptureFrame::CodeEditor => vec![card.rounded(unit * frame_apps::CODE_CORNERS)],
        CaptureFrame::VideoPlayer => vec![card.rounded(placement.top_radius)],
        CaptureFrame::SketchedWindow => {
            vec![frame_apps::sketched_sheet(placement).rounded(unit * frame_apps::SKETCH_CORNERS)]
        }
        CaptureFrame::Television => {
            vec![frame_screens::cabinet(placement).rounded(unit * frame_screens::CABINET_CORNERS)]
        }
        CaptureFrame::Console => vec![card.rounded(frame_screens::console_corners(placement))],
        CaptureFrame::ProjectionScreen => vec![
            frame_screens::case(placement).rounded(unit * frame_screens::CASE_CORNERS),
            frame_screens::canvas(placement).rounded(0.0),
        ],
        CaptureFrame::CorkBoard => vec![card.rounded(unit * frame_boards::CORK_CORNERS)],
        CaptureFrame::Chalkboard => vec![
            frame_boards::board(placement).rounded(unit * frame_boards::BOARD_CORNERS),
            frame_boards::ledge(placement).rounded(unit * frame_boards::LEDGE_CORNERS),
        ],
        CaptureFrame::Folder => {
            vec![frame_boards::folder_front(placement).rounded(unit * frame_boards::FOLDER_CORNERS)]
        }
        CaptureFrame::Neon => vec![card.rounded(unit * frame_effects::NEON_CORNERS)],
        CaptureFrame::Comic => vec![frame_effects::comic_box(placement).rounded(unit * 0.4)],
    }
}

pub fn append_frame(
    snapshot: &gtk::Snapshot,
    frame: CaptureFrame,
    placement: &Placement,
    cast_shadow: impl Fn(&gsk::RoundedRect),
) {
    let pen = Pen { snapshot };
    append_behind(&pen, frame, placement);
    for outline in casting_shadow(frame, placement) {
        cast_shadow(&outline);
    }
    append_body(&pen, frame, placement);
}

fn append_behind(pen: &Pen, frame: CaptureFrame, placement: &Placement) {
    match frame {
        CaptureFrame::Glass => frame_effects::glass(pen, placement),
        CaptureFrame::DoubleOutline => frame_effects::outer_outline(pen, placement),
        CaptureFrame::Stack => frame_effects::stack(pen, placement),
        CaptureFrame::Viewfinder => frame_effects::viewfinder(pen, placement),
        _ => {}
    }
}

fn append_body(pen: &Pen, frame: CaptureFrame, placement: &Placement) {
    use frame_windows::{DAY, NIGHT};
    match frame {
        CaptureFrame::None
        | CaptureFrame::Glass
        | CaptureFrame::Stack
        | CaptureFrame::Viewfinder => {}
        CaptureFrame::Window => frame_windows::window(pen, placement, &DAY, false),
        CaptureFrame::Browser => frame_windows::window(pen, placement, &DAY, true),
        CaptureFrame::DarkWindow => frame_windows::window(pen, placement, &NIGHT, false),
        CaptureFrame::DarkBrowser => frame_windows::window(pen, placement, &NIGHT, true),
        CaptureFrame::GnomeWindow => frame_windows::gnome(pen, placement),
        CaptureFrame::TabbedBrowser => frame_windows::tabs(pen, placement),
        CaptureFrame::Terminal => frame_windows::terminal(pen, placement),
        CaptureFrame::Retro => frame_windows::retro(pen, placement),
        CaptureFrame::Laptop => frame_devices::laptop(pen, placement),
        CaptureFrame::Desktop => frame_devices::desktop(pen, placement),
        CaptureFrame::Tablet => frame_devices::tablet(pen, placement),
        CaptureFrame::Phone => frame_devices::phone(pen, placement),
        CaptureFrame::InstantPhoto => frame_paper::instant_photo(pen, placement),
        CaptureFrame::TapedPaper => frame_paper::taped_paper(pen, placement),
        CaptureFrame::Painting => frame_paper::painting(pen, placement),
        CaptureFrame::Notebook => frame_paper::notebook(pen, placement),
        CaptureFrame::Film => frame_paper::film(pen, placement),
        CaptureFrame::Stamp => frame_paper::stamp(pen, placement),
        CaptureFrame::DoubleOutline => frame_effects::inner_outline(pen, placement),
        CaptureFrame::CodeEditor => frame_apps::code_editor(pen, placement),
        CaptureFrame::VideoPlayer => frame_apps::video_player(pen, placement),
        CaptureFrame::SketchedWindow => frame_apps::sketched_window(pen, placement),
        CaptureFrame::Television => frame_screens::television(pen, placement),
        CaptureFrame::Console => frame_screens::console(pen, placement),
        CaptureFrame::ProjectionScreen => frame_screens::projection_screen(pen, placement),
        CaptureFrame::CorkBoard => frame_boards::cork_board(pen, placement),
        CaptureFrame::Chalkboard => frame_boards::chalkboard(pen, placement),
        CaptureFrame::Folder => frame_boards::folder(pen, placement),
        CaptureFrame::Neon => frame_effects::neon(pen, placement),
        CaptureFrame::Comic => frame_effects::comic(pen, placement),
    }
}

pub fn turn(snapshot: &gtk::Snapshot, card: &graphene::Rect, degrees: f32) {
    if degrees == 0.0 {
        return;
    }
    let middle = card.center();
    snapshot.translate(&middle);
    snapshot.rotate(degrees);
    snapshot.translate(&graphene::Point::new(-middle.x(), -middle.y()));
}

pub fn append_filled(
    snapshot: &gtk::Snapshot,
    area: &graphene::Rect,
    texture: Option<&gdk::Texture>,
    filter: gsk::ScalingFilter,
) {
    let Some(texture) = texture else {
        snapshot.append_color(&MISSING_CAPTURE, area);
        return;
    };
    let (width, height) = (side(texture.width()), side(texture.height()));
    let scale = (area.width() / width).max(area.height() / height);
    snapshot.append_scaled_texture(
        texture,
        filter,
        &graphene::Rect::new(area.x(), area.y(), width * scale, height * scale),
    );
}

fn side(length: i32) -> f32 {
    f32::from(i16::try_from(length).unwrap_or(i16::MAX)).max(1.0)
}
