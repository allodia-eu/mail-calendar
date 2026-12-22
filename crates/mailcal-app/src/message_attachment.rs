//! A message attached to another, such as a forwarded message or a `.eml` someone sent, opened
//! read-only in a reading window of its own as a message file is (`docs/reading-window.md`).
//!
//! The attachment's bytes go through the same check as a file's
//! ([`crate::message_file::read_bytes`]) and the window keeps them, so its own attachments open
//! and save as a file's do, a message within a message included.

use engine_api::{AttachmentPartId, Provider, extract_attachment};

use crate::{
    App,
    message_file::{MAX_MESSAGE_FILE_BYTES, MessageFileRefusal, read_bytes},
    reference::MessageRef,
};

#[cfg(test)]
#[path = "tests_message_attachment.rs"]
mod tests;

impl<P: Provider> App<P> {
    /// Opens attachment `attachment_id` of the mailbox message `message` as a message in the
    /// reading window `window`, and signals [`crate::Surface::Reading`]. Fetches the attachment
    /// when its source is not cached; marks and moves nothing.
    ///
    /// # Errors
    ///
    /// A [`MessageFileRefusal`]: [`MessageFileRefusal::Unreadable`] when the attachment cannot be
    /// fetched. Nothing is published then.
    pub async fn open_message_attachment(
        &self,
        window: String,
        message: MessageRef,
        attachment_id: u32,
    ) -> Result<(), MessageFileRefusal> {
        let content = self
            .attachment_content(&message, attachment_id)
            .await
            .map_err(|_| {
                log::info!("reading: message attachment refused: Unreadable");
                MessageFileRefusal::Unreadable
            })?;
        let (raw, message) = read_bytes(content.into_bytes(), MAX_MESSAGE_FILE_BYTES)?;
        self.show_message_file(window, raw, &message);
        log::info!("reading: opened a message attachment");
        Ok(())
    }

    /// Opens attachment `attachment_id` of the message file `file_window` shows as a message in
    /// the reading window `window`: a message within a message.
    ///
    /// # Errors
    ///
    /// A [`MessageFileRefusal`]: [`MessageFileRefusal::Unreadable`] when `file_window` shows no
    /// file or has no such attachment. Nothing is published then.
    pub fn open_message_file_attachment(
        &self,
        window: String,
        file_window: &str,
        attachment_id: u32,
    ) -> Result<(), MessageFileRefusal> {
        let content = self
            .reading
            .file(file_window)
            .and_then(|raw| extract_attachment(&raw, AttachmentPartId::new(attachment_id)))
            .ok_or_else(|| {
                log::info!("reading: message attachment refused: Unreadable");
                MessageFileRefusal::Unreadable
            })?;
        let (raw, message) = read_bytes(content.into_bytes(), MAX_MESSAGE_FILE_BYTES)?;
        self.show_message_file(window, raw, &message);
        log::info!("reading: opened a message attachment");
        Ok(())
    }
}
