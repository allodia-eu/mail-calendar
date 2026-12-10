// The in-app account-setup form for the Android client, shown on first run when the
// OS secure store holds no config yet. It collects the mail-server endpoints + credentials,
// hands them to the Rust core (accountConfigToml / jmapAccountConfigToml) which validates them
// and returns the config TOML to store, then starts the connect. Replaces the old plaintext
// account.toml seed file. Split into its own file to keep MainActivity under the 500-line limit.
package eu.allodia.mailcal

import android.content.Context
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.AccountCapability
import uniffi.mailcal_bindings.AccountSetup
import uniffi.mailcal_bindings.AccountKind as CoreAccountKind
import uniffi.mailcal_bindings.SetupChoice
import uniffi.mailcal_bindings.ConnectionSecurity
import uniffi.mailcal_bindings.JmapSetup
import uniffi.mailcal_bindings.MailServerKind

// How long typing must pause before we probe a JMAP server for OAuth support. The probe is
// several network round trips, so firing it per keystroke would hammer half-typed domains.
internal const val JMAP_SIGNIN_PROBE_DEBOUNCE_MS = 600L

// The manual setup form (the 3-tab picker). Reached on first run, when adding another account,
// or as the "Set up manually" escape from the email-first detection flow, which prefills the
// email (and, when it found servers the user chose to edit, the host fields + starting tab) and
// shows [note] explaining why detection routed here.
//
// [onConnect] receives the assembled IMAP AccountSetup and [onConnectJmap] the JMAP JmapSetup;
// each validates via the core and starts the connect, returning null on success or an error
// message to display inline (the core rejects empty/invalid fields). For IMAP the four login
// fields are required; SMTP and CalDAV are optional and passed as null when blank. For JMAP the
// email plus the secret are required, one field, since a password and an API token are
// interchangeable to the core; the server is optional (the core derives it from the email
// domain). [onCancel], when non-null, shows a Cancel button, used
// when adding another account (the first account can't be cancelled).
@androidx.compose.runtime.Composable
internal fun AccountSetupScreen(
    externalError: String? = null,
    // A connect that ran somewhere else and came back refused. `addAccount` connects on its own
    // thread, so its answer cannot be the return of `onConnect`; it arrives here instead, and is
    // answered on this form exactly as one of its own would be.
    externalFailure: ConnectFailure? = null,
    onCancel: (() -> Unit)? = null,
    signingIn: Boolean = false,
    signingInGoogle: Boolean = false,
    connecting: Boolean = false,
    // A provider's sign-in, with the uses chosen for the account; null asks for everything.
    onSignInMicrosoft: (String?, List<AccountCapability>?) -> Unit = { _, _ -> },
    onSignInGoogle: (String?, List<AccountCapability>?) -> Unit = { _, _ -> },
    onConnect: (AccountSetup) -> ConnectFailure?,
    onConnectJmap: (JmapSetup) -> ConnectFailure?,
    // Asks the core whether this JMAP server offers discoverable OAuth sign-in. Blocking, so the
    // caller runs it off-main; null (the default) means "never offer it", which keeps every
    // existing preview and test rendering the plain form.
    onCheckJmapSignIn: (suspend (String, String) -> Boolean)? = null,
    // The port a server of each kind conventionally uses, answered by the core. Null (the
    // default) suggests no port, which keeps every preview and JVM test rendering the plain form
    // without reaching the cdylib; a blank port submits a bare host, and the core resolves it to
    // the same number this would have offered.
    standardPort: ((MailServerKind, ConnectionSecurity) -> Int)? = null,
    // Starts the JMAP browser sign-in for the typed email + server.
    onSignInJmap: (String, String) -> Unit = { _, _ -> },
    signingInJmap: Boolean = false,
    // Asks the typed mail server what it accepts. Null where there is no core to ask, which is a
    // preview or a test: the pane then simply never offers a sign-in.
    onCheckImapAuth: (suspend (uniffi.mailcal_bindings.ImapLoginRequest) -> uniffi.mailcal_bindings.ImapAuthOffer)? = null,
    onSignInImap: ((uniffi.mailcal_bindings.ImapLoginRequest) -> Unit)? = null,
    signingInImap: Boolean = false,
    // The sign-in with Nextcloud the calendar and contacts type offers once its server answers,
    // and the Nextcloud type's own, from the server's address alone.
    nextcloud: NextcloudSetupUi = NextcloudSetupUi(),
    initialKind: AccountKind = AccountKind.PASSWORD,
    // Which account types the picker shows, [AccountKind.offered] for what this build carries.
    // Passed in rather than read here so the form stays renderable without the core: every kind
    // by default, which is what a JVM test wants and what MainActivity overrides.
    offeredKinds: List<AccountKind> = AccountKind.entries,
    prefillEmail: String = "",
    prefillImapHost: String = "",
    prefillSmtpHost: String = "",
    prefillJmapServer: String = "",
    prefillCaldav: String = "",
    prefillCarddav: String = "",
    note: String? = null,
    // The uses a Microsoft or Google sign-in offers for the address typed (the core's
    // `provider_setup_choices`). Null where there is no core to ask, a preview or a test, which
    // offers no choice and asks for everything.
    providerChoices: ((CoreAccountKind, String) -> List<SetupChoice>)? = null,
) {
    var kind by remember { mutableStateOf(initialKind) }
    var imapHost by remember { mutableStateOf(prefillImapHost) }
    var username by remember { mutableStateOf(prefillEmail) }
    var password by remember { mutableStateOf("") }
    var smtpHost by remember { mutableStateOf(prefillSmtpHost) }
    // Each server's port and connection security. The host fields hold the name alone; the port
    // sits beside it, where the user can see and change it.
    var servers by remember(standardPort) {
        mutableStateOf(standardPort?.let(ManualServerPair::fromCore) ?: ManualServerPair())
    }
    var caldavBaseUrl by remember { mutableStateOf(prefillCaldav) }
    var nextcloudServer by remember { mutableStateOf("") }
    var carddavBaseUrl by remember { mutableStateOf(prefillCarddav) }
    // The calendar-and-contacts type's first server, marked when Connect found neither typed.
    var davMissing by remember { mutableStateOf(false) }
    // What a Microsoft or Google sign-in is to be used for, offered for the address typed.
    val providerKind = when (kind) {
        AccountKind.MICROSOFT -> CoreAccountKind.MICROSOFT
        AccountKind.GOOGLE -> CoreAccountKind.GOOGLE
        else -> null
    }
    val providerOffer = remember(providerKind, username, providerChoices) {
        val choices = providerKind?.let { providerChoices?.invoke(it, username.trim()) }.orEmpty()
        UseOffer(choices)
    }
    val providerToggles = remember(providerOffer) { UseToggles(providerOffer) }
    fun providerUses(): List<AccountCapability>? =
        providerToggles.chosen().uses.takeIf { providerToggles.choosing }
    // JMAP reuses the shared username/password state (only one kind is active at a time), the
    // secret is one field, whether the server issued a password or an API token.
    var jmapServer by remember { mutableStateOf(prefillJmapServer) }
    // Whether this JMAP server advertises OAuth sign-in. Starts false and only ever becomes true
    // after the core says so, so we never show a button that dead-ends. Re-probed (debounced) as
    // the address/server is typed.
    var jmapSignInOffered by remember { mutableStateOf(false) }
    // Gates the Google sign-in button: the user must confirm they've signed up for Early Access
    // before we open the browser (Google hard-blocks anyone not on the allow-list).
    var googleEarlyAccessConfirmed by remember { mutableStateOf(false) }
    var ownFailure by remember { mutableStateOf<ConnectFailure?>(null) }
    // Whichever connect answered last. The two cannot both be live: a submit clears its own
    // before it starts, and the activity clears the outside one when the form closes.
    val failure = ownFailure ?: externalFailure
    // A different certificate is a different decision, so an acceptance never carries over to
    // one nobody has been shown.
    var certificateAccepted by remember(failure?.certificate) { mutableStateOf(false) }
    // The transport's own words, but not while the certificate panel is up: that panel says the
    // same thing in the reader's language and with the certificate beside it. A refusal on a
    // route that cannot carry an exception keeps its message, because nothing else would say it.
    val error = failure
        ?.takeIf { it.certificate == null || (kind != AccountKind.PASSWORD && kind != AccountKind.DAV) }
        ?.message
    // What the typed mail server said it accepts.
    var imapAuth by remember { mutableStateOf<ImapAuthState>(ImapAuthState.Password) }
    val ctx = LocalContext.current

    val canConnect =
        servers.imap.namesServer(imapHost) && username.isNotBlank() && password.isNotBlank()
    // JMAP needs an email and the secret; the server may be left blank.
    val canConnectJmap = username.isNotBlank() && password.isNotBlank()

    // Probe whether this server offers OAuth sign-in, debounced so it runs when typing settles
    // rather than on every keystroke, the check is several network round trips. Keyed on the JMAP
    // tab plus the two fields that identify the server, so switching tabs or editing the address
    // re-probes and a stale "offered" can never survive a change of server.
    if (onCheckJmapSignIn != null) {
        androidx.compose.runtime.LaunchedEffect(kind, username, jmapServer) {
            jmapSignInOffered = false
            if (kind != AccountKind.JMAP || !username.contains('@')) {
                return@LaunchedEffect
            }
            kotlinx.coroutines.delay(JMAP_SIGNIN_PROBE_DEBOUNCE_MS)
            jmapSignInOffered = onCheckJmapSignIn(username, jmapServer)
        }
    }

    // The same question of the typed mail server, debounced the same way. The password field is
    // on screen until an answer says the server refuses passwords (`showsPassword`), and then it
    // and Connect go; any other answer only adds the button or a line of explanation. Every edit
    // that re-asks starts from the password answer, so the field returns until the new answer.
    if (onCheckImapAuth != null) {
        androidx.compose.runtime.LaunchedEffect(kind, username, imapHost, servers) {
            imapAuth = ImapAuthState.Password
            if (kind != AccountKind.PASSWORD || !username.contains('@') ||
                !servers.imap.namesServer(imapHost)
            ) {
                return@LaunchedEffect
            }
            kotlinx.coroutines.delay(JMAP_SIGNIN_PROBE_DEBOUNCE_MS)
            imapAuth = ImapAuthState.of(
                onCheckImapAuth(
                    typedImapLoginRequest(username, imapHost, smtpHost, caldavBaseUrl, servers)
                )
            )
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            // The setup form is top-aligned and not inside a Scaffold, so it must clear the
            // system bars itself (the app is edge-to-edge); without this the title sits under
            // the clock and the Connect button under the navigation bar on a real device.
            .systemBarsPadding()
            .imePadding()
            .verticalScroll(rememberScrollState())
            .padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(text = L10n.setup_title(ctx), style = MaterialTheme.typography.headlineSmall)

        // Shown when the email-first flow routed here (nothing found, offline, an
        // unsupported provider) so the user knows why they're entering settings by hand.
        if (note != null) {
            Text(
                text = note,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }

        AccountKindPicker(offeredKinds, kind) { kind = it }

        when (kind) {
            AccountKind.MICROSOFT -> {
                Text(
                    text = if (providerToggles.choosing) {
                        L10n.setup_microsoft_choice_note(ctx)
                    } else {
                        L10n.setup_microsoft_note(ctx)
                    },
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                UsesChoices(providerToggles)
            }
            AccountKind.GOOGLE -> {
                Text(
                    text = if (providerToggles.choosing) {
                        L10n.setup_google_choice_note(ctx)
                    } else {
                        L10n.setup_google_note(ctx)
                    },
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                UsesChoices(providerToggles)
                GoogleEarlyAccessInfo(googleEarlyAccessConfirmed) { googleEarlyAccessConfirmed = it }
            }
            AccountKind.DAV -> DavManualFields(
                login = username,
                onLogin = { username = it },
                caldav = caldavBaseUrl,
                onCaldav = {
                    caldavBaseUrl = it
                    davMissing = false
                },
                carddav = carddavBaseUrl,
                onCarddav = {
                    carddavBaseUrl = it
                    davMissing = false
                },
                password = password,
                onPassword = { password = it },
                caldavMissing = davMissing,
                nextcloud = nextcloud,
                connecting = connecting,
            )
            AccountKind.NEXTCLOUD -> NextcloudManualFields(nextcloudServer, { nextcloudServer = it }, nextcloud, connecting)
            AccountKind.JMAP -> {
                Text(
                    text = L10n.setup_jmap_note(ctx),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                SetupField(username, { username = it }, L10n.setup_field_email(ctx), keyboardType = KeyboardType.Email)
                // Offered above the secret field, but never instead of it: discovery can fail on
                // any server, so the manual path stays present and usable at all times.
                JmapSignInOffer(
                    offered = jmapSignInOffered,
                    signingIn = signingInJmap,
                    onClick = { onSignInJmap(username, jmapServer) },
                )
                PasswordField(password, { password = it }, L10n.setup_jmap_secret_placeholder(ctx))
                SetupField(jmapServer, { jmapServer = it }, L10n.setup_jmap_server_placeholder(ctx))
                Text(
                    text = L10n.setup_jmap_secret_note(ctx),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            AccountKind.PASSWORD -> {
                Text(
                    text = L10n.setup_description(ctx),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                ServerRow(
                    host = imapHost,
                    onHostChange = { imapHost = it },
                    label = L10n.setup_field_mail_server(ctx),
                    placeholder = L10n.setup_hint_imap(ctx),
                    field = servers.imap,
                    onFieldChange = { servers = servers.copy(imap = it) },
                    ctx = ctx,
                )
                SetupField(username, { username = it }, L10n.setup_field_email(ctx), keyboardType = KeyboardType.Email)
                if (imapAuth.offersSignIn || imapAuth.explainsRegistration) {
                    ImapAuthExplanation(imapAuth)
                }
                // Offered above the password field, but never instead of it: the manual pane is
                // where somebody lands when nothing was detected, and a server that declines
                // sign-in must still be connectable from here.
                if (imapAuth.offersSignIn && onSignInImap != null) {
                    SignInButton(
                        enabled = !signingInImap,
                        signingIn = signingInImap,
                        label = L10n.setup_imap_signin_button(ctx),
                    ) {
                        onSignInImap(
                            typedImapLoginRequest(username, imapHost, smtpHost, caldavBaseUrl, servers)
                        )
                    }
                }
                // Not where the server refuses passwords: the field would be a dead end.
                if (imapAuth.showsPassword) {
                    PasswordField(password, { password = it }, L10n.setup_field_password(ctx))
                }
                ServerRow(
                    host = smtpHost,
                    onHostChange = { smtpHost = it },
                    label = L10n.setup_field_smtp_optional(ctx),
                    placeholder = L10n.setup_hint_smtp(ctx),
                    field = servers.smtp,
                    onFieldChange = { servers = servers.copy(smtp = it) },
                    ctx = ctx,
                )
                SetupField(caldavBaseUrl, { caldavBaseUrl = it }, L10n.setup_field_caldav_optional(ctx))
                SetupField(carddavBaseUrl, { carddavBaseUrl = it }, L10n.setup_field_carddav_optional(ctx))
            }
        }

        val message = error ?: externalError
        if (message != null) {
            Text(
                text = message,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.error,
            )
        }
        // Only an IMAP account's stored config carries an exception, so a refusal on any other
        // route is reported and not offered: taking an answer and ignoring it is worse than not
        // asking (docs/certificate-exceptions.md -> Known gaps).
        val refused = failure?.certificate?.takeIf { kind == AccountKind.PASSWORD || kind == AccountKind.DAV }
        refused?.let {
            CertificateExceptionPanel(it, certificateAccepted) { on -> certificateAccepted = on }
        }
        val certificateOk = refused == null || certificateAccepted

        when (kind) {
            AccountKind.MICROSOFT -> Button(
                onClick = { onSignInMicrosoft(username.ifBlank { null }, providerUses()) },
                enabled = !signingIn,
                modifier = Modifier.fillMaxWidth(),
            ) {
                if (signingIn) {
                    CircularProgressIndicator(modifier = Modifier.size(18.dp))
                } else {
                    Text(L10n.setup_microsoft_signin(ctx))
                }
            }
            // Disabled until the Early Access checkbox is confirmed (and never while a sign-in is
            // already running).
            AccountKind.GOOGLE -> GoogleSignInButton(
                enabled = googleEarlyAccessConfirmed && !signingInGoogle,
                signingIn = signingInGoogle,
                onClick = { onSignInGoogle(username.ifBlank { null }, providerUses()) },
            )
            AccountKind.JMAP -> ConnectButton(
                enabled = canConnectJmap && !connecting,
                connecting = connecting,
                label = L10n.action_connect(ctx),
                onClick = {
                    ownFailure = onConnectJmap(
                        JmapSetup(
                            email = username,
                            serverUrl = jmapServer.ifBlank { null },
                            password = password,
                        ),
                    )
                },
            )
            AccountKind.PASSWORD -> if (imapAuth.showsPassword) ConnectButton(
                enabled = canConnect && !connecting && certificateOk,
                connecting = connecting,
                label = L10n.action_connect(ctx),
                onClick = {
                    ownFailure = onConnect(
                        AccountSetup(
                            imapHost = servers.imap.dial(imapHost),
                            username = username,
                            password = password,
                            smtpHost = smtpHost.ifBlank { null }
                                ?.let { servers.smtp.dial(it) },
                            caldavBaseUrl = caldavBaseUrl.ifBlank { null },
                            imapSecurity = servers.imap.security,
                            smtpSecurity = servers.smtp.security,
                            // Set only on a re-submit somebody asked for after being shown the
                            // certificate; it is stored with the account, so no later connect
                            // asks again.
                            acceptedCertificate = if (certificateAccepted) refused else null,
                            carddavBaseUrl = carddavBaseUrl.ifBlank { null },
                        ),
                    )
                },
            )
            // The pane draws its own sign-in, beside what it says while it runs.
            AccountKind.NEXTCLOUD -> Unit
            AccountKind.DAV -> ConnectButton(
                enabled = username.isNotBlank() && password.isNotBlank() && !connecting && certificateOk,
                connecting = connecting,
                label = L10n.action_connect(ctx),
                onClick = {
                    val uses = SetupUses.davUses(caldavBaseUrl, carddavBaseUrl)
                    if (uses == null) {
                        // No server typed is no account: the calendar's is the one to start with.
                        davMissing = true
                    } else {
                        ownFailure = onConnect(
                            davSetup(
                                login = username,
                                password = password,
                                caldav = caldavBaseUrl,
                                carddav = carddavBaseUrl,
                                uses = uses,
                                accepted = if (certificateAccepted) refused else null,
                            ),
                        )
                    }
                },
            )
        }
        // Only when adding another account: back out to the running app.
        if (onCancel != null) {
            TextButton(onClick = onCancel, modifier = Modifier.fillMaxWidth()) {
                Text(L10n.action_cancel(ctx))
            }
        }
    }
}
