//! Settings → Labels as the page draws it, read from memory, so a UI thread may ask
//! (`docs/waiting.md` rule 4).

use engine_api::{LabelAxis, LabelColours, LabelRename, LabelSupport, Provider};
use mailcal_viewmodel::labels_page::{
    LabelDeleteNote, LabelRowView, LabelsAccountRow, LabelsKept, LabelsListState, LabelsOffer,
    LabelsView, LabelsWork,
};

use super::{Job, LabelsState, Listed, Listing};
use crate::App;

/// Where `support` keeps names and colours.
fn kept(support: &LabelSupport) -> LabelsKept {
    if support.rename == LabelRename::OnDevice || support.colours == LabelColours::OnDevice {
        LabelsKept::Device
    } else {
        LabelsKept::Account
    }
}

/// What a delete on an account of `support` adds to its question.
fn delete_note(support: &LabelSupport) -> LabelDeleteNote {
    match support.axis {
        LabelAxis::Keyword => LabelDeleteNote::ForgetsDeviceName,
        LabelAxis::Category => LabelDeleteNote::EventsAndContacts,
        LabelAxis::Mailbox if support.nesting.is_some() => LabelDeleteNote::SublabelsStay,
        LabelAxis::Mailbox => LabelDeleteNote::Plain,
    }
}

/// What the row of a label offers: a colour only where there are colours to choose from. While a
/// change to it waits the row says so, and the core refuses a second one.
fn row(
    listed: &Listed,
    writing: Option<&str>,
    look: &mailcal_viewmodel::labels::LabelLook,
) -> LabelRowView {
    LabelRowView {
        look: look.clone(),
        waiting: listed.waiting(&look.id) || writing == Some(look.id.as_str()),
        can_rename: true,
        can_recolour: !listed.colours.is_empty(),
        can_delete: true,
    }
}

impl LabelsState {
    /// The label the change being written is to.
    fn writing_label(&self) -> Option<&str> {
        self.work().find_map(|job| match job {
            Job::Write { change, .. } => change.label(),
            _ => None,
        })
    }

    fn work_shown(&self) -> Option<LabelsWork> {
        self.work()
            .find_map(|job| match job {
                Job::Write { change, .. } => Some(LabelsWork::Writing(change.kind())),
                _ => None,
            })
            .or_else(|| self.reading_shown().then_some(LabelsWork::Reading))
    }
}

impl<P: Provider> App<P> {
    /// Settings → Labels: every account used for mail with whether it offers labels, the selected
    /// account's labels and every control on them, and what the last change came to. Read from
    /// memory; pulled after [`crate::Surface::Labels`] and [`crate::Surface::Settings`].
    #[must_use]
    pub fn labels_page(&self) -> LabelsView {
        let senders = self.accounts.senders();
        let state = self.labels_state();
        // The picker always names an account while one is used for mail: before the page has
        // first opened, that is the first.
        let selected = state
            .selected
            .clone()
            .filter(|id| senders.iter().any(|(sender, _)| sender == id))
            .or_else(|| senders.first().map(|(id, _)| id.clone()));
        let listing = selected.as_ref().and_then(|id| state.lists.get(id));
        let listed = match listing {
            Some(Listing::Listed(listed)) => Some(listed.as_ref()),
            _ => None,
        };
        let writing = state.writing_label();
        let held = state.held();
        LabelsView {
            accounts: senders
                .iter()
                .map(|(id, email)| LabelsAccountRow {
                    account_id: id.as_str().to_owned(),
                    email: email.clone(),
                    offer: state
                        .offers
                        .get(id)
                        .copied()
                        .unwrap_or(LabelsOffer::NotKnownYet),
                })
                .collect(),
            selected: selected.as_ref().map(|id| id.as_str().to_owned()),
            state: match listing {
                _ if senders.is_empty() => LabelsListState::NoAccounts,
                None | Some(Listing::NotKnownYet) => LabelsListState::Loading,
                Some(Listing::NotConnected) => LabelsListState::NotConnected,
                Some(Listing::NotOffered) => LabelsListState::NotOffered,
                Some(Listing::Failed) => LabelsListState::Failed,
                Some(Listing::Listed(_)) => LabelsListState::Listed,
            },
            labels: listed.map_or_default(|listed| {
                listed
                    .looks
                    .iter()
                    .map(|look| row(listed, writing, look))
                    .collect()
            }),
            creating: listed.map_or_default(Listed::creating),
            can_add: listed.is_some() && !held,
            colours: listed.map_or_default(|listed| listed.colours.clone()),
            max_name_len: listed.and_then(|listed| listed.support.max_name_len),
            kept: listed.map_or(LabelsKept::Account, |listed| kept(&listed.support)),
            delete_note: listed.map_or(LabelDeleteNote::Plain, |listed| {
                delete_note(&listed.support)
            }),
            work: state.work_shown(),
            held,
            picker_held: state.writing(),
            outcome: state.outcome.clone(),
        }
    }
}
