//! The meeting-service half of the FFI intent surface, nested behind one
//! `Intent::MeetingServices` variant: Settings → Videoconferencing's Zoom section. Each returns at
//! once; the section says what runs (`ZoomSection`) until it ends.

/// A change to the accounts connected at a meeting service for video meetings alone.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum MeetingServiceIntent {
    /// Connect a Zoom account, signing in in the browser. `redirect_uri` is the loopback address
    /// the client listens on, `http://127.0.0.1:<port>/`; Zoom returns to its `/zoom` path,
    /// which the client takes as it takes any redirect. It replaces a browser sign-in still out.
    /// What the browser does is handed back as `AccountPageIntent::SignInBrowserEnded`, as an
    /// account's sign-in is.
    ConnectZoom { redirect_uri: String },
    /// Stop the sign-in `attempt`, which then says nothing.
    CancelSignIn { attempt: u64 },
    /// Disconnect `account` (`ZoomAccount::account`): its meetings are offered no more and its
    /// grant is erased from the host's store. Meetings already made through it stay at Zoom.
    Disconnect { account: String },
}
