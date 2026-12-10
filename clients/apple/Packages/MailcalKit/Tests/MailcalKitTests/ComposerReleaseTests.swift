// An editor's web view exists only while the editor is on screen, and once.
//
// Each web view is a WebContent process of its own once it loads, so one built and kept for
// nothing is a process left running for the rest of the session: visible in Activity Monitor and
// nowhere in the UI. Nothing on screen tells a composer that built one web view from one that built
// five, which is why it is asserted here.
//
// A reading window's web view is the same kind of process, so its window has to let go of it, and
// of itself, once closed (docs/reading-window.md).
//
// The rule list each editor installs is the same kind of leak at a smaller size: every compile
// writes a new file and keeps it mapped, so it is compiled once and shared.

import MailcalBindings
import Testing

@testable import MailcalUI

#if os(macOS)
import AppKit
import SwiftUI
import WebKit

@MainActor
@Suite struct ComposerReleaseTests {

    @Test func buildingAnEditorBuildsNoWebView() {
        // SwiftUI runs a view's initialiser on every render of its parent and keeps the first
        // `@State` value, so each composer's initialiser builds an editor that is thrown away.
        // Building one has to cost nothing.
        #expect(RichComposerEditor().host.webView == nil)
        #expect(SignatureEditor().host.webView == nil)
    }

    @Test func mountingBuildsTheWebViewOnce() {
        let composer = RichComposerEditor()
        let first = composer.mount()
        #expect(composer.mount() === first)
        #expect(composer.host.webView === first)

        let signature = SignatureEditor()
        #expect(signature.mount() === signature.mount())
    }

    @Test func aComposerShowsOneWebViewHoweverOftenItsParentRenders() async {
        let renders = RenderCount()
        let frame = NSRect(x: 0, y: 0, width: 800, height: 600)
        let host = NSHostingView(rootView: RerenderingParent(renders: renders))
        host.frame = frame
        let window = NSWindow(contentRect: frame, styleMask: [], backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        window.contentView = host
        for _ in 0..<5 {
            renders.value += 1
            host.layoutSubtreeIfNeeded()
            await Task.yield()
        }
        #expect(webViews(in: host).count == 1)
        window.contentView = nil
        window.close()
    }

    @Test(arguments: ComposerOnScreen.Kind.allCases)
    func aClosedComposerReleasesItsWebView(kind: ComposerOnScreen.Kind) async {
        // The whole composer, as the mailbox shows it: its own state behind every binding, the drop
        // handler, the link dialog and draft saving all attached, and two accounts so From is a
        // pop-up button. Anything among them that keeps the editor alive keeps this web view, and
        // its WebContent process, alive with it.
        let released = ReleaseWatch()
        let presence = Presence()
        let frame = NSRect(x: 0, y: 0, width: 800, height: 600)
        let host = NSHostingView(rootView: ComposerOnScreen(presence: presence, kind: kind))
        host.frame = frame
        let window = NSWindow(contentRect: frame, styleMask: [], backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        window.contentView = host
        host.layoutSubtreeIfNeeded()
        await Task.yield()
        // Watched, not held: a reference kept here would be the leak under test.
        let webViewFound = webViews(in: host).first.map { released.watch($0) } != nil
        #expect(webViewFound)

        presence.shown = false
        host.layoutSubtreeIfNeeded()
        // Leaving runs the draft's close in a task of its own, which holds the editor until it has
        // read the body, so the release is awaited, not looked for once.
        #expect(await released.allReleased())
        window.contentView = nil
        window.close()
    }

    @Test func aClosedReadingWindowReleasesItsWebViewAndItsView() async {
        // The window as the app's scene builds it, with a body in its slot so the web view loads a
        // document. Closing the window takes its hosting view away; anything that keeps the view
        // alive keeps the web view, and its WebContent process, alive with it.
        let released = ReleaseWatch()
        var found = false
        let session = AppSession()
        let opened = OpenedMessage(
            account: "acct-1", key: "m1", subject: "A subject", from: "Alice <alice@example.test>",
            avatar: releaseAvatar, date: "12 September 2026"
        )
        session.model.openReadingWindow(opened)
        let id = MailboxModel.readingWindowID(account: "acct-1", key: "m1")
        session.model.readingWindows[id]?.body = ReadingSnapshot(
            key: "m1", from: opened.from, avatar: releaseAvatar, to: "", cc: "", bcc: "",
            html: "<p>Body</p>", plain: nil, hasRemoteImages: false, loadError: false,
            attachments: [], invitation: nil, pending: false
        )

        let frame = NSRect(x: 0, y: 0, width: 800, height: 600)
        let window = NSWindow(contentRect: frame, styleMask: [], backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        do {
            let host = NSHostingView(
                rootView: ReadingWindow(session: session, window: ReadingWindowID(account: "acct-1", key: "m1")))
            host.frame = frame
            window.contentView = host
            host.layoutSubtreeIfNeeded()
            await Task.yield()
            released.watch(host)
            if let webView = webViews(in: host).first {
                released.watch(webView)
                found = true
            }
        }
        #expect(found)

        window.contentView = nil
        window.close()
        #expect(await released.allReleased())
        // The close told the model, which forgets the header and asks the core to drop the body.
        #expect(session.model.readingWindows[id] == nil)
    }

    @Test func theRuleListIsCompiledAndShared() async {
        let first = await compiledRuleList()
        let second = await compiledRuleList()
        #expect(first != nil)
        #expect(first === second)
    }

    private func compiledRuleList() async -> WKContentRuleList? {
        await withCheckedContinuation { done in
            ComposerRemoteBlock.ruleList { done.resume(returning: $0) }
        }
    }

    private func webViews(in view: NSView) -> [WKWebView] {
        view.subviews.flatMap { subview -> [WKWebView] in
            if let webView = subview as? WKWebView { return [webView] }
            return webViews(in: subview)
        }
    }
}

private let releaseAvatar = Avatar(
    initials: "AL",
    light: Swatch(background: "#4C6EF5", text: "#FFFFFF", border: "#3B5BDB"),
    dark: Swatch(background: "#4C6EF5", text: "#FFFFFF", border: "#3B5BDB"),
    imagePath: nil
)

/// A count the parent below re-renders on.
@MainActor
@Observable
private final class RenderCount {
    var value = 0
}

/// Whether the composer below is on screen.
@MainActor
@Observable
final class Presence {
    var shown = true
}

/// What a composer that went did with its composition: saved it as a draft, or closed it. Written
/// by the draft verbs, which the composer calls on the main thread.
final class DraftedOnLeaving: @unchecked Sendable {
    var saved = 0
    var closed = 0
}

/// The composer as a host shows it, with draft saving on, until `presence` says otherwise.
struct ComposerOnScreen: View {
    /// Which of the composer's optional controls it shows.
    enum Kind: CaseIterable {
        /// A new message: From, recipients, subject and the editor.
        case new
        /// A new message with a signature library, and one assigned to the sending account.
        case signed
        /// A reply carrying a quote, with the per-message quote-style picker.
        case reply
    }

    let presence: Presence
    let kind: Kind
    var drafted = DraftedOnLeaving()

    var body: some View {
        if presence.shown {
            RichComposeView(
                title: "New Message",
                mode: kind == .reply ? .reply : .new,
                accounts: [
                    AccountRow(id: "work", email: "work@example.test", name: "", expanded: true),
                    AccountRow(id: "home", email: "home@example.test", name: "", expanded: true),
                ],
                initialFrom: "work",
                initialTo: kind == .reply ? "sender@example.test" : "",
                opensInBody: kind == .reply,
                composition: "c-release",
                quote: kind == .reply ? "<p>Earlier</p>" : nil,
                quoteStylePerMessage: kind == .reply,
                signatures: kind == .signed ? Self.signatures : nil,
                drafts: ComposerDrafts(
                    save: { _, _, _, _, _ in },
                    leave: { [drafted] _, _, _, _, _ in drafted.saved += 1 },
                    discard: { _ in },
                    close: { [drafted] _ in drafted.closed += 1 },
                    status: { _ in .idle },
                    isStored: { _ in false },
                    version: 0
                ),
                files: noFiles,
                send: { _ in true },
                cancel: {}
            )
        }
    }

    private static let signature = SignatureBody(id: "s1", bodyHtml: "<p>Regards</p>", bodyPlain: "Regards")
    private static let signatures = ComposerSignatures(
        library: [
            SignatureEntry(
                id: "s1", name: "Work", edit: ControlState(enabled: true, running: false),
                delete: ControlState(enabled: true, running: false))
        ],
        forAccount: { _, _ in signature },
        byId: { _ in signature }
    )
}

/// File verbs over an empty list: these tests are about the composer's lifetime, not its files.
@MainActor private let noFiles = ComposerFileVerbs(
    read: { _ in MailboxModel.noComposerFiles },
    begin: { _ in MailboxModel.noComposerFiles },
    finish: { @MainActor _, _ in MailboxModel.noComposerFiles },
    remove: { _, _ in MailboxModel.noComposerFiles }
)

/// A parent that builds the composer afresh on every render, as the mailbox does.
private struct RerenderingParent: View {
    let renders: RenderCount

    var body: some View {
        VStack {
            Text("\(renders.value)")
            RichComposeView(
                title: "New Message", composition: "c-render", files: noFiles,
                send: { _ in true }, cancel: {}
            )
        }
    }
}
#endif
