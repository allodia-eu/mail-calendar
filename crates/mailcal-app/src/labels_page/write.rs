//! Writing a change to an account's labels through `Engine::edit_label`, and what it came to
//! (`docs/labels.md`). Where the account keeps a name or a colour on this device, that part of
//! the change is kept here and nothing about it is sent.

use engine_api::{
    AccountId, ApiError, FailureClass, LabelChange, LabelColour, LabelColours, LabelId,
    LabelRename, Provider, SyncError,
};
use mailcal_viewmodel::labels_page::{LabelChangeKind, LabelsFailure, LabelsResult};

use super::{Change, Listed, Listing, check::check};
use crate::{App, helpers::generated_idempotency};

impl<P: Provider> App<P> {
    /// Writes `change` and reads the account's labels again.
    pub(super) async fn write_labels(&self, account: &AccountId, change: Change) {
        // A change taken up after its account went is for nobody: the page has said so.
        if !self.labels_uses_mail(account) {
            return;
        }
        let kind = change.kind();
        // The labels as they are now, not as the page last drew them: a change made elsewhere
        // since is found here, by the same check the page asked.
        let result = match self.labels_listing_of(account).await {
            Listing::Listed(listed) => self.apply_label_change(account, &listed, &change).await,
            _ => LabelsResult::Failed(LabelsFailure::Unreachable),
        };
        if !self.labels_uses_mail(account) {
            return;
        }
        self.labels_state().record(kind, result);
        self.read_labels(account).await;
    }

    async fn apply_label_change(
        &self,
        account: &AccountId,
        listed: &Listed,
        change: &Change,
    ) -> LabelsResult {
        let support = &listed.support;
        let device_name = support.rename == LabelRename::OnDevice;
        let device_colour = support.colours == LabelColours::OnDevice;
        let known = |label: &str| listed.looks.iter().any(|look| look.id == label);
        if let Change::Create { colour, .. } | Change::Recolour { colour, .. } = change
            && engine_colour(listed, colour.as_deref()).is_err()
        {
            return LabelsResult::Failed(LabelsFailure::Failed);
        }
        match change {
            Change::Create { name, .. } | Change::Rename { name, .. } => {
                let own = change.label();
                if own.is_some_and(|label| !known(label)) {
                    return LabelsResult::ChangedElsewhere;
                }
                if let Err(problem) = check(listed, name, own) {
                    return LabelsResult::Refused(problem);
                }
                if let Change::Rename { label, name } = change {
                    if listed
                        .looks
                        .iter()
                        .any(|l| l.id == *label && l.name == *name)
                    {
                        return LabelsResult::Done;
                    }
                    if device_name {
                        self.set_local_label_name(account, label, name);
                        return LabelsResult::Done;
                    }
                }
            }
            Change::Recolour { label, colour } => {
                if !known(label) {
                    return LabelsResult::ChangedElsewhere;
                }
                if device_colour {
                    self.set_local_label_colour(account, label, colour.as_deref());
                    return LabelsResult::Done;
                }
            }
            Change::Delete { label } => {
                if !known(label) {
                    return LabelsResult::ChangedElsewhere;
                }
            }
        }
        let Some(engine_change) = engine_change(listed, change) else {
            return LabelsResult::ChangedElsewhere;
        };
        let handle = self.account_handle(account).await;
        let Ok(provider) = crate::settings_accounts::connection(handle.as_ref()) else {
            return LabelsResult::Failed(LabelsFailure::Unreachable);
        };
        let key = generated_idempotency();
        match self
            .engine
            .edit_label(provider, account, &key, &engine_change)
            .await
        {
            Ok(done) => {
                self.keep_on_device(account, listed, change, done.label.as_ref());
                LabelsResult::Done
            }
            Err(err) => self.settle_failure(account, &err, change.kind()),
        }
    }

    /// What this device keeps after the account made the change: the name and colour of a label
    /// just made, nothing for one just removed.
    fn keep_on_device(
        &self,
        account: &AccountId,
        listed: &Listed,
        change: &Change,
        made: Option<&LabelId>,
    ) {
        let support = &listed.support;
        match change {
            Change::Create { name, colour } => {
                let Some(id) = made.map(ToString::to_string) else {
                    return;
                };
                if support.rename == LabelRename::OnDevice {
                    self.set_local_label_name(account, &id, name);
                }
                if support.colours == LabelColours::OnDevice && colour.is_some() {
                    self.set_local_label_colour(account, &id, colour.as_deref());
                }
            }
            Change::Delete { label }
                if support.rename == LabelRename::OnDevice
                    || support.colours == LabelColours::OnDevice =>
            {
                self.forget_local_label(account, label);
            }
            _ => {}
        }
    }

    fn settle_failure(
        &self,
        account: &AccountId,
        err: &ApiError,
        kind: LabelChangeKind,
    ) -> LabelsResult {
        match err {
            // Queued: the page draws it as waiting, and a drain pass sends it.
            ApiError::Sync(SyncError::Provider(provider)) if provider.is_retryable() => {
                log::info!("labels: a change is queued until the account answers");
                LabelsResult::Queued
            }
            // Enqueued behind another change to the account's labels.
            ApiError::Sync(SyncError::Outbox(_)) | ApiError::Busy => LabelsResult::Queued,
            err if err.is_conflict() => match kind {
                LabelChangeKind::Create | LabelChangeKind::Rename => LabelsResult::NameTaken,
                _ => LabelsResult::ChangedElsewhere,
            },
            err => {
                log::info!("labels: the account refused a change ({err})");
                self.note_mail_write_error(account, err);
                LabelsResult::Failed(failure_of(err))
            }
        }
    }
}

/// How a failed change is put to the person.
fn failure_of(err: &ApiError) -> LabelsFailure {
    let ApiError::Sync(SyncError::Provider(provider)) = err else {
        return LabelsFailure::Failed;
    };
    match provider.class() {
        FailureClass::Retryable | FailureClass::RateLimited => LabelsFailure::Unreachable,
        FailureClass::Authentication => LabelsFailure::SignIn,
        FailureClass::Permanent => LabelsFailure::NotPermitted,
        _ => LabelsFailure::Failed,
    }
}

/// The change the engine is sent, or `None` for one the account's labels do not allow: a label id
/// that is not one, or a colour the account does not offer.
fn engine_change(listed: &Listed, change: &Change) -> Option<LabelChange> {
    let target = |label: &str| label.parse::<LabelId>().ok();
    Some(match change {
        Change::Create { name, colour } => LabelChange::Create {
            name: name.clone(),
            colour: engine_colour(listed, colour.as_deref()).ok()?,
        },
        Change::Rename { label, name } => LabelChange::Rename {
            target: target(label)?,
            name: name.clone(),
        },
        Change::Recolour { label, colour } => LabelChange::Recolour {
            target: target(label)?,
            colour: engine_colour(listed, colour.as_deref()).ok()?,
        },
        Change::Delete { label } => LabelChange::Delete {
            target: target(label)?,
        },
    })
}

/// A colour the page did not offer.
struct NotOffered;

/// The account's colour for `hex`: none for none, and an error for one the page did not offer. A
/// colour kept on this device is not the account's, so it is sent as none.
fn engine_colour(listed: &Listed, hex: Option<&str>) -> Result<Option<LabelColour>, NotOffered> {
    let Some(hex) = hex else {
        return Ok(None);
    };
    let hex = hex.to_lowercase();
    if !listed.colours.iter().any(|entry| entry.colour == hex) {
        return Err(NotOffered);
    }
    match &listed.support.colours {
        LabelColours::OnDevice => Ok(None),
        LabelColours::Palette(palette) => palette
            .iter()
            .find(|colour| colour.background.to_string() == hex)
            .copied()
            .map(Some)
            .ok_or(NotOffered),
    }
}
