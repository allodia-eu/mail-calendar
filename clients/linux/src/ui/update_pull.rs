//! What each surface signal makes the host pull back out of the core.
//!
//! Split from [`super::update`], the input dispatcher, so each file stays under the 500-line
//! limit: that one decides what the host *asks* for, this one what it *reads* when the core says
//! something changed.

use mailcal_bindings::{SendStatus, Surface};

use super::{AppModel, sync_line};
use crate::l10n;

impl AppModel {
    pub(super) fn pull(&mut self, surface: &Surface) {
        let Some(app) = self.app.clone() else {
            return;
        };
        match surface {
            Surface::MailboxList => self.pull_mailbox(&app),
            Surface::Reading => {
                self.reading.snapshot = app.reading_view();
                // The signal says *some* reader's body changed, never which, so every open window
                // reads its own slot back beside the pane (`docs/reading-window.md`).
                self.reload_reading_windows(&app);
                self.reading_generation = self.reading_generation.wrapping_add(1);
            }
            Surface::Sending => {
                self.notice = match app.send_status() {
                    SendStatus::Sending => Some(l10n::send_status_sending().to_owned()),
                    SendStatus::Sent => Some(l10n::send_status_sent().to_owned()),
                    // Not a failure: the message waits in the Outbox and goes out by itself.
                    // The passing form of what the pane's Outbox row says for as long as the
                    // message is waiting.
                    SendStatus::Queued => Some(l10n::send_status_queued().to_owned()),
                    // Not a failure either, and not a wait: it may have been delivered, and
                    // the Outbox row asks whether it was.
                    SendStatus::Unconfirmed => Some(l10n::send_status_unconfirmed().to_owned()),
                    // Refused, and kept: the hint says where the message is now.
                    SendStatus::NotSent => Some(l10n::send_status_not_sent().to_owned()),
                    SendStatus::Failed => Some(l10n::send_status_failed().to_owned()),
                    // Nothing to show, for two different reasons: nothing is in flight, and for
                    // `SentNotFiled` the standing notice already says it: with its answers, which
                    // a transient hint has nowhere to put.
                    SendStatus::Idle | SendStatus::SentNotFiled => None,
                };
            }
            // A message the core withdrew from the Outbox so the user could change it. It
            // exists nowhere else by the time this arrives, so this may not refuse.
            Surface::ComposeRequest => {
                if let Some(opening) = app.compose_request() {
                    self.open_withdrawn_message(&app, opening);
                }
            }
            // All three progress surfaces share one snapshot and one strip. The foreground bar
            // wins while active; below it the caption is either an account being made to wait
            // or a pass nobody started.
            Surface::SyncProgress => {
                let progress = app.sync_progress();
                self.sync_bar = sync_line::sync_bar(&progress);
                self.sync_status = sync_line::sync_status(&progress, &self.snapshot.accounts);
            }
            Surface::Calendar => {
                // What the calendars offer is what Settings' default calendar and meetings list.
                self.calendar_settings_read = self.calendar_settings_read.wrapping_add(1);
                self.calendar.refresh(&app);
                self.calendar_side.pull(&app, &self.calendar);
            }
            Surface::Contacts => self.contacts.refresh(&app),
            Surface::ContactsStatus => self.contacts.refresh_write_status(&app),
            Surface::CalendarStatus => self.calendar.refresh_write_status(&app),
            Surface::Settings => {
                // Dark messages moves the page every open editor writes on.
                super::composer_scheme::follow_dark_messages(
                    app.display_settings().dark_message_background,
                );
                // An account added or removed changes the signature slots listed.
                self.signatures_read = self.signatures_read.wrapping_add(1);
                self.writing_style_read = self.writing_style_read.wrapping_add(1);
                self.ai_endpoint_read = self.ai_endpoint_read.wrapping_add(1);
                self.rules_read = self.rules_read.wrapping_add(1);
                self.automatic_replies_read = self.automatic_replies_read.wrapping_add(1);
                self.follow_ai_offer(&app);
                self.calendar_settings_read = self.calendar_settings_read.wrapping_add(1);
                self.calendar.refresh_settings(&app);
                // The week start moves the mini month's columns.
                self.calendar_side.pull(&app, &self.calendar);
                self.settings.signalled();
                // After the signal's redraw, so a notice it raises is drawn rather than skipped.
                self.account_work_signalled();
                // A link suggestion the core found after the link step was drawn.
                self.refresh_link_step();
                self.server_change_signalled();
            }
            // A change on an account's page started, waited or ended, or a server answered what
            // the page asked: the pages and the list read it again, what the change came to is
            // said, and the questions it shares with other screens follow. Nothing else moves.
            Surface::AccountPage => {
                // A sign-in Settings → Rules or Automatic replies offers moved.
                self.rules_read = self.rules_read.wrapping_add(1);
                self.automatic_replies_read = self.automatic_replies_read.wrapping_add(1);
                self.settings.signalled();
                self.account_work_signalled();
                self.server_change_signalled();
                self.refresh_onboarding_card();
            }
            // A pass over the person's other devices started or ended: only their card moves, on
            // the Accounts list and on the first-run card.
            Surface::OtherDevices => {
                self.settings.signalled();
                self.refresh_onboarding_card();
            }
            // The signature library or an account's signatures moved, or a change to them started
            // or ended.
            Surface::Signatures => self.signatures_read = self.signatures_read.wrapping_add(1),
            // Settings → Writing style, its flows, and the own endpoint's form.
            Surface::WritingStyle => {
                self.writing_style_read = self.writing_style_read.wrapping_add(1);
                // A style learned meanwhile reaches an open composer.
                self.reply_draft_read = self.reply_draft_read.wrapping_add(1);
                self.follow_ai_offer(&app);
            }
            Surface::AiEndpoint => {
                self.ai_endpoint_read = self.ai_endpoint_read.wrapping_add(1);
                self.follow_ai_offer(&app);
            }
            // Settings → Rules or its editor moved, or a change to them started or ended.
            Surface::Rules => self.rules_read = self.rules_read.wrapping_add(1),
            // Settings → Automatic replies moved, or a change to it started or ended; its notice
            // follows `Surface::Notices`.
            Surface::AutomaticReplies => {
                self.automatic_replies_read = self.automatic_replies_read.wrapping_add(1);
            }
            // An open composer's Draft a reply moved.
            Surface::ReplyDraft => self.reply_draft_read = self.reply_draft_read.wrapping_add(1),
            // The Allodia account's card moved: its sign-in or sign-out, or the service refusing
            // the stored sign-in.
            Surface::Allodia => self.allodia_signalled(),
            // A composition's save moved. The signal names none, so every open composer reads
            // its own state back (`docs/drafts.md`).
            Surface::DraftStatus => self.pull_draft_status(),
            // Read on its own: nothing heavier is reloaded for it. What an account's row in
            // Settings says can move on this signal too, and Accounts redraws only when what it
            // drew changed.
            Surface::Notices => {
                self.settings.signalled();
                self.pull_notices();
                // A lookup that replaced the question on screen arrives as a connectivity fact.
                self.server_change_signalled();
            }
        }
    }

    /// Draws Settings again when the writing assistant comes or goes.
    fn follow_ai_offer(&mut self, app: &mailcal_bindings::MailcalApp) {
        self.settings.follow_ai_offer(app.ai_offer());
    }
}
