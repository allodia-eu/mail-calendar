//! FFI for a message file opened from outside the app, such as a saved `.eml`, shown read-only
//! in a reading window (`docs/os-integration.md`): opening it, and saving its attachments. A
//! message attached to another opens into the same kind of window.
//!
//! Direct calls rather than intents, as [`MailcalApp::save_attachment`] is: they move, mark and
//! sync nothing, and need no account. The host passes a path; the core reads the file and
//! writes the attachments, so no message byte crosses the FFI.

use std::{path::Path, sync::Arc};

use mailcal_app::message_file::MessageFileRefusal;

use crate::{MailcalApp, MailcalError, composer::message_ref};

/// Why a message file did not open. A client words each; none carries the path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Error, thiserror::Error)]
pub enum MessageFileError {
    /// The file is larger than any message a provider accepts.
    #[error("the message file is too large")]
    TooLarge,
    /// The file could not be read: gone, not a file, or not readable.
    #[error("the message file could not be read")]
    Unreadable,
    /// The bytes are not a message, whatever the file is called.
    #[error("the file is not a message")]
    NotAMessage,
}

impl From<MessageFileRefusal> for MessageFileError {
    fn from(refusal: MessageFileRefusal) -> Self {
        match refusal {
            MessageFileRefusal::TooLarge => Self::TooLarge,
            MessageFileRefusal::Unreadable => Self::Unreadable,
            MessageFileRefusal::NotAMessage => Self::NotAMessage,
        }
    }
}

#[uniffi::export]
impl MailcalApp {
    /// Opens the message file at `path` in the reading window `window`, a host-minted id as for
    /// any reading window; the body is then [`MailcalApp::reading_window_view`]`(window)`, its
    /// `from_file` is set and its `key` is `window`. Close it with
    /// [`MailcalApp::close_reading_window`], which frees the file's bytes too.
    ///
    /// ⚠️ Reads the whole file, so call it **off** the main thread. A sandboxed host holds its
    /// access to `path` for the length of the call.
    ///
    /// # Errors
    ///
    /// A [`MessageFileError`]; nothing is published then.
    pub fn open_message_file(&self, window: String, path: String) -> Result<(), MessageFileError> {
        self.app
            .open_message_file(window, Path::new(&path))
            .map_err(Into::into)
    }

    /// Opens attachment `attachment_id` of the mailbox message `account`/`key` as a message in
    /// the reading window `window`, as [`MailcalApp::open_message_file`] opens a file. Offer it
    /// for a row whose `opens_as_message` is set.
    ///
    /// ⚠️ Fetches the attachment when its source is not cached, so call it **off** the main
    /// thread.
    ///
    /// # Errors
    ///
    /// A [`MessageFileError`]; `Unreadable` when the attachment cannot be fetched. Nothing is
    /// published then.
    pub fn open_message_attachment(
        &self,
        window: String,
        account: String,
        key: String,
        attachment_id: u32,
    ) -> Result<(), MessageFileError> {
        let message = message_ref(&account, key).map_err(|_| MessageFileError::Unreadable)?;
        let app = Arc::clone(&self.app);
        self.runtime
            .block_on(|| async move {
                app.open_message_attachment(window, message, attachment_id)
                    .await
            })
            .map_err(Into::into)
    }

    /// Opens attachment `attachment_id` of the message file `file_window` shows as a message in
    /// the reading window `window`: a message within a message.
    ///
    /// # Errors
    ///
    /// A [`MessageFileError`]; `Unreadable` when `file_window` shows no file. Nothing is
    /// published then.
    pub fn open_message_file_attachment(
        &self,
        window: String,
        file_window: String,
        attachment_id: u32,
    ) -> Result<(), MessageFileError> {
        self.app
            .open_message_file_attachment(window, &file_window, attachment_id)
            .map_err(Into::into)
    }

    /// Saves one attachment of the message file `window` shows to `destination_path`;
    /// `attachment_id` comes from that window's snapshot.
    ///
    /// # Errors
    ///
    /// [`MailcalError::Engine`] when the window shows no file, the attachment is not one of its
    /// own, or the file cannot be written.
    pub fn save_message_file_attachment(
        &self,
        window: String,
        attachment_id: u32,
        destination_path: String,
    ) -> Result<(), MailcalError> {
        self.app
            .save_message_file_attachment(&window, attachment_id, &destination_path)
            .map_err(MailcalError::Engine)
    }

    /// Writes every attachment of the message file `window` shows into `directory_path`, named
    /// as [`MailcalApp::save_all_attachments`] names a mailbox message's, and returns the paths
    /// written.
    ///
    /// # Errors
    ///
    /// [`MailcalError::Engine`] when the window shows no file or a file cannot be written.
    pub fn save_all_message_file_attachments(
        &self,
        window: String,
        directory_path: String,
    ) -> Result<Vec<String>, MailcalError> {
        self.app
            .save_all_message_file_attachments(&window, &directory_path)
            .map_err(MailcalError::Engine)
    }
}
