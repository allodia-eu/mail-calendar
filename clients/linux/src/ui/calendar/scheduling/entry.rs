//! How the editor reaches the assistant: a button under the invitees that turns the editor's window
//! into the assistant (wider, with the form kept behind it), and the way back.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use adw::prelude::*;
use mailcal_bindings::MailcalApp;

use super::{Assistant, Hand, offered};
use crate::{
    l10n,
    ui::calendar::{
        editor::EventEditor,
        invitees_editor::{Invitees, Redraw},
        when::WhenRows,
    },
};

const FORM_SIZE: (i32, i32) = (560, 680);
const ASSISTANT_SIZE: (i32, i32) = (1100, 720);

/// What the editor's form holds that the assistant edits in place.
pub(in crate::ui::calendar) struct Form<'a> {
    pub(in crate::ui::calendar) editor: &'a EventEditor,
    pub(in crate::ui::calendar) calendar: &'a gtk::DropDown,
    pub(in crate::ui::calendar) when: Option<WhenRows>,
    pub(in crate::ui::calendar) all_day: &'a adw::SwitchRow,
    pub(in crate::ui::calendar) invitees: &'a Invitees,
    pub(in crate::ui::calendar) redraw_invitees: &'a Redraw,
    pub(in crate::ui::calendar) app: Option<Arc<MailcalApp>>,
    pub(in crate::ui::calendar) use_24_hour: bool,
}

/// Adds the button to `form`, and the assistant as a second page of `stack` once it is first asked
/// for. The form is the stack's page named `form`.
pub(in crate::ui::calendar) fn install(
    window: &gtk::Window,
    header: &adw::HeaderBar,
    stack: &gtk::Stack,
    form_box: &gtk::Box,
    form: &Form<'_>,
) {
    let Some(when) = form.when.clone() else {
        return;
    };
    let editor = form.editor.clone();
    let button = gtk::Button::with_label(l10n::scheduling_title());
    button.set_halign(gtk::Align::Start);
    button.set_widget_name("scheduling-assistant");
    let follow = {
        let button = button.clone();
        let editor = editor.clone();
        move |index: u32| button.set_visible(offered(&editor, index))
    };
    follow(form.calendar.selected());
    let calendar = form.calendar.clone();
    calendar.connect_selected_notify(move |calendar| follow(calendar.selected()));
    form_box.append(&button);

    let assistant: Rc<RefCell<Option<Rc<Assistant>>>> = Rc::default();
    let hand = {
        let editor = editor.clone();
        let calendar = form.calendar.clone();
        let (stack, window, header) = (stack.clone(), window.clone(), header.clone());
        let assistant = Rc::clone(&assistant);
        let (all_day, invitees, redraw) = (
            form.all_day.clone(),
            Rc::clone(form.invitees),
            Rc::clone(form.redraw_invitees),
        );
        let (app, use_24_hour) = (form.app.clone(), form.use_24_hour);
        move || Hand {
            app: app.clone(),
            form_rows: when.clone(),
            form_all_day: all_day.clone(),
            invitees: Rc::clone(&invitees),
            redraw_invitees: Rc::clone(&redraw),
            zone: editor.zone.clone(),
            use_24_hour,
            calendar: {
                let (editor, calendar) = (editor.clone(), calendar.clone());
                Rc::new(move || editor.calendar_keys(calendar.selected()))
            },
            organiser: {
                let (editor, calendar) = (editor.clone(), calendar.clone());
                Rc::new(move || editor.organiser(calendar.selected()))
            },
            others: editor.unedited_addresses(),
            original: editor
                .editing
                .as_ref()
                .filter(|detail| !detail.all_day)
                .map(|detail| (detail.start.clone(), detail.end.clone())),
            back: {
                let (stack, window, header, assistant, editor) = (
                    stack.clone(),
                    window.clone(),
                    header.clone(),
                    Rc::clone(&assistant),
                    editor.clone(),
                );
                Rc::new(move || {
                    if let Some(assistant) = assistant.borrow().as_ref() {
                        assistant.leave();
                    }
                    stack.set_visible_child_name("form");
                    resize(&window, &header, FORM_SIZE, &editor_title(&editor));
                })
            },
        }
    };

    let (stack_open, window_open, header_open) = (stack.clone(), window.clone(), header.clone());
    let assistant_open = Rc::clone(&assistant);
    button.connect_clicked(move |_| {
        let current = assistant_open.borrow().clone();
        let current = current.unwrap_or_else(|| {
            let made = Assistant::new(hand());
            stack_open.add_named(made.widget(), Some("assistant"));
            assistant_open.replace(Some(Rc::clone(&made)));
            made
        });
        stack_open.set_visible_child_name("assistant");
        resize(
            &window_open,
            &header_open,
            ASSISTANT_SIZE,
            l10n::scheduling_title(),
        );
        current.enter();
    });
    window.connect_close_request(move |_| {
        if let Some(assistant) = assistant.borrow().as_ref() {
            assistant.close();
        }
        gtk::glib::Propagation::Proceed
    });
}

fn editor_title(editor: &EventEditor) -> String {
    if editor.editing.is_some() {
        l10n::event_edit_title().to_owned()
    } else {
        l10n::event_new_title().to_owned()
    }
}

fn resize(window: &gtk::Window, header: &adw::HeaderBar, size: (i32, i32), title: &str) {
    header.set_title_widget(Some(&adw::WindowTitle::new(title, "")));
    window.set_title(Some(title));
    window.set_default_size(size.0, size.1);
}
