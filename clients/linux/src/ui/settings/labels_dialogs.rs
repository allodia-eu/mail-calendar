//! The questions Settings → Labels asks before it sends a change: a name and a colour for a new
//! label, a new name, a colour, and a confirmation of a delete. The name is checked with the core
//! as it is typed (`label_name_check`), the same check the write makes, so Save is held exactly
//! when the write would refuse.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::{
    LabelNameCheck, LabelPaletteColour, LabelsIntent, LabelsPage, MailcalApp, NewLabel,
};

use crate::{
    l10n,
    ui::{controls, label_chip, label_words, modal},
};

pub(super) type Send = Rc<dyn Fn(LabelsIntent)>;

/// Asks for a name, and a colour where the account offers some, and makes the label.
pub(super) fn create(window: &gtk::Window, app: &Arc<MailcalApp>, page: &LabelsPage, send: &Send) {
    let form = Form::new(window, l10n::labels_new(), l10n::labels_create());
    let chosen: Rc<RefCell<Option<String>>> = Rc::default();
    if !page.colours.is_empty() {
        form.content.append(&swatches(&page.colours, None, {
            let chosen = Rc::clone(&chosen);
            move |colour| {
                chosen.replace(colour);
            }
        }));
    }
    let (app, account, send) = (
        Arc::clone(app),
        page.selected.clone().unwrap_or_default(),
        send.clone(),
    );
    form.run(
        "",
        move |name| Some(app.label_name_check(account.clone(), name.to_owned(), None)),
        move |name| {
            send(LabelsIntent::Create {
                name,
                colour: chosen.borrow().clone(),
            });
        },
    );
}

/// New label… in a Labels submenu: asks for a name, checked as the picker checks it (a name a
/// label has applies that label, `docs/labels.md`, rule 26), and hands `submit` the core's answer.
pub(in crate::ui) fn new_on(
    window: &gtk::Window,
    app: &Arc<MailcalApp>,
    account: String,
    submit: impl Fn(Option<NewLabel>) + 'static,
) {
    let form = Form::new(window, l10n::labels_new(), l10n::labels_create());
    let check = {
        let app = Arc::clone(app);
        move |name: &str| app.check_new_label(account.clone(), name.to_owned())
    };
    let checking = check.clone();
    form.run(
        "",
        move |name| match checking(name)? {
            NewLabel::Refused { problem } => Some(LabelNameCheck::Refused { problem }),
            NewLabel::Create { .. } | NewLabel::Existing { .. } => Some(LabelNameCheck::Valid),
        },
        move |name| submit(check(&name)),
    );
}

/// Asks for another name for the label `id`.
pub(super) fn rename(
    window: &gtk::Window,
    app: &Arc<MailcalApp>,
    page: &LabelsPage,
    id: &str,
    send: &Send,
) {
    let Some(label) = page.labels.iter().find(|label| label.look.id == id) else {
        return;
    };
    let form = Form::new(window, l10n::labels_rename(), l10n::labels_rename());
    let (app, account, label_id, send) = (
        Arc::clone(app),
        page.selected.clone().unwrap_or_default(),
        id.to_owned(),
        send.clone(),
    );
    let renaming = label_id.clone();
    form.run(
        &label.look.name,
        move |name| {
            Some(app.label_name_check(account.clone(), name.to_owned(), Some(label_id.clone())))
        },
        move |name| {
            send(LabelsIntent::Rename {
                label: renaming.clone(),
                name,
            });
        },
    );
}

/// Offers the colours the account takes, and none, for the label `id`; a pick is sent at once.
pub(super) fn recolour(
    window: &gtk::Window,
    _app: &Arc<MailcalApp>,
    page: &LabelsPage,
    id: &str,
    send: &Send,
) {
    let Some(label) = page.labels.iter().find(|label| label.look.id == id) else {
        return;
    };
    let (dialog, _) = modal::new(window, l10n::labels_colour(), 360, None);
    dialog.set_resizable(false);
    let content = padded();
    let heading = gtk::Label::new(Some(&label.look.name));
    heading.set_use_markup(false);
    heading.set_xalign(0.0);
    heading.set_ellipsize(gtk::pango::EllipsizeMode::End);
    content.append(&heading);
    let (send, id, closing) = (send.clone(), id.to_owned(), dialog.clone());
    content.append(&swatches(
        &page.colours,
        label.look.colour.as_deref(),
        move |colour| {
            send(LabelsIntent::Recolour {
                label: id.clone(),
                colour,
            });
            closing.close();
        },
    ));
    dialog.set_child(Some(&content));
    dialog.present();
}

/// Asks before the label `id` is removed: it comes off every message and the mail stays.
pub(super) fn delete(
    window: &gtk::Window,
    _app: &Arc<MailcalApp>,
    page: &LabelsPage,
    id: &str,
    send: &Send,
) {
    let Some(label) = page.labels.iter().find(|label| label.look.id == id) else {
        return;
    };
    let message = label_words::delete_note(page.delete_note).map_or_else(
        || l10n::labels_delete_message().to_owned(),
        |note| format!("{} {note}", l10n::labels_delete_message()),
    );
    let (send, label_id) = (send.clone(), id.to_owned());
    controls::confirm(
        window,
        &l10n::labels_delete_title(&label.look.name),
        &message,
        l10n::labels_delete_confirm(),
        move |confirmed| {
            if confirmed {
                send(LabelsIntent::Delete {
                    label: label_id.clone(),
                });
            }
        },
    );
}

fn padded() -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
    for margin in [
        gtk::Widget::set_margin_top,
        gtk::Widget::set_margin_bottom,
        gtk::Widget::set_margin_start,
        gtk::Widget::set_margin_end,
    ] {
        margin(content.upcast_ref(), 22);
    }
    content
}

/// A window with a name field, the reason the name is refused, and Cancel and a confirm button.
struct Form {
    dialog: gtk::Window,
    content: gtk::Box,
    entry: adw::EntryRow,
    problem: gtk::Label,
    actions: gtk::Box,
    confirm: gtk::Button,
}

impl Form {
    fn new(parent: &gtk::Window, title: &str, confirm: &str) -> Self {
        let (dialog, _) = modal::new(parent, title, 400, None);
        dialog.set_resizable(false);
        let content = padded();
        let group = adw::PreferencesGroup::new();
        let entry = adw::EntryRow::new();
        entry.set_title(l10n::labels_name());
        entry.set_widget_name("labels-name");
        group.add(&entry);
        content.append(&group);
        let problem = gtk::Label::new(None);
        problem.set_xalign(0.0);
        problem.set_wrap(true);
        problem.add_css_class("error");
        problem.set_visible(false);
        content.append(&problem);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.set_halign(gtk::Align::End);
        let cancel = gtk::Button::with_label(l10n::action_cancel());
        let closing = dialog.clone();
        cancel.connect_clicked(move |_| closing.close());
        actions.append(&cancel);
        let confirm = gtk::Button::with_label(confirm);
        confirm.add_css_class("suggested-action");
        actions.append(&confirm);
        dialog.set_child(Some(&content));
        Self {
            dialog,
            content,
            entry,
            problem,
            actions,
            confirm,
        }
    }

    /// Checks the name as it is typed, holds the confirm button until it is valid, and sends it
    /// once it is confirmed. `check` answers `None` while it cannot tell: the button is held and
    /// nothing is said.
    fn run(
        self,
        initial: &str,
        check: impl Fn(&str) -> Option<LabelNameCheck> + 'static,
        submit: impl Fn(String) + 'static,
    ) {
        let Self {
            dialog,
            content,
            entry,
            problem,
            actions,
            confirm,
        } = self;
        // The buttons go last, below anything the caller added to the form.
        content.append(&actions);
        let check = Rc::new(check);
        let show = {
            let (confirm, problem, check) = (confirm.clone(), problem, Rc::clone(&check));
            move |name: &str| {
                let answer = check(name);
                confirm.set_sensitive(answer == Some(LabelNameCheck::Valid));
                let said = match answer {
                    Some(LabelNameCheck::Valid) | None => None,
                    Some(LabelNameCheck::Refused { problem }) => {
                        Some(label_words::name_problem(problem))
                    }
                };
                // Blank is the state of an empty form, not a reproach.
                let empty = name.is_empty();
                problem.set_text(said.as_deref().unwrap_or_default());
                problem.set_visible(said.is_some() && !empty);
            }
        };
        entry.set_text(initial);
        show(initial);
        let on_change = show.clone();
        entry.connect_changed(move |entry| on_change(&entry.text()));
        let submit = Rc::new(move |entry: &adw::EntryRow, dialog: &gtk::Window| {
            let name = entry.text().to_string();
            if check(&name) == Some(LabelNameCheck::Valid) {
                submit(name);
                dialog.close();
            }
        });
        {
            let (entry, dialog, submit) = (entry.clone(), dialog.clone(), Rc::clone(&submit));
            confirm.connect_clicked(move |_| submit(&entry, &dialog));
        }
        let closing = dialog.clone();
        entry.connect_entry_activated(move |entry| submit(entry, &closing));
        dialog.present();
        entry.grab_focus();
    }
}

/// The colours a picker offers, and none, as a row of round swatches of which one is chosen.
/// `picked` is told the colour the person chose, or `None` for none, and never the one it was
/// drawn with.
fn swatches(
    colours: &[LabelPaletteColour],
    current: Option<&str>,
    picked: impl Fn(Option<String>) + 'static,
) -> gtk::FlowBox {
    let flow = gtk::FlowBox::new();
    flow.set_selection_mode(gtk::SelectionMode::None);
    flow.set_max_children_per_line(6);
    flow.set_column_spacing(6);
    flow.set_row_spacing(6);
    let picked = Rc::new(picked);
    let first: Rc<RefCell<Option<gtk::ToggleButton>>> = Rc::default();
    let add =
        |content: &gtk::Widget, name: &str, colour: Option<String>, on: bool, tooltip: bool| {
            let button = gtk::ToggleButton::new();
            button.set_child(Some(content));
            button.add_css_class("circular");
            button.update_property(&[AccessibleProperty::Label(name)]);
            if tooltip {
                button.set_tooltip_text(Some(name));
            }
            let anchor = first.borrow().clone();
            match anchor {
                Some(anchor) => button.set_group(Some(&anchor)),
                None => *first.borrow_mut() = Some(button.clone()),
            }
            button.set_active(on);
            let picked = Rc::clone(&picked);
            button.connect_toggled(move |button| {
                if button.is_active() {
                    picked(colour.clone());
                }
            });
            flow.append(&button);
        };
    let none = gtk::Image::from_icon_name(crate::ui::icons::CLOSE);
    add(
        none.upcast_ref(),
        l10n::labels_colour_none(),
        None,
        current.is_none(),
        true,
    );
    let count = i64::try_from(colours.len()).unwrap_or(i64::MAX);
    for (at, colour) in colours.iter().enumerate() {
        let chosen = current.is_some_and(|current| current.eq_ignore_ascii_case(&colour.colour));
        let dot = label_chip::dot(&colour.light, &colour.dark);
        add(
            dot.upcast_ref(),
            &l10n::labels_colour_number(&(at + 1).to_string(), count),
            Some(colour.colour.clone()),
            chosen,
            false,
        );
    }
    flow
}
