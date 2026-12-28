// What a mail list costs crossing from the core into Swift, in numbers: the whole list, a window of
// its rows, and the changes to a window already held. A measurement, on a branch that ships nothing.
//
// `MAILCAL_LIST_CROSSING=1` at launch, in any build, times the case `MAILCAL_LIST_CROSSING_CASE` names
// instead of opening the accounts, adds to `list-crossing.jsonl` beside `mailcal.log` and exits. One
// case a launch, so that no other case warms its first call. Judge a Release build on a release core
// only.
//
// Each line is one call, in the fields `scripts/dev/list-crossing.py sum` reads. `paced` leaves 250 ms
// between calls, as the core does between two list signals; otherwise nothing separates them. Swift
// counts neither bytes nor collections, so both are 0 and mean nothing.
// A sample runs from the call until Swift holds the values; the list shown before stays alive
// throughout and is freed after it. The held rows the changes apply to are copied before the clock
// starts.

import Foundation
import MailcalBindings
#if os(iOS)
    import UIKit
#endif

@MainActor
enum ListCrossingTrace {
    static let on = ProcessInfo.processInfo.environment["MAILCAL_LIST_CROSSING"] == "1"

    private struct Probe {
        let call: String
        let measure: @MainActor () -> Double
    }

    private struct Sample: Encodable {
        var process = ProcessInfo.processInfo.processIdentifier
        let `case`: String
        let call: String
        let paced: Bool
        let round: Int
        let us: Double
        var bytes = 0
        var collections = 0
    }

    static func run() async {
        // Neither App Nap nor the phone's auto-lock may slow or end a run of several minutes.
        let activity = ProcessInfo.processInfo.beginActivity(
            options: [.userInitiated, .idleDisplaySleepDisabled], reason: "timing the mail list")
        defer { ProcessInfo.processInfo.endActivity(activity) }
        #if os(iOS)
            UIApplication.shared.isIdleTimerDisabled = true
            UIDevice.current.isBatteryMonitoringEnabled = true
            logConditions()
        #endif
        let output = FileLog.shared.fileURL
            .deletingLastPathComponent().appendingPathComponent("list-crossing.jsonl")
        do {
            let lines = try await measure()
            if !FileManager.default.fileExists(atPath: output.path) { try Data().write(to: output) }
            let file = try FileHandle(forWritingTo: output)
            try file.seekToEnd()
            try file.write(contentsOf: Data((lines.joined(separator: "\n") + "\n").utf8))
            #if os(iOS)
                logConditions()
            #endif
            finish("INFO", "list crossing: done, \(lines.count) lines")
            exit(0)
        } catch {
            finish("ERROR", "list crossing: failed, \(error)")
            exit(1)
        }
    }

    #if os(iOS)
        /// What can slow a phone, before and after the calls.
        private static func logConditions() {
            let device = UIDevice.current
            let power = ["unknown", "unplugged", "charging", "full"][device.batteryState.rawValue]
            let info = ProcessInfo.processInfo
            finish(
                "INFO",
                "list crossing: battery \(power) at \(Int(device.batteryLevel * 100))%, low power mode "
                    + "\(info.isLowPowerModeEnabled), thermal state \(info.thermalState.rawValue), "
                    + "display up to \(UIScreen.main.maximumFramesPerSecond) Hz")
        }
    #endif

    private static func finish(_ level: String, _ message: String) {
        FileLog.shared.appendNow(level: level, target: "apple-ui", message: message)
    }

    private static func measure() async throws -> [String] {
        let cases: [String: CrossingCase] = [
            "Sync": .sync, "OneFlag": .oneFlag, "SyncOf500": .syncOf500,
            "SyncWithoutLong": .syncWithoutLong,
        ]
        let name = ProcessInfo.processInfo.environment["MAILCAL_LIST_CROSSING_CASE"] ?? "Sync"
        guard let which = cases[name] else { throw CocoaError(.keyValueValidation) }
        let lists = try await Task.detached {
            let seed = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
            try FileManager.default.createDirectory(at: seed, withIntermediateDirectories: true)
            defer { try? FileManager.default.removeItem(at: seed) }
            return try ListCrossing(dir: seed.path)
        }.value
        let ready = lists.prepare(which: which)
        let probes = Self.probes(ready)
        // Let the window settle, so the first call does not compete with the launch.
        try await Task.sleep(for: .seconds(3))
        var samples: [Sample] = []
        for (paced, rounds) in [(true, 40), (false, 200)] {
            for round in 0 ..< rounds {
                for probe in probes.shuffled() {
                    if paced { try await Task.sleep(for: .milliseconds(250)) }
                    let us = probe.measure()
                    samples.append(
                        Sample(case: name, call: probe.call, paced: paced, round: round, us: us))
                }
            }
        }
        // Last, because it makes the calls the first samples are the first of.
        var made = ready.held().rows
        apply(ready.changes().ops, to: &made)
        precondition(made == ready.window().rows, "\(name): the changes made another list")
        for round in 0 ..< 20 {
            let us = Double(ready.diffNanos()) / 1000
            samples.append(Sample(case: name, call: "diff", paced: false, round: round, us: us))
        }
        return try samples.map { String(decoding: try JSONEncoder().encode($0), as: UTF8.self) }
    }

    private static func probes(_ lists: ListCrossingCase) -> [Probe] {
        let held = lists.held().rows
        var rows: [SnapshotRow] = []
        return [
            Probe(call: "whole", measure: timed(lists.whole)),
            Probe(call: "pane", measure: timed(lists.wholeWithoutRows)),
            Probe(call: "window", measure: timed(lists.window)),
            // `map`, because an assignment would share the array and copy it at the first change.
            Probe(call: "changes", measure: timed(after: { rows = held.map { $0 } }) {
                apply(lists.changes().ops, to: &rows)
                return rows
            }),
        ]
    }

    /// Times one `read` in microseconds, holding what the one before it returned until it is done.
    private static func timed<Value>(
        after prepare: @escaping () -> Void = {}, _ read: @escaping () -> Value
    ) -> @MainActor () -> Double {
        // Empty until the first timed call, which is then the first of its kind in the process.
        var shown: Value?
        return {
            prepare()
            let start = DispatchTime.now().uptimeNanoseconds
            let next = read()
            let end = DispatchTime.now().uptimeNanoseconds
            withExtendedLifetime(shown) {}
            shown = next
            return Double(end - start) / 1000
        }
    }

    private static func apply(_ ops: [ListOp], to rows: inout [SnapshotRow]) {
        for op in ops {
            switch op {
            case let .remove(at): rows.remove(at: Int(at))
            case let .insert(at, row): rows.insert(row, at: Int(at))
            case let .replace(at, row): rows[Int(at)] = row
            }
        }
    }
}
