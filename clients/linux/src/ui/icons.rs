//! Every icon the Linux client draws, by name, and the bundle that provides the ones Adwaita lacks.
//!
//! A name no theme provides is not an error anywhere in GTK: the widget draws the broken-image
//! glyph and carries on. So every name lives here, where one test asks the theme for each of them,
//! and `cargo xtask check-icons` refuses a name written anywhere else. Which set each comes from
//! and why is `docs/icons.md`; that doc's Linux column is this file.
//!
//! Adwaita's names are themed. The `mailcal-…` names are compiled into the binary
//! (`icons/mailcal.gresource.xml`): icon-development-kit files and this app's own drawings, served
//! under a name no theme ships so they draw the same on every distribution.

use std::sync::Once;

/// Must equal the `prefix` in icons/mailcal.gresource.xml. It is a namespace inside the binary,
/// not an identity, so it does not follow the application id.
pub(super) const RESOURCE_PATH: &str = "/mailcal/icons";

/// Puts the bundled glyphs on the display's icon theme, once. Every surface that draws a
/// `mailcal-…` name calls this first; a second call is free.
pub(super) fn install(display: &gtk::gdk::Display) {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| {
        gtk::gio::resources_register_include!("mailcal.gresource")
            .expect("the bundled icons are compiled into the binary");
        gtk::IconTheme::for_display(display).add_resource_path(RESOURCE_PATH);
    });
}

macro_rules! icons {
    ($($(#[$doc:meta])* $name:ident = $value:expr;)*) => {
        $($(#[$doc])* pub(crate) const $name: &str = $value;)*

        /// Every name above, for the test that each one draws.
        #[cfg(test)]
        pub(crate) const ALL: &[&str] = &[$($name),*];
    };
}

icons! {
    /// A label: the icon-development-kit's tag, on the command bar and the Labels category
    /// (docs/labels.md). The row menu and the reading overflow draw text only.
    LABELS = "mailcal-tag-symbolic";

    // Folders, by role (docs/folder-pane.md, rule 9).
    /// On All Inboxes and on every account's Inbox alike, because the unified row *is* those
    /// inboxes summed.
    INBOX = "mailcal-inbox-symbolic";
    DRAFTS = "document-edit-symbolic";
    SENT = "mail-send-symbolic";
    ARCHIVE = "mailcal-archive-symbolic";
    JUNK = "mail-mark-junk-symbolic";
    TRASH = "user-trash-symbolic";
    FOLDER = "folder-symbolic";
    /// A person rather than a mail glyph, so an account reads as a heading over its folders rather
    /// than as another folder among them.
    ACCOUNT = PERSON;

    // Disclosure: a tree row, and the composer's extra header fields.
    EXPANDED = "pan-down-symbolic";
    COLLAPSED = "pan-end-symbolic";
    HIDE_DETAILS = "pan-up-symbolic";
    SHOW_DETAILS = "pan-down-symbolic";

    // Acting on mail.
    NEW_MESSAGE = "mail-message-new-symbolic";
    REPLY = "mail-reply-sender-symbolic";
    REPLY_ALL = "mail-reply-all-symbolic";
    FORWARD = "mail-forward-symbolic";
    MARK_READ = "mail-read-symbolic";
    MARK_UNREAD = "mail-unread-symbolic";
    FLAG = "starred-symbolic";
    UNFLAG = "non-starred-symbolic";
    /// The importance a row and the composer's picker show (docs/importance.md): Adwaita's own
    /// exclamation mark for high, and a down arrow for low.
    IMPORTANCE_HIGH = "mail-mark-important-symbolic";
    IMPORTANCE_LOW = "go-down-symbolic";
    DELETE_PERMANENTLY = "edit-delete-symbolic";
    SYNC = "view-refresh-symbolic";
    MORE = "view-more-symbolic";
    /// The reading pane's sun/moon button, showing what pressing it does: the sun on a dark
    /// message, the moon on a light one (docs/reading-dark-mode.md).
    LIGHT_BACKGROUND = "mailcal-sun-symbolic";
    DARK_BACKGROUND = "mailcal-moon-symbolic";

    // An event's video meeting (docs/conferencing.md): its heading in the detail and the mark on
    // an event that has one, Copy link, and a number to dial in on.
    VIDEO_MEETING = "camera-video-symbolic";
    COPY = "edit-copy-symbolic";
    DIAL_IN = "call-start-symbolic";
    /// A room on a meeting, in place of an avatar in the scheduling assistant.
    ROOM = "mailcal-building-symbolic";
    /// The mark in the corner of an occurrence of a repeating event on the grid
    /// (docs/calendar.md §4): Adwaita's repeat arrows, the same artwork its media players use.
    REPEATS = "media-playlist-repeat-symbolic";
    /// An event's time, beside its day and hours in the editor and the peek.
    EVENT_TIME = "document-open-recent-symbolic";
    /// An event's place.
    EVENT_LOCATION = "mark-location-symbolic";
    /// An event's notes.
    EVENT_NOTES = "format-justify-left-symbolic";
    /// The people on an event.
    EVENT_PEOPLE = CONTACTS_ALL;
    /// Opens a compact view in a window of its own.
    EXPAND = "view-fullscreen-symbolic";
    /// The event window's action bar (docs/event-editor.md): Save, Discard, Delete and the
    /// scheduling assistant.
    EVENT_SAVE = "document-save-symbolic";
    EVENT_DISCARD = CLOSE;
    EVENT_DELETE = TRASH;
    SCHEDULING = CALENDAR;
    /// A calendar the calendar pane cannot write: GNOME's own read-only padlock
    /// (docs/calendar-pane.md, rule 8).
    READ_ONLY = "changes-prevent-symbolic";
    /// The answer already given, on its button on the invitation card and in an event's detail
    /// (docs/invitations.md).
    ANSWER_CHOSEN = "object-select-symbolic";
    /// The choice in force in a menu of choices: the search scope, the list's filter and sort,
    /// the composer's importance and signature.
    CHOSEN = ANSWER_CHOSEN;

    // General controls.
    ADD = "list-add-symbolic";
    /// Taking one item out of something being edited: an attachment, a contact's field, an event.
    REMOVE = TRASH;
    CLOSE = "window-close-symbolic";
    PREVIOUS = "go-previous-symbolic";
    NEXT = "go-next-symbolic";
    /// Taking a part out of the mail rule being edited: a condition, an exception, a value, an
    /// address, an action. The bin is for deleting a whole rule.
    REMOVE_PART = "list-remove-symbolic";
    /// Moving an item one place earlier or later in an order the server keeps: a mail rule.
    MOVE_UP = "go-up-symbolic";
    MOVE_DOWN = "go-down-symbolic";
    /// The composer popped out of the pane into a window of its own: the box-and-arrow every
    /// platform draws for "open this elsewhere" (docs/reading-window.md).
    POP_OUT = "mailcal-external-link-symbolic";

    // State a row or page reports.
    SENDING = SENT;
    WARNING = "dialog-warning-symbolic";
    /// A message the server refused, kept in the Outbox.
    NOT_SENT = "dialog-error-symbolic";
    WAITING = "document-open-recent-symbolic";
    /// A notice, by severity (docs/notices.md rule 4): a different shape each, so colour is never
    /// the only signal. On the Issues list and on the account's row in the folder pane.
    NOTICE_BLOCKED = "dialog-error-symbolic";
    NOTICE_DEGRADED = WARNING;
    NOTICE_INFORMATIONAL = "dialog-information-symbolic";
    /// A document going out. Not `mail-send`, which the pane gives Sent: an Outbox that looks like
    /// Sent is the one confusion that row exists to prevent.
    OUTBOX = "document-send-symbolic";

    // A drafted reply's gap, which the reply fills rather than a tick: a state, not a control.
    GAP_OPEN = "radio-symbolic";
    GAP_FILLED = "object-select-symbolic";
    ATTACHMENT = "mail-attachment-symbolic";
    /// A person with no photo, and the account a folder tree hangs from.
    PERSON = "avatar-default-symbolic";
    /// The count pane beside a selection: messages, not a folder.
    SELECTED_MAIL = "mail-unread-symbolic";

    // The destination switcher.
    MAIL = "mail-unread-symbolic";
    CALENDAR = "x-office-calendar-symbolic";
    /// From the same mimetype family as the calendar beside it; also the contacts surface's own
    /// empty states.
    CONTACTS = "x-office-address-book-symbolic";
    /// All contacts in the contacts pane: people, where the books under it are books.
    CONTACTS_ALL = "system-users-symbolic";
    ADDRESS_BOOK = CONTACTS;
    SETTINGS = "preferences-system-symbolic";

    // The list header's filter and sort (docs/list-view.md).
    /// The icon-development-kit's funnel, as on Settings → Rules: mail picked out by a condition.
    LIST_VIEW = "mailcal-filter-symbolic";
    FILTER_UNREAD = MARK_UNREAD;
    FILTER_FLAGGED = FLAG;
    FILTER_TO_ME = PERSON;
    FILTER_HAS_FILES = ATTACHMENT;
    CLEAR_FILTER = CLOSE;

    // Around the search field (docs/search.md).
    /// The search form at the end of the field: the same funnel, mail picked out by conditions.
    SEARCH_OPTIONS = LIST_VIEW;
    /// A recent search under the field.
    RECENT_SEARCH = "document-open-recent-symbolic";

    // Why the mail list is empty.
    /// Apple draws its inbox tray here too: the folder holds nothing yet.
    EMPTY_FOLDER = INBOX;
    OUTSIDE_SYNC_DEPTH = "document-open-recent-symbolic";

    // Settings categories (docs/settings.md), one glyph each: a sidebar whose rows share an icon
    // loses the one thing its icons are for.
    SETTINGS_ALLODIA = ACCOUNT;
    SETTINGS_GENERAL = "mailcal-cogged-wheel-symbolic";
    SETTINGS_CALENDAR = CALENDAR;
    SETTINGS_VIDEOCONFERENCING = VIDEO_MEETING;
    /// Not Adwaita's `mail-read`, which is drawn at half opacity to mean *already read*, and in a
    /// sidebar reads as a disabled row.
    SETTINGS_READING = "mailcal-mail-read-symbolic";
    SETTINGS_COMPOSING = DRAFTS;
    SETTINGS_SIGNATURES = "mailcal-signature-symbolic";
    /// How the person writes: Adwaita's formatted-text glyph, not Composing's pencil.
    SETTINGS_WRITING_STYLE = "format-text-rich-symbolic";
    SETTINGS_LABELS = LABELS;
    // Settings → Labels: the row's own controls.
    LABEL_RENAME = "document-edit-symbolic";
    LABEL_COLOUR = "color-select-symbolic";
    /// Mail sorted as it arrives: the icon-development-kit's filter, a funnel of three lines.
    SETTINGS_RULES = "mailcal-filter-symbolic";
    // The rule editor's sections: the mail a rule looks for, the mail it leaves alone, and what it
    // does with what it found.
    RULE_WHEN = "edit-find-symbolic";
    RULE_EXCEPT = "action-unavailable-symbolic";
    RULE_THEN = "go-jump-symbolic";
    /// The reply the server sends for the person: Reply's own arrow.
    SETTINGS_AUTOMATIC_REPLIES = REPLY;
    SETTINGS_NOTIFICATIONS = "mailcal-bell-symbolic";
    SETTINGS_PRIVACY = "channel-secure-symbolic";
    SETTINGS_ACCOUNTS = INBOX;
    SETTINGS_ADVANCED = "mailcal-wrench-symbolic";
    SETTINGS_DIAGNOSTICS = "mailcal-stethoscope-symbolic";
    SETTINGS_ABOUT = "help-about-symbolic";
    /// The button that explains an account's sync technology.
    ACCOUNT_SYNC_TECHNOLOGY_ABOUT = SETTINGS_ABOUT;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{ALL, RESOURCE_PATH, install};

    /// Every name the client draws resolves in Adwaita plus the bundle.
    ///
    /// `Image::from_icon_name` is content with a name nothing provides, so asking a widget for its
    /// icon name proves only that we asked. The theme has to be asked, which is also what fails
    /// when the GResource stops being compiled in or the resource path drifts.
    ///
    /// Adwaita by name, never the display's theme: that is whatever the desktop running the test
    /// chose, and Ubuntu's Yaru ships names Adwaita does not, so a name only Yaru has passes on an
    /// Ubuntu desktop and draws the broken-image glyph in the Flatpak.
    ///
    /// Called from the crate's single `gtk::init` test.
    pub(crate) fn every_icon_resolves_to_a_real_glyph() {
        let display = gtk::gdk::Display::default().expect("a display");
        install(&display);
        assert!(
            gtk::IconTheme::for_display(&display)
                .resource_path()
                .iter()
                .any(|path| path == RESOURCE_PATH),
            "the bundle must be on the display's icon theme"
        );

        let adwaita = gtk::IconTheme::new();
        adwaita.set_theme_name(Some("Adwaita"));
        adwaita.add_resource_path(RESOURCE_PATH);
        let missing = ALL
            .iter()
            .filter(|name| !adwaita.has_icon(name))
            .collect::<std::collections::BTreeSet<_>>();
        assert!(
            missing.is_empty(),
            "Adwaita and the bundle cannot draw {missing:?}"
        );
        assert!(
            !adwaita.has_icon("mailcal-not-an-icon-symbolic"),
            "a theme that answers yes to everything would make the check above meaningless"
        );
    }
}
