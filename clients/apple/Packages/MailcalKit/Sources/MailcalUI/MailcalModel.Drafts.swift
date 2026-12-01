// Keeping the message being composed on the server: the core verbs, as the composer calls them
// (`docs/drafts.md`).
//
// Every one of them names a composition, which is the host's handle on one open composer. The
// core mints none: a composer takes an id when it opens and keeps it until it closes, and that
// is what lets two composers save without superseding each other's draft.

import Foundation
import MailcalBindings

extension MailboxModel {
    /// Stores what the composer holds in the Drafts folder, replacing what this composition's
    /// previous save left there.
    ///
    /// Both the idle timer and the Save button reach this, and the core cannot tell them apart.
    /// Fire and forget: it returns as soon as the document validates, and the outcome arrives as
    /// a `Surface::DraftStatus` signal. A save with no network is queued, not lost.
    ///
    /// Always the file-carrying call, which attaches the files the core holds for the
    /// composition. A save replaces the stored copy, so one that left the files out would take
    /// them off a draft the user is still writing.
    func saveDraft(
        _ composition: String,
        _ recipients: Recipients,
        _ subject: String,
        _ documentJson: String,
        from: String?
    ) {
        guard let app else { return }
        do {
            try app.saveDraftWithFiles(
                composition: composition,
                recipients: recipients,
                subject: subject,
                documentJson: documentJson,
                from: from
            )
        } catch {
            print("[Mailcal] draft save failed: \(type(of: error))")
        }
    }

    /// Saves what the composer holds and forgets the composition, in one call: what leaving a
    /// composer means. The draft stays in Drafts and nobody is asked (`docs/drafts.md`).
    ///
    /// One call rather than `saveDraft` then `closeComposition`, which the core would run as
    /// two tasks: a close that landed first would leave the save nothing to supersede.
    func saveDraftAndClose(
        _ composition: String,
        _ recipients: Recipients,
        _ subject: String,
        _ documentJson: String,
        from: String?
    ) {
        do {
            try app?.saveDraftAndClose(
                composition: composition,
                recipients: recipients,
                subject: subject,
                documentJson: documentJson,
                from: from
            )
        } catch {
            print("[Mailcal] draft save on leaving failed: \(type(of: error))")
        }
    }

    /// Whether `composition` has a copy in Drafts, or a save queued for one: what Discard would
    /// remove, and so whether Discard has anything to ask about.
    func draftIsStored(_ composition: String) -> Bool {
        (try? app?.draftIsStored(composition: composition)) ?? false
    }

    /// Removes this composition's stored draft from the server and forgets the composition.
    ///
    /// A composition that never saved reaches no server, so this is safe on a composer the user
    /// opened and typed nothing in.
    func discardDraft(_ composition: String) {
        // Nothing reads the files staged for it now: a save still reading one is of a draft
        // just thrown away. Only a discard deletes at once (`docs/sending.md`, rule 5).
        composerStaging.discard(composition: composition)
        do {
            try app?.discardDraft(composition: composition)
        } catch {
            print("[Mailcal] draft discard failed: \(type(of: error))")
        }
    }

    /// Forgets the composition, leaving the stored draft where it is.
    ///
    /// What closing a composer means: the draft stays in Drafts. Called however the composer
    /// went, sent, cancelled or dismissed, because without it the core keeps a record per
    /// composer for the life of the process.
    func closeComposition(_ composition: String) {
        do {
            try app?.closeComposition(composition: composition)
        } catch {
            print("[Mailcal] composition close failed: \(type(of: error))")
        }
    }

    /// How `composition`'s most recent save ended.
    ///
    /// A `Surface::DraftStatus` signal says that some composition's save moved, not which, so
    /// every open composer re-pulls its own by naming it. One that has saved nothing reads
    /// `.idle`, never the composer beside it.
    func draftStatus(_ composition: String) -> DraftStatus {
        guard let app, let status = try? app.draftStatus(composition: composition) else {
            return .idle
        }
        return status
    }
}
