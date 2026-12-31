use gtk::prelude::*;
use gtk::{gdk, glib, graphene, gsk, pango};
use pigoune_core::annotations::{
    AnnotationDocument, Background, CanvasFormat, CaptureFrame, CaptureLayout, Color, Companion,
    CompanionFormat, Crop, CropEditor, Dressing, EditSession, Geometry, GeometryKind, LayerMove,
    OptionKind, OptionSpec, Options, Point, Rect, Shape, ToolDefinition, Value, color_to_value,
    definition, definitions, is_set_by_handle, number_to_value, translated,
};

use crate::annotation_export;
use crate::annotation_render::{self, Backdrop, PixelCache};
use crate::color_sampler;
use crate::companion_pictures::{CompanionPictures, HeldPicture};

const WIDTH: i32 = 200;
const HEIGHT: i32 = 120;
const RED: [u8; 4] = [224, 27, 36, 255];

struct Picture {
    width: i32,
    height: i32,
    data: Vec<u8>,
}

impl Picture {
    fn at(&self, x: i32, y: i32) -> [u8; 4] {
        let index = usize::try_from((y * self.width + x) * 4).expect("inside the picture");
        [
            self.data[index],
            self.data[index + 1],
            self.data[index + 2],
            self.data[index + 3],
        ]
    }
}

struct Rig {
    renderer: gsk::Renderer,
    context: pango::Context,
    texture: gdk::Texture,
    cache: PixelCache,
    companions: CompanionPictures,
}

fn source(x: i32, y: i32) -> [u8; 4] {
    let checker = (x / 4 + y / 4) % 2 == 0;
    [
        u8::try_from(x * 255 / (WIDTH - 1)).expect("byte"),
        u8::try_from(y * 255 / (HEIGHT - 1)).expect("byte"),
        if checker { 255 } else { 0 },
        255,
    ]
}

fn source_texture() -> gdk::Texture {
    let mut bytes = Vec::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            bytes.extend_from_slice(&source(x, y));
        }
    }
    gdk::MemoryTexture::new(
        WIDTH,
        HEIGHT,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from_owned(bytes),
        usize::try_from(WIDTH * 4).expect("stride"),
    )
    .upcast()
}

fn rig() -> Option<Rig> {
    if gtk::init().is_err() {
        assert!(
            std::env::var_os("PIGOUNE_REQUIRE_RENDER_TESTS").is_none(),
            "no display for the rendering tests"
        );
        return None;
    }
    crate::fonts::register();
    let renderer = gsk::CairoRenderer::new();
    renderer
        .realize_for_display(&gdk::Display::default().expect("display"))
        .expect("the renderer is realized");
    Some(Rig {
        renderer: renderer.upcast(),
        context: gtk::Label::new(None).pango_context(),
        texture: source_texture(),
        cache: PixelCache::default(),
        companions: CompanionPictures::default(),
    })
}

fn picture(texture: &gdk::Texture) -> Picture {
    let mut downloader = gdk::TextureDownloader::new(texture);
    downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (bytes, stride) = downloader.download_bytes();
    let row = usize::try_from(texture.width()).expect("width") * 4;
    let mut data = Vec::new();
    for line in bytes.chunks(stride) {
        data.extend_from_slice(&line[..row]);
    }
    Picture {
        width: texture.width(),
        height: texture.height(),
        data,
    }
}

impl Rig {
    fn backdrop(&self) -> Backdrop<'_> {
        Backdrop {
            texture: &self.texture,
            renderer: &self.renderer,
            cache: &self.cache,
            companions: &self.companions,
        }
    }

    fn export(&self, document: &AnnotationDocument) -> Picture {
        self.cache.clear();
        let texture = annotation_export::final_texture(&self.backdrop(), document, &self.context)
            .expect("the final image is rendered");
        picture(&texture)
    }

    fn page<'a>(
        &'a self,
        document: &'a AnnotationDocument,
        backdrop: &'a Backdrop<'a>,
    ) -> annotation_render::Page<'a> {
        annotation_render::Page {
            document,
            context: &self.context,
            backdrop: Some(backdrop),
            skipped: None,
            being_drawn: None,
        }
    }

    fn preview(&self, document: &AnnotationDocument) -> Picture {
        self.cache.clear();
        let snapshot = gtk::Snapshot::new();
        snapshot.append_scaled_texture(
            &self.texture,
            gsk::ScalingFilter::Nearest,
            &graphene::Rect::new(0.0, 0.0, 200.0, 120.0),
        );
        self.page(document, &self.backdrop()).append(&snapshot);
        let node = snapshot.to_node().expect("node");
        let texture = self
            .renderer
            .render_texture(&node, Some(&graphene::Rect::new(0.0, 0.0, 200.0, 120.0)));
        picture(&texture)
    }
}

fn shape(kind: &str, geometry: Geometry, options: &[(&str, Value)]) -> Shape {
    let sheet = definition(kind).expect("tool");
    let mut shape = Shape::new(kind, geometry, Options::defaults(sheet.options));
    for (id, value) in options {
        shape = shape.with_option(id, value.clone());
    }
    shape
}

fn boxed(kind: &str, x: f32, y: f32, width: f32, height: f32, options: &[(&str, Value)]) -> Shape {
    shape(
        kind,
        Geometry::Box(Rect {
            x,
            y,
            width,
            height,
        }),
        options,
    )
}

fn segment(kind: &str, from: (f32, f32), to: (f32, f32), options: &[(&str, Value)]) -> Shape {
    shape(
        kind,
        Geometry::TwoPoints {
            from: Point {
                x: from.0,
                y: from.1,
            },
            to: Point { x: to.0, y: to.1 },
        },
        options,
    )
}

fn stroke(kind: &str, points: &[(f32, f32)], options: &[(&str, Value)]) -> Shape {
    shape(
        kind,
        Geometry::Polyline(points.iter().map(|(x, y)| Point { x: *x, y: *y }).collect()),
        options,
    )
}

fn document(shapes: Vec<Shape>) -> AnnotationDocument {
    let mut session = EditSession::new(AnnotationDocument::default());
    for shape in shapes {
        session.add(shape);
    }
    session.document().clone()
}

fn paint(r: u8, g: u8, b: u8) -> Value {
    color_to_value(Color { r, g, b, a: 255 })
}

fn near(left: [u8; 4], right: [u8; 4], tolerance: u8) -> bool {
    left.iter()
        .zip(right)
        .all(|(a, b)| a.abs_diff(b) <= tolerance)
}

fn assert_unchanged(picture: &Picture, from: (i32, i32), to: (i32, i32), what: &str) {
    for y in from.1..to.1 {
        for x in from.0..to.0 {
            assert_eq!(picture.at(x, y), source(x, y), "{what}: pixel ({x}, {y})");
        }
    }
}

fn contrast(picture: &Picture, from: (i32, i32), to: (i32, i32)) -> u32 {
    let mut total = 0;
    for y in from.1..to.1 {
        for x in from.0..to.0 - 1 {
            total += u32::from(picture.at(x, y)[2].abs_diff(picture.at(x + 1, y)[2]));
        }
    }
    total
}

fn untouched_image_is_reproduced_exactly(rig: &Rig) {
    let result = rig.export(&AnnotationDocument::default());
    assert_eq!((result.width, result.height), (WIDTH, HEIGHT));
    assert_unchanged(&result, (0, 0), (WIDTH, HEIGHT), "no annotation");
}

fn outlines_and_lines_are_drawn_where_they_belong(rig: &Rig) {
    let result = rig.export(&document(vec![
        boxed("rectangle", 40.0, 30.0, 100.0, 60.0, &[]),
        boxed(
            "ellipse",
            150.0,
            20.0,
            40.0,
            80.0,
            &[("width", number_to_value(4.0))],
        ),
        segment("line", (10.0, 10.0), (190.0, 10.0), &[]),
    ]));
    assert!(near(result.at(40, 60), RED, 2), "rectangle edge");
    assert_eq!(
        result.at(90, 60),
        source(90, 60),
        "rectangle inside stays hollow"
    );
    assert_eq!(result.at(5, 60), source(5, 60), "outside the rectangle");
    assert!(near(result.at(190, 60), RED, 2), "ellipse right end");
    assert_eq!(result.at(170, 60), source(170, 60), "ellipse inside");
    assert!(near(result.at(100, 10), RED, 2), "line");
    assert_eq!(result.at(100, 25), source(100, 25), "beside the line");
}

fn arrows_follow_their_curve(rig: &Rig) {
    let straight = rig.export(&document(vec![segment(
        "arrow",
        (20.0, 100.0),
        (180.0, 100.0),
        &[("width", number_to_value(10.0))],
    )]));
    assert!(near(straight.at(100, 100), RED, 2), "straight shaft");
    assert!(near(straight.at(176, 100), RED, 2), "arrow head");
    assert_eq!(
        straight.at(100, 80),
        source(100, 80),
        "above a straight arrow"
    );

    let curved = rig.export(&document(vec![segment(
        "arrow",
        (20.0, 100.0),
        (180.0, 100.0),
        &[
            ("width", number_to_value(10.0)),
            ("curve", number_to_value(-50.0)),
        ],
    )]));
    let column: Vec<[u8; 4]> = (70..92).map(|y| curved.at(100, y)).collect();
    assert!(
        near(curved.at(100, 80), RED, 2),
        "middle of the curve {column:?}"
    );
    assert_eq!(curved.at(100, 100), source(100, 100), "the chord is empty");
}

fn drawn_over(
    rig: &Rig,
    ground: gdk::RGBA,
    draw: impl Fn(&gtk::Snapshot, &graphene::Rect),
) -> Picture {
    let whole = graphene::Rect::new(0.0, 0.0, 200.0, 120.0);
    let snapshot = gtk::Snapshot::new();
    snapshot.append_color(&ground, &whole);
    draw(&snapshot, &whole);
    let node = snapshot.to_node().expect("node");
    picture(&rig.renderer.render_texture(&node, Some(&whole)))
}

fn widest_step(picture: &Picture, from: (i32, i32), to: (i32, i32)) -> u32 {
    let light = |x: i32, y: i32| {
        let [red, green, blue, _] = picture.at(x, y);
        2 * u32::from(red) + 5 * u32::from(green) + u32::from(blue)
    };
    let mut seen = Vec::new();
    for y in from.1..to.1 {
        for x in from.0..to.0 {
            seen.push(light(x, y));
        }
    }
    let (Some(least), Some(most)) = (seen.iter().min(), seen.iter().max()) else {
        return 0;
    };
    (most - least) / 8
}

fn the_marks_of_the_editor_show_on_every_background(rig: &Rig) {
    let frame = CropEditor::new(200, 120, None);
    let marked = boxed("rectangle", 40.0, 30.0, 120.0, 60.0, &[]);
    for (red, green, blue) in [
        (1.0, 1.0, 1.0),
        (0.98, 0.98, 0.98),
        (0.5, 0.5, 0.5),
        (0.21, 0.52, 0.89),
        (0.0, 0.0, 0.0),
    ] {
        let ground = gdk::RGBA::new(red, green, blue, 1.0);
        let cropping = drawn_over(rig, ground, |snapshot, whole| {
            annotation_render::append_crop(snapshot, &frame, whole, 1.0);
        });
        let edge = widest_step(&cropping, (0, 20), (8, 21));
        assert!(edge > 60, "the frame on {ground:?}: {edge}");
        let third = widest_step(&cropping, (60, 20), (72, 21));
        assert!(third > 20, "the thirds on {ground:?}: {third}");
        let selected = drawn_over(rig, ground, |snapshot, whole| {
            annotation_render::append_selection(
                snapshot,
                &marked,
                whole,
                1.0,
                &rig.context,
                false,
                None,
            );
        });
        let selection = widest_step(&selected, (60, 20), (80, 28));
        assert!(selection > 60, "the selection on {ground:?}: {selection}");
    }
}

fn uniform_rig(rig: &Rig, level: u8) -> Rig {
    let mut bytes = Vec::new();
    for _ in 0..WIDTH * HEIGHT {
        bytes.extend_from_slice(&[level, level, level, 255]);
    }
    Rig {
        renderer: rig.renderer.clone(),
        context: rig.context.clone(),
        texture: gdk::MemoryTexture::new(
            WIDTH,
            HEIGHT,
            gdk::MemoryFormat::R8g8b8a8,
            &glib::Bytes::from_owned(bytes),
            usize::try_from(WIDTH * 4).expect("stride"),
        )
        .upcast(),
        cache: PixelCache::default(),
        companions: CompanionPictures::default(),
    }
}

fn coverage(picture: &Picture, x: i32, y: i32, background: u8) -> Option<f32> {
    let pixel = picture.at(x, y);
    let (channel, spread) = (0..3)
        .map(|channel| (channel, i32::from(RED[channel]) - i32::from(background)))
        .max_by_key(|(_, spread)| spread.abs())
        .expect("a channel");
    (spread.abs() >= 60).then(|| {
        let seen = f32::from(i16::from(pixel[channel]) - i16::from(background));
        seen / f32::from(i16::try_from(spread).expect("small"))
    })
}

fn translucent_arrows_are_one_homogeneous_shape(rig: &Rig) {
    for background in [245_u8, 30] {
        let plain = uniform_rig(rig, background);
        for (shaft, head, width, curve) in [
            ("tapered", "triangle", 4.0, 0.0),
            ("tapered", "triangle", 14.0, 0.0),
            ("tapered", "triangle", 10.0, -40.0),
            ("tapered", "open", 8.0, 0.0),
            ("tapered", "none", 8.0, 0.0),
            ("tapered", "double", 8.0, 0.0),
            ("even", "triangle", 4.0, 0.0),
            ("even", "triangle", 14.0, -40.0),
            ("even", "open", 8.0, 0.0),
            ("even", "double", 8.0, 25.0),
            ("even", "none", 8.0, 0.0),
        ] {
            for opacity in [1.0_f32, 0.8, 0.5, 0.2] {
                let arrow = segment(
                    "arrow",
                    (20.0, 60.0),
                    (180.0, 60.0),
                    &[
                        ("shaft", Value::from(shaft)),
                        ("head", Value::from(head)),
                        ("width", number_to_value(width)),
                        ("curve", number_to_value(curve)),
                        ("opacity", number_to_value(opacity)),
                    ],
                );
                let drawn = document(vec![arrow]);
                let what = format!(
                    "{shaft} {head} width {width} curve {curve} opacity {opacity} on {background}"
                );
                let result = plain.export(&drawn);
                let mut strongest = 0.0_f32;
                for y in 0..HEIGHT {
                    for x in 0..WIDTH {
                        if let Some(value) = coverage(&result, x, y, background) {
                            strongest = strongest.max(value);
                        }
                    }
                }
                assert!(
                    strongest <= opacity + 0.04,
                    "{what}: a pixel is {strongest:.2} opaque, the whole arrow must be at most {opacity}"
                );
                if curve == 0.0 {
                    let last = if head == "open" { 130 } else { 170 };
                    for x in 88..last {
                        let value = coverage(&result, x, 60, background).expect("on the axis");
                        assert!(
                            (value - opacity).abs() <= 0.07,
                            "{what}: the axis at x={x} is {value:.2} opaque instead of {opacity}"
                        );
                    }
                }
                assert_eq!(
                    plain.preview(&drawn).data,
                    result.data,
                    "{what}: preview and export differ"
                );
            }
        }
    }
}

fn text_steps_and_strokes_are_drawn(rig: &Rig) {
    let text = rig.export(&document(vec![shape(
        "text",
        Geometry::Anchor(Point { x: 20.0, y: 20.0 }),
        &[
            ("content", Value::from("Hi")),
            ("font_size", number_to_value(32.0)),
        ],
    )]));
    let mut changed = 0;
    for y in 20..60 {
        for x in 20..80 {
            if text.at(x, y) != source(x, y) {
                changed += 1;
            }
        }
    }
    assert!(
        changed > 40,
        "the text paints pixels in its box ({changed})"
    );
    assert_unchanged(&text, (120, 80), (190, 110), "far from the text");

    let badge = rig.export(&document(vec![shape(
        "step",
        Geometry::Anchor(Point { x: 100.0, y: 60.0 }),
        &[],
    )]));
    assert!(near(badge.at(111, 60), RED, 2), "inside the badge disc");
    assert_eq!(badge.at(130, 60), source(130, 60), "outside the badge");

    let pen = rig.export(&document(vec![stroke(
        "pen",
        &[(20.0, 100.0), (100.0, 100.0), (180.0, 100.0)],
        &[],
    )]));
    assert!(near(pen.at(60, 100), RED, 2), "pen stroke");
    assert_eq!(pen.at(60, 80), source(60, 80), "beside the stroke");
}

fn an_outlined_text_fades_as_a_whole(rig: &Rig) {
    let flat = uniform_rig(rig, 128);
    let draw = |opacity: f32| {
        flat.export(&document(vec![shape(
            "text",
            Geometry::Anchor(Point { x: 20.0, y: 20.0 }),
            &[
                ("content", Value::from("Hi")),
                ("font_size", number_to_value(60.0)),
                ("color", paint(0, 0, 0)),
                ("outline", Value::from(true)),
                ("opacity", number_to_value(opacity)),
            ],
        )]))
    };
    let whole = draw(1.0);
    let pixels = || (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y)));
    for opacity in [0.8, 0.5, 0.2] {
        let faded = draw(opacity);
        let expected = |full: u8| 128.0 + (f32::from(full) - 128.0) * opacity;
        for plain in [[0, 0, 0, 255], [255; 4]] {
            let inside: Vec<_> = pixels()
                .filter(|(x, y)| whole.at(*x, *y) == plain)
                .collect();
            assert!(inside.len() > 100, "letters and outline are both seen");
            for (x, y) in inside {
                let gap = f32::from(faded.at(x, y)[0]) - expected(plain[0]);
                assert!(gap.abs() <= 3.0, "{x},{y} at {opacity}: {gap}");
            }
        }
        for (x, y) in pixels() {
            let shade = f32::from(faded.at(x, y)[0]);
            let allowed = expected(0) - 2.0..=expected(255) + 2.0;
            assert!(allowed.contains(&shade), "{x},{y} at {opacity}: {shade}");
        }
    }
}

fn translucent_effects_blend_with_the_image(rig: &Rig) {
    let highlight = rig.export(&document(vec![stroke(
        "highlighter",
        &[(20.0, 60.0), (180.0, 60.0)],
        &[],
    )]));
    let under = source(100, 60);
    let yellow = [0xf6, 0xd3, 0x2d, 255];
    let result = highlight.at(100, 60);
    assert_ne!(result, under, "the highlighter changes the pixel");
    assert_ne!(result, yellow, "the highlighter is translucent");
    for channel in 0..3 {
        let (low, high) = (
            under[channel].min(yellow[channel]),
            under[channel].max(yellow[channel]),
        );
        assert!(
            (low..=high).contains(&result[channel]),
            "channel {channel} stays between the image and the ink"
        );
    }
    assert_unchanged(&highlight, (20, 90), (180, 110), "below the highlighter");

    let faded = rig.export(&document(vec![boxed(
        "rectangle",
        40.0,
        30.0,
        100.0,
        60.0,
        &[("opacity", number_to_value(0.5))],
    )]));
    let blended = faded.at(40, 60);
    assert_ne!(blended, RED);
    assert_ne!(blended, source(40, 60));
}

fn the_spotlight_dims_everything_around_it(rig: &Rig) {
    let result = rig.export(&document(vec![boxed(
        "spotlight",
        60.0,
        30.0,
        80.0,
        60.0,
        &[],
    )]));
    assert_unchanged(&result, (70, 40), (130, 80), "inside the spotlight");
    for (x, y) in [(5, 5), (190, 110), (30, 100)] {
        let dimmed = result.at(x, y);
        let original = source(x, y);
        assert!(
            (0..3).all(|channel| dimmed[channel] <= original[channel])
                && (0..3).any(|channel| dimmed[channel] < original[channel]),
            "outside pixel ({x}, {y}) is darker"
        );
    }
}

fn the_rounded_spotlight_dims_its_corners_only(rig: &Rig) {
    let result = rig.export(&document(vec![boxed(
        "spotlight",
        60.0,
        30.0,
        80.0,
        60.0,
        &[("spot", Value::from("rounded"))],
    )]));
    assert_unchanged(&result, (90, 50), (110, 70), "inside the rounded spotlight");
    assert_unchanged(&result, (100, 33), (101, 34), "the middle of the top edge");
    let corner = result.at(61, 31);
    assert!(
        (0..3).any(|channel| corner[channel] < source(61, 31)[channel]),
        "the corner is dimmed"
    );
}

fn a_turned_rectangle_is_drawn_turned_around_its_centre(rig: &Rig) {
    let solid = |rotation: f32| {
        rig.export(&document(vec![boxed(
            "rectangle",
            60.0,
            50.0,
            80.0,
            20.0,
            &[
                ("fill", Value::from(true)),
                ("fill_opacity", number_to_value(1.0)),
                ("rotation", number_to_value(rotation)),
            ],
        )]))
    };
    let flat = solid(0.0);
    assert!(
        near(flat.at(65, 60), RED, 2),
        "the flat bar covers its left end"
    );
    assert_eq!(flat.at(100, 25), source(100, 25), "and not the top");

    let upright = solid(90.0);
    assert!(
        near(upright.at(100, 25), RED, 2),
        "the turned bar reaches the top"
    );
    assert!(near(upright.at(100, 95), RED, 2), "and the bottom");
    assert_eq!(
        upright.at(65, 60),
        source(65, 60),
        "and leaves its old left end"
    );
    assert!(
        near(upright.at(100, 60), RED, 2),
        "the centre stays covered"
    );
}

fn a_turned_blur_and_a_turned_pixelation_cover_exactly_their_turned_area(rig: &Rig) {
    let region = |kind: &str, options: &[(&str, Value)]| {
        let mut all = vec![("rotation", number_to_value(90.0))];
        all.extend(options.iter().cloned());
        rig.export(&document(vec![boxed(kind, 70.0, 40.0, 60.0, 20.0, &all)]))
    };

    let blur = region("blur", &[("radius", number_to_value(8.0))]);
    let white = blur.at(100, 25)[2];
    let black = blur.at(104, 25)[2];
    assert!(
        white.abs_diff(black) < 4,
        "the turned area is blurred ({white} against {black})"
    );
    assert_eq!(
        blur.at(72, 50),
        source(72, 50),
        "the old position is left alone"
    );
    assert_eq!(blur.at(5, 5), source(5, 5), "far from the blur");
    assert_ne!(blur.at(100, 25), source(100, 25));
    for channel in 0..2 {
        assert!(
            blur.at(100, 25)[channel].abs_diff(source(100, 25)[channel]) < 6,
            "the blur shows the image under it, not a turned copy (channel {channel})"
        );
    }

    let cells = region("pixelate", &[("cell", number_to_value(10.0))]);
    assert_eq!(cells.at(91, 21), cells.at(98, 28), "one cell is uniform");
    assert_ne!(cells.at(91, 21), source(91, 21), "and is not the source");
    for channel in 0..2 {
        assert!(
            cells.at(95, 25)[channel].abs_diff(source(95, 25)[channel]) < 10,
            "the cell shows the image under it (channel {channel})"
        );
    }
    assert_eq!(
        cells.at(72, 50),
        source(72, 50),
        "the old position is left alone"
    );
    assert_eq!(cells.at(5, 5), source(5, 5), "far from the pixelation");
}

fn a_turned_blur_on_the_image_edge_stays_opaque(rig: &Rig) {
    let result = rig.export(&document(vec![boxed(
        "blur",
        0.0,
        40.0,
        120.0,
        40.0,
        &[
            ("radius", number_to_value(60.0)),
            ("rotation", number_to_value(90.0)),
        ],
    )]));
    let white = result.at(60, 60)[2];
    let black = result.at(64, 60)[2];
    assert!(
        white.abs_diff(black) < 4,
        "no sharp pixel shows through a turned blur ({white} against {black})"
    );
}

fn turned_points_draw_a_line_and_a_stroke_where_they_were_turned(rig: &Rig) {
    let line = segment(
        "line",
        (60.0, 60.0),
        (140.0, 60.0),
        &[("width", number_to_value(8.0))],
    );
    let upright =
        pigoune_core::annotations::turned_points(&line, Point { x: 100.0, y: 60.0 }, 90.0);
    let flat = rig.export(&document(vec![line]));
    assert!(
        near(flat.at(65, 60), RED, 2),
        "the flat line covers its left end"
    );
    assert_eq!(flat.at(100, 25), source(100, 25), "and not the top");
    let turned = rig.export(&document(vec![upright]));
    assert!(
        near(turned.at(100, 25), RED, 2),
        "the turned line reaches the top"
    );
    assert_eq!(
        turned.at(65, 60),
        source(65, 60),
        "and leaves its old left end"
    );
}

fn a_bubble_is_drawn_with_a_filled_body_an_outline_and_a_tail(rig: &Rig) {
    let picture = rig.export(&document(vec![boxed(
        "bubble",
        20.0,
        20.0,
        100.0,
        60.0,
        &[
            ("width", number_to_value(1.0)),
            ("tail_x", number_to_value(0.4)),
            ("tail_y", number_to_value(1.0)),
        ],
    )]));
    let white = [255, 255, 255, 255];
    assert!(near(picture.at(70, 50), white, 2), "the body is filled");
    assert!(
        (18..23).any(|x| !near(picture.at(x, 50), white, 60)),
        "the outline is dark"
    );
    let below_body = (84..110)
        .flat_map(|y| (85..112).map(move |x| (x, y)))
        .filter(|&(x, y)| near(picture.at(x, y), white, 2))
        .count();
    assert!(below_body > 20, "the tail is filled too");
    assert_eq!(picture.at(30, 100), source(30, 100), "nothing elsewhere");
    assert_eq!(picture.at(150, 50), source(150, 50), "nothing on the right");

    let cloud = boxed(
        "bubble",
        20.0,
        10.0,
        100.0,
        60.0,
        &[
            ("form", Value::from("cloud")),
            ("width", number_to_value(1.0)),
            ("tail_x", number_to_value(0.4)),
            ("tail_y", number_to_value(0.9)),
        ],
    );
    let circles = pigoune_core::annotations::bubble_parts(&cloud).expect("parts");
    let last = &circles[2];
    let count = f32::from(u16::try_from(last.len()).expect("small"));
    let (x, y) = (
        last.iter().map(|p| p.x).sum::<f32>() / count,
        last.iter().map(|p| p.y).sum::<f32>() / count,
    );
    let picture = rig.export(&document(vec![cloud]));
    assert!(near(picture.at(70, 40), white, 2), "the cloud is filled");
    #[expect(clippy::cast_possible_truncation, reason = "inside the test picture")]
    let (x, y) = (x.round() as i32, y.round() as i32);
    assert!(near(picture.at(x, y), white, 2), "so is its second circle");

    let said = |content: &str| {
        rig.export(&document(vec![boxed(
            "bubble",
            20.0,
            10.0,
            100.0,
            60.0,
            &[
                ("content", Value::from(content)),
                ("font_size", number_to_value(24.0)),
                ("width", number_to_value(1.0)),
            ],
        )]))
    };
    let dark_in = |picture: &Picture, from: i32, to: i32| {
        (from..to)
            .flat_map(|x| (22..58).map(move |y| (x, y)))
            .filter(|(x, y)| picture.at(*x, *y)[0] < 120)
            .count()
    };
    assert_eq!(
        dark_in(&said(""), 36, 104),
        0,
        "an empty bubble has no letters"
    );
    let words = said("HH");
    assert!(
        dark_in(&words, 36, 104) > 30,
        "the letters are drawn in dark ink"
    );
    assert!(
        dark_in(&words, 36, 70) > 0 && dark_in(&words, 70, 104) > 0,
        "and centred on the bubble"
    );
}

fn the_cartoon_lettering_is_really_another_font(rig: &Rig) {
    let measured = |lettering: &str| {
        let bubble = boxed(
            "bubble",
            0.0,
            0.0,
            100.0,
            60.0,
            &[
                ("content", Value::from("Hello world")),
                ("lettering", Value::from(lettering)),
                ("font_size", number_to_value(24.0)),
            ],
        );
        annotation_render::bubble_text_height(&rig.context, &bubble, "Hello world")
    };
    let family = |lettering: &str| {
        annotation_render::text_view_css(
            &boxed(
                "bubble",
                0.0,
                0.0,
                100.0,
                60.0,
                &[("lettering", Value::from(lettering))],
            ),
            1.0,
        )
    };
    assert!(family("cartoon").contains(crate::fonts::CARTOON_FAMILY));
    assert!(!family("normal").contains(crate::fonts::CARTOON_FAMILY));
    let layout = pango::Layout::new(&rig.context);
    layout.set_text("Hello world");
    let mut font = pango::FontDescription::new();
    font.set_family(crate::fonts::CARTOON_FAMILY);
    font.set_absolute_size(24.0 * f64::from(pango::SCALE));
    layout.set_font_description(Some(&font));
    let mut plain = pango::FontDescription::new();
    plain.set_family("Sans");
    plain.set_absolute_size(24.0 * f64::from(pango::SCALE));
    let other = pango::Layout::new(&rig.context);
    other.set_text("Hello world");
    other.set_font_description(Some(&plain));
    assert_ne!(
        layout.pixel_size().0,
        other.pixel_size().0,
        "the cartoon family is registered and differs from the system one"
    );
    assert!(measured("cartoon") > 0.0 && measured("normal") > 0.0);
}

fn layers_follow_their_order(rig: &Rig) {
    let mut session = EditSession::new(AnnotationDocument::default());
    let filled = [
        ("fill", Value::from(true)),
        ("fill_opacity", number_to_value(1.0)),
    ];
    let mut back = filled.to_vec();
    back.push(("color", paint(224, 27, 36)));
    let mut front = filled.to_vec();
    front.push(("color", paint(28, 113, 216)));
    let red = session.add(boxed("rectangle", 20.0, 20.0, 80.0, 60.0, &back));
    session.add(boxed("rectangle", 60.0, 40.0, 80.0, 60.0, &front));
    let blue = [28, 113, 216, 255];

    let first = rig.export(session.document());
    assert!(
        near(first.at(80, 60), blue, 2),
        "the later object is on top"
    );
    assert!(near(first.at(30, 30), RED, 2), "red only");

    session.select(Some(red));
    assert!(session.move_selected(LayerMove::Front));
    let second = rig.export(session.document());
    assert!(near(second.at(80, 60), RED, 2), "reordered: red is on top");
    assert!(near(second.at(120, 90), blue, 2), "blue only");
}

fn a_crop_keeps_the_region_and_its_coordinates(rig: &Rig) {
    let mut cropped = document(vec![boxed("rectangle", 40.0, 30.0, 40.0, 20.0, &[])]);
    cropped.crop = Some(Crop {
        x: 20,
        y: 10,
        width: 100,
        height: 60,
    });
    let result = rig.export(&cropped);
    assert_eq!((result.width, result.height), (100, 60));
    assert_eq!(
        result.at(0, 0),
        source(20, 10),
        "the crop starts at its origin"
    );
    assert_eq!(
        result.at(99, 59),
        source(119, 69),
        "the crop ends at its corner"
    );
    assert!(
        near(result.at(20, 30), RED, 2),
        "the rectangle follows the crop"
    );
}

const NAVY: Color = Color {
    r: 20,
    g: 40,
    b: 160,
    a: 255,
};

fn dressed(mut document: AnnotationDocument, dressing: Dressing) -> AnnotationDocument {
    document.dressing = Some(dressing);
    document
}

fn masked_and_annotated() -> AnnotationDocument {
    document(vec![
        boxed("rectangle", 40.0, 30.0, 40.0, 20.0, &[]),
        boxed("blur", 90.0, 20.0, 60.0, 60.0, &[]),
        boxed("pixelate", 20.0, 70.0, 60.0, 40.0, &[]),
    ])
}

fn a_hidden_dressing_changes_nothing(rig: &Rig) {
    let plain = masked_and_annotated();
    let mut dressing = Dressing::new(Background::Color { color: NAVY }, 10, 40, 80);
    dressing.hidden = true;
    let expected = rig.export(&plain);
    let hidden = rig.export(&dressed(plain, dressing));
    assert_eq!((hidden.width, hidden.height), (WIDTH, HEIGHT));
    assert_eq!(hidden.data, expected.data);
}

fn a_dressing_surrounds_the_capture_without_touching_a_pixel_of_it(rig: &Rig) {
    let mut cropped = masked_and_annotated();
    cropped.crop = Some(Crop {
        x: 20,
        y: 10,
        width: 100,
        height: 60,
    });
    for (plain, margin) in [(masked_and_annotated(), 20), (cropped, 10)] {
        let expected = rig.export(&plain);
        let result = rig.export(&dressed(
            plain,
            Dressing::new(Background::Color { color: NAVY }, 10, 0, 0),
        ));
        assert_eq!(
            (result.width, result.height),
            (expected.width + margin * 2, expected.height + margin * 2)
        );
        for y in 0..result.height {
            for x in 0..result.width {
                let (inner_x, inner_y) = (x - margin, y - margin);
                let is_inside = (0..expected.width).contains(&inner_x)
                    && (0..expected.height).contains(&inner_y);
                let wanted = if is_inside {
                    expected.at(inner_x, inner_y)
                } else {
                    [NAVY.r, NAVY.g, NAVY.b, 255]
                };
                assert_eq!(result.at(x, y), wanted, "pixel {x} {y}");
            }
        }
    }
}

fn rounded_corners_show_the_background_and_keep_the_middle(rig: &Rig) {
    let blank = AnnotationDocument::default();
    let result = rig.export(&dressed(
        blank.clone(),
        Dressing::new(Background::Color { color: NAVY }, 10, 60, 0),
    ));
    let navy = [NAVY.r, NAVY.g, NAVY.b, 255];
    for (x, y) in [(20, 20), (219, 20), (20, 139), (219, 139)] {
        assert_eq!(result.at(x, y), navy, "corner {x} {y}");
    }
    assert_eq!(result.at(120, 80), source(100, 60));
    assert_eq!(result.at(120, 20), source(100, 0));
    assert_eq!(result.at(20, 80), source(0, 60));
    let bare = rig.export(&dressed(
        blank,
        Dressing::new(Background::Transparent, 10, 60, 0),
    ));
    assert_eq!(bare.at(0, 0)[3], 0, "a transparent margin");
    assert_eq!(bare.at(20, 20)[3], 0, "a transparent corner");
    assert_eq!(bare.at(120, 80), source(100, 60));
}

fn the_shadow_stays_around_the_capture_and_falls_downwards(rig: &Rig) {
    let white = Color {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };
    let shaded = |shadow| {
        rig.export(&dressed(
            AnnotationDocument::default(),
            Dressing::new(Background::Color { color: white }, 10, 0, shadow),
        ))
    };
    let (none, soft, strong) = (shaded(0), shaded(40), shaded(100));
    let below = |picture: &Picture| picture.at(120, 142)[0];
    let above = |picture: &Picture| picture.at(120, 17)[0];
    assert_eq!(below(&none), 255);
    assert!(below(&soft) < 255 && below(&strong) < below(&soft));
    assert!(
        below(&strong) < above(&strong),
        "the light comes from above"
    );
    for (x, y) in [(20, 20), (120, 80), (219, 139)] {
        assert_eq!(strong.at(x, y), source(x - 20, y - 20), "inside {x} {y}");
    }
}

fn the_gradient_runs_from_the_first_colour_to_the_second(rig: &Rig) {
    let start = Color {
        r: 240,
        g: 20,
        b: 20,
        a: 255,
    };
    let result = rig.export(&dressed(
        AnnotationDocument::default(),
        Dressing::new(Background::Gradient { start, end: NAVY }, 10, 0, 0),
    ));
    assert!(near(result.at(0, 0), [240, 20, 20, 255], 4));
    assert!(near(
        result.at(result.width - 1, result.height - 1),
        [NAVY.r, NAVY.g, NAVY.b, 255],
        4
    ));
    let corner = result.at(result.width - 1, 0);
    assert!(corner[0] < 240 && corner[0] > NAVY.r, "{corner:?}");
}

fn nothing_masked_comes_back_with_a_dressing(rig: &Rig) {
    let mask = |kind| document(vec![boxed(kind, 0.0, 0.0, 200.0, 120.0, &[])]);
    for kind in ["blur", "pixelate"] {
        let plain = rig.export(&mask(kind));
        let result = rig.export(&dressed(
            mask(kind),
            Dressing::new(Background::Transparent, 10, 0, 0),
        ));
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                assert_eq!(result.at(x + 20, y + 20), plain.at(x, y), "{kind} {x} {y}");
            }
        }
        assert_eq!(result.at(19, 60)[3], 0, "the mask does not spill outside");
    }
}

fn large_texture(width: i32, height: i32) -> gdk::Texture {
    let mut bytes = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let shade = u8::try_from((x * 7 + y * 3) % 256).expect("byte");
            bytes.extend_from_slice(&[shade, 255 - shade, 90, 255]);
        }
    }
    gdk::MemoryTexture::new(
        width,
        height,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from_owned(bytes),
        usize::try_from(width * 4).expect("stride"),
    )
    .upcast()
}

fn the_three_drawings_of_a_dressed_image_agree(rig: &Rig) {
    let texture = large_texture(2300, 1300);
    let cache = PixelCache::default();
    let backdrop = Backdrop {
        texture: &texture,
        renderer: &rig.renderer,
        cache: &cache,
        companions: &rig.companions,
    };
    let start = Color {
        r: 240,
        g: 20,
        b: 20,
        a: 255,
    };
    let document = dressed(
        document(vec![boxed("blur", 900.0, 900.0, 400.0, 300.0, &[])]),
        Dressing::new(Background::Gradient { start, end: NAVY }, 8, 20, 70),
    );
    let whole = picture(
        &annotation_export::final_texture(&backdrop, &document, &rig.context).expect("drawn"),
    );
    assert_eq!(
        (whole.width, whole.height),
        (2300 + 184 * 2, 1300 + 184 * 2)
    );
    let yielding = picture(
        &glib::MainContext::default()
            .block_on(annotation_export::final_texture_yielding(
                &backdrop,
                &document,
                &rig.context,
            ))
            .expect("drawn"),
    );
    assert_eq!(
        (yielding.width, yielding.height),
        (whole.width, whole.height)
    );
    let furthest = whole
        .data
        .iter()
        .zip(&yielding.data)
        .map(|(one, other)| one.abs_diff(*other))
        .max();
    assert!(
        furthest.is_some_and(|gap| gap <= 1),
        "no seam between the pieces: {furthest:?}"
    );
    let small = picture(
        &annotation_export::reduced_texture(&backdrop, &document, &rig.context, 256)
            .expect("drawn"),
    );
    assert_eq!((small.width, small.height), (256, 160));
    for (x, y) in [(2, 2), (128, 3), (3, 80), (128, 150), (253, 157)] {
        let middle = |place: i32| (place * whole.width + whole.width / 2) / small.width;
        assert!(
            near(small.at(x, y), whole.at(middle(x), middle(y)), 6),
            "the shadow keeps its share of the picture at {x} {y}: {:?} against {:?}",
            small.at(x, y),
            whole.at(middle(x), middle(y))
        );
    }
}

fn plain_texture(width: i32, height: i32, color: impl Fn(i32, i32) -> [u8; 4]) -> gdk::Texture {
    let mut bytes = Vec::new();
    for y in 0..height {
        for x in 0..width {
            bytes.extend_from_slice(&color(x, y));
        }
    }
    gdk::MemoryTexture::new(
        width,
        height,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from_owned(bytes),
        usize::try_from(width * 4).expect("stride"),
    )
    .upcast()
}

fn rig_with(rig: &Rig, texture: gdk::Texture) -> Rig {
    Rig {
        renderer: rig.renderer.clone(),
        context: rig.context.clone(),
        texture,
        cache: PixelCache::default(),
        companions: CompanionPictures::default(),
    }
}

fn a_frame_sits_above_the_capture_and_leaves_it_alone(rig: &Rig) {
    let plain = rig.export(&masked_and_annotated());
    let navy = Dressing::new(Background::Color { color: NAVY }, 10, 0, 0);
    let (margin, bar) = (20, 10);
    let framed = |frame| {
        rig.export(&dressed(
            masked_and_annotated(),
            navy.clone().with_frame(frame),
        ))
    };
    let window = framed(CaptureFrame::Window);
    let browser = framed(CaptureFrame::Browser);
    for result in [&window, &browser] {
        assert_eq!(
            (result.width, result.height),
            (WIDTH + margin * 2, HEIGHT + margin * 2 + bar)
        );
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                assert_eq!(result.at(x + margin, y + margin + bar), plain.at(x, y));
            }
        }
        for y in [margin, margin + bar - 1] {
            assert!(near(result.at(margin + 100, y), [222, 222, 223, 255], 1));
        }
        assert_eq!(
            result.at(margin + 100, margin - 1),
            [NAVY.r, NAVY.g, NAVY.b, 255]
        );
        assert!(near(
            result.at(margin + 5, margin + 5),
            [154, 154, 162, 255],
            4
        ));
    }
    let middle = (margin + 100, margin + 5);
    assert!(near(window.at(middle.0, middle.1), [222, 222, 223, 255], 1));
    assert!(near(
        browser.at(middle.0, middle.1),
        [255, 255, 255, 255],
        1
    ));
}

fn every_frame_leaves_the_capture_whole_and_stays_in_its_place(rig: &Rig) {
    let plain = rig.export(&masked_and_annotated());
    let (rig, file) = rig_with_a_second_capture(rig, [200, 40, 60, 255]);
    for frame in CaptureFrame::ALL {
        let dressing = Dressing::new(Background::Transparent, 10, 0, 0).with_frame(frame);
        let placed = dressing.frame(200, 120);
        let whole = |length: u32| i32::try_from(length).expect("small");
        let edge = |length: f64| i32::try_from(whole_length(length)).expect("small");
        let (left, top) = (whole(placed.left), whole(placed.top));
        let result = rig.export(&dressed(masked_and_annotated(), dressing.clone()));
        let rounded = edge(placed.radius) + 1;
        let near_a_corner =
            |x: i32, y: i32| x.min(WIDTH - 1 - x) < rounded && y.min(HEIGHT - 1 - y) < rounded;
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                if placed.radius == 0.0 || !near_a_corner(x, y) {
                    assert_eq!(
                        result.at(x + left, y + top),
                        plain.at(x, y),
                        "{frame:?} at {x} {y}"
                    );
                }
            }
        }
        let around = placed.around;
        let (across, down) = (
            left - edge(around.left) - 1..=left + WIDTH + edge(around.right),
            top - edge(around.top) - 1..=top + HEIGHT + edge(around.bottom),
        );
        let mut painted = 0;
        for y in 0..result.height {
            for x in 0..result.width {
                if !(across.contains(&x) && down.contains(&y)) {
                    assert_eq!(result.at(x, y)[3], 0, "{frame:?} spills at {x} {y}");
                } else if result.at(x, y)[3] > 0 {
                    painted += 1;
                }
            }
        }
        assert!(
            frame == CaptureFrame::None || painted > WIDTH * HEIGHT + 100,
            "{frame:?} is drawn"
        );
        for layout in [CaptureLayout::Side, CaptureLayout::Fan] {
            let pair = dressing.clone().with_second(Some(file)).with_layout(layout);
            let size = pair.frame(200, 120);
            let result = rig.export(&dressed(masked_and_annotated(), pair));
            assert_eq!(
                (result.width, result.height),
                (whole(size.width), whole(size.height))
            );
        }
    }
}

fn every_frame_has_its_own_look(rig: &Rig) {
    let rig = rig_with(rig, plain_texture(400, 260, |_, _| [90, 90, 90, 255]));
    let drawn = CaptureFrame::ALL.map(|frame| {
        let dressing =
            Dressing::new(Background::Color { color: NAVY }, 10, 20, 0).with_frame(frame);
        rig.export(&dressed(AnnotationDocument::default(), dressing))
    });
    for (n, first) in drawn.iter().enumerate() {
        for (other, second) in drawn.iter().enumerate().skip(n + 1) {
            assert!(
                first.data != second.data,
                "{:?} and {:?} look the same",
                CaptureFrame::ALL[n],
                CaptureFrame::ALL[other]
            );
        }
    }
    let light = |frame: CaptureFrame| {
        let place = CaptureFrame::ALL
            .iter()
            .position(|other| *other == frame)
            .expect("a known frame");
        drawn[place]
            .data
            .iter()
            .map(|value| u64::from(*value))
            .sum::<u64>()
    };
    assert!(light(CaptureFrame::DarkWindow) < light(CaptureFrame::Window));
    assert!(light(CaptureFrame::DarkBrowser) < light(CaptureFrame::Browser));
}

fn cards_never_stick_out_below_a_window_with_a_transparent_edge(rig: &Rig) {
    let window = plain_texture(400, 300, |x, y| {
        if (20..380).contains(&x) && (20..280).contains(&y) {
            [90, 90, 90, 255]
        } else {
            [0, 0, 0, 0]
        }
    });
    let rig = rig_with(rig, window);
    let dressing =
        Dressing::new(Background::Color { color: NAVY }, 10, 0, 0).with_frame(CaptureFrame::Stack);
    let placed = dressing.frame(400, 300);
    let result = rig.export(&dressed(AnnotationDocument::default(), dressing));
    let top = i32::try_from(placed.top).expect("small");
    let below = result.at(result.width / 2, top + 290);
    assert_eq!(below, [NAVY.r, NAVY.g, NAVY.b, 255]);
}

fn a_second_capture_goes_with_the_annotated_image(rig: &Rig) {
    let (rig, second) = rig_with_a_second_capture(rig, [200, 40, 60, 255]);
    let with_two = |layout| {
        Dressing::new(Background::Color { color: NAVY }, 10, 0, 0)
            .with_second(Some(second))
            .with_layout(layout)
    };
    for kind in ["rectangle", "blur", "pixelate"] {
        let annotated = document(vec![boxed(kind, 40.0, 30.0, 120.0, 60.0, &[])]);
        looks_like_a_flat_copy(&rig, &annotated, &with_two(CaptureLayout::Side));
    }
}

fn what_was_drawn_before_a_fan_leans_with_the_capture(rig: &Rig) {
    let (rig, second) = rig_with_a_second_capture(rig, [200, 40, 60, 255]);
    let fan = Dressing::new(Background::Color { color: NAVY }, 10, 0, 0)
        .with_second(Some(second))
        .with_layout(CaptureLayout::Fan);
    for kind in ["rectangle", "arrow", "blur"] {
        let shape = match kind {
            "arrow" => segment("arrow", (40.0, 90.0), (160.0, 30.0), &[]),
            _ => boxed(kind, 40.0, 30.0, 120.0, 60.0, &[]),
        };
        let annotated = document(vec![shape]);
        let mut session = EditSession::new(annotated.clone());
        session.set_picture_size(200, 120);
        assert!(session.set_dressing(Some(fan.clone())));
        let mut flat = rig_with(&rig, plain_copy(&rig.export(&annotated)));
        flat.companions = rig.companions.clone();
        let live = rig.export(session.document());
        let expected = flat.export(&dressed(AnnotationDocument::default(), fan.clone()));
        let far = far_pixels(&live, &expected);
        assert!(far < 60, "{kind}: {far} pixels are elsewhere");
        let untouched = rig.export(&dressed(annotated, fan.clone()));
        assert!(far_pixels(&untouched, &expected) > 300, "{kind}");
    }
}

fn far_pixels(first: &Picture, second: &Picture) -> usize {
    assert_eq!((first.width, first.height), (second.width, second.height));
    let (first, second) = (
        first.data.as_chunks::<4>().0,
        second.data.as_chunks::<4>().0,
    );
    first
        .iter()
        .zip(second)
        .filter(|(one, other)| one.iter().zip(*other).any(|(a, b)| a.abs_diff(*b) > 90))
        .count()
}

fn a_blurred_backdrop_shows_the_masks_but_no_other_annotation(rig: &Rig) {
    let blurred = Dressing::new(Background::Blur, 20, 0, 0);
    let region = |kind| boxed(kind, 40.0, 30.0, 120.0, 60.0, &[]);
    for mask in ["blur", "pixelate"] {
        let masked = document(vec![region(mask)]);
        looks_like_a_flat_copy(rig, &masked, &blurred);
        let annotated = document(vec![region("rectangle"), region(mask)]);
        backdrop_of_the_first_equals_the_second(rig, &annotated, &masked, &blurred);
    }
    for kind in ["rectangle", "ellipse"] {
        let annotated = document(vec![region(kind)]);
        let bare = AnnotationDocument::default();
        backdrop_of_the_first_equals_the_second(rig, &annotated, &bare, &blurred);
    }
}

fn backdrop_of_the_first_equals_the_second(
    rig: &Rig,
    first: &AnnotationDocument,
    second: &AnnotationDocument,
    dressing: &Dressing,
) {
    let one = rig.export(&dressed(first.clone(), dressing.clone()));
    let other = rig.export(&dressed(second.clone(), dressing.clone()));
    let edge = one.height.min(one.width) / 20;
    for x in 0..one.width {
        for y in (0..edge).chain(one.height - edge..one.height) {
            assert_eq!(one.at(x, y), other.at(x, y), "{x} {y}");
        }
    }
    assert_ne!(one.data, other.data, "the annotation stays on the image");
}

fn looks_like_a_flat_copy(rig: &Rig, annotated: &AnnotationDocument, dressing: &Dressing) {
    let mut flat = rig_with(rig, plain_copy(&rig.export(annotated)));
    flat.companions = rig.companions.clone();
    let live = rig.export(&dressed(annotated.clone(), dressing.clone()));
    let expected = flat.export(&dressed(AnnotationDocument::default(), dressing.clone()));
    assert_eq!((live.width, live.height), (expected.width, expected.height));
    let furthest = live
        .data
        .iter()
        .zip(&expected.data)
        .map(|(one, other)| one.abs_diff(*other))
        .max();
    assert!(furthest <= Some(2), "{dressing:?}: {furthest:?}");
}

fn plain_copy(picture: &Picture) -> gdk::Texture {
    plain_texture(picture.width, picture.height, |x, y| picture.at(x, y))
}

fn a_small_capture_is_blurred_too(rig: &Rig) {
    let gray =
        |width, height| rig_with(rig, plain_texture(width, height, |_, _| [90, 90, 90, 255]));
    let blurred = Dressing::new(Background::Blur, 20, 0, 0);
    for (width, height) in [(1, 1), (10, 10), (200, 120), (30, 255), (256, 256)] {
        let result =
            gray(width, height).export(&dressed(AnnotationDocument::default(), blurred.clone()));
        assert_eq!(result.at(0, 0), [90, 90, 90, 255], "{width}x{height}");
    }
    let mut cropped = AnnotationDocument::default();
    cropped.crop = Some(Crop {
        x: 100,
        y: 100,
        width: 60,
        height: 40,
    });
    let result = gray(2000, 1500).export(&dressed(cropped, blurred));
    assert_eq!(result.at(0, 0), [90, 90, 90, 255]);
}

fn the_tabs_of_a_browser_follow_its_round_corners(rig: &Rig) {
    let rig = rig_with(rig, plain_texture(2000, 1200, |_, _| [90, 90, 90, 255]));
    let dressing = Dressing::new(Background::Color { color: NAVY }, 10, 60, 0)
        .with_frame(CaptureFrame::TabbedBrowser);
    let result = rig.export(&dressed(AnnotationDocument::default(), dressing));
    assert_eq!(result.at(201, 290), [NAVY.r, NAVY.g, NAVY.b, 255]);
}

fn a_shadow_goes_on_where_only_the_background_is_left(rig: &Rig) {
    let blue = Background::Color {
        color: Color {
            r: 53,
            g: 132,
            b: 228,
            a: 255,
        },
    };
    let tile_end = 2047;
    let (rig, second) = rig_with_a_second_capture(rig, [200, 40, 60, 255]);
    let alone = Dressing::new(blue, 8, 0, 100);
    let pair = alone.clone().with_second(Some(second));
    let cases = [
        (1880, alone.clone()),
        (1588, alone.with_frame(CaptureFrame::CorkBoard)),
        (952, pair.with_layout(CaptureLayout::Side)),
    ];
    for (width, dressing) in cases {
        let mut wide = rig_with(
            &rig,
            plain_texture(width, width / 2, |_, _| [90, 90, 90, 255]),
        );
        wide.companions = rig.companions.clone();
        let placed = dressing.frame(width.unsigned_abs(), width.unsigned_abs() / 2);
        let whole = |length: u32| i32::try_from(length).expect("small");
        let result = wide.export(&dressed(AnnotationDocument::default(), dressing));
        assert!(result.width > tile_end + 30);
        let middle = whole(placed.top) + width / 4;
        let (last, next) = (result.at(tile_end, middle), result.at(tile_end + 1, middle));
        assert!(near(last, next, 4), "{last:?} {next:?}");
        assert!(next[2] < 200, "{next:?} is darkened by the shadow");
    }
}

fn a_tilted_capture_keeps_its_shadow_on_every_side(rig: &Rig) {
    let (mut rig, second) = grey_rig(rig);
    let companions = rig.companions.clone();
    rig = rig_with(&rig, plain_texture(1200, 720, |_, _| [128, 128, 128, 255]));
    rig.companions = companions;
    let straight = Dressing::new(Background::Transparent, 20, 0, 60);
    let fan = straight
        .clone()
        .with_second(Some(second))
        .with_layout(CaptureLayout::Fan);
    let whole = |length: f64| {
        format!("{length:.0}")
            .parse::<i32>()
            .expect("a place on the picture")
    };
    let around = |dressing: &Dressing| {
        let frame = dressing.frame(1200, 720);
        let shadow = frame.shadow.expect("a shadow");
        let result = rig.export(&dressed(document(vec![]), dressing.clone()));
        let (sin, cos) = frame.tilt.to_radians().sin_cos();
        let (left, top) = (f64::from(frame.left) + 600.0, f64::from(frame.top) + 360.0);
        let alpha = |across: f64, down: f64| {
            let x = left + across * cos - down * sin;
            let y = top + across * sin + down * cos;
            result.at(whole(x), whole(y))[3]
        };
        let away = shadow.blur / 6.0;
        [
            alpha(-300.0, 360.0 + away),
            alpha(0.0, 360.0 + away),
            alpha(300.0, 360.0 + away),
            alpha(-600.0 - away, -100.0),
            alpha(-600.0 - away, 200.0),
            alpha(0.0, 0.0),
        ]
    };
    let (expected, tilted) = (around(&straight), around(&fan));
    assert!(expected.iter().all(|alpha| *alpha > 15), "{expected:?}");
    for (one, other) in expected.iter().zip(&tilted) {
        assert!(one.abs_diff(*other) < 25, "{expected:?} {tilted:?}");
    }
}

fn a_shadow_leaves_no_gap_around_the_corners_of_a_frame(rig: &Rig) {
    let rig = rig_with(rig, plain_texture(2000, 1200, |_, _| [90, 90, 90, 255]));
    let white = Background::Color {
        color: Color {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
    };
    let lit = |frame: CaptureFrame| {
        let dressing = Dressing::new(white, 10, 0, 100).with_frame(frame);
        let placed = dressing.frame(2000, 1200);
        let result = rig.export(&dressed(AnnotationDocument::default(), dressing));
        let whole = |length: u32| i32::try_from(length).expect("small");
        let bottom = whole(placed.top)
            + 1200
            + i32::try_from(whole_length(placed.around.bottom)).expect("small");
        let left =
            whole(placed.left) - i32::try_from(whole_length(placed.around.left)).expect("small");
        let mut count = 0;
        for y in bottom - 40..bottom {
            for x in left..left + 40 {
                count += i32::from(result.at(x, y)[0] == 255);
            }
        }
        count
    };
    for frame in [
        CaptureFrame::Terminal,
        CaptureFrame::InstantPhoto,
        CaptureFrame::Laptop,
        CaptureFrame::CodeEditor,
        CaptureFrame::VideoPlayer,
        CaptureFrame::CorkBoard,
        CaptureFrame::Chalkboard,
        CaptureFrame::Folder,
        CaptureFrame::Neon,
    ] {
        assert_eq!(lit(frame), 0, "{frame:?}");
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a small positive length"
)]
fn whole_length(length: f64) -> u32 {
    length.ceil() as u32
}

fn rig_with_a_second_capture(rig: &Rig, color: [u8; 4]) -> (Rig, Companion) {
    let mut with_second = rig_with(rig, rig.texture.clone());
    let second = glib::MainContext::default()
        .block_on(HeldPicture::second_from(&plain_texture(80, 60, |_, _| {
            color
        })))
        .expect("a second capture");
    let file = second.companion;
    with_second.companions.hold(second);
    (with_second, file)
}

fn a_placed_picture_is_drawn_where_it_stands_and_a_blur_above_hides_it(rig: &Rig) {
    let plain = rig.export(&AnnotationDocument::default());
    let (rig, file) = rig_with_a_second_capture(rig, [200, 40, 60, 255]);
    let place = Rect {
        x: 20.0,
        y: 30.0,
        width: 40.0,
        height: 30.0,
    };
    let picture = Shape::of_a_picture(file, place);
    let alone = |shape: Shape| {
        AnnotationDocument::new(
            None,
            vec![pigoune_core::annotations::AnnotationObject::new(1, shape)],
        )
    };
    let result = rig.export(&alone(picture.clone()));
    assert!(near(result.at(40, 45), [200, 40, 60, 255], 3));
    for (x, y) in [(18, 45), (62, 45), (40, 28), (40, 62)] {
        assert_eq!(result.at(x, y), plain.at(x, y), "nothing around it");
    }
    let faint = rig.export(&alone(picture.with_option("opacity", number_to_value(0.0))));
    assert_eq!(faint.at(40, 45), plain.at(40, 45));
    let shaded = rig.export(&alone(picture.with_option("shadow", Value::Bool(true))));
    assert_ne!(shaded.at(40, 62), plain.at(40, 62));

    let cover = Shape::new("pixelate", Geometry::Box(place), Options::new())
        .with_option("cover", Value::from("solid"));
    let covered = AnnotationDocument::new(
        None,
        vec![
            pigoune_core::annotations::AnnotationObject::new(1, picture.clone()),
            pigoune_core::annotations::AnnotationObject::new(2, cover),
        ],
    );
    assert!(!near(
        rig.export(&covered).at(40, 45),
        [200, 40, 60, 255],
        40
    ));

    let lost = Companion::of(b"lost", pigoune_core::annotations::CompanionFormat::Png);
    let missing = rig.export(&alone(Shape::of_a_picture(lost, place)));
    assert_eq!(
        missing.at(40, 45),
        plain.at(40, 45),
        "a lost picture is no failure"
    );
}

fn a_second_capture_stands_beside_the_first_without_touching_it(rig: &Rig) {
    let plain = rig.export(&masked_and_annotated());
    let (rig, file) = rig_with_a_second_capture(rig, [200, 40, 60, 255]);
    let dressing = Dressing::new(Background::Color { color: NAVY }, 10, 0, 0)
        .with_second(Some(file))
        .with_layout(CaptureLayout::Side);
    let result = rig.export(&dressed(masked_and_annotated(), dressing));
    let (margin, gap) = (20, 12);
    assert_eq!(
        (result.width, result.height),
        (WIDTH * 2 + gap + margin * 2, HEIGHT + margin * 2)
    );
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            assert_eq!(result.at(x + margin, y + margin), plain.at(x, y));
        }
    }
    let navy = [NAVY.r, NAVY.g, NAVY.b, 255];
    let beside = margin + WIDTH + gap;
    assert_eq!(result.at(margin + WIDTH + gap / 2, 60), navy);
    assert_eq!(result.at(beside + WIDTH, 60), navy);
    for (x, y) in [
        (1, 1),
        (WIDTH - 2, 1),
        (1, HEIGHT - 2),
        (WIDTH - 2, HEIGHT - 2),
    ] {
        assert!(near(
            result.at(beside + x, margin + y),
            [200, 40, 60, 255],
            3
        ));
    }
}

fn a_fan_turns_both_captures_and_never_shows_what_is_masked(rig: &Rig) {
    let secret = plain_texture(400, 240, |x, y| {
        if (100..300).contains(&x) && (60..180).contains(&y) {
            [255, 0, 0, 255]
        } else {
            [120, 120, 120, 255]
        }
    });
    let (rig, file) = rig_with_a_second_capture(&rig_with(rig, secret), [20, 200, 60, 255]);
    let fan = Dressing::new(Background::Color { color: NAVY }, 10, 0, 0)
        .with_second(Some(file))
        .with_layout(CaptureLayout::Fan);
    let options = [
        ("fill", Value::Bool(true)),
        ("color", color_to_value(NAVY)),
        ("fill_opacity", number_to_value(100.0)),
    ];
    let cover = document(vec![boxed("rectangle", 90.0, 50.0, 220.0, 140.0, &options)]);
    let count = |picture: &Picture, is_counted: fn([u8; 4]) -> bool| {
        (0..picture.height)
            .flat_map(|y| (0..picture.width).map(move |x| (x, y)))
            .filter(|(x, y)| is_counted(picture.at(*x, *y)))
            .count()
    };
    let is_red = |[red, green, blue, _]: [u8; 4]| red > green.max(blue).saturating_add(8);
    let is_green = |[red, green, blue, _]: [u8; 4]| green > red.max(blue).saturating_add(100);
    let shown = rig.export(&dressed(AnnotationDocument::default(), fan.clone()));
    assert!(count(&shown, is_red) > 20_000, "the first capture is whole");
    assert!(count(&shown, is_green) > 15_000, "the second one is seen");
    assert_eq!(shown.at(0, 0), [NAVY.r, NAVY.g, NAVY.b, 255]);
    let covered = dressed(cover, fan);
    assert_eq!(count(&rig.export(&covered), is_red), 0);
    let backdrop = rig.backdrop();
    let small = picture(
        &annotation_export::reduced_texture(&backdrop, &covered, &rig.context, 128).expect("drawn"),
    );
    assert_eq!(small.width.max(small.height), 128);
    assert_eq!(count(&small, is_red), 0);
    assert!(count(&small, is_green) > 500);
    let yielding = picture(
        &glib::MainContext::default()
            .block_on(annotation_export::final_texture_yielding(
                &backdrop,
                &covered,
                &rig.context,
            ))
            .expect("drawn"),
    );
    let whole = rig.export(&covered);
    let furthest = whole
        .data
        .iter()
        .zip(&yielding.data)
        .map(|(one, other)| one.abs_diff(*other))
        .max();
    assert!(furthest.is_some_and(|gap| gap <= 2), "{furthest:?}");
}

fn a_missing_second_capture_leaves_an_empty_card(rig: &Rig) {
    let file = Companion::of(b"gone", CompanionFormat::Png);
    let dressing = Dressing::new(Background::Color { color: NAVY }, 10, 0, 0)
        .with_second(Some(file))
        .with_layout(CaptureLayout::Side);
    let result = rig.export(&dressed(masked_and_annotated(), dressing));
    assert!(near(
        result.at(20 + WIDTH + 12 + 50, 60),
        [222, 222, 223, 255],
        1
    ));
}

fn a_format_adds_background_and_leaves_the_capture_alone(rig: &Rig) {
    let plain = rig.export(&masked_and_annotated());
    for (format, width, height) in [
        (CanvasFormat::Square, 240, 240),
        (CanvasFormat::Wide, 284, 160),
        (CanvasFormat::Banner, 400, 160),
    ] {
        let navy = Dressing::new(Background::Color { color: NAVY }, 10, 0, 0);
        let result = rig.export(&dressed(masked_and_annotated(), navy.with_format(format)));
        assert_eq!((result.width, result.height), (width, height));
        let (left, top) = ((width - WIDTH) / 2, (height - HEIGHT) / 2);
        for y in (0..HEIGHT).step_by(3) {
            for x in (0..WIDTH).step_by(3) {
                assert_eq!(result.at(x + left, y + top), plain.at(x, y), "{format:?}");
            }
        }
        for (x, y) in [(0, 0), (left - 1, top), (width - 1, height - 1)] {
            assert_eq!(result.at(x, y), [NAVY.r, NAVY.g, NAVY.b, 255]);
        }
    }
}

fn a_picture_fills_the_whole_background_without_being_stretched(rig: &Rig) {
    let halves = plain_texture(400, 100, |x, _| {
        if x < 200 {
            [250, 10, 10, 255]
        } else {
            [10, 250, 10, 255]
        }
    });
    let (held, tint) = glib::MainContext::default()
        .block_on(HeldPicture::background_from(&halves))
        .expect("a reduced copy");
    assert!((100..=160).contains(&tint.r) && (100..=160).contains(&tint.g));
    let background = Background::Picture {
        file: held.companion,
        tint,
    };
    let document = dressed(
        AnnotationDocument::default(),
        Dressing::new(background, 10, 0, 0),
    );
    let mut with_picture = rig_with(rig, rig.texture.clone());
    let missing = with_picture.export(&document);
    assert_eq!(missing.at(3, 3), [tint.r, tint.g, tint.b, 255]);
    with_picture.companions.hold(held);
    let result = with_picture.export(&document);
    for y in [2, 80, 157] {
        assert!(near(result.at(2, y), [250, 10, 10, 255], 12));
        assert!(near(result.at(237, y), [10, 250, 10, 255], 12));
    }
    assert!(near(result.at(112, 4), [250, 10, 10, 255], 20));
    assert!(near(result.at(127, 4), [10, 250, 10, 255], 20));
    assert_eq!(result.at(120, 80), source(100, 60));
}

fn the_blurred_background_is_opaque(rig: &Rig) {
    let holed = plain_texture(400, 240, |x, _| {
        if x < 40 {
            [0, 0, 0, 0]
        } else {
            [120, 120, 120, 255]
        }
    });
    let blurred = Dressing::new(Background::Blur, 20, 0, 0);
    let result = rig_with(rig, holed).export(&dressed(AnnotationDocument::default(), blurred));
    let middle = result.width / 2;
    for (x, y) in [(1, 1), (middle, 4), (middle, result.height - 5), (4, 150)] {
        assert_eq!(result.at(x, y)[3], 255, "{x} {y}");
    }
}

fn the_picture_and_the_blur_have_no_seam_between_the_pieces(rig: &Rig) {
    let rig = rig_with(rig, large_texture(2300, 1300));
    let document = dressed(
        AnnotationDocument::default(),
        Dressing::new(Background::Blur, 8, 20, 70).with_format(CanvasFormat::Wide),
    );
    let whole = rig.export(&document);
    let yielding = picture(
        &glib::MainContext::default()
            .block_on(annotation_export::final_texture_yielding(
                &rig.backdrop(),
                &document,
                &rig.context,
            ))
            .expect("drawn"),
    );
    let furthest = whole
        .data
        .iter()
        .zip(&yielding.data)
        .map(|(one, other)| one.abs_diff(*other))
        .max();
    assert!(furthest.is_some_and(|gap| gap <= 1), "{furthest:?}");
    let jump = (1..whole.width)
        .flat_map(|x| [(x, 20), (x, whole.height - 20)])
        .map(|(x, y)| {
            let (here, before) = (whole.at(x, y), whole.at(x - 1, y));
            (0..3)
                .map(|channel| here[channel].abs_diff(before[channel]))
                .max()
        })
        .max();
    assert!(jump.flatten().is_some_and(|jump| jump <= 6), "{jump:?}");
}

fn blur_covers_only_its_region_and_follows_it(rig: &Rig) {
    let blur = boxed(
        "blur",
        40.0,
        20.0,
        120.0,
        80.0,
        &[("radius", number_to_value(8.0))],
    );
    let before = rig.export(&document(vec![blur.clone()]));
    assert_unchanged(&before, (0, 0), (WIDTH, 18), "above the blur");
    assert_unchanged(&before, (0, 102), (WIDTH, HEIGHT), "below the blur");
    assert_unchanged(&before, (0, 0), (38, HEIGHT), "left of the blur");
    assert_unchanged(&before, (162, 0), (WIDTH, HEIGHT), "right of the blur");
    let sharp = contrast(&before, (45, 30), (155, 90));
    let original = contrast(
        &rig.export(&AnnotationDocument::default()),
        (45, 30),
        (155, 90),
    );
    assert!(
        sharp * 4 < original,
        "the inside is blurred ({sharp} against {original})"
    );

    let moved = rig.export(&document(vec![translated(&blur, 30.0, 0.0)]));
    assert_unchanged(
        &moved,
        (30, 0),
        (68, HEIGHT),
        "the old position is restored",
    );
    assert!(
        contrast(&moved, (75, 30), (185, 90)) * 4 < original,
        "the new position is blurred"
    );
    assert_unchanged(&moved, (192, 0), (WIDTH, HEIGHT), "right of the moved blur");
}

fn a_hidden_layer_stays_hidden_under_an_effect(rig: &Rig) {
    let covering = boxed("rectangle", 0.0, 0.0, 199.0, 119.0, &[]);
    for kind in ["blur", "pixelate"] {
        let effect = boxed(kind, 0.0, 0.0, 199.0, 119.0, &[]);
        let mut session = EditSession::new(AnnotationDocument::default());
        let hidden = session.add(
            covering
                .with_option("width", number_to_value(30.0))
                .with_option("color", Value::from("#e01b24ff")),
        );
        session.add(effect.clone());
        assert!(session.set_hidden(hidden, true));

        let with_hidden = rig.export(session.document());
        let alone = rig.export(&document(vec![effect]));

        for point in [(4, 4), (100, 6), (6, 60)] {
            assert_eq!(
                with_hidden.at(point.0, point.1),
                alone.at(point.0, point.1),
                "the hidden layer shows through {kind} at {point:?}"
            );
        }
    }
}

fn a_blur_stays_opaque_near_the_edges_of_the_image(rig: &Rig) {
    let original = contrast(
        &rig.export(&AnnotationDocument::default()),
        (45, 30),
        (155, 90),
    );
    for radius in [8.0, 60.0, 150.0] {
        let inside = rig.export(&document(vec![boxed(
            "blur",
            40.0,
            20.0,
            120.0,
            80.0,
            &[("radius", number_to_value(radius))],
        )]));
        let white = inside.at(100, 60)[2];
        let black = inside.at(104, 60)[2];
        assert!(
            white.abs_diff(black) < 4,
            "no sharp pixel shows through a blur of radius {radius} ({white} against {black})"
        );
        let on_the_edge = rig.export(&document(vec![boxed(
            "blur",
            0.0,
            0.0,
            80.0,
            120.0,
            &[("radius", number_to_value(radius))],
        )]));
        assert!(
            contrast(&on_the_edge, (2, 4), (78, 116)) * 8 < original,
            "a blur on the image edge is as soft as elsewhere (radius {radius})"
        );
    }
}

fn pixelation_makes_uniform_cells_and_follows_its_region(rig: &Rig) {
    let cell = number_to_value(10.0);
    let pixelate = boxed("pixelate", 40.0, 20.0, 120.0, 80.0, &[("cell", cell)]);
    let before = rig.export(&document(vec![pixelate.clone()]));
    assert_unchanged(&before, (0, 0), (WIDTH, 18), "above the pixelation");
    assert_unchanged(&before, (0, 0), (38, HEIGHT), "left of the pixelation");
    for (column, row) in [(0, 0), (3, 2), (11, 7)] {
        let (left, top) = (40 + column * 10, 20 + row * 10);
        let first = before.at(left, top);
        for y in top..top + 10 {
            for x in left..left + 10 {
                assert_eq!(
                    before.at(x, y),
                    first,
                    "cell ({column}, {row}) is uniform at ({x}, {y})"
                );
            }
        }
        assert_ne!(
            first,
            source(left, top),
            "cell ({column}, {row}) is not the original pixel"
        );
    }

    let moved = rig.export(&document(vec![translated(&pixelate, 30.0, 0.0)]));
    assert_unchanged(&moved, (40, 22), (68, 98), "the old position is restored");
    let uniform = moved.at(70, 20);
    for y in 20..30 {
        for x in 70..80 {
            assert_eq!(moved.at(x, y), uniform, "the moved cell is uniform");
        }
    }
}

fn an_annotation_after_a_mask_stays_sharp(rig: &Rig) {
    let result = rig.export(&document(vec![
        boxed(
            "blur",
            40.0,
            20.0,
            120.0,
            80.0,
            &[("radius", number_to_value(8.0))],
        ),
        stroke(
            "pen",
            &[(50.0, 60.0), (150.0, 60.0)],
            &[("width", number_to_value(6.0))],
        ),
    ]));
    assert!(
        near(result.at(100, 60), RED, 2),
        "the stroke over the blur is not blurred"
    );

    let under = rig.export(&document(vec![
        stroke(
            "pen",
            &[(50.0, 60.0), (150.0, 60.0)],
            &[("width", number_to_value(6.0))],
        ),
        boxed(
            "blur",
            40.0,
            20.0,
            120.0,
            80.0,
            &[("radius", number_to_value(8.0))],
        ),
    ]));
    assert_ne!(
        under.at(100, 60),
        RED,
        "a mask hides what was drawn before it"
    );
}

fn hand_drawn_shapes() -> Vec<Shape> {
    let look = |level: &str| ("roughness", Value::from(level));
    vec![
        boxed("rectangle", 20.0, 15.0, 70.0, 40.0, &[look("sketchy")]),
        boxed("ellipse", 110.0, 15.0, 70.0, 40.0, &[look("very_sketchy")]),
        segment("line", (20.0, 75.0), (90.0, 95.0), &[look("sketchy")]),
        segment(
            "arrow",
            (110.0, 75.0),
            (180.0, 100.0),
            &[look("very_sketchy")],
        ),
        boxed("bubble", 120.0, 60.0, 60.0, 30.0, &[look("sketchy")]),
    ]
}

fn the_precise_look_is_the_look_of_every_older_shape(rig: &Rig) {
    for kind in ["rectangle", "ellipse"] {
        let plain = rig.export(&document(vec![boxed(kind, 30.0, 20.0, 100.0, 60.0, &[])]));
        let precise = rig.export(&document(vec![boxed(
            kind,
            30.0,
            20.0,
            100.0,
            60.0,
            &[("roughness", Value::from("precise"))],
        )]));
        let mut old = boxed(kind, 30.0, 20.0, 100.0, 60.0, &[]);
        old.options = Options::new();
        let without_option = rig.export(&document(vec![old]));
        assert_eq!(plain.data, precise.data, "{kind} precise");
        assert_eq!(plain.data, without_option.data, "{kind} without the option");
    }
}

fn a_hand_drawn_shape_is_always_drawn_the_same_way(rig: &Rig) {
    let sketched = document(hand_drawn_shapes());
    let first = rig.export(&sketched);
    assert_eq!(first.data, rig.export(&sketched).data, "same document");
    let saved = sketched.to_json().expect("saved");
    let reopened = AnnotationDocument::from_json(&saved).expect("read");
    assert_eq!(
        first.data,
        rig.export(&reopened).data,
        "after saving and reading"
    );
    assert_eq!(first.data, rig.preview(&sketched).data, "the preview");
}

fn every_tool_with_a_hand_drawn_look() -> Vec<&'static str> {
    definitions()
        .iter()
        .filter(|tool| tool.spec("roughness").is_some())
        .map(|tool| tool.kind)
        .collect()
}

fn drawn_with(kind: &str, options: &[(&str, Value)]) -> Shape {
    match definition(kind).expect("a tool").geometry {
        GeometryKind::TwoPoints => segment(kind, (50.0, 40.0), (150.0, 80.0), options),
        _ => boxed(kind, 50.0, 35.0, 100.0, 50.0, options),
    }
}

fn every_tool_really_looks_hand_drawn_and_stays_in_its_place(rig: &Rig) {
    let flat = uniform_rig(rig, 255);
    for kind in every_tool_with_a_hand_drawn_look() {
        for dash in ["solid", "dashed", "dotted"] {
            let draw = |look: &str| {
                let options = [
                    ("roughness", Value::from(look)),
                    ("dash", Value::from(dash)),
                ];
                flat.export(&document(vec![drawn_with(kind, &options)]))
            };
            let looks = ["precise", "sketchy", "very_sketchy"].map(draw);
            for (one, other) in [(0, 1), (0, 2), (1, 2)] {
                assert_ne!(looks[one].data, looks[other].data, "{kind} {dash}");
            }
            for look in &looks[1..] {
                let count = drawn_pixels(look);
                let precise = drawn_pixels(&looks[0]);
                assert!(
                    count * 2 > precise && count < precise * 3,
                    "{kind} {dash}: {count} against {precise}"
                );
                let border = (0..WIDTH)
                    .flat_map(|x| [(x, 2), (x, HEIGHT - 3)])
                    .chain((0..HEIGHT).flat_map(|y| [(20, y), (WIDTH - 21, y)]));
                for (x, y) in border {
                    assert_eq!(look.at(x, y), [255; 4], "{kind} {dash} at ({x}, {y})");
                }
            }
        }
    }
}

fn drawn_pixels(picture: &Picture) -> usize {
    (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| picture.at(x, y)))
        .filter(|pixel| *pixel != [255; 4])
        .count()
}

fn a_transparent_hand_drawn_stroke_is_never_darker_where_it_crosses_itself(rig: &Rig) {
    let flat = uniform_rig(rig, 255);
    for kind in ["rectangle", "ellipse", "line", "bubble"] {
        for look in ["sketchy", "very_sketchy"] {
            let options = [
                ("roughness", Value::from(look)),
                ("color", paint(0, 0, 0)),
                ("width", number_to_value(12.0)),
                ("opacity", number_to_value(0.5)),
                ("content", Value::from("")),
                ("fill_color", paint(255, 255, 255)),
            ];
            let drawn = flat.export(&document(vec![drawn_with(kind, &options)]));
            let darkest = (0..HEIGHT)
                .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
                .map(|(x, y)| drawn.at(x, y)[0])
                .min();
            assert!(
                darkest.is_some_and(|value| (125..=130).contains(&value)),
                "{kind} {look}: {darkest:?}"
            );
        }
    }
}

fn a_duplicate_looks_exactly_like_its_original(rig: &Rig) {
    let flat = uniform_rig(rig, 255);
    let mut session = EditSession::new(AnnotationDocument::default());
    let original = session.add(boxed(
        "ellipse",
        10.0,
        10.0,
        60.0,
        40.0,
        &[("roughness", Value::from("very_sketchy"))],
    ));
    session.duplicate_object(original, 60.0).expect("copy");
    let result = flat.export(session.document());
    let mut inked = 0;
    for y in 0..57 {
        for x in 0..80 {
            assert_eq!(
                result.at(x, y),
                result.at(x + 60, y + 60),
                "pixel ({x}, {y})"
            );
            inked += usize::from(result.at(x, y) != [255, 255, 255, 255]);
        }
    }
    assert!(inked > 100, "the ellipse is drawn");
}

fn a_hand_drawn_look_changes_with_the_seed_of_the_shape(rig: &Rig) {
    let flat = uniform_rig(rig, 255);
    let ellipse = || {
        boxed(
            "ellipse",
            30.0,
            20.0,
            100.0,
            60.0,
            &[("roughness", Value::from("very_sketchy"))],
        )
    };
    let spacer = segment("line", (150.0, 105.0), (190.0, 110.0), &[]);
    let first = flat.export(&document(vec![ellipse()]));
    let second = flat.export(&document(vec![spacer, ellipse()]));
    let region = |picture: &Picture| {
        (10..100)
            .flat_map(|y| (10..150).map(move |x| picture.at(x, y)))
            .collect::<Vec<_>>()
    };
    assert_ne!(region(&first), region(&second));
}

fn hand_drawn_looks(rig: &Rig) {
    a_hand_drawn_shape_is_always_drawn_the_same_way(rig);
    every_tool_really_looks_hand_drawn_and_stays_in_its_place(rig);
    a_transparent_hand_drawn_stroke_is_never_darker_where_it_crosses_itself(rig);
    a_duplicate_looks_exactly_like_its_original(rig);
    a_hand_drawn_look_changes_with_the_seed_of_the_shape(rig);
}

fn a_dashed_pen_stroke_leaves_gaps_and_a_solid_one_does_not(rig: &Rig) {
    let flat = uniform_rig(rig, 255);
    let points = [(20.0, 60.0), (100.0, 60.0), (180.0, 60.0)];
    let row = |dash: &str| {
        let picture = flat.export(&document(vec![stroke(
            "pen",
            &points,
            &[("dash", Value::from(dash)), ("width", number_to_value(6.0))],
        )]));
        (30..170)
            .filter(|x| picture.at(*x, 60) == [255, 255, 255, 255])
            .count()
    };
    assert_eq!(row("solid"), 0, "a solid stroke has no gap");
    assert!(row("dashed") > 20, "a dashed stroke has gaps");
    assert!(row("dotted") > 20, "a dotted stroke has gaps");
}

fn other_values(spec: &OptionSpec, current: &Value) -> Vec<Value> {
    match spec.kind {
        OptionKind::Color => vec![paint(53, 132, 228)],
        OptionKind::Opacity => vec![number_to_value(0.5)],
        OptionKind::Number { min, max, .. } => vec![number_to_value(min + (max - min) * 0.7)],
        OptionKind::Toggle => vec![Value::from(current != &Value::from(true))],
        OptionKind::Choice(choices) => choices
            .iter()
            .map(|choice| Value::from(*choice))
            .filter(|choice| choice != current)
            .collect(),
        OptionKind::Text => Vec::new(),
    }
}

fn plain_example(tool: &ToolDefinition) -> Shape {
    let content = [("content", Value::from("Abc"))];
    let options = if tool.spec("content").is_some() {
        &content[..]
    } else {
        &[]
    };
    match tool.geometry {
        GeometryKind::TwoPoints => segment(tool.kind, (40.0, 30.0), (160.0, 90.0), options),
        GeometryKind::Box => boxed(tool.kind, 50.0, 30.0, 100.0, 60.0, options),
        GeometryKind::Anchor => shape(
            tool.kind,
            Geometry::Anchor(Point { x: 80.0, y: 50.0 }),
            options,
        ),
        GeometryKind::Polyline => {
            let points = [(40.0, 40.0), (80.0, 90.0), (120.0, 30.0), (160.0, 80.0)];
            stroke(tool.kind, &points, options)
        }
    }
}

fn settings_to_try(tool: &ToolDefinition) -> Vec<Shape> {
    let plain = plain_example(tool);
    let changes: Vec<(&str, Value)> = tool
        .options
        .iter()
        .filter(|spec| matches!(spec.kind, OptionKind::Choice(_) | OptionKind::Toggle))
        .flat_map(|spec| {
            other_values(spec, &spec.default_value())
                .into_iter()
                .map(|value| (spec.id, value))
        })
        .collect();
    let mut tried = vec![plain.clone()];
    for (index, (id, value)) in changes.iter().enumerate() {
        let once = plain.with_option(id, value.clone());
        for (other, value) in &changes[index + 1..] {
            if other != id {
                tried.push(once.with_option(other, value.clone()));
            }
        }
        tried.push(once);
    }
    tried
}

fn is_the_known_trace_of_a_hidden_option(shape: &Shape, option: &str) -> bool {
    shape.kind == "arrow" && option == "dash" && !shape.roughness().is_precise()
}

fn has_several_fonts(rig: &Rig) -> bool {
    let found = ["Sans", "Serif", "Monospace"].map(|family| {
        rig.context
            .load_font(&pango::FontDescription::from_string(family))
            .and_then(|font| font.describe().family())
    });
    found[0] != found[1] || found[0] != found[2]
}

fn an_option_is_offered_exactly_when_it_changes_the_drawing(rig: &Rig) {
    let has_several_fonts = has_several_fonts(rig);
    let (rig, picture) = rig_with_a_second_capture(rig, [200, 40, 60, 255]);
    for tool in definitions() {
        for mut shape in settings_to_try(tool) {
            if shape.is_a_picture() {
                shape = shape.with_option("picture", Value::from(picture.file_name()));
            }
            let before = rig.export(&document(vec![shape.clone()]));
            for spec in tool.options {
                if spec.kind == OptionKind::Text || is_set_by_handle(spec.id) {
                    continue;
                }
                if spec.id == "family" && !has_several_fonts {
                    continue;
                }
                let current = shape.options.get(spec.id).expect("a value").clone();
                let changes = other_values(spec, &current).into_iter().any(|value| {
                    let changed = shape.with_option(spec.id, value);
                    rig.export(&document(vec![changed])).data != before.data
                });
                let is_offered = tool.shows(spec, &shape.options);
                if !is_offered && is_the_known_trace_of_a_hidden_option(&shape, spec.id) {
                    continue;
                }
                assert_eq!(is_offered, changes, "{} in {shape:?}", spec.id);
            }
        }
    }
}

fn what_the_options_do(rig: &Rig) {
    an_outlined_text_fades_as_a_whole(rig);
    an_option_is_offered_exactly_when_it_changes_the_drawing(rig);
    a_dashed_pen_stroke_leaves_gaps_and_a_solid_one_does_not(rig);
}

fn the_export_matches_the_preview(rig: &Rig) {
    let everything = document(vec![
        boxed("rectangle", 10.0, 10.0, 60.0, 40.0, &[]),
        segment(
            "arrow",
            (20.0, 100.0),
            (180.0, 90.0),
            &[("curve", number_to_value(30.0))],
        ),
        boxed("blur", 80.0, 20.0, 60.0, 40.0, &[]),
        boxed("pixelate", 120.0, 60.0, 60.0, 40.0, &[]),
        boxed("spotlight", 5.0, 5.0, 150.0, 100.0, &[]),
    ]);
    let preview = rig.preview(&everything);
    let export = rig.export(&everything);
    assert_eq!(preview.data, export.data, "the final image is the preview");
}

fn hidden_objects_are_not_drawn_and_locked_ones_are(rig: &Rig) {
    let mut session = EditSession::new(AnnotationDocument::default());
    let red = [
        ("fill", Value::from(true)),
        ("fill_opacity", number_to_value(1.0)),
        ("color", paint(224, 27, 36)),
    ];
    let id = session.add(boxed("rectangle", 20.0, 20.0, 80.0, 60.0, &red));
    let plain = rig.export(&AnnotationDocument::default());
    let shown = rig.export(session.document());
    assert!(near(shown.at(60, 50), RED, 2), "the object is drawn");

    session.set_locked(id, true);
    assert_eq!(
        rig.export(session.document()).data,
        shown.data,
        "a locked object is drawn as usual"
    );
    session.set_hidden(id, true);
    assert_eq!(
        rig.export(session.document()).data,
        plain.data,
        "a hidden object is absent from the export"
    );
    assert_eq!(
        rig.preview(session.document()).data,
        rig.preview(&AnnotationDocument::default()).data,
        "a hidden object is absent from the preview"
    );
    session.undo();
    assert_eq!(rig.export(session.document()).data, shown.data);
}

fn the_color_sampler_reads_the_pixel_it_is_given(rig: &Rig) {
    for (x, y) in [(10, 10), (199, 0), (57, 91)] {
        let color = color_sampler::pixel_color(
            &rig.renderer,
            &rig.texture,
            f32::from(i16::try_from(x).expect("small")),
            f32::from(i16::try_from(y).expect("small")),
        )
        .expect("a pixel");
        let expected = source(x, y);
        assert_eq!(
            [color.r, color.g, color.b],
            [expected[0], expected[1], expected[2]]
        );
    }
}

fn the_png_export_carries_pixels_and_nothing_else(rig: &Rig) {
    let masked = document(vec![
        boxed("blur", 20.0, 20.0, 60.0, 60.0, &[]),
        boxed("pixelate", 100.0, 20.0, 60.0, 60.0, &[]),
    ]);
    rig.cache.clear();
    let texture = annotation_export::final_texture(&rig.backdrop(), &masked, &rig.context)
        .expect("the final image is rendered");
    let bytes = glib::MainContext::default()
        .block_on(crate::image_conversion::png_bytes(&texture))
        .expect("the image is encoded");
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    let mut kinds: Vec<String> = Vec::new();
    let mut at = 8;
    while at + 8 <= bytes.len() {
        let length = usize::try_from(u32::from_be_bytes([
            bytes[at],
            bytes[at + 1],
            bytes[at + 2],
            bytes[at + 3],
        ]))
        .expect("length");
        let kind = String::from_utf8_lossy(&bytes[at + 4..at + 8]).into_owned();
        if kinds.last() != Some(&kind) {
            kinds.push(kind);
        }
        at += 12 + length;
    }
    assert_eq!(
        kinds,
        ["IHDR", "cICP", "sRGB", "IDAT", "IEND"],
        "nothing but the pixels and the meaning of their colors"
    );
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    assert_eq!(
        (i32::try_from(width), i32::try_from(height)),
        (Ok(WIDTH), Ok(HEIGHT))
    );
}

fn mosaic_lists() {
    sizes_with_the_wheel();
    crate::asset_grid::mosaic_tests::the_header_hides_the_zoom_controls_in_mosaic_mode();
    crate::asset_grid::mosaic_tests::removing_scattered_assets_leaves_a_mosaic_that_matches_what_is_left();
    crate::asset_grid::mosaic_tests::a_range_still_starts_from_the_same_image_once_the_order_has_changed();
}

fn sizes_with_the_wheel() {
    crate::asset_grid::mosaic_tests::the_wheel_with_ctrl_steps_the_mosaic_rows_and_leaves_the_others_alone();
    crate::asset_grid::list_tests::the_wheel_with_ctrl_steps_the_list_size_and_leaves_the_others_alone();
}

fn editor_panels(renderer: &gsk::Renderer) {
    crate::editor::details_tests::every_detail_test();
    crate::editor::backdrop_tests::every_backdrop_test();
    crate::editor::final_image_tests::every_final_image_test();
    crate::editor::overflow_tests::every_overflow_test(renderer);
    crate::editor::panel_tests::the_panels_only_change_what_is_visible();
    crate::editor::panel_tests::hiding_an_effect_shows_nothing_and_leaves_the_canvas_alone();
    crate::editor::panel_tests::the_sidebar_button_stays_where_it_is();
    crate::editor::panel_tests::the_color_picker_stops_with_the_tool_and_with_the_editor();
    crate::editor::panel_tests::the_tools_the_options_and_the_layers_are_all_in_view_in_a_wide_window();
    crate::editor::panel_tests::hiding_a_layer_leaves_the_list_where_it_is();
    crate::editor::panel_tests::enter_presses_the_button_reached_with_the_keyboard();
    crate::editor::panel_tests::a_new_mask_follows_the_size_of_the_image_until_it_is_chosen();
    crate::editor::panel_tests::a_tool_keeps_its_settings_on_the_next_image();
    crate::editor::panel_tests::the_keyboard_copies_the_annotated_image_once();
    crate::editor::panel_tests::an_export_never_proposes_the_name_of_the_original();
    crate::editor::panel_tests::the_zoom_keys_are_those_of_the_preview();
    crate::editor::panel_tests::a_locked_annotation_says_why_it_does_not_move();
    crate::editor::panel_tests::escape_keeps_a_new_text_and_gives_up_a_correction();
    crate::editor::panel_tests::the_empty_panel_and_the_kept_tool_explain_themselves();
    crate::editor::panel_tests::a_screen_reader_knows_the_canvas_and_the_layer_of_each_button();
    crate::editor::panel_tests::a_color_outside_the_palette_is_shown_and_can_be_chosen();
    crate::editor::panel_tests::the_number_of_a_badge_is_shown_and_can_be_chosen();
    crate::editor::panel_tests::an_annotation_is_copied_and_pasted_with_the_keyboard();
    crate::editor::panel_tests::several_annotations_are_handled_together();
    crate::editor::panel_tests::an_image_of_the_library_is_placed_on_the_edited_one();
    crate::editor::panel_tests::a_number_typed_in_the_panel_is_kept_and_belongs_to_the_badges();
    crate::editor::panel_tests::the_settings_of_the_tools_survive_a_restart_until_they_are_reset();
    crate::editor::panel_tests::the_height_given_to_the_properties_survives_a_restart();
    crate::editor::panel_tests::the_value_of_a_slider_stands_next_to_its_name();
    crate::editor::panel_tests::a_setting_changed_on_an_annotation_serves_the_next_one();
    crate::editor::panel_tests::the_panel_only_offers_the_options_that_change_something();
    crate::editor::panel_tests::undoing_a_setting_offers_the_right_options_again();
    crate::editor::panel_tests::resetting_a_crop_shows_free_proportions();
    crate::editor::panel_tests::undoing_while_cropping_shows_free_proportions();
    crate::editor::panel_tests::two_palettes_are_named_and_a_single_one_is_not();
    crate::layers_panel::tests::the_rows_of_an_older_list_are_freed();
}

fn strokes_on_nothing(rig: &Rig) -> Rig {
    ink_where(rig, |x, y| (20..100).contains(&y) && (x / 6) % 5 == 0)
}

fn ink_where(rig: &Rig, is_ink: impl Fn(i32, i32) -> bool) -> Rig {
    let mut bytes = Vec::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            bytes.extend_from_slice(&[0, 0, 0, if is_ink(x, y) { 255 } else { 0 }]);
        }
    }
    Rig {
        renderer: rig.renderer.clone(),
        context: rig.context.clone(),
        texture: gdk::MemoryTexture::new(
            WIDTH,
            HEIGHT,
            gdk::MemoryFormat::R8g8b8a8,
            &glib::Bytes::from_owned(bytes),
            usize::try_from(WIDTH * 4).expect("stride"),
        )
        .upcast(),
        cache: PixelCache::default(),
        companions: CompanionPictures::default(),
    }
}

fn a_mask_hides_the_strokes_of_a_transparent_image(rig: &Rig) {
    let rig = strokes_on_nothing(rig);
    for (kind, option) in [("blur", "radius"), ("pixelate", "cell")] {
        let mask = boxed(kind, 0.0, 0.0, 200.0, 120.0, &[(option, Value::from(40))]);
        let shown = rig.export(&document(vec![mask]));
        let row: Vec<[u8; 4]> = (82..118).map(|x| shown.at(x, 60)).collect();
        assert!(row.iter().all(|pixel| pixel[3] == 255), "{kind}: {row:?}");
        let lightest = row.iter().map(|pixel| pixel[0]).max().expect("a pixel");
        let darkest = row.iter().map(|pixel| pixel[0]).min().expect("a pixel");
        assert!(lightest - darkest < 40, "{kind}: {darkest} to {lightest}");
    }
}

fn a_solid_cover_leaves_nothing_to_find_up_to_its_edges(rig: &Rig) {
    let solid = ("cover", Value::from("solid"));
    for degrees in [0.0_f32, 33.0, 90.0, -158.5] {
        let turned = ("rotation", number_to_value(degrees));
        let cover = boxed("pixelate", 60.4, 40.3, 80.3, 30.5, &[solid.clone(), turned]);
        let shown = rig.export(&document(vec![cover]));
        let color = shown.at(100, 55);
        assert_eq!(color[3], 255);
        let (sine, cosine) = degrees.to_radians().sin_cos();
        let mut checked = 0;
        for row in 0..HEIGHT {
            for column in 0..WIDTH {
                let across = f32::from(i16::try_from(column).expect("small")) + 0.5 - 100.55;
                let down = f32::from(i16::try_from(row).expect("small")) + 0.5 - 55.55;
                let along = across.mul_add(cosine, down * sine);
                let beside = down.mul_add(cosine, -(across * sine));
                if along.abs() <= 40.15 && beside.abs() <= 15.25 {
                    checked += 1;
                    assert_eq!(shown.at(column, row), color, "{degrees}: {column}, {row}");
                }
            }
        }
        assert!(checked > 2000, "{checked}");
        assert_eq!(shown.at(5, 5), rig.export(&document(vec![])).at(5, 5));
    }
}

fn each_new_blur_costs_as_much_as_the_previous_one(rig: &Rig) {
    let drawn = |count: u8| {
        let blurs = (0..count)
            .map(|index| boxed("blur", f32::from(index) * 12.0, 30.0, 10.0, 20.0, &[]))
            .collect();
        rig.cache.clear();
        let snapshot = gtk::Snapshot::new();
        rig.page(&document(blurs), &rig.backdrop())
            .append(&snapshot);
        snapshot.to_node().expect("drawn").serialize().len()
    };

    assert!(drawn(12) < drawn(6) * 4);
}

fn a_pixelation_hides_everything_up_to_the_edges_of_the_image(rig: &Rig) {
    for cell in [12_u8, 40, 70] {
        let side = i32::from(cell);
        for (x, y) in [(0_u8, 0_u8), (30, 25)] {
            let mask = boxed(
                "pixelate",
                f32::from(x),
                f32::from(y),
                400.0,
                400.0,
                &[("cell", Value::from(cell))],
            );
            let shown = rig.export(&document(vec![mask]));
            let (left, top) = (i32::from(x), i32::from(y));
            for row in top..HEIGHT {
                for column in left..WIDTH {
                    let corner = (
                        left + (column - left) / side * side,
                        top + (row - top) / side * side,
                    );
                    assert!(
                        near(shown.at(column, row), shown.at(corner.0, corner.1), 2),
                        "cell {cell} at {column}, {row}"
                    );
                }
            }
        }
    }
}

fn a_pixelation_far_larger_than_the_image_still_hides_it(rig: &Rig) {
    let near = rig.export(&document(vec![boxed(
        "pixelate",
        0.0,
        -24.0,
        200.0,
        168.0,
        &[("cell", Value::from(12))],
    )]));
    for overhang in [16_800.0, 1200.0] {
        let far = rig.export(&document(vec![boxed(
            "pixelate",
            0.0,
            -overhang,
            200.0,
            120.0 + overhang * 2.0,
            &[("cell", Value::from(12))],
        )]));
        for row in 0..HEIGHT {
            for column in 0..WIDTH {
                assert!(
                    near_enough(far.at(column, row), near.at(column, row)),
                    "overhang {overhang} at {column}, {row}"
                );
            }
        }
    }
}

fn near_enough(one: [u8; 4], other: [u8; 4]) -> bool {
    near(one, other, 2)
}

fn an_annotation_that_does_not_change_is_traced_once(rig: &Rig) {
    let rig = Rig {
        renderer: rig.renderer.clone(),
        context: rig.context.clone(),
        texture: rig.texture.clone(),
        cache: PixelCache::default(),
        companions: CompanionPictures::default(),
    };
    let still = [
        boxed("rectangle", 5.0, 5.0, 40.0, 20.0, &[]),
        boxed(
            "ellipse",
            60.0,
            5.0,
            40.0,
            20.0,
            &[("shadow", Value::from(true))],
        ),
    ];
    let draw = |left: f32| {
        rig.cache.start_a_frame();
        let mut shapes = still.to_vec();
        shapes.push(boxed("rectangle", left, 40.0, 30.0, 20.0, &[]));
        annotation_export::final_texture(&rig.backdrop(), &document(shapes), &rig.context)
            .expect("drawn");
        rig.cache.tracings()
    };
    let first = draw(10.0);
    assert_eq!(first.len(), 3);
    for step in 1_u8..20 {
        let next = draw(10.0 + f32::from(step));
        assert_eq!(next[..2], first[..2], "the same drawing serves again");
        assert!(next.len() <= 4, "{} drawings kept", next.len());
    }
}

fn a_blur_being_moved_keeps_no_trace_of_its_former_places(rig: &Rig) {
    let rig = Rig {
        renderer: rig.renderer.clone(),
        context: rig.context.clone(),
        texture: rig.texture.clone(),
        cache: PixelCache::default(),
        companions: CompanionPictures::default(),
    };
    for left in 0_u8..30 {
        rig.cache.start_a_frame();
        let moved = document(vec![
            boxed("blur", 5.0, 5.0, 20.0, 20.0, &[]),
            boxed(
                "blur",
                f32::from(left) + 40.0,
                40.0,
                60.0,
                30.0,
                &[("radius", Value::from(2))],
            ),
        ]);
        annotation_export::final_texture(&rig.backdrop(), &moved, &rig.context).expect("drawn");
        assert!(rig.cache.count() <= 2, "{} at {left}", rig.cache.count());
    }
}

fn a_mask_draws_no_light_outline_on_a_dark_area(rig: &Rig) {
    let rig = ink_where(rig, |x, y| (x, y) != (WIDTH - 1, HEIGHT - 1));
    let blur = boxed(
        "blur",
        20.5,
        20.5,
        60.0,
        50.0,
        &[("radius", Value::from(6))],
    );
    let cells = boxed(
        "pixelate",
        50.5,
        30.5,
        60.0,
        50.0,
        &[("cell", Value::from(10))],
    );
    let shown = rig.export(&document(vec![blur, cells]));
    for y in 0..HEIGHT - 1 {
        for x in 0..WIDTH {
            let [red, _, _, alpha] = shown.at(x, y);
            assert!(red < 8 && alpha == 255, "{x},{y}: {red} {alpha}");
        }
    }
}

fn a_blur_takes_no_white_from_cells_outside_the_image(rig: &Rig) {
    let rig = ink_where(rig, |x, y| (x, y) != (WIDTH - 1, HEIGHT - 1));
    let cells = boxed(
        "pixelate",
        40.0,
        -20.0,
        60.0,
        60.0,
        &[("cell", Value::from(10))],
    );
    let blur = boxed("blur", 30.0, 0.0, 90.0, 60.0, &[("radius", Value::from(9))]);
    let shown = rig.export(&document(vec![cells, blur]));
    let lightest = (40..100).map(|x| shown.at(x, 0)[0]).max();
    assert!(lightest < Some(8), "{lightest:?}");
}

fn masks_are_opaque_and_cheap(rig: &Rig) {
    a_blur_takes_no_white_from_cells_outside_the_image(rig);
    a_mask_draws_no_light_outline_on_a_dark_area(rig);
    an_annotation_that_does_not_change_is_traced_once(rig);
    a_blur_being_moved_keeps_no_trace_of_its_former_places(rig);
    a_pixelation_hides_everything_up_to_the_edges_of_the_image(rig);
    a_pixelation_far_larger_than_the_image_still_hides_it(rig);
    a_mask_hides_the_strokes_of_a_transparent_image(rig);
    a_solid_cover_leaves_nothing_to_find_up_to_its_edges(rig);
    a_solid_cover_leaves_nothing_to_find_up_to_its_edges(&strokes_on_nothing(rig));
    each_new_blur_costs_as_much_as_the_previous_one(rig);
}

fn dressed_pictures(rig: &Rig) {
    a_hidden_dressing_changes_nothing(rig);
    a_dressing_surrounds_the_capture_without_touching_a_pixel_of_it(rig);
    rounded_corners_show_the_background_and_keep_the_middle(rig);
    the_shadow_stays_around_the_capture_and_falls_downwards(rig);
    the_gradient_runs_from_the_first_colour_to_the_second(rig);
    nothing_masked_comes_back_with_a_dressing(rig);
    the_three_drawings_of_a_dressed_image_agree(rig);
    a_format_adds_background_and_leaves_the_capture_alone(rig);
    a_frame_sits_above_the_capture_and_leaves_it_alone(rig);
    every_frame_leaves_the_capture_whole_and_stays_in_its_place(rig);
    a_small_capture_is_blurred_too(rig);
    every_frame_has_its_own_look(rig);
    a_second_capture_goes_with_the_annotated_image(rig);
    what_was_drawn_before_a_fan_leans_with_the_capture(rig);
    a_blurred_backdrop_shows_the_masks_but_no_other_annotation(rig);
    the_tabs_of_a_browser_follow_its_round_corners(rig);
    a_shadow_leaves_no_gap_around_the_corners_of_a_frame(rig);
    a_shadow_goes_on_where_only_the_background_is_left(rig);
    a_tilted_capture_keeps_its_shadow_on_every_side(rig);
    cards_never_stick_out_below_a_window_with_a_transparent_edge(rig);
    a_placed_picture_is_drawn_where_it_stands_and_a_blur_above_hides_it(rig);
    a_second_capture_stands_beside_the_first_without_touching_it(rig);
    a_fan_turns_both_captures_and_never_shows_what_is_masked(rig);
    a_missing_second_capture_leaves_an_empty_card(rig);
    a_picture_fills_the_whole_background_without_being_stretched(rig);
    the_blurred_background_is_opaque(rig);
    the_picture_and_the_blur_have_no_seam_between_the_pieces(rig);
    annotations_over_the_backdrop(rig);
}

fn annotations_over_the_backdrop(rig: &Rig) {
    an_annotation_shows_over_the_margin_in_every_drawing(rig);
    a_mask_hides_what_it_covers_and_nothing_in_the_margin(rig);
    a_mask_hides_as_much_with_an_annotation_over_the_margin(rig);
    a_crop_keeps_out_of_the_margin_what_it_left_outside(rig);
    a_mask_over_the_margin_hides_everything_below_it(rig);
    a_mask_over_the_margin_lets_nothing_through(rig);
    a_mask_smooths_the_edge_of_the_image(rig);
    a_mask_at_a_round_corner_hides_what_leaves_it(rig);
    a_mask_cut_by_a_crop_still_hides_what_is_moved_below_it(rig);
    a_great_mask_keeps_the_shadow_everywhere(rig);
    a_mask_cut_by_a_crop_stays_on_the_image(rig);
    the_spotlight_dims_the_shadow_everywhere(rig);
    the_spotlight_dims_the_whole_backdrop(rig);
    the_spotlight_leaves_what_is_empty_transparent(rig);
    the_spotlight_cut_by_a_crop_lights_only_the_image(rig);
    a_mask_keeps_the_dimming_of_a_spotlight_below_it(rig);
}

fn is_plain_red([red, green, blue, _]: [u8; 4]) -> bool {
    red > 200 && green < 60 && blue < 60
}

fn red_block(x: f32, y: f32, width: f32, height: f32) -> Shape {
    let red = Color {
        r: 235,
        g: 10,
        b: 10,
        a: 255,
    };
    let options = [
        ("fill", Value::Bool(true)),
        ("color", color_to_value(red)),
        ("fill_opacity", number_to_value(1.0)),
        ("width", number_to_value(1.0)),
    ];
    boxed("rectangle", x, y, width, height, &options)
}

fn grey_rig(rig: &Rig) -> (Rig, Companion) {
    let grey = plain_texture(200, 120, |_, _| [128, 128, 128, 255]);
    rig_with_a_second_capture(&rig_with(rig, grey), [20, 200, 60, 255])
}

fn every_drawing(rig: &Rig, document: &AnnotationDocument) -> [Picture; 3] {
    let backdrop = rig.backdrop();
    let yielding = glib::MainContext::default()
        .block_on(annotation_export::final_texture_yielding(
            &backdrop,
            document,
            &rig.context,
        ))
        .expect("drawn");
    let small = annotation_export::reduced_texture(&backdrop, document, &rig.context, 200);
    [
        rig.export(document),
        picture(&yielding),
        picture(&small.expect("drawn")),
    ]
}

fn red_share(picture: &Picture) -> f64 {
    let red = (0..picture.height)
        .flat_map(|y| (0..picture.width).map(move |x| (x, y)))
        .filter(|(x, y)| is_plain_red(picture.at(*x, *y)))
        .count();
    let red = u32::try_from(red).expect("small");
    f64::from(red) / f64::from(picture.width) / f64::from(picture.height)
}

fn backdrops_to_try(second: Companion) -> Vec<Dressing> {
    let navy = || Dressing::new(Background::Color { color: NAVY }, 25, 10, 0);
    vec![
        navy(),
        navy().with_frame(CaptureFrame::Browser),
        navy().with_format(CanvasFormat::Square),
        navy()
            .with_second(Some(second))
            .with_layout(CaptureLayout::Side),
        navy()
            .with_second(Some(second))
            .with_layout(CaptureLayout::Fan),
    ]
}

fn an_annotation_shows_over_the_margin_in_every_drawing(rig: &Rig) {
    let (rig, second) = grey_rig(rig);
    for dressing in backdrops_to_try(second) {
        let bare = dressed(document(vec![]), dressing.clone());
        let over = dressed(document(vec![red_block(-20.0, 40.0, 60.0, 30.0)]), dressing);
        let sizes = |all: &[Picture; 3]| all.each_ref().map(|one| (one.width, one.height));
        let drawings = every_drawing(&rig, &over);
        assert_eq!(sizes(&drawings), sizes(&every_drawing(&rig, &bare)));
        let whole = &drawings[0];
        let expected = 60.0 * 30.0 / f64::from(whole.width) / f64::from(whole.height);
        for drawing in &drawings {
            let share = red_share(drawing);
            assert!(
                (share - expected).abs() < expected * 0.12,
                "{share} for {expected}: {:?}",
                over.dressing
            );
        }
    }
}

fn a_mask_hides_what_it_covers_and_nothing_in_the_margin(rig: &Rig) {
    let (rig, second) = grey_rig(rig);
    let block = red_block(-20.0, 40.0, 60.0, 30.0);
    let solid = [("cover", Value::from("solid"))];
    let cover = boxed("pixelate", 0.0, 30.0, 60.0, 50.0, &solid);
    for dressing in backdrops_to_try(second) {
        let shapes = vec![block.clone(), cover.clone()];
        let covered = dressed(document(shapes), dressing);
        for drawing in every_drawing(&rig, &covered) {
            assert!(red_share(&drawing) > 0.001);
        }
    }
    let navy = Dressing::new(Background::Color { color: NAVY }, 25, 0, 0);
    let bare = rig.export(&dressed(document(vec![block.clone()]), navy.clone()));
    let margin = (bare.width - 200) / 2;
    let whole = [("blur", &[][..]), ("pixelate", &[]), ("pixelate", &solid)];
    for (kind, options) in whole {
        let mask = boxed(kind, 0.0, 30.0, 60.0, 50.0, options);
        let result = rig.export(&dressed(document(vec![block.clone(), mask]), navy.clone()));
        for y in 0..result.height {
            for x in 0..margin {
                assert_eq!(result.at(x, y), bare.at(x, y), "{kind}: {x} {y}");
            }
        }
        let under_the_mask = (32..78).flat_map(|y| (2..58).map(move |x| (x, y)));
        let red = under_the_mask
            .filter(|(x, y)| is_plain_red(result.at(x + margin, y + margin)))
            .count();
        assert!(options.is_empty() || red == 0, "{kind}: {red}");
    }
}

fn a_mask_hides_as_much_with_an_annotation_over_the_margin(rig: &Rig) {
    let navy = Dressing::new(Background::Color { color: NAVY }, 20, 0, 0);
    let masks = vec![
        boxed("blur", 60.0, 20.0, 50.0, 40.0, &[]),
        boxed("pixelate", 120.0, 60.0, 80.0, 60.0, &[]),
    ];
    let mut busy = vec![red_block(-20.0, 90.0, 40.0, 40.0)];
    busy.extend(masks.clone());
    busy.push(red_block(20.0, -20.0, 10.0, 30.0));
    let alone = rig.export(&dressed(document(masks), navy.clone()));
    let with_others = rig.export(&dressed(document(busy), navy));
    let margin = 24;
    for (left, top, width, height) in [(60, 20, 50, 40), (120, 60, 80, 60)] {
        for x in left..left + width {
            for y in top..top + height {
                let (x, y) = (x + margin, y + margin);
                assert!(near(alone.at(x, y), with_others.at(x, y), 1), "{x} {y}");
            }
        }
    }
}

fn a_crop_keeps_out_of_the_margin_what_it_left_outside(rig: &Rig) {
    let (rig, second) = grey_rig(rig);
    for dressing in backdrops_to_try(second) {
        let mut cut = dressed(
            document(vec![
                red_block(150.0, 40.0, 40.0, 30.0),
                red_block(120.0, 80.0, 60.0, 20.0),
            ]),
            dressing,
        );
        cut.crop = Some(Crop {
            x: 0,
            y: 0,
            width: 140,
            height: 120,
        });
        let whole = rig.export(&cut);
        let expected = 20.0 * 20.0 / f64::from(whole.width) / f64::from(whole.height);
        assert!((red_share(&whole) - expected).abs() < expected * 0.25);
    }
}

fn every_mask(x: f32, y: f32, width: f32, height: f32) -> [Shape; 3] {
    let solid = [("cover", Value::from("solid"))];
    let wide = [("radius", number_to_value(16.0))];
    let cells = [("cell", number_to_value(12.0))];
    [("blur", &wide), ("pixelate", &cells), ("pixelate", &solid)]
        .map(|(kind, options)| boxed(kind, x, y, width, height, options))
}

fn a_mask_over_the_margin_hides_everything_below_it(rig: &Rig) {
    let (rig, second) = grey_rig(rig);
    let thin = |y: f32| red_block(-18.0, y, 60.0, 3.0);
    let lines = || vec![thin(44.0), thin(54.0), thin(64.0)];
    let mut dressings = backdrops_to_try(second);
    dressings.push(Dressing::new(Background::Transparent, 25, 10, 0));
    for (index, dressing) in dressings.into_iter().enumerate() {
        let bare = dressed(document(lines()), dressing.clone());
        assert!(red_share(&rig.export(&bare)) > 0.003, "{index}");
        for mask in every_mask(-26.0, 34.0, 80.0, 44.0) {
            for angle in [0.0, 12.0] {
                let mask = mask.with_option("rotation", number_to_value(angle));
                let mut shapes = lines();
                shapes.push(mask.clone());
                let hidden = dressed(document(shapes), dressing.clone());
                for (drawing, picture) in every_drawing(&rig, &hidden).iter().enumerate() {
                    let share = red_share(picture);
                    assert!(
                        share < f64::EPSILON,
                        "backdrop {index}, {}, turned {angle}, drawing {drawing}: {share}",
                        mask.kind
                    );
                }
            }
        }
    }
}

fn a_mask_over_the_margin_lets_nothing_through(rig: &Rig) {
    let (rig, _) = grey_rig(rig);
    let clear = Dressing::new(Background::Transparent, 25, 0, 0);
    for mask in every_mask(-60.0, -60.0, 100.0, 90.0) {
        let shapes = vec![red_block(-20.0, -20.0, 40.0, 40.0), mask.clone()];
        let result = rig.export(&dressed(document(shapes), clear.clone()));
        let (across, down) = ((result.width - 200) / 2, (result.height - 120) / 2);
        for y in 0..down + 28 {
            for x in 0..across + 38 {
                assert_eq!(result.at(x, y)[3], 255, "{}: {x} {y}", mask.kind);
            }
        }
        assert_eq!(result.at(across + 60, 3)[3], 0, "{}", mask.kind);
    }
}

fn a_mask_smooths_the_edge_of_the_image(rig: &Rig) {
    let (rig, _) = grey_rig(rig);
    let navy = Dressing::new(Background::Color { color: NAVY }, 25, 0, 0);
    let bare = rig.export(&dressed(document(vec![]), navy.clone()));
    let margin = (bare.width - 200) / 2;
    let step = |picture: &Picture, y: i32| {
        let (outside, inside) = (picture.at(margin - 1, y), picture.at(margin, y));
        inside[0].abs_diff(outside[0])
    };
    let [blur, ..] = every_mask(-20.0, 30.0, 60.0, 40.0);
    let blurred = rig.export(&dressed(document(vec![blur]), navy));
    let middle = margin + 50;
    assert!(step(&bare, middle) > 90);
    assert!(step(&blurred, middle) < 20, "{}", step(&blurred, middle));
    assert_eq!(step(&blurred, margin + 5), step(&bare, margin + 5));
    assert_eq!(
        blurred.at(margin + 150, middle),
        bare.at(margin + 150, middle)
    );
    assert_eq!(blurred.at(2, 2), bare.at(2, 2));
}

fn a_mask_at_a_round_corner_hides_what_leaves_it(rig: &Rig) {
    let (rig, _) = grey_rig(rig);
    let round = Dressing::new(Background::Color { color: NAVY }, 25, 60, 0);
    let line = red_block(2.0, 2.0, 60.0, 3.0);
    let bare = dressed(document(vec![line.clone()]), round.clone());
    assert!(red_share(&rig.export(&bare)) > 0.001);
    for mask in every_mask(0.0, 0.0, 90.0, 40.0) {
        let hidden = dressed(document(vec![line.clone(), mask.clone()]), round.clone());
        let share = red_share(&rig.export(&hidden));
        assert!(share < f64::EPSILON, "{}: {share}", mask.kind);
    }
}

fn a_mask_cut_by_a_crop_still_hides_what_is_moved_below_it(rig: &Rig) {
    let (rig, _) = grey_rig(rig);
    let navy = Dressing::new(Background::Color { color: NAVY }, 25, 0, 0);
    for mask in every_mask(90.0, 30.0, 110.0, 40.0) {
        let shapes = vec![red_block(100.0, 45.0, 80.0, 3.0), mask.clone()];
        let mut session = EditSession::new(dressed(document(shapes), navy.clone()));
        session.set_picture_size(200, 120);
        session.set_crop(Some(Crop {
            x: 0,
            y: 0,
            width: 160,
            height: 120,
        }));
        let cut = rig.export(session.document());
        assert!(red_share(&cut) < f64::EPSILON, "{}", mask.kind);
        session.select(Some(1));
        session.nudge_selected(1.0, 0.0);
        let moved = red_share(&rig.export(session.document()));
        assert!(moved < f64::EPSILON, "{}: {moved}", mask.kind);
    }
}

fn a_great_mask_keeps_the_shadow_everywhere(rig: &Rig) {
    let grey = plain_texture(2400, 300, |_, _| [128, 128, 128, 255]);
    let rig = rig_with(rig, grey);
    let white = Color {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };
    let dressing = Dressing::new(Background::Color { color: white }, 25, 0, 100);
    let bare = rig.export(&dressed(document(vec![]), dressing.clone()));
    let radius = [("radius", number_to_value(8.0))];
    let mask = boxed("blur", 380.0, -200.0, 2300.0, 700.0, &radius);
    let result = rig.export(&dressed(document(vec![mask]), dressing));
    let (across, down) = ((bare.width - 2400) / 2, (bare.height - 300) / 2);
    for beyond in [14, 17, 20] {
        let (x, y) = (across + 2400 + beyond, down + 200);
        assert!(
            bare.at(x, y)[0] < 250,
            "there is a shadow: {:?}",
            bare.at(x, y)
        );
        assert!(
            near(bare.at(x, y), result.at(x, y), 12),
            "{beyond}: {:?} {:?}",
            bare.at(x, y),
            result.at(x, y)
        );
    }
}

fn a_mask_cut_by_a_crop_stays_on_the_image(rig: &Rig) {
    let (rig, _) = grey_rig(rig);
    let navy = Dressing::new(Background::Color { color: NAVY }, 25, 0, 0);
    for mask in every_mask(90.0, 30.0, 110.0, 40.0) {
        let below = red_block(-20.0, 45.0, 120.0, 10.0);
        let mut cut = dressed(document(vec![below, mask.clone()]), navy.clone());
        cut.crop = Some(Crop {
            x: 0,
            y: 0,
            width: 160,
            height: 120,
        });
        let result = rig.export(&cut);
        let right = (result.width - 160) / 2 + 160;
        let plain = [NAVY.r, NAVY.g, NAVY.b, 255];
        for x in right..result.width {
            for y in 0..result.height {
                assert_eq!(result.at(x, y), plain, "{}: {x} {y}", mask.kind);
            }
        }
    }
}

fn the_spotlight_dims_the_shadow_everywhere(rig: &Rig) {
    let rig = rig_with(rig, plain_texture(1880, 940, |_, _| [90, 90, 90, 255]));
    let clear = Dressing::new(Background::Transparent, 8, 0, 100);
    let away = half_dimmed(-900.0, -900.0, 20.0, 20.0);
    let bare = rig.export(&dressed(document(vec![]), clear.clone()));
    let result = rig.export(&dressed(document(vec![away]), clear));
    let tile_end = 2047;
    let middle = result.height / 2;
    let (last, next) = (result.at(tile_end, middle), result.at(tile_end + 1, middle));
    assert!(bare.at(tile_end + 1, middle)[3] > 10, "there is a shadow");
    assert!(last[3] > bare.at(tile_end, middle)[3] + 10, "{last:?}");
    assert!(last[3].abs_diff(next[3]) <= 4, "{last:?} {next:?}");
    assert!(near(last, next, 8), "{last:?} {next:?}");
}

fn half_dimmed(x: f32, y: f32, width: f32, height: f32) -> Shape {
    let options = [("dimming", number_to_value(0.5))];
    boxed("spotlight", x, y, width, height, &options)
}

fn halved([red, green, blue, alpha]: [u8; 4]) -> [u8; 4] {
    [red / 2, green / 2, blue / 2, alpha]
}

fn the_spotlight_dims_the_whole_backdrop(rig: &Rig) {
    let (rig, second) = grey_rig(rig);
    let mut dressings = backdrops_to_try(second);
    dressings.push(Dressing::new(Background::Blur, 25, 10, 0));
    for (index, dressing) in dressings.into_iter().enumerate() {
        let bare = every_drawing(&rig, &dressed(document(vec![]), dressing.clone()));
        let away = half_dimmed(-900.0, -900.0, 20.0, 20.0);
        let dimmed = every_drawing(&rig, &dressed(document(vec![away]), dressing.clone()));
        let inside = half_dimmed(-15.0, 40.0, 60.0, 30.0);
        let lit = every_drawing(&rig, &dressed(document(vec![inside]), dressing));
        for (drawing, ((bare, dimmed), lit)) in bare.iter().zip(&dimmed).zip(&lit).enumerate() {
            let (mut wrong, mut bright, mut all, mut far) = (0, 0, 0, 0);
            for y in 0..bare.height {
                for x in 0..bare.width {
                    let (sharp, dark, spot) = (bare.at(x, y), dimmed.at(x, y), lit.at(x, y));
                    wrong += i32::from(!near(dark, halved(sharp), 3));
                    far += i32::from(!near(dark, halved(sharp), 40));
                    bright += i32::from(near(spot, sharp, 3) && !near(spot, dark, 3));
                    all += 1;
                }
            }
            assert!(
                far == 0 && wrong * 50 < all,
                "backdrop {index}, drawing {drawing}: {wrong} {far}"
            );
            assert!(
                bright > 100,
                "backdrop {index}, drawing {drawing}: {bright}"
            );
        }
        let (bare, lit) = (&bare[0], &lit[0]);
        let count = (0..bare.height)
            .flat_map(|y| (0..bare.width).map(move |x| (x, y)))
            .filter(|(x, y)| near(bare.at(*x, *y), lit.at(*x, *y), 1))
            .count();
        assert!((1500..2000).contains(&count), "backdrop {index}: {count}");
    }
}

fn the_spotlight_leaves_what_is_empty_transparent(rig: &Rig) {
    let (rig, second) = grey_rig(rig);
    let clear = Dressing::new(Background::Transparent, 25, 10, 40);
    let fan = clear
        .clone()
        .with_second(Some(second))
        .with_layout(CaptureLayout::Fan);
    for dressing in [clear, fan] {
        let block = red_block(-20.0, 40.0, 60.0, 30.0);
        let bare = dressed(document(vec![block.clone()]), dressing.clone());
        let spots = vec![
            block,
            half_dimmed(120.0, 20.0, 30.0, 30.0),
            half_dimmed(-900.0, -900.0, 20.0, 20.0),
        ];
        let lit = dressed(document(spots), dressing);
        for (bare, lit) in every_drawing(&rig, &bare)
            .iter()
            .zip(&every_drawing(&rig, &lit))
        {
            let (mut darker, mut stained) = (0, 0);
            for y in 0..bare.height {
                for x in 0..bare.width {
                    let (before, after) = (bare.at(x, y), lit.at(x, y));
                    stained += i32::from(before[3] == 0 && after[3] > 2);
                    if before[3] == 255 {
                        darker += i32::from(after[0] < before[0] / 2 + 6);
                    }
                }
            }
            assert!(stained * 200 < bare.width * bare.height, "{stained}");
            assert!(darker * 3 > bare.width * bare.height / 2, "{darker}");
        }
    }
}

fn the_spotlight_cut_by_a_crop_lights_only_the_image(rig: &Rig) {
    let (rig, _) = grey_rig(rig);
    let navy = Dressing::new(Background::Color { color: NAVY }, 25, 0, 0);
    let mut cut = dressed(document(vec![half_dimmed(20.0, 30.0, 60.0, 40.0)]), navy);
    cut.crop = Some(Crop {
        x: 50,
        y: 0,
        width: 150,
        height: 120,
    });
    let result = rig.export(&cut);
    let (across, down) = ((result.width - 150) / 2, (result.height - 120) / 2);
    let sharp = [NAVY.r, NAVY.g, NAVY.b, 255];
    assert_eq!(result.at(across + 10, down + 50), [128, 128, 128, 255]);
    assert!(near(
        result.at(across + 60, down + 50),
        [64, 64, 64, 255],
        2
    ));
    for x in 0..across {
        assert!(near(result.at(x, down + 50), halved(sharp), 2), "{x}");
    }
}

fn a_mask_keeps_the_dimming_of_a_spotlight_below_it(rig: &Rig) {
    let (rig, _) = grey_rig(rig);
    let navy = Dressing::new(Background::Color { color: NAVY }, 25, 0, 0);
    let away = half_dimmed(-900.0, -900.0, 20.0, 20.0);
    let dimmed = rig.export(&dressed(document(vec![away.clone()]), navy.clone()));
    for mask in &every_mask(-60.0, -60.0, 60.0, 90.0)[..2] {
        let both = dressed(document(vec![away.clone(), mask.clone()]), navy.clone());
        let result = rig.export(&both);
        for y in 0..60 {
            assert!(
                near(result.at(0, y), dimmed.at(0, y), 3),
                "{}: {y}",
                mask.kind
            );
        }
    }
}

fn what_only_the_editor_shows(rig: &Rig) {
    the_marks_of_the_editor_show_on_every_background(rig);
    the_color_sampler_reads_the_pixel_it_is_given(rig);
}

#[test]
fn rendering_suite() {
    let Some(rig) = rig() else {
        return;
    };
    untouched_image_is_reproduced_exactly(&rig);
    masks_are_opaque_and_cheap(&rig);
    outlines_and_lines_are_drawn_where_they_belong(&rig);
    arrows_follow_their_curve(&rig);
    translucent_arrows_are_one_homogeneous_shape(&rig);
    text_steps_and_strokes_are_drawn(&rig);
    translucent_effects_blend_with_the_image(&rig);
    the_spotlight_dims_everything_around_it(&rig);
    the_rounded_spotlight_dims_its_corners_only(&rig);
    a_turned_rectangle_is_drawn_turned_around_its_centre(&rig);
    a_turned_blur_and_a_turned_pixelation_cover_exactly_their_turned_area(&rig);
    a_turned_blur_on_the_image_edge_stays_opaque(&rig);
    turned_points_draw_a_line_and_a_stroke_where_they_were_turned(&rig);
    a_bubble_is_drawn_with_a_filled_body_an_outline_and_a_tail(&rig);
    the_cartoon_lettering_is_really_another_font(&rig);
    layers_follow_their_order(&rig);
    a_crop_keeps_the_region_and_its_coordinates(&rig);
    dressed_pictures(&rig);
    blur_covers_only_its_region_and_follows_it(&rig);
    a_hidden_layer_stays_hidden_under_an_effect(&rig);
    a_blur_stays_opaque_near_the_edges_of_the_image(&rig);
    pixelation_makes_uniform_cells_and_follows_its_region(&rig);
    an_annotation_after_a_mask_stays_sharp(&rig);
    the_precise_look_is_the_look_of_every_older_shape(&rig);
    hand_drawn_looks(&rig);
    what_the_options_do(&rig);
    the_export_matches_the_preview(&rig);
    hidden_objects_are_not_drawn_and_locked_ones_are(&rig);
    what_only_the_editor_shows(&rig);
    the_png_export_carries_pixels_and_nothing_else(&rig);
    editor_panels(&rig.renderer);
    crate::asset_grid::view_tests::the_list_is_built_only_when_asked_for_and_shares_the_grid_model(
    );
    crate::asset_grid::mosaic_tests::the_mosaic_is_built_only_when_asked_for_and_shares_the_grid_model();
    crate::asset_grid::mosaic_tests::the_mosaic_rows_fill_the_width_and_scrolling_brings_other_tiles();
    crate::asset_grid::mosaic_tests::a_click_selects_and_the_keys_move_the_cursor();
    crate::asset_grid::mosaic_tests::a_tile_waiting_for_its_drag_stays_when_an_image_arrives();
    crate::asset_grid::mosaic_tests::the_three_sizes_set_the_row_height_and_the_zoom_actions_step_them();
    crate::asset_grid::mosaic_tests::a_mosaic_built_after_the_size_was_chosen_starts_with_it();
    crate::asset_grid::mosaic_tests::the_lasso_chooses_what_it_covers();
    mosaic_lists();
    crate::backup_tests::the_button_waits_for_a_folder_and_the_trash_switch_follows_the_trash();
    crate::backup_tests::the_window_stays_narrow_whatever_the_length_of_the_folder_path();
    crate::export_progress_tests::the_export_dialog_shows_the_count_the_bar_and_a_cancel_request();
    crate::preferences_tests::the_preferences_window();
    crate::asset_grid::list_tests::the_row_density_marks_the_list_and_a_list_built_later_starts_with_it();
    crate::asset_grid::mosaic_tests::the_spacing_setting_changes_the_gap_between_the_thumbnails_at_once();
    crate::backup_tests::a_backup_writes_a_verified_archive_and_says_so();
    crate::backup_tests::the_trash_is_saved_only_when_the_switch_is_on();
    crate::backup_tests::a_failing_plan_shows_the_reason_and_leaves_nothing_behind();
    crate::backup_tests::cancelling_before_the_start_closes_the_window_without_writing();
    crate::backup_tests::a_backup_cancelled_while_running_closes_the_window_and_leaves_nothing();
    crate::backup_tests::the_restore_button_needs_both_a_backup_and_a_folder();
    crate::backup_tests::a_restored_backup_becomes_a_new_library_that_the_button_opens();
    crate::backup_tests::a_restoration_tells_how_many_images_the_backup_lacks();
    crate::backup_tests::a_file_that_is_not_a_backup_is_refused_and_creates_nothing();
    crate::backup_tests::a_restoration_cancelled_while_running_closes_the_window_and_leaves_nothing(
    );
    crate::batch_rename_tests::the_dialog_opens_on_replace_with_nothing_to_apply();
    crate::batch_rename_tests::typing_in_the_replace_fields_shows_the_new_names_and_enables_the_button();
    crate::batch_rename_tests::the_add_and_number_modes_build_their_rules();
    crate::batch_rename_tests::a_name_that_would_be_empty_blocks_the_button_and_says_so();
    crate::batch_rename_tests::one_empty_name_blocks_the_button_even_when_other_names_would_change(
    );
    crate::batch_rename_tests::the_button_hands_the_rule_over_once_and_closes_the_dialog();
    crate::batch_rename_tests::a_long_selection_previews_only_the_first_rows_and_says_how_many_are_left();
    crate::asset_grid::view_tests::the_headers_and_the_sort_settings_follow_each_other();
    crate::asset_grid::view_tests::a_click_on_a_star_reports_the_row_and_changes_nothing_else();
    crate::asset_grid::list_tests::the_rows_follow_the_callbacks_whether_they_come_before_or_after_the_list();
    crate::asset_grid::list_tests::every_cell_of_a_row_knows_its_asset_and_the_row_can_be_found();
    crate::asset_grid::list_tests::dragging_any_cell_of_a_row_carries_that_row_or_the_whole_selection();
    crate::asset_grid::list_tests::a_long_name_gets_a_tooltip_and_a_short_one_does_not();
    crate::asset_grid::list_tests::the_list_thumbnail_size_changes_the_pictures_the_column_and_the_rows();
    crate::asset_grid::list_tests::the_enlarge_and_shrink_actions_step_the_list_size_and_leave_the_grid_alone();
    crate::asset_grid::list_tests::a_list_built_after_the_size_was_chosen_starts_with_it();
    crate::asset_grid::list_tests::every_visible_row_watches_the_pointer_once();
    crate::asset_grid::list_tests::the_cells_of_the_list_are_freed_when_another_view_is_shown();
    crate::asset_grid::list_tests::a_stored_layout_is_applied_when_the_list_is_built_and_when_it_changes();
    crate::asset_grid::list_tests::the_header_menu_actions_hide_columns_reset_them_and_report_once_settled();
    crate::asset_grid::list_tests::a_right_click_is_recognised_on_the_header_and_not_on_the_rows();
    crate::asset_grid::list_tests::the_tags_and_collections_columns_cost_nothing_while_hidden();
    crate::asset_grid::list_tests::showing_the_tags_column_asks_in_batches_and_fills_the_cells();
    crate::asset_grid::list_tests::a_refresh_forgets_the_relations_and_asks_again_for_the_rows_on_screen();
    crate::asset_grid::list_tests::the_footer_exists_only_in_the_list_and_counts_the_shown_and_selected_assets();
    crate::asset_grid::list_tests::the_footer_follows_the_assets_that_come_and_go();
    crate::asset_grid::list_tests::every_column_title_can_take_the_keyboard_focus();
    crate::asset_grid::list_tests::the_footer_can_be_turned_off_and_back_on();
    crate::asset_grid::list_tests::tags_are_pills_that_fit_the_column_and_end_with_a_count_when_they_do_not();
    crate::asset_grid::list_tests::every_column_but_the_thumbnail_can_be_sorted_from_its_header();
    crate::asset_grid::list_tests::sorting_by_tags_loads_the_tags_of_every_asset_and_orders_the_rows_by_them();
    crate::asset_grid::list_tests::sorting_by_favorite_puts_the_favorites_first_and_follows_a_new_favorite();
    crate::asset_details::date_tests::the_file_section_shows_the_dates_that_are_known_and_hides_the_others();
    crate::asset_grid::list_tests::the_file_date_columns_start_hidden_show_days_and_leave_unknown_dates_empty();
    crate::asset_grid::list_tests::the_header_hides_the_zoom_controls_in_list_mode();
    crate::zoom_comparison_tests::the_original_fades_in_inside_the_frame_of_the_annotated_image(
        &rig.renderer,
    );
}
