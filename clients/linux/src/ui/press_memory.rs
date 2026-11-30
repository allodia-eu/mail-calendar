//! What the list held before a click, kept for as long as the click might turn out to be the
//! first half of a double-click (`docs/reading-window.md`).
//!
//! The first press of a double-click selects the row and opens its message in the pane, before
//! anything can know a window was wanted. When the second press arrives, the pane and the
//! selection are put back, because the window must leave them as they were.

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use super::{mailbox::ThreadKey, model::OpenedMessage, selection::Selection};

/// The list as a press found it.
pub(crate) struct Before {
    pub(crate) selection: Selection,
    pub(crate) expanded: HashSet<ThreadKey>,
    pub(crate) opened: Option<OpenedMessage>,
}

struct Held {
    at: Instant,
    row: usize,
    before: Before,
}

#[derive(Default)]
pub(crate) struct PressMemory {
    held: Option<Held>,
}

impl PressMemory {
    /// Notes the list as it is, as the press on `row` is about to change it. A second press on
    /// the same row inside `window` leaves the first note alone: that note is the one the
    /// double-click wants back.
    pub(crate) fn note(&mut self, now: Instant, window: Duration, row: usize, before: Before) {
        if let Some(held) = &self.held
            && held.row == row
            && now.duration_since(held.at) <= window
        {
            return;
        }
        self.held = Some(Held {
            at: now,
            row,
            before,
        });
    }

    /// What the list held before the press that began a double-click arriving at `now`, once.
    pub(crate) fn take(&mut self, now: Instant, window: Duration) -> Option<Before> {
        let held = self.held.take()?;
        (now.duration_since(held.at) <= window).then_some(held.before)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn before(tag: &str) -> Before {
        Before {
            selection: Selection::default(),
            expanded: HashSet::new(),
            opened: Some(crate::ui::model::OpenedMessage {
                account: "a".to_owned(),
                key: tag.to_owned(),
                subject: String::new(),
                from: String::new(),
                date: String::new(),
                avatar: crate::ui::avatar::AvatarData::from(&crate::ui::model::blank_avatar()),
            }),
        }
    }

    fn opened_key(before: Option<Before>) -> Option<String> {
        before?.opened.map(|message| message.key)
    }

    const WINDOW: Duration = Duration::from_millis(400);

    #[test]
    fn the_second_press_gets_back_what_the_first_one_found() {
        let start = Instant::now();
        let mut memory = PressMemory::default();
        memory.note(start, WINDOW, 3, before("before the first press"));
        memory.note(
            start + Duration::from_millis(150),
            WINDOW,
            3,
            before("after it"),
        );
        assert_eq!(
            opened_key(memory.take(start + Duration::from_millis(160), WINDOW)),
            Some("before the first press".to_owned())
        );
        assert!(
            memory
                .take(start + Duration::from_millis(170), WINDOW)
                .is_none(),
            "put back once"
        );
    }

    #[test]
    fn a_window_asked_for_long_after_a_click_puts_nothing_back() {
        let start = Instant::now();
        let mut memory = PressMemory::default();
        memory.note(start, WINDOW, 3, before("old"));
        assert!(
            memory
                .take(start + Duration::from_secs(5), WINDOW)
                .is_none()
        );
    }

    #[test]
    fn a_click_on_another_row_or_a_later_one_is_a_new_first_press() {
        let start = Instant::now();
        let mut memory = PressMemory::default();
        memory.note(start, WINDOW, 3, before("one"));
        memory.note(start + Duration::from_millis(100), WINDOW, 4, before("two"));
        assert_eq!(
            opened_key(memory.take(start + Duration::from_millis(150), WINDOW)),
            Some("two".to_owned())
        );
        memory.note(start, WINDOW, 3, before("one"));
        memory.note(start + Duration::from_secs(2), WINDOW, 3, before("three"));
        assert_eq!(
            opened_key(memory.take(start + Duration::from_millis(2100), WINDOW)),
            Some("three".to_owned())
        );
    }
}
