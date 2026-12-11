// An event's notes in the editor window (docs/event-editor.md §2), written in the shared editor
// bundle hosted as the automatic reply's message is: the composer's own `EditorHost` under the same
// gates (docs/composer-security.md), its labels and scheme. It runs in the bundle's plain-text mode,
// because an event's description is stored as text: no formatting toolbar or chord, a paste of
// text only, no picture.
//
// The bundle has no channel back to this host, so the text is read when the window needs it: at
// Save, and at Discard to know whether anything would be lost.

import Foundation
import MailcalBindings
import SwiftUI
import WebKit

@MainActor
@Observable
final class EventNotesEditor {
    @ObservationIgnored let host = EditorHost(
        fallbackHTML: "<!doctype html><html><body><script>window.composerPlainText=function(){return null;};</script></body></html>"
    )
    /// The link dialog the editor is waiting on, if any.
    var linkRequest: LinkDialogRequest?

    /// The notes the editor was given, which are the answer until it has loaded.
    @ObservationIgnored private let seed: String
    @ObservationIgnored private var ready = false
    /// Set once the editor has loaded the notes, which focuses its text as it does so.
    private(set) var hasLoaded = false

    init(notes: String) {
        seed = notes
        host.channel.onLink = { [weak self] in self?.linkRequest = $0 }
        host.onLoad = { [weak self] in self?.loaded() }
    }

    var hostChannel: ComposerHostChannel { host.channel }

    func mount() -> WKWebView {
        host.mount()
    }

    /// The script that loads `notes` into an empty plain-text editor carrying the placeholder. No
    /// notes load nothing: the editor's empty line would hide the placeholder.
    nonisolated static func loadScript(_ notes: String, placeholder: String) -> String {
        let text = notes.isEmpty ? "" : "window.setPlainText(\(EditorHost.jsString(notes)));"
        return "window.setComposerPlainText(true);"
            + "window.setSignatureBody(\"\", \(EditorHost.jsString(placeholder)));" + text
    }

    /// Whether the editor's text is the notes it was given: the editor writes `\n` line breaks and
    /// ends with one of its own, which is not an edit.
    nonisolated static func same(_ text: String, _ seed: String) -> Bool {
        let plain = { (value: String) in
            value.replacingOccurrences(of: "\r\n", with: "\n")
                .replacingOccurrences(of: "\\s+$", with: "", options: .regularExpression)
        }
        return plain(text) == plain(seed)
    }

    /// Hands the notes as written to `then`: the editor's text once it has loaded, the text it was
    /// given before that.
    func read(then: @escaping (String) -> Void) {
        guard ready else {
            then(seed)
            return
        }
        let seed = seed
        host.evaluate("window.composerPlainText()") { value, _ in
            guard let text = value as? String, !Self.same(text, seed) else {
                then(seed)
                return
            }
            then(text)
        }
    }

    /// The labels, then the plain-text mode and the notes.
    private func loaded() {
        host.evaluate(ComposerLabels.script())
        host.evaluate("window.setComposerPicturesAllowed(false)")
        host.channel.announce()
        host.evaluate(Self.loadScript(seed, placeholder: L10n.event_notes_placeholder()))
        ready = true
        hasLoaded = true
    }

    /// Takes the caret out of the notes and the focus off the web view, then calls `then`, for a
    /// field above them to have it. The page's blur alone leaves the web view first responder.
    func blur(then: @escaping @MainActor () -> Void) {
        host.evaluate("document.activeElement && document.activeElement.blur()") { [weak self] _, _ in
            #if os(macOS)
            if let view = self?.host.webView, let window = view.window, window.firstResponder === view {
                window.makeFirstResponder(nil)
            }
            #endif
            then()
        }
    }
}

private struct EventNotesWebView: PlatformViewRepresentable {
    let editor: EventNotesEditor

    #if os(macOS)
    func makeNSView(context: Context) -> WKWebView { mount(context) }
    func updateNSView(_ nsView: WKWebView, context: Context) { editor.host.follow(context.environment) }
    #else
    func makeUIView(context: Context) -> WKWebView { mount(context) }
    func updateUIView(_ uiView: WKWebView, context: Context) { editor.host.follow(context.environment) }
    #endif

    /// Names the scheme and the page first, so the load carries them from its first frame.
    private func mount(_ context: Context) -> WKWebView {
        editor.host.follow(context.environment)
        return editor.mount()
    }
}

/// The notes field the window draws: the editor in a frame, with its link dialog.
struct EventNotesField: View {
    let editor: EventNotesEditor
    let model: MailboxModel

    var body: some View {
        EventNotesWebView(editor: editor)
            .composerPage(model)
            .frame(minHeight: 160, maxHeight: .infinity)
            .border(.quaternary)
            .accessibilityLabel(L10n.event_notes())
            .accessibilityIdentifier("event-notes")
            .modifier(ComposerLinkDialogModifier(
                request: Binding(get: { editor.linkRequest }, set: { editor.linkRequest = $0 }),
                channel: editor.hostChannel
            ))
    }
}
