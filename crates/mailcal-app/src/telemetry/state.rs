//! The persisted consent decision and the install id it licenses.

use engine_api::UtcDateTime;

use super::{AnalyticsConsent, NOTICE_VERSION};
use crate::preferences_file::PreferencesFile;

/// The persisted consent decision and the install id it licenses.
pub(super) struct TelemetryState {
    consent: Option<bool>,
    install_id: Option<String>,
    notice_version: Option<u32>,
    file: PreferencesFile,
}

impl TelemetryState {
    /// Loads the stored decision (unasked, with no install id, when absent or unreadable).
    pub(super) fn new(file: PreferencesFile) -> Self {
        let prefs = file.load();
        Self {
            consent: prefs.analytics_consent,
            install_id: prefs.analytics_install_id,
            notice_version: prefs.analytics_notice_version,
            file,
        }
    }

    /// The consent decision as the host sees it. A stored "yes" against an **older** notice
    /// version reads back as *not asked* and *not enabled*: so widening the payload re-asks
    /// instead of quietly inheriting a consent that was given for less.
    pub(super) fn consent(&self) -> AnalyticsConsent {
        // No store: the demo, the showcase, and most tests. Nothing can be written to the device
        // and nothing can be sent, so there is nothing to consent to *and* nowhere to record an
        // answer: a consent screen here could never be dismissed for good, and would reappear on
        // every launch. Report the question as settled, and settled **off**.
        if !self.file.is_stored() {
            return AnalyticsConsent {
                asked: true,
                enabled: false,
            };
        }
        let current = self.notice_version == Some(NOTICE_VERSION);
        match self.consent {
            Some(true) if current => AnalyticsConsent {
                asked: true,
                enabled: true,
            },
            // Declined stays declined across a notice bump: we asked once and were told no.
            Some(false) => AnalyticsConsent {
                asked: true,
                enabled: false,
            },
            _ => AnalyticsConsent {
                asked: false,
                enabled: false,
            },
        }
    }

    /// The install id events may carry; `Some` **only** while consent is live and current.
    /// Every emit path goes through this, so the gate cannot be bypassed by forgetting a check.
    pub(super) fn install_id(&self) -> Option<String> {
        self.consent()
            .enabled
            .then(|| self.install_id.clone())
            .flatten()
    }

    /// Records the user's decision. Opting in mints a fresh install id; opting out clears it and
    /// returns the id that was in force, so the caller can ask the backend to erase it.
    pub(super) fn set(&mut self, enabled: bool) -> Option<String> {
        let withdrawn = (!enabled).then(|| self.install_id.take()).flatten();
        self.consent = Some(enabled);
        self.notice_version = Some(NOTICE_VERSION);
        // GDPR Art. 7(1): a controller must be able to *demonstrate* that consent was given,
        // which means recording when. Withdrawal erases the moment too; there is no live consent
        // to demonstrate. Held only in the file; there is no in-memory reader.
        let consented_at = if enabled {
            self.install_id = Some(mint_install_id());
            Some(now_rfc3339())
        } else {
            self.install_id = None;
            None
        };
        let (consent, install_id, notice_version) =
            (self.consent, self.install_id.clone(), self.notice_version);
        self.file.edit(move |prefs| {
            prefs.analytics_consent = consent;
            prefs.analytics_install_id.clone_from(&install_id);
            prefs.analytics_notice_version = notice_version;
            prefs.analytics_consented_at.clone_from(&consented_at);
        });
        withdrawn
    }
}

/// A fresh, opaque install id: 16 bytes of CSPRNG output, base64url. Not derived from the
/// device, the accounts, the addresses, or anything else; it identifies nothing but itself, and
/// it exists only because the user said yes. (Same construction as the OAuth CSRF `state`.)
fn mint_install_id() -> String {
    use aws_lc_rs::rand::{SecureRandom, SystemRandom};
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};

    let mut bytes = [0u8; 16];
    SystemRandom::new()
        .fill(&mut bytes)
        .expect("system CSPRNG fills 16 bytes");
    URL_SAFE_NO_PAD.encode(bytes)
}

/// The current instant as RFC3339 (`…Z`), matching how the notification high-water-marks are
/// stored in the same preferences file.
fn now_rfc3339() -> String {
    let now = time::OffsetDateTime::now_utc();
    UtcDateTime::new(
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second(),
    )
    .expect("a civil UTC time from the system clock is always representable")
    .to_string()
}
