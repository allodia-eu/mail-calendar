//! Leaves dave's automatic reply and Sieve scripts as the run found them, however it ends. Stalwart
//! keeps one set of scripts per account for JMAP and ManageSieve alike, and a reply the app writes
//! over ManageSieve lives in them, so the run takes a copy of both over JMAP first and writes the
//! copy back: the reply as JMAP holds it, each script's text and which one is active, and no script
//! the run made.

use serde_json::{Value, json};

const DAVE: &str = "dave@test.local";
const DAVE_PW: &str = "harness-dave-pw";

/// Dave's reply and scripts as they were.
pub(super) struct Found {
    http: String,
    reply: Value,
    /// Each script's name, text and whether it is the active one.
    scripts: Vec<(String, String, bool)>,
}

#[expect(
    clippy::disallowed_methods,
    reason = "a test drives a runtime of its own from the test harness's thread, never a host's"
)]
fn block_on<T>(work: impl Future<Output = T>) -> T {
    tokio::runtime::Runtime::new().unwrap().block_on(work)
}

struct Jmap {
    client: reqwest::Client,
    http: String,
    account: String,
}

impl Jmap {
    async fn connect(http: &str) -> Option<Self> {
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
        let account = session["primaryAccounts"]["urn:ietf:params:jmap:sieve"]
            .as_str()?
            .to_owned();
        Some(Self {
            client,
            http: http.to_owned(),
            account,
        })
    }

    async fn call(&self, calls: Value) -> Option<Value> {
        let body = json!({
            "using": [
                "urn:ietf:params:jmap:core",
                "urn:ietf:params:jmap:sieve",
                "urn:ietf:params:jmap:vacationresponse",
            ],
            "methodCalls": calls,
        });
        self.client
            .post(format!("http://{}/jmap/", self.http))
            .basic_auth(DAVE, Some(DAVE_PW))
            .json(&body)
            .send()
            .await
            .ok()?
            .json()
            .await
            .ok()
    }

    async fn download(&self, blob: &str) -> Option<String> {
        let url = format!(
            "http://{}/jmap/download/{}/{blob}/script.sieve?accept=application/sieve",
            self.http, self.account
        );
        let response = self.client.get(url).basic_auth(DAVE, Some(DAVE_PW)).send();
        response.await.ok()?.text().await.ok()
    }

    async fn upload(&self, text: &str) -> Option<String> {
        let url = format!("http://{}/jmap/upload/{}/", self.http, self.account);
        let response = self
            .client
            .post(url)
            .basic_auth(DAVE, Some(DAVE_PW))
            .header("Content-Type", "application/sieve")
            .body(text.to_owned())
            .send();
        let answer: Value = response.await.ok()?.json().await.ok()?;
        answer["blobId"].as_str().map(str::to_owned)
    }

    async fn scripts(&self) -> Option<Vec<Value>> {
        let account = &self.account;
        let answer = self
            .call(json!([["SieveScript/get", {"accountId": account, "ids": null}, "0"]]))
            .await?;
        answer["methodResponses"][0][1]["list"].as_array().cloned()
    }
}

/// Takes a copy of dave's reply and scripts over the harness's JMAP at `http`.
pub(super) fn take(http: &str) -> Option<Found> {
    block_on(async {
        let jmap = Jmap::connect(http).await?;
        let account = &jmap.account;
        let answer = jmap
            .call(json!([["VacationResponse/get", {"accountId": account, "ids": null}, "0"]]))
            .await?;
        let reply = answer["methodResponses"][0][1]["list"][0].clone();
        let mut scripts = Vec::new();
        for script in jmap.scripts().await? {
            let text = jmap.download(script["blobId"].as_str()?).await?;
            let name = script["name"].as_str()?.to_owned();
            scripts.push((name, text, script["isActive"].as_bool()?));
        }
        Some(Found {
            http: http.to_owned(),
            reply,
            scripts,
        })
    })
}

/// Writes `found` back: the reply, every script's text and which is active, and no other script.
pub(super) fn put_back(found: &Found) -> Option<()> {
    block_on(async {
        let jmap = Jmap::connect(&found.http).await?;
        let account = &jmap.account;
        let mut reply = found.reply.clone();
        reply.as_object_mut()?.remove("id");
        jmap.call(json!([["VacationResponse/set",
            {"accountId": account, "update": {"singleton": reply}}, "0"]]))
            .await?;
        let now = jmap.scripts().await?;
        let id_of = |name: &str| {
            now.iter()
                .find(|script| script["name"] == name)
                .and_then(|script| script["id"].as_str())
                .map(str::to_owned)
        };
        jmap.call(json!([["SieveScript/set",
            {"accountId": account, "onSuccessDeactivateScript": true}, "0"]]))
            .await?;
        let made: Vec<_> = now
            .iter()
            .filter(|script| {
                !found
                    .scripts
                    .iter()
                    .any(|(name, ..)| script["name"] == *name)
            })
            .filter_map(|script| script["id"].as_str())
            .collect();
        if !made.is_empty() {
            jmap.call(json!([["SieveScript/set",
                {"accountId": account, "destroy": made}, "0"]]))
                .await?;
        }
        for (name, text, active) in &found.scripts {
            let blob = jmap.upload(text).await?;
            let mut set = match id_of(name) {
                Some(id) => json!({"accountId": account, "update": {id: {"blobId": blob}}}),
                None => json!({"accountId": account,
                    "create": {"put": {"name": name, "blobId": blob}}}),
            };
            if *active {
                let id = id_of(name).unwrap_or_else(|| "#put".to_owned());
                set["onSuccessActivateScript"] = json!(id);
            }
            jmap.call(json!([["SieveScript/set", set, "0"]])).await?;
        }
        Some(())
    })
}

/// Sets dave's reply over JMAP to `text` alone, switched off: a reply read as text, for a transport
/// whose engine writes no HTML.
pub(super) fn put_text(http: &str, text: &str) -> Option<()> {
    block_on(async {
        let jmap = Jmap::connect(http).await?;
        let account = &jmap.account;
        let reply = json!({"isEnabled": false, "fromDate": null, "toDate": null,
            "subject": null, "textBody": text, "htmlBody": null});
        let answer = jmap
            .call(json!([["VacationResponse/set",
                {"accountId": account, "update": {"singleton": reply}}, "0"]]))
            .await?;
        answer["methodResponses"][0][1]["updated"]
            .get("singleton")
            .map(|_| ())
    })
}
