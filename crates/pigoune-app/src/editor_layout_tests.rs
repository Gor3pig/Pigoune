const EDITOR_BLUEPRINT: &str = include_str!("../ui/editor.blp");

#[test]
fn no_message_takes_a_place_in_the_layout_of_the_canvas() {
    assert!(
        !EDITOR_BLUEPRINT.contains("Adw.Banner"),
        "a banner pushes the canvas"
    );
}

#[test]
fn hiding_a_layer_never_brings_a_permanent_warning_back() {
    assert!(
        !EDITOR_BLUEPRINT.contains("mask_notice"),
        "the exit warnings are enough, no permanent notice about hidden effects"
    );
}

#[test]
fn every_number_of_the_interface_is_found_by_screen_readers() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
    let mut found = 0;
    for entry in std::fs::read_dir(folder).expect("the interface files") {
        let path = entry.expect("a file").path();
        let text = std::fs::read_to_string(&path).expect("readable");
        for row in text.split("Adw.SpinRow ").skip(1) {
            let first = row.lines().nth(1).map(str::trim);
            assert_eq!(
                first,
                Some("accessible-role: list_item;"),
                "{}",
                path.display()
            );
            found += 1;
        }
    }
    assert_eq!(found, 4);
}
