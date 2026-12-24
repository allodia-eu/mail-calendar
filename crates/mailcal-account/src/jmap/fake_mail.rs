//! A JMAP server that holds mail and answers what it is asked, for the tests of a pass that takes
//! several requests: `Email/query` pages by anchor and applies one `after` condition,
//! `Email/changes` pages the net changes by `maxChanges`, and `Email/get` resolves back-references
//! (RFC 8620 §3.7). It loses the connection of whichever request for mail a test names, and may
//! change what it holds as it does.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::{Arc, Mutex},
};

use serde_json::{Map, Value, json};

use super::fake_server::session;
use crate::http_fake::{self, Received, Reply};

/// When every message was received.
const RECEIVED_AT: &str = "2026-01-05T10:00:00Z";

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
    /// Whether the next `Email/changes` is refused, as a server does that cannot say what
    /// changed.
    forgetful: bool,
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

    /// Refuses the next `Email/changes` with `cannotCalculateChanges`, and answers those after it.
    pub(super) fn forget_once(&mut self) {
        self.forgetful = true;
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
            Reply::Json(answer(&mut mail, &request.body).to_string())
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

fn answer(mail: &mut Mail, body: &str) -> Value {
    let request: Value = serde_json::from_str(body).unwrap_or_default();
    let mut responses: Vec<Value> = Vec::new();
    for call in calls_of(&request) {
        let args = resolved(&call[1], &responses);
        let result = match call[0].as_str().unwrap_or_default() {
            "Email/query" => query(mail, &args),
            "Email/get" => Ok(get(mail, &args)),
            "Email/changes" if std::mem::take(&mut mail.forgetful) => Err("cannotCalculateChanges"),
            "Email/changes" => Ok(changes(mail, &args)),
            "Mailbox/query" => Ok(json!({
                "queryState": "folders",
                "canCalculateChanges": false,
                "position": 0,
                "total": 1,
                "ids": ["inbox"],
            })),
            "Mailbox/get" => Ok(json!({
                "state": "folders",
                "list": [{ "id": "inbox", "name": "Inbox", "role": "inbox" }],
                "notFound": [],
            })),
            "Mailbox/changes" => Ok(json!({
                "oldState": "folders",
                "newState": "folders",
                "hasMoreChanges": false,
                "created": [],
                "updated": [],
                "destroyed": [],
            })),
            _ => Ok(json!({ "state": "0", "list": [], "notFound": [] })),
        };
        responses.push(match result {
            Ok(result) => json!([call[0], result, call[2]]),
            Err(refused) => json!(["error", { "type": refused }, call[2]]),
        });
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

/// A page of what the server holds, or the type of the error that refuses it (RFC 8620 §5.5).
fn query(mail: &Mail, args: &Value) -> Result<Value, &'static str> {
    let listed = match &args["filter"] {
        Value::Null => true,
        Value::Object(condition) if condition.keys().eq(["after"]) => {
            condition["after"].as_str().unwrap() <= RECEIVED_AT
        }
        _ => return Err("unsupportedFilter"),
    };
    let ids: Vec<&str> = mail.messages.iter().copied().filter(|_| listed).collect();
    let from = match args["anchor"].as_str() {
        None => 0,
        Some(anchor) => {
            let at = ids.iter().position(|id| *id == anchor);
            1 + at.ok_or("anchorNotFound")?
        }
    };
    Ok(json!({
        "queryState": mail.log.len().to_string(),
        "canCalculateChanges": false,
        "position": from,
        "total": ids.len(),
        "ids": ids.iter().skip(from).take(count(&args["limit"])).collect::<Vec<_>>(),
    }))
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
                "receivedAt": RECEIVED_AT,
                "size": 100,
            })
        })
        .collect();
    json!({ "state": mail.log.len().to_string(), "list": list, "notFound": gone })
}

/// The net changes since the state asked, each id once at its latest: one both created and
/// destroyed since is left out, as a server may do (RFC 8620 §5.2).
fn changes(mail: &Mail, args: &Value) -> Value {
    let since: usize = args["sinceState"].as_str().unwrap().parse().unwrap();
    // By the state the latest change of the id produced: the id, and whether it was held before.
    let mut net: BTreeMap<usize, (&str, bool)> = BTreeMap::new();
    for (at, change) in mail.log.iter().enumerate().skip(since) {
        let (id, held_before) = match change {
            Change::Created(id) => (*id, false),
            Change::Destroyed(id) => (*id, true),
        };
        let earlier = net.iter().find(|(_, (named, _))| *named == id);
        let earlier = earlier.map(|(state, (_, held_before))| (*state, *held_before));
        if let Some((state, _)) = earlier {
            net.remove(&state);
        }
        let held_before = earlier.map_or(held_before, |(_, first)| first);
        net.insert(at + 1, (id, held_before));
    }
    net.retain(|_, (id, held_before)| *held_before || mail.messages.contains(id));
    let page: Vec<_> = net.iter().take(count(&args["maxChanges"])).collect();
    let more = page.len() < net.len();
    let to = match page.last() {
        Some((state, _)) if more => **state,
        _ => mail.log.len(),
    };
    let (held, gone): (Vec<&str>, Vec<&str>) = page
        .iter()
        .map(|(_, (id, _))| *id)
        .partition(|id| mail.messages.contains(id));
    json!({
        "oldState": since.to_string(),
        "newState": to.to_string(),
        "hasMoreChanges": more,
        "created": held,
        "updated": [],
        "destroyed": gone,
    })
}
