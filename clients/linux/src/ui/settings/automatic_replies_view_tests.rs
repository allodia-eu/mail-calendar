//! The page as the window draws it, over a host of the test's own: what follows the core in place,
//! where the focus and the caret go when the form is drawn again, the held look while work runs,
//! each outcome said once, and showing the category opening the page. Called from
//! [`super::all`].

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
use crate::ui::controls::QuietHold;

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

    fn say(&self, _body: &gtk::Widget, said: &str, transient: bool) {
        self.said.borrow_mut().push((said.to_owned(), transient));
    }
}

pub(super) fn all() {
    a_read_of_the_same_form_follows_in_place_through_the_page();
    the_focus_and_the_caret_come_back_when_the_form_is_drawn_again();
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
    let message = widget::<gtk::TextView>(&view, "automatic-replies-message");
    signal(&fake, &view, |record| {
        let form = record.form.as_mut().expect("form");
        form.message.text = "Back on the 5th.".to_owned();
        form.save = FREE;
        form.discard = Some(FREE);
    });
    assert_eq!(
        widget::<gtk::TextView>(&view, "automatic-replies-message"),
        message,
        "the field is never rewritten under the caret"
    );
    let buffer = message.buffer();
    assert_eq!(
        buffer.text(&buffer.start_iter(), &buffer.end_iter(), false),
        "Back on the 5th."
    );
    assert!(widget::<gtk::Button>(&view, "automatic-replies-save").is_sensitive());
    assert!(
        fake.sent.borrow().is_empty(),
        "the record put back is not sent"
    );
    window.close();
}

fn the_focus_and_the_caret_come_back_when_the_form_is_drawn_again() {
    let (fake, window, view) = shown(page(AutomaticRepliesState::Read));
    let message = widget::<gtk::TextView>(&view, "automatic-replies-message");
    message.grab_focus();
    let buffer = message.buffer();
    buffer.select_range(&buffer.iter_at_offset(7), &buffer.iter_at_offset(3));
    // A read moves the switch while the person types: the fields are drawn again whole.
    signal(&fake, &view, |record| {
        record.form.as_mut().expect("form").enabled = true;
    });
    let drawn = widget::<gtk::TextView>(&view, "automatic-replies-message");
    assert_ne!(drawn, message, "drawn again");
    assert_eq!(
        GtkWindowExt::focus(&window).as_ref(),
        Some(drawn.upcast_ref::<gtk::Widget>()),
        "the focus is back in the field"
    );
    let buffer = drawn.buffer();
    let at = |mark: &gtk::TextMark| buffer.iter_at_mark(mark).offset();
    assert_eq!(
        (at(&buffer.get_insert()), at(&buffer.selection_bound())),
        (7, 3),
        "and the caret and the selection where they were"
    );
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
        record.form.as_mut().expect("form").message.text = "More".to_owned();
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
