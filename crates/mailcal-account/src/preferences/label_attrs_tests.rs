use super::*;

#[test]
fn a_name_and_a_colour_are_kept_per_account_and_label() {
    let mut prefs = Preferences::default();
    assert!(prefs.set_label_name("a", "keyword:x", "  Receipts  2026 "));
    assert!(prefs.set_label_colour("a", "keyword:x", Some("#2F6FA8")));
    let kept = prefs.label_attrs_of("a");
    assert_eq!(kept["keyword:x"].name.as_deref(), Some("Receipts 2026"));
    assert_eq!(kept["keyword:x"].colour.as_deref(), Some("#2f6fa8"));
    assert!(prefs.label_attrs_of("b").is_empty());
}

#[test]
fn setting_what_is_already_there_changes_nothing() {
    let mut prefs = Preferences::default();
    prefs.set_label_name("a", "keyword:x", "X");
    assert!(!prefs.set_label_name("a", "keyword:x", "X"));
    assert!(!prefs.set_label_colour("a", "keyword:x", None));
}

#[test]
fn clearing_both_drops_the_entry_and_then_the_account() {
    let mut prefs = Preferences::default();
    prefs.set_label_name("a", "keyword:x", "X");
    prefs.set_label_colour("a", "keyword:x", Some("#2f6fa8"));
    assert!(prefs.set_label_name("a", "keyword:x", "   "));
    assert!(prefs.account_label_attrs["a"].contains_key("keyword:x"));
    assert!(prefs.set_label_colour("a", "keyword:x", None));
    assert!(prefs.account_label_attrs.is_empty());
}

#[test]
fn a_colour_that_is_not_rrggbb_is_refused() {
    let mut prefs = Preferences::default();
    for bad in ["red", "#abc", "2f6fa8", "#2f6fa8ff", "#gggggg"] {
        assert!(
            !prefs.set_label_colour("a", "keyword:x", Some(bad)),
            "{bad}"
        );
    }
    assert!(prefs.account_label_attrs.is_empty());
}

#[test]
fn a_label_and_an_account_can_be_forgotten() {
    let mut prefs = Preferences::default();
    prefs.set_label_name("a", "keyword:x", "X");
    prefs.set_label_name("a", "keyword:y", "Y");
    assert!(prefs.remove_label_attrs("a", "keyword:x"));
    assert!(!prefs.remove_label_attrs("a", "keyword:x"));
    assert!(prefs.remove_account_label_attrs("a"));
    assert!(!prefs.remove_account_label_attrs("a"));
}

#[test]
fn the_entries_survive_a_round_trip_and_an_old_file_has_none() {
    let mut prefs = Preferences::default();
    prefs.set_label_name("a", "keyword:x", "X");
    prefs.set_label_colour("a", "keyword:y", Some("#2f6fa8"));
    let text = toml::to_string(&prefs).unwrap();
    let back: Preferences = toml::from_str(&text).unwrap();
    assert_eq!(back.account_label_attrs, prefs.account_label_attrs);
    assert!(
        toml::from_str::<Preferences>("")
            .unwrap()
            .account_label_attrs
            .is_empty()
    );
}
