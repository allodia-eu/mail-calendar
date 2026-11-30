//! The message list: a virtualised `GtkListView` over one flat model of display rows.
//!
//! GTK creates widgets only for the rows in view and recycles them as the list scrolls, so a
//! folder of thousands of conversations costs what its window costs. Three things follow, and
//! this file is where each is kept:
//!
//! - State lives in the model item, never in a widget ([`super::mailbox_row`]).
//! - Selection is a `GtkSelectionModel` over the items, drawn from the host's own selection
//!   ([`MessageList::sync_selection`]).
//! - An open conversation, and the footer that offers older mail, are rows of the model
//!   ([`super::mailbox_entries`]).
//!
//! A snapshot is brought to the model by [`super::mailbox_entries::diff`] and the smallest splice
//! it names, never by clearing the list, so the scroll position and the rows in view survive a
//! sync.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

use adw::prelude::*;
use gtk::{gio, glib::BoxedAnyObject};
use mailcal_bindings::{MailboxListSnapshot, MailcalApp};

use super::{
    AppInput, AppModel,
    mailbox::{RowMenus, ThreadKey},
    mailbox_empty::footer_data,
    mailbox_entries::{Entry, Kind, diff, flatten},
    mailbox_row::Row,
    message_move::MoveContext,
    timestamps::MailClock,
};

type Rows = Rc<RefCell<HashMap<gtk::ListItem, Rc<Row>>>>;

pub(super) struct MessageList {
    view: gtk::ListView,
    store: gio::ListStore,
    selection: gtk::MultiSelection,
    /// What the store holds, entry for entry.
    held: RefCell<Vec<Entry>>,
    /// For each position in the store, the index of the snapshot row it belongs to.
    owners: Rc<RefCell<Vec<usize>>>,
    /// How many of the snapshot's rows the store holds.
    loaded: Rc<Cell<usize>>,
    /// Read by every row's menu when it opens, so it is replaced on every render, whether or not
    /// a row changed.
    menus: RowMenus,
}

impl MessageList {
    pub(super) fn new(sender: &relm4::Sender<AppInput>) -> Self {
        super::mailbox::install_styles();
        let store = gio::ListStore::new::<BoxedAnyObject>();
        let selection = gtk::MultiSelection::new(Some(store.clone()));
        let menus = RowMenus::default();
        let rows = Rows::default();
        let factory = Self::factory(&rows, &menus, sender);
        let view = gtk::ListView::new(Some(selection.clone()), Some(factory));
        // Activation is the one place a click, Enter and the test agent meet, and a double-click
        // is claimed by the row before it can activate a second time.
        view.set_single_click_activate(true);
        let activated = Rc::clone(&rows);
        view.connect_activate(move |_, position| {
            let row = activated
                .borrow()
                .values()
                .find(|row| row.position() == Some(position as usize))
                .cloned();
            if let Some(row) = row {
                row.activate();
            }
        });
        Self {
            view,
            store,
            selection,
            held: RefCell::new(Vec::new()),
            owners: Rc::default(),
            loaded: Rc::default(),
            menus,
        }
    }

    fn factory(
        rows: &Rows,
        menus: &RowMenus,
        sender: &relm4::Sender<AppInput>,
    ) -> gtk::SignalListItemFactory {
        let factory = gtk::SignalListItemFactory::new();
        let (made, menus_made, sender_made) = (Rc::clone(rows), menus.clone(), sender.clone());
        factory.connect_setup(move |_, object| {
            if let Some(item) = object.downcast_ref::<gtk::ListItem>() {
                let row = Row::new(item, &menus_made, &sender_made);
                made.borrow_mut().insert(item.clone(), row);
            }
        });
        let (bound, sender_bound) = (Rc::clone(rows), sender.clone());
        factory.connect_bind(move |_, object| {
            let Some(item) = object.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let Some(row) = bound.borrow().get(item).cloned() else {
                return;
            };
            let entry = item
                .item()
                .and_downcast::<BoxedAnyObject>()
                .map(|held| held.borrow::<Entry>().clone());
            if let Some(entry) = entry {
                row.bind(&entry, &sender_bound);
            }
        });
        let gone = Rc::clone(rows);
        factory.connect_teardown(move |_, object| {
            if let Some(item) = object.downcast_ref::<gtk::ListItem>()
                && let Some(row) = gone.borrow_mut().remove(item)
            {
                row.forget();
            }
        });
        factory
    }

    pub(super) fn widget(&self) -> &gtk::ListView {
        &self.view
    }

    /// How many of the snapshot's rows the list holds, which is what the scroller's bounds
    /// describe once they have been laid out.
    pub(super) fn loaded(&self) -> &Rc<Cell<usize>> {
        &self.loaded
    }

    /// For each position in the list, the snapshot row it belongs to; shared with the click
    /// handler, which turns a position into the row the model selects.
    pub(super) fn owners(&self) -> &Rc<RefCell<Vec<usize>>> {
        &self.owners
    }

    pub(super) fn set_moves(&self, context: MoveContext) {
        self.menus.moves.replace(context);
    }

    /// Lets every row's menu ask the core what it holds, once there is a core to ask.
    pub(super) fn answer_menus_from(&self, app: Option<&Arc<MailcalApp>>) {
        if let Some(app) = app
            && !self.menus.source.is_answering()
        {
            let app = Arc::clone(app);
            self.menus
                .source
                .answer_with(Rc::new(move |rows| app.row_menu(rows)));
        }
    }

    /// Brings the list to `snapshot`, with the conversations in `expanded` open.
    pub(super) fn render(
        &self,
        snapshot: &MailboxListSnapshot,
        expanded: &HashSet<ThreadKey>,
        clock: &MailClock,
    ) {
        let next = flatten(snapshot, expanded, clock, footer_data(snapshot));
        self.apply(next.entries);
        self.owners.replace(next.owners);
        self.loaded.set(snapshot.rows.len());
    }

    /// Empties the list, for the pane's other list to take its place.
    pub(super) fn clear(&self) {
        self.apply(Vec::new());
        self.owners.borrow_mut().clear();
        self.loaded.set(0);
    }

    /// Splices the model once, then redraws the entries that kept their place and changed.
    fn apply(&self, next: Vec<Entry>) {
        let edit = diff(&self.held.borrow(), &next);
        if edit.removed > 0 || edit.added > 0 {
            let added: Vec<BoxedAnyObject> = next[edit.position..edit.position + edit.added]
                .iter()
                .map(|entry| BoxedAnyObject::new(entry.clone()))
                .collect();
            self.store
                .splice(to_u32(edit.position), to_u32(edit.removed), &added);
        }
        // A list item widget is rebound only when its position holds another *object*, so a
        // row that changed is replaced by a new one, alone, rather than edited in place.
        for &position in &edit.redraw {
            let was_selected = self.selection.is_selected(to_u32(position));
            self.store.splice(
                to_u32(position),
                1,
                &[BoxedAnyObject::new(next[position].clone())],
            );
            // The model drops a replaced position from the selection, and a row that was read
            // or flagged is still the row that was picked.
            if was_selected {
                self.selection.select_item(to_u32(position), false);
            }
        }
        self.held.replace(next);
    }

    /// Draws the model's selection onto the list.
    ///
    /// The widget owns no selection: GTK moves its own on every click, and this is the one place
    /// that decides what is selected, so the two cannot drift into disagreeing about which rows
    /// an action would reach. A message listed inside an open conversation is never selected
    /// on its own; the conversation is.
    pub(super) fn sync_selection(&self, model: &AppModel) {
        let owners = self.owners.borrow();
        let held = self.held.borrow();
        let wanted = gtk::Bitset::new_empty();
        for (position, entry) in held.iter().enumerate() {
            let selectable = matches!(entry.kind, Kind::Message { .. } | Kind::Conversation { .. });
            if selectable
                && owners
                    .get(position)
                    .and_then(|owner| model.snapshot.rows.get(*owner))
                    .is_some_and(|row| model.selection.contains(row))
            {
                wanted.add(to_u32(position));
            }
        }
        if !self.selection.selection().equals(&wanted) {
            let everything = gtk::Bitset::new_range(0, to_u32(held.len()));
            gtk::prelude::SelectionModelExt::set_selection(&self.selection, &wanted, &everything);
        }
    }

    /// What every row's menu asks, for a test that answers it.
    #[cfg(test)]
    pub(super) fn menus(&self) -> &RowMenus {
        &self.menus
    }

    /// The rows GTK has built widgets for, in list order: those in view and a margin around them.
    #[cfg(test)]
    pub(super) fn realised(&self) -> Vec<Rc<Row>> {
        let mut rows: Vec<Rc<Row>> =
            std::iter::successors(self.view.first_child(), gtk::Widget::next_sibling)
                .filter_map(|widget| Row::held_by(&widget))
                .collect();
        rows.sort_by_key(|row| row.position());
        rows
    }

    /// The entries in the list now, in order.
    #[cfg(test)]
    pub(super) fn entries(&self) -> Vec<Entry> {
        self.held.borrow().clone()
    }

    /// The model, for a test that watches what is spliced into it.
    #[cfg(test)]
    pub(super) fn store(&self) -> &gio::ListStore {
        &self.store
    }

    /// The selection model, for a test that reads what GTK holds selected.
    #[cfg(test)]
    pub(super) fn selection(&self) -> &gtk::MultiSelection {
        &self.selection
    }
}

/// The snapshot row index of the row under `widget`, or `None` for anything else: the footer, or
/// a widget outside every row.
pub(super) fn owner_of(
    owners: &RefCell<Vec<usize>>,
    loaded: &Cell<usize>,
    widget: &gtk::Widget,
) -> Option<usize> {
    let position = Row::containing(widget)?.position()?;
    let owner = *owners.borrow().get(position)?;
    (owner < loaded.get()).then_some(owner)
}

/// A position in a list whose length GTK counts in `u32`.
fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}
