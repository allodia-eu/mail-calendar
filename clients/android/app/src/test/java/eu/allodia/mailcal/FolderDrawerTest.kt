// The folder drawer's rules (docs/folder-pane.md), and the two that used to fail silently.
//
// Expansion was a `remember(accounts, selectedAccount)` seeded from the selection, so it reset on
// every recomposition that touched either one: opening a folder in one account shut the account
// beside it, and a relaunch shut them all. It is the core's now, and the core persists it, so
// what this file really pins is that the drawer never invents the state itself.
//
// The badge half is the same shape of bug from the other side: a count that renders at zero shows
// "0 unread" on every folder nobody has mail in, and a provider that reports no count at all
// (Gmail today) would show a confident zero for a folder it never looked at.
package eu.allodia.mailcal

import android.content.Context
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.rememberDrawerState
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotSelected
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.text.TextLayoutResult
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.GraphicsMode
import uniffi.mailcal_bindings.AccountFolderRow
import uniffi.mailcal_bindings.AccountRow
import uniffi.mailcal_bindings.FolderDelete
import uniffi.mailcal_bindings.FolderRole
import uniffi.mailcal_bindings.FolderRow

private fun ctx(): Context = RuntimeEnvironment.getApplication()

internal fun folder(
    key: String,
    name: String,
    role: FolderRole?,
    unread: UInt = 0u,
    parent: String? = null,
    depth: UInt = 0u,
    hasChildren: Boolean = false,
    expanded: Boolean = false,
    visible: Boolean = true,
    pending: Boolean = false,
    inTrash: Boolean = false,
    editable: Boolean = false,
    acceptsFolders: Boolean = false,
    acceptsMessages: Boolean = false,
) = FolderRow(
    key = key,
    name = name,
    role = role,
    unread = unread,
    parent = parent,
    depth = depth,
    hasChildren = hasChildren,
    expanded = expanded,
    visible = visible,
    pending = pending,
    inTrash = inTrash,
    delete = if (inTrash) FolderDelete.PERMANENT else FolderDelete.TRASH,
    editable = editable,
    acceptsFolders = acceptsFolders,
    acceptsMessages = acceptsMessages,
)

// One account's tree; `managesFolders` is false unless a test is about changing folders.
internal fun accountFolderRow(id: String, folders: List<FolderRow>, managesFolders: Boolean = false) =
    AccountFolderRow(id, folders, managesFolders)

@RunWith(RobolectricTestRunner::class)
class FolderDrawerTest {
    @get:Rule val compose = createComposeRule()

    private val expandToggles = mutableListOf<Pair<String, Boolean>>()
    private val folderToggles = mutableListOf<Triple<String, String, Boolean>>()
    private val selectedAccounts = mutableListOf<String?>()
    private val selectedFolders = mutableListOf<Pair<String, String>>()
    private var outboxOpened = 0

    private fun drawer(
        accounts: List<AccountRow>,
        accountFolders: List<AccountFolderRow>,
        selectedAccount: String? = null,
        unifiedUnread: UInt = 0u,
        queued: Int = 0,
        showingOutbox: Boolean = false,
    ) {
        compose.setContent {
            FolderDrawerScaffold(
                drawerState = rememberDrawerState(DrawerValue.Open),
                accounts = accounts,
                accountFolders = accountFolders,
                selectedAccount = selectedAccount,
                selectedFolder = null,
                unifiedUnread = unifiedUnread,
                queued = queued,
                showingOutbox = showingOutbox,
                onSelectAccount = { selectedAccounts.add(it) },
                onSelectFolder = { account, key -> selectedFolders.add(account to key) },
                onSetExpanded = { id, expanded -> expandToggles.add(id to expanded) },
                onSetFolderExpanded = { account, key, expanded ->
                    folderToggles.add(Triple(account, key, expanded))
                },
                onShowOutbox = { outboxOpened += 1 },
                content = {},
            )
        }
    }

    private fun account(id: String, email: String, expanded: Boolean) =
        AccountRow(id = id, email = email, name = "", expanded = expanded)

    // Real text measurement: the legacy graphics give every glyph no width, so nothing wraps.
    @GraphicsMode(GraphicsMode.Mode.NATIVE)
    @Test
    fun `an account's address too long for its row stays one line, never cut at a hyphen`() {
        val address = "team-orderconfirmations-and-deliveries@example.org"
        drawer(
            accounts = listOf(account("team", address, expanded = false)),
            accountFolders = listOf(accountFolderRow("team", emptyList())),
        )

        val layouts = mutableListOf<TextLayoutResult>()
        compose.onNodeWithText(address).performSemanticsAction(SemanticsActions.GetTextLayoutResult) {
            it(layouts)
        }
        val layout = layouts.single()
        // A break after the hyphen with a one-line limit would end the line at "team-".
        assertEquals(1, layout.lineCount)
        assertEquals(address.length, layout.getLineEnd(0))
        assertTrue("shortened rather than overflowing the row", layout.isLineEllipsized(0))
    }

    @Test
    fun `a folder inside a folder is drawn and its chevron shuts it without selecting it`() {
        drawer(
            accounts = listOf(account("work", "me@work.example", expanded = true)),
            accountFolders = listOf(
                accountFolderRow(
                    "work",
                    listOf(
                        folder("clients", "Clients", role = null, hasChildren = true, expanded = true),
                        folder("clients/acme", "Acme", role = null, parent = "clients", depth = 1u),
                    ),
                ),
            ),
        )

        compose.onNodeWithText("Clients").assertIsDisplayed()
        compose.onNodeWithText("Acme").assertIsDisplayed()

        // The chevron is its own target. Pressing it must report the toggle and select nothing:
        // opening a folder to see what is in it is not opening its mail.
        compose.onNodeWithContentDescription(L10n.a11y_collapse_folder(ctx())).performClick()
        assertEquals(listOf(Triple("work", "clients", false)), folderToggles)
        assertEquals(emptyList<Pair<String, String>>(), selectedFolders)
    }

    @Test
    fun `a folder the core marked hidden is not drawn at all`() {
        // What a shut `Clients` looks like coming back from the core: the row is still in the
        // list, carrying `visible = false`, and the drawer must leave it off screen rather than
        // working out for itself which parents are shut.
        drawer(
            accounts = listOf(account("work", "me@work.example", expanded = true)),
            accountFolders = listOf(
                accountFolderRow(
                    "work",
                    listOf(
                        folder("clients", "Clients", role = null, hasChildren = true),
                        folder(
                            "clients/acme",
                            "Acme",
                            role = null,
                            parent = "clients",
                            depth = 1u,
                            visible = false,
                        ),
                    ),
                ),
            ),
        )

        compose.onNodeWithText("Clients").assertIsDisplayed()
        compose.onNodeWithText("Acme").assertDoesNotExist()
    }

    @Test
    fun `a folder that holds no folders draws no chevron`() {
        // A chevron beside it would promise a tree that is not there.
        drawer(
            accounts = listOf(account("work", "me@work.example", expanded = true)),
            accountFolders = listOf(
                accountFolderRow("work", listOf(folder("w1", "Tenders", role = null))),
            ),
        )

        compose.onNodeWithText("Tenders").assertIsDisplayed()
        compose.onNodeWithContentDescription(L10n.a11y_expand_folder(ctx())).assertDoesNotExist()
        compose.onNodeWithContentDescription(L10n.a11y_collapse_folder(ctx())).assertDoesNotExist()
    }

    @Test
    fun `every expanded account shows its folders regardless of which is selected`() {
        drawer(
            accounts = listOf(
                account("work", "me@work.example", expanded = true),
                account("home", "me@home.example", expanded = true),
            ),
            // Folders the user made, so each keeps a name of its own to assert on: a folder with a
            // role is named by the app (rule 12), and both accounts' inboxes would read "Inbox".
            accountFolders = listOf(
                accountFolderRow("work", listOf(folder("w1", "Tenders", role = null))),
                accountFolderRow("home", listOf(folder("h1", "Receipts", role = null))),
            ),
            // "work" is selected; "home" must still be showing its folders.
            selectedAccount = "work",
        )

        compose.onNodeWithText("Tenders").assertIsDisplayed()
        compose.onNodeWithText("Receipts").assertIsDisplayed()
    }

    @Test
    fun `a known folder takes the app's name and a folder you made keeps yours`() {
        drawer(
            accounts = listOf(account("work", "me@work.example", expanded = true)),
            accountFolders = listOf(
                accountFolderRow(
                    "work",
                    listOf(
                        // What a server really calls them: the one name IMAP mandates, Exchange's
                        // word for the Trash, and Gmail's label id.
                        folder("w1", "INBOX", FolderRole.INBOX),
                        folder("w2", "Deleted Items", FolderRole.TRASH),
                        folder("w4", "IMPORTANT", FolderRole.IMPORTANT),
                        folder("w3", "Tenders", role = null),
                    ),
                ),
            ),
        )

        compose.onNodeWithText(L10n.folder_inbox(ctx())).assertIsDisplayed()
        compose.onNodeWithText(L10n.folder_trash(ctx())).assertIsDisplayed()
        compose.onNodeWithText("INBOX").assertDoesNotExist()
        compose.onNodeWithText("Deleted Items").assertDoesNotExist()
        compose.onNodeWithText(L10n.folder_important(ctx())).assertIsDisplayed()
        compose.onNodeWithText("IMPORTANT").assertDoesNotExist()
        // Only a role is renamed, a folder the user made keeps the name they gave it.
        compose.onNodeWithText("Tenders").assertIsDisplayed()
    }

    @Test
    fun `a collapsed account hides its folders even while it is the selected one`() {
        drawer(
            accounts = listOf(account("work", "me@work.example", expanded = false)),
            accountFolders = listOf(
                accountFolderRow("work", listOf(folder("w1", "Tenders", role = null))),
            ),
            selectedAccount = "work",
        )

        // Under the old rule this was impossible: being selected WAS being expanded. The folder
        // carries no role, so the name asserted on is one the drawer would really have drawn:
        // against a renamed folder this assertion could not fail.
        compose.onNodeWithText("Tenders").assertDoesNotExist()
    }

    @Test
    fun `the chevron reports the toggle to the core and navigates nowhere`() {
        drawer(
            accounts = listOf(account("work", "me@work.example", expanded = true)),
            accountFolders = listOf(
                accountFolderRow("work", listOf(folder("w1", "Work Inbox", FolderRole.INBOX))),
            ),
        )

        compose.onNodeWithContentDescription(L10n.a11y_collapse_account(ctx())).performClick()

        assertEquals(listOf("work" to false), expandToggles)
        // Expanding is not navigating: the selection must not have moved.
        assertTrue(selectedAccounts.isEmpty())
        assertTrue(selectedFolders.isEmpty())
    }

    @Test
    fun `the account row itself still selects the account`() {
        drawer(
            accounts = listOf(account("work", "me@work.example", expanded = true)),
            accountFolders = listOf(accountFolderRow("work", emptyList())),
        )

        compose.onNodeWithText("me@work.example").performClick()

        assertEquals(listOf<String?>("work"), selectedAccounts)
        // …and did not toggle the tree on the way past.
        assertTrue(expandToggles.isEmpty())
    }

    @Test
    fun `a folder tap names the account whose tree it is in, not the selected one`() {
        // Both accounts key their folder `archive`, as every provider does, so the key alone
        // says nothing about which mailbox to open (docs/folder-pane.md, rule 14). The names
        // differ only so the test can click one of them.
        drawer(
            accounts = listOf(
                account("work", "me@work.example", expanded = true),
                account("home", "me@home.example", expanded = true),
            ),
            accountFolders = listOf(
                accountFolderRow("work", listOf(folder("archive", "Work Filing", role = null))),
                accountFolderRow("home", listOf(folder("archive", "Home Filing", role = null))),
            ),
            // "work" is the selected account, and the tap is on the OTHER one's folder, which
            // is exactly the case a bare key gets wrong.
            selectedAccount = "work",
        )

        compose.onNodeWithText("Home Filing").performClick()

        assertEquals(listOf("home" to "archive"), selectedFolders)
        // One intent, not an account followed by a folder: two would race in the core, and the
        // account handler clears the folder the other one just set.
        assertTrue(selectedAccounts.isEmpty())
    }

    @Test
    fun `a count shows on the folder and on all inboxes but never at zero`() {
        // Two accounts, so each number on screen belongs to exactly one row, and so the All
        // Inboxes badge is the sum it claims to be (rule 7) rather than a repeat of the only
        // count in the fixture.
        drawer(
            accounts = listOf(
                account("work", "me@work.example", expanded = true),
                account("home", "me@home.example", expanded = true),
            ),
            accountFolders = listOf(
                accountFolderRow(
                    "work",
                    listOf(
                        folder("w1", "INBOX", FolderRole.INBOX, unread = 4u),
                        // Counted and empty, and never counted at all: both show nothing.
                        folder("w2", "Sent Items", FolderRole.SENT, unread = 0u),
                    ),
                ),
                accountFolderRow(
                    "home",
                    listOf(folder("h1", "INBOX", FolderRole.INBOX, unread = 1u)),
                ),
            ),
            unifiedUnread = 5u,
        )

        compose.onNodeWithText("4").assertIsDisplayed()
        compose.onNodeWithText("1").assertIsDisplayed()
        compose.onNodeWithText("5").assertIsDisplayed()
        // The count is announced as a sentence, not as a bare number beside a folder name.
        compose.onNodeWithContentDescription(L10n.a11y_unread_count(ctx(), 4)).assertExists()
        compose.onNodeWithText("0").assertDoesNotExist()
    }

    @Test
    fun `the Outbox is on screen only while something is waiting to be sent`() {
        drawer(
            accounts = listOf(account("work", "me@work.example", expanded = false)),
            accountFolders = emptyList(),
            queued = 0,
        )
        // An Outbox nobody has anything in is furniture that only ever says zero (rule 18).
        compose.onNodeWithText(L10n.folder_outbox(ctx())).assertDoesNotExist()
    }

    @Test
    fun `the Outbox badge counts what is waiting and says so in its own words`() {
        drawer(
            accounts = listOf(account("work", "me@work.example", expanded = false)),
            accountFolders = emptyList(),
            queued = 3,
        )
        compose.onNodeWithText(L10n.folder_outbox(ctx())).assertIsDisplayed()
        // Its own sentence, never the unread one: those are messages nobody has read, these are
        // messages nobody has received.
        compose.onNodeWithContentDescription(L10n.a11y_outbox_count(ctx(), 3)).assertExists()
        compose.onNodeWithContentDescription(L10n.a11y_unread_count(ctx(), 3)).assertDoesNotExist()

        compose.onNodeWithText(L10n.folder_outbox(ctx())).performClick()
        assertEquals(1, outboxOpened)
    }

    @Test
    fun `All Inboxes gives up the highlight while the Outbox is what is on screen`() {
        // Both selection scalars are null on the Outbox *and* on the unified inbox, so a drawer
        // reading them alone lights All Inboxes over the Outbox's own list.
        drawer(
            accounts = listOf(account("work", "me@work.example", expanded = false)),
            accountFolders = emptyList(),
            selectedAccount = null,
            queued = 2,
            showingOutbox = true,
        )
        compose.onNodeWithText(L10n.sidebar_all_inboxes(ctx())).assertIsNotSelected()
        compose.onNodeWithText(L10n.folder_outbox(ctx())).assertIsSelected()
    }
}
