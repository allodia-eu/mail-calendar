use std::collections::HashMap;

use mailcal_bindings::{
    AutomaticRepliesIntent, Intent, InvitationResponse, Notice, NoticeAction, NoticeIntent,
    NoticeKind, NoticeScreens, NoticeSeverity, NoticeText, UseProblem,
};

use super::{
    Announcements, about, answer, asks, belongs, beneath, closes, core_remedy, glyph, in_settings,
    marks, more, offers, prominent, screen_of, words,
};
use crate::{
    l10n,
    ui::{PrimaryView, icons},
};

fn text(key: &str, address: Option<&str>) -> NoticeText {
    NoticeText {
        key: key.to_owned(),
        args: address
            .map_or_default(|address| HashMap::from([("address".to_owned(), address.to_owned())])),
    }
}

/// An unreachable account's notice, or the whole app's when `account` is `None`.
fn notice(
    id: &str,
    screens: NoticeScreens,
    severity: NoticeSeverity,
    account: Option<&str>,
) -> Notice {
    Notice {
        id: id.to_owned(),
        kind: NoticeKind::Unreachable,
        title: text("notice_unreachable", Some(account.unwrap_or("everyone"))),
        detail: None,
        severity,
        screens,
        account: account.map(str::to_owned),
        mark: account.map(|_| text("notice_mark_unreachable", None)),
        action: Some(NoticeAction::Retry),
        action_label: Some(text("notice_action_retry", None)),
        action_on_page: true,
        dismissible: false,
        remedy_failed: false,
        second_action: None,
        second_action_label: None,
        running: false,
    }
}

#[test]
fn each_destination_is_the_screen_of_its_name() {
    assert_eq!(screen_of(PrimaryView::Mail), NoticeScreens::Mail);
    assert_eq!(screen_of(PrimaryView::Calendar), NoticeScreens::Calendar);
    assert_eq!(screen_of(PrimaryView::Contacts), NoticeScreens::Contacts);
}

#[test]
fn the_banner_holds_the_first_notice_that_belongs_to_the_screen_in_the_cores_order() {
    let notices = [
        notice(
            "calendar",
            NoticeScreens::Calendar,
            NoticeSeverity::Blocked,
            None,
        ),
        notice("mail", NoticeScreens::Mail, NoticeSeverity::Degraded, None),
        notice(
            "everywhere",
            NoticeScreens::Everywhere,
            NoticeSeverity::Informational,
            None,
        ),
    ];
    let shown = |screen| prominent(&notices, screen).map(|notice| notice.id.as_str());

    assert_eq!(shown(NoticeScreens::Calendar), Some("calendar"));
    // Not the Blocked one: it belongs to another screen. Never ranked again here.
    assert_eq!(shown(NoticeScreens::Mail), Some("mail"));
    // A notice for every screen is drawn where nothing of the screen's own comes first.
    assert_eq!(shown(NoticeScreens::Contacts), Some("everywhere"));
    assert!(belongs(&notices[2], NoticeScreens::Mail));
    assert!(!belongs(&notices[0], NoticeScreens::Mail));
}

#[test]
fn the_issues_button_counts_every_other_notice_and_only_beside_a_banner() {
    let notices = [
        notice(
            "calendar",
            NoticeScreens::Calendar,
            NoticeSeverity::Degraded,
            Some("a"),
        ),
        notice(
            "mail",
            NoticeScreens::Mail,
            NoticeSeverity::Degraded,
            Some("a"),
        ),
    ];
    assert_eq!(more(&notices, NoticeScreens::Mail), 1);
    assert_eq!(more(&notices[..1], NoticeScreens::Calendar), 0);
    // No banner on the contacts screen, so no button: the account's row carries both.
    assert_eq!(more(&notices, NoticeScreens::Contacts), 0);
}

#[test]
fn an_account_is_marked_with_its_first_notice_or_how_many_it_has() {
    let notices = [
        notice(
            "app",
            NoticeScreens::Everywhere,
            NoticeSeverity::Informational,
            None,
        ),
        notice(
            "one",
            NoticeScreens::Mail,
            NoticeSeverity::Blocked,
            Some("a"),
        ),
        notice(
            "only",
            NoticeScreens::Mail,
            NoticeSeverity::Degraded,
            Some("b"),
        ),
        notice(
            "two",
            NoticeScreens::Calendar,
            NoticeSeverity::Degraded,
            Some("a"),
        ),
    ];
    let marks = marks(&notices);

    assert_eq!(
        marks.len(),
        2,
        "a notice about the whole app marks no account"
    );
    let a = &marks["a"];
    assert_eq!(
        a.severity,
        NoticeSeverity::Blocked,
        "the first notice's glyph"
    );
    assert_eq!(a.label, l10n::notices_account_count(2));
    assert_eq!(
        a.detail,
        format!("{}\n{}", words(&notices[1].title), words(&notices[3].title)),
        "a screen reader hears every sentence, in the core's order"
    );
    let b = &marks["b"];
    assert_eq!(
        b.label,
        l10n::notice_mark_unreachable(),
        "a few words, no address"
    );
}

#[test]
fn the_account_page_lists_its_own_notices_in_order() {
    let notices = [
        notice(
            "one",
            NoticeScreens::Mail,
            NoticeSeverity::Blocked,
            Some("a"),
        ),
        notice(
            "other",
            NoticeScreens::Mail,
            NoticeSeverity::Blocked,
            Some("b"),
        ),
        notice(
            "two",
            NoticeScreens::Calendar,
            NoticeSeverity::Degraded,
            Some("a"),
        ),
    ];
    let ids: Vec<_> = about(&notices, "a")
        .iter()
        .map(|notice| notice.id.as_str())
        .collect();
    assert_eq!(ids, ["one", "two"]);
}

#[test]
fn a_failed_remedy_is_said_beneath_in_place_of_the_detail() {
    let mut outage = notice(
        "o",
        NoticeScreens::Calendar,
        NoticeSeverity::Degraded,
        Some("a"),
    );
    outage.kind = NoticeKind::CalendarOutage {
        problem: UseProblem::Unreachable,
    };
    assert_eq!(beneath(&outage), None);
    outage.detail = Some(text("notice_detail_unreachable_calendar", None));
    assert_eq!(
        beneath(&outage).as_deref(),
        Some(l10n::notice_detail_unreachable_calendar())
    );
    outage.remedy_failed = true;
    assert_eq!(
        beneath(&outage).as_deref(),
        Some(l10n::notices_remedy_failed())
    );
}

#[test]
fn each_severity_has_a_glyph_of_its_own_shape() {
    assert_eq!(glyph(NoticeSeverity::Blocked), icons::NOTICE_BLOCKED);
    assert_eq!(glyph(NoticeSeverity::Degraded), icons::NOTICE_DEGRADED);
    assert_eq!(
        glyph(NoticeSeverity::Informational),
        icons::NOTICE_INFORMATIONAL
    );
    assert_ne!(icons::NOTICE_BLOCKED, icons::NOTICE_DEGRADED);
    assert_ne!(icons::NOTICE_DEGRADED, icons::NOTICE_INFORMATIONAL);
}

#[test]
fn a_notice_is_announced_once_when_it_is_raised() {
    let mut announced = Announcements::default();
    let first = [notice(
        "a",
        NoticeScreens::Mail,
        NoticeSeverity::Blocked,
        Some("a"),
    )];
    let ids = |arrived: Vec<&Notice>| arrived.iter().map(|n| n.id.clone()).collect::<Vec<_>>();

    assert_eq!(ids(announced.arrived(&first)), ["a"]);
    assert_eq!(
        announced.arrived(&first),
        Vec::<&Notice>::new(),
        "a redraw announces nothing"
    );
    let both = [
        first[0].clone(),
        notice(
            "b",
            NoticeScreens::Mail,
            NoticeSeverity::Degraded,
            Some("b"),
        ),
    ];
    assert_eq!(ids(announced.arrived(&both)), ["b"]);
    assert_eq!(announced.arrived(&[]), Vec::<&Notice>::new());
    assert_eq!(
        ids(announced.arrived(&first)),
        ["a"],
        "one that went and came back is new"
    );
}

#[test]
fn a_sign_in_that_is_not_saved_is_said_in_the_catalogs_words() {
    let address = "alice@example.org";
    let everywhere = NoticeScreens::Everywhere;
    let mut unsaved = notice("s", everywhere, NoticeSeverity::Degraded, Some("a"));
    unsaved.kind = NoticeKind::SignInNotSaved {
        address: address.to_owned(),
    };
    unsaved.title = text("notice_sign_in_not_saved", Some(address));
    unsaved.detail = Some(text("notice_detail_sign_in_not_saved", None));
    unsaved.mark = Some(text("notice_mark_sign_in_not_saved", None));

    let title = words(&unsaved.title);
    assert_eq!(title, l10n::notice_sign_in_not_saved(address));
    let detail = beneath(&unsaved).expect("why it matters");
    assert_eq!(detail, l10n::notice_detail_sign_in_not_saved());
    let mark = &marks(&[unsaved])["a"];
    assert_eq!(mark.label, l10n::notice_mark_sign_in_not_saved());
}

#[test]
fn only_a_retry_is_run_by_the_core() {
    let mut retry = notice(
        "r",
        NoticeScreens::Mail,
        NoticeSeverity::Degraded,
        Some("a"),
    );
    assert!(offers(&retry));
    assert_eq!(
        core_remedy(&retry, NoticeAction::Retry),
        Some(NoticeIntent::Retry { id: "r".to_owned() })
    );
    for action in [
        NoticeAction::SignInAgain,
        NoticeAction::OpenAccountSettings,
        NoticeAction::SignInToAllodia,
        NoticeAction::ConnectZoom,
        NoticeAction::Review,
    ] {
        retry.action = Some(action);
        assert_eq!(
            core_remedy(&retry, action),
            None,
            "{action:?} is a flow this client runs"
        );
    }
    retry.action = None;
    retry.action_label = None;
    assert!(!offers(&retry));
}

/// A question's notice: `kind` with its two answers.
fn question(kind: NoticeKind, action: NoticeAction, second: NoticeAction) -> Notice {
    Notice {
        kind,
        action: Some(action),
        action_label: Some(text("notice_action_send_reply", None)),
        second_action: Some(second),
        second_action_label: Some(text("notice_action_dont_send_reply", None)),
        ..notice(
            "q",
            NoticeScreens::Everywhere,
            NoticeSeverity::Informational,
            Some("a"),
        )
    }
}

fn reply() -> Notice {
    question(
        NoticeKind::ReplyNotDelivered {
            summary: "Sprint planning".to_owned(),
            organizer: "bob@example.org".to_owned(),
            response: InvitationResponse::Decline,
        },
        NoticeAction::SendReply,
        NoticeAction::DontSendReply,
    )
}

#[test]
fn a_question_carries_its_other_answer_beside_its_action() {
    let reply = reply();
    assert!(asks(&reply));
    let plain = notice(
        "p",
        NoticeScreens::Mail,
        NoticeSeverity::Degraded,
        Some("a"),
    );
    assert!(!asks(&plain), "one action is no question");
    let unlabelled = Notice {
        second_action_label: None,
        ..reply
    };
    assert!(!asks(&unlabelled), "a button needs its words");
}

#[test]
fn each_answer_sends_the_intent_its_question_stands_for() {
    let reply = reply();
    let Some(Intent::AnswerReplyPrompt {
        send: true,
        remember: false,
        reply_subject,
    }) = answer(&reply, NoticeAction::SendReply)
    else {
        panic!("Send the email sends the reply, never remembered");
    };
    assert_eq!(
        reply_subject,
        Some(l10n::invitation_reply_subject_declined("Sprint planning")),
        "the reply's subject is composed as the invitation's own answer composes it"
    );
    assert!(matches!(
        answer(&reply, NoticeAction::DontSendReply),
        Some(Intent::AnswerReplyPrompt {
            send: false,
            remember: false,
            reply_subject: None
        })
    ));

    let copy = question(
        NoticeKind::SentNotFiled {
            subject: "Quarterly figures".to_owned(),
        },
        NoticeAction::FileSentCopy,
        NoticeAction::LeaveSentCopy,
    );
    assert!(matches!(
        answer(&copy, NoticeAction::FileSentCopy),
        Some(Intent::RetryUnfiledCopy)
    ));
    assert!(matches!(
        answer(&copy, NoticeAction::LeaveSentCopy),
        Some(Intent::DismissUnfiledCopy)
    ));

    let zone = question(
        NoticeKind::TimeZoneChanged {
            zone: "Pacific/Auckland".to_owned(),
        },
        NoticeAction::UseDeviceTimeZone,
        NoticeAction::KeepTimeZone,
    );
    assert!(matches!(
        answer(&zone, NoticeAction::UseDeviceTimeZone),
        Some(Intent::AcceptTimeZoneChange)
    ));
    assert!(matches!(
        answer(&zone, NoticeAction::KeepTimeZone),
        Some(Intent::DismissTimeZoneChange)
    ));

    let mut on = question(
        NoticeKind::AutomaticRepliesOn,
        NoticeAction::TurnOffAutomaticReplies,
        NoticeAction::KeepTimeZone,
    );
    on.second_action = None;
    assert!(matches!(
        answer(&on, NoticeAction::TurnOffAutomaticReplies),
        Some(Intent::AutomaticReplies {
            intent: AutomaticRepliesIntent::TurnOff { account },
        }) if account == "a"
    ));

    for action in [
        NoticeAction::Retry,
        NoticeAction::SignInAgain,
        NoticeAction::OpenAccountSettings,
        NoticeAction::Review,
    ] {
        assert!(
            answer(&zone, action).is_none(),
            "{action:?} answers no question"
        );
    }
}

#[test]
fn settings_carries_the_first_notice_for_every_screen_but_not_one_its_open_page_lists() {
    let notices = [
        notice("mail", NoticeScreens::Mail, NoticeSeverity::Blocked, None),
        notice(
            "page",
            NoticeScreens::Everywhere,
            NoticeSeverity::Blocked,
            Some("a"),
        ),
        notice(
            "app",
            NoticeScreens::Everywhere,
            NoticeSeverity::Degraded,
            None,
        ),
    ];
    let shown = |account| in_settings(&notices, account).map(|notice| notice.id.as_str());
    assert_eq!(shown(None), Some("page"));
    assert_eq!(shown(Some("b")), Some("page"));
    assert_eq!(shown(Some("a")), Some("app"), "the page lists its own");
    assert_eq!(
        in_settings(&notices[..1], None),
        None,
        "Mail's alone is not Settings'"
    );
}

/// A notice can be closed where the core offers it, and not while its action runs: the core
/// refuses the close meanwhile (`docs/notices.md` rule 7).
#[test]
fn a_notice_closes_only_where_offered_and_nothing_runs() {
    let mut on = notice(
        "on",
        NoticeScreens::Mail,
        NoticeSeverity::Informational,
        None,
    );
    assert!(!closes(&on), "a state that holds is not closed");
    on.dismissible = true;
    assert!(closes(&on));
    on.running = true;
    assert!(!closes(&on), "held while its action runs");
}
