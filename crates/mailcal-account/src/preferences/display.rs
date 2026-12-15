//! The **display** preferences as this crate stores them: the horizon's serde default and what the
//! user decided about each individual calendar. The values and their bounds (the week start, the
//! clock, light or dark, the calendar's shape and horizon) belong to `mailcal_viewmodel`, which
//! every host shares.
//!
//! Split out of the parent module, which was over the 500-line limit. These are the preferences a
//! user changes to make the app *look* the way they want; its sibling `behavior` holds the ones
//! about how it *reads and composes*, and the parent the rest.

use mailcal_viewmodel::DEFAULT_VISIBLE_HOURS;
use serde::{Deserialize, Serialize};

/// The serde default for [`Preferences::calendar_visible_hours`]: the field is a `u8`, whose own
/// `Default` is **zero**, and a zero-hour day would divide the grid by nothing.
pub(super) fn default_visible_hours() -> u8 {
    DEFAULT_VISIBLE_HOURS
}

/// The serde default for [`CalendarPrefs::visible`]: a calendar nobody has touched is **shown**.
/// `bool`'s own `Default` is `false`, which would hide every calendar the user has never opened the
/// manager for, i.e. all of them.
fn visible_by_default() -> bool {
    true
}

/// What the user has decided about one calendar: whether to draw it, and what colour to draw it in.
///
/// Absent means "untouched", which is **visible, in the server's colour**: not hidden and not
/// grey.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarPrefs {
    /// Whether this calendar's events are drawn. Defaults to shown.
    #[serde(default = "visible_by_default")]
    pub visible: bool,
    /// The user's colour override (`#rrggbb`), or `None` to keep the colour the server sent (which
    /// the core snaps to the nearest palette entry).
    #[serde(default)]
    pub color: Option<String>,
}

impl Default for CalendarPrefs {
    fn default() -> Self {
        Self {
            visible: true,
            color: None,
        }
    }
}

/// Which calendar a new event is filed on unless the user picks another in the editor.
///
/// Stored as the pair that names a calendar, because a calendar id is unique only *within* its
/// account: two accounts can each have a `work`, and the id alone would name both.
///
/// Absent until someone chooses, and a choice can go stale, because the calendar it names may be
/// removed with its account, or turn read-only when a share is downgraded. So this is the *stored*
/// choice, never the effective one; resolving it against the calendars that actually exist is
/// [`crate::Preferences`]'s caller's job, and it happens in exactly one place so four clients
/// cannot disagree about which calendar "the default" is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefaultCalendar {
    /// The owning account's id.
    pub account: String,
    /// The calendar's provider key, unique within that account.
    pub calendar: String,
}
