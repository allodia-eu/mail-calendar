//! What the crate offers its hosts beside [`App`](crate::App), under one roof whatever module it
//! lives in.

pub use mailcal_account::EventDetail;

pub use crate::{
    accounts::{Account, SharedStoreLookup, SharedStoreOffer, Unanswered, UsesReplaced},
    background_sync::{AccountNewMail, BackgroundNewMail, NewMailPreview},
    calendar_cache::{CalendarPage, MonthPage},
    compose_request::{ComposeOpening, QuoteSource},
    composer_image::{
        MAX_INLINE_IMAGE_BYTES, image_data_url, image_data_url_from_bytes, is_raster_picture,
    },
    connector::MailboxConnector,
    contacts_write::ContactTarget,
    display_settings::DisplaySettings,
    draft_ops::{ComposeOrigin, ComposePrefill, DRAFT_AUTOSAVE_IDLE, importance::*, moved::*},
    grant_refusals::{AccountGrant, GrantRefusals},
    helpers::export_file_name,
    invitations_fallback::ReplyPrompt,
    invitations_rsvp::InvitationResponse,
    list_feed::{FeedUpdate, FolderPane, ListFeedMode, ListName, ListUpdate, Seen},
    mail_ops::result::{ActionOutcome, MailActionError, SendActionError, SendActionOutcome},
    prefetch::default_prefetch_size_limit,
    protocol::{
        AppObserver, BulkAction, CalendarWriteStatus, ComposerBlob, CompositionId,
        ContactWriteStatus, ContactsIntent, DraftStatus, DraftsIntent, EventIntent, FolderIntent,
        Intent, OutboxIntent, SearchScope, SendStatus, StagedAttachment, Surface,
    },
    query::{MessageDetail, MessagePage},
    reader::ReaderId,
    reading::QUICK_WORK,
    recipients::{RecipientMatch, starting_highlight},
    reference::{EventRef, FolderRef, MessageRef, QueuedRef, RowRef, ThreadRef},
    signatures::{SignatureBody, SignatureChange},
    signin_expired::SignInsSeen,
    sync_progress::{RefreshHold, RefreshSurface},
    telemetry::{
        AnalyticsConsent, Batch, Context, DeviceClass, DeviceInfo, DurationBucket, Event, Feature,
        NOTICE_VERSION, PROPERTY_KEYS, Platform, Protocol, SCHEMA, Telemetry, TelemetrySink,
        WireEvent,
    },
    timezone::TimeZoneInit,
    unfiled_copy::UnfiledCopy,
    use_problems::{ServerChange, UseProblem, UseProblems},
    zones::available_time_zones,
};
