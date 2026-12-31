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
    mailbox_entries::{Edit, Entry, Kind, diff, edits, flatten},
    mailbox_row::Row,
    message_move::MoveContext,
    selection::SelectMode,
    timestamps::MailClock,
};

type Rows = Rc<RefCell<HashMap<gtk::ListItem, Rc<Row>>>>;

/// Which list the rows belong to. A list that is the same one grows and changes under the reader
/// without moving them; a different one starts at its top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ListIdentity {
    account: Option<String>,
    folder: Option<String>,
    threaded: bool,
    drafts: bool,
    search: String,
    /// How often the list feed brought a list that was opened again.
    reopened: u64,
}

impl ListIdentity {
    pub(super) fn of(snapshot: &MailboxListSnapshot, search: &str) -> Self {
        Self {
            account: snapshot.selected_account.clone(),
            folder: snapshot.selected.clone(),
            threaded: matches!(snapshot.mode, mailcal_bindings::ViewMode::Threaded),
            drafts: snapshot.showing_drafts,
            search: search.trim().to_owned(),
            reopened: 0,
        }
    }

    pub(super) fn reopened(self, reopened: u64) -> Self {
        Self { reopened, ..self }
    }
}

pub(super) struct MessageList {
    view: gtk::ListView,
    store: gio::ListStore,
    selection: gtk::MultiSelection,
    /// What the store holds, entry for entry.
    held: Rc<RefCell<Vec<Entry>>>,
    /// For each position in the store, the index of the snapshot row it belongs to.
    owners: Rc<RefCell<Vec<usize>>>,
    /// How many of the snapshot's rows the store holds.
    loaded: Rc<Cell<usize>>,
    /// Where the keyboard last moved to; see [`super::mailbox_cursor::Cursor`].
    lead: Rc<Cell<Option<usize>>>,
    /// Set while this list changes GTK's selection itself, which is not the user's doing.
    drawing: Rc<Cell<bool>>,
    /// The selection last drawn from the model, by store position.
    drawn: Rc<RefCell<gtk::Bitset>>,
    identity: RefCell<Option<ListIdentity>>,
    rows: Rows,
    sender: relm4::Sender<AppInput>,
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
        let (held, owners, loaded) = (
            Rc::<RefCell<Vec<Entry>>>::default(),
            Rc::<RefCell<Vec<usize>>>::default(),
            Rc::<Cell<usize>>::default(),
        );
        let (lead, drawing) = (
            Rc::<Cell<Option<usize>>>::default(),
            Rc::<Cell<bool>>::default(),
        );
        let activated = Rc::clone(&rows);
        let activating = (
            Rc::clone(&held),
            Rc::clone(&owners),
            Rc::clone(&loaded),
            Rc::clone(&lead),
        );
        let on_enter = sender.clone();
        view.connect_activate(move |_, position| {
            // Enter on a row the keyboard focused is a click on it: it selects the row too, so
            // what the pane shows and what Delete acts on are the same message.
            let position = position as usize;
            let (held, owners, loaded, lead) = &activating;
            let selectable = held.borrow().get(position).is_some_and(|entry| {
                matches!(entry.kind, Kind::Message { .. } | Kind::Conversation { .. })
            });
            let owner = owners.borrow().get(position).copied();
            if let Some(index) = owner.filter(|owner| selectable && *owner < loaded.get()) {
                lead.set(Some(position));
                on_enter.emit(AppInput::SelectRow {
                    index,
                    mode: SelectMode::Replace,
                });
            }
            let row = activated
                .borrow()
                .values()
                .find(|row| row.position() == Some(position))
                .cloned();
            if let Some(row) = row {
                row.activate();
            }
        });
        // Whatever else moves GTK's selection is undone before the next frame: the widget never
        // holds a selection the core does not. Single-click activation selects the row under the
        // pointer on every hover, so a correction that waited for a render would flicker.
        let drawn = Rc::new(RefCell::new(gtk::Bitset::new_empty()));
        let (undoing, shown) = (Rc::clone(&drawing), Rc::clone(&drawn));
        selection.connect_selection_changed(move |selection, _, _| {
            if !undoing.get() {
                let everything = gtk::Bitset::new_range(0, selection.n_items());
                undoing.set(true);
                gtk::prelude::SelectionModelExt::set_selection(
                    selection,
                    &shown.borrow(),
                    &everything,
                );
                undoing.set(false);
            }
        });
        Self {
            view,
            store,
            selection,
            held,
            owners,
            loaded,
            lead,
            drawing,
            drawn,
            identity: RefCell::new(None),
            rows,
            sender: sender.clone(),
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

    /// What the keyboard needs to move the selection through the list.
    pub(super) fn cursor(&self) -> super::mailbox_cursor::Cursor {
        super::mailbox_cursor::Cursor::new(
            self.view.clone(),
            self.selection.clone(),
            Rc::clone(&self.held),
            Rc::clone(&self.owners),
            Rc::clone(&self.loaded),
            Rc::clone(&self.lead),
        )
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
    #[cfg(test)]
    pub(super) fn render(
        &self,
        snapshot: &MailboxListSnapshot,
        expanded: &HashSet<ThreadKey>,
        clock: &MailClock,
    ) {
        self.render_list(
            snapshot,
            expanded,
            clock,
            ListIdentity::of(snapshot, ""),
            false,
        );
    }

    /// As `render`, for the list `identity` names. Another folder, account, grouping or search is
    /// another list, which starts at its top; the same one, grown by a page or changed by a sync,
    /// keeps where the reader is. `fed` says that the rows are the list feed's.
    pub(super) fn render_list(
        &self,
        snapshot: &MailboxListSnapshot,
        expanded: &HashSet<ThreadKey>,
        clock: &MailClock,
        identity: ListIdentity,
        fed: bool,
    ) {
        let next = flatten(snapshot, expanded, clock, footer_data(snapshot));
        let moved = self
            .identity
            .borrow()
            .as_ref()
            .is_some_and(|held| *held != identity);
        if moved {
            // The offset goes back to the top before the rows change, so the scroller never sits
            // at the old offset against the new, shorter list: it would read as the end of it.
            self.to_top();
        }
        // Another list takes the place of the old one by position: the items both hold keep
        // their objects, which take the new entries, so GTK keeps the widgets built for them and
        // each is only rebound. Emptying the model first, or splicing new objects over the old,
        // would tear every widget down for the next list to build again.
        self.apply(next.entries, moved, fed);
        self.owners.replace(next.owners);
        self.loaded.set(snapshot.rows.len());
        if moved {
            self.to_top();
        }
        self.identity.replace(Some(identity));
    }

    fn to_top(&self) {
        if self.store.n_items() > 0 {
            self.view.scroll_to(0, gtk::ListScrollFlags::NONE, None);
        }
        if let Some(adjustment) = self.view.vadjustment() {
            adjustment.set_value(adjustment.lower());
        }
    }

    /// Empties the list, for the pane's other list to take its place.
    pub(super) fn clear(&self) {
        self.apply(Vec::new(), false, false);
        self.owners.borrow_mut().clear();
        self.loaded.set(0);
    }

    /// Splices the model once, or once for each place a `fed` list changed in, then redraws the
    /// entries that kept their place and changed.
    ///
    /// With `replace`, every position both lists hold is redrawn and only the difference in
    /// length is spliced, whatever the entries' keys say.
    fn apply(&self, next: Vec<Entry>, replace: bool, fed: bool) {
        let edits = if replace {
            let common = self.held.borrow().len().min(next.len());
            vec![Edit {
                position: common,
                removed: self.held.borrow().len() - common,
                added: next.len() - common,
                redraw: (0..common).collect(),
            }]
        } else if fed {
            edits(&self.held.borrow(), &next)
        } else {
            vec![diff(&self.held.borrow(), &next)]
        };
        let moves_rows = |edit: &&Edit| edit.removed > 0 || edit.added > 0;
        let spliced = edits.iter().any(|edit| moves_rows(&edit));
        if spliced || replace {
            self.lead.set(None);
        }
        if spliced {
            self.drawing.set(true);
            for edit in edits.iter().filter(moves_rows) {
                let added: Vec<BoxedAnyObject> = next[edit.position..edit.position + edit.added]
                    .iter()
                    .map(|entry| BoxedAnyObject::new(entry.clone()))
                    .collect();
                self.store
                    .splice(to_u32(edit.position), to_u32(edit.removed), &added);
            }
            self.drawing.set(false);
            // GTK moved the selected positions with the rows; what was drawn moves the same way.
            self.drawn.replace(self.selection.selection());
        }
        // A row that changed is updated where it stands: its object takes the new entry and the
        // widget bound to it, if any, draws it. Replacing the item instead would take the
        // keyboard focus and an open menu with the widget.
        let redraw: Vec<usize> = edits.into_iter().flat_map(|edit| edit.redraw).collect();
        let live: HashMap<usize, Rc<Row>> = if redraw.is_empty() {
            HashMap::new()
        } else {
            self.rows
                .borrow()
                .values()
                .filter_map(|row| Some((row.position()?, Rc::clone(row))))
                .collect()
        };
        for position in redraw {
            let Some(held) = self
                .store
                .item(to_u32(position))
                .and_downcast::<BoxedAnyObject>()
            else {
                continue;
            };
            *held.borrow_mut::<Entry>() = next[position].clone();
            if let Some(row) = live.get(&position) {
                row.bind(&next[position], &self.sender);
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
        self.draw_selection(&wanted, held.len());
    }

    fn draw_selection(&self, wanted: &gtk::Bitset, held: usize) {
        if !self.selection.selection().equals(wanted) {
            let everything = gtk::Bitset::new_range(0, to_u32(held));
            self.drawing.set(true);
            gtk::prelude::SelectionModelExt::set_selection(&self.selection, wanted, &everything);
            self.drawing.set(false);
        }
        self.drawn.replace(wanted.copy());
    }

    /// Draws `positions` as the model's selection, for a test that starts from one.
    #[cfg(test)]
    pub(super) fn draw_selected(&self, positions: &[u32]) {
        let wanted = gtk::Bitset::new_empty();
        for &position in positions {
            wanted.add(position);
        }
        self.draw_selection(&wanted, self.held.borrow().len());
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
