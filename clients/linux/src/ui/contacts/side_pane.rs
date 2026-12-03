//! The contacts pane (`docs/contacts-pane.md`): beside contacts, the folder pane's column holds
//! All contacts and every account's address books in place of the folder trees, drawn in the
//! folder pane's rows. Choosing a row narrows the list in the core, which answers with the
//! narrowed list and the row marked; nothing here is kept of its own.

use std::collections::HashMap;

use adw::prelude::*;
use gtk::accessible::{Property as AccessibleProperty, State as AccessibleState};

use super::books::{Book, BookGroup, BookInput};
use crate::{
    l10n,
    ui::{
        AppInput,
        folder_pane_rows::{self, GROUP_TITLE, ROW},
        icons, mailbox,
        notice_rules::AccountMark,
    },
};

/// All contacts, then the address books under their accounts, scrolling on their own.
pub(crate) struct AddressBookList {
    scroll: gtk::ScrolledWindow,
    list: gtk::ListBox,
    /// What the rows show, so an unchanged snapshot leaves them, and the focus on one, alone.
    rendered: Option<Drawn>,
    /// What each row stands for, in list order, so the focus follows its row through a rebuild.
    rows: Vec<RowIdentity>,
    sender: relm4::Sender<AppInput>,
}

/// One row of the list: All contacts, an account's heading, or a book.
#[derive(Clone, Debug, PartialEq, Eq)]
enum RowIdentity {
    All,
    Group(String),
    Book(String, String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Drawn {
    groups: Vec<BookGroup>,
    marks: Vec<Option<AccountMark>>,
}

impl AddressBookList {
    pub(crate) fn new(sender: &relm4::Sender<AppInput>) -> Self {
        folder_pane_rows::install_styles();
        let list = gtk::ListBox::new();
        // The highlight is the core's choice, put on the row by `render`; a row's own handler
        // dispatches the choice, as each folder row does.
        list.set_selection_mode(gtk::SelectionMode::Single);
        list.add_css_class("navigation-sidebar");
        list.update_property(&[AccessibleProperty::Label(
            l10n::contacts_pane_address_books(),
        )]);
        list.set_widget_name("address-book-list");
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroll.set_vexpand(true);
        scroll.set_child(Some(&list));
        Self {
            scroll,
            list,
            rendered: None,
            rows: Vec::new(),
            sender: sender.clone(),
        }
    }

    pub(crate) fn widget(&self) -> &gtk::ScrolledWindow {
        &self.scroll
    }

    /// Draws `groups`, each heading wearing its account's mark from `marks` (`docs/notices.md`
    /// rule 6), keyed by the account id a group carries.
    pub(crate) fn render(&mut self, groups: &[BookGroup], marks: &HashMap<String, AccountMark>) {
        let drawn = Drawn {
            groups: groups.to_vec(),
            marks: groups
                .iter()
                .map(|group| marks.get(&group.account).cloned())
                .collect(),
        };
        if self.rendered.as_ref() == Some(&drawn) {
            return;
        }
        let focused = self.focused();
        mailbox::clear(&self.list);
        self.rows.clear();
        let chose_all = groups
            .iter()
            .all(|group| group.books.iter().all(|book| !book.selected));
        let all = all_contacts_row(chose_all, &self.sender);
        self.list.append(&all);
        self.rows.push(RowIdentity::All);
        let mut lit = chose_all.then_some(all);
        for (group, mark) in groups.iter().zip(&drawn.marks) {
            self.list
                .append(&group_row(group, mark.as_ref(), &self.sender));
            self.rows.push(RowIdentity::Group(group.account.clone()));
            if !group.expanded {
                continue;
            }
            for book in &group.books {
                let row = book_row(book, &group.address, &self.sender);
                self.list.append(&row);
                self.rows
                    .push(RowIdentity::Book(book.account.clone(), book.id.clone()));
                if book.selected {
                    lit = Some(row);
                }
            }
        }
        // A chosen book in a shut group has no row to light, and then nothing is: lighting All
        // contacts would claim the list is whole.
        match lit {
            Some(row) => self.list.select_row(Some(&row)),
            None => self.list.unselect_all(),
        }
        if let Some(focused) = focused
            && let Some(index) = self.rows.iter().position(|row| *row == focused)
            && let Some(row) = self.list.row_at_index(i32::try_from(index).unwrap_or(-1))
        {
            row.grab_focus();
        }
        self.rendered = Some(drawn);
    }

    /// The row the keyboard focus is on, if it is in this list.
    fn focused(&self) -> Option<RowIdentity> {
        let row = self
            .list
            .focus_child()?
            .downcast::<gtk::ListBoxRow>()
            .ok()?;
        self.rows.get(usize::try_from(row.index()).ok()?).cloned()
    }

    #[cfg(test)]
    pub(crate) fn list(&self) -> &gtk::ListBox {
        &self.list
    }
}

/// One choosable row: its glyph and title, and the screen reader told whether it is chosen.
fn choosable_row(title: &str, icon: &str, selected: bool) -> adw::ActionRow {
    let row = mailbox::plain_text_row();
    row.add_css_class(ROW);
    row.set_title(title);
    row.set_title_lines(1);
    row.set_tooltip_text(Some(title));
    row.set_activatable(true);
    let glyph = gtk::Image::from_icon_name(icon);
    glyph.set_accessible_role(gtk::AccessibleRole::Presentation);
    row.add_prefix(&glyph);
    row.upcast_ref::<gtk::Widget>()
        .update_state(&[AccessibleState::Selected(Some(selected))]);
    row
}

fn all_contacts_row(selected: bool, sender: &relm4::Sender<AppInput>) -> adw::ActionRow {
    let row = choosable_row(l10n::contacts_pane_all(), icons::CONTACTS_ALL, selected);
    row.set_widget_name("contacts-pane-all");
    let input = sender.clone();
    row.connect_activated(move |_| {
        input.emit(AppInput::ContactsPane(BookInput::Choose(None)));
    });
    row
}

/// An address book: its glyph, its name and, when it cannot be written, a lock. No count
/// (`docs/contacts-pane.md`, rule 4).
fn book_row(book: &Book, address: &str, sender: &relm4::Sender<AppInput>) -> adw::ActionRow {
    let row = choosable_row(&book.name, icons::ADDRESS_BOOK, book.selected);
    // Under the account's heading, in the column a folder's chevron takes.
    row.add_prefix(&folder_pane_rows::disclosure_slot());
    let spoken = row.upcast_ref::<gtk::Widget>();
    spoken.update_property(&[AccessibleProperty::Label(&l10n::a11y_contacts_pane_book(
        &book.name, address,
    ))]);
    if !book.can_write {
        let lock = gtk::Image::from_icon_name(icons::READ_ONLY);
        lock.add_css_class("dim-label");
        lock.set_tooltip_text(Some(l10n::contacts_pane_read_only()));
        lock.update_property(&[AccessibleProperty::Label(l10n::contacts_pane_read_only())]);
        row.add_suffix(&lock);
        spoken.update_property(&[AccessibleProperty::Description(
            l10n::contacts_pane_read_only(),
        )]);
    }
    let (input, key) = (sender.clone(), book.key());
    row.connect_activated(move |_| {
        input.emit(AppInput::ContactsPane(BookInput::Choose(Some(key.clone()))));
    });
    row
}

/// An account's heading: its address, heavier, after the chevron that opens or shuts it, and the
/// account's notice mark as its row in the folder pane wears it. It cannot be chosen; opening the
/// group is its only action, so activating the row is pressing the chevron.
fn group_row(
    group: &BookGroup,
    mark: Option<&AccountMark>,
    sender: &relm4::Sender<AppInput>,
) -> adw::ActionRow {
    let row = mailbox::plain_text_row();
    row.add_css_class(ROW);
    row.add_css_class(GROUP_TITLE);
    row.set_title(&group.address);
    row.set_title_lines(1);
    row.set_tooltip_text(Some(&group.address));
    row.set_selectable(false);
    let chevron = gtk::Button::from_icon_name(if group.expanded {
        icons::EXPANDED
    } else {
        icons::COLLAPSED
    });
    chevron.add_css_class("flat");
    chevron.set_valign(gtk::Align::Center);
    let spoken = if group.expanded {
        l10n::a11y_collapse_account()
    } else {
        l10n::a11y_expand_account()
    };
    chevron.set_tooltip_text(Some(spoken));
    chevron.update_property(&[AccessibleProperty::Label(spoken)]);
    chevron.update_state(&[AccessibleState::Expanded(Some(group.expanded))]);
    let (input, account, expanded) = (sender.clone(), group.account.clone(), group.expanded);
    chevron.connect_clicked(move |_| {
        input.emit(AppInput::ContactsPane(BookInput::Expand {
            account: account.clone(),
            expanded: !expanded,
        }));
    });
    let icon = gtk::Image::from_icon_name(icons::ACCOUNT);
    icon.set_accessible_role(gtk::AccessibleRole::Presentation);
    // `AdwActionRow` puts each new prefix before the ones it holds.
    row.add_prefix(&icon);
    row.add_prefix(&chevron);
    row.set_activatable_widget(Some(&chevron));
    if let Some(mark) = mark {
        folder_pane_rows::wear_mark(&row, mark);
    }
    row
}
