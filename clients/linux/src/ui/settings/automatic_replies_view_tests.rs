//! The page as the window draws it, over a host of the test's own: what follows the core in place,
//! where the focus and the caret go when the form is drawn again, the message's editor staying in
//! its place, the held look while work runs, each outcome said once, and showing the category
//! opening the page. Called from [`super::all`].

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use adw::prelude::*;
use mailcal_bindings::{
    AutomaticRepliesChangeKind, AutomaticRepliesIntent, AutomaticRepliesOutcome,
    AutomaticRepliesPage, AutomaticRepliesState, AutomaticReplyResult, BrowserSignIn,
};

use super::{super::host::Host, FREE, HELD, RUNNING, page};
use crate::ui::{
    controls::QuietHold,
    webview::{DocumentKind, SecureWebView},
};

/// A host that holds the page the test sets and notes what the page asked.
#[derive(Default)]
struct Fake {
    page: RefCell<Option<AutomaticRepliesPage>>,
    sent: RefCell<Vec<AutomaticRepliesIntent>>,
    opened: Cell<u32>,
    said: RefCell<Vec<(String, bool)>>,
}

impl Host for Fake {
    fn page(&self) -> AutomaticRepliesPage {
        self.page.borrow().clone().expect("a page")
    }

    fn opened(&self) {
        self.opened.set(self.opened.get() + 1);
    }

    fn send(&self, intent: AutomaticRepliesIntent) {
        self.sent.borrow_mut().push(intent);
    }

    fn browser(&self) -> Option<BrowserSignIn> {
        None
    }

    fn use_24_hour(&self) -> bool {
        true
    }

    fn sign_in(&self, _account: String) {}

    fn waiting(&self) -> Option<adw::ActionRow> {
        None
    }

    fn editor(&self) -> SecureWebView {
        let (sender, _receiver) = relm4::channel::<crate::ui::AppInput>();
        SecureWebView::new(DocumentKind::Composer, sender)
    }

    /// Left empty: the bundle's half is its own suite's, and an editor that never parsed is one
    /// this page must still draw around.
    fn load_editor(&self, _web: &SecureWebView) {}

    fn say(&self, _body: &gtk::Widget, said: &str, transient: bool) {
        self.said.borrow_mut().push((said.to_owned(), transient));
    }
}

pub(super) fn all() {
    a_read_of_the_same_form_follows_in_place_through_the_page();
    the_focus_and_the_caret_come_back_when_the_form_is_drawn_again();
    the_message_editor_stays_in_place_and_is_held_with_the_message();
    quick_work_draws_held_only_what_it_held();
    each_outcome_is_said_once();
    showing_the_category_opens_the_page_once_each_time();
}

fn settle() {
    while gtk::glib::MainContext::default().iteration(false) {}
}

/// The page over a fake host holding `record`, in a window on screen.
fn shown(record: AutomaticRepliesPage) -> (Rc<Fake>, gtk::Window, Rc<super::super::View>) {
    let fake = Rc::new(Fake::default());
    fake.page.replace(Some(record));
    let window = gtk::Window::new();
    let (content, view) = super::super::build(fake.clone(), &window, Rc::default());
    window.set_child(Some(&content));
    window.present();
    settle();
    (fake, window, view)
}

/// Sets the page the host answers with, and follows it as a signal would.
fn signal(
    fake: &Fake,
    view: &Rc<super::super::View>,
    change: impl FnOnce(&mut AutomaticRepliesPage),
) {
    let mut record = fake.page();
    change(&mut record);
    fake.page.replace(Some(record));
    view.follow();
}

fn widget<T: IsA<gtk::Widget>>(view: &super::super::View, name: &str) -> T {
    super::super::named(view.body.upcast_ref(), name)
        .and_then(|widget| widget.downcast().ok())
        .unwrap_or_else(|| panic!("{name}"))
}

fn a_read_of_the_same_form_follows_in_place_through_the_page() {
    let (fake, window, view) = shown(page(AutomaticRepliesState::Read));
    let subject = widget::<adw::EntryRow>(&view, "automatic-replies-subject");
    signal(&fake, &view, |record| {
        let form = record.form.as_mut().expect("form");
        if let Some(field) = form.subject.as_mut() {
            field.text = "Away until the 5th".to_owned();
        }
        form.save = FREE;
        form.discard = Some(FREE);
    });
    assert_eq!(
        widget::<adw::EntryRow>(&view, "automatic-replies-subject"),
        subject,
        "the field is never rewritten under the caret"
    );
    assert_eq!(subject.text(), "Away until the 5th");
    assert!(widget::<gtk::Button>(&view, "automatic-replies-save").is_sensitive());
    assert!(
        fake.sent.borrow().is_empty(),
        "the record put back is not sent"
    );
    window.close();
}

fn the_focus_and_the_caret_come_back_when_the_form_is_drawn_again() {
    let (fake, window, view) = shown(page(AutomaticRepliesState::Read));
    let subject = widget::<adw::EntryRow>(&view, "automatic-replies-subject");
    subject.grab_focus_without_selecting();
    subject.select_region(3, 1);
    let caret = (subject.position(), subject.selection_bounds());
    assert_eq!(caret.1, Some((1, 3)), "a selection to keep");
    // A read moves the switch while the person types: the fields are drawn again whole.
    signal(&fake, &view, |record| {
        record.form.as_mut().expect("form").enabled = true;
    });
    let drawn = widget::<adw::EntryRow>(&view, "automatic-replies-subject");
    assert_ne!(drawn, subject, "drawn again");
    assert!(
        GtkWindowExt::focus(&window).is_some_and(|focus| focus.is_ancestor(&drawn)),
        "the focus is back in the field"
    );
    assert_eq!(
        (drawn.position(), drawn.selection_bounds()),
        caret,
        "and the caret and the selection where they were"
    );
    window.close();
}

fn the_message_editor_stays_in_place_and_is_held_with_the_message() {
    let (fake, window, view) = shown(page(AutomaticRepliesState::Read));
    let editor = widget::<gtk::Frame>(&view, "automatic-replies-message");
    assert!(editor.is_sensitive() && editor.is_drawable());
    signal(&fake, &view, |record| {
        let form = record.form.as_mut().expect("form");
        form.enabled = true;
        form.message.control = HELD;
    });
    assert_eq!(
        widget::<gtk::Frame>(&view, "automatic-replies-message"),
        editor,
        "a form drawn again whole leaves the editor where it is"
    );
    assert!(!editor.is_sensitive(), "held with the message");
    signal(&fake, &view, |record| {
        record.state = AutomaticRepliesState::Loading;
        record.form = None;
    });
    assert!(!editor.is_drawable(), "no form, no message");
    signal(&fake, &view, |record| {
        record.state = AutomaticRepliesState::Read;
        record.form = page(AutomaticRepliesState::Read).form;
    });
    assert_eq!(
        widget::<gtk::Frame>(&view, "automatic-replies-message"),
        editor,
        "and the next form takes the same editor"
    );
    assert!(editor.is_sensitive() && editor.is_drawable());

    // A re-read that fails is said above the form, which stays as it is with its editor.
    let said = |view: &super::super::View| {
        crate::ui::mailbox::tests::rendered_labels(view.body.upcast_ref())
            .iter()
            .any(|label| label == crate::l10n::automatic_replies_read_again_failed())
    };
    signal(&fake, &view, |record| {
        record.read_failed = Some(mailcal_bindings::AutomaticRepliesFailure::Unreachable);
    });
    assert!(said(&view));
    assert_eq!(
        widget::<gtk::Frame>(&view, "automatic-replies-message"),
        editor
    );
    signal(&fake, &view, |record| record.read_failed = None);
    assert!(!said(&view), "gone once a read succeeds");

    // Save while the editor has not parsed: nothing written to read, so Save goes at once.
    signal(&fake, &view, |record| {
        let form = record.form.as_mut().expect("form");
        form.enabled = false;
        form.save = FREE;
    });
    widget::<gtk::Button>(&view, "automatic-replies-save").emit_clicked();
    assert_eq!(*fake.sent.borrow(), [AutomaticRepliesIntent::Save]);
    window.close();
}

fn quiet(view: &super::super::View, name: &str) -> bool {
    widget::<gtk::Widget>(view, name).has_css_class(QuietHold::class())
}

fn quick_work_draws_held_only_what_it_held() {
    let mut changed = page(AutomaticRepliesState::Read);
    changed.picker = HELD;
    let form = changed.form.as_mut().expect("form");
    form.save = FREE;
    form.discard = Some(FREE);
    let (fake, window, view) = shown(changed);
    // A read starts: it holds Save and Discard, and the picker was held before it.
    signal(&fake, &view, |record| {
        record.refresh = RUNNING;
        let form = record.form.as_mut().expect("form");
        form.save = HELD;
        form.discard = Some(HELD);
    });
    assert!(quiet(&view, "automatic-replies-save") && quiet(&view, "automatic-replies-discard"));
    assert!(
        !quiet(&view, "automatic-replies-account"),
        "held before the read"
    );
    window.close();

    // Drawn first while a read runs: nothing was free before it, so nothing looks free.
    let mut reading = page(AutomaticRepliesState::Read);
    reading.refresh = RUNNING;
    let (_, window, view) = shown(reading);
    assert!(!quiet(&view, "automatic-replies-save") && !quiet(&view, "automatic-replies-refresh"));
    window.close();
}

fn outcome(serial: u64) -> AutomaticRepliesOutcome {
    AutomaticRepliesOutcome {
        serial,
        account_id: "ada".to_owned(),
        change: AutomaticRepliesChangeKind::Save,
        result: AutomaticReplyResult::Saved { rules: None },
        transient: true,
    }
}

fn each_outcome_is_said_once() {
    let (fake, window, view) = shown(page(AutomaticRepliesState::Read));
    signal(&fake, &view, |record| record.outcome = Some(outcome(2)));
    signal(&fake, &view, |record| {
        if let Some(field) = record.form.as_mut().expect("form").subject.as_mut() {
            field.text = "More".to_owned();
        }
    });
    view.follow();
    assert_eq!(
        *fake.said.borrow(),
        [(
            crate::l10n::automatic_replies_outcome_saved().to_owned(),
            true
        )],
        "said once, as a toast, however often the page follows"
    );
    signal(&fake, &view, |record| record.outcome = Some(outcome(3)));
    assert_eq!(fake.said.borrow().len(), 2, "the next one is said too");
    window.close();
}

fn showing_the_category_opens_the_page_once_each_time() {
    let fake = Rc::new(Fake::default());
    fake.page.replace(Some(page(AutomaticRepliesState::Read)));
    let window = gtk::Window::new();
    let (content, _view) = super::super::build(fake.clone(), &window, Rc::default());
    let stack = gtk::Stack::new();
    stack.add_named(&gtk::Box::new(gtk::Orientation::Vertical, 0), Some("rules"));
    stack.add_named(&content, Some(super::super::CATEGORY));
    stack.set_visible_child_name(super::super::CATEGORY);
    window.set_child(Some(&stack));
    window.present();
    settle();
    assert_eq!(fake.opened.get(), 1, "shown, so every reply is read again");
    stack.set_visible_child_name(super::super::CATEGORY);
    assert_eq!(fake.opened.get(), 1, "not again while it stays shown");
    stack.set_visible_child_name("rules");
    stack.set_visible_child_name(super::super::CATEGORY);
    assert_eq!(fake.opened.get(), 2, "and again each time it is shown");
    window.close();
}
