use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use pigoune_core::AssetId;
use pigoune_core::annotations::{
    AnnotationDocument, AnnotationObject, Background, CaptureFrame, CaptureLayout, Color,
    Companion, CompanionFormat, Crop, Dressing, Geometry, Options, Point, Rect, Shape, Value,
    color_to_value, number_to_value,
};

use super::PigouneEditor;
use crate::editor_tool::EditorTool;
use crate::zoom_view::PointerEvent;

const SIZE: (i32, i32) = (400, 240);
const MARGIN: usize = 80;
const NAVY: Color = Color {
    r: 20,
    g: 30,
    b: 90,
    a: 255,
};
const RED: Color = Color {
    r: 230,
    g: 20,
    b: 20,
    a: 255,
};

struct Photo {
    width: usize,
    height: usize,
    stride: usize,
    data: Vec<u8>,
}

impl Photo {
    fn of(texture: &gdk::Texture) -> Self {
        let mut downloader = gdk::TextureDownloader::new(texture);
        downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
        let (bytes, stride) = downloader.download_bytes();
        Self {
            width: usize::try_from(texture.width()).expect("a width"),
            height: usize::try_from(texture.height()).expect("a height"),
            stride,
            data: bytes.to_vec(),
        }
    }

    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let index = y * self.stride + x * 4;
        [self.data[index], self.data[index + 1], self.data[index + 2]]
    }

    fn red_places(&self) -> Vec<(usize, usize)> {
        (0..self.height)
            .flat_map(|y| (0..self.width).map(move |x| (x, y)))
            .filter(|(x, y)| {
                let [red, green, blue] = self.at(*x, *y);
                red > 200 && green < 60 && blue < 60
            })
            .collect()
    }

    fn differences(&self, other: &Self) -> usize {
        assert_eq!((self.width, self.height), (other.width, other.height));
        (0..self.height)
            .flat_map(|y| (0..self.width).map(move |x| (x, y)))
            .filter(|(x, y)| {
                let pairs = self.at(*x, *y).into_iter().zip(other.at(*x, *y));
                pairs.into_iter().any(|(one, two)| one.abs_diff(two) > 24)
            })
            .count()
    }
}

fn settle() {
    let context = glib::MainContext::default();
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_millis(60) {
        context.iteration(false);
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
}

fn grey_picture() -> gdk::Texture {
    let count = usize::try_from(SIZE.0 * SIZE.1).expect("small");
    gdk::MemoryTexture::new(
        SIZE.0,
        SIZE.1,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from_owned([200, 200, 200, 255].repeat(count)),
        usize::try_from(SIZE.0 * 4).expect("small"),
    )
    .upcast()
}

fn plain_backdrop() -> Dressing {
    Dressing::new(Background::Color { color: NAVY }, 20, 0, 0)
}

fn badge(x: f32, y: f32) -> Shape {
    Shape::new("step", Geometry::Anchor(Point { x, y }), Options::new())
        .with_option("size", number_to_value(24.0))
        .with_option("color", color_to_value(RED))
        .with_option("shadow", Value::Bool(false))
}

fn block(kind: &str, x: f32, y: f32, width: f32, height: f32) -> Shape {
    let place = Rect {
        x,
        y,
        width,
        height,
    };
    Shape::new(kind, Geometry::Box(place), Options::new())
        .with_option("color", color_to_value(RED))
        .with_option("fill", Value::Bool(true))
        .with_option("fill_opacity", number_to_value(1.0))
}

fn document(dressing: Dressing, crop: Option<Crop>, shapes: Vec<Shape>) -> AnnotationDocument {
    let objects = (1..)
        .zip(shapes)
        .map(|(id, shape)| AnnotationObject::new(id, shape))
        .collect();
    let mut document = AnnotationDocument::new(crop, objects);
    document.dressing = Some(dressing);
    document
}

struct Shown {
    window: gtk::Window,
    editor: PigouneEditor,
}

impl Shown {
    fn new(document: AnnotationDocument) -> Self {
        let _ = adw::init();
        let _ = gtk::gio::resources_register_include!("pigoune.gresource");
        let editor: PigouneEditor = glib::Object::new();
        let window = gtk::Window::new();
        window.set_default_size(1500, 900);
        window.set_child(Some(&editor));
        window.present();
        let id = AssetId::parse("00000000-0000-7000-8000-00000000000c").expect("id");
        editor.open_item(id, &grey_picture(), document);
        for _ in 0..40 {
            settle();
            if editor.imp().zoom_view.width() > 700 {
                break;
            }
        }
        editor.imp().zoom_view.show_actual_size();
        settle();
        Self { window, editor }
    }

    fn on_screen(&self, renderer: &gsk::Renderer) -> Photo {
        self.with_a_border(renderer, 0.0)
    }

    fn with_a_border(&self, renderer: &gsk::Renderer, border: f32) -> Photo {
        let view = &*self.editor.imp().zoom_view;
        let paintable = gtk::WidgetPaintable::new(Some(view));
        let node = (0..30)
            .find_map(|_| {
                view.queue_draw();
                settle();
                let snapshot = gtk::Snapshot::new();
                paintable.snapshot(&snapshot, f64::from(view.width()), f64::from(view.height()));
                snapshot.to_node()
            })
            .expect("the editor is drawn");
        let canvas = view.image_bounds();
        let area = graphene::Rect::new(
            (canvas.x() - border).round(),
            canvas.y().round(),
            canvas.width() + 2.0 * border,
            canvas.height(),
        );
        Photo::of(&renderer.render_texture(&node, Some(&area)))
    }

    fn result(&self) -> Photo {
        Photo::of(&self.editor.final_texture().expect("the result is drawn"))
    }

    fn drag(&self, from: (f64, f64), to: (f64, f64)) {
        let at = |(x, y): (f64, f64)| crate::zoom_math::Point { x, y };
        self.editor.handle_pointer(PointerEvent::Press(at(from)));
        self.editor.handle_pointer(PointerEvent::Drag(at(to)));
        self.editor.handle_pointer(PointerEvent::Release(at(to)));
    }

    fn select_nothing(&self) {
        self.editor.imp().drawing.borrow_mut().session.select(None);
        self.editor.after_edit();
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.window.destroy();
        settle();
    }
}

pub fn every_overflow_test(renderer: &gsk::Renderer) {
    an_annotation_dragged_over_the_margin_shows_there(renderer);
    what_is_drawn_in_the_margin_shows_while_it_is_drawn(renderer);
    a_mask_being_drawn_leaves_the_margin_as_it_is(renderer);
    a_mask_drawn_in_the_margin_hides_what_is_there(renderer);
    the_editor_shows_what_the_result_shows(renderer);
    nothing_is_drawn_outside_the_margin(renderer);
}

fn an_annotation_dragged_over_the_margin_shows_there(renderer: &gsk::Renderer) {
    let shown = Shown::new(document(plain_backdrop(), None, vec![badge(60.0, 120.0)]));
    assert!(shown.result().red_places().len() > 400);
    shown.drag((60.0, 130.0), (-16.0, 130.0));
    shown.select_nothing();
    for photo in [shown.result(), shown.on_screen(renderer)] {
        let in_the_margin = photo
            .red_places()
            .iter()
            .filter(|(x, _)| *x < MARGIN - 1)
            .count();
        assert!(in_the_margin > 300, "{in_the_margin}");
    }
    assert!(shown.editor.imp().drawing.borrow_mut().session.undo());
    shown.select_nothing();
    assert!(
        shown
            .result()
            .red_places()
            .iter()
            .all(|(x, _)| *x >= MARGIN)
    );
}

fn what_is_drawn_in_the_margin_shows_while_it_is_drawn(renderer: &gsk::Renderer) {
    let shown = Shown::new(document(plain_backdrop(), None, Vec::new()));
    shown.editor.choose_tool(EditorTool::Rectangle);
    shown.editor.imp().tool_memory.borrow_mut().choose(
        pigoune_core::annotations::definition("rectangle").expect("a tool"),
        "color",
        &color_to_value(RED),
    );
    let at = |x: f64, y: f64| crate::zoom_math::Point { x, y };
    shown
        .editor
        .handle_pointer(PointerEvent::Press(at(-70.0, -70.0)));
    shown
        .editor
        .handle_pointer(PointerEvent::Drag(at(100.0, -10.0)));
    let during = shown.on_screen(renderer).red_places();
    assert!(
        during.iter().any(|(x, y)| *x < 20 && *y < 20),
        "{}",
        during.len()
    );
    shown
        .editor
        .handle_pointer(PointerEvent::Release(at(100.0, -10.0)));
    shown.select_nothing();
    let after = shown.result().red_places();
    assert!(
        after.iter().any(|(x, y)| *x < 20 && *y < 20),
        "{}",
        after.len()
    );
}

fn a_mask_being_drawn_leaves_the_margin_as_it_is(renderer: &gsk::Renderer) {
    let shown = Shown::new(document(
        plain_backdrop(),
        None,
        vec![block("rectangle", -40.0, 60.0, 120.0, 40.0)],
    ));
    let in_the_margin = |photo: &Photo| {
        let places = photo.red_places();
        places.iter().filter(|(x, _)| *x < MARGIN - 1).count()
    };
    let before = in_the_margin(&shown.on_screen(renderer));
    assert!(before > 100, "{before}");
    shown.editor.choose_tool(EditorTool::Blur);
    let at = |x: f64, y: f64| crate::zoom_math::Point { x, y };
    shown
        .editor
        .handle_pointer(PointerEvent::Press(at(0.0, 40.0)));
    shown
        .editor
        .handle_pointer(PointerEvent::Drag(at(120.0, 120.0)));
    let during = in_the_margin(&shown.on_screen(renderer));
    assert!(during >= before / 2, "while drawing: {during}");
    shown
        .editor
        .handle_pointer(PointerEvent::Release(at(120.0, 120.0)));
    shown.select_nothing();
    let after = in_the_margin(&shown.on_screen(renderer));
    assert!(after >= before, "once drawn: {before} {after}");
    assert_eq!(in_the_margin(&shown.result()), after, "in the result");
}

fn a_mask_drawn_in_the_margin_hides_what_is_there(renderer: &gsk::Renderer) {
    for tool in [EditorTool::Blur, EditorTool::Pixelate] {
        let shown = Shown::new(document(
            plain_backdrop(),
            None,
            vec![
                block("rectangle", -60.0, 98.0, 40.0, 2.0)
                    .with_option("width", number_to_value(1.0)),
                badge(200.0, 100.0),
            ],
        ));
        let in_the_margin = |photo: &Photo| {
            let places = photo.red_places();
            places.iter().filter(|(x, _)| *x < MARGIN - 1).count()
        };
        assert!(in_the_margin(&shown.result()) > 70);
        shown.editor.choose_tool(tool);
        shown.drag((-76.0, 50.0), (-4.0, 150.0));
        shown.select_nothing();
        assert_eq!(
            shown
                .editor
                .imp()
                .drawing
                .borrow()
                .session
                .document()
                .objects
                .len(),
            3
        );
        let left = in_the_margin(&shown.on_screen(renderer));
        let in_the_result = in_the_margin(&shown.result());
        assert_eq!((left, in_the_result), (0, 0));
    }
}

fn the_editor_shows_what_the_result_shows(renderer: &gsk::Renderer) {
    let gone = Companion::of(b"gone", CompanionFormat::Png);
    let crop = Crop {
        x: 40,
        y: 20,
        width: 300,
        height: 180,
    };
    let two = |layout| plain_backdrop().with_second(Some(gone)).with_layout(layout);
    let scenes = [
        (plain_backdrop(), None),
        (plain_backdrop(), Some(crop)),
        (
            plain_backdrop().with_frame(CaptureFrame::Browser),
            Some(crop),
        ),
        (
            plain_backdrop().with_frame(CaptureFrame::InstantPhoto),
            None,
        ),
        (two(CaptureLayout::Side), Some(Crop { width: 250, ..crop })),
        (two(CaptureLayout::Fan), None),
        (two(CaptureLayout::Fan), Some(crop)),
    ];
    for (index, (dressing, crop)) in scenes.into_iter().enumerate() {
        let shapes = vec![
            block("spotlight", 330.0, 10.0, 110.0, 60.0),
            badge(0.0, 100.0),
            badge(40.0, 60.0),
            badge(200.0, 20.0),
            block("rectangle", 300.0, 140.0, 140.0, 40.0),
            block("blur", 180.0, 90.0, 60.0, 40.0),
            badge(210.0, 230.0),
            block("blur", -40.0, 150.0, 90.0, 40.0),
            block("pixelate", 60.0, -30.0, 60.0, 50.0),
        ];
        let shown = Shown::new(document(dressing, crop, shapes));
        shown.editor.choose_tool(EditorTool::Backdrop);
        shown.select_nothing();
        shown.editor.imp().zoom_view.show_actual_size();
        let (screen, result) = (shown.on_screen(renderer), shown.result());
        let apart = screen.differences(&result);
        assert!(apart < 2500, "scene {index}: {apart} pixels apart");
        let (on_screen, in_the_result) = (screen.red_places(), result.red_places());
        assert!(
            on_screen.len().abs_diff(in_the_result.len()) < in_the_result.len() / 25 + 20,
            "scene {index}: {} and {}",
            on_screen.len(),
            in_the_result.len()
        );
        if index == 0 {
            let beyond = |places: &[(usize, usize)], is_there: fn(usize) -> bool| {
                places.iter().filter(|(x, _)| is_there(*x)).count()
            };
            let on_the_left = |x| x < MARGIN - 1;
            let on_the_right = |x| x > MARGIN + 401;
            for is_there in [on_the_left, on_the_right] as [fn(usize) -> bool; 2] {
                assert!(beyond(&in_the_result, is_there) > 500);
                assert_eq!(
                    beyond(&on_screen, is_there),
                    beyond(&in_the_result, is_there)
                );
            }
        }
    }
}

fn nothing_is_drawn_outside_the_margin(renderer: &gsk::Renderer) {
    let shown = Shown::new(document(
        plain_backdrop(),
        None,
        vec![block("rectangle", -300.0, 100.0, 1000.0, 20.0)],
    ));
    shown.select_nothing();
    let photo = shown.with_a_border(renderer, 30.0);
    let red = photo.red_places();
    assert!(red.len() > 5000, "{}", red.len());
    assert!(
        red.iter().all(|(x, _)| (29..photo.width - 29).contains(x)),
        "cut at the edge of the margin"
    );
}
