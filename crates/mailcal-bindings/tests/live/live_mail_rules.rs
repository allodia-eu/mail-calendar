//! Gated live check of Settings → Rules against the harness, over JMAP Sieve and over ManageSieve:
//! the page lists dave's rules, and a rule is added, switched off, moved, edited and deleted
//! through the page and the editor, each read back from the server; a change made from a second
//! app first is answered as the rules having changed elsewhere (`docs/mail-rules.md`). Dave's
//! rules are left as they were found, however the run ends: every rule added carries a marker
//! this run made and is deleted from a fresh read, and where dave had no script his scripts are
//! removed again (`cleanup`).
//!
//! Both halves write the same Sieve script (Stalwart keeps one per account for both protocols),
//! so they run one at a time. Skips unless `STALWART_HTTP_ADDR` is set; the ManageSieve half also
//! needs `MAILCAL_HARNESS_IMAP`, `MAILCAL_HARNESS_MANAGESIEVE` and `MAILCAL_EXTRA_CA`.
//! `scripts/dev/harness.sh test` sets them. By hand, holding the harness lock:
//! ```sh
//! scripts/dev/harness.sh up
//! STALWART_HTTP_ADDR=127.0.0.1:28080 MAILCAL_HARNESS_IMAP=localhost:12993 \
//!   MAILCAL_HARNESS_MANAGESIEVE=127.0.0.1:12190 \
//!   MAILCAL_EXTRA_CA=docker/stalwart/tls/harness-ca.pem \
//!   cargo test -p mailcal-bindings --test live -- live_mail_rules:: --nocapture --test-threads=1
//! ```

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use mailcal_bindings::{
    Intent, JmapSetup, MailcalApp, RuleActionKind, RuleConditionKind, RuleConditionList,
    RuleEditorChange, RuleElsewhere, RuleRow, RulesIntent, RulesListState, RulesPage, RulesResult,
};

use crate::live_oauth::{RecordingStore, app};

mod cleanup;

use cleanup::{Cleanup, has_no_script};

/// Both halves write dave's one script, and so does the automatic-replies suite.
pub(crate) static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Waits up to a minute for `check` to answer something from `app`'s page, polling.
fn eventually<T>(app: &MailcalApp, what: &str, check: impl Fn(&RulesPage) -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(found) = check(&app.rules_page()) {
            return found;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn rules(app: &MailcalApp, intent: RulesIntent) {
    app.dispatch(Intent::Rules { intent });
}

fn edit(app: &MailcalApp, change: RuleEditorChange) {
    rules(app, RulesIntent::Change { change });
}

/// The row whose first condition holds `marker`.
fn row<'a>(page: &'a RulesPage, marker: &str) -> Option<&'a RuleRow> {
    page.rules.iter().find(|row| {
        row.summary.as_ref().is_some_and(|summary| {
            summary
                .conditions
                .iter()
                .any(|condition| condition.values.iter().any(|value| value == marker))
        })
    })
}

/// The page once it is listed and nothing runs on it, with `account` shown.
fn listed(app: &MailcalApp, account: &str) -> RulesPage {
    eventually(app, "the rules to be listed", |page| {
        (page.selected.as_deref() == Some(account)
            && page.state == RulesListState::Listed
            && !page.refresh.running
            && page.refresh.enabled)
            .then(|| page.clone())
    })
}

/// The outcome after `serial`, once the change that made it has ended.
fn outcome_after(app: &MailcalApp, account: &str, serial: u64) -> RulesResult {
    eventually(app, "the change to end", |page| {
        let outcome = page.outcome.clone().filter(|o| o.serial > serial)?;
        (page.refresh.enabled && page.selected.as_deref() == Some(account))
            .then_some(outcome.result)
    })
}

fn serial(app: &MailcalApp) -> u64 {
    app.rules_page().outcome.map_or(0, |outcome| outcome.serial)
}

/// Adds a rule marking mail whose subject contains `marker` read, through the editor.
fn add(app: &MailcalApp, account: &str, marker: &str) {
    let before = serial(app);
    rules(app, RulesIntent::New);
    eventually(app, "the editor to open", |_| app.rule_editor());
    edit(
        app,
        RuleEditorChange::SetConditionKind {
            list: RuleConditionList::Conditions,
            row: 0,
            kind: RuleConditionKind::Subject,
        },
    );
    edit(
        app,
        RuleEditorChange::SetValue {
            list: RuleConditionList::Conditions,
            row: 0,
            value: 0,
            text: marker.to_owned(),
        },
    );
    edit(
        app,
        RuleEditorChange::SetActionKind {
            row: 0,
            kind: RuleActionKind::MarkRead,
        },
    );
    let editor = app.rule_editor().expect("open");
    assert!(editor.save.enabled, "a rule the account keeps: {editor:?}");
    rules(app, RulesIntent::Save { confirmed: false });
    assert!(matches!(
        outcome_after(app, account, before),
        RulesResult::Saved { .. }
    ));
    assert_eq!(app.rule_editor(), None, "saved, the editor closes");
}

/// Adds, switches off, moves, edits and deletes two rules on `account`, with a change from
/// `other` (the same account in a second app) in between.
/// `http`, where set, is the harness's HTTP address, which restores dave's having no script.
fn the_rules_are_read_changed_and_restored(
    app: &Arc<MailcalApp>,
    other: &Arc<MailcalApp>,
    account: &str,
    transport: &str,
    http: Option<&str>,
) {
    let run = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let marker = format!("rules-live-{transport}-{run}");
    let _cleanup = Cleanup {
        app: Arc::clone(app),
        account: account.to_owned(),
        marker: marker.clone(),
        remove_scripts: http.filter(|http| has_no_script(http)).map(str::to_owned),
    };
    let (first, second) = (format!("{marker}-first"), format!("{marker}-second"));
    app.rules_page_opened();
    rules(
        app,
        RulesIntent::SelectAccount {
            account: account.to_owned(),
        },
    );
    let found = listed(app, account).rules.len();

    add(app, account, &first);
    add(app, account, &second);
    let page = listed(app, account);
    assert_eq!(page.rules.len(), found + 2);
    let at = |page: &RulesPage, marker: &str| {
        page.rules.iter().position(|r| row(page, marker) == Some(r))
    };

    // Switched off, and read back so.
    let before = serial(app);
    let toggle = row(&page, &first)
        .unwrap()
        .toggle
        .expect("the account stores a rule switched off");
    assert!(toggle.enabled);
    rules(
        app,
        RulesIntent::Toggle {
            rule: row(&page, &first).unwrap().id.clone(),
        },
    );
    assert!(matches!(
        outcome_after(app, account, before),
        RulesResult::Saved { .. }
    ));
    assert!(!row(&listed(app, account), &first).unwrap().enabled);

    // Moved one place later, past the second.
    let page = listed(app, account);
    let (was_first, was_second) = (at(&page, &first).unwrap(), at(&page, &second).unwrap());
    assert!(was_first < was_second);
    let before = serial(app);
    rules(
        app,
        RulesIntent::MoveDown {
            rule: row(&page, &first).unwrap().id.clone(),
        },
    );
    assert!(matches!(
        outcome_after(app, account, before),
        RulesResult::Saved { .. }
    ));
    let page = listed(app, account);
    assert!(at(&page, &first).unwrap() > at(&page, &second).unwrap());

    // Edited in the editor: a second value.
    let before = serial(app);
    rules(
        app,
        RulesIntent::Edit {
            rule: row(&page, &second).unwrap().id.clone(),
        },
    );
    eventually(app, "the editor to open", |_| app.rule_editor());
    edit(
        app,
        RuleEditorChange::AddValue {
            list: RuleConditionList::Conditions,
            row: 0,
        },
    );
    let added = format!("{marker}-added");
    edit(
        app,
        RuleEditorChange::SetValue {
            list: RuleConditionList::Conditions,
            row: 0,
            value: 1,
            text: added.clone(),
        },
    );
    rules(app, RulesIntent::Save { confirmed: false });
    assert!(matches!(
        outcome_after(app, account, before),
        RulesResult::Saved { .. }
    ));
    let page = listed(app, account);
    assert!(row(&page, &added).is_some(), "the edit was read back");

    // Changed from another app first: nothing is written here, and the rules are read again.
    other.rules_page_opened();
    rules(
        other,
        RulesIntent::SelectAccount {
            account: account.to_owned(),
        },
    );
    let theirs = listed(other, account);
    let before_other = serial(other);
    rules(
        other,
        RulesIntent::Toggle {
            rule: row(&theirs, &first).unwrap().id.clone(),
        },
    );
    assert!(matches!(
        outcome_after(other, account, before_other),
        RulesResult::Saved { .. }
    ));
    let before = serial(app);
    rules(
        app,
        RulesIntent::Delete {
            rule: row(&page, &second).unwrap().id.clone(),
        },
    );
    assert_eq!(
        outcome_after(app, account, before),
        RulesResult::ChangedElsewhere {
            edited: RuleElsewhere::Untouched
        }
    );
    let page = listed(app, account);
    assert!(
        row(&page, &first).unwrap().enabled,
        "the other app's change, read again"
    );

    // Both deleted: dave's rules are as they were found.
    for marker in [&second, &first] {
        let page = listed(app, account);
        let before = serial(app);
        rules(
            app,
            RulesIntent::Delete {
                rule: row(&page, marker).unwrap().id.clone(),
            },
        );
        assert!(matches!(
            outcome_after(app, account, before),
            RulesResult::Saved { .. }
        ));
    }
    assert_eq!(listed(app, account).rules.len(), found);
}

#[test]
fn rules_over_jmap_sieve() {
    let Ok(http) = std::env::var("STALWART_HTTP_ADDR") else {
        eprintln!("skipping mail-rules JMAP live test: STALWART_HTTP_ADDR unset");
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
    let (_dir, app) = app("rules-jmap", RecordingStore::default());
    let (_other_dir, other) = app_named("rules-jmap-other");
    let account = app.add_account(config()).expect("dave connects").id;
    other.add_account(config()).expect("dave connects again");
    the_rules_are_read_changed_and_restored(&app, &other, &account, "jmap", Some(&http));
}

#[test]
fn rules_over_managesieve() {
    let (Ok(_), Ok(imap), Ok(sieve)) = (
        std::env::var("MAILCAL_EXTRA_CA"),
        std::env::var("MAILCAL_HARNESS_IMAP"),
        std::env::var("MAILCAL_HARNESS_MANAGESIEVE"),
    ) else {
        eprintln!("skipping mail-rules ManageSieve live test: MAILCAL_HARNESS_MANAGESIEVE unset");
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
    let (_dir, app) = app("rules-imap", RecordingStore::default());
    let (_other_dir, other) = app_named("rules-imap-other");
    let account = app.add_account(config.clone()).expect("dave connects").id;
    other.add_account(config).expect("dave connects again");
    let http = std::env::var("STALWART_HTTP_ADDR").ok();
    the_rules_are_read_changed_and_restored(&app, &other, &account, "managesieve", http.as_deref());
}

/// A second app with a store of its own, for the change made elsewhere.
fn app_named(name: &str) -> (tempfile::TempDir, Arc<MailcalApp>) {
    app(name, RecordingStore::default())
}
