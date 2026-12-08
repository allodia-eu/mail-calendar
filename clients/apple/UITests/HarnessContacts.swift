// alice's contact cards on the harness, read and removed over JMAP: what a contacts case checks
// its write against, and how it leaves the harness as it found it however it ends.

import Foundation

enum HarnessContacts {
    private static let jmap = URL(string: "http://127.0.0.1:28080/jmap/")!
    private static let auth =
        "Basic " + Data("alice@test.local:harness-alice-pw".utf8).base64EncodedString()
    private static let using = ["urn:ietf:params:jmap:core", "urn:ietf:params:jmap:contacts"]

    /// How many of alice's cards carry `email`; with `remove`, those cards are destroyed too, and
    /// the count is of what was there before.
    @discardableResult
    static func count(_ email: String, remove: Bool = false) async throws -> Int {
        let account = try await contactsAccount()
        let found = try await call(
            "ContactCard/query", ["accountId": account, "filter": ["email": email]])
        let ids = found["ids"] as? [String] ?? []
        if remove, !ids.isEmpty {
            _ = try await call("ContactCard/set", ["accountId": account, "destroy": ids])
        }
        return ids.count
    }

    /// Files a card for `name` at `email` in alice's default address book, as another device would.
    static func create(_ name: String, _ email: String) async throws {
        let account = try await contactsAccount()
        let books = try await call("AddressBook/get", ["accountId": account])
        let list = books["list"] as? [[String: Any]] ?? []
        guard let book = (list.first { $0["isDefault"] as? Bool == true } ?? list.first)?["id"]
            as? String
        else { throw HarnessContactsError.noContactsAccount }
        let card: [String: Any] = [
            "@type": "Card", "version": "1.0", "addressBookIds": [book: true],
            "name": ["full": name], "emails": ["e": ["address": email]],
        ]
        let reply = try await call("ContactCard/set", ["accountId": account, "create": ["c": card]])
        guard (reply["created"] as? [String: Any])?["c"] != nil else {
            throw HarnessContactsError.refused("ContactCard/set create")
        }
    }

    private static func contactsAccount() async throws -> String {
        let session = try await fetch(jmap.appending(path: "session"), body: nil)
        let primary = session["primaryAccounts"] as? [String: String]
        guard let account = primary?[using[1]] else { throw HarnessContactsError.noContactsAccount }
        return account
    }

    private static func call(_ method: String, _ arguments: [String: Any]) async throws
        -> [String: Any] {
        let reply = try await fetch(
            jmap, body: ["using": using, "methodCalls": [[method, arguments, "c"]]])
        guard let responses = reply["methodResponses"] as? [[Any]],
              let first = responses.first, first.count > 1,
              first[0] as? String != "error",
              let result = first[1] as? [String: Any]
        else { throw HarnessContactsError.refused(method) }
        return result
    }

    private static func fetch(_ url: URL, body: [String: Any]?) async throws -> [String: Any] {
        var request = URLRequest(url: url, timeoutInterval: 10)
        request.setValue(auth, forHTTPHeaderField: "Authorization")
        if let body {
            request.httpMethod = "POST"
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            request.httpBody = try JSONSerialization.data(withJSONObject: body)
        }
        let (data, _) = try await URLSession.shared.data(for: request)
        return try JSONSerialization.jsonObject(with: data) as? [String: Any] ?? [:]
    }
}

enum HarnessContactsError: Error {
    case noContactsAccount
    case refused(String)
}
