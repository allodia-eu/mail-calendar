//! The rule editor, drawn from the core's `rule_editor` in place of the Settings window's detail
//! (`docs/mail-rules.md` rules 12 to 19). Each edit is sent as a `RuleEditorChange` the moment it
//! is made, and the record read back is drawn: in place while only what was typed, the refusals,
//! the problems and the controls moved, so a field is never rewritten under the caret, and drawn
//! again whole, keeping the focus, when a row or a kind changed. Save and Cancel are the core's
//! controls; the editor closes when the core says it has.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use adw::prelude::*;
use gtk::glib;
use mailcal_bindings::{ControlState, RuleEditor, RuleEditorChange, RuleSaveQuestion, RulesIntent};

use super::{focus, redraw, words};
use crate::{l10n, ui::controls};

#[path = "rule_editor_rows.rs"]
mod rows;

/// The navigation child the editor is drawn in.
const EDITOR: &str = "rule-editor";

/// The open editor, which follows every read of the core's until the core closes it.
pub(super) struct Editor {
    send: Rc<dyn Fn(RulesIntent)>,
    window: gtk::Window,
    navigation: glib::WeakRef<gtk::Stack>,
    title: adw::WindowTitle,
    cancel_slot: gtk::Box,
    save_slot: gtk::Box,
    /// The form, drawn again whole when the record's shape moves.
    body: gtk::Box,
    /// What the last save came to, and that the rules could not be read again: notices about the
    /// whole editor, under its bar, so they stay in view while the form scrolls.
    outcome: adw::Banner,
    read_failure: adw::Banner,
    /// Save held the focus and is owed it back once its save has ended; Cancel holds it meanwhile.
    save_owed: Cell<bool>,
    drawn: RefCell<Option<RuleEditor>>,
    /// Save and Cancel as drawn, so they are drawn again only when they move.
    drawn_controls: Cell<Option<(ControlState, ControlState, Option<RuleSaveQuestion>)>>,
    fields: RefCell<Option<rows::Fields>>,
    /// Set while the editor puts text in a field itself, which is not an edit to send.
    quiet: Rc<Cell<bool>>,
    /// The newest outcome said to assistive technology.
    said: Cell<u64>,
    waiting_on: RefCell<Option<glib::WeakRef<gtk::Popover>>>,
    /// Reads the core's record again and follows it, once a list open over the form has closed.
    refollow: Box<dyn Fn()>,
    /// The editor's header bar, the window's title bar while it is shown.
    bar: super::super::edit_bar::EditBar,
}

/// Opens the editor in `window`'s `navigation`, in place of the Settings window's detail, on the
/// core's `record`.
pub(super) fn open(
    navigation: &gtk::Stack,
    window: &gtk::Window,
    record: RuleEditor,
    send: Rc<dyn Fn(RulesIntent)>,
    refollow: impl Fn() + 'static,
) -> Rc<Editor> {
    if let Some(previous) = navigation.child_by_name(EDITOR) {
        navigation.remove(&previous);
    }
    let view = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    let title = adw::WindowTitle::new(title(&record), "");
    header.set_title_widget(Some(&title));
    let cancel_slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    header.pack_start(&cancel_slot);
    let save_slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    header.pack_end(&save_slot);
    let body = super::super::dialog_box();
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&body));
    let bar = super::super::edit_bar::EditBar::take(window, &header, &view);
    let [outcome, read_failure] = [(); 2].map(|()| {
        let banner = adw::Banner::new("");
        banner.set_use_markup(false);
        view.add_top_bar(&banner);
        banner
    });
    view.set_content(Some(&scroll));
    navigation.add_named(&view, Some(EDITOR));
    navigation.set_visible_child_name(EDITOR);
    let editor = Rc::new(Editor {
        send,
        window: window.clone(),
        navigation: navigation.downgrade(),
        title,
        cancel_slot,
        save_slot,
        body,
        outcome,
        read_failure,
        save_owed: Cell::new(false),
        drawn: RefCell::new(None),
        drawn_controls: Cell::new(None),
        fields: RefCell::new(None),
        quiet: Rc::default(),
        said: Cell::new(record.outcome.as_ref().map_or(0, |outcome| outcome.serial)),
        waiting_on: RefCell::new(None),
        refollow: Box::new(refollow),
        bar,
    });
    editor.follow(record);
    // Once the stack shows the editor: the caret goes to the first field it offers.
    let opened = Rc::downgrade(&editor);
    glib::idle_add_local_once(move || {
        if let Some(editor) = opened.upgrade() {
            editor.focus_first_field();
        }
    });
    editor
}

fn title(record: &RuleEditor) -> &'static str {
    if record.is_new {
        l10n::rules_editor_new_title()
    } else {
        l10n::rules_editor_edit_title()
    }
}

impl Editor {
    /// Brings the editor to a read of the core's record.
    pub(super) fn follow(self: &Rc<Self>, record: RuleEditor) {
        self.draw_controls(record.save, record.cancel, record.save_asks);
        if let Some(outcome) = record
            .outcome
            .as_ref()
            .filter(|outcome| outcome.serial > self.said.get())
        {
            self.said.set(outcome.serial);
            self.body.announce(
                &words::outcome(outcome).join("\n"),
                gtk::AccessibleAnnouncementPriority::Medium,
            );
        }
        self.notices(&record);
        let same_shape = self
            .drawn
            .borrow()
            .as_ref()
            .is_some_and(|drawn| shape(drawn) == shape(&record));
        if same_shape {
            if let Some(fields) = self.fields.borrow().as_ref() {
                fields.update(&record, &self.quiet);
            }
            self.drawn.replace(Some(record));
            return;
        }
        if let Some(open) = redraw::open_popover(self.body.upcast_ref()) {
            self.wait_for(&open);
            return;
        }
        self.draw(record);
    }

    /// Draws the form again whole, with the focus back on the control that held it.
    fn draw(self: &Rc<Self>, record: RuleEditor) {
        let focused = focus::key(&self.window, self.body.upcast_ref());
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        self.title.set_title(title(&record));
        let change = sender(self.send.clone());
        let fields = rows::draw(&self.body, &record, &change, &self.quiet);
        focus::restore(self.body.upcast_ref(), focused.as_deref());
        self.fields.replace(Some(fields));
        self.drawn.replace(Some(record));
    }

    /// Follows again once `open` closes.
    fn wait_for(self: &Rc<Self>, open: &gtk::Popover) {
        let mut waiting = self.waiting_on.borrow_mut();
        if waiting.as_ref().and_then(glib::WeakRef::upgrade).as_ref() == Some(open) {
            return;
        }
        let editor = Rc::downgrade(self);
        open.connect_closed(move |_| {
            let editor = editor.clone();
            glib::idle_add_local_once(move || {
                if let Some(editor) = editor.upgrade() {
                    (editor.refollow)();
                }
            });
        });
        *waiting = Some(open.downgrade());
    }

    /// Says what the last save came to and whether the rules could be read again, in the banners
    /// under the bar.
    fn notices(&self, record: &RuleEditor) {
        let outcome = record.outcome.as_ref().map(words::outcome);
        self.outcome
            .set_title(&outcome.as_deref().unwrap_or_default().join(" "));
        self.outcome.set_revealed(outcome.is_some());
        let failed = record
            .read_failure
            .map(|failure| [l10n::rules_editor_read_failed(), words::failure(failure)].join(" "));
        self.read_failure
            .set_title(failed.as_deref().unwrap_or_default());
        self.read_failure.set_revealed(failed.is_some());
    }

    /// The name field where the record offers one, else the first condition's first value, else
    /// the first field drawn.
    fn focus_first_field(&self) {
        let root = self.body.upcast_ref::<gtk::Widget>();
        let first = ["rule-name", "rule-c-0-value-0", "rule-c-0-header"]
            .into_iter()
            .find_map(|name| focus::named(root, name));
        match first {
            Some(field) => focus::restore(root, Some(&field.widget_name())),
            None => {
                root.child_focus(gtk::DirectionType::TabForward);
            }
        }
    }

    /// Draws Save and Cancel from the core's, when they moved. Save keeps the focus across its
    /// save: Cancel, which is never held, holds it while Save runs, and Save takes it back.
    fn draw_controls(
        &self,
        save: ControlState,
        cancel: ControlState,
        asks: Option<RuleSaveQuestion>,
    ) {
        let drawn = Some((save, cancel, asks));
        if self.drawn_controls.replace(drawn) == drawn {
            return;
        }
        let now = GtkWindowExt::focus(&self.window);
        let within = |slot: &gtk::Box| now.as_ref().is_some_and(|focus| focus.is_ancestor(slot));
        let owed = within(&self.save_slot)
            || (self.save_owed.get() && (now.is_none() || within(&self.cancel_slot)));
        self.save_owed.set(owed);
        for slot in [&self.cancel_slot, &self.save_slot] {
            while let Some(child) = slot.first_child() {
                slot.remove(&child);
            }
        }
        let send = self.send.clone();
        let cancel = controls::button(l10n::rules_cancel(), cancel, false, move || {
            send(RulesIntent::Cancel);
        });
        cancel.set_widget_name("rule-cancel");
        self.cancel_slot.append(&cancel);
        let (send, window) = (self.send.clone(), self.window.clone());
        let save = controls::button(l10n::rules_save(), save, false, move || match asks {
            // A rule that deletes mail for good is saved only once the person has said so.
            Some(RuleSaveQuestion::DeletesMail) => {
                let send = send.clone();
                controls::confirm(
                    &window,
                    l10n::rules_delete_permanently_confirm_title(),
                    l10n::rules_action_delete_warning(),
                    l10n::rules_delete_permanently_confirm(),
                    move |confirmed| {
                        if confirmed {
                            send(RulesIntent::Save { confirmed: true });
                        }
                    },
                );
            }
            None => send(RulesIntent::Save { confirmed: false }),
        });
        save.add_css_class("suggested-action");
        save.set_widget_name("rule-save");
        self.save_slot.append(&save);
        if !owed {
            return;
        }
        if save.is_sensitive() {
            save.grab_focus();
            self.save_owed.set(false);
        } else {
            cancel.grab_focus();
        }
    }

    /// Puts the Settings page back in place of the editor, on the next turn of the loop: the call
    /// may come from inside one of the editor's own handlers.
    pub(super) fn close(&self) {
        self.bar.give_back();
        let navigation = self.navigation.clone();
        glib::idle_add_local_once(move || {
            let Some(navigation) = navigation.upgrade() else {
                return;
            };
            navigation.set_visible_child_name("settings");
            if let Some(editor) = navigation.child_by_name(EDITOR) {
                navigation.remove(&editor);
            }
        });
    }
}

/// What decides whether the form is drawn again whole: the record without what is drawn in place
/// (what was typed, the refusals, the problems, Save, Cancel, the outcome and a failed read).
fn shape(record: &RuleEditor) -> RuleEditor {
    let mut shape = record.clone();
    if let Some(name) = shape.name.as_mut() {
        name.clear();
    }
    shape.name_refusal = None;
    let blank = |value: &mut mailcal_bindings::RuleValue| {
        value.text.clear();
        value.refusal = None;
    };
    for row in shape
        .conditions
        .iter_mut()
        .chain(shape.exceptions.iter_mut().flatten())
    {
        row.header.iter_mut().for_each(blank);
        row.values.iter_mut().for_each(blank);
        // The number a size reads as moves with every key typed; the form never draws it.
        row.size_amount = None;
    }
    for row in &mut shape.actions {
        row.addresses.iter_mut().for_each(blank);
        row.needs_folder = false;
        row.needs_label = false;
    }
    shape.problems.clear();
    shape.no_action = false;
    shape.save = ControlState {
        enabled: false,
        running: false,
    };
    shape.cancel = shape.save;
    shape.outcome = None;
    shape.save_asks = None;
    shape.preview.conditions.clear();
    shape.preview.exceptions.clear();
    shape.preview.actions.clear();
    shape.read_failure = None;
    shape
}

/// Sends each change to the core, as the editor's every field does.
fn sender(send: Rc<dyn Fn(RulesIntent)>) -> rows::Change {
    Rc::new(move |change: RuleEditorChange| send(RulesIntent::Change { change }))
}

#[cfg(test)]
#[path = "rule_editor_tests.rs"]
pub(crate) mod tests;
