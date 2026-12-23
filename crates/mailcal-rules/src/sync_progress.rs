//! The sync-progress view-model: what a host may say about mail arriving in the background.
//!
//! Two surfaces, deliberately separate, because they answer different questions:
//!
//! - **The bar** ([`active`](SyncProgressSnapshot::active) and its counts) is for a download the
//!   user is *waiting on*; adding an account, opening an unsynced folder, an explicit refetch. It
//!   is up from the moment the pass starts, and it is the only thing allowed to take a row of
//!   layout.
//! - **The hint** ([`accounts`](SyncProgressSnapshot::accounts)) is for a pass nobody asked for, a
//!   poll tick, an `IDLE` push, a boot catch-up. It never opens a bar; it names the accounts
//!   currently pulling mail down, and how far through their folders each one is, so a status line
//!   can say so in passing.
//!
//! - **The pause** ([`throttled`](SyncProgressSnapshot::throttled)) is for an account whose server
//!   answered promptly and asked to be left alone for a while. Nothing is arriving for it and
//!   nothing is wrong, which is the one combination the other two surfaces cannot express.
//!
//! Beside the three, [`requested_refresh`](SyncProgressSnapshot::requested_refresh) says which
//! refresh the user asked for is still running, so the control they pressed can show it. It says
//! nothing about how much is arriving and takes no layout.
//!
//! An account appears in the hint only once its pass has actually committed mail. A poll that
//! finds nothing says nothing; otherwise a quiet account would blink a hint on a timer forever.
//!
//! Projected from the engine's per-scope reports, which the app aggregates across the folders and
//! accounts it is syncing. Lives here, in the shared view-model, so every platform renders the
//! same shape.

/// An immutable snapshot of mail-sync progress for a host to render.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncProgressSnapshot {
    /// Whether a **user-awaited** download is running: a host shows the bar while this is true
    /// and hides it once the pass completes. A background pass never sets it; it reports itself
    /// through [`accounts`](Self::accounts) instead.
    pub active: bool,
    /// Messages committed (host-visible) so far across the folders of the awaited download.
    pub fetched: u64,
    /// The summed expected total across those folders, or `None` when not all of them have
    /// reported one yet (show an indeterminate bar).
    pub total: Option<u64>,
    /// The accounts whose **background** sync is downloading mail right now, in a stable order.
    /// Empty whenever nothing is arriving unasked, which is almost always. Never overlaps the
    /// bar: an awaited download is already explained by it, and saying so twice in two places
    /// is noise.
    pub accounts: Vec<AccountSyncProgress>,
    /// The accounts whose server has asked us to **slow down**, in a stable order. Empty
    /// whenever nothing is being made to wait, which is almost always.
    ///
    /// Takes precedence over [`accounts`](Self::accounts) in the one status line a host draws:
    /// a pass that is downloading is already evident from the list filling, and a pass that is
    /// waiting is evident from nothing at all. An account never appears in both, because the
    /// projection drops a paused account from the hint rather than leaving five hosts to order
    /// the two themselves.
    pub throttled: Vec<ThrottledAccount>,
    /// The refreshes someone asked for that have not ended yet, per surface.
    pub requested_refresh: RequestedRefresh,
}

/// Which of the three refreshes a person can ask for is still running.
///
/// A surface is set from the moment its refresh is dispatched until the pass it started has ended,
/// whether that pass downloaded something, found nothing or failed, and until any re-dial of an
/// unreachable account it started has ended too (`docs/accounts.md` rule 16). A client draws the
/// control the person pressed as running while its flag is set, and keeps no timer of its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RequestedRefresh {
    /// A mail refresh (the refresh button, ⌘R, pull to refresh) is running.
    pub mail: bool,
    /// A calendar refresh is running.
    pub calendar: bool,
    /// A contacts refresh is running.
    pub contacts: bool,
}

/// One account a server has asked to wait, and when syncing continues.
///
/// This is **not** an outage and not a failure: the server was reached, answered quickly, and
/// asked for less traffic. The account keeps its mail, its credential and its badge; it is
/// simply not being synced for the moment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThrottledAccount {
    /// The account, to be named from the host's own account list, exactly as the hint is.
    pub account_id: String,
    /// Whole minutes until syncing continues, rounded **up**, where the server named an
    /// instant. `None` means it refused without saying when, and a host says so rather than
    /// inventing a figure.
    ///
    /// Minutes rather than seconds because the figure is read off a snapshot that is not
    /// re-pulled on a clock: a second-by-second countdown would be visibly wrong within a
    /// second of being drawn, while "about a minute" stays true for as long as it is up.
    /// Rounded up, and never zero, so the wait is overstated rather than promised early.
    pub resumes_in_minutes: Option<u32>,
}

/// One account catching up in the background, as far as a status line needs it.
///
/// Catching up has two phases, in order, and an account is in exactly one of them:
///
/// 1. **Folders**: the sync pass itself. The counts render as "3 of 12 folders"; `folders_total` is
///    the number of folders the pass set out to sync (one, for a push notification that named its
///    folder), so `folders_done` reaching it is the pass finishing, not the mail running out.
/// 2. **Bodies**; warming every synced message's body afterwards, which is the longer half on a
///    first sync and used to be entirely invisible. [`warming_bodies`](Self::warming_bodies) says
///    the account is here; [`bodies_done`](Self::bodies_done) is what is still moving.
///
/// There is no body **total**: the warm drains in batches against "what is still missing", so the
/// figure is only ever "how many so far": the same indeterminate case the bar already handles
/// with a `None` total.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountSyncProgress {
    /// The account, to be named from the host's own account list (which already holds the
    /// address it shows everywhere else).
    pub account_id: String,
    /// Folders whose sync has finished this pass.
    pub folders_done: u32,
    /// Folders this pass is syncing in total.
    pub folders_total: u32,
    /// Whether the account is past its folders and warming message bodies. The folder counts
    /// are then final, and a host should render `bodies_done` instead of them.
    pub warming_bodies: bool,
    /// Message bodies warmed so far, with no total to divide by.
    pub bodies_done: u32,
}
