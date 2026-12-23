//! Keeping the composer's message on the server: the core verbs, the idle timer that stores the
//! draft, and the hint the composer draws (`docs/drafts.md`).
//!
//! Every one of them names a composition, which is this host's handle on one open composer. The
//! core mints none: a composer takes an id when it opens and keeps it until it closes, and that
//! is what lets two composers save without superseding each other's draft.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Duration,
};

use gtk::gio;
use mailcal_bindings::{ComposeOrigin, DraftStatus, draft_autosave_idle_seconds};
use webkit6::prelude::WebViewExt;

use super::{
    AppModel, composer_fields::ComposerFields, composer_model::ComposerSubmission,
    composer_open::ComposerTarget, composer_revision::EditorRevision, model, reader::ComposerHost,
};
use crate::l10n;

/// How many samples one idle interval is counted in.
///
/// Three, so the lag a sampler costs is a third of the interval: a draft reaches the server
/// between one and one-and-a-third intervals after the last keystroke, and never during typing.
const SAMPLES_PER_INTERVAL: u32 = 3;

impl AppModel {
    /// Stores what the composer holds in the Drafts folder, replacing what this composition's
    /// previous save left there.
    ///
    /// Always the file-carrying call, even from a composer holding none: it saves the files the
    /// core holds for the composition. A save replaces the stored copy, so one that left the files
    /// out would take them off a draft the user is still writing.
    ///
    /// Fire and forget: it returns as soon as the document validates, and the outcome arrives as
    /// a `Surface::DraftStatus` signal. A save with no network is queued, not lost.
    pub(super) fn save_composer_draft(&mut self, submission: &ComposerSubmission) {
        let Some(app) = &self.app else {
            return;
        };
        // Nothing is surfaced on a refusal. Saving is never something the user waits for, and
        // never something a composer refuses to be dismissed over; a save the *server* refuses is
        // reported through the hint.
        let _ = app.save_draft_with_files(
            submission.request.composition.clone(),
            recipients(submission),
            submission.subject.clone(),
            submission.document_json.clone(),
            submission.from.clone(),
        );
    }

    /// Saves what a composer being left holds, and lets the core forget the composition once
    /// the save has settled: the one call leaving makes (`docs/drafts.md`).
    ///
    /// Never followed by [`Self::close_composition`]: a close sent beside the save could land
    /// first, and the save would then supersede nothing.
    pub(super) fn save_draft_and_close(&mut self, submission: &ComposerSubmission) {
        self.draft_status.remove(&submission.request.composition);
        let Some(app) = &self.app else {
            return;
        };
        let _ = app.save_draft_and_close(
            submission.request.composition.clone(),
            recipients(submission),
            submission.subject.clone(),
            submission.document_json.clone(),
            submission.from.clone(),
        );
    }

    /// Removes a composition's stored draft from the server and forgets the composition.
    ///
    /// The one path that takes the stored copy off the server; leaving the composer any other way
    /// keeps the draft in Drafts.
    pub(super) fn discard_stored_draft(&self, composition: &str) {
        if let Some(app) = &self.app {
            let _ = app.discard_draft(composition.to_owned());
        }
    }

    /// Forgets a composition, leaving the stored draft where it is.
    ///
    /// Called for a composer that closed with nothing written in it. One that was written in is
    /// saved and closed in one call, one discarded is forgotten by the discard, and one sent is
    /// left to the send. Without it the core holds a record per composer for the life of the
    /// process, and the stored draft would be superseded by whatever the next composer to take
    /// this id wrote.
    pub(super) fn close_composition(&mut self, composition: &str) {
        self.draft_status.remove(composition);
        if let Some(app) = &self.app {
            let _ = app.close_composition(composition.to_owned());
        }
    }

    /// Takes the pane's composer off screen, forgetting its composition.
    ///
    /// What a navigation does to the composer it replaces. By then it has been left: one that was
    /// written in has been saved and closed and is no longer here, so what this takes is one with
    /// nothing written in it. The draft, if one was saved, stays in Drafts; only Discard removes
    /// it. A composer whose message was submitted is taken off screen by the submit instead,
    /// which leaves the composition to the send.
    pub(super) fn clear_pane_composer(&mut self) {
        if let Some(request) = self.composer.take()
            && !self.is_moving(&request.composition)
        {
            self.close_composition(&request.composition);
        }
        self.composer_error = None;
    }

    /// Re-pulls every open composer's own state.
    ///
    /// A `Surface::DraftStatus` signal says that *some* composition's save moved, not which, so
    /// each composer is asked about its own: one that has saved nothing reads `Idle`, never the
    /// composer beside it. The same rule the reading windows follow.
    pub(super) fn pull_draft_status(&mut self) {
        let Some(app) = self.app.clone() else {
            return;
        };
        let compositions: Vec<String> = self
            .composer
            .iter()
            .chain(self.composer_windows.iter().map(|draft| &draft.request))
            .map(|request| request.composition.clone())
            .collect();
        for composition in compositions {
            let status = app
                .draft_status(composition.clone())
                .unwrap_or(DraftStatus::Idle);
            self.draft_status.insert(composition, status);
        }
    }

    /// Opens a draft back into its composer, and every other message for reading.
    ///
    /// Told by the **row**, never by the folder, so a draft met in a search result or in a
    /// conversation shown from another folder resumes as one in Drafts does (`docs/drafts.md`).
    pub(super) fn open_or_resume(
        &mut self,
        message: model::OpenedMessage,
        draft: bool,
        sender: &relm4::Sender<super::AppInput>,
    ) {
        if !draft {
            self.open_message(message);
            return;
        }
        self.open_composer_on(
            ComposeOrigin::Draft {
                account: message.account,
                key: message.key,
            },
            None,
            ComposerTarget::Pane,
            Vec::new(),
            sender,
        );
    }

    /// How the draft in the composer hosted by `host` was last saved, or `None` when that
    /// composer has saved nothing, or is not open.
    pub(super) fn draft_status_of(&self, host: ComposerHost) -> Option<DraftStatus> {
        self.draft_status.get(&self.composition_of(host)?).copied()
    }

    /// The composition the composer hosted by `host` is writing, or `None` when it is not open.
    pub(super) fn composition_of(&self, host: ComposerHost) -> Option<String> {
        let request = match host {
            ComposerHost::Pane => self.composer.as_ref()?,
            ComposerHost::Window(id) => {
                &self
                    .composer_windows
                    .iter()
                    .find(|draft| draft.id == id)?
                    .request
            }
        };
        Some(request.composition.clone())
    }
}

/// The recipients a save hands the core, the same for every save.
fn recipients(submission: &ComposerSubmission) -> mailcal_bindings::Recipients {
    mailcal_bindings::Recipients {
        to: submission.to.clone(),
        cc: submission.cc.clone(),
        bcc: submission.bcc.clone(),
    }
}

/// The quiet line under the editor, or `None` when there is nothing to say.
///
/// A hint and never a gate: no state here stops the composer being closed, and none of it is
/// worth a dialog. A composer that has saved nothing says nothing.
pub(crate) fn draft_hint_text(status: Option<DraftStatus>) -> Option<&'static str> {
    match status? {
        DraftStatus::Idle => None,
        DraftStatus::Saving => Some(l10n::compose_draft_saving()),
        DraftStatus::Saved => Some(l10n::compose_draft_saved()),
        DraftStatus::Queued => Some(l10n::compose_draft_queued()),
        DraftStatus::Unconfirmed => Some(l10n::compose_draft_unconfirmed()),
        DraftStatus::Failed => Some(l10n::compose_draft_failed()),
    }
}

/// Whether the hint is reporting something that did not work, the one state drawn in the error
/// colour.
pub(crate) fn draft_hint_failed(status: Option<DraftStatus>) -> bool {
    matches!(status, Some(DraftStatus::Failed))
}

/// Draws what the draft's last save said, or takes the line away when there is nothing to say.
/// A hint and never a gate: no state here stops the composer being closed.
pub(crate) fn draw_draft_hint(label: &gtk::Label, status: Option<DraftStatus>) {
    use gtk::prelude::*;
    let Some(text) = draft_hint_text(status) else {
        label.set_visible(false);
        return;
    };
    label.set_text(text);
    let (shown, hidden) = if draft_hint_failed(status) {
        ("error", "dim-label")
    } else {
        ("dim-label", "error")
    };
    label.remove_css_class(hidden);
    label.add_css_class(shown);
    label.set_visible(true);
}

/// One composer's autosave: the single timer that notices a change and stores the message once
/// the composer has gone quiet.
///
/// One timer rather than two. The editor is sampled on every tick (one integer across the bridge)
/// and the interval is counted in ticks, so there is a single source to remove on teardown and no
/// second one that could outlive the editor it reads.
#[derive(Default)]
pub(crate) struct Autosave {
    source: RefCell<Option<gtk::glib::SourceId>>,
}

impl Autosave {
    /// Starts the timer for one composer. `store` runs once the composer has been quiet for the
    /// core's interval, and nothing runs at all until something has changed: a composer nobody
    /// has touched never saves. `revision` is where the seeding leaves the editor's change count,
    /// the baseline every sample is measured against.
    pub(crate) fn start(
        &self,
        editor: &webkit6::WebView,
        fields: ComposerFields,
        revision: Rc<Cell<EditorRevision>>,
        store: impl Fn() + 'static,
    ) {
        self.stop();
        let interval = draft_autosave_idle_seconds().max(1);
        let sample = Duration::from_secs(interval).div_f64(f64::from(SAMPLES_PER_INTERVAL));
        let editor = editor.clone();
        // The editor's answer arrives on a later turn of the loop, so it lands in a flag the next
        // tick reads rather than being returned to the tick that asked.
        let revision_moved = Rc::new(Cell::new(false));
        let seen_revision = revision;
        let mut seen_header = fields.fingerprint();
        let mut quiet = 0_u32;
        let mut dirty = false;
        let source = gtk::glib::timeout_add_local(sample, move || {
            sample_editor(&editor, &seen_revision, &revision_moved);
            let header = fields.fingerprint();
            let moved = revision_moved.replace(false) || header != seen_header;
            seen_header = header;
            if moved {
                quiet = 0;
                dirty = true;
                return gtk::glib::ControlFlow::Continue;
            }
            if dirty {
                quiet += 1;
                if quiet >= SAMPLES_PER_INTERVAL {
                    quiet = 0;
                    dirty = false;
                    store();
                }
            }
            gtk::glib::ControlFlow::Continue
        });
        self.source.replace(Some(source));
    }

    /// Stops the timer, if one is running. Called as each composer is torn down, so no tick
    /// outlives the editor it reads.
    pub(crate) fn stop(&self) {
        if let Some(source) = self.source.take() {
            source.remove();
        }
    }
}

/// Reads the editor's change count and reports a move.
///
/// The message body is a WebView with no channel back to this host, so the shared editor bundle
/// counts its own mutations and this reads the count.
fn sample_editor(
    editor: &webkit6::WebView,
    seen: &Rc<Cell<EditorRevision>>,
    moved: &Rc<Cell<bool>>,
) {
    let seen = Rc::clone(seen);
    let moved = Rc::clone(moved);
    read_revision(editor, move |revision| {
        let Some(revision) = revision else {
            return;
        };
        let mut known = seen.get();
        if known.changed(revision) {
            moved.set(true);
        }
        seen.set(known);
    });
}

/// Records the editor's change count as the seeds left it, the autosave's baseline. Called once
/// every seed has gone in and before anything else is asked of the editor: WebKit answers
/// scripts in the order they were sent, so a sample sent earlier is answered while the count is
/// still `Seeding`, and one sent later is measured against this.
pub(crate) fn record_seeded_revision(
    editor: &webkit6::WebView,
    revision: &Rc<Cell<EditorRevision>>,
) {
    let revision = Rc::clone(revision);
    read_revision(editor, move |count| {
        revision.set(EditorRevision::seeded(count));
    });
}

/// Asks the editor for its change count; `None` when it did not answer with one.
fn read_revision(editor: &webkit6::WebView, then: impl FnOnce(Option<i32>) + 'static) {
    editor.evaluate_javascript(
        "window.composerRevision()",
        None,
        None,
        None::<&gio::Cancellable>,
        move |result| {
            then(
                result
                    .ok()
                    .and_then(|value| value.to_str().trim().parse::<i32>().ok()),
            );
        },
    );
}

/// Every composition a host is holding a status for, so the map does not grow with the session.
pub(crate) type DraftStatuses = HashMap<String, DraftStatus>;
