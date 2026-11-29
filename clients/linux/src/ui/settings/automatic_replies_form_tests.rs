//! The form on Settings → Automatic replies as the core's record draws it
//! (`docs/automatic-replies.md` rules 5 to 11): which fields are drawn, what each sends, the start
//! and the end, what changes in place and the refusal. Called from [`super::all`].

use adw::prelude::*;
use mailcal_bindings::{
    AutomaticRepliesIntent, AutomaticRepliesState, AutomaticReplyAudience, AutomaticReplyBody,
    AutomaticReplyBound, AutomaticReplyChange, AutomaticReplyRefusal,
};

use super::{
    Asked, FREE, HELD, RUNNING, TWENTY_FOUR, asked_for, change, descendants, drawn, form,
    full_form, line, named, page, parts, send_to, shows,
};
use crate::{
    l10n,
    ui::{
        controls::{form::tests as day_picker, tests::spins},
        mailbox::tests::rendered_labels,
    },
};

pub(super) fn all() {
    only_the_fields_the_form_holds_are_drawn();
    each_control_sends_its_change();
    a_day_is_picked_or_left_empty_and_a_time_is_set_beside_it();
    a_time_is_shown_on_the_persons_clock();
    a_read_of_the_same_form_changes_it_in_place_and_sends_nothing();
    the_refusal_is_said_where_the_form_says_it();
}

fn only_the_fields_the_form_holds_are_drawn() {
    let (body, _) = drawn(&page(AutomaticRepliesState::Read));
    for name in [
        "automatic-replies-switch",
        "automatic-replies-start",
        "automatic-replies-end",
        "automatic-replies-subject",
        "automatic-replies-audience",
        "automatic-replies-save",
    ] {
        assert!(
            named::<gtk::Widget>(&body, name).is_some(),
            "{name} is drawn"
        );
    }
    assert!(
        named::<gtk::Widget>(&body, "automatic-replies-message").is_none(),
        "the message is its editor's, never the form's"
    );
    assert!(shows(&body, l10n::automatic_replies_subject_hint()));
    assert!(
        named::<gtk::Button>(&body, "automatic-replies-discard").is_none(),
        "Discard only once something changed"
    );
    assert!(
        !named::<gtk::Button>(&body, "automatic-replies-save")
            .expect("Save")
            .is_sensitive(),
        "Save held while nothing changed"
    );
    assert!(!shows(&body, l10n::automatic_replies_sending_now()));

    let mut bare = page(AutomaticRepliesState::Read);
    let form = bare.form.as_mut().expect("form");
    form.window = None;
    form.start = None;
    form.end = None;
    form.subject = None;
    form.audience = None;
    form.enabled = true;
    form.sending_now = true;
    let (body, _) = drawn(&bare);
    for name in [
        "automatic-replies-start",
        "automatic-replies-end",
        "automatic-replies-subject",
        "automatic-replies-audience",
    ] {
        assert!(
            named::<gtk::Widget>(&body, name).is_none(),
            "{name} is not drawn where the account cannot hold it"
        );
    }
    assert!(!shows(&body, l10n::automatic_replies_subject_hint()));
    assert!(shows(&body, l10n::automatic_replies_sending_now()));
    let switch = named::<adw::SwitchRow>(&body, "automatic-replies-switch").expect("switch");
    assert!(switch.is_active());

    let mut writing = page(AutomaticRepliesState::Read);
    let form = writing.form.as_mut().expect("form");
    form.switch = HELD;
    if let Some(start) = form.start.as_mut() {
        start.control = HELD;
    }
    form.save = RUNNING;
    let (body, _) = drawn(&writing);
    assert!(!switch_sensitive(&body));
    let start = named::<adw::ActionRow>(&body, "automatic-replies-start").expect("start");
    assert!(
        !start.is_sensitive(),
        "the fields are held while it is written"
    );
    let save = named::<gtk::Button>(&body, "automatic-replies-save").expect("Save");
    assert!(spins(&save) && page::runs(&writing), "Save runs");
}

fn switch_sensitive(body: &gtk::Box) -> bool {
    named::<adw::SwitchRow>(body, "automatic-replies-switch").is_some_and(|row| row.is_sensitive())
}

fn each_control_sends_its_change() {
    let mut changed = page(AutomaticRepliesState::Read);
    let form = changed.form.as_mut().expect("form");
    form.save = FREE;
    form.discard = Some(FREE);
    let (body, asked) = drawn(&changed);
    named::<adw::SwitchRow>(&body, "automatic-replies-switch")
        .expect("switch")
        .set_active(true);
    // Typed at the end, as a person adds to a field: one edit.
    let subject = named::<adw::EntryRow>(&body, "automatic-replies-subject").expect("subject");
    subject.insert_text(" until January", &mut -1);
    named::<adw::ComboRow>(&body, "automatic-replies-audience")
        .expect("audience")
        .set_selected(1);
    named::<gtk::Button>(&body, "automatic-replies-discard")
        .expect("Discard")
        .emit_clicked();
    named::<gtk::Button>(&body, "automatic-replies-save")
        .expect("Save")
        .emit_clicked();
    assert_eq!(
        *asked.borrow(),
        [
            change(AutomaticReplyChange::SetEnabled { enabled: true }),
            change(AutomaticReplyChange::SetSubject {
                subject: "Away until January".to_owned()
            }),
            change(AutomaticReplyChange::SetAudience {
                audience: AutomaticReplyAudience::Contacts
            }),
            asked_for(&AutomaticRepliesIntent::Discard),
            asked_for(&AutomaticRepliesIntent::Save),
        ]
    );
}

fn a_day_is_picked_or_left_empty_and_a_time_is_set_beside_it() {
    let (body, asked) = drawn(&page(AutomaticRepliesState::Read));
    let start = named::<adw::ActionRow>(&body, "automatic-replies-start").expect("start");
    let buttons = descendants::<gtk::MenuButton>(start.upcast_ref());
    assert_eq!(buttons.len(), 2, "a day and, beside it, a time");
    assert_eq!(buttons[1].label().as_deref(), Some("09:00"));
    let end = named::<adw::ActionRow>(&body, "automatic-replies-end").expect("end");
    assert_eq!(
        descendants::<gtk::MenuButton>(end.upcast_ref()).len(),
        1,
        "no time without a day"
    );
    assert!(
        rendered_labels(end.upcast_ref())
            .iter()
            .any(|label| label == l10n::automatic_replies_no_end()),
        "no end says what it means"
    );
    assert!(
        descendants::<gtk::Button>(end.upcast_ref())
            .iter()
            .all(|button| button.label().as_deref() != Some(l10n::automatic_replies_no_end())),
        "nothing to clear where no day is set"
    );

    let (window, calendar) = day_picker::open_in(body.upcast_ref(), &start);
    day_picker::press_day(&calendar, 21);
    assert!(
        asked.borrow().is_empty(),
        "the day shown sent back changes nothing"
    );
    day_picker::press_day(&calendar, 23);
    let clear = descendants::<gtk::Button>(start.upcast_ref())
        .into_iter()
        .find(|button| button.label().as_deref() == Some(l10n::automatic_replies_no_start()))
        .expect("a way to leave the start empty");
    clear.emit_clicked();
    let time = &descendants::<gtk::MenuButton>(start.upcast_ref())[1];
    let hours = descendants::<gtk::SpinButton>(time.popover().expect("picker").upcast_ref());
    hours[0].set_value(9.0);
    hours[0].set_value(13.0);
    assert_eq!(
        *asked.borrow(),
        [
            change(AutomaticReplyChange::SetDate {
                bound: AutomaticReplyBound::Start,
                date: Some("2026-12-23".to_owned())
            }),
            change(AutomaticReplyChange::SetDate {
                bound: AutomaticReplyBound::Start,
                date: None
            }),
            change(AutomaticReplyChange::SetTime {
                bound: AutomaticReplyBound::Start,
                time: "13:00".to_owned()
            }),
        ],
        "the time shown changes nothing; another is sent on the 24-hour clock"
    );
    window.close();
}

/// The time is shown on the person's clock, and the core's `HH:MM` stays the same either way.
fn a_time_is_shown_on_the_persons_clock() {
    let mut record = full_form();
    if let Some(end) = record.end.as_mut() {
        end.date = Some("2027-01-04".to_owned());
        end.time = Some("17:30".to_owned());
    }
    for (use_24_hour, said) in [(true, "17:30"), (false, "5:30 PM")] {
        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let clock = form::Drawing {
            use_24_hour,
            refusal_before: None,
        };
        form::draw(&parts(&body), &record, &send_to(&Asked::default()), clock);
        let end = named::<adw::ActionRow>(&body, "automatic-replies-end").expect("end");
        let buttons = descendants::<gtk::MenuButton>(end.upcast_ref());
        assert_eq!(buttons[1].label().as_deref(), Some(said));
    }
}

fn a_read_of_the_same_form_changes_it_in_place_and_sends_nothing() {
    let asked = Asked::default();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let record = full_form();
    let mut drawn = form::draw(&parts(&body), &record, &send_to(&asked), TWENTY_FOUR);
    let subject = named::<adw::EntryRow>(&body, "automatic-replies-subject").expect("subject");

    let mut typed = record.clone();
    if let Some(field) = typed.subject.as_mut() {
        field.text = "Away until the 5th".to_owned();
    }
    typed.message.body = AutomaticReplyBody::Html {
        html: "<p>Back on the 5th.</p>".to_owned(),
    };
    typed.save = FREE;
    typed.discard = Some(FREE);
    assert!(drawn.follow(&typed, true), "only what was typed moved");
    assert_eq!(subject.text(), "Away until the 5th");
    assert!(
        named::<adw::EntryRow>(&body, "automatic-replies-subject").as_ref() == Some(&subject),
        "the field is never rewritten under the caret"
    );
    assert!(asked.borrow().is_empty(), "the record put back is not sent");
    let save = named::<gtk::Button>(&body, "automatic-replies-save").expect("Save");
    assert!(save.is_sensitive(), "Save follows in place");
    assert!(named::<gtk::Button>(&body, "automatic-replies-discard").is_some());

    // A window's edge passing while the person types changes one line, in place.
    let mut sending = typed.clone();
    sending.sending_now = true;
    assert!(
        drawn.follow(&sending, true),
        "being sent now moves no field"
    );
    let switch = named::<adw::SwitchRow>(&body, "automatic-replies-switch").expect("switch");
    assert_eq!(
        switch.subtitle().as_deref(),
        Some(l10n::automatic_replies_sending_now())
    );

    assert!(
        !drawn.follow(&sending, false),
        "another clock draws the times again"
    );
    let mut switched = sending.clone();
    switched.enabled = true;
    assert!(
        !drawn.follow(&switched, true),
        "anything else draws the fields again"
    );
}

fn the_refusal_is_said_where_the_form_says_it() {
    let mut record = page(AutomaticRepliesState::Read);
    let (body, _) = drawn(&record);
    assert!(line(&body, "automatic-replies-refusal").is_none());

    let form = record.form.as_mut().expect("form");
    form.refusal = Some(AutomaticReplyRefusal::EndNotAfterStart);
    let (body, _) = drawn(&record);
    assert_eq!(
        line(&body, "automatic-replies-refusal").as_deref(),
        Some(l10n::automatic_replies_refusal_end_not_after_start())
    );

    // Said once: a form drawn again over the same refusal does not say it again.
    let refused = record.form.clone().expect("form");
    let said = |before| {
        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let drawing = form::Drawing {
            use_24_hour: true,
            refusal_before: before,
        };
        form::draw(
            &parts(&body),
            &refused,
            &send_to(&Asked::default()),
            drawing,
        )
        .said()
    };
    assert_eq!(said(None), 1, "a new refusal is announced");
    assert_eq!(said(refused.refusal), 0, "a standing one is not");
}
