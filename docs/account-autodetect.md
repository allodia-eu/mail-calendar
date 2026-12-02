# Auto-detect account settings: email-first setup contract

How the product turns a user's **email address alone** into a routed, prefilled account
setup (a JMAP / IMAP / Microsoft / Google path) instead of asking them to type server
hostnames.
This is the cross-platform contract so every client detects the same way and gates the
same security decisions. It reimplements the approach of Thunderbird for Android's
autodiscovery in the shared Rust core (`mailcal-autodetect`), so every client gets it
from one implementation.

The shared core owns the whole detection path; a client owns only the **email-first UI**
(the prompt, the result card, the untrusted-approval control, the manual escape) and its
**native DNS resolver** (the one piece the core deliberately does not ship). Detection
feeds the *existing* connect path (`account_config_toml` / `jmap_account_config_toml` →
`add_account`). It prefills the same forms, it does not replace them.

## The rules

1. **Strategies raced in priority order.** For `user@domain` the core runs, at once:
   (0) a **JMAP** well-known probe: apex `.well-known/jmap`, then the `_jmap._tcp` SRV
   target; (1) Microsoft **Autodiscover**, asked only whether Microsoft 365 hosts the domain
   (rule 13); (2) Mozilla **autoconfig** (`autoconfig.{domain}` + `/.well-known/autoconfig/…`,
   HTTPS then HTTP); (3) the **ISPDB** (`autoconfig.thunderbird.net`); (4) an **IMAP/SMTP
   SRV** lookup (`_imaps._tcp` + `_submissions._tcp`, RFC 6186/8314); and (5) an **MX
   fallback** (host-resolved). The lowest-priority-number success wins; a lower-priority
   success waits for every higher-priority strategy to finish, and the losers are cancelled.
   This product is JMAP-first, so JMAP is priority 0.

2. **The email address never appears in a URL.** Only the domain is disclosed: to the
   provider's own endpoints, to the ISPDB, and to the DNS resolver (as the
   `_service._tcp.{domain}` SRV owner name). A JMAP-SRV *target* host is disclosed only to
   that host, when its `.well-known/jmap` is probed. Autodiscover's `POST`, whose body is the
   address, is never sent (rule 13). (Thunderbird's optional
   `?emailaddress=` parameter is deliberately not implemented.)

3. **A result is trusted when it was obtained over TLS.** `is_trusted` is true when every fetch
   hop was HTTPS. DNS-based discovery (an SRV endpoint, or an MX-derived provider autoconfig)
   is trusted on that validated TLS alone: **DNSSEC is not required.** The servers are
   TLS-validated on every connect, the resolved host is pinned into the stored config so DNS
   can't move it after setup, and this is how mail autodiscovery works across the ecosystem
   (rule 9). The only **untrusted** case is a **non-HTTPS hop** (the `http://` autoconfig
   variants some small providers still publish), which **must be shown to the user and require
   explicit approval** ("I trust these settings") before any credential is sent. This gate is
   identical on every client. A redirect from HTTPS to `http://` on the **same host and port**
   is not such a hop: it is taken over HTTPS instead, because a server behind a
   TLS-terminating proxy builds its redirects as if it were served in plaintext, and that host
   and port have just answered over TLS. The engine connects by the same rule, so what is found here is
   what it reaches. A redirect to the very URL that issued it, in plaintext, is followed as it
   is: over HTTPS it would only be redirected again.

4. **Autodetect never yields a plaintext config.** The autoconfig parser rejects any
   `socketType` that is not `SSL`/`STARTTLS`, and the recommendation layer only ever routes
   to a server the engine can actually connect over a secured link: implicit TLS (993/465)
   **or STARTTLS** (143/587), the latter since the engine gained STARTTLS support. The
   detected connection security rides on the recommendation (`imap_security`/`smtp_security`)
   and the client passes it straight back on connect, so the engine dials exactly what
   detection found. A **STARTTLS** connect still **fails safe**: the engine requires the
   server to advertise `STARTTLS` and never downgrades to cleartext auth. A plaintext-only
   provider is unrepresentable (a parse error) and can never become an account.

5. **Detection is bounded and fails silently.** Each request has a short timeout (4 s), the
   whole run a hard deadline (10 s), redirects a 5-hop cap, and bodies a 256 KB cap. A
   TLS/cert/transport failure (a self-signed cert, an unreachable host) is a **silent skip**,
   logged at debug, never an error the user sees, never a long hang. "Nothing found" always
   offers manual setup. The **connect** that follows is a different matter: a mail server whose
   certificate does not verify is reported with the certificate, and can be accepted
   ([`certificate-exceptions.md`](certificate-exceptions.md)).

6. **DNS is the host's job.** The core ships no DNS resolver: the MX strategy calls a
   host-provided `MxResolver` (a UniFFI callback port) so each platform's native API answers,
   honouring the device's real DNS configuration (private DNS, a VPN). A client that passes no
   resolver simply skips the MX fallback.

7. **OAuth endpoints are never taken from a fetched config.** No `authURL`, `tokenURL` or
   `clientID` from any document is ever used: a **Microsoft- or Google-family** provider routes
   to the app's own browser OAuth for that provider. **Google is a native-API integration**
   (Gmail + Google Calendar, not IMAP/CalDAV), so a Google address short-circuits detection
   entirely; see the Routing section and rule 10.

   **One field is taken, and only from the provider itself: `<oAuth2><issuer>`.** An issuer is
   a name to look up, not an endpoint to post to: the endpoints that answer to it come from
   that issuer's own RFC 8414 metadata over HTTPS, which is what makes the difference safe.
   It is honoured only from the provider's **own** autoconfig (`autoconfig.{domain}`, the
   `/.well-known/autoconfig/…` variant, or the MX-derived one) over a **trusted** hop. The
   ISPDB's block is still dropped, and so is an issuer on an `http://` hop: the approval rule 3
   asks for covers where a credential is *sent*, not where one is *typed*. What the setup
   screen does with it is [`mail-oauth.md`](mail-oauth.md).

   The **other** OAuth configuration taken from the network is a JMAP server's own published
   metadata, over the RFC 9728 → RFC 8414 chain, after detection has already routed to JMAP.
   See [`jmap.md`](jmap.md) rule 3.

   Both are bound by the same discipline as everything else here: every hop HTTPS, only the
   domain disclosed, a failure silent and falling back rather than dead-ending, plus two of
   their own: the metadata's `issuer` must match the issuer asked about (RFC 8414 §3.3), and
   the server must advertise S256 PKCE. Detection itself runs neither; both are **setup-form**
   steps, after a route has been chosen.

8. **CalDAV and CardDAV are looked for beside every server found, and alone when none was.**
   Autoconfig/ISPDB describe **mail only**, and a JMAP server need not offer calendars or
   contacts, so after a mail or JMAP result the core probes both DAV services (RFC 6764) on
   the account's **email domain** and the **provider's registrable domain** (derived from the
   winning IMAP or JMAP host, e.g. `imap.soverin.net` → `soverin.net`, which advertises CalDAV
   even when the custom `allodia.eu` does not). On each domain it tries the target of the
   `_caldavs._tcp` / `_carddavs._tcp` SRV record and the domain's own `.well-known/caldav` /
   `.well-known/carddav`, concurrently; the SRV target is preferred, then the domain's own, the
   email domain before the provider's. After a clean miss (not an offline one) the email domain
   alone is probed, and a hit there is a **calendar-and-contacts** result rather than nothing.
   Each probe is a `PROPFIND` at depth 0, the request a DAV client bootstraps with (RFC 6764
   §6), not a `GET`: iCloud's CalDAV server answers a `GET` at its well-known with `400`.
   Only an HTTPS `401` (a credential challenge) or `207` (a WebDAV multi-status) counts, so a
   catch-all `301`-to-homepage is not a false positive, and because only HTTPS is followed, a
   discovered endpoint is always tamper-resistant-sourced. **Which uses the found card offers,
   and how each starts, is the core's** (`detect_account_setup`'s `choices`): mail, calendar and
   contacts on the IMAP route, calendar and contacts on the calendar-and-contacts route, all four
   (colleagues included) before a Microsoft or Google sign-in, none before a JMAP sign-in, whose session offers its own after it, and the servers found beside it are offered as an account of their own for whichever of calendar and contacts its session lacks, and only that ([`onboarding.md`](onboarding.md)). A use
   whose server was found starts **on** (opt-out), reusing the account's credential, and contacts
   count as found when a calendar was, since they are looked for at its server; a use whose
   server was not found starts off, and switching it on asks for the URL. The probe is **soft**: every candidate is bounded by
   its own timeout, it runs outside the overall deadline, it never turns a found config into a
   miss, and the engine still does the real authenticated collection discovery at connect (a
   wrong guess degrades to "no calendar", surfaced non-blocking, never a broken account).
   Microsoft and Google carry calendar and contacts over their own session, so what the probe
   found is dropped on those routes.
   Where calendar and contacts are all the address has, and beside a JMAP server, the core also
   asks the server found whether it is Nextcloud, whose card then offers its own sign-in, but only
   when an endpoint found is a PHP script: asking `status.php` of any other server can get the
   person's address banned ([`nextcloud-sign-in.md`](nextcloud-sign-in.md) rule 1).

9. **SRV autodiscovery covers providers that publish services in DNS, not on the apex.** Two
   strategies use the host resolver's SRV lookup (rule 6). The **JMAP probe**, when the apex
   misses **or fails on transport**, resolves `_jmap._tcp.{domain}` and probes each target's
   `.well-known/jmap`: the Fastmail shape, whose apex `.well-known/jmap` `302`s to a `404`
   while `_jmap._tcp` points at `api.fastmail.com`, and a domain whose apex runs no web server
   or serves a certificate for another host. One host failing is not the device being
   offline; without an SRV hit the apex's network error stands. A separate **IMAP/SMTP SRV** strategy resolves both the
   implicit-TLS (`_imaps._tcp` 993 / `_submissions._tcp` 465) **and** the STARTTLS
   (`_imap._tcp` 143 / `_submission._tcp` 587) service labels (RFC 6186/8314), **preferring
   implicit TLS** and falling back to the STARTTLS label only when the implicit-TLS one is
   absent. A STARTTLS SRV target is offered as STARTTLS (rule 4), never plaintext, and the
   engine's connect fails safe if the server doesn't advertise `STARTTLS`. IMAP is required
   (no IMAP SRV → no mail config); Submission is best-effort (a domain publishing neither
   submission label leaves send unconfigured, never blocked). The RFC 2782 `.` "service not
   offered" target is honoured.

   **Trust (rule 3):** an SRV-discovered endpoint is **trusted over validated TLS, without
   requiring DNSSEC.** SRV is the JMAP spec's own discovery mechanism ([jmap.io](https://jmap.io/crash-course/index.html)
   demonstrates it with the cross-domain `example.fm` → `api.fastmail.com` shape), and its
   target is the very host we then TLS-validate, on the probe *and* on every connect, with
   the resolved host **pinned** into the stored config so DNS can't move it afterward. It is
   deliberately trusted even for a **cross-registrable-domain** target (a custom domain hosted
   by a provider, the common case) and even when the provider runs no DNSSEC, as
   **Fastmail does by policy** ([their reasoning](https://www.fastmail.com/blog/dnssec-dane/):
   low adoption, high operational fragility). The residual risk (an on-path DNS attacker at the
   *one-time* setup moment redirecting to a host with a valid cert for *its* name) is the same
   exposure all non-DNSSEC mail autodiscovery has always carried; it is an accepted, documented
   known issue (see Known gaps) pending broader DNSSEC adoption, and the SRV answer's AD bit is
   still surfaced by the resolver for a future opt-in "require DNSSEC" setting. The discovered
   host is always shown on the found card so a cautious user can eyeball it. (SRV is the one
   place the scope exceeds Thunderbird for Android, which does none.)

10. **A consumer Google address needs no detection.** `gmail.com` / `googlemail.com` is always
    Google's native API (there is nothing on a server to probe), so the core routes it to the
    Google sign-in *before* racing any strategy. A **Workspace** (custom) domain still runs
    detection; it is recognised as Google when a strategy returns a Google-family incoming host
    (`imap.gmail.com` / `*.google.com` / `*.googlemail.com`, including a Google MX), and then
    routes to the same native Google flow rather than to IMAP. Google is native-API only: see
    [`provider-oauth.md`](provider-oauth.md) → "## Google".

11. **The manual form offers the port and the connection security, and never takes back a port
    the user typed.** A server autodetection cannot find is the manual form's whole purpose, and
    such a server is often on a port nobody standardised, so the form shows **name, port and
    security side by side**: a port is a field, never a colon the user is expected to know to
    type inside the server name. The port starts at the standard one for the chosen security and
    **follows the picker while it is still the form's own**; the first port the user types is
    theirs, and no later change of security moves it. Clearing the field hands it back, because
    an empty port submits a bare host and the core resolves it to that same standard port, so
    there is nothing else a cleared field could mean. The numbers are the core's
    (`standard_port`, 993/143 and 465/587) rather than each client's, so the port a form offers
    and the port the core dials cannot drift apart. A port already typed **inside** the host
    field wins over the port box: two ports on one server would be a contradiction, and the one
    beside the name is the one the user can see. **The core splits and joins** a server's host
    and port (`server_address_parts`, `server_address`), and every form calls it, the setup form
    and the account page's servers alike, so what is shown and what is dialled are the same. An
    IPv6 literal is written in brackets before its port (`[::1]:993`), as a URL writes it; bare
    (`::1`) it names no port, since its last group would otherwise read as one, and the core dials
    it in brackets on the standard port.

12. **The second step always goes back to the address.** The found card and the manual form, on a
    first run and on a later add alike, carry a way back to the address step, and it keeps the
    address that was typed: somebody who opened the manual form and wants detection after all is
    changing route, not starting over. What the abandoned step filled in goes with it, including a
    certificate it was refused or accepted, because a different address can reach a different
    server. It is drawn on screen as **Back** at the start of the step's footer; a platform whose
    own idiom already goes back (Android's system Back) meets the rule by that route. Back waits
    while a connect or a sign-in is running, whose answer belongs to the step on screen.

13. **Autodiscover is asked one question: does Microsoft 365 host this domain?** A custom domain on
    Exchange Online points `autodiscover.{domain}` at Microsoft, so a plain-HTTP `GET` there is
    redirected to `autodiscover-s.outlook.com`, or an `_autodiscover._tcp` SRV record names
    `autodiscover.outlook.com` ([MS-OXDISCO] §3.1.5.3, §3.1.5.4). Either routes the address to the
    Microsoft sign-in. Any other answer, a self-hosted Exchange included, is nothing found: mail
    reaches Microsoft 365 through Microsoft Graph here, and there is no Exchange protocol to
    connect anything else with. Only those two hosts count; Microsoft's national clouds sign in
    elsewhere. The Autodiscover `POST` is never sent: its body is the address (rule 2), and
    Exchange Online answers it with `401` until the person has signed in, so it would decide
    nothing. The plain-HTTP hop needs no approval (rule 3): it chooses a route, never a server,
    and the sign-in it leads to runs on Microsoft's own TLS endpoints. It outranks autoconfig
    because it answers only that one question, and a domain that moved its mail to Microsoft
    often leaves behind an autoconfig its old web host generates for every domain it serves.
    A domain that has left Microsoft 365 but kept its `autodiscover` record is routed to the
    Microsoft sign-in; "Set up manually" stays on that card. The locations come from
    `mapi-autodiscover`, which performs no I/O; the fetch is detection's own.
14. **A calendar or address-book connect starts at the principal its server named last time,
    and the servers are looked for again only when that is gone.** RFC 6764 §6 has a client
    cache "the service details that were successfully used (user identity, principal-URL with
    full scheme/host/port details)" and bootstrap again when a later connection fails; RFC 6352
    §9.3 calls the principal URL "the key piece of information" a CardDAV client needs.
    - **What is kept.** Each connect reports the principal its server named, and the core keeps
      it beside the stored config (`DavStarts`, one per use, in `dav-principals.toml` in the
      data directory, never in the credential store), so the next connect starts there. The
      configured server stays what setup stored: an account without mail takes its id from it.
      The home the principal names (iCloud's `pNN` host) is kept in memory only, and the
      calendar and contacts are connected again from the principal after 24 hours of uptime
      (`DAV_FRESH_FOR`), so a home the server moved is followed within a day. A redial whose
      server does not answer for one the account has working keeps that connection, and the next
      retry dials it again. Editing the servers forgets the principals.
    - **When to look again.** A stored principal the server says is gone (a `404`, `410` or
      `403`, or no home) sends the connect back to the configured server. When that is gone too,
      or the server refuses the sign-in, the core runs rule 8's lookup again for the account's
      address (`dav_rediscovery`), at most once an hour per account. A refusal counts when a
      calendar or address-book server made it: a mail server's says nothing about where the
      calendar went, so an account with mail is looked for again only for its own calendar or
      contacts. A server that does not answer (a timeout, a DNS failure, a `5xx`, a `429`, a
      certificate that does not verify) changes nothing and is never looked for again: an outage
      says nothing about where the server is, so it never leads to a setup screen.
    - **What is followed.** A server found somewhere new under the registrable domain of the
      one it replaces or of the address, over HTTPS, is followed through the same door as
      editing the servers in Settings (`update_account_endpoints`): the new server connects
      before anything is stored, and what the device held of a use whose server moved host is
      synced again from it.
    - **What is asked.** A server found on **another site** is never followed silently: that is
      how a provider moving looks, and also how a changed or tampered DNS answer looks, and
      RFC 6764 §8 has a client "verify with the user" when a server falls outside the domain it
      expected. The use is paused (`UseProblem::ServerChanged`, `account_server_change`) and
      nothing is sent to the new server. Each client says "Calendar paused: waiting for you to
      confirm a new server." under the use's switch and above the calendar or contacts, with a
      **Review** action that asks the question naming both sites (`server_changed_title_*`,
      `_body_*`, `_before`, `_now`, `_advice`, `_unsure_*`): in a dialog, or inline on the account's
      page where Settings is itself a dialog that cannot open another (Windows).
      **Not now** is the default response, so a stray Return or tap never allows; it needs no
      call and leaves the use paused. **Allow new server** (`AllowServerChange`, a change on the
      account's page) moves the account as above, and a refused new server leaves it paused as
      it was, which the question says (`failed`, `server_changed_failed`). The question stays
      open while Allow runs, and "Not now" waits for it, since closing would not stop it. Every
      use the change moves has to connect on its new server, not only the mailbox. Allow hands
      back the question the client showed, because a lookup can replace it while it is on screen:
      a replaced one moves nothing and the question asks the new one in its place, so the
      credential never goes to a site the person was not shown. One already settled, from
      another surface or by the use connecting again, closes the question rather than reporting
      a failure, and a change a lookup found while the allowed one was connecting stays to be
      asked. A paused use that
      connects again by itself is no longer paused, and a failed dial of the whole account keeps
      the pause, since it answers nothing.
    - The lookup needs the host's DNS for the SRV records, which each client hands the core once,
      right after building the app (`set_dns_resolver`); before that the core does not look again.

## Strategy order

The whole flow has three stages: **(1)** the six discovery strategies below, raced in priority
order; **(2)** the [DAV probe](#the-rules) (rule 8, not one of the raced strategies);
**(3)** [routing](#routing) the winner onto a prefilled client form.
Stages 1–2 are the discovery; stage 3 is what the client does with the result.

The six strategies, for `user@company.example`, in priority order (each an independent parallel
task):

| # | Strategy | Requests (in order) |
|---|---|---|
| 0 | JMAP probe | `https://company.example/.well-known/jmap`, then (on a clean miss) `_jmap._tcp.company.example` SRV → `https://{target}/.well-known/jmap` per target |
| 1 | Autodiscover | `GET http://autodiscover.company.example/Autodiscover/Autodiscover.xml`, redirects followed, beside `_autodiscover._tcp.company.example` SRV; a hit only when either lands on Microsoft 365's own service (rule 13) |
| 2 | Autoconfig | `https://autoconfig.company.example/mail/config-v1.1.xml` · `https://company.example/.well-known/autoconfig/mail/config-v1.1.xml` · the same two over `http://` (untrusted) |
| 3 | ISPDB | `https://autoconfig.thunderbird.net/v1.1/company.example` |
| 4 | IMAP/SMTP SRV | `_imaps._tcp.company.example` (required) + `_submissions._tcp.company.example` (optional) SRV lookups, implicit-TLS labels only |
| 5 | MX fallback | host MX lookup → registrable domain via the Public Suffix List (+ the MX host minus its first label) → `https://autoconfig.{mxdomain}/mail/config-v1.1.xml` then the ISPDB for it |

The **JMAP probe** counts a domain as JMAP-capable on a terminal 2xx JSON session
(`capabilities` present) or a `401` + `WWW-Authenticate` (the Stalwart/Fastmail shape), with
every hop HTTPS. On an apex hit the stored base URL is `https://{domain}`; on an SRV hit it is
the target's origin (`https://api.fastmail.com`, port kept only when non-standard). Either way
the engine re-resolves `/.well-known/jmap` at connect, so no ephemeral redirect target is baked
in. The SRV path is skipped under the dev-harness override (which targets a fixed local base).

After a **mail** or **JMAP** result, and after a clean miss, the **DAV probe** (rule 8, not one
of the raced strategies) looks for CalDAV and CardDAV:

| Domain | Requests, per service, concurrently |
|---|---|
| Email domain | `_caldavs._tcp.company.example` SRV → `https://{target}/.well-known/caldav` · `https://company.example/.well-known/caldav` (the same for `carddav`) |
| Provider domain (mail or JMAP result only) | the same, on the registrable domain of the winning host |

No port guessing/probing, no Autodiscover beyond recognising Microsoft 365, no bundled
`providers.xml`: otherwise the scope of Thunderbird for Android, **extended** with the JMAP and
IMAP/SMTP SRV strategies (rule 9), which Thunderbird omits.

## Routing

The core maps a detection result onto a route the client prefills (this encodes what *this*
engine can connect, so it lives in `mailcal-account`, not the protocol-neutral detector):

- **JMAP found** (apex or `_jmap._tcp` SRV, including a cross-domain provider host) → the JMAP
  form, server prefilled (password/token entry only). The discovered host is shown on the card.
- **Microsoft 365 found by Autodiscover** (rule 13), **or a Microsoft-family incoming host**
  (`outlook.office365.com` / `*.office365.com` / `*.outlook.com`) → the Microsoft 365 browser
  sign-in, regardless of any Basic auth the
  ISPDB still lists (Microsoft retired it). The detected address is passed as the OAuth
  `login_hint` so Microsoft targets *that* account, and a declined/failed sign-in is shown on
  the card (never a silent dead-end); see [`provider-oauth.md`](provider-oauth.md) rules 8–9.
- **A Google address, or a Google-family incoming host** (`imap.gmail.com` / `*.google.com` /
  `*.googlemail.com`) → the native **Google (Gmail + Google Calendar)** browser sign-in. A
  **consumer** address (`gmail.com` / `googlemail.com`) routes there immediately with no server
  detection (rule 10); a **Workspace** domain is recognised from a detected Google-family host.
  The detected address is passed as the OAuth `login_hint`, and the client shows the **Early
  Access gate** before sign-in (see [`provider-oauth.md`](provider-oauth.md) → "## Google"). This
  is native-API only, Gmail + Calendar over Google's own session, so it never falls back to
  IMAP/CalDAV.
- **Otherwise the first TLS-or-STARTTLS incoming** → the IMAP form, host fields prefilled and
  the detected connection security (implicit TLS or STARTTLS) carried through to connect; the
  outgoing server likewise, or none when the provider has no SMTP the engine can use (send
  stays unconfigured rather than blocking mail-read). An `_imaps`/`_imap` /
  `_submissions`/`_submission` SRV result (rule 9) lands here too. A CalDAV or CardDAV endpoint
  found by the DAV probe (rule 8) rides along on this route, offered pre-selected, reusing the
  account's credential. Any issuer the provider named for itself (rule 7) rides
  along too, and the form asks the server what it accepts before drawing a credential field
  ([`mail-oauth.md`](mail-oauth.md)).

  **A document listing only `OAuth2` lands here now.** It used to route to manual setup as an
  "OAuth-only provider", which was a fact about this client rather than about the provider, and
  stopped being true when IMAP gained OAuth. What a document *claims* is a routing hint either
  way: which credential is actually asked for is settled against the live server.
- **No mail, but a calendar or address book** → an account used for calendar and contacts
  only, its endpoints prefilled.
- **Nothing found** / **offline** → manual setup, with a plain-language reason line.

**A route the build cannot start is never recommended.** The Microsoft and Google sign-ins need
that provider's OAuth client registration, which is injected at build time
([`BUILDING.md`](../BUILDING.md)), and `recommend` is told which of them exist. Without Google's,
a Gmail or Workspace address takes the IMAP app-password route the native one supersedes; it
still works, which is why it is the fallback. Without Microsoft's there is no such route: Microsoft
retired Basic auth, so the ISPDB settings that remain cannot log in, and the address is reported as
**OAuth-only** rather than prefilled into a form that fails at the password. The wizard hides the
matching account-type choice on the same evidence, so neither can be reached by hand either.

## Privacy

Detection discloses the **domain**, never the local part (rule 2). Per-strategy attempts are
logged at **debug** level (which carries the domain-bearing URL); info-level logging carries
only strategy names + outcome kinds, consistent with [`logging.md`](logging.md)'s
never-log-content rule. Account connection is **not** jurisdiction-gated: the
`JurisdictionGate` is an AI/model concern, not an account-connection one (see
[`provider-oauth.md`](provider-oauth.md) → "Sovereignty scope"). The domain is disclosed to
the provider's own endpoints, to Mozilla's ISPDB, and to the device's DNS resolver (including
the `_service._tcp.{domain}` SRV queries of rule 9); a JMAP-SRV *target* host additionally sees
a `.well-known/jmap` probe, but only that host. [`privacy-policy.md`](privacy-policy.md) §3
discloses this (the ISPDB third party, the DNS lookups, domain-only). The DAV probe (rule 8)
stays within this envelope: it discloses only the email domain and the provider's registrable
domain, to the DNS resolver as `_caldavs._tcp` / `_carddavs._tcp` owner names, to their own
`.well-known/caldav` and `.well-known/carddav`, and to the host their SRV record names (the
user's own provider, no new third party), never the local part.

## Per-platform matrix

Legend: ✅ implemented · 🚧 code-complete, runtime unverified · ⬜ planned · n/a marked "n/a".

| Gate | Shared core | macOS / iOS | Windows | Android | Linux |
|---|:---:|:---:|:---:|:---:|:---:|
| Email-first prompt → routed prefill | ✅ | ✅ | ✅ | ✅ | ✅ |
| Detected servers shown to confirm, not retype (password is the only field) | ✅ | ✅ | ✅ | ✅ | ✅ |
| Manual account-type picker (IMAP · JMAP · Microsoft · Google) | n/a | ✅ | ✅ | ✅ | ✅ |
| Manual port **and** connection-security selector (rule 11) | ✅ | ✅ | ✅ | ✅ | ✅ |
| A server's host and port split and joined by the core, an IPv6 literal in brackets (rule 11) | ✅ | ✅ | ✅ | ✅ | ✅ |
| Google native route (consumer fast-path + Workspace-host) | ✅ | 🚧 | 🚧 | 🚧 | ✅ consumer fast-path |
| JMAP probe · autoconfig · ISPDB | ✅ | ✅ | ✅ | ✅ | ✅ |
| Microsoft Autodiscover, Microsoft 365 only, above autoconfig (rule 13) | ✅ | ✅ | ✅ | ✅ | ✅ |
| Untrusted-settings approval gate | ✅ | ✅ | 🚧 | ✅ | ✅ |
| Refused-certificate acceptance ([`certificate-exceptions.md`](certificate-exceptions.md)) | ✅ | ✅ | ✅ | 🚧 | 🚧 |
| "Set up manually" escape + reason line | ✅ | ✅ | 🚧 | ✅ | ✅ |
| Back from the second step to the address (rule 12) | n/a | ✅ | ✅ | ✅ system Back | ✅ |
| MX fallback (host DNS) | ✅ | ✅ libresolv | 🚧 DnsQuery_W | ✅ DnsResolver | ✅ GIO Resolver |
| JMAP-SRV autodiscovery (`_jmap._tcp`) | ✅ | ✅ | 🚧 | ✅ | ✅ |
| IMAP/SMTP SRV (`_imaps`/`_submissions`, RFC 6186/8314) | ✅ | ✅ | 🚧 | ✅ | ✅ |
| DNSSEC AD bit read (reserved for a future "require DNSSEC" opt-in) | ✅ | n/a | n/a | ✅ | n/a |
| CalDAV follow-on discovery (RFC 6764) | ✅ | ✅ | 🚧 | ✅ | ✅ |
| CardDAV, DAV SRV, DAV beside JMAP, the calendar-and-contacts result (rule 8) | ✅ | ✅ | ✅ | ✅ | ✅ |
| The found card's choices, decided in the core (rule 8) | ✅ | ✅ | ✅ | ✅ | ✅ |
| JMAP OAuth metadata chain (RFC 9728 → 8414 → 7591), offered only when advertised | ✅ | ✅ | 🚧 | ✅ | ✅ |
| `<oAuth2><issuer>` read from the provider's own trusted autoconfig, carried to setup | ✅ | ✅ | ✅ | ⬜ | ✅ |
| A calendar or address-book server whose principal is gone looked for again (rule 14) | ✅ | 🚧 | 🚧 | 🚧 | 🚧 |
| Calendar and contacts connects start at the stored principal; an outage changes nothing (rule 14) | ✅ | ✅ | ✅ | ✅ | ✅ |
| A server found on another site asked about, the use paused until allowed (rule 14) | ✅ | ✅ | ✅ | ✅ | ✅ |

The **CalDAV follow-on** offers the discovered calendar as an ✉ Email / 📅 Calendar sectioned
card on every client (a pre-checked opt-out toggle when found, an opt-in manual field otherwise,
hidden until the offer is accepted, so an empty box never reads as a calendar we failed to fill
in); on Apple, Linux and Windows the card is the core's choices, contacts included (rule 8). The
Windows found card names its servers rather than offering them to edit, and `AddAccountTests`
reads them as lines, with no server field on screen until "Set up manually"; the discovered-CalDAV
prefill specifically is still owed.

The **host DNS resolver** (MX **and** SRV via one `MxResolver` port) is the only per-platform
native code. SRV- and MX-derived configs are trusted on the validated TLS fetch regardless of
the AD bit, so they detect the same on every platform (no approval prompt for a normal DNS-based
setup on any client). The AD bit is nonetheless read where the API allows: Android via
`android.net.DnsResolver.rawQuery` with a self-built query; macOS/iOS (libresolv `res_9_query`)
and Windows (`DnsQuery_W`) do **not** surface it; Linux's GIO resolver adapter likewise reports it
unavailable, and plumbed through, **reserved for the future opt-in "require DNSSEC" setting**
(which would need those resolvers to surface the bit first). Where a host exposes raw DNS, its
MX/SRV wire codec is pure and unit-tested (`DnsMessage` on Android/Apple; Windows parses via the OS
`DnsQuery` and its routing logic is unit-tested in the plain net10.0 assembly). Linux instead uses
GIO's typed records and needs no wire codec.

On Apple platforms, `res_9_query` is **not safe to call concurrently**: its per-thread `_res`
isolates the resolver *state struct* but not the process-global `dns_res_send` configuration and
socket path, so the parallel MX/JMAP-SRV/IMAP-SRV lookups (the engine fans them out on separate
blocking threads) race inside it and crash: a SIGSEGV in `sock_eq`. `SystemMxResolver` therefore
serializes every libresolv query behind one process-wide lock; the lookups run only at setup and
return fast (usually NXDOMAIN), so the serialized cost is immaterial. Windows' `DnsQuery_W` and
Android's `DnsResolver` are concurrency-safe and need no such lock. (This only surfaced once SRV
autodiscovery added a second and third concurrent lookup; the MX-only era ran one at a time.)

## Known gaps

- **Rule 12 is driven on Windows and iOS, not on macOS.** `OnboardingTests.cs` and
  `AddAccountTests.cs` press "Set up manually", then Back, and read the address back;
  `AccountSetupBackTests` does the same on iOS from the found card and the manual form, on a first
  run and a later add. The Apple UI suite is iOS only, so macOS shares the view but is checked by
  eye. Linux asserts the address it goes back with (`setup_uses_widget_tests`) and that Back waits
  for a running connect (`setup_manual_tests`). Android steps back with the system Back
  (`BackNavigationTest`) and draws no button, which the rule allows.
- **Apple drives the manual form's port and security against SSL servers only.**
  `ImapSignInHarnessTests` (iOS UI suite, against the harness) carries a detected server into the
  manual form and reads its host, port and security off the screen; macOS shares the view. The
  harness's autoconfig names SSL for both servers, so a detected STARTTLS server and the picker
  moving a port are not driven on Apple; Windows, Linux and Android have each been driven against
  a real STARTTLS server.
- **Google routing depends on host recognition for Workspace domains.** A consumer
  `gmail.com` / `googlemail.com` address is routed to native Google with certainty (rule 10),
  but a **custom Workspace domain** is only recognised when a strategy returns a Google-family
  incoming host (`imap.gmail.com` / `*.google.com` / a Google MX). A Workspace domain that
  resolves to neither (e.g. one fronted by a mail gateway) detects as generic IMAP instead,
  and the user picks Google manually. (Consumer Gmail no longer routes to IMAP app-password;
  that path is gone.)
- **DNS-based discovery is not DNSSEC-protected (accepted, documented).** SRV **and** MX-derived
  autodiscovery trust a result reached over CA-validated TLS without requiring DNSSEC, because
  DNSSEC adoption is low and major providers (incl. **Fastmail**) run none by policy. The
  residual risk is an on-path DNS attacker **at the one-time setup moment** redirecting to a
  host with a valid cert for *its* own name; after setup the resolved host is pinned and DNS
  can't move it (autodiscovery never runs again, see below). This is the same exposure all
  non-DNSSEC mail autodiscovery has, is one tap from "Set up manually", shows the discovered
  host for eyeballing, and the AD bit is plumbed for a **future opt-in "require DNSSEC" security
  setting** (a cross-platform Settings surface; it would also need the Apple/Windows/Linux
  resolvers to surface the AD bit, which they don't yet).
- **Autodiscovery runs only at account creation.** `detect_account_settings` is called solely
  from the setup screens; nothing in connect/reconnect/sync re-resolves a server. The chosen
  host is frozen in the stored config and TLS-revalidated on every connection, so the trust
  decision above is a one-time, setup-only exposure, not an ongoing one.
- **A wildcard-`401` server can be a JMAP false positive.** It routes to a JMAP form whose
  real connect then fails honestly, one tap from manual: bounded, not silent. (An SRV-target
  wildcard `401` is the same, one extra DNS hop removed.)
- **SRV can leave send unconfigured.** The IMAP/SMTP SRV strategy now queries both the
  implicit-TLS (`_submissions._tcp` 465) and STARTTLS (`_submission._tcp` 587) labels, so a
  domain publishing either gets send configured. A domain that publishes an IMAP SRV but
  *neither* submission label still gets mail-read with send unconfigured, the same honest
  degradation as the outgoing-`None` case above. (Such domains are usually also covered by
  autoconfig/ISPDB, which rank higher, and a Google-hosted domain routes to the native Google
  API before this applies.)
- **Windows MX/SRV resolver + some setup-UI paths are runtime-unverified.** The WinUI XAML half
  now **compiles and is UIA-verified on a Windows host**: the email-first prompt routes a live
  detection to a prefilled form (`someone@gmail.com` → `imap.gmail.com` / `smtp.gmail.com`), and a
  **detected STARTTLS config connects for real** (a live IMAP-STARTTLS probe to the seeded harness
  synced its folders). Still unverified on a Windows host: `WindowsMxResolver`'s live MX/SRV
  lookups (incl. `ResolveSrv`), the native Google sign-in route, and the untrusted-approval /
  "set up manually" / CalDAV-follow-on runtime paths: their routing/gating logic and the DNS
  wire codec are unit-tested cross-platform (net10.0), not yet driven end-to-end on Windows.
- **Linux is runtime-verified; the automated run and two strategies are what remain.** Every route
  was driven against **real providers on 2026-08-19**, on the developer's own accounts, and the
  diagnostic log names the winning strategy in each case: `mail via MxIspdb` and
  `mail via MxAutoconfig +caldav` (so the **GIO MX fallback** and the **CalDAV follow-on** both
  fired for real), `mail via Ispdb`, and `jmap via JmapSrv` (Fastmail's cross-domain
  `_jmap._tcp` → `api.fastmail.com` shape, trusted with no warning). From there: a detected
  Microsoft address through browser sign-in to a synced Graph account (6 folder providers plus the
  calendar), a Soverin IMAP address to a found card showing both servers with its discovered
  `caldav.soverin.net` pre-checked, Gmail to the Early-Access-gated Google card and a connected
  Gmail + Google Calendar, and the Fastmail JMAP sign-in through the full RFC 9728 → 8414 → 7591
  chain, **including a refresh-token rotation persisted to Secret Service on the first refresh**
  (the ratcheting-server path of [`provider-oauth.md`](provider-oauth.md) rule 5, previously
  unexercised on this platform).

  **Microsoft** routes to the same browser sign-in as the other clients rather than to a password
  form Microsoft would refuse. The **manual** form is no longer IMAP-only: an account-type picker
  offers IMAP / JMAP / Microsoft / Google, "Set up manually" on a detected card opens that route
  prefilled, and the manual JMAP pane runs the same fail-soft sign-in pre-flight when the user
  moves on from the address.

  Two rows are ✅ on the strength of a **driven widget tree** rather than a live provider, and the
  distinction is worth keeping: the **untrusted-approval gate** was exercised through the
  showcase's scripted non-HTTPS recommendation (no real `http://` provider was contacted: the
  gate under test is client-side, and Connect stays insensitive until the box is ticked), and the
  **miss reason line** through each `MissReason` rendered into the manual form. What is still
  owed: **IMAP/SMTP SRV** (`_imaps`/`_submissions`) never won a race here, because every address
  tried was covered by a higher-priority strategy; the complete **automated** email → provider
  sign-in → Secret Service save → synced inbox AT-SPI run; and the Graph refresh/rotation path,
  since no Microsoft token has rotated yet.

  **The detected JMAP card shows nothing to act on until the pre-flight answers.** It used to render
  the secret field immediately and take it away when the offer arrived (measured at 1.6 s against
  Fastmail, long enough to read as the app changing its mind). It now shows what it is waiting for,
  then either the button or the field. Because the card would otherwise have nothing to act on, a
  **deadline races the probe** (the discovery chain has no overall timeout of its own): whichever
  answer lands first decides, and a silent server falls back to the secret field rather than
  stranding the user. The **manual** pane keeps its secret field throughout: it is already on
  screen, so a negative answer changes nothing there and must not rebuild over a secret being
  typed.
- **No client has yet seen a provider move a server (rule 14).** The core's tests drive the
  trigger end to end against a server whose start is gone and one that does not answer, a moved
  SRV record, and the rule that keeps a password within its provider (`dav_rediscovery_tests`,
  `rediscover_tests`); every client hands the core its DNS at launch, but none has run against
  a server that actually moved, so each cell stays 🚧 until one does.
- **TXT `path` records are not read** (RFC 6764 §4). The host resolver has no TXT lookup, so a
  DAV server whose context path is published only in TXT, and not under `.well-known` on the
  SRV target, is not found, and the user adds it manually.
- A Microsoft-family or Gmail result runs the DAV probe but discards it: those carry calendar
  and contacts over their own session, costing a few bounded, concurrent requests.
- **The discovered endpoint is a hint, not a guarantee.** The unauthenticated probe proves a
  CalDAV service exists; the engine's authenticated PROPFIND at connect is the real validation,
  and a failure degrades to "no calendar" (surfaced non-blocking), never a broken account.

## Testing

- **Core** (`crates/mailcal-autodetect`, offline): the parser (mutation-style, one test per
  error), the fetcher (one-shot 127.0.0.1 servers), the JMAP probe (apex **and** `_jmap._tcp`
  SRV fallback, trusted vs. approval-gated), the MX derivation, the IMAP/SMTP SRV strategy, SRV
  target selection (the `.` sentinel, a zero port, priority order, the trailing-dot trim), the
  DAV probe (classification, CardDAV beside CalDAV, the SRV target before the domain's own and
  the email domain before the provider's, the per-candidate budget), and the orchestrator's
  priority/deadline behaviour under `tokio` paused time (including the **Fastmail-shape** case
  where a `_jmap._tcp` SRV hit beats an ISPDB IMAP result, and DAV beside JMAP or alone),
  ~127 tests. The recommendation
  mapping (`mailcal-account`) and the FFI conversion (`mailcal-bindings`) each have per-rule
  tests (including the CalDAV pass-through). A gated live test (`AUTODETECT_LIVE=1`) hits
  gmail/fastmail read-only.
- **Clients**: the DNS wire codec (MX **and** SRV: golden query bytes, parse, the `.` root
  target), the connect-gating, and the calendar opt-out/opt-in → effective-CalDAV-URL logic
  are unit-tested on Android (JVM), Apple (package `Testing`), and Windows (net10.0). Linux uses
  GIO's typed MX/SRV records and unit-tests trailing-dot/root-target normalisation plus the detected
  security/CalDAV conversion. Rule 11's field has a suite of its own per client
  (`ManualServerFieldTests` on Apple and Windows, `setup_server_field_tests` on Linux,
  `ManualServerFieldTest` on Android): the port follows the security until it is typed, a cleared
  field hands it back, a port inside the host name wins, and a detected server is adopted split.
  The standard ports themselves are the core's, asserted in `mailcal-bindings`, and so is the
  split and join, IPv6 literals included, in `mailcal-account`'s `server_address_tests.rs` and
  `config_edit_tests.rs`; Windows and Android, whose suites load no cdylib, are handed it. End-to-end,
  detection was driven on a device against real public domains (gmail → Google sign-in, outlook →
  Microsoft) and against the local Stalwart harness (JMAP → connect → inbox sync) via the
  dev-only `MAILCAL_AUTODETECT_WELL_KNOWN_BASE` override (see [`debugging.md`](debugging.md)).
  The Fastmail JMAP-via-SRV path is proven by the deterministic orchestrator test above **and
  verified live on a real Android device** with the native resolver: `user@fastmail.com` routes to
  the JMAP found card showing `JMAP · api.fastmail.com`, **trusted, no warning**
  (`autodetect: jmap via JmapSrv (trusted)` in the log). Detection's job (route + prefill the right
  server) ends there; the subsequent JMAP-connect authentication is a separate concern.
- **Rule 14's question** is reached against the harness through the debug-only
  `MAILCAL_FAKE_SERVER_CHANGE` ([`debugging.md`](debugging.md)), which substitutes the lookup's
  answer and nothing else: a loopback server has no site the question could name. Windows drives
  it end to end in `Mailcal.UiTests` (`ServerChangeTests`): a refused sign-in, the paused uses on
  the account's page, the inline question, an allow the new server refuses, and one that moves the
  account.
- **Linux** additionally has a **GTK widget suite** driven on a private headless compositor, in the crate's single GTK
  test (GTK initialises once, on one thread, so what it covers lives in files beside it): which
  surface each route renders and (the half a screenshot cannot check) what it must *not* put on
  screen. An OAuth route exposes **zero** entry fields; a detected JMAP card mid-pre-flight shows
  neither the offer nor a secret; a failed sign-in restores the secret **and only it**, since
  detection already found the server; a discovered calendar is pre-checked with its manual field
  hidden until accepted; an unapproved untrusted card holds Connect insensitive until the box is
  ticked; the account-type picker reaches the model; and each `MissReason` renders its line.
  End-to-end it was driven against **real providers**; see the Linux entry under Known gaps for
  the strategies the log recorded.
