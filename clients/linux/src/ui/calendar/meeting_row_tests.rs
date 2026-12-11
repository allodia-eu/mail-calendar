//! The Video meeting row as drawn: hidden while the calendar offers nothing, redrawn from the
//! calendar the draft moves to, and writing the pick into the draft. Which meeting a draft holds
//! is the core's rule and is tested there.
//!
//! Called from the crate's single `gtk::init` test.

use adw::prelude::*;
use mailcal_bindings::{DraftMeetingPick, EventDraftChange, EventDraftScope};

use super::meeting_row;
use crate::ui::calendar::editor::{
    EventEditor,
    tests::{calendar, edit_draft, invitee, meeting_option, new_draft},
};

/// The row's picker, the first thing in it.
fn picker_in(section: &gtk::Box) -> gtk::DropDown {
    section
        .first_child()
        .and_downcast::<gtk::DropDown>()
        .expect("the row holds a picker")
}

fn entries(dropdown: &gtk::DropDown) -> Vec<String> {
    let model = dropdown
        .model()
        .and_downcast::<gtk::StringList>()
        .expect("the row draws a string list");
    (0..model.n_items())
        .filter_map(|index| model.string(index))
        .map(String::from)
        .collect()
}

fn editor() -> EventEditor {
    let mut work = calendar("work", true);
    work.meeting_choices = vec![
        meeting_option("server:teams", "Microsoft Teams"),
        meeting_option("jitsi", "Jitsi Meet"),
    ];
    work.default_meeting = Some("jitsi".to_owned());
    let mut home = calendar("home", false);
    home.meeting_choices = vec![meeting_option("jitsi", "Jitsi Meet")];
    EventEditor::new(new_draft(vec![work, home, calendar("feeds", false)]))
}

pub(crate) fn the_meeting_row_follows_the_calendar_and_writes_the_pick() {
    let editor = editor();
    let section = meeting_row(&editor);
    let on_save = section
        .last_child()
        .and_downcast::<gtk::Label>()
        .expect("the row ends in the line about the save");
    let dropdown = picker_in(&section);

    assert!(section.is_visible());
    assert_eq!(
        entries(&dropdown),
        ["None", "Microsoft Teams", "Jitsi Meet"]
    );
    assert_eq!(dropdown.selected(), 0, "a new event starts with no meeting");
    assert!(
        !on_save.is_visible(),
        "no meeting, nothing to add at the save"
    );

    dropdown.set_selected(1);
    assert_eq!(
        editor.draft().values.meeting,
        DraftMeetingPick::Choice {
            id: "server:teams".to_owned()
        }
    );
    assert!(on_save.is_visible(), "a chosen meeting is made at the save");

    editor.apply(EventDraftChange::Calendar { index: 1 });
    assert_eq!(entries(&dropdown), ["None", "Jitsi Meet"]);
    assert_eq!(
        dropdown.selected(),
        0,
        "a choice the new calendar lacks goes back to None"
    );
    assert!(
        !on_save.is_visible(),
        "a choice the new calendar lacks is no longer announced"
    );

    editor.apply(EventDraftChange::Calendar { index: 2 });
    assert!(
        !section.is_visible(),
        "a calendar that offers no meeting draws no row"
    );
}

pub(crate) fn a_new_events_row_takes_the_default_while_somebody_is_invited_until_a_pick() {
    let editor = editor();
    let section = meeting_row(&editor);
    let dropdown = picker_in(&section);
    assert_eq!(dropdown.selected(), 0, "nobody is invited yet");

    let invite = |invitees| editor.apply(EventDraftChange::Invitees { invitees });
    invite(vec![invitee("ann@test.local")]);
    assert_eq!(
        dropdown.selected(),
        2,
        "the first invitee brings the default"
    );

    invite(Vec::new());
    assert_eq!(dropdown.selected(), 0, "the last invitee takes it away");

    invite(vec![invitee("ann@test.local")]);
    dropdown.set_selected(0);
    invite(Vec::new());
    invite(vec![invitee("ann@test.local")]);
    assert_eq!(dropdown.selected(), 0, "a pick of None stands");
}

pub(crate) fn one_occurrence_draws_no_row() {
    let mut draft = edit_draft(EventDraftScope::Occurrence);
    draft.calendars[0].meeting_choices = vec![meeting_option("jitsi", "Jitsi Meet")];
    let section = meeting_row(&EventEditor::new(draft));
    assert!(
        !section.is_visible(),
        "a meeting belongs to the series, not one occurrence"
    );
}
