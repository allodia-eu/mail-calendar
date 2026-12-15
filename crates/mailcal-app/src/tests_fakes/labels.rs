//! A fake account's labels: a list kept in memory under the `LabelSupport` a test picks, and
//! every change it was sent.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard},
};

use engine_api::{
    AccountId, Label, LabelAxis, LabelChange, LabelColour, LabelId, LabelReceipt, LabelRename,
    LabelSupport, MailLabels, ProviderError, ProviderResult, Rgb,
};

use super::FakeProvider;

/// What the fake account holds and was sent.
#[derive(Debug)]
pub(crate) struct Held {
    /// The labels it lists, which a sync pass stores.
    pub(crate) labels: Vec<Label>,
    /// Every change it was sent, in order.
    pub(crate) changes: Vec<LabelChange>,
    /// How many times the list was read.
    pub(crate) reads: usize,
    /// What the next changes answer, one each, before any is made.
    pub(crate) failures: VecDeque<ProviderError>,
}

/// A fake account's labels.
#[derive(Debug)]
pub(crate) struct FakeLabels {
    support: LabelSupport,
    held: Mutex<Held>,
}

/// An opaque label id of `axis`.
pub(crate) fn label_id(axis: LabelAxis, text: &str) -> LabelId {
    let prefix = match axis {
        LabelAxis::Keyword => "keyword",
        LabelAxis::Mailbox => "mailbox",
        LabelAxis::Category => "category",
    };
    format!("{prefix}:{text}").parse().expect("a label id")
}

/// A colour of `background` (`#rrggbb`), with `text` drawn on it.
pub(crate) fn colour(background: &str, text: Option<&str>) -> LabelColour {
    let colour = LabelColour::new(background.parse::<Rgb>().expect("a colour"));
    match text {
        Some(text) => colour.with_text(text.parse().expect("a colour")),
        None => colour,
    }
}

impl FakeLabels {
    /// An account of `support` listing `labels`.
    pub(crate) fn new(support: LabelSupport, labels: Vec<Label>) -> Arc<Self> {
        Arc::new(Self {
            support,
            held: Mutex::new(Held {
                labels,
                changes: Vec::new(),
                reads: 0,
                failures: VecDeque::new(),
            }),
        })
    }

    /// An IMAP or JMAP account: keywords, no list, names and colours on the device.
    pub(crate) fn keywords() -> Arc<Self> {
        Self::new(LabelSupport::keywords(), Vec::new())
    }

    /// An Outlook account: categories, a palette of `palette`, a rename that re-tags.
    pub(crate) fn categories(palette: Vec<LabelColour>, labels: Vec<Label>) -> Arc<Self> {
        Self::new(
            LabelSupport::listed(LabelAxis::Category, LabelRename::Retag, palette),
            labels,
        )
    }

    /// A Gmail account: mailboxes nested by `/`, a palette of `palette`, a rename in place.
    pub(crate) fn mailboxes(palette: Vec<LabelColour>, labels: Vec<Label>) -> Arc<Self> {
        Self::new(
            LabelSupport::listed(LabelAxis::Mailbox, LabelRename::InPlace, palette)
                .with_nesting('/'),
            labels,
        )
    }

    pub(crate) fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap()
    }

    /// Someone else changes the list.
    pub(crate) fn changed_elsewhere(&self, labels: Vec<Label>) {
        self.held().labels = labels;
    }
}

impl FakeProvider {
    /// The account offers `labels`.
    pub(crate) fn with_labels(mut self, labels: Arc<FakeLabels>) -> Self {
        self.labels = Some(labels);
        self
    }
}

#[async_trait::async_trait]
impl MailLabels for FakeLabels {
    fn label_support(&self, _account: &AccountId) -> LabelSupport {
        self.support.clone()
    }

    async fn list_labels(&self, _account: &AccountId) -> ProviderResult<Vec<Label>> {
        let mut held = self.held();
        held.reads += 1;
        Ok(held.labels.clone())
    }

    async fn change_label(
        &self,
        _account: &AccountId,
        change: &LabelChange,
    ) -> ProviderResult<LabelReceipt> {
        let axis = self.support.axis;
        let mut held = self.held();
        if let Some(failure) = held.failures.pop_front() {
            return Err(failure);
        }
        held.changes.push(change.clone());
        let listed = self.support.listed;
        let receipt = match change {
            LabelChange::Create { name, colour } => {
                let id = label_id(axis, name);
                if listed {
                    held.labels
                        .push(Label::new(id.clone(), name.clone()).with_colour(*colour));
                }
                Some(id)
            }
            LabelChange::Rename { target, name } => {
                let renamed = label_id(axis, name);
                let in_place = self.support.rename == LabelRename::InPlace;
                for label in held.labels.iter_mut().filter(|label| &label.id == target) {
                    label.name.clone_from(name);
                    if !in_place {
                        label.id = renamed.clone();
                    }
                }
                Some(if in_place { target.clone() } else { renamed })
            }
            LabelChange::Recolour { target, colour } => {
                for label in held.labels.iter_mut().filter(|label| &label.id == target) {
                    label.colour = *colour;
                }
                Some(target.clone())
            }
            LabelChange::Delete { target } => {
                held.labels.retain(|label| &label.id != target);
                None
            }
            _ => None,
        };
        Ok(LabelReceipt::new(receipt))
    }
}
