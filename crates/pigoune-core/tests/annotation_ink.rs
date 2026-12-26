use pigoune_core::annotations::{
    BUBBLE, Geometry, Ink, Nib, Options, PathStep, Point, Rect, Roughness, Shape, Stroke,
    bubble_parts, dash_pattern, hit, ink_ellipse, ink_line, ink_outline, ink_rectangle,
};
use serde_json::json;

const LEVELS: [Roughness; 2] = [Roughness::Sketchy, Roughness::VerySketchy];
const DASHES: [&str; 3] = ["solid", "dashed", "dotted"];
const WIDTHS: [f32; 5] = [1.0, 3.0, 6.0, 16.0, 60.0];

fn point(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn area(width: f32, height: f32) -> Rect {
    Rect {
        x: 40.0,
        y: 30.0,
        width,
        height,
    }
}

fn nib(level: Roughness, seed: u32, width: f32, dash: &str) -> Nib {
    Nib {
        level,
        seed,
        width,
        pattern: dash_pattern(dash, width),
    }
}

fn every_nib(seed: u32) -> Vec<Nib> {
    let mut nibs = Vec::new();
    for level in LEVELS {
        for dash in DASHES {
            for width in WIDTHS {
                nibs.push(nib(level, seed, width, dash));
            }
        }
    }
    nibs
}

fn bubble_outlines(form: &str, bounds: Rect) -> Vec<Vec<Point>> {
    let shape = Shape::new(
        "bubble",
        Geometry::Box(bounds),
        Options::defaults(BUBBLE.options),
    )
    .with_option("form", json!(form));
    bubble_parts(&shape).unwrap_or_default()
}

fn every_shape(bounds: Rect, nib: Nib) -> Vec<(String, Ink)> {
    let end = point(bounds.x + bounds.width, bounds.y + bounds.height);
    let mut inks = vec![
        (
            "line".to_owned(),
            ink_line(point(bounds.x, bounds.y), end, nib),
        ),
        ("ellipse".to_owned(), ink_ellipse(bounds, nib)),
        ("rectangle".to_owned(), ink_rectangle(bounds, 0.0, nib)),
        ("rounded".to_owned(), ink_rectangle(bounds, 24.0, nib)),
    ];
    for form in ["oval", "rounded", "cloud"] {
        for (index, outline) in (0_u32..).zip(bubble_outlines(form, bounds)) {
            inks.push((
                format!("{form} {index}"),
                ink_outline(&outline, nib, index * 64),
            ));
        }
    }
    inks
}

fn ends(stroke: &Stroke) -> Vec<Point> {
    stroke
        .iter()
        .map(|step| match *step {
            PathStep::MoveTo(to)
            | PathStep::LineTo(to)
            | PathStep::QuadTo(_, to)
            | PathStep::CubicTo(_, _, to) => to,
        })
        .collect()
}

fn controls(ink: &Ink) -> Vec<Point> {
    ink.strokes
        .iter()
        .flatten()
        .flat_map(|step| match *step {
            PathStep::MoveTo(a) | PathStep::LineTo(a) => vec![a],
            PathStep::QuadTo(a, b) => vec![a, b],
            PathStep::CubicTo(a, b, c) => vec![a, b, c],
        })
        .collect()
}

fn signed_area(stroke: &Stroke) -> f32 {
    let points = ends(stroke);
    let origin = points[0];
    points
        .windows(2)
        .map(|pair| {
            (pair[0].x - origin.x) * (pair[1].y - origin.y)
                - (pair[1].x - origin.x) * (pair[0].y - origin.y)
        })
        .sum::<f32>()
        / 2.0
}

fn distance(a: Point, b: Point) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn center_of_a_dot(stroke: &Stroke) -> Point {
    let points = ends(stroke);
    point(
        f32::midpoint(points[0].x, points[2].x),
        f32::midpoint(points[1].y, points[3].y),
    )
}

#[test]
fn every_shape_is_drawn_with_valid_numbers_at_every_size_and_width() {
    let sizes = [
        (0.0, 0.0),
        (0.5, 0.5),
        (4.0, 3.0),
        (12.0, 200.0),
        (300.0, 5.0),
        (220.0, 130.0),
        (7000.0, 4000.0),
    ];
    for (width, height) in sizes {
        for nib in every_nib(7) {
            for (name, ink) in every_shape(area(width, height), nib) {
                for at in controls(&ink).iter().chain(&ink.inside) {
                    assert!(
                        at.x.is_finite() && at.y.is_finite(),
                        "{name} {width}x{height} {nib:?}"
                    );
                }
                if width >= 4.0 {
                    assert!(!ink.strokes.is_empty(), "{name} {width}x{height} {nib:?}");
                }
            }
        }
    }
}

fn flattened(stroke: &Stroke) -> Vec<Point> {
    let mut points: Vec<Point> = Vec::new();
    for step in stroke {
        match *step {
            PathStep::CubicTo(first, second, to) => {
                let from = points[points.len() - 1];
                points.extend((1..=6_u8).map(|index| {
                    let t = f32::from(index) / 6.0;
                    let u = 1.0 - t;
                    let blend = |a: f32, b: f32, c: f32, d: f32| {
                        u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
                    };
                    point(
                        blend(from.x, first.x, second.x, to.x),
                        blend(from.y, first.y, second.y, to.y),
                    )
                }));
            }
            PathStep::MoveTo(to) | PathStep::LineTo(to) | PathStep::QuadTo(_, to) => {
                points.push(to);
            }
        }
    }
    points
}

fn winding(polygons: &[Vec<Point>], at: Point) -> i32 {
    let mut turns = 0;
    for polygon in polygons {
        for (index, from) in polygon.iter().enumerate() {
            let to = polygon[(index + 1) % polygon.len()];
            let side = (to.x - from.x) * (at.y - from.y) - (at.x - from.x) * (to.y - from.y);
            if from.y <= at.y && to.y > at.y && side > 0.0 {
                turns += 1;
            } else if from.y > at.y && to.y <= at.y && side < 0.0 {
                turns -= 1;
            }
        }
    }
    turns
}

#[test]
fn a_damaged_document_never_stops_the_drawing_nor_fills_the_memory() {
    let sides = [
        -300.0,
        -1.0,
        0.0,
        1.0,
        90_000.0,
        1.0e25,
        1.2e38,
        3.0e38,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];
    for width in sides {
        for height in sides {
            for nib in DASHES.map(|dash| nib(Roughness::VerySketchy, u32::MAX, 1.0, dash)) {
                for (name, ink) in every_shape(area(width, height), nib) {
                    let count = ink.strokes.len();
                    assert!(count < 120_000, "{name} {width}x{height}: {count} {nib:?}");
                    for at in controls(&ink) {
                        assert!(at.x.is_finite() && at.y.is_finite(), "{name}");
                    }
                }
            }
        }
    }
    let wide = nib(Roughness::Sketchy, 1, 900.0, "solid");
    assert!(!ink_ellipse(area(300.0, 200.0), wide).strokes.is_empty());
}

#[test]
fn a_shape_drawn_from_right_to_left_looks_like_the_same_shape() {
    let nib = nib(Roughness::Sketchy, 4, 6.0, "solid");
    let bounds = area(200.0, 100.0);
    let backwards = Rect {
        x: bounds.x + 200.0,
        y: bounds.y + 100.0,
        width: -200.0,
        height: -100.0,
    };
    assert_eq!(ink_ellipse(backwards, nib), ink_ellipse(bounds, nib));
    assert_eq!(
        ink_rectangle(backwards, 9.0, nib),
        ink_rectangle(bounds, 9.0, nib)
    );
}

#[test]
fn the_visible_stroke_of_a_very_large_shape_can_still_be_clicked() {
    for kind in ["rectangle", "ellipse", "line"] {
        for seed in 0..30 {
            let bounds = area(4000.0, 2400.0);
            let end = point(bounds.x + bounds.width, bounds.y + bounds.height);
            let geometry = if kind == "line" {
                Geometry::TwoPoints {
                    from: point(bounds.x, bounds.y),
                    to: end,
                }
            } else {
                Geometry::Box(bounds)
            };
            let shape = Shape::new(kind, geometry, Options::new())
                .with_option("roughness", json!("very_sketchy"))
                .with_option("width", json!(6.0))
                .with_seed(seed);
            let ink = match kind {
                "rectangle" => ink_rectangle(bounds, 0.0, shape.nib()),
                "ellipse" => ink_ellipse(bounds, shape.nib()),
                _ => ink_line(point(bounds.x, bounds.y), end, shape.nib()),
            };
            for at in ink.inside.iter().skip(ink.inside.len() / 8) {
                assert!(hit(&shape, *at, 9.0), "{kind} seed {seed} at {at:?}");
            }
            let far = point(bounds.x + 2000.0, bounds.y + 900.0);
            assert!(!hit(&shape, far, 9.0), "{kind}");
        }
    }
}

#[test]
fn a_solid_stroke_has_no_hole_along_its_way() {
    for level in LEVELS {
        for width in WIDTHS {
            for seed in 0..12 {
                let nib = nib(level, seed, width, "solid");
                for (name, ink) in every_shape(area(220.0, 130.0), nib) {
                    let polygons: Vec<Vec<Point>> = ink.strokes.iter().map(flattened).collect();
                    let goes_on_past_the_start = !["line", "cloud 0"].contains(&name.as_str());
                    let past_the_seam = if goes_on_past_the_start {
                        ink.inside.len() / 8
                    } else {
                        0
                    };
                    for at in ink.inside.iter().skip(past_the_seam) {
                        assert_ne!(winding(&polygons, *at), 0, "{name} {nib:?} at {at:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn every_dot_turns_the_same_way_so_that_overlaps_stay_filled() {
    for seed in 0..40 {
        for nib in every_nib(seed) {
            for (name, ink) in every_shape(area(220.0, 130.0), nib) {
                for dot in ink.strokes.iter().filter(|stroke| stroke.len() == 5) {
                    assert!(signed_area(dot) < 0.0, "{name} {nib:?}");
                }
            }
        }
    }
}

#[test]
fn a_solid_outline_is_a_few_long_gestures_and_never_a_crowd_of_small_pieces() {
    for level in LEVELS {
        for seed in 0..40 {
            let nib = nib(level, seed, 6.0, "solid");
            for (name, ink) in every_shape(area(220.0, 130.0), nib) {
                let most = if name == "cloud 0" { 130 } else { 48 };
                assert!(ink.strokes.len() <= most, "{name} {}", ink.strokes.len());
            }
        }
    }
}

#[test]
fn dots_are_evenly_spread_around_a_shape_and_never_pile_up() {
    for level in LEVELS {
        for seed in 0..40 {
            let nib = nib(level, seed, 6.0, "dotted");
            let period = nib.pattern.map(|[dot, gap]| dot + gap).expect("a pattern");
            for (name, ink) in every_shape(area(220.0, 130.0), nib) {
                if name.starts_with("cloud") {
                    continue;
                }
                let dots: Vec<Point> = ink.strokes.iter().map(center_of_a_dot).collect();
                for pair in dots.windows(2) {
                    let gap = distance(pair[0], pair[1]) / period;
                    assert!((0.6..=1.5).contains(&gap), "{name} seed {seed}: {gap}");
                }
            }
        }
    }
}

#[test]
fn the_dashes_go_all_around_without_a_wide_gap() {
    for level in LEVELS {
        for seed in 0..40 {
            let nib = nib(level, seed, 6.0, "dashed");
            let [dash, gap] = nib.pattern.expect("a pattern");
            for (name, ink) in every_shape(area(220.0, 130.0), nib) {
                let drawn: Vec<Point> = ink.strokes.iter().flat_map(ends).collect();
                for at in &ink.inside {
                    let nearest = drawn
                        .iter()
                        .map(|other| distance(*at, *other))
                        .fold(f32::INFINITY, f32::min);
                    assert!(nearest < gap + dash / 2.0, "{name} seed {seed}: {nearest}");
                }
            }
        }
    }
}

#[test]
fn the_fill_follows_the_stroke_and_leaves_no_empty_strip() {
    for level in LEVELS {
        for seed in 0..60 {
            let nib = nib(level, seed, 6.0, "solid");
            for (name, ink) in every_shape(area(220.0, 130.0), nib) {
                let drawn: Vec<Point> = ink.strokes.iter().flat_map(ends).collect();
                let far = ink
                    .inside
                    .iter()
                    .filter(|at| {
                        drawn
                            .iter()
                            .all(|other| distance(**at, *other) > nib.width * 1.2)
                    })
                    .count();
                assert!(far * 20 <= ink.inside.len(), "{name} seed {seed}: {far}");
            }
        }
    }
}

#[test]
fn the_stroke_stays_near_the_shape_it_draws() {
    for level in LEVELS {
        let reach = if level == Roughness::Sketchy {
            16.0
        } else {
            26.0
        };
        for seed in 0..100 {
            let nib = nib(level, seed, 6.0, "solid");
            let bounds = area(300.0, 200.0);
            for ink in [
                ink_rectangle(bounds, 0.0, nib),
                ink_rectangle(bounds, 24.0, nib),
                ink_ellipse(bounds, nib),
            ] {
                for at in ink.strokes.iter().flat_map(ends) {
                    let beyond = (bounds.x - at.x)
                        .max(at.x - bounds.x - bounds.width)
                        .max(bounds.y - at.y)
                        .max(at.y - bounds.y - bounds.height);
                    assert!(beyond <= reach, "{level:?} seed {seed}: {beyond}");
                }
            }
        }
    }
}

#[test]
fn the_same_seed_always_draws_the_same_ink_and_another_seed_does_not() {
    let bounds = area(220.0, 130.0);
    for level in LEVELS {
        for dash in DASHES {
            let draw = |seed| every_shape(bounds, nib(level, seed, 6.0, dash));
            assert_eq!(draw(5), draw(5));
            for ((name, first), (_, second)) in draw(5).iter().zip(&draw(6)) {
                assert_ne!(first, second, "{name}");
            }
        }
    }
}

#[test]
fn a_slightly_larger_shape_keeps_the_same_hand_instead_of_boiling() {
    for level in LEVELS {
        for seed in 0..40 {
            let nib = nib(level, seed, 6.0, "solid");
            let small = every_shape(area(220.0, 130.0), nib);
            let large = every_shape(area(221.0, 130.0), nib);
            for ((name, small), (_, large)) in small.iter().zip(&large) {
                for at in &small.inside {
                    let nearest = large
                        .inside
                        .iter()
                        .map(|other| distance(*at, *other))
                        .fold(f32::INFINITY, f32::min);
                    assert!(nearest < 4.0, "{name} seed {seed}: {nearest}");
                }
            }
        }
    }
}

#[test]
fn the_stronger_level_is_freer_than_the_subtle_one() {
    let widest = |level| {
        (0..100)
            .flat_map(|seed| {
                let line = ink_line(
                    point(0.0, 0.0),
                    point(400.0, 0.0),
                    nib(level, seed, 6.0, "solid"),
                );
                line.strokes.iter().flat_map(ends).collect::<Vec<_>>()
            })
            .map(|at| at.y.abs())
            .fold(0.0, f32::max)
    };
    assert!(widest(Roughness::Sketchy) > 5.0);
    assert!(widest(Roughness::VerySketchy) > widest(Roughness::Sketchy) * 1.3);
}

#[test]
fn a_thinner_nib_keeps_the_proportions_of_its_dashes() {
    let thick = nib(Roughness::Sketchy, 1, 10.0, "dashed");
    let thin = thick.at_most(5.0);
    let halved = thick.pattern.map(|[dash, gap]| [dash / 2.0, gap / 2.0]);
    assert_eq!((thin.width, thin.pattern), (5.0, halved));
    assert_eq!(thick.at_most(50.0), thick);
}

#[test]
fn the_ink_of_a_fixed_seed_never_changes_silently() {
    let line = ink_line(
        point(0.0, 0.0),
        point(100.0, 50.0),
        nib(Roughness::Sketchy, 42, 6.0, "solid"),
    );
    let drawn = ends(&line.strokes[0]);
    let text: Vec<String> = drawn
        .iter()
        .step_by(drawn.len() / 6)
        .map(|at| format!("{:.2},{:.2}", at.x, at.y))
        .collect();
    assert_eq!(
        text.join(" "),
        "-3.69,3.88 27.67,18.86 70.37,39.15 100.13,48.53 71.76,32.48 28.30,13.31"
    );
}
