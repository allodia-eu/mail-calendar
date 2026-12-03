//! The JSON a host carries, in the shape of the wire.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{Answered, Asked, Id, Reply};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Question {
    Folders { account: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Answer {
    Folders(Vec<String>),
    MailPage { rows: Vec<u32> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Refusal {
    reason: String,
}

/// What a host receives, as its own enum would carry an answer.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Incoming {
    Answer(Answered<Answer, Refusal>),
}

fn answered(id: u64, reply: Reply<Answer, Refusal>) -> Incoming {
    Incoming::Answer(Answered {
        id: Id::from_raw(id),
        reply,
    })
}

#[test]
fn a_question_carries_its_id_beside_it() {
    let asked = Asked {
        id: Id::from_raw(7),
        question: Question::Folders {
            account: "A".to_owned(),
        },
    };
    let value = json!({ "id": 7, "question": { "folders": { "account": "A" } } });
    assert_eq!(serde_json::to_value(&asked).unwrap(), value);
    assert_eq!(
        serde_json::from_value::<Asked<Question>>(value).unwrap(),
        asked
    );
}

#[test]
fn every_reply_reads_and_writes_in_the_shape_of_the_wire() {
    let cases = [
        (
            json!({ "answer": { "id": 7, "folders": ["Inbox"] } }),
            answered(7, Reply::Answer(Answer::Folders(vec!["Inbox".to_owned()]))),
        ),
        (
            json!({ "answer": { "id": 8, "mail_page": { "rows": [1, 2] } } }),
            answered(8, Reply::Answer(Answer::MailPage { rows: vec![1, 2] })),
        ),
        (
            json!({ "answer": { "id": 10, "accepted": null } }),
            answered(10, Reply::Accepted),
        ),
        (
            json!({ "answer": { "id": 10, "refused": { "reason": "not_found" } } }),
            answered(
                10,
                Reply::Refused(Refusal {
                    reason: "not_found".to_owned(),
                }),
            ),
        ),
        (
            json!({ "answer": { "id": 7, "failed": { "retryable": true } } }),
            answered(7, Reply::Failed { retryable: true }),
        ),
    ];
    for (value, incoming) in cases {
        assert_eq!(
            serde_json::from_value::<Incoming>(value.clone()).unwrap(),
            incoming,
            "{value}"
        );
        assert_eq!(serde_json::to_value(&incoming).unwrap(), value);
    }
}

#[test]
fn an_answer_the_core_does_not_know_is_refused() {
    let value = json!({ "answer": { "id": 7, "unheard_of": [] } });
    assert!(serde_json::from_value::<Incoming>(value).is_err());
}
