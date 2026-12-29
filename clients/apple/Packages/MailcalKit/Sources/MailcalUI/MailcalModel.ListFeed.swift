// The mail list and the folder pane drawn from the core's list feed, where it offers one
// (docs/list-feed.md). Everywhere else `MailcalModel.Reload.swift` draws them from the snapshot.

import MailcalBindings

extension MailboxModel {
    /// One feed for the core the model holds, for as long as it holds it: the core remembers one
    /// window handed out, so a second reader would have both start over again and again.
    func startListFeed() {
        stopListFeed()
        fedList = FedList()
        openedList = nil
        fedWindowToShow = false
        fedListIsDrawn = false
        listFeed = app?.listFeed().map { feed in
            ListFeedLoop(feed) { [weak self] in self?.takeFeed($0) }
        }
    }

    func stopListFeed() {
        listFeed?.stop()
        listFeed = nil
    }

    /// The list on screen, as the snapshot names it.
    private var shownList: ListName {
        ListName(
            selectedAccount: selectedAccount, selected: selected, showingOutbox: showingOutbox, mode: mode)
    }

    /// Whether the rows on screen are the feed's.
    var drawsFedList: Bool { fedList.rows != nil && fedList.name == shownList }

    /// Whether the person opened a list the feed has not answered yet.
    var awaitsFedList: Bool { openedList != nil }

    /// The person opens a list. The feed answers with a window of that name, which starts at its
    /// top, or by saying that the list is not fed.
    func opensList(account: String? = nil, folder: String? = nil, outbox: Bool = false) {
        opens(ListName(
            selectedAccount: account, selected: folder, showingOutbox: outbox,
            mode: (openedList ?? shownList).mode))
    }

    /// The person groups the list another way, which makes it another list.
    func opensList(grouped mode: ViewMode) {
        var name = openedList ?? shownList
        name.mode = mode
        opens(name)
    }

    private func opens(_ name: ListName) {
        guard listFeed != nil else { return }
        loadMorePending = false
        openedList = name
        fedWindowToShow = false
    }

    func takeFeed(_ update: ListFeedUpdate) -> ListFeedSeen {
        if update.list != nil { loadMorePending = false }
        switch fedList.take(update) {
        case .kept, .refused:
            break
        case .changed:
            showFedList()
        case .window:
            fedWindowToShow = true
            showFedList()
        case .elsewhere:
            fedWindowToShow = false
            if openedList == update.name { openedList = nil }
            // Its signal may have come and gone while the rows were the feed's.
            reloadMailbox()
        }
        if let pane = update.pane {
            fedList.take(pane: pane)
            showPane(
                accounts: pane.accounts, folders: pane.accountFolders,
                unifiedExpanded: pane.unifiedExpanded, unifiedUnread: pane.unifiedUnread)
        }
        return fedList.seen
    }

    /// Draws the rows held, if they are of the list on screen. Until they are, they wait for the
    /// snapshot that names it.
    private func showFedList() {
        guard let held = fedList.rows, drawsFedList else {
            fedListIsDrawn = false
            return
        }
        fedListIsDrawn = true
        rows = held
        // The feed says whether rows follow, not how many: one more stands for them all.
        total = UInt64(held.count) + (fedList.more ? 1 : 0)
        totalIsExact = !fedList.more
        emptyReason = fedList.emptyReason
        guard fedWindowToShow else { return }
        fedWindowToShow = false
        fedWindows += 1
        guard openedList == fedList.name else { return }
        openedList = nil
        fedTops += 1
    }

    /// Draws the rows of the list on screen, once the snapshot has named it: the feed's where it
    /// has them, the snapshot's own otherwise.
    func drawList(from snapshot: MailboxListSnapshot?) {
        guard !drawsFedList else {
            if !fedListIsDrawn { showFedList() }
            return
        }
        // The snapshot can have the list the person opened before the feed does. It is shown from its
        // top then too, or its rows would stand where the list before it was scrolled to.
        if fedListIsDrawn, openedList == shownList { fedTops += 1 }
        fedListIsDrawn = false
        rows = snapshot?.rows ?? []
        // Record what there is in all and release the "show more" guard: this snapshot answers
        // any in-flight request, so the list may ask for the next page as it scrolls again.
        total = snapshot?.total ?? 0
        totalIsExact = snapshot?.totalIsExact ?? false
        emptyReason = snapshot?.emptyReason
        loadMorePending = false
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
