//! The mailbox list the model holds, numbered as the core publishes it.
//!
//! Where the core offers its list feed, the rows and the folder pane in it are the feed's
//! (`docs/list-feed.md`) while they belong to what the core published, so everything that reads the
//! list reads the rows on screen and none of it asks which way they came.

use std::{cell::RefCell, mem, ops::Deref};

use mailcal_bindings::{
    AccountRow, EmptyReason, Intent, ListFeedPane, ListFeedSeen, ListFeedUpdate, ListName, ListOp,
    ListUpdate, MailboxListSnapshot, SnapshotRow,
};

/// The mailbox list the core last published, and how many it has published before it, so a view
/// can tell a new list from the one it already answered for without comparing the two.
///
/// Read through `Deref` and replaced only through [`Self::replace`] and [`Self::take_in`], so no
/// path can swap the list and leave the number behind.
pub(crate) struct HeldSnapshot {
    snapshot: MailboxListSnapshot,
    generation: u64,
    seen: ListFeedSeen,
    /// The feed's list, in the snapshot while that names the same one.
    list: Aside<Listed>,
    /// The feed's pane, in the snapshot while that has the same accounts.
    pane: Aside<Pane>,
    /// The list on screen, opened by the person once more: the snapshot names it as before.
    reopening: RefCell<Option<ListName>>,
    /// How often such a list came: each time it starts at its top.
    reopened: u64,
}

/// What the feed brought. While it is on screen it stands in the snapshot, and what the core
/// published there is kept here in its place.
struct Aside<T> {
    held: Option<T>,
    on_screen: bool,
}

impl<T> Default for Aside<T> {
    fn default() -> Self {
        Self {
            held: None,
            on_screen: false,
        }
    }
}

impl<T: Part> Aside<T> {
    fn take_off(&mut self, snapshot: &mut MailboxListSnapshot) {
        if mem::take(&mut self.on_screen)
            && let Some(held) = &mut self.held
        {
            held.swap(snapshot);
        }
    }

    fn put_on(&mut self, snapshot: &mut MailboxListSnapshot) {
        if let Some(held) = &mut self.held
            && held.belongs_to(snapshot)
        {
            held.swap(snapshot);
            self.on_screen = true;
        }
    }
}

/// A part of the snapshot that the feed has as well.
trait Part {
    fn belongs_to(&self, snapshot: &MailboxListSnapshot) -> bool;
    fn swap(&mut self, snapshot: &mut MailboxListSnapshot);
}

/// The rows of a list, and what is said about them.
struct Listed {
    name: ListName,
    rows: Vec<SnapshotRow>,
    total: u64,
    total_is_exact: bool,
    empty_reason: Option<EmptyReason>,
}

impl Listed {
    fn new(name: ListName, rows: Vec<SnapshotRow>) -> Self {
        Self {
            name,
            rows,
            total: 0,
            total_is_exact: false,
            empty_reason: None,
        }
    }

    /// The feed says whether rows follow, never how many: only a list held to its end is counted.
    fn described(&mut self, more: bool, empty_reason: Option<EmptyReason>) {
        self.total = self.rows.len() as u64 + u64::from(more);
        self.total_is_exact = !more;
        self.empty_reason = empty_reason;
    }
}

impl Part for Listed {
    fn belongs_to(&self, snapshot: &MailboxListSnapshot) -> bool {
        self.name == name_of(snapshot)
    }

    fn swap(&mut self, snapshot: &mut MailboxListSnapshot) {
        mem::swap(&mut self.rows, &mut snapshot.rows);
        mem::swap(&mut self.total, &mut snapshot.total);
        mem::swap(&mut self.total_is_exact, &mut snapshot.total_is_exact);
        mem::swap(&mut self.empty_reason, &mut snapshot.empty_reason);
    }
}

struct Pane(ListFeedPane);

impl Part for Pane {
    /// An account that was added or removed is in the snapshot first or in the feed's pane, and a
    /// mail link that waited for the first account opens on what the snapshot says.
    fn belongs_to(&self, snapshot: &MailboxListSnapshot) -> bool {
        let id = |account: &AccountRow| account.id.clone();
        let accounts = self.0.accounts.iter().map(id);
        accounts.eq(snapshot.accounts.iter().map(id))
    }

    fn swap(&mut self, snapshot: &mut MailboxListSnapshot) {
        let Self(pane) = self;
        mem::swap(&mut pane.accounts, &mut snapshot.accounts);
        mem::swap(&mut pane.account_folders, &mut snapshot.account_folders);
        mem::swap(&mut pane.unified_expanded, &mut snapshot.unified_expanded);
        mem::swap(&mut pane.unified_unread, &mut snapshot.unified_unread);
    }
}

fn name_of(snapshot: &MailboxListSnapshot) -> ListName {
    ListName {
        selected_account: snapshot.selected_account.clone(),
        selected: snapshot.selected.clone(),
        showing_outbox: snapshot.showing_outbox,
        mode: snapshot.mode.clone(),
    }
}

impl HeldSnapshot {
    pub(crate) fn new(snapshot: MailboxListSnapshot) -> Self {
        Self {
            snapshot,
            generation: 0,
            seen: ListFeedSeen::default(),
            list: Aside::default(),
            pane: Aside::default(),
            reopening: RefCell::default(),
            reopened: 0,
        }
    }

    pub(crate) fn replace(&mut self, next: MailboxListSnapshot) {
        self.change(|held| held.snapshot = next);
    }

    /// Takes in what the feed answered, also about a list that is not on screen: the feed can be
    /// ahead of the snapshot.
    pub(crate) fn take_in(&mut self, update: ListFeedUpdate) {
        self.change(|held| {
            if let Some(pane) = update.pane {
                held.seen.pane = Some(pane.revision);
                held.pane.held = Some(Pane(pane));
            }
            match update.list {
                None => {}
                Some(ListUpdate::Elsewhere { revision }) => {
                    held.seen.list = Some(revision);
                    held.list.held = None;
                }
                Some(ListUpdate::Window { revision, rows }) => {
                    held.seen.list = Some(revision);
                    if held.reopening.get_mut().as_ref() == Some(&update.name) {
                        held.reopening.take();
                        held.reopened += 1;
                    }
                    held.list.held = Some(Listed::new(update.name, rows));
                }
                Some(ListUpdate::Changes {
                    base,
                    revision,
                    ops,
                }) => {
                    let of_base = held.seen.list == Some(base);
                    let Some(list) = held.list.held.as_mut().filter(|_| of_base) else {
                        held.seen.list = None;
                        return;
                    };
                    held.seen.list = Some(revision);
                    for op in ops {
                        apply(&mut list.rows, op);
                    }
                }
            }
            if let Some(list) = &mut held.list.held {
                list.described(update.more, update.empty_reason);
            }
        });
    }

    /// Runs `change` on the snapshot as the core published it, with what the feed brought beside
    /// it, and puts on screen what belongs there after it.
    fn change(&mut self, change: impl FnOnce(&mut Self)) {
        self.list.take_off(&mut self.snapshot);
        self.pane.take_off(&mut self.snapshot);
        change(self);
        self.list.put_on(&mut self.snapshot);
        self.pane.put_on(&mut self.snapshot);
        self.generation += 1;
    }

    /// Notes an intent that opens the list on screen once more. Any other list is told by its name.
    pub(crate) fn dispatched(&self, intent: &Intent) {
        let on_screen = name_of(&self.snapshot);
        let (account, folder) = match intent {
            Intent::SelectAccount { account } => (account.clone(), None),
            Intent::SelectFolder { account, key } => (Some(account.clone()), Some(key.clone())),
            _ => return,
        };
        let opened = ListName {
            selected_account: account,
            selected: folder,
            showing_outbox: false,
            mode: on_screen.mode.clone(),
        };
        self.reopening
            .replace((opened == on_screen).then_some(opened));
    }

    /// What the feed is told is held.
    pub(crate) fn seen(&self) -> ListFeedSeen {
        self.seen
    }

    /// Whether the rows on screen are the feed's.
    pub(crate) fn is_fed(&self) -> bool {
        self.list.on_screen
    }

    /// The revision of the fed rows on screen: each one answers a request for more rows.
    pub(crate) fn fed_revision(&self) -> Option<u64> {
        self.seen.list.filter(|_| self.is_fed())
    }

    /// How often the feed brought a list again because the person opened it again.
    pub(crate) fn reopened(&self) -> u64 {
        self.reopened
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }
}

/// Positions count in the rows as the change before left them.
fn apply(rows: &mut Vec<SnapshotRow>, op: ListOp) {
    match op {
        ListOp::Remove { at } => drop(rows.remove(at as usize)),
        ListOp::Insert { at, row } => rows.insert(at as usize, row),
        ListOp::Replace { at, row } => rows[at as usize] = row,
    }
}

impl Deref for HeldSnapshot {
    type Target = MailboxListSnapshot;

    fn deref(&self) -> &MailboxListSnapshot {
        &self.snapshot
    }
}

#[cfg(test)]
#[path = "mailbox_snapshot_tests.rs"]
mod tests;
