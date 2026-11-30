// The automatic reply's message, written in the app's composer hosted as Settings → Signatures
// hosts it (docs/automatic-replies.md rule 8): the shared bundle in the composer's own `EditorHost`
// under the same gates (docs/composer-security.md), its labels and scheme named, and the page's own
// placeholder. Unlike the signature editor it takes no picture: the bundle is told so and drops a
// pasted one, and no picker is offered.
//
// The editor loads the core's message when it is ready and again whenever the message's `seed`
// moves; it never loads one as the person types. The bundle has no channel back to this host, so
// its change count is read while the editor is open, and once it moves the HTML is sent as
// `SetMessage` with the seed it loaded. Done waits for one more read and every read before it, so
// what was typed just before it reaches the form.

import Foundation
import MailcalBindings
import SwiftUI
import WebKit

@MainActor
@Observable
final class AutomaticReplyEditor {
    /// How often the change count is read while the editor is open.
    static let sample: Duration = .milliseconds(400)

    @ObservationIgnored let host = EditorHost(
        fallbackHTML: "<!doctype html><html><body><script>window.signatureBody=function(){return JSON.stringify({body_html:\"\",body_plain:\"\"});};window.composerRevision=function(){return -1;};</script></body></html>"
    )
    /// The link dialog the editor is waiting on, if any.
    var linkRequest: LinkDialogRequest?

    @ObservationIgnored private var sync = AutomaticReplyEditorSync<() -> Void>()
    /// The bundle has loaded and been given its labels.
    @ObservationIgnored private var ready = false
    /// The message as last read.
    @ObservationIgnored private var latest: AutomaticReplyMessage
    @ObservationIgnored private let send: (AutomaticReplyChange) -> Void
    @ObservationIgnored private var sampler: Task<Void, Never>?

    init(message: AutomaticReplyMessage, send: @escaping (AutomaticReplyChange) -> Void) {
        latest = message
        self.send = send
        host.channel.onLink = { [weak self] in self?.linkRequest = $0 }
        host.onLoad = { [weak self] in self?.loaded() }
    }

    /// The editor's request channel.
    var hostChannel: ComposerHostChannel { host.channel }

    /// The web view, for the representable: built on the first call, the same one after.
    func mount() -> WKWebView {
        host.mount()
    }

    /// The script that loads `body` with `placeholder`: HTML as a signature's body, or text into an
    /// empty one, which is what carries the placeholder.
    nonisolated static func loadScript(_ body: AutomaticReplyBody, placeholder: String) -> String {
        let placeholder = EditorHost.jsString(placeholder)
        switch body {
        case let .html(html):
            return "window.setSignatureBody(\(EditorHost.jsString(html)), \(placeholder));"
        case let .text(text):
            return "window.setSignatureBody(\"\", \(placeholder));window.setPlainText(\(EditorHost.jsString(text)));"
        }
    }

    /// The HTML `window.signatureBody()` hands back; `nil` where it is not its answer.
    nonisolated static func writtenHTML(_ answer: Any?) -> String? {
        guard let json = answer as? String,
              let data = json.data(using: .utf8),
              let parsed = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        else { return nil }
        return parsed["body_html"] as? String
    }

    /// Follows a read of the message: a load where its seed moved.
    func follow(_ message: AutomaticReplyMessage) {
        latest = message
        if ready, sync.reloads(message.seed) { load() }
    }

    /// Sends what was written since the last read of the editor, then runs `then` once this read
    /// and every one before it have ended. Holds the editor until then, so a Done or a close sends
    /// what was typed even as the sheet goes.
    func flush(then: @escaping () -> Void = {}) {
        let read = sync.begin(then)
        // Held, nothing is counted: what is typed meanwhile stays an edit, sent once it is free.
        guard ready, latest.control.enabled else {
            end()
            return
        }
        host.evaluate("window.composerRevision()") { value, _ in
            if self.sync.counted(read, count: (value as? NSNumber)?.intValue) {
                self.sendWritten(read)
            } else {
                self.end()
            }
        }
    }

    /// Stops reading the change count, once the editor has closed.
    func stop() {
        sampler?.cancel()
        sampler = nil
    }

    /// The labels, the no-pictures rule and the message, then the caret in the body: writing the
    /// message is the only thing the editor is opened for.
    private func loaded() {
        // The toolbar's strings first: `setSignatureBody` carries this surface's own placeholder
        // and must win over the composer wording `setComposerLabels` sends.
        host.evaluate(ComposerLabels.script())
        host.evaluate("window.setComposerPicturesAllowed(false)")
        host.channel.announce()
        ready = true
        load()
        focusBody()
        sampler = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: Self.sample)
                guard let self, !Task.isCancelled else { return }
                self.flush()
            }
        }
    }

    /// Loads the message as last read, and notes the change count it leaves as the baseline.
    private func load() {
        let load = sync.load(latest.seed)
        host.evaluate(Self.loadScript(latest.body, placeholder: L10n.automatic_replies_message_placeholder()))
        // Answered after the load: WebKit answers scripts in the order they were sent.
        host.evaluate("window.composerRevision()") { [weak self] value, _ in
            self?.sync.seeded(load, count: (value as? NSNumber)?.intValue)
        }
    }

    /// Reads the editor's HTML and sends it, unless another load came first; then ends `read`.
    private func sendWritten(_ read: AutomaticReplyEditorSync<() -> Void>.Read) {
        host.evaluate("window.signatureBody()") { value, _ in
            if let html = Self.writtenHTML(value), let seed = self.sync.written(read) {
                self.send(.setMessage(html: html, seed: seed))
            }
            self.end()
        }
    }

    /// Ends a read, and runs what waited on it once no read is left.
    private func end() {
        for then in sync.end() {
            then()
        }
    }

    /// Puts the caret in the body. On iOS this is also what raises the keyboard, which needs the
    /// web view to be first responder, not just the element focused.
    private func focusBody() {
        host.evaluate("window.focusComposerBody()")
        guard let webView = host.webView else { return }
        #if os(iOS)
        webView.becomeFirstResponder()
        #else
        webView.window?.makeFirstResponder(webView)
        #endif
    }
}

private struct AutomaticReplyEditorWebView: PlatformViewRepresentable {
    let editor: AutomaticReplyEditor

    #if os(macOS)
    func makeNSView(context: Context) -> WKWebView { mount(context) }
    func updateNSView(_ nsView: WKWebView, context: Context) { followScheme(context) }
    #else
    func makeUIView(context: Context) -> WKWebView { mount(context) }
    func updateUIView(_ uiView: WKWebView, context: Context) { followScheme(context) }
    #endif

    /// Names the scheme and the page first, so the load carries them from its first frame.
    private func mount(_ context: Context) -> WKWebView {
        followScheme(context)
        return editor.mount()
    }

    private func followScheme(_ context: Context) {
        editor.host.follow(context.environment)
    }
}

/// The message's editor in a sheet over the form, opened from the form's Message row. Done sends
/// what was written and closes it; the form's Discard undoes it.
struct AutomaticReplyEditorSheet: View {
    var model: MailboxModel
    let close: () -> Void

    @State private var editor: AutomaticReplyEditor

    init(model: MailboxModel, message: AutomaticReplyMessage, close: @escaping () -> Void) {
        self.model = model
        self.close = close
        _editor = State(initialValue: AutomaticReplyEditor(message: message) { [weak model] in
            model?.automaticReplyChange($0)
        })
    }

    private var message: AutomaticReplyMessage? { model.automaticReplies?.form?.message }

    /// The message's hold: the editor and Done are held while a change to the reply is written.
    private var held: ControlState {
        ControlState(enabled: message?.control.enabled ?? false, running: false)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(L10n.automatic_replies_message()).font(.headline)
            AutomaticReplyEditorWebView(editor: editor)
                .composerPage(model)
                .frame(minHeight: 200)
                .border(.quaternary)
                .heldAtOnce(held)
                .accessibilityIdentifier("automatic-replies-editor")
            HStack {
                Spacer()
                ControlButton(title: L10n.action_done(), control: held) {
                    editor.flush(then: close)
                }
                .buttonStyle(.borderedProminent)
                .accessibilityIdentifier("automatic-replies-editor-done")
            }
        }
        .padding(16)
        #if os(macOS)
        .frame(minWidth: 460, minHeight: 420)
        #else
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        #endif
        .modifier(ComposerLinkDialogModifier(request: $editor.linkRequest, channel: editor.hostChannel))
        // Done is the way out, so what was typed is sent before the sheet goes.
        .interactiveDismissDisabled()
        .onChange(of: message) { _, latest in
            if let latest { editor.follow(latest) }
        }
        .onDisappear {
            // Settings closed under the sheet, or the form went: what was typed still goes to the
            // form, and the editor stays closed rather than opening again on the next form.
            editor.stop()
            editor.flush()
            close()
        }
    }
}
