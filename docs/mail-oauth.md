# Signing in to a mail account: what setup asks for, and why

The cross-platform contract for connecting an **IMAP/SMTP** account that authenticates with
OAuth rather than a password. It decides what the setup screen asks each person for, where an
authorization server may be learned from, and how an account behaves once its token starts
expiring.

[`provider-oauth.md`](provider-oauth.md) is the contract for Microsoft and Google, whose
endpoints and client registration this app holds at build time. This one is for every other
provider: a server we have never met, discovered from the standards. A JMAP account takes the
same path and differs in one step, noted below.

The shared core (`mailcal-account` + `mailcal-oauth` + the bindings) owns the whole decision
and the whole state machine; a client owns only what it draws and the **browser half**
(opening the authorization URL, capturing the redirect), which is inherently platform-specific.

## Which standards this follows

The profile is [`draft-ietf-mailmaint-oauth-public`][profile], the IETF working-group draft for
open public clients on IMAP, SMTP, JMAP, CalDAV and CardDAV: Authorization Code with PKCE
(RFC 7636), issuer identification (RFC 9207), authorization-server metadata (RFC 8414) and
dynamic client registration (RFC 7591), with the token presented over SASL `OAUTHBEARER`
(RFC 7628). Where the draft and a deployed server disagree, the server wins and the difference
is recorded here.

[profile]: https://datatracker.ietf.org/doc/html/draft-ietf-mailmaint-oauth-public

## The rules

1. **The server is asked first.** Before any OAuth discovery, the setup path opens one TLS
   connection to the mail server and reads its pre-authentication `CAPABILITY`
   (`provider_imap::probe_imap_auth`). That line is what the account will actually be judged
   by: a domain may publish an authorization server for its web sessions and take only a
   password on IMAP, and a sign-in offered on that evidence mints a token the mailbox refuses.
   **Nothing is presented and no failed sign-in is recorded**: the probe stops at the
   capability list, closes with `LOGOUT`, and never sends a credential.

2. **Three answers, because they are three screens.**

   | The server says | Setup offers |
   |---|---|
   | An OAuth mechanism, and an authorization server was found this install can register with | **Sign in**, primary. The password field, if a password also works, behind a secondary control. |
   | An OAuth mechanism, but no usable authorization server | A line saying the provider admits only applications it registered in advance, plus the password field. |
   | No OAuth mechanism, or nothing (unreachable, timed out) | The password field, exactly as before. |

   The middle row is the reason this is an enum and not a flag. A provider whose sign-in
   exists but is closed to this application is not the same as one that offers none, and
   showing one bare password form for both leaves a person wondering why the button their
   colleague has is missing.

   **Behind means not drawn until asked for.** A field on screen reads as "type your password
   here" whatever the buttons around it say, so a sign-in with a password field beside it does
   not lead, however it is styled. The sign-in sits in the content, directly under the line that
   explains it, with "Use a password instead" beneath; choosing that draws the field and makes
   Connect the form's action, and the sign-in stays on screen as an ordinary button.

3. **A password is offered only where one works.** `AUTH=PLAIN`/`AUTH=LOGIN`, or the absence
   of `LOGINDISABLED`. A server that has switched password authentication off (Microsoft 365's
   shape) gets no password field: it would be a dead end nobody finds until they have typed
   one.

4. **An issuer comes from the provider describing itself, never from a third party.** Two
   channels, in order: the `<oAuth2><issuer>` of the provider's **own** autoconfig, fetched
   over HTTPS from its own domain and read beside `<emailProvider>`, where the format puts it
   (inside it is accepted too); failing that, an RFC 8414 well-known probe of the **email
   domain**, the mail server's **registrable domain** and the mail server itself. The order is
   a preference, not a sequence: every candidate is asked at once, and the first in that order
   to publish usable metadata wins, so a later candidate's answer is taken only once each one
   before it has failed. The ISPDB's `<oAuth2>` block is
   dropped, and so is any issuer read off an **untrusted** (non-HTTPS) hop: those settings are
   approved by the user before a credential is *sent*
   ([`account-autodetect.md`](account-autodetect.md) rule 3), which is not the same question
   as where one is *typed*. Only the `issuer` is ever taken from a document; the endpoints
   beside it are ignored, and the real ones come from that issuer's own metadata.

   **JMAP differs here and only here.** A JMAP server is an HTTP resource, so an
   unauthenticated request answers `401` and names its authorization server (RFC 9728). IMAP
   has no such surface to be challenged on, which is why the probe above exists.

5. **A client id is registered, never invented.** Where the metadata advertises a
   `registration_endpoint`, this install registers itself (RFC 7591) and the issued id is
   persisted with the account, so a launch never re-registers and a server that later withdraws
   open registration cannot break an account that already has one. Repeated attempts inside one
   session reuse the id already minted: without that, three taps of a flaky sign-in leave three
   orphaned client registrations on the user's account.

6. **A provider that will not do open registration needs an entry this build carries**, and
   absent is a supported build. `mailcal_oauth::static_mail_providers` holds the endpoints and
   host patterns; the client id is injected like Google's and Microsoft's, and a route whose id
   is absent is simply not offered. The table ships **empty**: rule 2's middle row is what a
   person meets until an entry exists, and it says something true rather than nothing.

   ⚠️ A provider that issues only a **confidential** client is one to raise with them, not to
   work around: an installed binary cannot keep a secret, and embedding one to look compliant
   is worse than the honest message rule 2 already shows.

7. **Every failure is the password field.** A refused dial, a metadata document that will not
   parse, a registration refused, a server that never answers: all of them mean the question
   went unanswered, and the answer that works everywhere is a password. A setup screen never
   shows an error for any of this. Which step gave up is in the diagnostic log, where it is
   useful.

8. **A card shows nothing to act on until the server answers**, and a **deadline races the
   probe** (10 s). Whichever lands first decides, and only the first answer for a given server
   counts: a late one would rebuild a card the person is already typing into. A credential
   field that appears and is then taken away reads as the app changing its mind. The core
   bounds its own work inside the deadline, because a server can accept a connection and never
   answer: 3 s for the capability probe, where running out is a server that did not answer, and
   6 s for the issuer search, where it is an issuer not found. Within the search each candidate
   has 2 s to complete a connection and may then go no more than 2 s without sending anything;
   a candidate that runs out is an issuer not found, and one that could not be reached is not
   asked again at its OpenID Connect location. So a mail host with nothing behind its 443 costs
   the search 2 s, not 6, and a candidate that stalls holds back the answers after it by no more
   than that.

   The same reason keeps a field once it is drawn. Editing the address or the server asks again,
   and while it does, a password field already on screen stays, with Connect; only an answer
   that a password does not work takes it away. On a manual form the server sits above the
   password, so correcting it after typing one is the ordinary order of events.

9. **The credential is asked for per dial and per request, and one refusal is worth one
   replacement.** An access token expires within the hour while an IMAP session or an HTTP client
   does not, so a config or client built once would authenticate for exactly as long as its first
   token. The engine refreshes nothing itself: it asks the account's credential source every time a
   credential is about to go out: on every IMAP dial and SMTP submission, and on every JMAP,
   Microsoft Graph, Google, calendar and address book request. No provider is built again because
   its token changed; one is replaced only when its connection died. An **OAuth** account has one
   source, its `GraphTokenSource`, an `Arc` every adapter of the account shares, under the account's
   id as its credential subject; Gmail's IMAP and API halves are bound only when both sign in as
   that subject. A stored password or API token is a fixed credential under a subject of its own
   login, so two logins never sign in under one subject; one login may have a subject per use, as a
   calendar and an address book on one DAV login do. When a server refuses a token the engine asks
   the source once for a replacement, which refreshes before the token's stated expiry; adapters
   refusing the same token share one refresh. A server that keeps refusing the account's tokens
   therefore costs one refresh per refused request, which is replaced once and then fails as
   `Authentication`, leaving the account waiting for a sign-in. A source that gives no credential
   (its token endpoint out of reach, or no answer within the engine's deadline) fails the dial or
   request before anything is sent, and the engine says so on the failure
   (`ProviderError::is_credential_failure`): the connection is kept and the request is not made
   again on a new one, which would only ask the same source again. A **password** is never
   replaced: the same secret would go back to the same server, at a provider that may be counting
   attempts toward a lockout.

10. **An OAuth account stores no password anywhere, and its token goes only where the profile
    lets it.** The grant is stored once, at the root (`[oauth]`), and "repair this account" is a
    re-authorisation rather than a typed secret. IMAP and SMTP present it over SASL. The calendar
    and address book present it as Bearer, and only when both hold
    (`mailcal_account::grant_reaches`):
    - the sign-in **asked for** that use's scope (`urn:ietf:params:oauth:scope:calendars` or
      `…:contacts`, or the earlier drafts' `caldav`/`carddav`). The requested set, because a
      server may grant in its own vocabulary (Fastmail answers with JMAP capability names and
      `https://www.fastmail.com/dev/protocol-*`), and because a server is not relied on to refuse
      a token without the scope. A sign-in that named
      no scope beyond `offline_access`, because its issuer advertised none, is not refused here:
      the server applies its own default grant, as rule 12 reads the same case for mail;
    - the server is one the issuer's tokens are for (§3.6): its URL matches an entry of the
      issuer's `protected_resources` by §3.4's rules (scheme, host, port and path; a bare host
      name names an IMAP or SMTP host and never a calendar), or, when it lists none, its host has
      the issuer host's registrable domain by the public suffix list
      (`mailcal_oauth::token_may_reach`). Checked again for every origin discovery moves to,
      through the `permits` of the source the calendar and address book are given, which is the
      account's own source with this rule added and nothing else, so a `.well-known` or SRV hop
      cannot carry the token off the issuer's hosts. An origin has no path, so there an entry
      must name its scheme, host and port (`mailcal_oauth::token_may_reach_origin`). Whether the
      token may travel over plaintext is the engine's rule, not this one: an address that is
      `http://` off this device is one the grant reaches, and its connect fails as a server
      reached only over plaintext ([`provider-oauth.md`](provider-oauth.md) rule 12), never as
      one that needs a sign-in of its own, which a password would meet the same way.

    Otherwise nothing is sent and the use needs a sign-in of its own
    (`AccountError::DavNeedsOwnSignIn`), whether the configured server or a host discovery leads
    to fails the rule. A host discovery leads to over plaintext is a server reached only over
    plaintext instead ([`provider-oauth.md`](provider-oauth.md) rule 12). The same rule is read before the browser opens, so a
    sign-in says which uses it will not reach first, and each becomes an account of its own,
    linked to the mailbox ([`accounts.md`](accounts.md) rule 18). A DAV server's own RFC 9728
    metadata never decides this:
    it is self-asserted, and a hostile server can name any issuer. TLS verification is what makes
    a host name mean anything here. What remains is a host taken over inside the issuer's own
    registrable domain, which an issuer closes by publishing `protected_resources`. Soverin is
    the case that refuses: its grant names `imap` and `smtp` only, and its sabre/dav takes no
    token at all. The grant records the issuer and its `protected_resources` at sign-in
    (`authorization_server`, `protected_resources`); one stored before that falls back to `issuer`,
    then to the token endpoint's origin.

11. **`iss` is checked where a server says it sends one** (RFC 9207). That is the only thing
    that catches a mix-up relay once `state` has matched, and it is checked strictly: a
    response missing the parameter from a server that advertised it is refused, because
    deleting a query parameter must not be all it takes to switch the check off.

12. **A sign-in is offered only where it would grant mail**, and the setup decision and the
    sign-in ask that of the same metadata with the same function
    (`mailcal_oauth::grants_mail_access`), so a card never draws a sign-in that the button then
    refuses. An issuer whose scopes cover no mail is no usable authorization server: rule 2's
    middle row. What covers mail is the profile's `urn:ietf:params:oauth:scope:mail` or, failing
    that, the protocol-named scopes of its `-00` and `-01` revisions, which deployed servers
    still advertise (`soverin.net` does): an IMAP account needs both `imap` and `smtp`, because
    it reads over one and sends over the other, and a JMAP account needs `jmap`. `caldav` and
    `carddav` stand in for `calendars` and `contacts` the same way. Where a server offers both
    forms only the standard name is asked for, and an earlier name is matched whole, never as
    the last segment of a vendor's URL.

13. **A calendar or address book the mailbox's sign-in does not reach may sign in at its own
    server's issuer** (offered on `AccountSeparateServer::sign_in`, which the core asks as the
    page opens, and signed in through the core's browser sign-in, `SignInSeparateServer`). The
    server is asked who signs it in, unauthenticated, as
    a JMAP server is (RFC 9728 through its `401`, else the well-known document), and the issuer it
    names is used only where rule 10's host test holds for that issuer and every server that
    moves: the server's metadata finds the issuer and never decides where a token goes. The issuer
    must register apps (RFC 7591) and offer a scope for every use that moves; what is asked for is
    `offline_access` and those uses' scopes, never mail (`mailcal_oauth::select_dav_scopes`). The
    account it makes is the one a password makes ([`accounts.md`](accounts.md) rule 18), holding
    the grant instead, and a sign-in naming another account is refused as rule 10's mailbox
    sign-in is. Anything short of that offers the password form alone. A Nextcloud server, which registers
    no app this way, offers its own sign-in instead ([`nextcloud-sign-in.md`](nextcloud-sign-in.md)).

## What is deliberately not done

- **No RFC 7628 challenge probe.** §3.2.2 lets a server describe its OAuth configuration,
  `openid-configuration` URL included, in the challenge it returns when it *rejects* a token,
  so a client could discover the authorization server by presenting a deliberately invalid one.
  That would leave a failed authentication on the person's account before they had signed in
  once, on the screen they are most likely to abandon, and the field is optional anyway, so a
  server that sends one (Stalwart does, naming its `openid-configuration`) cannot be the only
  way a sign-in is found.

- **The sign-in names fewer resources than §3.4 asks** (RFC 8707). The profile names every
  endpoint the account will use: IMAP and SMTP by bare host name, DAV by URL. Deployed servers
  refuse that, or accept it only for the names they list, so an endpoint is named only when
  something from the issuer's side vouches for
  it (`mailcal_oauth::resource_for`): the issuer's `protected_resources`, or the endpoint's own
  RFC 9728 metadata naming this issuer with a `resource` covering it, sent as that value. IMAP and
  SMTP are named only when the issuer lists them. The exchange and every refresh name none, which
  §3.5 defines as a token for everything authorised; a JMAP account still sends the one `resource`
  its session's metadata published, on refresh too. Measured at Fastmail on 2026-10-16 and at
  Stalwart 1.0.2 on 2026-11-03:

  | Resource sent | Stalwart 1.0.2 | Fastmail |
  |---|---|---|
  | none | accepted | `invalid_target` |
  | bare IMAP/SMTP host name (§3.4's form) | accepted for its own host name, which it lists; `invalid_target` for another | `invalid_target` |
  | DAV URL | accepted under `https` | `invalid_target` |
  | its JMAP session URL, or its origin | accepted under `https` | accepted (the session URL only) |

  Stalwart publishes `protected_resources` (its HTTPS origins and its host name bare) and every
  resource under `https`, whatever scheme it was reached over. Neither binds a token to what was
  named: one Fastmail token issued for its JMAP session opens IMAP, SMTP, CalDAV and CardDAV, and
  a Stalwart token opens every endpoint its granted scopes cover, a mail-only one being refused
  by CalDAV. Stalwart sends the token response's `username` (§3.5): the login name, which may be
  another spelling of the address the person typed, such as an alias. The typed address stays
  the account's, and the grant records the name (`signed_in_as`); signing the account in again
  refuses a grant issued for another account than that name, or than the address where none was
  recorded ([`accounts.md`](accounts.md) rule 17). Fastmail sends none.

- **No mechanism knob.** Which SASL mechanism carries the token is negotiated by the engine
  from what the server advertises, and a caller able to pin one would be encoding which
  provider it is talking to.

## Per-platform matrix

Legend: ✅ implemented · 🚧 code-complete, runtime unverified · ⬜ planned.

| Gate | Shared core | macOS / iOS | Windows | Android | Linux |
|---|:---:|:---:|:---:|:---:|:---:|
| Server asked before a credential field is drawn | ✅ | ✅ | ✅ | ✅ | ✅ |
| Sign-in primary, password behind a secondary control | ✅ | ✅ | ✅ | ⬜ beside it | ✅ |
| "Only pre-registered apps" explained rather than shown as a bare form | ✅ | ✅ | ✅ | ✅ | ✅ |
| No password field where the server refuses passwords | ✅ | ✅ | ✅ | ✅ | ✅ |
| Nothing to act on until the answer, with a deadline racing it | ✅ | ✅ | ✅ | ✅ under the spinner | ✅ |
| A drawn password field stays while an edited account is asked again | n/a | ✅ | ✅ | ✅ | ✅ |
| Browser sign-in + redirect capture | n/a | ✅ `ASWebAuthenticationSession` | ✅ protocol activation | ✅ Custom Tab | ✅ loopback |
| Grant stored with no password beside it | ✅ | n/a | n/a | n/a | ✅ |
| A separate calendar server signed in to at its own issuer (rule 13) | ✅ | ✅ | ✅ | ✅ | ✅ |
| One replacement of a refused token | ✅ | n/a | n/a | n/a | n/a |

## Known gaps

- **Android draws the password field beside the sign-in**, which rule 2 says is not "behind" it:
  under the sign-in button with Connect, on screen before anybody asks for it. Apple's, Windows'
  and Linux's panels are the layout the rule describes; Linux draws the field and its Connect
  only once "Use a password instead" is pressed.
- **A provider that admits only pre-registered apps and refuses passwords still gets a password
  field on Windows and Android**, with copy telling the person to use it, against rule 3.
  `RegistrationNeeded` carries `password_also_works`, and Apple and Linux read it: such a server's
  card says the account cannot be added here yet and draws no field, and its manual form takes a
  drawn field away.
- **Windows' UI suite runs against the harness only, so CI does not run it.**
  `Mailcal.UiTests/Suites/ImapSignInTests.cs` asserts each answer the harness can serve, nothing
  credential-shaped before an answer, the field held through an edit, a silent server, and a
  failed sign-in handing the password back. Two things stay by hand, last checked on 2026-09-30:
  Cancel while a sign-in is out, and the full sign-in through the browser and protocol
  activation, because both open a real browser. The sign-in-only screen has no harness server.
- **Android has no "still asking" state, deliberately.** It resolves the answer under the
  "Looking…" spinner that detection already shows, before the card exists, so the card renders
  in its final shape rather than settling into one. That is a stricter reading of rule 8 than a
  `checking` state, not a weaker one.
- **Apple's UI suite runs against the harness only, so CI does not run it.**
  `UITests/ImapSignInHarnessTests.swift` (`clients/apple/Scripts/test-ui.sh --only
  ImapSignInHarnessTests`, run on an iPhone and an iPad simulator) asserts nothing
  credential-shaped on any frame before the detected answer, the sign-in leading with the password
  behind "Use a password instead", "only pre-registered apps" with the password field on the
  manual form at both harness servers, a silent server leaving the password field, and a failed
  sign-in (the HTTPS front stopped through `test-ui.sh`) handing the password back. macOS draws
  the same views and was verified by hand on 2026-09-30 against the harness and two public
  providers, including Back and Cancel while the server is asked, a changed port asking again,
  and the full sign-in through `ASWebAuthenticationSession` to an account connected over
  OAUTHBEARER. Those two stay by hand, because they open a real browser: the browser hop, and
  Cancel while a sign-in is out.
- **The static-provider table is empty**, so rule 2's middle row is what every closed-
  registration provider gets. Yahoo is the one people meet; its mail scopes are granted only
  after a developer-access review, and no entry is written until we know what that grant
  actually allows.
- **The browser hop is driven by hand.** CI runs the rest of the sign-in against the harness
  (`live_imap_oauth.rs`) and posts the login page's own form in place of the person; what it
  cannot reach is a client opening the browser and catching the redirect.
- **The harness's sign-in is reached through a rewritten document.** The sign-in server
  publishes `http://localhost:28081`, which neither issuer channel may name, so its HTTPS front
  republishes the metadata under `https://127.0.0.1` and withdraws the RFC 9207 flag with the
  issuer, and serves the server's calendars at `https://localhost`, which it lists
  (`docker/stalwart/front/nginx.conf`). Rule 11 is therefore proven offline only. The
  seeded server keeps publishing `https://mail.test.local`, which resolves nowhere, and answers
  "only pre-registered apps".
- **A rotated refresh token needs the host's credential store.** Every client already has one
  (it is how Microsoft, Google and JMAP accounts survive a rotation), so this is a note rather
  than a gap: an OAuth IMAP account added on a host without one would die at its first
  rotation.

## Testing

- **Engine** (`provider-imap`): the probe's classification against **observed** capability
  lines, including the two shapes that are easy to read backwards (`LOGINDISABLED` beside
  `AUTH=PLAIN`, and `LOGINDISABLED` alone), plus a harness-gated live suite proving a STARTTLS
  probe reads the post-upgrade capability on both protocols and that repeated probes leak no
  session.
- **Core**: which port a probe dials for each connection security, which issuers it is willing
  to ask and in which order, the host matching for a static entry (label-boundary, so
  `notyahoo.example` never matches `yahoo.example`), and the stored account: an OAuth account
  round-trips with a grant and no secret on any endpoint, `with_password` is a no-op on one,
  and a password account's stored TOML is byte-for-byte what it was.
- **Credential source**: an OAuth account's adapters ask its one token source, under the account's
  id, for a token under the name it signs in as; a refused token is replaced through the shared
  refresh and a password never is; a failed refresh is classified without the token endpoint's
  text; the calendar's source admits only the origins the issuer's tokens are for. A Graph or
  Gmail provider presents the token the source answers on each request, and after a `401` with a
  Bearer challenge the replaced one, on the same client; Gmail's IMAP half is bound only when it
  signs in as the account. A submission is still never blind-retried whichever refused it.
- **Bindings**: everything that crosses the browser hop, because each field is checked later
  and somewhere else: a dropped `redirect_uri` is rejected on the next refresh, a dropped
  `issuer` silently stops checking RFC 9207, a dropped STARTTLS flag connects the account to a
  port the provider may not have open.
- **Live, harness-gated**, both in CI: `mailcal-account/tests/live/live_imap_auth.rs` holds the
  decision against two real servers (the seeded one answers "only pre-registered apps", the
  sign-in server offers a sign-in once its autoconfig names the issuer), and
  `mailcal-bindings/tests/live/live_imap_oauth.rs` runs the sign-in end to end through the FFI a
  client calls, from detection to an account connected over OAUTHBEARER. Both need the harness's
  certificate bundle and the hostname the certificates carry; the headers say how, because
  getting either wrong fail-softs to "ask for a password", which is indistinguishable from the
  code being broken.
- **Clients**: Linux drives the three screens through a real widget tree under Xvfb, asserting
  the half a screenshot cannot check: that no credential field is on screen while the server is
  being asked, that the offer and the password route appear together when both work, and that
  the closed-registration line appears with no sign-in button beside it. Windows states the
  form's decisions in `Mailcal.Tests/ImapSignInGateTests.cs` (the deadline, the field held
  through an edit, the password route behind its control) and what is drawn in
  `Mailcal.UiTests/Suites/ImapSignInTests.cs`, against the harness's servers.
