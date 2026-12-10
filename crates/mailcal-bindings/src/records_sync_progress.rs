//! The sync-progress records: what a host may say about mail arriving, about it not arriving, and
//! about a refresh someone asked for (`docs/sync-progress.md`).

use crate::ControlState;

/// An immutable snapshot of mail-sync progress for a host to render; two surfaces, for two
/// different questions.
///
/// The **bar** ([`active`](Self::active) and its counts) is for a download the user is *waiting
/// on*: adding an account, opening an unsynced folder, an explicit refetch. The **hint**
/// ([`accounts`](Self::accounts)) is for a pass nobody asked for: a poll tick, a push, a boot
/// catch-up, which never opens a bar and instead names the accounts currently pulling mail down.
/// The **pause** ([`throttled`](Self::throttled)) is for an account whose server asked to be
/// left alone for a while: nothing is arriving for it and nothing is wrong, which is the one
/// combination neither of the other two can express. It takes the status line in the hint's
/// place. Pulled via [`crate::MailcalApp::sync_progress`].
#[derive(uniffi::Record)]
pub struct SyncProgressSnapshot {
    /// Whether a **user-awaited** download is running: a host shows the bar while true and
    /// hides it once the pass completes. A background pass never sets it.
    pub active: bool,
    /// Messages committed (host-visible) so far across the folders of that download.
    pub fetched: u64,
    /// The summed expected total across those folders, or `None` until every in-flight
    /// folder has reported one (show an indeterminate bar).
    pub total: Option<u64>,
    /// The accounts whose **background** sync is downloading mail right now, in a stable order.
    /// Empty whenever nothing is arriving unasked, which is almost always: an account appears
    /// only once its pass has actually committed mail, so a poll that finds nothing stays
    /// silent. Never overlaps the bar.
    pub accounts: Vec<AccountSyncProgress>,
    /// The accounts whose server has asked us to **slow down**, in a stable order. Empty
    /// whenever nothing is being made to wait, which is almost always. Takes the status line
    /// ahead of [`accounts`](Self::accounts), and never overlaps it.
    pub throttled: Vec<ThrottledAccount>,
    /// Which refreshes the person asked for are still running: the control they pressed draws
    /// it, whatever the pass finds.
    pub requested_refresh: RequestedRefresh,
}

/// The three refresh controls a person can press, each running from the press until the pass it
/// started, and any re-dial of an unreachable account it started, has ended. A running control is
/// never enabled, so it cannot be pressed again meanwhile (`docs/waiting.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct RequestedRefresh {
    /// The mail list's refresh: the button, the shortcut, pull to refresh.
    pub mail: ControlState,
    /// The calendar's refresh.
    pub calendar: ControlState,
    /// The contacts' refresh.
    pub contacts: ControlState,
}

/// One account a server has asked to wait, and when syncing continues.
///
/// Not an outage and not a failure: the server was reached, answered quickly, and asked for
/// less traffic. The account keeps its mail, its credential and its badge.
#[derive(uniffi::Record)]
pub struct ThrottledAccount {
    /// The account, to be named from the host's own account list, exactly as the hint is.
    pub account_id: String,
    /// Whole minutes until syncing continues, rounded up and never zero, where the server named
    /// an instant. `None` means it refused without saying when; say so rather than invent a
    /// figure. Minutes, not seconds, because a host reads this off a snapshot it does not
    /// re-pull on a clock.
    pub resumes_in_minutes: Option<u32>,
}

/// One account catching up in the background, as far as a status line needs it.
///
/// Two phases, in order, and an account is in exactly one of them. **Folders**: the sync pass;
/// render "3 of 12 folders". `folders_total` is what the pass set out to sync (one, for a push
/// notification that named its folder), so `folders_done` reaching it means the pass finished,
/// not that the mail ran out. **Bodies**; warming every synced message afterwards, the longer
/// half of a first sync: when `warming_bodies` is set, render `bodies_done` instead. There is no
/// body total, because the warm drains against "what is still missing" rather than a list.
#[derive(uniffi::Record)]
pub struct AccountSyncProgress {
    /// The account, to be named from the host's own account list (which already holds the
    /// address it shows everywhere else).
    pub account_id: String,
    /// Folders whose sync has finished this pass.
    pub folders_done: u32,
    /// Folders this pass is syncing in total.
    pub folders_total: u32,
    /// Whether the account is past its folders and warming message bodies. The folder counts
    /// are then final; render `bodies_done` instead.
    pub warming_bodies: bool,
    /// Message bodies warmed so far, with no total to divide by.
    pub bodies_done: u32,
}

/// A surface whose refresh a person can ask for (`MailcalApp::request_refresh`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RefreshSurface {
    /// The mail list.
    Mail,
    /// The calendar.
    Calendar,
    /// The contacts.
    Contacts,
}

impl From<RefreshSurface> for mailcal_app::RefreshSurface {
    fn from(surface: RefreshSurface) -> Self {
        match surface {
            RefreshSurface::Mail => Self::Mail,
            RefreshSurface::Calendar => Self::Calendar,
            RefreshSurface::Contacts => Self::Contacts,
        }
    }
}
