use pigoune_core::annotations::{
    ARROW, BLUR, Options, PIXELATE, RECTANGLE, TEXT, ToolDefinition, ToolMemory, Value, definitions,
};
use serde_json::json;

fn memory(shortest_side: u32) -> ToolMemory {
    let mut memory = ToolMemory::default();
    memory.start_an_image(shortest_side);
    memory
}

fn number(memory: &ToolMemory, tool: &ToolDefinition, id: &str) -> f64 {
    memory
        .options(tool)
        .get(id)
        .and_then(Value::as_f64)
        .expect("a number")
}

fn near(left: f64, right: f64) -> bool {
    (left - right).abs() < 1e-6
}

#[test]
fn a_tool_nobody_changed_starts_with_its_usual_settings() {
    assert_eq!(
        memory(600).options(&RECTANGLE),
        Options::defaults(RECTANGLE.options)
    );
    assert_eq!(
        memory(3024).options(&BLUR),
        BLUR.starting_options(3024),
        "a mask still grows with the image"
    );
}

#[test]
fn a_chosen_setting_stays_on_every_following_image() {
    let mut memory = memory(600);
    memory.choose(&RECTANGLE, "width", &json!(14.0));
    memory.choose(&RECTANGLE, "dash", &json!("dotted"));
    for shortest_side in [600, 40, 6000] {
        memory.start_an_image(shortest_side);
        let options = memory.options(&RECTANGLE);
        assert_eq!(options.get("width"), Some(&json!(14.0)));
        assert_eq!(options.get("dash"), Some(&json!("dotted")));
    }
}

#[test]
fn every_tool_keeps_its_own_settings() {
    let mut memory = memory(600);
    memory.choose(&RECTANGLE, "width", &json!(14.0));
    assert!(near(number(&memory, &ARROW, "width"), 6.0));
}

#[test]
fn a_mask_is_never_weaker_on_the_next_image_than_a_fresh_one() {
    for (tool, id) in [(&BLUR, "radius"), (&PIXELATE, "cell")] {
        let mut memory = memory(800);
        memory.choose(tool, id, &json!(5.0));
        assert!(near(number(&memory, tool, id), 5.0), "{id}: chosen here");
        memory.start_an_image(800);
        assert!(near(number(&memory, tool, id), 12.0), "{id}: same size");

        memory.choose(tool, id, &json!(20.0));
        memory.start_an_image(3024);
        assert!(near(number(&memory, tool, id), 45.0), "{id}: larger");
        memory.start_an_image(800);
        assert!(near(number(&memory, tool, id), 20.0), "{id}: stronger");
    }
}

#[test]
fn a_large_image_does_not_leave_its_strong_mask_to_a_small_one() {
    let mut memory = memory(3024);
    assert!(near(number(&memory, &BLUR, "radius"), 45.0));
    memory.start_an_image(200);
    assert!(near(number(&memory, &BLUR, "radius"), 12.0));
}

#[test]
fn a_setting_changed_on_an_annotation_serves_the_next_drawing() {
    let mut memory = memory(600);
    memory.follow_annotation(&ARROW, "width", &json!(9.0));
    memory.follow_annotation(&ARROW, "roughness", &json!("sketchy"));
    let options = memory.options(&ARROW);
    assert_eq!(options.get("width"), Some(&json!(9.0)));
    assert_eq!(options.get("roughness"), Some(&json!("sketchy")));
}

#[test]
fn what_belongs_to_one_annotation_is_not_repeated() {
    let mut memory = memory(600);
    memory.follow_annotation(&RECTANGLE, "rotation", &json!(30.0));
    memory.follow_annotation(&ARROW, "curve", &json!(40.0));
    memory.follow_annotation(&TEXT, "content", &json!("Hello"));
    memory.follow_annotation(&BLUR, "radius", &json!(2.0));
    memory.follow_annotation(&PIXELATE, "cell", &json!(2.0));
    for tool in [&RECTANGLE, &ARROW, &TEXT, &BLUR, &PIXELATE] {
        assert_eq!(
            memory.options(tool),
            tool.starting_options(600),
            "{}",
            tool.kind
        );
    }
}

#[test]
fn an_unknown_or_impossible_setting_is_ignored() {
    let mut memory = memory(600);
    memory.choose(&RECTANGLE, "wings", &json!(3));
    memory.choose(&RECTANGLE, "width", &json!(9000.0));
    memory.choose(&RECTANGLE, "dash", &json!("wavy"));
    assert_eq!(
        memory.options(&RECTANGLE),
        Options::defaults(RECTANGLE.options)
    );
}

#[test]
fn the_settings_come_back_after_a_restart() {
    let mut before = memory(600);
    before.choose(&RECTANGLE, "width", &json!(14.0));
    before.choose(&RECTANGLE, "color", &json!([1, 2, 3, 255]));
    before.choose(&TEXT, "bold", &json!(true));

    let mut after = ToolMemory::from_text(&before.to_text());
    after.start_an_image(600);
    for tool in definitions() {
        assert_eq!(after.options(tool), before.options(tool), "{}", tool.kind);
    }
    assert_eq!(after.to_text(), before.to_text());
}

#[test]
fn a_mask_and_what_belongs_to_one_annotation_never_survive_a_restart() {
    let mut memory = memory(600);
    memory.choose(&BLUR, "radius", &json!(40.0));
    memory.choose(&PIXELATE, "cell", &json!(4.0));
    memory.choose(&RECTANGLE, "rotation", &json!(30.0));
    memory.choose(&ARROW, "curve", &json!(30.0));
    memory.choose(&TEXT, "content", &json!("Hello"));
    assert_eq!(memory.to_text(), "");

    let mut forged = ToolMemory::from_text(
        r#"{"blur":{"radius":2.0},"pixelate":{"cell":2.0},"rectangle":{"rotation":30.0}}"#,
    );
    forged.start_an_image(600);
    for tool in definitions() {
        assert_eq!(forged.options(tool), tool.starting_options(600));
    }
}

#[test]
fn damaged_or_unknown_settings_are_left_out() {
    for text in ["", "damaged", "[]", "{\"rectangle\":3}", "null"] {
        assert_eq!(ToolMemory::from_text(text).to_text(), "", "{text}");
    }
    let mut memory = ToolMemory::from_text(
        r#"{"wings":{"width":3.0},"rectangle":{"width":9000.0,"dash":"wavy","wings":1,"fill":true}}"#,
    );
    memory.start_an_image(600);
    let options = memory.options(&RECTANGLE);
    assert_eq!(options.get("fill"), Some(&json!(true)));
    assert!(near(number(&memory, &RECTANGLE, "width"), 6.0));
}

#[test]
fn one_tool_can_go_back_to_its_original_settings() {
    let mut memory = memory(2160);
    assert!(!memory.differs_from_the_start(&RECTANGLE));
    memory.choose(&RECTANGLE, "width", &json!(14.0));
    memory.choose(&ARROW, "width", &json!(14.0));
    assert!(memory.differs_from_the_start(&RECTANGLE));

    memory.forget(&RECTANGLE);

    assert_eq!(memory.options(&RECTANGLE), RECTANGLE.starting_options(2160));
    assert!(!memory.differs_from_the_start(&RECTANGLE));
    assert!(near(number(&memory, &ARROW, "width"), 14.0));
}

#[test]
fn a_plain_cover_chosen_for_a_mask_serves_the_next_ones() {
    let cover = |memory: &ToolMemory| memory.options(&PIXELATE).get("cover").cloned();
    let mut memory = memory(600);
    assert_eq!(cover(&memory), Some(json!("blocks")));
    memory.follow_annotation(&PIXELATE, "cover", &json!("solid"));
    memory.follow_annotation(&PIXELATE, "cell", &json!(3.0));
    assert_eq!(cover(&memory), Some(json!("solid")));
    assert!(near(number(&memory, &PIXELATE, "cell"), 12.0));

    let mut after_a_restart = ToolMemory::from_text(&memory.to_text());
    after_a_restart.start_an_image(600);
    assert_eq!(cover(&after_a_restart), Some(json!("solid")));
}
