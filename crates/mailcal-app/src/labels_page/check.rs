//! Whether a name may be given to a label: the one question the page asks while the person types
//! and the write asks before it sends (`docs/labels.md`).

use engine_api::{LabelRename, Provider};
use mailcal_account::sanitize_sender_name;
use mailcal_viewmodel::{
    labels::LabelLook,
    labels_page::{LabelNameProblem, LabelNameQuery, check_label_name},
};

use super::Listed;
use crate::App;

/// The names the app keeps for its own use on a message, which an account would read back as that
/// marking and not as a label.
fn reserved_names() -> Vec<String> {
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
    check_label_name(
        &LabelNameQuery {
            support,
            labels: looks,
            reserved: &reserved_names(),
            reserved_keyword: mailcal_account::DRAFTED_REPLY_KEYWORD,
        },
        name,
        renaming,
    )?;
    // A name this device keeps is stored tidied (runs of space folded, control characters
    // dropped, cut to a length). Refusing what the store would change keeps the check and the
    // stored name the same, so a rename can neither collide unseen nor be cut silently.
    if support.rename == LabelRename::OnDevice && sanitize_sender_name(name) != name {
        return Err(LabelNameProblem::Unusable);
    }
    Ok(())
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
