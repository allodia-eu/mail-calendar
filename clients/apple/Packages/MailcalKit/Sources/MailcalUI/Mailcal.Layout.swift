import MailcalBindings
import SwiftUI

extension ContentView {
    /// The platform-adaptive base. macOS keeps its 3-pane split (sidebar | list | reading via
    /// HSplitView). iPad uses a 3-column NavigationSplitView (all columns visible at regular
    /// width, so the action-driven sidebar works without explicit navigation). iPhone uses a
    /// NavigationStack, the list with a leading menu for accounts/folders, pushing the reading
    /// view when a message opens. The shared banners/sheets/dialogs in `mainView` sit on top.
    @ViewBuilder var baseLayout: some View {
        #if os(macOS)
        macOSLayout
        #else
        // ⚠️ Boxed: unboxed, this value is the whole app, a debug build keeps copies of it on the
        // stack in every getter up to `body`, and an iPhone's 1 MB main thread overflowed at
        // launch (`docs/client-traps.md`).
        if hSize == .compact { AnyView(iPhoneLayout) } else { AnyView(iPadLayout) }
        #endif
    }

    #if os(macOS)
    /// macOS keeps the desktop shell as a direct split view. `NavigationSplitView` can collapse
    /// or overlay columns on macOS in ways that are useful for document navigation but wrong for
    /// this mail layout, where sidebar, list, and reading pane must all remain visible.
    ///
    /// **The split's two panes must survive a destination change**, that is what keeps the widths
    /// you drag. AppKit restores an autosaved layout when a split view is *set up*
    /// and never again, so a split whose panes are torn down under it loses the divider and then
    /// saves the collapsed result over the good one. Switching Mail → Calendar → Mail used to take
    /// the sidebar to its `maxWidth` and the list to its `minWidth` for exactly that reason.
    ///
    /// Two things together fix it, and each was necessary:
    ///
    /// 1. Destinations that show more than one pane put theirs in a **nested** split
    ///    (`destinationPanes`), so this split's pane *count* no longer changes with the
    ///    destination, and each nested split is genuinely created when you enter its
    ///    destination, which is the moment AppKit restores.
    /// 2. The second pane is wrapped in a container that outlives the branch change. A `switch`
    ///    written directly here is a `_ConditionalContent`, and SwiftUI rebuilds that subtree
    ///    whenever the branch changes, **even between two branches of the same shape** (Mail →
    ///    Contacts → Mail, both nested splits, still snapped the sidebar to 320). The `ZStack`
    ///    persists, so the swap happens *inside* a pane the split never sees change.
    var macOSLayout: some View {
        VStack(spacing: 0) {
            // The command bar spans the window, sidebar included (`docs/command-bar.md`, rule 2).
            // An optional ahead of the split rather than a branch around it, so the split keeps its
            // identity, and the widths AppKit restored, as the bar comes and goes with mail.
            if model.destination == .mail {
                mailCommandBar
                Divider()
            }
            HSplitView {
                sidebarList(showsCalendarAndContacts: true)
                    .frame(
                        minWidth: MacShellWidths.sidebar.lowerBound,
                        idealWidth: 240,
                        maxWidth: MacShellWidths.sidebar.upperBound
                    )
                    .macPaneHeight()
                    .background(SplitViewAutosave(name: AppPrefs.autosaveName("AllodiaMailMacSidebarV3")))
                    // The bar's New Mail slot is as wide as this, so its actions begin over the list.
                    .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { sidebarWidth = $0 }

                ZStack { destinationPanes }
            }
        }
        .macWindowFrame(minWidth: MacShellWidths.windowMinimum, minHeight: 520)
    }

    /// Everything to the right of the sidebar. Each destination owns its own split and its own
    /// autosave name, so the widths a user sets in the mailbox and in contacts are separate
    /// choices that both survive leaving and coming back, see `macOSLayout` for why the nesting
    /// is load-bearing.
    @ViewBuilder private var destinationPanes: some View {
        switch model.destination {
        case .calendar:
            // One pane, the grid takes the whole width beside the sidebar, so there is no
            // divider here to remember.
            calendarDetail
                .frame(minWidth: MacShellWidths.calendar)
                .macPaneHeight()
        case .contacts:
            // List | detail, like mail, a list of people is something you pick one of, where
            // the calendar is one wide grid with nothing to select beside it.
            HSplitView {
                contactsList
                    .frame(minWidth: MacShellWidths.contactsList, idealWidth: 360, maxWidth: 480)
                    .macPaneHeight()
                    .background(
                        SplitViewAutosave(name: AppPrefs.autosaveName("AllodiaMailMacContactsV3"))
                    )
                contactsDetailPane
                    .frame(minWidth: MacShellWidths.contactsDetail, idealWidth: 620)
                    .macPaneHeight()
            }
        case .mail:
            mailPanes
        }
    }

    /// The mailbox's two panes, under the command bar that spans the window.
    private var mailPanes: some View {
        HSplitView {
            messageList
                .frame(minWidth: MacShellWidths.messageList, idealWidth: 540, maxWidth: 720)
                .macPaneHeight()
                .background(SplitViewAutosave(name: AppPrefs.autosaveName("AllodiaMailMacMailV3")))
            // The second column is the reading pane, or, while a draft is open, the composer in
            // its place. Writing a message no longer blacks out the mailbox behind a sheet: the
            // sidebar and the list stay live, and clicking another message leaves the composer,
            // which keeps its draft in Drafts (openGuardingDraft). Swapping the two keeps this
            // split at two panes, so opening a draft doesn't disturb the divider either.
            detailColumn
                .frame(minWidth: MacShellWidths.reading, idealWidth: 760)
                .macPaneHeight()
        }
    }

    /// The macOS detail column: the composer when one is open, else the reading pane.
    ///
    /// Keyed on the context, so a composer replaced by another (a link or a share arriving while
    /// one is open) is a new view: the old one disappears, which is where it saves its draft and
    /// closes, and the new one opens with state of its own rather than inheriting the old one's.
    @ViewBuilder var detailColumn: some View {
        if let compose {
            composeContent(compose).id(compose.id)
        } else {
            readingPane
        }
    }
    #endif

    #if os(iOS)
    /// The touch message list: native chrome, a `.searchable` bar, a `.plain` list that pulls down
    /// to sync, and the horizon and sync strips as insets around the rows.
    ///
    /// **The list is this view, not a row inside a stack.** The navigation bar's title and search
    /// field size themselves against the scroll view the navigation stack's content *is*, and
    /// wrapped in a `VStack` it was not that: the field became pinned chrome that hid itself the
    /// moment the refresh control moved the offset, so a pull dropped the field and threw the rows
    /// up by its height. The two strips are safe-area insets for the same reason: they draw where
    /// stack rows drew them without standing between the list and the bar.
    var compactMessageList: some View {
        compactRows
            .listStyle(.plain)
            // Sync, on a platform with no room for a button that says so.
            .refreshable { await pullToSync() }
            .searchable(
                text: $searchText, isPresented: $searchPresented,
                prompt: Text(L10n.search_placeholder()))
            .searchSuggestions { recentSearchSuggestions }
            .onSubmit(of: .search) { runSearch(searchText) }
            .onChange(of: searchText) { _, query in model.search(query) }
            .onChange(of: searchPresented) { _, up in if up { model.refreshRecentSearches() } }
            .sheet(item: $searchFormSeed) { seed in searchFormView(seed) }
            // Under the search field, over the rows: how far back a search looked, then the count
            // and the batched actions for the rows they describe. Neither is up most of the time,
            // and an inset of nothing is no inset, so the list keeps its full height.
            .safeAreaInset(edge: .top, spacing: 0) {
                VStack(spacing: 0) {
                    searchScopeStrip
                    SearchHorizonStrip(horizon: model.searchHorizon) { settingsCategory = .accounts }
                    filterChipStrip
                    selectionBar
                }
            }
            .safeAreaInset(edge: .bottom, spacing: 0) { VStack(spacing: 0) { syncStrip } }
    }

    /// The rows on screen: the Outbox's own list while it is showing, else the mail.
    @ViewBuilder private var compactRows: some View {
        if model.showingOutbox {
            outboxList
        } else {
            messageRows
                // Over the rows rather than in place of the list, so the pull-to-sync gesture
                // survives: an empty folder is one a pull is a reasonable answer to.
                .overlay { EmptyMailboxView(
                    reason: model.shownEmptyReason, more: model.moreOnServer,
                    onFetch: model.fetchOlderMessages,
                    onClearFilter: { model.setListFilter(nil) }
                ) { settingsCategory = .accounts } }
        }
    }

    /// The filter in force, under the bar that holds the filter and sort menu
    /// (`docs/list-view.md`, rule 4): a bar with Select and New Mail in it has no room beside the
    /// button for a chip a finger can hit.
    @ViewBuilder private var filterChipStrip: some View {
        if model.listMenu != nil, model.listView?.filter != nil {
            HStack {
                listFilterChip
                Spacer()
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 4)
        }
    }

    /// What the list says about mail arriving, below the rows and outside the pull-to-refresh box
    /// (`docs/sync-progress.md`). As the list's first *row* it pushed every message down when a
    /// background sync began and back up when it ended.
    ///
    /// The phone has no footer to put the background hint in, so it shares this strip: the same
    /// edge, without the bar. Both can be true at once (an awaited download while a poll tick
    /// catches another account up); the bar is the one the user is waiting on, so it wins.
    ///
    /// A touch screen has no hover either, so the paused notice says its whole sentence here
    /// rather than the short label a Mac puts a tooltip behind. The iPad draws this strip too,
    /// under its list column.
    ///
    /// The rows scroll on underneath an inset, so the strip carries a material of its own; without
    /// one a two-line notice is drawn straight over the message text behind it.
    @ViewBuilder private var syncStrip: some View {
        if let progress = model.syncProgress, progress.active {
            Divider()
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text(syncProgressText(progress)).font(.caption).foregroundStyle(.secondary)
                Spacer()
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 8)
            .background(.thinMaterial)
        } else if let status = syncStatusText(model.syncProgress) {
            Divider()
            HStack {
                syncStatusLabel(status)
                Spacer()
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 8)
            .background(.thinMaterial)
        }
    }

    /// Pull down to sync: the gesture that carries a touch platform's whole sync affordance.
    ///
    /// `refresh()` is fire-and-forget, so what holds the spinner up is the core's own progress:
    /// a short hold first, so a pass that has not raised itself yet is not read as one that
    /// never started, then the length of whatever it turns out to be. A refresh that starts no
    /// sync at all (offline, or nothing new on the server) clears after the hold alone. The same
    /// shape Android's `PullToRefreshBox` uses, so the two phones spin for the same duration.
    func pullToSync() async {
        model.refresh()
        // The spinner stays up until the core says the refresh has ended: a pass that finds
        // nothing and a re-dial it started included (docs/sync-progress.md).
        await model.untilMailRefreshEnds()
    }

    #endif

    /// The current scope's title. `listTitle` decides it, so the rule can be asserted without
    /// a window; see it in Mailcal.Sidebar.swift.
    var currentFolderName: String {
        listTitle(
            showingOutbox: model.showingOutbox,
            selectedAccount: model.selectedAccount,
            selectedFolder: model.selected,
            folders: model.folders
        )
    }
}
