//! The label intents, from the FFI mirror to the core's own.

use engine_api::{AccountId, LabelId};
use mailcal_app::{Intent as AppIntent, RowRef};

use crate::{SelectedRow, protocol::MessageLabelsIntent};

/// A malformed row or label id drops the whole intent: a selection is one command, and labelling
/// four of five rows silently is worse than labelling none.
pub(crate) fn message_labels_intent(intent: MessageLabelsIntent) -> Result<AppIntent, String> {
    let rows = |rows: Vec<SelectedRow>| -> Result<Vec<RowRef>, String> {
        rows.into_iter()
            .map(|row| crate::row_menu::row_ref(row).ok_or_else(|| "invalid row".to_owned()))
            .collect()
    };
    let ids = |ids: Vec<String>| -> Result<Vec<LabelId>, String> {
        ids.iter()
            .map(|id| id.parse().map_err(|_| "invalid label id".to_owned()))
            .collect()
    };
    Ok(match intent {
        MessageLabelsIntent::Set {
            rows: selected,
            add,
            remove,
        } => AppIntent::SetLabels {
            rows: rows(selected)?,
            add: ids(add)?,
            remove: ids(remove)?,
        },
        MessageLabelsIntent::NewOn {
            rows: selected,
            name,
        } => AppIntent::NewLabelOn {
            rows: rows(selected)?,
            name,
        },
        MessageLabelsIntent::Search { account, label } => AppIntent::SearchLabel {
            account: AccountId::try_from(account.as_str())
                .map_err(|_| "invalid account id".to_owned())?,
            label: ids(vec![label])?.remove(0),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> SelectedRow {
        SelectedRow::Message {
            account: "work".to_owned(),
            key: "m1".to_owned(),
        }
    }

    #[test]
    fn a_set_carries_its_rows_and_ids() {
        let intent = message_labels_intent(MessageLabelsIntent::Set {
            rows: vec![row()],
            add: vec!["keyword:x".to_owned()],
            remove: vec!["category:Red".to_owned()],
        })
        .unwrap();
        let AppIntent::SetLabels { rows, add, remove } = intent else {
            panic!("a Set converts to SetLabels");
        };
        assert_eq!((rows.len(), add.len(), remove.len()), (1, 1, 1));
        assert_eq!(add[0].to_string(), "keyword:x");
    }

    #[test]
    fn one_malformed_row_or_id_drops_the_whole_intent() {
        let bad_row = SelectedRow::Message {
            account: String::new(),
            key: "m1".to_owned(),
        };
        let set = |rows, add: &str| MessageLabelsIntent::Set {
            rows,
            add: vec![add.to_owned()],
            remove: Vec::new(),
        };
        assert!(message_labels_intent(set(vec![row(), bad_row], "keyword:x")).is_err());
        assert!(message_labels_intent(set(vec![row()], "not a label id")).is_err());
    }

    #[test]
    fn a_search_names_its_account_and_label() {
        let intent = message_labels_intent(MessageLabelsIntent::Search {
            account: "work".to_owned(),
            label: "category:Red".to_owned(),
        })
        .unwrap();
        assert!(matches!(intent, AppIntent::SearchLabel { .. }));
    }
}
