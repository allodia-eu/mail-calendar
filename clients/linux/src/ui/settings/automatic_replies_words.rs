//! Settings → Automatic replies in words: every kind, reason and outcome the core's records carry,
//! worded from the catalog (`docs/automatic-replies.md`). The core decides what each one is; this
//! file only says it, and formats the days.

use mailcal_bindings::{
    AutomaticRepliesAccount, AutomaticRepliesChangeKind, AutomaticRepliesFailure,
    AutomaticRepliesOffer, AutomaticRepliesOutcome, AutomaticReplyAudience,
    AutomaticReplyFormatting, AutomaticReplyRefusal, AutomaticReplyResult,
    AutomaticReplyRulesEffect,
};

use crate::{
    l10n,
    ui::{settings::per_account::account_label, timestamps},
};

/// What the picker says beside an account that offers no automatic reply; nothing for one that
/// does.
pub(super) fn offer(offer: AutomaticRepliesOffer) -> Option<&'static str> {
    match offer {
        AutomaticRepliesOffer::Offered => None,
        AutomaticRepliesOffer::NotOffered => Some(l10n::automatic_replies_offer_not_offered()),
        AutomaticRepliesOffer::NotConnected => Some(l10n::automatic_replies_offer_not_connected()),
        AutomaticRepliesOffer::NotKnownYet => Some(l10n::automatic_replies_offer_not_known_yet()),
    }
}

pub(super) fn account(account: &AutomaticRepliesAccount) -> String {
    account_label(&account.email, offer(account.offer))
}

pub(super) fn failure(failure: AutomaticRepliesFailure) -> &'static str {
    match failure {
        AutomaticRepliesFailure::Unreachable => l10n::automatic_replies_failure_unreachable(),
        AutomaticRepliesFailure::SignIn => l10n::automatic_replies_failure_sign_in(),
        AutomaticRepliesFailure::NotPermitted => l10n::automatic_replies_failure_not_permitted(),
        AutomaticRepliesFailure::StorageFull => l10n::automatic_replies_failure_storage_full(),
        AutomaticRepliesFailure::NotAccepted => l10n::automatic_replies_failure_not_accepted(),
        AutomaticRepliesFailure::Failed => l10n::automatic_replies_failure_failed(),
    }
}

pub(super) fn audience(audience: AutomaticReplyAudience) -> &'static str {
    match audience {
        AutomaticReplyAudience::Everyone => l10n::automatic_replies_audience_everyone(),
        AutomaticReplyAudience::Contacts => l10n::automatic_replies_audience_contacts(),
        AutomaticReplyAudience::Organization => l10n::automatic_replies_audience_organization(),
        AutomaticReplyAudience::OrganizationAndContacts => {
            l10n::automatic_replies_audience_organization_and_contacts()
        }
        AutomaticReplyAudience::ContactsInOrganization => {
            l10n::automatic_replies_audience_contacts_in_organization()
        }
    }
}

pub(super) fn refusal(refusal: AutomaticReplyRefusal) -> &'static str {
    match refusal {
        AutomaticReplyRefusal::NoMessage => l10n::automatic_replies_refusal_no_message(),
        AutomaticReplyRefusal::EndsBeforeStart => {
            l10n::automatic_replies_refusal_ends_before_start()
        }
        AutomaticReplyRefusal::NeedsBothDays => l10n::automatic_replies_refusal_needs_both_days(),
        AutomaticReplyRefusal::NotHeld => l10n::automatic_replies_refusal_not_held(),
    }
}

pub(super) fn formatting(formatting: AutomaticReplyFormatting) -> &'static str {
    match formatting {
        AutomaticReplyFormatting::KeptUntilEdited => l10n::automatic_replies_formatting_kept(),
        AutomaticReplyFormatting::PlainText => l10n::automatic_replies_formatting_plain(),
    }
}

/// Which end of the reply's window a day is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    First,
    Last,
}

/// A day as its picker shows it, or what no day means at that end.
pub(super) fn day(end: End, date: Option<&str>) -> String {
    match (date, end) {
        (Some(date), _) => {
            timestamps::account_date(date, l10n::active_locale()).unwrap_or_else(|| date.to_owned())
        }
        (None, End::First) => l10n::automatic_replies_no_first_day().to_owned(),
        (None, End::Last) => l10n::automatic_replies_no_last_day().to_owned(),
    }
}

/// The time an end kept from a reply set elsewhere, on the person's clock: "from 09:00", "until
/// 5:30 PM". The core sends it as `HH:MM`; one it does not is said as it came.
pub(super) fn time(end: End, time: &str, use_24_hour: bool) -> String {
    let minutes = time
        .split_once(':')
        .and_then(|(hours, minutes)| {
            Some((hours.parse::<u32>().ok()?, minutes.parse::<u32>().ok()?))
        })
        .filter(|(hours, minutes)| *hours < 24 && *minutes < 60)
        .map(|(hours, minutes)| hours * 60 + minutes);
    let said = minutes.map_or_else(
        || time.to_owned(),
        |minutes| crate::ui::calendar::date::full_clock(minutes, use_24_hour),
    );
    match end {
        End::First => l10n::automatic_replies_from_time(&said),
        End::Last => l10n::automatic_replies_until_time(&said),
    }
}

fn rules(effect: AutomaticReplyRulesEffect) -> &'static str {
    match effect {
        AutomaticReplyRulesEffect::SwitchedOff => l10n::automatic_replies_rules_switched_off(),
        AutomaticReplyRulesEffect::StillOff => l10n::automatic_replies_rules_still_off(),
        AutomaticReplyRulesEffect::Unknown => l10n::automatic_replies_rules_unknown(),
    }
}

/// What a change came to, a line each: the headline, then what it did to the account's rules or
/// why it was not written.
pub(super) fn outcome(outcome: &AutomaticRepliesOutcome) -> Vec<String> {
    let lines: Vec<&str> = match outcome.result {
        AutomaticReplyResult::Saved { rules: effect } => {
            let headline = match outcome.change {
                AutomaticRepliesChangeKind::Save => l10n::automatic_replies_outcome_saved(),
                AutomaticRepliesChangeKind::TurnOff => l10n::automatic_replies_outcome_turned_off(),
            };
            std::iter::once(headline).chain(effect.map(rules)).collect()
        }
        AutomaticReplyResult::ChangedElsewhere => {
            vec![l10n::automatic_replies_outcome_changed_elsewhere()]
        }
        AutomaticReplyResult::MayHaveSaved => {
            vec![l10n::automatic_replies_outcome_may_have_saved()]
        }
        AutomaticReplyResult::Refused { failure: why } => {
            vec![l10n::automatic_replies_outcome_not_saved(), failure(why)]
        }
        AutomaticReplyResult::AccountGone => vec![l10n::automatic_replies_outcome_account_gone()],
    };
    lines.into_iter().map(str::to_owned).collect()
}

/// Whether an outcome reports something that did not go as asked, which is drawn as an error.
/// The rules switched off are said as they are, not as a failure: the reply was written.
pub(super) fn is_failure(outcome: &AutomaticRepliesOutcome) -> bool {
    !matches!(outcome.result, AutomaticReplyResult::Saved { .. })
}
