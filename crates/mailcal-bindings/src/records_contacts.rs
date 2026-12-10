//! The contacts and recipient-autosuggest FFI records.
//!
//! Split from `records.rs`, which is at the 500-line limit.
//!
//! Everything here is already **unified**: a [`ContactRow`] is one *person*, not one provider
//! card, and the engine decided which cards make up that person. The client's job is to render
//! it and (when [`ContactRow::account_count`] is above one) say that it is a merge, which is
//! the disclosure rule `docs/contacts.md` binds every platform to.

use crate::records_avatar::Avatar;

/// An immutable contacts snapshot for a host to render, ordered A–Z.
#[derive(uniffi::Record)]
pub struct ContactsSnapshot {
    /// The people, ordered by display name (case-insensitively), then by id: every contact, or
    /// those in the chosen address book, narrowed by the search.
    pub rows: Vec<ContactRow>,
    /// The address books under their accounts, in the account order, for a desktop's pane or a
    /// phone's menu on the list's title (`docs/contacts-pane.md`). A client that draws neither
    /// ignores it and never chooses a book.
    pub address_books: Vec<AddressBookGroup>,
}

/// One account's address books in the contacts pane.
#[derive(uniffi::Record)]
pub struct AddressBookGroup {
    /// The account's id, for `PreferenceIntent::SetAddressBookGroupExpanded`.
    pub account: String,
    /// The account's address: the heading.
    pub address: String,
    /// Whether the group shows its books.
    pub expanded: bool,
    /// Its books: the account's default first, then by name.
    pub books: Vec<AddressBookRow>,
}

/// One address book in the contacts pane.
#[derive(uniffi::Record)]
pub struct AddressBookRow {
    /// The account holding the book.
    pub account: String,
    /// The book's provider id; with `account`, the `AddressBookRef` that chooses it.
    pub id: String,
    /// The server's name for the book; empty when it gave none, which the client words.
    pub name: String,
    /// Whether a new contact can be saved into it now.
    pub can_write: bool,
    /// Whether the list is narrowed to this book. No row selected means every contact.
    pub selected: bool,
}

/// One address book, as `Intent::SelectAddressBook` names it.
#[derive(uniffi::Record)]
pub struct AddressBookRef {
    /// The account holding the book.
    pub account: String,
    /// The book's provider id.
    pub address_book: String,
}

/// One contacts-list row: a unified person reduced to what a list cell shows.
#[derive(uniffi::Record)]
pub struct ContactRow {
    /// The person's stable id; passed back to
    /// [`MailcalApp::contact_detail`](crate::MailcalApp::contact_detail) to open it.
    pub id: String,
    /// The display name, or a placeholder when every source card is nameless.
    pub display_name: String,
    /// The address shown under the name; empty for a person with no email.
    pub primary_email: String,
    /// The A–Z section this row files under; `#` when the name starts with a non-letter.
    pub section: String,
    /// The person's monogram, colour and photo. Decoration; hide it from assistive
    /// technology; the row already announces the name.
    pub avatar: Avatar,
    /// How many **accounts** contributed a card. Above one means this row is a merge, and the
    /// client must say so rather than presenting several cards silently as one.
    pub account_count: u32,
}

/// The detail of one unified person: every value, and which accounts supplied it.
#[derive(uniffi::Record)]
pub struct ContactDetail {
    /// The person's stable id.
    pub id: String,
    /// The display name, matching the row's.
    pub display_name: String,
    /// The person's monogram, colour and photo, matching the row's.
    pub avatar: Avatar,
    /// Every email, with the accounts carrying it.
    pub emails: Vec<ContactValue>,
    /// Every phone number, with the accounts carrying it.
    pub phones: Vec<ContactValue>,
    /// Every organisation, with the accounts carrying it.
    pub organizations: Vec<ContactValue>,
    /// Every title/role, with the accounts carrying it.
    pub titles: Vec<ContactValue>,
    /// The distinct accounts this person was assembled from: the explanation a merged row owes.
    pub accounts: Vec<String>,
    /// The source cards behind this person that this account may **edit**.
    ///
    /// An edit names a card, not a person, because a person is several accounts' cards joined
    /// on a shared address. Empty means every source is read-only, and the client shows no
    /// edit affordance rather than one that fails on press. More than one is a merge: the
    /// client asks which card, naming the account (`docs/contacts.md` §3).
    pub editable_cards: Vec<ContactCardRef>,
}

/// One source card, named the way a write names it.
///
/// A card id is unique only within its account, which is why neither half travels alone.
#[derive(uniffi::Record)]
pub struct ContactCardRef {
    /// The account holding the card.
    pub account: String,
    /// The card's provider id.
    pub card: String,
}

/// One address book a new contact may be saved into: a client's "save to…" picker.
///
/// **Writable books only.** A directory, a suggested-contacts source and a shared book the
/// account may only read are places contacts come *from*; offering one produces a save that
/// fails on the server after the user has typed everything in. An empty list means this user
/// has nowhere to save a contact, and the client offers no create at all.
#[derive(uniffi::Record)]
pub struct ContactTarget {
    /// The account holding the book; label it with the address the user knows that account by.
    pub account: String,
    /// The book's provider id, passed back on a create.
    pub address_book: String,
    /// The book's display name, empty when the server gave none.
    pub name: String,
    /// Whether a new contact files here unless the user picks another: the book the contacts pane
    /// narrows to when it can be written, else each account's default book. Preselect the first
    /// such target on offer, else the first target.
    pub is_default: bool,
}

/// The editable half of one contact card: what an editor's form holds.
///
/// The same fields the detail screen shows, so nothing is editable that the app will not
/// display back. A card's postal addresses, notes, anniversaries and photo are **carried
/// through an edit untouched**; they are absent here because no client draws them yet, not
/// because saving destroys them.
///
/// Two rules the core applies to what you send:
///
/// - The formatted name is derived: the two name parts, else the organisation, else the first
///   address. A contact with none of the three is refused rather than filed as a blank row.
/// - A structured name (`N`) is written only when `surname` is non-empty. A card that carries a
///   formatted name and no structured one seeds its **whole** name into `given_name`, and writing
///   components from that would file "Ada Lovelace" as a first name with no surname in every other
///   client the user owns.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ContactEdit {
    /// The given (first) name.
    pub given_name: String,
    /// The surname (family name).
    pub surname: String,
    /// The organisation name. The only field a company contact needs.
    pub organization: String,
    /// The job title or role.
    pub title: String,
    /// The email addresses, in the order the form lists them. Blank entries are dropped.
    pub emails: Vec<String>,
    /// The phone numbers, in the order the form lists them. Blank entries are dropped.
    pub phones: Vec<String>,
}

/// One value on a contact, and the accounts it came from.
#[derive(uniffi::Record)]
pub struct ContactValue {
    /// The value (an email address, phone number, organisation, or title).
    pub value: String,
    /// The distinct accounts carrying it, sorted.
    pub accounts: Vec<String>,
}

/// One ranked recipient suggestion for the composer's To/Cc/Bcc fields.
#[derive(uniffi::Record)]
pub struct RecipientMatch {
    /// The address to insert.
    pub email: String,
    /// The display name; empty when only the address is known.
    pub display_name: String,
    /// Whether a saved contact supplies this address, rather than it being known only from
    /// mail the user has sent. A client may mark the two apart but must not hide the
    /// history-only ones; they are usually the most useful.
    pub is_saved: bool,
}

/// The composer's suggestions for a partially-typed recipient, and the one the list starts with
/// highlighted.
#[derive(uniffi::Record)]
pub struct RecipientSuggestions {
    /// Ranked best first; empty for a blank token.
    pub matches: Vec<RecipientMatch>,
    /// The index in `matches` the list starts with highlighted, the row Return adds; `None` when
    /// none is, so Return adds the token as typed. Up and Down move the highlight from there.
    pub highlighted: Option<u32>,
}

/// The state of the most recent contact write (create or edit), pulled after a
/// `Surface::ContactsStatus` signal.
///
/// A failure is one of three sentences: `NotSaved` (nothing was saved), `Unconfirmed` (it may
/// have been, and the next sync settles which) and `Invalid` (the core refused the form
/// **before** sending anything, so there is something to correct).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Enum)]
pub enum ContactWriteStatus {
    /// No contact write is settling.
    #[default]
    Idle,
    /// A create or edit is in flight.
    Saving,
    /// The most recent write settled and the local view holds the server's copy.
    Saved,
    /// The change was not saved: nothing reached the server (its account or address book is not
    /// connected), or the server refused it.
    NotSaved,
    /// The change may have landed and could not be confirmed.
    Unconfirmed,
    /// The form was refused before anything was sent: it names nothing to file the card
    /// under, or carries a value that is not an email address.
    Invalid,
    /// A delete is in flight.
    Deleting,
    /// The most recent delete settled: the card is gone.
    Deleted,
    /// The card was not deleted: nothing reached the server, or the server refused it.
    NotDeleted,
    /// The delete may have landed and could not be confirmed. The next sync settles which.
    DeleteUnconfirmed,
}
