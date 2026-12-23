//! Writing a change to an account's labels through `Engine::edit_label`, and what it came to
//! (`docs/labels.md`). Where the account keeps a name or a colour on this device, that part of
//! the change is kept here and nothing about it is sent.

use engine_api::{
    AccountId, ApiError, FailureClass, LabelAxis, LabelChange, LabelColour, LabelColours, LabelId,
    LabelRename, Provider, SyncError, keyword_for_label,
};
use mailcal_viewmodel::labels_page::{
    LabelChangeKind, LabelNameProblem, LabelsFailure, LabelsResult,
};

use super::{Change, Listed, Listing, check::check};
use crate::{App, Surface, helpers::generated_idempotency, mail_ops::WriteEnd};

impl<P: Provider> App<P> {
    /// Makes a label called `name` as Settings → Labels does, for the picker's New label…: the
    /// same name check, the same write and the same outcome, which is recorded for the page's
    /// words and signalled as [`Surface::Labels`].
    pub(crate) async fn make_label(&self, account: &AccountId, name: &str) -> LabelsResult {
        let change = Change::Create {
            name: name.to_owned(),
            colour: None,
        };
        let result = self.write_labels_from(account, change, true).await;
        self.observer.surface_changed(Surface::Labels);
        result
    }

    /// Records that the name typed into the picker was refused, for the page's words.
    pub(crate) fn refuse_label_name(&self, problem: LabelNameProblem) {
        self.labels_state().record_from(
            LabelChangeKind::Create,
            LabelsResult::Refused(problem),
            true,
        );
        self.observer.surface_changed(Surface::Labels);
    }

    /// Writes `change` and reads the account's labels again. What it came to is recorded as the
    /// page's outcome and returned.
    pub(super) async fn write_labels(&self, account: &AccountId, change: Change) -> LabelsResult {
        self.write_labels_from(account, change, false).await
    }

    /// [`Self::write_labels`], for New label… in the picker when `from_picker`.
    async fn write_labels_from(
        &self,
        account: &AccountId,
        change: Change,
        from_picker: bool,
    ) -> LabelsResult {
        let kind = change.kind();
        // The account went before the change was taken up.
        if !self.labels_uses_mail(account) {
            self.labels_state()
                .record_from(kind, LabelsResult::AccountGone, from_picker);
            return LabelsResult::AccountGone;
        }
        // The labels as they are now, not as the page last drew them: a change made elsewhere
        // since is found here, by the same check the page asked.
        let result = match self.labels_listing_of(account).await {
            Listing::Listed(listed) => self.apply_label_change(account, &listed, &change).await,
            _ => LabelsResult::Failed(LabelsFailure::Unreachable),
        };
        // The account went while the change was written: what it came to is for nobody.
        if !self.labels_uses_mail(account) {
            self.labels_state()
                .record_from(kind, LabelsResult::AccountGone, from_picker);
            return LabelsResult::AccountGone;
        }
        self.labels_state().record_from(kind, result, from_picker);
        self.read_labels(account).await;
        // Rows, the picker and a renamed label's new id follow the account's list at once.
        self.drop_label_books();
        self.redraw_list(account).await;
        result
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
            Err(err) => self.settle_failure(account, listed, change, &err),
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

    /// What a failed `edit_label` came to for the person.
    fn settle_failure(
        &self,
        account: &AccountId,
        listed: &Listed,
        change: &Change,
        err: &ApiError,
    ) -> LabelsResult {
        match failure_class(err, change.kind()) {
            // Parked by the engine: the page draws it as waiting, and a drain pass sends it.
            Failure::Parked => {
                log::info!("labels: a change is queued until the account answers");
                self.remember_queued_create(account, listed, change);
                LabelsResult::Queued
            }
            // The account has the change; only the record of it is missing.
            Failure::Unrecorded => {
                log::info!("labels: the account made a change that was not recorded");
                let made = match (change, listed.support.axis) {
                    (Change::Create { name, .. }, LabelAxis::Keyword) => {
                        keyword_for_label(name).ok().map(LabelId::Keyword)
                    }
                    _ => None,
                };
                self.keep_on_device(account, listed, change, made.as_ref());
                LabelsResult::Done
            }
            // Not repeated: the list, read again, says whether the account made it.
            Failure::Unknown => {
                log::warn!(
                    "labels: a change may have been made, but the account did not confirm it; it \
                     is not repeated ({err})"
                );
                self.remember_queued_create(account, listed, change);
                LabelsResult::MayHaveSaved
            }
            Failure::Conflict(result) => result,
            Failure::Refused => {
                log::info!("labels: the account refused a change ({err})");
                self.note_mail_write_error(account, err);
                LabelsResult::Failed(failure_of(err))
            }
        }
    }

    /// Keeps, where this device keeps them, the name and colour of a label queued to be made, or
    /// that may have been: its keyword is known now, and the change carries neither. A pass that
    /// settles the change for good without making the label forgets them.
    fn remember_queued_create(&self, account: &AccountId, listed: &Listed, change: &Change) {
        if let Change::Create { name, .. } = change
            && listed.support.axis == LabelAxis::Keyword
            && let Ok(keyword) = keyword_for_label(name)
        {
            self.keep_on_device(account, listed, change, Some(&LabelId::Keyword(keyword)));
        }
    }
}

/// How a failed `edit_label` is told apart.
enum Failure {
    /// The change waits in the outbox.
    Parked,
    /// The account made the change and the engine could not record it.
    Unrecorded,
    /// The account may have made it, and did not say so.
    Unknown,
    /// The account says the label or its name is not as the page had it.
    Conflict(LabelsResult),
    /// Refused, or failed for good.
    Refused,
}

fn failure_class(err: &ApiError, kind: LabelChangeKind) -> Failure {
    match (WriteEnd::of(err), err) {
        (_, ApiError::Sync(SyncError::Unrecorded(_))) => Failure::Unrecorded,
        (WriteEnd::Made | WriteEnd::Waits, _) => Failure::Parked,
        (WriteEnd::Unconfirmed, _) => Failure::Unknown,
        (WriteEnd::Refused, err) if err.is_conflict() => Failure::Conflict(match kind {
            LabelChangeKind::Create | LabelChangeKind::Rename => LabelsResult::NameTaken,
            _ => LabelsResult::ChangedElsewhere,
        }),
        (WriteEnd::Refused, _) => Failure::Refused,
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
