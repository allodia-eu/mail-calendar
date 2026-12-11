// Asks before a window's own close goes through: the red button and ⌘W. SwiftUI offers no hook for
// it, so the window's delegate is wrapped: `windowShouldClose` asks first, and every other message
// goes on to the delegate SwiftUI installed.

#if os(macOS)
import AppKit
import SwiftUI

extension View {
    /// Asks `shouldClose` before this view's window closes; `false` keeps it open.
    func windowCloseGuard(_ shouldClose: @escaping () -> Bool) -> some View {
        background(WindowCloseGuard(shouldClose: shouldClose))
    }
}

private struct WindowCloseGuard: NSViewRepresentable {
    let shouldClose: () -> Bool

    func makeCoordinator() -> Coordinator { Coordinator(shouldClose: shouldClose) }

    func makeNSView(context: Context) -> NSView {
        let view = Probe()
        view.coordinator = context.coordinator
        return view
    }

    func updateNSView(_ nsView: NSView, context: Context) {
        context.coordinator.shouldClose = shouldClose
    }

    static func dismantleNSView(_ nsView: NSView, coordinator: Coordinator) {
        coordinator.detach()
    }

    /// Hears which window it was put in.
    final class Probe: NSView {
        weak var coordinator: Coordinator?

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            coordinator?.attach(window)
        }
    }

    @MainActor
    final class Coordinator: NSObject, NSWindowDelegate {
        var shouldClose: () -> Bool
        /// The delegate SwiftUI installed, which hears everything but the question.
        nonisolated(unsafe) private weak var wrapped: NSWindowDelegate?
        private weak var window: NSWindow?

        init(shouldClose: @escaping () -> Bool) {
            self.shouldClose = shouldClose
        }

        func attach(_ window: NSWindow?) {
            guard let window, window.delegate !== self else { return }
            wrapped = window.delegate
            self.window = window
            window.delegate = self
        }

        func detach() {
            if window?.delegate === self { window?.delegate = wrapped }
        }

        func windowShouldClose(_ sender: NSWindow) -> Bool {
            shouldClose() && (wrapped?.windowShouldClose?(sender) ?? true)
        }

        nonisolated override func responds(to selector: Selector!) -> Bool {
            super.responds(to: selector) || (wrapped?.responds(to: selector) ?? false)
        }

        nonisolated override func forwardingTarget(for selector: Selector!) -> Any? {
            wrapped?.responds(to: selector) == true ? wrapped : nil
        }
    }
}
#endif
