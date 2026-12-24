//! Conversions for the **settings surface**: the display timezone, message-list grouping, default
//! reply/forward quote style, per-direction swipe actions, and the per-account sync-behaviour rows.
//! Split out of [`crate::convert`] (which keeps the mailbox/calendar/reading snapshot rows) so each
//! file stays under the 500-line limit; both map the product-core's `mailcal_viewmodel` types to
//! the UniFFI-exported twins the generated Swift/Kotlin/C# see.

use mailcal_rules::{
    AccountSyncRow as AppAccountSyncRow, DefaultMailAppOutcome as AppDefaultMailAppOutcome,
    DefaultMailAppSupport as AppDefaultMailAppSupport, QuoteSettings as AppQuoteSettings,
    QuoteStyleKind as AppQuoteStyleKind, SendAccountSetting as AppSendAccountSetting,
    SwipeActionKind as AppSwipeActionKind, SwipeDirection as AppSwipeDirection,
    SwipeSettings as AppSwipeSettings, SyncFolderRow as AppSyncFolderRow,
    SyncSettingsSnapshot as AppSyncSettings, SyncStrategyKind as AppSyncStrategyKind,
    TimeZoneSnapshot as AppTimeZoneSnapshot,
};
use mailcal_viewmodel::ViewMode as AppViewMode;

use crate::{
    AccountSyncRow, DefaultMailAppOutcome, DefaultMailAppSupport, FolderRole, PushScope,
    QuoteSettings, QuoteStyleKind, SendAccountOption, SendAccountSetting, SwipeActionKind,
    SwipeDirection, SwipeSettings, SyncFolderRow, SyncSettingsSnapshot, SyncStrategyKind,
    TimeZoneSnapshot, ViewMode,
};

impl From<AppTimeZoneSnapshot> for TimeZoneSnapshot {
    fn from(snapshot: AppTimeZoneSnapshot) -> Self {
        Self {
            active: snapshot.active,
        }
    }
}

impl From<AppSyncStrategyKind> for SyncStrategyKind {
    fn from(kind: AppSyncStrategyKind) -> Self {
        match kind {
            AppSyncStrategyKind::Push => Self::Push,
            AppSyncStrategyKind::Poll => Self::Poll,
        }
    }
}

impl From<SyncStrategyKind> for AppSyncStrategyKind {
    fn from(kind: SyncStrategyKind) -> Self {
        match kind {
            SyncStrategyKind::Push => Self::Push,
            SyncStrategyKind::Poll => Self::Poll,
        }
    }
}

impl From<AppQuoteStyleKind> for QuoteStyleKind {
    fn from(kind: AppQuoteStyleKind) -> Self {
        match kind {
            AppQuoteStyleKind::Indented => Self::Indented,
            AppQuoteStyleKind::LineAndHeader => Self::LineAndHeader,
        }
    }
}

impl From<QuoteStyleKind> for AppQuoteStyleKind {
    fn from(kind: QuoteStyleKind) -> Self {
        match kind {
            QuoteStyleKind::Indented => Self::Indented,
            QuoteStyleKind::LineAndHeader => Self::LineAndHeader,
        }
    }
}

impl From<AppQuoteSettings> for QuoteSettings {
    fn from(settings: AppQuoteSettings) -> Self {
        Self {
            style: settings.style.into(),
            per_message: settings.per_message,
        }
    }
}

impl From<AppSendAccountSetting> for SendAccountSetting {
    fn from(setting: AppSendAccountSetting) -> Self {
        match setting {
            AppSendAccountSetting::NoAccount => Self::NoAccount,
            AppSendAccountSetting::Only { email } => Self::Only { email },
            AppSendAccountSetting::Choose { accounts, selected } => Self::Choose {
                accounts: accounts
                    .into_iter()
                    .map(|option| SendAccountOption {
                        id: option.id,
                        email: option.email,
                    })
                    .collect(),
                selected,
            },
        }
    }
}

impl From<AppSwipeActionKind> for SwipeActionKind {
    fn from(kind: AppSwipeActionKind) -> Self {
        match kind {
            AppSwipeActionKind::Delete => Self::Delete,
            AppSwipeActionKind::Archive => Self::Archive,
            AppSwipeActionKind::Star => Self::Star,
        }
    }
}

impl From<SwipeActionKind> for AppSwipeActionKind {
    fn from(kind: SwipeActionKind) -> Self {
        match kind {
            SwipeActionKind::Delete => Self::Delete,
            SwipeActionKind::Archive => Self::Archive,
            SwipeActionKind::Star => Self::Star,
        }
    }
}

impl From<SwipeDirection> for AppSwipeDirection {
    fn from(direction: SwipeDirection) -> Self {
        match direction {
            SwipeDirection::Left => Self::Left,
            SwipeDirection::Right => Self::Right,
        }
    }
}

impl From<AppSwipeSettings> for SwipeSettings {
    fn from(settings: AppSwipeSettings) -> Self {
        Self {
            left: settings.left.into(),
            right: settings.right.into(),
        }
    }
}

impl From<mailcal_rules::PushScope> for PushScope {
    fn from(scope: mailcal_rules::PushScope) -> Self {
        use mailcal_rules::PushScope as App;
        match scope {
            App::None => Self::None,
            App::PerFolder { limit } => Self::PerFolder { limit },
            App::Account => Self::Account,
        }
    }
}

impl From<AppSyncFolderRow> for SyncFolderRow {
    fn from(row: AppSyncFolderRow) -> Self {
        Self {
            key: row.key,
            name: row.name,
            role: row.role.map(FolderRole::from),
            subscribed: row.subscribed,
        }
    }
}

impl From<AppAccountSyncRow> for AccountSyncRow {
    fn from(row: AppAccountSyncRow) -> Self {
        Self {
            account_id: row.account_id,
            email: row.email,
            sender_name: row.sender_name,
            sender_name_editable: row.sender_name_editable,
            push_scope: row.push_scope.into(),
            strategy: row.strategy.into(),
            poll_interval_mins: row.poll_interval_mins,
            sync_depth_months: row.sync_depth_months,
            message_size_limit_mb: row.message_size_limit_mb,
            at_push_limit: row.at_push_limit,
            folders: row.folders.into_iter().map(SyncFolderRow::from).collect(),
        }
    }
}

impl From<AppSyncSettings> for SyncSettingsSnapshot {
    fn from(snapshot: AppSyncSettings) -> Self {
        Self {
            accounts: snapshot
                .accounts
                .into_iter()
                .map(AccountSyncRow::from)
                .collect(),
            poll_intervals: snapshot.poll_intervals,
            sync_depths: snapshot.sync_depths,
            message_size_limits_mb: snapshot.message_size_limits_mb,
        }
    }
}

impl From<AppViewMode> for ViewMode {
    fn from(mode: AppViewMode) -> Self {
        match mode {
            AppViewMode::Flat => Self::Flat,
            AppViewMode::Threaded => Self::Threaded,
        }
    }
}

impl From<ViewMode> for AppViewMode {
    fn from(mode: ViewMode) -> Self {
        match mode {
            ViewMode::Flat => Self::Flat,
            ViewMode::Threaded => Self::Threaded,
        }
    }
}

impl From<DefaultMailAppSupport> for AppDefaultMailAppSupport {
    fn from(support: DefaultMailAppSupport) -> Self {
        match support {
            DefaultMailAppSupport::SetDirectly => Self::SetDirectly,
            DefaultMailAppSupport::OpenSettings => Self::OpenSettings,
            DefaultMailAppSupport::Unsupported => Self::Unsupported,
        }
    }
}

impl From<DefaultMailAppOutcome> for AppDefaultMailAppOutcome {
    fn from(outcome: DefaultMailAppOutcome) -> Self {
        match outcome {
            DefaultMailAppOutcome::Accepted => Self::Accepted,
            DefaultMailAppOutcome::Declined => Self::Declined,
        }
    }
}
