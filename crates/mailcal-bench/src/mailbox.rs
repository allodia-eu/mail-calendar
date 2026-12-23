//! A deterministic mailbox of real conversations: long ones, ones spread over folders, Sent
//! copies, drafts, unread mail in the middle and equal dates.
//!
//! Every date counts back from the seeding day, and all of them fall inside [`SPAN_DAYS`]: an
//! account keeps three months of mail unless told otherwise, and mail outside that window would be
//! mail the app does not hold.

use std::{collections::BTreeSet, time::Duration};

use engine_api::{
    EmailAddress, Importance, Keyword, Mailbox, MailboxId, MailboxRole, Memberships, Message,
    MessageIdHeader, SystemKeyword, ThreadId, ThreadRef, UtcDateTime,
};
use engine_core::ids::MessageId;

use crate::shape::{LARGE_FOLDERS, SMALL_FOLDERS, Shape};

/// The inbox's key.
pub(crate) const INBOX: &str = "inbox";
/// The Sent folder's key.
pub(crate) const SENT: &str = "sent";
/// The address the account sends as.
pub(crate) const OWNER: &str = "owner@test.local";

const ARCHIVE: &str = "archive";
const DRAFTS: &str = "drafts";
const MINUTE: u64 = 60;
const DAY: u64 = 24 * 60 * MINUTE;
/// Conversations start within this many days of the seeding day.
const SPAN_DAYS: u64 = 60;
/// No message is older than this, however long its conversation.
const OLDEST_DAYS: u64 = 80;
const SEED: u64 = 0x9E37_79B9_7F4A_7C15;

/// xorshift64*: the same numbers on every machine.
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) const fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// A number under `below`.
    pub(crate) fn next(&mut self, below: u64) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) % below
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next(100) < percent
    }
}

/// A folder's id.
pub(crate) fn folder_id(key: &str) -> MailboxId {
    MailboxId::try_from(key).expect("a folder key")
}

/// The day a mailbox is seeded, which every date counts back from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Today(UtcDateTime);

impl Today {
    /// The start of `day`, written `YYYY-MM-DD`: no seeded message is then in the future.
    pub(crate) fn of(day: &str) -> Option<Self> {
        UtcDateTime::parse_rfc3339(&format!("{day}T00:00:00Z"))
            .ok()
            .map(Self)
    }

    /// `seconds` before it.
    pub(crate) fn less(self, seconds: u64) -> UtcDateTime {
        self.0
            .checked_sub(Duration::from_secs(seconds.min(OLDEST_DAYS * DAY)))
            .expect("a date within the last months")
    }
}

/// A message of `thread` in `folder`, with nothing a row draws yet.
pub(crate) fn message(key: &str, folder: &str, thread: &str, at: UtcDateTime) -> Message {
    let mut message = Message::new(
        MessageId::try_from(key).expect("a message key"),
        Memberships::of_one(folder_id(folder)),
    );
    message.thread = Some(ThreadRef::provider_assigned(
        ThreadId::try_from(thread).expect("a thread id"),
    ));
    message.received_at = Some(at);
    message.envelope.message_id =
        vec![MessageIdHeader::new(format!("<{key}@test.local>")).expect("a message id")];
    message.preview = Some(format!("Preview of {key}, two or three words."));
    message
}

/// Gives `message` the parts a row draws.
pub(crate) fn dress(
    message: &mut Message,
    rng: &mut Rng,
    subject: String,
    mine: bool,
    unread_percent: u64,
) {
    message.envelope.subject = Some(subject);
    let sender = rng.next(400);
    message.envelope.from = vec![if mine {
        EmailAddress::new(OWNER)
    } else {
        let mut from = EmailAddress::new(format!("sender{sender}@test.local"));
        if !sender.is_multiple_of(7) {
            from.name = Some(format!("Sender {sender}"));
        }
        from
    }];
    if !rng.chance(unread_percent) {
        message
            .keywords
            .insert(Keyword::system(SystemKeyword::Seen));
    }
    if rng.chance(5) {
        message
            .keywords
            .insert(Keyword::system(SystemKeyword::Flagged));
    }
    message.has_attachment = rng.chance(10);
    message.envelope.importance = match rng.next(100) {
        0..3 => Importance::High,
        3 => Importance::Low,
        _ => Importance::Normal,
    };
}

/// How long ago the newest message below the deep conversations arrived, in seconds.
fn below_deep(shape: Shape) -> u64 {
    (10 + (shape.deep * shape.deep_size) as u64) * MINUTE
}

/// The conversations on top of a deep mailbox: each one's messages a minute apart and next to one
/// another, so the newest few hundred messages are only a few conversations.
fn deep(shape: Shape, today: Today, rng: &mut Rng, out: &mut Vec<Message>) {
    for conversation in 0..shape.deep {
        for member in 0..shape.deep_size {
            let minutes = 10 + (conversation * shape.deep_size + member) as u64;
            let mut m = message(
                &format!("d{conversation:03}-{member:03}"),
                INBOX,
                &format!("d{conversation:03}"),
                today.less(minutes * MINUTE),
            );
            dress(&mut m, rng, format!("Long topic {conversation}"), false, 20);
            out.push(m);
        }
    }
}

/// The inbox's conversations, newest first, until the inbox holds `want` messages: members in the
/// inbox, the archive, Sent (some with a copy in the inbox) and Drafts.
///
/// The first messages are the same whatever `want` is, so a change to the newest conversations can
/// be worked out without building the whole mailbox.
pub(crate) fn conversations(shape: Shape, want: usize, today: Today) -> Vec<Message> {
    let mut rng = Rng::new(SEED);
    let rng = &mut rng;
    let mut all = Vec::new();
    let mut in_inbox = 0;
    let mut thread = 0u64;
    // An inbox message belongs to a conversation of about two and a half.
    let step = (SPAN_DAYS * DAY * 5 / (shape.inbox.max(1) as u64 * 2)).max(2);
    let mut latest = below_deep(shape);
    while in_inbox < want {
        let id = format!("t{thread:07}");
        // Every twentieth conversation is as new as the one before it.
        if thread % 20 != 19 {
            latest += 1 + rng.next(2 * step - 1);
        }
        let size = match rng.next(100) {
            0..60 => 1,
            60..80 => 2 + rng.next(2),
            80..92 => 4 + rng.next(3),
            92..98 => 7 + rng.next(9),
            _ => 16 + rng.next(45),
        };
        // A very long one near the top, and one whose newest message is a draft.
        let size = match thread {
            3 => 90,
            5 => size.max(4),
            _ => size,
        };
        let archived = thread > 10 && rng.chance(3);
        let drafted = thread == 5 || rng.chance(2);
        let unread = if thread < 50 { 40 } else { 8 };
        let mut ago = latest;
        for member in 0..size {
            if in_inbox >= want {
                break;
            }
            let key = format!("{id}-{member:02}");
            let subject = if member + 1 == size {
                format!("Topic {thread}")
            } else {
                format!("Re: Topic {thread} ({member})")
            };
            let draft = member == 0 && drafted && size > 1;
            // A Sent reply as the newest member must not move the conversation.
            let mine = draft || (size > 1 && (rng.chance(25) || (member == 0 && thread % 50 == 7)));
            let folder = if draft {
                DRAFTS
            } else if mine {
                SENT
            } else if archived || (member > 0 && rng.chance(10)) {
                ARCHIVE
            } else {
                INBOX
            };
            let mut m = message(&key, folder, &id, today.less(ago));
            dress(&mut m, rng, subject, mine, unread);
            if draft {
                m.keywords.insert(Keyword::system(SystemKeyword::Draft));
                m.keywords.remove(&Keyword::system(SystemKeyword::Seen));
            }
            if folder == SENT && rng.chance(30) && !archived {
                // The server's Sent copy and the delivered one: one message, two objects.
                let mut copy = m.clone();
                copy.id = MessageId::try_from(format!("{key}c").as_str()).expect("a message key");
                copy.mailboxes = Memberships::of_one(folder_id(INBOX));
                all.push(copy);
                in_inbox += 1;
            }
            in_inbox += usize::from(folder == INBOX);
            all.push(m);
            // Members up to a day and a half apart, some at one instant.
            if !rng.chance(5) {
                ago += (30 + rng.next(2_000)) * MINUTE;
            }
        }
        thread += 1;
    }
    all
}

/// `count` messages of `folder` in conversations of one to three, a few of them in a second folder
/// too.
fn filed(
    folder: &str,
    also: &str,
    count: usize,
    today: Today,
    rng: &mut Rng,
    out: &mut Vec<Message>,
) {
    let step = SPAN_DAYS * DAY / count.max(1) as u64;
    let mut ago = 100 * MINUTE;
    let (mut made, mut thread) = (0, 0);
    while made < count {
        for member in 0..=rng.next(3) {
            if made >= count {
                break;
            }
            ago += 1 + rng.next(2 * step);
            let mut m = message(
                &format!("{folder}-{thread:05}-{member}"),
                folder,
                &format!("{folder}-t{thread:05}"),
                today.less(ago),
            );
            dress(&mut m, rng, format!("{folder} topic {thread}"), false, 20);
            if rng.chance(5) {
                m.mailboxes =
                    Memberships::new(BTreeSet::from([folder_id(folder), folder_id(also)]))
                        .expect("two folders");
            }
            out.push(m);
            made += 1;
        }
        thread += 1;
    }
}

fn numbered_folders(shape: Shape) -> Vec<String> {
    if shape.large == 0 {
        return Vec::new();
    }
    (1..=LARGE_FOLDERS + SMALL_FOLDERS)
        .map(|n| format!("f{n:02}"))
        .collect()
}

/// The account's folders, without counts.
pub(crate) fn folders(shape: Shape) -> Vec<Mailbox> {
    let folder = |key: &str, name: &str, role| {
        let mut mailbox = Mailbox::new(folder_id(key), name);
        mailbox.role = role;
        mailbox
    };
    let mut all = vec![
        folder(INBOX, "Inbox", Some(MailboxRole::Inbox)),
        folder(ARCHIVE, "Archive", Some(MailboxRole::Archive)),
        folder(DRAFTS, "Drafts", Some(MailboxRole::Drafts)),
        folder(SENT, "Sent", Some(MailboxRole::Sent)),
    ];
    for key in numbered_folders(shape) {
        all.push(folder(&key, &format!("Folder {key}"), None));
    }
    all
}

/// Every message of the account.
pub(crate) fn messages(shape: Shape, today: Today) -> Vec<Message> {
    let mut rng = Rng::new(SEED ^ 1);
    let mut all = Vec::new();
    deep(shape, today, &mut rng, &mut all);
    all.extend(conversations(shape, shape.inbox, today));
    let names = numbered_folders(shape);
    for (i, name) in names.iter().enumerate() {
        let count = if i < LARGE_FOLDERS {
            shape.large
        } else {
            shape.small
        };
        let also = &names[(i + 1) % names.len()];
        filed(name, also, count, today, &mut rng, &mut all);
    }
    all
}
