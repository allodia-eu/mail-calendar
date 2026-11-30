// Where the core writes the files a composer opens holding, and when this app deletes them
// (`docs/sending.md`, rule 5). Plain Foundation, so a test can link it.

import Foundation

/// One directory per composer under one root, deleted on Discard and swept at the next launch.
///
/// A send or a save reads the files after the composer has handed them over, off the main thread,
/// and nothing answers when it has. So only a discard deletes at once; every other close leaves
/// its directory for the next launch's sweep. A queued send holds its own copy of the bytes in
/// the core's store, so the sweep never has to spare a directory for the Outbox.
///
/// Another copy of the app can share the root (`temporaryDirectory` is per user outside the
/// sandbox). Each directory has a sibling `<name>.lock` file held with `flock` for as long as its
/// owner runs: the kernel drops the lock when the owner dies, however it dies, so a sweep that
/// cannot take a lock knows the owner is alive, and one that can knows it is not.
final class ComposerStaging: @unchecked Sendable {
    let root: URL
    private let lock = NSLock()
    private var held: [String: Int32] = [:]
    private var byComposition: [String: [URL]] = [:]
    private var outboxEdit: URL?

    init(root: URL) { self.root = root }

    deinit { held.values.forEach { _ = close($0) } }

    /// The app's own root.
    static func standard() -> ComposerStaging {
        ComposerStaging(
            root: FileManager.default.temporaryDirectory
                .appendingPathComponent("composer-staging", isDirectory: true))
    }

    /// Starts the launch sweep off the main thread, ahead of no composer: a directory made after
    /// this call is newer than the sweep and held, so the sweep leaves it.
    func sweepInBackground() {
        let launched = Date()
        Task.detached(priority: .utility) { self.sweep(before: launched) }
    }

    /// The directory an Outbox edit asked the core to stage into, until the composer it opens
    /// names its composition.
    func holdForOutboxEdit(_ directory: URL) {
        lock.lock()
        let previous = outboxEdit
        outboxEdit = directory
        lock.unlock()
        if let previous { release(previous) }
    }

    /// Ties the held Outbox edit directory, if any, to the composition its composer opened on.
    func bindOutboxEdit(to composition: String) {
        lock.lock()
        let directory = outboxEdit
        outboxEdit = nil
        lock.unlock()
        if let directory { bind(directory, to: composition) }
    }

    /// A directory of its own, made and locked now, for `composition`'s files.
    @discardableResult
    func newDirectory(for composition: String? = nil) -> URL {
        let name = UUID().uuidString
        let directory = root.appendingPathComponent(name, isDirectory: true)
        try? FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        // The lock comes first, so a sweep that sees the directory always finds it held.
        let descriptor = open(lockPath(name), O_CREAT | O_RDWR | O_CLOEXEC, 0o600)
        if descriptor >= 0 { _ = flock(descriptor, LOCK_EX | LOCK_NB) }
        try? FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        lock.lock()
        defer { lock.unlock() }
        if descriptor >= 0 { held[name] = descriptor }
        if let composition { byComposition[composition, default: []].append(directory) }
        return directory
    }

    /// Ties a directory the core was asked to stage into to the composition it opened.
    func bind(_ directory: URL, to composition: String) {
        lock.lock()
        defer { lock.unlock() }
        byComposition[composition, default: []].append(directory)
    }

    /// Deletes every directory `composition` staged into. Nothing else is touched.
    func discard(composition: String) {
        lock.lock()
        let directories = byComposition.removeValue(forKey: composition) ?? []
        lock.unlock()
        directories.forEach(release)
    }

    /// Deletes `directory` if this process made it.
    func release(_ directory: URL) {
        let name = directory.lastPathComponent
        lock.lock()
        let descriptor = held.removeValue(forKey: name)
        lock.unlock()
        guard let descriptor else { return }
        try? FileManager.default.removeItem(at: directory)
        try? FileManager.default.removeItem(atPath: lockPath(name))
        close(descriptor)
    }

    /// Deletes every composer directory made before `start` whose owner is gone, and answers how
    /// many went. Call it off the main thread: a composer may open meanwhile, and what it makes
    /// is newer than `start` and held, so it survives.
    @discardableResult
    func sweep(before start: Date) -> Int {
        let entries = (try? FileManager.default.contentsOfDirectory(atPath: root.path)) ?? []
        let names = Set(entries.map { $0.hasSuffix(".lock") ? String($0.dropLast(5)) : $0 })
        var deleted = 0
        for name in names where UUID(uuidString: name)?.uuidString == name {
            lock.lock()
            let ours = held[name] != nil
            lock.unlock()
            if ours { continue }
            let directory = root.appendingPathComponent(name, isDirectory: true)
            let created = (try? directory.resourceValues(forKeys: [.creationDateKey]))?.creationDate
            if let created, created >= start { continue }
            let descriptor = open(lockPath(name), O_CREAT | O_RDWR | O_CLOEXEC, 0o600)
            guard descriptor >= 0 else { continue }
            defer { close(descriptor) }
            guard flock(descriptor, LOCK_EX | LOCK_NB) == 0 else { continue }
            let existed = FileManager.default.fileExists(atPath: directory.path)
            try? FileManager.default.removeItem(at: directory)
            try? FileManager.default.removeItem(atPath: lockPath(name))
            if existed { deleted += 1 }
        }
        return deleted
    }

    private func lockPath(_ name: String) -> String {
        root.appendingPathComponent("\(name).lock").path
    }
}
