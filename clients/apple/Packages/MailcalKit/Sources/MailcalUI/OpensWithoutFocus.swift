// A Mac window whose first field should not hold the keyboard when it opens. AppKit gives the
// first key view focus as a window first becomes key, so a date picker there opens with its day
// selected. This takes that focus away once, after the window became key; Tab still moves into
// the fields in order.

#if os(macOS)
import AppKit
#endif
import SwiftUI

extension View {
    /// Opens this view's window with nothing focused.
    func opensWithoutFocus() -> some View {
        #if os(macOS)
            background(OpensWithoutFocus())
        #else
            self
        #endif
    }
}

#if os(macOS)
private struct OpensWithoutFocus: NSViewRepresentable {
    func makeNSView(context: Context) -> NSView { Probe() }
    func updateNSView(_ nsView: NSView, context: Context) {}

    final class Probe: NSView {
        private var observer: NSObjectProtocol?
        private var done = false

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            guard !done, observer == nil, let window else { return }
            if window.isKeyWindow {
                clearLater()
                return
            }
            observer = NotificationCenter.default.addObserver(
                forName: NSWindow.didBecomeKeyNotification, object: window, queue: .main
            ) { [weak self] _ in
                MainActor.assumeIsolated { self?.clearLater() }
            }
        }

        /// On the next turn, after AppKit and SwiftUI have placed their own focus.
        private func clearLater() {
            done = true
            if let observer { NotificationCenter.default.removeObserver(observer) }
            observer = nil
            DispatchQueue.main.async { [weak self] in
                self?.window?.makeFirstResponder(nil)
            }
        }
    }
}
#endif
