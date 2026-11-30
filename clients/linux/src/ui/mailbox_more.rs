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

/// What the list holds, which is what a step is asked for.
#[derive(Clone, PartialEq, Eq)]
struct Held {
    rows: usize,
    total: u64,
    selected: Option<String>,
}

/// What the list holds now, and whether a step is out for exactly that.
#[derive(Default)]
struct State {
    held: Option<Held>,
    /// A step is outstanding. The next snapshot that differs from what it was asked for clears
    /// it: the answer arrived, or the list is a different one (another folder, a search left, a
    /// regrouping), whose window the core has reset to one page.
    asked: bool,
    /// Counts snapshots, so a wait for the rows to be laid out can tell it was superseded.
    generation: u64,
}

impl State {
    fn observe(&mut self, now: Held) {
        if self.held.as_ref() != Some(&now) {
            self.asked = false;
            self.generation += 1;
        }
        self.held = Some(now);
    }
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

/// How many rows the list has on screen: the progressive renderer puts a first page there and
/// the rest at idle, and the scroller's bounds only describe what is there.
fn rows_on_screen(list: &gtk::ListBox) -> usize {
    std::iter::successors(list.first_child(), gtk::Widget::next_sibling).count()
}

/// Watches one scroller and dispatches [`AppInput::ShowMore`] for it.
///
/// The decision is taken from the adjustment's signals, after the rows of a snapshot have been
/// laid out, never from the snapshot itself: when it lands the bounds are still the old rows'.
pub(super) struct MoreRows {
    state: Rc<RefCell<State>>,
    list: gtk::ListBox,
    scroll: gtk::ScrolledWindow,
    check: Rc<dyn Fn()>,
}

impl MoreRows {
    pub(super) fn new(
        scroll: &gtk::ScrolledWindow,
        list: &gtk::ListBox,
        sender: &relm4::Sender<AppInput>,
    ) -> Self {
        let state = Rc::new(RefCell::new(State::default()));
        let adjustment = scroll.vadjustment();
        let check: Rc<dyn Fn()> = {
            let (state, adjustment, list, sender) = (
                state.clone(),
                adjustment.clone(),
                list.clone(),
                sender.clone(),
            );
            Rc::new(move || {
                let mut state = state.borrow_mut();
                let Some(held) = state.held.clone() else {
                    return;
                };
                if rows_on_screen(&list) < held.rows {
                    return;
                }
                let (value, page, upper) = (
                    adjustment.value(),
                    adjustment.page_size(),
                    adjustment.upper(),
                );
                if should_ask_for_more(held.rows, held.total, state.asked, value, page, upper) {
                    state.asked = true;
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
        Self {
            state,
            list: list.clone(),
            scroll: scroll.clone(),
            check,
        }
    }

    /// Takes the snapshot's counts and clears the step it answers. It decides nothing: the rows
    /// are not drawn yet. Once the renderer has put them all in the list and the frame has laid
    /// them out, the check runs, so a list too short to scroll still fills.
    pub(super) fn render(&self, snapshot: &MailboxListSnapshot) {
        let generation = {
            let mut state = self.state.borrow_mut();
            state.observe(Held {
                rows: snapshot.rows.len(),
                total: snapshot.total,
                selected: snapshot.selected.clone(),
            });
            state.generation
        };
        let (state, list, check) = (self.state.clone(), self.list.clone(), self.check.clone());
        let laid_out = std::cell::Cell::new(false);
        self.scroll.add_tick_callback(move |_, _| {
            let held = {
                let state = state.borrow();
                if state.generation != generation {
                    return gtk::glib::ControlFlow::Break;
                }
                state.held.as_ref().map_or(0, |held| held.rows)
            };
            if rows_on_screen(&list) < held {
                return gtk::glib::ControlFlow::Continue;
            }
            // One more frame, so the rows just added have been given their size.
            if !laid_out.replace(true) {
                return gtk::glib::ControlFlow::Continue;
            }
            check();
            gtk::glib::ControlFlow::Break
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Held, State, should_ask_for_more};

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

    fn held(rows: usize, selected: &str) -> Held {
        Held {
            rows,
            total: 430,
            selected: Some(selected.to_owned()),
        }
    }

    #[test]
    fn a_snapshot_that_differs_from_the_outstanding_ask_clears_it() {
        let mut state = State::default();
        state.observe(held(100, "a"));
        state.asked = true;
        state.observe(held(100, "a"));
        assert!(
            state.asked,
            "the same list again is still the one asked about"
        );

        state.observe(held(200, "a"));
        assert!(!state.asked, "the answer arrived");

        state.asked = true;
        state.observe(held(200, "sent"));
        state.observe(held(100, "a"));
        assert!(!state.asked, "back on the folder, reset to one page");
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

    fn setup() -> (
        gtk::ScrolledWindow,
        gtk::ListBox,
        MoreRows,
        relm4::Sender<AppInput>,
        relm4::Receiver<AppInput>,
    ) {
        let scroll = gtk::ScrolledWindow::new();
        let list = gtk::ListBox::new();
        let (sender, receiver) = relm4::channel::<AppInput>();
        let more = MoreRows::new(&scroll, &list, &sender);
        (scroll, list, more, sender, receiver)
    }

    /// Makes the list hold `count` rows, as the progressive renderer does.
    fn fill(list: &gtk::ListBox, count: usize) {
        while list.first_child().is_some() {
            list.remove(&list.first_child().expect("a row"));
        }
        for _ in 0..count {
            list.append(&gtk::ListBoxRow::new());
        }
    }

    fn place(scroll: &gtk::ScrolledWindow, value: f64, upper: f64) {
        scroll
            .vadjustment()
            .configure(value, 0.0, upper, 20.0, 300.0, 400.0);
    }

    pub(in crate::ui) fn nearing_the_end_asks_once_until_the_rows_change() {
        let (scroll, list, more, sender, receiver) = setup();
        fill(&list, 100);
        place(&scroll, 0.0, 3000.0);
        more.render(&listing(100, 430));
        assert_eq!(steps(&receiver, &sender), 0, "the end is far off");

        place(&scroll, 2500.0, 3000.0);
        assert_eq!(steps(&receiver, &sender), 1, "scrolling to the end asks");
        place(&scroll, 2550.0, 3000.0);
        more.render(&listing(100, 430));
        assert_eq!(steps(&receiver, &sender), 0, "one step is out already");

        // The grown snapshot lands with the new rows in the list but the old bounds, and asks
        // nothing: the decision waits for the layout.
        fill(&list, 200);
        more.render(&listing(200, 430));
        assert_eq!(steps(&receiver, &sender), 0, "stale bounds decide nothing");
        place(&scroll, 2550.0, 6000.0);
        assert_eq!(
            steps(&receiver, &sender),
            0,
            "a page of rows is still below"
        );
        place(&scroll, 5500.0, 6000.0);
        assert_eq!(
            steps(&receiver, &sender),
            1,
            "the end of the grown list asks"
        );

        fill(&list, 430);
        more.render(&listing(430, 430));
        place(&scroll, 9000.0, 12000.0);
        assert_eq!(steps(&receiver, &sender), 0, "everything is shown");
    }

    pub(in crate::ui) fn a_list_asks_again_after_the_user_has_been_elsewhere() {
        let (scroll, list, more, sender, receiver) = setup();
        fill(&list, 100);
        place(&scroll, 0.0, 3000.0);
        more.render(&listing(100, 430));
        place(&scroll, 2500.0, 3000.0);
        assert_eq!(steps(&receiver, &sender), 1);

        // The answer lands but the user does not scroll on; then they leave, and come back to
        // a list the core has reset to one page.
        fill(&list, 200);
        more.render(&listing(200, 430));
        place(&scroll, 2500.0, 6000.0);
        let mut sent = listing(100, 430);
        sent.selected = Some("sent".to_owned());
        fill(&list, 100);
        more.render(&sent);
        more.render(&listing(100, 430));
        place(&scroll, 0.0, 3000.0);
        place(&scroll, 2500.0, 3000.0);
        assert_eq!(
            steps(&receiver, &sender),
            1,
            "the reset list is asked again"
        );
    }

    pub(in crate::ui) fn a_list_not_yet_drawn_in_full_asks_nothing() {
        let (scroll, list, more, sender, receiver) = setup();
        // The first page of rows is all the list has so far, and it does not fill the viewport.
        fill(&list, 16);
        more.render(&listing(100, 430));
        place(&scroll, 0.0, 400.0);
        place(&scroll, 0.0, 450.0);
        assert_eq!(steps(&receiver, &sender), 0, "most rows are not drawn yet");

        // The rest arrive, and still fit the viewport: nothing to scroll, so it asks.
        fill(&list, 100);
        place(&scroll, 0.0, 400.0);
        place(&scroll, 0.0, 420.0);
        assert_eq!(steps(&receiver, &sender), 1, "a short list fills");
    }
}
