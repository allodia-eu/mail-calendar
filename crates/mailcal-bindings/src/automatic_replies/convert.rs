//! Putting Settings → Automatic replies together from what the core holds
//! (`docs/automatic-replies.md`, `docs/waiting.md`): while a change is written the form's fields
//! are held and the control that started it runs; while the reply is read, Refresh runs.

use mailcal_viewmodel::automatic_replies as vm;

use super::records::{
    AutomaticRepliesAccount, AutomaticRepliesChangeKind, AutomaticRepliesFailure,
    AutomaticRepliesOffer, AutomaticRepliesOutcome, AutomaticRepliesPage, AutomaticRepliesRemedy,
    AutomaticRepliesState, AutomaticReplyAudience, AutomaticReplyAudiencePicker,
    AutomaticReplyBody, AutomaticReplyForm, AutomaticReplyMessage, AutomaticReplyMoment,
    AutomaticReplyRefusal, AutomaticReplyResult, AutomaticReplyRulesEffect, AutomaticReplyText,
    AutomaticReplyWindow,
};
use crate::ControlState;

fn control(enabled: bool, running: bool) -> ControlState {
    ControlState {
        enabled: enabled && !running,
        running,
    }
}

/// The page for `view`; `remedy` is what a client offers beside a failed read.
pub(super) fn page(
    view: vm::AutomaticRepliesView,
    remedy: Option<AutomaticRepliesRemedy>,
) -> AutomaticRepliesPage {
    let field = control(!view.fields_held, false);
    let saving = view.work == Some(vm::ReplyWork::Writing(vm::ReplyChangeKind::Save));
    AutomaticRepliesPage {
        accounts: view
            .accounts
            .into_iter()
            .map(|account| AutomaticRepliesAccount {
                account_id: account.account_id,
                email: account.email,
                offer: account.offer.into(),
            })
            .collect(),
        selected: view.selected,
        picker: control(!view.picker_held, false),
        state: view.state.into(),
        form: view.form.map(|form| {
            let window = form.window.map(Into::into);
            let moment = |moment: vm::ReplyMomentView| AutomaticReplyMoment {
                date: moment.date,
                time: moment.time,
                control: field,
            };
            AutomaticReplyForm {
                enabled: form.enabled,
                switch: field,
                sending_now: form.sending_now,
                window,
                start: window.map(|_| moment(form.start.clone())),
                end: window.map(|_| moment(form.end.clone())),
                subject: form.subject.map(|text| AutomaticReplyText {
                    text,
                    control: field,
                }),
                message: AutomaticReplyMessage {
                    body: match form.message.body {
                        vm::ReplyBody::Html(html) => AutomaticReplyBody::Html { html },
                        vm::ReplyBody::Text(text) => AutomaticReplyBody::Text { text },
                    },
                    preview: form.message.preview,
                    seed: form.message.seed,
                    control: field,
                },
                audience: (form.audiences.len() > 1).then(|| AutomaticReplyAudiencePicker {
                    selected: form.audience.into(),
                    offered: form.audiences.iter().copied().map(Into::into).collect(),
                    control: field,
                }),
                refusal: form.refusal.filter(|_| form.changed).map(Into::into),
                save: control(form.can_save, saving),
                discard: form.changed.then(|| control(!view.held, false)),
            }
        }),
        read_failed: view.read_failed.map(Into::into),
        refresh: control(!view.held, view.work == Some(vm::ReplyWork::Reading)),
        remedy,
        outcome: view.outcome.map(|outcome| AutomaticRepliesOutcome {
            serial: outcome.serial,
            account_id: outcome.account_id,
            change: outcome.change.into(),
            result: outcome.result.into(),
            transient: outcome.transient,
        }),
    }
}

impl From<vm::ReplyOffer> for AutomaticRepliesOffer {
    fn from(offer: vm::ReplyOffer) -> Self {
        match offer {
            vm::ReplyOffer::Offered => Self::Offered,
            vm::ReplyOffer::NotOffered => Self::NotOffered,
            vm::ReplyOffer::NotConnected => Self::NotConnected,
            vm::ReplyOffer::NotKnownYet => Self::NotKnownYet,
        }
    }
}

impl From<vm::ReplyFailure> for AutomaticRepliesFailure {
    fn from(failure: vm::ReplyFailure) -> Self {
        match failure {
            vm::ReplyFailure::Unreachable => Self::Unreachable,
            vm::ReplyFailure::SignIn => Self::SignIn,
            vm::ReplyFailure::NotPermitted => Self::NotPermitted,
            vm::ReplyFailure::StorageFull => Self::StorageFull,
            vm::ReplyFailure::NotAccepted => Self::NotAccepted,
            vm::ReplyFailure::Failed => Self::Failed,
        }
    }
}

impl From<vm::ReplyListState> for AutomaticRepliesState {
    fn from(state: vm::ReplyListState) -> Self {
        match state {
            vm::ReplyListState::NoAccounts => Self::NoAccounts,
            vm::ReplyListState::Loading => Self::Loading,
            vm::ReplyListState::NotConnected => Self::NotConnected,
            vm::ReplyListState::NotOffered => Self::NotOffered,
            vm::ReplyListState::Failed(failure) => Self::Failed {
                failure: failure.into(),
            },
            vm::ReplyListState::Read => Self::Read,
        }
    }
}

impl From<vm::ReplyAudienceView> for AutomaticReplyAudience {
    fn from(audience: vm::ReplyAudienceView) -> Self {
        match audience {
            vm::ReplyAudienceView::Everyone => Self::Everyone,
            vm::ReplyAudienceView::Contacts => Self::Contacts,
            vm::ReplyAudienceView::Organization => Self::Organization,
            vm::ReplyAudienceView::OrganizationAndContacts => Self::OrganizationAndContacts,
            vm::ReplyAudienceView::ContactsInOrganization => Self::ContactsInOrganization,
        }
    }
}

impl From<AutomaticReplyAudience> for vm::ReplyAudienceView {
    fn from(audience: AutomaticReplyAudience) -> Self {
        match audience {
            AutomaticReplyAudience::Everyone => Self::Everyone,
            AutomaticReplyAudience::Contacts => Self::Contacts,
            AutomaticReplyAudience::Organization => Self::Organization,
            AutomaticReplyAudience::OrganizationAndContacts => Self::OrganizationAndContacts,
            AutomaticReplyAudience::ContactsInOrganization => Self::ContactsInOrganization,
        }
    }
}

impl From<vm::ReplyWindow> for AutomaticReplyWindow {
    fn from(window: vm::ReplyWindow) -> Self {
        match window {
            vm::ReplyWindow::EitherEnd => Self::EitherEnd,
            vm::ReplyWindow::BothEnds => Self::BothEnds,
        }
    }
}

impl From<vm::ReplyRefusal> for AutomaticReplyRefusal {
    fn from(refusal: vm::ReplyRefusal) -> Self {
        match refusal {
            vm::ReplyRefusal::NoMessage => Self::NoMessage,
            vm::ReplyRefusal::EndNotAfterStart => Self::EndNotAfterStart,
            vm::ReplyRefusal::NeedsBothEnds => Self::NeedsBothEnds,
            vm::ReplyRefusal::NotHeld => Self::NotHeld,
        }
    }
}

impl From<vm::ReplyChangeKind> for AutomaticRepliesChangeKind {
    fn from(change: vm::ReplyChangeKind) -> Self {
        match change {
            vm::ReplyChangeKind::Save => Self::Save,
            vm::ReplyChangeKind::TurnOff => Self::TurnOff,
        }
    }
}

impl From<vm::ReplyResult> for AutomaticReplyResult {
    fn from(result: vm::ReplyResult) -> Self {
        let effect = |effect| match effect {
            vm::ReplyRulesEffect::SwitchedOff => AutomaticReplyRulesEffect::SwitchedOff,
            vm::ReplyRulesEffect::StillOff => AutomaticReplyRulesEffect::StillOff,
            vm::ReplyRulesEffect::Unknown => AutomaticReplyRulesEffect::Unknown,
        };
        match result {
            vm::ReplyResult::Saved { rules } => Self::Saved {
                rules: rules.map(effect),
            },
            vm::ReplyResult::ChangedElsewhere => Self::ChangedElsewhere,
            vm::ReplyResult::MayHaveSaved => Self::MayHaveSaved,
            vm::ReplyResult::Refused { failure } => Self::Refused {
                failure: failure.into(),
            },
            vm::ReplyResult::AccountGone => Self::AccountGone,
        }
    }
}
