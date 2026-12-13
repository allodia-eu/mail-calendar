use mailcal_bindings::{
    ListDirectionItem, ListDirectionLabel, ListFilter, ListFilterItem, ListSort, ListSortDirection,
    ListSortKey, ListSortKeyItem, ListViewMenu,
};

use super::{ListViewChange, pick_direction, pick_filter, pick_sort_key};

const SENDER_A_TO_Z: ListSort = ListSort {
    key: ListSortKey::From,
    direction: ListSortDirection::Ascending,
};

const SENDER_Z_TO_A: ListSort = ListSort {
    key: ListSortKey::From,
    direction: ListSortDirection::Descending,
};

/// The menu the core sends for a list narrowed to unread mail and sorted by sender, A on top.
fn menu() -> ListViewMenu {
    ListViewMenu {
        filters: vec![
            ListFilterItem {
                filter: ListFilter::Unread,
                checked: true,
                choose: None,
            },
            ListFilterItem {
                filter: ListFilter::HasFiles,
                checked: false,
                choose: Some(ListFilter::HasFiles),
            },
        ],
        sort_keys: vec![ListSortKeyItem {
            key: ListSortKey::Date,
            checked: false,
            choose: ListSort {
                key: ListSortKey::Date,
                direction: ListSortDirection::Descending,
            },
        }],
        directions: vec![
            ListDirectionItem {
                label: ListDirectionLabel::AOnTop,
                checked: true,
                choose: SENDER_A_TO_Z,
            },
            ListDirectionItem {
                label: ListDirectionLabel::ZOnTop,
                checked: false,
                choose: SENDER_Z_TO_A,
            },
        ],
    }
}

#[test]
fn a_pick_sends_what_the_core_said_the_item_chooses() {
    let menu = menu();
    assert_eq!(
        pick_filter(&menu, "unread"),
        Some(ListViewChange::Filter(None)),
        "the checked filter clears"
    );
    assert_eq!(
        pick_filter(&menu, "has-files"),
        Some(ListViewChange::Filter(Some(ListFilter::HasFiles)))
    );
    assert_eq!(
        pick_sort_key(&menu, "date"),
        Some(ListViewChange::Sort(ListSort {
            key: ListSortKey::Date,
            direction: ListSortDirection::Descending,
        }))
    );
    assert_eq!(
        pick_direction(&menu, "descending"),
        Some(ListViewChange::Sort(SENDER_Z_TO_A))
    );
    assert_eq!(pick_filter(&menu, "flagged"), None, "not in this menu");
}
