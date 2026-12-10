// A closed composer is released even while its page is answering a read, or not answering at all.
//
// Leaving reads the page (has anything been written, and if so, what), and the idle timer samples
// it; each read holds the editor until it ends. So each one ends at its answer, a bound, or the
// cancellation of the task that asked, never only when WebKit gets round to it.

import MailcalBindings
import Testing

@testable import MailcalUI

#if os(macOS)
import AppKit
import SwiftUI
import WebKit

@MainActor
@Suite struct ComposerCloseReadTests {

    @Test(arguments: [false, true])
    func aReplyClosedAfterItsSeedsIsReleased(written: Bool) async {
        let released = ReleaseWatch()
        let presence = Presence()
        let drafted = DraftedOnLeaving()
        let shown = show(ComposerOnScreen(presence: presence, kind: .reply, drafted: drafted))
        var probe = Probe()
        if let webView = webViews(in: shown.host).first {
            released.watch(webView)
            probe = Probe(webView)
            // A reply puts the caret in its body once every seed is in, so its web view becoming
            // first responder is the seeds' being in.
            #expect(await eventually { probe.isFirstResponder })
            if written {
                #expect(await evaluate("window.setPlainText('Written on purpose'); true", in: webView))
            }
        }
        #expect(probe.found)

        presence.shown = false
        shown.host.layoutSubtreeIfNeeded()
        let gone = await released.allReleased()
        if !gone { probe.report() }
        #expect(gone)
        #expect(drafted.saved == (written ? 1 : 0))
        #expect(drafted.closed == (written ? 0 : 1))
        shown.close()
    }

    @Test func aComposerClosedWhileItsPageIsBusyIsReleasedWithinTheBound() async {
        // The idle timer's first sample comes a third of the idle interval after the composer
        // appears. The page spins from just before it until well after the bound, so the sample's
        // read is in flight when the composer goes and the leaving read is not answered either.
        //
        // A composer whose caret is in To: WebKit itself keeps a web view that has been first
        // responder until its page answers (a reply's, above), which no bound of ours can shorten.
        let released = ReleaseWatch()
        let presence = Presence()
        let drafted = DraftedOnLeaving()
        let shown = show(ComposerOnScreen(presence: presence, kind: .signed, drafted: drafted))
        let sample = Duration.seconds(max(1, draftAutosaveIdleSeconds() / 3))
        var probe = Probe()
        if let webView = webViews(in: shown.host).first {
            released.watch(webView)
            probe = Probe(webView)
            // The signature is the last seed in; the editor reads its seed straight after.
            #expect(await eventually { await evaluate("document.body.innerText.includes('Regards')", in: webView) })
            try? await Task.sleep(for: sample - .seconds(1))
            #expect(await evaluate(spin(seconds: 15), in: webView))
        }
        #expect(probe.found)
        try? await Task.sleep(for: .seconds(2))

        presence.shown = false
        shown.host.layoutSubtreeIfNeeded()
        let gone = await released.allReleased(within: leavingReadBound + .seconds(6))
        if !gone { probe.report() }
        #expect(gone)
        #expect(drafted.closed == 1)
        shown.close()
    }

    @Test func aRevisionReadEndsWhenItsTaskIsCancelled() async {
        let (editor, window) = await mountedEditor()
        _ = window
        #expect(await evaluate(spin(), in: editor.host.webView))
        let clock = ContinuousClock()
        let start = clock.now
        let read = Task { await editor.revision() }
        try? await Task.sleep(for: .milliseconds(200))
        read.cancel()
        #expect(await read.value == -1)
        #expect(clock.now - start < .seconds(5))
    }

    @Test func aLeavingReadEndsAtItsBound() async {
        let (editor, window) = await mountedEditor()
        _ = window
        #expect(await evaluate("window.setPlainText('Written on purpose'); true", in: editor.host.webView))
        #expect(await evaluate(spin(), in: editor.host.webView))
        let clock = ContinuousClock()
        let start = clock.now
        #expect(await editor.bodyChangedFromSeed(within: .milliseconds(300)) == false)
        if case .success = await editor.documentJSON(within: .milliseconds(300)) {
            Issue.record("a page that does not answer was read")
        }
        #expect(clock.now - start < .seconds(5))
    }
}

/// Makes the page spin once this script has answered, so nothing it is asked afterwards is answered
/// for `seconds`.
private func spin(seconds: Int = 10) -> String {
    "setTimeout(() => { const end = Date.now() + \(seconds * 1000); while (Date.now() < end) {} }, 0); true"
}

/// A view in an off-screen window, as a host shows it.
@MainActor
private struct Shown {
    let host: NSHostingView<ComposerOnScreen>
    let window: NSWindow

    func close() {
        window.contentView = nil
        window.close()
    }
}

@MainActor
private func show(_ view: ComposerOnScreen) -> Shown {
    let frame = NSRect(x: 0, y: 0, width: 800, height: 600)
    let host = NSHostingView(rootView: view)
    host.frame = frame
    let window = NSWindow(contentRect: frame, styleMask: [], backing: .buffered, defer: true)
    window.isReleasedWhenClosed = false
    window.contentView = host
    host.layoutSubtreeIfNeeded()
    return Shown(host: host, window: window)
}

/// An editor on its own, mounted in a window, once its seeds are in.
@MainActor
private func mountedEditor() async -> (RichComposerEditor, NSWindow) {
    let editor = RichComposerEditor()
    let webView = editor.mount()
    let frame = NSRect(x: 0, y: 0, width: 800, height: 600)
    webView.frame = frame
    let window = NSWindow(contentRect: frame, styleMask: [], backing: .buffered, defer: true)
    window.isReleasedWhenClosed = false
    window.contentView = webView
    #expect(await eventually { editor.seedRevision != nil })
    return (editor, window)
}

/// What a failed release says about the web view it was waiting for: which of the holds it was.
@MainActor
private struct Probe {
    private weak var webView: WKWebView?
    private(set) var found = false

    init() {}

    init(_ webView: WKWebView) {
        self.webView = webView
        found = true
    }

    var isFirstResponder: Bool {
        guard let webView, let window = webView.window else { return false }
        return window.firstResponder === webView
    }

    func report() {
        guard let webView else { return print("ComposerCloseReadTests: the web view was not found") }
        print(
            "ComposerCloseReadTests: still held; in a window: \(webView.window != nil), "
                + "first responder: \(isFirstResponder), loading: \(webView.isLoading), "
                + "page: \(webView.url?.lastPathComponent ?? "none")"
        )
    }
}

/// Whether `condition` holds within `bound`: for waiting on a composer to be ready, not on the
/// release under test.
@MainActor
private func eventually(
    within bound: Duration = .seconds(30),
    _ condition: () async -> Bool
) async -> Bool {
    let clock = ContinuousClock()
    let end = clock.now + bound
    while await !condition() {
        guard clock.now < end else { return false }
        try? await Task.sleep(for: .milliseconds(20))
    }
    return true
}

/// Runs `script` in the page and answers whether it returned `true`.
@MainActor
private func evaluate(_ script: String, in webView: WKWebView?) async -> Bool {
    guard let webView else { return false }
    return await withCheckedContinuation { done in
        webView.evaluateJavaScript(script) { value, _ in done.resume(returning: value as? Bool == true) }
    }
}

@MainActor
private func webViews(in view: NSView) -> [WKWebView] {
    view.subviews.flatMap { subview -> [WKWebView] in
        if let webView = subview as? WKWebView { return [webView] }
        return webViews(in: subview)
    }
}
#endif
