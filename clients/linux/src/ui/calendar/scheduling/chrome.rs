//! The assistant's own chrome: the bar of date, time and all-day controls, and how the people, the
//! timeline and the footer are laid out under it.

use std::rc::Rc;

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;

use super::Assistant;
use crate::{l10n, ui::icons};

impl Assistant {
    pub(super) fn assemble(self: &Rc<Self>) {
        self.root.append(&self.top_bar());
        self.root
            .append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        self.notice.add_css_class("error");
        self.notice.set_xalign(0.0);
        self.notice.set_wrap(true);
        self.notice.set_margin_start(12);
        self.notice.set_visible(false);
        self.root.append(&self.notice);

        let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        body.append(self.people.widget());
        body.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        body.append(self.timeline.widget());
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_child(Some(&body));
        scroll.set_vexpand(true);
        self.pages.add_named(&scroll, Some("view"));
        self.not_offered.set_wrap(true);
        self.not_offered.add_css_class("dim-label");
        self.not_offered.set_vexpand(true);
        self.not_offered.set_valign(gtk::Align::Center);
        self.pages.add_named(&self.not_offered, Some("not-offered"));
        self.root.append(&self.pages);
        self.root
            .append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        self.root.append(self.footer.widget());
    }

    fn top_bar(self: &Rc<Self>) -> adw::WrapBox {
        // Wraps onto a second line in a narrow window, so no control is cut off.
        let bar = adw::WrapBox::new();
        bar.set_child_spacing(16);
        bar.set_line_spacing(8);
        bar.set_margin_start(12);
        bar.set_margin_end(12);
        bar.set_margin_top(8);
        bar.set_margin_bottom(8);
        let back = gtk::Button::new();
        let content = adw::ButtonContent::new();
        content.set_icon_name(icons::PREVIOUS);
        content.set_label(l10n::action_done());
        back.set_child(Some(&content));
        back.update_property(&[AccessibleProperty::Label(l10n::action_done())]);
        let leave = Rc::clone(&self.hand.back);
        back.connect_clicked(move |_| leave());
        bar.append(&back);

        let (start, end) = self.header_rows.boxes();
        for (label, buttons) in [(l10n::event_start(), start), (l10n::event_end(), end)] {
            let field = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let name = gtk::Label::new(Some(label));
            name.add_css_class("dim-label");
            field.append(&name);
            field.append(buttons);
            bar.append(&field);
        }
        let all_day = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let name = gtk::Label::new(Some(l10n::calendar_all_day()));
        all_day.append(&name);
        all_day.append(&self.all_day);
        bar.append(&all_day);
        let weak = Rc::downgrade(self);
        self.all_day.connect_active_notify(move |switch| {
            let Some(assistant) = weak.upgrade() else {
                return;
            };
            if assistant.syncing.get() {
                return;
            }
            assistant.header_rows.set_all_day(switch.is_active());
            assistant.hand.form_all_day.set_active(switch.is_active());
            assistant.edited(true);
        });

        let zone = gtk::Label::new(Some(&self.hand.zone));
        zone.add_css_class("dim-label");
        zone.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        zone.set_max_width_chars(24);
        zone.set_tooltip_text(Some(&self.hand.zone));
        bar.append(&zone);
        bar
    }
}
