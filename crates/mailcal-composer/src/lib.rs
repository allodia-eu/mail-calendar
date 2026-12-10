//! Shared rich-message composer contract for Allodia Mail & Calendar.
//!
//! The platform editors own selection, IME behaviour, undo, and table interaction.
//! This crate owns the durable shape that leaves the editor: a validated document,
//! deterministic outgoing HTML, deterministic `text/plain`, and a manifest that
//! tells MIME assembly which blobs are inline CID resources and which are regular
//! attachments.

mod clipboard;
mod color;
mod file_meta;
mod font;
mod host_request;
mod link;
mod list;
mod mailto;
mod page;
mod paragraph;
mod participant;
mod quote;
mod render;
mod render_inline;
mod share;
mod signature;
mod types;
mod validate;

pub use clipboard::clipboard_html;
pub use color::TextColor;
pub use file_meta::{safe_file_name, safe_media_type};
pub use font::{FontFamily, FontSize};
pub use host_request::{
    BackgroundChoice, CaretSpan, HistorySteps, HostAnswer, HostRequest, HostRequestKind, LeadText,
    LinkAnswer, LinkRequest, MAX_COLOURS_REQUEST_LEN, MessageScroll, ReplyDraftReport,
    answer_script, link_address, parse_host_request,
};
pub use link::LinkUrl;
pub use list::{List, ListItem, ListKind};
pub use mailto::{MailtoPrefill, parse_mailto};
pub use page::{
    ColourPiece, ColoursRequest, ComposerPage, PageScheme, composer_page, page_colours,
    page_preload_script, page_script,
};
pub use paragraph::{Align, Heading, Paragraph, Rule};
pub use participant::{ParticipantAction, participant_actions, participant_new_message};
pub use quote::{Quote, QuoteAttribution, QuoteHeader, QuoteStyle};
pub use render::render;
pub use share::{
    MAX_SHARED_ITEMS, RejectedItem, ShareAttachment, SharePrefill, ShareRejection, ShareRequest,
    SharedItem, prefill_from_share,
};
pub use signature::Signature;
pub use types::{
    AttachmentDisposition, AttachmentId, Block, ComposerDocument, ComposerOutput, ContentId,
    DraftAttachment, DraftBlobHandle, InlineContent, InlineImage, OutputAttachment, Table,
    TableCell, TableRow, TextRun,
};
pub use validate::{ComposerError, ComposerResult};

#[cfg(test)]
mod tests;
