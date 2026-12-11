//! The editor window, which "More options" and an edit open (`docs/event-editor.md`): the core's
//! action bar under the header bar, then the calendar, the title, the people, the time, the
//! repeat, the place and the video meeting, and the notes filling the rest, written in the shared
//! editor bundle. The scheduling assistant replaces the form in the same window.
//!
//! Every value is the core's draft's ([`EventEditor`]); the window collects the two the draft does
//! not hear as they change (the repeat controls and the notes) before Save and Discard read it.

use std::{cell::Cell, rc::Rc, sync::Arc};

use adw::prelude::*;
use mailcal_bindings::{
    EventDraft, EventDraftAction, EventDraftChange, EventDraftProblem, EventDraftScope,
    EventDraftView, MailcalApp,
};

use super::{
    super::AppInput,
    dialogs::modal,
    dialogs_series,
    draft_fields::{
        calendar_header, icon_row, location_entry, scope_banner, time_row, title_entry,
    },
    editor::EventEditor,
    event_actions::{Handlers, action_bar},
    event_notes::Notes,
    invitees_editor, meeting_row, repeat_editor, scheduling,
};
use crate::{l10n, ui::icons};

/// Brings in what the draft does not hear as it changes, then runs the closure it is given.
type Collect = Rc<dyn Fn(Box<dyn FnOnce()>)>;

/// The window's size while it shows the form.
pub(super) const SIZE: (i32, i32) = (760, 760);

pub(super) fn present_event_window(
    parent: &adw::ApplicationWindow,
    draft: &EventDraft,
    sender: relm4::Sender<AppInput>,
    app: Option<&Arc<MailcalApp>>,
    use_24_hour: bool,
) {
    let app = app.cloned();
    let editor = EventEditor::new(draft.clone());
    let title = if editor.is_edit() {
        l10n::event_edit_title()
    } else {
        l10n::event_new_title()
    };
    let (window, header) = modal(parent, title, SIZE.0, SIZE.1);
    // Set by a close the window makes itself, which has told the model already.
    let replacing = Rc::new(Cell::new(false));

    let form = gtk::Box::new(gtk::Orientation::Vertical, 14);
    form.set_margin_start(24);
    form.set_margin_end(24);
    form.set_margin_top(18);
    form.set_margin_bottom(18);
    if let Some(banner) = scope_banner(&editor) {
        form.append(&banner);
    }
    form.append(&calendar_header(&editor));
    let title_field = title_entry(&editor, true);
    form.append(&icon_row(icons::DRAFTS, &title_field));
    let people = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let (invitees, take_typed, redraw_invitees) =
        invitees_editor::append_invitee_section(&people, &editor, app.clone());
    let people_row = icon_row(icons::EVENT_PEOPLE, &people);
    form.append(&people_row);
    {
        // A draft with nobody to list and no one to invite has no people row, glyph included.
        // The section's own listeners run first, so its children are current here.
        let people = people.clone();
        editor.follow(move |_| people_row.set_visible(shows_anything(&people)));
    }
    let time = time_row(&editor, use_24_hour, false);
    form.append(&time.row);
    let repeat_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let repeat = repeat_editor::append_repeat_section(&repeat_box, &editor);
    if repeat_box.first_child().is_some() {
        form.append(&icon_row(icons::REPEATS, &repeat_box));
    }
    form.append(&icon_row(icons::EVENT_LOCATION, &location_entry(&editor)));
    form.append(&icon_row(
        icons::VIDEO_MEETING,
        &meeting_row::meeting_row(&editor),
    ));
    {
        // The meeting row hides itself where the draft has none; its glyph goes with it.
        let row = form.last_child();
        editor.follow(move |view| {
            if let Some(row) = &row {
                row.set_visible(view.meeting.is_some());
            }
        });
    }
    let notes = Notes::new(sender.clone(), app.clone(), &editor.view().notes);
    form.append(notes.widget());
    let error = gtk::Label::new(None);
    error.add_css_class("error");
    error.set_xalign(0.0);
    error.set_visible(false);
    form.append(&error);
    {
        // An end before the start is said as soon as it is set, beside the disabled Save; a
        // missing title only once Save is tried, so a fresh form is not scolded.
        let error = error.clone();
        editor.follow(move |view| {
            if view.problems.contains(&EventDraftProblem::Range) {
                error.set_text(l10n::event_editor_invalid());
                error.set_visible(true);
            } else if error.text() == l10n::event_editor_invalid() {
                error.set_visible(false);
            }
        });
    }

    let scroll = gtk::ScrolledWindow::new();
    scroll.set_child(Some(&form));
    scroll.set_vexpand(true);
    let stack = gtk::Stack::new();
    stack.add_named(&scroll, Some("form"));
    stack.set_vexpand(true);
    let hooks = scheduling::entry::install(
        &window,
        &header,
        &stack,
        &scheduling::entry::Form {
            editor: &editor,
            when: time.rows.clone(),
            all_day: &time.all_day,
            invitees: &invitees,
            redraw_invitees: &redraw_invitees,
            app: app.clone(),
            use_24_hour,
        },
    );

    // Brings in what the draft does not hear as it changes, then runs `then`.
    let collect: Collect = {
        let (editor, notes, repeat) = (editor.clone(), Rc::clone(&notes), Rc::clone(&repeat));
        Rc::new(move |then: Box<dyn FnOnce()>| {
            editor.apply(EventDraftChange::Repeat {
                repeat: repeat.borrow().clone(),
            });
            let editor = editor.clone();
            notes.read(move |text| {
                editor.apply(EventDraftChange::Notes { notes: text });
                then();
            });
        })
    };
    let close: Rc<dyn Fn()> = {
        let (window, replacing, sender) = (window.clone(), Rc::clone(&replacing), sender.clone());
        Rc::new(move || {
            replacing.set(true);
            sender.emit(AppInput::DismissCalendarDialog);
            window.close();
        })
    };

    let ask_discard: Rc<dyn Fn()> = {
        let (collect, editor, close, window) = (
            Rc::clone(&collect),
            editor.clone(),
            Rc::clone(&close),
            window.clone(),
        );
        Rc::new(move || {
            let (editor, close, window) = (editor.clone(), Rc::clone(&close), window.clone());
            collect(Box::new(move || {
                if !asks_first(&editor.view(), EventDraftAction::Discard) {
                    close();
                    return;
                }
                let close = Rc::clone(&close);
                crate::ui::confirm::confirm(
                    &window,
                    l10n::event_discard_title(),
                    l10n::event_discard_body(),
                    l10n::action_discard(),
                    move |yes| {
                        if yes {
                            close();
                        }
                    },
                );
            }));
        })
    };
    {
        // The window's own close asks as Discard does; a close the window makes itself does not.
        let (ask, replacing) = (Rc::clone(&ask_discard), Rc::clone(&replacing));
        window.connect_close_request(move |_| {
            if replacing.get() {
                return gtk::glib::Propagation::Proceed;
            }
            ask();
            gtk::glib::Propagation::Stop
        });
    }
    let delete = delete_handler(&editor, &window, &close, &sender);
    let bar_editor = editor.clone();
    let host = parent.clone();
    let focus = title_field.clone();
    // Set while the notes are being read, so a second press cannot send the save twice.
    let saving = Rc::new(Cell::new(false));
    let toggle_assistant = Rc::clone(&hooks.toggle);
    let save: Rc<dyn Fn()> = Rc::new(move || {
        if saving.get() {
            return;
        }
        // An address typed but not yet added is meant to be on the list; one that cannot be
        // invited stops the save, with the field saying why.
        if !(hooks.take_typed)() {
            return;
        }
        if !take_typed() {
            (hooks.show_form)();
            return;
        }
        let (editor, error, title_field, close, host, sender, app) = (
            editor.clone(),
            error.clone(),
            title_field.clone(),
            Rc::clone(&close),
            host.clone(),
            sender.clone(),
            app.clone(),
        );
        let show_form = Rc::clone(&hooks.show_form);
        saving.set(true);
        let read = Rc::clone(&saving);
        collect(Box::new(move || {
            read.set(false);
            let view = editor.view();
            if let Some(problem) = view.problems.first() {
                show_form();
                error.set_text(match problem {
                    EventDraftProblem::Title => l10n::event_title_missing(),
                    EventDraftProblem::Range => l10n::event_editor_invalid(),
                });
                error.set_visible(true);
                if *problem == EventDraftProblem::Title {
                    title_field.grab_focus();
                }
                return;
            }
            let draft = editor.draft();
            let submit = {
                let (draft, sender, close) = (draft.clone(), sender.clone(), Rc::clone(&close));
                move || {
                    sender.emit(AppInput::SaveEventDraft(Box::new(draft.clone())));
                    close();
                }
            };
            // What a series save costs the occurrences changed on their own goes first, when
            // there is anything to say.
            match app.and_then(|app| app.event_draft_series_warning(draft)) {
                Some(warning) => dialogs_series::present_series_warning(&host, &warning, submit),
                None => submit(),
            }
        }));
    });
    let bar = action_bar(
        &bar_editor,
        Handlers {
            save,
            discard: ask_discard,
            delete,
            assistant: Rc::clone(&toggle_assistant),
        },
    );
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(&bar);
    page.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    page.append(&stack);
    window.set_child(Some(&page));
    // The scheduling screenshot shows the assistant over the meeting it opened. Before the window
    // is shown, so it opens at the assistant's size and the compositor centres it there.
    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    if crate::showcase::opens_assistant() {
        toggle_assistant();
    }
    window.present();
    // A new event's caret goes to its title; an edit's does not, so nothing covers the dates it
    // was opened to change (`docs/calendar.md`, "A new event opens with the caret in its title").
    // The form's scroller takes it instead, which GTK would otherwise hand to the bar's Save.
    if bar_editor.is_edit() {
        scroll.set_focusable(true);
        scroll.grab_focus();
    } else {
        focus.grab_focus();
    }
}

/// Delete, asked first: what it removes is the scope the window was opened in, said in the
/// question; the core builds the intent.
fn delete_handler(
    editor: &EventEditor,
    window: &gtk::Window,
    close: &Rc<dyn Fn()>,
    sender: &relm4::Sender<AppInput>,
) -> Rc<dyn Fn()> {
    let (editor, window, close, sender) = (
        editor.clone(),
        window.clone(),
        Rc::clone(close),
        sender.clone(),
    );
    Rc::new(move || {
        let view = editor.view();
        let question = match view.scope {
            EventDraftScope::Occurrence => l10n::event_delete_occurrence(),
            EventDraftScope::Series => l10n::event_delete_series(),
            EventDraftScope::New | EventDraftScope::Event => l10n::event_delete_confirm(),
        };
        let (draft, close, sender) = (editor.draft(), Rc::clone(&close), sender.clone());
        let ask = asks_first(&view, EventDraftAction::Delete);
        let delete = move || {
            sender.emit(AppInput::DeleteEventDraft(Box::new(draft.clone())));
            close();
        };
        if !ask {
            delete();
            return;
        }
        crate::ui::confirm::confirm(
            &window,
            l10n::action_delete_event(),
            question,
            l10n::action_delete(),
            move |yes| {
                if yes {
                    delete();
                }
            },
        );
    })
}

/// Whether the core's bar says `action` asks before it acts.
fn asks_first(view: &EventDraftView, action: EventDraftAction) -> bool {
    view.actions
        .sections
        .iter()
        .flat_map(|section| &section.items)
        .any(|item| item.action == action && item.confirm)
}

fn shows_anything(container: &gtk::Box) -> bool {
    let mut child = container.first_child();
    while let Some(widget) = child {
        if widget.is_visible() {
            return true;
        }
        child = widget.next_sibling();
    }
    false
}
