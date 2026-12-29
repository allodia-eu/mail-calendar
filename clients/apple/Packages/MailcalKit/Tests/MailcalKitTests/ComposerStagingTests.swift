// Where a composer's staged files live and when they go (`docs/sending.md`, rule 5): a directory
// per composer under one of this process's own, deleted at once on Discard, and otherwise swept at
// the next launch once no running copy holds it.

import Foundation
import Testing

@testable import MailcalUI

@Suite(.serialized) struct ComposerStagingTests {
    private let later = Date().addingTimeInterval(60)

    private func makeRoot() throws -> URL {
        let root = FileManager.default.temporaryDirectory
            .appendingPathComponent("staging-test-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        return root
    }

    private func exists(_ url: URL) -> Bool { FileManager.default.fileExists(atPath: url.path) }

    /// What the core does with a directory it was handed: makes it, and writes a file into it.
    private func stage(_ directory: URL) throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try Data("x".utf8).write(to: directory.appendingPathComponent("a.txt"))
    }

    /// A directory an earlier version staged in: named as the app names one, no lock held.
    private func leftBehind(in root: URL, named name: String = UUID().uuidString) throws -> URL {
        let directory = root.appendingPathComponent(name, isDirectory: true)
        try stage(directory)
        return directory
    }

    @Test func discardDeletesOnlyThatComposersDirectory() throws {
        let root = try makeRoot()
        defer { try? FileManager.default.removeItem(at: root) }
        let staging = ComposerStaging(root: root)
        let first = staging.newDirectory(for: "one")
        let second = staging.newDirectory(for: "two")
        try stage(first)
        try stage(second)
        staging.discard(composition: "one")
        #expect(!exists(first))
        #expect(exists(second))
    }

    @Test func closingWithoutDiscardingDeletesNothing() throws {
        let root = try makeRoot()
        defer { try? FileManager.default.removeItem(at: root) }
        let staging = ComposerStaging(root: root)
        let directory = staging.newDirectory(for: "one")
        try stage(directory)
        staging.discard(composition: "other")
        #expect(exists(directory))
    }

    /// A composer with nothing to stage, or one that never opened, leaves nothing behind.
    @Test func anOpeningThatStagedNothingOrFailedLeavesNoDirectory() throws {
        let root = try makeRoot()
        defer { try? FileManager.default.removeItem(at: root) }
        let staging = ComposerStaging(root: root)
        let empty = staging.newDirectory(for: "empty")
        try FileManager.default.createDirectory(at: empty, withIntermediateDirectories: true)
        staging.settle(empty, opened: true)
        #expect(!exists(empty))
        let failed = staging.newDirectory(for: "failed")
        try stage(failed)
        staging.settle(failed, opened: false)
        #expect(!exists(failed))
        let kept = staging.newDirectory(for: "kept")
        try stage(kept)
        staging.settle(kept, opened: true)
        #expect(exists(kept))
    }

    /// Every composer of a process shares one descriptor, so a long-running process cannot run out
    /// of them (256 by default), and Discard deletes however many composers came before.
    @Test func manyComposersShareOneDescriptor() throws {
        let root = try makeRoot()
        defer { try? FileManager.default.removeItem(at: root) }
        let staging = ComposerStaging(root: root)
        let before = openDescriptors()
        var last = root
        for index in 0..<300 { last = staging.newDirectory(for: "c\(index)") }
        // Other suites run beside this one and open files of their own; a descriptor per composer
        // would be 300.
        #expect(openDescriptors() - before < 50)
        #expect(staging.isLocked)
        try stage(last)
        staging.discard(composition: "c299")
        #expect(!exists(last))
    }

    /// A sweep that takes the hidden directory before it is locked, by deleting it or by holding
    /// its lock, costs a name: the next one is tried and locked.
    @Test func aHiddenDirectoryTakenBeforeItsLockIsReplaced() throws {
        let root = try makeRoot()
        defer { try? FileManager.default.removeItem(at: root) }
        for take in [Self.delete, Self.hold] {
            let staging = ComposerStaging(root: root)
            var tried: [URL] = []
            var held: Int32 = -1
            staging.beforeLocking = { hidden in
                tried.append(hidden)
                if tried.count == 1 { held = take(hidden) }
            }
            let directory = staging.newDirectory(for: "one")
            if held >= 0 { close(held) }
            #expect(tried.count == 2)
            #expect(tried[0] != tried[1])
            #expect(staging.isLocked)
            #expect(directory.deletingLastPathComponent().lastPathComponent
                == tried[1].lastPathComponent.dropFirst())
        }
    }

    /// Should every attempt fail, the composer still gets a directory, and the next one locks it.
    @Test func aLockThatDidNotTakeIsTriedAgainAtTheNextComposer() throws {
        let root = try makeRoot()
        defer { try? FileManager.default.removeItem(at: root) }
        let staging = ComposerStaging(root: root)
        staging.beforeLocking = { _ = Self.delete($0) }
        let first = staging.newDirectory(for: "one")
        #expect(!staging.isLocked)
        staging.beforeLocking = nil
        let second = staging.newDirectory(for: "two")
        #expect(staging.isLocked)
        #expect(first.deletingLastPathComponent() == second.deletingLastPathComponent())
        try stage(first)
        staging.discard(composition: "one")
        #expect(!exists(first))
    }

    private static func delete(_ directory: URL) -> Int32 {
        try? FileManager.default.removeItem(at: directory)
        return -1
    }

    private static func hold(_ directory: URL) -> Int32 {
        let descriptor = open(directory.path, O_RDONLY)
        _ = flock(descriptor, LOCK_EX | LOCK_NB)
        return descriptor
    }

    private func openDescriptors() -> Int {
        (try? FileManager.default.contentsOfDirectory(atPath: "/dev/fd").count) ?? 0
    }

    /// An Outbox edit's directory belongs to no composition, so no Discard can take another
    /// composer's files with it; the next launch sweeps it.
    @Test func anOutboxEditsDirectoryWaitsForTheNextLaunch() throws {
        let root = try makeRoot()
        defer { try? FileManager.default.removeItem(at: root) }
        var staging: ComposerStaging? = ComposerStaging(root: root)
        let edit = staging!.newDirectory(for: nil)
        try stage(edit)
        staging!.discard(composition: "any")
        #expect(exists(edit))
        staging = nil
        #expect(ComposerStaging(root: root).sweep(before: later) == 1)
        #expect(!exists(edit))
    }

    @Test func sweepDeletesDirectoriesNobodyHolds() throws {
        let root = try makeRoot()
        defer { try? FileManager.default.removeItem(at: root) }
        let dead = try leftBehind(in: root)
        let interrupted = try leftBehind(in: root, named: ".\(UUID().uuidString)")
        #expect(ComposerStaging(root: root).sweep(before: later) == 2)
        #expect(!exists(dead))
        #expect(!exists(interrupted))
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
        try stage(held)
        // A second `ComposerStaging` over the same root stands for a second running copy: it
        // opens the directory itself, so the lock refuses it as it would another process.
        #expect(ComposerStaging(root: root).sweep(before: later) == 0)
        #expect(exists(held))
    }

    @Test func sweepTakesADirectoryOnceItsHolderIsGone() throws {
        let root = try makeRoot()
        defer { try? FileManager.default.removeItem(at: root) }
        var other: ComposerStaging? = ComposerStaging(root: root)
        let directory = other!.newDirectory(for: "one")
        try stage(directory)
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
