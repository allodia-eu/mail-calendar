//! A JMAP server that holds mail and answers what it is asked, for the tests of a pass that takes
//! several requests: `Email/query` pages by anchor, `Email/changes` by `maxChanges`, and
//! `Email/get` resolves back-references (RFC 8620 §3.7). It loses the connection of whichever
//! request for mail a test names, and may change what it holds as it does.

use std::{
    collections::{BTreeSet, VecDeque},
    sync::{Arc, Mutex},
};

use serde_json::{Map, Value, json};

use super::fake_server::session;
use crate::http_fake::{self, Received, Reply};

/// One change, whose place in the log is the state it produced.
enum Change {
    Created(&'static str),
    Destroyed(&'static str),
}

/// What the server holds, in the order it is listed.
#[derive(Default)]
pub(super) struct Mail {
    messages: BTreeSet<&'static str>,
    log: Vec<Change>,
}

impl Mail {
    pub(super) fn arrive(&mut self, id: &'static str) {
        self.messages.insert(id);
        self.log.push(Change::Created(id));
    }

    pub(super) fn destroy(&mut self, id: &'static str) {
        self.messages.remove(id);
        self.log.push(Change::Destroyed(id));
    }
}

type Then = Box<dyn FnOnce(&mut Mail) + Send>;

/// What becomes of the requests for mail to come, in turn; every one past them is answered.
type Script = Arc<Mutex<VecDeque<Option<Then>>>>;

/// The running server.
pub(super) struct FakeMail {
    url: String,
    seen: Received,
    mail: Arc<Mutex<Mail>>,
    script: Script,
}

impl FakeMail {
    /// Starts a server on a loopback port holding `ids`.
    pub(super) fn holding(ids: &[&'static str]) -> Self {
        let mut held = Mail::default();
        for id in ids {
            held.arrive(id);
        }
        let mail = Arc::new(Mutex::new(held));
        let script = Script::default();
        let (holds, plays) = (Arc::clone(&mail), Arc::clone(&script));
        let (url, seen) = http_fake::serve_with(move |request| {
            if request.method == "GET" {
                return Reply::Json(session().to_string());
            }
            let mut mail = holds.lock().unwrap();
            if request.body.contains("\"Email/")
                && let Some(Some(then)) = plays.lock().unwrap().pop_front()
            {
                then(&mut mail);
                return Reply::HangUp;
            }
            Reply::Json(answer(&mail, &request.body).to_string())
        });
        Self {
            url,
            seen,
            mail,
            script,
        }
    }

    pub(super) fn url(&self) -> &str {
        &self.url
    }

    /// Changes what the server holds, as another client would.
    pub(super) fn change(&self, change: impl FnOnce(&mut Mail)) {
        change(&mut self.mail.lock().unwrap());
    }

    /// Answers the next `answered` requests for mail and loses the connection of the one after
    /// them, with `then` done to the mail as it does.
    pub(super) fn hang_up_after(
        &self,
        answered: usize,
        then: impl FnOnce(&mut Mail) + Send + 'static,
    ) {
        let mut script = self.script.lock().unwrap();
        script.extend((0..answered).map(|_| None));
        script.push_back(Some(Box::new(then)));
    }

    /// How many times the session was fetched, which is once per connect.
    pub(super) fn connects(&self) -> usize {
        let seen = self.seen.lock().unwrap();
        seen.iter().filter(|seen| seen.method == "GET").count()
    }

    /// The arguments of every call of `method` so far.
    pub(super) fn calls(&self, method: &str) -> Vec<Value> {
        let seen = self.seen.lock().unwrap();
        seen.iter()
            .filter_map(|seen| serde_json::from_str::<Value>(&seen.body).ok())
            .flat_map(|body| calls_of(&body))
            .filter(|call| call[0] == method)
            .map(|call| call[1].clone())
            .collect()
    }
}

fn calls_of(body: &Value) -> Vec<Value> {
    body["methodCalls"].as_array().cloned().unwrap_or_default()
}

fn answer(mail: &Mail, body: &str) -> Value {
    let request: Value = serde_json::from_str(body).unwrap_or_default();
    let mut responses: Vec<Value> = Vec::new();
    for call in calls_of(&request) {
        let args = resolved(&call[1], &responses);
        let result = match call[0].as_str().unwrap_or_default() {
            "Email/query" => query(mail, &args),
            "Email/get" => get(mail, &args),
            "Email/changes" => changes(mail, &args),
            "Mailbox/query" => json!({
                "queryState": "folders",
                "canCalculateChanges": false,
                "position": 0,
                "total": 1,
                "ids": ["inbox"],
            }),
            "Mailbox/get" => json!({
                "state": "folders",
                "list": [{ "id": "inbox", "name": "Inbox", "role": "inbox" }],
                "notFound": [],
            }),
            "Mailbox/changes" => json!({
                "oldState": "folders",
                "newState": "folders",
                "hasMoreChanges": false,
                "created": [],
                "updated": [],
                "destroyed": [],
            }),
            _ => json!({ "state": "0", "list": [], "notFound": [] }),
        };
        responses.push(json!([call[0], result, call[2]]));
    }
    json!({ "methodResponses": responses, "sessionState": "session-1" })
}

/// `args` with each `#name` replaced by what the result it refers to holds at its path.
fn resolved(args: &Value, responses: &[Value]) -> Value {
    let mut resolved = Map::new();
    for (key, value) in args.as_object().into_iter().flatten() {
        let Some(name) = key.strip_prefix('#') else {
            resolved.insert(key.clone(), value.clone());
            continue;
        };
        let earlier = responses
            .iter()
            .find(|response| response[2] == value["resultOf"])
            .expect("the call referred to was answered");
        let path = value["path"].as_str().unwrap().trim_start_matches('/');
        resolved.insert(name.to_owned(), earlier[1][path].clone());
    }
    Value::Object(resolved)
}

fn count(value: &Value) -> usize {
    value
        .as_u64()
        .map_or(usize::MAX, |n| usize::try_from(n).unwrap())
}

fn query(mail: &Mail, args: &Value) -> Value {
    let ids: Vec<&str> = mail.messages.iter().copied().collect();
    let from = args["anchor"].as_str().map_or(0, |anchor| {
        1 + ids.iter().position(|id| *id == anchor).expect("the anchor")
    });
    json!({
        "queryState": mail.log.len().to_string(),
        "canCalculateChanges": false,
        "position": from,
        "total": ids.len(),
        "ids": ids.iter().skip(from).take(count(&args["limit"])).collect::<Vec<_>>(),
    })
}

fn get(mail: &Mail, args: &Value) -> Value {
    let asked: Vec<&str> = args["ids"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let (list, gone): (Vec<_>, Vec<_>) =
        asked.into_iter().partition(|id| mail.messages.contains(id));
    let list: Vec<Value> = list
        .into_iter()
        .map(|id| {
            json!({
                "id": id,
                "mailboxIds": { "inbox": true },
                "keywords": {},
                "receivedAt": "2026-01-05T10:00:00Z",
                "size": 100,
            })
        })
        .collect();
    json!({ "state": mail.log.len().to_string(), "list": list, "notFound": gone })
}

fn changes(mail: &Mail, args: &Value) -> Value {
    let since: usize = args["sinceState"].as_str().unwrap().parse().unwrap();
    let to = since
        .saturating_add(count(&args["maxChanges"]))
        .min(mail.log.len());
    let (mut created, mut destroyed) = (Vec::new(), Vec::new());
    for change in &mail.log[since..to] {
        match change {
            Change::Created(id) => created.push(id),
            Change::Destroyed(id) => destroyed.push(id),
        }
    }
    json!({
        "oldState": since.to_string(),
        "newState": to.to_string(),
        "hasMoreChanges": to < mail.log.len(),
        "created": created,
        "updated": [],
        "destroyed": destroyed,
    })
}
