// What a mail list costs crossing from the core into Swift, in numbers: the whole list, a window of
// its rows, and the changes to a window already held. A measurement, on a branch that ships nothing.
//
// `MAILCAL_LIST_CROSSING=1` at launch, in any build, runs it instead of opening the accounts, writes
// `list-crossing.jsonl` beside `mailcal.log` and exits. Judge a Release build on a release core only.
//
// Each line is one case, one call and one pace, in microseconds, with every sample in call order.
// `paced` leaves 250 ms between calls, as the core does between two list signals; `tight` leaves
// none. A sample runs from the call until Swift holds the values; the list shown before stays alive
// throughout and is freed after it. So `changes` includes copying the held array once, which is
// what replacing rows costs while the view still holds the previous ones.

import Foundation
import MailcalBindings
#if os(iOS)
    import UIKit
#endif

@MainActor
enum ListCrossingTrace {
    static let on = ProcessInfo.processInfo.environment["MAILCAL_LIST_CROSSING"] == "1"

    private struct Probe {
        let name: String
        let call: String
        let measure: @MainActor () -> Double
        var samples: [Double] = []
    }

    static func run() async {
        // Neither App Nap nor the phone's auto-lock may slow or end a run of several minutes.
        let activity = ProcessInfo.processInfo.beginActivity(
            options: [.userInitiated, .idleDisplaySleepDisabled], reason: "timing the mail list")
        defer { ProcessInfo.processInfo.endActivity(activity) }
        #if os(iOS)
            UIApplication.shared.isIdleTimerDisabled = true
        #endif
        let output = FileLog.shared.fileURL
            .deletingLastPathComponent().appendingPathComponent("list-crossing.jsonl")
        try? FileManager.default.removeItem(at: output)
        do {
            let lines = try await measure()
            try Data((lines.joined(separator: "\n") + "\n").utf8).write(to: output)
            finish("INFO", "list crossing: done, \(lines.count) lines")
            exit(0)
        } catch {
            finish("ERROR", "list crossing: failed, \(error)")
            exit(1)
        }
    }

    private static func finish(_ level: String, _ message: String) {
        FileLog.shared.appendNow(level: level, target: "apple-ui", message: message)
    }

    private static func measure() async throws -> [String] {
        let lists = try await Task.detached {
            let seed = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
            try FileManager.default.createDirectory(at: seed, withIntermediateDirectories: true)
            defer { try? FileManager.default.removeItem(at: seed) }
            return try ListCrossing(dir: seed.path)
        }.value
        let cases: [(String, CrossingCase)] = [
            ("Sync", .sync), ("OneFlag", .oneFlag), ("SyncOf500", .syncOf500),
            ("SyncWithoutLong", .syncWithoutLong),
        ]
        let ready = cases.map { ($0.0, lists.prepare(which: $0.1)) }
        let fresh = ready.flatMap(probes)
        // Let the window settle, so the first call does not compete with the launch.
        try await Task.sleep(for: .seconds(3))
        var lines: [String] = []
        for (pace, rounds) in [("paced", 80), ("tight", 200)] {
            var probes = fresh
            for _ in 0 ..< rounds {
                for index in probes.indices.shuffled() {
                    if pace == "paced" { try await Task.sleep(for: .milliseconds(250)) }
                    probes[index].samples.append(probes[index].measure())
                }
            }
            lines += try probes.map { try line($0, pace) }
        }
        // Last, because it makes the calls the first samples are the first of.
        for (name, lists) in ready {
            let made = applied(lists.changes().ops, to: lists.held().rows)
            precondition(made == lists.window().rows, "\(name): the changes made another list")
        }
        return lines
    }

    private static func probes(_ name: String, _ lists: ListCrossingCase) -> [Probe] {
        let held = lists.held().rows
        return [
            Probe(name: name, call: "whole", measure: timed(lists.whole)),
            Probe(name: name, call: "wholeWithoutRows", measure: timed(lists.wholeWithoutRows)),
            Probe(name: name, call: "window", measure: timed(lists.window)),
            Probe(name: name, call: "changes", measure: timed { applied(lists.changes().ops, to: held) }),
        ]
    }

    /// Times one `read` in microseconds, holding what the one before it returned until it is done.
    private static func timed<Value>(_ read: @escaping () -> Value) -> @MainActor () -> Double {
        // Empty until the first timed call, which is then the first of its kind in the process.
        var shown: Value?
        return {
            let start = DispatchTime.now().uptimeNanoseconds
            let next = read()
            let end = DispatchTime.now().uptimeNanoseconds
            withExtendedLifetime(shown) {}
            shown = next
            return Double(end - start) / 1000
        }
    }

    private static func applied(_ ops: [ListOp], to held: [SnapshotRow]) -> [SnapshotRow] {
        var rows = held
        for op in ops {
            switch op {
            case let .remove(at): rows.remove(at: Int(at))
            case let .insert(at, row): rows.insert(row, at: Int(at))
            case let .replace(at, row): rows[Int(at)] = row
            }
        }
        return rows
    }

    private static func line(_ probe: Probe, _ pace: String) throws -> String {
        func summary(_ samples: some Collection<Double>) -> [String: Double] {
            let sorted = samples.sorted()
            func at(_ quantile: Double) -> Double {
                sorted[Int((Double(sorted.count - 1) * quantile).rounded())]
            }
            return ["n": Double(sorted.count), "median": at(0.5), "p95": at(0.95), "min": at(0), "max": at(1)]
        }
        let fields: [String: Any] = [
            "case": probe.name, "call": probe.call, "pace": pace, "first": probe.samples[0],
            "first20": summary(probe.samples.prefix(20)), "warm": summary(probe.samples.dropFirst(20)),
            "samples": probe.samples,
        ]
        let json = try JSONSerialization.data(withJSONObject: fields, options: .sortedKeys)
        return String(decoding: json, as: UTF8.self)
    }
}
