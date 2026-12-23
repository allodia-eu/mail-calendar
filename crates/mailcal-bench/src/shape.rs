//! How large a seeded mailbox is, and how it is made up.

/// The large folders beside the inbox of an account with many folders.
pub(crate) const LARGE_FOLDERS: usize = 9;
/// The small folders beside them.
pub(crate) const SMALL_FOLDERS: usize = 51;

/// A mailbox to seed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shape {
    /// Conversations newer than all other mail, each of [`Self::deep_size`] messages.
    pub(crate) deep: usize,
    /// Messages in each of those conversations, all in the inbox.
    pub(crate) deep_size: usize,
    /// Messages in the inbox below them.
    pub(crate) inbox: usize,
    /// Messages in each of the [`LARGE_FOLDERS`]; 0 for an account without them.
    pub(crate) large: usize,
    /// Messages in each of the [`SMALL_FOLDERS`].
    pub(crate) small: usize,
}

impl Shape {
    /// Every shape by name, in the order a campaign seeds them.
    pub(crate) const NAMES: [&'static str; 5] = ["2013", "20013", "100013", "many", "deep"];

    /// An account of an inbox, an archive, Sent and Drafts.
    pub(crate) const fn inbox_of(inbox: usize) -> Self {
        Self {
            deep: 0,
            deep_size: 0,
            inbox,
            large: 0,
            small: 0,
        }
    }

    /// The shape called `name`.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Some(match name {
            "2013" => Self::inbox_of(2_013),
            "20013" => Self::inbox_of(20_013),
            "100013" => Self::inbox_of(100_013),
            "many" => Self {
                large: 21_000,
                small: 1_600,
                ..Self::inbox_of(30_013)
            },
            "deep" => Self {
                deep: 60,
                deep_size: 30,
                ..Self::inbox_of(2_013)
            },
            _ => return None,
        })
    }
}
