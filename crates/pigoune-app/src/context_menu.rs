use gtk::gdk;
use gtk::prelude::*;

pub fn open_on(menu: &gtk::PopoverMenu, target: &gdk::Rectangle) {
    let inside = target.width().min(target.height()) / 2;
    open_beside(menu, target.x() + inside, target.y() + target.height() / 2);
}

pub fn open_beside(menu: &gtk::PopoverMenu, x: i32, y: i32) {
    menu.set_has_arrow(false);
    menu.set_position(gtk::PositionType::Right);
    menu.set_valign(gtk::Align::Start);
    menu.set_pointing_to(Some(&gdk::Rectangle::new(x, y, 1, 1)));
    menu.popup();
}

#[must_use]
pub fn shown_as_typed(name: &str) -> String {
    name.replace('_', "__")
}

#[cfg(test)]
mod tests {
    use super::shown_as_typed;

    #[test]
    fn an_underscore_in_a_name_is_not_taken_for_a_keyboard_letter() {
        assert_eq!(shown_as_typed("logos_2026_v2"), "logos__2026__v2");
        assert_eq!(shown_as_typed("Logos"), "Logos");
    }
}
