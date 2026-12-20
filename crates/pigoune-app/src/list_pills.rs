use gtk::glib;
use gtk::prelude::WidgetExt;
use gtk::subclass::prelude::*;

const SPACING: i32 = 4;
const TOOLTIP_SEPARATOR: &str = ", ";

fn natural_width(child: &gtk::Label) -> i32 {
    child.measure(gtk::Orientation::Horizontal, -1).1
}

fn gaps(count: usize) -> i32 {
    SPACING * i32::try_from(count.saturating_sub(1)).unwrap_or(0)
}

fn place(child: &gtk::Label, x: i32, width: i32, height: i32, baseline: i32) {
    let child_height = child
        .measure(gtk::Orientation::Vertical, width)
        .1
        .min(height);
    child.set_child_visible(true);
    child.size_allocate(
        &gtk::Allocation::new(x, (height - child_height) / 2, width, child_height),
        baseline,
    );
}

mod imp {
    use std::cell::RefCell;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::{SPACING, TOOLTIP_SEPARATOR, gaps, natural_width, place};

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::PigouneListPills)]
    pub struct PigouneListPills {
        #[property(get, set = Self::set_labels)]
        pub labels: RefCell<Vec<String>>,
        pub pills: RefCell<Vec<gtk::Label>>,
        pub overflow: gtk::Label,
    }

    impl PigouneListPills {
        fn set_labels(&self, labels: Vec<String>) {
            let widget = self.obj();
            let mut pills = self.pills.borrow_mut();
            while pills.len() < labels.len() {
                let pill = gtk::Label::builder()
                    .css_classes(["tag-pill"])
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .build();
                pill.set_parent(&*widget);
                pills.push(pill);
            }
            for (index, pill) in pills.iter().enumerate() {
                match labels.get(index) {
                    Some(text) => {
                        pill.set_label(text);
                        pill.set_visible(true);
                    }
                    None => pill.set_visible(false),
                }
            }
            self.labels.replace(labels);
            widget.queue_resize();
        }

        pub fn full_text(&self) -> String {
            self.labels.borrow().join(TOOLTIP_SEPARATOR)
        }

        pub fn overflow_width(&self, hidden: usize) -> i32 {
            self.overflow.set_label(&format!("+{hidden}"));
            natural_width(&self.overflow)
        }

        pub fn shown_count(&self, width: i32) -> usize {
            let pills = self.pills.borrow();
            let count = self.labels.borrow().len();
            let widths: Vec<i32> = pills.iter().take(count).map(natural_width).collect();
            let all: i32 = widths.iter().sum::<i32>() + gaps(count);
            if all <= width {
                return count;
            }
            let mut used = 0;
            let mut shown = 0;
            for (index, pill_width) in widths.iter().enumerate() {
                let needed = used + pill_width + SPACING + self.overflow_width(count - index - 1);
                if needed > width {
                    break;
                }
                used += pill_width + SPACING;
                shown = index + 1;
            }
            shown
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigouneListPills {
        const NAME: &'static str = "PigouneListPills";
        type Type = super::PigouneListPills;
        type ParentType = gtk::Widget;
    }

    #[glib::derived_properties]
    impl ObjectImpl for PigouneListPills {
        fn constructed(&self) {
            self.parent_constructed();
            self.overflow.add_css_class("tag-overflow");
            self.overflow.set_parent(&*self.obj());
        }

        fn dispose(&self) {
            for pill in self.pills.take() {
                pill.unparent();
            }
            self.overflow.unparent();
        }
    }

    impl WidgetImpl for PigouneListPills {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let pills = self.pills.borrow();
            let shown: Vec<&gtk::Label> = pills.iter().filter(|pill| pill.is_visible()).collect();
            if orientation == gtk::Orientation::Horizontal {
                let natural =
                    shown.iter().map(|pill| natural_width(pill)).sum::<i32>() + gaps(shown.len());
                return (0, natural, -1, -1);
            }
            let height = shown
                .iter()
                .map(|pill| pill.measure(gtk::Orientation::Vertical, -1).1)
                .max()
                .unwrap_or(0);
            (height, height, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            let pills = self.pills.borrow();
            let count = self.labels.borrow().len();
            for pill in pills.iter() {
                pill.set_child_visible(false);
            }
            self.overflow.set_child_visible(false);
            if count == 0 {
                return;
            }
            let shown = self.shown_count(width);
            let squeezed = shown == 0;
            let hidden = count - shown.max(1);
            let mut x = 0;
            for pill in pills.iter().take(shown) {
                let pill_width = natural_width(pill);
                place(pill, x, pill_width, height, baseline);
                x += pill_width + SPACING;
            }
            let overflow_width = if hidden > 0 {
                self.overflow_width(hidden)
            } else {
                0
            };
            if squeezed {
                let first_width = if hidden > 0 {
                    (width - overflow_width - SPACING).max(0)
                } else {
                    width
                };
                place(&pills[0], 0, first_width, height, baseline);
                x = first_width + SPACING;
            }
            if hidden > 0 {
                place(&self.overflow, x, overflow_width, height, baseline);
            }
            let truncated = squeezed || hidden > 0;
            self.obj()
                .set_tooltip_text(truncated.then(|| self.full_text()).as_deref());
        }
    }
}

glib::wrapper! {
    pub struct PigouneListPills(ObjectSubclass<imp::PigouneListPills>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for PigouneListPills {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl PigouneListPills {
    pub fn shown_count(&self, width: i32) -> usize {
        self.imp().shown_count(width)
    }
}
