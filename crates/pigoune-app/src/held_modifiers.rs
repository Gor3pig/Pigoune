use gtk::gdk;

pub fn held(state: gdk::ModifierType) -> gdk::ModifierType {
    state & gtk::accelerator_get_default_mod_mask()
}
