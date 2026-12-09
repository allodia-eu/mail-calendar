//! How the editor reaches the assistant: a button under the invitees that turns the editor's window
//! into the assistant (wider, with the form kept behind it), and the way back.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use adw::prelude::*;
use mailcal_bindings::MailcalApp;

use super::{Assistant, Hand, layout::clamped_size, offered};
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

/// What Save needs from the assistant.
pub(in crate::ui::calendar) struct SaveHooks {
    /// Takes in the addresses typed into the assistant's add fields; `false` when one is refused,
    /// with the field saying why.
    pub(in crate::ui::calendar) take_typed: Rc<dyn Fn() -> bool>,
    /// Shows the form again, sized for it: a refusal the form states is not seen behind the
    /// assistant.
    pub(in crate::ui::calendar) show_form: Rc<dyn Fn()>,
}

/// Adds the button to `form`, and the assistant as a second page of `stack` once it is first asked
/// for. The form is the stack's page named `form`.
pub(in crate::ui::calendar) fn install(
    window: &gtk::Window,
    header: &adw::HeaderBar,
    stack: &gtk::Stack,
    form_box: &gtk::Box,
    form: &Form<'_>,
) -> SaveHooks {
    let Some(when) = form.when.clone() else {
        return SaveHooks {
            take_typed: Rc::new(|| true),
            show_form: Rc::new(|| {}),
        };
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
    let back: Rc<dyn Fn()> = {
        // Weak: the slot holds the assistant, which holds this closure.
        let (stack, window, header, assistant, editor) = (
            stack.clone(),
            window.clone(),
            header.clone(),
            Rc::downgrade(&assistant),
            editor.clone(),
        );
        Rc::new(move || {
            if stack.visible_child_name().as_deref() != Some("assistant") {
                return;
            }
            if let Some(assistant) = assistant.upgrade().and_then(|slot| slot.borrow().clone()) {
                assistant.leave();
            }
            stack.set_visible_child_name("form");
            resize(&window, &header, FORM_SIZE, &editor_title(&editor));
        })
    };
    let hand = {
        let back = Rc::clone(&back);
        let editor = editor.clone();
        let calendar = form.calendar.clone();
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
            sink: None,
            original: editor
                .editing
                .as_ref()
                .filter(|detail| !detail.all_day)
                .map(|detail| (detail.start.clone(), detail.end.clone())),
            back: Rc::clone(&back),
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
    let typed = Rc::clone(&assistant);
    let take_typed: Rc<dyn Fn() -> bool> = Rc::new(move || {
        let open = typed.borrow().clone();
        open.is_none_or(|assistant| assistant.take_typed())
    });
    window.connect_close_request(move |_| {
        // Taken, so the window's last reference to the assistant goes with it.
        let closing = assistant.borrow_mut().take();
        if let Some(assistant) = closing {
            assistant.close();
        }
        gtk::glib::Propagation::Proceed
    });
    SaveHooks {
        take_typed,
        show_form: back,
    }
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
    let (width, height) = fitted(window, size);
    window.set_default_size(width, height);
}

/// `size`, kept inside the work area of the monitor the window is on (or the first one), and no
/// wider than the window can grow to the right from where it is.
fn fitted(window: &gtk::Window, size: (i32, i32)) -> (i32, i32) {
    let display = gtk::prelude::WidgetExt::display(window);
    let monitor = window
        .surface()
        .and_then(|surface| display.monitor_at_surface(&surface))
        .or_else(|| {
            display
                .monitors()
                .item(0)
                .and_then(|item| item.downcast::<gtk::gdk::Monitor>().ok())
        });
    match monitor {
        Some(monitor) => {
            let area = monitor.geometry();
            // A window grows right and down from where it is, and was put in the middle of the
            // screen: what it can grow into reaches only so far.
            let reachable = i32::midpoint(area.width(), window.width());
            let (_, height) = clamped_size(size, (area.width(), area.height()), SCREEN_MARGIN);
            (size.0.min(reachable - SCREEN_MARGIN / 4).max(1), height)
        }
        None => size,
    }
}

/// Left for the desktop's own panels and the window's frame.
const SCREEN_MARGIN: i32 = 80;
