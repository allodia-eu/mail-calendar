//! A small core over folders and items, enough to exercise every guarantee.

use std::{future::Future, pin::Pin, time::Duration};

use crate::{Core, Cx, Data, Io, Needs, NoticeId, Status};

pub(crate) const INBOX: Folder = Folder(1);
pub(crate) const ARCHIVE: Folder = Folder(2);
pub(crate) const PAUSE: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Folder(pub(crate) u8);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Query {
    Folders,
    Page(Folder),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Question {
    Folders,
    Page(Folder),
    Members(u32),
    Move {
        item: u32,
        from: Folder,
    },
    /// One of the questions of a test's own task: its key, and which question.
    Part(u8, u8),
}

impl Question {
    pub(crate) fn is_page(&self) -> bool {
        matches!(self, Self::Page(_))
    }

    pub(crate) fn is_move(&self) -> bool {
        matches!(self, Self::Move { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Folders(Vec<Folder>),
    Rows(Vec<u32>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    NotFound,
    Forbidden,
    /// A write failed in transport: whether it was applied is unknown.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Folders,
    Folder(Folder),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Hidden(pub(crate) u32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Archive(u32),
    Pause,
    Job(u8),
}

/// A task a test writes itself.
pub(crate) type Job = Box<dyn FnOnce(Io<Toy>) -> Pin<Box<dyn Future<Output = ()>>>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Surface {
    Folders,
    List,
    Notices,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Snapshot {
    Folders {
        status: Option<Status>,
        rows: Vec<Folder>,
    },
    List(Option<List>),
    Notices(Vec<(NoticeId, Reason)>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct List {
    pub(crate) folder: Folder,
    pub(crate) status: Status,
    pub(crate) rows: Vec<u32>,
}

pub(crate) enum Intent {
    Select(Folder),
    Leave,
    /// Hides `item` from the selected folder and moves it.
    Move(u32),
    /// Asks the members of `item`, then moves every one of them.
    Archive(u32),
    Type(&'static str),
    Dismiss(NoticeId),
    Run(Key, Job),
    /// Runs a task that hides `item` from the start.
    Hold(Key, Job, u32),
    /// Runs a task that hides each of `items` from the start.
    HoldMany(Key, Job, Vec<u32>),
    Abort(Key),
}

/// What a task saw: its key, and the members it was answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Seen {
    pub(crate) item: u32,
    pub(crate) members: Option<Vec<u32>>,
}

#[derive(Debug, Default)]
pub(crate) struct Toy {
    pub(crate) selected: Option<Folder>,
    /// Needs `Query::Folders` too.
    pub(crate) folder_pane: bool,
    pub(crate) typed: &'static str,
    pub(crate) searched: Vec<&'static str>,
    pub(crate) seen: Vec<Seen>,
    /// What tasks a test wrote noted down.
    pub(crate) notes: Vec<u32>,
}

impl Toy {
    pub(crate) fn with_folder_pane() -> Self {
        Self {
            folder_pane: true,
            ..Self::default()
        }
    }

    pub(crate) fn move_item(cx: &mut Cx<'_, Self>, item: u32, from: Folder) {
        cx.write(Question::Move { item, from }, Change::Folder(from))
            .showing(Hidden(item))
            .if_refused(Notice)
            .if_failed(|| Notice(Reason::Unknown));
    }
}

#[derive(Debug)]
pub(crate) struct Notice(pub(crate) Reason);

impl Core for Toy {
    type Answer = Answer;
    type Change = Change;
    type Intent = Intent;
    type Key = Key;
    type Notice = Notice;
    type Overlay = Hidden;
    type Query = Query;
    type Question = Question;
    type Refusal = Reason;
    type Snapshot = Snapshot;
    type Surface = Surface;

    const SURFACES: &'static [Surface] = &[Surface::Folders, Surface::List, Surface::Notices];

    fn question(query: &Query) -> Question {
        match query {
            Query::Folders => Question::Folders,
            Query::Page(folder) => Question::Page(*folder),
        }
    }

    fn affects(change: &Change, query: &Query) -> bool {
        match (change, query) {
            (Change::Folders, Query::Folders) => true,
            (Change::Folder(changed), Query::Page(folder)) => changed == folder,
            _ => false,
        }
    }

    fn needs(&self, needs: &mut Needs<Query>) {
        if self.folder_pane {
            needs.need(Query::Folders);
        }
        if let Some(folder) = self.selected {
            needs.need(Query::Page(folder));
            // A second surface wanting the same read.
            needs.need(Query::Page(folder));
        }
    }

    fn intent(&mut self, cx: &mut Cx<'_, Self>, intent: Intent) {
        match intent {
            Intent::Select(folder) => self.selected = Some(folder),
            Intent::Leave => self.selected = None,
            Intent::Move(item) => {
                if let Some(from) = self.selected {
                    Self::move_item(cx, item, from);
                }
            }
            Intent::Archive(item) => {
                cx.task(Key::Archive(item), move |io| async move {
                    let members = io.ask(Question::Members(item)).await.into_answer();
                    let members = match members {
                        Some(Answer::Rows(rows)) => Some(rows),
                        _ => None,
                    };
                    io.update(move |core: &mut Toy, cx| {
                        core.seen.push(Seen {
                            item,
                            members: members.clone(),
                        });
                        if let Some(from) = core.selected {
                            for member in members.unwrap_or_default() {
                                Self::move_item(cx, member, from);
                            }
                        }
                    })
                    .await;
                })
                .showing(Hidden(item));
            }
            Intent::Type(text) => {
                self.typed = text;
                cx.after(Key::Pause, PAUSE, |core: &mut Toy, _| {
                    core.searched.push(core.typed);
                });
            }
            Intent::Dismiss(id) => cx.dismiss(id),
            Intent::Run(key, job) => {
                cx.task(key, job);
            }
            Intent::Hold(key, job, item) => {
                cx.task(key, job).showing(Hidden(item));
            }
            Intent::HoldMany(key, job, items) => {
                let mut started = cx.task(key, job);
                for item in items {
                    started.showing(Hidden(item));
                }
            }
            Intent::Abort(key) => cx.abort(&key),
        }
    }

    fn snapshot(&self, surface: Surface, data: &Data<'_, Self>) -> Snapshot {
        match surface {
            Surface::Folders => {
                let read = data.read(&Query::Folders);
                let rows = match read.as_ref().and_then(|r| r.value) {
                    Some(Answer::Folders(rows)) => rows.clone(),
                    _ => Vec::new(),
                };
                Snapshot::Folders {
                    status: read.map(|r| r.status),
                    rows,
                }
            }
            Surface::List => Snapshot::List(self.selected.map(|folder| {
                let read = data
                    .read(&Query::Page(folder))
                    .expect("a selected folder is needed");
                let hidden: Vec<u32> = data.overlays().map(|h| h.0).collect();
                let rows = match read.value {
                    Some(Answer::Rows(rows)) => rows
                        .iter()
                        .copied()
                        .filter(|r| !hidden.contains(r))
                        .collect(),
                    _ => Vec::new(),
                };
                List {
                    folder,
                    status: read.status,
                    rows,
                }
            })),
            Surface::Notices => {
                Snapshot::Notices(data.notices().map(|(id, notice)| (id, notice.0)).collect())
            }
        }
    }
}

/// Rows `first..first + count`.
pub(crate) fn page(first: u32, count: u32) -> Answer {
    Answer::Rows((first..first + count).collect())
}

pub(crate) fn rows(snapshot: &Snapshot) -> Vec<u32> {
    match snapshot {
        Snapshot::List(Some(list)) => list.rows.clone(),
        other => panic!("not a list: {other:?}"),
    }
}

pub(crate) fn list_status(snapshot: &Snapshot) -> Status {
    match snapshot {
        Snapshot::List(Some(list)) => list.status,
        other => panic!("not a list: {other:?}"),
    }
}
