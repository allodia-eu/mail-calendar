//! The model's half of a message file opened from the desktop, such as a saved `.eml`
//! (`docs/os-integration.md`, "Opening a message file"): asking the core to read it into a reading
//! window's slot, and where that window's attachments are decoded from. An attachment the core
//! marks `opens_as_message` opens into the same kind of window (`docs/reading-window.md`).
//!
//! The window is a reading window ([`super::reading_windows`]) in the same map, so the reload, the
//! close and the sweep with the mailbox cover it unchanged. What it offers is decided from the
//! core's `from_file` alone (`docs/reading-actions.md`, "A message from a file").

use std::{collections::HashMap, path::Path, sync::Arc};

use adw::prelude::*;
use mailcal_bindings::{MailcalApp, MailcalError, ReadingSnapshot, save::MessageFileError};

use super::{
    AppInput, AppModel,
    avatar::AvatarData,
    model::{self, OpenedMessage, ReadingState},
    reader::ReadingSource,
};
use crate::l10n;

impl AppModel {
    /// A message file handed over, or the core's answer to opening one or an attachment.
    pub(super) fn message_file_input(&mut self, input: AppInput, sender: &relm4::Sender<AppInput>) {
        match input {
            AppInput::OpenMessageFile(path) => self.open_message_file(&path, sender),
            AppInput::MessageFileOpened {
                window,
                result,
                from_desktop,
            } => self.message_file_opened(window, result, from_desktop),
            _ => {}
        }
    }

    /// Opens the message file at `path` in a reading window of its own, or brings forward the
    /// window it is already in. The core reads the file off the main loop; a file that arrives
    /// before the core is open was held with every other input until it was.
    pub(super) fn open_message_file(&mut self, path: &Path, sender: &relm4::Sender<AppInput>) {
        let window = crate::message_file::window_id(path);
        if self.reading_windows.contains_key(&window) {
            self.bring_reading_window_forward(window);
            return;
        }
        let Some(app) = &self.app else {
            self.notice = Some(refusal_text(MessageFileError::Unreadable).to_owned());
            return;
        };
        if !self.message_files_opening.insert(window.clone()) {
            return;
        }
        let app = Arc::clone(app);
        let path = path.to_string_lossy().into_owned();
        let sender = sender.clone();
        std::thread::spawn(move || {
            let result = app
                .open_message_file(window.clone(), path)
                .map(|()| Box::new(app.reading_window_view(window.clone())));
            sender.emit(AppInput::MessageFileOpened {
                window,
                result,
                from_desktop: true,
            });
        });
    }

    /// The core has read the file or the attachment into `window`'s slot, or refused it. A
    /// refusal opens no window; the notice that says a failed attachment open says why. For a file
    /// the desktop handed over, the mailbox comes forward to show it: the launch left the mailbox
    /// where it was ([`crate::outside_request`]), and the person is in another app.
    pub(super) fn message_file_opened(
        &mut self,
        window: String,
        result: Result<Box<ReadingSnapshot>, MessageFileError>,
        from_desktop: bool,
    ) {
        self.message_files_opening.remove(&window);
        match result {
            Ok(body) => {
                let mut state = ReadingState::new(model::empty_reading());
                state.open(OpenedMessage {
                    account: String::new(),
                    key: window.clone(),
                    subject: body.subject.clone(),
                    from: body.from.clone(),
                    date: body.date.clone(),
                    avatar: AvatarData::from(&body.avatar),
                });
                state.snapshot = *body;
                self.reading_windows.insert(window.clone(), state);
                self.bring_reading_window_forward(window);
            }
            Err(refusal) => {
                log::info!("message file refused: {refusal:?}");
                self.notice = Some(refusal_text(refusal).to_owned());
                if from_desktop {
                    present_mailbox();
                }
            }
        }
    }

    /// Where the attachments of what `source` shows are decoded from: the file the core holds
    /// for a message file's window, or the mailbox message otherwise.
    pub(super) fn attachment_origin(&self, source: &ReadingSource) -> Option<AttachmentOrigin> {
        AttachmentOrigin::of(source, self.reader(source)?)
    }

    /// Open on attachment `id` of what `source` shows: a message opens in a reading window of its
    /// own (`docs/reading-window.md`), anything else goes to the desktop.
    pub(super) fn open_attachment_or_message(
        &mut self,
        source: &ReadingSource,
        id: u32,
        file_name: &str,
        sender: &relm4::Sender<AppInput>,
    ) {
        let Some(state) = self.reader(source) else {
            return;
        };
        match AttachmentOpen::decide(source, state, id, &self.reading_windows) {
            Some(AttachmentOpen::System) => {
                self.open_attachment(source, id, file_name, sender.clone());
            }
            Some(AttachmentOpen::Forward(window)) => self.bring_reading_window_forward(window),
            Some(AttachmentOpen::Message { window, origin }) => {
                self.open_message_attachment(window, origin, id, sender);
            }
            None => {}
        }
    }

    /// Asks the core, off the main loop, to open attachment `id` of `origin` as a message in
    /// `window`. A refusal is said where a failed open is, and opens no window.
    fn open_message_attachment(
        &mut self,
        window: String,
        origin: AttachmentOrigin,
        id: u32,
        sender: &relm4::Sender<AppInput>,
    ) {
        let Some(app) = &self.app else {
            return;
        };
        if !self.message_files_opening.insert(window.clone()) {
            return;
        }
        let app = Arc::clone(app);
        let sender = sender.clone();
        std::thread::spawn(move || {
            let result = origin
                .open_as_message(&app, window.clone(), id)
                .map(|()| Box::new(app.reading_window_view(window.clone())));
            sender.emit(AppInput::MessageFileOpened {
                window,
                result,
                from_desktop: false,
            });
        });
    }
}

/// Brings the mailbox window forward: the one window whose notice says why a file did not open,
/// whichever window was focused last. It is the app's only `adw::ApplicationWindow`; reading
/// windows and the composer are `adw::Window`s.
fn present_mailbox() {
    let mailbox = relm4::main_adw_application()
        .windows()
        .into_iter()
        .find(ObjectExt::is::<adw::ApplicationWindow>);
    if let Some(window) = mailbox {
        window.present();
    }
}

/// What Open on an attachment does. The core's `opens_as_message` decides; the client never
/// guesses from a name or a type.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum AttachmentOpen {
    /// Decode it and hand it to the desktop.
    System,
    /// It is a message already open in this window: bring the window forward.
    Forward(String),
    /// Ask the core to open it as a message in the reading window `window`.
    Message {
        window: String,
        origin: AttachmentOrigin,
    },
}

impl AttachmentOpen {
    /// Decided for attachment `id` of the message `state` shows in `source`, with `windows` the
    /// reading windows open now.
    pub(super) fn decide(
        source: &ReadingSource,
        state: &ReadingState,
        id: u32,
        windows: &HashMap<String, ReadingState>,
    ) -> Option<Self> {
        let row = state.snapshot.attachments.iter().find(|row| row.id == id)?;
        if !row.opens_as_message {
            return Some(Self::System);
        }
        let origin = AttachmentOrigin::of(source, state)?;
        let window = origin.message_window(id);
        Some(if windows.contains_key(&window) {
            Self::Forward(window)
        } else {
            Self::Message { window, origin }
        })
    }
}

/// What a reader's attachments are decoded from.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum AttachmentOrigin {
    Mailbox { account: String, key: String },
    File { window: String },
}

impl AttachmentOrigin {
    /// Decided from the core's `from_file` on the body `state` shows, never from the host.
    fn of(source: &ReadingSource, state: &ReadingState) -> Option<Self> {
        let opened = state.opened.as_ref()?;
        if state.matches_opened() && state.snapshot.from_file {
            return Some(Self::File {
                window: source.window()?.to_owned(),
            });
        }
        Some(Self::Mailbox {
            account: opened.account.clone(),
            key: opened.key.clone(),
        })
    }

    /// The reading window attachment `id` opens in as a message, the same id on every client: a
    /// second Open finds the window the first one made.
    pub(super) fn message_window(&self, id: u32) -> String {
        match self {
            Self::Mailbox { account, key } => format!("attachment:{account}/{key}#{id}"),
            Self::File { window } => format!("{window}#{id}"),
        }
    }

    /// Opens attachment `id` as a message in the reading window `window`. Blocking (a mailbox
    /// message's attachment may be fetched): call it off the main loop.
    fn open_as_message(
        &self,
        app: &MailcalApp,
        window: String,
        id: u32,
    ) -> Result<(), MessageFileError> {
        match self {
            Self::Mailbox { account, key } => {
                app.open_message_attachment(window, account.clone(), key.clone(), id)
            }
            Self::File {
                window: file_window,
            } => app.open_message_file_attachment(window, file_window.clone(), id),
        }
    }

    /// Writes attachment `id` to `destination`. Blocking: call it off the main loop.
    pub(super) fn save(
        &self,
        app: &MailcalApp,
        id: u32,
        destination: String,
    ) -> Result<(), MailcalError> {
        match self {
            Self::Mailbox { account, key } => {
                app.save_attachment(account.clone(), key.clone(), id, destination)
            }
            Self::File { window } => {
                app.save_message_file_attachment(window.clone(), id, destination)
            }
        }
    }

    /// Writes every attachment into `directory`. Blocking: call it off the main loop.
    pub(super) fn save_all(
        &self,
        app: &MailcalApp,
        directory: String,
    ) -> Result<Vec<String>, MailcalError> {
        match self {
            Self::Mailbox { account, key } => {
                app.save_all_attachments(account.clone(), key.clone(), directory)
            }
            Self::File { window } => {
                app.save_all_message_file_attachments(window.clone(), directory)
            }
        }
    }
}

/// The words for a message file that did not open.
pub(super) fn refusal_text(refusal: MessageFileError) -> &'static str {
    match refusal {
        MessageFileError::TooLarge => l10n::message_file_too_large(),
        MessageFileError::Unreadable => l10n::message_file_unreadable(),
        MessageFileError::NotAMessage => l10n::message_file_not_a_message(),
    }
}

#[cfg(test)]
#[path = "message_file_tests.rs"]
mod tests;
