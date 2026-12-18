//! A message file opened from outside the app, such as a saved `.eml`, shown read-only in a
//! reading window (`docs/os-integration.md`, `docs/reading-window.md`).
//!
//! No account, folder or server is behind it: the core reads the file, keeps its bytes for the
//! window, and projects it through the same header, sanitiser and attachment rows as a message in
//! a mailbox. Nothing here writes to a mailbox, marks anything or asks a provider anything.
//!
//! **The file's name is not the check.** A host hands over whatever the person opened; the engine
//! decides from the bytes whether they are a message (`engine_api::read_message`).

use std::{fs::File, io::Read, path::Path};

use engine_api::{
    AttachmentPartId, Provider, RawMime, StandaloneMessage, extract_attachment, read_message,
};
use mailcal_viewmodel::{ReadingOrigin, ReadingSnapshot, reading_date};

use crate::{
    App,
    reading::header::{attachment_row, sanitized_html},
};

#[cfg(test)]
#[path = "tests_message_file.rs"]
mod tests;

/// The largest message file that opens.
///
/// Above what any provider accepts for one message, so every message a person could have been
/// sent opens, while a file that is something else entirely is refused before it is read into
/// memory.
pub const MAX_MESSAGE_FILE_BYTES: u64 = 50 * 1024 * 1024;

/// Why a message file did not open. A client words each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageFileRefusal {
    /// Larger than [`MAX_MESSAGE_FILE_BYTES`].
    TooLarge,
    /// The file could not be read: gone, not a file, or not readable.
    Unreadable,
    /// The bytes are not a message, whatever the file is called.
    NotAMessage,
}

/// Reads the message file at `path`: its bytes and the message they hold.
///
/// # Errors
///
/// A [`MessageFileRefusal`] saying why the file does not open.
pub fn read_message_file(path: &Path) -> Result<(RawMime, StandaloneMessage), MessageFileRefusal> {
    read_capped(path, MAX_MESSAGE_FILE_BYTES)
}

/// [`read_message_file`] under `cap`. Only the refusal kind and the size are logged: a path can
/// hold a person's name (`docs/logging.md`).
fn read_capped(path: &Path, cap: u64) -> Result<(RawMime, StandaloneMessage), MessageFileRefusal> {
    let refuse = |refusal: MessageFileRefusal| {
        log::info!("reading: message file refused: {refusal:?}");
        refusal
    };
    // Asked of the metadata first, so an oversized file is refused without being read.
    let metadata = std::fs::metadata(path).map_err(|_| refuse(MessageFileRefusal::Unreadable))?;
    if !metadata.is_file() {
        return Err(refuse(MessageFileRefusal::Unreadable));
    }
    if metadata.len() > cap {
        log::info!("reading: message file of {} bytes refused", metadata.len());
        return Err(refuse(MessageFileRefusal::TooLarge));
    }
    let mut bytes = Vec::new();
    // Read to one byte past the cap and asked again: a file can grow between the two.
    File::open(path)
        .and_then(|file| file.take(cap + 1).read_to_end(&mut bytes))
        .map_err(|_| refuse(MessageFileRefusal::Unreadable))?;
    read_bytes(bytes, cap)
}

/// The message `bytes` hold, under `cap`: the one check a file and an attachment both pass.
pub(crate) fn read_bytes(
    bytes: Vec<u8>,
    cap: u64,
) -> Result<(RawMime, StandaloneMessage), MessageFileRefusal> {
    let refuse = |refusal: MessageFileRefusal| {
        log::info!("reading: message file refused: {refusal:?}");
        refusal
    };
    if bytes.len() as u64 > cap {
        return Err(refuse(MessageFileRefusal::TooLarge));
    }
    let raw = RawMime::new(bytes);
    let message = read_message(&raw).ok_or_else(|| refuse(MessageFileRefusal::NotAMessage))?;
    Ok((raw, message))
}

/// Whether an attachment is offered as a message, opened in a reading window of its own: one sent
/// as `message/rfc822`, or a file named `.eml` whatever type it was sent as. An offer, not the
/// check: [`read_bytes`] still decides from the bytes when it opens.
pub(crate) fn opens_as_message(media_type: &str, file_name: &str) -> bool {
    media_type.eq_ignore_ascii_case("message/rfc822")
        || Path::new(file_name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("eml"))
}

impl<P: Provider> App<P> {
    /// Opens the message file at `path` in the reading window `window`, and signals
    /// [`crate::Surface::Reading`]. The host mints `window` as it does for any reading window;
    /// the snapshot's key is that id.
    ///
    /// Not an [`crate::Intent`]: it moves, marks and syncs nothing, and works with no account at
    /// all. Reads the whole file, so a host calls it off whatever thread draws its windows.
    ///
    /// # Errors
    ///
    /// A [`MessageFileRefusal`]; nothing is published then.
    pub fn open_message_file(&self, window: String, path: &Path) -> Result<(), MessageFileRefusal> {
        self.open_message_file_capped(window, path, MAX_MESSAGE_FILE_BYTES)
    }

    fn open_message_file_capped(
        &self,
        window: String,
        path: &Path,
        cap: u64,
    ) -> Result<(), MessageFileRefusal> {
        let (raw, message) = read_capped(path, cap)?;
        self.show_message_file(window, raw, &message);
        log::info!("reading: opened a message file");
        Ok(())
    }

    /// Publishes the message `raw` holds in the reading window `window`, which keeps the bytes.
    pub(crate) fn show_message_file(
        &self,
        window: String,
        raw: RawMime,
        message: &StandaloneMessage,
    ) {
        let snapshot = self.file_reading(&window, message);
        self.reading.open_file(window, raw, snapshot);
    }

    /// The snapshot of a message from a file: a mailbox message's header, body and attachment
    /// rows, with no invitation card and the file's own date.
    fn file_reading(&self, window: &str, message: &StandaloneMessage) -> ReadingSnapshot {
        let (html, has_remote_images) = match message.body.html() {
            Some(raw) => {
                let (sanitized, has_remote_images, has_cid_references) = sanitized_html(raw);
                let html = if has_cid_references {
                    engine_html::inline_cid_images(&sanitized, &message.inline_parts)
                } else {
                    sanitized
                };
                (Some(html), has_remote_images)
            }
            None => (None, false),
        };
        ReadingSnapshot {
            key: window.to_owned(),
            origin: ReadingOrigin::File,
            date: reading_date(message.sent_at),
            html,
            plain: message.body.plain().map(str::to_owned),
            has_remote_images,
            attachments: message.attachments.iter().map(attachment_row).collect(),
            ..self.reading_header(&message.envelope)
        }
    }

    /// Saves one attachment of the message file `window` shows to `destination_path`, decoded
    /// from the bytes the window holds. The bytes do not cross the FFI.
    ///
    /// # Errors
    ///
    /// A plain error string when the window shows no file, the attachment id names none of its
    /// attachments, or the file cannot be written.
    pub fn save_message_file_attachment(
        &self,
        window: &str,
        attachment_id: u32,
        destination_path: &str,
    ) -> Result<(), String> {
        let raw = self
            .reading
            .file(window)
            .ok_or_else(|| "message file is not open".to_owned())?;
        let content = extract_attachment(&raw, AttachmentPartId::new(attachment_id))
            .ok_or_else(|| "attachment is not available".to_owned())?;
        std::fs::write(destination_path, content.bytes()).map_err(|err| err.to_string())
    }

    /// Writes every attachment of the message file `window` shows into `directory`, named and
    /// numbered as a mailbox message's are (`crate::save_all`), and returns the paths written.
    ///
    /// # Errors
    ///
    /// A plain error string when the window shows no file or a file cannot be written.
    pub fn save_all_message_file_attachments(
        &self,
        window: &str,
        directory: &str,
    ) -> Result<Vec<String>, String> {
        let raw = self
            .reading
            .file(window)
            .ok_or_else(|| "message file is not open".to_owned())?;
        let files = read_message(&raw)
            .map_or_default(|message| message.attachments)
            .iter()
            .filter_map(|attachment| {
                let content = extract_attachment(&raw, attachment.id())?;
                Some((
                    mailcal_composer::safe_file_name(attachment.file_name(), ""),
                    content,
                ))
            })
            .collect::<Vec<_>>();
        crate::save_all::write_all(directory, &files)
    }
}
