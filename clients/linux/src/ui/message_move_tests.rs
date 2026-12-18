//! The rows a row's menu acts on.

use mailcal_bindings::SelectedRow;

use super::MoveContext;

fn message(account: &str, key: &str) -> SelectedRow {
    SelectedRow::Message {
        account: account.to_owned(),
        key: key.to_owned(),
    }
}

#[test]
fn a_row_in_the_selection_acts_on_the_selection_and_any_other_on_itself() {
    let selection = vec![message("a", "m1"), message("a", "m2")];
    let context = MoveContext::new(selection.clone());
    assert_eq!(context.rows_for(&message("a", "m2")), selection);
    assert_eq!(context.rows_for(&message("a", "m3")), [message("a", "m3")]);
}
