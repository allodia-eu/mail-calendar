# The test agent

Every desktop client can answer a test, a script or a coding agent from inside the running app:
find a control, act on it, wait for the screen to change, all in one request each and without a
pixel coordinate. This doc is the protocol every client's agent speaks, so one client
([`scripts/dev/agent.py`](../scripts/dev/agent.py)) and one conformance suite
([`scripts/dev/agent_conformance.py`](../scripts/dev/agent_conformance.py)) drive them all.

Each agent is its own code, because each walks its own toolkit; what is shared is this wire.

## Rules

1. **Debug builds only, and only when asked.** The agent is compiled out of a release build and
   starts only when `MAILCAL_TEST_AGENT` names an endpoint at launch. No installed copy answers.
2. **It answers the person who started the app and nobody else.** A Unix socket is created mode
   0600 in a directory only its owner can enter; a named pipe takes the default ACL of its creator.
3. **It does what a person could do, and refuses what a person could not.** A disabled control, a
   read-only field, a list position past the end and a row that does nothing are refusals with a
   code, never a silent success. An agent that acts where a person cannot passes tests the product
   would fail.
4. **It never guesses.** A filter that matches nothing names what was near; `press` and `fill`
   refuse two matches. An unknown verb or argument is a refusal, so a misspelt filter cannot match
   everything.
5. **Waiting is a request, never a sleep.** `wait` returns the moment its filter matches (or
   stops matching), and `settle` returns when the app and the core have both been quiet.
6. **The accessibility tree stays the judge of what assistive technology gets.** The agent reads
   the toolkit's own objects, which is why it is fast; a suite that asserts on what a screen
   reader says keeps asking the platform's accessibility API (`linux_ui_atspi.py`, `uia.ps1`,
   `macos-ax.swift`, idb).

## Endpoints

| Platform | `MAILCAL_TEST_AGENT` names | Where the agent lives |
|---|---|---|
| Linux | a Unix socket's path (`linux_agent_socket` in [`linux_session.sh`](../scripts/dev/linux_session.sh) picks one per checkout) | [`clients/linux/src/agent.rs`](../clients/linux/src/agent.rs) |
| Windows | a named pipe's name | [`TestAgent.cs`](../clients/windows/Mailcal/Services/TestAgent.cs) |
| macOS, iOS Simulator | a Unix socket's path (`apple_agent_socket` in [`apple_agent.sh`](../scripts/dev/apple_agent.sh) picks one per checkout and platform; the simulator shares the Mac's filesystem) | [`TestAgent.swift`](../clients/apple/Packages/MailcalKit/Sources/MailcalUI/TestAgent/TestAgent.swift) |

## Wire

UTF-8, one JSON object per line in each direction, one reply per request, in order. One client at
a time; when it goes, the next connection is served.

A request names its verb, and every other field is an argument:

```json
{"verb": "wait", "text": "Message sent", "timeoutMs": 5000}
```

A reply is `{"ok": true, …}` with the verb's fields, or a refusal:

```json
{"ok": false, "code": "timeout", "error": "nothing matched within 5000 ms", "near": ["[41] GtkLabel \"Sending…\" label"]}
```

A caller branches on `code`, never on `error`, which is for a person to read.

## Elements

An element is named by a **handle**, `h`: a positive integer the agent hands out, stable for as
long as the element lives and never reused. A handle whose element has gone is refused with
`gone`; one never handed out, with `no-element`.

Every element is described the same way (`query`, `wait`, `read`):

| Field | Always | Meaning |
|---|---|---|
| `h` | yes | The handle. |
| `type` | yes | The toolkit's class (`GtkToggleButton`, `Button`, `NSButton`). |
| `role` | yes | The accessible role, spelled as the platform spells it. |
| `text` | no | What a person reads on it: labels, a title, a value, as a list. |
| `id` | no | The identifier a developer gave it (GTK widget name, `AutomationId`, `accessibilityIdentifier`), which no person reads. |
| `tooltip`, `icon`, `value` | no | Its tooltip, the named icon it shows, its current value. |
| `bounds` | when laid out | `[x, y, width, height]` in logical pixels of its window. |
| `showing` | yes | Drawn on screen now. |
| `enabled` | yes | A person could act on it. |
| `focused`, `active`, `selected`, `expanded`, `readOnly` | when they apply | Its state. |
| `level` | on Windows, in a nested list | Its depth there, from 1, as a screen reader says it. |

## Filters

`query`, `wait`, `press` and `fill` take a filter; every field narrows it.

| Field | Matches |
|---|---|
| `text` | One of its texts or its tooltip, exactly. |
| `textLike` | Part of one, in any case. |
| `id` | Its `id`, exactly. |
| `type` | Its class or a subclass. |
| `role` | Its role. |
| `icon` | The named icon it shows. |
| `window` | Part of its window's title. |
| `under` | A handle it is inside. |
| `has` | A filter one of its descendants matches. |
| `enabled` | `true` or `false`. |
| `hidden` | `true` includes elements that are not on screen. |
| `index` | Only the match at this position, from 0. |

## Verbs

Every agent answers these:

| Verb | Arguments | Answer |
|---|---|---|
| `verbs` | | `{verbs: [{verb, about}]}`: the protocol, from the agent itself |
| `ping` | | `{pid}` |
| `windows` | | `{windows: [{h, title, …}]}` |
| `query` | filter | `{elements}`, empty when nothing matches |
| `wait` | filter, `absent?`, `timeoutMs` (10000) | `{elements, ms}`, or `timeout` |
| `read` | `h` | the element |
| `dump` | `under?`, `window?`, `hidden?` | `{text}`: the tree, one element a line |
| `activate` | `h` | `{how}`: what a click on it does, done |
| `set-text` | `h`, `text`, `activate?` | `{}`; `activate` then submits, as Return would |
| `toggle` | `h`, `active?` | `{active}` |
| `select` | `h`, `index` | `{}` |
| `focus` | `h` | `{focused}` |
| `settle` | `quietMs` (300), `capMs` (10000) | `{ms, settled}` |
| `screenshot` | `path`, `h?` | `{path, width, height}`: drawn by the app |
| `quit` | | `{}`, then the app quits as its own Quit does |

An agent may answer more where its platform has more to offer (`eval` into a web view and
`action` on Linux; `expand`, `collapse`, `scrollIntoView` and `scrollTo` on Windows; VoiceOver's
`escape` and `scroll`, and `increment` and `decrement`, on macOS and iOS), and lists them under
`verbs`.

The client adds two, done in two requests: `press` is `wait` for exactly one element, then
`activate`; `fill` is the same, then `set-text`.

A script that asks many times runs the client once with `--lines`: a request per line on stdin,
a reply per line on stdout with `ok` first, over one connection that is made again when the app
is relaunched. A request costs a round trip on that connection rather than a process start.
[`test-linux-ui.sh`](../scripts/dev/test-linux-ui.sh) drives Linux this way.

## Refusals

| `code` | Means |
|---|---|
| `bad-request` | Not JSON, no verb, an unknown argument, or a wrong type. |
| `unknown-verb` | No such verb; `verbs` lists them. |
| `no-element` | No element has that handle, or a list has no item at that index. |
| `gone` | The element that handle named has gone: query again. |
| `timeout` | `wait` ran out; the reply says what was `near`, or what was still there. |
| `ambiguous` | `press` or `fill` matched more than one (the client's refusal). |
| `no-app`, `hung-up` | With `--lines`: no app answered in time, or the app went before it answered (the client's). |
| `disabled` | A person could not act on it. |
| `not-showing` | It is not on screen. |
| `not-editable` | Text cannot be set there, or it is read-only. |
| `not-toggleable`, `not-selectable`, `not-activatable` | It has no such action. |
| `failed` | The toolkit raised an error while acting; `error` says what. |

## Status per platform

| Platform | State |
|---|---|
| Linux | Speaks this protocol; it is the reference the conformance suite was written against. |
| Windows | Speaks this protocol and passes the conformance suite. A `role` is the UI Automation control type (`Button`, `Edit`, `ListItem`) and `text` the accessible name. An element's state and value come with `read`, not with `query` or `wait`, and nothing draws a named `icon`, so that filter matches nothing. A radio button in a `RadioButtons` group is not `enabled` until the group has loaded, which is when it starts to take a choice. Its own additions: `screen`, the physical screen rectangle a press is aimed in, and `window`, the HWND, on every element; a window's `h` is its HWND, which `window` takes as well as a title; the `signal` filter; `floorMs` on `settle`; `select` without `index` selects the element itself; the verbs `expand`, `collapse`, `scrollIntoView`, `scrollTo`, `focused`, `parent` and `collect`; and the refusal `not-expandable`. |
| macOS, iOS Simulator | Speaks this protocol and passes the conformance suite. It reads NSAccessibility or UIAccessibility in process, through the entry points VoiceOver's requests reach, and acts through accessibility actions. SwiftUI builds its elements only for an assistive technology, so the agent switches each hosting view's accessibility on, and on the simulator turns on the automation XCUITest uses, which loads UIKit's names for its own controls. On iOS it reads what VoiceOver reads: a text field without a label is named by its placeholder, every element is asked for its identifier, since SwiftUI's carry one without declaring the protocol, and from the first sibling that is modal onwards only that sibling and what is drawn over it are listed, so the screen behind a sheet, a cover or an alert is out of reach. It refuses to activate a list row, UIKit's back button, a menu item and a control whose press opens a menu, since only a touch does those. On macOS a menu is chosen from in two `activate`s, as with two clicks: the pop-up or menu button opens its menu, whose items are texts in a window of their own, and an item's text chooses it and closes the menu (`{how: "chosen"}`); `escape` closes the menu opened last. `select` chooses in an AppKit pop-up button and refuses one SwiftUI draws (a `.menu` `Picker`, a `Menu`), saying to open it instead. On iOS, `settle` also waits until nothing on screen is moving, because the tree's lines carry no frames and a sliding sheet reads as quiet: no Core Animation animation that will end, and no list still dragged or coasting. One that repeats for ever (a caret's blink, a spinner, a material tracking another layer) or is paused does not count, and a capped `settle` names what was still moving under `moving`. Nor is a screen settled while nothing on it can be read, as behind a menu that is still closing. The Mac's `settle` compares the tree alone. The iOS UI suite ([`test-ui.sh`](../clients/apple/Scripts/test-ui.sh)) finds, reads and presses through it, and taps where it refused, as VoiceOver does. What it cannot reach: a web view's content, a picker or sheet drawn by another process, a collection view's rows that have not been scrolled to, and a physical device, whose app cannot reach the Mac's socket. A gesture or real input (a drag, a swipe action, a pull to refresh, a keystroke) stays with XCUITest, `macos-ax.swift` and idb. |

## Conformance

Start a client on the in-memory demo account (`MAILCAL_DEV_ACCOUNT=demo`) with its agent on, then:

```sh
scripts/dev/agent_conformance.py --socket "$MAILCAL_TEST_AGENT"
```

It drives only the protocol and the controls every client draws on the demo account, a phone's
included, so it runs unchanged on every platform. What one platform does differently it asks the
agent rather than assuming: macOS's view switcher is its sidebar, which leads back to mail through
the unified Inbox, and an iPhone folds its search field away once the view has changed, which the
search test then skips. An agent that passes it can be driven by `agent.py` and by the
suites built on it.
