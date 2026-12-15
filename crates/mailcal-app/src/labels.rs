//! An account's labels as a client draws them (`docs/labels.md`): the engine's list, the name and
//! colour this device keeps for the labels of accounts that keep neither, and the one resolver
//! that turns them into looks (`mailcal_viewmodel::labels`).
//!
//! Nothing is cached: a look is built from the store and the preferences on each call, which
//! suits a page or a picker. A surface that draws a label on every row builds the looks of the
//! rows' accounts once per snapshot, not per row.

use std::collections::BTreeMap;

use engine_api::{AccountId, ApiError, Label, LabelAxis, LabelId, LabelSupport, Provider};
use mailcal_viewmodel::labels::{
    LabelLook, LabelPaletteEntry, LocalLabel, label_looks, label_palette,
};

use crate::{App, Surface};

impl<P: Provider> App<P> {
    /// What `account` lets a person do with its labels, or `None` where it keeps none or is not
    /// connected (a shared mailbox of an account that has labels does keep them).
    pub async fn label_support(&self, account: &AccountId) -> Option<LabelSupport> {
        let handle = self.account_handle(account).await?;
        let provider = crate::settings_accounts::connection(Some(&handle)).ok()?;
        self.engine.label_support(provider, account)
    }

    /// `account`'s labels as a client draws them, sorted by name, from the store alone: offline,
    /// and without a connection. Empty where the account keeps none.
    ///
    /// # Errors
    ///
    /// [`ApiError::Store`] when the store cannot be read.
    pub async fn label_looks(&self, account: &AccountId) -> Result<Vec<LabelLook>, ApiError> {
        let Some(support) = self.label_support(account).await else {
            return Ok(Vec::new());
        };
        let labels = self.merged_labels(account, &support).await?;
        let local = self.local_labels(account);
        Ok(label_looks(&labels, &support, &local))
    }

    /// `account`'s labels as the engine lists them, with the keyword labels this device made that
    /// no message carries yet: the one list the page, the picker and a row draw from.
    pub(crate) async fn merged_labels(
        &self,
        account: &AccountId,
        support: &LabelSupport,
    ) -> Result<Vec<Label>, ApiError> {
        let mut labels = self.engine.labels(account).await?;
        labels.retain(|label| !mailcal_account::is_own_keyword(&label.id));
        if support.axis == LabelAxis::Keyword {
            // A label made here is a keyword no message carries yet, which the engine's list
            // cannot name: this device's own entry keeps it on the page and in a picker.
            for id in self
                .local_labels(account)
                .keys()
                .filter_map(|id| id.parse::<LabelId>().ok())
            {
                if let LabelId::Keyword(keyword) = &id
                    && !mailcal_account::is_own_keyword(&id)
                    && !labels.iter().any(|label| label.id == id)
                {
                    labels.push(Label::new(id.clone(), keyword.as_str()));
                }
            }
        }
        Ok(labels)
    }

    /// The colours a picker offers on `account`: the ones its list takes, or the palette where
    /// this device keeps the colour. Empty where the account keeps no labels.
    pub async fn label_colours(&self, account: &AccountId) -> Vec<LabelPaletteEntry> {
        self.label_support(account)
            .await
            .map_or_default(|support| label_palette(&support))
    }

    /// What this device keeps for `account`'s labels, by label id text.
    pub(crate) fn local_labels(&self, account: &AccountId) -> BTreeMap<String, LocalLabel> {
        self.prefs
            .load()
            .label_attrs_of(account.as_str())
            .into_iter()
            .map(|(id, attrs)| {
                (
                    id,
                    LocalLabel {
                        name: attrs.name,
                        colour: attrs.colour,
                    },
                )
            })
            .collect()
    }

    /// Keeps `name` as the name shown for `label` of `account` on this device; blank clears it.
    /// For accounts whose labels carry no name (IMAP, JMAP): elsewhere the name is the account's
    /// to change and this has no effect on what is drawn.
    pub fn set_local_label_name(&self, account: &AccountId, label: &str, name: &str) {
        let (account, label, name) = (account.to_string(), label.to_owned(), name.to_owned());
        self.prefs.edit(move |prefs| {
            prefs.set_label_name(&account, &label, &name);
        });
        self.drop_label_books();
        self.observer.surface_changed(Surface::Settings);
    }

    /// Keeps `colour` (`#rrggbb`) as the colour drawn for `label` of `account` on this device;
    /// `None` returns it to the one derived from the label's id.
    pub fn set_local_label_colour(&self, account: &AccountId, label: &str, colour: Option<&str>) {
        let (account, label, colour) = (
            account.to_string(),
            label.to_owned(),
            colour.map(str::to_owned),
        );
        self.prefs.edit(move |prefs| {
            prefs.set_label_colour(&account, &label, colour.as_deref());
        });
        self.drop_label_books();
        self.observer.surface_changed(Surface::Settings);
    }

    /// Forgets what this device keeps for `label` of `account`, as deleting the label does.
    pub fn forget_local_label(&self, account: &AccountId, label: &str) {
        let (account, label) = (account.to_string(), label.to_owned());
        self.prefs.edit(move |prefs| {
            prefs.remove_label_attrs(&account, &label);
        });
        self.drop_label_books();
    }

    /// Forgets everything kept for `account`'s labels (account removal).
    pub(crate) fn forget_account_labels(&self, account: &str) {
        let account = account.to_owned();
        self.prefs.edit(move |prefs| {
            prefs.remove_account_label_attrs(&account);
        });
    }
}

#[cfg(test)]
#[path = "labels_tests.rs"]
mod tests;
