use super::*;

#[test]
fn a_new_key_starts_at_the_end_people_look_for_first() {
    let starting = |key| ListSort::starting(key).direction;
    assert_eq!(starting(ListSortKey::Date), ListSortDirection::Descending);
    assert_eq!(starting(ListSortKey::From), ListSortDirection::Ascending);
    assert_eq!(starting(ListSortKey::Subject), ListSortDirection::Ascending);
    assert_eq!(starting(ListSortKey::Size), ListSortDirection::Descending);
    assert_eq!(
        starting(ListSortKey::Importance),
        ListSortDirection::Descending
    );
    assert_eq!(starting(ListSortKey::Flag), ListSortDirection::Descending);
    assert_eq!(ListSort::starting(ListSortKey::Date), ListSort::default());
}

#[test]
fn the_default_menu_checks_newest_on_top_and_no_filter() {
    let menu = list_view_menu(&ListView::default());
    assert!(menu.filters.iter().all(|item| !item.checked));
    assert_eq!(
        menu.filters
            .iter()
            .map(|item| item.choose)
            .collect::<Vec<_>>(),
        ListFilter::ALL.map(Some).to_vec(),
    );
    let checked: Vec<ListSortKey> = menu
        .sort_keys
        .iter()
        .filter(|item| item.checked)
        .map(|item| item.key)
        .collect();
    assert_eq!(checked, vec![ListSortKey::Date]);
    assert_eq!(
        menu.directions
            .iter()
            .map(|item| (item.label, item.checked))
            .collect::<Vec<_>>(),
        vec![
            (ListDirectionLabel::OldestOnTop, false),
            (ListDirectionLabel::NewestOnTop, true),
        ],
    );
}

#[test]
fn choosing_the_filter_in_force_clears_it() {
    let view = ListView {
        filter: Some(ListFilter::ToMe),
        sort: ListSort::default(),
    };
    let menu = list_view_menu(&view);
    let to_me = menu
        .filters
        .iter()
        .find(|item| item.filter == ListFilter::ToMe)
        .unwrap();
    assert!(to_me.checked);
    assert_eq!(to_me.choose, None);
    let unread = menu
        .filters
        .iter()
        .find(|item| item.filter == ListFilter::Unread)
        .unwrap();
    assert_eq!(
        unread.choose,
        Some(ListFilter::Unread),
        "one filter replaces another"
    );
}

#[test]
fn the_directions_follow_the_chosen_key() {
    let view = ListView {
        filter: None,
        sort: ListSort {
            key: ListSortKey::Size,
            direction: ListSortDirection::Ascending,
        },
    };
    let menu = list_view_menu(&view);
    assert_eq!(
        menu.directions
            .iter()
            .map(|item| (item.label, item.checked, item.choose.direction))
            .collect::<Vec<_>>(),
        vec![
            (
                ListDirectionLabel::SmallestOnTop,
                true,
                ListSortDirection::Ascending
            ),
            (
                ListDirectionLabel::LargestOnTop,
                false,
                ListSortDirection::Descending
            ),
        ],
    );
    let size = menu
        .sort_keys
        .iter()
        .find(|item| item.key == ListSortKey::Size)
        .unwrap();
    assert_eq!(size.choose, view.sort, "the chosen key keeps its direction");
    let from = menu
        .sort_keys
        .iter()
        .find(|item| item.key == ListSortKey::From)
        .unwrap();
    assert_eq!(from.choose, ListSort::starting(ListSortKey::From));
}

#[test]
fn every_key_names_both_of_its_directions() {
    let pairs: Vec<(ListDirectionLabel, ListDirectionLabel)> = ListSortKey::ALL
        .into_iter()
        .map(|key| {
            (
                ListDirectionLabel::of(key, ListSortDirection::Ascending),
                ListDirectionLabel::of(key, ListSortDirection::Descending),
            )
        })
        .collect();
    assert_eq!(
        pairs,
        vec![
            (
                ListDirectionLabel::OldestOnTop,
                ListDirectionLabel::NewestOnTop
            ),
            (ListDirectionLabel::AOnTop, ListDirectionLabel::ZOnTop),
            (ListDirectionLabel::AOnTop, ListDirectionLabel::ZOnTop),
            (
                ListDirectionLabel::SmallestOnTop,
                ListDirectionLabel::LargestOnTop
            ),
            (ListDirectionLabel::LowOnTop, ListDirectionLabel::HighOnTop),
            (
                ListDirectionLabel::UnflaggedOnTop,
                ListDirectionLabel::FlaggedOnTop
            ),
        ],
    );
}
