// One Settings category's detail screen, split out of SettingsScreen.kt: the group cards for
// every category, in the same grouping as the macOS and Windows detail panels.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.AboutInfo
import uniffi.mailcal_bindings.AdvancedPage
import uniffi.mailcal_bindings.AllodiaAccountOffer
import uniffi.mailcal_bindings.AllodiaDevices
import uniffi.mailcal_bindings.AllodiaIntent
import uniffi.mailcal_bindings.AllodiaSubscriptionState
import uniffi.mailcal_bindings.Appearance
import uniffi.mailcal_bindings.DisplaySettings
import uniffi.mailcal_bindings.NewEventCalendars
import uniffi.mailcal_bindings.NotificationsPage
import uniffi.mailcal_bindings.QuoteSettings
import uniffi.mailcal_bindings.QuoteStyleKind
import uniffi.mailcal_bindings.SendAccountSetting
import uniffi.mailcal_bindings.SwipeActionKind
import uniffi.mailcal_bindings.SwipeSettings
import uniffi.mailcal_bindings.TimeFormat
import uniffi.mailcal_bindings.TimeZoneSnapshot
import uniffi.mailcal_bindings.MeetingServiceIntent
import uniffi.mailcal_bindings.VideoconferencingPage
import uniffi.mailcal_bindings.ViewMode
import uniffi.mailcal_bindings.WeekStart

// One category's screen: its group cards, in the same grouping as the macOS and Windows detail
// panels. The reset confirmation lives with the screen (the dialog outlives this scroll column).
@Composable
internal fun CategoryDetail(
    category: SettingsCategory,
    timeZone: TimeZoneSnapshot?,
    onSetTimeZone: (id: String) -> Unit,
    display: DisplaySettings,
    onSetTimeFormat: (TimeFormat) -> Unit,
    onSetAppearance: (Appearance) -> Unit,
    onSetWeekStart: (WeekStart) -> Unit,
    onSetVisibleHours: (Int) -> Unit,
    // Calendar, which calendar a new event is filed on: the core's `newEventCalendars`, whose rows
    // carry `isDefault` already resolved against what exists.
    newEventCalendars: NewEventCalendars,
    onSetDefaultCalendar: (account: String?, calendar: String?) -> Unit,
    // Videoconferencing, the core's page: the Jitsi server, the text it last refused and each
    // account's default meeting. Sending the field answers the page as the core left it.
    videoconferencing: VideoconferencingPage,
    onSetJitsiServer: (String) -> VideoconferencingPage,
    onSetDefaultMeeting: (account: String, choice: String?) -> Unit,
    // Videoconferencing's Zoom section: a Disconnect or a Cancel for the core, and Connect Zoom,
    // which binds the loopback the browser returns to first.
    onZoom: (MeetingServiceIntent) -> Unit = {},
    onConnectZoom: () -> Unit = {},
    mode: ViewMode,
    onSetMode: (ViewMode) -> Unit,
    onSetDarkMessages: (Boolean) -> Unit,
    quoteSettings: QuoteSettings,
    onSetQuoteStyle: (QuoteStyleKind) -> Unit,
    onSetQuoteStylePerMessage: (Boolean) -> Unit,
    sendAccount: SendAccountSetting,
    onSetDefaultSendAccount: (String?) -> Unit,
    swipe: SwipeSettings,
    onSetSwipeLeft: (SwipeActionKind) -> Unit,
    onSetSwipeRight: (SwipeActionKind) -> Unit,
    signatures: SignaturesUi,
    notifications: NotificationsPage,
    onSetNewMailNotifications: (Boolean) -> Unit,
    about: AboutInfo,
    analyticsEnabled: Boolean,
    onSetAnalytics: (Boolean) -> Unit,
    analyticsPayloadPreview: () -> String,
    allodia: AllodiaSettings,
    onAllodia: (AllodiaIntent) -> Unit,
    onAllodiaManage: () -> Unit,
    // The subscription, drawn under the account card while the core draws a section. Held by the
    // activity: buying leaves for Play's sheet or a browser.
    allodiaSubscription: AllodiaSubscriptionUi,
    allodiaDevices: AllodiaDevices?,
    onAllodiaSetUp: (AllodiaAccountOffer) -> Unit,
    advanced: AdvancedPage,
    onRequestReset: () -> Unit,
    accountsUi: AccountsSettingsUi,
    // Videoconferencing's account rows open that account's page under Accounts.
    onOpenAccount: (String) -> Unit = {},
    // Writing style and the own endpoint under Advanced, each null while the core does not offer
    // the writing assistant (docs/ai.md rule 4).
    writingStyle: WritingStyleUi? = null,
    aiEndpoint: AiEndpointUi? = null,
    rules: RulesUi = RulesUi(page = null, editor = null, onIntent = {}),
    labels: LabelsUi = LabelsUi(page = null, onIntent = {}),
    automaticReplies: AutomaticRepliesUi = AutomaticRepliesUi(page = null, onIntent = {}),
    // Another category, for a remedy that opens one: Writing style's way to the own endpoint.
    onOpenCategory: (SettingsCategory) -> Unit = {},
) {
    val ctx = LocalContext.current
    when (category) {
        // General, language, appearance, time zone, and the clock mail AND calendar both read.
        SettingsCategory.GENERAL -> {
            SettingsGroupCard(L10n.settings_language_heading(ctx), L10n.settings_language_description(ctx)) {
                LanguageSettingsCard()
            }
            Spacer(modifier = Modifier.height(8.dp))
            SettingsGroupCard(
                L10n.settings_appearance_heading(ctx),
                L10n.settings_appearance_description(ctx),
            ) {
                AppearanceSettingsRows(display = display, onSetAppearance = onSetAppearance)
            }
            Spacer(modifier = Modifier.height(8.dp))
            SettingsGroupCard(L10n.tz_picker_title(ctx), L10n.settings_timezone_description(ctx)) {
                TimeZoneSettingsRow(timeZone = timeZone, onSelect = onSetTimeZone)
            }
            Spacer(modifier = Modifier.height(8.dp))
            SettingsGroupCard(
                L10n.settings_time_format_heading(ctx),
                L10n.settings_time_format_description(ctx),
            ) {
                TimeFormatSettingsRows(display = display, onSetTimeFormat = onSetTimeFormat)
            }
        }

        // Calendar, the week's first day, and how much of the day the grid shows.
        SettingsCategory.CALENDAR -> {
            SettingsGroupCard(
                L10n.settings_week_start_heading(ctx),
                L10n.settings_week_start_description(ctx),
            ) {
                WeekStartSettingsRows(display = display, onSetWeekStart = onSetWeekStart)
            }
            Spacer(modifier = Modifier.height(8.dp))
            SettingsGroupCard(
                L10n.settings_horizon_heading(ctx),
                L10n.settings_horizon_description(ctx),
            ) {
                CalendarHorizonSettingsRows(display = display, onSetVisibleHours = onSetVisibleHours)
            }
            Spacer(modifier = Modifier.height(8.dp))
            SettingsGroupCard(
                L10n.settings_default_calendar_heading(ctx),
                L10n.settings_default_calendar_description(ctx),
            ) {
                DefaultCalendarSettingsRows(
                    offered = newEventCalendars,
                    onSetDefaultCalendar = onSetDefaultCalendar,
                )
            }
        }

        // Videoconferencing: the accounts that make meetings, while one does (docs/settings.md,
        // Videoconferencing), the Zoom accounts connected for meetings alone (rule 17), then the
        // person's Jitsi server (docs/conferencing.md, rule 13), then each account's default
        // (rule 10).
        SettingsCategory.VIDEOCONFERENCING -> {
            MeetingAccountsCard(accountsUi.state.snapshot.meetingAccounts, onOpenAccount)
            ZoomCard(videoconferencing.zoom, onZoom, onConnectZoom)
            SettingsGroupCard(
                L10n.settings_jitsi_server(ctx),
                L10n.settings_jitsi_server_hint(ctx),
            ) {
                JitsiServerRow(page = videoconferencing, onSetJitsiServer = onSetJitsiServer)
            }
            DefaultMeetingCard(videoconferencing.defaults, onSetDefaultMeeting)
        }

        // Reading, conversation grouping (list <-> thread), the message-row swipe gestures and the
        // message background in a dark app.
        SettingsCategory.READING -> {
            SettingsGroupCard(L10n.settings_grouping_heading(ctx), L10n.settings_grouping_description(ctx)) {
                StrategyRow(
                    label = L10n.settings_grouping_threaded(ctx),
                    selected = mode == ViewMode.THREADED,
                ) { onSetMode(ViewMode.THREADED) }
                StrategyRow(
                    label = L10n.settings_grouping_flat(ctx),
                    selected = mode == ViewMode.FLAT,
                ) { onSetMode(ViewMode.FLAT) }
            }
            Spacer(modifier = Modifier.height(8.dp))
            SettingsGroupCard(L10n.settings_swipe_heading(ctx), L10n.settings_swipe_description(ctx)) {
                SwipeActionsCard(swipe, onSetSwipeLeft, onSetSwipeRight)
            }
            Spacer(modifier = Modifier.height(8.dp))
            SettingsGroupCard(
                L10n.settings_dark_messages_heading(ctx),
                L10n.settings_dark_messages_description(ctx),
            ) {
                DarkMessagesSwitch(display.darkMessageBackground, onSetDarkMessages)
            }
        }

        // Composing, default reply/forward quote style + which account new mail is sent from.
        SettingsCategory.COMPOSING -> {
            SettingsGroupCard(L10n.quote_style_label(ctx), L10n.settings_composing_description(ctx)) {
                QuoteStyleCard(
                    quoteStyle = quoteSettings.style,
                    perMessage = quoteSettings.perMessage,
                    onSet = onSetQuoteStyle,
                    onSetPerMessage = onSetQuoteStylePerMessage,
                )
            }
            Spacer(modifier = Modifier.height(8.dp))
            SettingsGroupCard(
                L10n.settings_send_account_heading(ctx),
                L10n.settings_send_account_description(ctx),
            ) {
                DefaultSendAccountCard(sendAccount, onSetDefaultSendAccount)
            }
        }

        // Signatures, the library first, then the per-account defaults: an account picker with
        // nothing to pick says nothing, so a first-time user has to write one before the defaults
        // mean anything (docs/signatures.md).
        SettingsCategory.SIGNATURES -> {
            SettingsGroupCard(
                L10n.settings_signatures_library_heading(ctx),
                L10n.settings_signatures_library_description(ctx),
            ) {
                SignatureLibraryCard(signatures)
            }
            Spacer(modifier = Modifier.height(8.dp))
            SettingsGroupCard(
                L10n.settings_signatures_defaults_heading(ctx),
                L10n.settings_signatures_defaults_description(ctx),
            ) {
                AccountSignatureDefaultsCard(signatures)
            }
        }

        // Writing style: Learn, the library and each account's style (SettingsWritingStyle.kt).
        SettingsCategory.WRITING_STYLE -> writingStyle?.let {
            WritingStyleCategory(it) { onOpenCategory(SettingsCategory.ADVANCED) }
        }

        // Labels: the selected account's labels, their colours and the name check (SettingsLabels.kt).
        SettingsCategory.LABELS -> LabelsCategory(labels)

        // Rules: the selected account's server-side rules and the editor over them (SettingsRules.kt).
        SettingsCategory.RULES -> RulesCategory(rules)

        // Automatic replies: the selected account's reply and its form (SettingsAutomaticReplies.kt).
        SettingsCategory.AUTOMATIC_REPLIES -> AutomaticRepliesCategory(automaticReplies)

        // Notifications, the core's new-mail switch + the battery-exemption card
        // (SettingsNotifications.kt).
        SettingsCategory.NOTIFICATIONS -> NotificationsSettings(notifications, onSetNewMailNotifications)

        // Privacy, the usage-statistics opt-in the welcome screen asked about, withdrawable
        // here in a single tap. GDPR Art. 7(3): withdrawal must be as easy as giving. Turning
        // it off deletes the install id locally and asks the backend to erase what it holds.
        SettingsCategory.PRIVACY -> {
            SettingsGroupCard(
                L10n.settings_analytics_heading(ctx),
                L10n.settings_analytics_description(ctx),
            ) {
                AnalyticsCard(analyticsEnabled, onSetAnalytics, analyticsPayloadPreview)
            }
        }

        // The account with Allodia, which is not a mail account: no mailbox, no switcher entry,
        // and its token cannot touch mail. The category is only reachable in a build that carries
        // the registration, so this draws unconditionally.
        SettingsCategory.ALLODIA -> {
            AllodiaAccountCard(allodia, onAllodia, onAllodiaManage)
            // The subscription belongs to the account above it, so it is drawn under that card
            // and only while the core draws a section for it. A sign-in out takes it away until it
            // ends.
            if (allodiaSubscription.card.state != AllodiaSubscriptionState.Hidden &&
                allodia.card.browser == null
            ) {
                Spacer(modifier = Modifier.height(8.dp))
                AllodiaSubscriptionSection(
                    allodiaSubscription.card,
                    allodiaSubscription.store,
                    allodiaSubscription.actions,
                )
            }
        }

        // Accounts: Add account, what the person's other devices have to say, then every account,
        // mail or not, each opening a page of its own (SettingsAccounts.kt).
        SettingsCategory.ACCOUNTS -> AccountsSettings(
            ui = accountsUi,
            allodiaSyncCard = {
                AllodiaSyncCard(allodiaDevices, onAllodiaSetUp, accountsUi.onChange) { onAllodia(allodiaSignIn()) }
            },
        ) { entry, page -> AccountPage(entry, page, accountsUi) }

        // Advanced: the own AI endpoint while the assistant is offered (SettingsAiEndpoint.kt), then
        // the core's page: reset the local cache, confirmed by the dialog in SettingsScreen
        // (SettingsAdvanced.kt).
        SettingsCategory.ADVANCED -> {
            if (aiEndpoint?.form != null) {
                AiEndpointCard(aiEndpoint)
                Spacer(modifier = Modifier.height(8.dp))
            }
            AdvancedSettings(advanced, onRequestReset)
        }

        // Diagnostics has no inline detail, its hub row opens the full-screen DiagnosticsScreen
        // (DiagnosticsScreen.kt) directly, so this branch is never reached.
        SettingsCategory.DIAGNOSTICS -> Unit

        // About, the release, the support forum, and what the app is built on (SettingsAbout.kt).
        SettingsCategory.ABOUT -> AboutSection(about)
    }
}
