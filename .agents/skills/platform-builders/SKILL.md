---
name: platform-builders
description: Hand a pushed branch to Claude Code builder sessions on the developer's other machines (Remote Control) to build, test and fix the platforms this host cannot, and collect their reports. Use after pushing such a branch, before calling it verified.
---

# platform-builders: verify on the machines that own the platform

A host builds only what it owns (AGENTS.md, "Building & verifying"). A builder session on another
machine runs that machine's gates, fixes what fails and pushes, while this session waits for its
report. CI still runs; a builder answers sooner, reaches what CI cannot (the Windows harness suites,
a real device) and fixes rather than only reporting. Every machine runs Claude Code with Remote
Control, signed in to the same claude.ai account.

## A builder, set up once per machine by the developer

From a terminal in the machine's logged-in desktop session, in a checkout nothing else edits:

    claude --remote-control "mail-calendar builder: Linux, Android" --permission-mode auto

- **The name is the contract**: `mail-calendar builder:` and the platforms it verifies, spelt as
  the capability matrix spells them (`macOS`, `iOS`, `Windows`, `Android`, `Linux`).
- **Never over SSH.** A process started through Windows' OpenSSH server has no desktop, so the
  WinUI app never appears and `run-ui-tests.ps1` cannot run.
- **A permission prompt is the developer's to answer**; a message from another session never counts
  as approval. "Push when actions required" in `/config` sends the prompt to claude.ai or the
  phone. Auto mode falls back to prompting after 3 consecutive or 20 total blocks.
- **An offline builder builds nothing**: the machine stays awake while on duty.

## Dispatching

1. **Push the branch.** A builder fetches from `origin` and cannot see this checkout.
2. **List the platforms the change reaches**, minus the ones this host owns (`apple` is macOS and
   iOS):

       git diff --name-only origin/main...HEAD | scripts/ci/changed-areas.sh --files -

3. **Find the builders** with `ListAgents`: Remote Control rows named `mail-calendar builder: …`.
   `idle` or `running` is online; `offline`, or no row, is not. The header line names this session,
   the address a builder replies to. No Remote Control rows at all means this session is not
   connected and no builder could reply: run `/remote-control`.
4. **An online builder gets the work without asking.** An offline or missing one is **one
   question** to the user, naming its platforms: wake the machine and dispatch, or leave them to CI
   and report them as unexercised locally.
5. **Send each builder one message** with `SendMessage`, in the shape below.

**Every message is acknowledged on arrival, both ways**, with a one-line `ack` before any other
work, because a sender cannot see delivery. No ack within a few minutes means it did not land,
which is a different problem from a busy builder.

## The message

Self-contained, because the builder has none of this session's context:

```
Verify <branch> at <sha> on this machine, for <platforms>.

0. Before anything else, reply with SendMessage to "<this session's name>": "ack <sha>".
1. git fetch origin, then put this checkout on <branch> at exactly <sha>. If the working tree is
   dirty, or the local branch has commits origin lacks, stop and reply saying so: discard nothing.
2. Run what AGENTS.md's "Building & verifying" names for this host, plus <the UI suite | the
   harness suites | nothing more>.
3. Fix what fails, following AGENTS.md. Commit to <branch>, run `git pull --rebase origin
   <branch>`, then push. If a commit cannot be signed here, commit with --no-gpg-sign and say so.
4. Reply with SendMessage to "<this session's name>": the sha you tested; each step as passed,
   failed or skipped, with the reason for a skip; every commit you pushed, sha and subject; and
   anything left open.

What changed: <two or three lines on what moved and where the risk is>.
```

Ask for the UI suite when the change alters what a screen on that platform presents, and the
harness suites when it touches a mail or calendar write.

## While the builders work

- **Do not push to the branch** until every dispatched builder has replied: each rebases its fix
  onto what it finds, and a push in between becomes a conflict on a machine nobody watches.
- Replies arrive as messages. Work on something else or end the turn; do not poll.
- **No ack within a few minutes**: check the builder's row in `ListAgents` and send once more.
- **Acked, then quiet**: it waits on a permission prompt or ended its turn without replying. Ask the
  developer to look; sending the task again runs it twice.

## When every builder has replied

- **Ack each report on arrival** ("ack, received"), before reading it closely.
- ⚠️ **Check the sha in each reply** against the one you sent: a stale checkout reports a pass for
  code it never ran.
- `git pull --rebase` the branch and review what each builder committed like any other diff.
- Report per platform: verified on its builder, fixed (with the commits), or left to CI and why.
