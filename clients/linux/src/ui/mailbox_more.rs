//! Asks the core for the next page of rows as the list's scroller nears its end.
//!
//! The core hands the host at most one page of rows and the `total` the view holds, and expects
//! `Intent::ShowMore` as the user scrolls toward the end (`MailboxListSnapshot::total`). Without
//! this a folder of 430 conversations stops at its newest hundred, and the footer that offers
//! older mail from the server, which waits for the last local row, never appears.

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::MailboxListSnapshot;

use super::AppInput;

/// How many pages of rows below the viewport still count as "near the end".
const PAGES_AHEAD: f64 = 1.0;

/// What the list held when a step was last asked for.
#[derive(Clone, PartialEq, Eq)]
struct Asked {
    rows: usize,
    total: u64,
    selected: Option<String>,
}

/// What the list holds now, and whether a step is already out for it.
#[derive(Default)]
struct State {
    held: Option<Asked>,
    asked: Option<Asked>,
}

/// Whether to ask for the next page now.
///
/// `rows` and `total` are the snapshot's; `already_asked` says a step was sent for exactly this
/// content and no snapshot has changed it since. `value`, `page` and `upper` are the vertical
/// adjustment's. A list that does not fill its viewport has `upper <= page`, so nothing to scroll
/// is as good as being at the end.
fn should_ask_for_more(
    rows: usize,
    total: u64,
    already_asked: bool,
    value: f64,
    page: f64,
    upper: f64,
) -> bool {
    if already_asked || rows == 0 || rows as u64 >= total || page <= 0.0 {
        return false;
    }
    upper - (value + page) <= page * PAGES_AHEAD
}

/// Watches one scroller and dispatches [`AppInput::ShowMore`] for it.
pub(super) struct MoreRows {
    state: Rc<RefCell<State>>,
    check: Rc<dyn Fn()>,
}

impl MoreRows {
    pub(super) fn new(scroll: &gtk::ScrolledWindow, sender: &relm4::Sender<AppInput>) -> Self {
        let state = Rc::new(RefCell::new(State::default()));
        let adjustment = scroll.vadjustment();
        let check: Rc<dyn Fn()> = {
            let (state, adjustment, sender) = (state.clone(), adjustment.clone(), sender.clone());
            Rc::new(move || {
                let mut state = state.borrow_mut();
                let Some(held) = state.held.clone() else {
                    return;
                };
                let (value, page, upper) = (
                    adjustment.value(),
                    adjustment.page_size(),
                    adjustment.upper(),
                );
                let asked = state.asked.as_ref() == Some(&held);
                if should_ask_for_more(held.rows, held.total, asked, value, page, upper) {
                    state.asked = Some(held);
                    sender.emit(AppInput::ShowMore);
                }
            })
        };
        // The value moves as the user scrolls; the bounds change as rows arrive or the pane is
        // resized, which is also how a list too short to scroll is noticed.
        let on_value = check.clone();
        adjustment.connect_value_changed(move |_| on_value());
        let on_bounds = check.clone();
        adjustment.connect_changed(move |_| on_bounds());
        Self { state, check }
    }

    /// Takes the snapshot's counts, then asks if the scroller is already near the end.
    pub(super) fn render(&self, snapshot: &MailboxListSnapshot) {
        self.state.borrow_mut().held = Some(Asked {
            rows: snapshot.rows.len(),
            total: snapshot.total,
            selected: snapshot.selected.clone(),
        });
        (self.check)();
    }
}

#[cfg(test)]
mod tests {
    use super::should_ask_for_more;

    // A 400px viewport over 3000px of rows.
    fn ask(rows: usize, total: u64, asked: bool, value: f64) -> bool {
        should_ask_for_more(rows, total, asked, value, 400.0, 3000.0)
    }

    #[test]
    fn it_asks_within_a_page_of_the_end() {
        assert!(ask(100, 430, false, 2200.0));
        assert!(ask(100, 430, false, 2600.0));
    }

    #[test]
    fn it_waits_while_more_than_a_page_is_still_below() {
        assert!(!ask(100, 430, false, 0.0));
        assert!(!ask(100, 430, false, 2100.0));
    }

    #[test]
    fn it_does_not_ask_when_the_list_holds_everything() {
        assert!(!ask(430, 430, false, 2600.0));
        assert!(!ask(0, 0, false, 0.0));
    }

    #[test]
    fn it_does_not_ask_twice_for_the_same_rows() {
        assert!(!ask(100, 430, true, 2600.0));
    }

    #[test]
    fn a_list_that_does_not_fill_its_viewport_asks_without_scrolling() {
        assert!(should_ask_for_more(5, 430, false, 0.0, 400.0, 400.0));
    }

    #[test]
    fn an_unallocated_scroller_asks_nothing() {
        assert!(!should_ask_for_more(100, 430, false, 0.0, 0.0, 0.0));
    }
}

/// The scroller's wiring, which needs a display: run from the crate's one GTK test.
#[cfg(test)]
pub(super) mod widget_tests {
    use adw::prelude::*;

    use super::MoreRows;
    use crate::ui::{AppInput, mailbox_empty::tests::listing};

    /// How many `ShowMore` the sender has queued, counted up to a marker sent after them.
    fn steps(receiver: &relm4::Receiver<AppInput>, sender: &relm4::Sender<AppInput>) -> usize {
        sender.emit(AppInput::RefreshRequested);
        let mut steps = 0;
        while let Some(input) = receiver.recv_sync() {
            match input {
                AppInput::ShowMore => steps += 1,
                AppInput::RefreshRequested => break,
                _ => {}
            }
        }
        steps
    }

    pub(in crate::ui) fn nearing_the_end_asks_once_until_the_rows_change() {
        let scroll = gtk::ScrolledWindow::new();
        let (sender, receiver) = relm4::channel::<AppInput>();
        let more = MoreRows::new(&scroll, &sender);
        let adjustment = scroll.vadjustment();
        let place = |value: f64| adjustment.configure(value, 0.0, 3000.0, 20.0, 300.0, 400.0);

        place(0.0);
        more.render(&listing(100, 430));
        assert_eq!(steps(&receiver, &sender), 0, "the end is far off");

        place(2500.0);
        assert_eq!(steps(&receiver, &sender), 1, "scrolling to the end asks");
        place(2550.0);
        more.render(&listing(100, 430));
        assert_eq!(steps(&receiver, &sender), 0, "one step is out already");

        more.render(&listing(200, 430));
        assert_eq!(
            steps(&receiver, &sender),
            1,
            "grown rows still near the end"
        );

        place(0.0);
        more.render(&listing(430, 430));
        place(2600.0);
        assert_eq!(steps(&receiver, &sender), 0, "everything is shown");
    }
}
