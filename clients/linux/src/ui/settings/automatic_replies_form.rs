//! The selected account's reply as the core's form holds it (`docs/automatic-replies.md` rules 5 to
//! 11): the switch, the days, the subject, the message with what becomes of its formatting, who
//! gets it, why Save is held, Save and Discard. A field the record leaves out is one the account
//! cannot hold, and is not drawn. Every control sends one `AutomaticReplyChange` as it is made.
//!
//! [`Form`] keeps what a read changes in place: the text in each field, put there only where it
//! differs from what the field holds, the formatting and refusal lines, and Save and Discard. The
//! fields are drawn again whole only when anything else moved.

use adw::prelude::*;
use mailcal_bindings::{
    AutomaticRepliesIntent, AutomaticReplyChange, AutomaticReplyDay, AutomaticReplyForm,
    ControlState,
};

use super::{
    page::Send,
    words::{self, End},
};
use crate::{
    l10n,
    ui::{
        controls::{self, LiveEntry, LiveText},
        settings::{group, group_titled, per_account::wrapped},
    },
};

/// The form as drawn, and what a read of the same shape changes in place.
pub(super) struct Form {
    subject: Option<LiveEntry>,
    message: LiveText,
    formatting: gtk::Label,
    refusal: gtk::Label,
    buttons: gtk::Box,
    send: Send,
    drawn: AutomaticReplyForm,
}

/// Draws `form` into `part`.
pub(super) fn draw(part: &gtk::Box, form: &AutomaticReplyForm, send: &Send) -> Form {
    let change = |make: fn(String) -> AutomaticReplyChange| {
        let send = send.clone();
        move |value: String| {
            send(AutomaticRepliesIntent::Change {
                change: make(value),
            });
        }
    };
    let when = adw::PreferencesGroup::new();
    let sending = form.sending_now.then(l10n::automatic_replies_sending_now);
    let switched = send.clone();
    let switch = controls::switch_row(
        l10n::automatic_replies_switch(),
        sending,
        form.enabled,
        form.switch,
        move |_, enabled| {
            switched(AutomaticRepliesIntent::Change {
                change: AutomaticReplyChange::SetEnabled { enabled },
            });
        },
    );
    switch.set_widget_name("automatic-replies-switch");
    when.add(&switch);
    for (end, day) in [(End::First, &form.first_day), (End::Last, &form.last_day)] {
        if let Some(day) = day {
            when.add(&day_row(end, day, send));
        }
    }
    part.append(&when);

    let subject = form.subject.as_ref().map(|subject| {
        let held = group("", l10n::automatic_replies_subject_hint());
        let field = LiveEntry::new(
            l10n::automatic_replies_subject(),
            &subject.text,
            subject.control,
            change(|subject| AutomaticReplyChange::SetSubject { subject }),
        );
        field.row().set_widget_name("automatic-replies-subject");
        held.add(field.row());
        part.append(&held);
        field
    });

    let written = group_titled(l10n::automatic_replies_message());
    let message = LiveText::new(
        l10n::automatic_replies_message(),
        &form.message.text,
        form.message.control,
        change(|text| AutomaticReplyChange::SetMessage { text }),
    );
    message.view().set_widget_name("automatic-replies-message");
    written.add(message.area());
    let formatting = wrapped("");
    formatting.add_css_class("dim-label");
    formatting.set_widget_name("automatic-replies-formatting");
    formatting.set_margin_top(6);
    written.add(&formatting);
    part.append(&written);

    if let Some(audience) = &form.audience {
        let to = adw::PreferencesGroup::new();
        let labels = audience
            .offered
            .iter()
            .map(|offered| words::audience(*offered))
            .collect::<Vec<_>>();
        let selected = audience
            .offered
            .iter()
            .position(|offered| *offered == audience.selected)
            .and_then(|index| u32::try_from(index).ok())
            .unwrap_or_default();
        let (offered, send) = (audience.offered.clone(), send.clone());
        let row = controls::combo_row(
            l10n::automatic_replies_audience(),
            &labels,
            selected,
            audience.control,
            move |index| {
                if let Some(audience) = offered.get(index as usize) {
                    send(AutomaticRepliesIntent::Change {
                        change: AutomaticReplyChange::SetAudience {
                            audience: *audience,
                        },
                    });
                }
            },
        );
        row.set_widget_name("automatic-replies-audience");
        to.add(&row);
        part.append(&to);
    }

    let refusal = wrapped("");
    refusal.add_css_class("error");
    refusal.set_widget_name("automatic-replies-refusal");
    part.append(&refusal);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    buttons.set_halign(gtk::Align::End);
    part.append(&buttons);
    let drawn = Form {
        subject,
        message,
        formatting,
        refusal,
        buttons,
        send: send.clone(),
        drawn: form.clone(),
    };
    drawn.lines(form, None);
    drawn.draw_buttons(form);
    drawn
}

/// A day of the window: the day, or what no day means at its end, and the time kept from a reply
/// set elsewhere beside it.
fn day_row(end: End, day: &AutomaticReplyDay, send: &Send) -> adw::ActionRow {
    let (title, none, name) = match end {
        End::First => (
            l10n::automatic_replies_first_day(),
            l10n::automatic_replies_no_first_day(),
            "automatic-replies-first-day",
        ),
        End::Last => (
            l10n::automatic_replies_last_day(),
            l10n::automatic_replies_no_last_day(),
            "automatic-replies-last-day",
        ),
    };
    let send = send.clone();
    let row = controls::day_row(
        title,
        day.date.as_deref(),
        &words::day(end, day.date.as_deref()),
        Some(none),
        day.control,
        move |date| {
            let change = match end {
                End::First => AutomaticReplyChange::SetFirstDay { date },
                End::Last => AutomaticReplyChange::SetLastDay { date },
            };
            send(AutomaticRepliesIntent::Change { change });
        },
    );
    if let Some(time) = &day.time {
        row.set_subtitle(&words::time(end, time));
    }
    row.set_widget_name(name);
    row
}

impl Form {
    /// Follows a read of the form in place, where only what [`Form`] keeps moved; `false` where
    /// its shape moved and it is to be drawn again whole.
    pub(super) fn follow(&mut self, form: &AutomaticReplyForm) -> bool {
        if shape(form) != shape(&self.drawn) {
            return false;
        }
        if let (Some(field), Some(subject)) = (&self.subject, &form.subject) {
            field.show(&subject.text);
        }
        self.message.show(&form.message.text);
        let before = self.drawn.refusal;
        self.lines(form, before);
        if (self.drawn.save, self.drawn.discard) != (form.save, form.discard) {
            self.draw_buttons(form);
        }
        self.drawn = form.clone();
        true
    }

    /// The formatting and refusal lines; a refusal newly said is announced.
    fn lines(
        &self,
        form: &AutomaticReplyForm,
        before: Option<mailcal_bindings::AutomaticReplyRefusal>,
    ) {
        let formatting = form.message.formatting.map(words::formatting);
        self.formatting.set_text(formatting.unwrap_or_default());
        self.formatting.set_visible(formatting.is_some());
        let refusal = form.refusal.map(words::refusal);
        self.refusal.set_text(refusal.unwrap_or_default());
        self.refusal.set_visible(refusal.is_some());
        if let Some(said) = refusal.filter(|_| form.refusal != before) {
            self.refusal
                .announce(said, gtk::AccessibleAnnouncementPriority::Medium);
        }
    }

    /// Discard where the form offers it, then Save, each from its own state; Save is described by
    /// the refusal line above it.
    fn draw_buttons(&self, form: &AutomaticReplyForm) {
        while let Some(child) = self.buttons.first_child() {
            self.buttons.remove(&child);
        }
        let button = |label: &str, control: ControlState, intent: AutomaticRepliesIntent| {
            let send = self.send.clone();
            controls::button(label, control, false, move || send(intent.clone()))
        };
        if let Some(discard) = form.discard {
            let discard = button(
                l10n::automatic_replies_discard(),
                discard,
                AutomaticRepliesIntent::Discard,
            );
            discard.set_widget_name("automatic-replies-discard");
            self.buttons.append(&discard);
        }
        let save = button(
            l10n::automatic_replies_save(),
            form.save,
            AutomaticRepliesIntent::Save,
        );
        save.add_css_class("suggested-action");
        save.set_widget_name("automatic-replies-save");
        save.update_relation(&[gtk::accessible::Relation::DescribedBy(&[self
            .refusal
            .upcast_ref()])]);
        self.buttons.append(&save);
    }

    #[cfg(test)]
    pub(super) fn message(&self) -> &LiveText {
        &self.message
    }
}

/// What decides whether the fields are drawn again whole: the form without what [`Form`] changes
/// in place.
fn shape(form: &AutomaticReplyForm) -> AutomaticReplyForm {
    let mut shape = form.clone();
    if let Some(subject) = shape.subject.as_mut() {
        subject.text.clear();
    }
    shape.message.text.clear();
    shape.message.formatting = None;
    shape.refusal = None;
    shape.save = ControlState {
        enabled: false,
        running: false,
    };
    shape.discard = None;
    shape
}
