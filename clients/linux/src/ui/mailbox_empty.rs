//! What a folder's list leaves out, drawn where the list is: why it has no rows, and that the
//! server holds more of the folder than this device does.
//!
//! The badge beside the folder counts what the server holds over all time, while the list can
//! only show what sync depth kept (`docs/folder-pane.md`, rules 5, 20 and 36). A folder of older
//! mail then badges its unread above nothing at all, and without this nothing on screen
//! reconciles the two numbers.
//!
//! An empty list shows the notice in place of the list, a page of the pane's stack. A list with
//! rows shows it as the list's last entry ([`footer_data`], drawn by [`footer_widget`]), so it is
//! at the end of the rows and scrolls with them. The same scroller asks the core for the next
//! page of local rows (`mailbox_more`), which is what lets the list reach that end.

use std::{cell::Cell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::{EmptyReason, ListFilter, MailboxListSnapshot};

use super::{
    AppInput,
    list_view_menu::{self, ListViewChange},
    mailbox_entries::FooterData,
    mailbox_more::MoreRows,
};
use crate::{l10n, ui::icons};

/// What the notice drew last, so a render that changes neither the reason nor the folder leaves
/// the widgets, and a button the user just pressed, alone.
#[derive(Clone, PartialEq, Eq)]
struct Drawn {
    reason: Option<EmptyReason>,
    more: Option<FooterData>,
}

impl Drawn {
    fn of(snapshot: &MailboxListSnapshot) -> Self {
        Self {
            reason: snapshot.empty_reason.clone(),
            more: snapshot.more_on_server.as_ref().map(FooterData::of),
        }
    }
}

/// The footer shows under rows that are all there is: a list that still has local rows to grow
/// into is not at its end yet.
fn footer_shown(snapshot: &MailboxListSnapshot) -> bool {
    snapshot.more_on_server.is_some()
        && !snapshot.rows.is_empty()
        && snapshot.rows.len() as u64 >= snapshot.total
}

/// The footer the list ends with, if it ends with one.
pub(super) fn footer_data(snapshot: &MailboxListSnapshot) -> Option<FooterData> {
    snapshot
        .more_on_server
        .as_ref()
        .filter(|_| footer_shown(snapshot))
        .map(FooterData::of)
}

/// Whether the list has nothing to show and says why, in place of the rows.
pub(super) fn shows_placeholder(snapshot: &MailboxListSnapshot) -> bool {
    snapshot.rows.is_empty() && snapshot.empty_reason.is_some()
}

/// The page that stands in for an empty list, and the scroller's watch on its end.
pub(super) struct MailboxNotice {
    page: adw::Bin,
    drawn: Option<Drawn>,
    sender: relm4::Sender<AppInput>,
    more_rows: MoreRows,
}

impl MailboxNotice {
    /// Draws into `page` the notice an empty list calls for, and watches `scroll`, whose list
    /// holds `loaded` of the snapshot's rows.
    pub(super) fn new(
        page: &adw::Bin,
        scroll: &gtk::ScrolledWindow,
        loaded: &Rc<Cell<usize>>,
        sender: &relm4::Sender<AppInput>,
    ) -> Self {
        Self {
            page: page.clone(),
            drawn: None,
            sender: sender.clone(),
            more_rows: MoreRows::new(scroll, loaded, sender),
        }
    }

    /// Takes which revision of the list feed the rows are, if they are the feed's.
    pub(super) fn fed(&self, revision: Option<u64>) {
        self.more_rows.fed(revision);
    }

    /// Draws the notice the snapshot calls for, or takes it away.
    pub(super) fn render(&mut self, snapshot: &MailboxListSnapshot) {
        self.more_rows.render(snapshot);
        let now = Drawn::of(snapshot);
        if self.drawn.as_ref() == Some(&now) {
            return;
        }
        self.draw_placeholder(snapshot);
        self.drawn = Some(now);
    }

    fn draw_placeholder(&self, snapshot: &MailboxListSnapshot) {
        let Some(reason) = snapshot.empty_reason.as_ref() else {
            self.page.set_child(None::<&gtk::Widget>);
            return;
        };
        let page = adw::StatusPage::new();
        // The list is a pane, not a window: libadwaita's page draws its icon at 128px (96px
        // compact), which towers over a two line message. The compact style tightens the title
        // and spacing; the stylesheet brings the icon down to a pane's size.
        page.add_css_class("compact");
        page.add_css_class("mailcal-list-empty");
        match reason {
            EmptyReason::NoMail => {
                // Nothing was held back, so there is no setting to offer: a button here would
                // promise mail that widening cannot find.
                page.set_icon_name(Some(icons::EMPTY_FOLDER));
                page.set_title(l10n::mailbox_empty_no_mail());
            }
            EmptyReason::OutsideSyncDepth { months } => {
                page.set_icon_name(Some(icons::OUTSIDE_SYNC_DEPTH));
                page.set_title(&l10n::mailbox_empty_windowed(i64::from(*months)));
                let more = snapshot
                    .more_on_server
                    .as_ref()
                    .filter(|more| more.can_fetch_older)
                    .map(FooterData::of);
                page.set_description(Some(if more.is_some() {
                    l10n::mailbox_empty_windowed_folder_body()
                } else {
                    l10n::mailbox_empty_windowed_body()
                }));
                // A statement the user cannot act on is half the value, so the page carries the
                // way to the depth setting, as the search horizon strip does, and, for one
                // folder, the way to fetch just that folder's older mail.
                let actions = gtk::Box::new(gtk::Orientation::Vertical, 8);
                actions.set_halign(gtk::Align::Center);
                if let Some(more) = &more {
                    actions.append(&fetch_button(more, true, &self.sender));
                }
                actions.append(&change_button(more.is_none(), &self.sender));
                page.set_child(Some(&actions));
            }
            EmptyReason::Filtered { filter } => {
                // The filter emptied the list, so clearing it is the one thing to offer.
                page.set_icon_name(Some(list_view_menu::filter_icon(*filter)));
                page.set_title(filtered_title(*filter));
                let clear = gtk::Button::with_label(l10n::list_filter_clear());
                clear.add_css_class("pill");
                clear.set_halign(gtk::Align::Center);
                let input = self.sender.clone();
                clear.connect_clicked(move |_| {
                    input.emit(AppInput::SetListView(ListViewChange::Filter(None)));
                });
                page.set_child(Some(&clear));
            }
        }
        self.page.set_child(Some(&page));
    }
}

fn filtered_title(filter: ListFilter) -> &'static str {
    match filter {
        ListFilter::Unread => l10n::list_empty_unread(),
        ListFilter::Flagged => l10n::list_empty_flagged(),
        ListFilter::ToMe => l10n::list_empty_to_me(),
        ListFilter::HasFiles => l10n::list_empty_has_files(),
    }
}

/// The footer entry's widget: what older mail the server holds, and the ways to get it.
pub(super) fn footer_widget(data: &FooterData, sender: &relm4::Sender<AppInput>) -> gtk::Box {
    let footer = gtk::Box::new(gtk::Orientation::Vertical, 8);
    footer.set_margin_top(12);
    footer.set_margin_bottom(12);
    footer.set_margin_start(12);
    footer.set_margin_end(12);
    let label = gtk::Label::new(Some(l10n::mailbox_more_footer()));
    label.add_css_class("dim-label");
    label.set_wrap(true);
    label.set_justify(gtk::Justification::Center);
    footer.append(&label);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    actions.set_halign(gtk::Align::Center);
    if data.can_fetch_older {
        actions.append(&fetch_button(data, false, sender));
    }
    actions.append(&change_button(false, sender));
    footer.append(&actions);
    footer
}

/// Holds this one folder further back. While the core says a fetch runs it is insensitive,
/// so a second press cannot skip a step, and it spins, so the user can see it was heard.
fn fetch_button(more: &FooterData, primary: bool, sender: &relm4::Sender<AppInput>) -> gtk::Button {
    let button = gtk::Button::new();
    let label = gtk::Label::new(Some(l10n::mailbox_more_fetch()));
    if more.fetching {
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        content.set_halign(gtk::Align::Center);
        let spinner = gtk::Spinner::new();
        spinner.set_spinning(true);
        content.append(&spinner);
        content.append(&label);
        button.set_child(Some(&content));
    } else {
        button.set_child(Some(&label));
    }
    if primary {
        button.add_css_class("pill");
        button.add_css_class("suggested-action");
    }
    button.set_sensitive(!more.fetching);
    let input = sender.clone();
    let (account, key) = (more.account.clone(), more.folder.clone());
    button.connect_clicked(move |_| {
        input.emit(AppInput::FetchOlderMessages {
            account: account.clone(),
            key: key.clone(),
        });
    });
    button
}

/// The route to the account's sync depth.
fn change_button(primary: bool, sender: &relm4::Sender<AppInput>) -> gtk::Button {
    let button = gtk::Button::with_label(l10n::mailbox_empty_change());
    if primary {
        button.add_css_class("pill");
        button.add_css_class("suggested-action");
    } else {
        button.add_css_class("flat");
    }
    let input = sender.clone();
    button.connect_clicked(move |_| input.emit(AppInput::OpenSyncDepthSettings));
    button
}

#[cfg(test)]
pub(super) mod tests {
    use mailcal_bindings::{FlatRow, MailboxListSnapshot, MoreOnServer, SnapshotRow};

    use super::{Drawn, footer_shown};
    use crate::ui::model::{blank_avatar, empty_mailbox};

    fn more(months: u32) -> MoreOnServer {
        MoreOnServer {
            account: "acct".to_owned(),
            folder: "inbox".to_owned(),
            months,
            can_fetch_older: true,
            fetching: false,
        }
    }

    /// A list of two rows that is all there is, with the notice's footer.
    pub(super) fn listing_for_widgets() -> MailboxListSnapshot {
        listing(2, 2)
    }

    pub(in crate::ui) fn listing(rows: usize, total: u64) -> MailboxListSnapshot {
        let row = SnapshotRow::Flat {
            row: FlatRow {
                labels: Vec::new(),
                more_labels: 0,
                importance: mailcal_bindings::MessageImportance::Normal,
                account: "acct".to_owned(),
                key: "m".to_owned(),
                subject: "Subject".to_owned(),
                from: "Sender".to_owned(),
                avatar: blank_avatar(),
                date: "2026-08-27".to_owned(),
                unread: true,
                flagged: false,
                draft: false,
                has_attachment: false,
                preview: String::new(),
            },
        };
        MailboxListSnapshot {
            rows: vec![row; rows],
            total,
            total_is_exact: true,
            more_on_server: Some(more(3)),
            ..empty_mailbox()
        }
    }

    #[test]
    fn the_footer_shows_only_under_rows_that_end_the_list() {
        assert!(footer_shown(&listing(2, 2)));
        assert!(
            !footer_shown(&listing(0, 0)),
            "an empty list has the placeholder instead"
        );
        assert!(
            !footer_shown(&listing(2, 5)),
            "the list has local rows still to show"
        );
        let held_in_full = MailboxListSnapshot {
            more_on_server: None,
            ..listing(2, 2)
        };
        assert!(
            !footer_shown(&held_in_full),
            "nothing older is on the server"
        );
    }

    #[test]
    fn a_new_step_redraws_the_notice_and_an_unchanged_snapshot_does_not() {
        let mut snapshot = listing(2, 2);
        let first = Drawn::of(&snapshot);
        assert!(first == Drawn::of(&snapshot));

        snapshot.more_on_server = Some(more(6));
        assert!(
            first != Drawn::of(&snapshot),
            "the folder is held further back now"
        );
    }
}

/// The drawing of the notice, which needs a display: run from the crate's one GTK test.
#[cfg(test)]
pub(super) mod widget_tests {
    use adw::prelude::*;
    use mailcal_bindings::{MailboxListSnapshot, MoreOnServer};

    use super::{footer_data, footer_widget};
    use crate::ui::AppInput;

    /// The footer's fetch button: the first button of the footer's row of actions.
    fn footer_fetch_button(footer: &gtk::Box) -> gtk::Button {
        let actions = footer.last_child().expect("the footer has its actions");
        actions
            .first_child()
            .and_then(|child| child.downcast::<gtk::Button>().ok())
            .expect("the first action is the fetch button")
    }

    fn has_spinner(widget: &gtk::Widget) -> bool {
        widget.is::<gtk::Spinner>()
            || std::iter::successors(widget.first_child(), gtk::Widget::next_sibling)
                .any(|child| has_spinner(&child))
    }

    fn snapshot(fetching: bool) -> MailboxListSnapshot {
        let mut snapshot = super::tests::listing_for_widgets();
        snapshot.more_on_server = Some(MoreOnServer {
            account: "acct".to_owned(),
            folder: "inbox".to_owned(),
            months: 6,
            can_fetch_older: true,
            fetching,
        });
        snapshot
    }

    pub(in crate::ui) fn a_fetching_folders_button_is_busy_and_cannot_be_pressed_again() {
        let (sender, _receiver) = relm4::channel::<AppInput>();
        let draw = |fetching: bool| {
            let data = footer_data(&snapshot(fetching)).expect("the list ends with the footer");
            footer_fetch_button(&footer_widget(&data, &sender))
        };

        let idle = draw(false);
        assert!(idle.is_sensitive());
        assert!(!has_spinner(idle.upcast_ref()));

        let busy = draw(true);
        assert!(!busy.is_sensitive(), "a second press would skip a step");
        assert!(
            has_spinner(busy.upcast_ref()),
            "the press shows it is heard"
        );

        assert!(draw(false).is_sensitive());
    }

    /// The footer is the list's last row, so it scrolls with the rows rather than standing
    /// under the scroller, and the same list without older mail has none.
    pub(in crate::ui) fn the_footer_is_the_last_row_of_the_list() {
        let (sender, _receiver) = relm4::channel::<AppInput>();
        let list = crate::ui::mailbox_list::MessageList::new(&sender);
        let clock = crate::ui::timestamps::MailClock::new("UTC", true);
        let none = std::collections::HashSet::new();
        list.render(&snapshot(false), &none, &clock);
        let entries = list.entries();
        assert_eq!(entries.len(), 3, "two rows and the footer");
        assert!(matches!(
            entries[2].kind,
            crate::ui::mailbox_entries::Kind::Footer(_)
        ));
        let mut held_in_full = snapshot(false);
        held_in_full.more_on_server = None;
        list.render(&held_in_full, &none, &clock);
        assert_eq!(list.entries().len(), 2, "nothing older is on the server");
    }
}
