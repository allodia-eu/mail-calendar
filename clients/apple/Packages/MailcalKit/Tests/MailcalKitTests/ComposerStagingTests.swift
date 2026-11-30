// Where a composer's staged files live and when they go (`docs/sending.md`, rule 5): a directory
// per composer, deleted at once on Discard, and otherwise swept at the next launch.

import Foundation
import Testing

@testable import MailcalUI

@Suite struct ComposerStagingTests {
    private let later = Date().addingTimeInterval(60)

    private func makeRoot() throws -> URL {
        let root = FileManager.default.temporaryDirectory
            .appendingPathComponent("staging-test-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        return root
    }

    private func exists(_ url: URL) -> Bool { FileManager.default.fileExists(atPath: url.path) }

    /// A directory an earlier launch staged in: named as the app names one, no lock held.
    private func leftBehind(in root: URL) throws -> URL {
        let directory = root.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try Data("x".utf8).write(to: directory.appendingPathComponent("a.txt"))
        return directory
    }

    @Test func discardDeletesOnlyThatComposersDirectory() throws {
        let root = try makeRoot()
        defer { try? FileManager.default.removeItem(at: root) }
        let staging = ComposerStaging(root: root)
        let first = staging.newDirectory(for: "one")
        let second = staging.newDirectory(for: "two")
        staging.discard(composition: "one")
        #expect(!exists(first))
        #expect(exists(second))
    }

    @Test func closingWithoutDiscardingDeletesNothing() throws {
        let root = try makeRoot()
        defer { try? FileManager.default.removeItem(at: root) }
        let staging = ComposerStaging(root: root)
        let directory = staging.newDirectory(for: "one")
        staging.discard(composition: "other")
        #expect(exists(directory))
    }

    @Test func sweepDeletesDirectoriesNobodyHolds() throws {
        let root = try makeRoot()
        defer { try? FileManager.default.removeItem(at: root) }
        let dead = try leftBehind(in: root)
        #expect(ComposerStaging(root: root).sweep(before: later) == 1)
        #expect(!exists(dead))
    }

    @Test func sweepLeavesWhatItDoesNotNameAlone() throws {
        let root = try makeRoot()
        defer { try? FileManager.default.removeItem(at: root) }
        let foreign = root.appendingPathComponent("not-a-composer", isDirectory: true)
        try FileManager.default.createDirectory(at: foreign, withIntermediateDirectories: true)
        let file = root.appendingPathComponent("notes.txt")
        try Data("x".utf8).write(to: file)
        #expect(ComposerStaging(root: root).sweep(before: later) == 0)
        #expect(exists(foreign))
        #expect(exists(file))
    }

    @Test func sweepSkipsADirectoryAnotherInstanceHolds() throws {
        let root = try makeRoot()
        defer { try? FileManager.default.removeItem(at: root) }
        let other = ComposerStaging(root: root)
        let held = other.newDirectory(for: "one")
        // A second `ComposerStaging` over the same root stands for a second running copy: it
        // opens the lock file itself, so the lock refuses it as it would another process.
        #expect(ComposerStaging(root: root).sweep(before: later) == 0)
        #expect(exists(held))
    }

    @Test func sweepTakesADirectoryOnceItsHolderIsGone() throws {
        let root = try makeRoot()
        defer { try? FileManager.default.removeItem(at: root) }
        var other: ComposerStaging? = ComposerStaging(root: root)
        let directory = other!.newDirectory(for: "one")
        other = nil
        #expect(ComposerStaging(root: root).sweep(before: later) == 1)
        #expect(!exists(directory))
    }

    @Test func sweepSkipsDirectoriesMadeAfterItStarted() throws {
        let root = try makeRoot()
        defer { try? FileManager.default.removeItem(at: root) }
        let newer = try leftBehind(in: root)
        #expect(ComposerStaging(root: root).sweep(before: Date().addingTimeInterval(-60)) == 0)
        #expect(exists(newer))
    }
}
