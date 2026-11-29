//! Leaves dave's rules as the run found them, however it ends: every rule carrying this run's
//! marker deleted from a fresh read, and, where dave had no script at all, his scripts removed
//! again over JMAP, since a first write makes one.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use mailcal_bindings::{Intent, MailcalApp, RulesIntent, RulesListState, RulesPage};
use serde_json::{Value, json};

const DAVE: &str = "dave@test.local";
const DAVE_PW: &str = "harness-dave-pw";

/// Cleans up when dropped, a failed assertion included.
pub(super) struct Cleanup {
    pub(super) app: Arc<MailcalApp>,
    pub(super) account: String,
    /// What every rule this run adds carries.
    pub(super) marker: String,
    /// The harness's HTTP address, where dave had no script when the run began.
    pub(super) remove_scripts: Option<String>,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        let cleaned = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            delete_marked(&self.app, &self.account, &self.marker);
            if let Some(http) = &self.remove_scripts {
                remove_scripts(http);
            }
        }));
        if cleaned.is_err() {
            eprintln!("mail-rules live test: dave's rules could not all be restored");
        }
    }
}

/// `app`'s page once `check` answers, or `None` after a minute.
fn within_a_minute<T>(app: &MailcalApp, check: impl Fn(&RulesPage) -> Option<T>) -> Option<T> {
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        if let Some(found) = check(&app.rules_page()) {
            return Some(found);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    None
}

/// Deletes, one at a time from a fresh read, every rule a value of which starts with `marker`.
fn delete_marked(app: &MailcalApp, account: &str, marker: &str) {
    if app.rule_editor().is_some() {
        app.dispatch(Intent::Rules {
            intent: RulesIntent::Cancel,
        });
    }
    app.rules_page_opened();
    for _ in 0..20 {
        let Some(page) = within_a_minute(app, |page| {
            (page.selected.as_deref() == Some(account)
                && page.state == RulesListState::Listed
                && page.refresh.enabled)
                .then(|| page.clone())
        }) else {
            return;
        };
        let Some(row) = page.rules.iter().find(|row| {
            row.summary.as_ref().is_some_and(|summary| {
                summary
                    .conditions
                    .iter()
                    .any(|condition| condition.values.iter().any(|v| v.starts_with(marker)))
            })
        }) else {
            return;
        };
        let serial = page.outcome.map_or(0, |outcome| outcome.serial);
        app.dispatch(Intent::Rules {
            intent: RulesIntent::Delete {
                rule: row.id.clone(),
            },
        });
        within_a_minute(app, |page| {
            page.outcome
                .as_ref()
                .filter(|outcome| outcome.serial > serial && page.refresh.enabled)
                .map(|_| ())
        });
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "a test drives a runtime of its own from the test harness's thread, never a host's"
)]
fn block_on<T>(work: impl Future<Output = T>) -> T {
    tokio::runtime::Runtime::new().unwrap().block_on(work)
}

/// One JMAP request as dave with the Sieve capability, its `methodCalls` built from his account.
async fn sieve_call(http: &str, calls: impl FnOnce(&str) -> Value) -> Option<Value> {
    let client = mailcal_nextcloud::client_for(&mailcal_account::setup_trust_policy()).ok()?;
    let session: Value = client
        .get(format!("http://{http}/jmap/session"))
        .basic_auth(DAVE, Some(DAVE_PW))
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let account = session["primaryAccounts"]["urn:ietf:params:jmap:sieve"].as_str()?;
    let body = json!({
        "using": ["urn:ietf:params:jmap:core", "urn:ietf:params:jmap:sieve"],
        "methodCalls": calls(account),
    });
    client
        .post(format!("http://{http}/jmap/"))
        .basic_auth(DAVE, Some(DAVE_PW))
        .json(&body)
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()
}

/// The ids of dave's Sieve scripts.
fn script_ids(http: &str) -> Option<Vec<String>> {
    let answer = block_on(sieve_call(
        http,
        |account| json!([["SieveScript/get", {"accountId": account, "ids": null}, "0"]]),
    ))?;
    let list = answer["methodResponses"][0][1]["list"].as_array()?;
    Some(
        list.iter()
            .filter_map(|script| script["id"].as_str().map(str::to_owned))
            .collect(),
    )
}

/// Whether dave has no Sieve script: what the clean-up restores.
pub(super) fn has_no_script(http: &str) -> bool {
    script_ids(http).is_some_and(|ids| ids.is_empty())
}

/// Switches dave's active script off, then removes every script he has.
fn remove_scripts(http: &str) {
    let Some(ids) = script_ids(http).filter(|ids| !ids.is_empty()) else {
        return;
    };
    block_on(sieve_call(
        http,
        |account| json!([["SieveScript/set", {"accountId": account, "onSuccessDeactivateScript": true}, "0"]]),
    ));
    block_on(sieve_call(
        http,
        |account| json!([["SieveScript/set", {"accountId": account, "destroy": ids}, "0"]]),
    ));
}
