// Labels on the model (docs/labels.md): Settings → Labels as the core last drew it, the picker
// asked off the main thread, and the search field following the query the core has in force, so
// a label's search shows what the core runs. No rule about a label is decided here.

import Foundation
import MailcalBindings

/// What the model holds for labels.
struct LabelsState {
    /// Settings → Labels, read again on every `Surface::Labels` and `Surface::Settings` signal;
    /// `nil` until the page first opens.
    var page: LabelsPage?
    /// Grows with every signal a label may have moved on (`Surface::Labels`, a mailbox snapshot):
    /// an open picker asks the core again when it does.
    var signals = 0
    /// Text the search field is to show because the core started or left a search, handed over
    /// once each time.
    var searchFill: SearchFill?
}

/// Text for the search field from the core, handed over once.
struct SearchFill: Equatable {
    let id = UUID()
    let text: String
}

extension MailboxModel {
    func reloadLabels() {
        labels.page = app?.labelsPage()
        labels.signals &+= 1
    }

    /// A mailbox snapshot landed: an open picker asks again, and the search field follows the
    /// query the core has in force.
    func labelsSawMailbox() {
        labels.signals &+= 1
        if let app, let text = searchField.followCore(app.searchInForce()) {
            labels.searchFill = SearchFill(text: text)
        }
    }

    /// The page came on screen: every account is asked again, and the page is drawn meanwhile.
    func labelsPageOpened() {
        app?.labelsPageOpened()
        reloadLabels()
    }

    /// The page left the screen: an account that connects meanwhile is not asked for its labels.
    func labelsPageClosed() {
        app?.labelsPageClosed()
    }

    /// Sends a Settings → Labels intent. Returns at once; the page says what runs and what it
    /// came to.
    func labelsPage(_ intent: LabelsIntent) {
        app?.dispatch(intent: .labels(intent: intent))
    }

    /// Whether `name` may be given to a new label of `account`, or to its label `renaming`. Read
    /// from memory: asked on each keystroke.
    func labelNameCheck(_ account: String, _ name: String, renaming: String?) -> LabelNameCheck {
        app?.labelNameCheck(account: account, name: name, renaming: renaming)
            ?? .refused(problem: .blank)
    }

    /// The picker over `rows`, asked off the main thread: the core reads the store for it
    /// (docs/waiting.md). `nil` where the rows span accounts or their account keeps no labels.
    func labelPicker(_ rows: [SelectedRow]) async -> LabelPicker? {
        guard let app else { return nil }
        return await Task.detached(priority: .userInitiated) { app.labelPicker(rows: rows) }.value
    }

    /// What a name typed into New label… means on `account`. Read from memory.
    func checkNewLabel(_ account: String, _ name: String) -> NewLabel? {
        app?.checkNewLabel(account: account, name: name)
    }

    /// Whether `account` offers labels, which is when the reading pane offers Labels….
    func labelsOffered(_ account: String) -> Bool {
        app?.labelsOffered(account: account) ?? false
    }

    /// Puts labels on messages, takes them off, or makes one on them.
    func messageLabels(_ intent: MessageLabelsIntent) {
        app?.dispatch(intent: .messageLabels(intent: intent))
    }

    /// Searches for the mail carrying `label` within `account` (rule 29). The core writes and runs
    /// the query; the field shows it once the core has it (`labelsSawMailbox`).
    func searchLabel(_ account: String, _ label: LabelLook) {
        messageLabels(.search(account: account, label: label.id))
    }
}
