// Settings → Labels as a person meets it (docs/labels.md rules 13 to 20), drawn from what the core
// decided: the picker, each state of the selected account, and each label with exactly the controls
// its record offers, every one reaching its intent and one the record leaves out drawn nowhere.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertContentDescriptionEquals
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import uniffi.mailcal_bindings.ControlState
import uniffi.mailcal_bindings.LabelChangeKind
import uniffi.mailcal_bindings.LabelDeleteNote
import uniffi.mailcal_bindings.LabelNameCheck
import uniffi.mailcal_bindings.LabelNameProblem
import uniffi.mailcal_bindings.LabelPaletteColour
import uniffi.mailcal_bindings.LabelRow
import uniffi.mailcal_bindings.LabelsAccount
import uniffi.mailcal_bindings.LabelsIntent
import uniffi.mailcal_bindings.LabelsKept
import uniffi.mailcal_bindings.LabelsListState
import uniffi.mailcal_bindings.LabelsOffer
import uniffi.mailcal_bindings.LabelsOutcome
import uniffi.mailcal_bindings.LabelsPage
import uniffi.mailcal_bindings.LabelsResult
import uniffi.mailcal_bindings.Swatch

private val ADA_LABELS = LabelsAccount("acc-ada", "ada@test.local", LabelsOffer.OFFERED)
private val GRACE_LABELS = LabelsAccount("acc-grace", "grace@test.local", LabelsOffer.NOT_OFFERED)
private val BLUE = LabelPaletteColour(
    "#2563eb",
    Swatch("#dbeafe", "#1e3a8a", "#93c5fd"),
    Swatch("#1e3a8a", "#dbeafe", "#3b82f6"),
)

internal fun labelRowOf(
    name: String,
    waiting: Boolean = false,
    controls: ControlState? = FREE,
) = LabelRow(
    look = labelLook(name),
    waiting = waiting,
    rename = controls,
    recolour = controls,
    delete = controls,
)

internal fun labelsPage(
    state: LabelsListState = LabelsListState.LISTED,
    labels: List<LabelRow> = emptyList(),
    accounts: List<LabelsAccount> = listOf(ADA_LABELS, GRACE_LABELS),
    creating: List<String> = emptyList(),
    add: ControlState? = FREE,
    kept: LabelsKept = LabelsKept.ACCOUNT,
    note: LabelDeleteNote = LabelDeleteNote.PLAIN,
    outcome: LabelsOutcome? = null,
) = LabelsPage(
    accounts = accounts,
    selected = accounts.firstOrNull()?.accountId,
    picker = FREE,
    refresh = FREE,
    state = state,
    labels = labels,
    creating = creating,
    add = add,
    colours = listOf(BLUE),
    maxNameLen = 40u,
    kept = kept,
    deleteNote = note,
    work = null,
    outcome = outcome,
)

@RunWith(RobolectricTestRunner::class)
class SettingsLabelsTest {
    @get:Rule val compose = createComposeRule()

    private val ctx = RuntimeEnvironment.getApplication()
    private val sent = mutableListOf<LabelsIntent>()
    private val asked = mutableListOf<Triple<String, String, String?>>()
    private var opened = 0
    private var closed = 0
    private var page by mutableStateOf<LabelsPage?>(labelsPage())
    private var onPage by mutableStateOf(true)
    private var check: (String) -> LabelNameCheck = { LabelNameCheck.Valid }

    private fun show(shown: LabelsPage) {
        page = shown
        compose.setContent {
            Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                if (onPage) {
                    LabelsCategory(
                        LabelsUi(
                            page = page,
                            onIntent = { sent += it },
                            nameCheck = { account, name, renaming ->
                                asked += Triple(account, name, renaming)
                                check(name)
                            },
                            onOpened = { opened += 1 },
                            onClosed = { closed += 1 },
                        ),
                    )
                }
            }
        }
        compose.waitForIdle()
    }

    private fun row(name: String) = labelRowTag("kw:$name")

    @Test
    fun opening_and_leaving_the_page_tell_the_core() {
        show(labelsPage())
        assertEquals(1, opened)
        onPage = false
        compose.waitForIdle()
        assertEquals(1, closed)
    }

    @Test
    fun the_picker_lists_every_account_with_its_offer_and_selects_one() {
        show(labelsPage())
        compose.onNodeWithTag("$LABELS_TAG-account").performClick()
        compose.onNodeWithText("grace@test.local · ${L10n.labels_offer_not_offered(ctx)}").performClick()
        assertEquals(listOf<LabelsIntent>(LabelsIntent.SelectAccount(GRACE_LABELS.accountId)), sent)
    }

    @Test
    fun each_state_says_what_it_is() {
        show(labelsPage(state = LabelsListState.LOADING))
        compose.onNodeWithText(L10n.labels_loading(ctx)).assertExists()
        page = labelsPage(state = LabelsListState.NOT_CONNECTED)
        compose.onNodeWithText(L10n.labels_not_connected(ctx)).assertExists()
        page = labelsPage(state = LabelsListState.NOT_OFFERED, add = null)
        compose.onNodeWithText(L10n.labels_not_offered(ctx)).assertExists()
        compose.onNodeWithTag("$LABELS_TAG-new").assertDoesNotExist()
        page = labelsPage(state = LabelsListState.LISTED)
        compose.onNodeWithText(L10n.labels_empty(ctx)).assertExists()
        page = labelsPage(accounts = emptyList(), state = LabelsListState.NO_ACCOUNTS)
        compose.onNodeWithText(L10n.labels_no_accounts(ctx)).assertExists()
        compose.onNodeWithTag("$LABELS_TAG-account").assertDoesNotExist()
    }

    @Test
    fun a_failed_read_says_so_and_try_again_refreshes() {
        show(labelsPage(state = LabelsListState.FAILED))
        compose.onNodeWithText(L10n.labels_read_failed(ctx)).assertExists()
        compose.onNodeWithTag("$LABELS_TAG-try-again").performClick()
        assertEquals(listOf<LabelsIntent>(LabelsIntent.Refresh), sent)
    }

    @Test
    fun a_device_that_keeps_the_names_says_so() {
        show(labelsPage(kept = LabelsKept.DEVICE, labels = listOf(labelRowOf("Work"))))
        compose.onNodeWithText(L10n.labels_kept_on_device(ctx)).assertExists()
        page = labelsPage(kept = LabelsKept.ACCOUNT, labels = listOf(labelRowOf("Work")))
        compose.onNodeWithText(L10n.labels_kept_on_device(ctx)).assertDoesNotExist()
    }

    @Test
    fun a_row_offers_only_the_controls_its_record_has() {
        show(labelsPage(labels = listOf(labelRowOf("Work", controls = null), labelRowOf("Home"))))
        compose.onNodeWithText("Work").assertExists()
        compose.onNodeWithTag("${row("Work")}-rename").assertDoesNotExist()
        compose.onNodeWithTag("${row("Work")}-delete").assertDoesNotExist()
        compose.onNodeWithTag("${row("Home")}-rename").assertExists()
        compose.onNodeWithTag("${row("Home")}-colour").assertExists()
    }

    @Test
    fun a_label_that_waits_says_so_and_holds_its_controls() {
        val held = ControlState(enabled = false, running = false)
        show(labelsPage(labels = listOf(labelRowOf("Work", waiting = true, controls = held)), creating = listOf("Taxes")))
        compose.onNodeWithTag("${row("Work")}-waiting").assertExists()
        compose.onNodeWithTag("${row("Work")}-rename").assertIsNotEnabled()
        compose.onNodeWithTag("$LABELS_TAG-creating-0").assertExists()
        compose.onNodeWithText("Taxes").assertExists()
    }

    @Test
    fun new_label_checks_the_name_as_it_is_typed_and_sends_name_and_colour() {
        check = { if (it == "Work") LabelNameCheck.Refused(LabelNameProblem.Taken) else LabelNameCheck.Valid }
        show(labelsPage(labels = listOf(labelRowOf("Work"))))
        compose.onNodeWithTag("$LABELS_TAG-new").performScrollTo().performClick()
        compose.onNodeWithTag("$LABELS_TAG-name").performTextInput("Work")
        compose.onNodeWithText(L10n.labels_name_taken(ctx)).assertExists()
        compose.onNodeWithTag("$LABELS_TAG-confirm").assertIsNotEnabled()
        assertEquals(Triple("acc-ada", "Work", null), asked.last())
        compose.onNodeWithTag("$LABELS_TAG-name").performTextInput("s")
        compose.onNodeWithTag("$LABELS_TAG-colour-#2563eb").performClick()
        compose.onNodeWithTag("$LABELS_TAG-confirm").assertIsEnabled().performClick()
        assertEquals(listOf<LabelsIntent>(LabelsIntent.Create("Works", "#2563eb")), sent)
    }

    @Test
    fun a_rename_names_the_label_to_the_check_and_is_no_change_to_its_own_name() {
        show(labelsPage(labels = listOf(labelRowOf("Work"))))
        compose.onNodeWithTag("${row("Work")}-rename").performClick()
        compose.onNodeWithTag("$LABELS_TAG-confirm").assertIsNotEnabled()
        compose.onNodeWithTag("$LABELS_TAG-name").performTextReplacement("Work2")
        compose.waitForIdle()
        assertEquals(Triple("acc-ada", "Work2", "kw:Work"), asked.last())
        compose.onNodeWithTag("$LABELS_TAG-confirm").performClick()
        assertEquals(listOf<LabelsIntent>(LabelsIntent.Rename("kw:Work", "Work2")), sent)
    }

    @Test
    fun colour_sends_the_palette_colour_or_none() {
        show(labelsPage(labels = listOf(labelRowOf("Work"))))
        compose.onNodeWithTag("${row("Work")}-colour").performClick()
        compose.onNodeWithTag("$LABELS_TAG-colour-#2563eb").performClick()
        compose.onNodeWithTag("${row("Work")}-colour").performClick()
        compose.onNodeWithTag("$LABELS_TAG-colour-none").performClick()
        assertEquals(
            listOf<LabelsIntent>(LabelsIntent.Recolour("kw:Work", "#2563eb"), LabelsIntent.Recolour("kw:Work", null)),
            sent,
        )
    }

    @Test
    fun a_colour_is_spoken_by_its_place_in_the_palette_and_the_chosen_one_says_so() {
        show(labelsPage(labels = listOf(labelRowOf("Work"))))
        compose.onNodeWithTag("${row("Work")}-colour").performClick()
        val swatch = compose.onNodeWithTag("$LABELS_TAG-colour-#2563eb")
        swatch.assertContentDescriptionEquals(L10n.labels_colour_number(ctx, "1", 1))
        swatch.assertIsSelected()
    }

    @Test
    fun delete_asks_first_naming_the_label_and_what_the_account_adds() {
        show(labelsPage(labels = listOf(labelRowOf("Work")), note = LabelDeleteNote.SUBLABELS_STAY))
        compose.onNodeWithTag("${row("Work")}-delete").performClick()
        compose.onNodeWithText(L10n.labels_delete_title(ctx, "Work")).assertExists()
        compose.onNodeWithText(LabelsWords.deleteMessage(ctx, LabelDeleteNote.SUBLABELS_STAY)).assertExists()
        assertEquals(emptyList<LabelsIntent>(), sent)
        compose.onNodeWithText(L10n.labels_delete_confirm(ctx)).performClick()
        assertEquals(listOf<LabelsIntent>(LabelsIntent.Delete("kw:Work")), sent)
    }

    @Test
    fun a_lasting_outcome_is_a_line_and_a_transient_one_is_not() {
        val failed = LabelsOutcome(1uL, LabelChangeKind.CREATE, LabelsResult.NameTaken, transient = false, fromPicker = false)
        show(labelsPage(outcome = failed))
        compose.onNodeWithTag("$LABELS_TAG-outcome").assertExists()
        page = labelsPage(outcome = LabelsOutcome(2uL, LabelChangeKind.DELETE, LabelsResult.Done, transient = true, fromPicker = false))
        compose.onNodeWithTag("$LABELS_TAG-outcome").assertDoesNotExist()
    }
}
