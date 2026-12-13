// Forwards the core's log records to the unified logging system and the diagnostic file.
// Split out of MailcalModel.swift to keep that file under 500 lines.

import MailcalBindings
import os

/// Forwards the Rust core's log records (over the FFI `Logger` port) to the unified logging
/// system, so every layer, the shared Rust core, the bindings, and this host, lands in one
/// stream (viewable in Console.app, or `log stream --predicate
/// 'subsystem == "eu.allodia.mailcal"'`). The Apple counterpart of the Windows file Log
/// and Android's android.util.Log forwarders. The core gates by level before crossing the
/// FFI, and its messages carry no sensitive content, so they are logged `.public`.
final class CoreLogger: MailcalBindings.Logger {
    private let osLog = os.Logger(subsystem: Brand.appID, category: "core")
    func log(level: LogLevel, target: String, message: String) {
        let line = "[\(target)] \(message)"
        switch level {
        case .error: osLog.error("\(line, privacy: .public)")
        case .warn: osLog.notice("\(line, privacy: .public)")
        case .info: osLog.info("\(line, privacy: .public)")
        case .debug, .trace: osLog.debug("\(line, privacy: .public)")
        }
        // Also tee to a file, so diagnostics survive a force-quit (e.g. a hang) and are easy
        // to grab; FileLog picks the platform-appropriate Apple data directory.
        let levelText: String
        switch level {
        case .error: levelText = "ERROR"
        case .warn: levelText = "WARN"
        case .info: levelText = "INFO"
        case .debug: levelText = "DEBUG"
        case .trace: levelText = "TRACE"
        }
        FileLog.shared.append(level: levelText, target: target, message: message)
    }
}
