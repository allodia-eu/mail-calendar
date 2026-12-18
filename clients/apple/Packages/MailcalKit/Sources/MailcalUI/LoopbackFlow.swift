// A one-shot loopback redirect listener for a sign-in whose provider returns to
// `http://127.0.0.1:<port>/`: Google's Desktop client on the Mac, and Zoom on every Apple
// platform, at its `/zoom` path there. `redirectURI()` binds an `NWListener` to an ephemeral port
// on **127.0.0.1 only** (never a routable interface, so the listener is unreachable off-box) and
// returns `http://127.0.0.1:<port>/`; `awaitRedirect` waits for the redirect GET, answering it
// with a small "you can close this tab" page and any other request with a 400. Once the wait is
// over the port keeps answering for `lingering`, so a browser that comes back late reads a page
// rather than a refused connection. Neither provider registers the port. A public client, no
// secret; PKCE (owned by the core) protects the exchange. The Mac App Store build needs
// `com.apple.security.network.server` for the bind (AllodiaMail.appstore.entitlements); iOS
// needs no grant, and a loopback address is outside its local network privacy.

import Foundation
import MailcalBindings
import Network

@MainActor
final class LoopbackFlow {
    /// The sign-in it is for, as the diagnostic log names it.
    let route: String
    private var listener: NWListener?
    private var port: UInt16 = 0
    private var readyContinuation: CheckedContinuation<String, Error>?
    private var callbackContinuation: CheckedContinuation<String, Error>?
    private var didFinish = false

    init(route: String) {
        self.route = route
    }

    /// Binds the loopback listener and returns the redirect URI once it is ready.
    func redirectURI() async throws -> String {
        let parameters = NWParameters.tcp
        parameters.allowLocalEndpointReuse = true
        // Bind to loopback only (not every interface), matching the Windows 127.0.0.1 HttpListener
        // posture; port `.any` lets the OS pick a free ephemeral port, read back once `.ready`.
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        let listener = try NWListener(using: parameters)
        self.listener = listener
        listener.stateUpdateHandler = { [weak self] state in
            Task { @MainActor in self?.handle(state: state) }
        }
        listener.newConnectionHandler = { [weak self] connection in
            Task { @MainActor in self?.handle(connection: connection) }
        }
        return try await withCheckedThrowingContinuation { continuation in
            self.readyContinuation = continuation
            listener.start(queue: .main)
        }
    }

    /// Awaits the redirect on the bound port, calling `open` once the wait is in place, so a
    /// redirect that arrives at once still has somewhere to land.
    func awaitRedirect(opening open: () -> Void) async throws -> String {
        // A flow already cancelled or finished resumes nothing again, so a wait begun after it
        // would never end.
        guard !didFinish else { throw GoogleSignInError.cancelled }
        return try await withCheckedThrowingContinuation { continuation in
            self.callbackContinuation = continuation
            open()
        }
    }

    /// Ends the wait: the sign-in no longer waits on this port. `awaitRedirect` then throws
    /// `GoogleSignInError.cancelled`.
    func cancel() {
        guard !didFinish else { return }
        logBrowserSignIn(route, "the sign-in stopped waiting for the redirect")
        fail(GoogleSignInError.cancelled)
    }

    private func handle(state: NWListener.State) {
        switch state {
        case .ready:
            // A listener that reports ready without a port has nothing to hand the provider. Returning
            // here would leave `redirectURI()` awaiting a continuation nobody resumes, so the
            // setup sheet spins for the rest of the session with no error and no log line.
            guard let assigned = listener?.port?.rawValue else {
                logBrowserSignIn(route, "the redirect listener came up without an address")
                fail(GoogleSignInError.couldNotStart)
                return
            }
            port = assigned
            logBrowserSignIn(route, "waiting for the redirect on 127.0.0.1:\(assigned)")
            readyContinuation?.resume(returning: "http://127.0.0.1:\(assigned)/")
            readyContinuation = nil
        case let .failed(error):
            // A sandboxed build without `com.apple.security.network.server` arrives here rather
            // than at the constructor, since the bind is asynchronous, so this is the only line
            // that carries the cause; every line before it reads like a healthy sign-in.
            logBrowserSignIn(route, "could not wait for the redirect (\(error))")
            fail(error)
        default:
            break
        }
    }

    private func handle(connection: NWConnection) {
        connection.start(queue: .main)
        receive(on: connection, head: Data())
    }

    /// Reads until the request head ends (a blank line), so a request line the browser wrote in
    /// pieces is read whole.
    private func receive(on connection: NWConnection, head: Data) {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 16 * 1024) { [weak self] data, _, isComplete, error in
            Task { @MainActor in
                var head = head
                if let data { head.append(data) }
                let ended = head.range(of: Data("\r\n\r\n".utf8)) != nil
                if ended || isComplete || error != nil || head.count >= 16 * 1024 {
                    self?.handle(connection: connection, head: head)
                } else {
                    self?.receive(on: connection, head: head)
                }
            }
        }
    }

    /// Takes the redirect and answers anything else the browser asks this port for, such as
    /// `/favicon.ico`, with a 400 while it keeps waiting: the first request is not always the
    /// redirect, and taking it fails a sign-in the person completed.
    private func handle(connection: NWConnection, head: Data) {
        guard !didFinish else {
            connection.cancel()
            return
        }
        guard let request = String(data: head, encoding: .utf8),
              let target = Self.requestTarget(request)
        else {
            // A connection opened ahead of time and closed unused, or one that broke off.
            connection.cancel()
            return
        }
        guard isOauthCallback(target: target) else {
            let path = target.prefix { $0 != "?" && $0 != "#" }.prefix(64)
            logBrowserSignIn(route, "answered a request for \(path) that was not the redirect")
            Self.write(status: "400 Bad Request", page: "Bad request", to: connection)
            return
        }
        logBrowserSignIn(route, "the browser came back with the redirect")
        // Reconstruct the full callback URL the core validates (state) and exchanges (code):
        // http://127.0.0.1:<port>/?code=...&state=...&scope=...
        let callbackURL = "http://127.0.0.1:\(port)\(target)"
        writeClosePage(to: connection)
        finish(callbackURL: callbackURL)
    }

    /// Extracts the request target ("/?code=...") from an HTTP request's start line
    /// ("GET /?code=... HTTP/1.1"). Returns nil if the start line is malformed.
    static func requestTarget(_ request: String) -> String? {
        guard let startLine = request.split(whereSeparator: \.isNewline).first else { return nil }
        let fields = startLine.split(separator: " ")
        guard fields.count >= 2 else { return nil }
        return String(fields[1])
    }

    private func writeClosePage(to connection: NWConnection) {
        Self.write(status: "200 OK", page: Self.page(L10n.sign_in_page_done()), to: connection)
    }

    /// A self-contained page saying `message`, with no external assets so it renders offline.
    /// The message is the catalog's and carries the app's name, so it is escaped as text.
    nonisolated static func page(_ message: String) -> String {
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>\(escaped(L10n.app_title()))</title>"
            + "</head><body style=\"font-family: system-ui, sans-serif; text-align: center; padding: 3rem;\">"
            + "<p>\(escaped(message))</p></body></html>"
    }

    nonisolated private static func escaped(_ text: String) -> String {
        text.replacingOccurrences(of: "&", with: "&amp;")
            .replacingOccurrences(of: "<", with: "&lt;")
            .replacingOccurrences(of: ">", with: "&gt;")
    }

    nonisolated private static func write(status: String, page: String, to connection: NWConnection) {
        let response = "HTTP/1.1 \(status)\r\n"
            + "Content-Type: text/html; charset=utf-8\r\n"
            + "Content-Length: \(page.utf8.count)\r\n"
            + "Connection: close\r\n\r\n"
            + page
        connection.send(content: Data(response.utf8), completion: .contentProcessed { _ in
            connection.cancel()
        })
    }

    /// How long the port keeps answering once the wait is over.
    static let lingering: Duration = .seconds(180)

    /// Keeps the port answering with `message` for a while once the wait is over, so a browser
    /// that comes back late (a sign-in cancelled, superseded or finished, or a tab reloaded) reads
    /// what happened rather than a refused connection.
    private func linger(saying message: String) {
        guard let listener else { return }
        self.listener = nil
        let page = Self.page(message)
        listener.newConnectionHandler = { connection in
            connection.start(queue: .main)
            connection.receive(minimumIncompleteLength: 1, maximumLength: 16 * 1024) { _, _, _, _ in
                Self.write(status: "200 OK", page: page, to: connection)
            }
        }
        Task {
            try? await Task.sleep(for: Self.lingering)
            listener.cancel()
        }
    }

    private func finish(callbackURL: String) {
        guard !didFinish else { return }
        didFinish = true
        callbackContinuation?.resume(returning: callbackURL)
        callbackContinuation = nil
        linger(saying: L10n.sign_in_page_done())
    }

    func fail(_ error: Error) {
        guard !didFinish else { return }
        didFinish = true
        readyContinuation?.resume(throwing: error)
        readyContinuation = nil
        callbackContinuation?.resume(throwing: error)
        callbackContinuation = nil
        linger(saying: L10n.sign_in_page_ended())
    }
}
