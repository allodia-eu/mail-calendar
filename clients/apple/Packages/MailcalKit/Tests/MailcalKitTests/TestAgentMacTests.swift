// The macOS test agent (MailcalUI/TestAgent) where a window is not the one an element answers:
// a sheet, whose SwiftUI elements name the window it is attached to, and an open menu, drawn in a
// window of its own. The protocol is docs/test-agent.md.

#if DEBUG && os(macOS)
import AppKit
import Foundation
import SwiftUI
import Testing

@testable import MailcalUI

@MainActor
@Suite(.serialized)
struct TestAgentMacTests {
    private static var prepared = false

    init() {
        if !Self.prepared {
            AgentPlatform.prepare()
            Self.prepared = true
        }
    }

    private func ask(_ request: [String: Any]) async -> [String: Any] {
        let line = String(decoding: try! JSONSerialization.data(withJSONObject: request), as: UTF8.self)
        let reply = await AgentProtocol.handle(line)
        return try! JSONSerialization.jsonObject(with: Data(reply.utf8)) as! [String: Any]
    }

    /// The one element `filter` matches, on screen. The wait is the agent's own bound: a window
    /// just ordered front on a busy runner can take seconds to be read, and a match returns at once.
    private func only(_ filter: [String: Any]) async throws -> Int {
        let reply = await ask(["verb": "wait"].merging(filter) { $1 })
        let elements = reply["elements"] as? [[String: Any]] ?? []
        #expect(elements.count == 1, "\(filter) matched \(reply)")
        return try #require(elements.first?["h"] as? Int)
    }

    private func window(_ title: String, _ size: NSSize, _ view: some View) -> NSWindow {
        let window = NSWindow(
            contentRect: NSRect(origin: NSPoint(x: 600, y: 200), size: size),
            styleMask: [.titled], backing: .buffered, defer: false)
        window.title = title
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: view.frame(width: size.width, height: size.height))
        return window
    }

    /// A sheet taller than the window it is attached to, with a button at its foot: measured
    /// against that window, the button would lie below it and read as off screen.
    @Test func aButtonAtTheFootOfASheetIsMeasuredInTheSheet() async throws {
        let parent = window("Sheet parent", NSSize(width: 400, height: 200), Text("Behind"))
        let sheet = window(
            "", NSSize(width: 240, height: 480),
            VStack { Spacer(); Button("Keep the sheet") {} }.padding())
        parent.orderFront(nil)
        parent.beginSheet(sheet, completionHandler: nil)
        defer {
            parent.endSheet(sheet, returnCode: .cancel)
            parent.orderOut(nil)
        }
        try await Task.sleep(for: .milliseconds(500))

        let keep = try await only(["text": "Keep the sheet", "role": "AXButton"])
        let read = await ask(["verb": "read", "h": keep])
        #expect(read["showing"] as? Bool == true, "\(read)")
        let bounds = try #require(read["bounds"] as? [Int])
        #expect(bounds[0] + bounds[2] <= Int(sheet.frame.width), "\(bounds) in \(sheet.frame)")
        #expect(bounds[1] + bounds[3] <= Int(sheet.frame.height), "\(bounds) in \(sheet.frame)")
    }


    private final class Clicks: NSObject {
        var chosen: [String] = []
        @objc func choose(_ sender: NSMenuItem) { chosen.append(sender.title) }
    }

    /// An item of an open menu is chosen by activating its text, as a click on it does.
    ///
    /// The menu here is drawn as AppKit draws an open one, its items' texts in a window of their
    /// own above the others, and announced open as AppKit announces it: closing a menu AppKit
    /// opened ends the test run (docs/client-traps.md).
    @Test func anItemOfAnOpenMenuIsChosenByItsText() async throws {
        let clicks = Clicks()
        let menu = NSMenu()
        for title in ["Kind zero", "Kind one", "Kind none"] {
            let item = NSMenuItem(title: title, action: #selector(Clicks.choose), keyEquivalent: "")
            item.target = clicks
            menu.addItem(item)
        }
        menu.autoenablesItems = false
        menu.items[2].isEnabled = false
        let drawn = NSWindow(
            contentRect: NSRect(x: 600, y: 500, width: 160, height: 90),
            styleMask: [.borderless], backing: .buffered, defer: false)
        drawn.isReleasedWhenClosed = false
        drawn.level = .popUpMenu
        let texts = NSStackView(views: menu.items.map { NSTextField(labelWithString: $0.title) })
        texts.orientation = .vertical
        drawn.contentView = texts
        drawn.orderFront(nil)
        defer { drawn.orderOut(nil) }
        let center = NotificationCenter.default
        center.post(name: NSMenu.didBeginTrackingNotification, object: menu)

        let one = try await only(["text": "Kind one", "role": "AXStaticText"])
        #expect((await ask(["verb": "activate", "h": one]))["how"] as? String == "chosen")
        #expect(clicks.chosen == ["Kind one"])
        let none = try await only(["text": "Kind none", "role": "AXStaticText"])
        #expect((await ask(["verb": "activate", "h": none]))["code"] as? String == "disabled")
        #expect(clicks.chosen == ["Kind one"])

        center.post(name: NSMenu.didEndTrackingNotification, object: menu)
        #expect(AgentPlatform.openMenus.isEmpty)
        #expect((await ask(["verb": "activate", "h": one]))["how"] as? String != "chosen")
        #expect(clicks.chosen == ["Kind one"])
    }

    /// A pop-up or menu button built by SwiftUI is no `NSPopUpButton`: `select` says how to choose.
    @Test func aSwiftUIPickersMenuIsChosenThroughItsItems() async throws {
        let host = window(
            "Picker", NSSize(width: 240, height: 80),
            Picker("Kind", selection: .constant(0)) {
                Text("Kind zero").tag(0)
                Text("Kind one").tag(1)
            }.pickerStyle(.menu).accessibilityIdentifier("kind").padding())
        host.orderFront(nil)
        defer { host.orderOut(nil) }
        let kind = try await only(["id": "kind", "role": "AXPopUpButton"])
        let refused = await ask(["verb": "select", "h": kind, "index": 1])
        #expect(refused["code"] as? String == "not-selectable")
        #expect("\(refused["error"] ?? "")".contains("activate the item"), "\(refused)")
    }

    /// A recipient field's input is named by its label, as VoiceOver reads it, though its cell is
    /// AppKit's own.
    @Test func aRecipientFieldIsNamedByItsLabel() async throws {
        let host = window(
            "Recipients", NSSize(width: 320, height: 80),
            RecipientField(label: "Invite by email address", text: .constant("")).padding())
        host.orderFront(nil)
        defer { host.orderOut(nil) }
        _ = try await only(["text": "Invite by email address", "role": "AXTextField"])
    }
}
#endif
