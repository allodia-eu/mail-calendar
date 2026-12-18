//! The Labels submenu of a row menu and of the command bar's overflow (`docs/labels.md`, rule 27;
//! `docs/row-actions.md`, rule 11). Both menus are popovers of buttons, so the submenu slides in
//! where the menu's items stood, as a GTK popover menu's submenu does: a row back to the menu,
//! titled Labels, then the core's sections. Which labels, and their states, are the core's
//! (`RowSubmenu`); a pick does what the picker's row does.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use adw::prelude::*;
use gtk::{accessible::Property as AccessibleProperty, glib};
use mailcal_bindings::{
    Intent, LabelsIntent, MailcalApp, MessageLabelsIntent, PickerLabel, RowSubmenu, SelectedRow,
    SubmenuItem,
};

use super::{
    AppInput, AppModel, folder_menu, label_chip,
    label_picker::{self, LabelInput},
    label_words,
    settings::{Category, labels::dialogs},
};
use crate::{l10n, ui::icons};

/// Draws the menu's own items again, in place of the submenu.
pub(crate) type Back = Rc<dyn Fn()>;

/// What a pick in the submenu asks of the model.
pub(crate) enum SubmenuInput {
    /// A label picked: the intent its picker row would send.
    Apply(MessageLabelsIntent),
    /// New label…: ask for a name in the window `parent`, then put the label on `rows`.
    New {
        rows: Vec<SelectedRow>,
        parent: glib::SendWeakRef<gtk::Window>,
    },
    /// Manage labels…: Settings → Labels, on `account`.
    Manage { account: String },
}

/// The item that opens a submenu: its `word` (Labels, with no ellipsis) and an arrow saying it
/// leads on.
pub(crate) fn opener(word: &str) -> gtk::Button {
    let button = folder_menu::menu_item(word);
    if let Some(content) = button.child().and_downcast::<gtk::Box>() {
        content.append(&gtk::Image::from_icon_name(icons::NEXT));
    }
    button.update_property(&[
        AccessibleProperty::Label(word),
        AccessibleProperty::HasPopup(true),
    ]);
    button
}

/// Draws `submenu` over `rows` into `menu`, in place of what it held; the first row goes `back`.
pub(crate) fn draw(
    menu: &gtk::Box,
    submenu: &RowSubmenu,
    rows: &[SelectedRow],
    back: Back,
    sender: &relm4::Sender<AppInput>,
) {
    while let Some(child) = menu.first_child() {
        menu.remove(&child);
    }
    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    heading.append(&gtk::Image::from_icon_name(icons::PREVIOUS));
    heading.append(&gtk::Label::new(Some(l10n::action_labels_menu())));
    let up = gtk::Button::new();
    up.set_child(Some(&heading));
    up.add_css_class("flat");
    up.update_property(&[AccessibleProperty::Label(l10n::action_labels_menu())]);
    up.connect_clicked(move |_| back());
    menu.append(&up);
    for section in &submenu.sections {
        menu.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        for item in &section.items {
            menu.append(&item_widget(item, rows, sender));
        }
    }
    up.grab_focus();
}

fn item_widget(
    item: &SubmenuItem,
    rows: &[SelectedRow],
    sender: &relm4::Sender<AppInput>,
) -> gtk::Widget {
    let (rows, input) = (rows.to_vec(), sender.clone());
    match item {
        SubmenuItem::Label { label } => label_check(label, &rows, input).upcast(),
        SubmenuItem::NewLabel => text_button(l10n::labels_picker_new(), move |button| {
            if let Some(parent) = window_of(button) {
                emit(
                    &input,
                    SubmenuInput::New {
                        rows: rows.clone(),
                        parent,
                    },
                );
            }
        })
        .upcast(),
        SubmenuItem::ManageLabels => text_button(l10n::labels_manage(), move |_| {
            if let Some(account) = rows.first().map(account_of) {
                emit(&input, SubmenuInput::Manage { account });
            }
        })
        .upcast(),
    }
}

/// A label as a check button, on, off or mixed as the core marks it; a press sends what the
/// picker's row sends and closes the menu.
fn label_check(
    label: &PickerLabel,
    rows: &[SelectedRow],
    input: relm4::Sender<AppInput>,
) -> gtk::CheckButton {
    let check = gtk::CheckButton::new();
    check.set_child(Some(&label_chip::plain(&label.look)));
    check.set_margin_top(4);
    check.set_margin_bottom(4);
    check.set_margin_start(8);
    check.set_margin_end(8);
    check.update_property(&[AccessibleProperty::Label(&label.look.name)]);
    label_picker::set_state(&check, label.state);
    let intent = label_picker::press_intent(rows, label);
    check.connect_toggled(move |check| {
        close_menu(check);
        emit(&input, SubmenuInput::Apply(intent.clone()));
    });
    check
}

fn text_button(text: &str, clicked: impl Fn(&gtk::Button) + 'static) -> gtk::Button {
    let button = folder_menu::menu_item(text);
    button.update_property(&[AccessibleProperty::Label(text)]);
    button.connect_clicked(move |button| {
        // The window is read before the menu closes: a closed popover has none.
        clicked(button);
        close_menu(button);
    });
    button
}

fn emit(input: &relm4::Sender<AppInput>, submenu: SubmenuInput) {
    input.emit(AppInput::Label(LabelInput::Submenu(submenu)));
}

fn account_of(row: &SelectedRow) -> String {
    match row {
        SelectedRow::Message { account, .. } | SelectedRow::Thread { account, .. } => {
            account.clone()
        }
    }
}

fn window_of(widget: &impl IsA<gtk::Widget>) -> Option<glib::SendWeakRef<gtk::Window>> {
    let window = widget.root().and_downcast::<gtk::Window>()?;
    Some(window.downgrade().into())
}

fn close_menu(widget: &impl IsA<gtk::Widget>) {
    if let Some(popover) = widget
        .ancestor(gtk::Popover::static_type())
        .and_downcast::<gtk::Popover>()
    {
        popover.popdown();
    }
}

impl AppModel {
    pub(super) fn submenu_input(&mut self, input: SubmenuInput) {
        let Some(app) = self.app.clone() else {
            return;
        };
        match input {
            SubmenuInput::Apply(intent) => app.dispatch(Intent::MessageLabels { intent }),
            SubmenuInput::New { rows, parent } => {
                if let (Some(parent), Some(account)) =
                    (parent.upgrade(), rows.first().map(account_of))
                {
                    ask_new(&parent, &app, account, rows);
                }
            }
            SubmenuInput::Manage { account } => {
                app.dispatch(Intent::Labels {
                    intent: LabelsIntent::SelectAccount { account },
                });
                self.settings.open(Some(Category::Labels));
            }
        }
    }
}

/// New label…: asks for a name, checked as the picker checks it (`docs/labels.md`, rule 26), and
/// puts the label on `rows`. The question closes once the name is sent, so what it came to is said
/// as a toast in `parent` when the core has it.
fn ask_new(parent: &gtk::Window, app: &Arc<MailcalApp>, account: String, rows: Vec<SelectedRow>) {
    let overlay = parent
        .downcast_ref::<adw::ApplicationWindow>()
        .and_then(adw::ApplicationWindow::content)
        .and_downcast::<adw::ToastOverlay>();
    let sending = Arc::clone(app);
    dialogs::new_on(parent, app, account, move |checked| {
        let Some(intent) = label_picker::new_label_intent(&rows, checked) else {
            return;
        };
        let said = sending
            .labels_page()
            .outcome
            .map_or(0, |outcome| outcome.serial);
        WAITING.with(|waiting| {
            waiting.replace(overlay.as_ref().map(|overlay| (said, overlay.downgrade())));
        });
        sending.dispatch(Intent::MessageLabels { intent });
    });
}

thread_local! {
    /// The outcome serial New label… was sent after, and where to say what it came to.
    static WAITING: RefCell<Option<(u64, glib::WeakRef<adw::ToastOverlay>)>> =
        const { RefCell::new(None) };
}

/// The core published a change to labels: says what New label… came to, once.
pub(super) fn changed(app: &MailcalApp) {
    let Some((said, overlay)) = WAITING.with(|waiting| waiting.borrow().clone()) else {
        return;
    };
    let Some(outcome) = app
        .labels_page()
        .outcome
        .filter(|outcome| outcome.from_picker && outcome.serial > said)
    else {
        return;
    };
    WAITING.with(|waiting| waiting.replace(None));
    if let Some(overlay) = overlay.upgrade() {
        overlay.add_toast(
            adw::Toast::builder()
                .title(label_words::outcome(&outcome))
                .use_markup(false)
                .build(),
        );
    }
}

#[cfg(test)]
#[path = "labels_submenu_tests.rs"]
pub(super) mod tests;
