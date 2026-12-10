# Signing in with Nextcloud

The cross-platform contract for connecting a calendar and contacts account at a Nextcloud server
through Nextcloud's own sign-in for native apps, [Login Flow v2][flow], instead of a username and
a hand-made app password.

Nextcloud offers no OAuth an installed app could use: its `oauth2` app registers confidential
clients only, without PKCE or dynamic registration, so [`mail-oauth.md`](mail-oauth.md) rule 13
finds nothing there. Login Flow v2 is the route Nextcloud documents for its own clients and for
DAVx5, and the only one that works behind an organisation's single sign-on, where there is no
password to type and the login name is often an opaque id.

The shared core (`mailcal-nextcloud` for the protocol, `mailcal-account` for the stored account,
the bindings for the surfaces) owns every decision; a client owns what it draws and the browser.

[flow]: https://docs.nextcloud.com/server/latest/developer_manual/client_apis/LoginFlow/index.html#login-flow-v2

## The rules

1. **The server says it is Nextcloud, or nothing is offered.** The question is the one Nextcloud's
   own clients ask: `GET {root}/status.php`, answered by an installed server that is not in
   maintenance and names `"productname": "Nextcloud"`. The Theming settings cannot change that
   name. They can change the instance name a `WWW-Authenticate` realm carries, so the realm is
   never read, and neither is a cookie. ownCloud and ownCloud Infinite Scale answer the same
   document with their own names and get the password form.

   **It is asked only of a server whose DAV endpoint is a PHP script**, a path segment ending in
   `.php`, as Nextcloud's `/remote.php/dav/` and SabreDAV's `/dav.php/` are. A server that runs
   no PHP can read a request for `status.php` as a probe for exploitable scripts and ban the
   address that sent it: Stalwart's default port-scanning rule does, with no expiry, and so do
   fail2ban-style rules. The endpoint is the address as typed or stored, or where detection's
   `.well-known` hop landed. An address that names no endpoint, a bare host or its `.well-known`,
   costs one unauthenticated `PROPFIND` of the server's own `.well-known/caldav`, the request a
   connect makes first anyway; Nextcloud answers it with `/remote.php/dav/`. Nothing else is read
   for the sign, no DAV body among it.

   The root is the URL cut where Nextcloud's own paths start (`/remote.php/`, `/.well-known/`,
   `/index.php`, `/status.php`, `/ocs/`), so a DAV endpoint and a `.well-known` hop name the same
   server, and an installation in a directory keeps its directory. A bare host names the server
   its `.well-known` hop lands on, which may be another host or a directory, and the sign-in starts
   there, not at the host as typed or stored. Each request is bounded at three seconds and the
   question is never an error: a server that does not answer is offered the password, which works
   everywhere. Neither is a server whose certificate needs an
   exception ([`certificate-exceptions.md`](certificate-exceptions.md)): the browser half would
   meet the same certificate.

   **An address typed as a Nextcloud server's is looked at in more places, and doubt does not
   block.** The manual form's Nextcloud account type (rule 2) looks for the same sign in more
   places (`mailcal_nextcloud::named_nextcloud_root`): the `.well-known/caldav` and then
   `.well-known/carddav` of the directory the address names, when it names one, and then of its
   host. A redirect to a PHP path is the sign even where that path then refuses, as
   `/remote.php/dav/` does on a server with calendars and contacts switched off, and an `http`
   redirect on an HTTPS server is followed as the `https` one, for the reason rule 4 gives.
   `status.php` is asked once per root a sign named, and a server that does not answer at all is
   asked nothing more. Four answers follow: **Nextcloud**, and the sign-in starts; a Nextcloud
   server **in maintenance**, said as that; **another product**, when a status names one or a
   `.well-known` address lands on a DAV endpoint that is no PHP script, which is another DAV
   server, such as Stalwart; and **unsure**, when no sign was found or no status could be read.
   Unsure is said beside the field with an offer to **Try anyway**, which starts the sign-in at
   the address as typed, and at its host when that address has a path, without asking further
   (`begin_nextcloud_sign_in_anyway`): a URL copied from the browser names a page rather than the
   installation. Those requests are PHP paths the person chose to send, and the only `.php`
   requests made without the sign; a server that showed itself as another DAV server is never
   offered them.

2. **Five surfaces offer it.** Four are surfaces that exist for any server and offer the sign-in
   when the server answers as Nextcloud, so nobody there picks a provider
   ([`onboarding.md`](onboarding.md)). The fifth is the manual form's **Nextcloud** account type,
   for a person whose email address leads detection nowhere near their Nextcloud server: the
   manual form is where a person who knows their server's kind says so, and the core lists its
   account types (`manual_setup_kinds`), so every client offers the same ones in the same order.

   | Surface | When it is asked | What is drawn |
   |---|---|---|
   | The found card for an address with a calendar and contacts but no mail, and the link step's card for servers found beside a JMAP server | During detection (`DetectedSetup.nextcloud_sign_in`, handed back to `dav_setup_beside`) | **Sign in with Nextcloud** first, under the line that explains it, and the password behind **Use a password instead** ([`mail-oauth.md`](mail-oauth.md) rule 2) |
   | The manual calendar and contacts form | Off the UI thread once a CalDAV or CardDAV URL is entered (`offers_nextcloud_sign_in`) | The line and the button above the fields; fields already drawn stay ([`mail-oauth.md`](mail-oauth.md) rule 8) |
   | A mailbox's separate-server step, and its twin on the account's page | By the core, as the step or the page is drawn (`AccountSeparateServer::sign_in`) | Above the password field, where rule 13's sign-in sits |
   | A calendar and contacts account's page, and its "sign in again" prompt | As the page opens, by the core: its Sign-in section (`AccountPage::sign_in`) offers the route; `AccountEntry.nextcloud` for an account a Nextcloud sign-in made | **Sign in with Nextcloud** again, or **instead** of a typed password |
   | The manual form's **Nextcloud** account type | On the press, off the UI thread, before any browser opens (`begin_nextcloud_sign_in_at`), the wait saying the server is being asked until the browser opens | The line that explains it, one field for the server's address (a host name or any URL on it) and **Sign in with Nextcloud**, held until the field holds something. Unsure (`NextcloudAddressStart::Unsure`) is said under the field, naming the host, with **Try anyway** for as long as the field holds that address; a server in maintenance (`Maintenance`), another product, or a sign-in tried anyway that did not start (`NotNextcloud`), is said there too. What was typed is kept. The account is used for calendar and contacts both |

   An IMAP route's found card is unchanged: its calendar reuses the mailbox's password, and a
   server that refuses it leads to the separate-server step, which asks.

3. **The app password is named after this app and this device.** The flow starts with
   `POST {root}/index.php/login/v2` carrying `"{app name} ({platform})"` as its User-Agent,
   because the server names the app password after it: the person reads it on the page that asks
   them to grant access, and again in Nextcloud's list of devices. The platform is the one the
   host reported at construction. Every other request carries the product token as always.
   An "&" in the app name is left out of it, because Nextcloud's grant page escapes the name
   twice and would show it as "&amp;"; an administrator's `core.login_flow_v2.allowed_user_agents`
   pattern therefore matches the name without it.

4. **Every URL the server returns is on the server's own host.** The login page and the poll
   endpoint must name the root's host and port. An `http` URL there is answered as the `https`
   one, because a TLS-terminating proxy that does not tell Nextcloud the scheme makes it write
   `http://` into every absolute URL it returns; another host, or another port, refuses the
   sign-in. The `server` the grant names is never used to address anything: the app password goes
   only to the root the flow ran at, over TLS.

5. **The browser half is the platform's, and the wait is a poll.** There is no redirect back to
   the app. The client opens the login page in the platform's browser. For an account that exists,
   signed in again or switched over from its page or a prompt, the core polls the server itself
   at `nextcloud_poll_interval_ms()`, and once more when the person closes a browser that tells
   the app so (`SignInBrowserEnded` with `Closed`, [`waiting.md`](waiting.md)), and does the same
   for a mailbox's separate server (`SignInSeparateServer`); setup still polls
   `poll_nextcloud_sign_in` from the client at that interval, and once more when it returns to
   the foreground. Twenty minutes after it started the server lets the flow go, and the poll
   answers `Expired` without asking. The way out of the wait is the one
   [`onboarding.md`](onboarding.md) requires of every browser sign-in.

6. **The grant comes once, so it is kept until it is an account.** The server answers the grant to
   one poll and forgets it. Whoever polled holds the grant in memory (the core, for an account
   that exists and for a separate server); a completion that fails keeps it, so the next try completes it without a second
   trip to the browser; a grant that becomes no account is withdrawn
   (`abandon_nextcloud_sign_in`), as the core does when another account's sign-in starts.

7. **The account is a calendar and contacts account, named by its profile address.** Both uses
   connect at `{root}/remote.php/dav/`, an account switched over from a typed password included,
   with the login name the server returned as their username,
   verbatim, because the server accepts the app password under that name and no other spelling.
   The account stores where the password came from in `[nextcloud]` (`server`, the Nextcloud
   `user` id and the profile `address`, from `cloud/user`), and is read by that address, falling
   back to the login name ([`accounts.md`](accounts.md) rule 8). Its id is the login and host, as
   every calendar and contacts account's is, and it survives a sign-in under another spelling of
   the same name. A second sign-in as the same Nextcloud user is the account already set up,
   whichever name was typed. Settings edits neither its servers nor its login, and it does not
   switch to a typed password: it signs in through its provider.

8. **There is nothing to refresh; a refusal is a sign-in again, or a wipe.** The app password has
   no expiry. The server stops accepting it when the person revokes it or the account, when it
   goes unused for a year, when a stored login password stops verifying, or when the person
   chooses **Wipe device** for it. Each is a DAV `401`. On the first refusal, the core asks
   `wipe/check` once (the server allows ten in five minutes): a wipe removes the account and what
   the device holds of it, as a removal does, tells the server with `wipe/success`, and draws
   nothing new; any other answer leaves the account at "sign in again", whose action is this
   sign-in. The account is never redialled with the refused password.

9. **The password leaves with the account.** Removing the account withdraws its app password
   (`DELETE /ocs/v2.php/core/apppassword`), and signing in again withdraws the one it replaced,
   once the new one is stored. Both are best effort and never waited for. A wiped password is not
   withdrawn on top.

## Sovereignty and privacy

Connecting an account is not jurisdiction-gated ([`provider-oauth.md`](provider-oauth.md)
"Sovereignty scope"), and this is connecting an account. Every request goes to the person's own
server; nothing reaches Allodia. The log records the flow's steps and outcome classes, never a
URL, token, login name or address ([`logging.md`](logging.md)).

## Per-platform matrix

Legend: ✅ implemented · 🚧 code-complete, runtime unverified · ⬜ planned.

| Gate | Shared core | macOS / iOS | Windows | Android | Linux |
|---|:---:|:---:|:---:|:---:|:---:|
| The server is asked, never the realm | ✅ | n/a | n/a | n/a | n/a |
| Found card: sign-in first, password behind | ✅ | 🚧 | 🚧 | ✅ | ✅ |
| The link step's card for servers found beside a JMAP server | ✅ | 🚧 | 🚧 | 🚧 | 🚧 |
| Manual form asks once a URL is entered | ✅ | ✅ | ✅ | ✅ | ✅ |
| Manual form's Nextcloud type, from the address alone | ✅ | ✅ | ✅ | 🚧 | ✅ |
| Manual form's account types read from the core (`manual_setup_kinds`) | ✅ | ✅ | ✅ | ✅ | ✅ |
| Separate-server step offers it above the password | ✅ | 🚧 | ✅ | 🚧 | 🚧 |
| Account page and sign-in-again prompt | ✅ | ✅ | ✅ | ✅ | ✅ |
| Browser opened, polled, and polled again on return or close | ✅ an account's page and prompt | ✅ | ✅ | ✅ | ✅ |
| A held grant retried, or withdrawn when abandoned | ✅ an account's page and prompt | 🚧 | ✅ | 🚧 | 🚧 |
| Remote wipe answered | ✅ | n/a | n/a | n/a | n/a |
| Password withdrawn on removal and on a new sign-in | ✅ | n/a | n/a | n/a | n/a |

## Testing

- **Protocol** (`mailcal-nextcloud`, loopback servers): the root of every URL shape, the PHP sign
  and the `.well-known` hop with no `.php` request to a server that shows none, the status
  document against Nextcloud, ownCloud, Infinite Scale, maintenance and a refusal, a flow naming
  another host refused and an `http` one upgraded, the poll's waiting, grant, outage and expiry,
  the User-Agent sent, and the OCS and wipe calls with the credential they present. An address
  typed as a Nextcloud server's: found through its address book's `.well-known`, through a
  redirect to a PHP path that then refuses, and in its own directory first, a `.well-known` in a
  directory asked there; unsure, with no `.php` request, where nothing leads to PHP; another DAV
  server whose endpoints are no script, and another product asked once per root, not Nextcloud;
  a server in maintenance said as that; a status that cannot be read, or a server that does not
  answer, unsure; and an `http` redirect on an HTTPS server followed as `https`.
- **Detection** (`mailcal-autodetect`): a calendar-only domain on Nextcloud flagged, an
  installation in a directory asked there, a server whose endpoints are no PHP script never asked,
  and any doubt (an untrusted hop, a redirect elsewhere, two servers) not.
- **Account** (`mailcal-account`): the stored shape round-trips, an account no Nextcloud sign-in
  made has no table, the address names the account, and a sign-in again replaces login and
  password together.
- **Bindings**, against a stand-in server (`nextcloud_mock.rs`): the flow through the FFI, a
  second sign-in as the same user refused, another person's grant refused and withdrawn, removal
  withdrawing, a refusal at launch answered by a wipe, by no wipe, and not asked about for a
  typed password, and no `status.php` request from the manual form or an account's page to a
  server that shows no PHP. From an address alone: a Nextcloud server signed in at, one that
  shows nothing either way answered as unsure with its host and asked to start nothing until it is
  tried anyway, a page's URL tried anyway at its host once the page starts nothing, a server in
  maintenance said as that, another product answered as not Nextcloud, a server tried anyway
  that starts no sign-in answered as not Nextcloud, and what no server can be at refused before
  anything is asked. The manual form's account types and their order.
- **Live**, gated on `NEXTCLOUD_HTTP_ADDR`, against the engine's Nextcloud fixture:
  `mailcal-bindings/tests/live/live_nextcloud_sign_in.rs` signs in through the server's own pages,
  connects CalDAV and CardDAV with the app password, signs in again and removes the account,
  asserting each withdrawal at the server; and does the same from the server's address alone. The
  tests take turns, because the server refuses a second login as the same user while one is under
  way in its pages. It is not in CI: this repository's harness is Stalwart, and the fixture is
  the engine's. Two of its behaviours read as an app fault. It keeps
  `/var/www/html` on an anonymous volume that Compose reuses when the container is recreated,
  while its PostgreSQL starts empty, so an old `config.php` can meet a new database and
  `status.php` answers 500 (`password authentication failed for user "oc_admin"`): bring it down
  with `docker compose down -v` before `up`. And after a few refused sign-ins it throttles the
  address they came from and answers 429, which the app correctly reports as unreachable, so the
  separate-server step stops appearing; reset it for the compose network's gateway, which moves
  when the network is recreated:

  ```
  gateway=$(docker network inspect nextcloud-harness_default -f '{{(index .IPAM.Config 0).Gateway}}')
  docker exec -u www-data pim-nextcloud-harness php occ security:bruteforce:reset "$gateway"
  ```
- **Clients**: each client's PR adds the assertions its platform can make about the five
  surfaces. Linux asserts the Nextcloud account type in the picker beside calendar and contacts;
  its pane drawing one field and a sign-in held until it holds something; the press handing the
  core what was typed; a refusal drawn under the field with the address kept; the wait saying the
  server is asked until the browser opens; and an unsure answer drawn as a note with **Try
  anyway**, shown only while the field holds that address and gone once it is tried. Against the
  engine's fixtures it was driven through the pane: the SabreDAV server was unsure, and tried
  anyway answered "No Nextcloud server answered at 127.0.0.1"; Nextcloud opened the wait, and
  Cancel went back to the pane with the address kept. Linux also asserts the poll and its wake
  (`nextcloud_flight_tests.rs`), the found card, the manual pane and the separate-server step drawn, the account page's section, and the banner's
  route; against the engine's fixture it was driven through the manual pane, signing in again and
  removal. The found card and the separate-server step need a domain and a mailbox the fixture
  cannot stand in for, so they are runtime unverified there. Android asserts the same in its JVM
  suite (`NextcloudFlightTest`, `NextcloudSetupTest`, `NextcloudSetupScreenTest`,
  `NextcloudAccountSignInTest`) and was driven on an emulator through the same three flows. Apple
  asserts the flight and each surface's state in MailcalKit and the found card's drawing in
  `NextcloudSignInTests`, against the showcase's `nextcloud.example`; the macOS app was driven
  through the manual form and signing in again, and the iOS app on a simulator through the manual
  form, the account's page, signing in again, removal and the poll on return: a grant made while the
  app was in the background was taken 52 ms after it came back. `SeparateServerFormTests` drives
  a mailbox's separate-server step and its twin on the account's page against the fixture, on an
  iPhone and an iPad simulator: the password behind Nextcloud's sign-in, held while Connect runs,
  refused with the login kept, the page's Cancel, and a password taken, which moves the calendar
  to an account of its own. Windows asserts the flight and each surface's state
  in `Mailcal.Tests`, and its UI suites (`NextcloudSignInTests`, `NextcloudAccountPageTests`,
  `NextcloudSeparateServerTests`) drive the manual form, the wait and its Cancel, a kept grant's
  retry and withdrawal, the account page, and a mailbox's separate-server step against the
  fixture. The manual form's Nextcloud type is asserted in `NextcloudAddressTests` and
  `AccountSetupNextcloudTests` on Apple, on an iPhone and an iPad simulator: one field, a sign-in
  held until it holds something, an address that cannot be a server refused with the address kept,
  and an address where nothing answers unsure, with **Try anyway** following the field. Windows
  asserts it in `SetupNextcloudAddressTests` and `NextcloudManualSetupTests`, and against the
  engine's fixture signed in from its bare host, made the account and removed it. The macOS app
  was driven through the pane against a live Nextcloud server from its host name alone: the check
  found it, the browser opened its login page and the grant arrived. Android asserts the pane, its
  wait and the unsure offer in `NextcloudManualPaneTest`, and the state in `NextcloudSetupTest`;
  it has not been driven against a server. Linux and Android were also driven against a live Nextcloud server through an address
  whose domain has no mail server and redirects its `.well-known` to Nextcloud: the found card
  led with the sign-in, the grant arrived, a sign-in waiting in the browser asked again the moment
  the app was in front (`a window is active again; asking now` on Linux, `the app is in front
  again; asking now` on Android), and removal withdrew the password. The link step's card needs a
  domain whose detection finds a JMAP server with a calendar server beside it, and stays
  unit-tested on every client.
