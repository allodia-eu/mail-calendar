//! How a mailbox list is sorted and narrowed, and the menu that changes it
//! (`docs/list-view.md`). Mirrors `mailcal_viewmodel::list_view`; the value derives are for Linux,
//! which compares and copies these directly.

use mailcal_viewmodel::{
    ListDirectionItem as AppDirectionItem, ListDirectionLabel as AppDirectionLabel,
    ListFilter as AppFilter, ListFilterItem as AppFilterItem, ListSort as AppSort,
    ListSortDirection as AppDirection, ListSortKey as AppKey, ListSortKeyItem as AppKeyItem,
    ListView as AppView, ListViewMenu as AppMenu,
};

/// The one condition a mailbox list can be narrowed to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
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

/// What a mailbox list is ordered by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ListSortKey {
    /// The date.
    Date,
    /// The sender's name, else address.
    From,
    /// The subject, without its reply and forward prefixes.
    Subject,
    /// The size.
    Size,
    /// The importance.
    Importance,
    /// Whether it is flagged.
    Flag,
}

/// Which way a sort runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ListSortDirection {
    /// Smallest, oldest or A first.
    Ascending,
    /// Largest, newest or Z first.
    Descending,
}

/// A key and the way it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ListSort {
    /// What the list is ordered by.
    pub key: ListSortKey,
    /// Which way.
    pub direction: ListSortDirection,
}

/// How the list on screen is sorted and narrowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ListView {
    /// The filter in force, if any. Show it beside the menu's button with a way to clear it.
    pub filter: Option<ListFilter>,
    /// The sort.
    pub sort: ListSort,
}

/// The words a direction is offered under; they depend on the key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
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

/// A filter in the menu.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ListFilterItem {
    /// The filter it names.
    pub filter: ListFilter,
    /// Whether it is in force.
    pub checked: bool,
    /// What choosing it sends in `Intent::SetListFilter`: `None` on the checked one.
    pub choose: Option<ListFilter>,
}

/// A sort key in the menu.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ListSortKeyItem {
    /// The key it names.
    pub key: ListSortKey,
    /// Whether the list is ordered by it.
    pub checked: bool,
    /// What choosing it sends in `Intent::SetListSort`.
    pub choose: ListSort,
}

/// A direction in the menu.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ListDirectionItem {
    /// The words to offer it under.
    pub label: ListDirectionLabel,
    /// Whether the list runs this way.
    pub checked: bool,
    /// What choosing it sends in `Intent::SetListSort`.
    pub choose: ListSort,
}

/// The filter and sort menu, in the order to draw it: filters, sort keys, then the two
/// directions of the chosen key.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ListViewMenu {
    /// The filters.
    pub filters: Vec<ListFilterItem>,
    /// The sort keys.
    pub sort_keys: Vec<ListSortKeyItem>,
    /// The directions, ascending first.
    pub directions: Vec<ListDirectionItem>,
}

macro_rules! mirror {
    ($app:ident <=> $ffi:ident { $($variant:ident),* $(,)? }) => {
        impl From<$app> for $ffi {
            fn from(value: $app) -> Self {
                match value {
                    $($app::$variant => Self::$variant,)*
                }
            }
        }
        impl From<$ffi> for $app {
            fn from(value: $ffi) -> Self {
                match value {
                    $($ffi::$variant => Self::$variant,)*
                }
            }
        }
    };
}

mirror!(AppFilter <=> ListFilter { Unread, Flagged, ToMe, HasFiles });
mirror!(AppKey <=> ListSortKey { Date, From, Subject, Size, Importance, Flag });
mirror!(AppDirection <=> ListSortDirection { Ascending, Descending });
mirror!(AppDirectionLabel <=> ListDirectionLabel {
    OldestOnTop, NewestOnTop, AOnTop, ZOnTop, SmallestOnTop, LargestOnTop, LowOnTop, HighOnTop,
    UnflaggedOnTop, FlaggedOnTop,
});

impl From<AppSort> for ListSort {
    fn from(sort: AppSort) -> Self {
        Self {
            key: sort.key.into(),
            direction: sort.direction.into(),
        }
    }
}

impl From<ListSort> for AppSort {
    fn from(sort: ListSort) -> Self {
        Self {
            key: sort.key.into(),
            direction: sort.direction.into(),
        }
    }
}

impl From<AppView> for ListView {
    fn from(view: AppView) -> Self {
        Self {
            filter: view.filter.map(Into::into),
            sort: view.sort.into(),
        }
    }
}

impl From<AppMenu> for ListViewMenu {
    fn from(menu: AppMenu) -> Self {
        Self {
            filters: menu
                .filters
                .into_iter()
                .map(|item: AppFilterItem| ListFilterItem {
                    filter: item.filter.into(),
                    checked: item.checked,
                    choose: item.choose.map(Into::into),
                })
                .collect(),
            sort_keys: menu
                .sort_keys
                .into_iter()
                .map(|item: AppKeyItem| ListSortKeyItem {
                    key: item.key.into(),
                    checked: item.checked,
                    choose: item.choose.into(),
                })
                .collect(),
            directions: menu
                .directions
                .into_iter()
                .map(|item: AppDirectionItem| ListDirectionItem {
                    label: item.label.into(),
                    checked: item.checked,
                    choose: item.choose.into(),
                })
                .collect(),
        }
    }
}
