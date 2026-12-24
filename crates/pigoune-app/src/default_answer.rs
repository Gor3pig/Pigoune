use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

pub fn hold_the_keyboard(window: &impl IsA<adw::ApplicationWindow>) {
    window.connect_visible_dialog_notify(|window| {
        if let Some(question) = window.visible_dialog().and_downcast::<adw::AlertDialog>() {
            start_on_the_default_answer(&question);
        }
    });
}

fn start_on_the_default_answer(question: &adw::AlertDialog) {
    let first_focus: Rc<RefCell<Option<glib::SignalHandlerId>>> = Rc::default();
    let handler = question.connect_focus_widget_notify(glib::clone!(
        #[strong]
        first_focus,
        move |question| {
            let Some(handler) = first_focus.take() else {
                return;
            };
            question.disconnect(handler);
            let question = question.clone();
            let before_any_key = glib::Priority::HIGH;
            glib::source::idle_add_local_full(before_any_key, move || {
                focus_the_default_answer(&question);
                glib::ControlFlow::Break
            });
        }
    ));
    first_focus.replace(Some(handler));
}

fn focus_the_default_answer(question: &adw::AlertDialog) {
    let own_content = question.extra_child();
    let an_answer_is_focused = AdwDialogExt::focus(question).is_some_and(|focus| {
        focus.is::<gtk::Button>()
            && own_content.is_none_or(|content| !focus.is_ancestor(&content) && focus != content)
    });
    if an_answer_is_focused
        && question.default_response().is_some()
        && let Some(answer) = AdwDialogExt::default_widget(question)
    {
        answer.grab_focus();
    }
}
