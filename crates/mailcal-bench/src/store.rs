//! A seeded store on disk: the database today's core would have written, and a note of what is in
//! it.

use std::{collections::HashMap, error::Error, path::Path, sync::Arc};

use engine_api::{AccountId, Engine, IgnoreCommits, Mailbox, MailboxId, Message, StreamTuning};
use futures::StreamExt;
use serde::{Deserialize, Serialize};

use crate::{
    change::Change,
    mailbox::{INBOX, Today, folder_id, folders, messages},
    server::Server,
    shape::Shape,
};

/// The account every store holds.
pub(crate) const ACCOUNT: &str = "bench@test.local";
/// Moves when the generator does: numbers over different mailboxes are not comparable.
pub(crate) const DATASET: u32 = 1;

const DATABASE: &str = "mailcal.sqlite";
const NOTE: &str = "seeded.json";

/// Any failure, for a tool that only prints it.
pub(crate) type Failure = Box<dyn Error + Send + Sync>;

/// What a store holds, written beside it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Seeded {
    /// The version of the generator.
    pub(crate) dataset: u32,
    /// The shape's name.
    pub(crate) shape: String,
    /// Whether the server reports how many messages each folder holds.
    pub(crate) counts: bool,
    /// The day every date counts back from.
    pub(crate) day: String,
    /// Messages in the account.
    pub(crate) messages: usize,
    /// Folders in the account.
    pub(crate) folders: usize,
    /// Messages in the inbox.
    pub(crate) inbox: usize,
    /// Conversations with a message in the inbox: the rows a complete list has.
    pub(crate) inbox_conversations: usize,
}

impl Seeded {
    /// Reads the note in `dir`, refusing one of another generator.
    pub(crate) fn read(dir: &Path) -> Result<Self, Failure> {
        let note = std::fs::read_to_string(dir.join(NOTE))
            .map_err(|err| format!("no seeded store in {}: {err}", dir.display()))?;
        let seeded: Self = serde_json::from_str(&note)?;
        if seeded.dataset != DATASET {
            return Err(format!(
                "the store holds dataset {}, this program makes {DATASET}",
                seeded.dataset
            )
            .into());
        }
        Ok(seeded)
    }

    /// The change a sync brings to this mailbox.
    pub(crate) fn change(&self) -> Result<Change, Failure> {
        let shape = Shape::named(&self.shape).ok_or("the store's shape has no definition")?;
        Ok(Change::of(shape, day(&self.day)?))
    }
}

pub(crate) fn account() -> AccountId {
    AccountId::try_from(ACCOUNT).expect("an account id")
}

fn day(day: &str) -> Result<Today, Failure> {
    Today::of(day).ok_or_else(|| format!("{day} is not a date (YYYY-MM-DD)").into())
}

/// Opens the database in `dir`.
pub(crate) fn open(dir: &Path) -> Result<Engine, Failure> {
    Ok(Engine::open(dir.join(DATABASE))?)
}

/// Each folder with the counts the server reports for it.
fn counted(mut folders: Vec<Mailbox>, messages: &[Message]) -> Vec<Mailbox> {
    let mut held: HashMap<&MailboxId, (u32, u32)> = HashMap::new();
    for message in messages {
        for folder in message.mailboxes.iter() {
            let (unread, total) = held.entry(folder).or_default();
            *unread += u32::from(message.is_unread());
            *total += 1;
        }
    }
    for folder in &mut folders {
        let (unread, total) = held.get(&folder.id).copied().unwrap_or_default();
        folder.unread_count = Some(unread);
        folder.total_count = Some(total);
    }
    folders
}

/// One sync of the account, failing on the first part of it that did.
async fn sync(engine: &Engine, server: &Server) -> Result<(), Failure> {
    let report = engine
        .sync_mail(
            std::slice::from_ref(server),
            &account(),
            StreamTuning::default(),
            &IgnoreCommits,
        )
        .await;
    report.account_steps?;
    report.mailboxes.ok_or("the folder list was not synced")??;
    for folder in report.folders {
        folder.result?;
    }
    Ok(())
}

/// Seeds a store of the shape called `name` in `dir`, as a first sync and the fetch of every body
/// after it leave one.
pub(crate) async fn seed(
    dir: &Path,
    name: &str,
    counts: bool,
    on: &str,
) -> Result<Seeded, Failure> {
    let shape = Shape::named(name).ok_or_else(|| format!("no shape {name}"))?;
    let seeded = seed_shape(dir, name, shape, counts, on).await?;
    std::fs::write(dir.join(NOTE), serde_json::to_string_pretty(&seeded)?)?;
    Ok(seeded)
}

/// [`seed`] for any shape, without the note.
pub(crate) async fn seed_shape(
    dir: &Path,
    name: &str,
    shape: Shape,
    counts: bool,
    on: &str,
) -> Result<Seeded, Failure> {
    let all = Arc::new(messages(shape, day(on)?));
    let folders = if counts {
        counted(folders(shape), &all)
    } else {
        folders(shape)
    };
    let inbox: Vec<&Message> = all
        .iter()
        .filter(|m| m.mailboxes.iter().any(|id| *id == folder_id(INBOX)))
        .collect();
    let conversations: std::collections::HashSet<_> = inbox
        .iter()
        .filter_map(|m| m.thread.as_ref().map(|t| t.id.as_str()))
        .collect();
    let seeded = Seeded {
        dataset: DATASET,
        shape: name.to_owned(),
        counts,
        day: on.to_owned(),
        messages: all.len(),
        folders: folders.len(),
        inbox: inbox.len(),
        inbox_conversations: conversations.len(),
    };
    let engine = open(dir)?;
    let server = Server::holding(folders, Arc::clone(&all));
    sync(&engine, &server).await?;
    // The app fetches every body it lacks after each sync. A store without them would make every
    // timed sync do that work for the whole mailbox.
    let account = account();
    let mut warmed = std::pin::pin!(engine.warm_message_sources(&server, &account, &all));
    while let Some((_, outcome)) = warmed.next().await {
        outcome?;
    }
    let missing = engine
        .mail_missing_body(std::slice::from_ref(&account), 1)
        .await?;
    if !missing.is_empty() {
        return Err("a seeded message has no body".into());
    }
    Ok(seeded)
}
