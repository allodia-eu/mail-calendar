//! How the person reading a folder has sorted and narrowed it, and the menu that changes it
//! (`docs/list-view.md`).
//!
//! The core decides the menu ([`list_view_menu`]): which items are checked, what choosing each one
//! asks for, and which pair of words names the two directions of the chosen key. A client draws
//! it and words it.

/// The one condition a mailbox list can be narrowed to. One at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ListFilter {
    /// Unread mail.
    Unread,
    /// Flagged mail.
    Flagged,
    /// Mail with one of the account's own addresses among its `To` and `Cc` recipients.
    ToMe,
    /// Mail with a file attached.
    HasFiles,
}

impl ListFilter {
    /// Every filter, in the order the menu offers them.
    pub const ALL: [Self; 4] = [Self::Unread, Self::Flagged, Self::ToMe, Self::HasFiles];
}

/// What a mailbox list is ordered by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ListSortKey {
    /// The date.
    #[default]
    Date,
    /// The sender's name, else their address.
    From,
    /// The subject, without its `Re:` and `Fwd:` prefixes.
    Subject,
    /// The message's size.
    Size,
    /// The importance its sender stated (`docs/importance.md`).
    Importance,
    /// Whether it is flagged.
    Flag,
}

impl ListSortKey {
    /// Every key, in the order the menu offers them.
    pub const ALL: [Self; 6] = [
        Self::Date,
        Self::From,
        Self::Subject,
        Self::Size,
        Self::Importance,
        Self::Flag,
    ];
}

/// Which way a [`ListSortKey`] runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ListSortDirection {
    /// Oldest, A, smallest, low, unflagged on top.
    Ascending,
    /// Newest, Z, largest, high, flagged on top.
    #[default]
    Descending,
}

/// A key and its direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ListSort {
    /// What the list is ordered by.
    pub key: ListSortKey,
    /// Which way.
    pub direction: ListSortDirection,
}

impl ListSort {
    /// The direction a key starts in when it is chosen: newest, A, largest, high and flagged on
    /// top, the end of each key a person looks for first.
    #[must_use]
    pub fn starting(key: ListSortKey) -> Self {
        let direction = match key {
            ListSortKey::From | ListSortKey::Subject => ListSortDirection::Ascending,
            ListSortKey::Date | ListSortKey::Size | ListSortKey::Importance | ListSortKey::Flag => {
                ListSortDirection::Descending
            }
        };
        Self { key, direction }
    }
}

/// How the list on screen is sorted and narrowed. Session state: a folder keeps its sort while the
/// app runs, and a filter lasts until it is cleared or another folder opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ListView {
    /// The filter, or `None` for every message.
    pub filter: Option<ListFilter>,
    /// The order.
    pub sort: ListSort,
}

/// The words a direction is offered under. They depend on the key, so the core names the pair
/// and a client translates each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ListDirectionLabel {
    /// Date, ascending.
    OldestOnTop,
    /// Date, descending.
    NewestOnTop,
    /// From or Subject, ascending.
    AOnTop,
    /// From or Subject, descending.
    ZOnTop,
    /// Size, ascending.
    SmallestOnTop,
    /// Size, descending.
    LargestOnTop,
    /// Importance, ascending.
    LowOnTop,
    /// Importance, descending.
    HighOnTop,
    /// Flag, ascending.
    UnflaggedOnTop,
    /// Flag, descending.
    FlaggedOnTop,
}

impl ListDirectionLabel {
    /// The words for `direction` of `key`.
    #[must_use]
    pub fn of(key: ListSortKey, direction: ListSortDirection) -> Self {
        let ascending = direction == ListSortDirection::Ascending;
        match key {
            ListSortKey::Date if ascending => Self::OldestOnTop,
            ListSortKey::Date => Self::NewestOnTop,
            ListSortKey::From | ListSortKey::Subject if ascending => Self::AOnTop,
            ListSortKey::From | ListSortKey::Subject => Self::ZOnTop,
            ListSortKey::Size if ascending => Self::SmallestOnTop,
            ListSortKey::Size => Self::LargestOnTop,
            ListSortKey::Importance if ascending => Self::LowOnTop,
            ListSortKey::Importance => Self::HighOnTop,
            ListSortKey::Flag if ascending => Self::UnflaggedOnTop,
            ListSortKey::Flag => Self::FlaggedOnTop,
        }
    }
}

/// A filter in the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListFilterItem {
    /// The filter the item names.
    pub filter: ListFilter,
    /// Whether it is the one in force.
    pub checked: bool,
    /// What choosing the item sets: the filter, or `None` when it is already in force (choosing
    /// a checked filter clears it).
    pub choose: Option<ListFilter>,
}

/// A sort key in the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListSortKeyItem {
    /// The key the item names.
    pub key: ListSortKey,
    /// Whether the list is ordered by it.
    pub checked: bool,
    /// What choosing the item sets: the current sort when it is already this key, else the key
    /// in its starting direction ([`ListSort::starting`]).
    pub choose: ListSort,
}

/// One of the two directions of the chosen key in the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListDirectionItem {
    /// The words it is offered under.
    pub label: ListDirectionLabel,
    /// Whether the list runs this way.
    pub checked: bool,
    /// What choosing the item sets.
    pub choose: ListSort,
}

/// The list's sort and filter menu: the filters, the sort keys, then the chosen key's two
/// directions, ascending first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListViewMenu {
    /// Every filter, in [`ListFilter::ALL`]'s order.
    pub filters: Vec<ListFilterItem>,
    /// Every sort key, in [`ListSortKey::ALL`]'s order.
    pub sort_keys: Vec<ListSortKeyItem>,
    /// The chosen key's directions: ascending, then descending.
    pub directions: Vec<ListDirectionItem>,
}

/// The menu for a list sorted and narrowed as `view` is.
#[must_use]
pub fn list_view_menu(view: &ListView) -> ListViewMenu {
    let filters = ListFilter::ALL
        .into_iter()
        .map(|filter| {
            let checked = view.filter == Some(filter);
            ListFilterItem {
                filter,
                checked,
                choose: (!checked).then_some(filter),
            }
        })
        .collect();
    let sort_keys = ListSortKey::ALL
        .into_iter()
        .map(|key| {
            let checked = view.sort.key == key;
            ListSortKeyItem {
                key,
                checked,
                choose: if checked {
                    view.sort
                } else {
                    ListSort::starting(key)
                },
            }
        })
        .collect();
    let directions = [ListSortDirection::Ascending, ListSortDirection::Descending]
        .into_iter()
        .map(|direction| ListDirectionItem {
            label: ListDirectionLabel::of(view.sort.key, direction),
            checked: view.sort.direction == direction,
            choose: ListSort {
                key: view.sort.key,
                direction,
            },
        })
        .collect();
    ListViewMenu {
        filters,
        sort_keys,
        directions,
    }
}

#[cfg(test)]
#[path = "list_view_tests.rs"]
mod tests;
