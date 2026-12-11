//! The editor's video meeting row (`docs/conferencing.md`, rules 9 to 14), drawn from the core's
//! `EventDraftMeetingRow`: which meetings it offers, which it holds, and whether the link comes at
//! the save. The row is redrawn whenever the draft changes, so a new calendar's choices, or the
//! first invitee bringing the calendar's default, show at once.

use std::{cell::Cell, rc::Rc};

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::{
    DraftMeetingPick, EventDraftChange, EventDraftMeetingOption, MeetingOption,
};

use super::editor::EventEditor;
use crate::l10n;

/// A meeting as a list names it: the service, and the account that makes it for one made through
/// an account, so two work accounts are two entries a person can tell apart.
pub(crate) fn choice_label(choice: &MeetingOption) -> String {
    choice.through.as_ref().map_or_else(
        || choice.name.clone(),
        |account| l10n::event_meeting_through(&choice.name, account),
    )
}

/// What one entry of the row says.
pub(super) fn option_label(option: &EventDraftMeetingOption) -> String {
    match (&option.pick, &option.name, &option.through) {
        (DraftMeetingPick::None, ..) => l10n::event_meeting_none().to_owned(),
        (_, Some(name), Some(account)) => l10n::event_meeting_through(name, account),
        (_, Some(name), None) => name.clone(),
        (_, None, _) => l10n::event_video_meeting().to_owned(),
    }
}

fn entries(choices: &gtk::DropDown) -> Vec<String> {
    choices
        .model()
        .and_downcast::<gtk::StringList>()
        .map_or_else(Vec::new, |list| {
            (0..list.n_items())
                .filter_map(|index| list.string(index))
                .map(String::from)
                .collect()
        })
}

/// The row, with the line beneath it that says the link is added at the save. Hidden while the
/// draft has no row: on one occurrence, and on a calendar that offers no meeting for an event that
/// has none.
pub(super) fn meeting_row(editor: &EventEditor) -> gtk::Box {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 4);
    section.set_widget_name("event-video-meeting");
    let choices = gtk::DropDown::from_strings(&[]);
    choices.set_halign(gtk::Align::Start);
    choices.update_property(&[AccessibleProperty::Label(l10n::event_video_meeting())]);
    section.append(&choices);
    let on_save = gtk::Label::new(Some(l10n::event_meeting_added_on_save()));
    on_save.set_xalign(0.0);
    on_save.set_wrap(true);
    on_save.add_css_class("dim-label");
    on_save.add_css_class("caption");
    section.append(&on_save);

    // Set while the row draws itself, so the selection it makes is not read as the person's.
    let drawing = Rc::new(Cell::new(false));
    {
        let (section, choices, on_save, drawing) = (
            section.clone(),
            choices.clone(),
            on_save.clone(),
            Rc::clone(&drawing),
        );
        editor.follow(move |view| {
            let Some(row) = &view.meeting else {
                section.set_visible(false);
                return;
            };
            section.set_visible(true);
            let labels: Vec<String> = row.options.iter().map(option_label).collect();
            // Drawn again only when something differs: GTK sends a selection change made while
            // another is being handled after it, and that one would draw the row once more.
            if entries(&choices) != labels {
                let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
                drawing.set(true);
                choices.set_model(Some(&gtk::StringList::new(&labels)));
                drawing.set(false);
            }
            if choices.selected() != row.selected {
                drawing.set(true);
                choices.set_selected(row.selected);
                drawing.set(false);
            }
            on_save.set_visible(row.announces);
        });
    }
    let picker = editor.clone();
    choices.connect_selected_notify(move |choices| {
        if drawing.get() {
            return;
        }
        let pick = picker
            .view()
            .meeting
            .filter(|row| row.selected != choices.selected());
        let pick = pick.and_then(|row| {
            usize::try_from(choices.selected())
                .ok()
                .and_then(|index| row.options.get(index).map(|option| option.pick.clone()))
        });
        if let Some(pick) = pick {
            picker.apply(EventDraftChange::Meeting { pick });
        }
    });
    section
}

#[cfg(test)]
#[path = "meeting_row_tests.rs"]
pub(crate) mod tests;
