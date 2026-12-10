//! The contacts surface: an A–Z list of unified people beside one person's detail.
//!
//! Every row here is one **person**, not one provider card; the core has already merged the cards
//! that share an address, across accounts. A merged row says so, which is a product rule rather
//! than a decoration: a user who filed a contact twice and now sees it once must be able to find
//! out why (`docs/contacts.md` §1). The detail's "Also in" is that explanation.
//!
//! Contacts can be created, edited and deleted here, and each affordance is **conditional**: the
//! create button only where there is a writable address book to file one in, edit and delete
//! only where this person has a card that can be written. A person whose every source is
//! read-only says so in as many words rather than offering a button that fails on press (§3).
//!
//! The address books beside the list (`docs/contacts-pane.md`) are built here and placed by the
//! shell in the folder pane's column; the list's title names the book it is narrowed to.

use std::collections::HashMap;

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::{ContactWriteStatus, ControlState};

use super::{
    super::{
        AppInput, avatar, controls::refresh::RefreshButton, icons, mailbox,
        notice_rules::AccountMark,
    },
    books::BookInput,
    dialog,
    model::{ContactsModel, ListState, PersonDetail, PersonRow, ValueGroup},
    side_pane::AddressBookList,
};
use crate::l10n;

pub(crate) struct ContactsPane {
    root: gtk::Paned,
    /// The list's title: Contacts, or the name of the address book it is narrowed to.
    title: adw::WindowTitle,
    /// The pane beside the list, which the shell places in the folder pane's column.
    books: AddressBookList,
    create: gtk::Button,
    status: gtk::Box,
    status_spinner: gtk::Spinner,
    refresh: RefreshButton,
    status_label: gtk::Label,
    edit: gtk::Button,
    delete: gtk::Button,
    search: gtk::SearchEntry,
    /// Kept so [`ContactsPane::render`] can put the model's query in the box **without** it: the
    /// query is the core's, and echoing it back as a fresh search would dispatch a narrowing
    /// nobody typed.
    search_handler: gtk::glib::SignalHandlerId,
    list: gtk::ListBox,
    list_stack: gtk::Stack,
    empty: adw::StatusPage,
    /// Under a search that found nobody in the chosen book: choose All contacts, keep the search.
    search_everywhere: gtk::Button,
    detail: gtk::Box,
    detail_stack: gtk::Stack,
    parent: adw::ApplicationWindow,
    sender: relm4::Sender<AppInput>,
    rendered_rows: Option<Vec<PersonRow>>,
    rendered_detail: Option<PersonDetail>,
    shown_editor_generation: u64,
    shown_choice_generation: u64,
    shown_delete_generation: u64,
}

impl ContactsPane {
    pub(crate) fn new(parent: &adw::ApplicationWindow, sender: relm4::Sender<AppInput>) -> Self {
        mailbox::install_styles();

        let header = adw::HeaderBar::new();
        header.set_show_start_title_buttons(false);
        header.set_show_end_title_buttons(false);
        let title = adw::WindowTitle::new(l10n::contacts_title(), "");
        header.set_title_widget(Some(&title));
        let refresh = RefreshButton::new(
            &gtk::Image::from_icon_name(icons::SYNC),
            l10n::action_refresh(),
        );
        let input = sender.clone();
        refresh
            .button()
            .connect_clicked(move |_| input.emit(AppInput::RefreshContacts));
        header.pack_end(refresh.button());
        // Hidden until the core says there is a writable address book: offering a create with
        // nowhere to file it produces a save that fails after the user has typed everything in.
        let create = gtk::Button::from_icon_name(icons::ADD);
        create.set_tooltip_text(Some(l10n::contacts_new()));
        create.update_property(&[AccessibleProperty::Label(l10n::contacts_new())]);
        create.set_visible(false);
        let input = sender.clone();
        create.connect_clicked(move |_| input.emit(AppInput::BeginNewContact));
        header.pack_start(&create);
        // The same strip the calendar carries, for the same reason: a write is awaited, and a
        // save that could not be confirmed has to say so somewhere the user is looking.
        let status = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        status.set_valign(gtk::Align::Center);
        status.set_visible(false);
        let status_spinner = gtk::Spinner::new();
        let status_label = gtk::Label::new(None);
        status.append(&status_spinner);
        status.append(&status_label);
        header.pack_end(&status);

        // The narrowing runs in the **core**, over name, email, phone, organisation and title,
        // within the address book chosen beside the list, so every client narrows identically.
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some(l10n::contacts_search_placeholder()));
        search.update_property(&[AccessibleProperty::Label(
            l10n::contacts_search_placeholder(),
        )]);
        search.set_margin_top(6);
        search.set_margin_bottom(6);
        search.set_margin_start(12);
        search.set_margin_end(12);
        let input = sender.clone();
        let search_handler = search.connect_search_changed(move |entry| {
            input.emit(AppInput::SearchContacts(entry.text().to_string()));
        });

        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Single);
        list.add_css_class("navigation-sidebar");
        list.update_property(&[AccessibleProperty::Label(l10n::contacts_title())]);
        let list_scroll = gtk::ScrolledWindow::new();
        list_scroll.set_child(Some(&list));
        let empty = adw::StatusPage::new();
        empty.set_icon_name(Some(icons::CONTACTS));
        let search_everywhere = gtk::Button::with_label(l10n::contacts_search_everywhere());
        search_everywhere.add_css_class("pill");
        search_everywhere.set_halign(gtk::Align::Center);
        let input = sender.clone();
        search_everywhere.connect_clicked(move |_| {
            input.emit(AppInput::ContactsPane(BookInput::Choose(None)));
        });
        empty.set_child(Some(&search_everywhere));
        let list_stack = gtk::Stack::new();
        list_stack.add_named(&list_scroll, Some("rows"));
        list_stack.add_named(&empty, Some("empty"));
        let list_toolbar = adw::ToolbarView::new();
        list_toolbar.add_top_bar(&header);
        list_toolbar.add_top_bar(&search);
        list_toolbar.set_content(Some(&list_stack));

        let detail = gtk::Box::new(gtk::Orientation::Vertical, 18);
        // A wrapping label asks for a narrow natural width, and a scrolled window grants exactly
        // what its child asks for; so without this the name breaks over two lines beside acres of
        // empty pane.
        detail.set_hexpand(true);
        detail.set_margin_top(24);
        detail.set_margin_bottom(24);
        detail.set_margin_start(24);
        detail.set_margin_end(24);
        let detail_scroll = gtk::ScrolledWindow::new();
        detail_scroll.set_child(Some(&detail));
        // The counterpart of the reading pane's placeholder, so the second column is never a
        // blank half-window before a person is picked.
        let placeholder = adw::StatusPage::new();
        placeholder.set_icon_name(Some(icons::CONTACTS));
        placeholder.set_title(l10n::contacts_title());
        let detail_stack = gtk::Stack::new();
        detail_stack.add_named(&detail_scroll, Some("person"));
        detail_stack.add_named(&placeholder, Some("placeholder"));
        detail_stack.set_visible_child_name("placeholder");
        let detail_toolbar = adw::ToolbarView::new();
        // The rightmost pane carries the window controls, as the reading pane does beside the
        // mail list.
        let detail_header = adw::HeaderBar::new();
        // An empty title, or the header falls back to the window's, standing the application's own
        // name over the person being read; the list header beside it already names the page.
        detail_header.set_title_widget(Some(&gtk::Label::new(None)));
        // Hidden until a person with an editable card is open; a directory contact has none.
        let edit = gtk::Button::with_label(l10n::contacts_edit());
        edit.update_property(&[AccessibleProperty::Label(l10n::contacts_edit())]);
        edit.set_visible(false);
        let input = sender.clone();
        edit.connect_clicked(move |_| input.emit(AppInput::EditOpenContact));
        detail_header.pack_start(&edit);
        // The same condition as Edit: removing a card needs the same right to write its book.
        let delete = gtk::Button::with_label(l10n::contacts_delete());
        delete.update_property(&[AccessibleProperty::Label(l10n::contacts_delete())]);
        delete.set_visible(false);
        let input = sender.clone();
        delete.connect_clicked(move |_| input.emit(AppInput::DeleteOpenContact));
        detail_header.pack_start(&delete);
        detail_toolbar.add_top_bar(&detail_header);
        detail_toolbar.set_content(Some(&detail_stack));

        let root = gtk::Paned::new(gtk::Orientation::Horizontal);
        root.set_start_child(Some(&list_toolbar));
        root.set_end_child(Some(&detail_toolbar));
        root.set_position(390);
        root.set_resize_start_child(false);
        root.set_shrink_start_child(false);

        Self {
            root,
            title,
            books: AddressBookList::new(&sender),
            create,
            status,
            status_spinner,
            refresh,
            status_label,
            edit,
            delete,
            search,
            search_handler,
            list,
            list_stack,
            empty,
            search_everywhere,
            detail,
            detail_stack,
            parent: parent.clone(),
            sender,
            rendered_rows: None,
            rendered_detail: None,
            shown_editor_generation: 0,
            shown_choice_generation: 0,
            shown_delete_generation: 0,
        }
    }

    pub(crate) fn widget(&self) -> &gtk::Paned {
        &self.root
    }

    /// The address books, for the shell to place in the folder pane's column.
    pub(crate) fn side(&self) -> &gtk::ScrolledWindow {
        self.books.widget()
    }

    /// Draws the list, its detail and the address books beside it, each account's heading
    /// wearing its mark from `marks`.
    pub(crate) fn render(&mut self, model: &ContactsModel, marks: &HashMap<String, AccountMark>) {
        self.books.render(model.books(), marks);
        // The book's name, so a narrowed list never passes for the whole one; the header
        // ellipsises a long one, and the tooltip holds it whole.
        let book = model.chosen_book().map(|book| book.name.as_str());
        self.title.set_title(book.unwrap_or(l10n::contacts_title()));
        self.title.set_tooltip_text(book);
        if self.search.text() != model.query() {
            self.search.block_signal(&self.search_handler);
            self.search.set_text(model.query());
            self.search.unblock_signal(&self.search_handler);
        }
        if self.rendered_rows.as_deref() != Some(model.rows()) {
            render_rows(&self.list, model.rows(), &self.sender);
            self.rendered_rows = Some(model.rows().to_vec());
        }
        self.render_state(model.state());
        self.create.set_visible(model.can_create());
        self.render_status(model.write_status());
        if self.rendered_detail.as_ref() != model.opened() {
            match model.opened() {
                Some(person) => {
                    render_detail(&self.detail, person);
                    self.detail_stack.set_visible_child_name("person");
                }
                None => self.detail_stack.set_visible_child_name("placeholder"),
            }
            let writable = model
                .opened()
                .is_some_and(|person| !person.editable.is_empty());
            self.edit.set_visible(writable);
            self.delete.set_visible(writable);
            self.rendered_detail = model.opened().cloned();
        }
        // Presented on a generation change, never on `Some`: `render` runs on every model
        // change, so a dialog keyed on presence alone is re-presented by an unrelated one.
        if model.choice_generation() != self.shown_choice_generation {
            self.shown_choice_generation = model.choice_generation();
            if let Some(question) = model.card_choice() {
                dialog::present_card_choice(&self.parent, question, &self.sender);
            }
        }
        if model.delete_generation() != self.shown_delete_generation {
            self.shown_delete_generation = model.delete_generation();
            if let Some(question) = model.delete_question() {
                dialog::present_delete_question(&self.parent, question, self.sender.clone());
            }
        }
        if model.editor_generation() != self.shown_editor_generation {
            self.shown_editor_generation = model.editor_generation();
            if let Some(editor) = model.editor() {
                dialog::present_editor(&self.parent, editor, self.sender.clone());
            }
        }
    }

    /// Draws the refresh the core says is running.
    pub(crate) fn show_refresh(&self, control: ControlState) {
        self.refresh.show(control);
    }

    /// The write strip: a spinner while a save settles, then a word about how it went.
    fn render_status(&self, status: ContactWriteStatus) {
        let saving = matches!(
            status,
            ContactWriteStatus::Saving | ContactWriteStatus::Deleting
        );
        self.status_spinner.set_visible(saving);
        if saving {
            self.status_spinner.start();
        } else {
            self.status_spinner.stop();
        }
        match status_text(status) {
            Some(text) => {
                self.status.set_visible(true);
                self.status_label.set_label(text);
            }
            None => self.status.set_visible(false),
        }
    }

    fn render_state(&self, state: ListState) {
        match state {
            ListState::Rows => self.list_stack.set_visible_child_name("rows"),
            ListState::NoContacts => self.show_empty(
                l10n::contacts_empty(),
                Some(l10n::contacts_empty_body()),
                false,
            ),
            // Nothing under a no-results headline: "they appear here once they have synced"
            // answers a question this user did not ask.
            ListState::NoResults => self.show_empty(l10n::contacts_no_results(), None, false),
            ListState::NoResultsInBook => {
                self.show_empty(l10n::contacts_no_results(), None, true);
            }
            ListState::BookEmpty => self.show_empty(l10n::contacts_book_empty(), None, false),
        }
    }

    fn show_empty(&self, title: &str, description: Option<&str>, search_everywhere: bool) {
        self.empty.set_title(title);
        self.empty.set_description(description);
        self.search_everywhere.set_visible(search_everywhere);
        self.list_stack.set_visible_child_name("empty");
    }
}

fn render_rows(list: &gtk::ListBox, rows: &[PersonRow], sender: &relm4::Sender<AppInput>) {
    mailbox::clear(list);
    for row in rows {
        if let Some(section) = &row.section {
            list.append(&section_row(section));
        }
        list.append(&person_row(row, sender));
    }
}

/// The A–Z header, as a row of its own that can be neither selected nor activated: it is a label
/// over the people beneath it, not one of them.
fn section_row(section: &str) -> gtk::ListBoxRow {
    let label = gtk::Label::new(Some(section));
    label.set_xalign(0.0);
    label.set_margin_top(12);
    label.set_margin_bottom(2);
    label.set_margin_start(6);
    label.add_css_class("caption");
    label.add_css_class("dim-label");
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&label));
    row.set_selectable(false);
    row.set_activatable(false);
    row
}

/// One person: the avatar, the name over the primary address, and; only for a real merge; the
/// disclosure that this row is several accounts' cards shown as one.
///
/// The name and the address are the **server's** text, so the row is built plain: a bare ampersand
/// must not be read as an entity, and a markup-shaped name must be shown, never applied.
fn person_row(row: &PersonRow, sender: &relm4::Sender<AppInput>) -> adw::ActionRow {
    let widget = mailbox::plain_text_row();
    widget.set_title(&row.name);
    widget.set_subtitle(&row.email);
    widget.set_title_lines(1);
    widget.set_subtitle_lines(1);
    widget.set_activatable(true);
    widget.add_prefix(&avatar::view(&row.avatar, 34));
    if let Some(accounts) = &row.accounts {
        widget.add_suffix(&mailbox::badge(accounts));
    }
    let input = sender.clone();
    let id = row.id.clone();
    widget.connect_activated(move |_| input.emit(AppInput::OpenContact(id.clone())));
    widget
}

fn render_detail(container: &gtk::Box, person: &PersonDetail) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }

    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    heading.append(&avatar::view(&person.avatar, 56));
    let name = gtk::Label::new(Some(&person.name));
    name.set_xalign(0.0);
    name.set_hexpand(true);
    name.set_wrap(true);
    name.set_selectable(true);
    name.add_css_class("title-2");
    heading.append(&name);
    container.append(&heading);

    for group in &person.groups {
        container.append(&value_group(group));
    }
    if !person.accounts.is_empty() {
        let group = adw::PreferencesGroup::new();
        group.set_title(l10n::contacts_section_accounts());
        for account in &person.accounts {
            let row = mailbox::plain_text_row();
            row.set_title(account);
            group.add(&row);
        }
        container.append(&group);
    }

    // Only for a person nothing here can write: a directory card, a shared book this account
    // may only read. Said in as many words, rather than left for the user to infer from the
    // absence of an edit button; or, worse, from a disabled one they press twice.
    if person.editable.is_empty() {
        let read_only = gtk::Label::new(Some(l10n::contacts_not_editable()));
        read_only.set_xalign(0.0);
        read_only.set_wrap(true);
        read_only.add_css_class("caption");
        read_only.add_css_class("dim-label");
        container.append(&read_only);
    }
}

/// One headed group of values. A value's provenance is its **subtitle**, never a second column:
/// several full addresses joined by commas take whatever width they want and would squeeze the
/// value itself to nothing.
fn value_group(group: &ValueGroup) -> adw::PreferencesGroup {
    let widget = adw::PreferencesGroup::new();
    widget.set_title(group.heading);
    for value in &group.values {
        let row = mailbox::plain_text_row();
        row.set_title(&value.value);
        if !value.accounts.is_empty() {
            row.set_subtitle(&value.accounts);
        }
        widget.add(&row);
    }
    widget
}

/// What the write strip says. `NotSaved` changed nothing on the server; `Unconfirmed` may have
/// landed, and the next sync settles which. `Invalid` is stated under the form the person is
/// still looking at, so the strip stays quiet rather than repeating it out of context.
pub(super) fn status_text(status: ContactWriteStatus) -> Option<&'static str> {
    match status {
        ContactWriteStatus::Idle | ContactWriteStatus::Invalid => None,
        ContactWriteStatus::Saving => Some(l10n::contacts_saving()),
        ContactWriteStatus::Saved => Some(l10n::contacts_saved()),
        ContactWriteStatus::NotSaved => Some(l10n::contacts_save_failed()),
        ContactWriteStatus::Unconfirmed => Some(l10n::contacts_save_unconfirmed()),
        ContactWriteStatus::Deleting => Some(l10n::contacts_deleting()),
        ContactWriteStatus::Deleted => Some(l10n::contacts_deleted()),
        ContactWriteStatus::NotDeleted => Some(l10n::contacts_delete_failed()),
        ContactWriteStatus::DeleteUnconfirmed => Some(l10n::contacts_delete_unconfirmed()),
    }
}

#[cfg(test)]
#[path = "pane_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "side_pane_tests.rs"]
pub(crate) mod side_tests;
