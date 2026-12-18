//! The label picker (`docs/labels.md`, rules 24 to 27): a window over the rows Labels… was chosen
//! on, listing every label of their account as on, off or mixed for them, with New label… last.
//! Which labels, and what pressing one does, is the core's (`label_picker`); this draws it.
//!
//! The core's picker reads the store, so it is asked off the UI thread and drawn when it answers
//! (`docs/waiting.md`). A press is sent as one intent and the picker asked again, as the rows
//! show the change at once.

use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    sync::Arc,
};

use adw::prelude::*;
use gtk::{accessible::Property as AccessibleProperty, gio, glib};
use mailcal_bindings::{
    Intent, LabelLook, LabelPicker, LabelState, MailcalApp, MessageLabelsIntent, NewLabel,
    PickerLabel, SelectedRow,
};

use super::{
    AppInput, AppModel, label_chip, label_words, labels_submenu::SubmenuInput, modal,
    reader::ReadingSource,
};
use crate::l10n;

/// What a label on a row, or Labels… on a menu, asks of the model.
pub(crate) enum LabelInput {
    /// A press on a label chip: search for it, within its account.
    Search { account: String, label: String },
    /// Labels… was chosen in a reading pane or window's overflow: over the message it has open.
    OpenForReader {
        source: ReadingSource,
        parent: glib::SendWeakRef<gtk::Window>,
    },
    /// Labels… was chosen on `rows`, from a control in the window `parent`.
    Open {
        rows: Vec<SelectedRow>,
        parent: glib::SendWeakRef<gtk::Window>,
    },
    /// A pick in the Labels submenu of a row menu or the command bar.
    Submenu(SubmenuInput),
}

/// Asks the model to open the picker over `rows`, from the control `anchor`.
pub(crate) fn request(
    anchor: &impl IsA<gtk::Widget>,
    rows: Vec<SelectedRow>,
    sender: &relm4::Sender<AppInput>,
) {
    // The window, read now: the control may sit in a menu that is gone by the next turn.
    let Some(parent) = window_of(anchor) else {
        return;
    };
    sender.emit(AppInput::Label(LabelInput::Open { rows, parent }));
}

fn window_of(anchor: &impl IsA<gtk::Widget>) -> Option<glib::SendWeakRef<gtk::Window>> {
    let window = anchor.root().and_downcast::<gtk::Window>()?;
    Some(window.downgrade().into())
}

/// Asks the model to open the picker over the message `source` has open.
pub(crate) fn request_for_reader(
    anchor: &impl IsA<gtk::Widget>,
    source: &ReadingSource,
    sender: &relm4::Sender<AppInput>,
) {
    let Some(parent) = window_of(anchor) else {
        return;
    };
    sender.emit(AppInput::Label(LabelInput::OpenForReader {
        source: source.clone(),
        parent,
    }));
}

impl AppModel {
    pub(super) fn label_input(&mut self, input: LabelInput) {
        match input {
            LabelInput::OpenForReader { source, parent } => {
                let rows = self.reader_message(&source).map(|opened| {
                    vec![SelectedRow::Message {
                        account: opened.account.clone(),
                        key: opened.key.clone(),
                    }]
                });
                if let Some(rows) = rows {
                    self.label_input(LabelInput::Open { rows, parent });
                }
            }
            LabelInput::Search { account, label } => {
                self.dispatch(Intent::MessageLabels {
                    intent: MessageLabelsIntent::Search { account, label },
                });
            }
            LabelInput::Submenu(input) => self.submenu_input(input),
            LabelInput::Open { rows, parent } => {
                let Some(app) = self.app.clone() else {
                    return;
                };
                if let Some(parent) = parent.upgrade() {
                    Picker::open(&parent, app, rows);
                }
            }
        }
    }
}

/// The intent a press on `label` sends: the label goes on the messages that lack it, or off every
/// one where all carry it.
pub(crate) fn press_intent(rows: &[SelectedRow], label: &PickerLabel) -> MessageLabelsIntent {
    let ids = vec![label.look.id.clone()];
    let (add, remove) = if label.adds_on_press {
        (ids, Vec::new())
    } else {
        (Vec::new(), ids)
    };
    MessageLabelsIntent::Set {
        rows: rows.to_vec(),
        add,
        remove,
    }
}

/// The intent New label… sends for the name the core `checked`: the new label, or the existing
/// label of that name, on `rows`. `None` where the name is refused or the labels are not held.
pub(crate) fn new_label_intent(
    rows: &[SelectedRow],
    checked: Option<NewLabel>,
) -> Option<MessageLabelsIntent> {
    match checked? {
        NewLabel::Create { name } => Some(MessageLabelsIntent::NewOn {
            rows: rows.to_vec(),
            name,
        }),
        NewLabel::Existing { id } => Some(MessageLabelsIntent::Set {
            rows: rows.to_vec(),
            add: vec![id],
            remove: Vec::new(),
        }),
        NewLabel::Refused { .. } => None,
    }
}

struct Picker {
    app: Arc<MailcalApp>,
    rows: Vec<SelectedRow>,
    window: gtk::Window,
    list: gtk::ListBox,
    /// The account the picker is over, once the core has answered.
    account: RefCell<Option<String>>,
    entry: adw::EntryRow,
    problem: gtk::Label,
    /// What the last change came to, from the newest outcome the page holds.
    status: gtk::Label,
    said: Cell<u64>,
    /// The check button of each row drawn, in order.
    checks: RefCell<Vec<gtk::CheckButton>>,
    /// The labels the rows were drawn for, to tell a change of state from a change of labels.
    drawn: RefCell<Vec<LabelLook>>,
    /// Set while a state is written into a check button, which is not a press.
    applying: Cell<bool>,
    /// Counts the asks of the core, so an older answer never draws over a newer one.
    asked: Cell<u64>,
}

impl Picker {
    fn open(parent: &gtk::Window, app: Arc<MailcalApp>, rows: Vec<SelectedRow>) {
        let (window, _) = modal::new(parent, l10n::labels_picker_title(), 360, None);
        window.set_resizable(false);
        let list = gtk::ListBox::new();
        list.add_css_class("boxed-list");
        list.set_selection_mode(gtk::SelectionMode::None);
        list.update_property(&[AccessibleProperty::Label(l10n::labels_picker_title())]);
        let entry = adw::EntryRow::new();
        entry.set_title(l10n::labels_picker_new());
        entry.set_show_apply_button(true);
        entry.set_widget_name("label-picker-new");
        let problem = gtk::Label::new(None);
        problem.set_xalign(0.0);
        problem.set_wrap(true);
        problem.add_css_class("error");
        problem.set_visible(false);
        let status = gtk::Label::new(None);
        status.set_xalign(0.0);
        status.set_wrap(true);
        status.set_visible(false);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
        for margin in [
            gtk::Widget::set_margin_top,
            gtk::Widget::set_margin_bottom,
            gtk::Widget::set_margin_start,
            gtk::Widget::set_margin_end,
        ] {
            margin(content.upcast_ref(), 18);
        }
        content.append(&list);
        let new = gtk::ListBox::new();
        new.add_css_class("boxed-list");
        new.set_selection_mode(gtk::SelectionMode::None);
        new.append(&entry);
        content.append(&new);
        content.append(&problem);
        content.append(&status);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_propagate_natural_height(true);
        scroll.set_max_content_height(520);
        scroll.set_child(Some(&content));
        window.set_child(Some(&scroll));
        let said = app
            .labels_page()
            .outcome
            .map_or(0, |outcome| outcome.serial);
        let picker = Rc::new(Self {
            app,
            rows,
            window: window.clone(),
            list,
            account: RefCell::new(None),
            entry,
            problem,
            status,
            said: Cell::new(said),
            checks: RefCell::new(Vec::new()),
            asked: Cell::new(0),
            drawn: RefCell::new(Vec::new()),
            applying: Cell::new(false),
        });
        // The window holds the picker until it closes; nothing else owns it while the core answers.
        OPEN.with(|open| open.replace(Rc::downgrade(&picker)));
        let held = RefCell::new(Some(Rc::clone(&picker)));
        window.connect_close_request(move |_| {
            held.borrow_mut().take();
            glib::Propagation::Proceed
        });
        picker.wire_new_label();
        picker.show_loading();
        picker.refresh();
        window.present();
    }

    fn show_loading(&self) {
        self.clear();
        let spinner = adw::Spinner::new();
        spinner.set_margin_top(12);
        spinner.set_margin_bottom(12);
        spinner.set_size_request(24, 24);
        self.list.append(&spinner);
    }

    fn clear(&self) {
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
    }

    /// Asks the core for the picker off the UI thread and draws what it answers.
    fn refresh(self: &Rc<Self>) {
        let (app, rows) = (Arc::clone(&self.app), self.rows.clone());
        let picker = Rc::downgrade(self);
        let ask = self.asked.get() + 1;
        self.asked.set(ask);
        glib::MainContext::default().spawn_local(async move {
            let answer = gio::spawn_blocking(move || app.label_picker(rows)).await;
            let Some(picker) = picker.upgrade() else {
                return;
            };
            if picker.asked.get() != ask {
                return;
            }
            match answer {
                Ok(Some(answer)) => picker.draw(&answer),
                // The rows span accounts, or their account keeps no labels: nothing to pick.
                _ => picker.window.close(),
            }
        });
    }

    fn draw(self: &Rc<Self>, picker: &LabelPicker) {
        self.account.replace(Some(picker.account.clone()));
        let looks: Vec<LabelLook> = picker.labels.iter().map(|l| l.look.clone()).collect();
        if *self.drawn.borrow() == looks && !looks.is_empty() {
            // The same labels: the states change in place, so the focused row stays where it is.
            self.applying.set(true);
            for (check, label) in self.checks.borrow().iter().zip(&picker.labels) {
                set_state(check, label.state);
            }
            self.applying.set(false);
            self.show_outcome();
            self.check_entry(&self.entry);
            return;
        }
        self.drawn.replace(looks);
        // The labels differ; the rows are drawn again and the person keeps their place.
        let focused = self.checks.borrow().iter().position(WidgetExt::has_focus);
        self.clear();
        self.checks.borrow_mut().clear();
        for label in &picker.labels {
            self.list.append(&self.label_row(label));
        }
        if let Some(check) = focused.and_then(|at| self.checks.borrow().get(at).cloned()) {
            check.grab_focus();
        }
        self.show_outcome();
        // Labels asked about before they were held are known now.
        self.check_entry(&self.entry);
    }

    fn label_row(self: &Rc<Self>, label: &PickerLabel) -> gtk::ListBoxRow {
        let chip = label_chip::plain(&label.look);
        let check = gtk::CheckButton::new();
        check.set_child(Some(&chip));
        check.set_margin_top(8);
        check.set_margin_bottom(8);
        check.set_margin_start(12);
        check.set_margin_end(12);
        check.update_property(&[AccessibleProperty::Label(&label.look.name)]);
        set_state(&check, label.state);
        let (picker, label) = (Rc::downgrade(self), label.clone());
        check.connect_toggled(move |_| {
            if let Some(picker) = picker.upgrade()
                && !picker.applying.get()
            {
                picker.press(&label);
            }
        });
        self.checks.borrow_mut().push(check.clone());
        let row = gtk::ListBoxRow::new();
        row.set_child(Some(&check));
        row.set_activatable(false);
        row.set_focusable(false);
        row
    }

    fn press(self: &Rc<Self>, label: &PickerLabel) {
        let intent = press_intent(&self.rows, label);
        self.app.dispatch(Intent::MessageLabels { intent });
    }

    /// New label…: the name is checked as it is typed, by the check Settings → Labels makes; an
    /// existing label's name applies that label instead.
    fn wire_new_label(self: &Rc<Self>) {
        let picker = Rc::downgrade(self);
        self.entry.connect_changed(move |entry| {
            if let Some(picker) = picker.upgrade() {
                picker.check_entry(entry);
            }
        });
        let picker = Rc::downgrade(self);
        self.entry.connect_apply(move |entry| {
            if let Some(picker) = picker.upgrade() {
                picker.apply_new(&entry.text());
                entry.set_text("");
            }
        });
    }

    /// Reads what the typed name means and shows it; the answer is missing while the labels are
    /// not held, and asked again when the picker is drawn.
    fn check_entry(&self, entry: &adw::EntryRow) {
        let ok = self.check(&entry.text()).is_some_and(|checked| {
            self.show_problem(&checked);
            !matches!(checked, NewLabel::Refused { .. })
        });
        entry.set_show_apply_button(ok);
    }

    fn check(&self, name: &str) -> Option<NewLabel> {
        let account = self.account.borrow().clone()?;
        if name.is_empty() {
            self.problem.set_visible(false);
            return None;
        }
        self.app.check_new_label(account, name.to_owned())
    }

    fn show_problem(&self, checked: &NewLabel) {
        match checked {
            NewLabel::Refused { problem } => {
                self.problem.set_text(&label_words::name_problem(*problem));
                self.problem.set_visible(true);
            }
            NewLabel::Create { .. } | NewLabel::Existing { .. } => self.problem.set_visible(false),
        }
    }

    fn apply_new(self: &Rc<Self>, name: &str) {
        if let Some(intent) = new_label_intent(&self.rows, self.check(name)) {
            self.app.dispatch(Intent::MessageLabels { intent });
        }
    }

    /// Says what the newest change came to, once, as a line under the list.
    fn show_outcome(&self) {
        let Some(outcome) = self
            .app
            .labels_page()
            .outcome
            .filter(|outcome| outcome.from_picker && outcome.serial > self.said.get())
        else {
            return;
        };
        self.said.set(outcome.serial);
        self.status.set_text(&label_words::outcome(&outcome));
        if label_words::is_failure(&outcome) {
            self.status.add_css_class("error");
        } else {
            self.status.remove_css_class("error");
        }
        self.status.set_visible(true);
    }
}

/// Shows a label's state on its check button: on, off, or mixed as inconsistent.
pub(crate) fn set_state(check: &gtk::CheckButton, state: LabelState) {
    check.set_inconsistent(state == LabelState::Mixed);
    check.set_active(state == LabelState::On);
    let described = if state == LabelState::Mixed {
        AccessibleProperty::Description(l10n::labels_mixed())
    } else {
        AccessibleProperty::Description("")
    };
    check.update_property(&[described]);
}

thread_local! {
    /// The picker on screen, if any: a change the core applies redraws it.
    static OPEN: RefCell<Weak<Picker>> = const { RefCell::new(Weak::new()) };
}

/// The core published a change to labels or to the list: asks it again what the open picker shows,
/// since a press is applied after the intent is dispatched.
pub(super) fn changed() {
    if let Some(picker) = OPEN.with(|open| open.borrow().upgrade()) {
        picker.refresh();
    }
}

#[cfg(test)]
mod tests {
    use mailcal_bindings::{LabelLook, LabelState, MessageLabelsIntent, PickerLabel, SelectedRow};

    use super::press_intent;

    fn label(adds_on_press: bool) -> PickerLabel {
        let swatch = || mailcal_bindings::Swatch {
            background: "#eeeeee".to_owned(),
            text: "#111111".to_owned(),
            border: "#cccccc".to_owned(),
        };
        PickerLabel {
            look: LabelLook {
                id: "category:Work".to_owned(),
                name: "Work".to_owned(),
                coloured: false,
                colour: None,
                light: swatch(),
                dark: swatch(),
            },
            state: if adds_on_press {
                LabelState::Mixed
            } else {
                LabelState::On
            },
            adds_on_press,
        }
    }

    #[test]
    fn a_press_adds_where_the_core_says_it_adds_and_removes_where_it_does_not() {
        let rows = vec![SelectedRow::Thread {
            account: "a".to_owned(),
            thread_id: "t".to_owned(),
        }];
        let ids = vec!["category:Work".to_owned()];
        assert_eq!(
            press_intent(&rows, &label(true)),
            MessageLabelsIntent::Set {
                rows: rows.clone(),
                add: ids.clone(),
                remove: Vec::new(),
            }
        );
        assert_eq!(
            press_intent(&rows, &label(false)),
            MessageLabelsIntent::Set {
                rows,
                add: Vec::new(),
                remove: ids,
            }
        );
    }
}
