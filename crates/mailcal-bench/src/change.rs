//! What a sync brings while a list is on screen, and how to take it back.

use engine_api::{Keyword, Message, ProviderKey, SystemKeyword};

use crate::{
    mailbox::{INBOX, Rng, SENT, Today, conversations, dress, message},
    shape::Shape,
};

/// The key of the newest message a change brings: once a list shows it, the change is on screen.
pub(crate) const NEWEST_ARRIVAL: &str = "n04";

/// How many of the newest inbox messages hold every conversation a change touches.
const TOUCHED: usize = 2_000;

/// Mail added and mail changed by one sync.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Change {
    /// Replies to conversations near the top of the list and far down it, new conversations, and
    /// the owner's own replies in Sent.
    pub(crate) arrived: Vec<Message>,
    /// Messages whose read and flagged states moved, as they are after the change.
    pub(crate) changed: Vec<Message>,
    /// The same messages as they were.
    before: Vec<Message>,
}

impl Change {
    /// The change a sync brings to a mailbox of `shape` seeded on `today`.
    pub(crate) fn of(shape: Shape, today: Today) -> Self {
        let mut rng = Rng::new(0x2545_F491_4F6C_DD1D);
        // Newer than anything seeded, which ends ten minutes before.
        let now = |n: u64| today.less(300 - n);
        let last = (shape.inbox / 4).min(3_000) as u64;
        let mut arrived = Vec::new();
        for (i, thread) in [2, 11, 40, 77, 95, 150, 260, 430, 700, 1_200]
            .into_iter()
            .enumerate()
        {
            let thread = format!("t{:07}", last.min(thread));
            let mut m = message(&format!("r{i:02}"), INBOX, &thread, now(i as u64));
            dress(&mut m, &mut rng, format!("Re: reply {i}"), false, 100);
            arrived.push(m);
        }
        for (i, thread) in [4, 9].into_iter().enumerate() {
            let thread = format!("t{thread:07}");
            let mut m = message(&format!("s{i:02}"), SENT, &thread, now(20 + i as u64));
            dress(&mut m, &mut rng, "Re: sent".to_owned(), true, 0);
            arrived.push(m);
        }
        for i in 0..5 {
            let mut m = message(&format!("n{i:02}"), INBOX, &format!("new{i}"), now(40 + i));
            dress(&mut m, &mut rng, format!("New arrival {i}"), false, 100);
            arrived.push(m);
        }
        let newest = conversations(shape, shape.inbox.min(TOUCHED), today);
        let before: Vec<Message> = [1, 6, 13, 25, 60, 90, 140, 320]
            .into_iter()
            .filter_map(|thread| {
                let thread = format!("t{thread:07}");
                newest
                    .iter()
                    .find(|m| m.thread.as_ref().is_some_and(|t| t.id.as_str() == thread))
                    .cloned()
            })
            .collect();
        let changed = before
            .iter()
            .map(|message| {
                let mut m = message.clone();
                let seen = Keyword::system(SystemKeyword::Seen);
                if !m.keywords.remove(&seen) {
                    m.keywords.insert(seen);
                }
                m.keywords.insert(Keyword::system(SystemKeyword::Flagged));
                m
            })
            .collect();
        Self {
            arrived,
            changed,
            before,
        }
    }

    /// Everything the sync delivers.
    pub(crate) fn delivered(&self) -> Vec<Message> {
        self.arrived.iter().chain(&self.changed).cloned().collect()
    }

    /// What a later sync delivers to undo it: the changed messages as they were, and the keys of
    /// the ones that are gone again.
    pub(crate) fn undone(&self) -> (Vec<Message>, Vec<ProviderKey>) {
        let gone = self.arrived.iter().map(|m| m.id.key().clone()).collect();
        (self.before.clone(), gone)
    }
}
