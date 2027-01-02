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

pub fn is_cut_in_the_header(header: &adw::WindowTitle) -> bool {
    label_showing(header.upcast_ref(), &header.title())
        .is_some_and(|label| label.layout().is_ellipsized())
}

fn label_showing(inside: &gtk::Widget, text: &str) -> Option<gtk::Label> {
    if let Some(label) = inside.downcast_ref::<gtk::Label>()
        && label.label() == text
    {
        return Some(label.clone());
    }
    let mut child = inside.first_child();
    while let Some(widget) = child {
        if let Some(found) = label_showing(&widget, text) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}
