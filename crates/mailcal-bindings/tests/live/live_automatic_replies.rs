//! Gated live check of Settings → Automatic replies against the harness, over JMAP and over
//! ManageSieve: dave's reply is set through the page, from a day and a time to a day and a time,
//! read back from a second app, raises the notice, which is closed; a change made from the second
//! app first is answered as the reply having changed elsewhere, and the next Save replaces it;
//! Turn off switches it off (`docs/automatic-replies.md`). Over JMAP the message is written as
//! HTML. The engine writes no HTML over ManageSieve yet, so there the message is set as text over
//! JMAP first, left untouched (and so written back as read), and the race is run on the subject.
//! Dave's reply and Sieve scripts are left as they were found, however the run ends (`restore`).
//!
//! Both halves, and the mail-rules suite, write dave's Sieve scripts, so they run one at a time.
//! Skips unless `STALWART_HTTP_ADDR` is set, which the copy of what was found is taken over; the
//! ManageSieve half also needs `MAILCAL_HARNESS_IMAP`, `MAILCAL_HARNESS_MANAGESIEVE` and
//! `MAILCAL_EXTRA_CA`. `scripts/dev/harness.sh test` sets them. By hand, holding the harness lock:
//! ```sh
//! STALWART_HTTP_ADDR=127.0.0.1:28080 MAILCAL_HARNESS_IMAP=localhost:12993 \
//!   MAILCAL_HARNESS_MANAGESIEVE=127.0.0.1:12190 \
//!   MAILCAL_EXTRA_CA=docker/stalwart/tls/harness-ca.pem \
//!   cargo test -p mailcal-bindings --test live -- live_automatic_replies:: --nocapture \
//!   --test-threads=1
//! ```

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use mailcal_bindings::{
    AutomaticRepliesIntent, AutomaticRepliesPage, AutomaticRepliesState, AutomaticReplyBody,
    AutomaticReplyBound, AutomaticReplyChange, AutomaticReplyForm, AutomaticReplyResult, Intent,
    JmapSetup, MailcalApp, NoticeIntent, NoticeKind,
};

use crate::{
    live_mail_rules::ONE_AT_A_TIME,
    live_oauth::{RecordingStore, app},
};

mod restore;

/// Waits up to a minute for `check` to answer something from `app`'s page, polling.
fn eventually<T>(
    app: &MailcalApp,
    what: &str,
    check: impl Fn(&AutomaticRepliesPage) -> Option<T>,
) -> T {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(found) = check(&app.automatic_replies_page()) {
            return found;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn replies(app: &MailcalApp, intent: AutomaticRepliesIntent) {
    app.dispatch(Intent::AutomaticReplies { intent });
}

fn change(app: &MailcalApp, change: AutomaticReplyChange) {
    replies(app, AutomaticRepliesIntent::Change { change });
}

/// The form once `account`'s reply is read and nothing runs on the page.
fn read(app: &MailcalApp, account: &str) -> AutomaticReplyForm {
    eventually(app, "the reply to be read", |page| {
        (page.selected.as_deref() == Some(account)
            && page.state == AutomaticRepliesState::Read
            && page.refresh.enabled)
            .then(|| page.form.clone())
            .flatten()
    })
}

/// Opens the page on `account` and reads its reply again.
fn open(app: &MailcalApp, account: &str) -> AutomaticReplyForm {
    app.automatic_replies_page_opened();
    replies(
        app,
        AutomaticRepliesIntent::SelectAccount {
            account: account.to_owned(),
        },
    );
    replies(app, AutomaticRepliesIntent::Refresh);
    read(app, account)
}

fn serial(app: &MailcalApp) -> u64 {
    app.automatic_replies_page()
        .outcome
        .map_or(0, |outcome| outcome.serial)
}

/// The outcome after `serial`, once the change that made it has ended.
fn outcome_after(app: &MailcalApp, serial: u64) -> AutomaticReplyResult {
    eventually(app, "the change to end", |page| {
        let outcome = page.outcome.clone().filter(|o| o.serial > serial)?;
        page.refresh.enabled.then_some(outcome.result)
    })
}

fn save(app: &MailcalApp) -> AutomaticReplyResult {
    let before = serial(app);
    replies(app, AutomaticRepliesIntent::Save);
    outcome_after(app, before)
}

/// Today in UTC, the zone the live apps show, and the day after next.
fn days() -> (String, String) {
    let today = time::OffsetDateTime::now_utc().date();
    let day = |date: time::Date| {
        format!(
            "{:04}-{:02}-{:02}",
            date.year(),
            u8::from(date.month()),
            date.day()
        )
    };
    (day(today), day(today + time::Duration::days(2)))
}

/// Writes dave's reply and scripts back as they were found when dropped, a failed assertion
/// included.
struct Restore(restore::Found);

impl Drop for Restore {
    fn drop(&mut self) {
        if restore::put_back(&self.0).is_none() {
            eprintln!("automatic-replies live test: dave's reply could not be restored");
        }
    }
}

/// Writes `words` to the message as HTML where the transport holds it, else to the
/// subject: the part a racing change is made in.
fn write_words(app: &MailcalApp, html: bool, words: &str) {
    let change = if html {
        AutomaticReplyChange::SetMessage {
            html: format!("<p>{words}</p>"),
        }
    } else {
        AutomaticReplyChange::SetSubject {
            subject: words.to_owned(),
        }
    };
    replies(app, AutomaticRepliesIntent::Change { change });
}

/// The words `write_words` wrote, as the form shows them.
fn words(form: &AutomaticReplyForm, html: bool) -> Option<String> {
    if !html {
        return form.subject.as_ref().map(|subject| subject.text.clone());
    }
    match &form.message.body {
        AutomaticReplyBody::Html { html } => Some(html.clone()),
        AutomaticReplyBody::Text { .. } => None,
    }
}

/// Sets, reads back, closes the notice of, races and turns off dave's reply on `account`, with
/// `other` the same account in a second app. `html` is whether the engine writes the transport's
/// message as HTML.
fn the_reply_is_set_read_back_and_turned_off(
    app: &Arc<MailcalApp>,
    other: &Arc<MailcalApp>,
    account: &str,
    transport: &str,
    http: &str,
    html: bool,
) {
    let run = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let marker = format!("replies-live-{transport}-{run}");
    let _restore = Restore(restore::take(http).expect("a copy of dave's reply and scripts"));
    if !html {
        restore::put_text(http, &format!("{marker} away")).expect("a text reply set over JMAP");
    }
    let found = open(app, account);
    let (first, last) = days();

    // Set: on from midnight today until half past twelve the day after next.
    change(app, AutomaticReplyChange::SetEnabled { enabled: true });
    let bound = AutomaticReplyBound::Start;
    let date = Some(first.clone());
    change(app, AutomaticReplyChange::SetDate { bound, date });
    let bound = AutomaticReplyBound::End;
    let date = Some(last.clone());
    change(app, AutomaticReplyChange::SetDate { bound, date });
    let time = "12:30".to_owned();
    change(app, AutomaticReplyChange::SetTime { bound, time });
    if found.subject.is_some() && html {
        let subject = format!("{marker} subject");
        change(app, AutomaticReplyChange::SetSubject { subject });
    }
    if html {
        let html = format!("<p>{marker} <b>away</b></p>");
        change(app, AutomaticReplyChange::SetMessage { html });
    }
    assert!(matches!(save(app), AutomaticReplyResult::Saved { .. }));

    // Read back from another app.
    let theirs = open(other, account);
    assert!(theirs.enabled);
    let message = if html {
        AutomaticReplyBody::Html {
            html: format!("<p>{marker} <b>away</b></p>"),
        }
    } else {
        AutomaticReplyBody::Text {
            text: format!("{marker} away"),
        }
    };
    assert_eq!(theirs.message.body, message);
    let start = theirs.start.expect("a start");
    assert_eq!(
        (start.date, start.time.as_deref()),
        (Some(first), Some("00:00"))
    );
    let end = theirs.end.expect("an end");
    assert_eq!((end.date, end.time.as_deref()), (Some(last), Some("12:30")));
    assert!(theirs.sending_now, "now is inside the window");

    // The notice stands, and closed it stays closed for this reply.
    let notice = app
        .notices()
        .notices
        .into_iter()
        .find(|n| n.kind == NoticeKind::AutomaticRepliesOn && n.account.as_deref() == Some(account))
        .expect("the reply being sent raises its notice");
    assert!(notice.dismissible);
    app.dispatch(Intent::Notices {
        intent: NoticeIntent::Dismiss { id: notice.id },
    });
    assert!(
        !app.notices()
            .notices
            .iter()
            .any(|n| n.kind == NoticeKind::AutomaticRepliesOn),
        "closed until the reply changes"
    );

    // Changed from the other app first: nothing is written here, and the next Save replaces it.
    write_words(other, html, &format!("{marker} theirs"));
    assert!(matches!(save(other), AutomaticReplyResult::Saved { .. }));
    write_words(app, html, &format!("{marker} mine"));
    assert_eq!(save(app), AutomaticReplyResult::ChangedElsewhere);
    let mine = |form: &AutomaticReplyForm| {
        words(form, html).is_some_and(|words| words.contains(&format!("{marker} mine")))
    };
    assert!(mine(&read(app, account)), "what was typed stays");
    assert!(matches!(save(app), AutomaticReplyResult::Saved { .. }));
    assert!(mine(&open(other, account)), "and replaced theirs");

    // Turned off, as from the notice.
    let before = serial(app);
    replies(
        app,
        AutomaticRepliesIntent::TurnOff {
            account: account.to_owned(),
        },
    );
    assert!(matches!(
        outcome_after(app, before),
        AutomaticReplyResult::Saved { .. }
    ));
    assert!(!read(app, account).enabled);
    assert!(!open(other, account).enabled, "read back switched off");
}

#[test]
fn automatic_replies_over_jmap() {
    let Ok(http) = std::env::var("STALWART_HTTP_ADDR") else {
        eprintln!("skipping automatic-replies JMAP live test: STALWART_HTTP_ADDR unset");
        return;
    };
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let config = || {
        mailcal_bindings::jmap_account_config_toml(JmapSetup {
            email: "dave@test.local".to_owned(),
            server_url: Some(format!("http://{http}")),
            password: "harness-dave-pw".to_owned(),
        })
        .expect("a JMAP config")
    };
    let (_other_dir, other) = app("replies-jmap-other", RecordingStore::default());
    let (_dir, app) = app("replies-jmap", RecordingStore::default());
    let account = app.add_account(config()).expect("dave connects").id;
    other.add_account(config()).expect("dave connects again");
    the_reply_is_set_read_back_and_turned_off(&app, &other, &account, "jmap", &http, true);
}

#[test]
fn automatic_replies_over_managesieve() {
    let (Ok(http), Ok(_), Ok(imap), Ok(sieve)) = (
        std::env::var("STALWART_HTTP_ADDR"),
        std::env::var("MAILCAL_EXTRA_CA"),
        std::env::var("MAILCAL_HARNESS_IMAP"),
        std::env::var("MAILCAL_HARNESS_MANAGESIEVE"),
    ) else {
        eprintln!(
            "skipping automatic-replies ManageSieve live test: MAILCAL_HARNESS_MANAGESIEVE unset"
        );
        return;
    };
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (host, port) = imap.rsplit_once(':').expect("host:port");
    let config = format!(
        "[imap]\naddr = \"127.0.0.1:{port}\"\nserver_name = \"{host}\"\n\
         username = \"dave@test.local\"\npassword = \"harness-dave-pw\"\n\
         managesieve = \"{sieve}\"\n"
    );
    let (_other_dir, other) = app("replies-imap-other", RecordingStore::default());
    let (_dir, app) = app("replies-imap", RecordingStore::default());
    let account = app.add_account(config.clone()).expect("dave connects").id;
    other.add_account(config).expect("dave connects again");
    the_reply_is_set_read_back_and_turned_off(&app, &other, &account, "managesieve", &http, false);
}
