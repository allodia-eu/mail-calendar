// Where the core writes the files a composer opens holding, and when this app deletes them
// (`docs/sending.md`, rule 5). Plain Foundation, so a test can link it.

import Foundation

/// One directory per composer, under one of this process's own, deleted on Discard and swept at
/// the next launch.
///
/// A send or a save reads the files after the composer has handed them over, off the main thread,
/// and nothing answers when it has. So only a discard deletes at once; every other close leaves
/// its directory for the next launch's sweep. A queued send holds its own copy of the bytes in
/// the core's store, so the sweep never has to spare a directory for the Outbox.
///
/// Another copy of the app can share the root (`temporaryDirectory` is per user outside the
/// sandbox). Each process stages under a directory of its own, which it holds with `flock` for as
/// long as it runs: the kernel drops the lock when the process ends, however it ends, so a sweep
/// that cannot take the lock knows the owner is alive, and one that can knows it is not. That
/// directory is made under a hidden name and renamed once locked, so a sweep never sees it
/// unlocked.
final class ComposerStaging: @unchecked Sendable {
    let root: URL
    private let lock = NSLock()
    private var own: (url: URL, descriptor: Int32)?
    private var byComposition: [String: [URL]] = [:]
    /// Called between making a hidden directory and locking it, so a test can play the sweep that
    /// takes it in that window.
    var beforeLocking: ((URL) -> Void)?

    init(root: URL) { self.root = root }

    deinit {
        if let own, own.descriptor >= 0 { close(own.descriptor) }
    }

    /// Whether this process holds the lock on its own directory.
    var isLocked: Bool {
        lock.lock()
        defer { lock.unlock() }
        return (own?.descriptor ?? -1) >= 0
    }

    /// The app's own root.
    static func standard() -> ComposerStaging {
        ComposerStaging(
            root: FileManager.default.temporaryDirectory
                .appendingPathComponent("composer-staging", isDirectory: true))
    }

    /// Starts the launch sweep off the main thread, ahead of no composer: what this process stages
    /// is held, and what any process makes after this call is newer than the sweep.
    func sweepInBackground() {
        let launched = Date()
        Task.detached(priority: .utility) { self.sweep(before: launched) }
    }

    /// Where `composition`'s files go; the core makes it only when there is a file to write. An
    /// Outbox edit names no composition: which composer its request opens is not known here, so
    /// its directory is left for the next launch rather than tied to the wrong one.
    func newDirectory(for composition: String?) -> URL {
        let directory = processDirectory()
            .appendingPathComponent(UUID().uuidString, isDirectory: true)
        if let composition {
            lock.lock()
            byComposition[composition, default: []].append(directory)
            lock.unlock()
        }
        return directory
    }

    /// Drops `directory` once its composer has opened with nothing in it, or not opened at all:
    /// nothing will read it.
    func settle(_ directory: URL, opened: Bool) {
        let contents = (try? FileManager.default.contentsOfDirectory(atPath: directory.path)) ?? []
        guard !opened || contents.isEmpty else { return }
        try? FileManager.default.removeItem(at: directory)
        lock.lock()
        for (composition, directories) in byComposition {
            byComposition[composition] = directories.filter { $0 != directory }
        }
        lock.unlock()
    }

    /// Deletes every directory `composition` staged into. Nothing else is touched.
    func discard(composition: String) {
        lock.lock()
        let directories = byComposition.removeValue(forKey: composition) ?? []
        lock.unlock()
        directories.forEach { try? FileManager.default.removeItem(at: $0) }
    }

    /// Deletes every staging directory made before `start` whose owner is gone, and answers how
    /// many went. A hidden one is a process's own that it never finished locking. Call it off the
    /// main thread.
    @discardableResult
    func sweep(before start: Date) -> Int {
        let names = (try? FileManager.default.contentsOfDirectory(atPath: root.path)) ?? []
        var deleted = 0
        for name in names {
            let bare = name.hasPrefix(".") ? String(name.dropFirst()) : name
            guard UUID(uuidString: bare)?.uuidString == bare else { continue }
            let directory = root.appendingPathComponent(name, isDirectory: true)
            let created = (try? directory.resourceValues(forKeys: [.creationDateKey]))?.creationDate
            guard let created, created < start else { continue }
            let descriptor = Self.lockedDescriptor(directory)
            guard descriptor >= 0 else { continue }
            defer { close(descriptor) }
            if (try? FileManager.default.removeItem(at: directory)) != nil { deleted += 1 }
        }
        return deleted
    }

    /// This process's own directory, made and locked the first time a composer needs it. Should
    /// the lock not take, the directory is used unlocked, and the next composer tries again:
    /// Discard still deletes from it meanwhile, and only another copy's launch sweep could take it
    /// early.
    private func processDirectory() -> URL {
        lock.lock()
        defer { lock.unlock() }
        if let own, own.descriptor >= 0 { return own.url }
        if let own {
            let descriptor = Self.lockedDescriptor(own.url)
            if descriptor >= 0 {
                self.own = (own.url, descriptor)
                return own.url
            }
        }
        if let locked = makeLockedDirectory() {
            own = locked
            return locked.url
        }
        FileLog.shared.append(
            level: "WARN", target: "apple-ui",
            message: "composer staging: could not lock this process's own directory; trying again"
                + " at the next composer")
        if let own { return own.url }
        let unlocked = root.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try? FileManager.default.createDirectory(at: unlocked, withIntermediateDirectories: true)
        own = (unlocked, -1)
        return unlocked
    }

    /// A new directory under a hidden name, locked and only then renamed into place, or `nil`
    /// after three attempts. A sweep can take a hidden directory between its making and its lock;
    /// the lock or the rename then fails, and a new name is tried.
    private func makeLockedDirectory() -> (url: URL, descriptor: Int32)? {
        try? FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        for _ in 0..<3 {
            let name = UUID().uuidString
            let hidden = root.appendingPathComponent(".\(name)", isDirectory: true)
            let final = root.appendingPathComponent(name, isDirectory: true)
            guard mkdir(hidden.path, 0o700) == 0 else { continue }
            beforeLocking?(hidden)
            let descriptor = Self.lockedDescriptor(hidden)
            guard descriptor >= 0, rename(hidden.path, final.path) == 0 else {
                if descriptor >= 0 { close(descriptor) }
                try? FileManager.default.removeItem(at: hidden)
                continue
            }
            return (final, descriptor)
        }
        return nil
    }

    /// A descriptor on `directory` holding its exclusive lock, or -1 when it cannot be opened or
    /// somebody else holds it.
    private static func lockedDescriptor(_ directory: URL) -> Int32 {
        let descriptor = open(directory.path, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
        guard descriptor >= 0 else { return -1 }
        guard flock(descriptor, LOCK_EX | LOCK_NB) == 0 else {
            close(descriptor)
            return -1
        }
        return descriptor
    }
}
