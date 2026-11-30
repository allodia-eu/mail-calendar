//! The selected account's reply as the core's form holds it (`docs/automatic-replies.md` rules 5 to
//! 11): the switch, the start and the end, the subject, who gets it, why Save is held, Save and
//! Discard. A field the record leaves out is one the account cannot hold, and is not drawn. Every
//! control sends one `AutomaticReplyChange` as it is made.
//!
//! The message sits between the two halves this draws ([`Parts`]) and is not drawn here: its
//! editor stays in its place however the form moves (`super::message`).
//!
//! [`Form`] keeps what a read changes in place: the subject, put there only where it differs from
//! what the field holds, whether the reply is being sent now, the refusal line, and Save and
//! Discard. The fields are drawn again whole only when anything else moved, and the caret of the
//! subject is kept across it ([`Caret`]).

use std::cell::Cell;

use adw::prelude::*;
use mailcal_bindings::{
    AutomaticRepliesIntent, AutomaticReplyBound, AutomaticReplyChange, AutomaticReplyForm,
    AutomaticReplyMessage, AutomaticReplyMoment, AutomaticReplyRefusal, ControlState,
};

use super::{page::Send, words};
use crate::{
    l10n,
    ui::{
        controls::{self, LiveEntry, Moment},
        settings::{group, per_account::wrapped},
    },
};

/// Where the form is drawn: the fields above the message, and those below it.
pub(super) struct Parts<'a> {
    pub(super) head: &'a gtk::Box,
    pub(super) tail: &'a gtk::Box,
}

/// What the form is drawn with beside its record.
#[derive(Clone, Copy)]
pub(super) struct Drawing {
    /// The clock the times are shown and set on.
    pub(super) use_24_hour: bool,
    /// The refusal the same account's form said before it was drawn again, so a standing one is
    /// not announced again.
    pub(super) refusal_before: Option<AutomaticReplyRefusal>,
}

/// Where the caret and the selection were in the subject, by character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Caret {
    cursor: i32,
    bound: i32,
}

/// The form as drawn, and what a read of the same shape changes in place.
pub(super) struct Form {
    switch: adw::SwitchRow,
    subject: Option<LiveEntry>,
    refusal: gtk::Label,
    buttons: gtk::Box,
    send: Send,
    drawn: AutomaticReplyForm,
    use_24_hour: bool,
    /// How many refusals it has announced.
    said: Cell<u32>,
}

/// Draws `form` into `parts`.
pub(super) fn draw(
    parts: &Parts<'_>,
    form: &AutomaticReplyForm,
    send: &Send,
    drawing: Drawing,
) -> Form {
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
    for (bound, moment) in [
        (AutomaticReplyBound::Start, &form.start),
        (AutomaticReplyBound::End, &form.end),
    ] {
        if let Some(moment) = moment {
            when.add(&moment_row(bound, moment, send, drawing.use_24_hour));
        }
    }
    let part = parts.head;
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

    let part = parts.tail;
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
        switch,
        subject,
        refusal,
        buttons,
        send: send.clone(),
        drawn: form.clone(),
        use_24_hour: drawing.use_24_hour,
        said: Cell::new(0),
    };
    drawn.lines(form, drawing.refusal_before);
    drawn.draw_buttons(form);
    drawn
}

/// One end of the window: its day, or what no day means at that end, and beside a day its time.
fn moment_row(
    bound: AutomaticReplyBound,
    moment: &AutomaticReplyMoment,
    send: &Send,
    use_24_hour: bool,
) -> adw::ActionRow {
    let (title, day_name, time_name, none, name) = match bound {
        AutomaticReplyBound::Start => (
            l10n::automatic_replies_start(),
            l10n::automatic_replies_start_date(),
            l10n::automatic_replies_start_time(),
            l10n::automatic_replies_no_start(),
            "automatic-replies-start",
        ),
        AutomaticReplyBound::End => (
            l10n::automatic_replies_end(),
            l10n::automatic_replies_end_date(),
            l10n::automatic_replies_end_time(),
            l10n::automatic_replies_no_end(),
            "automatic-replies-end",
        ),
    };
    let day_label = words::day(bound, moment.date.as_deref());
    let shown = Moment {
        title,
        day: moment.date.as_deref(),
        day_label: &day_label,
        day_name,
        none: Some(none),
        time: moment.time.as_deref(),
        time_name,
        use_24_hour,
    };
    let (day_send, time_send) = (send.clone(), send.clone());
    let row = controls::moment_row(
        &shown,
        moment.control,
        move |date| {
            day_send(AutomaticRepliesIntent::Change {
                change: AutomaticReplyChange::SetDate { bound, date },
            });
        },
        move |time| {
            time_send(AutomaticRepliesIntent::Change {
                change: AutomaticReplyChange::SetTime { bound, time },
            });
        },
    );
    row.set_widget_name(name);
    row
}

impl Form {
    /// Follows a read of the form in place, where only what [`Form`] keeps moved; `false` where
    /// its shape moved and it is to be drawn again whole.
    pub(super) fn follow(&mut self, form: &AutomaticReplyForm, use_24_hour: bool) -> bool {
        if shape(form) != shape(&self.drawn) || use_24_hour != self.use_24_hour {
            return false;
        }
        if form.sending_now != self.drawn.sending_now {
            let sending = form.sending_now.then(l10n::automatic_replies_sending_now);
            self.switch.set_subtitle(sending.unwrap_or_default());
        }
        if let (Some(field), Some(subject)) = (&self.subject, &form.subject) {
            field.show(&subject.text);
        }
        let before = self.drawn.refusal;
        self.lines(form, before);
        if (self.drawn.save, self.drawn.discard) != (form.save, form.discard) {
            self.draw_buttons(form);
        }
        self.drawn = form.clone();
        true
    }

    /// The refusal line; a refusal newly said is announced.
    fn lines(&self, form: &AutomaticReplyForm, before: Option<AutomaticReplyRefusal>) {
        let refusal = form.refusal.map(words::refusal);
        self.refusal.set_text(refusal.unwrap_or_default());
        self.refusal.set_visible(refusal.is_some());
        if let Some(said) = refusal.filter(|_| form.refusal != before) {
            self.said.set(self.said.get() + 1);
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

    /// The refusal the form says.
    pub(super) fn refusal(&self) -> Option<AutomaticReplyRefusal> {
        self.drawn.refusal
    }

    /// Where the caret is in the subject, while the subject is typed in.
    pub(super) fn caret(&self) -> Option<Caret> {
        let row = self.subject.as_ref()?.row();
        let typed_in = row
            .root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| {
                focus == *row.upcast_ref::<gtk::Widget>() || focus.is_ancestor(row)
            });
        if !typed_in {
            return None;
        }
        let cursor = row.position();
        let bound =
            row.selection_bounds().map_or(
                cursor,
                |(start, end)| if start == cursor { end } else { start },
            );
        Some(Caret { cursor, bound })
    }

    /// Puts the caret and the selection back in the subject where `caret` says.
    pub(super) fn restore(&self, caret: Caret) {
        if let Some(subject) = &self.subject {
            subject.row().select_region(caret.bound, caret.cursor);
        }
    }

    #[cfg(test)]
    pub(super) fn said(&self) -> u32 {
        self.said.get()
    }
}

/// What decides whether the fields are drawn again whole: the form without what [`Form`] changes
/// in place.
fn shape(form: &AutomaticReplyForm) -> AutomaticReplyForm {
    let mut shape = form.clone();
    if let Some(subject) = shape.subject.as_mut() {
        subject.text.clear();
    }
    // The message is its editor's, which follows every read on its own.
    shape.message = AutomaticReplyMessage {
        body: mailcal_bindings::AutomaticReplyBody::Text {
            text: String::new(),
        },
        preview: String::new(),
        seed: 0,
        control: ControlState {
            enabled: false,
            running: false,
        },
    };
    shape.sending_now = false;
    shape.refusal = None;
    shape.save = ControlState {
        enabled: false,
        running: false,
    };
    shape.discard = None;
    shape
}
