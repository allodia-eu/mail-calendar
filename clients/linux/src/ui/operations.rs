//! Attachment and submission operations that cross the GTK/core boundary.

use std::{
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use gtk::gio;
use mailcal_bindings::{MailcalApp, Recipients};

use super::{
    AppInput, AppModel,
    composer_model::ComposerSubmission,
    composer_notice::ComposerNotice,
    reader::{ComposerHost, ReadingSource},
    web_security::safe_extension,
};
use crate::l10n;

impl AppModel {
    /// Says how saving, exporting, printing or opening a file ended.
    pub(super) fn file_outcome(&mut self, outcome: &AppInput) {
        let words = match outcome {
            AppInput::AttachmentsSaved(true) => l10n::attachments_saved(),
            AppInput::AttachmentsSaved(false) => l10n::attachments_save_failed(),
            AppInput::AttachmentSaved(true) => l10n::attachment_saved(),
            AppInput::AttachmentSaved(false) => l10n::attachment_save_failed(),
            AppInput::MessageExported(true) => l10n::message_saved(),
            AppInput::MessageExported(false) => l10n::message_save_failed(),
            AppInput::PrintFailed => l10n::message_print_failed(),
            AppInput::AttachmentOpenFailed => l10n::attachment_open_failed(),
            _ => return,
        };
        self.notice = Some(words.to_owned());
    }

    /// Sends the draft, and clears the composer that was writing it: the pane's, or the window's,
    /// which goes with the draft it was for (`docs/reading-window.md`).
    pub(super) fn submit_composer(&mut self, submission: &ComposerSubmission) {
        let Some(app) = &self.app else {
            return;
        };
        let host = submission.request.host;
        if submit(app, submission).is_err() {
            self.show_composer_error(host, ComposerNotice::Prepare);
            return;
        }
        // The composition is NOT forgotten here. From the submit on, the send owns it and
        // finishes with it when the message settles, taking the stored draft away or leaving
        // it; a `Close` from this host would be a second task racing that one, and landing
        // first would leave the draft in Drafts for ever (`docs/drafts.md`).
        match host {
            ComposerHost::Pane => {
                self.composer = None;
                self.composer_error = None;
            }
            ComposerHost::Window(id) => self.forget_composer_window(id),
        }
    }

    pub(super) fn save_attachment(
        &self,
        source: &ReadingSource,
        id: u32,
        destination: PathBuf,
        sender: relm4::Sender<AppInput>,
    ) {
        let (Some(app), Some(origin)) = (&self.app, self.attachment_origin(source)) else {
            return;
        };
        let app = Arc::clone(app);
        std::thread::spawn(move || {
            let destination_existed = destination.exists();
            let saved = origin
                .save(&app, id, destination.to_string_lossy().into_owned())
                .is_ok();
            if !saved && !destination_existed {
                let _ = std::fs::remove_file(destination);
            }
            sender.emit(AppInput::AttachmentSaved(saved));
        });
    }

    /// Writes every attachment of the reader's message into `directory`
    /// (`../../../docs/reading-actions.md`). The core numbers a name the folder already holds
    /// and removes what it wrote when a write fails, so nothing is cleaned up here.
    pub(super) fn save_all_attachments(
        &self,
        source: &ReadingSource,
        directory: PathBuf,
        done: futures::channel::oneshot::Sender<()>,
        sender: relm4::Sender<AppInput>,
    ) {
        let (Some(app), Some(origin)) = (&self.app, self.attachment_origin(source)) else {
            return;
        };
        let app = Arc::clone(app);
        std::thread::spawn(move || {
            let saved = origin
                .save_all(&app, directory.to_string_lossy().into_owned())
                .is_ok();
            let _ = done.send(());
            sender.emit(AppInput::AttachmentsSaved(saved));
        });
    }

    /// Writes the open message out as a `.eml` at `destination`
    /// (`../../../docs/reading-actions.md`).
    ///
    /// Off the UI thread like every other export here: the source may not be cached, and
    /// fetching it would otherwise freeze the window.
    pub(super) fn export_message(
        &self,
        source: &ReadingSource,
        destination: PathBuf,
        sender: relm4::Sender<AppInput>,
    ) {
        let (Some(app), Some(opened)) = (&self.app, self.reader_message(source)) else {
            return;
        };
        let app = Arc::clone(app);
        let account = opened.account.clone();
        let key = opened.key.clone();
        std::thread::spawn(move || {
            let destination_existed = destination.exists();
            let saved = app
                .save_message_source(account, key, destination.to_string_lossy().into_owned())
                .is_ok();
            // A failed write can still have created the file; leaving a truncated `.eml` behind
            // would read as a message that exported, so only a file we made is removed.
            if !saved && !destination_existed {
                let _ = std::fs::remove_file(destination);
            }
            sender.emit(AppInput::MessageExported(saved));
        });
    }

    pub(super) fn open_attachment(
        &self,
        source: &ReadingSource,
        id: u32,
        file_name: &str,
        sender: relm4::Sender<AppInput>,
    ) {
        let (Some(app), Some(origin)) = (&self.app, self.attachment_origin(source)) else {
            return;
        };
        let app = Arc::clone(app);
        let extension = safe_extension(file_name);
        std::thread::spawn(move || {
            let directory = opened_attachment_dir();
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos());
            let path = directory.join(format!("attachment-{nonce}{extension}"));
            let result = std::fs::create_dir_all(&directory)
                .map_err(|_| ())
                .and_then(|()| {
                    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700))
                        .map_err(|_| ())
                })
                .and_then(|()| {
                    origin
                        .save(&app, id, path.to_string_lossy().into_owned())
                        .map_err(|_| ())
                })
                .and_then(|()| {
                    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
                        .map_err(|_| ())
                });
            if result.is_err() {
                let _ = std::fs::remove_file(&path);
            }
            sender.emit(AppInput::AttachmentDecoded(result.map(|()| path)));
        });
    }

    /// Hands a decoded attachment to whatever the desktop opens that type with.
    ///
    /// **`GtkFileLauncher`, not a `file://` URI through `AppInfo`.** A sandboxed build has no
    /// host application database to resolve the type against, and the path is one inside its own
    /// filesystem view; so the hand-off has to go through the OpenURI portal, which takes a file
    /// descriptor rather than a path. `GtkFileLauncher` is that, and it is asynchronous, so a
    /// portal that is slow to answer cannot freeze the window the attachment was opened from.
    ///
    /// The failure therefore arrives as its own input rather than a return value.
    ///
    /// **The app chooser appearing for the first few attachments is the portal's, not ours.**
    /// `always-ask` is left at its default of false, so we ask for the default handler: but
    /// xdg-desktop-portal shows the chooser to a *sandboxed* caller until the same app has been
    /// picked three times, then uses it silently (`flatpak permissions desktop-used-apps` records
    /// `<app>,<count>,<threshold>`). It is consent design, not a setting to defeat.
    pub(super) fn launch_attachment(
        &mut self,
        result: Result<PathBuf, ()>,
        sender: relm4::Sender<AppInput>,
    ) {
        let Ok(path) = result else {
            self.notice = Some(l10n::attachment_open_failed().to_owned());
            return;
        };
        let file = gio::File::for_path(path);
        gtk::FileLauncher::new(Some(&file)).launch(
            None::<&gtk::Window>,
            gio::Cancellable::NONE,
            move |outcome| {
                if let Err(error) = outcome {
                    // The message is the portal's; it names no file and no address.
                    log::warn!("an attachment could not be opened: {error}");
                    sender.emit(AppInput::AttachmentOpenFailed);
                }
            },
        );
    }
}

/// Where a decoded attachment is written before the desktop is asked to open it.
///
/// **The app's own cache directory, never `std::env::temp_dir()`.** Inside a Flatpak `/tmp` is the
/// sandbox's private tmpfs: the host cannot see it, and neither can the application the portal
/// launches: so the hand-off fails with nothing more than "The application launch failed", which
/// reads as the attachment being broken rather than as being in the wrong place. The cache
/// directory is a real host path (`~/.var/app/<app-id>/cache` in a Flatpak), so a descriptor taken
/// from it is one the portal can pass on.
///
/// Keyed by process id, like the temporary directory it replaces, so two running copies never
/// collide; the directory is 0700 and the file 0600, because a decoded attachment is the user's
/// mail sitting on disk.
fn opened_attachment_dir() -> PathBuf {
    gtk::glib::user_cache_dir()
        .join("mailcal")
        .join(format!("opened-{}", std::process::id()))
}

fn submit(
    app: &MailcalApp,
    submission: &ComposerSubmission,
) -> Result<(), mailcal_bindings::MailcalError> {
    let recipients = Recipients {
        to: submission.to.clone(),
        cc: submission.cc.clone(),
        bcc: submission.bcc.clone(),
    };
    // The composition the composer opened on: the conversation a reply or forward belongs to
    // was joined to it then, its files are the ones the core holds for it, and an accepted send
    // takes its stored draft out of Drafts (`docs/drafts.md`).
    app.submit_composition(
        submission.request.composition.clone(),
        recipients,
        submission.subject.clone(),
        submission.document_json.clone(),
        submission.from.clone(),
    )
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use mailcal_bindings::{ComposeOrigin, QuoteStyleKind, SendStatus, SnapshotRow};

    use super::opened_attachment_dir;

    /// A decoded attachment has to live where the portal can hand it on.
    ///
    /// `/tmp` inside a Flatpak is the sandbox's own tmpfs: invisible to the host and to whatever
    /// application the portal launches, which answers "The application launch failed" and looks to
    /// the user like a broken attachment. The cache directory is a real host path.
    #[test]
    #[expect(
        clippy::disallowed_methods,
        reason = "the assertion is that the path is outside the OS temporary directory"
    )]
    fn a_decoded_attachment_never_lands_in_the_sandboxs_private_tmp() {
        let directory = opened_attachment_dir();

        assert!(
            directory.starts_with(gtk::glib::user_cache_dir()),
            "an opened attachment belongs under the app's cache directory: {directory:?}"
        );
        assert!(
            !directory.starts_with(std::env::temp_dir()),
            "and never under /tmp, which a sandbox does not share: {directory:?}"
        );
    }

    use super::{ComposerSubmission, submit};
    use crate::{
        boot,
        observer::SurfaceObserver,
        ui::{
            composer_model::{ComposeContext, new_composition},
            reader::ComposerHost,
        },
    };

    const DOCUMENT: &str = r#"{
        "blocks": [{
            "Paragraph": {
                "content": [{
                    "Text": {
                        "text": "Linux harness reply",
                        "bold": false,
                        "italic": false,
                        "underline": false
                    }
                }]
            }
        }],
        "attachments": []
    }"#;

    #[test]
    #[ignore = "requires MAILCAL_DEV_ACCOUNT=stalwart and the local harness"]
    fn linux_reply_reaches_stalwart_through_the_shared_submission_path() {
        assert_eq!(
            std::env::var("MAILCAL_DEV_ACCOUNT").as_deref(),
            Ok("stalwart"),
            "run with MAILCAL_DEV_ACCOUNT=stalwart and scripts/dev/harness.sh up",
        );
        let (sender, _receiver) = relm4::channel();
        let app = boot::app(Box::new(SurfaceObserver::new(sender)))
            .expect("boot harness account")
            .app;
        let staging = tempfile::tempdir().expect("a staging directory");
        let deadline = Instant::now() + Duration::from_secs(20);
        let (account, key) = loop {
            let snapshot = app.mailbox_list();
            if let Some(row) = snapshot.rows.first() {
                break match row {
                    SnapshotRow::Flat { row } => (row.account.clone(), row.key.clone()),
                    SnapshotRow::Thread { row } => (row.account.clone(), row.latest_key.clone()),
                };
            }
            assert!(
                Instant::now() < deadline,
                "harness mailbox did not materialize"
            );
            std::thread::sleep(Duration::from_millis(100));
        };
        let opening = app
            .open_composer(
                new_composition(),
                ComposeOrigin::Reply {
                    account: account.clone(),
                    key,
                    all: false,
                },
                staging.path().to_string_lossy().into_owned(),
                None,
            )
            .expect("open the harness reply");
        let request = ComposeContext::from_opening(
            opening,
            ComposerHost::Pane,
            &QuoteStyleKind::Indented,
            &crate::ui::timestamps::MailClock::new("UTC", true),
        );
        let submission = ComposerSubmission {
            to: request.initial_to.clone(),
            cc: request.initial_cc.clone(),
            bcc: String::new(),
            subject: request.subject.clone(),
            document_json: DOCUMENT.to_owned(),
            from: Some(account),
            request,
        };

        submit(&app, &submission).expect("schedule harness reply");
        loop {
            match app.send_status() {
                SendStatus::Sent => break,
                // The reply went out either way; against the harness a missing Sent copy is
                // itself a defect, so this fails rather than passing quietly.
                SendStatus::SentNotFiled => panic!("harness reply sent but its copy was not filed"),
                SendStatus::Failed => panic!("harness reply failed"),
                // Against the harness there is no network to lose, so a reply that only
                // reaches the Outbox is a defect rather than a wait: this loop would
                // otherwise spin until its deadline and report a timeout instead of the
                // send that did not happen.
                SendStatus::Queued => panic!("harness reply was queued rather than sent"),
                SendStatus::Unconfirmed => panic!("harness reply went unanswered"),
                SendStatus::NotSent => panic!("harness reply was refused"),
                SendStatus::Idle | SendStatus::Sending => {}
            }
            assert!(Instant::now() < deadline, "harness reply did not finish");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}
