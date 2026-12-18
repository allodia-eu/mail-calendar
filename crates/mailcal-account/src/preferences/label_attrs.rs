//! The name and colour this device keeps for an account's labels (`docs/labels.md`).
//!
//! An IMAP or JMAP account keeps no name or colour for a label: the label on a message is a
//! keyword, which cannot hold either. What the person chose is kept here, by account and label id
//! text, and read by the one resolver that decides how a label looks
//! (`mailcal_viewmodel::labels`). An account that keeps them itself never has an entry.

use serde::{Deserialize, Serialize};

use super::{Preferences, sanitize_sender_name};

/// What this device keeps for one label.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LabelAttrs {
    /// The name shown instead of the account's, or `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The colour, `#rrggbb` in lower case, or `None` for the one derived from the label's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
}

/// `colour` as `#rrggbb` in lower case, or `None` when it is not that.
fn clean_colour(colour: &str) -> Option<String> {
    let hex = colour.strip_prefix('#')?;
    (hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| colour.to_ascii_lowercase())
}

impl Preferences {
    /// What this device keeps for `account`'s labels, by label id text.
    #[must_use]
    pub fn label_attrs_of(&self, account: &str) -> std::collections::BTreeMap<String, LabelAttrs> {
        self.account_label_attrs
            .get(account)
            .cloned()
            .unwrap_or_default()
    }

    /// Records the name shown for `label` of `account`, sanitised as a sender name is. A name
    /// that is empty once sanitised clears it. Returns whether anything changed.
    pub fn set_label_name(&mut self, account: &str, label: &str, name: &str) -> bool {
        let clean = sanitize_sender_name(name);
        self.edit_label_attrs(account, label, |attrs| {
            let new = (!clean.is_empty()).then_some(clean);
            (std::mem::replace(&mut attrs.name, new.clone()) != new).then_some(())
        })
    }

    /// Records the colour drawn for `label` of `account`, or clears it with `None`. A colour that
    /// is not `#rrggbb` changes nothing. Returns whether anything changed.
    pub fn set_label_colour(&mut self, account: &str, label: &str, colour: Option<&str>) -> bool {
        let new = match colour {
            Some(text) => match clean_colour(text) {
                Some(clean) => Some(clean),
                None => return false,
            },
            None => None,
        };
        self.edit_label_attrs(account, label, |attrs| {
            (std::mem::replace(&mut attrs.colour, new.clone()) != new).then_some(())
        })
    }

    /// Forgets what is kept for `label` of `account`, as its deletion does. Returns whether
    /// anything was stored.
    pub fn remove_label_attrs(&mut self, account: &str, label: &str) -> bool {
        let Some(labels) = self.account_label_attrs.get_mut(account) else {
            return false;
        };
        let removed = labels.remove(label).is_some();
        if labels.is_empty() {
            self.account_label_attrs.remove(account);
        }
        removed
    }

    /// Forgets everything kept for `account`'s labels, on removal, so a re-added id does not
    /// inherit the choices made for another mailbox. Returns whether anything was stored.
    pub fn remove_account_label_attrs(&mut self, account: &str) -> bool {
        self.account_label_attrs.remove(account).is_some()
    }

    /// Runs `change` on the entry of `label` (a new one if none), keeps it only while it holds
    /// something, and says whether `change` reported a difference.
    fn edit_label_attrs(
        &mut self,
        account: &str,
        label: &str,
        change: impl FnOnce(&mut LabelAttrs) -> Option<()>,
    ) -> bool {
        let labels = self
            .account_label_attrs
            .entry(account.to_owned())
            .or_default();
        let mut attrs = labels.remove(label).unwrap_or_default();
        let changed = change(&mut attrs).is_some();
        if attrs != LabelAttrs::default() {
            labels.insert(label.to_owned(), attrs);
        }
        if labels.is_empty() {
            self.account_label_attrs.remove(account);
        }
        changed
    }
}

#[cfg(test)]
#[path = "label_attrs_tests.rs"]
mod tests;
