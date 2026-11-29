//! The form on Settings → Automatic replies as the core's record draws it
//! (`docs/automatic-replies.md` rules 5 to 11): which fields are drawn, what each sends, the days,
//! what changes in place, the refusal and the formatting. Called from [`super::all`].

use adw::prelude::*;
use mailcal_bindings::{
    AutomaticRepliesIntent, AutomaticRepliesState, AutomaticReplyAudience, AutomaticReplyChange,
    AutomaticReplyFormatting, AutomaticReplyRefusal,
};

use super::{
    Asked, FREE, HELD, RUNNING, TWENTY_FOUR, asked_for, change, descendants, drawn, form,
    full_form, line, named, page, send_to, shows,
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
    a_day_is_picked_or_left_empty_and_a_kept_time_is_said();
    a_kept_time_follows_the_clock();
    a_read_of_the_same_form_changes_it_in_place_and_sends_nothing();
    the_refusal_and_the_formatting_are_said_where_the_form_says_them();
}

fn only_the_fields_the_form_holds_are_drawn() {
    let (body, _) = drawn(&page(AutomaticRepliesState::Read));
    for name in [
        "automatic-replies-switch",
        "automatic-replies-first-day",
        "automatic-replies-last-day",
        "automatic-replies-subject",
        "automatic-replies-message",
        "automatic-replies-audience",
        "automatic-replies-save",
    ] {
        assert!(
            named::<gtk::Widget>(&body, name).is_some(),
            "{name} is drawn"
        );
    }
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
    form.dates = None;
    form.first_day = None;
    form.last_day = None;
    form.subject = None;
    form.audience = None;
    form.enabled = true;
    form.sending_now = true;
    let (body, _) = drawn(&bare);
    for name in [
        "automatic-replies-first-day",
        "automatic-replies-last-day",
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
    form.message.control = HELD;
    form.save = RUNNING;
    let (body, _) = drawn(&writing);
    assert!(!switch_sensitive(&body));
    let message = named::<gtk::TextView>(&body, "automatic-replies-message").expect("message");
    assert!(
        !message.is_sensitive(),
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
    // Typed at the end, as a person adds to a field: one edit each.
    let subject = named::<adw::EntryRow>(&body, "automatic-replies-subject").expect("subject");
    subject.insert_text(" until January", &mut -1);
    let message = named::<gtk::TextView>(&body, "automatic-replies-message").expect("message");
    message
        .buffer()
        .insert(&mut message.buffer().end_iter(), " See you then.");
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
            change(AutomaticReplyChange::SetMessage {
                text: "Back in January. See you then.".to_owned()
            }),
            change(AutomaticReplyChange::SetAudience {
                audience: AutomaticReplyAudience::Contacts
            }),
            asked_for(&AutomaticRepliesIntent::Discard),
            asked_for(&AutomaticRepliesIntent::Save),
        ]
    );
}

fn a_day_is_picked_or_left_empty_and_a_kept_time_is_said() {
    let mut record = page(AutomaticRepliesState::Read);
    let form = record.form.as_mut().expect("form");
    if let Some(first) = form.first_day.as_mut() {
        first.time = Some("09:00".to_owned());
    }
    let (body, asked) = drawn(&record);
    let first = named::<adw::ActionRow>(&body, "automatic-replies-first-day").expect("first");
    assert_eq!(
        first.subtitle().as_deref(),
        Some(l10n::automatic_replies_from_time("09:00").as_str())
    );
    let last = named::<adw::ActionRow>(&body, "automatic-replies-last-day").expect("last");
    assert!(
        rendered_labels(last.upcast_ref())
            .iter()
            .any(|label| label == l10n::automatic_replies_no_last_day()),
        "no last day says what it means"
    );
    assert!(
        descendants::<gtk::Button>(last.upcast_ref())
            .iter()
            .all(|button| button.label().as_deref() != Some(l10n::automatic_replies_no_last_day())),
        "nothing to clear where no day is set"
    );

    let (window, calendar) = day_picker::open_in(body.upcast_ref(), &first);
    day_picker::press_day(&calendar, 21);
    assert!(
        asked.borrow().is_empty(),
        "the day shown sent back changes nothing"
    );
    day_picker::press_day(&calendar, 23);
    let clear = descendants::<gtk::Button>(first.upcast_ref())
        .into_iter()
        .find(|button| button.label().as_deref() == Some(l10n::automatic_replies_no_first_day()))
        .expect("a way to leave the first day empty");
    clear.emit_clicked();
    assert_eq!(
        *asked.borrow(),
        [
            change(AutomaticReplyChange::SetFirstDay {
                date: Some("2026-12-23".to_owned())
            }),
            change(AutomaticReplyChange::SetFirstDay { date: None }),
        ]
    );
    window.close();
}

fn a_read_of_the_same_form_changes_it_in_place_and_sends_nothing() {
    let asked = Asked::default();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let record = full_form();
    let mut drawn = form::draw(&body, &record, &send_to(&asked), TWENTY_FOUR);
    let view = drawn.message().view().clone();

    let mut typed = record.clone();
    typed.message.text = "Back on the 5th.".to_owned();
    typed.save = FREE;
    typed.discard = Some(FREE);
    assert!(drawn.follow(&typed, true), "only what was typed moved");
    assert_eq!(drawn.message().text(), "Back on the 5th.");
    assert!(
        named::<gtk::TextView>(&body, "automatic-replies-message").as_ref() == Some(&view),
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
    assert_eq!(
        named::<gtk::TextView>(&body, "automatic-replies-message").as_ref(),
        Some(&view)
    );

    assert!(
        !drawn.follow(&sending, false),
        "another clock draws the days again"
    );
    let mut switched = sending.clone();
    switched.enabled = true;
    assert!(
        !drawn.follow(&switched, true),
        "anything else draws the fields again"
    );
}

/// The time kept from a reply set elsewhere is said on the person's clock.
fn a_kept_time_follows_the_clock() {
    let mut record = full_form();
    if let Some(last) = record.last_day.as_mut() {
        last.date = Some("2027-01-04".to_owned());
        last.time = Some("17:30".to_owned());
    }
    for (use_24_hour, said) in [(true, "17:30"), (false, "5:30 PM")] {
        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let clock = form::Drawing {
            use_24_hour,
            refusal_before: None,
        };
        form::draw(&body, &record, &send_to(&Asked::default()), clock);
        let last = named::<adw::ActionRow>(&body, "automatic-replies-last-day").expect("last");
        assert_eq!(
            last.subtitle().as_deref(),
            Some(l10n::automatic_replies_until_time(said).as_str())
        );
    }
}

fn the_refusal_and_the_formatting_are_said_where_the_form_says_them() {
    let mut record = page(AutomaticRepliesState::Read);
    let form = record.form.as_mut().expect("form");
    form.message.formatting = Some(AutomaticReplyFormatting::KeptUntilEdited);
    let (body, _) = drawn(&record);
    assert_eq!(
        line(&body, "automatic-replies-formatting").as_deref(),
        Some(l10n::automatic_replies_formatting_kept())
    );
    assert!(line(&body, "automatic-replies-refusal").is_none());

    let form = record.form.as_mut().expect("form");
    form.message.formatting = Some(AutomaticReplyFormatting::PlainText);
    form.refusal = Some(AutomaticReplyRefusal::EndsBeforeStart);
    let (body, _) = drawn(&record);
    assert_eq!(
        line(&body, "automatic-replies-formatting").as_deref(),
        Some(l10n::automatic_replies_formatting_plain())
    );
    assert_eq!(
        line(&body, "automatic-replies-refusal").as_deref(),
        Some(l10n::automatic_replies_refusal_ends_before_start())
    );

    // Said once: a form drawn again over the same refusal does not say it again.
    let refused = record.form.clone().expect("form");
    let said = |before| {
        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let drawing = form::Drawing {
            use_24_hour: true,
            refusal_before: before,
        };
        form::draw(&body, &refused, &send_to(&Asked::default()), drawing).said()
    };
    assert_eq!(said(None), 1, "a new refusal is announced");
    assert_eq!(said(refused.refusal), 0, "a standing one is not");
}
