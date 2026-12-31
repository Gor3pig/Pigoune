use pigoune_core::annotations::{
    AnnotationDocument, Background, CanvasFormat, CaptureFrame, CaptureLayout, Color, Companion,
    CompanionFormat, Crop, Dressing, EditSession, Geometry, Interaction, LayerMove, OptionKind,
    Options, Point, Rect, Shape, Tool, Value, color_to_value, definition, definitions,
    estimated_text_extent, number_to_value, place_for_a_picture, rotated_bounds, shape_bounds,
};

const PICTURE: (u32, u32) = (1000, 800);
const REACH: f32 = 8.0;
const WHOLE: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: 1000.0,
    height: 800.0,
};

struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        u32::try_from(self.0 >> 40).expect("24 bits") % limit
    }

    fn one_in(&mut self, chances: u32) -> bool {
        self.below(chances) == 0
    }

    fn length(&mut self, from: i16, to: i16) -> f32 {
        let span = u32::from(to.abs_diff(from));
        let drawn = u16::try_from(self.below(span)).expect("a short span");
        f32::from(from) + f32::from(drawn)
    }

    fn place(&mut self) -> Point {
        Point {
            x: self.length(-300, 1300),
            y: self.length(-240, 1040),
        }
    }

    fn pick<T: Clone>(&mut self, choices: &[T]) -> T {
        let count = u32::try_from(choices.len()).expect("few choices");
        choices[usize::try_from(self.below(count)).expect("small")].clone()
    }

    fn color(&mut self) -> Color {
        let mut channel = || u8::try_from(self.below(256)).expect("a channel");
        Color {
            r: channel(),
            g: channel(),
            b: channel(),
            a: 255,
        }
    }

    fn value(&mut self, kind: OptionKind) -> Value {
        match kind {
            OptionKind::Color => color_to_value(self.color()),
            OptionKind::Opacity => number_to_value(self.length(0, 11) / 10.0),
            OptionKind::Number { min, max, .. } => {
                number_to_value(min + (max - min) * self.length(0, 101) / 100.0)
            }
            OptionKind::Choice(choices) => Value::from(self.pick(choices)),
            OptionKind::Toggle => Value::from(self.one_in(2)),
            OptionKind::Text => {
                Value::from(self.pick(&["", "Secret", "Two\nlines", "漢字", "   "]))
            }
        }
    }

    fn companion(&mut self) -> Companion {
        let content = [u8::try_from(self.below(4)).expect("small")];
        Companion::of(&content, CompanionFormat::Png)
    }

    fn crop(&mut self) -> Option<Crop> {
        let crop = Crop {
            x: self.below(500),
            y: self.below(400),
            width: 20 + self.below(480),
            height: 20 + self.below(380),
        };
        (!self.one_in(4)).then_some(crop)
    }

    fn dressing(&mut self) -> Dressing {
        let background = match self.below(5) {
            0 => Background::Transparent,
            1 => Background::Blur,
            2 => Background::Picture {
                file: self.companion(),
                tint: self.color(),
            },
            3 => Background::Gradient {
                start: self.color(),
                end: self.color(),
            },
            _ => Background::Color {
                color: self.color(),
            },
        };
        let second = self.one_in(3).then(|| self.companion());
        Dressing::new(background, self.below(41), self.below(61), self.below(101))
            .with_hidden(self.one_in(6))
            .with_format(self.pick(&[
                CanvasFormat::Auto,
                CanvasFormat::Square,
                CanvasFormat::Wide,
                CanvasFormat::Banner,
            ]))
            .with_frame(self.pick(&[
                CaptureFrame::None,
                CaptureFrame::Browser,
                CaptureFrame::InstantPhoto,
            ]))
            .with_second(second)
            .with_layout(self.pick(&CaptureLayout::ALL))
    }
}

fn started(document: AnnotationDocument) -> EditSession {
    let mut session = EditSession::new(document);
    session.set_picture_size(PICTURE.0, PICTURE.1);
    session.set_text_measurer(estimated_text_extent);
    let proportions = [0.4, 1.25, 1.6, 3.0];
    let companions = (0_u8..).map(|name| Companion::of(&[name], CompanionFormat::Png));
    session.know_proportions(companions.zip(proportions).collect());
    session
}

fn a_gesture(dice: &mut Dice, session: &mut EditSession, interaction: &mut Interaction) {
    let drawn: Vec<_> = definitions()
        .iter()
        .copied()
        .filter(|tool| tool.kind != "picture")
        .collect();
    let tool = if dice.one_in(2) {
        Tool::Select
    } else {
        Tool::Draw(dice.pick(&drawn))
    };
    let mut options = match tool {
        Tool::Draw(tool) => Options::defaults(tool.options),
        _ => Options::new(),
    };
    if let Tool::Draw(tool) = tool {
        for spec in tool.options {
            if dice.one_in(3) {
                options.set(spec.id, dice.value(spec.kind));
            }
        }
    }
    interaction.set_constrained(dice.one_in(5));
    let from = if dice.one_in(2) {
        dice.place()
    } else {
        session
            .selected_shape()
            .and_then(|shape| rotated_bounds(shape, Some(estimated_text_extent(shape))))
            .map_or(Point { x: 500.0, y: 400.0 }, |bounds| Point {
                x: bounds.x,
                y: bounds.y,
            })
    };
    interaction.press(session, tool, &options, from, REACH);
    for _ in 0..dice.below(4) {
        let to = dice.place();
        interaction.drag(session, to);
        if session.undo() {
            assert!(session.redo(), "undone in the middle of a gesture");
        }
    }
    if dice.one_in(8) {
        interaction.cancel(session);
    } else {
        let to = dice.place();
        interaction.release(session, to);
    }
}

fn some_id(dice: &mut Dice, session: &EditSession) -> Option<u32> {
    let ids: Vec<u32> = session.document().objects.iter().map(|o| o.id).collect();
    (!ids.is_empty()).then(|| dice.pick(&ids))
}

fn an_action(
    dice: &mut Dice,
    session: &mut EditSession,
    interaction: &mut Interaction,
    copied: &mut Vec<Shape>,
) {
    let id = some_id(dice, session);
    let moves = [
        LayerMove::Front,
        LayerMove::Forward,
        LayerMove::Backward,
        LayerMove::Back,
    ];
    match dice.below(24) {
        0..=6 => a_gesture(dice, session, interaction),
        7 => session.select(id),
        8 => {
            if let Some(id) = id {
                session.toggle_in_selection(id);
            }
        }
        9 => {
            session.select_all();
        }
        10 => {
            let (dx, dy) = (dice.length(-40, 41), dice.length(-40, 41));
            if session.is_a_group() {
                session.nudge_together(dx, dy);
            } else {
                session.nudge_selected(dx, dy);
            }
        }
        11 | 12 => change_an_option(dice, session),
        13 => {
            if session.is_a_group() {
                session.remove_together();
            } else {
                session.remove_selected();
            }
        }
        14 => {
            if session.is_a_group() {
                session.duplicate_together(20.0);
            } else {
                session.duplicate_selected(20.0);
            }
        }
        15 => *copied = session.selected_shapes().into_iter().cloned().collect(),
        16 => {
            if !copied.is_empty() {
                session.paste(copied, WHOLE, 20.0);
            }
        }
        17 => {
            let place = place_for_a_picture(400.0, 300.0, WHOLE);
            let picture = Shape::of_a_picture(dice.companion(), place);
            session.place(&picture, "Logo", 20.0);
        }
        18 => {
            let crop = dice.crop();
            session.set_crop(crop);
        }
        19 => {
            let dressing = dice.dressing();
            session.set_dressing((!dice.one_in(5)).then_some(dressing));
        }
        20 => {
            if let Some(dressing) = session.dressing().cloned() {
                let second = dressing.second.or_else(|| Some(dice.companion()));
                let dressing = dressing
                    .with_second(second)
                    .with_layout(dice.pick(&CaptureLayout::ALL));
                session.set_dressing(Some(dressing));
            }
        }
        21 => {
            session.move_selected(dice.pick(&moves));
        }
        22 => {
            if let Some(id) = id {
                let on = dice.one_in(2);
                if dice.one_in(2) {
                    session.set_hidden(id, on);
                } else {
                    session.set_locked(id, on);
                }
            }
        }
        _ => {
            if let (Some(id), Some(target)) = (id, some_id(dice, session)) {
                session.reorder_next_to(id, target, dice.one_in(2));
            }
        }
    }
}

fn belongs_to_another_look(shape: &Shape) -> bool {
    let resting = shape.options.get("rests_on");
    resting.is_some_and(|resting| {
        ["shown_in", "left"]
            .iter()
            .any(|mark| resting.get(mark).is_some())
    })
}

fn middle_and_width(shape: &Shape) -> Option<(f32, f32, f32)> {
    let bounds = rotated_bounds(shape, Some(estimated_text_extent(shape)))
        .or_else(|| shape_bounds(shape))?;
    Some((
        bounds.x + bounds.width / 2.0,
        bounds.y + bounds.height / 2.0,
        bounds.width,
    ))
}

fn is_over_such_a_picture(mask: &Shape, shapes: &[&Shape]) -> bool {
    let Some((x, y, _)) = middle_and_width(mask).filter(|_| mask.hides_content()) else {
        return false;
    };
    let pictures = shapes.iter().filter(|shape| shape.kind == "picture");
    pictures
        .filter(|picture| belongs_to_another_look(picture))
        .filter_map(|picture| rotated_bounds(picture, None))
        .any(|around| {
            (around.x..=around.x + around.width).contains(&x)
                && (around.y..=around.y + around.height).contains(&y)
        })
}

fn places(session: &EditSession) -> Vec<(f32, f32, f32, bool)> {
    let objects = &session.document().objects;
    let shapes: Vec<&Shape> = objects.iter().filter_map(|object| object.shape()).collect();
    let places = shapes.iter().filter_map(|shape| {
        let (x, y, width) = middle_and_width(shape)?;
        let is_elsewhere = belongs_to_another_look(shape) || is_over_such_a_picture(shape, &shapes);
        Some((x, y, width, is_elsewhere))
    });
    places.collect()
}

fn another_look_and_back(dice: &mut Dice, session: &mut EditSession, story: &str) {
    let Some(shown) = session.dressing().cloned().filter(|shown| !shown.hidden) else {
        return;
    };
    let before = places(session);
    let area = session.crop();
    let other = shown.second.map(|_| dice.companion());
    for _ in 0..=dice.below(4) {
        let second = if dice.one_in(3) { other } else { shown.second };
        let look = dice.dressing().with_second(second);
        session.set_dressing((!dice.one_in(6)).then_some(look));
        if dice.one_in(3) {
            session.set_crop(dice.crop());
        }
    }
    session.set_crop(area);
    session.set_dressing(Some(shown));
    let compared = places(session).into_iter().zip(before);
    for (now, start) in compared.filter(|(_, start)| !start.3) {
        let gap = (now.0 - start.0)
            .abs()
            .max((now.1 - start.1).abs())
            .max((now.2 - start.2).abs());
        assert!(gap < 0.5, "{story}: {start:?} came back at {now:?}");
    }
}

fn change_an_option(dice: &mut Dice, session: &mut EditSession) {
    let Some(tool) = session
        .selected_shape()
        .and_then(|shape| definition(&shape.kind))
    else {
        return;
    };
    let spec = dice.pick(tool.options);
    if spec.id == "file" {
        return;
    }
    let value = dice.value(spec.kind);
    if session.is_a_group() {
        session.set_option_together(spec.id, &value);
    } else {
        session.set_option_on_selected(spec.id, value);
    }
}

fn check(session: &EditSession, saved: &AnnotationDocument, story: &str) {
    let document = session.document();
    let written = document.to_json().expect("written");
    let read = AnnotationDocument::from_json(&written).expect("read back");
    assert!(is_the_same_work(&read, document), "{story}: reopened");
    let again = AnnotationDocument::from_json(&read.to_json().expect("written"));
    assert_eq!(again.expect("read again"), read, "{story}: never settles");
    assert!(!written.contains("null"), "{story}: a number is lost");
    let mut ids: Vec<u32> = document.objects.iter().map(|object| object.id).collect();
    for id in session.selection() {
        assert!(ids.contains(&id), "{story}: selection of nothing");
    }
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), document.objects.len(), "{story}: two same ids");
    if !session.is_modified() {
        assert!(document.same_content_as(saved), "{story}: work is lost");
    }
    nothing_covered_is_found(document, story);
}

fn is_the_same_work(read: &AnnotationDocument, document: &AnnotationDocument) -> bool {
    let same_shape = |left: &Shape, right: &Shape| {
        left.kind == right.kind
            && left.geometry == right.geometry
            && definition(&left.kind).is_some_and(|tool| {
                tool.options.iter().all(|spec| match spec.kind {
                    OptionKind::Number { .. } | OptionKind::Opacity => {
                        left.number(spec.id).to_bits() == right.number(spec.id).to_bits()
                    }
                    _ => left.options.get(spec.id) == right.options.get(spec.id),
                })
            })
    };
    read.crop == document.crop
        && read.dressing == document.dressing
        && read.objects.len() == document.objects.len()
        && read
            .objects
            .iter()
            .zip(&document.objects)
            .all(|(left, right)| {
                left.id == right.id
                    && left.state == right.state
                    && match (left.shape(), right.shape()) {
                        (Some(left), Some(right)) => same_shape(left, right),
                        _ => false,
                    }
            })
}

fn nothing_covered_is_found(document: &AnnotationDocument, story: &str) {
    let found = document.visible_typed_texts(PICTURE.0, PICTURE.1).len();
    let shown = document
        .objects
        .iter()
        .enumerate()
        .filter(|(_, object)| object.is_rendered())
        .filter_map(|(index, object)| Some((index, object.shape()?)))
        .filter(|(_, shape)| !shape.text("content").trim().is_empty())
        .filter(|(index, shape)| {
            let Some(area) = rotated_bounds(shape, Some(estimated_text_extent(shape))) else {
                return false;
            };
            !document.objects[index + 1..]
                .iter()
                .filter(|object| object.is_rendered())
                .filter_map(|object| object.shape())
                .filter(|cover| cover.hides_content() && cover.number("rotation") == 0.0)
                .any(|cover| matches!(cover.geometry, Geometry::Box(mask) if covers(mask, area)))
        })
        .count();
    assert!(
        found <= shown,
        "{story}: {found} texts found, {shown} shown"
    );
}

fn covers(mask: Rect, area: Rect) -> bool {
    mask.x <= area.x
        && mask.y <= area.y
        && mask.x + mask.width >= area.x + area.width
        && mask.y + mask.height >= area.y + area.height
}

fn a_long_session(seed: u32, steps: u32) -> AnnotationDocument {
    let mut dice = Dice(u64::from(seed) + 1);
    let mut session = started(AnnotationDocument::default());
    let mut interaction = Interaction::new();
    let (mut copied, mut saved) = (Vec::new(), AnnotationDocument::default());
    for step in 0..steps {
        let story = format!("seed {seed}, step {step}");
        let before = session.document().clone();
        let could_undo = session.can_undo();
        an_action(&mut dice, &mut session, &mut interaction, &mut copied);
        interaction.cancel(&mut session);
        check(&session, &saved, &story);
        if dice.one_in(10) {
            another_look_and_back(&mut dice, &mut session, &story);
            check(&session, &saved, &story);
            continue;
        }
        let after = session.document().clone();
        if !after.same_content_as(&before) {
            assert!(session.undo(), "{story}: a change cannot be undone");
            assert!(session.redo(), "{story}: nor redone");
            assert!(after.same_content_as(session.document()), "{story}: redone");
        } else if !could_undo {
            assert!(!session.can_undo(), "{story}: an empty step to undo");
        }
        if dice.one_in(12) {
            session.mark_saved();
            saved = session.document().clone();
        }
        if dice.one_in(6) {
            for _ in 0..=dice.below(5) {
                session.undo();
                check(&session, &saved, &story);
            }
            for _ in 0..dice.below(5) {
                session.redo();
            }
        }
    }
    while session.redo() {}
    let last = session.document().clone();
    while session.undo() {}
    let first = AnnotationDocument::default();
    assert!(
        session.document().same_content_as(&first),
        "seed {seed}: undone"
    );
    while session.redo() {}
    let again = session.document();
    assert!(
        again.same_content_as(&last),
        "seed {seed}: everything redone"
    );
    last
}

#[test]
fn any_series_of_actions_can_be_undone_saved_and_reopened() {
    let seeds = std::env::var("PIGOUNE_RANDOM_SESSIONS")
        .ok()
        .and_then(|count| count.parse().ok())
        .unwrap_or(60);
    for seed in 0..seeds {
        a_long_session(seed, 120);
    }
}
