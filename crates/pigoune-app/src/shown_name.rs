use gtk::prelude::*;

pub fn of(name: &gtk::EditableLabel) -> Option<gtk::Label> {
    let mut pending: Vec<gtk::Widget> = name.first_child().into_iter().collect();
    while let Some(widget) = pending.pop() {
        if let Ok(label) = widget.clone().downcast::<gtk::Label>() {
            return Some(label);
        }
        pending.extend(widget.first_child());
        pending.extend(widget.next_sibling());
    }
    None
}

pub fn shorten(name: &gtk::EditableLabel) {
    if let Some(label) = of(name) {
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    }
}

pub fn is_shortened(name: &gtk::EditableLabel) -> bool {
    !name.is_editing() && of(name).is_some_and(|label| label.layout().is_ellipsized())
}
