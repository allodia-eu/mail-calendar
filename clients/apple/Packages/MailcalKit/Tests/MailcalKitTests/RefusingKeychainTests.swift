// The launch hook a verification run refuses the Keychain with (docs/debugging.md). One that refused
// nothing would let the launch-failure tests pass over a Keychain that works.

import Foundation
import Testing

@testable import MailcalUI

struct RefusingKeychainTests {
    private let keychain = FakeKeychain()

    private func refusing(_ calls: String, until path: String? = nil) -> any KeychainItems {
        var environment = ["MAILCAL_KEYCHAIN_FAILS": calls]
        environment["MAILCAL_KEYCHAIN_ANSWERS_ONCE"] = path
        return RefusingKeychain.ifRequested(over: keychain, environment: environment)
    }

    @Test func onlyTheNamedCallsAreRefused() throws {
        keychain.put("a", "value")
        let some = refusing("list,delete")
        #expect(try some.read("a") == Data("value".utf8))
        #expect(try !some.write("a", Data()))
        #expect(throws: FakeKeychain.locked) { try some.names() }
        #expect(throws: FakeKeychain.locked) { try some.delete("a") }
        #expect(throws: FakeKeychain.locked) { try some.deleteAll() }
        let others = refusing("read,write")
        #expect(throws: FakeKeychain.locked) { try others.read("a") }
        #expect(throws: FakeKeychain.locked) { try others.write("a", Data()) }
        #expect(try others.names() == ["a"])
        try others.delete("a")
    }

    @Test func nothingIsRefusedUnasked() throws {
        let plain = RefusingKeychain.ifRequested(over: keychain, environment: [:])
        #expect(plain is FakeKeychain)
    }

    @Test func itAnswersOnceTheFileIsThere() throws {
        let file = FileManager.default.temporaryDirectory
            .appendingPathComponent("keychain-answers-\(UUID().uuidString)")
        let locked = refusing("list", until: file.path)
        #expect(throws: FakeKeychain.locked) { try locked.names() }
        try Data().write(to: file)
        defer { try? FileManager.default.removeItem(at: file) }
        #expect(try locked.names() == [])
    }
}
