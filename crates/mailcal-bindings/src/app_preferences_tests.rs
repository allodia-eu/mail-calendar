//! Preferences as a host reaches them: changed by intent, read back at once, saved behind, and a
//! save that failed said as a notice whose Try again writes it.

use std::{
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use crate::{
    Appearance, Intent, LogLevel, MailcalApp, NoticeAction, NoticeIntent, NoticeKind,
    NoticeScreens, NoticeSeverity, PreferenceIntent, Surface,
    tests::{ChannelObserver, NullLogger, RecordingCredentialStore, RecordingStoreHandle},
};

fn app(name: &str) -> (Arc<MailcalApp>, PathBuf, mpsc::Receiver<Surface>) {
    let (tx, rx) = mpsc::channel();
    let dir = crate::tests::temp_data_dir(name);
    let app = MailcalApp::new_accounts(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        Vec::new(),
        dir.to_string_lossy().into_owned(),
        "Etc/UTC".to_owned(),
        crate::analytics::test_device(),
        Box::new(RecordingStoreHandle(Arc::new(
            RecordingCredentialStore::default(),
        ))),
    )
    .expect("the app boots");
    // A first launch saves the display zone behind the caller; written before a test stages
    // its own file beside it, or the two race.
    app.app.settle_preferences();
    (app, dir, rx)
}

fn set(app: &MailcalApp, intent: PreferenceIntent) {
    app.dispatch(Intent::Preferences { intent });
}

fn eventually(mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    done()
}

/// A change is what the next read says before `dispatch` returns, and is in the file once the
/// host has said it is closing.
#[test]
fn a_change_is_read_at_once_and_on_disk_when_the_app_closes() {
    let (app, dir, _rx) = app("preferences-at-once");
    set(
        &app,
        PreferenceIntent::SetAppearance {
            appearance: Appearance::Dark,
        },
    );
    set(&app, PreferenceIntent::SetCalendarVisibleHours { hours: 9 });
    let settings = app.display_settings();
    assert_eq!(settings.appearance, Appearance::Dark);
    assert_eq!(settings.visible_hours, 9);
    assert_eq!(settings.visible_hours_choices, [6, 8, 9, 12, 16, 24]);

    app.finish_saving_settings();
    let stored = mailcal_account::load_preferences(mailcal_account::preferences_path(&dir));
    assert_eq!(stored.appearance, mailcal_account::Appearance::Dark);
    assert_eq!(stored.calendar_visible_hours, 9);
}

/// ⚠️ A save that fails is a notice, never silence: the change holds, the notice offers Try
/// again, and Try again writes it and the notice goes.
#[test]
fn a_failed_save_is_a_notice_whose_try_again_writes_it() {
    let (app, dir, rx) = app("preferences-failed");
    // The save writes beside the file and renames over it; a directory in the way refuses it.
    let staged = dir.join("preferences.toml.saving");
    std::fs::create_dir_all(&staged).unwrap();
    set(
        &app,
        PreferenceIntent::SetAppearance {
            appearance: Appearance::Light,
        },
    );
    assert!(eventually(|| app.app.preferences_not_saved()));
    assert_eq!(app.display_settings().appearance, Appearance::Light);
    assert!(eventually(|| rx
        .try_iter()
        .any(|s| matches!(s, Surface::Notices))));

    let notices = app.notices().notices;
    let notice = notices
        .iter()
        .find(|notice| notice.kind == NoticeKind::SettingsNotSaved)
        .expect("the failed save is a notice");
    assert_eq!(notice.severity, NoticeSeverity::Degraded);
    assert_eq!(notice.screens, NoticeScreens::Everywhere);
    assert_eq!(notice.action, Some(NoticeAction::Retry));
    assert_eq!(notice.title.key, "notice_settings_not_saved");
    let id = notice.id.clone();

    std::fs::remove_dir(&staged).unwrap();
    app.dispatch(Intent::Notices {
        intent: NoticeIntent::Retry { id },
    });
    assert!(eventually(|| !app.app.preferences_not_saved()));
    assert!(eventually(|| app
        .notices()
        .notices
        .iter()
        .all(|notice| notice.kind != NoticeKind::SettingsNotSaved)));
    let stored = mailcal_account::load_preferences(mailcal_account::preferences_path(&dir));
    assert_eq!(stored.appearance, mailcal_account::Appearance::Light);
}

/// A Try again that fails again says so on the notice.
#[test]
fn a_try_again_that_fails_again_is_said_on_the_notice() {
    let (app, dir, _rx) = app("preferences-failed-twice");
    std::fs::create_dir_all(dir.join("preferences.toml.saving")).unwrap();
    set(
        &app,
        PreferenceIntent::SetDarkMessageBackground { dark: false },
    );
    assert!(eventually(|| app.app.preferences_not_saved()));
    let id = app
        .notices()
        .notices
        .into_iter()
        .find(|notice| notice.kind == NoticeKind::SettingsNotSaved)
        .expect("the failed save is a notice")
        .id;
    app.dispatch(Intent::Notices {
        intent: NoticeIntent::Retry { id: id.clone() },
    });
    assert!(eventually(|| app
        .notices()
        .notices
        .iter()
        .any(|notice| notice.id == id && notice.remedy_failed)));
}

/// An account being dialled again meanwhile has not failed: that dial has not ended.
#[test]
fn a_try_again_that_ends_says_nothing_about_another_notice() {
    // With no account of its own the app dials nothing, so no dial ends by itself.
    let (app, dir, _rx) = app("preferences-failed-beside-a-dial");
    let of = |kind: &NoticeKind| {
        let notices = app.notices().notices;
        notices.into_iter().find(|notice| notice.kind == *kind)
    };
    let account = engine_api::AccountId::try_from("a@example.org").unwrap();
    app.app.note_account_unreachable(&account, None);
    let dialled = of(&NoticeKind::Unreachable).expect("raised").id;
    assert!(app.notice_book.lock().unwrap().note_retry(&dialled));

    std::fs::create_dir_all(dir.join("preferences.toml.saving")).unwrap();
    set(
        &app,
        PreferenceIntent::SetDarkMessageBackground { dark: false },
    );
    assert!(eventually(|| app.app.preferences_not_saved()));
    let id = of(&NoticeKind::SettingsNotSaved).expect("raised").id;
    app.dispatch(Intent::Notices {
        intent: NoticeIntent::Retry { id },
    });

    assert!(eventually(
        || of(&NoticeKind::SettingsNotSaved).is_some_and(|notice| notice.remedy_failed)
    ));
    let dialled = of(&NoticeKind::Unreachable).expect("it still stands");
    assert!(!dialled.remedy_failed, "its dial has not ended");
}

/// A first launch asks the analytics question exactly when the build offers analytics. CI runs
/// this crate's tests both with a relay baked in and without one (the from-source job), so each
/// answer is exercised.
#[test]
fn a_first_launch_asks_about_analytics_only_where_the_build_offers_it() {
    let (app, _dir, _rx) = app("preferences-analytics-offered");
    let consent = app.analytics_consent();
    assert_eq!(consent.asked, !crate::analytics_available());
    assert!(!consent.enabled);

    if !crate::analytics_available() {
        set(
            &app,
            PreferenceIntent::SetAnalyticsConsent { enabled: true },
        );
        assert!(
            !app.analytics_consent().enabled,
            "a build that cannot report takes no consent"
        );
    }
}

/// The analytics decision raises Settings like every other preference, so no client repeats it
/// into a copy of its own. Only a build that offers analytics takes the decision at all.
#[test]
fn the_analytics_decision_signals_settings() {
    if !crate::analytics_available() {
        return;
    }
    let (app, _dir, rx) = app("preferences-analytics");
    while rx.try_recv().is_ok() {}
    set(
        &app,
        PreferenceIntent::SetAnalyticsConsent { enabled: false },
    );
    assert!(
        rx.try_iter()
            .any(|surface| matches!(surface, Surface::Settings))
    );
    let consent = app.analytics_consent();
    assert!(consent.asked && !consent.enabled);

    // The decision in force, again, changes nothing and says nothing.
    set(
        &app,
        PreferenceIntent::SetAnalyticsConsent { enabled: false },
    );
    assert!(
        rx.try_iter()
            .all(|surface| !matches!(surface, Surface::Settings))
    );
}

/// The Jitsi field sends what it holds; the page says what the core made of it, stored in its
/// tidied form or refused as typed, before `dispatch` returns.
#[test]
fn the_jitsi_server_is_a_preference_whose_refusal_the_page_says() {
    let (app, dir, _rx) = app("preferences-jitsi");
    let jitsi = |server: &str| {
        set(
            &app,
            PreferenceIntent::SetJitsiServer {
                server: server.to_owned(),
            },
        );
        app.videoconferencing_page()
    };
    let page = jitsi("http://meet.test.local");
    assert_eq!(page.jitsi_server, None);
    assert_eq!(
        page.jitsi_refused.as_deref(),
        Some("http://meet.test.local")
    );

    let page = jitsi(" https://meet.test.local/ ");
    assert_eq!(
        page.jitsi_server.as_deref(),
        Some("https://meet.test.local")
    );
    assert_eq!(page.jitsi_refused, None);
    app.finish_saving_settings();
    let stored = mailcal_account::load_preferences(mailcal_account::preferences_path(&dir));
    assert_eq!(
        stored.jitsi_server.as_deref(),
        Some("https://meet.test.local")
    );

    assert_eq!(jitsi("  ").jitsi_server, None);
}
