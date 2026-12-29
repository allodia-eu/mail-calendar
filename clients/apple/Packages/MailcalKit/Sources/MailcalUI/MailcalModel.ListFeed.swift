// The mail list and the folder pane drawn from the core's list feed, where it offers one
// (docs/list-feed.md). Everywhere else `MailcalModel.Reload.swift` draws them from the snapshot.

import MailcalBindings

extension MailboxModel {
    /// One feed for the core the model holds, for as long as it holds it: the core remembers one
    /// window handed out, so a second reader would have both start over again and again.
    func startListFeed() {
        stopListFeed()
        fedList = FedList()
        listFeed = app?.listFeed().map { feed in
            ListFeedLoop(feed) { [weak self] in self?.takeFeed($0) }
        }
    }

    func stopListFeed() {
        listFeed?.stop()
        listFeed = nil
    }

    /// The person opens another list, or this one grouped another way. The feed answers with a
    /// window, which starts at its top, or by saying that the list is not fed.
    func opensAnotherList() {
        guard listFeed != nil else { return }
        loadMorePending = false
        awaitsFedList = true
        fedListOpensAtTop = true
    }

    func takeFeed(_ update: ListFeedUpdate) -> ListFeedSeen {
        if update.list != nil { loadMorePending = false }
        switch fedList.take(update.list) {
        case .kept, .refused:
            break
        case .changed:
            rows = fedList.rows ?? []
        case .window:
            rows = fedList.rows ?? []
            awaitsFedList = false
            fedWindows += 1
            if fedListOpensAtTop { fedTops += 1 }
            fedListOpensAtTop = false
        case .elsewhere:
            fedListOpensAtTop = false
            // Its signal may have come and gone while the rows were the feed's.
            reloadMailbox()
        }
        if let held = fedList.rows {
            // The feed says whether rows follow, not how many: one more stands for them all.
            total = UInt64(held.count) + (update.more ? 1 : 0)
            totalIsExact = !update.more
        }
        if let pane = update.pane {
            fedList.take(pane: pane)
            showPane(
                accounts: pane.accounts, folders: pane.accountFolders,
                unifiedExpanded: pane.unifiedExpanded, unifiedUnread: pane.unifiedUnread)
        }
        return fedList.seen
    }

    func showPane(
        accounts: [AccountRow], folders: [AccountFolderRow], unifiedExpanded: Bool, unifiedUnread: UInt32
    ) {
        self.accounts = accounts
        accountFolders = folders
        self.unifiedExpanded = unifiedExpanded
        self.unifiedUnread = unifiedUnread
        appBadge.show(unifiedUnread)
    }
}
