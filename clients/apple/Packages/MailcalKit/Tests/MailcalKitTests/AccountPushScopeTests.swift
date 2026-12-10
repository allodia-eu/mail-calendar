// What an account's page draws beneath the push switch: a folder list under a per-folder push
// scope, nothing under any other (docs/settings.md). The scope is the core's; this client draws by it.

import MailcalBindings
import Testing

@testable import MailcalUI

private let free = ControlState(enabled: true, running: false)

private func mail(_ scope: PushScope, pushOn: Bool?) -> AccountMailSettings {
    let count = AccountCountChoice(options: [3], selected: 0, control: free)
    return AccountMailSettings(
        depth: count, size: count,
        push: pushOn.map { AccountToggle(on: $0, control: free) },
        pushScope: scope, interval: nil, folders: []
    )
}

@Test func theFolderListIsDrawnForAPerFolderScopeThatPushes() {
    #expect(AccountMailSection.watchLimit(mail(.perFolder(limit: 4), pushOn: true)) == 4)
    #expect(AccountMailSection.watchLimit(mail(.perFolder(limit: 4), pushOn: false)) == nil)
}

@Test func theSwitchIsTheWholeOfItUnderAnyOtherScope() {
    #expect(AccountMailSection.watchLimit(mail(.account, pushOn: true)) == nil)
    #expect(AccountMailSection.watchLimit(mail(.none, pushOn: nil)) == nil)
}
