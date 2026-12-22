//! Whether a name may be given to a label: the one question the page asks while the person types
//! and the write asks before it sends (`docs/labels.md`).

use engine_api::Provider;
use mailcal_account::sanitize_sender_name;
use mailcal_viewmodel::{
    NewLabel, check_new_label,
    labels::LabelLook,
    labels_page::{LabelNameProblem, LabelNameQuery, check_label_name},
};

use super::Listed;
use crate::App;

/// The names the app keeps for its own use on a message, which an account would read back as that
/// marking and not as a label.
pub(crate) fn reserved_names() -> Vec<String> {
    mailcal_account::drafted_reply_keyword_names()
        .iter()
        .flat_map(|named| named.names().map(str::to_owned))
        .collect()
}

/// Checks `name` for a new label, or for the label `renaming` of `listed`.
pub(super) fn check(
    listed: &Listed,
    name: &str,
    renaming: Option<&str>,
) -> Result<(), LabelNameProblem> {
    check_among(&listed.support, &listed.looks, name, renaming)
}

pub(super) fn check_among(
    support: &engine_api::LabelSupport,
    looks: &[LabelLook],
    name: &str,
    renaming: Option<&str>,
) -> Result<(), LabelNameProblem> {
    with_query(support, looks, |query| {
        check_label_name(query, name, renaming)
    })
}

/// Checks the name typed into the picker's New label by the same check, which applies an
/// existing label of that name instead of refusing it.
pub(crate) fn check_new_among(
    support: &engine_api::LabelSupport,
    looks: &[LabelLook],
    name: &str,
) -> NewLabel {
    with_query(support, looks, |query| check_new_label(query, name))
}

/// Runs `f` over what a name is checked against: the one query both checks above build.
fn with_query<T>(
    support: &engine_api::LabelSupport,
    looks: &[LabelLook],
    f: impl FnOnce(&LabelNameQuery<'_>) -> T,
) -> T {
    f(&LabelNameQuery {
        support,
        labels: looks,
        reserved: &reserved_names(),
        reserved_keyword: mailcal_account::DRAFTED_REPLY_KEYWORD,
        tidy: Some(sanitize_sender_name),
    })
}

impl<P: Provider> App<P> {
    /// Whether `name` may be given to a new label of `account`, or to its label `renaming` (its
    /// id), answered while the person types. The write asks the same question before it sends.
    /// Read from memory, so a UI thread may ask; an account whose labels have not been read
    /// refuses nothing here, and the write checks again.
    ///
    /// # Errors
    ///
    /// The first [`LabelNameProblem`] the name has.
    pub fn label_name_check(
        &self,
        account: &str,
        name: &str,
        renaming: Option<&str>,
    ) -> Result<(), LabelNameProblem> {
        let state = self.labels_state();
        let Some(listed) = state
            .lists
            .iter()
            .find(|(id, _)| id.as_str() == account)
            .and_then(|(id, _)| state.listed(id))
        else {
            return Ok(());
        };
        check(listed, name, renaming)
    }
}
