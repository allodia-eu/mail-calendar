//! The labels a mail row and an open message carry, as looks (`docs/labels.md`, "Showing").
//!
//! An [`AccountLabels`] is built once per account for a snapshot and answers every row of that
//! account: it holds the account's looks, what the account is (`LabelSupport`) and what this
//! device keeps, so a label the list does not know still gets a look.

use std::collections::BTreeMap;

use engine_core::mail::{Label, LabelId, LabelMailboxes, LabelSupport};

use crate::labels::{LabelLook, LocalLabel, label_looks, look_of};

/// How many labels a list row draws before the rest are counted ([`RowLabels::more`]). A header
/// draws every label.
pub const ROW_LABELS_SHOWN: usize = 3;

/// The labels a list row draws.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RowLabels {
    /// The first [`ROW_LABELS_SHOWN`] labels, in the account's order.
    pub shown: Vec<LabelLook>,
    /// How many more the row carries; a client words it as "+N".
    pub more: u32,
    /// Every label the row carries, in the account's order: what the row menu's Labels submenu
    /// marks (`docs/row-actions.md`, rule 11). Not carried across the FFI.
    pub all: Vec<LabelLook>,
}

impl RowLabels {
    /// The row's labels from every look it carries, in the order given.
    #[must_use]
    pub fn of(looks: Vec<LabelLook>) -> Self {
        let more = looks.len().saturating_sub(ROW_LABELS_SHOWN);
        Self {
            shown: looks.iter().take(ROW_LABELS_SHOWN).cloned().collect(),
            more: u32::try_from(more).unwrap_or(u32::MAX),
            all: looks,
        }
    }

    /// Whether the row carries no label.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.shown.is_empty()
    }
}

/// One account's labels as its rows draw them.
#[derive(Debug, Clone)]
pub struct AccountLabels {
    looks: BTreeMap<String, LabelLook>,
    support: LabelSupport,
    local: BTreeMap<String, LocalLabel>,
    label_mailboxes: LabelMailboxes,
    hidden: fn(&LabelId) -> bool,
}

impl AccountLabels {
    /// The labels `listed` by an account that offers `support`, looked up in `local` where the
    /// device keeps names and colours. `label_mailboxes` says which of its folders are labels.
    #[must_use]
    pub fn new(
        listed: &[Label],
        support: LabelSupport,
        local: BTreeMap<String, LocalLabel>,
        label_mailboxes: LabelMailboxes,
    ) -> Self {
        let looks = label_looks(listed, &support, &local)
            .into_iter()
            .map(|look| (look.id.clone(), look))
            .collect();
        Self {
            looks,
            support,
            local,
            label_mailboxes,
            hidden: |_| false,
        }
    }

    /// Leaves out of [`Self::looks_of`] and [`Self::listed`] every label `hidden` is true of: the
    /// markers the app puts on mail itself, which are never labels.
    #[must_use]
    pub fn hiding(mut self, hidden: fn(&LabelId) -> bool) -> Self {
        self.hidden = hidden;
        self.looks.retain(|text, _| {
            text.parse::<LabelId>()
                .map_or(true, |id| !(self.hidden)(&id))
        });
        self
    }

    /// What the account lets a person do with its labels.
    #[must_use]
    pub fn support(&self) -> &LabelSupport {
        &self.support
    }

    /// Which of the account's folders are labels: what a message's labels are read with.
    #[must_use]
    pub fn label_mailboxes(&self) -> &LabelMailboxes {
        &self.label_mailboxes
    }

    /// Every label the account lists, in its order.
    #[must_use]
    pub fn listed(&self) -> Vec<LabelLook> {
        let mut looks: Vec<LabelLook> = self.looks.values().cloned().collect();
        looks.sort_by_cached_key(|look| (look.name.to_lowercase(), look.id.clone()));
        looks
    }

    /// The looks of `ids`, in the account's order (by name, ignoring case, then id). A label the
    /// account's list does not hold is shown by its text, as the keyword or category it is.
    #[must_use]
    pub fn looks_of(&self, ids: &[LabelId]) -> Vec<LabelLook> {
        let mut looks: Vec<LabelLook> = ids
            .iter()
            .filter(|id| !(self.hidden)(id))
            .map(|id| self.look(id))
            .collect();
        looks.sort_by_cached_key(|look| (look.name.to_lowercase(), look.id.clone()));
        looks.dedup_by(|a, b| a.id == b.id);
        looks
    }

    fn look(&self, id: &LabelId) -> LabelLook {
        let text = id.to_string();
        if let Some(look) = self.looks.get(&text) {
            return look.clone();
        }
        let name = text.split_once(':').map_or(text.as_str(), |(_, rest)| rest);
        look_of(
            &Label::new(id.clone(), name),
            &self.support,
            self.local.get(&text),
        )
    }
}

#[cfg(test)]
#[path = "label_rows_tests.rs"]
mod tests;
