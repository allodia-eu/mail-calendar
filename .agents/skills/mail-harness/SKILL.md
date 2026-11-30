---
name: mail-harness
description: Start, stop, reset, reseed or inspect the local seeded Stalwart mail and calendar server (Docker, scripts/dev/harness.sh). Use before driving any client, so it has a deterministic local mailbox instead of a personal account.
---

# mail-harness: the local Stalwart test server

A seeded [Stalwart](https://stalw.art) server in Docker on loopback, with throwaway credentials:
the default debugging target, and the one CI uses (`.github/workflows/ci.yml`). Use a personal
mailbox only when the user asks. Detail: [`docker/stalwart/README.md`](../../../docker/stalwart/README.md).

## Commands

| Command | What it does |
|---|---|
| `scripts/dev/harness.sh up [--bulk]` | Start and seed; blocks until healthy; idempotent. `--bulk` adds dozens of messages in varied states and folders. |
| `scripts/dev/harness.sh status` | Health, the host-port table, the seeded accounts. |
| `scripts/dev/harness.sh logs [-f]` | The server's own logs (seeding, requests). |
| `scripts/dev/harness.sh reset [--bulk] [--keep-clients]` | Wipe the volumes and bootstrap from empty, **clearing this host's client dev stores too** (`--keep-clients` opts out; see below). |
| `scripts/dev/harness.sh deliver [--from B] [--subject S]` | Append a fresh message to alice's INBOX over IMAP, for IDLE push and a background-sync detect pass. |
| `scripts/dev/harness.sh certs` | Re-extract the served certificates for `MAILCAL_EXTRA_CA`. |
| `scripts/dev/harness.sh test` | Every gated live suite against it, as CI runs them. |
| `scripts/dev/harness.sh down` | Stop and remove the container. |

## What you get

- **Ports, loopback only:** JMAP, CalDAV and admin `http://127.0.0.1:28080`; SMTP
  `127.0.0.1:12025` (plaintext); IMAP `127.0.0.1:12993` (implicit TLS, self-signed).
- ⚠️ **`11xxx`/`18080` is the engine repo's harness**, a separate compose project (AGENTS.md,
  "Running & debugging a client"): Compose keys a project on its `name:`, so a shared name makes
  `up` adopt the other's container and volumes ([README](../../../docker/stalwart/README.md#why-these-are-not-the-engines-numbers)). If a seed you added is missing while everything answers, check
  `docker ps` for the other project before debugging anything else.
- **Accounts:** `alice@test.local` / `harness-alice-pw` (mail and calendar), `bob@test.local` /
  `harness-bob-pw`, `dave@test.local` / `harness-dave-pw` (an empty mailbox to invite), `admin` /
  `harness-admin-pw`. Throwaway fixtures: safe to hardcode and log.
- **Seed:** threads, an attachment, flagged and read states, duplicate and missing Message-IDs,
  calendar events (recurring with exceptions, attendees, all-day). `--bulk` adds volume in the
  dev-only folders `Lists`, `Newsletters`, `Bulk` and `DeepThread`, and dated from the day of the
  seed: `Paging` (250 messages, more than two pages) and `OlderMail`, `FewOld` and `OnlyOld`, whose
  older mail lies outside the sync depth and draws the older-mail notice (folder pane, rule 36).
- **Writing style:** eight of alice's own replies in `Sent Items` (English and Dutch, dated inside a
  new account's sync window), and `scripts/dev/ai-mock.py`, a canned model on `127.0.0.1:28434`
  for the own endpoint ([`docs/debugging.md`](../../../docs/debugging.md), "Learning a writing
  style and drafting a reply against the harness").

## Usage notes

- Bring it **up first**, then boot a client with the **debug-app** skill; clients default to it.
- Android boot tooling maps the device's localhost to the host with `adb reverse`, so the dev
  account uses `127.0.0.1` on emulators and physical devices alike.
- ⚠️ **Read a contact write back over the protocol that wrote it.** After a JMAP `ContactCard/set`,
  the CardDAV rendering of the card lacks `ORG`, `TITLE` and `EMAIL` (only `FN` and a `JSPROP`
  line), while `ContactCard/get` shows it intact. Read through the wrong door, it looks like data
  loss. The default dev account is JMAP.
- ⚠️ **A reset invalidates every client store, silently.** Stalwart mints the same ids from an empty
  database for a different set of messages, so a client that kept its cache opens someone else's
  body and attachments for every message, without an error. Hence `reset` clears this host's dev
  stores:
  - **close the app first**: a running one holds the store open, and the script warns rather than
    half-clearing it;
  - the next launch shows the first-run usage-statistics screen (the UI suite settles it itself);
  - a phone's or simulator's store is out of reach: reinstall the app or clear its data there.
