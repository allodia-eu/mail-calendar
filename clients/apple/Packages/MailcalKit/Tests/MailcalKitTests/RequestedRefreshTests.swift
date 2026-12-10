// What a refresh control reads off the core's snapshot (docs/sync-progress.md, "A refresh someone
// asked for shows that it is working"): the state is the core's, and the client only picks the
// surface it draws.

import MailcalBindings
import Testing

@testable import MailcalUI

@Suite struct RequestedRefreshTests {
    private func snapshot(mail: Bool = false, calendar: Bool = false) -> SyncProgressSnapshot {
        func control(_ running: Bool) -> ControlState {
            ControlState(enabled: !running, running: running)
        }
        return SyncProgressSnapshot(
            active: false, fetched: 0, total: nil, accounts: [], throttled: [],
            requestedRefresh: RequestedRefresh(
                mail: control(mail), calendar: control(calendar), contacts: control(false)))
    }

    @Test func theMailRefreshReadsTheMailControlAndNoOther() {
        #expect(snapshot(mail: true).mailRefresh.running)
        #expect(!snapshot(mail: true).mailRefresh.enabled)
        #expect(!snapshot(calendar: true).mailRefresh.running)
        #expect(snapshot().mailRefresh.enabled)
    }

    @Test func aControlBeforeTheCoreHasSaidAnythingIsAtRest() {
        #expect(ControlState.refreshIdle.enabled)
        #expect(!ControlState.refreshIdle.running)
    }
}
