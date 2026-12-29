//! Every word the core names is in the catalog with the arguments it is given, and every
//! `notice_` message in the catalog is one the core names. The catalog's own validator holds the
//! other locales to English.

use std::collections::{BTreeMap, BTreeSet};

use super::{action_label, detail, mark, sign_in_detail, title};
use crate::{
    AccountProvider, FolderAction, FolderProblem, InsecureCause, InvitationResponse, NoticeAction,
    NoticeKind, NoticeText, UseProblem, WaitingUpdate,
};

const CATALOG: &str = include_str!("../../../messages/en.json");

fn catalog() -> BTreeMap<String, String> {
    serde_json::from_str::<BTreeMap<String, serde_json::Value>>(CATALOG)
        .expect("the catalog is JSON")
        .into_iter()
        .filter_map(|(key, value)| value.as_str().map(|text| (key, text.to_owned())))
        .collect()
}

/// The arguments `template` takes. `{app_name}` is none: the build writes the product's name in
/// its place (`mailcal-l10n`), so the core never gives it.
fn placeholders(template: &str) -> BTreeSet<String> {
    template
        .split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}').map(|(name, _)| name.to_owned()))
        .filter(|name| name != "app_name")
        .collect()
}

/// One of every kind, and both refusals a folder change can meet.
fn every_kind() -> Vec<NoticeKind> {
    let folder = |problem| NoticeKind::FolderChangeRefused {
        folder: "Receipts".to_owned(),
        action: FolderAction::Rename,
        problem,
    };
    let problems = [
        UseProblem::Unreachable,
        UseProblem::SignInRefused,
        UseProblem::PlaintextAddress,
        UseProblem::LedToPlaintext,
        UseProblem::NeedsOwnSignIn,
        UseProblem::ServerChanged,
        UseProblem::NoneOnServer,
    ];
    let outages = problems.into_iter().flat_map(|problem| {
        [
            NoticeKind::CalendarOutage { problem },
            NoticeKind::ContactsOutage { problem },
        ]
    });
    outages
        .chain([
            NoticeKind::SignInExpired,
            NoticeKind::InsecureServer {
                cause: InsecureCause::PlaintextAddress,
                address_editable: true,
            },
            NoticeKind::InsecureServer {
                cause: InsecureCause::PlaintextAddress,
                address_editable: false,
            },
            NoticeKind::InsecureServer {
                cause: InsecureCause::LedToPlaintext,
                address_editable: true,
            },
            NoticeKind::InsecureServer {
                cause: InsecureCause::LedToPlaintext,
                address_editable: false,
            },
            NoticeKind::MailReauth,
            NoticeKind::CalendarReauth,
            NoticeKind::Unreachable,
            NoticeKind::Offline,
            NoticeKind::SettingsNotSaved,
            NoticeKind::SignInNotSaved {
                address: "alice@example.com".to_owned(),
            },
            NoticeKind::AccountChangesNotSaved {
                address: "alice@example.com".to_owned(),
            },
            NoticeKind::ZoomSignInNotSaved {
                address: "alice@example.com".to_owned(),
            },
            NoticeKind::AllodiaSignInNotSaved {
                address: "me@allodia.example".to_owned(),
            },
            NoticeKind::AllodiaSignInEnded {
                address: "me@allodia.example".to_owned(),
            },
            NoticeKind::ZoomSignInEnded {
                address: "alice@example.com".to_owned(),
            },
            NoticeKind::AccountsSkipped { count: 2 },
            folder(FolderProblem::ChangedElsewhere),
            folder(FolderProblem::Refused),
            folder(FolderProblem::Unconfirmed),
            NoticeKind::SentNotFiled {
                subject: "Quarterly figures".to_owned(),
            },
            NoticeKind::ReplyNotDelivered {
                summary: "Planning".to_owned(),
                organizer: "bo@example.org".to_owned(),
                response: InvitationResponse::Accept,
            },
            NoticeKind::TimeZoneChanged {
                zone: "Europe/Lisbon".to_owned(),
            },
            NoticeKind::AutomaticRepliesOn,
            update(WaitingUpdate::Available {
                version: "1.2".to_owned(),
            }),
            update(WaitingUpdate::InstallsOnQuit {
                version: "1.2".to_owned(),
                can_restart: true,
            }),
            update(WaitingUpdate::InstallsOnNextStart),
            update(WaitingUpdate::Installed),
        ])
        .collect()
}

fn update(update: WaitingUpdate) -> NoticeKind {
    NoticeKind::UpdateWaiting { update }
}

/// What a dead sign-in says for every provider, with and without a servers form on its page.
fn every_sign_in_detail() -> Vec<NoticeText> {
    let providers = [
        AccountProvider::Password,
        AccountProvider::Microsoft,
        AccountProvider::Google,
        AccountProvider::Jmap,
        AccountProvider::JmapOauth,
        AccountProvider::ImapOauth,
    ];
    providers
        .iter()
        .flat_map(|provider| [true, false].map(|edits| sign_in_detail(Some(provider), edits)))
        .flatten()
        .collect()
}

fn every_text() -> Vec<NoticeText> {
    let actions = [
        NoticeAction::SignInAgain,
        NoticeAction::OpenAccountSettings,
        NoticeAction::SignInToAllodia,
        NoticeAction::ConnectZoom,
        NoticeAction::Retry,
        NoticeAction::Review,
        NoticeAction::FileSentCopy,
        NoticeAction::LeaveSentCopy,
        NoticeAction::SendReply,
        NoticeAction::DontSendReply,
        NoticeAction::UseDeviceTimeZone,
        NoticeAction::KeepTimeZone,
        NoticeAction::TurnOffAutomaticReplies,
        NoticeAction::ViewUpdate,
        NoticeAction::RestartToUpdate,
    ];
    let kinds = every_kind();
    kinds
        .iter()
        .map(|kind| title(kind, "anna@example.org"))
        .chain(kinds.iter().filter_map(detail))
        .chain(kinds.iter().filter_map(mark))
        .chain(every_sign_in_detail())
        .chain(actions.into_iter().map(action_label))
        .collect()
}

#[test]
fn every_word_the_core_names_is_in_the_catalog_with_its_arguments() {
    let catalog = catalog();
    for text in every_text() {
        assert!(
            text.key.starts_with("notice_"),
            "{} is not a notice key",
            text.key
        );
        let template = catalog
            .get(&text.key)
            .unwrap_or_else(|| panic!("{} is not in the catalog", text.key));
        let given: BTreeSet<String> = text.args.keys().cloned().collect();
        assert_eq!(given, placeholders(template), "{}", text.key);
        assert!(
            text.args.values().all(|value| !value.is_empty()),
            "{}",
            text.key
        );
    }
}

#[test]
fn every_notice_message_in_the_catalog_is_one_the_core_names() {
    let named: BTreeSet<String> = every_text().into_iter().map(|text| text.key).collect();
    let orphans: Vec<String> = catalog()
        .into_keys()
        .filter(|key| key.starts_with("notice_") && !named.contains(key))
        .collect();
    assert!(orphans.is_empty(), "never named by the core: {orphans:?}");
}

#[test]
fn an_outage_a_question_what_is_not_saved_an_ended_zoom_sign_in_and_an_update_have_a_detail() {
    let details: BTreeSet<String> = every_kind()
        .iter()
        .filter_map(detail)
        .map(|text| text.key)
        .collect();
    assert_eq!(
        details.len(),
        26,
        "seven problems for each of two uses, where a reply's next time is chosen, how long an \
         unsaved setting, an unsaved sign-in and an account's unsaved changes hold, what clears a \
         server reached only over plaintext, four ways, what a Zoom sign-in that ended stops, and when an \
         update takes effect, three ways"
    );
    assert!(details.contains("notice_detail_reply_not_delivered"));
    assert!(details.contains("notice_detail_settings_not_saved"));
    assert!(details.contains("notice_detail_sign_in_not_saved"));
    assert!(details.contains("notice_detail_account_changes_not_saved"));
    assert_eq!(
        detail(&NoticeKind::SignInExpired),
        None,
        "it depends on the sign-in"
    );
}

/// The detail names the section of the account's page that takes the sign-in by its heading,
/// so in every locale it carries that heading as the page draws it.
#[test]
fn a_dead_sign_in_names_the_section_that_mends_it_by_its_heading() {
    let heading = |provider, edits| {
        let key = sign_in_detail(Some(provider), edits).map(|text| text.key);
        match key.as_deref() {
            Some("notice_detail_signin_expired_password") => "settings_account_servers_heading",
            Some(_) => "settings_account_signin_heading",
            None => panic!("a password or token account is mended on its page"),
        }
    };
    let cases = [
        (AccountProvider::Password, true),
        (AccountProvider::Password, false),
        (AccountProvider::Jmap, false),
    ];
    for locale in ["en", "nl", "de", "fr", "es", "it", "pt"] {
        let path = format!(
            "{}/../../messages/{locale}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let catalog: BTreeMap<String, serde_json::Value> =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("the catalog is there"))
                .expect("the catalog is JSON");
        let words = |key: &str| catalog[key].as_str().expect("a string").to_owned();
        for (provider, edits) in &cases {
            let detail = sign_in_detail(Some(provider), *edits).expect("a detail");
            let section = words(heading(provider, *edits));
            assert!(
                words(&detail.key).contains(&section),
                "{locale}: {} names {section}",
                detail.key
            );
        }
    }
    assert_eq!(sign_in_detail(Some(&AccountProvider::Google), false), None);
    assert_eq!(sign_in_detail(None, false), None);
}

/// No new sign-in clears a server reached only over plaintext, so its notice says what does: a
/// secure address, given on the account's page where its servers are changed there and by adding
/// the account again where they are not; or, where the server led there, its operator, or a
/// secure address for the same service where it has one, given on the account's page where its
/// servers are changed there.
#[test]
fn a_server_reached_only_over_plaintext_says_what_clears_it() {
    let said = |cause, address_editable| {
        let kind = NoticeKind::InsecureServer {
            cause,
            address_editable,
        };
        (
            title(&kind, "anna@example.org").key,
            detail(&kind).map(|text| text.key),
            mark(&kind).map(|text| text.key),
        )
    };
    let words = |title: &str, detail: &str| {
        (
            title.to_owned(),
            Some(detail.to_owned()),
            Some("notice_mark_insecure_server".to_owned()),
        )
    };
    assert_eq!(
        said(InsecureCause::PlaintextAddress, true),
        words(
            "notice_plaintext_address",
            "notice_detail_plaintext_address_editable"
        )
    );
    assert_eq!(
        said(InsecureCause::PlaintextAddress, false),
        words(
            "notice_plaintext_address",
            "notice_detail_plaintext_address"
        )
    );
    assert_eq!(
        said(InsecureCause::LedToPlaintext, true),
        words(
            "notice_led_to_plaintext",
            "notice_detail_led_to_plaintext_editable"
        )
    );
    assert_eq!(
        said(InsecureCause::LedToPlaintext, false),
        words("notice_led_to_plaintext", "notice_detail_led_to_plaintext")
    );
}

#[test]
fn a_mark_is_a_few_words_with_no_address_and_a_moved_server_reads_paused() {
    for kind in every_kind() {
        if let Some(words) = mark(&kind) {
            assert!(
                words.args.is_empty(),
                "{kind:?}: the row already shows the address"
            );
        }
    }
    let paused = |problem| mark(&NoticeKind::CalendarOutage { problem }).map(|words| words.key);
    assert_eq!(
        paused(UseProblem::ServerChanged).as_deref(),
        Some("notice_mark_calendar_paused")
    );
    assert_eq!(
        paused(UseProblem::Unreachable).as_deref(),
        Some("notice_mark_calendar_outage")
    );
}

#[test]
fn a_notice_names_the_account_by_its_address() {
    let text = title(&NoticeKind::SignInExpired, "anna@example.org");
    assert_eq!(
        text.args.get("address").map(String::as_str),
        Some("anna@example.org")
    );
}
